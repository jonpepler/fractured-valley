//! Walking and running over cells.
//!
//! - The body moves toward its goal at its speed, in a straight line once it is
//!   under way.
//! - It has momentum ([`steer`]): its velocity changes by no more than its
//!   feet's grip allows ([`grip`]), so it speeds up, swings round corners and
//!   brakes, and it turns to face the way it goes at [`TURN`] at most, slowing
//!   (or standing) while what it wants is behind it. Its feet step round as it
//!   turns, at a standstill too ([`sweep`]).
//!   Told to stand, eat or do anything else but walk on, it brakes first, and
//!   does it where it stops ([`stops_at`], [`Body::next`]). In the dark a person
//!   trips on a step up it doesn't see (`sight`).
//!   What it reaches for, drinks from, climbs or pounces on it turns to face
//!   first, on the spot ([`Body::toward`]). Gaps (25 Dec 2026, owner WO24): a bird
//!   taking off faces its way at once (a second's turn would be too slow for one
//!   that flees), and so do two who hug, and one already bent, sitting or lying who takes something at its feet.
//!   Gaps (24 Dec 2026, owner WO24): a
//!   wall in the way still stops it at once from any speed, its motion heat in
//!   its legs, where it should brake (a person may break ribs on it: `bone`); a pounce straight ahead
//!   (`wild::pounce`) or a take-off (`fly::start`) starts from a stop however fast
//!   it was running. And
//!   one running swings wide of a way in beside it, so what sends it there
//!   sends it to the opening first (`tests/turning.rs`).
//! - Each tick it looks for footing in every column its way crosses
//!   (`ground::trace`, an integer grid walk, so no speed skips a column):
//!   the nearest standable cell top within a step up or down of the last
//!   (`ground::support`), with its whole height clear. None: a wall, or the
//!   box's side (it stops at the wall's edge: Blocked), or an edge (it steps
//!   off and falls). It is `Arrived` only standing at the goal.
//! - Feet are planted on cell tops for a whole stance and don't slide. The
//!   gait phase advances with distance, not time, so the stride matches the
//!   ground covered (Rosen 2014; R2 Q5).
//! - The stride grows with speed as Alexander's (1984) λ/h = 2.3 (v²/gh)^0.3.
//! - Energy: Minetti et al. (2002) net cost of walking per metre and kg on a
//!   gradient, as an integer table; vertical work is the part booked against
//!   gravity, the rest is heat. Plus basal heat every tick (`body`).
//!
//! ## Four feet (WO26)
//!
//! A quadruped (`Plan::Quadruped`) moves its centre the same way (the same
//! trace, the same footing rules), but its feet follow a gait table
//! (locomotion-body-plans.md §1.2, after Hildebrand):
//! - **Phase.** [`Gait::cycle`] runs 0 … [`GAIT_P`] over one stride and is
//!   advanced by distance: `d · GAIT_P / stride`, the stride from
//!   Alexander's λ = 2.3·h·Fr^0.3 ([`stride_q`], extended to Fr 20).
//! - **Feet.** Foot k's stride phase is `u = (cycle − offset[k]) mod 1`;
//!   it is in stance while `u < β` (duty factor). At the start of its stance
//!   a foot is planted on the support found under its hip or shoulder
//!   projected forward by `(β/2 − u)·stride`, so it is under the joint at
//!   mid-stance; it stays there (no sliding) until it lifts.
//! - **Gait choice** by Froude number Fr = v²/(g·h) of the asked speed, up
//!   the species' gait ladder (`Quad::ladder`), with hysteresis: deer and
//!   fox walk → trot at Fr 0.4 / 0.35 (horses switch at 0.35, Griffin et
//!   al. 2004; 0.35–0.5 generally), trot → gallop at 2.5 (Alexander &
//!   Jayes 1983); a hare hop → half-bound → gallop (`Build::HARE`); each
//!   back down at 80 %.
//!   A switch keeps the phase and moves each foot's offset toward the new
//!   gait's by at most [`OFFSET_STEP`] a tick, the shorter way round the
//!   circle, and β toward the new gait's by [`DUTY_STEP`]: no pop. No foot
//!   goes back in its stride for it, and each keeps how far it went on
//!   itself (`Gait::went`) and what β was: what its load is booked over, and
//!   whether it came down.
//!   Gaps: a tick in which the stride goes on by nothing while β still
//!   shifts loads no foot for it (rare); a person's β changing in
//!   mid-stance isn't counted so (`biped_gait` keeps no β of before; a
//!   bird's never changes).
//! - **β** by rung and Fr ([`duty_for`]): deer and fox walk 0.8 → 0.6 at
//!   the trot switch; trot 0.6 → 0.35 at the gallop switch; gallop 0.38 →
//!   0.2 at three times it (WO26's ranges; Humphreys et al. 2023 Table I).
//! - **Stride** [`stride_for`]: Alexander's, or longer where a species'
//!   stride frequency cap (`Quad::max_hz`, the hare's) would be passed.
//! - **Energy.** Taylor, Heglund & Maloiy (1982, J Exp Biol 97:1–21), 62
//!   species: Ė/M = 10.7·M^−0.316·v + 6.03·M^−0.303 (W/kg, M in kg, v in
//!   m/s; their 0.533 and 0.300 mL O₂ s⁻¹ kg⁻¹ at 20.1 J/mL). The speed
//!   term is the cost per metre ([`cot_mj_per_kg_m`]); the intercept less
//!   the basal rate the body already pays (Kleiber, [`Body::basal_q`]) is
//!   paid as a postural cost each moving tick. On a slope the per-metre
//!   cost is scaled by Minetti's curve (walk for a walk, run for the rest),
//!   C(i)/C(0) — a person's slope shape, for now — and is never less than
//!   the work against gravity.

use crate::body::*;
use crate::ground;
use crate::units::*;
use fv_core::world::World;

/// `a / b` (rounding toward zero, as `/` does), in 64-bit arithmetic when
/// both fit (every walking tick's numbers do): the same answer as 128-bit
/// division, a fraction of the cost, most of all in wasm.
#[inline]
pub(crate) fn div(a: i128, b: i128) -> i128 {
    if let (Ok(x), Ok(y)) = (i64::try_from(a), i64::try_from(b)) {
        if y != 0 && !(x == i64::MIN && y == -1) { return (x / y) as i128 }
    }
    a / b
}

