//! Bit-equal across thread counts.
use planet::*;

#[test]
fn same_bits_on_1_2_and_4_threads() {
    let run = |t: usize| { let mut p = Planet::new(Params::new(7)).with_threads(t); for _ in 0..3 * TPD { p.step() } (p.s, p.out) };
    let one = run(1);
    assert_eq!(one, run(2));
    assert_eq!(one, run(4));
}
