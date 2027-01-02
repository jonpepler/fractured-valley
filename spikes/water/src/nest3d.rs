//! Work order 9: a 102.4 m patch nested two-way in the 409.6 m air levels
//! (`crate::air3d`), with one composite pressure solve and exact books
//! across the coarse–fine interface.
//!
//! **Grids.** The coarse level is an `Air` (`nx × ny` columns, `dx`, its
//! levels, closed or open sides). The patch covers a rectangle of whole
//! coarse columns, at least one column in from every side; it is refined 4×
//! sideways, and each coarse level is split into 4 fine levels (summing
//! exactly to the coarse depth, so the top is the same). The patch is a
//! second `Air` with closed sides: its side faces are the *interface*, and
//! this module sets them.
//!
//! **Interface faces.** A coarse side face on the patch edge is split into
//! 16 fine sub-faces (4 columns × 4 levels). Each sub-face carries one
//! integer of air, energy and each water tracer per step, applied once to
//! the fine cell and once (with the opposite sign) to the coarse neighbour.
//! The coarse face's flux is *defined* as the sum of its 16 sub-fluxes
//! (refluxing, Berger & Colella 1989), so the identity is exact by
//! construction and both sides see the same integers. Air entering the
//! patch takes the coarse neighbour's water shares and its energy anomaly
//! (its e/m minus the coarse base state, plus the fine base state at the
//! sub-face's level: a sub-cell reconstruction of the resolved base
//! profile); air leaving takes the fine cell's own e/m and shares. The
//! covered coarse cells are not unknowns of anything: after every step they
//! are overwritten with the sums of their 64 children (average-down), and
//! their faces with the sums of the fine fluxes over them (velocities
//! follow), so the coarse predictor sees the patch's flow. Composite books
//! = the whole coarse grid (covered cells hold the fine sums) + both levels'
//! buoyancy work.
//!
//! **The composite pressure operator.** Unknowns: ψ in every fine cell and
//! in every uncovered coarse cell. A sub-face's pressure flux is
//! `c_s·(ψ_coarse − ψ_fine)` with `c_s = A_sub / d = dz_f / 2.5` (the centres
//! are 2.5 fine columns apart), and the coarse cell sees the sum over its 16
//! sub-faces. The operator is therefore symmetric, an M-matrix, and
//! conservative (every flux appears once with each sign); the price is a
//! first-order (piecewise-constant) ghost at the interface, the symmetric
//! cell-centred composite scheme of Ewing, Lazarov & Vassilevski (1991)
//! rather than Martin & Colella (2000)'s quadratic one, which is not
//! symmetric and needs a flux register for the ghost stencil.
//!
//! **The composite solve: FAC** (McCormick & Thomas 1986, McCormick 1989;
//! the multiplicative fast adaptive composite grid method). One iteration:
//! 1. composite residual on both levels (exact integers); stop when every
//!    fine cell and every uncovered coarse cell is within decision 17.7's
//!    per-cell tolerance (0.1 % of the cell's air per step);
//! 2. coarse correction: restrict the composite residual to the whole coarse
//!    grid (uncovered cells: their own; covered cells: the sum of their 64
//!    children, exact) and take one V(1,1) of the coarse level's own
//!    multigrid from zero; add it to the uncovered ψ and, piecewise
//!    constant, to the fine ψ under each coarse cell;
//! 3. fine correction: one V(1,1) of the patch's multigrid (whose sides see
//!    `c_s` toward the now fixed coarse ψ) on the fine residual.
//! Each level keeps its own multigrid (WO7's z-line smoother and horizontal
//! semi-coarsening), so FAC adds only the restriction, the prolongation and
//! two residuals per iteration. Why FAC and not alternating one-way solves:
//! the coarse correction spans the whole domain, covered region included, so
//! long-wave error inside the patch is removed at coarse cost instead of
//! by fine cycles, and the iteration count stays near multigrid's; warm
//! started from last step's ψ it usually stops after 1–2 iterations. Capped
//! at `cap` (8, as decision 17.7). Whatever it leaves is exact in the books:
//! the fluxes are integers, and the surplus term draws it back next step.
//!
//! **Time stepping: one dt for both levels** (the fine Courant step). With
//! subcycling the coarse level would need time-interpolated interface data
//! and a second reflux of the time-integrated fluxes; with one dt the
//! interface sub-fluxes *are* the coarse face's flux, there is nothing to
//! interpolate, and the composite projection is one system per step. The
//! cost is that the coarse level steps ~4× as often as it needs to; per km²
//! of patch the coarse level has 1/64 of the cells, so this matters only when
//! the coarse domain is much larger than the patch (the bin measures it).
//!
//! **Modes** (`Coupling`) for comparison: `TwoWay` (above); `OneWayCoarse`
//! (the coarse level solves alone first, ignoring the fine divergence; the
//! patch then takes its edge ψ from it); `OneWayZero` (as WO7 measured: ψ = 0
//! outside the patch). Both one-way modes still reflux, so the books stay
//! exact; the coarse correction on the interface faces is replaced by the
//! sum of the fine ones, and the mismatch is drawn back next step.
//!
//! Per-step phases are integer only; f64 appears only in reports.

use crate::air3d::{part, Air, Faces, CP, THETA0};
use crate::moist3d::Moist;
use crate::press3d::{solve, Mg, Op, Solver};
use std::time::Instant;

/// Sideways and vertical refinement.
pub const R: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coupling { TwoWay, OneWayCoarse, OneWayZero }

impl Coupling {
    pub fn name(&self) -> &'static str {
        match self { Coupling::TwoWay => "two-way (FAC)", Coupling::OneWayCoarse => "one-way (edge ψ from coarse)", Coupling::OneWayZero => "one-way (ψ = 0 outside)" }
    }
}

