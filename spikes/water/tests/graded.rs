//! Work order 12: graded stage curves (`Curve::from_samples_graded`,
//! `Grid::from_samples_graded`).

use water::{Curve, Grid, Open};

/// The strips double from one sample, then share the rest equally; the
/// weights add up to the samples, and the volume below any level is the
/// strips' (each strip's mean, weighted by its sample count).
#[test]
fn graded_strips_double_from_one_sample() {
    let s: Vec<i64> = (0..4_096).map(|i| (i * 37 % 4_096) as i64 * 1_000).collect();
    let c = Curve::from_samples_graded(s.clone(), 16);
    let w: Vec<i64> = (0..16).map(|i| c.weight(i + 1) - c.weight(i)).collect();
    assert_eq!(&w[..9], &[1, 2, 4, 8, 16, 32, 64, 128, 256]);
    assert_eq!(c.weight(16), 4_096);
    // The lowest strip is the lowest sample.
    assert_eq!(c.z[0], *s.iter().min().unwrap());
    // Volume below a level: Σ over strips below it of weight × (level − mean).
    let eta = 1_000_000;
    let (wn, sum) = c.wet(eta);
    let n = c.z.partition_point(|&z| z < eta);
    let direct: i64 = (0..n).map(|i| w[i] * (eta - c.z[i])).sum();
    assert_eq!(sum, direct);
    assert_eq!(wn, c.weight(n));
}

/// A channel crossing only the corner of a column: with equal strips its
/// lowest strip is the mean of the lowest sixteenth of the column, banks
/// included, far above the channel's bed; graded strips keep the bed.
#[test]
fn a_channel_in_a_corner_keeps_its_bed() {
    let s = 64;
    // Banks at 8 m; a channel 3.8 m deep in the column's +x+y corner (about 100 samples).
    let z: Vec<i64> = (0..s * s).map(|k| { let (x, y) = (k % s, k / s); if x + y > 2 * s - 16 { 3_800_000 } else { 8_000_000 } }).collect();
    let eq = Curve::from_samples(z.clone(), 16);
    let gr = Curve::from_samples_graded(z, 16);
    assert!(eq.z[0] > 5_000_000, "equal strips: lowest {}", eq.z[0]);
    assert_eq!(gr.z[0], 3_800_000);
}

/// A graded grid's level gives back the mass put in (stage ∘ mass_at), and a
/// storm over bumpy ground keeps its books exact with nothing negative.
#[test]
fn graded_grid_books_exact() {
    let (nc, s) = (8usize, 16usize);
    let w = nc * s;
    let z: Vec<i64> = (0..w * w).map(|k| { let (x, y) = ((k % w) as i64, (k / w) as i64); 10_000_000 - x * 4_000 + ((x * 7 + y * 13) % 11) * 20_000 }).collect();
    let mut g = Grid::from_samples_graded(nc, nc, s, &z, 400 * s as i64, 16, 16);
    for c in 0..nc * nc {
        for d in [100, 5_000, 50_000, 300_000] {
            let eta = g.cells[c].z[0] + d;
            g.m[c] = g.mass_at(c, eta);
            assert!((g.stage(c) - eta).abs() <= 1, "column {c}: {} against {eta}", g.stage(c));
        }
        g.m[c] = 0;
    }
    g.open = Open { x1: true, ..Default::default() };
    let l0 = g.ledger();
    for _ in 0..10 { g.advance(60_000, 30_000); assert_eq!(g.ledger(), l0); assert!(g.first_negative().is_none()) }
    assert_eq!(g.stats.negative, 0);
    assert!(g.books.outflow > 0);
}
