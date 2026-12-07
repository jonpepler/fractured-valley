//! The generator's water at rest: the lakes of the lake tile at (0, 0), and
//! the river along it.
//!
//! `cargo run --release -p fv-core --example water_rest [-- SEED]`

use fv_core::gen::{Generator, Params, LAKE_SAMPLE};
use std::time::Instant;

fn main() {
    let seed: u64 = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(1);
    let g = Generator::new(seed, Params::default());
    let t0 = Instant::now();
    let t = g.lake_tile(0, 0);
    println!("water at rest for seed {seed}: tile (0, 0) built in {:.1} s", t0.elapsed().as_secs_f64());
    let (sx, sy, nx, ny, fill, ground) = t.samples();
    let p = g.params();
    // Lakes: 4-connected wet samples off the river's channel, inside the tile.
    let inside = |_: usize| true;
    let channel = |k: usize| { let (x, y) = (sx + (k % nx) as i64 * LAKE_SAMPLE + 2, sy + (k / nx) as i64 * LAKE_SAMPLE + 2); (x - g.river_x(y)).abs() < p.river_half_width };
    let mut seen = vec![false; nx * ny];
    let mut lakes: Vec<(i64, usize, bool)> = Vec::new(); // (volume in cell·samples, samples, touches the river)
    for k0 in 0..nx * ny {
        if seen[k0] || fill[k0] <= ground[k0] || !inside(k0) { continue }
        let (mut vol, mut n, mut river) = (0i64, 0usize, false);
        let mut stack = vec![k0];
        seen[k0] = true;
        while let Some(k) = stack.pop() {
            vol += (fill[k] - ground[k]) as i64;
            n += 1;
            river |= channel(k);
            let (x, y) = (k % nx, k / nx);
            for (a, b) in [(x + 1, y), (x.wrapping_sub(1), y), (x, y + 1), (x, y.wrapping_sub(1))] {
                if a >= nx || b >= ny { continue }
                let m = b * nx + a;
                if !seen[m] && fill[m] > ground[m] && inside(m) { seen[m] = true; stack.push(m) }
            }
        }
        lakes.push((vol, n, river));
    }
    // m³: cell-heights (0.1 m) × 0.4 m × 0.4 m.
    let m3 = |v: i64| v as f64 * 0.1 * 0.16;
    let total: i64 = lakes.iter().filter(|l| !l.2).map(|l| l.0).sum();
    let big: Vec<_> = lakes.iter().filter(|l| !l.2 && m3(l.0) >= 100.0).collect();
    println!("lakes in the tile (not the river): {} holding {:.0} m³; {} of 100 m³ or more holding {:.0} m³ (largest {:.0} m³)",
        lakes.iter().filter(|l| !l.2).count(), m3(total), big.len(), m3(big.iter().map(|l| l.0).sum()), m3(lakes.iter().filter(|l| !l.2).map(|l| l.0).max().unwrap_or(0)));
    println!("river water (with what stands at its level beside it): {:.0} m³", m3(lakes.iter().filter(|l| l.2).map(|l| l.0).sum()));
    // The river along the tile.
    let (mut dmin, mut dmax, mut prev) = (i64::MAX, 0, i64::MAX);
    let mut rises = 0;
    let (y0, y1) = (sy, sy + ny as i64 * LAKE_SAMPLE);
    for y in y0..y1 {
        let r = g.river_row(y);
        dmin = dmin.min(r.depth_mm);
        dmax = dmax.max(r.depth_mm);
        if r.top > prev { rises += 1 }
        prev = r.top;
    }
    let (a, b) = (g.river_row(y0), g.river_row(y1 - 1));
    let (up, down) = g.river_reach();
    println!("river reach: {up} rows upstream, {down} downstream");
    println!("river: {} L/s; bed falls {:.2} m over the tile; normal depth {}–{} mm; its surface rises going downstream at {rises} rows",
        p.river_flow, (a.bed_um - b.bed_um) as f64 / 1e6, dmin, dmax);
}