/// One fine sub-face of a coarse–fine face.
#[derive(Clone, Copy, Debug)]
pub struct Sub {
    /// Fine cell inside the patch, coarse cell outside it.
    pub fi: usize,
    pub ci: usize,
    pub zf: usize,
    /// +1: a positive flux runs coarse → fine (west or south edge).
    pub s: i64,
    /// Normal along y (else x).
    pub y_axis: bool,
    /// The fine face (in `fu` or `fv` of the patch) and the coarse face.
    pub ff: usize,
    pub cf: usize,
    /// Position among the coarse face's 16 sub-faces.
    pub k: usize,
    pub cs: i64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StepStats {
    /// FAC iterations (two-way) or the larger of the two solves' cycles.
    pub iters: u32,
    pub fine_cycles: u32,
    pub coarse_cycles: u32,
    pub converged: bool,
    /// Worst composite |r| / tol at the end (report only).
    pub worst: f64,
    pub dt: i64,
}

pub struct Nest {
    pub c: Air,
    pub f: Air,
    pub x0: usize,
    pub y0: usize,
    pub pw: usize,
    pub ph: usize,
    pub coupling: Coupling,
    pub cap: u32,
    /// Per coarse column.
    pub covered: Vec<bool>,
    pub op_f: Op,
    pub mg_f: Mg,
    pub op_cx: Op,
    pub subs: Vec<Sub>,
    /// Final fluxes of the last step: coarse (dead faces hold the sums of
    /// the fine fluxes over them) and fine (side faces = sub-faces).
    pub fc: Faces,
    pub ff: Faces,
    /// Air, energy and water that crossed into the patch over the run, as
    /// the coarse side gave it and as the fine side received it.
    pub cross_c: [i128; 3],
    pub cross_f: [i128; 3],
    pub last: StepStats,
    pub steps: u64,
    pub ns_solve: u128,
    pub ns_total: u128,
    pub iters_total: u64,
    pub fine_cycles_total: u64,
    pub coarse_cycles_total: u64,
    pub unconverged: u64,
}

fn empty_faces() -> Faces { Faces { fu: vec![], fv: vec![], fw: vec![], th: vec![] } }

#[inline]
fn rdiv(f: i64, k: i64, dt: i64) -> i64 {
    if k == 0 { return 0 }
    let d = k as i128 * dt as i128;
    ((f as i128 * 2 + d * (f as i128).signum()) / (2 * d)) as i64
}

impl Nest {
    /// A flat coarse grid with a patch over coarse columns `x0..x0+pw`,
    /// `y0..y0+ph`. Both levels start at rest over the same base state.
    #[allow(clippy::too_many_arguments)]
    pub fn new(nx: usize, ny: usize, dx: i64, dz: Vec<i64>, open: bool, lapse_mk_per_km: i64, x0: usize, y0: usize, pw: usize, ph: usize, tol_ppb: i64, coupling: Coupling) -> Nest {
        let th = move |z_mm: f64| (crate::air3d::THETA0 as f64 + lapse_mk_per_km as f64 * z_mm / 1e6) / 1000.0;
        Nest::new_sounding(nx, ny, dx, dz, open, &th, x0, y0, pw, ph, tol_ppb, coupling)
    }

