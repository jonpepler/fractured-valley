//! The slow clock (day-sized steps) and the fast clock (minute steps) give
//! the same rot: mass loss and CO₂ within 2 % over a season and a year, for
//! leaf litter and soil (lead's gate on the budget, 22 Dec 08:55). Both are
//! booked to the climate here so that step size is the only difference;
//! the fast clock's local gas exchange is the engine's own business.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;
use fv_rot::book::Clock;
use fv_rot::kin::DAY_MS;
use fv_rot::*;

fn floor(t: Temperature) -> Sim {
    let mut w = World::new(4, 4, 4, 1, t);
    w.set(1, 1, 0, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
    w.set(1, 1, 1, Cell::solid_of(LEAVES, 1000, 1500, t, &w.subs));
    Sim::new(w, Sky::NIGHT)
}

/// Organic matter left in litter and soil, and CO₂ given off, after `days`.
fn run(days: i64, minute_steps: bool) -> (i64, i64, i128) {
    let mut sim = floor(celsius(15));
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    if minute_steps {
        for _ in 0..days * 24 * 60 { rot.step(&mut sim, 60_000, Clock::Climate) }
    } else {
        rot.advance(&mut sim, days * DAY_MS);
    }
    assert_eq!(sim.energy_gap(), 0);
    assert_eq!(sim.mass_gap(), 0);
    rot.check(&sim).unwrap();
    let vol = |z| sim.world.get(1, 1, z).solid[fv_core::cell::VOLATILE].0;
    (vol(1), vol(0), sim.books.climate_gas[Gas::CarbonDioxide as usize])
}

fn close(a: i64, b: i64, what: &str) {
    let r = a as f64 / b as f64;
    eprintln!("{what}: minute {a}, slow {b} (ratio {r:.4})");
    assert!((r - 1.0).abs() < 0.02, "{what}");
}

#[test]
fn the_slow_clock_matches_minute_steps_over_a_season_and_a_year() {
    for days in [91, 365] {
        let (lf, sf, cf) = run(days, true);
        let (ls, ss, cs) = run(days, false);
        let (l0, s0, _) = { let s = floor(celsius(15)); (s.world.get(1, 1, 1).solid[0].0, s.world.get(1, 1, 0).solid[0].0, 0) };
        close(l0 - lf, l0 - ls, &format!("{days} d: litter lost"));
        close(s0 - sf, s0 - ss, &format!("{days} d: soil lost"));
        close(cf as i64, cs as i64, &format!("{days} d: CO₂ given off"));
    }
}
