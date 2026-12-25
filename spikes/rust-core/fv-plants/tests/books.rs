//! The growth clock keeps the engine's books exact.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::valley;
use fv_core::sim::Sim;
use fv_core::substance::GRASS;
use fv_core::units::celsius;
use fv_core::world::World;
use fv_plants::flora::Flora;

fn exact(sim: &Sim, what: &str) {
    assert_eq!(sim.energy_gap(), 0, "{what}: energy gap");
    assert_eq!(sim.mass_gap(), 0, "{what}: mass gap");
    assert!(sim.first_impossible().is_none(), "{what}: impossible store {:?}", sim.first_impossible());
}

/// Thins every grass cell to an end-of-March meadow: 68 g/m² of live grass,
/// as harvested at Beacon Hill, a chalk grassland at 50.9° N, on 30 March
/// 1972 (Williamson & Pitman 2014, NPP Grassland: Beacon Hill, U.K.,
/// 1972–1973, doi:10.3334/ORNLDAAC/204). The scene's own sward is full to
/// the cell, more than a meadow this dry can keep.
fn spring_sward(w: &mut World) {
    let subs = w.subs.clone();
    let t = celsius(8);
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
        if w.get(x, y, z).substance != GRASS { continue }
        // 68 g/m² on a 10 cm cell is 680 mg, 136 ‰ of a full cell (5 g).
        w.set(x, y, z, Cell::solid_of(GRASS, 136, fv_plants::grass::LIVE_MOISTURE, t, &subs));
    }}}
}

#[test]
fn a_year_of_grass_is_booked_exactly() {
    let mut v = valley(7, 24, 24, 1_200);
    spring_sward(&mut v.world);
    let mut sim = Sim::new(v.world, Sky::afternoon());
    exact(&sim, "start");
    let mut flora = Flora::new(&sim, 7, 89);
    let spring = flora.live_grass_mass(&sim);
    let m0 = flora.grass_mass(&sim);
    let mut summer = 0;
    for month in 0..12 {
        flora.grow_days(&mut sim, 30);
        exact(&sim, &format!("month {month}"));
        eprintln!("month {month}: grass {} g, live {} g", flora.grass_mass(&sim) / 1_000_000, flora.live_grass_mass(&sim) / 1_000_000);
        if month == 3 { summer = flora.live_grass_mass(&sim) }
    }
    let m1 = flora.grass_mass(&sim);
    eprintln!("grass: start {} g, a year on {} g; stored {} kJ; undone {}", m0 / 1_000_000, m1 / 1_000_000, flora.tally.stored / 1_000_000_000, flora.tally.undone);
    assert!(summer > spring, "live grass grows from spring to summer");
    assert!(flora.tally.stored > 0);
}

/// The same from the scene's own sward, full to the cell: it has no room to
/// grow, so only the books are asked for.
#[test]
fn a_year_of_brimful_grass_is_booked_exactly() {
    let v = valley(7, 24, 24, 1_200);
    let mut sim = Sim::new(v.world, Sky::afternoon());
    let mut flora = Flora::new(&sim, 7, 60);
    for month in 0..12 {
        flora.grow_days(&mut sim, 30);
        exact(&sim, &format!("month {month}"));
    }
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
