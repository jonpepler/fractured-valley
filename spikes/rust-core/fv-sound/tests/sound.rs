//! Sound never changes the world; events are the same whoever computes
//! them; stronger causes give louder sounds.

use fv_sound::{hear_all, scenes, Ears, Event, Kind};

fn run(mut sim: fv_core::sim::Sim, ticks: u64, listen: bool) -> (Vec<String>, Vec<Vec<Event>>) {
    let mut ears = Ears::new();
    if listen { Ears::listen(&mut sim) }
    let mut hashes = Vec::new();
    let mut events = Vec::new();
    for _ in 0..ticks {
        sim.step();
        if listen { events.push(ears.sense(&sim)) }
        hashes.push(format!("{:016x}", sim.hash()));
    }
    assert_eq!(sim.energy_gap(), 0);
    assert_eq!(sim.mass_gap(), 0);
    assert_eq!(sim.first_impossible(), None);
    (hashes, events)
}

#[test]
fn world_hashes_are_identical_with_sound_on_or_off() {
    let (deaf, _) = run(scenes::campfire(24, 24).0, 120, false);
    let (heard, events) = run(scenes::campfire(24, 24).0, 120, true);
    assert_eq!(deaf, heard, "listening changed the world");
    assert!(events.iter().any(|e| e.iter().any(|v| v.kind == Kind::FireRoar)), "the lit campfire never roared");
}

#[test]
fn events_are_identical_run_after_run() {
    let (_, a) = run(scenes::drops(24, 28).0, 320, true);
    let (_, b) = run(scenes::drops(24, 28).0, 320, true);
    assert_eq!(a, b);
    assert!(a.iter().flatten().any(|e| e.kind == Kind::Impact), "nothing knocked");
}

/// The brief's gate: the same events on 1 and 4 threads. Needs the
/// `parallel` feature (rayon), as the browser's threaded build has:
/// `cargo test --release -p fv-sound --features parallel`.
#[cfg(feature = "parallel")]
#[test]
fn events_are_identical_on_1_and_4_threads() {
    let on = |n: usize| {
        // (A pool of exactly `n`: fv-core's THREADS switch only tells one from "all there are".)
        rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap().install(|| {
            assert_eq!(rayon::current_num_threads(), n);
            (run(scenes::campfire(24, 24).0, 100, true), run(scenes::drops(24, 28).0, 200, true))
        })
    };
    let (a1, a4) = (on(1), on(4));
    assert_eq!(a1.0 .0, a4.0 .0, "world hashes differ across thread counts");
    assert_eq!(a1.0 .1, a4.0 .1, "campfire events differ across thread counts");
    assert_eq!(a1.1 .0, a4.1 .0);
    assert_eq!(a1.1 .1, a4.1 .1, "drop events differ across thread counts");
}

/// Every one-shot has a cause: a block put in the air breaks no bond, so
/// nothing cracks as it starts to fall; it knocks when it lands, not a tick
/// or two before; and the damp in it is not water arriving when it settles.
#[test]
fn a_dropped_block_only_knocks_when_it_lands() {
    let mut sim = scenes::drops(24, 28).0;
    let mut ears = Ears::new();
    Ears::listen(&mut sim);
    let mut knocks = Vec::new();
    for _ in 0..119 {
        let falling: i64 = sim.bodies.pieces.iter().map(|p| p.kinetic).sum();
        sim.step();
        for e in ears.sense(&sim) {
            assert_ne!(e.kind, Kind::Break, "nothing broke");
            assert_ne!(e.kind, Kind::Water, "no water arrived (tick {})", sim.world.tick);
            if e.kind == Kind::Impact { knocks.push((sim.world.tick, e.strength, falling)) }
        }
    }
    let first = knocks.first().expect("the wood landed");
    let loudest = knocks.iter().map(|k| k.1).max().unwrap();
    assert!(first.1 * 10 > loudest, "a faint knock before the landing: {knocks:?}");
}

/// A bond that does break cracks: soil bears little in tension, so a long
/// arm of it, held at one end, gives way where it is built.
#[test]
fn a_breaking_bond_cracks() {
    use fv_core::cell::Cell;
    use fv_core::units::celsius;
    let (w, z0) = scenes_ground();
    let mut sim = fv_core::sim::Sim::new(w, fv_core::rad::Sky::afternoon());
    let mut ears = Ears::new();
    Ears::listen(&mut sim);
    let mut cracks = 0;
    for t in 0..25 {
        if t == 5 {
            let soil = Cell::solid_of(fv_core::substance::SOIL, 1000, 100, celsius(15), &sim.world.subs);
            for z in z0..z0 + 8 { sim.world.set(4, 12, z, soil) }
            for x in 5..16 { sim.world.set(x, 12, z0 + 7, soil) }
            fv_core::scene::bond_all(&mut sim.world, fv_core::scene::natural_bonds);
        }
        sim.step();
        cracks += ears.sense(&sim).iter().filter(|e| e.kind == Kind::Break).count();
    }
    assert!(cracks > 0, "the arm fell without a crack");
    assert!(sim.bodies.broken.as_ref().unwrap().len() < 100, "the probe grows");
}

