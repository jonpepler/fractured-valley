//! Note 07: one fire-tender's day (`hearth2`), from a checkpoint: each hour, the light, what it
//! does, the stack it believes, what it carries, where it is from home.
//! `cargo run --release --example wild_tender -- CHECKPOINT [VILLAGE] [HOURS]`
use fv_mind_lab::wild::bridge::JOB_FIRE;
use fv_mind_lab::wild::world::{DAY_S, TICK};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut s = fv_mind_lab::wild::save::load(&std::fs::read(&a[1]).unwrap()).unwrap().sim;
    let v: u8 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(0);
    let hours: u64 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(24);
    let i = (0..s.folk.len()).find(|&i| s.w.bodies[i].alive && s.folk[i].mental.ext.job == JOB_FIRE && s.w.bodies[i].village == v).expect("a tender");
    let order: Vec<usize> = (0..s.folk.len()).collect();
    for t in 0..hours * 15 {
        s.step(1, &order);
        let b = &s.w.bodies[i];
        let hut = &s.w.places[s.w.huts[v as usize].0];
        let hh = &s.w.places[s.w.huts[v as usize].1];
        if t % 5 == 0 { println!("h {:.1} light {} act {:?} asleep {} stack belief {} carry {} g, {} m from hut, hearth lit {} amount {} kg; chores {}", (s.w.t % DAY_S) as f64 / 3600.0, s.w.sky().level, b.act, b.asleep, s.folk[i].ext3.stack, b.carry, (((b.x - hut.x) as f64).hypot((b.y - hut.y) as f64)) as i64, hh.lit, hh.amount / 1000, s.folk[i].mental.stats.chores); }
        let _ = TICK;
    }
}
