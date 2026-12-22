//! WO23: a short run of a contest arm, printing the contest measures by month.
//! `cargo run --release --example aggr_smoke -- [MODE] [SEED] [DAYS] [THREADS]`
use fv_mind_lab::wild::{conflict as c, sim::{Sim, Spec}};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mode = a.get(1).cloned().unwrap_or("T3-aggr".into());
    let seed: u64 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(1);
    let days: u32 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(30);
    let th: usize = a.get(4).and_then(|x| x.parse().ok()).unwrap_or(1);
    let mut s = Sim::build(&Spec::new(&fv_mind_lab::wild::sim::expand_mode(&mode), seed, days));
    let step = 10.min(days);
    let mut d = 0;
    while d < days {
        s.run_days(step, th); d += step;
        let n = &s.xa.n;
        let alive = s.w.bodies.iter().filter(|b| b.alive).count();
        let viol = s.w.ext3.deaths.iter().filter(|x| x.cause == fv_mind_lab::wild::world::Cause::Violence.ix() as u8).count();
        println!("day {d} alive {alive} started {:?} top {:?} yield {} won {} threats {} shoves {} blows {} felt {} blamed {} seen {} harm {} gain {} rounds {} | world shoves {} blows {} wounds {} kills {} | violence-cause deaths {viol}",
            &n[c::EV_START..c::EV_START + 4], &n[c::EV_TOP..c::EV_TOP + 5], n[c::EV_YIELD], n[c::EV_WON], n[c::EV_THREATS], n[c::EV_SHOVES], n[c::EV_BLOWS], n[c::EV_FELT], n[c::EV_BLAMED], n[c::EV_SEEN], n[c::EV_HARM], n[c::EV_GAIN], n[c::EV_ROUNDS],
            s.w.x_aggr.shoves, s.w.x_aggr.blows, s.w.x_aggr.wounds, s.w.x_aggr.kills);
    }
    let norms: Vec<i32> = s.folk.iter().filter(|v| !v.mental.dead).map(|v| c::norm(v)).collect();
    println!("norms: n {} mean {} min {:?} max {:?}", norms.len(), norms.iter().sum::<i32>() / norms.len().max(1) as i32, norms.iter().min(), norms.iter().max());
}
