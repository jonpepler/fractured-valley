//! A knock's character comes from the piece, the fall and the ground.

use fv_core::substance::*;
use fv_sound::scenes::{drop_one, Drop};
use fv_sound::strike::Strike;
use fv_sound::{Ears, Kind};

const LOG: Drop = Drop { substance: WOOD, size: [10, 1, 1], fill: 1000, moisture: 120, height: 8, on_stone: true, on_grass: false };

/// Every transient of the two seconds round a landing, by tick.
fn landing(d: Drop) -> Vec<(u64, Kind, Option<Box<Strike>>, i64)> {
    let (mut sim, _) = drop_one(d);
    let mut ears = Ears::new();
    ears.sense(&sim);
    let mut out = Vec::new();
    for t in 0..40 { sim.step(); for e in ears.sense(&sim) { if e.kind.transient() { out.push((t, e.kind, e.strike, e.strength)) } } }
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    out
}
fn first(d: Drop) -> Strike { *landing(d).remove(0).2.expect("a landing rings") }
/// The mean pitch of what sounds, by energy.
fn brightness(s: &Strike) -> f64 {
    let (mut a, mut b) = (0.0, 0.0);
    for p in &s.partials { a += p.pj as f64 * p.dhz as f64 / 10.0; b += p.pj as f64 }
    for p in [s.click, s.thump] { a += p.pj as f64 * 1e6 / p.us as f64; b += p.pj as f64 }
    a / b
}

#[test]
fn one_landing_is_one_knock() {
    for on_stone in [true, false] {
        let l = landing(Drop { size: [2, 2, 2], on_stone, ..LOG });
        assert!(l.iter().all(|e| e.1 == Kind::Impact), "nothing broke, so nothing cracks: {l:?}");
        // Falling 0.8 m takes 0.40 s: tick 8. What follows is the real
        // rebound, far quieter.
        assert_eq!(l[0].0, 8);
        assert!(l[1..].iter().all(|e| e.3 < l[0].3 / 50), "{:?}", l.iter().map(|e| (e.0, e.3)).collect::<Vec<_>>());
    }
}

#[test]
fn a_bigger_log_is_lower() {
    let lowest = |x, fill| { let s = first(Drop { size: [x, 1, 1], fill, ..LOG }); s.partials.iter().filter(|p| p.pj > s.energy() / 1000).map(|p| p.dhz).min().unwrap() };
    let (stick, one, two) = (lowest(1, 150), lowest(10, 1000), lowest(20, 1000));
    assert!(stick > 4 * one && one > two, "{stick} {one} {two} tenths of Hz");
}

#[test]
fn the_same_log_on_its_end_sounds_different() {
    let (flat, end) = (first(LOG), first(Drop { size: [1, 1, 10], ..LOG }));
    let shares = |s: &Strike| s.partials.iter().map(|p| (p.dhz, p.pj as f64 / s.energy() as f64)).collect::<Vec<_>>();
    let (a, b) = (shares(&flat), shares(&end));
    let moved: f64 = a.iter().map(|(f, x)| (x - b.iter().filter(|(g, _)| g.abs_diff(*f) < 2).map(|(_, y)| y).next().unwrap_or(&0.0)).abs()).sum();
    assert!(moved > 0.3, "the mix of modes barely changed: {moved:.2}");
}

#[test]
fn a_faster_stone_is_in_touch_for_less_and_louder() {
    let s = |height| first(Drop { substance: STONE, size: [2, 2, 2], moisture: 0, height, ..LOG });
    let (slow, mid, fast) = (s(1), s(2), s(13));
    assert!(slow.contact_us >= mid.contact_us && mid.contact_us > fast.contact_us);
    assert!(slow.energy() < mid.energy() && mid.energy() < fast.energy());
    assert!(brightness(&fast) > brightness(&slow));
}

#[test]
fn soil_dulls_and_swallows_the_knock() {
    let (rock, soil) = (first(LOG), first(Drop { on_stone: false, ..LOG }));
    assert!(soil.contact_us > 3 * rock.contact_us);
    assert!(soil.energy() * 20 < rock.energy());
    let rate = |s: &Strike| s.partials.iter().find(|p| p.dhz > 3500 && p.dhz < 4500).unwrap().rate;
    assert!(rate(&soil) > 2 * rate(&rock), "it rings on as long on soil");
    assert!(brightness(&soil) < brightness(&rock));
}

/// A damp log brings its water with it: that isn't rain arriving.
#[test]
fn a_damp_log_landing_is_not_rain() {
    let (mut sim, _) = drop_one(Drop { moisture: 600, on_stone: false, ..LOG });
    let mut ears = Ears::new();
    ears.sense(&sim);
    for _ in 0..60 { sim.step(); assert!(ears.sense(&sim).iter().all(|e| e.kind != Kind::Water), "tick {}", sim.world.tick) }
}

/// Real wood isn't straight and doesn't land level: on hard ground it
/// rattles to rest, each blow later than the last and none for long.
#[test]
fn a_log_on_rock_rattles_to_rest() {
    let s = first(LOG);
    assert!(s.later.len() >= 3, "only {} more blows", s.later.len());
    assert!(s.later.windows(2).all(|w| w[0].after_us < w[1].after_us) && s.later.last().unwrap().after_us < 1_000_000);
    assert!(s.later.iter().all(|h| h.ring.len() == s.partials.len()));
    let (early, late) = (s.later.first().unwrap().speed_mm_s.max(s.speed_mm_s), s.later.last().unwrap().speed_mm_s);
    assert!(late < early);
}

