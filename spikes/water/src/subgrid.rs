//! Sub-grid transit: each coarse column's conveyance, derived once from the
//! fine ground inside it (work order 8).
//!
//! A coarse column holds all its water at one level, which reaches its lowest
//! face at once, so it passes rain on with far less water in transit than the
//! fine cells inside it hold at the same flow. The rule here makes a coarse
//! column hold, at each throughflow, what its fine cells hold at that
//! throughflow under the same law:
//!
//! 1. **Fine routing.** On the fine cells (the 1.6 m block means of the
//!    ground), a priority-flood from the map's edges gives each cell its
//!    filled height and a parent on its spill path. Each cell sends its flow to
//!    its lower neighbours in proportion to √(drop) (multiple flow directions,
//!    Quinn et al. 1991; the √ as in Manning's law), or along its spill path on
//!    a flat. Accumulated in reverse flood order, that is each cell's
//!    contributing area under uniform rain (as in TOPMODEL's a/tanβ,
//!    Beven & Kirkby 1979).
//! 2. **Fine storage at steady flow.** For each of a ladder of rain rates, each
//!    fine cell's level is the one at which the engine's own face law (Manning
//!    at the ground's slope over its downhill faces, critical depth at an open
//!    edge) passes its throughflow. Its live storage is the water above the
//!    level where it first passes anything. Summed over the coarse block: the
//!    block's storage–discharge curve V(Q).
//! 3. **Coarse conveyance.** The coarse column's level that holds V(Q) live,
//!    and the flow its own faces pass at that level with the base n. Manning's
//!    flow is ∝ 1/n, so the n that passes exactly Q there is
//!    n_eff = n₀·Q_coarse/Q. One (level, n) pair per rain rate: a table of n
//!    against level, the depth-dependent conveyance.
//! 4. **Two bounds.** The n is never below n₀: the derivation measures the
//!    detention that sub-grid relief adds, and where it says "smoother" it is
//!    the routing's flow lines, which can't spread a deep channel's flow
//!    across its width (a 12 m river in one 1.6 m flow line made the coarse
//!    river hold a third less than the reference; `bin/river`). Above the table's last level, the relief
//!    drowns and n relaxes to n₀ inversely with depth over the column floor.
//!
//! The coarse grid this applies to also needs `Grid::with_floor_sills`
//! (a face is never wet below the column's lowest strip) and, with pools,
//! `Tree::filled_small` with `Grid::lift_small` (small hollows' water sits
//! in them, not at the outlet). Those two are the sub-grid storage; this is
//! the sub-grid conveyance.
//!
//! All once per column, in integers (i128), with the order fixed by the flood,
//! so it is the same on every machine. Per step the engine only looks up its
//! column's n at its level, by integer linear interpolation.
//!
//! Sub-grid friction schemes this follows: Defina (2000), effective depth and
//! wet fraction for partially wet cells; Volp, van Prooijen & Stelling (2013),
//! friction from sub-grid depths; Jan, Coon, Graham & Painter (2018),
//! microtopography as excluded storage and a reduced conveyance in a coarse
//! overland-flow model.

use crate::{icbrt, isqrt, stage_of, Curve, Grid, G_MM, H_MIN};
use rayon::prelude::*;

/// Floor on a routing slope (µm drop per mm of run: 1 = 0.1 %), so flats pass water.
pub const DROP_MIN_PER_MM: i64 = 1;

/// The ladder of throughflows, as rain rates on each cell's contributing
/// area, µm/h: 0.05 mm/h to 419 m/h, doubling. The top is far beyond rain:
/// it is the uniform-rain flow pattern scaled up until a column carries what
/// a river fed from far upstream does (a 25.6 m column on a valley floor
/// draining 0.1 km² then carries about 10 m³/s), so a river's levels are in
/// the table rather than extrapolated.
pub fn rates() -> Vec<i64> { (0..24).map(|k| 50i64 << k).collect() }

/// Integer square root of a u128 (floor).
pub fn isqrt128(v: u128) -> u128 {
    if v < 2 { return v }
    let mut x = 1u128 << ((128 - v.leading_zeros()).div_ceil(2));
    loop { let y = (x + v / x) / 2; if y >= x { break } x = y }
    while x * x > v { x -= 1 }
    while (x + 1) * (x + 1) <= v { x += 1 }
    x
}

