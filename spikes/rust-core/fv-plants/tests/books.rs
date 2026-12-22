//! The growth clock keeps the engine's books exact.

use fv_core::rad::Sky;
use fv_core::scene::valley;
use fv_core::sim::Sim;
use fv_plants::flora::Flora;

fn exact(sim: &Sim, what: &str) {
    assert_eq!(sim.energy_gap(), 0, "{what}: energy gap");
    assert_eq!(sim.mass_gap(), 0, "{what}: mass gap");
    assert!(sim.first_impossible().is_none(), "{what}: impossible store {:?}", sim.first_impossible());
}

#[test]
fn a_year_of_grass_is_booked_exactly() {
    let v = valley(7, 24, 24, 1_200);
    let mut sim = Sim::new(v.world, Sky::afternoon());
    exact(&sim, "start");
    let mut flora = Flora::new(&sim, 7, 60);
    let m0 = flora.grass_mass(&sim);
    let (mut spring, mut summer) = (0, 0);
    for month in 0..12 {
        flora.grow_days(&mut sim, 30);
        exact(&sim, &format!("month {month}"));
        eprintln!("month {month}: grass {} g, live {} g", flora.grass_mass(&sim) / 1_000_000, flora.live_grass_mass(&sim) / 1_000_000);
        if month == 0 { spring = flora.live_grass_mass(&sim) }
        if month == 3 { summer = flora.live_grass_mass(&sim) }
    }
    let m1 = flora.grass_mass(&sim);
    eprintln!("grass: start {} g, a year on {} g; stored {} kJ; undone {}", m0 / 1_000_000, m1 / 1_000_000, flora.tally.stored / 1_000_000_000, flora.tally.undone);
    assert!(summer > spring, "live grass grows from spring to summer");
    assert!(flora.tally.stored > 0);
}

#[test]
fn a_ticking_world_after_growth_stays_exact() {
    let v = valley(3, 16, 24, 1_200);
    let mut sim = Sim::new(v.world, Sky::afternoon());
    let mut flora = Flora::new(&sim, 3, 120);
    flora.grow_days(&mut sim, 40);
    exact(&sim, "grown");
    for _ in 0..20 { sim.step() }
    exact(&sim, "ticked");
}
