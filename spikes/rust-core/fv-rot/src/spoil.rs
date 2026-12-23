//! Spoilage: the organisms that make flesh and food go off, as a count.
//!
//! Their mass is negligible (10⁹ cells per g is ~1 mg/g), so their count is
//! a label, not matter: ln(cells per g) in 1/256 units, growing at a rate
//! set by temperature (the square-root model) and water activity (the gamma
//! concept). When they bloom, the matter itself rots (`lib.rs`: decay is
//! gated by [`bloom`]). Guilds are generic: "bacteria on flesh", "mould on
//! starch". No species, no pathogen: food-safety illness is WO21's
//! abstract Food route, fed from this count (design note §6).
//!
//! Sources (decomposition note §2, §5):
//! - Ratkowsky et al. 1982 (J. Bacteriol. 149:1): √μ = b(T − Tmin), so
//!   μ(T) = μ_ref·((T − Tmin)/(T_ref − Tmin))².
//! - Huss 1995 / Nixon 1971: fish keeping time ∝ 1/(1 + 0.1T)², i.e.
//!   Tmin = −10 °C for psychrotrophic spoilage bacteria.
//! - Zwietering et al. 1992 (J. Food Prot. 55:973) gamma concept: growth
//!   scales with (a_w − a_w,min)/(1 − a_w,min).
//! - Thresholds: flesh is spoiled at ~10⁷–10⁸ cells/g from 10³ (Nychas et
//!   al. 2008; Gram & Huss 1996); bread shows mould at a few mm colony.

use crate::kin::ONE;
use crate::Kind;
use crate::Stage;
use fv_core::cell::Cell;
use fv_core::substance::Substance;
use crate::subs;
use fv_core::units::*;

/// ln(10) in 1/256 units.
pub const LN10: i32 = 589;

#[derive(Copy, Clone, Debug)]
pub struct Guild {
    /// Count when fresh, at spoilage, and at most (ln cells/g × 256).
    pub start: i32,
    pub spoiled: i32,
    pub max: i32,
    /// Growth rate at `t_ref`, ln-units per day × 256.
    pub mu_ref: i64,
    /// Cardinal temperatures, m°C: none below `t_min`, ref, none above `t_max`.
    pub t_min: i64,
    pub t_ref: i64,
    pub t_max: i64,
    /// Lowest water activity it grows at, per mille.
    pub aw_min: i64,
}

/// Bacteria on flesh: 10³ → spoiled at 10^7.5 → 10^9.5 cells/g. μ at 0 °C
/// set so spoilage takes 11.5 days at 0 °C (cod 9–15 d in ice, Huss Table
/// 6.7), hence 5.9 d at 4 °C (meat 4–8 d), 1.8 d at 15 °C, 0.9 d at 25 °C.
pub const FLESH: Guild = Guild {
    start: 3 * LN10, spoiled: 15 * LN10 / 2, max: 19 * LN10 / 2,
    // 4.5 decades (10.36 ln) in 11.5 days.
    mu_ref: 10_362 * 256 / 11_500,
    t_min: -10_000, t_ref: 0, t_max: 40_000,
    aw_min: 910,
};

/// Mould on bread or cooked grain: 10 → visible at 10⁶ → 10⁸ (spores and
/// hyphae per g, a progress measure). First visible mould in 5 days at
/// 22 °C on fresh bread (a_w ≈ 0.96, so μ_ref is set for γ = 0.8; Legan
/// 1993: 3–7 d); Tmin −2 °C (Penicillium's cardinal minimum, about −2 to
/// +5 °C, Pitt & Hocking 2009) gives 2.8 d at 30 °C and ~16× slower at
/// 4 °C [approx]. Moulds grow down to a_w 0.80.
pub const FOOD: Guild = Guild {
    start: LN10, spoiled: 6 * LN10, max: 8 * LN10,
    mu_ref: 11_513 * 256 * 5 / (5_000 * 4),
    t_min: -2_000, t_ref: 22_000, t_max: 40_000,
    aw_min: 800,
};

pub fn guild(kind: Kind) -> Guild { if kind == Kind::Food { FOOD } else { FLESH } }

