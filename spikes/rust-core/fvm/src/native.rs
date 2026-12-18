//! The CPU's native version: an `I` is an i64, a `W` an i128.

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct I(i64);
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct W(i128);

impl I {
    pub const ZERO: I = I(0);
    #[inline] pub fn from_words(lo: u32, hi: u32) -> I { I(((hi as u64) << 32 | lo as u64) as i64) }
    #[inline] pub fn lo(self) -> u32 { self.0 as u32 }
    #[inline] pub fn hi(self) -> u32 { (self.0 as u64 >> 32) as u32 }
    #[inline] pub fn to_i64(self) -> i64 { self.0 }
    #[inline] pub fn from_i64(v: i64) -> I { I(v) }
}
impl W {
    #[inline] pub fn to_i128(self) -> i128 { self.0 }
    #[inline] pub fn from_i128(v: i128) -> W { W(v) }
}

/// An operation's result; in a debug build (tests), a panic where it
/// overflowed, as fv-core's plain i64/i128 operators do. Release builds
/// wrap, as the GPU's words do.
#[inline]
#[track_caller]
fn chk<T>((v, over): (T, bool), op: &str) -> T {
    debug_assert!(!over, "fvm: {op} overflows");
    let _ = op;
    v
}

#[inline] pub fn i(v: i32) -> I { I(v as i64) }
#[inline] pub fn add(a: I, b: I) -> I { I(chk(a.0.overflowing_add(b.0), "+")) }
#[inline] pub fn sub(a: I, b: I) -> I { I(chk(a.0.overflowing_sub(b.0), "-")) }
#[inline] pub fn neg(a: I) -> I { I(chk(a.0.overflowing_neg(), "neg")) }
#[inline] pub fn isneg(a: I) -> bool { a.0 < 0 }
#[inline] pub fn iszero(a: I) -> bool { a.0 == 0 }
#[inline] pub fn lt(a: I, b: I) -> bool { a.0 < b.0 }
#[inline] pub fn le(a: I, b: I) -> bool { a.0 <= b.0 }
#[inline] pub fn gt0(a: I) -> bool { a.0 > 0 }
#[inline] pub fn min(a: I, b: I) -> I { if a.0 < b.0 { a } else { b } }
#[inline] pub fn max(a: I, b: I) -> I { if b.0 < a.0 { a } else { b } }
#[inline] pub fn abs(a: I) -> I { I(chk(a.0.overflowing_abs(), "abs")) }
/// The low 64 bits of a × b.
#[inline] pub fn mul(a: I, b: I) -> I { I(chk(a.0.overflowing_mul(b.0), "*")) }
#[inline] pub fn muli(a: I, b: i32) -> I { I(chk(a.0.overflowing_mul(b as i64), "*")) }
/// a / b, truncating toward zero.
#[inline] pub fn div(a: I, b: I) -> I { I(chk(a.0.overflowing_div(b.0), "/")) }
#[inline] pub fn divi(a: I, b: i32) -> I { I(chk(a.0.overflowing_div(b as i64), "/")) }

#[inline] pub fn widen(a: I) -> W { W(a.0 as i128) }
#[inline] pub fn narrow(a: W) -> I { I(a.0 as i64) }
/// a × b exactly. In WebAssembly a 64 × 64 → 128-bit multiply is a slow
/// library call, so there it multiplies in 64 bits when the product surely
/// fits (the operands' sizes in bits sum to at most 63): the same result.
#[inline]
fn wmul(a: i64, b: i64) -> i128 {
    #[cfg(target_arch = "wasm32")]
    if a.unsigned_abs().leading_zeros() + b.unsigned_abs().leading_zeros() >= 65 { return a.wrapping_mul(b) as i128 }
    a as i128 * b as i128
}
#[inline] pub fn mulw(a: I, b: I) -> W { W(wmul(a.0, b.0)) }
#[inline] pub fn wadd(a: W, b: W) -> W { W(chk(a.0.overflowing_add(b.0), "+")) }
#[inline] pub fn wsub(a: W, b: W) -> W { W(chk(a.0.overflowing_sub(b.0), "-")) }
#[inline] pub fn wdiv(a: W, b: W) -> W { W(div128(a.0, b.0)) }
/// a × b / d through 128 bits, narrowed to 64 (units::mul_div).
#[inline] pub fn mul_div(a: I, b: I, d: I) -> I { I(div128(wmul(a.0, b.0), d.0 as i128) as i64) }
/// a × b / d1 / d2, each step truncating.
#[inline] pub fn mul_div2(a: I, b: I, d1: I, d2: I) -> I { I(div128(div128(wmul(a.0, b.0), d1.0 as i128), d2.0 as i128) as i64) }

/// fv-core's `div_i128`: 64-bit division when both fit (same result).
#[inline]
fn div128(n: i128, d: i128) -> i128 {
    if let (Ok(a), Ok(b)) = (i64::try_from(n), i64::try_from(d)) {
        if b != 0 && !(a == i64::MIN && b == -1) { return (a / b) as i128 }
    }
    n / d
}

/// Exact ⌊√v⌋ for v ≥ 0, in integers.
#[inline]
pub fn isqrt(v: I) -> I {
    if v.0 <= 0 { return I(0) }
    let mut r = (v.0 as u64).isqrt();
    while r * r > v.0 as u64 { r -= 1 }
    I(r as i64)
}

/// a × 2³² / d, truncating (as `mul_div(a, 2³², d)`).
#[inline] pub fn shl32_div(a: I, d: I) -> I { I(div128((a.0 as i128) << 32, d.0 as i128) as i64) }

/// The same operations, always wrapping (what the GPU's words do): the
/// reference the per-operation fuzz compares the words against, on any
/// operands.
pub mod wrapping {
    pub use super::*;
    #[inline] pub fn add(a: I, b: I) -> I { I(a.0.wrapping_add(b.0)) }
    #[inline] pub fn sub(a: I, b: I) -> I { I(a.0.wrapping_sub(b.0)) }
    #[inline] pub fn neg(a: I) -> I { I(a.0.wrapping_neg()) }
    #[inline] pub fn abs(a: I) -> I { I(a.0.wrapping_abs()) }
    #[inline] pub fn mul(a: I, b: I) -> I { I(a.0.wrapping_mul(b.0)) }
    #[inline] pub fn muli(a: I, b: i32) -> I { I(a.0.wrapping_mul(b as i64)) }
    #[inline] pub fn div(a: I, b: I) -> I { I(a.0.wrapping_div(b.0)) }
    #[inline] pub fn divi(a: I, b: i32) -> I { I(a.0.wrapping_div(b as i64)) }
    #[inline] pub fn wadd(a: W, b: W) -> W { W(a.0.wrapping_add(b.0)) }
    #[inline] pub fn wsub(a: W, b: W) -> W { W(a.0.wrapping_sub(b.0)) }
}
