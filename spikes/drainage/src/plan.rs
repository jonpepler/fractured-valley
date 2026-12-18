//! The drainage plan (decision 19.1 and 19.2): coarse to fine, integers only.
//!
//! Levels (cells of 10 cm, all powers of two, ratio 4):
//! 0 partition 2^20 (104.9 km), 1 2^18 (26.2 km), 2 2^16 (6.55 km),
//! 3 2^14 (1.64 km), 4 2^12 (409.6 m), 5 2^10 (102.4 m, the finest planned).
//!
//! - **Top (19.2):** partitions are grouped in continent squares of `sc`
//!   partitions whose outer ring is always sea. Inside, a seeded footprint
//!   (none, one mass with a lobe, or two separate masses; varied in size
//!   and place) marks land: every partition an ellipse touches. The coast
//!   itself follows the ellipses shrunk by smooth noise ([`Plan::in_footprint`]); any land more than
//!   `bound` partitions from sea is turned to inland sea, so every land
//!   partition is within `bound` of sea by construction (test 7 checks it
//!   independently). Each land partition drains to the neighbour with the
//!   least potential (distance to coast × 2000 + seeded relief < 2000), or to
//!   the sea; a few interior ones are closed basins with a terminal lake.
//!   Drainage area is summed over the continent's finite graph, uncapped.
//!   With `world = Some(n)` partition indices wrap modulo n on both axes
//!   (and modulo n·4^k at level k): a wrap is just a modulus.
//! - **Below (19.1):** a cell's 4 × 4 children route among themselves, by a
//!   seeded shortest-path tree, to roots: the exit child (on the parent's
//!   outflow edge, at a seeded place), sea-facing children (straight to sea),
//!   or a closed partition's central child. Children's areas add up to the
//!   parent's, inflows from neighbouring cells enter at the neighbour's exit
//!   child. Levels: the exit root takes the parent's level; each other child
//!   is its downstream sibling's level plus the steady-state slope (Flint,
//!   S ∝ A^-0.45) × its size, capped by a linear share of every inflow's level
//!   above the root, so levels never rise downstream and stay below the
//!   level of the water coming in.
//! - **Lakes:** cells at levels 2–4 (6.55 km, 1.64 km, 409.6 m) may be lakes:
//!   water at the cell's level + h, held in by raising the cell's ring of
//!   102.4 m nodes (the exit node exactly to the lake's spill). Closed
//!   partitions hold a terminal lake at their level.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use fv_core::rng::{hash, mix};

/// mm per cell (cells are 10 cm).
pub const MM: i64 = 100;
pub const FINE_LOG: u32 = 10;
pub const FINE: i64 = 1 << FINE_LOG;
/// Directions: 0 +x, 1 −x, 2 +y, 3 −y, then the diagonals 4 (+1, +1),
/// 5 (−1, −1), 6 (+1, −1), 7 (−1, +1) (102.4 m nodes only). `d ^ 1` is the
/// opposite of d.
pub const DX: [i64; 8] = [1, -1, 0, 0, 1, -1, 1, -1];
pub const DY: [i64; 8] = [0, 0, 1, -1, 1, -1, -1, 1];
/// No outflow (sea, or a terminal lake's bottom).
pub const NONE: u8 = 8;
const S_DIAG: u64 = 0x6469_6167;

/// Which diagonal of the quad with lower-left node (i, j) may carry a
/// channel: 0 the main one ((i, j)–(i + 1, j + 1)), 1 the other. One per
/// quad, so channels never cross; the ground triangulates along it.
#[inline]
pub fn quad_diagonal(seed: u64, i: i64, j: i64) -> u8 { (mix(seed ^ S_DIAG ^ (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (j as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)) >> 63) as u8 }

/// Sea-facing roots stand this far above sea level (mm).
pub const SHORE: i64 = 300;
/// A terminal lake's bottom root sits this far below its water (mm).
pub const TERMINAL_DEPTH: i64 = 30_000;
/// Rivers (carved, with water) from this many fine cells of catchment (0.17 km²).
pub const A_MIN: u64 = 16;

const S_CONT: u64 = 0x636f_6e74;
const S_CLOSED: u64 = 0x636c_6f73;
const S_EXIT: u64 = 0x6578_6974;
const S_W: u64 = 0x7765_6967;
const S_LAKE: u64 = 0x6c61_6b65;
const S_LAKE_R: u64 = 0x6c61_6b72;
const S_PDOWN: u64 = 0x7064_6f77;
const S_JIT: u64 = 0x6a69_7474;
const S_UP: u64 = 0x7570_6c69;
const S_COAST: u64 = 0x636f_6173;
const S_FOOT: u64 = 0x666f_6f74;
const S_SQ: u64 = 0x7371_7561;

pub fn size_log(k: usize) -> u32 { 20 - 2 * k as u32 }

/// 10⁶ × 2^(−0.45 i): the slope law's table (S ∝ A^−0.45 per doubling of A).
const POW: [i64; 41] = [1000000, 732043, 535887, 392292, 287175, 210224, 153893, 112656, 82469, 60371, 44194, 32352, 23683, 17337, 12691, 9291, 6801, 4979, 3645, 2668, 1953, 1430, 1047, 766, 561, 411, 301, 220, 161, 118, 86, 63, 46, 34, 25, 18, 13, 10, 7, 5, 4];
/// Slope (ppm) of a channel draining one fine cell, and the least slope.
pub const HEAD_SLOPE_PPM: i64 = 80_000;
pub const MIN_SLOPE_PPM: i64 = 100;

/// The steady-state slope of a channel with `acc` fine cells of catchment,
/// ppm: 8 % × A^−0.45, never below 0.01 %.
pub fn slope_ppm(acc: u64) -> i64 {
    let a = acc.max(1);
    let l = (63 - a.leading_zeros() as usize).min(39);
    let frac = ((a - (1u64 << l)) as i128 * 1024 / (1i128 << l)) as i64; // 0..1024
    let t = POW[l] + (POW[l + 1] - POW[l]) * frac / 1024;
    (HEAD_SLOPE_PPM * t / 1_000_000).max(MIN_SLOPE_PPM)
}

/// The fall (mm) over one cell of level k for a channel of catchment `acc`.
pub fn drop_mm(k: usize, acc: u64) -> i64 { slope_ppm(acc) * ((1i64 << size_log(k)) * MM) / 1_000_000 }

/// The coast's height (mm) at a plan-space point: a ramp of 0.5 % rising
/// from the sea for 3 km, then steepening smoothly to 10 % over 2 km, from a smooth outline. The outline is the union
/// of discs (radius 0.62 of a 6.55 km cell, joined smoothly over 6 km) round every sea cell at 6.55 km,
/// offset inland by 1.5–6.8 km of smooth noise (bays),
/// moved by a fold-free warp of 26 km, 6.5 km and 1.6 km, so it bends at
/// every scale but only ever lies on the plan's land (it bounds land, it
/// never adds any). A distance to a set has no hollow, so neither does the ramp.
/// `sea(i, j)`: whether 6.55 km cell (i, j) is sea; `per`: the world's
/// period in cells (0: an endless plane).
pub fn coast_mm(seed: u64, qx: i64, qy: i64, per: i64, sea: impl Fn(i64, i64) -> bool) -> i64 {
    let (mut x, mut y) = (qx, qy);
    for (o, &(l, a)) in [(18u32, 14_000i64), (16, 3_500), (14, 870)].iter().enumerate() {
        let (nx, ny) = crate::ground::vnoise2_hi_p(seed ^ S_COAST ^ o as u64, qx, qy, l, per);
        x += (nx - (512 << 10)) * a / (512 << 10);
        y += (ny - (512 << 10)) * a / (512 << 10);
    }
    let s2 = 1i64 << 16;
    let (ci, cj) = (x >> 16, y >> 16);
    let rad = s2 * 62 / 100;
    let mut best = i64::MAX;
    // 7 × 7 cells: a disc entering this window is at least 1.38 cells (9 km)
    // away, where it can't change the ramp below the hills (a 5 × 5 window let
    // one enter 2.5 km away, a jump along a straight cell row).
    for b in -3..=3 { for a in -3..=3 {
        if !sea(ci + a, cj + b) { continue }
        let (cx, cy) = ((ci + a) * s2 + s2 / 2, (cj + b) * s2 + s2 / 2);
        let (dx, dy) = (x - cx, y - cy);
        let d = isqrt64((dx * dx + dy * dy) as u64) as i64 - rad;
        // A smooth union (polynomial smooth minimum over 6 km), so the
        // outline has no cusps where two discs meet. Its slope is a blend
        // of the two discs' (zero only between two centres, a saddle), so
        // there is still no hollow, and it only ever adds sea.
        best = if best == i64::MAX { d } else { let h = (COAST_K - (best - d).abs()).max(0); best.min(d) - h * h / (4 * COAST_K) };
    }}
    if best == i64::MAX { best = 2 * s2 }
    // The coast lies 1.5–6.8 km in from the discs, by smooth noise whose
    // slope stays below 1 (0.88), so distance less offset still has no hollow.
    // A third octave (1.6 km, ±150 m) so the line where the hills meet the
    // plain wanders instead of following a straight coast's contour; the
    // offset's slope is still at most 0.82 (≤ 1.5 × Σ amplitude / wavelength
    // per axis, × √2), below the distance's 1, so there's still no hollow.
    let off = 15_000 + crate::ground::vnoise2_hi_p(seed ^ S_COAST ^ 7, qx, qy, 18, per).0 * 45_000 / (1023 << 10) + crate::ground::vnoise2_hi_p(seed ^ S_COAST ^ 8, qx, qy, 16, per).0 * 8_000 / (1023 << 10) + crate::ground::vnoise2_hi_p(seed ^ S_COAST ^ 9, qx, qy, 14, per).0 * 1_500 / (1023 << 10);
    let d = best - off;
    // 0.5 % for the first 3 km, then steepening smoothly (the slope grows
    // linearly to 10 % over 2 km, so there is no kink to show as a line along
    // the coast), then 10 %: a coastal plain, not a cap inland. Seaward it
    // bottoms out at 8 m (a smooth shelf; the plan's sea floor is deeper).
    const D0: i64 = 30_000;
    const L: i64 = 20_000;
    if d <= D0 { (d * MM * 5 / 1_000).max(-8_000) } else {
        let e = d - D0;
        let lin = d * MM * 5 / 1_000;
        if e <= L { lin + e * e * MM * 95 / (2 * L * 1_000) } else { lin + L * MM * 95 / 2_000 + (e - L) * MM * 95 / 1_000 }
    }
}

/// Uplift: the slope law's factor (per cent, 100..=700) at a place, from
/// smooth noise at 210 km and 52 km, so some regions are uplands and
/// mountains (steeper channels, higher ground) and others lowland. Only
/// scales the planned drops, so levels still never rise downstream.
pub fn uplift_pct(seed: u64, x: i64, y: i64, per: i64) -> i64 {
    let a = jit_noise_p(seed ^ S_UP, x, y, 21, per).0;
    let b = jit_noise_p(seed ^ S_UP ^ 1, x, y, 19, per).0;
    let n = (2 * a + b) / 3; // 0..1023
    100 + 600 * (n - 420).max(0) / 603
}

/// A river's half width (mm) by hydraulic geometry (∝ A^¼), at most 30 m.
pub fn half_width_mm(acc: u64) -> i64 { if acc < A_MIN { 0 } else { (600 * isqrt(isqrt(acc as u128)) as i64).min(30_000) } }
/// A river channel's depth at its middle (mm).
pub fn carve_mm(acc: u64) -> i64 { if acc < A_MIN { 0 } else { 300 + half_width_mm(acc) / 5 } }

/// ⌊√v⌋, exactly, in integers.
pub fn isqrt(v: u128) -> u128 {
    if v < 2 { return v }
    let mut x: u128 = 1u128 << ((128 - v.leading_zeros()).div_ceil(2));
    loop { let y = (x + v / x) / 2; if y >= x { break } x = y }
    while x * x > v { x -= 1 }
    while (x + 1) * (x + 1) <= v { x += 1 }
    x
}

/// ⌊√v⌋ for 64-bit values, exactly, in integers (Newton from above).
#[inline]
pub fn isqrt64(v: u64) -> u64 {
    if v < 2 { return v }
    let mut x = 1u64 << ((64 - v.leading_zeros()).div_ceil(2));
    loop { let y = (x + v / x) >> 1; if y >= x { return x } x = y }
}

/// Two value noises (0..=1023) at feature size 2^l, from the same hashes.
#[inline]
pub fn jit_noise(seed: u64, x: i64, y: i64, l: u32) -> (i64, i64) { jit_noise_p(seed, x, y, l, 0) }

/// [`jit_noise`], periodic with period `per` cells on both axes (0: none),
/// for a finite world that wraps: the lattice wraps with it.
#[inline]
pub fn jit_noise_p(seed: u64, x: i64, y: i64, l: u32, per: i64) -> (i64, i64) {
    let (x, y) = if per > 0 { (x.rem_euclid(per), y.rem_euclid(per)) } else { (x, y) };
    let (gx, gy) = (x >> l, y >> l);
    let (fx, fy) = ((((x - (gx << l)) as i128) << 10 >> l) as i64, (((y - (gy << l)) as i128) << 10 >> l) as i64);
    let s = |t: i64| t * t * (3072 - 2 * t) >> 20;
    let (sx, sy) = (s(fx), s(fy));
    let h = |a: i64, b: i64| mix(seed ^ (a as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (b as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f));
    let wrap = |g: i64| if per > 0 { g.rem_euclid((per >> l).max(1)) } else { g };
    let (h00, h10, h01, h11) = (h(gx, gy), h(wrap(gx + 1), gy), h(gx, wrap(gy + 1)), h(wrap(gx + 1), wrap(gy + 1)));
    let blend = |sh: u32| {
        let v = |h: u64| ((h >> sh) & 1023) as i64;
        ((v(h00) * (1024 - sx) + v(h10) * sx) * (1024 - sy) + (v(h01) * (1024 - sx) + v(h11) * sx) * sy) >> 20
    };
    (blend(54), blend(44))
}

/// A lake bowl's radius in the direction (dx, dy) from its cell's middle:
/// 0.35 of the cell (0.12 for a closed basin's terminal lake), times
/// 0.78 + Σ a_n cos(nθ + φ_n) over n = 2..5, amplitudes and phases seeded per
/// lake (at most 0.16 together), so shores are irregular, not circles, and
/// owe nothing to any lattice (value noise sampled on the rim made rounded
/// squares). 0.62–0.94 of the round radius: never past it, so the lake's own
/// cell (whose nodes alone are lowered) doesn't clip the shore straight.
/// Integers: cos nθ, sin nθ by the angle-addition recurrence from dx/d, dy/d.
pub fn lake_rad(seed: u64, per: i64, lk: usize, li: i64, lj: i64, terminal: bool, dx: i64, dy: i64) -> i64 {
    let _ = per;
    let sl = size_log(lk);
    let r = if terminal { (1i64 << sl) * 12 / 100 } else { (1i64 << sl) * 35 / 100 };
    if OLD_ROUTING { return r }
    let d = isqrt(((dx as i128) * (dx as i128) + (dy as i128) * (dy as i128)) as u128) as i64;
    if d == 0 { return r }
    let (c1, s1) = ((dx as i128 * 1024 / d as i128) as i64, (dy as i128 * 1024 / d as i128) as i64);
    let h = hash(seed ^ S_LAKE_R, lk as u64, li as u64, lj as u64);
    // Total amplitude 0.16 (×1024 = 164), split 5:4:3:2 over n = 2..5, each
    // scaled by a seeded 50–100 %.
    let (mut cn, mut sn) = (c1, s1);
    let mut f = 0i64;
    for n in 2..=5u32 {
        (cn, sn) = ((cn * c1 - sn * s1) / 1024, (sn * c1 + cn * s1) / 1024);
        let hb = h >> (16 * (n - 2));
        let ph = (hb & 1023) as i64;
        let amp = [0, 0, 59, 47, 35, 23][n as usize] * (512 + ((hb >> 10) & 511) as i64) / 1024;
        let (cp, sp) = (sin1024(ph + 256), sin1024(ph));
        f += amp * ((cp * cn - sp * sn) / 1024) / 1024;
    }
    r * (799 + f) / 1024
}

/// Squared distance (cells²) from a point to a segment.
fn seg_dist2(px: i64, py: i64, ax: i64, ay: i64, bx: i64, by: i64) -> i128 {
    let (vx, vy) = ((bx - ax) as i128, (by - ay) as i128);
    let (wx, wy) = ((px - ax) as i128, (py - ay) as i128);
    let l2 = (vx * vx + vy * vy).max(1);
    let t = (wx * vx + wy * vy).clamp(0, l2);
    let (dx, dy) = (wx - t * vx / l2, wy - t * vy / l2);
    dx * dx + dy * dy
}

/// Distance (cells) from a point to a segment.
fn seg_dist(px: i64, py: i64, ax: i64, ay: i64, bx: i64, by: i64) -> i64 {
    let (vx, vy) = ((bx - ax) as i128, (by - ay) as i128);
    let (wx, wy) = ((px - ax) as i128, (py - ay) as i128);
    let l2 = (vx * vx + vy * vy).max(1);
    let t = (wx * vx + wy * vy).clamp(0, l2);
    // The nearest point on the segment, then the (small) offset to it.
    let (dx, dy) = (wx - t * vx / l2, wy - t * vy / l2);
    isqrt((dx * dx + dy * dy) as u128) as i64
}

/// The global plan's smooth land field (periodic with the world): octaves
/// of 1678, 839 and 419 km, weights 4 : 2 : 1, 0 to about 7160.
pub fn land_field(seed: u64, x: i64, y: i64, per: i64) -> i64 {
    4 * jit_noise_p(seed ^ S_LANDF, x, y, 24, per).0 + 2 * jit_noise_p(seed ^ S_LANDF ^ 1, x, y, 23, per).0 + jit_noise_p(seed ^ S_LANDF ^ 2, x, y, 22, per).0
}
/// The field's largest change from the nearest of the 5 × 5 sample points
/// (a quarter partition apart, so within 2^17 cells on each axis): slope ≤
/// 1.5 × 1023 per wavelength per octave, so ≤ 1.5 × 1023 × 2^18 × (4/2^24 +
/// 2/2^23 + 1/2^22) ≈ 288.
const FIELD_STEP: i64 = 300;
/// Per cent of the global plan's partitions that are land (before the coast's detail).
const LAND_PCT: usize = 40;
/// The coast's fine detail on the global field (units of the field per sixteenth).
const FOOT_FINE: i64 = 6;
const S_LANDF: u64 = 0x6c61_6e64_6631;
const S_PJIT: u64 = 0x706a_6974;
const S_FIELD: u64 = 0x6669_656c;
/// The routing before curved courses (for comparison; off).
const OLD_ROUTING: bool = false;
const S_RELIEF: u64 = 0x7265_6c66;
const S_PDIAG: u64 = 0x7064_6961;
/// The coast outline's smoothing (cells: 6 km).
const COAST_K: i64 = 60_000;
/// Cost per 16 mm climbed against the relief, in the continent's courses.
const CLIMB_K: i64 = 4;
/// The cheapest step's cost (before ×10, ×14 for a diagonal).
const WFLOOR: i64 = 40;
const RND_W: u64 = 2400;
/// Per-step randomness in the routing inside a cell (levels 1–5).
const SUB_RND: u64 = 12;
const DROP_DIV: i64 = 16;
const CLIMB_SUB: u64 = 40;
const HILL_PCT: i64 = 150;
/// The first level whose relief follows the parent courses.
const REL_K: usize = 1;
/// The parents round a cell whose courses shape its hillsides (radius).
const VC_R: i64 = 1;
const HILL_PCT_2: i64 = 50;
/// The hillside at 26.2 km (children of partitions), per cent.
const HILL_PCT_1: i64 = 20;
/// The ridge on a cell's divides, per cent of the hillside, and its width in children.
const RIDGE_E_PCT: i64 = 0;
const RIDGE_E_W: i64 = 2;
/// The first level with ridges on divides (coarser ridges stacked into cliffs).
const RIDGE_E_K: usize = 3;
/// Edge children join a neighbouring parent whose river curve is nearer than
/// this share (per cent) of their own parent's (0: never), from level MOVE_K.
const MOVE_PCT: i64 = 80;
const MOVE_K: usize = 1;
/// Whether edge children may also move across edges a river crosses (the
/// exit and inflow children, which carry it, never move).
const MOVE_FLOW: bool = false;
/// A lake's hillside fade spans at least this many cells of each level.
const FADE_CELLS: i64 = 3;
/// Big rivers' valleys (see `build_block`): at level VALE_K (1.64 km; finer
/// levels inherit them through the parent surface), near courses draining
/// VALE_ACC fine cells or more, the relief is at most the river's level plus
/// VALE_NEAR_PPM out to VALE_NEAR, then VALE_PPM out to VALE_R (cells of 10 cm).
/// Applied at 409.6 m too, the step across cells' edges there reached 1.26; a
/// single 3 % slope left flat valley floors that held a shallow hollow beyond
/// the tile margin (seed 2, test 3).
const VALE_K: usize = 3;
const VALE_ACC: u64 = 1 << 16;
const VALE_NEAR: i64 = 2_000;
const VALE_NEAR_PPM: i64 = 100_000;
const VALE_PPM: i64 = 30_000;
const VALE_R: i64 = 20_000;
/// River points: the share of their offset (per cent) that is a wave along
/// their column or row (see `cell_pt`), the rest seeded jitter.
const WAVE_PCT: i64 = 90;
/// A turn's cost within a block, per cent of a straight step (see `build_block`).
const TURN_PCT: u64 = 35;
/// Nodes inside a lake's ring but outside its cell join it (see `raw_node`).
const LAKE_JOIN: bool = true;
/// 102.4 m cells beside a lake, out to LIFT_OUT past 1.15 × its ring, stand at
/// least LIFT_MM above its water (flat to LIFT_FLAT, then falling at LIFT_PPM),
/// so no lake stands above lower dry land beside it (0: off). Never on its
/// outlet (flow ≥ the lake's). See `build_block`.
const LIFT_MM: i64 = 300;
const LIFT_OUT: i64 = 4 * FINE;
const LIFT_FLAT: i64 = 2 * FINE;
const LIFT_PPM: i64 = 50_000;
const S_WAVE: u64 = 0x7761_7665;

/// sin(2π t / 1024) × 1024 (integers; a quarter-wave table, interpolated).
fn sin1024(t: i64) -> i64 {
    const Q: [i64; 65] = [0, 25, 50, 75, 100, 125, 150, 175, 200, 224, 249, 273, 297, 321, 345, 369, 392, 415, 438, 460, 483, 505, 526, 548, 569, 590, 610, 630, 650, 669, 688, 706, 724, 742, 759, 775, 792, 807, 822, 837, 851, 865, 878, 891, 903, 915, 926, 936, 946, 955, 964, 972, 980, 987, 993, 999, 1004, 1009, 1013, 1016, 1019, 1021, 1023, 1024, 1024];
    let t = t.rem_euclid(1024);
    let q = |u: i64| { let (a, f) = (u / 4, u % 4); Q[a as usize] + (Q[(a + 1).min(64) as usize] - Q[a as usize]) * f / 4 };
    match t / 256 { 0 => q(t), 1 => q(512 - t), 2 => -q(t - 512), _ => -q(1024 - t) }
}

/// ⌊√v⌋ for v ≤ 2^20 (distances within a fine cell, squared), exactly:
/// a table for v < 4096, else a table on v / 256 corrected upward (≤ 2 steps).
#[inline]
pub fn isqrt_small(v: u64) -> u64 {
    static T: std::sync::OnceLock<(Vec<u16>, Vec<u16>)> = std::sync::OnceLock::new();
    let (lo, hi) = T.get_or_init(|| ((0..4096u64).map(|v| isqrt64(v) as u16).collect(), (0..4097u64).map(|i| isqrt64(i << 8) as u16).collect()));
    if v < 4096 { return lo[v as usize] as u64 }
    if v > 1 << 20 { return isqrt64(v) }
    let mut x = hi[(v >> 8) as usize] as u64;
    while (x + 1) * (x + 1) <= v { x += 1 }
    x
}

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub seed: u64,
    /// World size in partitions (wraps on both axes), or None: an endless plane.
    pub world: Option<i64>,
    /// Continent squares, partitions on a side (the world size must be a multiple).
    pub sc: i64,
    /// The continent squares' grid is shifted by this many partitions.
    pub sc_offset: i64,
    /// Every land partition lies within this many partitions of sea.
    pub bound: i64,
    pub lakes: bool,
}

impl Config {
    pub fn plane(seed: u64) -> Config { Config { seed, world: None, sc: 12, sc_offset: 0, bound: 4, lakes: true } }
    /// A finite world of n × n partitions that wraps on both axes, its one
    /// continent square shifted half a world so the continent straddles the seam.
    pub fn wrapped(seed: u64, n: i64) -> Config { Config { seed, world: Some(n), sc: n, sc_offset: n / 2, bound: 4, lakes: true } }
    /// A finite world of n × n partitions (decision 20: default 128) in
    /// continent squares of 16, with no continent bound (20.5) unless one is given.
    pub fn finite(seed: u64, n: i64, bound: Option<i64>) -> Config {
        // Every periodic noise (up to 2^25 cells) must tile the world exactly.
        assert!(n > 0 && n % 32 == 0, "a finite world is a multiple of 32 partitions");
        Config { seed, world: Some(n), sc: if bound.is_none() { n } else { 16 }, sc_offset: 0, bound: bound.unwrap_or(i64::MAX / 4), lakes: true } }
}

/// A planned lake: the cell holding it and its water's surface (mm).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LakeRef { pub k: u8, pub i: i64, pub j: i64, pub water: i64, pub terminal: bool }

/// One planned cell, at any level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Cell {
    pub sea: bool,
    /// Which neighbour it drains into (see [`DX`]), or NONE.
    pub down: u8,
    /// The channel's level at the cell's node (mm). Sea cells: 0.
    pub level: i64,
    /// Catchment through the cell, in fine (102.4 m) cells.
    pub acc: u64,
    /// Where along its outflow edge its own exit child sits (0..4).
    pub exit_idx: u8,
    pub exit_root: bool,
    pub sea_root: bool,
    pub closed: bool,
    /// > 0: a lake planned in this cell, its water this far above `level`.
    pub lake_h: i64,
    /// The lake (an ancestor's) this cell lies in.
    pub lake: Option<LakeRef>,
    /// On that lake's exit chain.
    pub on_exit: bool,
    /// Partitions: steps to sea.
    pub dist: i64,
    /// Cut off from its siblings' outlets (a planned pit; the tests count them).
    pub pit: bool,
    /// Its own area, in fine cells: its parent's, shared among the children
    /// (a partition: 2^20), so areas always add up exactly.
    pub own: u64,
    /// 102.4 m cells: within reach of a 6.55 km or 1.64 km lake's ring (only
    /// these may join a lake; saves looking for one everywhere else).
    pub near_lake: bool,
}