/// Water activity from moisture (water per dry mass, per mille), a generic
/// sorption isotherm for starchy and protein foods [approx: dry grain at
/// 14 % ≈ 0.65, fresh bread at ~60 % of dry mass ≈ 0.96, flesh at ≥ 200 %
/// ≈ 0.99].
pub fn water_activity(mc_permille: i64) -> i64 {
    let pts: [(i64, i64); 7] = [(0, 0), (100, 500), (140, 650), (200, 800), (300, 900), (600, 960), (2_000, 990)];
    let m = mc_permille.max(0);
    for k in 1..pts.len() {
        let (x0, y0) = pts[k - 1];
        let (x1, y1) = pts[k];
        if m <= x1 { return y0 + (y1 - y0) * (m - x0) / (x1 - x0) }
    }
    990
}

/// The dry matter a cell's water is held by. Fat itself takes up none:
/// adipose tissue's water is in its cells and fibres, ~1/20 of its dry
/// mass, which are as wet as flesh.
pub fn wettable(c: &Cell, subs: &[Substance]) -> i64 {
    let dry = c.solid_mass().0;
    if subs::is_fat(subs, c.substance) { dry / 20 } else { dry }
}

/// The water a cell's tissue holds, ‰ of the dry matter that takes it up
/// ([`wettable`]).
pub fn moisture(c: &Cell, subs: &[Substance]) -> i64 {
    (c.water.0.max(0) as i128 * 1_000 / wettable(c, subs).max(1) as i128).min(i64::MAX as i128) as i64
}

/// The gamma factor for water, Q16.
pub fn f_water(g: Guild, c: &Cell, subs: &[Substance]) -> i64 {
    if c.solid_mass().0 <= 0 { return 0 }
    let aw = water_activity(moisture(c, subs));
    ((aw - g.aw_min).max(0) * ONE / (1_000 - g.aw_min).max(1)).min(ONE)
}

/// The square-root temperature factor relative to `t_ref`, Q16 (can exceed 1).
pub fn f_temp(g: Guild, t: Temperature) -> i64 {
    let c = t.0 - 273_150; // m°C
    if c <= g.t_min || c >= g.t_max + 5_000 { return 0 }
    let c = c.min(g.t_max);
    let x = (c - g.t_min) as i128;
    let r = (g.t_ref - g.t_min).max(1) as i128;
    (x * x * ONE as i128 / (r * r)) as i64
}

/// Grows the count over `dt` ms (with `fw` the water factor, Q16).
pub fn grow(g: Guild, load: i32, t: Temperature, fw: i64, dt: i64, dither: u32) -> i32 {
    if load >= g.max { return g.max }
    let rate = g.mu_ref as i128 * f_temp(g, t) as i128 * fw as i128; // ×2³² per day
    let den = crate::kin::DAY_MS as i128 * (ONE as i128) * (ONE as i128);
    let d = crate::kin::round(rate * dt as i128, den, dither);
    (load as i128 + d).min(g.max as i128) as i32
}

/// How far the bloom has gone, Q16: 0 until the count passes halfway to
/// spoiled, 1 at the most (the matter rots as the organisms bloom).
pub fn bloom(g: Guild, load: i32) -> i64 {
    let from = (g.start + g.spoiled) / 2;
    if load <= from { return 0 }
    ((load - from) as i64 * ONE / (g.max - from).max(1) as i64).min(ONE)
}

/// The mean of [`bloom`] over a step in which the count grew from `from`
/// to `to`, Q16. The count grows linearly in time within a step (constant
/// temperature and wetness), so this is the exact time-average of the gate
/// over the step, not its value at the step's end: the bloom ramp takes
/// only a day or two at 20 °C, and gating a whole day-long step by the
/// evening's count rotted a carcass ~half a day early (+10 % respired over
/// a week against minute steps).
pub fn bloom_over(g: Guild, from: i32, to: i32) -> i64 {
    if to <= from { return bloom(g, to) }
    let lo = (g.start + g.spoiled) / 2;
    let r = (g.max - lo).max(1) as i64;
    // ∫ clamp(u/r, 0, 1) du, × 2r: 0, u², 2ru − r².
    let h = |load: i32| { let u = (load - lo) as i64; if u <= 0 { 0 } else if u < r { u * u } else { 2 * r * u - r * r } };
    ((h(to) - h(from)) * ONE / (2 * r * (to - from) as i64)).clamp(0, ONE)
}

