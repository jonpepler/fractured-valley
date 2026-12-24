//! The planet's climate interface.
//!
//! **Copied** from the planet worker's `fractured-valley-store/wip/planet/cube/climate.rs`
//! (the `Day` struct, the `Climate` trait, `turn_of` and `sun_dir`) and the fixed-point
//! helpers it uses from `wip/planet/cube/fv3/fixed.rs` (`md`, `dv`, `sincos`, `isqrt128`,
//! `Q30`), store commit fd2ec08, verbatim apart from this header, the `fixed` module wrapper and
//! `Day`'s last two fields (snow lying and crust, for the wildlife).
//! It **must stay in step** with those files: when the planet's interface changes, copy it again.
//! (This crate does not depend on the planet crate, which lives in the store, not this repo.)
//!
//! Note: `isqrt128` seeds its search with an f64 square root; the loops after it make the
//! result the exact integer root whatever the seed, so the answer is deterministic.

/// Fixed-point helpers (from `wip/planet/cube/fv3/fixed.rs`).
pub mod fixed {
    /// a × b / d through 128 bits, truncating toward zero (fv-gpu's `mul_div`).
    #[inline(always)]
    pub fn md(a: i64, b: i64, d: i64) -> i64 {
        match a.checked_mul(b) {
            Some(p) => p / d,
            None => dv(a as i128 * b as i128, d as i128) as i64,
        }
    }

    pub const Q30: i64 = 1 << 30;
    const TWO_PI_Q30: i128 = 6_746_518_852; // 2π × 2^30
    pub const PI_Q30: i128 = 3_373_259_426;

    /// sin and cos of `turn` (a fraction of a full turn, Q32), Q30. Taylor
    /// series on the angle reduced to an octant.
    pub fn sincos(turn: u64) -> (i64, i64) {
        let t = turn & 0xffff_ffff;
        let oct = t >> 29; // 0..7
        let r = t & ((1 << 29) - 1);
        // angle within the octant, radians Q30 (≤ π/4)
        let (a, swap_neg) = if oct & 1 == 0 { (r as i128, false) } else { (((1u64 << 29) - r) as i128, true) };
        let x = a * TWO_PI_Q30 >> 32; // radians, Q30
        let x2 = x * x >> 30;
        // sin = x − x³/6 + x⁵/120 − x⁷/5040 + x⁹/362880
        let mut s = x;
        let mut term = x;
        for k in [6i128, 20, 42, 72, 110] {
            term = -(term * x2 >> 30) / k;
            s += term;
        }
        let mut c = 1i128 << 30;
        let mut term = 1i128 << 30;
        for k in [2i128, 12, 30, 56, 90, 132] {
            term = -(term * x2 >> 30) / k;
            c += term;
        }
        let (s, c) = if swap_neg { (c, s) } else { (s, c) };
        // rotate by the octant pair (quadrant)
        let (s, c) = match oct >> 1 {
            0 => (s, c),
            1 => (c, -s),
            2 => (-s, -c),
            _ => (-c, s),
        };
        (s as i64, c as i64)
    }

    pub fn isqrt128(v: i128) -> i128 {
        if v <= 0 { return 0 }
        // seed only (the loops below make the result the exact integer root for any seed);
        // built from two u64 halves, which converts without library calls
        let u = v as u128;
        let f = ((u >> 64) as u64 as f64) * 18_446_744_073_709_551_616.0 + (u as u64) as f64;
        let mut x = f.sqrt() as u64 as i128;
        if x == 0 { x = 1 }
        while x * x > v { x -= 1 }
        while (x + 1) * (x + 1) <= v { x += 1 }
        x
    }