    /// The same over a base state with potential temperature `theta(z)`
    /// (z in mm, θ in K), as `Air::new_sounding`.
    #[allow(clippy::too_many_arguments)]
    pub fn new_sounding(nx: usize, ny: usize, dx: i64, dz: Vec<i64>, open: bool, theta: &dyn Fn(f64) -> f64, x0: usize, y0: usize, pw: usize, ph: usize, tol_ppb: i64, coupling: Coupling) -> Nest {
        assert!(x0 >= 1 && y0 >= 1 && x0 + pw < nx && y0 + ph < ny && pw > 0 && ph > 0, "the patch must lie at least one column inside the coarse grid");
        assert!(dx % R as i64 == 0);
        let nz = dz.len();
        let dzf: Vec<i64> = dz.iter().flat_map(|&d| (0..R as i64).map(move |j| d / R as i64 + if j < d % R as i64 { 1 } else { 0 })).collect();
        let (nxf, nyf, nzf) = (pw * R, ph * R, nz * R);
        let mg = Solver::Mg { pre: 1, post: 1 };
        let c = Air::new_sounding(nx, ny, dx, dz.clone(), vec![false; nx * ny * nz], open, theta, mg, tol_ppb);
        let f = Air::new_sounding(nxf, nyf, dx / R as i64, dzf.clone(), vec![false; nxf * nyf * nzf], false, theta, mg, tol_ppb);
        let mut covered = vec![false; nx * ny];
        for y in y0..y0 + ph { for x in x0..x0 + pw { covered[y * nx + x] = true } }
        // Sub-face coefficient per fine level: dz_f / 2.5.
        let cs: Vec<i64> = dzf.iter().map(|&d| (2 * d + 2) / 5).collect();
        let mut subs = vec![];
        for zf in 0..nzf {
            let z = zf / R;
            for yf in 0..nyf {
                let yc = y0 + yf / R;
                // West, east.
                subs.push(Sub { fi: f.ci(0, yf, zf), ci: c.ci(x0 - 1, yc, z), zf, s: 1, y_axis: false, ff: f.ui(0, yf, zf), cf: c.ui(x0, yc, z), k: (yf % R) * R + zf % R, cs: cs[zf] });
                subs.push(Sub { fi: f.ci(nxf - 1, yf, zf), ci: c.ci(x0 + pw, yc, z), zf, s: -1, y_axis: false, ff: f.ui(nxf, yf, zf), cf: c.ui(x0 + pw, yc, z), k: (yf % R) * R + zf % R, cs: cs[zf] });
            }
            for xf in 0..nxf {
                let xc = x0 + xf / R;
                subs.push(Sub { fi: f.ci(xf, 0, zf), ci: c.ci(xc, y0 - 1, z), zf, s: 1, y_axis: true, ff: f.vi(xf, 0, zf), cf: c.vi(xc, y0, z), k: (xf % R) * R + zf % R, cs: cs[zf] });
                subs.push(Sub { fi: f.ci(xf, nyf - 1, zf), ci: c.ci(xc, y0 + ph, z), zf, s: -1, y_axis: true, ff: f.vi(xf, nyf, zf), cf: c.vi(xc, y0 + ph, z), k: (xf % R) * R + zf % R, cs: cs[zf] });
            }
        }
        // The patch's operator: closed build, then c_s toward the coarse ghosts.
        let mut op_f = Op::build(nxf, nyf, dx / R as i64, &dzf, &vec![false; nxf * nyf * nzf], false);
        // The coarse composite operator: covered cells drop out, the
        // uncovered neighbours see Σ c_s toward the fine cells.
        let solid_cx: Vec<bool> = (0..nx * ny * nz).map(|i| covered[i / nz]).collect();
        let mut op_cx = Op::build(nx, ny, dx, &dz, &solid_cx, open);
        for s in &subs {
            if s.y_axis { op_f.gy[s.fi] += s.cs; op_cx.gy[s.ci] += s.cs } else { op_f.gx[s.fi] += s.cs; op_cx.gx[s.ci] += s.cs }
        }
        op_f.finish();
        op_cx.finish();
        // The patch's multigrid. Its coarser levels must see the ghost at
        // its true distance: with W fine columns per cell, the face is
        // W·dx_f wide and the coarse ψ sits W/2 + 2 fine columns from the
        // cell centre, so g = 2·W⊥·dz / (W + 4). Plain coarsening keeps
        // W = 1's value (dz / 2.5) at every level, which makes the near-
        // constant mode's coarse correction overshoot up to 5× and the
        // V-cycle diverge (measured: ×1.4 a cycle on a 64² patch).
        let mut mg_f = Mg::new(op_f.clone(), true);
        let (mut wx, mut wy) = (1i64, 1i64);
        for l in 1..mg_f.levels.len() {
            let (pnx, pny) = (mg_f.levels[l - 1].nx, mg_f.levels[l - 1].ny);
            if pnx >= 3 { wx *= 2 }
            if pny >= 3 { wy *= 2 }
            let lv = &mut mg_f.levels[l];
            for y in 0..lv.ny { for x in 0..lv.nx { for z in 0..lv.nz {
                let i = lv.idx(x, y, z);
                let sx = (x == 0) as i64 + (x + 1 == lv.nx) as i64;
                let sy = (y == 0) as i64 + (y + 1 == lv.ny) as i64;
                lv.gx[i] = sx * 2 * wy * dzf[z] / (wx + 4);
                lv.gy[i] = sy * 2 * wx * dzf[z] / (wy + 4);
            }}}
            lv.finish();
        }
        let mut n = Nest {
            c, f, x0, y0, pw, ph, coupling, cap: 8, covered, op_f, mg_f, op_cx, subs,
            fc: empty_faces(), ff: empty_faces(), cross_c: [0; 3], cross_f: [0; 3],
            last: StepStats::default(), steps: 0, ns_solve: 0, ns_total: 0, iters_total: 0, fine_cycles_total: 0, coarse_cycles_total: 0, unconverged: 0,
        };
        // Covered cells' reference air is their children's.
        for (ci, ch) in n.children_all() { n.c.m0[ci] = ch.iter().map(|&i| n.f.m0[i]).sum() }
        n.average_down();
        n
    }

    /// Work order 10, item 2: moisture on both levels. Vapour at relative
    /// humidity `rh(z)` (z in mm) of saturation at the base state's T and p,
    /// at most `qmax` ppb; both levels get `Moist` (saturation, Kessler, fall)
    /// and moist buoyancy. Each level's microphysics runs after the
    /// transport (the coarse level's only on uncovered columns), then the
    /// covered cells are averaged down again.
    pub fn add_moisture(&mut self, rh: &dyn Fn(f64) -> f64, qmax: i64) {
        for a in [&mut self.c, &mut self.f] {
            let nz = a.nz;
            let mo0 = Moist::new(a, vec![0; nz]);
            let qv0: Vec<i64> = (0..nz).map(|k| (mo0.qsat(mo0.tbar(a, k), k, 0) as f64 * rh(a.zc[k] as f64)) as i64).map(|q| q.min(qmax)).collect();
            let mo = Moist::new(a, qv0.clone());
            for i in 0..a.m.len() { let q = (a.m[i] as i128 * qv0[i % nz] as i128 / 1_000_000_000) as i64; mo.add_vapour(a, i, q) }
            a.qbase = qv0;
            a.moist = Some(Box::new(mo));
        }
        self.average_down();
    }

    /// Composite precipitation landed so far: water µg and its energy µJ
    /// (both levels' `Moist` books).
    pub fn landed(&self) -> (i128, i128) {
        let b = |a: &Air| a.moist.as_ref().map_or((0, 0), |m| (m.books.to_ground_m, m.books.to_ground_e));
        let (c, f) = (b(&self.c), b(&self.f));
        (c.0 + f.0, c.1 + f.1)
    }

    #[inline] pub fn is_covered(&self, ci: usize) -> bool { self.covered[ci / self.c.nz] }

