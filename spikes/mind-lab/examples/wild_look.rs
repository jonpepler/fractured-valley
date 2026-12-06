//! A look at a stand-in world: what was generated, and a few days of its people.
//! `cargo run --release --example wild_look -- MODE SEED DAYS`
use fv_mind_lab::wild::sim::{Sim, Spec};
use fv_mind_lab::wild::world::What;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mode = a.first().cloned().unwrap_or("once+sight+rh0+cons+free+grow+chores".into());
    let seed: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(1);
    let days: u32 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(1);
    let t0 = std::time::Instant::now();
    let mut s = Sim::build(&Spec::new(&mode, seed, days));
    let tr = &s.w.terrain;
    let count = |f: &dyn Fn(&What) -> bool| s.w.places.iter().filter(|p| f(&p.what)).count();
    println!("built in {:.1}s: map {}x{} patches, height {}..{} m, {} villages, {} people ({} wanderers)", t0.elapsed().as_secs_f64(), tr.w, tr.h,
        tr.height.iter().min().unwrap(), tr.height.iter().max().unwrap(), s.w.huts.len(), s.folk.len(), s.w.bodies.iter().filter(|b| b.wanderer).count());
    println!("lakes {} reaches {} springs {} rocks {} trees {} plants {} woods {} lasting water {} river patches {} lake patches {}", count(&|w| matches!(w, What::Lake(_))), count(&|w| matches!(w, What::Reach(_))),
        count(&|w| *w == What::Spring), count(&|w| *w == What::Rock), count(&|w| *w == What::Tree), count(&|w| matches!(w, What::Plant(_))), count(&|w| *w == What::Wood), count(&|w| w.lasting()),
        tr.water.iter().filter(|&&x| x == 1).count(), tr.water.iter().filter(|&&x| x == 2).count());
    for (k, &(h, _)) in s.w.huts.iter().enumerate() {
        let p = &s.w.places[h];
        let nn = s.w.huts.iter().enumerate().filter(|&(j, _)| j != k).map(|(_, &(q, _))| { let o = &s.w.places[q]; fv_mind_lab::wild::fixed::dist((o.x - p.x) as i64, (o.y - p.y) as i64) }).min().unwrap_or(0);
        println!("village {k} at ({:.1}, {:.1}) km, {} people, nearest village {:.1} km", p.x as f64 / 1000.0, p.y as f64 / 1000.0, s.home.iter().filter(|&&v| v == k as u8).count(), nn as f64 / 1000.0);
    }
    let t1 = std::time::Instant::now();
    for d in 0..days {
        s.run_days(1, 1);
        let alive = s.w.bodies.iter().filter(|b| b.alive).count();
        let m = &s.meas;
        println!("day {} alive {} bites {} meals {} drinks {} warm {} thinks {} skipped {} reflexes {} fires {} burning {} dry {} ground {} lit {} hearths lit {} gaps {:?}", d + 1, alive, m.bites.iter().sum::<u32>(), m.meals.iter().sum::<u32>(), m.drinks.iter().sum::<u32>(), m.warm.iter().sum::<u32>(),
            s.folk.iter().map(|v| v.mental.stats.thinks).sum::<u64>(), s.folk.iter().map(|v| v.mental.stats.skipped).sum::<u64>(), s.folk.iter().map(|v| v.mental.stats.reflexes).sum::<u64>(),
            s.w.stats.fires_started, s.w.burning.len(), s.w.weather.dry, s.w.weather.ground, m.lit.iter().sum::<u32>(), s.w.places.iter().filter(|p| matches!(p.what, What::Hearth(_)) && p.lit).count(), s.w.gaps());
    }
    causes(&s);
    let mut by: std::collections::BTreeMap<usize, (u32, u32, u32)> = Default::default();
    for i in 0..s.folk.len() { let k = s.folk[i].p.water_things().len().min(12); let e = by.entry(k).or_default(); e.0 += 1; e.1 += s.meas.drinks[i]; e.2 += (!s.w.bodies[i].alive) as u32; }
    for (k, (n, d, dead)) in by { println!("knows {k} waters: {n} people, drinks/person-day {:.2}, dead {dead}", d as f64 / n as f64 / days as f64); }
    for (i, b) in s.w.bodies.iter().enumerate().filter(|(_, b)| !b.alive).take(25) {
        let h = &s.w.places[s.w.huts[b.village as usize].0];
        let lake = s.w.places.iter().filter(|p| p.what.water() && p.amount > 0).map(|p| fv_mind_lab::wild::fixed::dist((p.x - b.x) as i64, (p.y - b.y) as i64)).min().unwrap();
        println!("dead {i} village {} wand {} {:?} drinks {} bites {} water known {} from hut {:.1} km nearest water {} m why {}", b.village, b.wanderer, b.died, s.meas.drinks[i], s.meas.bites[i], s.folk[i].p.water_things().len(), fv_mind_lab::wild::fixed::dist((h.x - b.x) as i64, (h.y - b.y) as i64) as f64 / 1000.0, lake, s.folk[i].p.m.last.why);
    }
    let c = &s.cost;
    let n = s.folk.len() as f64;
    println!("ran {} days in {:.1}s: per tick feeds {:.0} µs, minds {:.0} µs, world {:.0} µs, measures {:.0} µs; per person-tick {:.1} µs", days, t1.elapsed().as_secs_f64(),
        c.feeds as f64 / c.ticks as f64 / 1e3, c.minds as f64 / c.ticks as f64 / 1e3, c.world as f64 / c.ticks as f64 / 1e3, c.measures as f64 / c.ticks as f64 / 1e3, (c.feeds + c.minds + c.world + c.measures) as f64 / c.ticks as f64 / 1e3 / n);
    println!("hash {:#018x}", s.state_hash());
}
#[allow(dead_code)]
fn causes(s: &Sim) { let mut v: Vec<String> = s.w.bodies.iter().filter_map(|b| b.died.map(|d| format!("{:?}", d))).collect(); v.sort(); v.dedup(); println!("{v:?}"); }
