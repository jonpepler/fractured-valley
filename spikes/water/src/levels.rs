//! Two levels with Berger–Colella refluxing, for water (spike 2).
//!
//! A coarse grid covers the whole basin. A fixed fine patch, `r` times finer
//! in space and in time, covers a block of coarse cells. Per coarse step:
//! 1. The coarse level steps, with every face touching the patch skipped.
//! 2. The fine level takes `r` substeps. Its edge faces see the coarse
//!    surface level outside (time-interpolated) as a ghost; what crosses
//!    them is summed into a register per outside coarse cell.
//! 3. Reflux: each outside coarse cell takes its register. A fine face may
//!    only draw what its coarse neighbour still has (an allowance), so no
//!    coarse cell goes negative.
//! 4. Restrict: each covered coarse cell holds the sum of its fine cells.
//!
//! The books: Σ uncovered coarse + Σ fine + edge outflow − sources is constant.

use crate::Grid;

pub struct TwoLevel {
    pub coarse: Grid,
    pub fine: Grid,
    /// Refinement ratio (space and time).
    pub r: usize,
    /// The patch in coarse cells: [i0, j0, w, h].
    pub patch: [usize; 4],
    /// Fine-only source (a pour): fine cell index and µg per fine substep.
    pub pour: Option<(usize, i64)>,
    pub poured: i128,
    /// Net mass the fine level sent to the coarse level through the register.
    pub register_total: i128,
    /// Fine edge faces cut back by a coarse cell's allowance.
    pub limited: u64,
}

impl TwoLevel {
    pub fn covered(&self, i: usize, j: usize) -> bool {
        let [i0, j0, w, h] = self.patch;
        i >= i0 && i < i0 + w && j >= j0 && j < j0 + h
    }

    /// Σ uncovered coarse + Σ fine, µg.
    pub fn total(&self) -> i128 {
        let c = &self.coarse;
        let mut t: i128 = self.fine.total();
        for j in 0..c.ny { for i in 0..c.nx { if !self.covered(i, j) { t += c.m[j * c.nx + i] as i128 } } }
        t
    }

    /// Constant if the books are exact.
    pub fn ledger(&self) -> i128 { self.total() + self.coarse.books.outflow - self.poured }

    pub fn first_negative(&self) -> Option<usize> { self.coarse.first_negative().or(self.fine.first_negative()) }

    pub fn restrict(&mut self) {
        let [i0, j0, w, h] = self.patch;
        let (r, fnx, cnx) = (self.r, self.fine.nx, self.coarse.nx);
        for j in 0..h { for i in 0..w {
            let mut s = 0;
            for yy in 0..r { for xx in 0..r { s += self.fine.m[(j * r + yy) * fnx + i * r + xx] } }
            self.coarse.m[(j0 + j) * cnx + i0 + i] = s;
        }}
    }

