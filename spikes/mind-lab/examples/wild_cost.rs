//! Note 07: what a think costs as maps grow. Loads a checkpoint, runs DAYS more on one thread and
//! prints the minds' CPU per think against the places a mind holds and the kinds it tells apart.
//! `cargo run --release --example wild_cost -- CHECKPOINT [DAYS]`
use fv_mind_lab::wild::save::load;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&a[1]).unwrap();
    let days: u32 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(1);
    let mut s = load(&bytes).unwrap().sim;
    let alive: Vec<usize> = (0..s.folk.len()).filter(|&i| s.w.bodies[i].alive).collect();
    let n = alive.len().max(1) as f64;
    let places = alive.iter().map(|&i| s.folk[i].p.m.place_nodes.len() as f64).sum::<f64>() / n;
    let learnt = alive.iter().map(|&i| { let m = &s.folk[i].p.m; (0..m.place_nodes.len()).filter(|&p| m.place_learnt(p)).count() as f64 }).sum::<f64>() / n;
    let kinds = s.folk.first().map_or(0, |v| v.p.m.kinds.len());
    let nodes = alive.iter().map(|&i| s.folk[i].p.m.store.ov.val.len() as f64).sum::<f64>() / n;
    let thinks0: u64 = s.folk.iter().map(|v| v.mental.stats.thinks).sum();
    let c0 = s.cost.minds_cpu;
    s.run_days(days, 1);
    let thinks: u64 = s.folk.iter().map(|v| v.mental.stats.thinks).sum::<u64>() - thinks0;
    let cpu = (s.cost.minds_cpu - c0) as f64 / 1e9;
    println!("day {}: alive {}, places a mind {:.0} (learnt {:.0}), nodes {:.0}, kinds {kinds}, expectations {:.0} KB a mind; thinks {thinks}, minds CPU {:.1} s, {:.0} µs a think, {:.1} s a person-year",
        s.day(), alive.len(), places, learnt, nodes, places * kinds as f64 * 4.0 / 1024.0, cpu, cpu * 1e6 / thinks.max(1) as f64, cpu / (n * days as f64 / 365.0));
}
