//! The ground (decision 19.3, D3 B) and the water at rest it holds, from the
//! plan: integers only.
//!
//! - Every coordinate is first moved by a bounded, smooth domain warp (four
//!   octaves, 26 km down to 1.6 km; each moves at most 1.5 × 2A/λ per cell,
//!   0.497 in all per axis, below 1/2, so the warp never folds): ±1.6 km at
//!   26 km, ±250 m at 6.55 km, ±100 m at 3.3 km, ±60 m at 1.6 km. (Coasts have their own warp: `coast_mm`.)
//! - **Base:** a cubic B-spline over the 4 × 4 nearest 102.4 m nodes' levels
//!   (smooth, C², so no facets). Near the sea the ground is the coast's
//!   ramp ([`coast_mm`], bilinear between nodes) wherever that is lower.
//!   A planned lake is water at its level over its round bowl (the plan
//!   lowers the bowl's nodes; its sill is the exit node, at the water).
//! - **Rivers are curves:** each node's channel is a quadratic B-spline
//!   through jittered node points (up to 26 m off the lattice): from the
//!   midpoint with its largest tributary, round its point, to the midpoint
//!   with its downstream node, so courses bend smoothly and never cusp. A
//!   smaller tributary ends on the main channel's curve where that is at
//!   the downstream node's level. The bed is carved to an absolute level:
//!   the node levels along the curve (so it never rises), a parabola of half
//!   width ∝ A^¼ and depth 0.3 m + width/10, then banks steepening from 8 %.
//! - **Ridges:** 3 % × the distance to the nearest channel curve.
//! - **Noise:** fine noise (25.6 m and 6.4 m features), never negative, zero
//!   on channels, and at most min(0.8 m, the local channel slope × 51.2 m),
//!   so flat ground is smooth ground.
//! - **Water from the plan:** the sea at 0 wherever the ground is below it;
//!   planned lakes at their level inside their cell's ring; rivers 0.7 of
//!   their channel's depth deep. Small hollows are left to the local
//!   Priority-Flood (`fill`).

use crate::plan::*;
use std::cell::RefCell;
use std::sync::Arc;

/// Domain warp octaves: (log2 wavelength in cells, amplitude in cells).
pub const WARP: [(u32, i64); 4] = [(18, 16_000), (16, 2_500), (15, 1_000), (14, 600)];
const S_WX: u64 = 0x7778_0000;
const S_N: u64 = 0x6e6f_6973;
/// Ridges: 3 % of the distance to the nearest channel.
pub const NOISE_MAX_MM: i64 = 800;
/// The noise fades in over this distance from a channel (cells).
const NOISE_FADE: i64 = 200;

pub struct Ground { pub plan: Arc<Plan>, id: u64 }

/// One column: its ground's top surface and the water at rest over it (mm;
/// `i64::MIN` for none), and what kind of water.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column { pub ground: i64, pub water: i64, pub kind: u8 }
pub const DRY: u8 = 0;
pub const SEA: u8 = 1;
pub const LAKE: u8 = 2;
pub const RIVER: u8 = 3;
pub const POOL: u8 = 4; // a small hollow filled by the local Priority-Flood

