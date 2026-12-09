//! Work order 15: adaptive strips and tables ended at the top rain rate.

use water::subgrid::{n_at, Fine, RAIN_TOP};
use water::{Grid, Open};

/// Ground falling 1 % along +x with small bumps, and a channel one sample
/// (40 cm) wide and 50 cm deep running down the map at a slant, x = 20 + y/3
/// (`n×n` samples, 40 cm apart): it crosses some columns only in part.
fn valley(n: usize) -> Vec<i64> {
    (0..n * n).map(|k| {
        let (x, y) = ((k % n) as i64, (k / n) as i64);
        let bed = if x == 20 + y / 3 { 500_000 } else { 0 };
        20_000_000 - x * 400 * 10 - y * 400 * 2 + 3_000 * (((x * 7 + y * 13) % 5) - 2) - bed
    }).collect()
}

/// With a tolerance no column exceeds, every column has 16 strips weighted
/// 2 of 32, and the grid runs bit for bit as a plain 16-strip grid: the
/// weighting changes nothing but the representation.
#[test]
fn adaptive_with_no_narrow_low_ground_runs_as_16_strips() {
    let (n, s, ds) = (128usize, 16usize, 400i64);
    let z = valley(n);
    let mut a = Grid::from_samples(n / s, n / s, s, &z, ds * s as i64, 16, 16);
    let mut b = Grid::from_samples_adaptive(n / s, n / s, s, &z, ds * s as i64, 16, i64::MAX / 4);
    assert_eq!(b.strips32(), 0);
    for g in [&mut a, &mut b] { g.open = Open { x1: true, ..Default::default() } }
    for _ in 0..10 { a.advance(60_000, 30_000); b.advance(60_000, 30_000); }
    assert_eq!(a.hash(), b.hash());
    assert_eq!(a.books, b.books);
}

/// A 10 cm tolerance keeps 32 strips only in columns the channel crosses,
/// where its bed is less than a 16th of the column's samples (a 16th or more
/// fills the lowest strip either way), and gives the plain slope 16. With
/// derived tables, pools and floor sills as the valley runs them: books
/// exact every minute, nothing negative, and the same on 1 and 4 threads.
#[test]
fn adaptive_strips_where_the_channel_is_books_exact_and_thread_independent() {
    let (n, s, ds) = (128usize, 16usize, 400i64);
    let z = valley(n);
    let g = Grid::from_samples_adaptive(n / s, n / s, s, &z, ds * s as i64, 16, 100_000);
    let nc = n / s;
    let bed = |c: usize| { let (i, j) = (c % nc, c / nc); (0..s * s).filter(|k| { let (x, y) = (i * s + k % s, j * s + k / s); x == 20 + y / 3 }).count() };
    assert!(g.strips32() > 0);
    for c in 0..nc * nc {
        if g.cells[c].z.len() == 32 { assert!(bed(c) > 0 && bed(c) < s * s / 16, "column {c}: {} bed samples", bed(c)) }
        if bed(c) == 0 { assert_eq!(g.cells[c].z.len(), 16, "column {c}") }
    }
    let run = |threads: usize| -> (u64, i128) {
        rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap().install(|| {
            let fine = Fine::new(&z, n, ds, 4, 4, 35);
            let tree = water::pools::Tree::build(&z, n);
            let min_full = 1_000_000_000_000 / (ds * ds);
            let zf = tree.filled_small(&z, min_full);
            let mut g = Grid::from_samples_adaptive(nc, nc, s, &zf, ds * s as i64, 16, 100_000).with_floor_sills();
            let t = fine.tables(&g, &zf, n, s, 4);
            g = g.with_subgrid(t).with_pools_min(&tree, min_full, s, ds * ds);
            g.lift_small = true;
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

/// Tables end at the top rain rate (409.6 mm/h, rung 13): at most 14 points,
/// against up to 24 up the whole ladder; above a table's top n falls back
/// towards n₀ with depth.
#[test]
fn tables_end_at_the_top_rain_rate() {
    let (n, s, ds) = (128usize, 16usize, 400i64);
    let z = valley(n);
    let mut fine = Fine::new(&z, n, ds, 4, 4, 35);
    assert!(fine.rain_top, "on by default");
    let g = Grid::from_samples(n / s, n / s, s, &z, ds * s as i64, 32, 16).with_floor_sills();
    let top = fine.rates.iter().position(|&r| r == RAIN_TOP).unwrap();
    assert_eq!(top, 13);
    let t = fine.tables(&g, &z, n, s, 4);
    assert!(t.iter().all(|t| t.len() <= top + 1));
    fine.rain_top = false;
    let full = fine.tables(&g, &z, n, s, 4);
    assert!(full.iter().any(|t| t.len() > top + 1));
    // The same points up to the top rate: only the ladder's upper rungs go.
    for (a, b) in t.iter().zip(&full) { assert_eq!(&b[..a.len()], &a[..]) }
    for (c, tc) in t.iter().enumerate() {
        if let Some(&(e, nl)) = tc.last() {
            let z0 = g.cells[c].z[0];
            let above = n_at(tc, e + 4 * (e - z0).max(1), 35, z0);
            assert!(above <= nl && above >= 35, "column {c}");
        }
    }
}

/// The other end: with a tolerance every column exceeds, every column keeps
/// 32 strips and the grid runs bit for bit as uniform 32 strips (`valley
/// --strips 32`, work order 12's setting).
#[test]
fn adaptive_with_every_column_refined_runs_as_32_strips() {
    let (n, s, ds) = (128usize, 16usize, 400i64);
    let z = valley(n);
    let mut a = Grid::from_samples(n / s, n / s, s, &z, ds * s as i64, 32, 16);
    let mut b = Grid::from_samples_adaptive(n / s, n / s, s, &z, ds * s as i64, 16, -1);
    assert_eq!(b.strips32(), (n / s) * (n / s));
    for g in [&mut a, &mut b] { g.open = Open { x1: true, ..Default::default() } }
    for _ in 0..10 { a.advance(60_000, 30_000); b.advance(60_000, 30_000); }
    assert_eq!(a.hash(), b.hash());
    assert_eq!(a.books, b.books);
}