    /// `a / b` for i128, truncating toward zero, bit-identical to Rust's `/`
    /// (same panics on b = 0 and on i128::MIN / −1), but fast: when both fit
    /// in i64 it is one i64 division; when the quotient's magnitude fits in 64
    /// bits and |b| < 2⁶⁴ (x86-64) it is one hardware 128/64 `div` on the
    /// magnitudes with the sign restored (which is truncation toward zero);
    /// otherwise the library division.
    #[inline(always)]
    pub fn dv(a: i128, b: i128) -> i128 {
        let (a64, b64) = (a as i64, b as i64);
        if a64 as i128 == a && b64 as i128 == b && b64 != -1 && b64 != 0 { return (a64 / b64) as i128 }
        dv_wide(a, b)
    }

    #[inline(never)]
    fn dv_wide(a: i128, b: i128) -> i128 {
        #[cfg(target_arch = "x86_64")]
        {
            let (ua, ub) = (a.unsigned_abs(), b.unsigned_abs());
            if ub != 0 && ub >> 64 == 0 && ((ua >> 64) as u64) < ub as u64 {
                let (hi, lo, d) = ((ua >> 64) as u64, ua as u64, ub as u64);
                let q: u64;
                // SAFETY: hi < d, so the quotient fits in 64 bits and `div` cannot fault.
                unsafe { core::arch::asm!("div {d}", d = in(reg) d, inout("rax") lo => q, inout("rdx") hi => _, options(pure, nomem, nostack)); }
                let q = q as i128;
                return if (a < 0) != (b < 0) { -q } else { q };
            }
        }
        a / b
    }
}

use fixed::{md, sincos, isqrt128, Q30};

/// One day at one place. All integers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Day {
    pub air_mc: i64,
    pub min_mc: i64,
    pub max_mc: i64,
    pub global_j: i64,
    pub diffuse_permille: i64,
    pub rain_um: i64,
    pub snow_um: i64,
    pub rel_humidity_permille: i64,
    /// Snow lying on the ground that morning, cm (`snow_um` is what falls, as water).
    pub snow_lying_cm: i64,
    /// Whether the lying snow has thawed and frozen again since it fell.
    pub crust: bool,
}

/// The interface other systems use.
pub trait Climate {
    /// The weather of day `doy` (0..365) of `year` (0 = the first recorded year) at a place.
    fn day(&self, year: u32, doy: u16, lat_udeg: i64, lon_udeg: i64) -> Day;
    /// The sun's direction at a latitude, day and local time: Q16 unit vector, x east, y north,
    /// z up (negative z: below the horizon).
    fn sun_dir(&self, doy: u16, hour_1024: i64, lat_udeg: i64) -> [i64; 3] { sun_dir(doy, hour_1024, lat_udeg) }
}

/// A turn (2^32 = 360°) from micro-degrees.
fn turn_of(udeg: i64) -> u64 { ((udeg as i128).rem_euclid(360_000_000) * (1i128 << 32) / 360_000_000) as u64 }

/// The planet's sun direction (the model's own: 23.44° tilt, March equinox on day 79; as
/// `SPlanet::sun_vector`), in the local east/north/up frame. Q16.
pub fn sun_dir(doy: u16, hour_1024: i64, lat_udeg: i64) -> [i64; 3] {
    let sin_tilt = sincos(((23_440u64) << 32) / 360_000).0;
    let lam = (((doy as i64 - 79).rem_euclid(365) as u64) << 32) / 365;
    let sin_d = (sin_tilt as i128 * sincos(lam).0 as i128 >> 30) as i64;
    let cos_d = isqrt128((1i128 << 60) - sin_d as i128 * sin_d as i128) as i64;
    let (sp, cp) = sincos(turn_of(lat_udeg));
    // hour angle: 0 at local noon, positive in the afternoon
    let h = (((hour_1024 - 512).rem_euclid(1024)) as u64) << 22;
    let (sh, ch) = sincos(h);
    let east = -md(cos_d, sh, Q30);
    let north = md(cp, sin_d, Q30) - md(md(sp, cos_d, Q30), ch, Q30);
    let up = md(sp, sin_d, Q30) + md(md(cp, cos_d, Q30), ch, Q30);
    [east >> 14, north >> 14, up >> 14]
}
