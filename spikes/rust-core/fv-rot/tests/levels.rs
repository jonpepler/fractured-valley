//! Rot on two levels (fv-core `levels`): a carcass in a brick held at
//! 40 cm, whose solids are only kept, rots exactly as one at 10 cm; a brick
//! refined again wakes with the right state; the books stay exact.

use fv_core::cell::Cell;
use fv_core::gen::{Edits, Generator, Params as GenParams};
use fv_core::levels::Params;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::world::{kept_of, B};
use fv_rot::book::Clock;
use fv_rot::kin::DAY_MS;
use fv_rot::*;

/// A box of generated valley with a 3 × 2 × 2 carcass lying on its meadow,
/// across a brick's face, and the carcass's low corner. No brick at 10 cm.
fn valley() -> (Sim, [usize; 3]) {
    let mut g = Generator::new(7, GenParams::default());
    let (flesh, _) = subs::add_local(&mut g.subs);
    // Grass on level ground, its brick's last column in x.
    let flat = |x: i64, y: i64| { let h = g.height(x, y); (0..3).all(|i| (0..2).all(|j| g.height(x + i, y + j) == h)).then_some(h) };
    let (x, y, h) = (0..600i64).map(|d| (g.params().valley_x + 30 + d, 160)).filter(|(x, _)| x.rem_euclid(8) == 7)
        .find_map(|(x, y)| flat(x, y).map(|h| (x, y, h))).expect("level ground");
    let n = 12;
    let (bx, by) = (x.div_euclid(8) as i32 - n / 2, y.div_euclid(8) as i32 - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for j in by..by + n { for i in bx..bx + n { let (a, b) = g.column_span(i, j); lo = lo.min(a); hi = hi.max(b) } }
    let mut e = Edits::new();
    let t = g.params().climate.ground;
    for i in 0..3 { for j in 0..2 { for k in 1..3 {
        let c = g.quiet(&Cell::solid_of(flesh, 1000, 2_300, t, &g.subs), h + k);
        e.set(&g, x + i, y + j, h + k, c);
    }}}
    let mut w = g.pool(e, [bx, by, lo], [n as usize, n as usize, (hi - lo + 3) as usize], (g.params().floor_z / 8) as i32);
    subs::add_to_world(&mut w);
    let at = [x - bx as i64 * 8, y - by as i64 * 8, h + 1 - lo as i64 * 8].map(|v| v as usize);
    (Sim::new(w, Sky::afternoon()), at)
}

fn brick(p: [usize; 3]) -> [i32; 3] { p.map(|v| (v / B) as i32) }

/// The carcass's cells and the ground round it.
fn near(at: [usize; 3]) -> Vec<[usize; 3]> {
    let mut v = Vec::new();
    for z in at[2] - 3..at[2] + 3 { for y in at[1] - 3..at[1] + 5 { for x in at[0] - 3..at[0] + 6 { v.push([x, y, z]) } } }
    v
}

fn bricks(at: [usize; 3]) -> Vec<[i32; 3]> {
    let mut v: Vec<_> = near(at).into_iter().map(brick).collect();
    v.sort();
    v.dedup();
    v
}

fn start(fine: &[[i32; 3]]) -> (Sim, Rot, [usize; 3]) {
    let (mut sim, at) = valley();
    sim.enable_levels_gen(Params::default(), fine);
    exact(&sim, "start");
    let mut rot = Rot::new();
    for p in near(at) { if Rot::dead_for_sure(&sim, p) { rot.adopt(&sim, p); } }
    assert_eq!(rot.patches.values().filter(|p| p.kind == Kind::Flesh).count(), 12);
    assert!(rot.patches.values().any(|p| p.kind == Kind::Soil), "soil under it");
    (sim, rot, at)
}

fn exact(sim: &Sim, what: &str) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{what}: books");
    assert_eq!(sim.first_impossible(), None, "{what}");
    let l = sim.levels.as_ref().unwrap();
    assert_eq!(l.gen.as_ref().unwrap().untracked, l.untracked_edits(&sim.world), "{what}: the uncovered bricks' edits");
}

/// No solid near the carcass holds the impossible (the engine's own check
/// doesn't look into a generated world's bricks that aren't resident).
fn possible(sim: &Sim, at: [usize; 3]) {
    for p in near(at) { let c = kept_of(sim.world.get(p[0], p[1], p[2])); assert!(!fv_core::world::impossible(&c, &sim.world.subs), "{p:?}: {c:?}") }
}