/// Wherever the page says the listener is, hearing neither overflows nor
/// takes for ever.
#[test]
fn a_listener_out_of_this_world_is_harmless() {
    let w = fv_core::world::World::new(24, 24, 16, 3, fv_core::units::celsius(15));
    let ev = Event { kind: Kind::Impact, material: 1, material2: 1, at: [4, 12, 4], strength: i64::MAX, seed: 0, strike: None, how: Default::default(), cause: None, sung: None };
    for at in [[i32::MIN; 3], [i32::MAX; 3], [i32::MIN, 0, i32::MAX]] { let _ = hear_all(&w, at, std::slice::from_ref(&ev), 8); }
}

/// A block dropped from higher hits with more energy, so it knocks louder.
#[test]
fn a_higher_drop_knocks_louder() {
    use fv_core::cell::{BOND_X, BOND_Y, BOND_Z};
    use fv_core::sim::{Command, Fill, Scheduled, Sim};
    use fv_core::units::celsius;
    let drop = |height: u16| {
        let (w, _) = scenes_ground();
        let mut sim = Sim::new(w, fv_core::rad::Sky::afternoon());
        let mut seq = 0;
        for dz in 0..2u16 { for dy in 0..2u16 { for dx in 0..2u16 {
            let fill = Fill::Solid { substance: fv_core::substance::STONE, moisture: 2, bonds: BOND_X | BOND_Y | BOND_Z };
            sim.schedule(Scheduled { tick: 5, peer: 0, seq, command: Command::Put { x: 12 + dx, y: 12 + dy, z: 6 + height + dz, fill, t: celsius(15) } });
            seq += 1;
        } } }
        let (_, events) = run(sim, 200, true);
        events.iter().flatten().filter(|e| e.kind == Kind::Impact).map(|e| e.strength).max().unwrap_or(0)
    };
    let (low, high) = (drop(4), drop(14));
    assert!(low > 0, "the low drop made no impact sound");
    assert!(high > low, "a higher drop ({high}) should knock louder than a lower one ({low})");
}

/// More wind makes the same grass louder.
#[test]
fn stronger_wind_is_louder_in_the_grass() {
    let loudest = |wind: i64| {
        let (mut sim, _) = scenes::meadow(24, 24);
        sim.flow.wind_mean = [wind, 0];
        let mut ears = Ears::new();
        let mut best = 0i64;
        for _ in 0..120 {
            sim.step();
            for e in ears.sense(&sim) { if e.kind == Kind::WindVeg { best = best.max(e.strength) } }
        }
        best
    };
    let (soft, hard) = (loudest(2_000), loudest(8_000));
    assert!(soft > 0, "a 2 m/s wind over grass made no sound");
    assert!(hard > soft, "an 8 m/s wind ({hard}) should beat 2 m/s ({soft})");
}

/// A bigger flame roars louder: the roar follows the flame energy exactly.
#[test]
fn a_bigger_fire_roars_louder() {
    let (mut sim, _) = scenes::campfire(24, 24);
    let mut ears = Ears::new();
    Ears::listen(&mut sim);
    let mut roar: Vec<i64> = Vec::new();
    let mut flame: Vec<i64> = Vec::new();
    for _ in 0..240 {
        sim.step();
        let evs = ears.sense(&sim);
        roar.push(evs.iter().filter(|e| e.kind == Kind::FireRoar).map(|e| e.strength).sum());
        flame.push(sim.flames.as_deref().unwrap_or(&[]).iter().sum());
    }
    let peak = (0..roar.len()).max_by_key(|&i| roar[i]).expect("ticks");
    assert!(roar[peak] > 0, "the campfire never roared");
    // Louder flame, louder roar — exactly proportional, tick by tick.
    // (Tick 0 is the ears' first look, which only takes stock.)
    for i in 1..roar.len() { assert_eq!(roar[i], flame[i] * 6, "tick {i}") }
}

