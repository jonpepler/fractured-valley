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

/// Soil loses the same in minute steps as in ten-minute ones, to 0.1 %, when only a
/// microgram or two rots in a step: the mean of 16 patches over 91 days, which chance
/// moves by 0.01 %. (Humus once went short of char in such steps: 0.14 % less rotted.)
#[test]
fn soil_rots_the_same_in_the_shortest_steps() {
    let t = celsius(15);
    let lost = |minutes: i64| {
        let mut w = World::new(8, 8, 4, 1, t);
        for i in 0..16 {
            w.set(i / 4 * 2, i % 4 * 2, 0, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
            w.set(i / 4 * 2, i % 4 * 2, 1, Cell::solid_of(LEAVES, 1000, 1500, t, &w.subs));
        }
        let soil = |w: &World| (0..16).map(|i| w.get(i / 4 * 2, i % 4 * 2, 0).solid[fv_core::cell::VOLATILE].0).sum::<i64>();
        let had = soil(&w);
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt_all(&sim);
        for _ in 0..91 * 24 * 60 / minutes { rot.step(&mut sim, minutes * 60_000, Clock::Climate) }
        had - soil(&sim.world)
    };
    let (one, ten) = (lost(1), lost(10));
    let r = one as f64 / ten as f64;
    eprintln!("soil lost in minute steps {one}, in ten-minute steps {ten} (ratio {r:.5})");
    assert!((r - 1.0).abs() < 0.001, "{r:.5}");
}

#[test]
fn step_size_doesnt_change_how_fast_litter_rots() {
    // Fixed steps of 4 and 32 minutes and a day give the same year within
    // 0.5 %: no split may be floored (a floored N split once cost +1.9 %
    // at 32-minute steps, in the N-limited months).
    let year = |minutes: i64| {
        let mut sim = floor(celsius(15));
        let mut rot = Rot::new();
        rot.params.lazy_max = 1;
        rot.adopt_all(&sim);
        for _ in 0..365 * 24 * 60 / minutes { rot.step(&mut sim, 60_000 * minutes, Clock::Climate) }
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.mass_gap(), 0);
        let s = floor(celsius(15));
        s.world.get(1, 1, 1).solid[0].0 - sim.world.get(1, 1, 1).solid[0].0
    };
    let day = year(1_440);
    for m in [4, 32] {
        let r = year(m) as f64 / day as f64;
        eprintln!("{m}-minute steps: litter lost {:.4} of the daily steps'", r);
        assert!((r - 1.0).abs() < 0.005, "{m}-minute steps");
    }
}

#[test]
fn quiet_patches_stepping_every_32_minutes_rot_as_if_every_minute() {
    // Lazy stepping (quiet patches take turns, each catching up the time it
    // is owed) against every patch every minute, over a year: 0.5 %.
    let year = |lazy_max: u64| {
        let mut sim = floor(celsius(15));
        let mut rot = Rot::new();
        rot.params.lazy_max = lazy_max;
        rot.params.lazy_on_slow_clock = true;
        rot.adopt_all(&sim);
        for _ in 0..365 * 24 * 60 { rot.step(&mut sim, 60_000, Clock::Climate) }
        rot.catch_up(&mut sim, Clock::Climate);
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.mass_gap(), 0);
        rot.check(&sim).unwrap();
        let s = floor(celsius(15));
        let lost = |z| s.world.get(1, 1, z).solid[0].0 - sim.world.get(1, 1, z).solid[0].0;
        (lost(1), lost(0))
    };
    let (every, lazy) = (year(1), year(32));
    for (what, a, b) in [("litter", every.0, lazy.0), ("soil", every.1, lazy.1)] {
        let r = b as f64 / a as f64;
        eprintln!("{what} lost: every minute {a}, lazily {b} (ratio {r:.4})");
        assert!((r - 1.0).abs() < 0.005, "{what}");
    }
}

/// Soil with nothing dead on it takes a skip in fortnights: over a year it
/// comes to within 1 % of what days give, and it owes nothing after a skip.
#[test]
fn lone_soil_skips_in_fortnights_as_if_by_the_day() {
    use fv_core::substance::SOIL;
    let run = |by_day: bool| {
        let t = celsius(12);
        let mut w = World::new(4, 4, 4, 1, t);
        for x in 0..4 { for y in 0..4 { w.set(x, y, 0, Cell::solid_of(SOIL, 1000, 200, t, &w.subs)) } }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt_all(&sim);
        // Fresh roots in half of it, which go faster than humus.
        rot.set_covered([]);
        for x in 0..2 { for y in 0..4 { rot.set_live_volatile([x, y, 0], 4_000_000, &sim) } }
        for x in 0..2 { for y in 0..4 { rot.set_live_volatile([x, y, 0], 0, &sim) } }
        if by_day { for _ in 0..364 { rot.step(&mut sim, DAY_MS, book::Clock::Climate) } } else { for _ in 0..4 { rot.advance(&mut sim, 91 * DAY_MS) } }
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
        rot.check(&sim).unwrap();
        let now = rot.ends[rot.steps.wrapping_sub(1) as u8 as usize];
        for (at, p) in &rot.patches { assert_eq!(rot.ends[p.last as usize], now, "{at:?} owes time") }
        let n: i64 = rot.patches.keys().map(|&a| rot.soil_n(a)).sum();
        (rot.respired.iter().sum::<i64>(), n)
    };
    let (a, b) = (run(true), run(false));
    eprintln!("a year of lone soil, by the day and by fortnights: respired {} and {} µg, mineral N {} and {}", a.0, b.0, a.1, b.1);
    assert!((a.0 - b.0).abs() * 100 <= a.0 && (a.1 - b.1).abs() * 100 <= a.1, "within 1 %");
}
