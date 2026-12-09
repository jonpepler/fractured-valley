//! Measures today's generator (fv-core gen.rs) on this machine: `height()`
//! ns per column (warm) and lake fill time per km², for a fair comparison.
use fv_core::gen::{Generator, Params};
use std::time::Instant;
fn main() {
    let seed: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let g = Generator::new(seed, Params::default());
    // Warm the river rows.
    let _ = g.height(5_000, 0);
    let (n, mut acc) = (2_000i64, 0i64);
    for y in 0..n { acc = acc.wrapping_add(g.height(5_000, y)); }
    let t = Instant::now();
    let mut cols = 0u64;
    for y in 0..n { for x in (0..10_000).step_by(5) { acc = acc.wrapping_add(g.height(x, y)); cols += 1; } }
    let ns = t.elapsed().as_nanos() as f64 / cols as f64;
    println!("today height(): {ns:.1} ns per column (warm, 1 thread, {cols} columns, checksum {acc})");
    // One lake tile of 1 024 m with its 256 m margin, at 40 cm.
    for (x, y) in [(0i64, 0i64), (10_240, 10_240)] {
        let t = Instant::now();
        let tile = g.lake_fill(x, y, x + 10_240, y + 10_240, 2_560);
        let s = t.elapsed().as_secs_f64();
        let wet = { let (_, _, nx, ny, f, gr) = tile.samples(); (0..nx * ny).filter(|&k| f[k] > gr[k]).count() };
        println!("today lake_fill tile ({x},{y}) 1.024 km sq + 256 m margin: {s:.3} s (= {:.3} s per km2 of tile), wet samples {wet}", s / 1.048576);
    }
}