    /// Fine column (xf, yf) and level zf of the patch → coarse cell.
    #[inline] pub fn parent(&self, fi: usize) -> usize {
        let nzf = self.f.nz;
        let (zf, col) = (fi % nzf, fi / nzf);
        let (xf, yf) = (col % self.f.nx, col / self.f.nx);
        self.c.ci(self.x0 + xf / R, self.y0 + yf / R, zf / R)
    }

    /// Every covered coarse cell with its 64 children, in a fixed order.
    pub fn children_all(&self) -> Vec<(usize, Vec<usize>)> {
        let mut v = vec![];
        for y in self.y0..self.y0 + self.ph { for x in self.x0..self.x0 + self.pw { for z in 0..self.c.nz {
            let mut ch = Vec::with_capacity(R * R * R);
            for j in 0..R { for i in 0..R { for l in 0..R { ch.push(self.f.ci((x - self.x0) * R + i, (y - self.y0) * R + j, z * R + l)) } } }
            v.push((self.c.ci(x, y, z), ch));
        }}}
        v
    }

    /// Covered coarse cells ← sums of their children.
    pub fn average_down(&mut self) {
        let (nz, nzf, nxf) = (self.c.nz, self.f.nz, self.f.nx);
        for y in self.y0..self.y0 + self.ph { for x in self.x0..self.x0 + self.pw { for z in 0..nz {
            let (mut s, mut e) = ([0i64; 5], 0i128);
            for j in 0..R { for i in 0..R {
                let col = ((y - self.y0) * R + j) * nxf + (x - self.x0) * R + i;
                for l in 0..R {
                    let fi = col * nzf + z * R + l;
                    s[0] += self.f.m[fi]; e += self.f.e[fi]; s[2] += self.f.q[fi]; s[3] += self.f.qc[fi]; s[4] += self.f.qr[fi];
                }
            }}
            let ci = self.c.ci(x, y, z);
            self.c.m[ci] = s[0]; self.c.e[ci] = e; self.c.q[ci] = s[2]; self.c.qc[ci] = s[3]; self.c.qr[ci] = s[4];
        }}}
    }

    /// A Bryan–Fritsch bubble on both levels (coarse coordinates, mm).
    pub fn bubble(&mut self, xc: i64, yc: i64, zc: i64, xr: i64, zr: i64, amp_mk: i64) {
        self.c.bubble(xc, yc, zc, xr, zr, amp_mk);
        let (ox, oy) = (self.x0 as i64 * self.c.dx, self.y0 as i64 * self.c.dx);
        self.f.bubble(xc - ox, yc - oy, zc, xr, zr, amp_mk);
        self.average_down();
    }

    /// Composite totals: air, energy + buoyancy work, total water (the
    /// uncovered coarse cells plus the patch).
    pub fn totals(&self) -> (i128, i128, i128) {
        let (mut m, mut e, mut w) = (0i128, 0i128, 0i128);
        for i in 0..self.c.m.len() { if !self.is_covered(i) { m += self.c.m[i] as i128; e += self.c.e[i]; w += (self.c.q[i] + self.c.qc[i] + self.c.qr[i]) as i128 } }
        let (fm, fe, fw) = self.f.total();
        (m + fm, e + fe + self.c.books.work + self.f.books.work, w + fw)
    }

    pub fn max_dt(&self, dt_max: i64) -> i64 { self.c.max_dt(dt_max).min(self.f.max_dt(dt_max)) }

    pub fn composite_cells(&self) -> usize { self.c.m.len() - self.pw * self.ph * self.c.nz + self.f.m.len() }

    fn dead_u(&self, x: usize, y: usize) -> bool { let nx = self.c.nx; (x > 0 && self.covered[y * nx + x - 1]) || (x < nx && self.covered[y * nx + x]) }
    fn dead_v(&self, x: usize, y: usize) -> bool { let nx = self.c.nx; (y > 0 && self.covered[(y - 1) * nx + x]) || (y < self.c.ny && self.covered[y * nx + x]) }

    /// b = half the air surplus − the predicted outflow, for every cell of
    /// `a` (`skip`: cells that are not unknowns get 0).
    fn rhs_of(a: &Air, fl: &Faces, skip: &dyn Fn(usize) -> bool) -> Vec<i64> {
        let mut b = vec![0i64; a.m.len()];
        for y in 0..a.ny { for x in 0..a.nx { for z in 0..a.nz {
            let i = a.ci(x, y, z);
            if skip(i) { continue }
            let out = fl.fu[a.ui(x + 1, y, z)] - fl.fu[a.ui(x, y, z)] + fl.fv[a.vi(x, y + 1, z)] - fl.fv[a.vi(x, y, z)] + fl.fw[a.wi(x, y, z + 1)] - fl.fw[a.wi(x, y, z)];
            b[i] = (a.m[i] - a.m0[i]) / 2 - out;
        }}}
        b
    }

    /// Make Σb = 0 over the listed cells (a closed domain is singular).
    fn balance(parts: &mut [(&mut Vec<i64>, Vec<usize>)]) {
        let tot: i128 = parts.iter().map(|(b, act)| act.iter().map(|&i| b[i] as i128).sum::<i128>()).sum();
        let cnt: i128 = parts.iter().map(|(_, act)| act.len() as i128).sum();
        let (qd, rem) = (tot / cnt, tot % cnt);
        let mut j = 0i128;
        for (b, act) in parts.iter_mut() { for &i in act.iter() { b[i] -= (qd + if j < rem.abs() { rem.signum() } else { 0 }) as i64; j += 1 } }
    }