/// ⌊√n⌋, exactly [`isqrt`] (integer only), in 64-bit arithmetic when
/// `n` < 2⁶².
#[inline]
pub fn sqrt_floor(n: i128) -> i128 {
    if n > 0 && n < 1 << 62 { return isqrt_u64(n as u64) as i128 }
    isqrt(n)
}

/// Minetti's walking cost at gradient `g_permille` (‰), mJ/kg/m, from the
/// polynomial in integers (‰ powers scaled down step by step).
pub fn minetti_walk(g_permille: i64) -> i64 {
    let i = g_permille.clamp(-450, 450) as i128;
    // Coefficients ×10 (J/kg/m), i in ‰: everything × 10¹⁵, then → mJ.
    let p = |k: u32| i.pow(k);
    let num = 2805 * p(5) - 587 * p(4) * 1000 - 768 * p(3) * 1_000_000 + 519 * p(2) * 1_000_000_000 + 196 * i * 1_000_000_000_000 + 25 * 1_000_000_000_000_000;
    (num / 10_000_000_000_000) as i64 // ×100 / 10^15 → mJ
}

/// Running (Minetti 2002): C(i) = 155.4i⁵ − 30.4i⁴ − 43.3i³ + 46.3i² + 19.5i + 3.6.
pub fn minetti_run(g_permille: i64) -> i64 {
    let i = g_permille.clamp(-450, 450) as i128;
    let p = |k: u32| i.pow(k);
    let num = 1554 * p(5) - 304 * p(4) * 1000 - 433 * p(3) * 1_000_000 + 463 * p(2) * 1_000_000_000 + 195 * i * 1_000_000_000_000 + 36 * 1_000_000_000_000_000;
    (num / 10_000_000_000_000) as i64
}

/// Above this speed a person runs (Froude number v²/(g·leg) ≈ 0.5).
pub fn run_speed(leg_um: i64) -> i64 {
    // v = √(0.5·g·leg), in µm/tick: g·leg = G·leg (µm²/tick²).
    sqrt_floor(div(G as i128 * leg_um as i128, 2)) as i64
}

/// Stride (two steps) at speed `v` µm/tick for hip height `leg` µm, µm:
/// Alexander's λ = 2.3·leg·(v²/(g·leg))^0.3, from a table of Froude
/// numbers (the 0.3 power as an integer lookup).
pub fn stride(v: i64, leg: i64) -> i64 {
    // (Fr)^0.3 ×1000 at Fr = 0.05, 0.1, … 2.0 (40 entries), precomputed.
    const POW03: [i64; 40] = [
        407, 501, 566, 617, 660, 697, 730, 760, 787, 812, 836, 858, 879, 899, 917, 935, 952, 969, 985, 1000,
        1015, 1029, 1043, 1056, 1069, 1082, 1094, 1106, 1118, 1129, 1141, 1151, 1162, 1173, 1183, 1193, 1203, 1212, 1222, 1231,
    ];
    let fr_x20 = div(v as i128 * v as i128 * 20, G as i128 * leg as i128) as usize; // Fr × 20
    let p = POW03[fr_x20.clamp(1, 40) - 1];
    div(23 * leg as i128 * p as i128, 10_000) as i64
}

/// Body `b`'s stride at `v`: [`stride`], a person's shorter in the dark (`sight`).
pub fn stride_of(b: &Body, v: i64) -> i64 {
    let l = stride(v, b.build.leg);
    if b.light >= crate::sight::BRIGHT { l } else { l * (1_000_000 - 91 * crate::sight::dark(b.light)) / 1_000_000 }
}

/// One stride in [`Gait`] units (phases, offsets, duty factors).
pub const GAIT_P: i64 = 1_000_000;
/// How far each foot's offset may move toward a new gait's in a tick
/// (2.5 % of a stride: half a stride in 20 ticks, 1 s).
pub const OFFSET_STEP: i64 = 25_000;
/// How far β may move in a tick.
pub const DUTY_STEP: i64 = 20_000;

/// Froude number v²/(g·leg) × 1000 at `v` µm/tick for hip height `leg` µm.
pub fn froude_permille(v: i64, leg: i64) -> i64 {
    div(v as i128 * v as i128 * 1000, G as i128 * leg.max(1) as i128) as i64
}

/// Fr^0.3 × 1000 for Fr × 1000 = `fr`, from 0.05 to 20, linear between
/// table points (0.05 apart to 2, then 0.5 apart).
fn pow03(fr: i64) -> i64 {
    const LO: [i64; 40] = [
        407, 501, 566, 617, 660, 697, 730, 760, 787, 812, 836, 858, 879, 899, 917, 935, 952, 969, 985, 1000,
        1015, 1029, 1043, 1056, 1069, 1082, 1094, 1106, 1118, 1129, 1141, 1151, 1162, 1173, 1183, 1193, 1203, 1212, 1222, 1231,
    ];
    const HI: [i64; 37] = [
        1231, 1316, 1390, 1456, 1516, 1570, 1621, 1668, 1712, 1753, 1793, 1830, 1866, 1900, 1933, 1965, 1995, 2025, 2053,
        2081, 2107, 2133, 2159, 2183, 2207, 2231, 2253, 2276, 2297, 2319, 2340, 2360, 2380, 2400, 2419, 2438, 2456,
    ];
    let fr = fr.clamp(50, 20_000);
    if fr < 2_000 {
        let (i, f) = ((fr / 50) as usize, fr % 50);
        LO[i - 1] + (LO[i] - LO[i - 1]) * f / 50
    } else if fr < 20_000 {
        let (i, f) = (((fr - 2_000) / 500) as usize, (fr - 2_000) % 500);
        HI[i] + (HI[i + 1] - HI[i]) * f / 500
    } else { HI[36] }
}