/// Where a cell's water leaves it: a face to a neighbour (or off the map),
/// with the ground's drop to it (µm) for the slope.
#[derive(Clone, Copy, Debug)]
pub struct Out {
    /// 0: −x, 1: +x, 2: −y, 3: +y.
    pub side: u8,
    /// Neighbour cell, or None off the map.
    pub to: Option<u32>,
    pub drop: i64,
    /// Share of the cell's flow sent this way (routing weight).
    pub w: i64,
}

/// Routing on an n×n grid of cells with representative heights `z` (µm), `dx` mm apart.
pub struct Routing {
    pub n: usize,
    pub fill: Vec<i64>,
    /// Flood order (ascending filled height; ties in the order reached).
    pub order: Vec<u32>,
    pub outs: Vec<Vec<Out>>,
}

impl Routing {
    pub fn new(z: &[i64], n: usize, dx: i64) -> Routing {
        use std::cmp::Reverse;
        use std::collections::BinaryHeap;
        let mut fill = vec![i64::MAX; n * n];
        let mut parent = vec![u32::MAX; n * n];
        let mut order = Vec::with_capacity(n * n);
        let mut done = vec![false; n * n];
        let mut heap = BinaryHeap::new();
        let mut seq = 0u64;
        for k in 0..n * n {
            let (x, y) = (k % n, k / n);
            if x == 0 || y == 0 || x == n - 1 || y == n - 1 { fill[k] = z[k]; heap.push(Reverse((z[k], seq, k as u32))); seq += 1 }
        }
        let nb = |k: usize| -> [(u8, Option<usize>); 4] {
            let (x, y) = (k % n, k / n);
            [(0, (x > 0).then(|| k - 1)), (1, (x + 1 < n).then(|| k + 1)), (2, (y > 0).then(|| k - n)), (3, (y + 1 < n).then(|| k + n))]
        };
        while let Some(Reverse((h, _, k))) = heap.pop() {
            let k = k as usize;
            if done[k] { continue }
            done[k] = true;
            order.push(k as u32);
            for (_, q) in nb(k) { if let Some(q) = q { if !done[q] {
                let f = z[q].max(h);
                if f < fill[q] { fill[q] = f; parent[q] = k as u32; heap.push(Reverse((f, seq, q as u32))); seq += 1 }
            }}}
        }
        let min_drop = DROP_MIN_PER_MM * dx;
        let outs = (0..n * n).map(|k| {
            let mut v: Vec<Out> = nb(k).iter().filter_map(|&(side, q)| q.and_then(|q| {
                let d = fill[k] - fill[q];
                (d > 0).then(|| Out { side, to: Some(q as u32), drop: d.max(min_drop), w: isqrt(d.max(min_drop) * 1_000) })
            })).collect();
            if v.is_empty() {
                if parent[k] != u32::MAX {
                    let p = parent[k] as usize;
                    let side = nb(k).iter().find(|e| e.1 == Some(p)).unwrap().0;
                    v.push(Out { side, to: Some(p as u32), drop: min_drop, w: 1 });
                } else {
                    // An edge cell with nothing lower inside: off the map, through its first open side.
                    let side = nb(k).iter().find(|e| e.1.is_none()).unwrap().0;
                    v.push(Out { side, to: None, drop: min_drop, w: 1 });
                }
            }
            v
        }).collect();
        Routing { n, fill, order, outs }
    }

    /// Contributing area of each cell under uniform rain (cells × 2²⁰), and
    /// what each cell sends each way.
    pub fn accumulate(&self) -> (Vec<i64>, Vec<Vec<i64>>) {
        const ONE: i64 = 1 << 20;
        let mut acc = vec![ONE; self.n * self.n];
        let mut sent = vec![vec![]; self.n * self.n];
        for &k in self.order.iter().rev() {
            let k = k as usize;
            let o = &self.outs[k];
            let wsum: i64 = o.iter().map(|e| e.w).sum();
            let mut left = acc[k];
            let mut s = Vec::with_capacity(o.len());
            for (i, e) in o.iter().enumerate() {
                let a = if i + 1 == o.len() { left } else { (acc[k] as i128 * e.w as i128 / wsum as i128) as i64 };
                left -= a;
                s.push(a);
                if let Some(t) = e.to { acc[t as usize] += a }
            }
            sent[k] = s;
        }
        (acc, sent)
    }
}

