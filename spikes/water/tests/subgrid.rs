//! Work order 8: the sub-grid conveyance derivation (`src/subgrid.rs`).

use water::subgrid::{block_means, steady_level, Routing};
use water::{Grid, Open};

/// A plane falling along +x with gentle bumps, `nc×nr` columns of `s×s` samples `ds` mm apart.
fn plane(nc: usize, nr: usize, s: usize, ds: i64, fall_per_mille: i64, bump: i64) -> Vec<i64> {
    let (w, h) = (nc * s, nr * s);
    (0..w * h).map(|k| {
        let (x, y) = ((k % w) as i64, (k / w) as i64);
        10_000_000 - x * ds * fall_per_mille + bump * (((x * 7 + y * 13) % 5) - 2)
    }).collect()
}

/// The steady level the derivation predicts is the one the engine settles at.
#[test]
fn steady_level_matches_the_engine_on_a_slope() {
    let (nc, s, ds) = (24usize, 4usize, 400i64);
    // A square map so `Routing` (square) applies; walls on three sides, open at +x.
    let fall = std::env::var("FALL").ok().and_then(|v| v.parse().ok()).unwrap_or(10);
    let z = plane(nc, nc, s, ds, fall, 0);
    let mut g = Grid::from_samples(nc, nc, s, &z, ds * s as i64, 16, 4);
    g.open = Open { x1: true, ..Default::default() };
    if std::env::var("NOADV").is_ok() { g.advect = false }
    let rain = 30_000; // µm/h
    for _ in 0..30 { g.advance(60_000, rain); }
    // The flow on a smooth plane pulses (roll waves): compare the mean over 10 minutes.
    let mut mean = vec![0i128; nc * nc];
    for _ in 0..600 { g.advance(1_000, rain); for (a, &m) in mean.iter_mut().zip(&g.m) { *a += m as i128 } }
    let mean: Vec<i64> = mean.iter().map(|a| (a / 600) as i64).collect();
    let r = Routing::new(&block_means(&z, nc * s, s), nc, g.dx);
    let (acc, _) = r.accumulate();
    let area = (g.dx * g.dx) as i128;
    let mut worst = 0f64;
    for i in [4usize, 8, 12, 16, 20] {
        let c = 12 * nc + i;
        let q = acc[c] as i128 * area * rain as i128 / (3_600 << 20);
        let (l0, l) = steady_level(&g, c, &r.outs[c], q, g.n_milli);
        let pred = (g.cells[c].wet(l).1 - g.cells[c].wet(l0).1) * g.strip_area();
        let have = mean[c] - g.cells[c].wet(l0).1 * g.strip_area();
        let e = have as f64 / pred as f64 - 1.0;
        println!("column {i}: contributing {:.1} cells, live storage engine {:.3} L, predicted {:.3} L ({:+.1} %)", acc[c] as f64 / (1 << 20) as f64, have as f64 / 1e9, pred as f64 / 1e9, 100.0 * e);
        worst = worst.max(e.abs());
    }
    assert!(worst < 0.10, "steady storage off by {:.0} %", 100.0 * worst);
}

/// A table that gives every column the same n at every level runs exactly as
/// that n set for the whole grid (the lookup changes nothing else).
#[test]
fn constant_table_equals_global_n() {
    let (nc, s, ds) = (16usize, 4usize, 400i64);
    let z = plane(nc, nc, s, ds, 20, 3_000);
    let mk = || { let mut g = Grid::from_samples(nc, nc, s, &z, ds * s as i64, 16, 4); g.open = Open { x1: true, ..Default::default() }; g };
    let mut a = mk(); a.n_milli = 100;
    let mut b = mk().with_subgrid(vec![vec![(0, 100), (i64::MAX / 4, 100)]; nc * nc]);
    for _ in 0..5 { a.advance(60_000, 30_000); b.advance(60_000, 30_000); }
    assert_eq!(a.hash(), b.hash());
    let mut c = mk();
    for _ in 0..5 { c.advance(60_000, 30_000); }
    assert_ne!(a.hash(), c.hash(), "n 0.1 must differ from 0.035");
}

/// Floor sills change nothing on a grid with one strip per sample (the
/// reference's 1.6 m columns), so the reference is the same with or without them.
#[test]
fn floor_sills_change_nothing_at_full_resolution() {
    let (nc, s, ds) = (16usize, 4usize, 400i64);
    let z = plane(nc, nc, s, ds, 20, 3_000);
    let mk = || { let mut g = Grid::from_samples(nc, nc, s, &z, ds * s as i64, 16, 4); g.open = Open { x1: true, ..Default::default() }; g };
    let mut a = mk();
    let mut b = mk().with_floor_sills();
    for _ in 0..5 { a.advance(60_000, 30_000); b.advance(60_000, 30_000); }
    assert_eq!(a.hash(), b.hash());
    // With quantile strips on a slope they do change the flow.
    let mk16 = || { let mut g = Grid::from_samples(4, 4, 16, &plane(4, 4, 16, ds, 20, 3_000), ds * 16, 16, 16); g.open = Open { x1: true, ..Default::default() }; g };
    let (mut c, mut d) = (mk16(), mk16().with_floor_sills());
    for _ in 0..5 { c.advance(60_000, 30_000); d.advance(60_000, 30_000); }
    assert_ne!(c.hash(), d.hash());
}

/// The derivation with pools and lifted small hollows on bumpy ground: books
/// exact every minute, nothing negative, and the same result on 1 and 4
/// threads (derivation and run).
#[test]
fn derived_grid_books_exact_and_thread_independent() {
    let (n, ds, s) = (128usize, 400i64, 16usize);
    let z: Vec<i64> = (0..n * n).map(|k| {
        let (x, y) = ((k % n) as i64, (k / n) as i64);
        20_000_000 - x * ds * 30 - y * ds * 10 + 40_000 * (((x * 7 + y * 13) % 11) - 5) + 150_000 * (((x / 9 + y / 7) % 3) - 1)
    }).collect();
    let run = |threads: usize| -> (u64, i128) {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| {
            let fine = water::subgrid::Fine::new(&z, n, ds, 4, 4, 35);
            // As the valley runs it: level pools for hollows of 1 m³ and up
            // (here), smaller ones out of the stage curve, floor sills, tables.
            let tree = water::pools::Tree::build(&z, n);
            let min_full = 1_000_000_000_000 / (ds * ds);
            let zf = tree.filled_small(&z, min_full);
            let mut g = Grid::from_samples(n / s, n / s, s, &zf, ds * s as i64, 16, 16).with_floor_sills();
            let t = fine.tables(&g, &zf, n, s, 4);
            assert!(t.iter().any(|t| !t.is_empty()));
            g = g.with_subgrid(t).with_pools_min(&tree, min_full, s, ds * ds);
            g.lift_small = true;
            let p = g.pools.as_ref().unwrap();
            assert!(!p.tree.nodes.is_empty() && p.hold.iter().any(|&h| h > 0), "needs both bodies and small hollows");
            g.open = Open { x0: true, x1: true, y0: true, y1: true };
            for minute in 0..20 {
                g.advance(60_000, if minute < 10 { 50_000 } else { 0 });
                assert_eq!(g.ledger(), 0, "books");
                assert!(g.first_negative().is_none());
                assert_eq!(g.stats.negative, 0);
            }
            (g.hash(), g.books.outflow)
        })
    };
    let (a, b) = (run(1), run(4));
    assert!(a.1 > 0);
    assert_eq!(a, b);
}