    /// bf + Σ c_s·ψ_coarse over each fine cell's sub-faces.
    fn ghost_f(&self, bf: &[i64], out: &mut [i64], zero: bool) {
        out.copy_from_slice(bf);
        if zero { return }
        for s in &self.subs { out[s.fi] += (s.cs as i128 * self.c.psi[s.ci] as i128) as i64 }
    }
    fn ghost_c(&self, bc: &[i64], out: &mut [i64]) {
        out.copy_from_slice(bc);
        for s in &self.subs { out[s.ci] += (s.cs as i128 * self.f.psi[s.fi] as i128) as i64 }
    }

    /// The composite residual on both levels; whether both meet the tolerance.
    pub fn composite_residual(&self, bc: &[i64], bf: &[i64], rc: &mut [i64], rf: &mut [i64]) -> (bool, f64) {
        let mut bce = vec![0; bc.len()];
        let mut bfe = vec![0; bf.len()];
        self.ghost_c(bc, &mut bce);
        self.ghost_f(bf, &mut bfe, false);
        let (okf, wf) = self.op_f.residual(&self.f.psi, &bfe, rf, Some(&self.f.tol));
        let (okc, wc) = self.op_cx.residual(&self.c.psi, &bce, rc, Some(&self.c.tol));
        (okf && okc, wf.max(wc))
    }

    /// FAC (see the module doc). Returns the stats.
    fn solve_fac(&mut self, bc: &[i64], bf: &[i64]) -> StepStats {
        let (ncl, nfl) = (self.c.m.len(), self.f.m.len());
        let mut st = StepStats::default();
        let (mut rc, mut rf) = (vec![0i64; ncl], vec![0i64; nfl]);
        let mut e = vec![0i64; ncl];
        let mut d = vec![0i64; nfl];
        let mut bfe = vec![0i64; nfl];
        let kids = self.children_all();
        loop {
            let (ok, w) = self.composite_residual(bc, bf, &mut rc, &mut rf);
            st.worst = w;
            if ok { st.converged = true; break }
            if st.iters >= self.cap { break }
            // Coarse correction over the whole coarse grid.
            for (ci, ch) in &kids { rc[*ci] = ch.iter().map(|&i| rf[i]).sum() }
            self.c.mg.precondition(&rc, &mut e, 1, 1);
            st.coarse_cycles += 1;
            for i in 0..ncl { self.c.psi[i] += e[i] }
            for fi in 0..nfl { let p = self.parent(fi); self.f.psi[fi] += e[p] }
            // Fine correction against the new coarse ghosts.
            self.ghost_f(bf, &mut bfe, false);
            self.op_f.residual(&self.f.psi, &bfe, &mut rf, None);
            self.mg_f.precondition(&rf, &mut d, 1, 1);
            st.fine_cycles += 1;
            for fi in 0..nfl { self.f.psi[fi] += d[fi] }
            st.iters += 1;
        }
        st
    }

    /// One step of `dt` ms on both levels.
    pub fn step(&mut self, dt: i64) -> StepStats {
        let t0 = Instant::now();
        let mg = Solver::Mg { pre: 1, post: 1 };
        // ---- predict ----
        let mut fc = self.c.predict(dt);
        let mut ff = self.f.predict(dt);
        // The patch's side faces: the coarse face's predicted flux, split
        // exactly into its 16 sub-faces.
        for s in &self.subs {
            let fcv = if s.y_axis { fc.fv[s.cf] } else { fc.fu[s.cf] };
            let q = fcv / 16;
            let rem = fcv - 16 * q;
            let v = q + if (s.k as i64) < rem.abs() { rem.signum() } else { 0 };
            if s.y_axis { ff.fv[s.ff] = v } else { ff.fu[s.ff] = v }
        }
        // ---- solve ----
        let ts = Instant::now();
        let bf = Self::rhs_of(&self.f, &ff, &|_| false);
        let mut st = match self.coupling {
            Coupling::TwoWay => {
                let cov = |i: usize| self.covered[i / self.c.nz];
                let mut bc = Self::rhs_of(&self.c, &fc, &cov);
                let mut bf = bf;
                if !self.c.open {
                    let actc: Vec<usize> = (0..bc.len()).filter(|&i| !cov(i)).collect();
                    let actf: Vec<usize> = (0..bf.len()).collect();
                    Self::balance(&mut [(&mut bc, actc), (&mut bf, actf)]);
                }
                self.solve_fac(&bc, &bf)
            }
            Coupling::OneWayCoarse | Coupling::OneWayZero => {
                // The coarse level alone, as if there were no patch.
                let mut bc = Self::rhs_of(&self.c, &fc, &|_| false);
                if !self.c.open { let all: Vec<usize> = (0..bc.len()).collect(); Self::balance(&mut [(&mut bc, all)]) }
                let sc = solve(&self.c.op, Some(&mut self.c.mg), mg, &mut self.c.psi, &bc, &self.c.tol, self.cap);
                let mut bfe = vec![0i64; bf.len()];
                self.ghost_f(&bf, &mut bfe, self.coupling == Coupling::OneWayZero);
                let sf = solve(&self.op_f, Some(&mut self.mg_f), mg, &mut self.f.psi, &bfe, &self.f.tol, self.cap);
                StepStats { iters: sc.iters.max(sf.iters), fine_cycles: sf.iters, coarse_cycles: sc.iters, converged: sc.converged && sf.converged, worst: sc.worst.max(sf.worst), dt }
            }
        };
        st.dt = dt;
        self.ns_solve += ts.elapsed().as_nanos();
        // ---- correct ----
        self.c.correct(&mut fc);
        self.f.correct(&mut ff);
        let zero = self.coupling == Coupling::OneWayZero;
        for s in &self.subs {
            let pc = if zero { 0 } else { self.c.psi[s.ci] };
            let d = (s.s as i128 * s.cs as i128 * (pc - self.f.psi[s.fi]) as i128) as i64;
            if s.y_axis { ff.fv[s.ff] += d } else { ff.fu[s.ff] += d }
        }
        self.zero_dead(&mut fc);
        // ---- limit ----
        self.limit(&mut fc, &mut ff);
        // ---- transport ----
        self.transport(&mut fc, &mut ff, dt);
        // ---- moisture, convection and mixing on each level (WO10) ----
        if self.c.moist.is_some() {
            let cov = self.covered.clone();
            let mut mf = self.f.moist.take().unwrap();
            if let Some(mut cv) = self.f.conv.take() { cv.run(&mut self.f, &mf, dt, None); self.f.conv = Some(cv) }
            mf.micro(&mut self.f, dt);
            self.f.moist = Some(mf);
            let mut mc = self.c.moist.take().unwrap();
            if let Some(mut cv) = self.c.conv.take() { cv.run(&mut self.c, &mc, dt, Some(&cov)); self.c.conv = Some(cv) }
            mc.micro_skip(&mut self.c, dt, Some(&cov));
            self.c.moist = Some(mc);
        }
        if let Some(mut mx) = self.f.mix.take() { mx.run(&mut self.f, &ff.th, dt, None); self.f.mix = Some(mx) }
        if let Some(mut mx) = self.c.mix.take() { let cov = self.covered.clone(); mx.run(&mut self.c, &fc.th, dt, Some(&cov)); self.c.mix = Some(mx) }
        self.average_down();
        self.fc = fc;
        self.ff = ff;
        self.steps += 1;
        self.iters_total += st.iters as u64;
        self.fine_cycles_total += st.fine_cycles as u64;
        self.coarse_cycles_total += st.coarse_cycles as u64;
        if !st.converged { self.unconverged += 1 }
        self.last = st;
        self.ns_total += t0.elapsed().as_nanos();
        st
    }