/// A face's curve on a grid, by cell and side, as seen from that cell
/// (its upwind profile when the grid has two).
fn face_of<'a>(g: &'a Grid, c: usize, side: u8) -> &'a Curve {
    let (i, j, nx) = (c % g.nx, c / g.nx, g.nx);
    match side {
        0 => g.fxb.as_ref().map_or(&g.fx[j * (nx + 1) + i], |b| &b[j * (nx + 1) + i]),
        1 => &g.fx[j * (nx + 1) + i + 1],
        2 => g.fyb.as_ref().map_or(&g.fy[j * nx + i], |b| &b[j * nx + i]),
        _ => &g.fy[(j + 1) * nx + i],
    }
}

/// What a column's faces pass at level `eta` (µg/s), with Manning's n `n_milli`
/// at each face's ground slope (or critical depth off the map): the engine's
/// face law at steady flow, u² = 10⁵·h·∛(10⁶h)·drop/(dx·n²).
pub fn q_at(g: &Grid, c: usize, outs: &[Out], eta: i64, n_milli: i64) -> i128 { let (a, b) = q_parts(g, c, outs, eta, n_milli); a + b }

/// `q_at` in two parts: through faces to neighbours (Manning, ∝ 1/n), and
/// off the map at critical depth (no n).
pub fn q_parts(g: &Grid, c: usize, outs: &[Out], eta: i64, n_milli: i64) -> (i128, i128) {
    let wstrip = g.dx / g.kf as i64;
    let n2 = (n_milli * n_milli) as u128;
    let (mut q, mut qc): (i128, i128) = (0, 0);
    for o in outs {
        let f = face_of(g, c, o.side);
        let (nw, sum) = f.wet(eta);
        if nw == 0 || sum < H_MIN * nw { continue }
        let h = sum / nw;
        match o.to {
            Some(_) => {
                let hh = h as u128 * icbrt(h * 1_000_000) as u128;
                let u = isqrt128(100_000 * hh * o.drop as u128 / (g.dx as u128 * n2)) as i128;
                q += u * sum as i128 * wstrip as i128 / 1_000;
            }
            None => qc += 1_000 * isqrt(G_MM * h / 1_000) as i128 * sum as i128 * wstrip as i128 / 1_000,
        }
    }
    (q, qc)
}

/// The level at which a column first passes water, and the lowest level
/// that passes at least `q` (µg/s), by bisection (q_at rises with level).
pub fn steady_level(g: &Grid, c: usize, outs: &[Out], q: i128, n_milli: i64) -> (i64, i64) {
    let lo0 = outs.iter().map(|o| face_of(g, c, o.side).z[0]).min().unwrap() + H_MIN;
    let (mut lo, mut hi) = (lo0, lo0 + 1_000);
    while q_at(g, c, outs, hi, n_milli) < q { hi = lo0 + 2 * (hi - lo0); if hi - lo0 > 200_000_000 { return (lo0, hi) } }
    while lo < hi { let mid = lo + (hi - lo) / 2; if q_at(g, c, outs, mid, n_milli) >= q { hi = mid } else { lo = mid + 1 } }
    (lo0, lo)
}

/// The fine cells' steady storage: for each fine cell, the live water it
/// holds at each rate of the ladder (µg), and its routing.
pub struct Fine {
    pub g: Grid,
    pub r: Routing,
    pub sent: Vec<Vec<i64>>,
    /// [cell][rate] live storage, µg.
    pub v: Vec<Vec<i64>>,
    pub rates: Vec<i64>,
    pub n_milli: i64,
    /// Give map-edge columns tables too (work order 12; on by default).
    pub edges: bool,
    /// With engine routing (`new_engine_routed`): for each block side b (fine
    /// cells), per block, per rate, the flow leaving the block, µg/s.
    pub exits: Vec<(usize, Vec<Vec<i128>>)>,
    /// End each table at the highest rain rate (`RAIN_TOP`; work order 15, on
    /// by default). Above it the relief drowns with depth (`n_at`'s
    /// relaxation) instead of following the ladder's river-scale rungs. Those
    /// rungs carry the column's own ground's flow pattern far past any rain:
    /// on a river bank at 6.4 m they gave n up to 6.9 at the river's level,
    /// though the river comes from elsewhere and fills the column across.
    /// A channel column whose own ground gathers a river keeps its table to
    /// river flows at rain rates anyway.
    pub rain_top: bool,
}

