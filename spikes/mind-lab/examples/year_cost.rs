//! Round 3 (11.1 C): where a year's mind-tick goes. Runs a year's seed to `from` days, then times
//! `span` more days (the person layer, the mind's step, the think), and counts links read per
//! think. Prints the run's hash, so a change meant to save time can be checked to change nothing.
//! `cargo run --release --example year_cost -- <seed> <from> <span> <mode>`
//! (With `perf record -p` attached after "timing from day" is printed, it profiles that window.)
use fv_mind_lab::mind::STEP_NS;
use fv_mind_lab::people::scenarios::DAY;
use fv_mind_lab::think::{THINK_NS, TIME_THINK};
use fv_mind_lab::village::life::PERSON_NS;
use fv_mind_lab::village::year::{build, YearSetup};
use std::sync::atomic::Ordering;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(2);
    let from: u32 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(30);
    let span: u32 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(2);
    let mode = a.get(4).cloned().unwrap_or("s5+r3".into());
    let mut s = YearSetup::new(seed, from + span); s.apply_mode(&mode);
    let (mut v, _) = build(&s);
    let n = v.folk.len();
    let ord: Vec<usize> = (0..n).collect();
    let t0 = std::time::Instant::now();
    for _ in 0..from * DAY { v.step(1, &ord); v.w.log.clear(); v.w.said.clear(); }
    eprintln!("timing from day {from} ({:.0} s to get here)", t0.elapsed().as_secs_f64());
    std::thread::sleep(std::time::Duration::from_secs(if std::env::var("FV_WAIT").is_ok() { 5 } else { 0 }));
    TIME_THINK.store(true, Ordering::Relaxed);
    let (b0, t1) = (v.brain_ns, std::time::Instant::now());
    let (mut thinks, mut reads) = (0u64, 0u64);
    for _ in 0..span * DAY {
        v.step(1, &ord); v.w.log.clear(); v.w.said.clear();
        for p in &v.folk { if p.village.as_ref().is_some_and(|l| l.thought) { thinks += 1; reads += p.m.last.visits as u64; } }
    }
    let el = t1.elapsed().as_secs_f64();
    let (tn, tc) = THINK_NS.with(|c| c.get());
    let st = STEP_NS.with(|c| c.get());
    let (pn, pc) = PERSON_NS.with(|c| c.get());
    let mt = (span * DAY) as f64 * n as f64;
    println!("seed {seed} {mode}, days {from}..{}: {n} people, wall {el:.1} s, brains {:.1} µs a mind-tick", from + span, (v.brain_ns - b0) as f64 / 1e3 / mt);
    println!("person tick {:.1} µs; mind step {:.1} µs ({} steps); think {:.1} µs ({tc}); links read a think {:.0}",
        pn as f64 / pc as f64 / 1e3, (st[0].0 + st[1].0) as f64 / (st[0].1 + st[1].1) as f64 / 1e3, st[0].1 + st[1].1, tn as f64 / tc.max(1) as f64 / 1e3, reads as f64 / thinks.max(1) as f64);
    println!("shares of the person tick: mind step {:.0}%, of which the think (spreading) {:.0}%", (st[0].0 + st[1].0) as f64 * 100.0 / pn as f64, tn as f64 * 100.0 / pn as f64);
    let places: f64 = v.folk.iter().map(|p| p.m.place_nodes.len() as f64).sum::<f64>() / n as f64;
    let links: f64 = v.folk.iter().map(|p| { use fv_mind_lab::store::Store; p.m.store.link_count() as f64 }).sum::<f64>() / n as f64;
    println!("a mind now: {places:.1} places, {links:.0} links; hash {:016x}", v.state_hash());
}
