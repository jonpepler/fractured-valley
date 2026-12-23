//! Constrained total energy expenditure ("tee9"), agreed with mind-lab so
//! both body models spend alike.
//!
//! Pontzer et al. (2016, Curr Biol 26:410–417): total expenditure rises
//! with activity at low activity and then plateaus, because the body cuts
//! its other (non-locomotor) spending to make room. Each tick a body pays
//!
//! ```text
//! BMR + N' + protected   (here, `lib::basal`)   + A   (as before: walking, …)
//! ```
//!
//! all from the store and all to heat, exact in q.
//!
//! - **BMR** ([`bmr_q`]): a person by Henry (2005, Public Health Nutr
//!   8:1133–1152), the Oxford equation for men 30–60 y, 14.2·kg + 593
//!   kcal/day, on its frame mass, scaled so
//!   the reference man (70 kg: 1 587 kcal/day = 6.64 MJ/day) is exactly
//!   [`TEE9_BMR_MW`] = 76.9 W: Henry 2005 BMR for the reference 70 kg man,
//!   the constant shared with mind-lab's tee9 (`TEE9_BMR_MW`). It is a
//!   basal rate, not mind-lab's resting burn (a body also pays N' on top
//!   of it). That is `Who::Reference`; a villager pays Henry's own
//!   equation for their sex and age ([`person_bmr_q`]). A quadruped keeps
//!   Kleiber's 3.39·M^0.75 W (`Body::basal_q`, unchanged).
//! - **A**: everything the store paid this tick beyond `basal` — walking
//!   and running (Minetti, grade included), a load's share of it, climbing
//!   (on the wall and lifting), lifting with a hand, carrying another body,
//!   kinetic energy paid by the muscles. Measured as the store's fall over
//!   the rest of the tick ([`crate::Bodies::step`]).
//! - **Ā**: the exponential mean of A over a day, `ā += (A − ā)/N`,
//!   N = [`TEE_TICKS`] (24 h of 50 ms ticks), kept exactly as the integer
//!   `Body::active_sum` = N·ā (q): `S += A − ⌊S/N⌋`, ā = ⌊S/N⌋. The low
//!   part of S is the remainder, so nothing is lost tick to tick.
//! - **N** (non-locomotor discretionary spending): [`N_AWAKE_PERMILLE`] of
//!   BMR while awake, 0 asleep. A calibration, not a measurement: with 16 h
//!   awake a still day comes to 1 + 0.75 × 16/24 = 1.5 × BMR, inside the
//!   sedentary band of FAO/WHO/UNU (2004, Human energy requirements, Table
//!   5.3: PAL 1.40–1.69; Table 5.1's worked sedentary day, with 8 h asleep,
//!   is 1.53, some walking included). Nothing makes a body sleep yet: the hook is
//!   [`awake`] (`Body::asleep`, which nothing but a caller sets).
//! - **Constraint**: `N' = N × max(0, 1000 − k·max(0, Ā − A0)/BMR)/1000`,
//!   k = [`K_PERMILLE`], A0 = [`A0_PERMILLE`] of BMR, the per-mille factor
//!   an integer (⌊k·(Ā − A0)/BMR⌋) as mind-lab computes it.
//! - **Protected** costs (thermoregulation, growth, pregnancy, lactation)
//!   are never cut: none exist in fv-body yet; the hook is [`protected_q`].
//!
//! Quadrupeds pay BMR only (N = 0): the constraint is fitted to people.

use crate::body::*;
use crate::units::*;

/// Ticks in a day: the exponential mean's time constant.
pub const TEE_TICKS: i128 = 24 * 3600 * 20;
/// The reference man's BMR, mW (Henry 2005, men 30–60 y, 70 kg:
/// 1 587 kcal/day = 6.64 MJ/day).
pub const TEE9_BMR_MW: i128 = 76_900;
/// The reference man's frame, kg.
pub const TEE9_REF_KG: i64 = 70;
/// Non-locomotor discretionary spending while awake, ‰ of BMR: a calibration
/// to a still day of 1.5 × BMR (FAO/WHO/UNU 2004; see the module docs).
pub const N_AWAKE_PERMILLE: i128 = 750;
/// Activity the body absorbs without cutting N, ‰ of BMR.
pub const A0_PERMILLE: i128 = 500;
/// How steeply N is cut above A0, ‰ of N per BMR of excess activity.
pub const K_PERMILLE: i128 = 800;

/// q per tick of 1 mW: 1 mW × 50 ms = 5×10⁻⁵ J = 2.5×10¹⁴ q.
pub const Q_PER_MW_TICK: i128 = Q_PER_UJ * 50;

/// Henry's men 30–60 y, in units of 10⁻¹⁰ kcal/day on a frame of `frame`
/// µg: 14.2 kcal/day per kg is 142 per µg in these units; 593 kcal/day is
/// 5.93×10¹².
fn henry(frame: i64) -> i128 { 142 * frame.max(0) as i128 + 5_930_000_000_000 }