const SHARDS: usize = 64;
type Key = (u8, i64, i64);

/// The plan for one seed: every planned cell, worked out on first use (any
/// order, any thread: the same answer) and kept.
pub struct Plan {
    pub cfg: Config,
    blocks: Vec<Mutex<HashMap<Key, Arc<Vec<((i64, i64), Cell)>>>>>,
    conts: Mutex<HashMap<(i64, i64), Arc<Vec<Cell>>>>,
    conn: Mutex<HashMap<Key, Arc<Vec<(i64, i64)>>>>,
    converted: Mutex<HashMap<(i64, i64), usize>>,
    blobs: Mutex<HashMap<(i64, i64), Arc<Vec<(i64, i64, i64, i64)>>>>,
    /// Each cell's river curves through it (see [`Plan::course_curves`]).
    courses: Vec<Mutex<HashMap<Key, Arc<Vec<[(i64, i64); 9]>>>>>,
    /// Each cell's home parent ([`Plan::home`]) and each parent's pinned
    /// (exit and inflow) children, once worked out.
    homes: Vec<Mutex<HashMap<Key, (i64, i64)>>>,
    pins: Vec<Mutex<HashMap<Key, Arc<Vec<(i64, i64)>>>>>,
    moves1: Vec<Mutex<HashMap<Key, (i64, i64)>>>,
    fates: Vec<Mutex<HashMap<Key, Arc<Vec<(i64, i64)>>>>>,
    safes: Vec<Mutex<HashMap<Key, Arc<(bool, Vec<(i64, i64)>)>>>>,
    rets: Vec<Mutex<HashMap<Key, bool>>>,
    kidc: Vec<Mutex<HashMap<Key, Arc<Vec<(i64, i64)>>>>>,
    /// The global plan's land threshold on [`land_field`].
    thr: std::sync::OnceLock<i64>,
}


