//! Work order 12, item 2: the generator's own river (fractured-valley d8d834d
//! and later: water at rest, the river at its steady flow) over the gate's
//! 1 km², with every edge open. Does the coarse level carry it, and does any
//! of it leave through the sides?
//!
//! `cargo run --release --bin gen_river [-- --seed S] [-- --minutes M] [-- --steep] [-- --open-top]`
//!
//! The generator's discharge (`Params::river_flow`, 5 m³/s) enters at the
//! top edge over the river's channel (booked as inflow), on top of the
//! generator's water at rest. The sides and the downstream edge are free
//! outfalls; the top edge, where the river comes in, is a wall unless
//! `--open-top` (then the inflow can leave back out through it). Per grid:
//! outflow against inflow over the last 5 minutes, split by edge (downstream,
//! the two sides, the top), what it holds, and books.

use water::subgrid::Fine;
use water::terrain::{generator, generator_with, sample, steep_params};
use water::{Grid, Open};

const N: usize = 2_560; // 40 cm samples, 1 024 m
const DS: i64 = 400;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |k: &str| args.iter().position(|a| a == k).map(|i| args[i + 1].parse::<i64>().unwrap());
    let seed = arg("--seed").unwrap_or(1) as u64;
    let minutes = arg("--minutes").unwrap_or(40) as usize;
    let steep = args.iter().any(|a| a == "--steep");
    let open_top = args.iter().any(|a| a == "--open-top");
    // Coarse grids with graded stage curves (work order 12) unless `--equal-strips`.
    let graded = !args.iter().any(|a| a == "--equal-strips");
    let gen = if steep { generator_with(seed, steep_params()) } else { generator(seed) };
    let p = gen.params().clone();
    let q_in = p.river_flow * 1_000_000; // µg/ms (L/s · 10⁹ µg/L ÷ 1 000 ms/s)
    let lat = sample(&gen, 0, 0, N, 4);
    // The top row's samples in the river's channel.
    let y = 2;
    let rx = gen.river_x(y);
    let chan: Vec<usize> = (0..N).filter(|&i| ((i as i64 * 4 + 2) - rx).abs() < p.river_half_width).collect();
    eprintln!("seed {seed}: river at x = {:.1} m on the top edge, {} samples wide; inflow {} m³/s", rx as f64 / 10.0, chan.len(), p.river_flow as f64 / 1e3);
    let fine = Fine::new(&lat.ground, N, DS, 4, 4, 35);
    let mk = |s: usize, k: usize, kf: usize, derived: bool, graded: bool| -> Grid {
        let n = N / s;
        let mut g = if s > 4 && graded { Grid::from_samples_graded(n, n, s, &lat.ground, DS * s as i64, k, kf) } else { Grid::from_samples(n, n, s, &lat.ground, DS * s as i64, k, kf) };
        if derived { g = g.with_floor_sills(); let t = fine.tables(&g, &lat.ground, N, s, 4); g = g.with_subgrid(t) }
        g.open = Open { x0: true, x1: true, y0: open_top, y1: true };
        for j in 0..n { for i in 0..n {
            let mut m = 0;
            for yy in 0..s { for xx in 0..s { m += lat.water[(j * s + yy) * N + i * s + xx] * DS * DS } }
            g.m[j * n + i] = m;
        }}
        g
    };
    let mut runs: Vec<(&str, Grid)> = vec![
        ("1.6 m (reference)", mk(4, 16, 4, false, false)),
        ("25.6 m plain", mk(64, 16, 16, false, graded)),
        ("25.6 m + derived", mk(64, 16, 16, true, graded)),
        ("6.4 m plain", mk(16, 16, 16, false, graded)),
        ("6.4 m + derived", mk(16, 16, 16, true, graded)),
    ];
    // `--both`: the coarse grids with equal strips too (work orders 5–8's form).
    if args.iter().any(|a| a == "--both") {
        runs.extend([("25.6 m plain, equal strips", mk(64, 16, 16, false, false)), ("25.6 m + derived, equal strips", mk(64, 16, 16, true, false)),
            ("6.4 m plain, equal strips", mk(16, 16, 16, false, false)), ("6.4 m + derived, equal strips", mk(16, 16, 16, true, false))]);
    }
    println!("## The generator's river (seed {seed}{}), {} m³/s in at the top edge, {}, {minutes} minutes{}\n", if steep { ", steep" } else { "" }, p.river_flow as f64 / 1e3, if open_top { "every edge open" } else { "sides and downstream edge open, top edge a wall" }, if graded { "; coarse grids with graded stage curves" } else { "; equal strips" });
    println!("| grid | outflow / inflow, last 5 min | downstream edge | the two sides | top edge | held at the end, m³ | at the start, m³ | books |");
    println!("|---|---|---|---|---|---|---|---|");
    for (name, g) in runs.iter_mut() {
        let s = N / g.nx;
        let mut cols: Vec<(usize, i64)> = vec![];
        for &i in &chan { let c = i / s; if let Some(e) = cols.iter_mut().find(|e| e.0 == c) { e.1 += 1 } else { cols.push((c, 1)) } }
        let wsum: i64 = cols.iter().map(|e| e.1).sum();
        let m0 = g.total();
        let mut owed = 0i64;
        let mut per = vec![];
        for _ in 0..minutes {
            let o = g.books.outflow;
            let mut e = [0i128; 3]; // downstream, sides, top
            let mut left = 60_000;
            while left > 0 {
                let dt = g.cfl_ms().min(left);
                owed += q_in * dt;
                let mut given = 0;
                for (i, &(c, w)) in cols.iter().enumerate() {
                    let m = if i + 1 == cols.len() { owed - given } else { owed * w / wsum };
                    g.inject(c, m); given += m;
                }
                owed -= given;
                g.step(dt);
                let (nx, ny) = (g.nx, g.ny);
                for i in 0..nx { e[0] += g.fy_m[ny * nx + i] as i128; e[2] -= g.fy_m[i] as i128 }
                for j in 0..ny { e[1] += (-g.fx_m[j * (nx + 1)]) as i128 + g.fx_m[j * (nx + 1) + nx] as i128 }
                left -= dt;
            }
            assert_eq!(e.iter().sum::<i128>(), g.books.outflow - o);
            assert_eq!(g.ledger(), m0);
            assert!(g.first_negative().is_none());
            per.push(e);
        }
        let last = |k: usize| per[minutes - 5..].iter().map(|e| e[k]).sum::<i128>() as f64 / (q_in as f64 * 300_000.0);
        println!("| {} | {:.3} | {:.3} | {:.3} | {:.3} | {:.0} | {:.0} | exact |", name, last(0) + last(1) + last(2), last(0), last(1), last(2), g.total() as f64 / 1e12, m0 as f64 / 1e12);
    }
}
