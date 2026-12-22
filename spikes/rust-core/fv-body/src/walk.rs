//! Walking and running over cells.
//!
//! - The body moves in a straight line toward its goal at its speed.
//! - Each tick it looks for footing in the column ahead: the nearest
//!   standable cell top within a step up or down (`ground::support`), with
//!   its whole height clear. None: a wall (Blocked) or an edge (it steps off
//!   and falls).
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

/// ⌊√n⌋, exactly [`isqrt`], in 64-bit arithmetic when `n` < 2⁶².
#[inline]
fn sqrt_floor(n: i128) -> i128 {
    if n > 0 && n < 1 << 62 {
        let n = n as u64;
        let mut x = (n as f64).sqrt() as u64;
        while x * x > n { x -= 1 }
        while (x + 1) * (x + 1) <= n { x += 1 }
        return x as i128;
    }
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
pub fn stand_feet(b: &mut Body, w: &World) {
    let c = b.feet_cell();
    let side = [-b.facing[1], b.facing[0]];
    for (k, s) in [(0usize, 1i64), (1, -1)] {
        let at = [b.pos[0] + side[0] * s * 100, b.pos[1] + side[1] * s * 100, b.pos[2]];
        let cell = cell_of([at[0], at[1], at[2] - 1]);
        let z = ground::support(w, cell[0], cell[1], c[2] - 1, 1, 1).unwrap_or(c[2] - 1);
        b.feet[k] = Some(Plant { cell: [cell[0], cell[1], z], at: [at[0], at[1], ground::top_um(z)] });
    }
}

/// One tick of walking. Returns an outcome when the walk ends.
pub fn step(b: &mut Body, w: &World, goal: [i64; 2], speed: i64) -> Option<Outcome> {
    let here = [b.pos[0], b.pos[1]];
    let (dir, dist) = toward(here, goal, 1000);
    if dist <= speed.max(1) {
        // Arrive: the last bit of way, then stop (motion to heat).
        let support = ground::support(w, goal[0].div_euclid(CELL), goal[1].div_euclid(CELL), b.feet_cell()[2] - 1, b.build.step_up, b.build.step_down);
        if let Some(z) = support {
            let dz = ground::top_um(z) - b.pos[2];
            b.pos[0] = goal[0];
            b.pos[1] = goal[1];
            if dz != 0 { b.lift(dz) }
        }
        b.set_velocity_muscle([0; 3]);
        stand_feet(b, w);
        b.mode = Mode::Stand;
        return Some(Outcome::Arrived);
    }
    if dir != [0, 0] { b.facing = dir }
    let v = [dir[0] * speed / 1000, dir[1] * speed / 1000];
    let next = [here[0] + v[0], here[1] + v[1]];
    let col = [next[0].div_euclid(CELL), next[1].div_euclid(CELL)];
    let feet_z = b.feet_cell()[2];
    match ground::support(w, col[0], col[1], feet_z - 1, b.build.step_up, b.build.step_down) {
        Some(z) if ground::clear(w, col[0], col[1], z, b.build.height) => {
            b.set_velocity_muscle([v[0], v[1], 0]);
            let dz = ground::top_um(z) - b.pos[2];
            let d = sqrt_floor(v[0] as i128 * v[0] as i128 + v[1] as i128 * v[1] as i128) as i64;
            // The gradient over this tick's way, ‰.
            let grade = if d > 0 { div(dz as i128 * 1000, d as i128) as i64 } else { 0 };
            let cost_mj = if speed >= run_speed(b.build.leg) { minetti_run(grade) } else { minetti_walk(grade) };
            // q = mJ/kg/m × kg × m: mJ·µg·µm × 1e-3·1e-9·1e-6 J / 2e-19 = ×5.
            let met = (cost_mj.max(0) as i128) * b.mass() as i128 * d as i128 * 5;
            let up = potential(b.mass(), dz);
            // The legs never do more work against gravity than the cost
            // pays for (an efficiency of at most 1 even on a crude table).
            let met = met.max(up);
            b.pos[0] = next[0];
            b.pos[1] = next[1];
            b.lift(dz); // store pays the vertical work (or heat takes it going down)
            b.burn((met - up.max(0)).max(0));
            // Gait: plant the swing foot each half stride.
            let half = stride(speed, b.build.leg) / 2;
            b.phase += d;
            if b.phase >= half || b.feet.iter().any(|f| f.is_none()) {
                b.phase %= half.max(1);
                let side = [-b.facing[1], b.facing[0]];
                let s = if b.swing == 0 { 1 } else { -1 };
                // Plant ahead of the pelvis by a quarter stride.
                let at = [next[0] + dir[0] * half / 2000 + side[0] * s * 100, next[1] + dir[1] * half / 2000 + side[1] * s * 100];
                let c = [at[0].div_euclid(CELL), at[1].div_euclid(CELL)];
                let fz = ground::support(w, c[0], c[1], z, 2, 2).unwrap_or(z);
                b.feet[b.swing] = Some(Plant { cell: [c[0], c[1], fz], at: [at[0], at[1], ground::top_um(fz)] });
                b.swing ^= 1;
            }
            None
        }
        Some(_) => { b.set_velocity_muscle([0; 3]); stand_feet(b, w); b.mode = Mode::Stand; Some(Outcome::Blocked) }
        None => {
            // No footing within a step down. If it's a wall, blocked;
            // if it's a drop, the body walks off and falls.
            let wall = ground::solid(w, [col[0], col[1], feet_z]) || ground::solid(w, [col[0], col[1], feet_z + 1]);
            if wall { b.set_velocity_muscle([0; 3]); stand_feet(b, w); b.mode = Mode::Stand; return Some(Outcome::Blocked) }
            b.set_velocity_muscle([v[0], v[1], 0]);
            b.feet = [None, None];
            b.mode = Mode::Fall { from_z: b.pos[2] };
            None
        }
    }
}
