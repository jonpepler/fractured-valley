//! Population gates that two valleys to March 1964 failed. Each runs the gate valley to its second late winter, about 40 minutes, so they are ignored:
//! `cargo test --release --test population_gates -- --ignored --nocapture`.

use fv_wildlife::{brain::MindBrain, climate::Winter, drivers::gate_valley, measure::{biomass, biomass_before, Areas, CENSUS_DOY, FOX_PREY_RATIO, GATES}, sim::Sim, species::*, units::*};
use std::sync::OnceLock;

/// Seed 5 on the census day of 1963, after the great winter.
struct Valley { ratio: f64, before: f64, founders: f64, pairs: f64 }

fn pairs_km2(s: &Sim) -> f64 {
    let n = s.animals.iter().filter(|a| a.sp == TIT_I && a.mature(s.tick)).count();
    n as f64 / 2. / Areas::of(s).habitat_km2[TIT_I as usize]
}

fn valley() -> &'static Valley {
    static V: OnceLock<Valley> = OnceLock::new();
    V.get_or_init(|| {
        let (mut s, mut b) = gate_valley(5, 200, Winter::Lyneham, MindBrain::new());
        let founders = pairs_km2(&s);
        while s.day() < YEAR_D + CENSUS_DOY { s.step(&mut b); }
        let of = |(fox, prey): (f64, f64)| fox / prey;
        Valley { ratio: of(biomass(&s)), before: of(biomass_before(&s)), founders, pairs: pairs_km2(&s) }
    })
}

/// Known gap, expected to fail (`fv-soak/known-gaps/wo26-wildlife.tsv`): foxes weigh about 0.9 % of what their prey does, within three times
/// (`measure::FOX_PREY_RATIO`). Seed 5 has 5.1 % here; 7.1 % by the sum of before 27 December 2026, which left out rabbits.
#[test]
#[ignore = "about 40 minutes: a valley to its second late winter"]
#[should_panic(expected = "foxes are too heavy for their prey")]
fn foxes_weigh_no_more_than_their_prey_can_feed() {
    let v = valley();
    println!("foxes against their prey: {:.4}; as summed until 27 December 2026, {:.4}", v.ratio, v.before);
    assert!(v.ratio >= FOX_PREY_RATIO / 3., "there are hardly any foxes: {:.4}", v.ratio);
    assert!(v.ratio <= FOX_PREY_RATIO * 3., "foxes are too heavy for their prey: {:.4}, not {:.4} at the most", v.ratio, FOX_PREY_RATIO * 3.);
}

/// Known gap, expected to fail (`fv-soak/known-gaps/wo26-wildlife.tsv`): 50 to 300 pairs of great tits a km2 of wood and scrub. Seed 5's
/// fall from 41 pairs to 17 in fourteen months; and the founders are put in below the gate to begin with.
#[test]
#[ignore = "about 40 minutes: a valley to its second late winter"]
#[should_panic(expected = "too few great tits")]
fn great_tits_are_as_many_as_in_real_woods() {
    let v = valley();
    println!("great tits: {:.0} pairs a km2 of wood at the start, {:.0} in their second late winter", v.founders, v.pairs);
    assert!(v.pairs > 0., "the great tits died out");
    assert!(v.pairs >= GATES[TIT_I as usize].density.0, "too few great tits: {:.0} pairs a km2", v.pairs);
}
