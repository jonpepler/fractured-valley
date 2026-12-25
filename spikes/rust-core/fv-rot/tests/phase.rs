//! Rot run inside the engine's tick (fv-core's CPU phase slot) keeps the
//! books exact and rots exactly as rot run after each tick does.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;
use fv_rot::*;
use std::sync::{Arc, Mutex};

fn exact(sim: &Sim, rot: &Rot, what: &str) {
    assert_eq!(sim.energy_gap(), 0, "{what}: energy gap");
    assert_eq!(sim.mass_gap(), 0, "{what}: mass gap");
    assert!(sim.first_impossible().is_none(), "{what}: impossible store {:?}", sim.first_impossible());
    rot.check(sim).unwrap_or_else(|e| panic!("{what}: labels: {e}"));
}

/// Soil, leaf litter on it, a wet log, and a small carcass.
fn ground(t: Temperature) -> Sim {
    let mut w = World::new(8, 8, 8, 1, t);
    let (flesh, _) = fv_rot::subs::add_local(&mut w.subs);
    let soil = Cell::solid_of(SOIL, 1000, 250, t, &w.subs);
    let leaves = Cell::solid_of(LEAVES, 1000, 1500, t, &w.subs);
    let wood = Cell::solid_of(WOOD, 1000, 600, t, &w.subs);
    for y in 0..8 { for x in 0..8 {
        for z in 0..3 { w.set(x, y, z, soil) }
        w.set(x, y, 3, leaves);
    }}
    for x in 2..6 { w.set(x, 4, 4, wood) }
    w.set(5, 1, 4, Cell::solid_of(flesh, 600, 2_300, t, &w.subs));
    // The top of it mostly gone, so it slumps into the cell below.
    w.set(5, 1, 5, Cell::solid_of(flesh, 300, 2_300, t, &w.subs));
    Sim::new(w, Sky::NIGHT)
}

fn fresh(t: Temperature) -> (Sim, Rot) {
    let sim = ground(t);
    let mut rot = Rot::new();
    rot.set_covered([]);
    rot.params.every = 100;
    rot.adopt_all(&sim);
    for x in 2..6 { assert!(rot.adopt(&sim, [x, 4, 4])) }
    // The carcass at its bloom, so it ferments and slumps within the run.
    for p in rot.patches.values_mut() { if p.kind == Kind::Flesh { p.load = fv_rot::spoil::FLESH.max as i16 } }
    (sim, rot)
}

#[test]
fn rot_in_the_engines_tick_is_booked_exactly_and_matches_rot_after_it() {
    // Not a multiple of the cadence, so an off-by-one tick would show.
    let ticks = 4_050;
    let (mut a, mut after) = fresh(celsius(22));
    for tick in 0..ticks {
        a.step();
        after.after_tick(&mut a);
        if tick % 250 == 249 { after.set_live_volatile([0, 0, 2], 1_000_000, &a) }
    }
    exact(&a, &after, "after each tick");

    let (mut b, rot) = fresh(celsius(22));
    let rot: Shared = Arc::new(Mutex::new(rot));
    Rot::install(&mut b, rot.clone());
    let mut rebuilt = 0;
    for tick in 0..ticks {
        b.bodies.dirty = false;
        b.step();
        if b.bodies.dirty { rebuilt += 1 }
        if tick % 250 == 249 {
            let mut r = rot.lock().unwrap();
            exact(&b, &r, &format!("in the tick, tick {tick}"));
            // Between ticks the handle is the caller's: say some soil holds roots.
            r.set_live_volatile([0, 0, 2], 1_000_000, &b);
        }
    }
    let inside = rot.lock().unwrap();
    eprintln!("slumps: after {} inside {}; ticks with bodies dirty {rebuilt}", after.settled, inside.settled);
    assert!(rebuilt > 0, "a slump told the engine to rebuild its bodies");
    let (ra, rb) = (after.sums().respired, inside.sums().respired);
    eprintln!("respired: after each tick {ra} µg, inside the tick {rb} µg; refused {} / {}", after.refused, inside.refused);
    assert!(ra > 0 && rb > 0, "something rotted");
    assert_eq!(inside.refused, 0);
    assert_eq!(inside.steps, after.steps, "same cadence");
    assert!(inside.settled > 0, "the carcass slumped");
    assert_eq!(inside.live([0, 0, 2]), 1_000_000);
    assert_eq!(ra, rb, "the two ways rot exactly alike");
}

#[test]
fn the_slot_is_off_until_rot_is_installed() {
    let (mut sim, _) = fresh(celsius(22));
    assert!(sim.cpu_phase.is_none());
    let e0 = sim.world.get(3, 3, 3).solid;
    for _ in 0..300 { sim.step() }
    assert_eq!(sim.world.get(3, 3, 3).solid[fv_core::cell::VOLATILE], e0[fv_core::cell::VOLATILE], "nothing rots without rot");
}

#[test]
fn quiet_patches_stepping_less_often_rot_the_same() {
    // Rot inside the engine's tick, every patch every step against quiet
    // patches only every few steps: books exact, and the same decay within
    // the coins' noise (a few mg over a few minutes: ~5 % is two sigma; the
    // year-long test in equivalence.rs holds it to 0.5 %).
    let run = |lazy_max: u64| {
        let (mut sim, mut rot) = fresh(celsius(22));
        rot.params.lazy_max = lazy_max;
        let rot: Shared = Arc::new(Mutex::new(rot));
        Rot::install(&mut sim, rot.clone());
        for _ in 0..4_050 { sim.step() }
        let mut r = rot.lock().unwrap();
        // Quiet patches still owe up to 31 steps: bring them up to now.
        r.catch_up(&mut sim, fv_rot::book::Clock::Local);
        exact(&sim, &r, &format!("lazy_max {lazy_max}"));
        let quiet: i64 = [Kind::Litter, Kind::Soil, Kind::Wood].iter().map(|&k| r.respired[k as usize]).sum();
        quiet
    };
    let (every, lazy) = (run(1), run(32));
    eprintln!("quiet patches respired: every step {every} µg, lazily {lazy} µg");
    assert!(every > 0);
    assert!((lazy - every).abs() * 100 <= every * 6, "within the coins' noise");
}
