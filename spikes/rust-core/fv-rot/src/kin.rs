//! Kinetics: first-order decay with integer rates, and the modifiers that
//! scale it (temperature, moisture, oxygen). All per-step arithmetic is
//! integer; the modifier tables are built once with libm, as fv-core's own
//! `tables` are (design note §3).

use fv_core::cell::Cell;
use fv_core::substance::*;
use fv_core::units::*;
use std::sync::OnceLock;

/// Fixed point for modifiers: 1.0 = 2¹⁶.
pub const ONE: i64 = 1 << 16;
/// A Julian year in ms.
pub const YEAR_MS: i128 = 31_557_600_000;
/// A day in ms.
pub const DAY_MS: i64 = 86_400_000;

/// A rate per year, Q16 (1.0 / yr = 65 536).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct PerYear(pub i64);
pub const fn per_year_milli(k_milli: i64) -> PerYear { PerYear(k_milli * ONE / 1_000) }

/// First-order decay of `pool` over `dt_ms` at `k` × `f` (f in Q16), with a
/// remainder carried in `acc` so a small pool or a slow rate still decays
/// on average at exactly its rate (no truncation stall). Never more than
/// the pool.
pub fn decay(pool: i64, k: PerYear, f: i64, dt_ms: i64, dither: u32) -> i64 {
    decay_at(pool, Rate::of(k, dt_ms), f, dither)
}

/// A rate over one step: the share of a pool it takes at f = 1, in Q48
/// (k·dt with k per year), worked out once per step so each cell's decay is
/// multiplies and shifts only (no 128-bit division per cell).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Rate(pub i128);

impl Rate {
    pub fn of(k: PerYear, dt_ms: i64) -> Rate {
        if k.0 <= 0 || dt_ms <= 0 { return Rate(0) }
        // k in Q16 per year: share = k/2¹⁶ · dt/YEAR; × 2⁴⁸.
        Rate(((k.0 as i128 * dt_ms as i128) << 32) / YEAR_MS)
    }
}

/// [`decay`] with a precomputed [`Rate`]: `pool · rate · f`, rounded by the
/// coin (`f` in Q16, so the product is Q64; the low 64 bits are the
/// fraction). Never more than the pool. Products stay under 2⁹⁷.
pub fn decay_at(pool: i64, r: Rate, f: i64, dither: u32) -> i64 {
    if pool <= 0 || f <= 0 || r.0 <= 0 { return 0 }
    let q64 = pool as i128 * r.0 * f as i128;
    let whole = q64 >> 64;
    let frac = ((q64 >> 32) & 0xFFFF_FFFF) as u32;
    (whole + (frac > dither) as i128).min(pool as i128) as i64
}

/// `total / den` (both ≥ 0), rounded up with probability equal to the
/// fraction left over, the coin being `dither` (a hash of where, when and
/// which flow: [`dither`]). Unbiased, so a small pool or a slow rate still
/// decays on average at exactly its rate, and it needs no stored remainder.
pub fn round(total: i128, den: i128, dither: u32) -> i128 {
    // The usual case (µg amounts, a denominator under 2³¹) in 64-bit
    // hardware divides: the same result, several times faster.
    if (0..1 << 62).contains(&total) && (1..1 << 31).contains(&den) {
        let (t, d) = (total as u64, den as u64);
        let frac = ((t % d) << 32) / d;
        return (t / d + (frac > dither as u64) as u64) as i128;
    }
    let q = total / den;
    let frac = (((total % den) << 32) / den) as u64;
    q + (frac > dither as u64) as i128
}

/// A deterministic coin for [`round`]: splitmix64 of the cell, the step
/// and the flow.
pub fn dither(cell: u64, step: u64, flow: u64) -> u32 {
    let mut z = cell.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ step.wrapping_mul(0xBF58_476D_1CE4_E5B9) ^ flow.wrapping_mul(0x94D0_49BB_1331_11EB);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 32) as u32
}

/// A cell's coordinates packed for [`dither`].
pub fn key(at: [usize; 3]) -> u64 { (at[2] as u64) << 42 | (at[1] as u64) << 21 | at[0] as u64 }

/// The share `k·f·dt` a step decays (Q16), to keep sub-steps small.
pub fn step_share(k: PerYear, f: i64, dt_ms: i64) -> i64 {
    (k.0 as i128 * f as i128 * dt_ms as i128 / (YEAR_MS * ONE as i128)) as i64
}