/// Block means of `f×f` samples (µm), the fine cells' representative heights.
pub fn block_means(ground: &[i64], n: usize, f: usize) -> Vec<i64> {
    let m = n / f;
    (0..m * m).map(|c| {
        let (i, j) = (c % m, c / m);
        let mut s = 0; for yy in 0..f { for xx in 0..f { s += ground[(j * f + yy) * n + i * f + xx] } }
        s / (f * f) as i64
    }).collect()
}

impl Fine {
    /// `ground`: the n×n lattice (µm, `sample_mm` apart); fine cells of `sf×sf`
    /// samples, with the reference's curves (16 strips, `kf` face strips).
    pub fn new(ground: &[i64], n: usize, sample_mm: i64, sf: usize, kf: usize, n_milli: i64) -> Fine {
        let m = n / sf;
        let g = Grid::from_samples(m, m, sf, ground, sample_mm * sf as i64, 16, kf);
        let r = Routing::new(&block_means(ground, n, sf), m, g.dx);
        let (acc, sent) = r.accumulate();
        let rates = rates();
        let area = (g.dx * g.dx) as i128;
        let v = (0..m * m).into_par_iter().map(|c| {
            let area_s = g.strip_area();
            rates.iter().map(|&rt| {
                // Throughflow, µg/s: contributing cells × cell area × rain.
                let q = acc[c] as i128 * area * rt as i128 / (3_600 << 20);
                let (l0, l) = steady_level(&g, c, &r.outs[c], q.max(1), n_milli);
                let (_, s) = g.cells[c].wet(l);
                let (_, s0) = g.cells[c].wet(l0);
                (s - s0) * area_s
            }).collect()
        }).collect();
        Fine { g, r, sent, v, rates, n_milli, edges: true, exits: vec![], rain_top: true }
    }

    /// The same, with the flow routed by the engine's own face law (work
    /// order 12). `new` splits each cell's flow among its lower neighbours by
    /// √drop at every rate (multiple flow directions); the engine's faces
    /// pass ∝ h^(5/3)·√drop, and a deeper face takes more, so its flow
    /// gathers where √drop alone would spread it, and spreading a flow over
    /// more cells raises what they hold (Σ q^0.6). Here, for each rate, cells
    /// are taken upstream first (reverse flood order): a cell's level is the
    /// one that passes its inflow plus its own rain (`steady_level`), and each
    /// face sends what it passes at that level (`q_parts`, its share of the
    /// total, integer, the last taking the remainder). The same bisections as
    /// `new`, in a fixed order, so it is the same on every machine.
    /// `blocks`: the coarse block sides (in fine cells) whose exits to keep.
    pub fn new_engine_routed(ground: &[i64], n: usize, sample_mm: i64, sf: usize, kf: usize, n_milli: i64, blocks: &[usize]) -> Fine {
        let m = n / sf;
        let g = Grid::from_samples(m, m, sf, ground, sample_mm * sf as i64, 16, kf);
        let r = Routing::new(&block_means(ground, n, sf), m, g.dx);
        let (_, sent) = r.accumulate();
        let rates = rates();
        let area = (g.dx * g.dx) as i128;
        let area_s = g.strip_area();
        // Per rate: each cell's live storage, and each block's exit for each side b.
        let per: Vec<(Vec<i64>, Vec<Vec<i128>>)> = rates.par_iter().map(|&rt| {
            let own = area * rt as i128 / 3_600; // µg/s of rain on one cell
            let mut q = vec![own; m * m];
            let mut v = vec![0i64; m * m];
            let mut ex: Vec<Vec<i128>> = blocks.iter().map(|&b| vec![0i128; (m / b) * (m / b)]).collect();
            for &k in r.order.iter().rev() {
                let c = k as usize;
                let qc = q[c].max(1);
                let outs = &r.outs[c];
                let (l0, l) = steady_level(&g, c, outs, qc, n_milli);
                v[c] = (g.cells[c].wet(l).1 - g.cells[c].wet(l0).1) * area_s;
                // Each face's share at that level.
                let parts: Vec<i128> = outs.iter().map(|o| { let (a, b) = q_parts(&g, c, std::slice::from_ref(o), l, n_milli); a + b }).collect();
                let tot: i128 = parts.iter().sum();
                let mut left = q[c];
                for (i, o) in outs.iter().enumerate() {
                    let a = if i + 1 == outs.len() { left } else if tot > 0 { q[c] * parts[i] / tot } else { q[c] * o.w as i128 / outs.iter().map(|e| e.w as i128).sum::<i128>() };
                    left -= a;
                    if let Some(t) = o.to { q[t as usize] += a }
                    for (bi, &b) in blocks.iter().enumerate() {
                        let (cx, cy) = (c % m / b, c / m / b);
                        let out = o.to.map_or(true, |t| { let t = t as usize; t % m / b != cx || t / m / b != cy });
                        if out { ex[bi][cy * (m / b) + cx] += a }
                    }
                }
            }
            (v, ex)
        }).collect();
        let v: Vec<Vec<i64>> = (0..m * m).map(|c| per.iter().map(|p| p.0[c]).collect()).collect();
        let exits = blocks.iter().enumerate().map(|(bi, &b)| {
            let nb = (m / b) * (m / b);
            (b, (0..nb).map(|blk| per.iter().map(|p| p.1[bi][blk]).collect()).collect())
        }).collect();
        Fine { g, r, sent, v, rates, n_milli, edges: true, exits, rain_top: true }
    }

