//! `germs22` calibration check (WO22): the mean load per exposure, by route and kind of place, of
//! the stand-in (`vital::LOADS`) and of `germs22` (`germs::GERMS`), read at the same drinks and
//! bites of one run (R12 + ill24 + germs22). Also the spread: food by age, water by use.
//!
//! `cargo run --release --example germs22_loads -- [days] [seed]` (default 730 days, seed 3).

use fv_mind_lab::wild::germs::GERMS;
use fv_mind_lab::wild::sense::Outcome;
use fv_mind_lab::wild::sim::{Sim, Spec, FIXES10B, FIXES15, FIXES4, FIXES5, FIXES6, FIXES7, FIXES8, FIXES9D, R_PARTS};
use fv_mind_lab::wild::vital::{Loads, LOADS};
use fv_mind_lab::wild::world::{Target, What};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let days: u32 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(730);
    let seed: u64 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(3);
    let mode = format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+{FIXES15}+cap24+bfast+ill24+germs22");
    let mut s = Sim::build(&Spec::new(&mode, seed, days));
    let order: Vec<usize> = (0..s.people()).collect();
    let kinds = ["water: spring/well", "water: reach", "water: big lake", "water: small lake", "water: store", "food: plant", "food: larder", "food: carcass"];
    // Per kind: exposures, stand-in sum, germs sum, germs min, germs max.
    let mut acc = vec![(0u64, 0i64, 0i64, i64::MAX, i64::MIN); kinds.len()];
    let ticks = days as u64 * 86_400 / fv_mind_lab::wild::world::TICK;
    for _ in 0..ticks {
        s.step(1, &order);
        let w = &s.w;
        for b in &w.bodies {
            for o in &b.outcomes {
                let (h, water) = match o { Outcome::Ate { h, kj } if *kj > 0 => (*h, false), Outcome::Drank { h, .. } => (*h, true), _ => continue };
                let Some(Target::Place(p)) = w.resolve(h) else { continue };
                let k = match (water, w.places[p].what) {
                    (true, What::Spring | What::Well(_)) => 0, (true, What::Reach(_)) => 1, (true, What::Lake(n)) if n >= 6 => 2, (true, What::Lake(_)) => 3, (true, What::Store(_)) => 4,
                    (false, What::Plant(_)) => 5, (false, What::Larder(_)) => 6, (false, What::Carcass) => 7, _ => continue };
                let (si, g) = if water { (LOADS.water(w, p), GERMS.water(w, p)) } else { (LOADS.food(w, p), GERMS.food(w, p)) };
                let e = &mut acc[k];
                e.0 += 1; e.1 += si; e.2 += g; e.3 = e.3.min(g); e.4 = e.4.max(g);
            }
        }
    }
    println!("germs22 mean loads per exposure (per mille of the reference dose), seed {seed}, {days} days");
    println!("{:<20} {:>9} {:>9} {:>9} {:>8} {:>8}", "kind", "exposures", "stand-in", "germs22", "min", "max");
    let mut route = [(0u64, 0i64, 0i64); 2];
    for (k, e) in acc.iter().enumerate() {
        if e.0 == 0 { println!("{:<20} {:>9}", kinds[k], 0); continue; }
        println!("{:<20} {:>9} {:>9} {:>9} {:>8} {:>8}", kinds[k], e.0, e.1 / e.0 as i64, e.2 / e.0 as i64, e.3, e.4);
        let r = &mut route[(k >= 5) as usize]; r.0 += e.0; r.1 += e.1; r.2 += e.2;
    }
    for (r, n) in route.iter().zip(["WATER", "FOOD"]) { if r.0 > 0 { println!("{:<20} {:>9} {:>9} {:>9}", format!("route {n}"), r.0, r.1 / r.0 as i64, r.2 / r.0 as i64); } }
    let x = &s.w.d24.ill;
    println!("ill24 cases by route {:?}, exposures {:?}; larder ages {:?}", x.cases, x.exposures, s.w.g22.age);
}
