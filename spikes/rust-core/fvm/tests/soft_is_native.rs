//! With `--features soft`, the u32-word arithmetic equals native i64/i128
//! on random and edge-case operands (what the GPU computes is what the CPU does).
#![cfg(feature = "soft")]
use fvm::*;

fn next(s: &mut u64) -> u64 { *s ^= *s << 13; *s ^= *s >> 7; *s ^= *s << 17; *s }
/// Operands of every size: small, 32-bit, 48-bit, full, and edges.
fn operand(s: &mut u64) -> i64 {
    let r = next(s);
    let v = match r % 6 { 0 => (r >> 8) as i64 % 1000, 1 => (r >> 8) as u32 as i64, 2 => (r >> 16) as i64 & 0xffff_ffff_ffff, 3 => (r >> 30) as i64, 4 => [0, 1, -1, 65535, 65536, u32::MAX as i64, 1 << 32, i64::MAX / 3][(r >> 8) as usize % 8], _ => r as i64 >> (r % 40) };
    if next(s) % 2 == 0 { v } else { v.wrapping_neg() }
}
fn div128(n: i128, d: i128) -> i128 { n / d }

#[test]
fn arithmetic_matches_native() {
    let mut s = 0x9E3779B97F4A7C15u64;
    let I_ = I::from_i64;
    for _ in 0..2_000_000 {
        let (a, b, d, e) = (operand(&mut s), operand(&mut s), operand(&mut s), operand(&mut s));
        assert_eq!(add(I_(a), I_(b)).to_i64(), a.wrapping_add(b));
        assert_eq!(sub(I_(a), I_(b)).to_i64(), a.wrapping_sub(b));
        assert_eq!(mul(I_(a), I_(b)).to_i64(), a.wrapping_mul(b));
        assert_eq!(lt(I_(a), I_(b)), a < b);
        assert_eq!(mulw(I_(a), I_(b)).to_i128(), a as i128 * b as i128);
        if b != 0 && !(a == i64::MIN && b == -1) { assert_eq!(div(I_(a), I_(b)).to_i64(), a / b, "{a} / {b}") }
        if d != 0 {
            let p = a as i128 * b as i128;
            assert_eq!(mul_div(I_(a), I_(b), I_(d)).to_i64(), div128(p, d as i128) as i64, "{a}×{b}/{d}");
            assert_eq!(wdiv(mulw(I_(a), I_(b)), widen(I_(d))).to_i128(), p / d as i128);
            if d > 0 && e > 0 { assert_eq!(mul_div2(I_(a), I_(b), I_(d), I_(e)).to_i64(), (p / d as i128 / e as i128) as i64) }
        }
        if d != 0 { assert_eq!(shl32_div(I_(a), I_(d)).to_i64(), ((a as i128) << 32).checked_div(d as i128).unwrap() as i64, "{a}<<32/{d}") }
        if a >= 0 { assert_eq!(isqrt(I_(a)).to_i64(), (a as u64).isqrt() as i64, "√{a}") }
    }
}