struct Tables {
    /// Decomposer temperature response by whole kelvin from 200 K, Q16.
    t_soil: Vec<i64>,
    /// What microbes keep of what they eat, ‰, by its C:N in tenths, to 500 ([`kept_of`]).
    kept: Vec<i64>,
    /// The same for humus and dead microbes ([`f_temp_humus`]).
    t_humus: Vec<i64>,
    /// The same for protein in soil ([`f_temp_protein`]).
    t_protein: Vec<i64>,
    /// Ammonia's volatility by whole kelvin from 200 K and pH in hundredths
    /// from 5.00 (`PH_N` steps of 0.05), Q16 (see [`f_nh3`]).
    nh3: Vec<i64>,
    /// 1 − e^(−x) for x from 0 to 16 in steps of 1/256, Q32 (see [`take`]).
    expm: Vec<u64>,
}
const PH0: i64 = 500;
const PH_STEP: i64 = 5;
const PH_N: usize = 101;
const T0: i64 = 200;
const TN: usize = 200;

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let mut nh3 = vec![0; TN * PH_N];
        for k in 0..TN {
            let tk = (T0 + k as i64) as f64;
            for j in 0..PH_N {
                let ph = (PH0 + PH_STEP * j as i64) as f64 / 100.0;
                nh3[k * PH_N + j] = (nh3_volatility(tk, ph) * ONE as f64).round() as i64;
            }
        }
        let (mut t_soil, mut t_humus, mut t_protein) = (vec![0; TN], vec![0; TN], vec![0; TN]);
        for (i, v) in t_soil.iter_mut().enumerate() {
            let c = (T0 + i as i64) as f64 - 273.15;
            *v = (soil_temperature_response(c) * ONE as f64).round() as i64;
            t_humus[i] = (humus_temperature_response(c) * ONE as f64).round() as i64;
            t_protein[i] = (protein_temperature_response(c) * ONE as f64).round() as i64;
        }
        Tables { t_soil, t_humus, t_protein, kept: (0..=5_000).map(|i| (carbon_kept(i as f64 / 10.0) * 1_000.0).round() as i64).collect(), nh3, expm: (0..=EXPM_N).map(|i| ((1.0 - libm::exp(-(i as f64) / 256.0)) * 4_294_967_296.0).round() as u64).collect() }
    })
}

/// How fast humus rots and microbes die by the soil's temperature, as a
/// multiple of RothC's yearly rates: 1 at 9.25 °C, not at 25 °C as in
/// [`soil_temperature_response`]. RothC-26.3's own curve, none below −5 °C
/// (Rothamsted's `RothC_Py.py`, read), as its rates were fitted with it. It has
/// no top; above 35 °C ours levels off and falls as the other one does [own].
pub fn humus_temperature_response(c: f64) -> f64 {
    if c < -5.0 { return 0.0 }
    let fade_out = if c <= 40.0 { 1.0 } else { ((55.0 - c) / 15.0).max(0.0) };
    47.91 / (libm::exp(106.06 / (c.min(35.0) + 18.27)) + 1.0) * fade_out
}

/// Decomposer activity against temperature, 1 at 25 °C: Lloyd & Taylor
/// 1994 (Functional Ecology 8:315), exp(308.56·(1/56.02 − 1/(T − 227.13)))
/// with T in kelvin, the standard fit to soil respiration; its apparent
/// Q₁₀ rises in the cold (≈ 4.5 at 5–15 °C, ≈ 2.4 at 25–35 °C), as
/// Kirschbaum 1995 found. None below −5 °C (frozen water), a plateau from
/// 35 °C, falling to none at 55 °C (mesophiles die off; thermophilic
/// compost phases are a labelled gap).
pub fn soil_temperature_response(c: f64) -> f64 {
    if c <= -5.0 { return 0.0 }
    let lt = |c: f64| libm::exp(308.56 * (1.0 / 56.02 - 1.0 / (c + 273.15 - 227.13)));
    let q = lt(c.min(35.0)) / lt(25.0);
    // Fade in over the last degrees above freezing point of pore water.
    let fade_in = ((c + 5.0) / 5.0).min(1.0);
    let fade_out = if c <= 40.0 { 1.0 } else { ((55.0 - c) / 15.0).max(0.0) };
    q * fade_in * fade_out
}