/// Heavier rain patters louder.
#[test]
fn heavier_rain_is_louder() {
    let patter = |um: u32| {
        let (mut sim, _) = scenes::rain(24, 24, 60, um);
        Ears::listen(&mut sim);
        let mut ears = Ears::new();
        let mut sum = 0i64;
        for _ in 0..60 {
            sim.step();
            for e in ears.sense(&sim) { if e.kind == Kind::Water { sum += e.strength } }
        }
        sum
    };
    let (light, heavy) = (patter(100), patter(800));
    assert!(light > 0, "light rain made no sound");
    assert!(heavy > light, "heavy rain ({heavy}) should beat light rain ({light})");
}

/// The listener model: nearer is louder, a wall muffles, delay grows with
/// distance — all in integers.
#[test]
fn hearing_falls_with_distance_and_walls() {
    use fv_core::cell::Cell;
    use fv_core::units::celsius;
    let mut w = fv_core::world::World::new(24, 24, 16, 3, celsius(15));
    let subs = w.subs.clone();
    let ev = Event::new(Kind::FireRoar, fv_core::substance::WOOD, [4, 12, 4], 1_000_000_000, 0);
    let near = hear_all(&w, [16, 12, 4], &[ev.clone()], 8);
    let far = hear_all(&w, [22, 12, 4], &[ev.clone()], 8);
    assert!(near[0].total() > far[0].total(), "nearer should be louder");
    assert!(near[0].delay_us < far[0].delay_us, "farther should arrive later");
    // 1.2 m away ≈ 3.5 ms (the brief's ~3 ms/m).
    assert!((3_000..4_200).contains(&near[0].delay_us), "delay {} µs over 1.2 m", near[0].delay_us);
    // A stone wall between: the same listener hears less, high bands most.
    let stone = Cell::solid_of(fv_core::substance::STONE, 1000, 2, celsius(15), &subs);
    for z in 0..16 { for y in 0..24 { w.set(12, y, z, stone) } }
    let walled = hear_all(&w, [20, 12, 4], &[ev.clone()], 8);
    assert!(walled[0].total() < far[0].total(), "a wall should muffle");
    let (lo_keep, hi_keep) = (walled[0].bands[0] * 1000 / far[0].bands[0].max(1), walled[0].bands[6] * 1000 / far[0].bands[6].max(1));
    assert!(hi_keep < lo_keep, "a wall should take the high bands hardest ({hi_keep} vs {lo_keep} per mille kept)");
}

/// Everything past the voice cap still arrives, folded into a diffuse voice.
#[test]
fn far_voices_fold_into_a_diffuse_one() {
    let w = fv_core::world::World::new(24, 24, 16, 3, fv_core::units::celsius(15));
    let evs: Vec<Event> = (0..40).map(|k| Event { kind: Kind::FireRoar, material: 0, material2: 0, at: [k % 20, (k * 7) % 23, 4], strength: 1_000_000_000, seed: 0, strike: None, how: Default::default(), cause: None, sung: None }).collect();
    let heard = hear_all(&w, [10, 10, 5], &evs, 8);
    let placed = heard.iter().filter(|h| !h.diffuse).count();
    assert!(placed <= 8, "{placed} placed voices past the cap");
    assert!(heard.iter().any(|h| h.diffuse), "no diffuse voice for the rest");
}

fn scenes_ground() -> (fv_core::world::World, usize) {
    use fv_core::cell::Cell;
    use fv_core::units::celsius;
    let mut w = fv_core::world::World::new(24, 28, 28, 11, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(fv_core::substance::STONE, 1000, 2, celsius(15), &subs);
    for y in 0..28 { for x in 0..24 { for z in 0..5 { w.set(x, y, z, stone) } } }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    (w, 5)
}

/// Every octave plays at the level it is heard at, low ones as much as high.
#[test]
fn every_octave_plays_at_its_level() {
    use fv_sound::synth::{amp_of, Synth};
    for b in 0..fv_sound::BANDS {
        let mut bands = [0i64; fv_sound::BANDS];
        bands[b] = 10_000_000;
        let h = fv_sound::Heard { kind: Kind::FireRoar, material: 0, material2: 0, towards: [0; 3], delay_us: 0, bands, seed: 0, diffuse: false, strike: None, how: Default::default(), cause: None, around: None, sung: None };
        let mut synth = Synth::new(48_000);
        let mut out = Vec::new();
        for _ in 0..100 { synth.tick(std::slice::from_ref(&h)); synth.render(&mut out, 2_400) }
        let late = &out[out.len() / 5..];
        let rms = (late.chunks(2).map(|c| c[0] * c[0] + c[1] * c[1]).sum::<f32>() / (late.len() / 2) as f32).sqrt();
        let db = 20.0 * (rms / amp_of(10_000_000)).log10();
        assert!(db.abs() < 1.5, "octave {b} is {db:.1} dB off");
    }
}
