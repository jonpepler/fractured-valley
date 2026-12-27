//! Population gates that two valleys to March 1964 failed. Each runs the gate valley to its second late winter, about 40 minutes, so they are ignored:
//! `cargo test --release --test population_gates -- --ignored --nocapture`.

use fv_wildlife::{brain::MindBrain, climate::Winter, drivers::gate_valley, measure::{biomass, Areas, CENSUS_DOY, FOX_PREY_RATIO, GATES}, sim::Sim, species::*, units::*};
use std::sync::OnceLock;

/// Seed 5 on the census day of 1963, after the great winter.
struct Valley { fox: f64, prey: f64, rabbits: f64, fox_weighed: f64, prey_weighed: f64, founders: f64, pairs: f64 }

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
        let (fox, prey) = biomass(&s);
        // (Four grams alive for each of dry matter, as `biomass` has it for voles.)
        let rabbits = s.valley.tiles.iter().map(|t| t.rabbits).sum::<i64>() as f64 * 4. / MG as f64;
        // What `live_g` says too much: it weighs fat as if it were wet lean.
        let over = |f: &dyn Fn(&fv_wildlife::body::Animal) -> bool| s.animals.iter().filter(|a| f(a)).map(|a| (a.live_g() - a.weight_g()) as f64).sum::<f64>();
        let fox_weighed = fox - over(&|a| a.sp == FOX_I);
        let prey_weighed = prey - over(&|a| a.sp == HARE_I || a.sp == ROE_I && !a.mature(s.tick));
        Valley { fox, prey, rabbits, fox_weighed, prey_weighed, founders, pairs: pairs_km2(&s) }
    })
}

/// Known gap, expected to fail (`fv-soak/known-gaps/wo26-wildlife.tsv`): foxes weigh about 0.9 % of what their prey does, within three times
/// (Carbone & Gittleman 2002 [V, abstract]). The gate report's sum leaves out rabbits, their main prey beside voles, and weighs fat as
/// wet lean; here rabbits count and both are weighed right, and foxes are still too heavy.
#[test]
#[ignore = "about 40 minutes: a valley to its second late winter"]
#[should_panic(expected = "foxes are too heavy for their prey")]
fn foxes_weigh_no_more_than_their_prey_can_feed() {
    let v = valley();
    let fair = v.fox_weighed / (v.prey_weighed + v.rabbits);
    println!("foxes {:.0} kg, prey {:.0} kg and rabbits {:.0} kg: {:.4} as the gate report has it, {:.4} with rabbits, {:.4} weighed right too",
        v.fox / 1000., v.prey / 1000., v.rabbits / 1000., v.fox / v.prey, v.fox / (v.prey + v.rabbits), fair);
    assert!(fair >= FOX_PREY_RATIO / 3., "there are hardly any foxes: {fair:.4}");
    assert!(fair <= FOX_PREY_RATIO * 3., "foxes are too heavy for their prey: {fair:.4}, not {:.4} at the most", FOX_PREY_RATIO * 3.);
}

/// Known gap, expected to fail (`fv-soak/known-gaps/wo26-wildlife.tsv`): 50 to 300 pairs of great tits a km2 of wood and scrub. The founders
/// are put in below that, so the first question is whether they would hold it if they started there.
#[test]
#[ignore = "about 40 minutes: a valley to its second late winter"]
#[should_panic(expected = "too few great tits")]
fn great_tits_are_as_many_as_in_real_woods() {
    let v = valley();
    println!("great tits: {:.0} pairs a km2 of wood at the start, {:.0} in their second late winter", v.founders, v.pairs);
    assert!(v.pairs > 0., "the great tits died out");
    assert!(v.pairs >= GATES[TIT_I as usize].density.0, "too few great tits: {:.0} pairs a km2", v.pairs);
}
