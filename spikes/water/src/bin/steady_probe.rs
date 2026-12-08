//! Work order 12, item 4: why the engine holds less than the steady formula
//! on a steep plane. Measures, per probe column of a 1.6 m plane in steady
//! rain: the engine's live storage (mean over 10 minutes) against the
//! derivation's steady prediction, the Froude number at its downhill face,
//! how much its mass pulses, and how often its outflow was cut to what it held.
//!
//! `steady_probe FALL_PER_MILLE [--cols N] [--cap MS] [--noadv] [--rain UM_PER_H]`
//!
//! The plane: N columns (1.6 m, 4×4 samples of 40 cm) down the slope, N
//! across, walls on three sides, a free outfall at +x. `--cap MS` caps the time
//! step (the 1.6 m reference's step is set by its deepest water: a 5 m lake
//! gives about 160 ms).

use water::subgrid::{block_means, steady_level, Routing};
use water::{isqrt, Grid, Open, G_MM};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let fall: i64 = args[1].parse().unwrap();
    let arg = |k: &str| args.iter().position(|a| a == k).map(|i| args[i + 1].parse::<i64>().unwrap());
    let nc = arg("--cols").unwrap_or(24) as usize;
    let cap = arg("--cap").unwrap_or(i64::MAX);
    let rain = arg("--rain").unwrap_or(30_000);
    let (s, ds) = (4usize, 400i64);
    let w = nc * s;
    let z: Vec<i64> = (0..w * w).map(|k| 10_000_000 + (nc as i64) * 1_600 * fall - (k % w) as i64 * ds * fall).collect();
    let mut g = Grid::from_samples(nc, nc, s, &z, ds * s as i64, 16, 4);
    g.open = Open { x1: true, ..Default::default() };
    if args.iter().any(|a| a == "--noadv") { g.advect = false }
    let step = |g: &mut Grid, ms: i64| { let mut left = ms; while left > 0 { let dt = g.cfl_ms().min(cap).min(left); g.rain(rain, dt); g.step(dt); left -= dt } };
    for _ in 0..30 { step(&mut g, 60_000) }
    let row = nc / 2;
    let probes: Vec<usize> = { let mut v: Vec<usize> = [4usize, 8, 12, 16].iter().copied().filter(|&i| i + 3 < nc).collect(); v.extend([nc - 7, nc - 3, nc - 1]); v.sort(); v.dedup(); v };
    let n = 600;
    let (mut mean, mut sq) = (vec![0f64; nc * nc], vec![0f64; nc * nc]);
    let (mut fr, mut frn) = (vec![0f64; nc], vec![0u32; nc]);
    let lim0 = g.stats.limited;
    let st0 = g.stats.steps;
    // Per-column "limited" isn't kept by the grid: count it from the scale each second.
    let mut lim_col = vec![0u32; nc];
    for _ in 0..n {
        let mut left = 1_000;
        while left > 0 {
            let dt = g.cfl_ms().min(cap).min(left);
            g.rain(rain, dt);
            g.fluxes(dt);
            for &i in &probes {
                let c = row * nc + i;
                let ox = row * (nc + 1) + i + 1;
                let live = g.m[c];
                if g.fx_m[ox] > 0 && g.fx_m[ox] >= live - 1 { lim_col[i] += 1 }
            }
            g.apply();
            left -= dt;
        }
        for (k, &m) in g.m.iter().enumerate() { mean[k] += m as f64; sq[k] += (m as f64) * (m as f64) }
        for &i in &probes {
            let c = row * nc + i;
            let u = g.ux[row * (nc + 1) + i + 1];
            let e = g.stage(c);
            let f = &g.fx[row * (nc + 1) + i + 1];
            let (nw, sum) = f.wet(e);
            if nw > 0 && sum > 0 { let h = sum / nw; fr[i] += u as f64 / (1_000.0 * isqrt(G_MM * h / 1_000).max(1) as f64); frn[i] += 1 }
        }
    }
    let steps = g.stats.steps - st0;
    let r = Routing::new(&block_means(&z, w, s), nc, g.dx);
    let (acc, _) = r.accumulate();
    let area = (g.dx * g.dx) as i128;
    println!("fall {fall} ‰, {nc} columns, rain {} mm/h, step cap {} ms, advection {}: {} steps in 10 min (mean {:.0} ms), outflow cut on {:.1} % of column-steps",
        rain / 1_000, if cap == i64::MAX { "none".into() } else { cap.to_string() }, g.advect, steps, 600_000.0 / steps as f64,
        100.0 * (g.stats.limited - lim0) as f64 / (steps as f64 * (nc * nc) as f64));
    println!("| column (from top) | from the outlet | contributing cells | engine, L | steady formula, L | error | Froude | pulsing (CV of mass) | steps its outflow took all it held |");
    println!("|---|---|---|---|---|---|---|---|---|");
    for &i in &probes {
        let c = row * nc + i;
        let q = acc[c] as i128 * area * rain as i128 / (3_600 << 20);
        let (l0, l) = steady_level(&g, c, &r.outs[c], q, g.n_milli);
        let base = g.cells[c].wet(l0).1 * g.strip_area();
        let pred = g.cells[c].wet(l).1 * g.strip_area() - base;
        let m = mean[c] / n as f64;
        let cv = (sq[c] / n as f64 - m * m).max(0.0).sqrt() / m.max(1.0);
        let have = m - base as f64;
        println!("| {} | {} | {:.1} | {:.3} | {:.3} | {:+.1} % | {:.2} | {:.2} | {:.1} % |", i, nc - i, acc[c] as f64 / (1 << 20) as f64, have / 1e9, pred as f64 / 1e9,
            100.0 * (have / pred as f64 - 1.0), fr[i] / frn[i].max(1) as f64, cv, 100.0 * lim_col[i] as f64 / steps as f64);
    }
}