impl Plan {
    pub fn new(cfg: Config) -> Plan {
        if let Some(n) = cfg.world { assert!(n > 0 && n % cfg.sc == 0, "the world is whole continent squares") }
        Plan { cfg, blocks: (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect(), conts: Mutex::new(HashMap::new()), conn: Mutex::new(HashMap::new()), converted: Mutex::new(HashMap::new()), blobs: Mutex::new(HashMap::new()), courses: (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect(), homes: (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect(), pins: (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect(), moves1: (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect(), fates: (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect(), safes: (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect(), rets: (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect(), kidc: (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect(), thr: std::sync::OnceLock::new() }
    }

    /// The world's period in cells (0 for an endless plane): smooth noises wrap with it.
    pub fn period(&self) -> i64 { self.cfg.world.map_or(0, |n| n << 20) }

    /// Canonical index at level k (wraps when the world is finite).
    #[inline]
    pub fn canon(&self, k: usize, i: i64) -> i64 { match self.cfg.world { Some(n) => i.rem_euclid(n << (2 * k)), None => i } }

    /// How many cells were planned (all levels below partitions).
    pub fn planned(&self) -> usize { self.blocks.iter().map(|s| s.lock().unwrap().values().map(|b| b.len()).sum::<usize>()).sum::<usize>() }

    /// A hash of every planned block (for the plan-equality test).
    pub fn digest(&self) -> u64 {
        let mut all: Vec<(Key, u64)> = Vec::new();
        for s in &self.blocks { for (k, b) in s.lock().unwrap().iter() {
            let mut h = 0u64;
            for (_, c) in b.iter() { h = mix(h ^ c.level as u64 ^ (c.acc << 8) ^ (c.down as u64) << 60 ^ (c.lake_h as u64) << 3 ^ c.sea as u64) }
            all.push((*k, h));
        }}
        all.sort();
        all.iter().fold(0u64, |h, (k, v)| mix(h ^ v ^ (k.1 as u64).wrapping_mul(31) ^ (k.2 as u64).wrapping_mul(1_000_003) ^ k.0 as u64))
    }

    /// The planned cell (i, j) at level k.
    pub fn cell(&self, k: usize, i: i64, j: i64) -> Cell {
        let (i, j) = (self.canon(k, i), self.canon(k, j));
        if k == 0 { return self.partition(i, j) }
        self.locate(k, i, j).1
    }

    /// The parent cell (i, j) at level k is planned in (its geometric parent,
    /// or the neighbouring parent [`Plan::home`] moved it to), and the cell.
    pub fn locate(&self, k: usize, i: i64, j: i64) -> ((i64, i64), Cell) {
        let (i, j) = (self.canon(k, i), self.canon(k, j));
        let p = self.parent_of(k, i, j);
        let b = self.block(k, p.0, p.1);
        if let Ok(t) = b.binary_search_by(|e| e.0.cmp(&(i, j))) { return (p, b[t].1) }
        for d in 0..4 {
            let q = self.parent_of(k, i + DX[d], j + DY[d]);
            if q == p { continue }
            let b = self.block(k, q.0, q.1);
            if let Ok(t) = b.binary_search_by(|e| e.0.cmp(&(i, j))) { return (q, b[t].1) }
        }
        panic!("a cell is among its parent's children (level {k}, {i}, {j})")
    }

    /// Continent squares are irregular: a partition belongs to the square
    /// holding its centre moved by smooth noise (amplitude 0.3 of a square,
    /// wavelength about two squares, slope ≤ 0.45, so it never folds). The
    /// squares' sea rings follow those wandering edges, so continents don't
    /// sit on an even grid. (A world of one square doesn't move.) Returns
    /// the margin M of partitions a square's window reaches past its block.
    fn sq_margin(&self) -> i64 { if self.single_square() { 0 } else { self.cfg.sc * 3 / 10 + 1 } }
    /// A finite world with no bound (20.5): one global partition plan over
    /// the whole torus, land from a smooth periodic field, no squares.
    pub fn global(&self) -> bool { self.single_square() && self.cfg.bound > 1_000_000 }
    fn single_square(&self) -> bool { matches!(self.cfg.world, Some(n) if n / self.cfg.sc <= 1) }

    /// The continent square of partition (u, v) (indices shifted by the offset).
    pub fn square_of(&self, u: i64, v: i64) -> (i64, i64) {
        let s = self.cfg.sc;
        let (mut sx, mut sy) = if self.single_square() { (u.div_euclid(s), v.div_euclid(s)) } else {
            let (cu, cv) = ((u << 20) + (1 << 19), (v << 20) + (1 << 19));
            let amp = (s << 20) * 3 / 10;
            let l = 20 + (64 - (2 * s - 1).leading_zeros()); // wavelength: 2 squares, rounded up to a power of two
            let (nx, ny) = jit_noise_p(self.cfg.seed ^ S_SQ, cu, cv, l, self.period());
            ((cu + (nx - 512) * amp / 512).div_euclid(s << 20), (cv + (ny - 512) * amp / 512).div_euclid(s << 20))
        };
        if let Some(n) = self.cfg.world { sx = sx.rem_euclid((n / s).max(1)); sy = sy.rem_euclid((n / s).max(1)) }
        (sx, sy)
    }

    /// Window-local index (x, y) of square (sx, sy) → partition index.
    fn win_to_part(&self, sx: i64, sy: i64, x: i64, y: i64) -> (i64, i64) {
        let (s, m) = (self.cfg.sc, self.sq_margin());
        (self.canon(0, sx * s - m + x - self.cfg.sc_offset), self.canon(0, sy * s - m + y - self.cfg.sc_offset))
    }

    fn partition(&self, i: i64, j: i64) -> Cell {
        let (s, m) = (self.cfg.sc, self.sq_margin());
        let w = s + 2 * m;
        let (u, v) = (i + self.cfg.sc_offset, j + self.cfg.sc_offset);
        let (sx, sy) = self.square_of(u, v);
        let (mut lx, mut ly) = (u - (sx * s - m), v - (sy * s - m));
        if let Some(n) = self.cfg.world { lx = lx.rem_euclid(n); ly = ly.rem_euclid(n) }
        debug_assert!((0..w).contains(&lx) && (0..w).contains(&ly));
        self.continent(sx, sy)[(ly * w + lx) as usize]
    }

    /// The partition index of local (lx, ly) in continent square (sx, sy).
    pub fn partition_of(&self, sx: i64, sy: i64, lx: i64, ly: i64) -> (i64, i64) {
        let s = self.cfg.sc;
        (self.canon(0, sx * s + lx - self.cfg.sc_offset), self.canon(0, sy * s + ly - self.cfg.sc_offset))
    }

    /// Whether plan-space point (qx, qy) lies inside its continent's smooth
    /// footprint: the square's ellipses shrunk by 0–2.4 partitions of
    /// smooth noise (at 210 km, 52 km and 13 km). Planned land is every
    /// partition an ellipse touches, so the footprint only ever lies on
    /// planned land. The
    /// coast follows it at large scale ([`coast_mm`] treats a 6.55 km cell
    /// outside it as sea), so no partition square shows in a coastline.
    pub fn in_footprint(&self, qx: i64, qy: i64) -> bool {
        if self.global() {
            self.continent(0, 0);
            let thr = *self.thr.get().unwrap();
            let per = self.period();
            let seed = self.cfg.seed;
            let fine = jit_noise_p(seed ^ S_FOOT, qx, qy, 21, per).0 * 24 / 1023 + jit_noise_p(seed ^ S_FOOT ^ 1, qx, qy, 19, per).0 * 10 / 1023 + jit_noise_p(seed ^ S_FOOT ^ 2, qx, qy, 17, per).0 * 4 / 1023;
            return land_field(seed, qx, qy, per) - fine * FOOT_FINE > thr;
        }
        let s = self.cfg.sc;
        let (pi, pj) = (self.canon(0, qx >> 20), self.canon(0, qy >> 20));
        let (u, v) = (pi + self.cfg.sc_offset, pj + self.cfg.sc_offset);
        let (sx, sy) = self.square_of(u, v);
        let (mut lx, mut ly) = (u - sx * s, v - sy * s);
        if let Some(n) = self.cfg.world { let m = self.sq_margin(); lx = (lx + m).rem_euclid(n) - m; ly = (ly + m).rem_euclid(n) - m }
        self.continent(sx, sy);
        let blobs = self.blobs.lock().unwrap().get(&(sx, sy)).cloned().unwrap_or_default();
        if blobs.is_empty() { return false }
        // Position within the square, in sixteenths of a partition.
        let (fx, fy) = (lx * 16 + ((qx & ((1 << 20) - 1)) >> 16), ly * 16 + ((qy & ((1 << 20) - 1)) >> 16));
        let seed = self.cfg.seed;
        let per = self.period();
        let shrink = jit_noise_p(seed ^ S_FOOT, qx, qy, 21, per).0 * 24 / 1023 + jit_noise_p(seed ^ S_FOOT ^ 1, qx, qy, 19, per).0 * 10 / 1023 + jit_noise_p(seed ^ S_FOOT ^ 2, qx, qy, 17, per).0 * 4 / 1023;
        // Twice as rough on the larger squares of an unbounded world.
        let shrink = shrink * s / 16;
        blobs.iter().any(|&(cx, cy, a, b)| {
            let (a, b) = (a - shrink, b - shrink);
            if a <= 0 || b <= 0 { return false }
            let (dx, dy) = ((fx - cx) as i128, (fy - cy) as i128);
            let (a, b) = (a as i128, b as i128);
            dx * dx * b * b + dy * dy * a * a <= a * a * b * b
        })
    }

    /// Whether 6.55 km cell (i, j) is sea for the coast: planned sea, or
    /// outside the continent's footprint.
    pub fn coast_sea(&self, i: i64, j: i64) -> bool {
        self.cell(2, i, j).sea || !self.in_footprint((i << 16) + (1 << 15), (j << 16) + (1 << 15))
    }

    /// How many land partitions of continent square (sx, sy) the bound
    /// turned into inland sea.
    pub fn converted(&self, sx: i64, sy: i64) -> usize {
        let (sx, sy) = match self.cfg.world { Some(n) => (sx.rem_euclid(n / self.cfg.sc), sy.rem_euclid(n / self.cfg.sc)), None => (sx, sy) };
        self.continent(sx, sy); self.converted.lock().unwrap()[&(sx, sy)]
    }

    /// One continent square: its partitions' plan.
    pub fn continent(&self, sx: i64, sy: i64) -> Arc<Vec<Cell>> {
        let (sx, sy) = match self.cfg.world { Some(n) => (sx.rem_euclid(n / self.cfg.sc), sy.rem_euclid(n / self.cfg.sc)), None => (sx, sy) };
        if let Some(c) = self.conts.lock().unwrap().get(&(sx, sy)) { return c.clone() }
        let c = Arc::new(self.build_continent(sx, sy));
        self.conts.lock().unwrap().entry((sx, sy)).or_insert(c).clone()
    }

    fn build_continent(&self, sx: i64, sy: i64) -> Vec<Cell> {
        let (seed, s) = (self.cfg.seed, self.cfg.sc);
        // The square's window: its block and a margin of M partitions round it.
        let mg = self.sq_margin();
        let ws = s + 2 * mg;
        let n = (ws * ws) as usize;
        let ours: Vec<bool> = (0..n).map(|k| { let (x, y) = ((k as i64) % ws, (k as i64) / ws); self.square_of(sx * s - mg + x, sy * s - mg + y) == (sx, sy) }).collect();
        // Its sea ring: its partitions beside another square's (one square: its block's edge).
        let ring: Vec<bool> = (0..n).map(|k| {
            let (x, y) = ((k as i64) % ws, (k as i64) / ws);
            if !ours[k] { return false }
            if self.global() { return false }
            if self.single_square() { return x == 0 || y == 0 || x == ws - 1 || y == ws - 1 }
            (0..4).any(|d| { let (a, b) = (x + DX[d], y + DY[d]); a < 0 || b < 0 || a >= ws || b >= ws || !ours[(b * ws + a) as usize] })
        }).collect();
        let h = |a: u64, b: u64| hash(seed ^ S_CONT, sx as u64, sy as u64, a.wrapping_mul(1_000_003).wrapping_add(b));
        let mut land = vec![false; n];
        // The footprint varies per square, so squares don't tile visibly:
        // one in 8 is open ocean, 2 in 8 hold two separate smaller masses,
        // the rest one mass with an offset lobe (so the coast bends); sizes
        // 60–130 %, placed anywhere that keeps a partition of sea inside the
        // ring. Lengths in sixteenths of a partition.
        let kind = h(0, 0) % 8;
        let mut all_blobs: Vec<(i64, i64, i64, i64)> = Vec::new();
        if kind != 0 {
            let half = s * 8;
            let room = half - 24; // the farthest any land reaches from the middle
            let inside = |px: i64, py: i64, cx: i64, cy: i64, a: i64, b: i64| {
                let (dx, dy) = ((px - cx) as i128, (py - cy) as i128);
                let (a, b) = (a.max(1) as i128, b.max(1) as i128);
                dx * dx * b * b + dy * dy * a * a <= a * a * b * b
            };
            let dirs: [(i64, i64); 8] = [(16, 0), (11, 11), (0, 16), (-11, 11), (-16, 0), (-11, -11), (0, -16), (11, -11)];
            let jit = |k: u64, r: i64| if r <= 0 { 0 } else { (h(1, k) % (2 * r as u64 + 1)) as i64 - r };
            // Ellipses (centre, radii), each kept within `room` of the middle.
            let mut blobs: Vec<(i64, i64, i64, i64)> = Vec::new();
            // Off the middle by up to 0.2 of a square, clipped by the square's
            // own (wandering) sea ring rather than shrunk to fit, so
            // continents don't line up square by square. (A world of one
            // square keeps them inside its block.)
            let wander = if self.single_square() { 0 } else { s * 16 * 2 / 10 };
            let fit = |cx: i64, cy: i64, a: i64, b: i64| {
                if wander > 0 { return (cx, cy, a, b) }
                let reach = (cx - half).abs().max((cy - half).abs()) + a.max(b);
                if reach <= room { (cx, cy, a, b) } else { let k = (room - (cx - half).abs().max((cy - half).abs())).max(16); (cx, cy, a * k / a.max(b), b * k / a.max(b)) }
            };
            let (wx, wy) = (jit(10, wander), jit(11, wander));
            let half_x = half + wx;
            let half_y = half + wy;
            // Without a continent bound (a finite world, 20.5) continents grow 2.6×
            // (then fitted inside their square's ring).
            let scale = (if self.single_square() { 60 + (h(6, 0) % 71) as i64 } else { 60 + (h(6, 0) % 81) as i64 }) * if self.cfg.bound > 1_000 { 260 } else { 100 } / 100;
            if !self.single_square() {
                // 1–3 masses (kind 0 is open ocean), each anywhere within 0.35 of
                // a square of the middle, each with an offset lobe so coasts bend.
                let count = 1 + (h(7, 0) % 3) as i64;
                let spread = s * 16 * 35 / 100;
                // Without a bound the first is a whole continent: near the middle,
                // and as large as the square's ring allows (cut to fit below).
                let big = self.cfg.bound > 1_000;
                for m in 0..count as u64 {
                    let sp = if big && m == 0 { spread * 2 / 3 } else { spread };
                    let (cx, cy) = (half + jit(20 + 2 * m, sp), half + jit(21 + 2 * m, sp));
                    let (ra, rb) = if big && m == 0 {
                        (s * 16 * (34 + (h(8, m) % 16) as i64) / 100, s * 16 * (26 + (h(9, m) % 16) as i64) / 100)
                    } else { ((24 + (h(8, m) % 48) as i64) * scale / 100, (16 + (h(9, m) % 36) as i64) * scale / 100) };
                    let (ra, rb) = if h(10, m) % 2 == 0 { (ra, rb) } else { (rb, ra) };
                    blobs.push((cx, cy, ra, rb));
                    // Lobes (three on a whole continent), so coasts bend.
                    for t in 0..if big && m == 0 { 3 } else { 1 } {
                        let d = dirs[(h(11 + 8 * t, m) % 8) as usize];
                        let off = ra.max(rb) * (50 + (h(12 + 8 * t, m) % 40) as i64) / 100;
                        let f = 45 + (h(13 + 8 * t, m) % 25) as i64;
                        blobs.push((cx + d.0 * off / 16, cy + d.1 * off / 16, ra * f / 100, rb * f / 100));
                    }
                }
            } else if kind <= 2 {
                // Two separate masses either side of the middle.
                let d = dirs[(h(3, 0) % 8) as usize];
                let off = 30 + (h(3, 1) % 20) as i64;
                for (t, sgn) in [(0u64, 1i64), (1, -1)] {
                    let a = (24 + (h(2, 2 * t) % 24) as i64) * scale / 100;
                    let b = (16 + (h(2, 2 * t + 1) % 20) as i64) * scale / 100;
                    blobs.push(fit(half_x + sgn * d.0 * off / 16 + jit(2 + t, 8), half_y + sgn * d.1 * off / 16 + jit(4 + t, 8), a, b));
                }
            } else {
                let ra = (40 + (h(2, 0) % 40) as i64) * scale / 100;
                let rb = (24 + (h(2, 1) % 32) as i64) * scale / 100;
                let (ra, rb) = if h(2, 2) % 2 == 0 { (ra, rb) } else { (rb, ra) };
                let free = (room - ra.max(rb)).max(0);
                let (cx, cy) = (half_x + jit(0, free), half_y + jit(1, free));
                blobs.push(fit(cx, cy, ra, rb));
                let d = dirs[(h(3, 0) % 8) as usize];
                let off = (28 + (h(3, 1) % 20) as i64) * scale / 100;
                let (r2a, r2b) = ((20 + (h(4, 0) % 32) as i64) * scale / 100, (16 + (h(4, 1) % 24) as i64) * scale / 100);
                blobs.push(fit(cx + d.0 * off / 16, cy + d.1 * off / 16, r2a, r2b));
            }
            // Each ellipse stays half a partition clear of the square's sea ring (and
            // its window), so a coast is the ellipse's own, never the ring's edge.
            if !self.single_square() {
                for bl in blobs.iter_mut() {
                    let (cx, cy, a, b) = *bl;
                    let mut dmin = (cx + mg * 16).min(cy + mg * 16).min((s + mg) * 16 - cx).min((s + mg) * 16 - cy);
                    for k in 0..n {
                        if ours[k] && !ring[k] { continue }
                        let (x, y) = ((k as i64) % ws - mg, (k as i64) / ws - mg);
                        let (dx, dy) = ((x * 16 - cx).max(0).max(cx - (x * 16 + 16)), (y * 16 - cy).max(0).max(cy - (y * 16 + 16)));
                        dmin = dmin.min(isqrt64((dx * dx + dy * dy) as u64) as i64);
                    }
                    let r = (dmin - 8).max(8);
                    if a.max(b) > r { *bl = (cx, cy, a * r / a.max(b), b * r / a.max(b)) }
                }
            }
            for k in 0..n {
                if !ours[k] || ring[k] { continue }
                // Block coordinates (the ellipses are placed in the block).
                let (x, y) = ((k as i64) % ws - mg, (k as i64) / ws - mg);
                // Land wherever an ellipse touches the partition (its point
                // nearest the centre, per axis), so the smooth footprint,
                // which is the ellipses shrunk, lies on land by construction.
                if blobs.iter().any(|&(cx, cy, a, b)| inside((cx).clamp(x * 16, x * 16 + 16), (cy).clamp(y * 16, y * 16 + 16), cx, cy, a, b)) { land[k] = true }
            }
            all_blobs = blobs;
        }
        if self.global() {
            // Land where the smooth field, at any of 5 × 5 points over the
            // partition, comes within its largest change between points of the
            // threshold: so the footprint (the field above it) lies on land.
            let per = self.period();
            let samp: Vec<i64> = (0..n).map(|k| {
                let (x, y) = ((k as i64) % ws, (k as i64) / ws);
                (0..25).map(|t| land_field(seed, (x << 20) + (t % 5) * (1 << 18), (y << 20) + (t / 5) * (1 << 18), per)).max().unwrap()
            }).collect();
            // The threshold leaves LAND_PCT of the partitions' middles above it.
            let mut mids: Vec<i64> = (0..n).map(|k| land_field(seed, (((k as i64) % ws) << 20) + (1 << 19), (((k as i64) / ws) << 20) + (1 << 19), per)).collect();
            mids.sort_unstable();
            let thr = mids[n * (100 - LAND_PCT) / 100];
            let _ = self.thr.set(thr);
            for k in 0..n { land[k] = samp[k] + FIELD_STEP > thr }
        }
        let wrapn = self.global();
        let nbw = move |k: usize, d: u8| -> Option<usize> {
            let (x, y) = ((k as i64) % ws + DX[d as usize], (k as i64) / ws + DY[d as usize]);
            if wrapn { Some((y.rem_euclid(ws) * ws + x.rem_euclid(ws)) as usize) } else if x < 0 || y < 0 || x >= ws || y >= ws { None } else { Some((y * ws + x) as usize) }
        };
        let dist_of = |land: &[bool]| -> Vec<i64> {
            let mut d = vec![i64::MAX; n];
            let mut q = std::collections::VecDeque::new();
            for k in 0..n { if !land[k] { d[k] = 0; q.push_back(k) } }
            while let Some(k) = q.pop_front() {
                for dd in 0..4u8 {
                    let Some(m) = nbw(k, dd) else { continue };
                    if d[m] > d[k] + 1 { d[m] = d[k] + 1; q.push_back(m) }
                }
            }
            d
        };
        // The bound: land farther than `bound` from sea becomes inland sea.
        let d0 = dist_of(&land);
        self.blobs.lock().unwrap().insert((sx, sy), Arc::new(all_blobs));
        let mut converted = 0;
        for k in 0..n { if d0[k] > self.cfg.bound { land[k] = false; converted += 1 } }
        self.converted.lock().unwrap().insert((sx, sy), converted);
        let dist = dist_of(&land);
        let mut cells = vec![Cell { sea: true, down: NONE, ..Default::default() }; n];
        // Continental relief (19.2): a smooth target height per partition,
        // rising inland (grid distance to the sea, blurred three times so it
        // has no diamond steps) at 15–40 m per partition by smooth seeded
        // relief (839 and 419 km), so there are highlands and broad lowland
        // basins.
        let per = self.period();
        let centre = |k: usize| { let (gi, gj) = self.win_to_part(sx, sy, (k as i64) % ws, (k as i64) / ws); ((gi << 20) + (1 << 19), (gj << 20) + (1 << 19)) };
        // Distance to the sea by chamfer steps (5 along an axis, 7 across a
        // diagonal), so the land falls to the coast in every direction, not
        // along the lattice's axes as a count of steps does (diamonds).
        let cham: Vec<i64> = {
            let mut d = vec![i64::MAX; n];
            let mut q = std::collections::BinaryHeap::new();
            for k in 0..n { if !land[k] { d[k] = 0; q.push(std::cmp::Reverse((0i64, k))) } }
            while let Some(std::cmp::Reverse((c, k))) = q.pop() {
                if c > d[k] { continue }
                for dd in 0..8u8 {
                    let Some(m) = nbw(k, dd) else { continue };
                    let c2 = c + if dd < 4 { 5 } else { 7 };
                    if c2 < d[m] { d[m] = c2; q.push(std::cmp::Reverse((c2, m))) }
                }
            }
            d
        };
        let mut dsm: Vec<i64> = (0..n).map(|k| if land[k] { cham[k] * 256 / 5 } else { 0 }).collect();
        for _ in 0..3 {
            dsm = (0..n).map(|k| {
                if !land[k] { return 0 }
                let (mut sum, mut cnt) = (dsm[k], 1);
                for dd in 0..8u8 { if let Some(m) = nbw(k, dd) { sum += dsm[m]; cnt += 1 } }
                sum / cnt
            }).collect();
        }
        let target: Vec<i64> = (0..n).map(|k| {
            if !land[k] { return 0 }
            let (cx, cy) = centre(k);
            let r = (2 * jit_noise_p(seed ^ S_RELIEF, cx, cy, 23, per).0 + jit_noise_p(seed ^ S_RELIEF ^ 1, cx, cy, 22, per).0) / 3;
            // Valleys and spurs (±95 m, 420 and 210 km lattices), so rivers
            // gather into basins instead of running side by side to the coast.
            let v = (jit_noise_p(seed ^ S_RELIEF ^ 2, cx, cy, 22, per).0 - 512) * 125 + (jit_noise_p(seed ^ S_RELIEF ^ 3, cx, cy, 21, per).0 - 512) * 60;
            // Finer octaves (±30 and ±15 m at 210 and 105 km, on lattices offset
            // from the partitions'), amplitude in step with wavelength, so
            // courses wander at every scale the partitions can show.
            let (o1, o2) = (3i64 << 18, 1i64 << 18);
            let v = v + (jit_noise_p(seed ^ S_RELIEF ^ 4, cx + o1, cy + o1, 21, per).0 - 512) * 60 + (jit_noise_p(seed ^ S_RELIEF ^ 5, cx + o2, cy - o2, 20, per).0 - 512) * 30;
            (dsm[k] * (15_000 + 25 * r) / 256 + v).max(0)
        }).collect();
        // Each land partition drains by a priority flood on that relief from
        // the sea (its 4 neighbours, and a quad's one allowed diagonal where
        // the two partitions' children touch), so rivers follow the relief's
        // valleys in any direction and gather into large basins; `phi` is the
        // flooded level, which only rises upstream.
        let diag_ok = |k: usize, m: usize, dd: u8| -> bool {
            let (x, y) = ((k as i64) % ws, (k as i64) / ws);
            let (gi, gj) = self.win_to_part(sx, sy, x, y);
            let (qi, qj) = (gi.min(gi + DX[dd as usize]), gj.min(gj + DY[dd as usize]));
            let want = if dd < 6 { 0 } else { 1 };
            if quad_diagonal(seed ^ S_PDIAG, self.canon(0, qi), self.canon(0, qj)) != want { return false }
            let (mx, my) = ((m as i64) % ws, (m as i64) / ws);
            self.exit_exists(1, (gi, gj), self.win_to_part(sx, sy, mx, my))
        };
        // A step's cost from cell m in direction d (mm).
        let wstep = |m: usize, d: u8| -> i64 {
            let (mx, my) = centre(m);
            let (qx, qy) = (mx + DX[d as usize] * (1 << 19), my + DY[d as usize] * (1 << 19));
            // Three octaves (210, 420, 840 km) on offset lattices, equal
            // weights (so the low lines wander alike at every scale), squared
            // so they're cheap corridors that courses share.
            let f = jit_noise_p(seed ^ S_FIELD ^ 0x77, qx + (1 << 18), qy + (3 << 18), 21, per).0 + jit_noise_p(seed ^ S_FIELD ^ 0x78, qx - (1 << 19), qy + (1 << 19), 22, per).0 + jit_noise_p(seed ^ S_FIELD ^ 0x79, qx + (5 << 18), qy - (3 << 19), 23, per).0;
            let lo = m.min(nbw(m, d).unwrap_or(m)) as u64;
            let hi = m.max(nbw(m, d).unwrap_or(m)) as u64;
            let rnd = (hash(seed ^ S_PDOWN, 7, lo, hi) % RND_W) as i64;
            (WFLOOR + rnd + (f * f >> 12)) * if d < 4 { 10 } else { 14 }
        };
        // Courses: one shortest-path tree from the sea. A step costs the
        // seeded field (smooth, at 210 and 420 km on offset lattices, plus a
        // little per step) and, heavily, any climb against the relief, so
        // rivers run down the relief and round its highs, merge at any angle,
        // and take the field's low lines rather than rows of cells. `phi`,
        // the level each cell is reached at, only rises upstream.
        let mut phi: Vec<i64> = vec![i64::MAX; n];
        let mut via = vec![NONE; n];
        let mut dcost = vec![i64::MAX; n];
        let mut heap = std::collections::BinaryHeap::new();
        for k in 0..n { if !land[k] { phi[k] = -1; dcost[k] = 0; heap.push(std::cmp::Reverse((0i64, 0u64, k))) } }
        while let Some(std::cmp::Reverse((c, _, k))) = heap.pop() {
            if c > dcost[k] { continue }
            if land[k] { let q = nbw(k, via[k]).unwrap(); phi[k] = target[k].max(phi[q].max(0) + 1) }
            for dd in 0..8u8 {
                let Some(m) = nbw(k, dd) else { continue };
                if !land[m] || phi[m] != i64::MAX { continue }
                let climb = (if land[k] { target[k] } else { 0 } - target[m]).max(0);
                // A step that turns from the one below it costs 0.7, so a
                // staircase costs about 1.4 a diagonal, like one: courses run
                // and join at any angle, not along the axes and square on.
                let (dm, dk) = (dd ^ 1, if land[k] { via[k] } else { NONE });
                let w = if dk < 4 && dm < 4 && dm != dk { wstep(m, dm) * 7 / 10 } else { wstep(m, dm) };
                let cm = c + w + climb * CLIMB_K / 16;
                if cm >= dcost[m] { continue }
                if dd >= 4 && !diag_ok(m, k, dd ^ 1) { continue }
                dcost[m] = cm; via[m] = dd ^ 1;
                heap.push(std::cmp::Reverse((cm, hash(seed ^ S_PDOWN, sx as u64, sy as u64, m as u64), m)));
            }
        }
        for k in 0..n {
            if !land[k] { continue }
            let (x, y) = ((k as i64) % ws, (k as i64) / ws);
            let closed = dist[k] >= 2 && hash(seed ^ S_CLOSED, sx as u64, sy as u64, k as u64) % 10 == 0;
            let (gi, gj) = self.win_to_part(sx, sy, x, y);
            cells[k] = Cell { sea: false, down: if closed { NONE } else { via[k] }, closed, dist: dist[k], own: 1 << 20, exit_idx: (hash(seed ^ S_EXIT, 0, gi as u64, gj as u64) % 4) as u8, ..Default::default() };
        }
        let mut order: Vec<usize> = (0..n).filter(|&k| land[k]).collect();
        order.sort_by_key(|&k| (std::cmp::Reverse(phi[k]), k));
        let own = 1u64 << 20;
        for &k in &order {
            cells[k].acc += own;
            let d = cells[k].down;
            if d < 8 { let m = nbw(k, d).unwrap(); if !cells[m].sea { let a = cells[k].acc; cells[m].acc += a } }
        }
        // Levels: the flooded relief, never less than the step down the slope
        // law asks for (so they still never rise downstream), so neighbouring
        // partitions sit at similar heights instead of in blocks.
        for &k in order.iter().rev() {
            let c = cells[k];
            cells[k].level = if c.closed { phi[k] } else {
                let m = nbw(k, c.down).unwrap();
                let (gi, gj) = self.win_to_part(sx, sy, (k as i64) % ws, (k as i64) / ws);
                let up = uplift_pct(seed, (gi << 20) + (1 << 19), (gj << 20) + (1 << 19), per);
                let floor = if cells[m].sea { 0 } else { cells[m].level };
                phi[k].max(floor + drop_mm(0, c.acc) * up / 100)
            };
        }
        cells
    }

    /// The parent (level k − 1) of cell (i, j) at level k: the parent square
    /// holding the cell's centre moved by smooth seeded noise (amplitude
    /// 0.3 of the parent's size, wavelength two parents: slope ≤ 0.45, so the
    /// moved lattice never folds). Parents are thus irregular, nested unions
    /// of their children, and every boundary wanders at every level.
    pub fn parent_of(&self, k: usize, i: i64, j: i64) -> (i64, i64) {
        let (i, j) = (self.canon(k, i), self.canon(k, j));
        let p = self.jit_parent(k, i, j);
        if self.connected(k, p).binary_search(&(i, j)).is_ok() { return p }
        // Cut off from that parent's core: join a neighbour's parent instead,
        // where that neighbour is connected (so the child is too).
        for d in 0..4 {
            let n = (self.canon(k, i + DX[d]), self.canon(k, j + DY[d]));
            let q = self.jit_parent(k, n.0, n.1);
            if q != p && self.connected(k, q).binary_search(&n).is_ok() { return q }
        }
        p
    }

    /// The parent the moved centre falls in (before the connectivity repair).
    fn jit_parent(&self, k: usize, i: i64, j: i64) -> (i64, i64) {
        let (sl, pl) = (size_log(k), size_log(k - 1));
        let (cx, cy) = ((i << sl) + (1i64 << sl) / 2, (j << sl) + (1i64 << sl) / 2);
        let amp = (1i64 << pl) * 3 / 10;
        let (nx, ny) = jit_noise_p(self.cfg.seed ^ S_JIT ^ k as u64, cx, cy, pl + 1, self.period());
        (self.canon(k - 1, (cx + (nx - 512) * amp / 512) >> pl), self.canon(k - 1, (cy + (ny - 512) * amp / 512) >> pl))
    }

    /// The children whose moved centre falls in parent `p` and that are
    /// 4-connected, through such children, to its core: the central 2 × 2,
    /// which the move (≤ 1.2 children) can never take out. Sorted.
    fn connected(&self, k: usize, p: (i64, i64)) -> Arc<Vec<(i64, i64)>> {
        let key = (k as u8, p.0, p.1);
        if let Some(v) = self.conn.lock().unwrap().get(&key) { return v.clone() }
        let mut member = std::collections::HashSet::new();
        for b in -1..5 { for a in -1..5 {
            let c = (self.canon(k, p.0 * 4 + a), self.canon(k, p.1 * 4 + b));
            if self.jit_parent(k, c.0, c.1) == p { member.insert(c); }
        }}
        let mut seen = std::collections::HashSet::new();
        let mut stack: Vec<(i64, i64)> = Vec::new();
        for b in 1..3 { for a in 1..3 { let c = (self.canon(k, p.0 * 4 + a), self.canon(k, p.1 * 4 + b)); if member.contains(&c) && seen.insert(c) { stack.push(c) } } }
        while let Some(c) = stack.pop() {
            for d in 0..4 { let n = (self.canon(k, c.0 + DX[d]), self.canon(k, c.1 + DY[d])); if member.contains(&n) && seen.insert(n) { stack.push(n) } }
        }
        let mut v: Vec<(i64, i64)> = seen.into_iter().collect();
        v.sort_unstable();
        let v = Arc::new(v);
        self.conn.lock().unwrap().entry(key).or_insert(v).clone()
    }

    /// The level-`to` ancestor of cell (i, j) at level `from`.
    pub fn ancestor(&self, from: usize, i: i64, j: i64, to: usize) -> (i64, i64) {
        let (mut i, mut j) = (self.canon(from, i), self.canon(from, j));
        for k in (to + 1..=from).rev() { (i, j) = self.parent_of(k, i, j) }
        (i, j)
    }

    /// The children (level k) of cell (pi, pj) at level k − 1, sorted.
    pub fn kids(&self, k: usize, pi: i64, pj: i64) -> Vec<(i64, i64)> {
        let key = (k as u8, self.canon(k - 1, pi), self.canon(k - 1, pj));
        let shard = Self::shard(0x90, key);
        if let Some(v) = self.kidc[shard].lock().unwrap().get(&key) { return (**v).clone() }
        let v = Arc::new(self.kids_calc(k, pi, pj));
        (**self.kidc[shard].lock().unwrap().entry(key).or_insert(v)).clone()
    }

    fn kids_calc(&self, k: usize, pi: i64, pj: i64) -> Vec<(i64, i64)> {
        let mut v = Vec::with_capacity(24);
        for b in -2..6 { for a in -2..6 {
            let (i, j) = (self.canon(k, pi * 4 + a), self.canon(k, pj * 4 + b));
            if self.parent_of(k, i, j) == (pi, pj) { v.push((i, j)) }
        }}
        v.sort_unstable();
        v.dedup();
        v
    }

    /// The parent cell c (level k) is planned in. Its geometric parent
    /// ([`Plan::parent_of`]), unless c lies on that parent's edge with a
    /// neighbouring land parent that no river crosses to or from, and that
    /// neighbour's river curve is clearly nearer (MOVE_PCT): then it joins
    /// that neighbour, so divides lie between the courses, as the surface
    /// says, not on the cells' edges. Exit and inflow children, lakes and
    /// closed basins never move, and c only joins a neighbour that keeps
    /// the child beside it. It reads level k − 1 only (cells and their
    /// curves), never level k, so planning a level never needs itself.
    pub fn home(&self, k: usize, c: (i64, i64)) -> (i64, i64) {
        let c = (self.canon(k, c.0), self.canon(k, c.1));
        if OLD_ROUTING || k < MOVE_K || MOVE_PCT == 0 { return self.parent_of(k, c.0, c.1) }
        let key = (k as u8, c.0, c.1);
        let shard = Self::shard(0xa0, key);
        if let Some(&h) = self.homes[shard].lock().unwrap().get(&key) { return h }
        let h = self.home_calc(k, c);
        self.homes[shard].lock().unwrap().insert(key, h);
        h
    }

    fn shard(tag: u64, key: Key) -> usize { (mix(tag << 56 ^ (key.0 as u64) << 48 ^ (key.1 as u64).wrapping_mul(0x9e37_79b9) ^ (key.2 as u64).wrapping_mul(0x85eb_ca6b)) % SHARDS as u64) as usize }

    /// Parent p's exit child and inflow children (level k), which never move.
    fn pinned(&self, k: usize, p: (i64, i64), pc: &Cell) -> Arc<Vec<(i64, i64)>> {
        let key = (k as u8, p.0, p.1);
        let shard = Self::shard(0xb0, key);
        if let Some(v) = self.pins[shard].lock().unwrap().get(&key) { return v.clone() }
        let mut v = Vec::new();
        if pc.down < 8 {
            let t = (self.canon(k - 1, p.0 + DX[pc.down as usize]), self.canon(k - 1, p.1 + DY[pc.down as usize]));
            if let Some((e, _, _)) = self.exit_pair(k, p, t) { v.push(e) }
        }
        for d in 0..8usize {
            let q = (self.canon(k - 1, p.0 + DX[d]), self.canon(k - 1, p.1 + DY[d]));
            let qc = self.cell(k - 1, q.0, q.1);
            if qc.sea || qc.down >= 8 { continue }
            if (self.canon(k - 1, q.0 + DX[qc.down as usize]), self.canon(k - 1, q.1 + DY[qc.down as usize])) != p { continue }
            if let Some((_, e, _)) = self.exit_pair(k, q, p) { v.push(e) }
        }
        let v = Arc::new(v);
        self.pins[shard].lock().unwrap().entry(key).or_insert(v).clone()
    }

    /// First-stage move: the nearer neighbouring course rule alone (pure:
    /// level k − 1 and geometry only), kept once worked out.
    fn move1(&self, k: usize, c: (i64, i64)) -> (i64, i64) {
        let c = (self.canon(k, c.0), self.canon(k, c.1));
        let key = (k as u8, c.0, c.1);
        let shard = Self::shard(0xc0, key);
        if let Some(&h) = self.moves1[shard].lock().unwrap().get(&key) { return h }
        let h = self.move1_calc(k, c);
        self.moves1[shard].lock().unwrap().insert(key, h);
        h
    }

    fn move1_calc(&self, k: usize, c: (i64, i64)) -> (i64, i64) {
        let p = self.parent_of(k, c.0, c.1);
        let mut cands: Vec<(i64, i64)> = Vec::new();
        for d in 0..4 {
            let q = self.parent_of(k, c.0 + DX[d], c.1 + DY[d]);
            if q != p && !cands.contains(&q) { cands.push(q) }
        }
        if cands.is_empty() { return p }
        let pc = self.cell(k - 1, p.0, p.1);
        // A lake's own cell and closed basins stay whole. Cells inside a
        // lake's cell move like any other where c lies clear of the water
        // (beyond the widest ring by one cell of this level): else the divide
        // beside them stayed on their straight edge, a wall along the lake's
        // inflows. Under the ring they stay, or the bowl (lowered only in the
        // lake's cells) clipped the shore straight along the moved cells.
        let near_water = |x: &Cell| x.lake.is_some_and(|l| {
            let (sl, cl) = (size_log(l.k as usize), size_log(k));
            let per = self.period();
            let wrapd = |d: i64| if per > 0 { let d = d.rem_euclid(per); if d > per / 2 { d - per } else { d } } else { d };
            let (dx, dy) = (wrapd((c.0 << cl) + (1i64 << cl) / 2 - (l.i << sl) - (1i64 << sl) / 2) as i128, wrapd((c.1 << cl) + (1i64 << cl) / 2 - (l.j << sl) - (1i64 << sl) / 2) as i128);
            let r = (if l.terminal { (1i64 << sl) * 12 / 100 } else { (1i64 << sl) * 35 / 100 } * 115 / 100 + (1i64 << cl)) as i128;
            dx * dx + dy * dy < r * r
        });
        let still = |x: &Cell| x.sea || x.down >= 8 || x.closed || x.lake_h > 0 || near_water(x);
        if still(&pc) { return p }
        // Exit and inflow children stay (their pairs are worked out from the
        // geometric children, on both sides).
        if self.pinned(k, p, &pc).contains(&c) { return p }
        let t = (self.canon(k - 1, p.0 + DX[pc.down as usize]), self.canon(k - 1, p.1 + DY[pc.down as usize]));
        let dp = self.course_dist(k, p, c);
        let mut best: Option<((i64, i64), i64)> = None;
        for &q in &cands {
            let qc = self.cell(k - 1, q.0, q.1);
            if still(&qc) { continue }
            let q_to_p = (self.canon(k - 1, q.0 + DX[qc.down as usize]), self.canon(k - 1, q.1 + DY[qc.down as usize])) == p;
            if !MOVE_FLOW && (t == q || q_to_p) { continue }
            let dq = self.course_dist(k, q, c);
            if dq as i128 * 100 >= dp as i128 * MOVE_PCT as i128 { continue }
            if best.map_or(true, |b| dq < b.1) { best = Some((q, dq)) }
        }
        best.map_or(p, |b| b.0)
    }

    /// The move confirmed, in stages that each read only the ones before
    /// (so both blocks agree and nothing is cut off from its outlet):
    /// - first stage ([`Plan::move1`]): the nearer course alone;
    /// - [`Plan::stays_reach`]: the children p keeps by it that reach p's
    ///   outlets (exit child, sea-facing children) through each other; p is
    ///   safe if all do;
    /// - [`Plan::joins`]: c joins q from a safe parent only if it sits
    ///   beside one of q's kept children that reach q's outlets, so no
    ///   arrival relies on another;
    /// - [`Plan::returns_ok`]: children turned back must reach p's outlets
    ///   through what p keeps, or p keeps all its children (its plain
    ///   geometric block, always connected).
    fn home_calc(&self, k: usize, c: (i64, i64)) -> (i64, i64) {
        let p = self.parent_of(k, c.0, c.1);
        let q = self.move1(k, c);
        if q == p || !self.stays_reach(k, p).0 || !self.returns_ok(k, p) { return p }
        if self.joins(k, q).binary_search(&c).is_ok() { q } else { p }
    }

    /// Parent p's outlets among its children: the exit child, and children
    /// beside a sea parent.
    fn is_outlet(&self, k: usize, p: (i64, i64), ex: Option<(i64, i64)>, x: (i64, i64)) -> bool {
        ex == Some(x) || (0..4).any(|d| { let r = self.parent_of(k, x.0 + DX[d], x.1 + DY[d]); r != p && self.cell(k - 1, r.0, r.1).sea })
    }

    /// Reach through `set` (sorted) from p's outlets; whether each reaches.
    fn reach_in(&self, k: usize, p: (i64, i64), set: &[(i64, i64)], ex: Option<(i64, i64)>, from: &[bool]) -> Vec<bool> {
        let nb = |x: (i64, i64), d: usize| (self.canon(k, x.0 + DX[d]), self.canon(k, x.1 + DY[d]));
        let mut seen = vec![false; set.len()];
        let mut st: Vec<usize> = (0..set.len()).filter(|&t| from[t] || self.is_outlet(k, p, ex, set[t])).collect();
        for &t in &st { seen[t] = true }
        while let Some(t) = st.pop() { for d in 0..4 { if let Ok(u) = set.binary_search(&nb(set[t], d)) { if !seen[u] { seen[u] = true; st.push(u) } } } }
        seen
    }

    /// Whether p is safe, and its kept children (first stage) that reach its
    /// outlets, sorted. Kept once worked out.
    fn stays_reach(&self, k: usize, p: (i64, i64)) -> Arc<(bool, Vec<(i64, i64)>)> {
        let key = (k as u8, p.0, p.1);
        let shard = Self::shard(0xe0, key);
        if let Some(v) = self.safes[shard].lock().unwrap().get(&key) { return v.clone() }
        let pc = self.cell(k - 1, p.0, p.1);
        let stays: Vec<(i64, i64)> = self.kids(k, p.0, p.1).into_iter().filter(|&x| self.move1(k, x) == p).collect();
        let v = if pc.sea { (true, stays) } else {
            let ex = self.exit_child(k, p, &pc);
            let r = self.reach_in(k, p, &stays, ex, &vec![false; stays.len()]);
            (r.iter().all(|&b| b), stays.iter().zip(&r).filter(|e| *e.1).map(|e| *e.0).collect())
        };
        let v = Arc::new(v);
        self.safes[shard].lock().unwrap().entry(key).or_insert(v).clone()
    }

    /// The children that join q: neighbours' edge children whose first-stage
    /// move is to q, from safe parents, beside one of q's reaching kept
    /// children. Sorted; kept once worked out.
    fn joins(&self, k: usize, q: (i64, i64)) -> Arc<Vec<(i64, i64)>> {
        let key = (k as u8, q.0, q.1);
        let shard = Self::shard(0xd0, key);
        if let Some(v) = self.fates[shard].lock().unwrap().get(&key) { return v.clone() }
        let nb = |x: (i64, i64), d: usize| (self.canon(k, x.0 + DX[d]), self.canon(k, x.1 + DY[d]));
        let sr = self.stays_reach(k, q);
        let mut v: Vec<(i64, i64)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for &x in sr.1.iter() { for d in 0..4 {
            let n = nb(x, d);
            if !seen.insert(n) { continue }
            let r = self.parent_of(k, n.0, n.1);
            if r == q || self.move1(k, n) != q || !self.stays_reach(k, r).0 { continue }
            v.push(n);
        }}
        v.sort_unstable();
        let v = Arc::new(v);
        self.fates[shard].lock().unwrap().entry(key).or_insert(v).clone()
    }

    /// Whether the children p turns back (first-stage movers that q doesn't
    /// take) reach p's outlets through p's reaching kept children.
    fn returns_ok(&self, k: usize, p: (i64, i64)) -> bool {
        let key = (k as u8, p.0, p.1);
        let shard = Self::shard(0xf0, key);
        if let Some(&v) = self.rets[shard].lock().unwrap().get(&key) { return v }
        let sr = self.stays_reach(k, p);
        let v = !sr.0 || {
            let back: Vec<(i64, i64)> = self.kids(k, p.0, p.1).into_iter().filter(|&x| { let q = self.move1(k, x); q != p && self.joins(k, q).binary_search(&x).is_err() }).collect();
            back.is_empty() || {
                let mut set: Vec<(i64, i64)> = sr.1.iter().copied().chain(back.iter().copied()).collect();
                set.sort_unstable();
                let from: Vec<bool> = set.iter().map(|x| sr.1.binary_search(x).is_ok()).collect();
                let pc = self.cell(k - 1, p.0, p.1);
                let r = self.reach_in(k, p, &set, self.exit_child(k, p, &pc), &from);
                back.iter().all(|x| r[set.binary_search(x).unwrap()])
            }
        };
        self.rets[shard].lock().unwrap().insert(key, v);
        v
    }

    /// Parent p's exit child (level k), if it drains into a land neighbour.
    fn exit_child(&self, k: usize, p: (i64, i64), pc: &Cell) -> Option<(i64, i64)> {
        if pc.down >= 8 { return None }
        let t = (self.canon(k - 1, p.0 + DX[pc.down as usize]), self.canon(k - 1, p.1 + DY[pc.down as usize]));
        if self.cell(k - 1, t.0, t.1).sea { return None }
        self.exit_pair(k, p, t).map(|e| e.0)
    }

    /// The children planned in parent (pi, pj) at level k − 1: its geometric
    /// children that stay, and its neighbours' edge children that join it.
    fn kids_home(&self, k: usize, pi: i64, pj: i64) -> Vec<(i64, i64)> {
        let geo = self.kids(k, pi, pj);
        if OLD_ROUTING || k < MOVE_K || MOVE_PCT == 0 { return geo }
        let p = (pi, pj);
        let mut v: Vec<(i64, i64)> = geo.iter().copied().filter(|&c| self.home(k, c) == p).collect();
        let mut seen = std::collections::HashSet::new();
        for &c in &geo { for d in 0..4 {
            let n = (self.canon(k, c.0 + DX[d]), self.canon(k, c.1 + DY[d]));
            if !seen.insert(n) || self.parent_of(k, n.0, n.1) == p { continue }
            if self.home(k, n) == p { v.push(n) }
        }}
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Distance (cells) from child c's centre (level k) to the river curves
    /// through parent p (level k − 1), moved next to c on a wrapping world.
    fn course_dist(&self, k: usize, p: (i64, i64), c: (i64, i64)) -> i64 {
        let (sl, pl) = (size_log(k), size_log(k - 1));
        let (cx, cy) = ((c.0 << sl) + (1i64 << sl) / 2, (c.1 << sl) + (1i64 << sl) / 2);
        let per = self.period();
        let near = |v: i64, a: i64| if per > 0 { let d = (v - a).rem_euclid(per); if d > per / 2 { a + d - per } else { a + d } } else { v };
        let (px, py) = ((p.0 << pl) + (1i64 << pl) / 2, (p.1 << pl) + (1i64 << pl) / 2);
        let (ox, oy) = (near(px, cx) - px, near(py, cy) - py);
        let mut d2 = i128::MAX;
        for cv in self.course_curves(k - 1, p.0, p.1).iter() {
            for t in 0..8 { d2 = d2.min(seg_dist2(cx, cy, cv[t].0 + ox, cv[t].1 + oy, cv[t + 1].0 + ox, cv[t + 1].1 + oy)) }
        }
        if d2 == i128::MAX { i64::MAX / 4 } else { isqrt(d2 as u128) as i64 }
    }

    /// Where cell `f` (level k − 1) drains into its neighbour `t`: one of the
    /// adjacent pairs (child of f, child of t, direction), chosen by seed.
    /// Both sides work it out the same way.
    fn exit_pairs(&self, k: usize, f: (i64, i64), t: (i64, i64)) -> Vec<((i64, i64), (i64, i64), u8)> {
        let mut pairs = Vec::new();
        for c in self.kids(k, f.0, f.1) { for d in 0..4u8 {
            let n = (self.canon(k, c.0 + DX[d as usize]), self.canon(k, c.1 + DY[d as usize]));
            if self.parent_of(k, n.0, n.1) == t { pairs.push((c, n, d)) }
        }}
        pairs
    }

    /// Whether cells f and t at level k − 1 touch through their children
    /// (no plan needed, so safe while their level is being built).
    pub fn exit_exists(&self, k: usize, f: (i64, i64), t: (i64, i64)) -> bool { !self.exit_pairs(k, f, t).is_empty() }

    /// Where f drains into t (level k − 1), as a child pair. The pair nearest
    /// to where the river's curve at their level crosses from f into t (the
    /// midpoint of the two cells' points on it), so rivers follow that smooth
    /// curve rather than the cells' staircase. Both cells compute the same.
    pub fn exit_pair(&self, k: usize, f: (i64, i64), t: (i64, i64)) -> Option<((i64, i64), (i64, i64), u8)> {
        let pairs = self.exit_pairs(k, f, t);
        if pairs.is_empty() { return None }
        if OLD_ROUTING {
            let h = hash(self.cfg.seed ^ S_EXIT, k as u64, (f.0 as u64) << 32 ^ f.1 as u64, (t.0 as u64) << 32 ^ t.1 as u64);
            let m = pairs.len();
            let (lo, hi) = if m >= 5 { (m / 5, m - m / 5) } else { (0, m) };
            return Some(pairs[lo + (h % (hi - lo) as u64) as usize]);
        }
        // t unwrapped next to f, then the curve's joining point.
        let near = |v: i64, a: i64, kk: usize| match self.cfg.world { Some(nw) => { let per = nw << (2 * kk); let d = (v - a).rem_euclid(per); if d > per / 2 { a + d - per } else { a + d } } None => v };
        let tu = (near(t.0, f.0, k - 1), near(t.1, f.1, k - 1));
        let (a, b) = (self.chain_pt(k - 1, f.0, f.1), self.chain_pt(k - 1, tu.0, tu.1));
        let target = ((a.0 + b.0).div_euclid(2), (a.1 + b.1).div_euclid(2));
        let sl = size_log(k);
        let half = (1i64 << sl) / 2;
        let pos = |c: (i64, i64)| ((near(c.0, f.0 * 4, k) << sl) + half, (near(c.1, f.1 * 4, k) << sl) + half);
        pairs.into_iter().min_by_key(|&(c, n, _)| {
            let (pc, pn) = (pos(c), pos(n));
            let (mx, my) = ((pc.0 + pn.0) / 2 - target.0, (pc.1 + pn.1) / 2 - target.1);
            ((mx as i128) * (mx as i128) + (my as i128) * (my as i128), c, n)
        })
    }

    /// A cell's jittered point at level k1 (±0.45 of a cell), for river curves.
    fn cell_pt(&self, k1: usize, i: i64, j: i64) -> (i64, i64) {
        let pl = size_log(k1);
        let (ci, cj) = (self.canon(k1, i), self.canon(k1, j));
        let h = hash(self.cfg.seed ^ S_PJIT, (k1 + 1) as u64, ci as u64, cj as u64);
        let r = (1i64 << pl) * 45 / 100;
        let jx = ((h & 0xffff) as i64 * (2 * r + 1) >> 16) - r;
        let jy = (((h >> 16) & 0xffff) as i64 * (2 * r + 1) >> 16) - r;
        // Waves (WAVE_PCT of the offset): a point's x offset follows a sine
        // along its column (its y offset, along its row), with a period of
        // 3–6 cells and a phase seeded per column (row). So a straight run of
        // cells swings across its width within a few cells; independent
        // jitter alone now and then lines up into a straight line for 100 km
        // or more. Periods and phases differ from column to column, so no two
        // runs swing alike.
        let wv = |t: i64, other: i64, salt: u64| {
            let h = hash(self.cfg.seed ^ S_WAVE ^ salt, k1 as u64, other as u64, 0);
            let per = 3 + (h % 4) as i64;
            let ph = ((h >> 8) % 1024) as i64;
            sin1024(t * 1024 / per + ph) * r / 1024
        };
        let jx = (wv(cj, ci, 1) * WAVE_PCT + jx * (100 - WAVE_PCT)) / 100;
        let jy = (wv(ci, cj, 2) * WAVE_PCT + jy * (100 - WAVE_PCT)) / 100;
        ((i << pl) + (1i64 << pl) / 2 + jx, (j << pl) + (1i64 << pl) / 2 + jy)
    }

    /// A cell's point on its river at level k1: its jittered point averaged
    /// along the river's main line, two cells up and two down (1, 2, 4, 2, 1),
    /// so a staircase of cells becomes a smooth diagonal. (i, j) unwrapped;
    /// needs level k1 planned.
    pub fn chain_pt(&self, k1: usize, i: i64, j: i64) -> (i64, i64) {
        let main_up = |a: i64, b: i64| -> Option<(i64, i64)> {
            let mut best: Option<(u64, i64, i64)> = None;
            for d in 0..8usize {
                let (qi, qj) = (a + DX[d], b + DY[d]);
                let q = self.cell(k1, qi, qj);
                if q.sea || q.down >= 8 || q.down as usize != (d ^ 1) { continue }
                if best.map_or(true, |bb| q.acc > bb.0) { best = Some((q.acc, qi, qj)) }
            }
            best.map(|bb| (bb.1, bb.2))
        };
        let down_of = |a: i64, b: i64| -> Option<(i64, i64)> { let c = self.cell(k1, a, b); if c.sea || c.down >= 8 { None } else { Some((a + DX[c.down as usize], b + DY[c.down as usize])) } };
        // The lattice centres are averaged (cutting the staircase's corners);
        // the cell's own jitter is added undamped, so every level keeps its
        // wiggle (averaging the jittered points too straightened rivers).
        let pl = size_log(k1);
        let ctr = |a: i64, b: i64| ((a << pl) + (1i64 << pl) / 2, (b << pl) + (1i64 << pl) / 2);
        let (mut x, mut y, mut w) = (0i128, 0i128, 0i128);
        let mut add = |q: (i64, i64), kk: i128| { x += q.0 as i128 * kk; y += q.1 as i128 * kk; w += kk };
        add(ctr(i, j), 4);
        if let Some(u) = main_up(i, j) { add(ctr(u.0, u.1), 2); if let Some(u2) = main_up(u.0, u.1) { add(ctr(u2.0, u2.1), 1) } }
        if let Some(dn) = down_of(i, j) { add(ctr(dn.0, dn.1), 2); if let Some(d2) = down_of(dn.0, dn.1) { add(ctr(d2.0, d2.1), 1) } }
        let own = self.cell_pt(k1, i, j);
        let c0 = ctr(i, j);
        (x.div_euclid(w) as i64 + own.0 - c0.0, y.div_euclid(w) as i64 + own.1 - c0.1)
    }

    /// The parent level's surface at a child's centre: a quadratic B-spline
    /// over the parents' node levels (5 × 5 around parent (pi, pj)), the
    /// same smooth surface whichever parent asks (bilinear creased along
    /// every parent's edge, which showed as square tiles in the relief).
    fn parent_surface(&self, k: usize, c: (i64, i64), g: &[[i64; 5]; 5], pi: i64, pj: i64) -> i64 {
        let sl = size_log(k);
        let unwrap = |v: i64, p: i64| match self.cfg.world { Some(n) => { let per = n << (2 * k); let d = (v - p * 4).rem_euclid(per); if d > per / 2 { p * 4 + d - per } else { p * 4 + d } } None => v };
        let (ci, cj) = (unwrap(c.0, pi), unwrap(c.1, pj));
        let (cx, cy) = ((ci << sl) + (1i64 << sl) / 2, (cj << sl) + (1i64 << sl) / 2);
        self.surface_at(k, cx, cy, g, pi, pj)
    }

    /// [`Plan::parent_surface`] at a point (x, y), unwrapped next to parent (pi, pj).
    fn surface_at(&self, k: usize, cx: i64, cy: i64, g: &[[i64; 5]; 5], pi: i64, pj: i64) -> i64 {
        let ps = 1i64 << size_log(k - 1);
        // Relative to the centre of parent (pi, pj): the nearest node and the
        // offset from it (−ps/2 ≤ t < ps/2), per axis.
        let near = |u: i64| { let n = (u + ps / 2).div_euclid(ps).clamp(-1, 1); (n, (u - n * ps).clamp(-ps / 2, ps / 2)) };
        let ((nx, tx), (ny, ty)) = (near(cx - (pi * ps + ps / 2)), near(cy - (pj * ps + ps / 2)));
        let wts = |t: i64| { let (h, t) = ((ps / 2) as i128, t as i128); [(h - t) * (h - t), 3 * h * h * 2 - 2 * t * t, (h + t) * (h + t)] };
        let (wx, wy) = (wts(tx), wts(ty));
        let mut sum = 0i128;
        for b in 0..3 { for a in 0..3 {
            sum += wx[a] * wy[b] * g[(ny + 1 + b as i64) as usize][(nx + 1 + a as i64) as usize] as i128;
        }}
        let tot = 2 * (ps as i128) * (ps as i128);
        sum.div_euclid(tot * tot) as i64
    }

    /// The river curves through cell (i, j) at level k1 (canonical): from
    /// the midpoint with each cell draining into it (or its own point, at a
    /// head) round its point to the midpoint with the cell it drains into;
    /// quadratic B-splines through the chain points. Kept once worked out.
    fn course_curves(&self, k1: usize, i: i64, j: i64) -> Arc<Vec<[(i64, i64); 9]>> {
        let key = (k1 as u8, i, j);
        let shard = (mix(0xc0u64 << 56 ^ (k1 as u64) << 48 ^ (i as u64).wrapping_mul(0x9e37_79b9) ^ (j as u64).wrapping_mul(0x85eb_ca6b)) % SHARDS as u64) as usize;
        if let Some(v) = self.courses[shard].lock().unwrap().get(&key) { return v.clone() }
        let quad = |s0: (i64, i64), c0: (i64, i64), e1: (i64, i64)| -> [(i64, i64); 9] {
            let ct = (2 * c0.0 - (s0.0 + e1.0).div_euclid(2), 2 * c0.1 - (s0.1 + e1.1).div_euclid(2));
            core::array::from_fn(|t| { let t = t as i64; ((((8 - t) * (8 - t) * s0.0 + 2 * t * (8 - t) * ct.0 + t * t * e1.0) as i128).div_euclid(64) as i64, (((8 - t) * (8 - t) * s0.1 + 2 * t * (8 - t) * ct.1 + t * t * e1.1) as i128).div_euclid(64) as i64) })
        };
        let mid = |a: (i64, i64), b: (i64, i64)| ((a.0 + b.0).div_euclid(2), (a.1 + b.1).div_euclid(2));
        let mut v = Vec::new();
        let q = self.cell(k1, i, j);
        if !q.sea && q.down < 8 {
            let cq = self.chain_pt(k1, i, j);
            let e1 = mid(cq, self.chain_pt(k1, i + DX[q.down as usize], j + DY[q.down as usize]));
            let mut any = false;
            for d in 0..8usize {
                let (ui, uj) = (i + DX[d], j + DY[d]);
                let u = self.cell(k1, ui, uj);
                if u.sea || u.down as usize != (d ^ 1) { continue }
                any = true;
                v.push(quad(mid(self.chain_pt(k1, ui, uj), cq), cq, e1));
            }
            if !any { v.push(quad(cq, cq, e1)) }
        }
        let v = Arc::new(v);
        self.courses[shard].lock().unwrap().entry(key).or_insert(v).clone()
    }

    /// Plans every block that the cells over x0..x1, y0..y1 (plus `margin`
    /// cells round them) belong to, level by level from the coarsest, each
    /// level's blocks in parallel. Only a warm-up: the plan is the same
    /// either way, but planned lazily from many threads at once, the
    /// threads all wait on (or duplicate) the same coarse blocks first.
    pub fn warm(&self, x0: i64, y0: i64, x1: i64, y1: i64, margin: i64) {
        use rayon::prelude::*;
        for k in 1..=5usize {
            let sl = size_log(k);
            let (i0, i1, j0, j1) = (((x0 - margin) >> sl) - 1, ((x1 + margin) >> sl) + 1, ((y0 - margin) >> sl) - 1, ((y1 + margin) >> sl) + 1);
            let mut ps: Vec<(i64, i64)> = Vec::new();
            for j in j0..=j1 { for i in i0..=i1 { ps.push(self.parent_of(k, self.canon(k, i), self.canon(k, j))) } }
            ps.sort_unstable();
            ps.dedup();
            ps.par_iter().for_each(|&(pi, pj)| { self.children(k - 1, pi, pj); });
        }
    }

    /// The children of cell (i, j) at level k, planned.
    pub fn children(&self, k: usize, i: i64, j: i64) -> Arc<Vec<((i64, i64), Cell)>> { self.block(k + 1, self.canon(k, i), self.canon(k, j)) }

    fn block(&self, k: usize, pi: i64, pj: i64) -> Arc<Vec<((i64, i64), Cell)>> {
        let key = (k as u8, pi, pj);
        let shard = (mix((k as u64) << 56 ^ (pi as u64).wrapping_mul(0x9e37_79b9) ^ (pj as u64).wrapping_mul(0x85eb_ca6b)) % SHARDS as u64) as usize;
        if let Some(b) = self.blocks[shard].lock().unwrap().get(&key) { return b.clone() }
        let b = Arc::new(self.build_block(k, pi, pj));
        self.blocks[shard].lock().unwrap().entry(key).or_insert(b).clone()
    }

    /// The children (level k) of cell (pi, pj) at level k − 1, planned.
    fn build_block(&self, k: usize, pi: i64, pj: i64) -> Vec<((i64, i64), Cell)> {
        let seed = self.cfg.seed;
        let p = self.cell(k - 1, pi, pj);
        let kids = self.kids_home(k, pi, pj);
        let n = kids.len();
        let mut out = vec![Cell::default(); n];
        if p.sea {
            return kids.into_iter().map(|c| (c, Cell { sea: true, down: NONE, ..Default::default() })).collect();
        }
        assert!(n > 0, "a land cell has children (level {k}, {pi}, {pj})");
        let idx = |c: (i64, i64)| kids.binary_search(&c).ok();
        // Per child and direction: a sibling, or the parent across.
        let mut sibs = vec![[None::<usize>; 8]; n];
        let mut ext = vec![[(0i64, 0i64); 4]; n];
        for (c, &(i, j)) in kids.iter().enumerate() { for d in 0..4 {
            let nb = (self.canon(k, i + DX[d]), self.canon(k, j + DY[d]));
            match idx(nb) { Some(m) => sibs[c][d] = Some(m), None => ext[c][d] = self.parent_of(k, nb.0, nb.1) }
        }}
        // Siblings across a quad's one allowed diagonal too (so no two flows
        // cross), at every level below partitions: rivers can run at 45° and
        // don't staircase along the lattice. Above 102.4 m, only where the two
        // cells' own children touch along an edge, so the next level finds
        // the exit pair between them.
        for (c, &(i, j)) in kids.iter().enumerate() { for d in 4..8 {
            let (qi, qj) = (i.min(i + DX[d]), j.min(j + DY[d]));
            let want = if d < 6 { 0 } else { 1 };
            let salt = if k == 5 { seed } else { seed ^ (k as u64).wrapping_mul(0x9e37_79b9) };
            if quad_diagonal(salt, self.canon(k, qi), self.canon(k, qj)) != want { continue }
            let Some(m) = idx((self.canon(k, i + DX[d]), self.canon(k, j + DY[d]))) else { continue };
            if k < 5 && !self.exit_exists(k + 1, kids[c], kids[m]) { continue }
            sibs[c][d] = Some(m);
        }}
        // Children follow the courses' hillsides (below) from REL_K down.
        let newrel = !OLD_ROUTING && k >= REL_K;
        // The lakes whose bowls may lie here (this cell's and its neighbours',
        // a closed basin's, or an ancestor's): their beds and shores keep the
        // parent's surface, the
        // hillside fading in from its bowl's edge to twice that (lifted
        // hillsides made islands and dents along the shore).
        let lake_of = |c: &Cell, i: i64, j: i64| if c.lake_h > 0 { Some((k - 1, self.canon(k - 1, i), self.canon(k - 1, j), false)) } else if c.closed { Some((0, self.canon(0, i), self.canon(0, j), true)) } else { c.lake.map(|l| (l.k as usize, l.i, l.j, l.terminal)) };
        // Found from the lakes' own levels (partitions' closed basins, 6.55
        // km and 1.64 km lakes): the 3 × 3 cells round this cell's ancestor
        // there, so every block near a lake sees it, however deep, and the
        // fade carries on across cells' edges.
        let _ = &lake_of;
        let mut bowls: Vec<(usize, i64, i64, bool)> = Vec::new();
        if newrel { for lk in [0usize, 2, 3] {
            if lk > k - 1 { continue }
            let (ai, aj) = self.ancestor(k - 1, pi, pj, lk);
            for b in -1..=1i64 { for a in -1..=1i64 {
                let (qi, qj) = (self.canon(lk, ai + a), self.canon(lk, aj + b));
                let q = self.cell(lk, qi, qj);
                if q.sea { continue }
                let l = if lk == 0 { if q.closed { Some((0, qi, qj, true)) } else { None } } else if q.lake_h > 0 { Some((lk, qi, qj, false)) } else { None };
                if let Some(l) = l { if !bowls.contains(&l) { bowls.push(l) } }
            }}
        }}
        let bowls: Vec<(i64, i64, i64, usize, i64, i64, bool)> = bowls.into_iter().map(|(lk, li, lj, term)| {
            let sl = size_log(lk);
            let r = if term { (1i64 << sl) * 12 / 100 } else { (1i64 << sl) * 35 / 100 } * 115 / 100;
            ((li << sl) + (1i64 << sl) / 2, (lj << sl) + (1i64 << sl) / 2, r, lk, li, lj, term)
        }).collect();
        // Only the parents the B-spline reaches from the children (and the
        // points half a child beyond them) are read: the outer ring only
        // where a child lies beyond its parent's square.
        let (lo, hi) = {
            let (sl, ps) = (size_log(k), 1i64 << size_log(k - 1));
            let unwrap = |v: i64, p: i64| match self.cfg.world { Some(nw) => { let per = nw << (2 * k); let d = (v - p * 4).rem_euclid(per); if d > per / 2 { p * 4 + d - per } else { p * 4 + d } } None => v };
            let n_of = |u: i64| (u + ps / 2).div_euclid(ps).clamp(-1, 1);
            let (mut lo, mut hi) = ((1i64, 1i64), (-1i64, -1i64));
            for &(i, j) in &kids {
                let (x, y) = ((unwrap(i, pi) << sl) + (1i64 << sl) / 2 - (pi * ps + ps / 2), (unwrap(j, pj) << sl) + (1i64 << sl) / 2 - (pj * ps + ps / 2));
                for (u, v) in [(x - (1i64 << sl), y), (x + (1i64 << sl), y), (x, y - (1i64 << sl)), (x, y + (1i64 << sl))] {
                    lo = (lo.0.min(n_of(u)), lo.1.min(n_of(v))); hi = (hi.0.max(n_of(u)), hi.1.max(n_of(v)));
                }
            }
            (lo, hi)
        };
        let psurf: [[i64; 5]; 5] = core::array::from_fn(|b| core::array::from_fn(|a| {
            let (da, db) = (a as i64 - 2, b as i64 - 2);
            if da < lo.0 - 1 || da > hi.0 + 1 || db < lo.1 - 1 || db > hi.1 + 1 { return 0 }
            let c = self.cell(k - 1, pi + da, pj + db);
            if c.sea { 0 } else { c.level }
        }));
        // For the children's lift only: a higher lake cell beside this one is
        // a plateau at its level right to its edge (its sill holds the water),
        // so the surface here reaches that level at the edge (the lake's level
        // mirrored), and falls away inside this cell instead of in a step.
        let plift: [[i64; 5]; 5] = core::array::from_fn(|b| core::array::from_fn(|a| {
            let (da, db) = (a as i64 - 2, b as i64 - 2);
            let v = psurf[b][a];
            if OLD_ROUTING || p.sea || (da, db) == (0, 0) || da.abs() > 1 || db.abs() > 1 { return v }
            let c = self.cell(k - 1, pi + da, pj + db);
            if c.sea || c.lake_h == 0 || c.level <= p.level { v } else { 2 * c.level - p.level }
        }));
        // Where a river crosses from parent `up` into `dn` (a child pair, the
        // crossing at (x, y)): the parents' smooth surface there, kept
        // between a quarter of the way down from `up`'s level and `up`'s
        // level, so a block's children don't all sit on its own level (a
        // plateau with a step at its edge). Both blocks work out the same.
        // (Lakes and closed basins keep their level.)
        let cross_level = |up: Cell, dn_level: i64, x: i64, y: i64| -> i64 {
            if OLD_ROUTING || k < REL_K || up.lake_h > 0 || up.lake.is_some() || up.closed || up.on_exit { return up.level }
            let lo = up.level - (up.level - dn_level).max(0) * 3 / 4;
            self.surface_at(k, x, y, &psurf, pi, pj).clamp(lo, up.level)
        };
        let unwrap_k0 = |v: i64, p: i64| match self.cfg.world { Some(nw) => { let per = nw << (2 * k); let d = (v - p * 4).rem_euclid(per); if d > per / 2 { p * 4 + d - per } else { p * 4 + d } } None => v };
        let half0 = (1i64 << size_log(k)) / 2;
        let ctr0 = |c: (i64, i64)| ((unwrap_k0(c.0, pi) << size_log(k)) + half0, (unwrap_k0(c.1, pj) << size_log(k)) + half0);
        let mut sea_parent: HashMap<(i64, i64), bool> = HashMap::new();
        let mut is_sea = |q: (i64, i64)| *sea_parent.entry(q).or_insert_with(|| self.cell(k - 1, q.0, q.1).sea);
        let mut root = vec![false; n];
        let mut down = vec![NONE; n];
        let mut level = vec![0i64; n];
        let pc = ((pi << size_log(k - 1)) + (1i64 << size_log(k - 1)) / 2, (pj << size_log(k - 1)) + (1i64 << size_log(k - 1)) / 2);
        if p.down == NONE {
            // A closed partition, or the bottom of its terminal lake: the child nearest the middle.
            let sl = size_log(k);
            let c = (0..n).min_by_key(|&c| { let (i, j) = kids[c]; let (x, y) = ((i << sl) + (1i64 << sl) / 2 - pc.0, (j << sl) + (1i64 << sl) / 2 - pc.1); (x * x + y * y, c) }).unwrap();
            root[c] = true; level[c] = if p.closed { p.level - TERMINAL_DEPTH } else { p.level };
        } else {
            let d = p.down as usize;
            let t = (self.canon(k - 1, pi + DX[d]), self.canon(k - 1, pj + DY[d]));
            if !is_sea(t) {
                let (c, _, dd) = self.exit_pair(k, (pi, pj), t).expect("a cell touches the neighbour it drains into");
                let c = idx(c).unwrap();
                let tc = self.cell(k - 1, t.0, t.1);
                // Out into a lake's cell (or one inside it): never below the
                // lake's water plus this channel (as for inflows, below).
                let tw = if tc.lake_h > 0 { Some(tc.level + tc.lake_h - carve_mm(tc.acc)) } else if tc.closed { None } else { tc.lake.map(|l| l.water) };
                let tl = match tw { Some(w) => tc.level.max(w + carve_mm(p.acc)), None => tc.level };
                let (cx, cy) = ctr0(kids[c]);
                let lv = cross_level(p, tl, cx + DX[dd as usize] * half0, cy + DY[dd as usize] * half0);
                root[c] = true; out[c].exit_root = true; level[c] = lv; down[c] = dd;
            }
        }
        for c in 0..n { if root[c] { continue } for d in 0..4 {
            if sibs[c][d].is_none() && is_sea(ext[c][d]) { root[c] = true; out[c].sea_root = true; level[c] = SHORE; down[c] = d as u8; break }
        }}
        // The water of the lake this cell is (or lies in), if any.
        let lake_water = if p.lake_h > 0 { Some(p.level + p.lake_h - carve_mm(p.acc)) } else if p.closed { None } else { p.lake.map(|l| l.water) };
        // Inflows: neighbours draining in enter where their exit pair says.
        let mut inflows: Vec<(usize, i64, u64)> = Vec::new();
        let mut inflow_dir: Vec<usize> = Vec::new();
        for d in 0..8usize {
            let q = (self.canon(k - 1, pi + DX[d]), self.canon(k - 1, pj + DY[d]));
            let nc = self.cell(k - 1, q.0, q.1);
            if nc.sea || nc.down == NONE { continue }
            let to = (self.canon(k - 1, q.0 + DX[nc.down as usize]), self.canon(k - 1, q.1 + DY[nc.down as usize]));
            if to != (pi, pj) { continue }
            if let Some((_, e, dd)) = self.exit_pair(k, q, (pi, pj)) { if let Some(ei) = idx(e) {
                let (ex, ey) = ctr0(e);
                // Into a lake's cell (or one inside a lake's cell): never below
                // the lake's water plus the inflow's channel, else the river
                // enters the lake below its surface (a rise at 102.4 m).
                let into = match lake_water { Some(w) => p.level.max(w + carve_mm(nc.acc)), None => p.level };
                let lu = cross_level(nc, into, ex - DX[dd as usize] * half0, ey - DY[dd as usize] * half0);
                inflows.push((ei, lu, nc.acc)); inflow_dir.push(d)
            } }
        }
        // Curved courses (WO16b): each inflow's river runs to the exit along
        // a smooth curve, bowed sideways by a seeded amount, and every step's
        // cost also follows a smooth seeded field at this level's scale. So
        // rivers follow curves and winding low lines, not rows of cells, at
        // every level (the old costs stay behind OLD_ROUTING).
        let sl = size_log(k);
        let half = (1i64 << sl) / 2;
        let unwrap_k = |v: i64, p: i64| match self.cfg.world { Some(nw) => { let per = nw << (2 * k); let d = (v - p * 4).rem_euclid(per); if d > per / 2 { p * 4 + d - per } else { p * 4 + d } } None => v };
        let centre = |c: usize| ((unwrap_k(kids[c].0, pi) << sl) + half, (unwrap_k(kids[c].1, pj) << sl) + half);
        // Each inflow's course through this cell: the parent level's curve, a
        // quadratic B-spline from the midpoint with the inflowing neighbour,
        // round this cell's jittered point, to the midpoint with the cell it
        // drains into. Neighbouring cells share the joining point and its
        // direction, so a river is one smooth curve across cells, and each
        // finer level follows the curve of the level above.
        let chain = |di: i64, dj: i64| self.chain_pt(k - 1, pi + di, pj + dj);
        let mut curves: Vec<[(i64, i64); 9]> = Vec::new();
        if p.down < 8 {
            let d = p.down as usize;
            let (c0, c2) = (chain(0, 0), chain(DX[d], DY[d]));
            let e1 = ((c0.0 + c2.0).div_euclid(2), (c0.1 + c2.1).div_euclid(2));
            for &dq in &inflow_dir {
                let cq = chain(DX[dq], DY[dq]);
                let s0 = ((c0.0 + cq.0).div_euclid(2), (c0.1 + cq.1).div_euclid(2));
                // Through the cell's point at its middle (control 2c − (s + e)/2):
                // a B-spline only goes halfway to it, and the meander with it.
                let ct = (2 * c0.0 - (s0.0 + e1.0).div_euclid(2), 2 * c0.1 - (s0.1 + e1.1).div_euclid(2));
                curves.push(core::array::from_fn(|t| { let t = t as i64; ((((8 - t) * (8 - t) * s0.0 + 2 * t * (8 - t) * ct.0 + t * t * e1.0) as i128).div_euclid(64) as i64, (((8 - t) * (8 - t) * s0.1 + 2 * t * (8 - t) * ct.1 + t * t * e1.1) as i128).div_euclid(64) as i64) }));
            }
        }
        // The parent level's river curves round this cell (5 × 5 parents): for
        // each parent, from the midpoint with each cell draining into it (or
        // its own point, at a head) round its point to the midpoint with the
        // cell it drains into. For the hillsides' rise, below.
        let hill = drop_mm(k, 1u64 << (2 * (5 - k as u32))) * match k { 1 => HILL_PCT_1, 2 => HILL_PCT_2, _ => HILL_PCT } / 100;
        let mut vcurves: Vec<[(i64, i64); 9]> = Vec::new();
        let mut vinfo: Vec<(u64, i64, i64, i64)> = Vec::new();
        if newrel {
            for b in -VC_R..=VC_R { for a in -VC_R..=VC_R {
                let (qi, qj) = (pi + a, pj + b);
                let (ci, cj) = (self.canon(k - 1, qi), self.canon(k - 1, qj));
                // Cached for the canonical cell; moved next to this one.
                let (ox, oy) = ((qi - ci) << size_log(k - 1), (qj - cj) << size_log(k - 1));
                for cv in self.course_curves(k - 1, ci, cj).iter() { vcurves.push(core::array::from_fn(|t| (cv[t].0 + ox, cv[t].1 + oy))) }
                // Each curve's catchment and levels (start, middle, end), in
                // the order `course_curves` gives them: one per inflow, or one.
                let q = self.cell(k - 1, ci, cj);
                if !q.sea && q.down < 8 {
                    let dn = self.cell(k - 1, ci + DX[q.down as usize], cj + DY[q.down as usize]);
                    let z1 = if dn.sea { q.level.min(SHORE) } else { (q.level + dn.level) / 2 };
                    let mut any = false;
                    for d in 0..8usize {
                        let u = self.cell(k - 1, ci + DX[d], cj + DY[d]);
                        if u.sea || u.down as usize != (d ^ 1) { continue }
                        any = true;
                        vinfo.push((q.acc, (u.level + q.level) / 2, q.level, z1));
                    }
                    if !any { vinfo.push((q.acc, q.level, q.level, z1)) }
                }
            }}
        }
        let vbox: Vec<(i64, i64, i64, i64)> = vcurves.iter().map(|cv| cv.iter().fold((i64::MAX, i64::MAX, i64::MIN, i64::MIN), |b, p| (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1)))).collect();
        // The relief the children follow: the parents' smooth surface plus
        // the hillside rise from the parent level's courses (continuous
        // across cells' edges), and the routing below avoids climbing it.
        // Steps from this cell's divides: edges with a land neighbour that no
        // river crosses to or from. Each side rises toward a divide the same
        // way (a ridge both reach), so a block draining away from a lower
        // neighbour doesn't leave a step on the edge.
        let mut edist = vec![i64::MAX; n];
        if newrel && RIDGE_E_PCT > 0 && k >= RIDGE_E_K {
            let mut q = std::collections::VecDeque::new();
            for c in 0..n { for d in 0..4 {
                if sibs[c][d].is_some() { continue }
                let t = ext[c][d];
                let tc = self.cell(k - 1, t.0, t.1);
                if tc.sea { continue }
                let p_to_t = p.down < 8 && (self.canon(k - 1, pi + DX[p.down as usize]), self.canon(k - 1, pj + DY[p.down as usize])) == t;
                let t_to_p = tc.down < 8 && (self.canon(k - 1, t.0 + DX[tc.down as usize]), self.canon(k - 1, t.1 + DY[tc.down as usize])) == (pi, pj);
                if !p_to_t && !t_to_p && edist[c] != 0 { edist[c] = 0; q.push_back(c) }
            }}
            while let Some(c) = q.pop_front() { for d in 0..4 { if let Some(m) = sibs[c][d] { if edist[m] > edist[c] + 1 { edist[m] = edist[c] + 1; q.push_back(m) } } } }
        }
        let gsurf: Vec<i64> = (0..n).map(|c| {
            let lift = self.parent_surface(k, kids[c], &plift, pi, pj);
            if !newrel { return lift }
            let (cx, cy) = centre(c);
            let up = uplift_pct(seed, cx, cy, self.period());
            // Distance to the nearest curve, up to w (beyond, the rise is whole).
            let w = (1i64 << size_log(k - 1)) / 2;
            let mut d2 = (w as i128) * (w as i128);
            for (cv, bb) in vcurves.iter().zip(&vbox) {
                if cx < bb.0 - w || cx > bb.2 + w || cy < bb.1 - w || cy > bb.3 + w { continue }
                for t in 0..8 { d2 = d2.min(seg_dist2(cx, cy, cv[t].0, cv[t].1, cv[t + 1].0, cv[t + 1].1)) }
            }
            let d = isqrt(d2 as u128) as i64;
            let f = d.min(w) * 1024 / w;
            let f = f * f * (3072 - 2 * f) >> 20;
            // Faded out over a lake's bowl and shore.
            let mut f = f;
            for &(lx, ly, r, lk, li, lj, term) in &bowls {
                let per = self.period();
                let wrapd = |d: i64| if per > 0 { let d = d.rem_euclid(per); if d > per / 2 { d - per } else { d } } else { d };
                let (dx, dy) = (wrapd(cx - lx) as i128, wrapd(cy - ly) as i128);
                let dl = isqrt((dx * dx + dy * dy) as u128) as i64;
                // From one cell (of this level) beyond the water's own irregular
                // ring, as the ground draws it (a cell centred just past the ring
                // lifted water out of its whole footprint, clipping the shore
                // straight along cells' edges), over at least FADE_CELLS children: a round bowl wider than
                // the water left a flat dry ring round it, and a fade narrower
                // than two cells a step between them.
                let rs = lake_rad(seed, per, lk, li, lj, term, dx as i64, dy as i64) * 115 / 100 + (1i64 << size_log(k));
                let fw = r.max((1i64 << size_log(k)) * FADE_CELLS);
                let g = (dl - rs).clamp(0, fw) * 1024 / fw.max(1);
                f = f * (g * g * (3072 - 2 * g) >> 20) / 1024;
            }
            // The divide's ridge: whole on the edge's children, half one step in.
            let e = (edist[c].min(RIDGE_E_W) * 1024 / RIDGE_E_W) as i64;
            let ridge = 1024 - (e * e * (3072 - 2 * e) >> 20);
            let ridge = if bowls.is_empty() { ridge } else { ridge * f.min(1024) / 1024 };
            let g = lift + hill * up / 100 * f / 1024 + hill * up / 100 * RIDGE_E_PCT / 100 * ridge / 1024;
            // Valleys of big rivers: near a course draining VALE_ACC or more,
            // the ground the children follow is no higher than the river's
            // level there plus VALE_PPM of the distance (out to VALE_R), so
            // plains and hills dip toward big rivers instead of standing
            // over them in a hard bank.
            if k != VALE_K || vinfo.len() != vcurves.len() { return g }
            let mut g = g;
            for ((cv, bb), &(acc, z0, zm, z1)) in vcurves.iter().zip(&vbox).zip(&vinfo) {
                if acc < VALE_ACC { continue }
                // Within what every block sees (its 3 × 3 parents' courses,
                // children moved up to one cell), so the floor is the same on
                // both sides of a cell's edge.
                let r = VALE_R.min((1i64 << size_log(k - 1)) - 2 * (1i64 << size_log(k)));
                if cx < bb.0 - r || cx > bb.2 + r || cy < bb.1 - r || cy > bb.3 + r { continue }
                for t in 0..8usize {
                    let d2 = seg_dist2(cx, cy, cv[t].0, cv[t].1, cv[t + 1].0, cv[t + 1].1);
                    if d2 >= (r as i128) * (r as i128) { continue }
                    let d = isqrt(d2 as u128) as i64;
                    let tt = 2 * t as i64 + 1; // 1..15 of 16
                    let z = if tt <= 8 { z0 + (zm - z0) * tt / 8 } else { zm + (z1 - zm) * (tt - 8) / 8 };
                    g = g.min(z + d.min(VALE_NEAR) * MM * VALE_NEAR_PPM / 1_000_000 + (d - VALE_NEAR).max(0) * MM * VALE_PPM / 1_000_000);
                }
            }
            g
        }).collect();
        let per = self.period();
        let step_cost = |c: usize, m: usize, d: u8| -> u64 {
            let (a, b) = (kids[c].min(kids[m]), kids[c].max(kids[m]));
            let rnd = hash(seed ^ S_W, k as u64, (a.0 as u64) << 32 ^ a.1 as u64, (b.0 as u64) << 32 ^ b.1 as u64);
            let mult = if d < 4 { 10 } else { 14 };
            if OLD_ROUTING { return (1 + rnd % 6) * mult }
            let (p0, p1) = (centre(c), centre(m));
            let (qx, qy) = ((p0.0 + p1.0) / 2, (p0.1 + p1.1) / 2);
            // Two octaves on lattices offset by half a cell (one lattice's
            // low lines run along its axes; the pair's don't).
            let o = 1i64 << sl;
            let field = (jit_noise_p(seed ^ S_FIELD ^ k as u64, qx, qy, sl + 1, per).0 + jit_noise_p(seed ^ S_FIELD ^ 0x55 ^ k as u64, qx + o, qy + o, sl + 2, per).0) as u64 * 5 / 1023;
            let corridor = curves.iter().map(|cv| {
                (0..8).map(|t| { let (ax, ay) = cv[t]; let (bx, by) = cv[t + 1]; seg_dist(qx, qy, ax, ay, bx, by) }).min().unwrap()
            }).min().map_or(0, |dd| ((dd * 32) >> sl).min(64) as u64);
            let climb = if !newrel { 0 } else { (gsurf[c] - gsurf[m]).max(0) as u64 * CLIMB_SUB / hill.max(1) as u64 };
            (2 + rnd % SUB_RND + field + corridor + climb) * mult
        };
        // A seeded shortest-path tree from the roots over the children.
        let mut cost = vec![u64::MAX; n];
        let mut steps = vec![0i64; n];
        let mut done = vec![false; n];
        for c in 0..n { if root[c] { cost[c] = 0 } }
        loop {
            let mut best: Option<usize> = None;
            for c in 0..n { if !done[c] && cost[c] < u64::MAX && best.map_or(true, |b| cost[c] < cost[b]) { best = Some(c) } }
            let Some(c) = best else { break };
            done[c] = true;
            for d in 0..8u8 {
                let Some(m) = sibs[c][d as usize] else { continue };
                if root[m] || done[m] { continue }
                let w = step_cost(c, m, d);
                // A turn from the step below costs TURN_PCT (0.35): a staircase
                // costs less than a straight run, so courses cut across their
                // parent's bends on the diagonal instead of turning square at
                // them (0.7 left about 23 square corners per 1 000 trunk cells
                // at 1.64 km, 95 % where the coarser path turned; 0.35: 13;
                // 0.3: 9 but the step across cells' edges at 409.6 m reached
                // 1.24 on seed 6), and small streams join at an angle.
                let w = if !OLD_ROUTING && down[c] < 4 && (d ^ 1) < 4 && (d ^ 1) != down[c] { w * TURN_PCT / 100 } else { w };
                if cost[c] + w < cost[m] { cost[m] = cost[c] + w; down[m] = d ^ 1; steps[m] = steps[c] + 1 }
            }
        }
        // Children cut off from every root (a corner the moved lattice pinched):
        // planned as small pits, counted by the tests.
        let mut pit = vec![false; n];
        for c in 0..n { if cost[c] == u64::MAX { pit[c] = true; root[c] = true; level[c] = p.level; down[c] = NONE } }
        let sib_down = |c: usize, down: &Vec<u8>| sibs[c][down[c] as usize].unwrap();
        let rootof = |mut c: usize, down: &Vec<u8>| { while !root[c] { c = sib_down(c, down) } c };
        let own: Vec<u64> = (0..n as u64).map(|c| p.own / n as u64 + u64::from(c < p.own % n as u64)).collect();
        let mut acc = own.clone();
        for &(e, _, a) in &inflows { acc[e] += a }
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&c| (std::cmp::Reverse(steps[c]), c));
        for &c in &order { if !root[c] { let m = sib_down(c, &down); acc[m] += acc[c] } }
        // Caps from inflows: a linear share of each inflow's height above its root.
        // The parent level's node levels around this parent (sea: 0), for the lift.
        // The lake this cell's children lie in, with its water (for the shore).
        let shore = if p.lake_h > 0 { Some((k - 1, pi, pj, false, p.level + p.lake_h - carve_mm(p.acc))) } else if p.closed { Some((0, pi, pj, true, p.level)) } else { p.lake.map(|l| (l.k as usize, l.i, l.j, l.terminal, l.water)) };
        // The lakes (6.55 km and 1.64 km) among the bowls, for their rims:
        // (water, flow, centre, level, i, j).
        let rims: Vec<(i64, u64, i64, i64, usize, i64, i64)> = if k == 5 { bowls.iter().filter(|b| !b.6 && b.3 >= 2).map(|&(lx, ly, _, lk, li, lj, _)| {
            let q = self.cell(lk, li, lj);
            (q.level + q.lake_h - carve_mm(q.acc), q.acc, lx, ly, lk, li, lj)
        }).collect() } else { Vec::new() };
        let mut capmin = vec![i64::MAX; n];
        for &(e, lu, _) in &inflows {
            let r = rootof(e, &down);
            let lr = level[r];
            let m = steps[e];
            let mut c = e;
            loop {
                let cap = lr + (lu - lr).max(0) * steps[c] / (m + 1);
                capmin[c] = capmin[c].min(cap);
                if root[c] { break }
                c = sib_down(c, &down);
            }
        }
        for &c in order.iter().rev() {
            if root[c] { continue }
            let m = sib_down(c, &down);
            let sl = size_log(k);
            let up = uplift_pct(seed, (kids[c].0 << sl) + (1i64 << sl) / 2, (kids[c].1 << sl) + (1i64 << sl) / 2, self.period());
            // Lifted toward the parent level's smooth surface (bilinear over the
            // parents' nodes), so neighbouring basins meet at a divide instead
            // of a cliff; never below the step down, never above the caps.
            let lift = gsurf[c];
            // In a lake's cell, ground outside its water ring stands above the
            // water, so the shore is the ring's irregular outline, not the
            // cell's straight edge (low ground there flooded out to it).
            let lift = match shore { Some((lk, li, lj, term, water)) if newrel => {
                let sl = size_log(lk);
                let (cx, cy) = centre(c);
                let (dx, dy) = (cx - ((li << sl) + (1i64 << sl) / 2), cy - ((lj << sl) + (1i64 << sl) / 2));
                let rr = lake_rad(seed, self.period(), lk, li, lj, term, dx, dy) * 115 / 100 + (1i64 << size_log(k)) / 2;
                if (dx as i128) * (dx as i128) + (dy as i128) * (dy as i128) > (rr as i128) * (rr as i128) { lift.max(water + 1_000) } else { lift }
            } _ => lift };
            // Beside another lake (6.55 km or 1.64 km), out to LIFT_OUT past
            // 1.15 × its ring, ground stands LIFT_MM above its water, falling
            // away at LIFT_PPM past LIFT_FLAT, so no lake stands above lower
            // dry land beside it; never on its outlet (flow ≥ the lake's).
            // Set here, on the level the drainage keeps falling from, so water
            // still runs downhill past the rim.
            let mut lift = lift;
            if k == 5 && newrel && LIFT_MM > 0 {
                let (cx, cy) = centre(c);
                for &(water, lacc, lx, ly, lk, li, lj) in &rims {
                    if acc[c] >= lacc || matches!(shore, Some((sk, si, sj, false, _)) if (sk, si, sj) == (lk, li, lj)) { continue }
                    let per = self.period();
                    let wrapd = |d: i64| if per > 0 { let d = d.rem_euclid(per); if d > per / 2 { d - per } else { d } } else { d };
                    let (dx, dy) = (wrapd(cx - lx), wrapd(cy - ly));
                    let rad = lake_rad(seed, per, lk, li, lj, false, dx, dy) * 115 / 100;
                    let ro = (rad + LIFT_OUT) as i128;
                    let r2 = (dx as i128) * (dx as i128) + (dy as i128) * (dy as i128);
                    if r2 >= ro * ro { continue }
                    let d = isqrt(r2 as u128) as i64 - rad;
                    lift = lift.max(water + carve_mm(acc[c]) + LIFT_MM - (d - LIFT_FLAT).max(0) * MM * LIFT_PPM / 1_000_000);
                }
            }
            level[c] = (level[m] + drop_mm(k, acc[c]) * up / 100 / if newrel { DROP_DIV } else { 1 }).max(lift).min(capmin[c]);
        }
        // Lakes (levels 2–4), never nested, never by the sea or in a closed basin.
        let parent_lake = if p.lake_h > 0 {
            Some(LakeRef { k: (k - 1) as u8, i: pi, j: pj, water: p.level + p.lake_h - carve_mm(p.acc), terminal: false })
        } else if p.closed {
            Some(LakeRef { k: 0, i: pi, j: pj, water: p.level, terminal: true })
        } else { p.lake };
        for c in 0..n {
            let near_lake = !rims.is_empty() && {
                let (cx, cy) = centre(c);
                let per = self.period();
                let wrapd = |d: i64| if per > 0 { let d = d.rem_euclid(per); if d > per / 2 { d - per } else { d } } else { d };
                bowls.iter().any(|&(lx, ly, r, lk, _, _, term)| {
                    if term || lk < 2 { return false }
                    let (dx, dy) = (wrapd(cx - lx) as i128, wrapd(cy - ly) as i128);
                    let ro = (r + 2 * FINE) as i128;
                    dx * dx + dy * dy < ro * ro
                })
            };
            let o = &mut out[c];
            o.near_lake = near_lake;
            o.down = down[c];
            o.level = level[c];
            o.acc = acc[c];
            o.own = own[c];
            o.lake = parent_lake;
            o.pit = pit[c];
            o.on_exit = matches!(parent_lake, Some(l) if !l.terminal) && o.exit_root && (p.lake_h > 0 || p.on_exit);
        }
        if self.cfg.lakes && (2..=4).contains(&k) && parent_lake.is_none() {
            let prob = [0, 0, 6, 6, 0][k]; // per cent: lakes of 1–6 km (6.55 km and 1.64 km cells)
            for c in 0..n {
                if out[c].sea_root || pit[c] { continue }
                if (0..4).any(|d| sibs[c][d].is_none() && is_sea(ext[c][d])) { continue }
                // Weighted toward gentle cells: a low slope makes a lake likelier.
                let pr = if slope_ppm(acc[c]) < 2_000 { prob * 2 } else { prob };
                if hash(seed ^ S_LAKE, k as u64, kids[c].0 as u64, kids[c].1 as u64) % 100 >= pr as u64 { continue }
                let mut min_in = i64::MAX;
                for m in 0..n { if !root[m] && sib_down(m, &down) == c { min_in = min_in.min(level[m]) } }
                for &(e, lu, _) in &inflows { if e == c { min_in = min_in.min(lu) } }
                // The water stands just above the exit; the lake is the bowl below it.
                let hk = [0, 0, 2_000, 1_500, 1_000][k];
                let dmax = carve_mm(acc[c]);
                let h = if min_in == i64::MAX { hk } else { hk.min((min_in - level[c] - 2 * dmax - 2_000) / 2) };
                if h >= 600 { out[c].lake_h = h }
            }
        }
        kids.into_iter().zip(out).collect()
    }

    /// A fine (102.4 m) node as the ground uses it: [`Plan::raw_node`],
    /// smoothed. Each land node outside lakes moves toward the mean of its
    /// 3 × 3 neighbourhood, but by at most half the gap to its downstream
    /// node and half the gap to its lowest upstream node, so along every
    /// planned step the level still never rises (both ends of a step move
    /// at most to its middle). A fixed stencil: window-independent.
    pub fn node(&self, i: i64, j: i64) -> Node {
        let mut nb = [[Node::default(); 3]; 3];
        for b in 0..3 { for a in 0..3 { nb[b][a] = self.raw_node(i + a as i64 - 1, j + b as i64 - 1) } }
        smooth(&nb)
    }

    /// A fine (102.4 m) node: its planned cell, with lake rings raised.
    pub fn raw_node(&self, i: i64, j: i64) -> Node {
        let (i, j) = (self.canon(5, i), self.canon(5, j));
        let c = self.cell(5, i, j);
        if c.sea { return Node { z: -self.sea_depth(i, j), down: NONE, acc: 0, sea: true, lake: None, slope: 0, terminal: false, hw: 0, carve: 0, ring: false } }
        let mut z = c.level;
        let mut ring = false;
        // A node outside every lake's cell but inside a lake's ring, on land
        // at or above its water, joins that lake (LAKE_JOIN): the shore is the
        // ring, not the cell's (warped, straight-edged) outline.
        // (Its 8 neighbours too, unless they are in the lake: a rim at or above
        // the water always stands between the lake and lower land.)
        let lake = c.lake.or_else(|| if LAKE_JOIN && c.near_lake { self.lake_near(i, j).filter(|l| c.level >= l.water && (0..8).all(|d| {
            let m = self.cell(5, i + DX[d], j + DY[d]);
            m.sea || m.level >= l.water || matches!(m.lake, Some(ml) if (ml.k, ml.i, ml.j) == (l.k, l.i, l.j))
        })) } else { None });
        if let Some(l) = lake {
            let member = c.lake.is_some();
            ring = member && (0..4).any(|d| self.ancestor(5, i + DX[d], j + DY[d], l.k as usize) != (l.i, l.j));
            if ring && c.on_exit {
                // The exit node is the lake's sill, at its water exactly.
                z = l.water + carve_mm(c.acc);
            } else if !ring || LAKE_JOIN {
                // The lake's bowl: inside its ring the floor is lowered, at most
                // to `depth` below the water at the middle. Only ever under
                // water, so drainage over the water's surface is unchanged.
                let sl = size_log(l.k as usize);
                let (lx, ly) = ((l.i << sl) + (1i64 << sl) / 2, (l.j << sl) + (1i64 << sl) / 2);
                let per = self.period();
                let wrapd = |d: i64| if per > 0 { let d = d.rem_euclid(per); if d > per / 2 { d - per } else { d } } else { d };
                let (nx, ny) = (i * FINE + FINE / 2, j * FINE + FINE / 2);
                let (dx, dy) = (wrapd(nx - lx), wrapd(ny - ly));
                let r2 = (dx as i128) * (dx as i128) + (dy as i128) * (dy as i128);
                let depth = if l.terminal { 30_000 } else { [0, 0, 20_000, 10_000, 5_000, 0][l.k as usize] };
                let rad = lake_rad(self.cfg.seed, self.period(), l.k as usize, l.i, l.j, l.terminal, dx, dy);
                let rr = (rad as i128) * (rad as i128);
                if r2 < rr {
                    let bowl = l.water - 100 - (depth as i128 * (rr - r2) / rr) as i64;
                    z = z.min(bowl);
                }
            }
        }
        // Under the water but beside lower dry land the rim couldn't raise (a
        // river passing below the lake, a block's exit): dry shore at the
        // water, so the lake never stands above lower land beside it.
        if let Some(l) = lake { if z - carve_mm(c.acc) < l.water && !c.on_exit {
            let same = |m: &Cell| matches!(m.lake, Some(ml) if (ml.k, ml.i, ml.j) == (l.k, l.i, l.j));
            let low = (0..8).any(|d| {
                let (mi, mj) = (i + DX[d], j + DY[d]);
                let m = self.cell(5, mi, mj);
                if m.sea || same(&m) || m.level - carve_mm(m.acc) >= l.water || m.on_exit { return false }
                // An inflow's mouth. (Beside its outlet below the exit, and a
                // bigger river passing, the shore is dry too.)
                !(m.down < 8 && same(&self.cell(5, mi + DX[m.down as usize], mj + DY[m.down as usize])))
            });
            if low { z = l.water + carve_mm(c.acc) }
        }}
        Node { z, down: c.down, acc: c.acc, sea: false, lake, slope: slope_ppm(c.acc), terminal: c.down == NONE, hw: half_width_mm(c.acc) / MM, carve: carve_mm(c.acc), ring }
    }

    /// The planned lake (6.55 km or 1.64 km) whose ring contains fine node
    /// (i, j), if any: the 3 × 3 cells round the node's ancestor at each lake
    /// level. Rings of different lakes never overlap (lakes are at most 0.4 of
    /// a cell across, never in neighbouring cells' rings at the same level,
    /// and never nested).
    pub fn lake_near(&self, i: i64, j: i64) -> Option<LakeRef> {
        let per = self.period();
        let wrapd = |d: i64| if per > 0 { let d = d.rem_euclid(per); if d > per / 2 { d - per } else { d } } else { d };
        let (nx, ny) = (i * FINE + FINE / 2, j * FINE + FINE / 2);
        for lk in [2usize, 3] {
            let (ai, aj) = self.ancestor(5, i, j, lk);
            for b in -1..=1i64 { for a in -1..=1i64 {
                let (qi, qj) = (self.canon(lk, ai + a), self.canon(lk, aj + b));
                let q = self.cell(lk, qi, qj);
                if q.sea || q.lake_h <= 0 { continue }
                let sl = size_log(lk);
                let (dx, dy) = (wrapd(nx - ((qi << sl) + (1i64 << sl) / 2)), wrapd(ny - ((qj << sl) + (1i64 << sl) / 2)));
                let rad = lake_rad(self.cfg.seed, per, lk, qi, qj, false, dx, dy) as i128;
                if (dx as i128) * (dx as i128) + (dy as i128) * (dy as i128) < rad * rad {
                    return Some(LakeRef { k: lk as u8, i: qi, j: qj, water: q.level + q.lake_h - carve_mm(q.acc), terminal: false });
                }
            }}
        }
        None
    }

    /// Depth (mm) of the sea at a fine node: 3 m, plus 0.1 % of the distance
    /// to the nearest land partition, at most 150 m.
    fn sea_depth(&self, i: i64, j: i64) -> i64 {
        let (x, y) = (i * FINE + FINE / 2, j * FINE + FINE / 2);
        let (pi, pj) = (x >> 20, y >> 20);
        let ps = 1i64 << 20;
        let mut best = i64::MAX;
        for b in -2..=2 { for a in -2..=2 {
            let c = self.cell(0, pi + a, pj + b);
            if c.sea { continue }
            let (x0, y0) = ((pi + a) * ps, (pj + b) * ps);
            let dx = (x0 - x).max(0).max(x - (x0 + ps));
            let dy = (y0 - y).max(0).max(y - (y0 + ps));
            best = best.min(isqrt((dx * dx + dy * dy) as u128) as i64);
        }}
        if best == i64::MAX { return 150_000 }
        (3_000 + best / 10).min(150_000)
    }
}


/// The middle node of a 3 × 3 of raw nodes, smoothed (see [`Plan::node`]).
pub fn smooth(nb: &[[Node; 3]; 3]) -> Node {
    let n = nb[1][1];
    // Nor beside a lake: its rim stays above the water.
    if n.sea || n.lake.is_some() || nb.iter().flatten().any(|m| m.lake.is_some()) { return n }
    let mean = nb.iter().flatten().map(|m| m.z).sum::<i64>() / 9;
    let lo = if n.down < 8 { let d = &nb[(1 + DY[n.down as usize]) as usize][(1 + DX[n.down as usize]) as usize]; n.z - (n.z - d.z) / 2 } else { n.z };
    let mut hi = i64::MAX;
    for d in 0..8usize {
        let u = &nb[(1 + DY[d]) as usize][(1 + DX[d]) as usize];
        if !u.sea && u.down < 8 && u.down as usize == (d ^ 1) { hi = hi.min(n.z + (u.z - n.z) / 2) }
    }
    let mut m = n;
    m.z = mean.clamp(lo.max(0).min(n.z), hi.max(n.z));
    m
}

/// A fine node as the ground sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Node {
    /// The channel's level at the node (mm), lake rings raised; sea: −depth.
    pub z: i64,
    pub down: u8,
    pub acc: u64,
    pub sea: bool,
    pub lake: Option<LakeRef>,
    pub slope: i64,
    pub terminal: bool,
    /// Its outflow channel's half width (cells) and depth (mm); 0: no river.
    pub hw: i64,
    pub carve: i64,
    /// On its lake's ring (the barrier that holds the lake).
    pub ring: bool,
}
