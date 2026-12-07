//! Cost per column-step on one thread and on all threads, at each grid, over
//! wet generated terrain (the valley with its river and lakes, plus 5 mm of
//! rain on every column so every face is live).
//!
//! `cargo run --release --bin scale`

use std::time::Instant;
use water::terrain::{generator, sample};
use water::{Grid, Open};

fn main() {
    let gen = generator(1);
    println!("| grid | area | columns | B per column (as stored, i64) | ns per column-step, 1 thread | ns per column-step, {} threads | CFL step at the deepest water |", rayon::current_num_threads());
    println!("|---|---|---|---|---|---|---|");
    // `--pools`: only the level-pool rows (the same grids with level-pool
    // lakes from the sampled lattice's hollows, and with spill-path sills),
    // timed both still and under 30 mm/h of rain (every column feeding its
    // bodies every step, the worst case).
    let pools = std::env::args().any(|a| a == "--pools");
    // (name, sample side in cells, samples per column side, k, kf, km, variant: 0 plain, 1 pools, 2 pools + spill sills)
    let rows: Vec<(&str, i64, usize, usize, usize, f64, u8)> = if pools { vec![
        ("6.4 m, k=16", 16, 4, 16, 4, 4.096, 0), ("6.4 m, k=16, level pools", 16, 4, 16, 4, 4.096, 1), ("6.4 m, k=16, pools + spill sills", 16, 4, 16, 4, 4.096, 2),
        ("25.6 m, k=16", 64, 4, 16, 4, 8.192, 0), ("25.6 m, k=16, level pools", 64, 4, 16, 4, 8.192, 1), ("25.6 m, k=16, pools + spill sills", 64, 4, 16, 4, 8.192, 2),
    ] } else { vec![
        ("10 cm, k=1", 1i64, 1usize, 1usize, 1usize, 0.128f64, 0u8),
        ("1.6 m, k=16", 4, 4, 16, 4, 1.024, 0),
        ("6.4 m, k=16", 16, 4, 16, 4, 4.096, 0),
        ("25.6 m, k=16", 64, 4, 16, 4, 8.192, 0),
        ("25.6 m, k=1", 64, 4, 1, 1, 8.192, 0),
    ] };
    if pools { println!("(level-pool rows: the second pair of figures is under 30 mm/h of rain)") }
    for &(name, side, s, k, kf, km, variant) in &rows {
        let n_samples = (km * 1e6 / (side as f64 * 100.0)).round() as usize;
        // Centre the window on the valley.
        let span = n_samples as i64 * side;
        let lat = sample(&gen, 5_000 - span / 2, 0, n_samples, side);
        let n = n_samples / s;
        let area = (side * 100) * (side * 100);
        let mut g = Grid::from_samples(n, n, s, &lat.ground, side * 100 * s as i64, k, kf);
        if variant == 2 { g = g.with_spill_sills(&lat.ground, &water::terrain::fill_to_spill(&lat.ground, n_samples), s) }
        if variant >= 1 { g = g.with_pools(std::sync::Arc::new(water::pools::Tree::build(&lat.ground, n_samples)), s, area) }
        g.open = Open { x0: true, x1: true, y0: true, y1: true };
        for j in 0..n { for i in 0..n {
            let mut m = 0;
            for yy in 0..s { for xx in 0..s { m += lat.water[(j * s + yy) * n_samples + i * s + xx] * area } }
            g.m[j * n + i] = m + 5_000 * (side * 100 * s as i64).pow(2);
        }}
        if variant >= 1 { let d: Vec<i64> = lat.water.clone(); g.init_pools(&d) }
        let dt = g.cfl_ms();
        let time = |threads: usize, g: &mut Grid, rain: bool| {
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
            pool.install(|| {
                for _ in 0..5 { if rain { g.rain(30_000, dt) } g.step(dt) }
                let steps = (2e7 / (n * n) as f64).clamp(5.0, 400.0) as usize;
                let t = Instant::now();
                for _ in 0..steps { if rain { g.rain(30_000, dt) } g.step(dt) }
                t.elapsed().as_secs_f64() * 1e9 / (steps * n * n) as f64
            })
        };
        let (mut g1, mut g2) = (g.clone(), g.clone());
        let one = time(1, &mut g1, false);
        let all = time(rayon::current_num_threads(), &mut g, false);
        if pools {
            let mut g3 = g2.clone();
            let one_r = time(1, &mut g2, true);
            let all_r = time(rayon::current_num_threads(), &mut g3, true);
            println!("| {} | {:.3} km × {:.3} km | {} | {} | {:.0} / {:.0} | {:.0} / {:.0} | {} ms |", name, km, km, n * n, g.bytes_per_cell(), one, one_r, all, all_r, dt);
        } else {
            println!("| {} | {:.3} km × {:.3} km | {} | {} | {:.0} | {:.0} | {} ms |", name, km, km, n * n, g.bytes_per_cell(), one, all, dt);
        }
    }
}
