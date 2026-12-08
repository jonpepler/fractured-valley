//! Note 07: hearths and the fire-tenders (`hearth2`), day by day: hours each village's hearth
//! burnt, lights that caught and failed, wood fed, the wood standing within 5 km of each hut, and
//! what the tenders were doing. `cargo run --release --example wild_hearth -- MODE SEED DAYS`
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec};
use fv_mind_lab::wild::world::What;
use fv_mind_lab::wild::bridge::JOB_FIRE;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mode = expand_mode(a.get(1).map_or("R5", |s| s.as_str()));
    let seed: u64 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(1);
    let days: u32 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(10);
    // (A checkpoint path in place of the mode: start from it.)
    let mut s = if mode.ends_with(".bin") { fv_mind_lab::wild::save::load(&std::fs::read(&mode).unwrap()).unwrap().sim } else { Sim::build(&Spec::new(&mode, seed, days)) };
    let wood_near = |s: &Sim| -> Vec<(usize, i64)> { s.w.huts.iter().map(|&(h, _)| { let q = &s.w.places[h]; let v: Vec<&fv_mind_lab::wild::world::Place> = s.w.places[..s.w.made0].iter().filter(|p| p.what.wood() && ((p.x - q.x) as i64).pow(2) + ((p.y - q.y) as i64).pow(2) <= 5_000i64 * 5_000).collect(); (v.len(), v.iter().map(|p| p.amount as i64).sum::<i64>() / 1000) }).collect() };
    println!("wood places and kg within 5 km of each hut at the start: {:?}", wood_near(&s));
    for d in 1..=days {
        let (ok0, f0) = (s.w.stats.lit_ok, s.w.stats.lit_failed);
        let lit0 = s.w.ext4.lit_h.clone();
        let fed0: i64 = s.meas.fed_g.iter().sum();
        s.run_days(1, 1);
        let fed: i64 = s.meas.fed_g.iter().sum::<i64>() - fed0;
        let lit: Vec<u32> = s.w.ext4.lit_h.iter().zip(lit0.iter()).map(|(a, b)| a - b).collect();
        let tenders = (0..s.folk.len()).filter(|&i| s.w.bodies[i].alive && s.folk[i].mental.ext.job == JOB_FIRE).count();
        let stacks: Vec<i32> = s.w.huts.iter().map(|&(_, hh)| s.w.places[hh].amount / 1000).collect();
        let tend: Vec<String> = (0..s.folk.len()).filter(|&i| s.w.bodies[i].alive && s.folk[i].mental.ext.job == JOB_FIRE).map(|i| format!("{}:{}/{}", s.w.bodies[i].village, s.folk[i].mental.needs[0], s.folk[i].mental.needs[1])).collect();
        println!("  tenders (village:thirst/hunger) {}", tend.join(" "));
        println!("day {d}: hearth hours lit by village {lit:?}; lights caught {} failed {}; wood fed {} kg; tenders alive {tenders}; stacks kg {stacks:?}; wood near {:?}", s.w.stats.lit_ok - ok0, s.w.stats.lit_failed - f0, fed / 1000, wood_near(&s).iter().map(|x| x.1).collect::<Vec<_>>());
    }
    let _ = What::Rock;
    // `wake2`: how many minds know a way to meet each need within 6 and 24 hours.
    for need in 0..3u8 { for h in [6u16, 24] {
        let alive: Vec<usize> = (0..s.folk.len()).filter(|&i| s.w.bodies[i].alive).collect();
        let k = alive.iter().filter(|&&i| { let v = &s.folk[i]; v.p.m.knows_way(need, h, fv_mind_lab::wild::bridge::cell(v.mental.me.0), fv_mind_lab::wild::bridge::cell(v.mental.me.1)) }).count();
        println!("need {need} within {h} h: {k} of {} know a way", alive.len());
    } }
}