/// Everything rot reads and writes: labels and solids, bit for bit.
fn state(sim: &Sim, rot: &Rot, at: [usize; 3]) -> (Vec<([usize; 3], Patch)>, Vec<Cell>) {
    let p = rot.patches.iter().map(|(k, p)| (*k, Patch { flags: p.flags & !AWAY, ..*p })).collect();
    (p, near(at).into_iter().map(|p| kept_of(sim.world.get(p[0], p[1], p[2]))).collect())
}

fn same(a: &(Vec<([usize; 3], Patch)>, Vec<Cell>), b: &(Vec<([usize; 3], Patch)>, Vec<Cell>), what: &str) {
    assert_eq!(a.0.len(), b.0.len(), "{what}: cells tracked");
    for (x, y) in a.0.iter().zip(&b.0) { assert_eq!(x, y, "{what}") }
    for (i, (x, y)) in a.1.iter().zip(&b.1).enumerate() { assert_eq!(x, y, "{what}: solid {i}") }
}

fn flesh_left(rot: &Rot) -> i64 { rot.patches.values().filter(|p| p.kind == Kind::Flesh).map(|p| p.organic()).sum() }

#[test]
fn a_carcass_rots_bit_for_bit_the_same_at_either_level() {
    let (_, at) = valley();
    let here = bricks(at);
    let shift = |d: i32| vec![[here[0][0] - d, here[0][1], here[0][2]]];
    let (mut fine, mut rf, _) = start(&here);
    fine.edit_kept(|w, _| for &k in &here { assert!(w.at_10cm(k[0] as usize * B, k[1] as usize * B, k[2] as usize * B)) });
    // No brick near; its brick in the resident ring beside a refined one;
    // covered by the levels without cells.
    let cases = [("untracked", vec![]), ("ghosts", shift(1)), ("tracked", shift(3))];
    let mut runs: Vec<_> = cases.into_iter().map(|(n, k)| (n, start(&k))).collect();
    let first = flesh_left(&rf);
    for day in [1, 9, 20] {
        rf.advance(&mut fine, day * DAY_MS);
        exact(&fine, "fine");
        for (name, (sim, rot, _)) in runs.iter_mut() {
            rot.advance(sim, day * DAY_MS);
            exact(sim, name);
            rot.check(sim).unwrap();
            possible(sim, at);
            same(&state(&fine, &rf, at), &state(sim, rot, at), name);
        }
    }
    let left = flesh_left(&rf) * 1_000 / first;
    eprintln!("after 30 days: {left} ‰ of the soft tissue left at either level, {} settled", rf.settled);
    assert!(left < 300, "it rotted");
    // Refined, each wakes with that state, and goes on as the fine one does.
    for (name, (sim, rot, _)) in runs.iter_mut() {
        let mut lv = sim.levels.take().unwrap();
        lv.refine_keys(&mut sim.world, &mut sim.books, &here);
        sim.levels = Some(lv);
        exact(sim, name);
        same(&state(&fine, &rf, at), &state(sim, rot, at), &format!("{name}, refined"));
    }
    rf.advance(&mut fine, 5 * DAY_MS);
    for (name, (sim, rot, _)) in runs.iter_mut() {
        rot.advance(sim, 5 * DAY_MS);
        exact(sim, name);
        same(&state(&fine, &rf, at), &state(sim, rot, at), &format!("{name}, after waking"));
    }
}

#[test]
fn books_stay_exact_at_any_point_of_a_coarse_step_and_in_the_ticks_after() {
    let (_, at) = valley();
    let k = bricks(at)[0];
    // Beside a refined brick (ghosts, tracked bricks and windows about).
    let (mut sim, mut rot, _) = start(&[[k[0] - 1, k[1], k[2]]]);
    let mut subs_seen = std::collections::BTreeSet::new();
    for t in 0..20 {
        sim.step();
        exact(&sim, "tick");
        if t % 3 == 0 {
            subs_seen.insert(sim.levels.as_ref().unwrap().sub);
            rot.advance(&mut sim, DAY_MS);
            exact(&sim, "rot between ticks");
            rot.check(&sim).unwrap();
        }
    }
    assert_eq!(subs_seen.len(), 4, "every point of a coarse step");
}

