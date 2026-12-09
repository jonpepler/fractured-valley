//! The ground (decision 19.3, D3 B) and the water at rest it holds, from the
//! plan: integers only.
//!
//! - Every coordinate is first moved by a bounded, smooth domain warp (five
//!   octaves, 104.9 km down to 409.6 m; each moves at most 1.5 × 2A/λ per
//!   cell, 0.45 in all per axis, below 1/2, so the warp never folds: its
//!   Jacobian's determinant stays above (1 − a)² − a² > 0).
//!   The plan lives in warped space, so cell edges, coasts and channels
//!   aren't straight.
//! - Base: the 102.4 m nodes' levels (channel levels from the plan),
//!   interpolated bilinearly, or over two triangles where a channel runs
//!   along the quad's one allowed diagonal. Every node drains to a lower
//!   neighbour along a quad edge or that diagonal, so the base has no
//!   hollow but sea and terminal lakes.
//! - Plus the ridges between channels: 4 % × the distance to the nearest
//!   channel (every node's outflow edge is a channel).
//! - Minus the river channels (catchment ≥ 0.17 km²): a parabola of half
//!   width ∝ A^¼ (Leopold & Maddock), depth 0.3 m + width/10.
//! - Plus fine noise (25.6 m and 6.4 m features), never negative, zero on
//!   channels, and at most min(0.8 m, the local channel slope × 51.2 m), so
//!   flat ground is smooth ground.
//! - Water from the plan: the sea at 0 wherever the ground is below it;
//!   planned lakes at their level inside their cell's ring; rivers 0.7 of
//!   their channel's depth deep. Small hollows are left to the local
//!   Priority-Flood (`fill`).

use crate::plan::*;
use std::cell::RefCell;
use std::sync::Arc;

/// Domain warp octaves: (log2 wavelength in cells, amplitude in cells).
pub const WARP: [(u32, i64); 5] = [(20, 6_000), (18, 3_000), (16, 1_200), (14, 1_300), (12, 150)];
const S_WX: u64 = 0x7778_0000;
const S_N: u64 = 0x6e6f_6973;
/// Ridges: 4 % of the distance to the nearest channel.
pub const RIDGE_PPM: i64 = 40_000;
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

/// 10 × 10 fine nodes around a 409.6 m tile of quads, kept per thread.
struct Win { id: u64, ti: i64, tj: i64, n: [[Node; 10]; 10] }

thread_local! { static WIN: RefCell<Vec<Box<Win>>> = const { RefCell::new(Vec::new()) }; }

static IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Ground {
    pub fn new(plan: Arc<Plan>) -> Ground { Ground { plan, id: IDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) } }

    /// Where column (x, y) sits in the plan's (warped) space.
    #[inline]
    pub fn warp(&self, x: i64, y: i64) -> (i64, i64) {
        let seed = self.plan.cfg.seed;
        let (mut wx, mut wy) = (0, 0);
        for (o, &(l, a)) in WARP.iter().enumerate() {
            let (nx, ny) = vnoise2(seed ^ S_WX ^ o as u64, x, y, l);
            wx += (nx - 512) * a / 512;
            wy += (ny - 512) * a / 512;
        }
        (x + wx, y + wy)
    }

    fn with_win<R>(&self, ti: i64, tj: i64, f: impl FnOnce(&Win) -> R) -> R {
        WIN.with(|w| {
            let mut w = w.borrow_mut();
            let at = w.iter().position(|b| b.id == self.id && b.ti == ti && b.tj == tj);
            let at = match at {
                Some(0) => 0,
                Some(k) => { let b = w.remove(k); w.insert(0, b); 0 }
                None => {
                    // Raw nodes once (12 × 12), then each of the 10 × 10 smoothed.
                    let mut raw = [[Node::default(); 12]; 12];
                    for (b, row) in raw.iter_mut().enumerate() { for (a, v) in row.iter_mut().enumerate() { *v = self.plan.raw_node(ti * 4 - 3 + a as i64, tj * 4 - 3 + b as i64) } }
                    let mut n = [[Node::default(); 10]; 10];
                    for b in 0..10 { for a in 0..10 {
                        let nb: [[Node; 3]; 3] = core::array::from_fn(|y| core::array::from_fn(|x| raw[b + y][a + x]));
                        n[b][a] = smooth(&nb);
                    }}
                    w.insert(0, Box::new(Win { id: self.id, ti, tj, n }));
                    w.truncate(6);
                    0
                }
            };
            f(&w[at])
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
        let (u, v) = (qx - FINE / 2, qy - FINE / 2);
        let (i0, j0) = (u >> FINE_LOG, v >> FINE_LOG);
        let (fx, fy) = (u - (i0 << FINE_LOG), v - (j0 << FINE_LOG));
        let (ti, tj) = (i0 >> 2, j0 >> 2);
        let (oa, ob) = ((i0 - (ti * 4 - 2)) as usize, (j0 - (tj * 4 - 2)) as usize);
        let seed = self.plan.cfg.seed;
        self.with_win(ti, tj, |w| {
            let n = &w.n;
            let (a, b, c, d) = (&n[ob][oa], &n[ob][oa + 1], &n[ob + 1][oa], &n[ob + 1][oa + 1]);
            // Bilinear over the four nodes (along each edge it runs monotonely
            // between its two nodes, and inside it has no strict minimum: its
            // only critical point is a saddle), except where a channel runs
            // along the quad's diagonal: then linear over the two triangles
            // either side of it (the same along the edges, so the ground is
            // continuous). The slope is always bilinear.
            let (sx, sy) = (fx, fy);
            let wts = [(FINE - sx) * (FINE - sy), sx * (FINE - sy), (FINE - sx) * sy, sx * sy];
            let quad = [a, b, c, d];
            let main = a.down == 4 || d.down == 5;
            let anti = b.down == 7 || c.down == 6;
            let base = if main {
                if fx >= fy { a.z + (b.z - a.z) * fx / FINE + (d.z - b.z) * fy / FINE } else { a.z + (c.z - a.z) * fy / FINE + (d.z - c.z) * fx / FINE }
            } else if anti {
                if fx + fy <= FINE { a.z + (b.z - a.z) * fx / FINE + (c.z - a.z) * fy / FINE } else { d.z + (c.z - d.z) * (FINE - fx) / FINE + (b.z - d.z) * (FINE - fy) / FINE }
            } else {
                (0..4).map(|k| quad[k].z * wts[k]).sum::<i64>() / (FINE * FINE)
            };
            // Channels: every node's outflow edge among the 4 × 4 nodes around.
            let (px, py) = (fx + FINE, fy + FINE);
            let mut best = i64::MAX;
            let mut carve = 0i64;
            let mut river = i64::MIN;
            for bb in 0..4usize { for aa in 0..4usize {
                let nd = &n[ob - 1 + bb][oa - 1 + aa];
                if nd.sea || nd.down == NONE { continue }
                let dd = nd.down as usize;
                let (x0, y0) = (aa as i64 * FINE, bb as i64 * FINE);
                let (x1, y1) = (x0 + DX[dd] * FINE, y0 + DY[dd] * FINE);
                // The nearest point of the segment, and how far along it is (×FINE).
                let (t, d2) = if dd < 4 {
                    // Along an axis: no division.
                    if DX[dd] != 0 {
                        let cx = px.clamp(x0.min(x1), x0.max(x1));
                        ((cx - x0).abs(), (px - cx) * (px - cx) + (py - y0) * (py - y0))
                    } else {
                        let cy = py.clamp(y0.min(y1), y0.max(y1));
                        ((cy - y0).abs(), (py - cy) * (py - cy) + (px - x0) * (px - x0))
                    }
                } else {
                    let (vx, vy) = (x1 - x0, y1 - y0);
                    let len2 = vx * vx + vy * vy;
                    let tn = ((px - x0) * vx + (py - y0) * vy).clamp(0, len2);
                    let (cx, cy) = (x0 + vx * tn / len2, y0 + vy * tn / len2);
                    (tn * FINE / len2, (px - cx) * (px - cx) + (py - cy) * (py - cy))
                };
                best = best.min(d2);
                if nd.hw > 0 {
                    let w = nd.hw;
                    if d2 < w * w {
                        let dz = nd.carve;
                        carve = carve.max(dz * (w * w - d2) / (w * w));
                        // The channel's level at the nearest point, along the edge.
                        let to = &n[((ob - 1 + bb) as i64 + DY[dd]) as usize][((oa - 1 + aa) as i64 + DX[dd]) as usize];
                        let lvl = nd.z + (to.z - nd.z) * t / FINE;
                        river = river.max(lvl - 3 * dz / 10);
                    }
                }
            }}
            let dist = if best == i64::MAX { 0 } else { isqrt_small(best.min(FINE * FINE) as u64) as i64 }; // cells, at most 102.4 m
            let ridge = dist * MM * RIDGE_PPM / 1_000_000;
            // Noise: never negative, zero on channels, bounded by slope × margin.
            let slope = (0..4).map(|k| quad[k].slope * wts[k]).sum::<i64>() / (FINE * FINE);
            let amp = NOISE_MAX_MM.min(slope * 51_200 / 1_000_000);
            let nz = if amp == 0 { 0 } else { (2 * vnoise(seed ^ S_N, x, y, 8) + vnoise(seed ^ S_N ^ 1, x, y, 6)) / 3 };
            let fade = dist.min(NOISE_FADE);
            let noise = nz * amp / 1023 * fade / NOISE_FADE;
            let g = base + ridge - carve + noise;
            // Water at rest from the plan.
            let (mut water, mut kind) = (i64::MIN, DRY);
            if g < 0 { water = 0; kind = SEA }
            if let Some(l) = a.lake {
                if b.lake == Some(l) && c.lake == Some(l) && d.lake == Some(l) && g < l.water && l.water > water { water = l.water; kind = LAKE }
            }
            if river > g && river > water { water = river; kind = RIVER }
            Column { ground: g, water, kind }
        })
    }
}