    /// Each coarse column's table of (level µm, n in thousandths), for a
    /// coarse grid of `s×s` samples per column (`s` a multiple of the fine
    /// cells' `sf`). A map-edge column's open faces pass water at critical
    /// depth, with no n; its n is the one that makes the rest pass what's
    /// left: n = n₀·Q_faces/(Q − Q_edge) (work order 12; work order 8 gave
    /// map-edge columns no table). Where the open edge alone passes the
    /// whole flow at the level that holds V(Q), no n can match and the rate
    /// is left out of the table.
    pub fn tables(&self, coarse: &Grid, ground: &[i64], n: usize, s: usize, sf: usize) -> Vec<Vec<(i64, i64)>> {
        let b = s / sf; // fine cells per coarse side
        let m = self.r.n;
        let cn = coarse.nx;
        let cr = Routing::new(&block_means(ground, n, s), cn, coarse.dx);
        let farea = (self.g.dx * self.g.dx) as i128;
        let area_s = coarse.strip_area();
        (0..cn * cn).into_par_iter().map(|c| {
            let (ci, cj) = (c % cn, c / cn);
            if (ci == 0 || cj == 0 || ci + 1 == cn || cj + 1 == cn) && !self.edges { return vec![] }
            // Fine cells in the block; what leaves the block (contributing cells × 2²⁰).
            let cells: Vec<usize> = (0..b * b).map(|k| (cj * b + k / b) * m + ci * b + k % b).collect();
            let inside = |q: u32| { let (x, y) = (q as usize % m, q as usize / m); x / b == ci && y / b == cj };
            let exit: i64 = cells.iter().map(|&f| self.r.outs[f].iter().zip(&self.sent[f]).filter(|(o, _)| o.to.map_or(true, |t| !inside(t))).map(|(_, a)| *a).sum::<i64>()).sum();
            let outs = &cr.outs[c];
            let (l0, _) = steady_level(coarse, c, outs, 1, self.n_milli);
            let v0 = coarse.cells[c].wet(l0).1 * area_s;
            let mut t = Vec::with_capacity(self.rates.len());
            let routed = self.exits.iter().find(|e| e.0 == b).map(|e| &e.1[c]);
            for (k, &rt) in self.rates.iter().enumerate() {
                let q = routed.map_or(exit as i128 * farea * rt as i128 / (3_600 << 20), |e| e[k]);
                // The fine storage is in µg (the fine grid's unit); the coarse column's may be coarser.
                let vf: i64 = cells.iter().map(|&f| self.v[f][k]).sum::<i64>() >> coarse.mass_shift;
                if q <= 0 || (self.rain_top && rt > RAIN_TOP) { continue }
                let eta = stage_of(&coarse.cells[c], area_s, v0 + vf);
                let (qm, qe) = q_parts(coarse, c, outs, eta, self.n_milli);
                if qm <= 0 || qe >= q { continue }
                let ne = (self.n_milli as i128 * qm / (q - qe)).clamp(self.n_milli as i128, 1_000_000) as i64;
                if t.last().map_or(true, |&(e, _)| eta > e) { t.push((eta, ne)) }
            }
            t
        }).collect()
    }
}

