//! Native arithmetic panics on overflow in a debug build (tests), as
//! fv-core's i64/i128 operators do; `native::wrapping` wraps, as the GPU's
//! words do.
#![cfg(not(feature = "soft"))]
use fvm::*;

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "fvm: + overflows")]
fn an_overflow_is_caught_in_a_debug_build() { let _ = add(I::from_i64(i64::MAX), i(1)); }

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "fvm: * overflows")]
fn a_multiply_overflow_is_caught() { let _ = muli(I::from_i64(i64::MAX / 2), 3); }

#[test]
fn the_wrapping_reference_wraps() {
    use fvm::native::wrapping as w;
    assert_eq!(w::add(I::from_i64(i64::MAX), i(1)).to_i64(), i64::MIN);
    assert_eq!(w::div(I::from_i64(i64::MIN), i(-1)).to_i64(), i64::MIN);
    assert_eq!(add(i(2), i(3)).to_i64(), 5);
}