#[test]
fn on_the_fast_clock_a_far_carcass_keeps_pace_and_wakes_up_to_date() {
    let (_, at) = valley();
    let here = bricks(at);
    // 5 s steps (100 ticks each) for a day, no engine ticks. A far brick's
    // turn comes every 64 of them.
    let steps = 17_280;
    let (mut far, mut rf, _) = start(&[]);
    for _ in 0..steps { rf.step(&mut far, 5_000, Clock::Local) }
    exact(&far, "far");
    let mut lv = far.levels.take().unwrap();
    lv.refine_keys(&mut far.world, &mut far.books, &here);
    far.levels = Some(lv);
    // The first step after it wakes settles what it is owed.
    rf.step(&mut far, 5_000, Clock::Local);
    exact(&far, "woken");
    let now = rf.ends[rf.steps.wrapping_sub(1) as u8 as usize];
    for (at, p) in &rf.patches { assert_eq!(rf.ends[p.last as usize], now, "{at:?} owes time after waking") }
    assert!(rf.patches.values().all(|p| p.flags & AWAY == 0));
    // Against the slow clock in steps as long as those turns (its usual,
    // longer steps are `spoilage`'s and `equivalence`'s to judge).
    let (mut slow, mut rs, _) = start(&[]);
    for _ in 0..steps / 64 { rs.step(&mut slow, 64 * 5_000, Clock::Climate) }
    let gone = |r: &Rot| (r.respired.iter().sum::<i64>(), r.dried);
    let (a, b) = (gone(&rf), gone(&rs));
    eprintln!("a day in turns: respired {} dried {}; on the slow clock: {} {}", a.0, a.1, b.0, b.1);
    let close = |a: i64, b: i64, pm: i64| (a - b).abs() * 1_000 <= b.abs() * pm;
    assert!(close(a.0, b.0, 10) && close(a.1, b.1, 10), "within 1 %");
}

/// Rot on the fast clock with the engine running between, one of the
/// carcass's bricks refined partway and the other coarse throughout.
#[test]
fn a_carcass_across_both_levels_rots_with_exact_books() {
    let (_, at) = valley();
    let (left, right) = (brick(at), brick([at[0] + 1, at[1], at[2]]));
    assert_ne!(left, right, "it lies across a brick's face");
    let (mut sim, mut rot, _) = start(&[]);
    let flesh = |rot: &Rot, away: bool| rot.patches.values().filter(|p| p.kind == Kind::Flesh && (p.flags & AWAY != 0) == away).count();
    let mut both = 0;
    for t in 0..160u64 {
        if t == 20 {
            let mut lv = sim.levels.take().unwrap();
            lv.refine_keys(&mut sim.world, &mut sim.books, &[left]);
            sim.levels = Some(lv);
            exact(&sim, "refined");
        }
        sim.step();
        exact(&sim, "tick");
        if t % 5 == 4 {
            rot.step(&mut sim, 20 * 60_000, Clock::Local);
            exact(&sim, "rot");
            rot.check(&sim).unwrap();
            possible(&sim, at);
            if flesh(&rot, true) > 0 && flesh(&rot, false) > 0 { both += 1 }
        }
    }
    assert!(both > 20, "{both} of 32 rot steps with the carcass on both levels");
    let eaten = rot.rot_take(&mut sim, [at[0] + 1, at[1], at[2]], 1_000_000);
    assert_eq!(eaten, 1_000_000, "a scavenger can take from a far carcass");
    exact(&sim, "taken");
    // Nothing is owed after catching up, on either level.
    rot.catch_up(&mut sim, Clock::Local);
    exact(&sim, "caught up");
    let now = rot.ends[rot.steps.wrapping_sub(1) as u8 as usize];
    for (at, p) in &rot.patches { assert_eq!(rot.ends[p.last as usize], now, "{at:?} is owed time") }
}

