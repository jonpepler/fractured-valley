//! Plan A's cost: `light::engine_absorbed` against the reference it must
//! match bit for bit (`engine_absorbed_reference`), on test scenes.
//!
//! `cargo run --release -p fv-plants --example engine_light_speed [ticks]`

use fv_core::rad::Sky;
use fv_core::substance::*;
use fv_core::world::World;
use fv_plants::calendar;
use fv_plants::light::{self, scenes};
use std::time::Instant;

fn cells_of(w: &World, sub: u8) -> Vec<[usize; 3]> {
    let mut v = Vec::new();
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx { if w.get(x, y, z).substance == sub { v.push([x, y, z]) } } } }
    v
}

/// This process's CPU time so far, s (user + system), from /proc (Linux;
/// 0 elsewhere): on a shared machine, the work done, whatever the load.
fn cpu_s() -> f64 {
    let Ok(stat) = std::fs::read_to_string("/proc/self/stat") else { return 0.0 };
    let f: Vec<&str> = stat.rsplit(')').next().unwrap_or("").split_whitespace().collect();
    let t = |k: usize| f.get(k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    (t(11) + t(12)) / 100.0
}

/// Wall and CPU seconds of `f`.
fn timed<T>(f: impl FnOnce() -> T) -> (T, f64, f64) {
    let (t0, c0) = (Instant::now(), cpu_s());
    let r = f();
    (r, t0.elapsed().as_secs_f64(), cpu_s() - c0)
}

fn main() {
    let ticks: u32 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(8);
    let skip_ref = std::env::args().any(|a| a == "--fast-only");
    let beams = calendar::beams(172);
    let cases: Vec<(&str, World, u8)> = vec![
        ("24x24x64 lone crown, 30% leaves", scenes::lone_crown(24, 64, 300), LEAVES),
        ("24x24x64 north wall (grass)", scenes::north_wall(24, 64, 8), GRASS),
        ("48x48x120 six crowns r 9", scenes::forest(48, 48, 120, 6, 9, 1000).0, LEAVES),
        ("48x48x120 grass under six crowns", scenes::forest(48, 48, 120, 6, 9, 1000).0, GRASS),
    ];
    println!("{} beams, {ticks} ticks each after the steady cache fills", beams.len());
    println!("  wall s / CPU s; the machine's load: {}", std::fs::read_to_string("/proc/loadavg").unwrap_or_default().trim());
    println!("  {:<36} {:>7} {:>17} {:>17} {:>6}  {}", "", "cells", "before", "after", "x CPU", "same bits");
    for (name, w, sub) in cases {
        let ps = cells_of(&w, sub);
        let sim = fv_core::sim::Sim::new(w, Sky::afternoon());
        let (b, tb, cb) = timed(|| light::engine_absorbed(&sim, &ps, &beams, ticks));
        if skip_ref {
            println!("  {:<36} {:>7} {:>17} {:>7.2} / {:>7.2}", name, ps.len(), "-", tb, cb);
            continue;
        }
        let (a, ta, ca) = timed(|| light::engine_absorbed_reference(&sim, &ps, &beams, ticks));
        let same = a == b;
        println!("  {:<36} {:>7} {:>7.2} / {:>7.2} {:>7.2} / {:>7.2} {:>6.1}  {}", name, ps.len(), ta, ca, tb, cb, ca / cb.max(1e-9), same);
        if !same {
            let diff = a.iter().zip(&b).filter(|(x, y)| x != y).count();
            let (sa, sb): (i64, i64) = (a.iter().sum(), b.iter().sum());
            println!("    {diff} cells differ; totals {sa} vs {sb}");
        }
    }
}