/// A quadruped's stride at speed `v` µm/tick for hip height `leg` µm, µm:
/// Alexander's λ = 2.3·h·Fr^0.3 (Alexander 1976; locomotion-body-plans.md
/// §1.3), over Fr 0.05 … 20 (a gallop's long strides). Bipeds use
/// [`stride`], unchanged.
pub fn stride_q(v: i64, leg: i64) -> i64 {
    div(23 * leg as i128 * pow03(froude_permille(v, leg)) as i128, 10_000) as i64
}

/// The gait for Froude number `fr` (× 1000) from gait `cur`, up the
/// species' [`Ladder`]: up a rung at each rung's start, down at 80 % of
/// it. A gait not on the ladder counts as its first rung.
pub fn choose_gait(q: &Quad, cur: GaitKind, fr: i64) -> GaitKind {
    let r = q.ladder.rungs();
    let mut l = r.iter().position(|g| g.kind == cur).unwrap_or(0);
    while l + 1 < r.len() && fr >= r[l + 1].fr { l += 1 }
    while l > 0 && fr < r[l].fr * 8 / 10 { l -= 1 }
    r[l].kind
}

/// The duty factor β (in [`GAIT_P`] units) of gait `kind` at Froude `fr`:
/// its rung's β, from `duty[0]` at the rung's start to `duty[1]` at the
/// next rung's (the last rung: at three times its own), linear between.
/// For deer and foxes ([`Ladder::three`]) exactly the old walk/trot/gallop
/// formulas.
pub fn duty_for(q: &Quad, kind: GaitKind, fr: i64) -> i64 {
    let r = q.ladder.rungs();
    let l = r.iter().position(|g| g.kind == kind).unwrap_or(0);
    let lo = r[l].fr;
    let span = if l + 1 < r.len() { r[l + 1].fr - lo } else { 2 * lo }.max(1);
    let [d0, d1] = r[l].duty;
    let pm = d0 - (fr - lo).clamp(0, span) * (d0 - d1) / span;
    pm * (GAIT_P / 1000)
}

/// A quadruped's stride at speed `v` µm/tick: [`stride_q`], or longer
/// where that would mean more than [`Quad::max_hz`] strides a second
/// (stride = v / f).
pub fn stride_for(q: &Quad, v: i64, leg: i64) -> i64 {
    let s = stride_q(v, leg);
    if q.max_hz <= 0 { return s }
    // v µm/tick × 20 ticks/s ÷ (max_hz/1000) Hz.
    s.max(div(v as i128 * 20_000, q.max_hz as i128) as i64)
}

/// Foot `k`'s stride phase `u` (0 … [`GAIT_P`]) and whether it is in stance.
pub fn foot_phase(g: &Gait, k: usize) -> (i64, bool) {
    let u = (g.cycle - g.offsets[k]).rem_euclid(GAIT_P);
    (u, u < g.duty)
}

/// `a` moved toward `b` round the [`GAIT_P`] circle by at most `back` or
/// `on`, the shorter way (ties go forward).
fn toward_circ(a: i64, b: i64, back: i64, on: i64) -> i64 {
    let d = (b - a).rem_euclid(GAIT_P);
    let d = if d > GAIT_P / 2 { d - GAIT_P } else { d };
    (a + d.clamp(-back, on)).rem_euclid(GAIT_P)
}

/// Linear interpolation in a table of values at masses 2^(k/4 − 6) kg,
/// k = 0 … 72 (quarter octaves, 15.6 g … 4 t), for `mass` µg; clamped at
/// the ends. Within 0.2 % of the power laws below.
fn by_octave(t: &[i64; 73], mass: i64) -> i64 {
    // 2^(j/4) × 10⁶.
    const Q: [i128; 5] = [1_000_000, 1_189_207, 1_414_214, 1_681_793, 2_000_000];
    // Mass in units of 2⁻¹⁶ kg: 2⁻⁶ kg is 2¹⁰ units.
    let x = mass.max(0) as i128 * 65_536 / 1_000_000_000;
    if x < 1 << 10 { return t[0] }
    let oct = 127 - x.leading_zeros() as i64 - 10;
    if oct >= 18 { return t[72] }
    let base = 1i128 << (oct + 10);
    let j = (0..4).rev().find(|&j| x * 1_000_000 >= base * Q[j]).unwrap_or(0);
    let (lo, hi) = (base * Q[j], base * Q[j + 1]);
    let k = (oct * 4) as usize + j;
    t[k] + ((t[k + 1] - t[k]) as i128 * (x * 1_000_000 - lo) / (hi - lo)) as i64
}

/// Taylor, Heglund & Maloiy (1982) incremental cost of transport,
/// 10.7·M^−0.316 J/kg/m, in mJ/kg/m (a 25 kg deer 3.9 J/kg/m, a 6 kg fox
/// 6.1, a 30 g mouse 32).
pub fn cot_mj_per_kg_m(mass: i64) -> i64 {
    const T: [i64; 73] = [
        39823, 37701, 35692, 33790, 31990, 30285, 28671, 27144, 25697, 24328, 23032, 21804, 20642, 19542, 18501, 17515, 16582, 15698, 14862,
        14070, 13320, 12610, 11938, 11302, 10700, 10130, 9590, 9079, 8595, 8137, 7704, 7293, 6905, 6537, 6188, 5859, 5546, 5251,
        4971, 4706, 4455, 4218, 3993, 3780, 3579, 3388, 3208, 3037, 2875, 2722, 2577, 2439, 2309, 2186, 2070, 1960, 1855,
        1756, 1663, 1574, 1490, 1411, 1336, 1264, 1197, 1133, 1073, 1016, 962, 910, 862, 816, 772,
    ];
    by_octave(&T, mass)
}

/// Taylor, Heglund & Maloiy's zero-speed intercept, 6.03·M^−0.303 W/kg
/// (postural and resting cost while moving), mW/kg.
pub fn intercept_mw_per_kg(mass: i64) -> i64 {
    const T: [i64; 73] = [
        21261, 20174, 19142, 18163, 17234, 16352, 15516, 14722, 13969, 13254, 12576, 11933, 11323, 10744, 10194, 9673, 9178, 8708, 8263,
        7840, 7439, 7059, 6698, 6355, 6030, 5722, 5429, 5151, 4888, 4638, 4400, 4175, 3962, 3759, 3567, 3384, 3211, 3047,
        2891, 2743, 2603, 2470, 2343, 2224, 2110, 2002, 1900, 1802, 1710, 1623, 1540, 1461, 1386, 1315, 1248, 1184, 1124,
        1066, 1012, 960, 911, 864, 820, 778, 738, 700, 665, 631, 598, 568, 539, 511, 485,
    ];
    by_octave(&T, mass)
}