/// Boxes built by hand on two levels: whole (every brick resident) and
/// sparse, with no generator.
#[test]
fn a_hand_built_box_on_two_levels_rots_the_same_too() {
    use fv_core::units::celsius;
    use fv_core::world::World;
    let t = celsius(18);
    let make = |sparse: bool, coarse: bool| {
        let mut w = World::new(48, 48, 32, 1, t);
        let (flesh, _) = subs::add_to_world(&mut w);
        for x in 0..48 { for y in 0..48 { for z in 0..6 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 250, t, &w.subs)) } } }
        for x in 23..26 { for y in 23..25 { for z in 6..8 { w.set(x, y, z, Cell::solid_of(flesh, 1000, 2_300, t, &w.subs)) } } }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let n = sim.world.bricks();
        // (Coarse bricks: all, or all but a far corner's.)
        let c: Vec<bool> = (0..n).map(|b| coarse && b != 0).collect();
        sim.enable_levels(Params { sparse, regrid_every: 0, ..Params::default() }, &c);
        let mut rot = Rot::new();
        rot.adopt_surface(&sim);
        (sim, rot)
    };
    let ok = |sim: &Sim, what: &str| { assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{what}: books"); assert_eq!(sim.first_impossible(), None, "{what}") };
    let at = [23, 23, 6];
    let mut runs = vec![("whole, fine", make(false, false)), ("whole, coarse", make(false, true)), ("sparse, coarse", make(true, true))];
    for (name, (sim, rot)) in runs.iter_mut() { ok(sim, name); rot.advance(sim, 12 * DAY_MS); ok(sim, name) }
    let first = state(&runs[0].1.0, &runs[0].1.1, at);
    for (name, (sim, rot)) in &runs[1..] { same(&first, &state(sim, rot, at), name) }
    // At every point of a coarse step, on both clocks, half the carcass
    // going to 10 cm and back to 40 cm.
    for (name, (sim, rot)) in runs.iter_mut().skip(1) {
        let g = sim.levels.as_ref().unwrap().slot_of(brick(at)).unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for i in 0..64 {
            if i % 8 == 0 {
                let mut lv = sim.levels.take().unwrap();
                let mut want = lv.is_coarse.clone();
                want[g] = !want[g];
                lv.set_coarse(&mut sim.world, &want);
                assert_eq!(lv.is_coarse[g], want[g], "{name}: switched");
                sim.levels = Some(lv);
                ok(sim, name);
            }
            sim.step();
            ok(sim, name);
            if i % 3 == 0 {
                seen.insert(sim.levels.as_ref().unwrap().sub);
                if i % 2 == 0 { rot.advance(sim, DAY_MS / 4) } else { for _ in 0..40 { rot.step(sim, 60_000, Clock::Local) } }
                ok(sim, name);
                rot.check(sim).unwrap();
            }
        }
        assert_eq!(seen.len(), 4, "every point of a coarse step");
    }
}

/// `Sim::edit_kept` as anyone may use it: writes through `get_mut` last
/// (at every point of a coarse step), a table that grows once a fire's
/// window exists, and a change to coarse air is refused, not lost.
#[test]
fn edits_to_coarse_bricks_by_reference_last_and_their_air_is_refused() {
    use fv_core::units::{celsius, Mass};
    use fv_core::world::World;
    let t = celsius(18);
    let make = || {
        let mut w = World::new(32, 32, 32, 1, t);
        for x in 0..32 { for y in 0..32 { for z in 0..6 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 250, t, &w.subs)) } } }
        let mut sim = Sim::new(w, Sky::afternoon());
        let c: Vec<bool> = (0..sim.world.bricks()).map(|b| b != 0).collect();
        sim.enable_levels(Params { regrid_every: 0, ..Params::default() }, &c);
        sim
    };
    let mut sim = make();
    let at = [20, 20, 5];
    let (mut points, mut moved) = (std::collections::BTreeSet::new(), 0);
    let some = 1_000_000 * CELL_VOLUME_ML / 1_000;
    for i in 0..24 {
        sim.step();
        if i % 3 == 0 {
            points.insert(sim.levels.as_ref().unwrap().sub);
            // A gram a litre from organic to mineral: mass stays, and its chemical
            // energy is booked as taken out by a command.
            sim.edit_kept(|w, books| {
                let e = w.subs[SOIL as usize].volatile_chemical;
                let c = w.get_mut(at[0], at[1], at[2]);
                c.solid[0].0 -= some;
                c.solid[2].0 += some;
                books.commands -= (Mass(some) * e).0 as i128;
            });
            moved += some;
        }
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "tick {i}");
    }
    assert_eq!(points.len(), 4, "every point of a coarse step");
    let soil = Cell::solid_of(SOIL, 1000, 250, t, &sim.world.subs);
    assert_eq!(sim.world.get(at[0], at[1], at[2]).solid[2].0 - soil.solid[2].0, moved, "every write lasted");

    let air = std::panic::catch_unwind(move || { let mut s = make(); s.edit_kept(|w, _| w.get_mut(20, 20, 8).gas[0].0 += 1) });
    assert!(air.is_err(), "a change to a coarse brick's air is refused");
    let (mut gen, _, at) = start(&[]);
    let away = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| gen.edit_kept(|w, _| { let mut c = *w.get(at[0], at[1], at[2]); c.gas[0].0 += 1; w.set(at[0], at[1], at[2], c) })));
    assert!(away.is_err(), "and to a brick's that holds none");
}

