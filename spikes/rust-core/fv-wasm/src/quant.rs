//! Numbers made small for the page (view only: the world is never
//! rounded). Light on a log scale (`light_q`, as the valley's bricks use),
//! the rest as IEEE half floats.

pub use crate::valley::{light_of, light_q};

/// `v` as an IEEE 754 half float's bits, rounded to nearest (overflow to
/// infinity, NaN kept).
pub fn half(v: f32) -> u16 {
    let b = v.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let exp = ((b >> 23) & 0xff) as i32;
    let man = b & 0x7f_ffff;
    if exp == 0xff { return sign | 0x7c00 | if man != 0 { 0x200 } else { 0 } }
    let e = exp - 127 + 15;
    if e >= 0x1f { return sign | 0x7c00 }
    if e <= 0 {
        // Subnormal (or zero): the mantissa with its leading 1, shifted.
        if e < -10 { return sign }
        let m = man | 0x80_0000;
        let shift = (14 - e) as u32;
        let half_m = m >> shift;
        let rest = m & ((1 << shift) - 1);
        let mid = 1 << (shift - 1);
        let r = half_m + u32::from(rest > mid || (rest == mid && half_m & 1 == 1));
        return sign | r as u16;
    }
    let half_m = man >> 13;
    let rest = man & 0x1fff;
    let r = ((e as u32) << 10 | half_m) + u32::from(rest > 0x1000 || (rest == 0x1000 && half_m & 1 == 1));
    sign | r as u16
}

/// [`half`]'s inverse.
pub fn of_half(h: u16) -> f32 {
    let sign = ((h & 0x8000) as u32) << 16;
    let exp = ((h >> 10) & 0x1f) as u32;
    let man = (h & 0x3ff) as u32;
    let bits = match (exp, man) {
        (0, 0) => sign,
        (0, m) => { let f = m as f32 / 1024.0 * (2.0f32).powi(-14); return if sign != 0 { -f } else { f } }
        (0x1f, 0) => sign | 0x7f80_0000,
        (0x1f, m) => sign | 0x7f80_0000 | (m << 13),
        (e, m) => sign | ((e + 127 - 15) << 23) | (m << 13),
    };
    f32::from_bits(bits)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn halves_round_trip_within_their_precision() {
        for &v in &[0.0f32, 1.0, -1.0, 0.5, 65504.0, 1e-7, 3.0e-5, 1234.567, 20.0, 1500.25, 0.02, 0.333] {
            let back = of_half(half(v));
            let tol = (v.abs() / 1024.0).max(6.0e-8);
            assert!((back - v).abs() <= tol, "{v} → {back}");
        }
        assert_eq!(of_half(half(1e6)), f32::INFINITY);
        assert!(of_half(half(f32::NAN)).is_nan());
        // Every half survives the trip back exactly.
        for h in 0..=0xffffu16 { let f = of_half(h); if !f.is_nan() { assert_eq!(half(f), h, "{h:#x}") } }
    }
}