/// How fast protein in soil is broken down against temperature, 1 at 25 °C.
/// It changes far less with warmth than decomposers' breathing does: binding
/// to the soil's minerals holds it back (Noll, Zhang, Zheng, Hu & Wanek 2019,
/// Soil Biol. Biochem. 133:37: Q₁₀ of 0.8–1.1 in forest, 1.2–1.4 in pasture
/// and 1.6–2.2 in cropland soils between 5 and 25 °C, and 1.53 for the
/// enzymes). Q₁₀ 1.5 here [approx], held to what microbes stand at the ends
/// as [`soil_temperature_response`] is.
pub fn protein_temperature_response(c: f64) -> f64 {
    let within = c.clamp(0.0, 35.0);
    // (That curve against itself held in the same range: its fades alone.)
    let fades = soil_temperature_response(c) / (libm::exp(308.56 * (1.0 / 56.02 - 1.0 / (c.clamp(-5.0, 35.0) + 273.15 - 227.13))) / libm::exp(308.56 * (1.0 / 56.02 - 1.0 / (298.15 - 227.13))));
    libm::pow(1.5, (within - 25.0) / 10.0) * fades
}

/// The share of the carbon they eat that microbes build into themselves, by
/// the C:N (mass) of plant litter: 4.5 × (C:N)^−0.76, from how 55 kinds of litter
/// lost carbon and nitrogen in the field (Manzoni, Jackson, Trofymow & Porporato
/// 2008, Science 321:684, read). They fit the N:C at which litter stops taking
/// nitrogen in as 0.45 × (N:C at the start)^0.76 (figure 3A, R² 0.88); over
/// their microbes' N:C of 0.1, that is this share. On food poor in nitrogen
/// microbes breathe more of it out. Never over 0.60, the most that thermodynamics
/// allows (Sinsabaugh and others 2013, Ecology Letters 16:930, abstract read).
///
/// Three things of ours that aren't theirs: they fix the share by what the litter
/// was at the start, where ours goes on changing with what is left of it; we use
/// it for blood (C:N 3) too, richer than any of their litter (0.03 to 3 %
/// nitrogen); and the 0.60 isn't in their fit.
pub fn carbon_kept(cn: f64) -> f64 { if cn <= 0.0 { 0.6 } else { (4.5 * libm::pow(cn, -0.76)).min(0.6) } }

/// How steeply rot slows with depth, a cm [U] ([`slower_with_depth`]).
const SLOWER: f64 = 0.06;

/// How fast everything rots `cm` below the ground's surface against the top 23
/// cm taken as a whole, which RothC's rates are for: the average over those is
/// 1, so the very top goes faster than that. The curve is RothPC-1's logistic
/// one, 1/(1 + e^(s·(cm − 10))) (Jenkinson & Coleman 2008, Eur. J. Soil Sci.
/// 59:400; the paper is closed to us, its form is as others restate it).
///
/// `s` 0.06 a cm is [U]: 0.04 to 0.08 in restatements. Where others fitted it to
/// Australian soils it came to 0.06 under crops and 0.08 under sown pasture;
/// under native pasture to 0.14, which is the edge of what they let it be, not
/// a fit (Van Kretschmar et al. 2025, MODSIM, table 3, read). They give it no
/// unit, and that theirs is this `s` is our reading. It is fitted together with
/// the carbon that moves down, which ours doesn't.
pub fn slower_with_depth(cm: f64) -> f64 { slower_at(cm, SLOWER) }

/// [`slower_with_depth`] at any steepness `s` (for tests).
#[doc(hidden)]
pub fn slower_at(cm: f64, s: f64) -> f64 {
    // The curve's integral from 0 to 23 cm, in closed form.
    let upto = |x: f64| x - libm::log(1.0 + libm::exp(s * (x - 10.0))) / s;
    23.0 / (upto(23.0) - upto(0.0)) / (1.0 + libm::exp(s * (cm - 10.0)))
}

/// How fast humus rots and microbes die in soil under living plants against
/// bare soil: RothC's 0.6 (`RMF_PC` in Rothamsted's `RothC_Py.py`, read), Q16.
pub const UNDER_PLANTS: i64 = ONE * 6 / 10;

