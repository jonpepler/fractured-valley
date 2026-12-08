//! Work order 12: what a grid's mass unit costs per column-step.
//!
//! `RAYON_NUM_THREADS=1 cargo run --release --bin unit_cost [-- SHIFT]`
//!
//! 1 km² of the seed-1 valley (40 cm samples) at 6.4 m (160² columns, plain
//! sub-grid curves), its generated water, 30 mm/h of rain for 2 minutes. Prints
//! ns per column-step and the state's hash.

use std::time::Instant;
use water::terrain::{generator, sample};
use water::{Grid, Open};

fn main() {
    let shift: u32 = std::env::args().nth(1).map(|v| v.parse().unwrap()).unwrap_or(0);
    let n = 2_560;
    let lat = sample(&generator(1), 0, 0, n, 4);
    let s = 16;
    let g0 = Grid::from_samples(n / s, n / s, s, &lat.ground, 400 * s as i64, 16, 16);
    let mut g = if shift > 0 { g0.with_mass_unit(shift) } else { g0 };
    g.open = Open { x0: true, x1: true, y0: true, y1: true };
    let c = n / s;
    for j in 0..c { for i in 0..c {
        let mut m: i128 = 0;
        for yy in 0..s { for xx in 0..s { m += lat.water[(j * s + yy) * n + i * s + xx] as i128 * 160_000 } }
        g.m[j * c + i] = (m >> shift) as i64;
    }}
    g.advance(60_000, 0);
    let (st, t) = (g.stats.cell_steps, Instant::now());
    g.advance(120_000, 30_000);
    let ns = t.elapsed().as_nanos() as f64 / (g.stats.cell_steps - st) as f64;
    println!("shift {shift}: {:.1} ns per column-step over {} steps, hash {:016x}", ns, g.stats.steps, g.hash());
}