/// Kleiber's basal rate, 3.39·M^−0.25 W/kg, mW/kg.
pub fn kleiber_mw_per_kg(mass: i64) -> i64 {
    const T: [i64; 73] = [
        9588, 9182, 8793, 8420, 8063, 7721, 7394, 7080, 6780, 6493, 6217, 5954, 5701, 5460, 5228, 5006, 4794, 4591, 4396,
        4210, 4031, 3860, 3697, 3540, 3390, 3246, 3109, 2977, 2851, 2730, 2614, 2503, 2397, 2295, 2198, 2105, 2016, 1930,
        1848, 1770, 1695, 1623, 1554, 1488, 1425, 1365, 1307, 1252, 1199, 1148, 1099, 1052, 1008, 965, 924, 885, 848,
        812, 777, 744, 713, 682, 654, 626, 599, 574, 550, 526, 504, 483, 462, 443, 424,
    ];
    by_octave(&T, mass)
}

/// The integer direction from `a` to `b`, scaled to `len`, and the distance.
pub fn toward(a: [i64; 2], b: [i64; 2], len: i64) -> ([i64; 2], i64) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let dist = sqrt_floor(d[0] as i128 * d[0] as i128 + d[1] as i128 * d[1] as i128) as i64;
    if dist == 0 { return ([0, 0], 0) }
    ([div(d[0] as i128 * len as i128, dist as i128) as i64, div(d[1] as i128 * len as i128, dist as i128) as i64], dist)
}

/// How far above or below the soles' support a standing foot finds its
/// own, µm (10 cm), and a walking foot's next plant (20 cm).
pub const STAND_SEARCH: i64 = 100_000;
pub const STEP_SEARCH: i64 = 200_000;

/// Plant both feet under a standing body, side by side across its heading.
/// A foot with no support under it (within [`STAND_SEARCH`] of the soles)
/// isn't planted: the other carries the weight.
pub fn stand_feet(b: &mut Body, w: &World) {
    if let Plan::Quadruped(q) = b.build.plan { return stand_quad(b, w, &q) }
    if let Plan::Bird(_) = b.build.plan { return crate::fly::stand_feet(b, w) }
    let c = b.feet_cell();
    let side = [-b.facing[1], b.facing[0]];
    for (k, s) in [(0usize, 1i64), (1, -1)] {
        let at = [b.pos[0] + side[0] * s * 100, b.pos[1] + side[1] * s * 100, b.pos[2]];
        let cell = cell_of([at[0], at[1], at[2] - 1]);
        // (Put down on the tips of the grass, its feet are on those till it lets itself down: `support_check`.)
        let tips = |x: i64, y: i64| ground::solid(w, [x, y, c[2] - 1]) && ground::rooted(w, [x, y, c[2] - 1]);
        b.feet[k] = ground::support_of(b, w, cell[0], cell[1], c[2] - 1, cells_floor(STAND_SEARCH), cells_floor(STAND_SEARCH))
            .filter(|_| !tips(c[0], c[1])).or_else(|| (tips(c[0], c[1]) && tips(cell[0], cell[1])).then_some(c[2] - 1))
            .map(|z| Plant { cell: [cell[0], cell[1], z], at: [at[0], at[1], ground::top_um(z)] });
    }
}

/// A standing quadruped: each foot under its hip or shoulder, on the
/// support there within a step of the soles' row.
fn stand_quad(b: &mut Body, w: &World, q: &Quad) {
    let z = b.feet_cell()[2] - 1;
    for k in 0..4 { let p = quad_plant(b, w, q, k, 0, z, cells_floor(STAND_SEARCH), cells_floor(STAND_SEARCH)); b.set_foot(k, p) }
}

/// Where the hip or shoulder of quadruped foot `k` is, µm ahead of and to the left
/// of its middle.
pub fn hip(q: &Quad, k: usize) -> (i64, i64) {
    (if k == LF || k == RF { q.body / 2 } else { -q.body / 2 }, if k == LH || k == LF { q.half_width } else { -q.half_width })
}

/// Where quadruped foot `k` goes: under its hip (hind) or shoulder (fore),
/// `ahead` µm further the way it goes ([`reach`]), on the support within a step of
/// row `z` (`up`, `down` rows).
#[allow(clippy::too_many_arguments)]
fn quad_plant(b: &Body, w: &World, q: &Quad, k: usize, ahead: i64, z: i64, up: i64, down: i64) -> Option<Plant> {
    let f = b.facing;
    let side = [-f[1], f[0]];
    let (along, across) = hip(q, k);
    let on = reach(b, along, across);
    let (along, across) = (along + ahead * on[0] / 1000, across + ahead * on[1] / 1000);
    let at = [b.pos[0] + div(f[0] as i128 * along as i128 + side[0] as i128 * across as i128, 1000) as i64,
              b.pos[1] + div(f[1] as i128 * along as i128 + side[1] as i128 * across as i128, 1000) as i64];
    let c = [at[0].div_euclid(CELL), at[1].div_euclid(CELL)];
    ground::support_of(b, w, c[0], c[1], z, up, down).map(|fz| Plant { cell: [c[0], c[1], fz], at: [at[0], at[1], ground::top_um(fz)] })
}

/// Stop: motion to heat (through the legs), feet planted, standing.
pub fn stop(b: &mut Body, w: &World) {
    b.set_velocity_muscle([0; 3]);
    b.turn = 0;
    b.toward = None;
    stand_feet(b, w);
    b.mode = Mode::Stand;
}