/// How readily ammonium in a moist surface escapes as ammonia, relative to
/// the same ammonium at 25 °C and pH 8.6 (the soil under an actively
/// decaying carcass, Keenan et al. 2019): the free-NH₃ share
/// 1/(1 + 10^(pKa − pH)), pKa(T) = 0.09018 + 2729.92/T (Emerson et al.
/// 1975), times Henry's-law volatility exp(−4100·(1/T − 1/298)).
fn nh3_volatility(tk: f64, ph: f64) -> f64 {
    if tk < 273.15 { return 0.0 }
    let free = |tk: f64, ph: f64| 1.0 / (1.0 + libm::pow(10.0, 0.09018 + 2729.92 / tk - ph));
    let henry = |tk: f64| libm::exp(-4100.0 * (1.0 / tk - 1.0 / 298.15));
    free(tk, ph) * henry(tk) / (free(298.15, 8.6) * henry(298.15))
}

/// [`nh3_volatility`] at `t` and `ph_centi` (pH × 100), Q16, from a table
/// built once (whole kelvin, pH to the nearest 0.05).
pub fn f_nh3(t: Temperature, ph_centi: i64) -> i64 {
    let k = (t.whole_kelvin() - T0).clamp(0, TN as i64 - 1) as usize;
    let j = ((ph_centi - PH0 + PH_STEP / 2) / PH_STEP).clamp(0, PH_N as i64 - 1) as usize;
    tables().nh3[k * PH_N + j]
}

const EXPM_N: usize = 16 * 256;

/// 1 − e^(−x) for x in Q32 (from 0; 1 above 16), Q32, from a table built
/// once and read linearly between points 1/256 apart.
pub fn one_minus_exp_q32(x_q32: i128) -> u64 {
    if x_q32 <= 0 { return 0 }
    if x_q32 >= 16i128 << 32 { return 1 << 32 }
    let x = x_q32 as u64;
    let i = (x >> 24) as usize; // whole 1/256ths
    let frac = x & 0xFF_FFFF;
    let t = &tables().expm;
    let (a, b) = (t[i], t[(i + 1).min(EXPM_N)]);
    a + (((b - a) as u128 * frac as u128) >> 24) as u64
}

/// What a first-order loss at rate `r` (a [`Rate`] over the step) times
/// `f` (Q16, any size) takes from `pool` over the step, exactly
/// 1 − e^(−r·f) of it however long the step (so a fast loss on a long
/// slow-clock step is right, not capped), rounded by the coin. The share
/// is read from a table built once (Q32, linear between points 1/256
/// apart), so the step stays integer.
pub fn take(pool: i64, r: Rate, f: i64, dither: u32) -> i64 {
    if pool <= 0 || f <= 0 || r.0 <= 0 { return 0 }
    // x = r·f in Q32 (r is Q48, f Q16).
    let share = one_minus_exp_q32((r.0 * f as i128) >> 32);
    let q = pool as u128 * share as u128;
    let whole = (q >> 32) as i64;
    let rest = (q & 0xFFFF_FFFF) as u32;
    (whole + (rest > dither) as i64).min(pool)
}

/// [`soil_temperature_response`] at temperature `t`, Q16.
pub fn f_temp(t: Temperature) -> i64 {
    let k = t.whole_kelvin() - T0;
    if k < 0 { return 0 }
    tables().t_soil[(k as usize).min(TN - 1)]
}

/// [`humus_temperature_response`] at temperature `t`, Q16.
pub fn f_temp_humus(t: Temperature) -> i64 {
    let k = t.whole_kelvin() - T0;
    if k < 0 { return 0 }
    tables().t_humus[(k as usize).min(TN - 1)]
}

/// [`protein_temperature_response`] at temperature `t`, Q16.
pub fn f_temp_protein(t: Temperature) -> i64 {
    let k = t.whole_kelvin() - T0;
    if k < 0 { return 0 }
    tables().t_protein[(k as usize).min(TN - 1)]
}

/// [`carbon_kept`], ‰, of matter holding `n` of nitrogen in `carbon` (the
/// same unit, any size).
pub fn kept_of(carbon: i128, n: i128) -> i64 {
    if carbon <= 0 { return 0 }
    tables().kept[if n <= 0 { 5_000 } else { (carbon * 10 / n).clamp(0, 5_000) as usize }]
}