    fn zero_dead(&self, fc: &mut Faces) {
        let c = &self.c;
        for y in 0..c.ny { for x in 0..=c.nx { if self.dead_u(x, y) { for z in 0..c.nz { fc.fu[c.ui(x, y, z)] = 0 } } } }
        for y in 0..=c.ny { for x in 0..c.nx { if self.dead_v(x, y) { for z in 0..c.nz { fc.fv[c.vi(x, y, z)] = 0 } } } }
        for col in 0..c.nx * c.ny { if self.covered[col] { for z in 0..=c.nz { fc.fw[col * (c.nz + 1) + z] = 0 } } }
    }

    /// No donor (coarse or fine) sends more air than it holds; a coarse
    /// cell's outflows include its sub-faces into the patch.
    fn limit(&self, fc: &mut Faces, ff: &mut Faces) {
        let (c, f) = (&self.c, &self.f);
        let mut oc = vec![0i128; c.m.len()];
        let mut of = vec![0i128; f.m.len()];
        // Donor of an x face at (x, y, z) of grid `a` with flux v (None at a
        // domain edge, or the patch's side faces, handled by the subs).
        fn du(a: &Air, x: usize, y: usize, z: usize, v: i64) -> Option<usize> {
            if v > 0 && x > 0 { Some(a.ci(x - 1, y, z)) } else if v < 0 && x < a.nx { Some(a.ci(x, y, z)) } else { None }
        }
        fn dv(a: &Air, x: usize, y: usize, z: usize, v: i64) -> Option<usize> {
            if v > 0 && y > 0 { Some(a.ci(x, y - 1, z)) } else if v < 0 && y < a.ny { Some(a.ci(x, y, z)) } else { None }
        }
        // Pass 0 sums the outflows, pass 1 scales.
        for pass in 0..2 {
            let sc = |v: &mut i64, d: usize, out: &[i128], m: &[i64]| { if out[d] > m[d] as i128 { *v = (*v as i128 * m[d] as i128 / out[d]) as i64 } };
            for (a, fl, out, inner) in [(c, &mut *fc, &mut oc, false), (f, &mut *ff, &mut of, true)] {
                for y in 0..a.ny { for x in 0..=a.nx { for z in 0..a.nz {
                    if inner && (x == 0 || x == a.nx) { continue }
                    let fi = a.ui(x, y, z);
                    let v = fl.fu[fi];
                    if v == 0 { continue }
                    if let Some(d) = du(a, x, y, z, v) { if pass == 0 { out[d] += v.unsigned_abs() as i128 } else { sc(&mut fl.fu[fi], d, out, &a.m) } }
                }}}
                for y in 0..=a.ny { for x in 0..a.nx { for z in 0..a.nz {
                    if inner && (y == 0 || y == a.ny) { continue }
                    let fi = a.vi(x, y, z);
                    let v = fl.fv[fi];
                    if v == 0 { continue }
                    if let Some(d) = dv(a, x, y, z, v) { if pass == 0 { out[d] += v.unsigned_abs() as i128 } else { sc(&mut fl.fv[fi], d, out, &a.m) } }
                }}}
                for col in 0..a.nx * a.ny { for z in 1..a.nz {
                    let fi = col * (a.nz + 1) + z;
                    let v = fl.fw[fi];
                    if v == 0 { continue }
                    let d = if v > 0 { col * a.nz + z - 1 } else { col * a.nz + z };
                    if pass == 0 { out[d] += v.unsigned_abs() as i128 } else { sc(&mut fl.fw[fi], d, out, &a.m) }
                }}
            }
            for s in &self.subs {
                let fv = if s.y_axis { &mut ff.fv[s.ff] } else { &mut ff.fu[s.ff] };
                if *fv == 0 { continue }
                let into_fine = s.s * *fv > 0;
                if pass == 0 {
                    if into_fine { oc[s.ci] += fv.unsigned_abs() as i128 } else { of[s.fi] += fv.unsigned_abs() as i128 }
                } else if into_fine { sc(fv, s.ci, &oc, &c.m) } else { sc(fv, s.fi, &of, &f.m) }
            }
        }
    }

