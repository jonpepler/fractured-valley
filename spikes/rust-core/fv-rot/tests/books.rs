//! Rot keeps the engine's books exact, on both clocks, and its labels stay
//! a partition of the matter they describe.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
#[allow(unused_imports)]
use fv_core::substance::Gas;
use fv_core::units::*;
use fv_core::world::World;
use fv_rot::kin::DAY_MS;
use fv_rot::*;

fn exact(sim: &Sim, rot: &Rot, what: &str) {
    assert_eq!(sim.energy_gap(), 0, "{what}: energy gap");
    assert_eq!(sim.mass_gap(), 0, "{what}: mass gap");
    assert!(sim.first_impossible().is_none(), "{what}: impossible store {:?}", sim.first_impossible());
    rot.check(sim).unwrap_or_else(|e| panic!("{what}: labels: {e}"));
}

/// A patch of ground: soil, a layer of leaf litter on it, and a wet log.
pub fn forest_floor(t: Temperature) -> Sim {
    let mut w = World::new(8, 8, 8, 1, t);
    let soil = Cell::solid_of(SOIL, 1000, 250, t, &w.subs);
    let leaves = Cell::solid_of(LEAVES, 1000, 1500, t, &w.subs);
    let wood = Cell::solid_of(WOOD, 1000, 600, t, &w.subs);
    for y in 0..8 { for x in 0..8 {
        for z in 0..3 { w.set(x, y, z, soil) }
        w.set(x, y, 3, leaves);
    }}
    for x in 2..6 { w.set(x, 4, 4, wood) }
    Sim::new(w, Sky::NIGHT)
}

#[test]
fn the_fast_clock_is_booked_exactly_every_step() {
    let mut sim = forest_floor(celsius(20));
    let mut rot = Rot::new();
    rot.params.every = 100;
    let n = rot.adopt_all(&sim);
    for x in 2..6 { assert!(rot.adopt(&sim, [x, 4, 4]), "the log is dead wood") }
    assert!(n > 200, "adopted {n}");
    exact(&sim, &rot, "start");
    for tick in 0..3_000 {
        sim.step();
        rot.after_tick(&mut sim);
        if tick % 100 == 99 { exact(&sim, &rot, &format!("tick {tick}")) }
    }
    assert_eq!(rot.refused, 0);
    assert!(rot.sums().respired > 0, "something rotted");
}

#[test]
fn years_on_the_slow_clock_are_booked_exactly() {
    let mut sim = forest_floor(celsius(20));
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    for x in 2..6 { rot.adopt(&sim, [x, 4, 4]); }
    let litter0: i128 = rot.patches.values().filter(|p| p.kind == Kind::Litter).map(|p| p.organic() as i128).sum();
    for month in 0..36 {
        rot.advance(&mut sim, 30 * DAY_MS);
        exact(&sim, &rot, &format!("month {month}"));
    }
    assert_eq!(rot.refused, 0);
    let s = rot.sums();
    eprintln!("after 3 years: {s:?}, humified cells {}", rot.humified);
    let litter1: i128 = rot.patches.values().filter(|p| p.kind == Kind::Litter).map(|p| p.organic() as i128).sum();
    assert!(litter1 < litter0, "litter decays");
    // And the world still ticks exactly afterwards.
    for _ in 0..20 { sim.step(); rot.after_tick(&mut sim) }
    exact(&sim, &rot, "ticked after");
}

#[test]
fn a_spoiled_carcass_ferments_inside_and_books_every_step() {
    let t = celsius(25);
    let mut w = World::new(8, 8, 8, 1, t);
    let (flesh, _) = fv_rot::subs::add_local(&mut w.subs);
    let soil = Cell::solid_of(SOIL, 1000, 250, t, &w.subs);
    for y in 0..8 { for x in 0..8 { for z in 0..2 { w.set(x, y, z, soil) } } }
    for x in 3..5 { for y in 3..5 { w.set(x, y, 2, Cell::solid_of(flesh, 1000, 2_300, t, &w.subs)) } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.params.every = 100;
    rot.adopt_all(&sim);
    // Skip the days before the bloom: spoilage organisms at their peak.
    for p in rot.patches.values_mut() { if p.kind == Kind::Flesh { p.load = fv_rot::spoil::FLESH.max as i16 } }
    let fuel0: i64 = (3..5).flat_map(|x| (3..5).map(move |y| (x, y))).map(|(x, y)| sim.world.get(x, y, 2).gas[Gas::Fuel as usize].0).sum();
    for tick in 0..6_000 {
        sim.step();
        rot.after_tick(&mut sim);
        if tick % 100 == 99 { exact(&sim, &rot, &format!("tick {tick}")) }
    }
    assert_eq!(rot.refused, 0);
    let fermented = rot.fermented[Kind::Flesh as usize];
    let respired = rot.respired[Kind::Flesh as usize];
    eprintln!("carcass, 5 sim-minutes: respired {respired} µg, of which fermented {fermented} µg (fuel gas in cells at start {fuel0})");
    assert!(fermented > 0, "a carcass short of O₂ ferments");
}

#[test]
fn a_year_on_the_slow_clock_with_a_carcass_drying_and_giving_off_ammonia_is_exact() {
    // Every slow-clock exchange at once, every day for 365 days: litter and
    // a log rotting, a carcass rotting, slumping, drying (its water and the
    // heat it carries leave to the air at large, which supplies the latent
    // heat) and giving off ammonia, purge and N into the soil.
    let t = celsius(20);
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
    // A carcass two cells high on the litter.
    for x in 5..7 { for y in 1..3 { for z in 4..6 { w.set(x, y, z, Cell::solid_of(flesh, 1000, 2_300, t, &w.subs)) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    for x in 2..6 { rot.adopt(&sim, [x, 4, 4]); }
    exact(&sim, &rot, "start");
    for day in 0..365 {
        rot.advance(&mut sim, DAY_MS);
        exact(&sim, &rot, &format!("day {day}"));
    }
    eprintln!("a year: dried {} g, ammonia {} mg N, slumped {}, refused {}", rot.dried / 1_000_000, rot.volatilised / 1_000, rot.settled, rot.refused);
    assert!(rot.dried > 0 && rot.volatilised > 0 && rot.settled > 0);
}