/// This tick's way toward `goal` at `speed` (µm/tick, > 0): the velocity,
/// the heading (scaled to 1000), the distance left, and whether the goal
/// is reached this tick. A speed too small to move along the heading moves
/// at least 1 µm along its larger axis, so every walk ends.
pub fn velocity(here: [i64; 2], goal: [i64; 2], speed: i64) -> ([i64; 2], [i64; 2], i64, bool) {
    let (dir, dist) = toward(here, goal, 1000);
    if dist <= speed.max(1) { return ([goal[0] - here[0], goal[1] - here[1]], dir, dist, true) }
    let d = [goal[0] - here[0], goal[1] - here[1]];
    let mut v = [div(d[0] as i128 * speed as i128, dist as i128) as i64, div(d[1] as i128 * speed as i128, dist as i128) as i64];
    if v == [0, 0] { if d[0].abs() >= d[1].abs() { v[0] = d[0].signum() } else { v[1] = d[1].signum() } }
    (v, dir, dist, false)
}

/// The most a body's velocity changes in a tick, in any direction, µm/tick
/// ([`grip`]): an animal's, 0.6 g. Polo horses' sharpest turns fit a friction of 0.6
/// from 1 to 12 m/s (r = 0.96), all inside 0.7 (Tan & Wilson 2011, Proc. R. Soc. B
/// 278:2105-2111, read in full on PubMed Central). \[approx\] The same for speeding
/// up and slowing, and on any ground. Known gap (25 Dec 2026, owner WO24): borrowed
/// from horses for every animal: no figure was found for a hare or a roe, which stop
/// from 19 m/s in 30 m here; and polo ponies at 19 m/s brake at only about 1.2 m/s²
/// (Williams et al. 2009, from the lead's review, not read), so 0.6 g isn't backed at
/// speed. Next source: Wilson et al. 2018, Nature 554:183. Cheetahs speed up at up to 7.5 m/s² (Wilson et al. 2013,
/// Biol. Lett. 9:20130620).
pub const GRIP: i64 = 6 * G / 10;
/// A person's, 4.45 m/s²: what 38 young university athletes averaged,
/// stopping as hard as they could from 7.3 m/s (4.45 ± 0.61, in 6.8 ± 1.1 m; Harper et
/// al., "Measuring maximal horizontal deceleration ability using radar", table 1,
/// read in full). \[approx\] The same for speeding up, and turning: sprinters round
/// a 17.2 m bend come to 3.9 (from Diaz et al. 2024, J. Exp. Biol. 227:jeb246649).
/// Known gap (25 Dec 2026, owner WO24): children have it too, with no source.
pub const PERSON_GRIP: i64 = 4_450_000 / 400;
/// Body `b`'s: [`PERSON_GRIP`] or [`GRIP`].
pub fn grip(b: &Body) -> i64 { if b.build.plan == Plan::Biped { PERSON_GRIP } else { GRIP } }
/// The most it turns to face another way in a tick, as the cosine and sine of
/// the angle, ×2¹⁶: 9.5°, so 190° a second. Thirty healthy adults turning on
/// the spot peaked at 190 ± 31° a second, and at 182 turning back as they
/// walked (Mason et al. 2022, Sensors 22:9322, table 2, read on PubMed
/// Central). \[approx\] The same for animals.
pub const TURN: [i64; 2] = [64_637, 10_817];

/// The heading `f` (scaled to 1000) turned toward `to` by at most [`TURN`].
pub fn face(f: [i64; 2], to: [i64; 2]) -> [i64; 2] {
    if to == [0, 0] { return f }
    let dot = f[0] * to[0] + f[1] * to[1];
    let cross = f[0] * to[1] - f[1] * to[0];
    if dot * 65_536 >= TURN[0] * 1_000_000 { return to }
    // (Straight behind: to the left.)
    let s = if cross < 0 { -TURN[1] } else { TURN[1] };
    toward([0, 0], [f[0] * TURN[0] - f[1] * s, f[0] * s + f[1] * TURN[0]], 1000).0
}

/// This tick's way toward `goal` at `speed` for a body with momentum (module
/// docs): its velocity, its heading, and whether it gets there this tick.
///
/// What it would like is its speed straight at the goal: no more than lets it
/// stop in the way that is left, with a fifth of its grip to spare, and less the
/// more it faces away, so it never circles a goal beside it. Its velocity goes toward that by [`grip`] at most.
pub fn steer(b: &Body, goal: [i64; 2], speed: i64) -> ([i64; 2], [i64; 2], bool) {
    steer_as(b, goal, speed, b.stumbles)
}

/// [`steer`], stumbling for so many more ticks (`sight`).
fn steer_as(b: &Body, goal: [i64; 2], speed: i64, stumbles: u32) -> ([i64; 2], [i64; 2], bool) {
    // Turning on the spot.
    if let Some(to) = b.toward { let f = face(b.facing, to); return ([0; 2], f, f == to) }
    // Catching itself (`sight`).
    let speed = if stumbles > 0 { speed.min(crate::sight::FEELS) } else { speed };
    let here = [b.pos[0], b.pos[1]];
    let (dir, dist) = toward(here, goal, 1000);
    let v = [b.vel[0], b.vel[1]];
    // Tick by tick: v + (v − a) + (v − 2a) + … is no further than it has to go.
    // (Only stopping, not coming to a place, it has none to spare: `stops_at`.)
    let grip = grip(b);
    let brake = if b.next.is_some() { grip } else { grip * 4 / 5 };
    let near = isqrt((brake as i128).pow(2) / 4 + 2 * brake as i128 * dist as i128) as i64 - brake / 2;
    // (The cosine, ‰, to the nearest: both headings are rounded, so they are
    // rarely quite 1000 long.)
    let long = isqrt(b.facing.iter().map(|q| (q * q) as i128).sum::<i128>() * dir.iter().map(|q| (q * q) as i128).sum::<i128>()).max(1) as i64;
    let ahead = (((b.facing[0] * dir[0] + b.facing[1] * dir[1]) * 1000 + long / 2) / long).clamp(0, 1000);
    let want = speed.min(near.max(1)) * ahead / 1000;
    let aim = if dist <= want.max(1) { [goal[0] - here[0], goal[1] - here[1]] } else { velocity(here, goal, want.max(1)).0.map(|q| if want == 0 { 0 } else { q }) };
    let (by, change) = toward(v, aim, grip);
    let new = if change <= grip { aim } else { [v[0] + by[0], v[1] + by[1]] };
    // It faces the way it goes, or would, if it hardly moves.
    let (way, fast) = toward([0, 0], new, 1000);
    let heading = face(b.facing, if fast > grip { way } else { dir });
    (new, heading, here[0] + new[0] == goal[0] && here[1] + new[1] == goal[1])
}