    /// One coarse step of `dt` ms (the fine level takes `r` steps of dt/r).
    pub fn step(&mut self, dt: i64) {
        let [i0, j0, w, h] = self.patch;
        let (r, cnx, cny) = (self.r, self.coarse.nx, self.coarse.ny);
        // 1. Coarse, skipping faces that touch the patch.
        let old_eta: Vec<i64> = (0..self.coarse.m.len()).map(|c| self.coarse.stage(c)).collect();
        self.coarse.fluxes(dt);
        for j in j0..j0 + h { for i in i0..=i0 + w {
            let k = j * (cnx + 1) + i; self.coarse.fx_m[k] = 0; self.coarse.qx[k] = 0;
        }}
        for j in j0..=j0 + h { for i in i0..i0 + w {
            let k = j * cnx + i; self.coarse.fy_m[k] = 0; self.coarse.qy[k] = 0;
        }}
        // Zeroing a limited face only lowers a sender's outflow, so the
        // coarse limiter's guarantee (nothing negative) still holds.
        self.coarse.apply();
        let new_eta: Vec<i64> = (0..self.coarse.m.len()).map(|c| self.coarse.stage(c)).collect();
        // What each outside coarse cell can still give the fine level.
        let mut allowance: Vec<i64> = self.coarse.m.iter().zip(&self.coarse.dead).map(|(m, d)| (m - d).max(0)).collect();
        let mut register = vec![0i64; self.coarse.m.len()];
        // 2. Fine substeps.
        let fdt = dt / r as i64;
        let (fnx, fny) = (self.fine.nx, self.fine.ny);
        // The outside coarse cell of each fine edge face (None at the basin's wall).
        let out_x0 = |jf: usize| if i0 > 0 { Some((j0 + jf / r) * cnx + i0 - 1) } else { None };
        let out_x1 = |jf: usize| if i0 + w < cnx { Some((j0 + jf / r) * cnx + i0 + w) } else { None };
        let out_y0 = |ifx: usize| if j0 > 0 { Some((j0 - 1) * cnx + i0 + ifx / r) } else { None };
        let out_y1 = |ifx: usize| if j0 + h < cny { Some((j0 + h) * cnx + i0 + ifx / r) } else { None };
        // (is a −x/−y face, is an x face, face index, outside coarse cell)
        let mut edges: Vec<(bool, bool, usize, usize)> = Vec::new();
        for j in 0..fny {
            if let Some(c) = out_x0(j) { edges.push((true, true, j * (fnx + 1), c)) }
            if let Some(c) = out_x1(j) { edges.push((false, true, j * (fnx + 1) + fnx, c)) }
        }
        for i in 0..fnx {
            if let Some(c) = out_y0(i) { edges.push((true, false, i, c)) }
            if let Some(c) = out_y1(i) { edges.push((false, false, fny * fnx + i, c)) }
        }
        for s in 0..r {
            // Ghost levels, linear in time across the coarse step.
            let at = |c: Option<usize>| c.map(|c| old_eta[c] + (new_eta[c] - old_eta[c]) * (2 * s as i64 + 1) / (2 * r as i64)).unwrap_or(i64::MIN);
            self.fine.ghost = Some([
                (0..fny).map(|j| at(out_x0(j))).collect(),
                (0..fny).map(|j| at(out_x1(j))).collect(),
                (0..fnx).map(|i| at(out_y0(i))).collect(),
                (0..fnx).map(|i| at(out_y1(i))).collect(),
            ]);
            if let Some((c, m)) = self.pour { self.fine.m[c] += m; self.poured += m as i128 }
            self.fine.fluxes(fdt);
            // Mass each edge face moves into the fine level (+ is towards +x/+y).
            let into = |low: bool, f: i64| if low { f } else { -f };
            let mut want = vec![0i64; self.coarse.m.len()];
            for &(low, is_x, k, c) in &edges {
                let f = if is_x { self.fine.fx_m[k] } else { self.fine.fy_m[k] };
                want[c] += into(low, f).max(0);
            }
            for &(low, is_x, k, c) in &edges {
                if want[c] > allowance[c] {
                    let (fm, q) = if is_x { (&mut self.fine.fx_m[k], &mut self.fine.qx[k]) } else { (&mut self.fine.fy_m[k], &mut self.fine.qy[k]) };
                    if into(low, *fm) > 0 {
                        *fm = (*fm as i128 * allowance[c] as i128 / want[c] as i128) as i64;
                        *q = (*q as i128 * allowance[c] as i128 / want[c] as i128) as i64;
                        self.limited += 1;
                    }
                }
            }
            for &(low, is_x, k, c) in &edges {
                let f = into(low, if is_x { self.fine.fx_m[k] } else { self.fine.fy_m[k] });
                allowance[c] -= f.max(0);
                register[c] -= f;
            }
            let before = self.fine.books.outflow;
            self.fine.apply();
            // The fine level's edge "outflow" went to the register, not out of the world.
            self.register_total += self.fine.books.outflow - before;
        }
        // 3. Reflux.
        for (c, d) in register.iter().enumerate() { self.coarse.m[c] += d }
        // 4. Restrict.
        self.restrict();
    }
}