    /// Move everything by the final fluxes. The sub-faces move one integer
    /// of each quantity between the two levels, from the state at the start
    /// of the transport (as `Air::transport` does for its own faces).
    fn transport(&mut self, fc: &mut Faces, ff: &mut Faces, dt: i64) {
        let (ncl, nfl) = (self.c.m.len(), self.f.m.len());
        let mut dc = vec![[0i128; 5]; ncl];
        let mut df = vec![[0i128; 5]; nfl];
        let mut saved = Vec::with_capacity(self.subs.len());
        for s in &self.subs {
            let v = if s.y_axis { ff.fv[s.ff] } else { ff.fu[s.ff] };
            saved.push(v);
            if v == 0 { continue }
            let amt = v.unsigned_abs() as i128;
            let (c, f) = (&self.c, &self.f);
            let share = |q: i64, m: i64| (q as i128 * amt / m as i128) as i64;
            if s.s * v > 0 {
                // Coarse → fine: the coarse cell's anomaly over the fine base state.
                let i = s.ci;
                let (dq, dqc, dqr) = (share(c.q[i], c.m[i]), share(c.qc[i], c.m[i]), share(c.qr[i], c.m[i]));
                let de = match (&c.moist, &f.moist) {
                    (Some(mc), Some(mf)) => {
                        // Moist air: the coarse cell's temperature with the
                        // base state's sub-cell profile (T + T̄_f − T̄_c) at the
                        // fine level's height, for its air, vapour and
                        // condensate (each phase's energy from 0 K, with g·z).
                        let (tc, fi) = mc.temp(c, i);
                        let t = tc + mf.tbar(f, s.zf) - mc.tbar(c, s.zf / R);
                        let gz = Moist::gz(f, s.zf);
                        let ea = amt * (CP as i128 * t as i128 + gz as i128 - CP as i128 * THETA0 as i128);
                        let ev = dq as i128 * Moist::s_vap(t, gz) as i128;
                        let en = (dqc + dqr) as i128 * Moist::s_cond(t, gz, fi) as i128;
                        (ea + ev + en) / 1_000_000
                    }
                    _ => {
                        let phi = c.e[i] * 1_000_000 / c.m[i] as i128 + f.abase[s.zf] as i128 - c.abase[s.zf / R] as i128;
                        amt * phi / 1_000_000
                    }
                };
                let dd = [amt, de, dq as i128, dqc as i128, dqr as i128];
                for k in 0..5 { dc[i][k] -= dd[k]; df[s.fi][k] += dd[k] }
            } else {
                let i = s.fi;
                let dd = [amt, part(f.e[i], amt as i64, f.m[i]), share(f.q[i], f.m[i]) as i128, share(f.qc[i], f.m[i]) as i128, share(f.qr[i], f.m[i]) as i128];
                for k in 0..5 { df[i][k] -= dd[k]; dc[s.ci][k] += dd[k] }
            }
        }
        for s in &self.subs { if s.y_axis { ff.fv[s.ff] = 0 } else { ff.fu[s.ff] = 0 } }
        self.c.transport(fc, dt);
        self.f.transport(ff, dt);
        for (s, &v) in self.subs.iter().zip(&saved) { if s.y_axis { ff.fv[s.ff] = v } else { ff.fu[s.ff] = v } }
        let apply = |a: &mut Air, d: &[[i128; 5]]| {
            for i in 0..d.len() { a.m[i] += d[i][0] as i64; a.e[i] += d[i][1]; a.q[i] += d[i][2] as i64; a.qc[i] += d[i][3] as i64; a.qr[i] += d[i][4] as i64 }
        };
        apply(&mut self.c, &dc);
        apply(&mut self.f, &df);
        for i in 0..ncl { self.cross_c[0] -= dc[i][0]; self.cross_c[1] -= dc[i][1]; self.cross_c[2] -= dc[i][2] + dc[i][3] + dc[i][4] }
        for i in 0..nfl { self.cross_f[0] += df[i][0]; self.cross_f[1] += df[i][1]; self.cross_f[2] += df[i][2] + df[i][3] + df[i][4] }
        self.average_down();
        // Dead coarse faces ← sums of the fine fluxes over them; velocities follow.
        let (nz, nxf, nzf) = (self.c.nz, self.f.nx, self.f.nz);
        for y in self.y0..self.y0 + self.ph { for x in self.x0..=self.x0 + self.pw { for z in 0..nz {
            let mut sum = 0i64;
            for j in 0..R { for l in 0..R { sum += ff.fu[self.f.ui((x - self.x0) * R, (y - self.y0) * R + j, z * R + l)] } }
            let fi = self.c.ui(x, y, z);
            fc.fu[fi] = sum;
            self.c.u[fi] = rdiv(sum, self.c.k_side(z), dt);
        }}}
        for y in self.y0..=self.y0 + self.ph { for x in self.x0..self.x0 + self.pw { for z in 0..nz {
            let mut sum = 0i64;
            for i in 0..R { for l in 0..R { sum += ff.fv[self.f.vi((x - self.x0) * R + i, (y - self.y0) * R, z * R + l)] } }
            let fi = self.c.vi(x, y, z);
            fc.fv[fi] = sum;
            self.c.v[fi] = rdiv(sum, self.c.k_side(z), dt);
        }}}
        for y in self.y0..self.y0 + self.ph { for x in self.x0..self.x0 + self.pw { for z in 1..nz {
            let mut sum = 0i64;
            for j in 0..R { for i in 0..R {
                let col = ((y - self.y0) * R + j) * nxf + (x - self.x0) * R + i;
                sum += ff.fw[col * (nzf + 1) + z * R];
            }}
            let fi = self.c.wi(x, y, z);
            fc.fw[fi] = sum;
            self.c.w[fi] = rdiv(sum, self.c.k_top(z - 1), dt);
        }}}
        for s in &self.subs {
            let v = if s.y_axis { ff.fv[s.ff] } else { ff.fu[s.ff] };
            let u = rdiv(v, self.f.k_side(s.zf), dt);
            if s.y_axis { self.f.v[s.ff] = u } else { self.f.u[s.ff] = u }
        }
    }