impl Fine {
    /// For one rung `k` of the ladder, each coarse column's target: the live
    /// storage its fine cells hold at steady flow (mass units of `coarse`),
    /// and the throughflow (µg/s). A diagnostic (work order 15): a steady
    /// run of the coarse grid at that rung's rain should hold this.
    pub fn targets(&self, coarse: &Grid, s: usize, sf: usize, k: usize) -> Vec<(i64, i128)> {
        let b = s / sf;
        let m = self.r.n;
        let cn = coarse.nx;
        let farea = (self.g.dx * self.g.dx) as i128;
        let routed = self.exits.iter().find(|e| e.0 == b);
        (0..cn * cn).map(|c| {
            let (ci, cj) = (c % cn, c / cn);
            let cells: Vec<usize> = (0..b * b).map(|q| (cj * b + q / b) * m + ci * b + q % b).collect();
            let inside = |q: u32| { let (x, y) = (q as usize % m, q as usize / m); x / b == ci && y / b == cj };
            let exit: i64 = cells.iter().map(|&f| self.r.outs[f].iter().zip(&self.sent[f]).filter(|(o, _)| o.to.map_or(true, |t| !inside(t))).map(|(_, a)| *a).sum::<i64>()).sum();
            let q = routed.map_or(exit as i128 * farea * self.rates[k] as i128 / (3_600 << 20), |e| e.1[c][k]);
            let vf: i64 = cells.iter().map(|&f| self.v[f][k]).sum::<i64>() >> coarse.mass_shift;
            (vf, q)
        }).collect()
    }
}

/// The highest rain rate (µm/h) a column's table is taken to: 409.6 mm/h,
/// rung 13 of the ladder, beyond any storm (work order 15; `Fine::rain_top`).
pub const RAIN_TOP: i64 = 409_600;

/// The live storage (coarse mass units) the fine cells of a column hold at a
/// throughflow `q` (µg/s), from its ladder (`Fine::targets` for every rung:
/// (storage, throughflow) per rung), linear between rungs. None below the
/// first rung's flow or above the top rain rate's (`RAIN_TOP`).
pub fn v_at_flow(lad: &[(i64, i128)], rates: &[i64], q: i128) -> Option<i64> {
    for k in 0..lad.len() - 1 {
        if rates[k + 1] > RAIN_TOP { break }
        let ((v0, q0), (v1, q1)) = (lad[k], lad[k + 1]);
        if q >= q0 && q <= q1 && q1 > q0 { return Some(v0 + ((v1 - v0) as i128 * (q - q0) / (q1 - q0)) as i64) }
    }
    None
}

/// Calibration factor for a column's n (work order 15, `Grid` run at steady
/// rain at generation): the column held `held` where its fine cells hold
/// `want` at the flow it carried. At a given flow a column's depth goes as
/// n^0.6 (Manning), so n scales by (want/held)^(5/3); clamped to [1/8, 8].
/// Returns the factor in 2⁻¹⁶.
pub fn calib_factor(want: i64, held: i64) -> i64 {
    if want <= 0 || held <= 0 { return 1 << 16 }
    // r = want/held in 2⁻¹⁶, within [1/4, 4] (8^(3/5) ≈ 3.5).
    let r = ((want as i128) << 16) / held as i128;
    let r = r.clamp(1 << 14, 1 << 18) as i64;
    // r^(2/3) in 2⁻¹⁶: cbrt(r²·2¹⁶); r^(5/3) = r·r^(2/3).
    let r23 = crate::icbrt(r * r * (1 << 16));
    (r * r23 >> 16).clamp(1 << 13, 1 << 19)
}

/// n (thousandths) at level `eta` from a column's table, by integer linear
/// interpolation between its points. Below the first point, the first n.
/// Above the last (water deeper than the ladder's top throughflow), the sub-grid
/// relief drowns, so n relaxes to the base n₀ inversely with depth over the
/// column's floor `z0` (as microtopography's effect fades once the depth
/// passes its relief: Jan et al. 2018; resistance falling with depth over
/// submerged roughness: Kadlec 1990).
#[inline]
pub fn n_at(t: &[(i64, i64)], eta: i64, n0: i64, z0: i64) -> i64 {
    if t.is_empty() { return n0 }
    let k = t.partition_point(|&(e, _)| e <= eta);
    if k == 0 { return t[0].1 }
    if k == t.len() {
        let (el, nl) = t[k - 1];
        let (dl, d) = ((el - z0).max(1), (eta - z0).max(1));
        // i64 is exact here: n ≤ 10⁶ and depths ≤ 10⁸ µm keep products under 10¹⁴.
        return n0 + (nl - n0) * dl / d;
    }
    let ((e0, n0), (e1, n1)) = (t[k - 1], t[k]);
    n0 + (n1 - n0) * (eta - e0) / (e1 - e0)
}