/// A person's BMR, q per tick: Henry's equation scaled so 70 kg gives
/// exactly [`TEE9_BMR_MW`] (q = 76 900 × 2.5×10¹⁴ × henry(m)/henry(70 kg)).
pub fn henry_q(frame: i64) -> i128 {
    TEE9_BMR_MW * Q_PER_MW_TICK * henry(frame) / henry(TEE9_REF_KG * 1_000_000_000)
}

/// Henry (2005), Oxford equations on weight alone, kcal/day: (slope in
/// 10⁻² kcal/day per kg, intercept in 10⁻¹ kcal/day) for a woman or man of
/// `age` years. Bands are the paper's (0–3, 3–10, 10–18, 18–30, 30–60,
/// 60+), a birthday starting the next; the rate steps there, as published.
/// These are the paper's kcal coefficients, a rounded conversion of its MJ
/// ones (under 0.3 % apart); mind-lab uses the same ones.
pub fn henry_band(woman: bool, age: u8) -> (i128, i128) {
    match (woman, age) {
        (false, 0..=2) => (6100, -337), (false, 3..=9) => (2330, 5140), (false, 10..=17) => (1840, 5810),
        (false, 18..=29) => (1600, 5450), (false, 30..=59) => (1420, 5930), (false, _) => (1350, 5140),
        (true, 0..=2) => (5890, -231), (true, 3..=9) => (2010, 5070), (true, 10..=17) => (1110, 7610),
        (true, 18..=29) => (1310, 5580), (true, 30..=59) => (974, 6940), (true, _) => (1010, 5690),
    }
}

/// A person's BMR, q per tick, by who they are: the reference man's
/// [`henry_q`], or Henry's own equation for a sex and age (1 kcal = 4 184 J)
/// on a frame of `frame` µg.
pub fn person_bmr_q(who: Who, frame: i64) -> i128 {
    let (a, b) = match who {
        Who::Reference => return henry_q(frame),
        Who::Woman { age } => henry_band(true, age),
        Who::Man { age } => henry_band(false, age),
    };
    // 10⁻¹¹ kcal/day: 10⁻² kcal/day per kg is 1 per µg in these units, and
    // 10⁻¹ kcal/day is 10¹⁰. To q per tick: × 4 184 J × 5×10¹⁸ q/J ÷ 10¹¹.
    let kcal = (a * frame.max(0) as i128 + b * 10_000_000_000).max(0);
    kcal * 4_184 * 50_000_000 / TEE_TICKS
}

/// The body's BMR, q per tick: Henry for a person, Kleiber for a
/// quadruped (see [`Body::basal_q`]).
pub fn bmr_q(b: &Body) -> i128 { b.basal_q() }

/// Ā, q per tick.
pub fn abar_q(b: &Body) -> i128 { b.active_sum / TEE_TICKS }

/// Whether the body is awake. The sleep hook: nothing sets
/// [`Body::asleep`] yet but a caller (a mind, a test).
pub fn awake(b: &Body) -> bool { !b.asleep }

/// N before the constraint, q per tick: [`N_AWAKE_PERMILLE`] of BMR awake,
/// 0 asleep; 0 for a quadruped.
pub fn n_full_q(b: &Body) -> i128 {
    if b.build.plan != Plan::Biped || !awake(b) { return 0 }
    bmr_q(b) * N_AWAKE_PERMILLE / 1000
}

/// The constraint's factor, ‰: `max(0, 1000 − k·max(0, Ā − A0)/BMR)`.
pub fn n_factor_permille(b: &Body) -> i128 {
    let bmr = bmr_q(b);
    if bmr <= 0 { return 0 }
    let excess = (abar_q(b) - bmr * A0_PERMILLE / 1000).max(0);
    (1000 - K_PERMILLE * excess / bmr).max(0)
}

/// N', q per tick: N cut by the constraint.
pub fn n_q(b: &Body) -> i128 { n_full_q(b) * n_factor_permille(b) / 1000 }

/// Protected costs (thermoregulation, growth, pregnancy, lactation), q per
/// tick, never cut. The hook: none exist in fv-body yet.
pub fn protected_q(_b: &Body) -> i128 { 0 }

/// What `basal` takes from the store each tick: BMR + N' + protected, the
/// first two scaled by a person's settled posture (`rest::rate_permille`,
/// ‰ of standing: 1000 standing, so unchanged there).
pub fn resting_q(b: &Body) -> i128 {
    let k = crate::rest::rate_permille(b);
    let r = bmr_q(b) + n_q(b);
    (if k == 1000 { r } else { r * k / 1000 }) + protected_q(b)
}

/// Fold this tick's activity `a` (q, ≥ 0) into Ā: `S += A − ⌊S/N⌋`.
pub fn fold(b: &mut Body, a: i128) {
    b.active_sum += a.max(0) - b.active_sum / TEE_TICKS;
}

/// The `active_sum` of a body whose activity has been a steady `a` q per
/// tick forever (Ā = a): for starting a scene at steady state.
pub fn steady_sum(a: i128) -> i128 { a * TEE_TICKS }

/// q per tick → mW (display; rounds toward zero).
pub fn mw(q: i128) -> i128 { q / Q_PER_MW_TICK }
