//! One lone 409.6 m tile, like for like: today's generator (fv-core gen.rs,
//! `Generator::new` plus `lake_fill` over the same tile and margin) against
//! this crate (a fresh plan, the ground window, the fill), alternating rounds.
//!   singlebench [ROUNDS] [SEEDS...]
//! Prints ms per tile for both and this crate's split: plan, window, fill.
use drainage::{fill::*, gate::*, ground::*, plan::*, probe::*};
use fv_core::gen::{Generator, Params};
use std::sync::Arc;
use std::time::Instant;

fn ms(t: Instant) -> f64 { t.elapsed().as_secs_f64() * 1e3 }

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rounds: usize = args.first().and_then(|s| s.parse().ok()).unwrap_or(3);
    let seeds: Vec<u64> = if args.len() > 1 { args[1..].iter().map(|s| s.parse().unwrap()).collect() } else { (1..=6).collect() };
    let (mut today_all, mut ours_all, mut split_all) = (0.0, 0.0, [0.0f64; 3]);
    let mut n = 0.0;
    for &seed in &seeds {
        // The same tile the gate fills: beside an inland river.
        let plan = Arc::new(Plan::new(Config::plane(seed)));
        let (sx, sy) = first_continent(&plan);
        let (ci, cj) = coastal_cell(&plan, sx, sy);
        let (rx, ry) = inland_river(&Ground::new(plan), ci, cj);
        let (ti, tj) = (rx.div_euclid(TILE), ry.div_euclid(TILE));
        let (x0, y0) = (ti * TILE, tj * TILE);
        for r in 0..rounds {
            let today = || {
                let t = Instant::now();
                let g = Generator::new(seed, Params::default());
                std::hint::black_box(g.lake_fill(x0, y0, x0 + TILE, y0 + TILE, MARGIN));
                ms(t)
            };
            let ours = || {
                let t = Instant::now();
                let g = Ground::new(Arc::new(Plan::new(Config::plane(seed))));
                let p = ms(t);
                let t = Instant::now();
                let grid = sample_grid(&g, x0 - MARGIN, y0 - MARGIN, x0 + TILE + MARGIN, y0 + TILE + MARGIN, None);
                let w = ms(t);
                let t = Instant::now();
                std::hint::black_box(fill_from(&grid, x0, y0, x0 + TILE, y0 + TILE, MARGIN));
                [p, w, ms(t)]
            };
            let (a, b) = if r % 2 == 0 { let a = today(); (a, ours()) } else { let b = ours(); (today(), b) };
            let s: f64 = b.iter().sum();
            println!("seed {seed} round {r}: today {a:.1} ms, new {s:.1} ms (plan {:.1}, window {:.1}, fill {:.1})", b[0], b[1], b[2]);
            today_all += a; ours_all += s; n += 1.0;
            for k in 0..3 { split_all[k] += b[k] }
        }
    }
    println!("mean: today {:.1} ms, new {:.1} ms (plan {:.1}, window {:.1}, fill {:.1}); new/today {:.2}",
        today_all / n, ours_all / n, split_all[0] / n, split_all[1] / n, split_all[2] / n, ours_all / today_all);
}
