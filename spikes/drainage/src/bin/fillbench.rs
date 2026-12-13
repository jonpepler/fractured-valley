//! Lake fill cost, as the gate measures it (fresh plan per seed, all threads):
//!   fillbench shared [SEEDS...]   from_tiles over 3 × 3 tiles (shared margins)
//!   fillbench pertile [SEEDS...]  the same, each tile sampled on its own (the old path)
//!   fillbench single [SEEDS...]   one tile
//! Prints s per km² of finished tiles per seed and the mean.
use drainage::{fill::*, gate::*, ground::*, plan::*, probe::*};
use rayon::prelude::*;
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().cloned().unwrap_or_else(|| "shared".into());
    let seeds: Vec<u64> = if args.len() > 1 { args[1..].iter().map(|s| s.parse().unwrap()).collect() } else { (1..=6).collect() };
    let mut all = Vec::new();
    for &seed in &seeds {
        let plan = Arc::new(Plan::new(Config::plane(seed)));
        let (sx, sy) = first_continent(&plan);
        let (ci, cj) = coastal_cell(&plan, sx, sy);
        let g = Ground::new(plan);
        let (rx, ry) = inland_river(&g, ci, cj);
        let fresh = Ground::new(Arc::new(Plan::new(Config::plane(seed))));
        let (tx, ty) = (rx - rx.rem_euclid(TILE), ry - ry.rem_euclid(TILE));
        let t = Instant::now();
        let n = match mode.as_str() {
            "shared" => { std::hint::black_box(from_tiles(&fresh, tx, ty, tx + 3 * TILE, ty + 3 * TILE)); 9.0 }
            "pertile" => {
                let keys: Vec<(i64, i64)> = (0..9).map(|k| (tx / TILE + k % 3, ty / TILE + k / 3)).collect();
                let ts: Vec<((i64, i64), Filled)> = keys.par_iter().map(|&(a, b)| ((a, b), tile(&fresh, a, b))).collect();
                std::hint::black_box(stitch(ts, tx, ty, tx + 3 * TILE, ty + 3 * TILE)); 9.0
            }
            "single" => { std::hint::black_box(tile(&fresh, tx / TILE + 1, ty / TILE + 1)); 1.0 }
            m => panic!("unknown mode {m}"),
        };
        let s = t.elapsed().as_secs_f64() / (n * 0.167_772_16);
        println!("{mode} seed {seed}: {s:.3} s per km2");
        all.push(s);
    }
    println!("{mode} mean: {:.3} s per km2", all.iter().sum::<f64>() / all.len() as f64);
}