/// Flesh joining the table while a fire already has its window (the
/// sandbox's first death by a campfire): the window's box, used again,
/// learns of it.
#[test]
fn a_substance_added_while_a_fire_burns_reaches_the_fires_window() {
    use fv_core::sim::{Command, Scheduled};
    use fv_core::units::{celsius, joules};
    let f = fv_core::scene::campfire(32, 32);
    let mut sim = Sim::new(f.world, Sky::afternoon());
    let c = (0..sim.world.bricks()).map(|b| sim.world.brick_origin(b).2 >= 24).collect::<Vec<bool>>();
    sim.enable_levels(Params { regrid_every: 0, sparse: true, ..Params::default() }, &c);
    for t in 0..30 { for (i, &(x, y, z)) in f.torch.iter().enumerate() { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(2_000) } }) } }
    for _ in 0..40 { sim.step() }
    assert!(!sim.levels.as_ref().unwrap().windows.is_empty() && !sim.window_boxes.is_empty(), "the fire has a window");
    let (flesh, _) = subs::add_local(&mut sim.world.subs);
    let c = Cell::solid_of(flesh, 1000, 2_300, celsius(15), &sim.world.subs);
    let (x, y, z) = f.fire;
    let (gap, mass) = { sim.world.set(x + 5, y, z, c); (sim.energy_gap(), sim.mass_gap()) };
    for _ in 0..20 { sim.step() }
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (gap, mass, None));
}

/// The labelled gap: on the fast clock a far brick steps by turns with the
/// climate's air, a near one every step with its own, so they agree to
/// about 1 % (`on_the_fast_clock_…`), not bit for bit as on the slow clock.
#[test]
#[should_panic(expected = "far and near differ on the fast clock")] // fv-soak/known-gaps/
fn on_the_fast_clock_far_and_near_match_bit_for_bit() {
    let (_, at) = valley();
    let (mut near, mut rn, _) = start(&bricks(at));
    let (mut far, mut rf, _) = start(&[]);
    for _ in 0..1_280 { rn.step(&mut near, 60_000, Clock::Local); rf.step(&mut far, 60_000, Clock::Local) }
    // (Both still sound, so a crash or a broken book isn't taken for the gap.)
    exact(&near, "near");
    exact(&far, "far");
    assert!(state(&near, &rn, at) == state(&far, &rf, at), "far and near differ on the fast clock");
}

/// Each day of a skip has its own sun, on two levels as on one: one bright day of twelve
/// is the same however the skip is cut.
#[test]
fn each_day_has_its_own_sun_far_from_anyone() {
    let run = |bright: usize, by_day: bool| {
        let (mut sim, mut rot, _) = start(&[]);
        rot.weather_ahead((0..12).map(|d| fv_weather::Day { air_mc: 15_000, rel_humidity_permille: 700, global_j: if d == bright { 25_000_000 } else { 0 }, ..Default::default() }));
        if by_day { for _ in 0..12 { rot.advance(&mut sim, DAY_MS) } } else { rot.advance(&mut sim, 12 * DAY_MS) }
        exact(&sim, "sunny");
        rot.dried
    };
    let (once, days, none) = (run(0, false), run(0, true), run(99, false));
    eprintln!("water dried off in twelve days, the first bright: {once} µg in one go, {days} day by day; {none} with none bright");
    assert!((once - days).abs() * 1_000 <= days && once > none);
}

