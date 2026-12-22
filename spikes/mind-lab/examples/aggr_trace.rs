//! WO23: a contest as it happened, for a clip. Runs an arm to a day, then tick by tick until
//! someone shows a contest posture (standing tall, menacing, shoving or striking) at or above a
//! rung, and writes the window around it as JSON frames: every body within reach of the first
//! contestant, each tick (position in metres, posture, alive, wounds, village), and the food and
//! hut places in view. `tools/aggr_clip.py` draws the frames.
//! `cargo run --release --example aggr_trace -- MODE SEED FROM_DAY MIN_RUNG OUT.json [SKIP]`
//! MIN_RUNG: 0 display, 1 threat, 2 shove or blows. SKIP: how many such contests to pass over.
use fv_mind_lab::wild::sense::Posture;
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec};
use std::fmt::Write;

fn rung(p: Posture) -> Option<u8> { match p { Posture::Display => Some(0), Posture::Threat => Some(1), Posture::Striking => Some(2), _ => None } }
fn name(p: Posture) -> &'static str {
    match p { Posture::Still => "still", Posture::Walking => "walking", Posture::Running => "running", Posture::Lying => "lying", Posture::Display => "display", Posture::Threat => "threat", Posture::Striking => "striking" }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mode = expand_mode(a.first().map(|s| s.as_str()).unwrap_or("T3-aggr"));
    let seed: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(1);
    let from: u32 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(20);
    let min: u8 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(1);
    let out = a.get(4).cloned().unwrap_or("aggr-trace.json".into());
    let mut skip: u32 = a.get(5).and_then(|x| x.parse().ok()).unwrap_or(0);
    let mut s = Sim::build(&Spec::new(&mode, seed, from + 60));
    s.run_days(from, 1);
    let order: Vec<usize> = (0..s.folk.len()).collect();
    // Find a contest: the first body at the rung or above, not seen in the last 200 ticks.
    let mut hist: Vec<Vec<(i32, i32, Posture, bool, u8)>> = vec![];
    let mut found: Option<(usize, usize)> = None;
    let mut last_hit = 0usize;
    for t in 0..(60 * 300) {
        s.step(1, &order);
        hist.push(s.w.bodies.iter().map(|b| (b.x, b.y, b.posture, b.alive, b.wounds)).collect());
        if hist.len() > 60 { hist.remove(0); }
        if let Some(i) = s.w.bodies.iter().position(|b| b.alive && rung(b.posture).is_some_and(|r| r >= min)) {
            if t > last_hit + 200 || last_hit == 0 {
                last_hit = t;
                if skip == 0 { found = Some((t, i)); break; }
                skip -= 1;
            }
        }
    }
    let Some((t0, who)) = found else { eprintln!("no contest found"); std::process::exit(1) };
    // The window: 60 ticks before (kept), 120 after.
    let mut frames = hist;
    for _ in 0..120 { s.step(1, &order); frames.push(s.w.bodies.iter().map(|b| (b.x, b.y, b.posture, b.alive, b.wounds)).collect()); }
    let (cx, cy) = (frames[59][who].0, frames[59][who].1);
    let r = 150; // metres (the world's unit) around the contest
    let near: Vec<usize> = (0..s.w.bodies.len()).filter(|&j| frames.iter().any(|f| (f[j].0 - cx).abs() <= r && (f[j].1 - cy).abs() <= r)).collect();
    let mut js = String::new();
    write!(js, "{{\"mode\":\"{}\",\"seed\":{seed},\"day\":{},\"tick\":{},\"who\":{who},\"centre\":[{cx},{cy}],\"radius\":{r},", a.first().map(|s| s.as_str()).unwrap_or("T3-aggr"), from + (t0 as u32) / 300, t0).unwrap();
    js += "\"people\":[";
    for (k, &j) in near.iter().enumerate() {
        if k > 0 { js += ","; }
        let size = s.w.size(j);
        write!(js, "{{\"id\":{j},\"village\":{},\"size\":{size},\"female\":{}}}", s.w.bodies[j].village, s.w.ext3.female.get(j).copied().unwrap_or(false)).unwrap();
    }
    js += "],\"places\":[";
    let mut first = true;
    for p in s.w.places.iter().filter(|p| (p.x - cx).abs() <= r && (p.y - cy).abs() <= r) {
        if !first { js += ","; } first = false;
        write!(js, "{{\"x\":{},\"y\":{},\"what\":\"{:?}\",\"amount\":{}}}", p.x, p.y, p.what, p.amount).unwrap();
    }
    js += "],\"frames\":[";
    for (k, f) in frames.iter().enumerate() {
        if k > 0 { js += ","; }
        js += "[";
        for (q, &j) in near.iter().enumerate() {
            if q > 0 { js += ","; }
            let (x, y, p, alive, w) = f[j];
            write!(js, "[{x},{y},\"{}\",{},{w}]", name(p), alive as u8).unwrap();
        }
        js += "]";
    }
    js += "]}";
    std::fs::write(&out, js).unwrap();
    eprintln!("contest at day {} tick {t0}, body {who}, {} people in the window, written to {out}", from + (t0 as u32) / 300, near.len());
}
