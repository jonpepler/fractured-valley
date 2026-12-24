//! The fast divisions give exactly i128's/u128's `/`, on edge values and on
//! many random operands of every size.
use fvm::native::{div_i128, div_u128, long_div_by_u32, wide_div_u64};

fn edges() -> Vec<i128> {
    let mut v = vec![0, 1, -1, 2, -2, 3, 7, 1_000, 1_000_000, (1 << 32) - 1, 1 << 32, (1 << 32) + 1];
    for b in [i64::MIN as i128, i64::MAX as i128, u64::MAX as i128, i128::MIN, i128::MAX] {
        for o in [-2, -1, 0, 1, 2] { v.push(b.wrapping_add(o)) }
    }
    for s in [31, 32, 33, 62, 63, 64, 65, 95, 96, 126, 127] {
        let p = 1u128 << s;
        for o in [-1i128, 0, 1] { let x = (p as i128).wrapping_add(o); v.push(x); v.push(x.wrapping_neg()) }
    }
    v
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    /// A random i128 of a random size (so every path is hit).
    fn wide(&mut self) -> i128 {
        let bits = self.next() % 128;
        let v = ((self.next() as u128) << 64 | self.next() as u128) >> (127 - bits);
        if self.next() & 1 == 0 { v as i128 } else { (v as i128).wrapping_neg() }
    }
}

fn check_i(n: i128, d: i128) {
    if d == 0 || (n == i128::MIN && d == -1) { return }
    assert_eq!(div_i128(n, d), n / d, "{n} / {d}");
}
fn check_u(n: u128, d: u128) {
    if d == 0 { return }
    assert_eq!(div_u128(n, d), n / d, "{n} / {d}");
}

#[test]
fn edge_values_divide_exactly() {
    let e = edges();
    for &n in &e { for &d in &e { check_i(n, d); check_u(n as u128, d as u128) } }
    // The 64-bit overflow case goes the slow way and gives i128's answer.
    assert_eq!(div_i128(i64::MIN as i128, -1), -(i64::MIN as i128));
}

#[test]
fn random_operands_divide_exactly() {
    let mut r = Rng(0x9e37_79b9_7f4a_7c15);
    for _ in 0..2_000_000 {
        let (n, d) = (r.wide(), r.wide());
        check_i(n, d);
        check_u(n as u128, d as u128);
        // Divisors that fit in 64 (and 32) bits, where the wide path runs.
        let d64 = r.next() as i64 as i128 >> (r.next() % 64);
        check_i(n, d64);
        check_u(n as u128, d64 as u64 as u128);
        // Dividends just past 2⁶³ and 2⁶⁴.
        let big = (1i128 << (63 + r.next() % 3)) + (r.next() % 1_000_000) as i128;
        check_i(big, d64); check_i(-big, d64);
    }
}

#[test]
fn wide_div_declines_only_when_the_quotient_wont_fit() {
    assert_eq!(wide_div_u64(u128::MAX, u64::MAX), None);
    assert_eq!(wide_div_u64(1, 0), None);
    assert_eq!(wide_div_u64((u64::MAX as u128) << 64, u64::MAX), None);
    // A quotient that fits, by a divisor of 2³² or more: x86-64's one `div`
    // does it; elsewhere `wide_div_u64` declines by design (its long
    // division takes 32-bit digits) and `div_u128` does the 128-bit divide.
    let n = ((u64::MAX - 1) as u128) << 64 | u64::MAX as u128;
    assert_eq!(wide_div_u64(n, u64::MAX), if cfg!(target_arch = "x86_64") { Some(u64::MAX) } else { None });
    assert_eq!(n / u64::MAX as u128, u64::MAX as u128);
    assert_eq!(wide_div_u64(1 << 64, 3), Some(((1u128 << 64) / 3) as u64));
    let mut r = Rng(12345);
    for _ in 0..1_000_000 {
        let d = r.next() >> (r.next() % 64);
        let n = (r.next() as u128) << 64 | r.next() as u128;
        let n = n >> (r.next() % 128);
        match wide_div_u64(n, d) {
            Some(q) => assert_eq!(q as u128, n / d as u128),
            None => assert!(d == 0 || (n >> 64) as u64 >= d || (cfg!(not(target_arch = "x86_64")) && d >> 32 != 0)),
        }
    }
}

#[test]
fn long_division_by_32_bit_digits_is_exact() {
    let mut r = Rng(777);
    for d in [1u64, 2, 3, 10, 1_000_000, (1 << 31) + 1, u32::MAX as u64] {
        for hi in [0, d - 1, d / 2] {
            for lo in [0, 1, u64::MAX, 1 << 32, (1 << 32) - 1] {
                assert_eq!(long_div_by_u32(hi, lo, d) as u128, ((hi as u128) << 64 | lo as u128) / d as u128);
            }
        }
    }
    for _ in 0..1_000_000 {
        let d = (r.next() >> (32 + r.next() % 32)).max(1);
        let (hi, lo) = (r.next() % d, r.next() >> (r.next() % 64));
        assert_eq!(long_div_by_u32(hi, lo, d) as u128, ((hi as u128) << 64 | lo as u128) / d as u128);
    }
}
