//! Background mortality happens at the stated rate: once a year, a chance
//! of 4.6 / max_age (1 % of trees reach their maximum age).
//!
//! Tolerances are fixed in advance: ±4 binomial standard deviations.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::rng::hash;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::world::World;
use fv_plants::flora::Flora;
use fv_plants::species::*;
use fv_plants::tree::{background_death, Death};

/// `n` trees of `sp` for `years` years, by the draw itself: deaths seen, and
/// tree-years at risk.
fn cohort(sp: &Species, n: u32, years: u16, salt: u64) -> (u64, u64) {
    let (mut deaths, mut at_risk) = (0, 0);
    for id in 0..n {
        let seed = hash(salt, id as u64, (id % 64) as u64, (id / 64) as u64);
        for year in 1..=years {
            at_risk += 1;
            if background_death(seed, id, year, sp) { deaths += 1; break }
        }
    }
    (deaths, at_risk)
}

#[test]
fn background_deaths_match_the_stated_yearly_rate() {
    // 50 years, 4 000 trees a species: the share dead after 50 years and
    // the yearly rate per tree-year at risk, each within 4 σ.
    let (n, years) = (4_000u32, 50u16);
    for (k, sp) in SPECIES.iter().enumerate() {
        let p = 4.6 / sp.max_age as f64;
        let (deaths, at_risk) = cohort(sp, n, years, 0x5eed + k as u64);
        let expect_dead = 1.0 - (1.0 - p).powi(years as i32);
        let sd = (n as f64 * expect_dead * (1.0 - expect_dead)).sqrt();
        let rate = deaths as f64 / at_risk as f64;
        let rate_sd = (p * (1.0 - p) / at_risk as f64).sqrt();
        eprintln!("{}: {deaths} of {n} dead in {years} y (expected {:.0} ± {sd:.0}); rate {:.4}/y (stated {p:.4} ± {rate_sd:.4})",
                  sp.name, expect_dead * n as f64, rate);
        assert!((deaths as f64 - expect_dead * n as f64).abs() <= 4.0 * sd, "{}: {deaths} dead, expected {:.0} ± 4×{sd:.0}", sp.name, expect_dead * n as f64);
        assert!((rate - p).abs() <= 4.0 * rate_sd, "{}: rate {rate:.4}, stated {p:.4}", sp.name);
    }
}

/// A flat world: 2 cells of stone, 4 of moist soil, air above.
fn flat(n: usize, nz: usize) -> Sim {
    let mut w = World::new(n, n, nz, 11, celsius(12));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1_000, 2, celsius(12), &subs);
    let soil = Cell::solid_of(SOIL, 1_000, 150, celsius(12), &subs);
    for y in 0..w.ny { for x in 0..w.nx {
        for z in 0..2 { w.set(x, y, z, stone) }
        for z in 2..6 { w.set(x, y, z, soil) }
    }}
    Sim::new(w, Sky::afternoon())
}

#[test]
fn growing_trees_draw_once_a_year_however_the_days_are_chunked() {
    // Trees grown on the growth clock in uneven chunks (1 day to over a
    // year): each turns its year exactly once a year, and dies of
    // background mortality exactly when the draw says.
    let mut sim = flat(32, 48);
    let mut flora = Flora::new(&sim, 13, 100);
    flora.step_days = 5;
    flora.tree_light_every = 60;
    flora.light_ticks = 4;
    for (i, s) in [OAK, BIRCH, HAZEL, HAZEL, BIRCH, HAZEL].into_iter().enumerate() {
        flora.plant_tree(&mut sim, 5 + 10 * (i % 3), 6 + 16 * (i / 3), s).expect("planted");
    }
    let chunks = [1u32, 7, 30, 3, 200, 124, 365, 13, 400, 52, 365, 365, 1, 89];
    for d in chunks { flora.grow_days(&mut sim, d) }
    let days: u64 = chunks.iter().map(|&d| d as u64).sum();
    assert_eq!(flora.day, days);
    // 1 January crossings since day-of-year 100.
    let new_years = ((100 + days) / 365) as u16;
    assert_eq!(sim.energy_gap(), 0);
    assert_eq!(sim.mass_gap(), 0);
    for t in &flora.trees {
        // The year the draw first says die (none: past the run).
        let due = (1..=new_years).find(|&y| background_death(t.seed, t.id, y, t.species()));
        eprintln!("{} {}: year {}, alive {}, {:?}, draw says die in year {due:?}", t.species().name, t.id, t.year, t.alive, t.death);
        match t.death {
            None => { assert_eq!(t.year, new_years, "a living tree turns its year once a year"); assert!(due.is_none()) }
            Some(Death::Background) => assert_eq!(Some(t.year), due, "dies the year the draw says, no sooner"),
            Some(Death::Starvation) => assert!(due.is_none_or(|y| y > t.year)),
        }
    }
}