    /// Smoothness across the interface: max |coarse − mean of the 16 fine
    /// cells on the other side| of every coarse–fine face, for θ′ (mK) and
    /// for w (mm/s, coarse level-top face against the 4 fine faces at the
    /// same height along the edge). Also the largest jump between two
    /// uncovered coarse neighbours (sideways), for scale.
    pub fn interface_jumps(&self) -> (i64, i64, i64, i64) {
        let th_c: Vec<i64> = (0..self.c.m.len()).map(|i| self.c.theta_mk(i)).collect();
        let th_f: Vec<i64> = (0..self.f.m.len()).map(|i| self.f.theta_mk(i)).collect();
        let mut acc: std::collections::BTreeMap<(bool, usize), (usize, i64, Vec<usize>)> = Default::default();
        for s in &self.subs { let e = acc.entry((s.y_axis, s.cf)).or_insert((s.ci, 0, vec![])); e.1 += th_f[s.fi]; e.2.push(s.fi) }
        let (mut jt, mut jw) = (0i64, 0i64);
        let (nzf, nz) = (self.f.nz, self.c.nz);
        for (_, (ci, sum, fis)) in &acc {
            jt = jt.max((th_c[*ci] - sum / fis.len() as i64).abs());
            // w at the top of the coarse level, from the fine faces at that height.
            let z = ci % nz;
            if z + 1 < nz {
                let wc = self.c.w[(ci / nz) * (nz + 1) + z + 1];
                let tops: Vec<i64> = fis.iter().filter(|&&fi| fi % nzf == z * R + R - 1).map(|&fi| self.f.w[(fi / nzf) * (nzf + 1) + fi % nzf + 1]).collect();
                if !tops.is_empty() { jw = jw.max((wc - tops.iter().sum::<i64>() / tops.len() as i64).abs()) }
            }
        }
        let c = &self.c;
        let (mut rt, mut rw) = (0i64, 0i64);
        for y in 0..c.ny { for x in 0..c.nx { for z in 0..nz {
            let i = c.ci(x, y, z);
            if self.is_covered(i) { continue }
            for (xx, yy) in [(x + 1, y), (x, y + 1)] {
                if xx >= c.nx || yy >= c.ny { continue }
                let j = c.ci(xx, yy, z);
                if self.is_covered(j) { continue }
                rt = rt.max((th_c[i] - th_c[j]).abs());
                if z + 1 < nz { rw = rw.max((c.w[c.wi(x, y, z + 1)] - c.w[c.wi(xx, yy, z + 1)]).abs()) }
            }
        }}}
        (jt, jw, rt, rw)
    }

    /// θ′ (mK) of the composite at coarse column-plane coordinates: the fine
    /// cell when (xf, yf) in fine units of the whole domain lies in the patch.
    pub fn theta_at(&self, xf: usize, yf: usize, zmm: i64) -> i64 {
        let (xc, yc) = (xf / R, yf / R);
        if self.covered[yc * self.c.nx + xc] {
            let (px, py) = (xf - self.x0 * R, yf - self.y0 * R);
            let mut z = 0; while z + 1 < self.f.nz && self.f.zc[z] + self.f.dz[z] / 2 < zmm { z += 1 }
            self.f.theta_mk(self.f.ci(px, py, z))
        } else {
            let mut z = 0; while z + 1 < self.c.nz && self.c.zc[z] + self.c.dz[z] / 2 < zmm { z += 1 }
            self.c.theta_mk(self.c.ci(xc, yc, z))
        }
    }

    /// Largest |m − m₀| / m₀ (ppm; report only) over the uncovered coarse
    /// cells next to the patch, and over the patch: the air a solve left
    /// unbalanced (which the next step draws back).
    pub fn surplus_ppm(&self) -> (f64, f64) {
        let mut wc = 0f64;
        for s in &self.subs { let i = s.ci; wc = wc.max(((self.c.m[i] - self.c.m0[i]) as f64 / self.c.m0[i] as f64 * 1e6).abs()) }
        let wf = (0..self.f.m.len()).map(|i| ((self.f.m[i] - self.f.m0[i]) as f64 / self.f.m0[i] as f64 * 1e6).abs()).fold(0.0, f64::max);
        (wc, wf)
    }

    /// Max w (mm/s) and θ′ (mK) over the composite (fine inside the patch).
    pub fn extremes(&self) -> (i64, i64) {
        let mut wmax = *self.f.w.iter().max().unwrap();
        let mut th = (0..self.f.m.len()).map(|i| self.f.theta_mk(i)).max().unwrap();
        let nz = self.c.nz;
        for col in 0..self.c.nx * self.c.ny {
            if self.covered[col] { continue }
            for z in 0..nz { th = th.max(self.c.theta_mk(col * nz + z)); wmax = wmax.max(self.c.w[col * (nz + 1) + z]) }
        }
        (wmax, th)
    }
}
