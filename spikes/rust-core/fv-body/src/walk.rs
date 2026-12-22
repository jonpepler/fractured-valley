//! Walking and running over cells.
//!
//! - The body moves in a straight line toward its goal at its speed.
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

use crate::body::*;
use crate::ground;
use crate::units::*;
use fv_core::world::World;

/// `a / b` (rounding toward zero, as `/` does), in 64-bit arithmetic when
/// both fit (every walking tick's numbers do): the same answer as 128-bit
/// division, a fraction of the cost, most of all in wasm.
#[inline]
fn div(a: i128, b: i128) -> i128 {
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

/// The integer direction from `a` to `b`, scaled to `len`, and the distance.
pub fn toward(a: [i64; 2], b: [i64; 2], len: i64) -> ([i64; 2], i64) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let dist = sqrt_floor(d[0] as i128 * d[0] as i128 + d[1] as i128 * d[1] as i128) as i64;
    if dist == 0 { return ([0, 0], 0) }
    ([div(d[0] as i128 * len as i128, dist as i128) as i64, div(d[1] as i128 * len as i128, dist as i128) as i64], dist)
}

/// Plant both feet under a standing body, side by side across its heading.
/// A foot with no support under it (within a row of the soles) isn't
/// planted: the other carries the weight.
pub fn stand_feet(b: &mut Body, w: &World) {
    let c = b.feet_cell();
    let side = [-b.facing[1], b.facing[0]];
    for (k, s) in [(0usize, 1i64), (1, -1)] {
        let at = [b.pos[0] + side[0] * s * 100, b.pos[1] + side[1] * s * 100, b.pos[2]];
        let cell = cell_of([at[0], at[1], at[2] - 1]);
        b.feet[k] = ground::support(w, cell[0], cell[1], c[2] - 1, 1, 1)
            .map(|z| Plant { cell: [cell[0], cell[1], z], at: [at[0], at[1], ground::top_um(z)] });
    }
}

/// Stop: motion to heat (through the legs), feet planted, standing.
pub fn stop(b: &mut Body, w: &World) {
    b.set_velocity_muscle([0; 3]);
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

/// The metabolic cost (q) of covering `d` µm with a rise of `dz` µm at
/// `speed` for a body of `mass` (Minetti's polynomials), at least the
/// work against gravity.
pub fn cost(b: &Body, d: i64, dz: i64, speed: i64) -> i128 {
    let grade = if d > 0 { div(dz as i128 * 1000, d as i128) as i64 } else { 0 };
    let cost_mj = if speed >= run_speed(b.build.leg) { minetti_run(grade) } else { minetti_walk(grade) };
    // q = mJ/kg/m × kg × m: mJ·µg·µm × 1e-3·1e-9·1e-6 J / 2e-19 = ×5.
    let met = (cost_mj.max(0) as i128) * b.mass() as i128 * d as i128 * 5;
    // The legs never do more work against gravity than the cost pays for.
    met.max(potential(b.mass(), dz))
}

/// One tick of walking. Returns an outcome when the walk ends.
pub fn step(b: &mut Body, w: &World, goal: [i64; 2], speed: i64) -> Option<Outcome> {
    let here = [b.pos[0], b.pos[1]];
    let (v, dir, _, arrive) = velocity(here, goal, speed);
    if dir != [0, 0] { b.facing = dir }
    let next = [here[0] + v[0], here[1] + v[1]];
    let z0 = b.feet_cell()[2] - 1;
    let t = ground::trace(w, here, next, z0, b.build.step_up, b.build.step_down, b.build.height);
    // Move as far as the way allows (with this tick's velocity, booked).
    b.set_velocity_muscle([v[0], v[1], 0]);
    advance(b, w, t.to, t.z, speed);
    match t.stop {
        None if arrive => { stop(b, w); Some(Outcome::Arrived) }
        None => None,
        Some(ground::Stop::Wall) => { stop(b, w); Some(Outcome::Blocked) }
        Some(ground::Stop::Edge) => {
            // Over the edge: it steps off and falls, moving on as it was.
            b.feet = [None, None];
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
    let met = cost(b, d, dz, speed);
    let up = potential(b.mass(), dz);
    b.pos[0] = to[0];
    b.pos[1] = to[1];
    b.lift(dz); // store pays the vertical work (or heat takes it going down)
    b.burn((met - up.max(0)).max(0));
    // Gait: plant the swing foot each half stride.
    let half = stride(speed, b.build.leg) / 2;
    b.phase += d;
    if b.phase >= half || b.feet.iter().any(|f| f.is_none()) {
        b.phase %= half.max(1);
        let dir = b.facing;
        let side = [-dir[1], dir[0]];
        let s = if b.swing == 0 { 1 } else { -1 };
        // Plant ahead of the pelvis by a quarter stride, on support there;
        // none (over an edge): that foot stays up.
        let at = [to[0] + dir[0] * half / 2000 + side[0] * s * 100, to[1] + dir[1] * half / 2000 + side[1] * s * 100];
        let c = [at[0].div_euclid(CELL), at[1].div_euclid(CELL)];
        b.feet[b.swing] = ground::support(w, c[0], c[1], z, 2, 2).map(|fz| Plant { cell: [c[0], c[1], fz], at: [at[0], at[1], ground::top_um(fz)] });
        b.swing ^= 1;
    }
}