/// How a body walking or standing goes, and what way it faces, at the next tick: for
/// its picture.
pub(crate) fn next_way(b: &Body) -> Option<([i64; 2], [i64; 2])> {
    let Mode::Walk { goal, speed } = b.mode else { return (b.mode == Mode::Stand).then_some(([0; 2], b.facing)) };
    // (Braked: it stops now, `Bodies::step`.)
    if b.next.is_some() && b.toward.is_none() && stops_at(b).is_none() { return Some(([0; 2], b.facing)) }
    let (v, f, _) = steer_as(b, goal, speed, crate::sight::stumbling(b));
    Some((v, f))
}

/// How far it turned from facing `f` to `to` (both scaled to 1000), for
/// [`Body::turn`].
pub fn turned(f: [i64; 2], to: [i64; 2]) -> i64 { f[0] * to[1] - f[1] * to[0] }

/// How far its feet are swept round it in the tick by its turning, µm: they step
/// for that as for distance walked, or it would spin over them. A quadruped's by
/// how far they are from its middle; a person's by 0.25 m (an adult's), so three
/// steps or so turn them right round \[U\]. \[approx\] A bird's not at all: it
/// turns between hops (gap, 24 Dec 2026).
pub fn sweep(b: &Body) -> i64 {
    let arm = match &b.build.plan {
        Plan::Quadruped(q) => isqrt((q.body as i128 / 2).pow(2) + (q.half_width as i128).pow(2)) as i64,
        Plan::Biped => b.build.leg * 5 / 18,
        Plan::Bird(_) => 0,
    };
    (arm as i128 * b.turn.abs() as i128 / 1_000_000) as i64
}

/// How far its feet go under it in a tick in which it moves `d` µm.
pub fn travel(b: &Body, d: i64) -> i64 {
    match sweep(b) { 0 => d, s => isqrt((d as i128).pow(2) + (s as i128).pow(2)) as i64 }
}

/// Its speed over the ground, µm/tick.
pub(crate) fn over_ground(b: &Body) -> i64 { sqrt_floor(b.vel[0] as i128 * b.vel[0] as i128 + b.vel[1] as i128 * b.vel[1] as i128) as i64 }

/// The way a foot `along` and `across` (to the left) of its middle, µm, reaches as
/// it steps, forward and to the left, ‰ of the stride's reach: straight ahead when
/// it goes straight, round it when it turns.
pub fn reach(b: &Body, along: i64, across: i64) -> [i64; 2] {
    if b.turn == 0 { return [1000, 0] }
    let d = over_ground(b);
    let all = travel(b, d).max(1);
    [d as i128 * 1_000_000 - b.turn as i128 * across as i128, b.turn as i128 * along as i128].map(|q| div(q, 1000 * all as i128).clamp(-1000, 1000) as i64)
}

/// Where a walking body can stop, braking with all its grip from the next tick on;
/// `None` if it is slow enough to stop at once, within its grip.
pub fn stops_at(b: &Body) -> Option<[i64; 2]> {
    let v = isqrt((b.vel[0] as i128).pow(2) + (b.vel[1] as i128).pow(2)) as i64;
    let grip = grip(b);
    if v <= grip { return None }
    // (v − a) + (v − 2a) + … as `steer` slows it.
    let on = v - grip;
    let way = on as i128 * (on + grip) as i128 / (2 * grip as i128);
    Some([0, 1].map(|k| b.pos[k] + div(b.vel[k] as i128 * way, v as i128) as i64))
}

/// The speed its stride is for: the one it goes at, up to the one asked for
/// (a rounding below that is that), and never so slow that it minces.
pub fn pace(b: &Body, asked: i64) -> i64 {
    // (Its feet's, when it turns.)
    let v = travel(b, over_ground(b));
    if v + 2 >= asked { asked } else { v.max(MINCE.min(asked)) }
}
/// The slowest a stride is for, µm/tick: 0.3 m/s \[U\].
pub(crate) const MINCE: i64 = mm_s(300);

/// The metabolic cost (q) of covering `d` µm with a rise of `dz` µm at
/// `speed` for a body of `mass` (Minetti's polynomials), at least the
/// work against gravity.
pub fn cost(b: &Body, d: i64, dz: i64, speed: i64) -> i128 {
    let grade = if d > 0 { div(dz as i128 * 1000, d as i128) as i64 } else { 0 };
    if b.build.plan != Plan::Biped { return cost_quad(b, d, dz, grade) }
    let cost_mj = if speed >= run_speed(b.build.leg) { minetti_run(grade) } else { minetti_walk(grade) };
    // q = mJ/kg/m × kg × m: mJ·µg·µm × 1e-3·1e-9·1e-6 J / 2e-19 = ×5.
    let met = (cost_mj.max(0) as i128) * b.mass() as i128 * d as i128 * 5;
    // (More in the dark: `sight`.)
    let met = if b.light >= crate::sight::BRIGHT { met } else { met + (met + crate::tee::resting_q(b)) * 150 * crate::sight::dark(b.light) as i128 / 1_000_000 };
    // The legs never do more work against gravity than the cost pays for.
    met.max(potential(b.mass(), dz))
}

/// A quadruped's cost of covering `d` µm with a rise of `dz` µm (module
/// docs): Taylor et al.'s per-metre cost scaled by Minetti's slope curve,
/// plus the postural cost of a moving tick, at least the work against
/// gravity.
fn cost_quad(b: &Body, d: i64, dz: i64, grade: i64) -> i128 {
    let m = b.mass();
    let (c0, ci) = if b.gait.kind.walking() { (minetti_walk(0), minetti_walk(grade)) } else { (minetti_run(0), minetti_run(grade)) };
    let met = cot_mj_per_kg_m(m) as i128 * ci.max(0) as i128 * m as i128 * d as i128 * 5 / c0.max(1) as i128;
    // The resting rate it already pays (`Body::basal_q`): Kleiber's for a
    // quadruped, a bird its own passerine rate.
    let rest = match b.build.plan { Plan::Bird(w) => w.bmr_mw * 1_000_000_000 / b.build.mass.max(1), _ => kleiber_mw_per_kg(b.frame) };
    let postural = per_kg_tick_q(intercept_mw_per_kg(m) - rest, m);
    (met + postural).max(potential(m, dz))
}