/// The share of a step of `dt` ms (Q16) before the count, growing from
/// `load` as [`grow`] would, reaches `target`: ONE if it doesn't within the
/// step, 0 if it is there already.
pub fn share_before(g: Guild, load: i32, target: i32, t: Temperature, fw: i64, dt: i64) -> i64 {
    if load >= target { return 0 }
    let rate = g.mu_ref as i128 * f_temp(g, t) as i128 * fw as i128;
    let d = rate * dt as i128; // load units × DAY_MS × 2³²
    if d <= 0 { return ONE }
    let need = (target - load) as i128 * crate::kin::DAY_MS as i128 * (ONE as i128) * (ONE as i128);
    if need >= d { return ONE }
    (need * ONE as i128 / d) as i64
}

/// How much of a carcass's outside still shows hide and hair, 0 … 255, by
/// the soft tissue left (per mille). Skin slippage and hair loss start in
/// early decomposition, before or with bloat, and run through active decay
/// (Megyesi et al. 2005's scoring), leaving patches of hide and tufts of
/// hair on the remains. Simplified here: whole until a fifth is gone.
pub fn fur(left_permille: i64) -> u8 {
    const WHOLE: i64 = 800; // still whole above this
    const BARE: i64 = 300; // patches only below this
    const TUFTS: i64 = 40;
    if left_permille >= WHOLE { return 255 }
    if left_permille <= BARE { return TUFTS as u8 }
    (TUFTS + (255 - TUFTS) * (left_permille - BARE) / (WHOLE - BARE)) as u8
}

/// A carcass's (or store's) stage from its count and the share left.
pub fn stage(g: Guild, load: i32, left_permille: i64) -> Stage {
    if load < g.spoiled { return Stage::Fresh }
    // By the soft tissue left, placed against Megyesi et al. 2005's stages
    // (ADD base 0 °C) for a carcass open to insects at 20 °C: bloat to ~80
    // ADD, active decay to ~190 ADD as the larvae feed, advanced decay
    // (sagging, caved in) to ~700 ADD, then dry remains and bone.
    match left_permille {
        750.. => Stage::Bloat,
        250..=749 => Stage::Active,
        60..=249 => Stage::Advanced,
        _ => Stage::Dry,
    }
}

/// A carcass's cell is drawn as bone once less than this of its soft tissue
/// is left (the start of [`Stage::Dry`]), and as dark remains from the start
/// of [`Stage::Advanced`], or sooner if it has dried to leather: water under
/// 0.6 g a gram dry (fresh: 2.3).
pub const BONE_BELOW: i64 = 60;
pub const DARK_BELOW: i64 = 250;
pub const LEATHER_BELOW: i64 = 600;

/// The first visible spot of mould on food: 1 mm across (radius 0.5 mm,
/// in 0.1 mm).
pub const FIRST_SPOT: i32 = 5;

/// Radial growth of mould colonies on food at `FOOD.t_ref` (22 °C), in
/// 0.1 mm per day: ~3 mm a day [approx: Penicillium and Aspergillus on
/// rich media grow 2–5 mm/day at 22–25 °C, Pitt & Hocking 2009], scaled
/// by the same square-root temperature factor and water gamma as growth.
pub const SPREAD_REF: i64 = 30;

/// Grows a colony radius (0.1 mm) over `dt` ms.
pub fn spread(r: i32, t: Temperature, fw: i64, dt: i64, dither: u32) -> i32 {
    let rate = SPREAD_REF as i128 * f_temp(FOOD, t) as i128 * fw as i128; // 0.1 mm/day × 2³²
    let den = crate::kin::DAY_MS as i128 * (ONE as i128) * (ONE as i128);
    let d = crate::kin::round(rate * dt as i128, den, dither);
    (r as i128 + d).min(i16::MAX as i128) as i32
}