/// Decomposer activity against how wet the matter is, Q16, from the water
/// held as a share of what the cell's pores could hold (water-filled pore
/// space, WFPS, in per mille). Linn & Doran 1984: activity rises from
/// nothing in dry matter to a peak around 60 % WFPS, then falls as water
/// shuts out air (to 0.3 when saturated, the anaerobic part).
pub fn f_wet(wfps_permille: i64) -> i64 { along(&[(0, 0), (50, 0), (550, 1_000), (650, 1_000), (1_000, 300)], wfps_permille) }

/// The same for humus and dead microbes in soil, as it dries by RothC's rule,
/// since the rates are RothC's: full speed until 44.4 % of the water that plants
/// can have is gone, then in a line down to 0.2 at the wilting point
/// (Rothamsted's `RothC_Py.py`, read). The ends of that water are fv-plants':
/// field capacity 700 ‰ of the pores, wilting 300 ‰. RothC goes no drier; from
/// there ours falls to nothing at 50 ‰ [own]. Wetter than field capacity, water
/// shuts out the air: 0.3 when full (Linn & Doran 1984).
pub fn f_wet_humus(wfps_permille: i64) -> i64 { along(&[(0, 0), (50, 0), (300, 200), (522, 1_000), (700, 1_000), (1_000, 300)], wfps_permille) }

/// Along straight lines between points (‰, ‰), as Q16; the last point's beyond.
fn along(pts: &[(i64, i64)], at: i64) -> i64 {
    let w = at.clamp(0, 1_000);
    for k in 1..pts.len() {
        let (x0, y0) = pts[k - 1];
        let (x1, y1) = pts[k];
        if w <= x1 { return (y0 + (y1 - y0) * (w - x0) / (x1 - x0).max(1)) * ONE / 1_000 }
    }
    pts[pts.len() - 1].1 * ONE / 1_000
}

/// Water-filled pore space of a cell, per mille.
pub fn wfps(c: &Cell, subs: &[Substance]) -> i64 {
    let cap = c.water_capacity(subs).0;
    if cap <= 0 { return 0 }
    c.water.0 * 1_000 / cap
}

/// Wood rots only when wet enough: almost no decay below about 20 % moisture
/// on a dry-mass basis, full above about 40 % (fibre saturation is ~30 %:
/// Carll & Highley 1999; Harmon et al. 1986). Q16.
pub fn f_wood_moisture(c: &Cell) -> i64 {
    let dry = c.solid_mass().0;
    if dry <= 0 { return 0 }
    let mc = c.water.0 * 1_000 / dry; // per mille of dry mass
    ((mc - 200).clamp(0, 200) * ONE / 200).min(ONE)
}

/// Loose litter is mostly air, so its pores never fill: its moisture is
/// read as water per dry mass instead. Decomposition is held back below
/// ~30 % and runs fully from ~150 % (gravimetric; the range litterbag
/// studies report, e.g. Prescott 2010 Biogeochemistry 101:133, and the
/// moisture response used in litter models). Q16. [approx]
pub fn f_litter_moisture(c: &Cell) -> i64 {
    let dry = c.solid_mass().0;
    if dry <= 0 { return 0 }
    let mc = c.water.0 * 1_000 / dry;
    ((mc - 300).clamp(0, 1_200) * ONE / 1_200).min(ONE)
}

/// Oxygen in the cell's gas against fresh air for the same gas room, Q16
/// (Monod, half-saturation 5 % of fresh air's O₂).
pub fn f_oxygen(c: &Cell, subs: &[Substance]) -> i64 {
    let ml = c.gas_volume_ml(subs).max(0);
    let fresh = FRESH_AIR[Gas::Oxygen as usize].0 * ml / CELL_VOLUME_ML;
    if fresh <= 0 { return 0 }
    let o2 = c.gas[Gas::Oxygen as usize].0.max(0);
    let k = fresh / 20;
    // o2 / (o2 + k), scaled so fresh air gives 1 (o2 and fresh are under
    // 1 g a cell, so these fit 64 bits).
    let den = (o2 + k) as i128 * fresh.max(1) as i128;
    if den <= 0 { return 0 }
    ((o2 as i128 * (fresh + k) as i128 * ONE as i128) / den).min(ONE as i128) as i64
}

/// Product of Q16 factors.
pub fn mul(a: i64, b: i64) -> i64 { ((a as i128 * b as i128) >> 16) as i64 }
