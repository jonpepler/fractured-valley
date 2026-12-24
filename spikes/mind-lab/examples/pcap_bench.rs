//! `mind::Config::place_cap_hard` (WO26): µs per think, own places and the mind's saved size for
//! the forager (`hashes::forager`) with no cap, the soft cap and the hard cap of 24.
//! `cargo run --release --example pcap_bench -- [days, default 12]`
//!
//! Part 1, a mind of ~250 places: day 1 learns them (no cap: ~250); then the same day's walk
//! again (nothing new for the uncapped mind), timed, 3 times. Part 2: the whole walk, day by day.
use fv_mind_lab::hashes::forager;
use fv_mind_lab::long::ck::{Ck, Cx};
use fv_mind_lab::mind::Mind;
use fv_mind_lab::store::Runtime;
fn saved(m: &mut Mind<Runtime>) -> usize { let mut c = Cx::writer(); m.ck(&mut c); c.buf.len() }
fn arms() -> [(&'static str, u16, bool); 3] { [("no cap", 0u16, false), ("soft 24", 24, false), ("hard 24", 24, true)] }
fn main() {
    let days: u32 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(12);
    println!("part 1: ~250 places, day 1's walk again (us per think, best of 3)");
    for (name, cap, hard) in arms() {
        let mut m = forager::mind(cap, hard);
        let half = forager::DAY_TICKS;
        let mut t = 0;
        for g in 0..half { m.live(&forager::sense(t, g)); t += 1; }
        let (a0, _) = forager::own_places(&m);
        let mut best = f64::MAX;
        for _ in 0..3 {
            let c = std::time::Instant::now();
            for g in 0..half { m.live(&forager::sense(t, g)); t += 1; }
            best = best.min(c.elapsed().as_secs_f64() * 1e6 / half as f64);
        }
        let (a, c) = forager::own_places(&m);
        println!("  {name:<8} places before {a0:>4}, after {a:>4} awake {c:>3} dormant, {best:>7.1} us/think");
    }
    println!("part 2: {days} days\n{:<10} {:>4} {:>6} {:>7} {:>6} {:>9} {:>10}", "arm", "day", "awake", "dormant", "nodes", "saved B", "us/think");
    for (name, cap, hard) in arms() {
        let mut m = forager::mind(cap, hard);
        for d in 0..days {
            let t = std::time::Instant::now();
            forager::day(&mut m, d, &mut |_| {});
            let us = t.elapsed().as_secs_f64() * 1e6 / forager::DAY_TICKS as f64;
            let (a, c) = forager::own_places(&m);
            if d % 2 == 1 || d + 1 == days { println!("{name:<10} {:>4} {a:>6} {c:>7} {:>6} {:>9} {us:>10.1}", d + 1, m.place_nodes.len(), saved(&mut m)); }
        }
    }
}
