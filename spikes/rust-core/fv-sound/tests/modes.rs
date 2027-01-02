//! The pitches the cells' own vibrations give, against the textbook.

use fv_core::substance::{table, STONE, WOOD};
use fv_core::units::celsius;
use fv_sound::material;
use fv_sound::modes::{Lump, Ring, TAU};

fn bar(len: i32, thick: i32) -> Vec<Lump> {
    (0..len).flat_map(|x| (0..thick).flat_map(move |y| (0..thick).map(move |z| Lump { at: [x, y, z], fill: 1.0 }))).collect()
}

/// Free–free bending of a stone bar twenty times as long as it is thick:
/// Euler and Bernoulli, f = (β²/2π)·√(E/ρ)·h/(√12·L²), β = 4.730, 7.853.
#[test]
fn a_slender_bar_rings_at_the_textbook_pitch() {
    let m = material::of(STONE, &table(), 0);
    let r = Ring::of(&bar(20, 1), &m).unwrap();
    let euler = |beta: f64| beta * beta / TAU * (m.young / m.density).sqrt() * 0.1 / 12f64.sqrt() / 4.0;
    // Bending comes in equal pairs (up–down and side to side).
    let f: Vec<f64> = r.modes.iter().map(|m| m.omega / TAU).collect();
    eprintln!("euler {:.1} {:.1} Hz, cells {:.1?}", euler(4.730), euler(7.853), &f[..8]);
    assert!((f[0] / euler(4.730) - 1.0).abs() < 0.02 && (f[1] / f[0] - 1.0).abs() < 1e-3);
    assert!((f[2] / euler(7.853) - 1.0).abs() < 0.04);
}

/// The same log, longer: pitch falls near to the square of the length.
#[test]
fn a_longer_log_is_lower_as_the_square_of_its_length() {
    let m = material::of(WOOD, &table(), 120);
    let p = |n| Ring::of(&bar(n, 1), &m).unwrap().pitch();
    let (one, two) = (p(10), p(20));
    // A real 10 cm stick: a tenth of its cell, so 3.2 cm thick.
    let stick = Ring::of(&[Lump { at: [0, 0, 0], fill: 0.1 }], &m).unwrap().pitch();
    eprintln!("10 cm {stick:.0} Hz, 1 m {one:.0} Hz, 2 m {two:.0} Hz");
    assert!((3.4..4.0).contains(&(one / two)), "{}", one / two);
    assert!(stick > 4.0 * one);
}

/// A piece too big to solve cell by cell keeps its size and so its pitch.
#[test]
fn a_big_block_solved_coarsely_keeps_its_pitch() {
    let m = material::of(STONE, &table(), 0);
    let (small, big) = (Ring::of(&bar(6, 2), &m).unwrap(), Ring::of(&bar(12, 4), &m).unwrap());
    eprintln!("60x20 cm {:.0} Hz, 120x40 cm {:.0} Hz", small.pitch(), big.pitch());
    assert!((small.pitch() / big.pitch() - 2.0).abs() < 0.05);
}

/// Half as thick is half as high, for a slender bar.
#[test]
fn a_thinner_stick_is_lower() {
    let m = material::of(WOOD, &table(), 120);
    let p = |fill| Ring::of(&bar(20, 1).into_iter().map(|c| Lump { fill, ..c }).collect::<Vec<_>>(), &m).unwrap().pitch();
    let (thick, thin) = (p(1.0), p(0.25));
    eprintln!("2 m by 10 cm {thick:.0} Hz, by 5 cm {thin:.0} Hz");
    assert!((1.8..2.1).contains(&(thick / thin)));
}

/// A real block, 28 × 5 × 3 cm and 325 g, dropped on paving and recorded:
/// it rang at 1148 Hz (bending flat), 1725 (on edge) and 2695 (flat, the
/// second way). Its stiffness is unknown, but how those three stand to each
/// other depends on its shape alone.
#[test]
fn a_real_block_has_its_own_chord() {
    let subs = fv_core::world::World::new(8, 8, 8, 1, celsius(15)).subs;
    let mut m = material::of(WOOD, &subs, 80);
    m.density = 325e-3 / (0.28 * 0.05 * 0.03);
    let cells: Vec<Lump> = (0..20).map(|i| Lump { at: [i / 2, i % 2, 0], fill: 1.0 }).collect();
    let ring = Ring::of_cells(&cells, [0.028, 0.025, 0.03], &m).expect("rings");
    // Which way each mode moves the middle of the bar tells them apart: up
    // and down (flat), sideways (on edge); a twist moves it neither way.
    // (Its first twist all but shares the first bend's pitch, and the two
    // mix: pitches within 2 % count once.)
    let bends = |axis: usize| -> Vec<f64> {
        let mut v: Vec<f64> = ring.modes.iter().filter(|q| {
            let mean = |a: usize| (0..11).map(|x| { let s: f64 = ring.nodes.iter().zip(&q.phi).filter(|(n, _)| (n[0] - x as f64 * 0.028).abs() < 1e-6).map(|(_, p)| p[a]).sum(); s * s }).sum::<f64>();
            mean(axis) > 20.0 * (mean(0) + mean(1) + mean(2) - mean(axis))
        }).map(|q| q.omega / TAU).collect();
        v.dedup_by(|b, a| *b < *a * 1.02);
        v
    };
    let (flat, edge) = (bends(2), bends(1));
    for (got, heard) in [(edge[0] / flat[0], 1725.0 / 1148.0), (flat[1] / flat[0], 2695.0 / 1148.0)] {
        assert!((got / heard - 1.0f64).abs() < 0.03, "ratio {got:.3}, heard {heard:.3}");
    }
    // The engine's fir is not this hardwood: near, not equal.
    assert!((flat[0] / 1148.0 - 1.0).abs() < 0.2, "{:.0} Hz", flat[0]);
}

/// A piece with next to nothing solid left in it, or numbers that aren't any, has
/// no ringing or some, and stops nothing.
#[test]
fn a_piece_with_next_to_nothing_in_it_is_harmless() {
    let subs = fv_core::substance::table();
    let m = fv_sound::material::of(fv_core::substance::WOOD, &subs, 100);
    for fill in [1e-3, 1e-6, 1e-9, 1e-12, 1e-30, 1e-300, 0.0, f64::NAN, f64::INFINITY] {
        for n in [1, 2, 7] {
            for odd in [fill, 1.0] {
                let cells: Vec<Lump> = (0..n).map(|k| Lump { at: [k, 0, 0], fill: if k == 0 { odd } else { fill } }).collect();
                if let Some(r) = Ring::of(&cells, &m) { assert!(r.modes.len() <= 20) }
            }
        }
    }
}