/// `adopt_surface` finds what looking at every cell finds, on a sparse
/// valley and a plain box, and brings only the ground it needs.
#[test]
fn adopt_surface_finds_all_thats_dead_and_only_its_ground() {
    let check = |sim: &Sim, what: &str| {
        let mut rot = Rot::new();
        rot.adopt_surface(sim);
        let w = &sim.world;
        let mut dead = 0;
        for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
            let at = [x, y, z];
            if w.get(x, y, z).substance != SOIL && Rot::dead_for_sure(sim, at) { dead += 1; assert!(rot.patches.contains_key(&at), "{what}: missed {at:?}") }
        }}}
        let soil = rot.patches.values().filter(|p| p.kind == Kind::Soil).count();
        eprintln!("{what}: {dead} dead cells, {soil} of soil");
        assert!(dead >= 12 && rot.patches.len() == dead + soil && soil > 0 && soil <= 5 * dead, "{what}");
        for (k, p) in rot.patches.iter().filter(|(_, p)| p.kind == Kind::Soil) {
            let _ = p;
            let near = (-1i64..=1).flat_map(|a| (-1i64..=1).map(move |b| (a, b))).any(|(a, b)| (1..4).any(|u| rot.patches.get(&[(k[0] as i64 + a) as usize, (k[1] as i64 + b) as usize, k[2] + u]).is_some_and(|q| q.kind != Kind::Soil)));
            assert!(near, "{what}: soil at {k:?} with nothing dead by it");
        }
    };
    let (sim, _) = { let (s, at) = valley(); let mut s = s; s.enable_levels_gen(Params::default(), &[]); (s, at) };
    check(&sim, "valley");
    let (sim, _, _) = start(&bricks(valley().1));
    check(&sim, "valley, part refined");
}

/// A generated valley on two levels, saved with rot half way and loaded:
/// it goes on to the bit, a carcass at 10 cm and one kept at 40 cm alike.
#[test]
fn rot_in_a_generated_valley_saved_and_loaded_goes_on_as_if_unbroken() {
    for fine in [vec![], bricks(valley().1)] {
        let run = |broken: bool| {
            let (mut sim, mut rot, at) = start(&fine);
            let mut seen = Vec::new();
            for days in [2, 6] {
                rot.advance(&mut sim, days * DAY_MS);
                if !fine.is_empty() { for _ in 0..40 { sim.step(); rot.after_tick(&mut sim) } }
                if broken {
                    save::put(&mut sim, &rot);
                    let bytes = fv_core::checkpoint::export(&sim);
                    sim = fv_core::checkpoint::import_with(&bytes, &subs::local());
                    rot = save::take(&mut sim).unwrap().unwrap();
                }
                exact(&sim, "loaded");
                rot.check(&sim).unwrap();
                seen.push((sim.hash(), (save::encode(&rot, &sim), rot.digest()), near(at).into_iter().map(|p| *sim.world.get(p[0], p[1], p[2])).collect::<Vec<_>>()));
            }
            seen
        };
        let (whole, broken) = (run(false), run(true));
        for (k, (a, b)) in whole.iter().zip(&broken).enumerate() {
            assert!(a.1 == b.1, "{} fine bricks, part {k}: rot", fine.len());
            assert!(a.2 == b.2, "{} fine bricks, part {k}: the cells near it", fine.len());
            assert_eq!(a.0, b.0, "{} fine bricks, part {k}: the whole state", fine.len());
        }
    }
}

/// A known gap, 24 December 2026: with nobody near, a body's ground is held
/// at 40 cm, with no air of its own in its cells, and there the engine dries
/// nothing. Only rot, where it runs, dries a body there.
#[test]
#[should_panic(expected = "a body far from anyone dries without rot")] // fv-soak/known-gaps/
fn a_body_in_ground_held_at_40_cm_dries_without_rot() {
    let (mut sim, at) = valley();
    sim.enable_levels_gen(Params::default(), &[]);
    let water = |sim: &Sim| near(at).into_iter().map(|p| *sim.world.get(p[0], p[1], p[2])).filter(|c| subs::is_tissue(&sim.world.subs, c.substance)).map(|c| c.water.0).sum::<i64>();
    let wet = water(&sim);
    assert!(wet > 0);
    for _ in 0..60 { sim.step() }
    exact(&sim, "three seconds on");
    assert!(water(&sim) < wet, "a body far from anyone dries without rot");
}
