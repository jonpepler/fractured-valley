//! Integer maths for the stand-in world: sines from a table built with integer arithmetic only,
//! bearings, square roots, decibels and value noise. Nothing here uses floating point, so every
//! machine (native and wasm32) gets the same bits.

use crate::rng::hash;
use std::sync::OnceLock;

/// A full turn in angle units (4096ths of a turn).
pub const TURN: i32 = 4096;
/// Sines and cosines are Q12: 4096 is 1.
pub const ONE: i32 = 4096;

/// sin(2π·k/4096) for k in 0..=1024, Q12, by an integer Taylor series (Q60 in i128).
fn quarter() -> &'static [i32; 1025] {
    static T: OnceLock<[i32; 1025]> = OnceLock::new();
    T.get_or_init(|| {
        // 2π in Q60.
        const TWO_PI_Q60: i128 = 7_244_019_458_077_122_842;
        let one: i128 = 1 << 60;
        let mut t = [0i32; 1025];
        for (k, v) in t.iter_mut().enumerate() {
            let x = TWO_PI_Q60 * k as i128 / 4096; // radians, Q60
            // sin x = x - x^3/3! + x^5/5! - ... (x ≤ π/2, 12 terms is far past Q12).
            let (mut term, mut sum) = (x, x);
            for n in 1..12i128 {
                term = -term * x / one * x / one / ((2 * n) * (2 * n + 1));
                sum += term;
            }
            *v = ((sum * 4096 + one / 2) / one) as i32;
        }
        t
    })
}
/// sin of an angle in 4096ths of a turn, Q12.
pub fn sin(a: i32) -> i32 {
    let a = a.rem_euclid(TURN);
    let q = quarter();
    match a / 1024 { 0 => q[a as usize], 1 => q[(2048 - a) as usize], 2 => -q[(a - 2048) as usize], _ => -q[(4096 - a) as usize] }
}
pub fn cos(a: i32) -> i32 { sin(a + 1024) }

/// tan(2π·k/4096)·4096 for k in 0..=512 (0..45°), for `bearing`.
fn tans() -> &'static [i64; 513] {
    static T: OnceLock<[i64; 513]> = OnceLock::new();
    T.get_or_init(|| { let mut t = [0i64; 513]; for (k, v) in t.iter_mut().enumerate() { *v = sin(k as i32) as i64 * 4096 / cos(k as i32).max(1) as i64; } t })
}
/// The bearing (4096ths of a turn, 0 north, clockwise; y grows southwards) of a vector.
pub fn bearing(dx: i64, dy: i64) -> i32 {
    if dx == 0 && dy == 0 { return 0; }
    // East is +x, north is −y.
    let (e, n) = (dx, -dy);
    let (ae, an) = (e.abs(), n.abs());
    // The angle from the nearer axis, 0..512.
    let (num, den) = if ae <= an { (ae, an) } else { (an, ae) };
    let r = num * 4096 / den;
    let t = tans();
    let k = match t.binary_search(&r) { Ok(k) => k, Err(k) => if k > 0 && (k == 513 || r - t[k - 1] <= t[k] - r) { k - 1 } else { k.min(512) } } as i32;
    // Angle from north, 0..1024, in the quadrant.
    let a = if ae <= an { k } else { 1024 - k };
    match (e >= 0, n >= 0) { (true, true) => a, (true, false) => 2048 - a, (false, false) => 2048 + a, (false, true) => (4096 - a) % 4096 }
}
/// A step of `len` along a bearing: (dx, dy), rounded.
pub fn along(b: i32, len: i64) -> (i64, i64) {
    let (s, c) = (sin(b) as i64, cos(b) as i64);
    ((len * s + s.signum() * 2048) / 4096, (-len * c - c.signum() * 2048) / 4096)
}

pub fn isqrt(n: u64) -> u64 {
    if n < 2 { return n; }
    let mut x = 1u64 << ((64 - n.leading_zeros()).div_ceil(2));
    loop { let y = (x + n / x) / 2; if y >= x { return x; } x = y; }
}
pub fn dist(dx: i64, dy: i64) -> i64 { isqrt((dx * dx + dy * dy) as u64) as i64 }

/// 20·log10(n) in tenths of a decibel (n ≥ 1), from the bit length and a 16-step table.
pub fn db20(n: u64) -> i32 {
    if n <= 1 { return 0; }
    // 20·log10(2) = 6.0206 dB a doubling; within an octave, 20·log10(1 + k/16) in tenths.
    const FRAC: [i32; 16] = [0, 5, 10, 15, 19, 23, 28, 32, 35, 39, 43, 46, 49, 53, 56, 59];
    let b = 63 - n.leading_zeros() as i32;
    let k = if b >= 4 { ((n >> (b - 4)) & 15) as usize } else { ((n << (4 - b)) & 15) as usize };
    b * 602 / 10 + FRAC[k]
}

/// Smooth value noise in 0..1000 at a point (any integer units), lattice spacing `scale`.
pub fn noise(seed: u64, salt: u64, x: i64, y: i64, scale: i64) -> i32 {
    let (gx, gy) = (x.div_euclid(scale), y.div_euclid(scale));
    let (fx, fy) = (x.rem_euclid(scale) * 1024 / scale, y.rem_euclid(scale) * 1024 / scale);
    // Smoothstep 3t² − 2t³ in Q10.
    let s = |t: i64| (3 * t * t * 1024 - 2 * t * t * t) / (1024 * 1024);
    let (sx, sy) = (s(fx), s(fy));
    let v = |i: i64, j: i64| (hash(seed, i as u64, j as u64, salt) % 1001) as i64;
    let a = v(gx, gy) * (1024 - sx) + v(gx + 1, gy) * sx;
    let b = v(gx, gy + 1) * (1024 - sx) + v(gx + 1, gy + 1) * sx;
    ((a * (1024 - sy) + b * sy) / (1024 * 1024)) as i32
}

/// A number in 0..m from the seeded hash (the only chance there is).
pub fn roll(seed: u64, a: u64, b: u64, salt: u64, m: u64) -> u64 { hash(seed, a, b, salt) % m.max(1) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trig_and_bearings() {
        assert_eq!(sin(0), 0); assert_eq!(sin(1024), 4096); assert_eq!(sin(2048), 0); assert_eq!(sin(3072), -4096);
        assert_eq!(cos(0), 4096);
        assert!((sin(512) - 2896).abs() <= 1);
        assert_eq!(bearing(0, -10), 0); assert_eq!(bearing(10, 0), 1024); assert_eq!(bearing(0, 10), 2048); assert_eq!(bearing(-10, 0), 3072);
        assert_eq!(bearing(10, -10), 512);
        for b in (0..4096).step_by(37) { let (dx, dy) = along(b, 100_000); assert!((bearing(dx, dy) - b).abs() <= 1, "{b}"); }
        assert_eq!(isqrt(1_000_000), 1000);
        assert!((db20(1000) - 600).abs() <= 3, "{}", db20(1000));
    }
}