#[inline]
fn lattice(seed: u64, a: i64, b: i64) -> i64 {
    (fv_core::rng::mix(seed ^ (a as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (b as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)) >> 54) as i64
}

/// Integer value noise, 0..=1023, at feature size 2^l cells.
#[inline]
pub fn vnoise(seed: u64, x: i64, y: i64, l: u32) -> i64 {
    let (gx, gy) = (x >> l, y >> l);
    let (fx, fy) = (((x - (gx << l)) << 10) >> l, ((y - (gy << l)) << 10) >> l);
    let s = |t: i64| t * t * (3072 - 2 * t) >> 20;
    let (sx, sy) = (s(fx), s(fy));
    let top = lattice(seed, gx, gy) * (1024 - sx) + lattice(seed, gx + 1, gy) * sx;
    let bot = lattice(seed, gx, gy + 1) * (1024 - sx) + lattice(seed, gx + 1, gy + 1) * sx;
    (top * (1024 - sy) + bot * sy) >> 20
}

/// Two independent value noises (0..=1023) from the same lattice hashes.
#[inline]
pub fn vnoise2(seed: u64, x: i64, y: i64, l: u32) -> (i64, i64) {
    let (gx, gy) = (x >> l, y >> l);
    let (fx, fy) = (((x - (gx << l)) << 10) >> l, ((y - (gy << l)) << 10) >> l);
    let s = |t: i64| t * t * (3072 - 2 * t) >> 20;
    let (sx, sy) = (s(fx), s(fy));
    let h = |a: i64, b: i64| fv_core::rng::mix(seed ^ (a as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (b as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f));
    let (h00, h10, h01, h11) = (h(gx, gy), h(gx + 1, gy), h(gx, gy + 1), h(gx + 1, gy + 1));
    let blend = |sh: u32| {
        let v = |h: u64| ((h >> sh) & 1023) as i64;
        let top = v(h00) * (1024 - sx) + v(h10) * sx;
        let bot = v(h01) * (1024 - sx) + v(h11) * sx;
        (top * (1024 - sy) + bot * sy) >> 20
    };
    (blend(54), blend(44))
}

/// [`vnoise2`] at full precision, 0..=1023 × 1024, for displacements: at
/// 0..=1023 a step of one would move a warp of amplitude A by A/512 at once.
#[inline]
pub fn vnoise2_hi(seed: u64, x: i64, y: i64, l: u32) -> (i64, i64) { vnoise2_hi_p(seed, x, y, l, 0) }

/// [`vnoise2_hi`], periodic with period `per` cells (0: none).
#[inline]
pub fn vnoise2_hi_p(seed: u64, x: i64, y: i64, l: u32, per: i64) -> (i64, i64) {
    let (x, y) = if per > 0 { (x.rem_euclid(per), y.rem_euclid(per)) } else { (x, y) };
    let (gx, gy) = (x >> l, y >> l);
    let (fx, fy) = ((((x - (gx << l)) as i128) << 20 >> l) as i64, (((y - (gy << l)) as i128) << 20 >> l) as i64);
    // Smoothstep on a 2^20 scale (t² fits, then × (3·2^20 − 2t) ≤ 2^62).
    let s = |t: i64| ((t * t >> 20) * (3 * (1i64 << 20) - 2 * t)) >> 20;
    let (sx, sy) = (s(fx), s(fy));
    let h = |a: i64, b: i64| fv_core::rng::mix(seed ^ (a as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (b as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f));
    let wrap = |g: i64| if per > 0 { g.rem_euclid((per >> l).max(1)) } else { g };
    let (h00, h10, h01, h11) = (h(gx, gy), h(wrap(gx + 1), gy), h(gx, wrap(gy + 1)), h(wrap(gx + 1), wrap(gy + 1)));
    let one = 1i64 << 20;
    let blend = |sh: u32| {
        let v = |h: u64| ((h >> sh) & 1023) as i64;
        // ≤ 1023 × 2^20 < 2^30 each; the second blend ≤ 2^30 × 2^20.
        let top = (v(h00) * (one - sx) + v(h10) * sx) >> 10;
        let bot = (v(h01) * (one - sx) + v(h11) * sx) >> 10;
        (top * (one - sy) + bot * sy) >> 20
    };
    (blend(54), blend(44))
}

/// Nodes in a window (20 × 20 around a 409.6 m tile, which is nodes 8–11),
/// and the pieces of each one's channel curve. Columns use quads 7–11, the
/// base over nodes 6–13 (exact after six passes of 3 × 3 work from the
/// window's edge), and the curves of nodes 5–14; those end on main channels
/// at 4–15, whose own courses need their neighbours' (3–16) upstream links,
/// all inside.
const W: usize = 20;
/// The window's first node, relative to its tile's first node.
const OFF: i64 = 8;
/// Points on a channel curve (6 pieces).
const CP: usize = 7;
const S_JIT2: u64 = 0x6a69_7432;
const S_MEAN: u64 = 0x6d65_616e;
/// Banks rise at 8 % beyond a channel's half width (mm per cell), steepening.
const BANK_MM: i64 = 8;
/// The 6 × 6 nodes around a quad (offsets from its corner node), nearest first.
const NEAR: [(i64, i64); 36] = {
    let mut v = [(0i64, 0i64); 36];
    let mut k = 0;
    let mut r = 0; // squared distance from the quad's middle, × 4
    while r <= 50 {
        let mut db = -2;
        while db <= 3 { let mut da = -2; while da <= 3 { if (2 * da - 1) * (2 * da - 1) + (2 * db - 1) * (2 * db - 1) == r { v[k] = (da, db); k += 1 } da += 1 } db += 1 }
        r += 1;
    }
    v
};
/// How far beyond its half width a channel's banks are looked for (cells).
const BANK_REACH: i64 = 1_000;
/// Each quad's curve lists are kept per SUB × SUB parts of it.
const SUB: usize = 4;
/// Passes moving nodes toward their 3 × 3 mean, then passes lifting headwater
/// nodes above their downstream node (together at most 6: the window's reach).
const HEAD_PASSES: usize = 3;
const DRAIN_PASSES: usize = 3;

#[derive(Clone, Copy, Default)]
struct Seg { pts: [(i64, i64); CP], bb: (i64, i64, i64, i64), z0: i64, zm: i64, z1: i64, zmin: i64, hw: i64, carve: i64 }

/// A window of nodes, kept per thread: node data, the coast's height at
/// each node, and each inner node's channel curve (local cells, origin at
/// node 0's centre).
struct Win { id: u64, ti: i64, tj: i64, n: Box<[[Node; W]; W]>, zb: Box<[[i64; W]; W]>, sl: Box<[[i64; W]; W]>, cz: Box<[[i64; W]; W]>, seg: Box<[[Option<Seg>; W]; W]>, cand: Vec<Vec<(u8, u8)>> }

thread_local! { static WIN: RefCell<Vec<Arc<Win>>> = const { RefCell::new(Vec::new()) }; }
/// Windows built by any thread, shared (each is built once, not once per
/// thread); cleared when it holds 256.
static SHARED: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<(u64, i64, i64), Arc<Win>>>> = std::sync::OnceLock::new();

static IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// A node's jittered point, relative to its lattice centre (cells; ±0.4 of a node).
#[inline]
fn jitter(seed: u64, i: i64, j: i64) -> (i64, i64) {
    let h = fv_core::rng::mix(seed ^ S_JIT2 ^ (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (j as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f));
    let r = FINE * 40 / 100;
    (((h & 0xffff) as i64 * (2 * r + 1) >> 16) - r, (((h >> 16) & 0xffff) as i64 * (2 * r + 1) >> 16) - r)
}

/// Cubic B-spline weights (sum 6 × 1024³) at t in 0..=1024.
#[inline]
fn bspline(t: i64) -> [i64; 4] {
    let (t, u) = (t, 1024 - t);
    [u * u * u, 3 * t * t * t - 6 * t * t * 1024 + 4 * 1024 * 1024 * 1024, -3 * t * t * t + 3 * t * t * 1024 + 3 * t * 1024 * 1024 + 1024 * 1024 * 1024, t * t * t]
}

/// Valley sides rise RIDGE_MM over RIDGE_D cells from the distance to the
/// nearest curve (S-shaped), flat beyond, under half the spacing of streams.
const RIDGE_MM: i64 = 2_100;
const RIDGE_D: i64 = 450;
/// Ridgelines may be rounded over this many cells (a smooth minimum of the
/// two nearest curves' distances). Off: the wider search costs 7 % of lake
/// fill, over 19.5's budget; the S-shaped sides already flatten by RIDGE_D.
const SOFT_K: i64 = 100;
/// Valley shoulders are rounded over this many mm (smooth minimum of banks and hills).
/// The rounded toe where the hills meet the coast's plain (mm).
const COAST_TOE: i64 = 3_000;
const VALLEY_K: i64 = 1_500;
/// The most the ridge and the noise add to the base.
const HILL_ADD: i64 = RIDGE_MM + NOISE_MAX_MM;

/// The lowest a curve's carved ground can be at e cells beyond its half
/// width, given the lowest its level can be here (inside the half width, the
/// bed itself), less the river water's 200 mm allowance: a curve whose
/// banks start above the highest ground can't change the column.
#[inline]
fn bank_low(sg: &Seg, lvl_min: i64, e: i64) -> i64 {
    (if e == 0 { lvl_min - sg.carve } else { lvl_min + e * BANK_MM + e * e / 10 }) - 200
}

/// ⌊√v⌋ exactly, by table when small.
#[inline]
fn isqrt_exact(v: i64) -> i64 { if v <= 1 << 20 { isqrt_small(v as u64) as i64 } else { isqrt64(v as u64) as i64 } }

/// Squared distance from a point to a curve's polyline (as the column does it).
fn seg_d2(sg: &Seg, px: i64, py: i64) -> i64 {
    let mut d2 = i64::MAX;
    for s in 0..CP - 1 {
        let (ax, ay) = sg.pts[s];
        let (vx, vy) = (sg.pts[s + 1].0 - ax, sg.pts[s + 1].1 - ay);
        let len2 = (vx * vx + vy * vy).max(1);
        let (qx2, qy2) = (px - ax, py - ay);
        let dot = qx2 * vx + qy2 * vy;
        let e = if dot <= 0 { qx2 * qx2 + qy2 * qy2 } else if dot >= len2 { let (rx2, ry2) = (px - sg.pts[s + 1].0, py - sg.pts[s + 1].1); rx2 * rx2 + ry2 * ry2 } else { (qx2 * qx2 + qy2 * qy2 - dot * dot / len2).max(0) };
        d2 = d2.min(e);
    }
    d2
}

impl Ground {
    pub fn new(plan: Arc<Plan>) -> Ground { Ground { plan, id: IDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) } }

    /// Where column (x, y) sits in the plan's (warped) space.
    #[inline]
    pub fn warp(&self, x: i64, y: i64) -> (i64, i64) {
        let seed = self.plan.cfg.seed;
        let (mut wx, mut wy) = (0, 0);
        for (o, &(l, a)) in WARP.iter().enumerate() {
            let (nx, ny) = vnoise2_hi_p(seed ^ S_WX ^ o as u64, x, y, l, self.plan.period());
            wx += (nx - (512 << 10)) * a / (512 << 10);
            wy += (ny - (512 << 10)) * a / (512 << 10);
        }
        (x + wx, y + wy)
    }

    fn build_win(&self, ti: i64, tj: i64) -> Win {
        let p = &self.plan;
        let seed = p.cfg.seed;
        let (o0, o1) = (ti * 4 - OFF, tj * 4 - OFF);
        // Raw nodes once (16 × 16), then each of the 14 × 14 smoothed.
        let mut raw = vec![[Node::default(); W + 2]; W + 2];
        for (b, row) in raw.iter_mut().enumerate() { for (a, v) in row.iter_mut().enumerate() { *v = p.raw_node(o0 - 1 + a as i64, o1 - 1 + b as i64) } }
        let mut n = Box::new([[Node::default(); W]; W]);
        for b in 0..W { for a in 0..W {
            let nb: [[Node; 3]; 3] = core::array::from_fn(|y| core::array::from_fn(|x| raw[b + y][a + x]));
            n[b][a] = smooth(&nb);
        }}
        // The surface the base interpolates: node levels, with each headwater
        // node (no carved channel, not sea or lake) raised toward the mean of
        // its 3 × 3, four times. Divides between basins are headwaters, so the
        // low side of a divide ramps up to the high side instead of stepping
        // at the cells' edge; channel beds keep their planned levels. Raising
        // toward the mean removes hollows, never makes one. Six passes need
        // nodes six away: nodes 6–13 (all the base uses) are the same in
        // every window.
        let mut zb = Box::new([[0i64; W]; W]);
        for b in 0..W { for a in 0..W { zb[b][a] = n[b][a].z } }
        for _ in 0..HEAD_PASSES {
            let prev = zb.clone();
            for b in 1..W - 1 { for a in 1..W - 1 {
                let nd = &n[b][a];
                if nd.sea || nd.lake.is_some() { continue }
                let mean = (0..9).map(|t| prev[b + t / 3 - 1][a + t % 3 - 1]).sum::<i64>() / 9;
                // Channel nodes only rise (their beds are carved to plan
                // anyway); headwater nodes move either way.
                if mean > prev[b][a] || nd.hw == 0 { zb[b][a] = mean }
            }}
        }
        // Then each headwater node (nothing carved to drain it) stands above
        // the node it drains into by at least half the planned drop, a hop at
        // a time down its chain, so the base has no pit for water to stand in.
        for _ in 0..DRAIN_PASSES {
            let prev = zb.clone();
            for b in 1..W - 1 { for a in 1..W - 1 {
                let nd = &n[b][a];
                if nd.sea || nd.lake.is_some() || nd.hw > 0 || nd.down >= 8 { continue }
                let (da, db) = ((a as i64 + DX[nd.down as usize]) as usize, (b as i64 + DY[nd.down as usize]) as usize);
                // (At least half the planned drop, so chains keep draining
                // across the spline's corners.)
                let floor = prev[db][da] + ((nd.z - n[db][da].z) / 2).max(10);
                if floor > prev[b][a] { zb[b][a] = floor }
            }}
        }
        // Each node's slope on that surface (ppm, steepest of its 4
        // neighbours), for the fine noise: flattened hills get less noise, so
        // it can't pond in them. (Nodes 7–12 use 6–13: exact in every window.)
        let mut sl = Box::new([[0i64; W]; W]);
        for b in 1..W - 1 { for a in 1..W - 1 {
            let d = [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)].iter().map(|&(dx, dy)| (zb[b][a] - zb[(b as i64 + dy) as usize][(a as i64 + dx) as usize]).abs()).max().unwrap();
            sl[b][a] = d * 1_000_000 / (FINE * MM);
        }}
        // The coast, from the 6.55 km cells around (9 × 9 looked up once).
        let (c0, c1) = (((ti * 4 + 2) * FINE) >> 16, ((tj * 4 + 2) * FINE) >> 16);
        let sea2: Vec<bool> = (0..81).map(|k| p.coast_sea(c0 - 4 + (k % 9) as i64, c1 - 4 + (k / 9) as i64)).collect();
        let sea = |i: i64, j: i64| { let (a, b) = (i - c0 + 4, j - c1 + 4); if (0..9).contains(&a) && (0..9).contains(&b) { sea2[(b * 9 + a) as usize] } else { p.coast_sea(i, j) } };
        let mut cz = Box::new([[0i64; W]; W]);
        // (Only nodes 6–13 are read: the ramp's B-spline over quads 7–11.)
        for b in 6..14 { for a in 6..14 { cz[b][a] = coast_mm(seed, (o0 + a as i64) * FINE + FINE / 2, (o1 + b as i64) * FINE + FINE / 2, p.period(), &sea) } }
        // Jittered points (local cells).
        let pt0 = |a: usize, b: usize| { let (jx, jy) = jitter(seed, p.canon(5, o0 + a as i64), p.canon(5, o1 + b as i64)); (a as i64 * FINE + jx, b as i64 * FINE + jy) };
        let mut seg = Box::new([[None; W]; W]);
        // Each node's largest tributary (its main way in).
        let main_up = |a: usize, b: usize| -> Option<(usize, usize)> {
            let mut up = None;
            let mut up_acc = 0u64;
            for d in 0..8usize {
                let (ua, ub) = (a as i64 + DX[d], b as i64 + DY[d]);
                if ua < 0 || ub < 0 || ua >= W as i64 || ub >= W as i64 { continue }
                let u = n[ub as usize][ua as usize];
                if !u.sea && u.down < 8 && u.down as usize == (d ^ 1) && u.acc > up_acc { up_acc = u.acc; up = Some((ua as usize, ub as usize)) }
            }
            up
        };
        let mid = |p: (i64, i64), q: (i64, i64)| ((p.0 + q.0).div_euclid(2), (p.1 + q.1).div_euclid(2));
        let down_of = |a: usize, b: usize| -> Option<(usize, usize)> { let m = n[b][a]; if m.sea || m.down >= 8 { None } else { Some(((a as i64 + DX[m.down as usize]) as usize, (b as i64 + DY[m.down as usize]) as usize)) } };
        // A node's point on its river: its jittered point averaged along the
        // river's main line, two nodes up and two down (weights 1, 2, 4, 2, 1),
        // so the lattice's right-angle corners become arcs and its staircases
        // straight diagonals; streams don't read as a maze of N–S and E–W runs.
        // (Nodes 3–16 are needed; their chains reach 1–18, inside the window.)
        let pt = |a: usize, b: usize| -> (i64, i64) {
            let (mut x, mut y, mut w) = (0i64, 0i64, 0i64);
            let mut add = |q: (i64, i64), k: i64| { x += q.0 * k; y += q.1 * k; w += k };
            add(pt0(a, b), 4);
            if let Some(u) = main_up(a, b) { add(pt0(u.0, u.1), 2); if let Some(u2) = main_up(u.0, u.1) { add(pt0(u2.0, u2.1), 1) } }
            if let Some(d) = down_of(a, b) { add(pt0(d.0, d.1), 2); if let Some(d2) = down_of(d.0, d.1) { add(pt0(d2.0, d2.1), 1) } }
            (x.div_euclid(w), y.div_euclid(w))
        };
        // A node's curve: from the midpoint with its main tributary, round its
        // point, to the midpoint with its downstream node (a quadratic
        // B-spline: C¹, and it cannot cusp).
        let start_of = |a: usize, b: usize| main_up(a, b).map_or(pt(a, b), |(ua, ub)| mid(pt(ua, ub), pt(a, b)));
        let end_of = |a: usize, b: usize| down_of(a, b).map_or(pt(a, b), |(da, db)| mid(pt(a, b), pt(da, db)));
        let quad = |s0: (i64, i64), c: (i64, i64), e: (i64, i64), k: i64| (((6 - k) * (6 - k) * s0.0 + 2 * k * (6 - k) * c.0 + k * k * e.0).div_euclid(36), ((6 - k) * (6 - k) * s0.1 + 2 * k * (6 - k) * c.1 + k * k * e.1).div_euclid(36));
        // Meanders: every point of a curve moves sideways (perpendicular to
        // the curve) by smooth seeded noise of the place, so straight reaches
        // wind too. Wavelength grows with the channel (about 200 m for
        // streams, 800 m for rivers 28 m wide or more), amplitude 20-45 m. Where two curves
        // meet end to end they share the point, its direction (the line
        // between their node points) and its width, so they stay joined.
        let per = p.period();
        let (gx0, gy0) = (o0 * FINE + FINE / 2, o1 * FINE + FINE / 2);
        let meander = |q: (i64, i64), t: (i64, i64), hwf: (i64, i64)| -> (i64, i64) {
            let (hw, fac) = hwf;
            let len = isqrt64((t.0 * t.0 + t.1 * t.1) as u64) as i64;
            if len == 0 { return q }
            let (x, y) = (gx0 + q.0, gy0 + q.1);
            let v1 = vnoise2_hi_p(seed ^ S_MEAN, x, y, 10, per).0 - (512 << 10);
            let v2 = vnoise2_hi_p(seed ^ S_MEAN ^ 1, x, y, 12, per).0 - (512 << 10);
            let w = ((hw - 20) * 1024 / 120).clamp(0, 1024);
            let nv = (v1 * (1024 - w) + v2 * w) >> 10;
            let amp = (200 + 2 * hw).min(450);
            let off = (nv * amp * 2 >> 19).clamp(-amp, amp) * fac / 1024;
            (q.0 - t.1 * off / len, q.1 + t.0 * off / len)
        };
        // How sharply the river turns at a node, from its node points alone
        // (main tributary in, downstream out): ((1 + cos turn) / 2)², ×1024.
        // 1 on a straight reach, ¼ at a right angle, near 0 doubling back.
        // Meanders scale by it, so they wind straight reaches and never push
        // a sharp bend into a fold; both curves at a shared point use the
        // smaller of their two nodes', so they still meet exactly.
        let turn = |a: usize, b: usize| -> i64 {
            let (Some(u), Some(d)) = (main_up(a, b), down_of(a, b)) else { return 1024 };
            let (pu, pc, pd) = (pt(u.0, u.1), pt(a, b), pt(d.0, d.1));
            let (v1, v2) = ((pc.0 - pu.0, pc.1 - pu.1), (pd.0 - pc.0, pd.1 - pc.1));
            let l = isqrt64(((v1.0 * v1.0 + v1.1 * v1.1) * (v2.0 * v2.0 + v2.1 * v2.1)) as u64) as i64;
            if l == 0 { return 1024 }
            let c = (v1.0 * v2.0 + v1.1 * v2.1) * 1024 / l;
            let h = (1024 + c) / 2;
            h * h / 1024
        };
        // Each node's curve before meanders, and what it needs to move them.
        let mut raw: Vec<Option<([(i64, i64); CP], [(i64, i64); CP], [(i64, i64); CP], bool, (usize, usize))>> = vec![None; W * W];
        // (Main channels of the curves used: nodes 4–15.)
        for b in 4..16 { for a in 4..16 {
            let nd = n[b][a];
            let Some((da, db)) = down_of(a, b) else { continue };
            let dn = n[db][da];
            let up = main_up(a, b);
            let s0 = start_of(a, b);
            let cont = dn.sea || main_up(da, db) == Some((a, b));
            let e = if cont { end_of(a, b) } else { quad(start_of(da, db), pt(da, db), end_of(da, db), 3) };
            let c = pt(a, b);
            let pts: [(i64, i64); CP] = core::array::from_fn(|k| quad(s0, c, e, k as i64));
            let tan: [(i64, i64); CP] = core::array::from_fn(|k| {
                let k = k as i64;
                if k == 0 { if let Some((ua, ub)) = up { let u = pt(ua, ub); return (c.0 - u.0, c.1 - u.1) } }
                if k == 6 && cont { let d = pt(da, db); return (d.0 - c.0, d.1 - c.1) }
                ((6 - k) * (c.0 - s0.0) + k * (e.0 - c.0), (6 - k) * (c.1 - s0.1) + k * (e.1 - c.1))
            });
            let hs = up.map_or(nd.hw, |(ua, ub)| (n[ub][ua].hw + nd.hw) / 2);
            let he = if cont { (nd.hw + dn.hw) / 2 } else { nd.hw };
            let fa = turn(a, b);
            let fs = up.map_or(fa, |(ua, ub)| turn(ua, ub).min(fa));
            let fe = if cont && !dn.sea { turn(da, db).min(fa) } else { fa };
            let hws: [(i64, i64); CP] = core::array::from_fn(|k| { let k = k as i64; if k <= 3 { (hs + (nd.hw - hs) * k / 3, fs + (fa - fs) * k / 3) } else { (nd.hw + (he - nd.hw) * (k - 3) / 3, fa + (fe - fa) * (k - 3) / 3) } });
            raw[b * W + a] = Some((pts, tan, hws, cont, (da, db)));
        }}
        let moved = |a: usize, b: usize| -> Option<[(i64, i64); CP]> {
            let (pts, tan, hws, _, _) = raw[b * W + a]?;
            Some(core::array::from_fn(|k| meander(pts[k], tan[k], hws[k])))
        };
        // (The curves columns use: nodes 5–14.)
        for b in 5..15 { for a in 5..15 {
            let Some((_, _, _, cont, (da, db))) = raw[b * W + a] else { continue };
            let nd = n[b][a];
            let dn = n[db][da];
            let up = main_up(a, b);
            let zs = up.map_or(nd.z, |(ua, ub)| (n[ub][ua].z + nd.z) / 2);
            let ze = if cont { (nd.z + dn.z) / 2 } else { dn.z };
            let mut pts = moved(a, b).unwrap();
            if !cont {
                // A tributary ends on its main channel's moved curve, halfway
                // round it, where that curve is at the downstream node's level:
                // its own meander fades out as it bends onto that point.
                let target = match moved(da, db) { Some(m) => m[3], None => {
                    // (A terminal main node has no curve: its point as a continuation.)
                    let (ms, me) = (start_of(da, db), end_of(da, db));
                    meander(quad(ms, pt(da, db), me, 3), (3 * (me.0 - ms.0), 3 * (me.1 - ms.1)), (dn.hw, turn(da, db)))
                } };
                let (rp, _, _, _, _) = raw[b * W + a].unwrap();
                for k in 0..CP {
                    let f = (k * k) as i64; // (k/6)², ×36
                    let own = (pts[k].0 - rp[k].0, pts[k].1 - rp[k].1);
                    let shift = (target.0 - rp[CP - 1].0, target.1 - rp[CP - 1].1);
                    pts[k] = (rp[k].0 + own.0 * (36 - f) / 36 + shift.0 * f / 36, rp[k].1 + own.1 * (36 - f) / 36 + shift.1 * f / 36);
                }
            }
            let bb = pts.iter().fold((i64::MAX, i64::MAX, i64::MIN, i64::MIN), |m, q| (m.0.min(q.0), m.1.min(q.1), m.2.max(q.0), m.3.max(q.1)));
            seg[b][a] = Some(Seg { pts, bb, z0: zs, zm: nd.z, z1: ze, zmin: zs.min(nd.z).min(ze), hw: nd.hw, carve: nd.carve });
        }}
        // Per quad, the curves that can matter anywhere on it (carved
        // channels only: an uncarved twig left a little valley at every node,
        // corrugating slopes at the lattice's spacing), nearest its
        // middle first: within the nearest one's farthest reach over the quad
        // (its distance at the middle plus the half diagonal), or close
        // enough for their banks.
        let mut cand = vec![Vec::new(); W * W * SUB * SUB];
        // (Columns only use quads 7–11: the tile is nodes 8–11, less half a node.)
        for ob in 7..12 { for oa in 7..12 {
            // The highest the base can be on this quad, the lowest the coast.
            let zmax = (0..16).map(|k| zb[ob + k / 4 - 1][oa + k % 4 - 1]).max().unwrap();
            // (The coast's ramp is a B-spline of the 4 × 4 nodes: within their range.)
            let czmin = (0..16).map(|k| cz[ob + k / 4 - 1][oa + k % 4 - 1]).min().unwrap();
            let czmax = (0..16).map(|k| cz[ob + k / 4 - 1][oa + k % 4 - 1]).max().unwrap();
            for k in 0..SUB * SUB {
                let sz = FINE / SUB as i64;
                let (x0, y0) = (oa as i64 * FINE + (k % SUB) as i64 * sz, ob as i64 * FINE + (k / SUB) as i64 * sz);
                let (cx, cy) = (x0 + sz / 2, y0 + sz / 2);
                let mut near: Vec<(i64, (u8, u8))> = Vec::new();
                for &(da, db) in NEAR.iter() {
                    let (a, b) = ((oa as i64 + da) as usize, (ob as i64 + db) as usize);
                    if let Some(sg) = seg[b][a].as_ref().filter(|sg| sg.hw > 0) { near.push((seg_d2(sg, cx, cy), (a as u8, b as u8))) }
                }
                let Some(m) = near.iter().map(|v| v.0).min() else { continue };
                let ub = isqrt64(m as u64) as i64 + 2 + sz * 7072 / 10_000 + 2 + SOFT_K;
                near.sort_by_key(|v| v.0);
                cand[(ob * W + oa) * SUB * SUB + k] = near.into_iter().filter(|&(_, (a, b))| {
                    let sg = seg[b as usize][a as usize].as_ref().unwrap();
                    let bx = (sg.bb.0 - (x0 + sz)).max(0).max(x0 - sg.bb.2);
                    let by = (sg.bb.1 - (y0 + sz)).max(0).max(y0 - sg.bb.3);
                    let bd = bx * bx + by * by;
                    let reach = if sg.hw > 0 { sg.hw + BANK_REACH } else { 0 };
                    bd <= ub * ub || bd < reach * reach && {
                        let e = (isqrt64(bd as u64) as i64 - sg.hw).max(0);
                        bank_low(sg, sg.zmin.min(czmin), e) <= (zmax + HILL_ADD).min(czmax) + VALLEY_K
                    }
                }).map(|v| v.1).collect();
            }
        }}
        Win { id: self.id, ti, tj, n, zb, sl, cz, seg, cand }
    }

    fn with_win<R>(&self, ti: i64, tj: i64, f: impl FnOnce(&Win) -> R) -> R {
        WIN.with(|w| {
            let mut w = w.borrow_mut();
            match w.iter().position(|b| b.id == self.id && b.ti == ti && b.tj == tj) {
                Some(0) => {}
                Some(k) => { let b = w.remove(k); w.insert(0, b) }
                None => {
                    let shared = SHARED.get_or_init(Default::default);
                    let key = (self.id, ti, tj);
                    let found = shared.lock().unwrap().get(&key).cloned();
                    let b = match found { Some(b) => b, None => {
                        let b = Arc::new(self.build_win(ti, tj));
                        let mut m = shared.lock().unwrap();
                        if m.len() >= 256 { m.clear() }
                        m.entry(key).or_insert(b).clone()
                    } };
                    w.insert(0, b); w.truncate(6)
                }
            }
            f(&w[0])
        })
    }

    /// Ground height at a column: its top cell (cells of 10 cm).
    pub fn height(&self, x: i64, y: i64) -> i64 { self.column(x, y).ground.div_euclid(MM) }

    /// The column's ground and the water the plan puts over it.
    pub fn column(&self, x: i64, y: i64) -> Column {
        let (qx, qy) = self.warp(x, y);
        self.column_q(qx, qy, x, y)
    }

    /// The same at a point already in plan space (`x`, `y` for the noise's place).
    pub fn column_q(&self, qx: i64, qy: i64, x: i64, y: i64) -> Column {
        let (ti, tj) = (qx.div_euclid(4 * FINE), qy.div_euclid(4 * FINE));
        let seed = self.plan.cfg.seed;
        self.with_win(ti, tj, |w| {
            let (o0, o1) = (ti * 4 - OFF, tj * 4 - OFF);
            let (px, py) = (qx - (o0 * FINE + FINE / 2), qy - (o1 * FINE + FINE / 2));
            let (oa, ob) = ((px >> FINE_LOG) as usize, (py >> FINE_LOG) as usize);
            let (fx, fy) = (px - ((oa as i64) << FINE_LOG), py - ((ob as i64) << FINE_LOG));
            let n = &w.n;
            // B-spline base, and the bilinear surface on this quad.
            let (wx, wy) = (bspline(fx), bspline(fy));
            let lake = n[ob][oa].lake;
            // Separable, in 64-bit integers: weights scaled to 2^22 per axis.
            let (wx, wy) = (wx.map(|v| v >> 10), wy.map(|v| v >> 10));
            let (sx, sy) = (wx.iter().sum::<i64>(), wy.iter().sum::<i64>());
            // The base and the coast's ramp in one pass (the same weights).
            let (mut acc, mut accc) = (0i64, 0i64);
            for (j, &wyj) in wy.iter().enumerate() {
                let (nr, cr) = (&w.zb[ob + j - 1], &w.cz[ob + j - 1]);
                let (mut row, mut rowc) = (0i64, 0i64);
                for i in 0..4 { row += wx[i] * nr[oa + i - 1]; rowc += wx[i] * cr[oa + i - 1] }
                acc += wyj * (row / sx);
                accc += wyj * (rowc / sx);
            }
            let base = acc / sy;
            let bw = [(FINE - fx) * (FINE - fy), fx * (FINE - fy), (FINE - fx) * fy, fx * fy];
            // The coast's ramp here: the same cubic B-spline over the 4 × 4
            // nodes as the base, so it has no edges along node rows (bilinear
            // left a lit line wherever the ramp bends); channels follow it to the sea.
            let czp = accc / sy;
            // (A curve within VALLEY_K above the lower of the hills and the coast
            // can still pull the ground down through the smooth minimum.)
            let hill_max = (base + HILL_ADD).min(czp) + VALLEY_K;
            // Channel curves around: the nearest (for the ridges) and the carved beds.
            let mut best = i64::MAX;
            let mut best2 = i64::MAX;
            // Curves farther than the nearest by more than SOFT_K can't change
            // the softened distance.
            let lim = |best: i64| if best == i64::MAX { i64::MAX } else { let r = isqrt_exact(best) + SOFT_K + 1; r * r };
            let mut limv = i64::MAX;
            let mut chan = i64::MAX;
            let mut river = i64::MIN;
            let mut river_bed = i64::MIN;
            // Nearest nodes first, so the pruning below rejects the far ones early.
            for &(a, b) in w.cand[(ob * W + oa) * SUB * SUB + ((fy * SUB as i64) >> FINE_LOG) as usize * SUB + ((fx * SUB as i64) >> FINE_LOG) as usize].iter() {
                let Some(sg) = &w.seg[b as usize][a as usize] else { continue };
                let bx = (sg.bb.0 - px).max(0).max(px - sg.bb.2);
                let by = (sg.bb.1 - py).max(0).max(py - sg.bb.3);
                let bd = bx * bx + by * by;
                let reach = if sg.hw > 0 { sg.hw + BANK_REACH } else { 0 };
                // Its banks can only matter if, even at their lowest here, they'd
                // reach the highest the ground can be here (hills, ridge and
                // noise at their most, or the coast), with the river water's
                // 200 mm allowance.
                let banks = sg.hw > 0 && bd < reach * reach && {
                    let e = (isqrt_exact(bd) - sg.hw).max(0);
                    bank_low(sg, sg.zmin.min(czp), e) <= hill_max
                };
                if bd > limv && !banks { continue }
                // Nearest point of the polyline, and how far along (×1024 per piece).
                let mut d2 = i64::MAX;
                // Distance² per piece with one division (|p − a|² − (p − a)·v² / |v|²
                // between the ends), the position along only for the best piece.
                let mut bs = 0usize;
                for s in 0..CP - 1 {
                    let (ax, ay) = sg.pts[s];
                    let (vx, vy) = (sg.pts[s + 1].0 - ax, sg.pts[s + 1].1 - ay);
                    let len2 = (vx * vx + vy * vy).max(1);
                    let (qx2, qy2) = (px - ax, py - ay);
                    let dot = qx2 * vx + qy2 * vy;
                    let e = if dot <= 0 { qx2 * qx2 + qy2 * qy2 } else if dot >= len2 { let (rx2, ry2) = (px - sg.pts[s + 1].0, py - sg.pts[s + 1].1); rx2 * rx2 + ry2 * ry2 } else { (qx2 * qx2 + qy2 * qy2 - dot * dot / len2).max(0) };
                    if e < d2 { d2 = e; bs = s }
                }
                if bd > limv && d2 > limv && !banks { continue }
                let tt = {
                    let (ax, ay) = sg.pts[bs];
                    let (vx, vy) = (sg.pts[bs + 1].0 - ax, sg.pts[bs + 1].1 - ay);
                    let len2 = (vx * vx + vy * vy).max(1);
                    let tn = ((px - ax) * vx + (py - ay) * vy).clamp(0, len2);
                    bs as i64 * 1024 + tn * 1024 / len2
                };
                if d2 < best { best2 = best; best = d2; limv = lim(best) } else if d2 < best2 { best2 = d2 }
                // The level along the curve: from its start to the node's level halfway, then to its end.
                let half = 1024 * (CP as i64 - 1) / 2;
                let lvl = if tt <= half { sg.z0 + (sg.zm - sg.z0) * tt / half } else { sg.zm + (sg.z1 - sg.zm) * (tt - half) / half }.min(czp);
                if banks && d2 < reach * reach {
                    let bed = lvl - sg.carve;
                    let d = isqrt_exact(d2);
                    // Banks: 8 % at first, steepening (100 m up by the edge of their
                    // 100 m reach), so they always meet the hills before they end.
                    let prof = if d < sg.hw { sg.carve * d * d / (sg.hw * sg.hw) } else { let e = d - sg.hw; sg.carve + e * BANK_MM + e * e / 10 };
                    chan = chan.min(bed + prof);
                    if d < sg.hw && lvl - 3 * sg.carve / 10 > river { river = lvl - 3 * sg.carve / 10; river_bed = bed }
                }
            }
            // Distance to the nearest curve, softened with the second nearest
            // (a smooth minimum over SOFT_K), so ridgelines between valleys are
            // rounded, not creased.
            let d1 = if best == i64::MAX { FINE } else { isqrt_exact(best).min(FINE) };
            let d2s = if best2 == i64::MAX { FINE } else { isqrt_exact(best2).min(FINE) };
            let h = (SOFT_K - (d2s - d1).abs()).max(0);
            let dist = (d1.min(d2s) - if SOFT_K > 0 { h * h / (4 * SOFT_K) } else { 0 }).max(0);
            // Valley sides: an S-shaped rise (concave toe, convex shoulder) of
            // RIDGE_MM over RIDGE_D, flat beyond, so hillsides are curved, not
            // planar facets.
            let u = dist.min(RIDGE_D) * 1024 / RIDGE_D;
            let ridge = RIDGE_MM * (u * u * (3072 - 2 * u) >> 20) / 1024;
            let slope = (w.sl[ob][oa] * bw[0] + w.sl[ob][oa + 1] * bw[1] + w.sl[ob + 1][oa] * bw[2] + w.sl[ob + 1][oa + 1] * bw[3]) / (FINE * FINE);
            let amp = NOISE_MAX_MM.min(slope * 51_200 / 1_000_000);
            // On coordinates turned by the 3-4-5 rotation, so the noise's lattice
            // doesn't line up with anything.
            let (rx, ry) = ((3 * x - 4 * y).div_euclid(5), (4 * x + 3 * y).div_euclid(5));
            let nz = if amp == 0 { 0 } else { (2 * vnoise(seed ^ S_N, rx, ry, 8) + vnoise(seed ^ S_N ^ 1, ry, rx, 6)) / 3 };
            let fade = dist.min(NOISE_FADE);
            let noise = nz * amp / 1023 * fade / NOISE_FADE;
            // The coast's ramp is its own term (bilinear: no hollow of its own),
            // so the plain near the sea gets no ridges or noise to pond in.
            // Banks meet the hills with a rounded shoulder (a smooth minimum
            // over VALLEY_K), then the coast's ramp as a plain minimum.
            let hill = base + ridge + noise;
            let hv = (VALLEY_K - (hill - chan).abs()).max(0);
            let land = hill.min(chan) - hv * hv / (4 * VALLEY_K);
            // The hills (not the channels) meet the coast's plain with a
            // rounded toe, a smooth minimum over COAST_TOE, not a crease
            // along the line they meet.
            let ht = (COAST_TOE - (hill - czp).abs()).max(0);
            let g = land.min(hill.min(czp) - ht * ht / (4 * COAST_TOE));
            // In a lake's round bowl (1.15 × its radius round its cell's middle),
            // and not where the coast's ramp undercuts it.
            let in_lake = lake.is_some_and(|l| {
                let sl = size_log(l.k as usize);
                let (lx, ly) = ((l.i << sl) + (1i64 << sl) / 2, (l.j << sl) + (1i64 << sl) / 2);
                let rad = lake_rad(seed, self.plan.period(), l.k as usize, l.i, l.j, l.terminal, qx - lx, qy - ly) * 115 / 100;
                let (dx, dy) = ((qx - lx) as i128, (qy - ly) as i128);
                dx * dx + dy * dy < (rad as i128) * (rad as i128) && czp > l.water + 1_000
            });
            // Water at rest from the plan.
            let (mut water, mut kind) = (i64::MIN, DRY);
            if g < 0 { water = 0; kind = SEA }
            if in_lake { let l = lake.unwrap(); if g < l.water && l.water > water { water = l.water; kind = LAKE } }
            if river > g && river > water && g >= river_bed - 200 && river > 0 { water = river; kind = RIVER }
            Column { ground: g, water, kind }
        })
    }
}
