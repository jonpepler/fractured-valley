//! WO23: who fights whom. Loads a checkpoint and steps it tick by tick, printing every armed
//! attack begun (attacker, rival, their villages, the rival's wounds, asleep or not) and every
//! killing, so a seed's violence can be read as feuds rather than totals.
//! `cargo run --release --example aggr_feud -- CHECKPOINT DAYS [THREADS]`
use fv_mind_lab::conflict::ARMED as ARMED_RUNG;
use fv_mind_lab::wild::conflict::K_REVENGE;
use fv_mind_lab::wild::save;
use std::collections::BTreeMap;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let raw = std::fs::read(&a[0]).expect("checkpoint");
    let mut s = save::load(&raw).expect("a checkpoint").sim;
    let days: u64 = a[1].parse().unwrap();
    let threads: usize = a.get(2).map_or(4, |t| t.parse().unwrap());
    let order: Vec<usize> = (0..s.folk.len()).collect();
    let ticks = days * 86_400 / fv_mind_lab::wild::world::TICK;
    let mut last: Vec<(bool, u32)> = vec![(false, 0); s.folk.len()];
    let mut pairs: BTreeMap<(usize, usize), u32> = BTreeMap::new();
    let (k0, w0, b0) = (s.w.x_aggr.kills, s.w.x_aggr.wounds, s.w.x_aggr.armed);
    for _ in 0..ticks {
        s.step(threads, &order);
        if last.len() < s.folk.len() { last.resize(s.folk.len(), (false, 0)); }
        for (i, v) in s.folk.iter().enumerate() {
            let c = v.ext_aggr.c;
            let armed = v.ext_aggr.on && c.kind == K_REVENGE && c.top == ARMED_RUNG;
            if armed && !(last[i].0 && last[i].1 == c.since) {
                let j = c.j as usize;
                let (bi, bj) = (&s.w.bodies[i.min(s.w.bodies.len() - 1)], &s.w.bodies[j.min(s.w.bodies.len() - 1)]);
                println!("day {} armed: {i} (village {}) -> {j} (village {}, wounds {}, asleep {}, alive {})", s.day(), bi.village, bj.village, bj.wounds, bj.asleep, bj.alive);
                *pairs.entry((i, j)).or_default() += 1;
            }
            last[i] = (armed, c.since);
        }
    }
    println!("== {days} days to day {}: armed blows landed {}, wounds {}, killed {}", s.day(), s.w.x_aggr.armed - b0, s.w.x_aggr.wounds - w0, s.w.x_aggr.kills - k0);
    for ((i, j), n) in &pairs { println!("pair {i} -> {j}: {n} armed attacks"); }
}