/// Grass takes most of what little a stick brings, and it doesn't rattle.
#[test]
fn a_stick_on_grass_is_all_but_silent() {
    let stick = |on_stone, on_grass| { let l = landing(Drop { size: [1, 1, 1], fill: 150, on_stone, on_grass, ..LOG }); let blows: usize = l.iter().map(|e| 1 + e.2.as_ref().map_or(0, |s| s.later.len())).sum(); (l.iter().map(|e| e.3).sum::<i64>(), blows) };
    let (rock, soil, grass) = (stick(true, false), stick(false, false), stick(false, true));
    assert!(rock.0 > 5 * soil.0 && soil.0 > 10 * grass.0, "{rock:?} {soil:?} {grass:?}");
    assert!(rock.1 > 3 && soil.1 > 3 && grass.1 <= 2, "{rock:?} {soil:?} {grass:?}");
}

/// No two pieces are crooked alike, but the same one always is.
#[test]
fn a_piece_keeps_its_own_shape() {
    use fv_sound::{material, modes::{Lump, Ring}, strike::{strike, Fall}};
    let subs = fv_core::world::World::new(8, 8, 8, 1, fv_core::units::celsius(15)).subs;
    let (wood, rock) = (material::of(WOOD, &subs, 120), material::of(STONE, &subs, 0));
    let ring = Ring::of(&(0..10).map(|x| Lump { at: [x, 0, 0], fill: 1.0 }).collect::<Vec<_>>(), &wood).unwrap();
    let hear = |piece| strike(&ring, &wood, &rock, Fall { up: [0.0, 0.0, 1.0], speed: 3.9, spin: [0.0; 3], grass: false, rattle: true }, piece, 7).unwrap();
    assert_eq!(hear(1), hear(1));
    assert_ne!(hear(1).later, hear(2).later);
}

/// However it is thrown and whatever it is, a piece never comes off the
/// ground with more than it brought.
#[test]
fn no_landing_makes_energy() {
    use fv_sound::{material, modes::{Lump, Ring}, strike::{trace, Fall}};
    let subs = fv_core::world::World::new(8, 8, 8, 1, fv_core::units::celsius(15)).subs;
    for (len, size) in [(12, [0.025, 0.009, 0.009]), (10, [0.1; 3]), (1, [0.1; 3]), (8, [0.03, 0.05, 0.02])] { for own in [WOOD, STONE, IRON] {
        let m = material::of(own, &subs, 100);
        let ring = Ring::of_cells(&(0..len).map(|x| Lump { at: [x, 0, 0], fill: 1.0 }).collect::<Vec<_>>(), size, &m).unwrap();
        for ground in [SOIL, STONE, WOOD] { for k in 0..12u64 {
            let (a, speed) = (k as f64 * 0.25, [0.3, 2.0, 6.0][k as usize % 3]);
            let l = (1.0 + a * a + 0.04f64).sqrt();
            let spin = [3.0 * (k % 4) as f64, 2.0, -4.0];
            let turning: f64 = (0..3).map(|a| spin[a] * spin[a] / ring.inv_inertia[a][a] / ring.mass / 2.0).sum();
            let (mut had, mut most, mut last) = (None, 0.0f64, (0.0, 0.0));
            trace(&ring, &m, &material::of(ground, &subs, 0), Fall { up: [a / l, 0.2 / l, 1.0 / l], speed, spin, grass: false, rattle: true }, k, 7 * k, &mut |t, _, _, z| {
                if had.is_none() { had = Some(speed * speed / 2.0 + 9.81 * z + turning) } else if t > last.0 { let v = (z - last.1) / (t - last.0); most = most.max(v * v / 2.0 + 9.81 * z) }
                last = (t, z);
            });
            assert!(most <= 1.05 * had.unwrap(), "own {own} on {ground}, {len} long, throw {k}: {most} J/kg from {had:?}");
        } }
    } }
}

/// A felled tree's far boughs are light on the end of a long lever: they
/// can't give the whole tree more than its fall did, and its leaves weigh
/// next to nothing.
#[test]
fn a_falling_tree_sounds_of_its_own_weight() {
    let (mut sim, at) = fv_sound::scenes::felled();
    let mut ears = Ears::new();
    ears.head = Some(at);
    ears.sense(&sim);
    let (mut all, mut hits) = (0i64, 0);
    for _ in 0..110 { sim.step(); for e in ears.sense(&sim) { if let Some(s) = e.strike {
        assert!((200_000..450_000).contains(&s.mass_g), "it weighs {} g", s.mass_g);
        assert!(s.speed_mm_s < 25_000 && s.later.iter().all(|h| h.speed_mm_s < 25_000), "something hit at {} mm/s", s.speed_mm_s);
        all += s.energy();
        hits += 1;
    } } }
    // It gives up about 10 kJ. A few ten-thousandths of a blow is sound.
    assert!(hits > 2 && (1e10..1e13).contains(&(all as f64)), "{hits} landings, {all} pJ of sound");
}