/// One tick of walking. Returns an outcome when the walk ends.
pub fn step(b: &mut Body, w: &World, goal: [i64; 2], speed: i64) -> Option<Outcome> {
    let here = [b.pos[0], b.pos[1]];
    let (v, facing, arrive) = steer(b, goal, speed);
    let turn = turned(b.facing, facing);
    b.facing = facing;
    let next = [here[0] + v[0], here[1] + v[1]];
    let z0 = b.feet_cell()[2] - 1;
    let t = ground::trace(b, w, here, next, z0, b.build.up_rows(), b.build.down_rows(), b.build.rows());
    if t.stop == Some(ground::Stop::Wall) {
        // How hard it runs into it (`bone`).
        let cols = ground::columns(here, next);
        let last = cols.iter().position(|c| *c == [t.to[0].div_euclid(CELL), t.to[1].div_euclid(CELL)]);
        if let Some(c) = last.and_then(|k| cols.get(k + 1)) { crate::bone::into_wall(b, w, v, t.to, *c) }
    }
    // Move as far as the way allows (with this tick's velocity, booked).
    let was = stride_of(b, pace(b, speed));
    b.set_velocity_muscle([v[0], v[1], 0]);
    b.turn = turn;
    let speed = pace(b, speed);
    // (A longer stride keeps a person's place in it.)
    b.phase = div(b.phase as i128 * stride_of(b, speed) as i128, was.max(1) as i128) as i64;
    let going = over_ground(b);
    advance(b, w, t.to, t.z, speed);
    // A step it didn't see: it catches itself, or goes down (`sight`).
    if t.stop.is_none() && b.stumbles == 0 && crate::sight::trips(b, w, going, here, t.to, z0) {
        let fell = crate::sight::falls(b, going) && crate::collapse::start(b, w, w.tick);
        if !fell { b.stumbles = crate::sight::CATCHES + 1 }
        return Some(Outcome::Tripped { fell });
    }
    match t.stop {
        None if arrive => { stop(b, w); Some(Outcome::Arrived) }
        None => None,
        Some(ground::Stop::Wall) => { stop(b, w); Some(Outcome::Blocked) }
        Some(ground::Stop::Edge) => {
            // Over the edge: it steps off and falls, moving on as it was.
            b.lift_feet();
            b.turn = 0;
            b.mode = Mode::Fall { from_z: b.pos[2] };
            None
        }
    }
}

/// Move a walking body to `to` (x, y), standing on support row `z`: the
/// way and the rise paid for, the gait advanced.
fn advance(b: &mut Body, w: &World, to: [i64; 2], z: i64, speed: i64) {
    let d = [to[0] - b.pos[0], to[1] - b.pos[1]];
    let d = sqrt_floor(d[0] as i128 * d[0] as i128 + d[1] as i128 * d[1] as i128) as i64;
    let dz = ground::top_um(z) - b.pos[2];
    // (Stepping round is paid for as stepping on is.)
    let d = travel(b, d);
    let met = cost(b, d, dz, speed);
    let up = potential(b.mass(), dz);
    b.pos[0] = to[0];
    b.pos[1] = to[1];
    b.lift(dz); // store pays the vertical work (or heat takes it going down)
    b.burn((met - up.max(0)).max(0));
    if let Plan::Quadruped(q) = b.build.plan { return gait_quad(b, w, &q, d, z, speed) }
    if let Plan::Bird(wing) = b.build.plan { return crate::fly::hops(b, w, &wing, d, z) }
    biped_steps(b, w, to, z, d, stride_of(b, speed) / 2)
}

/// The half stride (one step) a person's gait is using now, µm, and the
/// speed it is set for: walk.rs's [`stride`] / 2 walking, a tenth shorter
/// carrying a body (`joint`, prior-art §9), else for the speed it moves at.
pub fn biped_half(b: &Body) -> (i64, i64) {
    let v = sqrt_floor(b.vel[0] as i128 * b.vel[0] as i128 + b.vel[1] as i128 * b.vel[1] as i128) as i64;
    match &b.mode {
        Mode::Walk { speed, .. } => (pace(b, *speed), stride_of(b, pace(b, *speed)) / 2),
        Mode::Joint(j) => (j.speed.max(v), stride_of(b, j.speed.max(v)) * 9 / 20),
        _ => (v, stride_of(b, v) / 2),
    }
}

/// A person's gait over `d` µm of [`travel`] to `to` (x, y), standing on support row
/// `z`, `half` (µm) a step: the step phase advanced by distance, and at
/// each step's end (a foot's stance start) the swing foot planted a
/// quarter stride ahead of the pelvis, on support there (none, over an
/// edge: that foot stays up). Walking and carrying both step this way.
pub fn biped_steps(b: &mut Body, w: &World, to: [i64; 2], z: i64, d: i64, half: i64) {
    b.phase += d;
    if b.phase >= half || b.feet.iter().any(|f| f.is_none()) {
        b.phase %= half.max(1);
        let dir = b.facing;
        let side = [-dir[1], dir[0]];
        let s = if b.swing == 0 { 1 } else { -1 };
        let on = half * reach(b, 0, 0)[0] / 1000;
        let at = [to[0] + dir[0] * on / 2000 + side[0] * s * 100, to[1] + dir[1] * on / 2000 + side[1] * s * 100];
        let c = [at[0].div_euclid(CELL), at[1].div_euclid(CELL)];
        b.feet[b.swing] = ground::support_of(b, w, c[0], c[1], z, cells_floor(STEP_SEARCH), cells_floor(STEP_SEARCH)).map(|fz| Plant { cell: [c[0], c[1], fz], at: [at[0], at[1], ground::top_um(fz)] });
        b.swing ^= 1;
    }
}

