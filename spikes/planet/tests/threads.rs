//! Bit-equal across thread counts, at 105 km and at 26.2 km.
use planet::*;

fn same_bits(p: Params, days: i64) {
    let run = |t: usize| { let mut p = Planet::new(p.clone()).with_threads(t); for _ in 0..days * p.tpd() { p.step() } (p.s, p.out) };
    let one = run(1);
    assert_eq!(one, run(2));
    assert_eq!(one, run(4));
}

#[test]
fn same_bits_on_1_2_and_4_threads() { same_bits(Params::new(7), 3) }

/// The 26.2 km level, on a small (16-partition) world.
#[test]
fn same_bits_on_1_2_and_4_threads_at_26_km() { same_bits(Params::sized(7, 16).level(4, 40), 1) }