/// A person's stride as a [`Gait`] (two feet: left at offset 0, right at
/// ½; `offsets[1]`, `[3]` unused): `cycle` is the left foot's stride
/// phase, from the step phase (the foot planted last, `feet[swing ^ 1]`,
/// is `phase / stride` into its stance, the other half a stride on), so
/// it wraps once a stride, as the left foot is planted; `step` the last
/// tick's stretch of stride at the speed it moves; `duty` [`biped_duty`].
/// [`contacts`] reads a person's feet from it.
pub fn biped_gait(b: &Body) -> Gait {
    let v = travel(b, over_ground(b));
    let (speed, half) = biped_half(b);
    let cyc = 2 * half.max(1) as i128;
    let lead = (div(b.phase as i128 * GAIT_P as i128, cyc) as i64).rem_euclid(GAIT_P);
    // The stance foot is `lead` in; the left foot is it, or half a stride on.
    let cycle = if b.swing ^ 1 == 0 { lead } else { (lead + GAIT_P / 2).rem_euclid(GAIT_P) };
    let step = (div(v as i128 * GAIT_P as i128, cyc) as i64).min(GAIT_P);
    let duty = biped_duty(speed, b.build.leg) * (GAIT_P / 1000);
    Gait {
        kind: GaitKind::Walk, cycle, step, went: [step; 4],
        offsets: [0, 0, GAIT_P / 2, GAIT_P / 2],
        duty, duty_was: duty,
    }
}

/// A quadruped's stride over `d` µm of [`travel`] at the asked `speed`, standing on
/// support row `z` (module docs): gait chosen and blended, phase advanced,
/// each foot whose stance starts planted.
fn gait_quad(b: &mut Body, w: &World, q: &Quad, d: i64, z: i64, speed: i64) {
    let fr = froude_permille(speed, b.build.leg);
    let stride = stride_for(q, speed, b.build.leg).max(1);
    let g = &mut b.gait;
    g.kind = choose_gait(q, g.kind, fr);
    let adv = div(d as i128 * GAIT_P as i128, stride as i128) as i64;
    let target = g.kind.offsets();
    for k in 0..4 {
        // Later by no more than it goes on this tick: no foot goes back.
        let was = g.offsets[k];
        g.offsets[k] = toward_circ(was, target[k] * (GAIT_P / 1000), OFFSET_STEP, OFFSET_STEP.min(adv));
        let later = (g.offsets[k] - was).rem_euclid(GAIT_P);
        let later = if later > GAIT_P / 2 { later - GAIT_P } else { later };
        g.went[k] = (adv - later).clamp(0, GAIT_P);
    }
    g.duty_was = g.duty;
    g.duty += (duty_for(q, g.kind, fr) - g.duty).clamp(-DUTY_STEP, DUTY_STEP);
    g.step = adv.min(GAIT_P);
    g.cycle = (g.cycle + adv).rem_euclid(GAIT_P);
    let duty = g.duty;
    for k in 0..4 {
        let (u, now) = foot_phase(&b.gait, k);
        // It came down since the last tick (at a gallop, perhaps down and up
        // again: its push goes where it was down), or stands on nothing yet.
        if u < b.gait.went[k] || now && b.foot(k).is_none() {
            let ahead = div((duty / 2 - u) as i128 * stride as i128, GAIT_P as i128) as i64;
            let p = quad_plant(b, w, q, k, ahead, z, b.build.up_rows(), b.build.down_rows());
            b.set_foot(k, p);
        }
    }
}

/// Where each foot is in its stride, for the loads (`crate::loads`) and
/// the pose: feet in gait order ([`LH`], [`LF`], [`RH`], [`RF`]; a biped's
/// left foot is 0 and right 2, 1 and 3 empty), each with its plant, stride
/// phase `u`, weight share ‰ and how far it `went` on last tick, and the
/// body's duty factor, now and before the tick, and last tick's stretch of stride, in [`GAIT_P`] units.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Contacts { pub plants: [Option<Plant>; 4], pub u: [i64; 4], pub share: [i64; 4], pub went: [i64; 4], pub duty: i64, pub duty_was: i64, pub step: i64 }

/// A person's duty factor at speed `v` µm/tick (‰): walking 0.70 slow →
/// 0.55 at the run switch (Alexander 1989), running 0.40 → 0.25 by Fr 3
/// (≈0.41 habitual runners; Alexander's 0.25 at 6 m/s): prior-art.md §6.
pub fn biped_duty(v: i64, leg: i64) -> i64 {
    let fr = froude_permille(v, leg);
    if v >= run_speed(leg) { 400 - (fr - 500).clamp(0, 2_500) * 150 / 2_500 } else { 700 - fr.clamp(0, 500) * 150 / 500 }
}

/// Each foot's stride (see [`Contacts`]). A biped's comes from its step
/// phase through [`biped_gait`].
pub fn contacts(b: &Body) -> Contacts {
    match b.build.plan {
        Plan::Quadruped(q) => {
            let g = &b.gait;
            let fore = q.fore_share.clamp(0, 500);
            let hind = 500 - fore;
            Contacts {
                plants: [b.foot(LH), b.foot(LF), b.foot(RH), b.foot(RF)],
                u: std::array::from_fn(|k| foot_phase(g, k).0),
                share: [hind, fore, hind, fore],
                went: g.went, duty: g.duty, duty_was: g.duty_was, step: g.step,
            }
        }
        // A bird hops: both feet together, half the weight each.
        Plan::Bird(_) => {
            let g = &b.gait;
            Contacts {
                plants: [b.feet[0], None, b.feet[1], None],
                u: std::array::from_fn(|k| foot_phase(g, k).0),
                share: [500, 0, 500, 0],
                went: g.went, duty: g.duty, duty_was: g.duty_was, step: g.step,
            }
        }
        Plan::Biped => {
            let g = biped_gait(b);
            Contacts {
                plants: [b.feet[0], None, b.feet[1], None],
                u: std::array::from_fn(|k| foot_phase(&g, k).0),
                share: [500, 0, 500, 0],
                went: g.went, duty: g.duty, duty_was: g.duty_was, step: g.step,
            }
        }
    }
}
