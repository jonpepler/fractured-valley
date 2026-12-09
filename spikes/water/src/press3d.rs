//! Work order 7 (brief 17, decision 17.2): the pressure solve for the coarse
//! air levels, measured before the 3-D shower is built.
//!
//! **The system.** A cell-centred finite-volume Poisson operator on a 3-D
//! grid of columns (`nx × ny`, square, `dx` wide) with `nz` stretched levels.
//! The unknown ψ is a pressure scaled so that a face's mass correction over
//! the step is `c_f · (ψ_i − ψ_j)` µg, with `c_f = A_f / d_f` (mm): `dz` for
//! a side face, `dx² / dz_centre` for a top face. So `(Aψ)_i` is the net
//! outflow the pressure adds to cell `i`, and the projection solves
//! `Aψ = b`, `b` = the outflow each cell must gain (µg per step). The
//! ground and the lid are closed. The sides are either closed (Neumann; a
//! box) or open (Dirichlet ψ = 0 half a cell outside, as fv-core's flow
//! does at its sides). Solid cells (terrain) drop out.
//!
//! **Integers only.** Coefficients, ψ and residuals are i64; products go
//! through i128. Divisions by a cell's diagonal or a line's pivot are
//! multiplications by fixed-point reciprocals made once per operator (the
//! GPU has no fast 64-bit divide). The residual `b − Aψ` is always exact,
//! so the mass the projection leaves unbalanced is known to the µg, and the
//! books never depend on how well the solve converged: the flux form moves
//! air by the integers the faces carry, whatever ψ is.
//!
//! **Tolerance.** Per cell: `|r_i| ≤ tol_z` µg, where the caller sets
//! `tol_z` as a fraction of the cell's air mass per step (`tol_ppm`). That
//! is the share of the cell's air that piles up (or goes missing) in a step
//! because the solve stopped early; the dynamics feed it back next step.
//!
//! **Solvers** (all serial, in a fixed order, so the result follows from the
//! integer state alone):
//! - `Solver::Sor`: red–black point SOR (WO6's method, made parallel-safe);
//! - `Solver::LineSor`: red–black SOR by whole columns, each column solved
//!   exactly along z (Thomas algorithm), which removes the stiffness of
//!   flat cells (a 409.6 m column over 120 m levels couples ~12× harder
//!   vertically than sideways);
//! - `Solver::Mg`: geometric multigrid V-cycles, coarsening only sideways
//!   (2 × 2 columns into one, every level keeps all `nz` levels) with
//!   z-line red–black Gauss–Seidel as the smoother. With the vertical
//!   solved exactly by the lines, what is left is isotropic sideways, which
//!   standard 2:1 coarsening handles (semi-coarsening + line relaxation,
//!   e.g. Trottenberg, Oosterlee & Schüller 2001, §5.1). Restriction sums
//!   the four children's residuals (exact); prolongation is bilinear in the
//!   horizontal; coarse operators are rediscretised from summed face
//!   coefficients, so terrain masks coarsen too.
//! - `Solver::Pcg`: conjugate gradients preconditioned by one symmetric
//!   V-cycle. Dot products are exact i128 sums; α and β are integer ratios
//!   carried as a mantissa and a shift.

/// One relaxation sweep or cycle's worth of bookkeeping.
#[derive(Clone, Copy, Debug, Default)]
pub struct SolveStats {
    /// Sweeps (SOR, line SOR), V-cycles (MG) or iterations (PCG).
    pub iters: u32,
    /// Max |r_i| / tol_z over cells at the end, for reports only (the
    /// stopping test is the integer comparison |r_i| ≤ tol_z).
    pub worst: f64,
    pub converged: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Solver {
    Sor { omega_q16: i64 },
    LineSor { omega_q16: i64 },
    Mg { pre: u32, post: u32 },
    Pcg,
}

impl Solver {
    pub fn name(&self) -> String {
        match self {
            Solver::Sor { omega_q16 } => format!("SOR ω={:.2}", *omega_q16 as f64 / 65536.0),
            Solver::LineSor { omega_q16 } => format!("line SOR ω={:.2}", *omega_q16 as f64 / 65536.0),
            Solver::Mg { pre, post } => format!("MG V({pre},{post})"),
            Solver::Pcg => "PCG (MG V(1,1))".into(),
        }
    }
}

const SD: u32 = 56; // diagonal reciprocal shift
const SC: u32 = 48; // Thomas c' shift
const ST: u32 = 56; // Thomas pivot reciprocal shift

#[inline]
fn mulshift(a: i64, m: i64, s: u32) -> i64 { ((a as i128 * m as i128 + (1i128 << (s - 1))) >> s) as i64 }

/// The operator on one grid level. Layout: z fastest, `i = (y·nx + x)·nz + z`.
#[derive(Clone, Debug)]
pub struct Op {
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    /// Face to the +x neighbour (0 on the last column).
    pub cx: Vec<i64>,
    pub cy: Vec<i64>,
    pub cz: Vec<i64>,
    /// Ghost (Dirichlet) coefficients toward ψ = 0 outside, x and y sides.
    pub gx: Vec<i64>,
    pub gy: Vec<i64>,
    pub diag: Vec<i64>,
    pub active: Vec<bool>,
    inv_diag: Vec<i64>,
    tcp: Vec<i64>,
    tinv: Vec<i64>,
}

impl Op {
    #[inline]
    pub fn idx(&self, x: usize, y: usize, z: usize) -> usize { (y * self.nx + x) * self.nz + z }
    pub fn len(&self) -> usize { self.nx * self.ny * self.nz }

    /// The fine operator from geometry: `dx` (mm), `dz` per level (mm),
    /// solid cells, and whether the sides are open.
    pub fn build(nx: usize, ny: usize, dx: i64, dz: &[i64], solid: &[bool], open: bool) -> Op {
        let nz = dz.len();
        let n = nx * ny * nz;
        let mut op = Op { nx, ny, nz, cx: vec![0; n], cy: vec![0; n], cz: vec![0; n], gx: vec![0; n], gy: vec![0; n], diag: vec![0; n], active: solid.iter().map(|s| !s).collect(), inv_diag: vec![], tcp: vec![], tinv: vec![] };
        for y in 0..ny { for x in 0..nx { for z in 0..nz {
            let i = op.idx(x, y, z);
            if !op.active[i] { continue }
            if x + 1 < nx && op.active[op.idx(x + 1, y, z)] { op.cx[i] = dz[z] }
            if y + 1 < ny && op.active[op.idx(x, y + 1, z)] { op.cy[i] = dz[z] }
            if z + 1 < nz && op.active[i + 1] { op.cz[i] = (dx as i128 * dx as i128 * 2 / (dz[z] + dz[z + 1]) as i128) as i64 }
            if open {
                // A/(d/2) = 2 dz toward the side, per open side the cell touches.
                if x == 0 { op.gx[i] += 2 * dz[z] }
                if x + 1 == nx { op.gx[i] += 2 * dz[z] }
                if ny > 1 && y == 0 { op.gy[i] += 2 * dz[z] }
                if ny > 1 && y + 1 == ny { op.gy[i] += 2 * dz[z] }
            }
        }}}
        op.finish();
        op
    }

    pub fn finish(&mut self) {
        let (nx, ny, nz) = (self.nx, self.ny, self.nz);
        let n = self.len();
        for y in 0..ny { for x in 0..nx { for z in 0..nz {
            let i = self.idx(x, y, z);
            if !self.active[i] { self.diag[i] = 0; continue }
            let mut d = self.cx[i] + self.cy[i] + self.cz[i] + self.gx[i] + self.gy[i];
            if x > 0 { d += self.cx[self.idx(x - 1, y, z)] }
            if y > 0 { d += self.cy[self.idx(x, y - 1, z)] }
            if z > 0 { d += self.cz[i - 1] }
            self.diag[i] = d;
        }}}
        self.inv_diag = self.diag.iter().map(|&d| if d > 0 { ((1i128 << SD) / d as i128) as i64 } else { 0 }).collect();
        // Thomas factors per column, integer.
        self.tcp = vec![0; n];
        self.tinv = vec![0; n];
        for col in 0..nx * ny {
            let b = col * nz;
            let mut cprev = 0i64;
            for z in 0..nz {
                let i = b + z;
                // The pivot w in Q16: an integer pivot alone loses up to
                // 1.6e-7 of ψ, tens of µg of residual per unit of diagonal.
                let w: i128 = if !self.active[i] || self.diag[i] == 0 { 1 << 16 } else {
                    let below = if z > 0 { (self.cz[i - 1] as i128 * cprev as i128) >> (SC - 16) } else { 0 };
                    ((self.diag[i] as i128) << 16) - below
                }.max(1);
                self.tinv[i] = ((1i128 << (ST + 16)) / w) as i64;
                cprev = ((self.cz[i] as i128) << (SC + 16)).checked_div(w).unwrap_or(0) as i64;
                self.tcp[i] = cprev;
            }
        }
    }

    /// The next coarser operator: `rx × ry` columns into one, all levels kept.
    pub fn coarsen(&self, rx: usize, ry: usize) -> Op {
        let (nx, ny, nz) = (self.nx.div_ceil(rx), self.ny.div_ceil(ry), self.nz);
        let n = nx * ny * nz;
        let mut c = Op { nx, ny, nz, cx: vec![0; n], cy: vec![0; n], cz: vec![0; n], gx: vec![0; n], gy: vec![0; n], diag: vec![0; n], active: vec![false; n], inv_diag: vec![], tcp: vec![], tinv: vec![] };
        let (mut sx, mut sy) = (vec![0i64; n], vec![0i64; n]);
        let (mut gxs, mut gys) = (vec![0i64; n], vec![0i64; n]);
        for y in 0..self.ny { for x in 0..self.nx { for z in 0..nz {
            let f = self.idx(x, y, z);
            let (cx_, cy_) = (x / rx, y / ry);
            let k = c.idx(cx_, cy_, z);
            if self.active[f] { c.active[k] = true }
            c.cz[k] += self.cz[f];
            gxs[k] += self.gx[f];
            gys[k] += self.gy[f];
            // An x face of the fine grid that is also a coarse face.
            if x + 1 < self.nx && (x + 1) % rx == 0 { sx[k] += self.cx[f] }
            if y + 1 < self.ny && (y + 1) % ry == 0 { sy[k] += self.cy[f] }
        }}}
        for k in 0..n {
            c.cx[k] = sx[k] / rx as i64;
            c.cy[k] = sy[k] / ry as i64;
            c.gx[k] = gxs[k] / rx as i64;
            c.gy[k] = gys[k] / ry as i64;
        }
        c.finish();
        c
    }

    /// r = b − Aψ, exact. Returns whether every |r_i| ≤ tol_z (an integer
    /// test, which decides convergence) and max |r_i| / tol_z (f64, for
    /// reports only).
    pub fn residual(&self, psi: &[i64], b: &[i64], r: &mut [i64], tol: Option<&[i64]>) -> (bool, f64) {
        let (nx, ny, nz) = (self.nx, self.ny, self.nz);
        let (sx, sy) = (nz, nx * nz);
        let mut worst = 0f64;
        let mut ok = true;
        for y in 0..ny { for x in 0..nx {
            let base = (y * nx + x) * nz;
            for z in 0..nz {
                let i = base + z;
                if !self.active[i] { r[i] = 0; continue }
                let mut a = self.diag[i] as i128 * psi[i] as i128;
                if x + 1 < nx { a -= self.cx[i] as i128 * psi[i + sx] as i128 }
                if x > 0 { a -= self.cx[i - sx] as i128 * psi[i - sx] as i128 }
                if y + 1 < ny { a -= self.cy[i] as i128 * psi[i + sy] as i128 }
                if y > 0 { a -= self.cy[i - sy] as i128 * psi[i - sy] as i128 }
                if z + 1 < nz { a -= self.cz[i] as i128 * psi[i + 1] as i128 }
                if z > 0 { a -= self.cz[i - 1] as i128 * psi[i - 1] as i128 }
                let v = b[i] as i128 - a;
                r[i] = v as i64;
                if let Some(t) = tol {
                    if v.unsigned_abs() > t[z].max(1) as u128 { ok = false }
                    let q = v.unsigned_abs() as f64 / t[z].max(1) as f64; if q > worst { worst = q }
                }
            }
        }}
        (ok, worst)
    }

    /// A·p (for PCG), exact.
    pub fn apply(&self, p: &[i64], out: &mut [i64]) {
        let zero = vec![0i64; p.len()];
        let _ = self.residual(p, &zero, out, None);
        for v in out.iter_mut() { *v = -*v }
    }

    #[inline]
    fn side_sum(&self, psi: &[i64], x: usize, y: usize, i: usize) -> i128 {
        let (sx, sy) = (self.nz, self.nx * self.nz);
        let mut s = 0i128;
        if x + 1 < self.nx { s += self.cx[i] as i128 * psi[i + sx] as i128 }
        if x > 0 { s += self.cx[i - sx] as i128 * psi[i - sx] as i128 }
        if y + 1 < self.ny { s += self.cy[i] as i128 * psi[i + sy] as i128 }
        if y > 0 { s += self.cy[i - sy] as i128 * psi[i - sy] as i128 }
        s
    }

    /// One red–black point SOR sweep (both colours). Returns whether every
    /// pre-update |r_i| ≤ tol_z (integer test) and the max ratio (report).
    pub fn sor_sweep(&self, psi: &mut [i64], b: &[i64], omega_q16: i64, tol: &[i64]) -> (bool, f64) {
        let (nx, ny, nz) = (self.nx, self.ny, self.nz);
        let mut worst = 0f64;
        let mut ok = true;
        for colour in 0..2 {
            for y in 0..ny { for x in 0..nx {
                let base = (y * nx + x) * nz;
                let z0 = (x + y + colour) % 2;
                let mut z = z0;
                while z < nz {
                    let i = base + z;
                    if self.active[i] {
                        let mut s = self.side_sum(psi, x, y, i);
                        if z + 1 < nz { s += self.cz[i] as i128 * psi[i + 1] as i128 }
                        if z > 0 { s += self.cz[i - 1] as i128 * psi[i - 1] as i128 }
                        let r = (b[i] as i128 + s - self.diag[i] as i128 * psi[i] as i128) as i64;
                        if r.unsigned_abs() > tol[z].max(1) as u64 { ok = false }
                        let q = r.unsigned_abs() as f64 / tol[z].max(1) as f64;
                        if q > worst { worst = q }
                        let d = mulshift(r, self.inv_diag[i], SD);
                        psi[i] += mulshift(d, omega_q16, 16);
                    }
                    z += 2;
                }
            }}
        }
        (ok, worst)
    }

    /// Solve column (x, y) exactly along z with its side neighbours fixed;
    /// relax toward it by ω. Returns max pre-update |r| / tol over the column.
    #[inline]
    pub fn line(&self, psi: &mut [i64], b: &[i64], x: usize, y: usize, omega_q16: i64, tol: Option<&[i64]>, dp: &mut [i64]) -> (bool, f64) {
        let nz = self.nz;
        let base = (y * self.nx + x) * nz;
        let mut worst = 0f64;
        let mut ok = true;
        // Forward: d'_k = (d_k + cz_{k-1} d'_{k-1}) / w_k.
        let mut prev = 0i64;
        for z in 0..nz {
            let i = base + z;
            if !self.active[i] { dp[z] = 0; prev = 0; continue }
            let s = self.side_sum(psi, x, y, i);
            if let Some(t) = tol {
                let mut a = s + b[i] as i128 - self.diag[i] as i128 * psi[i] as i128;
                if z + 1 < nz { a += self.cz[i] as i128 * psi[i + 1] as i128 }
                if z > 0 { a += self.cz[i - 1] as i128 * psi[i - 1] as i128 }
                if a.unsigned_abs() > t[z].max(1) as u128 { ok = false }
                let q = a.unsigned_abs() as f64 / t[z].max(1) as f64;
                if q > worst { worst = q }
            }
            let mut d = b[i] as i128 + s;
            if z > 0 { d += self.cz[i - 1] as i128 * prev as i128 }
            prev = ((d * self.tinv[i] as i128 + (1i128 << (ST - 1))) >> ST) as i64;
            dp[z] = prev;
        }
        // Back: ψ_k = d'_k + c'_k ψ_{k+1}.
        let mut next = 0i64;
        for z in (0..nz).rev() {
            let i = base + z;
            if !self.active[i] { next = 0; continue }
            let v = dp[z] + mulshift(self.tcp[i], next, SC);
            next = v;
            if omega_q16 == 65536 { psi[i] = v } else { psi[i] += mulshift(v - psi[i], omega_q16, 16) }
        }
        // The relaxed values feed the next column; `next` chain used the
        // unrelaxed line solution, as line SOR does.
        (ok, worst)
    }

    /// One red–black line sweep; `reverse` runs black then red (for a
    /// symmetric smoother).
    pub fn line_sweep(&self, psi: &mut [i64], b: &[i64], omega_q16: i64, tol: Option<&[i64]>, reverse: bool, dp: &mut [i64]) -> (bool, f64) {
        let mut worst = 0f64;
        let mut ok = true;
        for c in 0..2 {
            let colour = if reverse { 1 - c } else { c };
            for y in 0..self.ny { for x in 0..self.nx {
                if (x + y) % 2 != colour { continue }
                let (o, w) = self.line(psi, b, x, y, omega_q16, tol, dp);
                ok &= o;
                if w > worst { worst = w }
            }}
        }
        (ok, worst)
    }
}

/// Multigrid hierarchy with its work arrays.
pub struct Mg {
    pub levels: Vec<Op>,
    ratios: Vec<(usize, usize)>,
    psi: Vec<Vec<i64>>,
    rhs: Vec<Vec<i64>>,
    res: Vec<Vec<i64>>,
    dp: Vec<i64>,
    open: bool,
    pub coarse_sweeps: u32,
}

impl Mg {
    pub fn new(fine: Op, open: bool) -> Mg {
        let mut levels = vec![fine];
        let mut ratios = vec![];
        loop {
            let l = levels.last().unwrap();
            let rx = if l.nx >= 3 { 2 } else { 1 };
            let ry = if l.ny >= 3 { 2 } else { 1 };
            if rx == 1 && ry == 1 { break }
            let c = l.coarsen(rx, ry);
            ratios.push((rx, ry));
            levels.push(c);
        }
        let nz = levels[0].nz;
        let coarse = levels.last().unwrap();
        let coarse_sweeps = (4 * coarse.nx.max(coarse.ny) + 8) as u32;
        Mg {
            psi: levels.iter().map(|l| vec![0; l.len()]).collect(),
            rhs: levels.iter().map(|l| vec![0; l.len()]).collect(),
            res: levels.iter().map(|l| vec![0; l.len()]).collect(),
            levels, ratios, dp: vec![0; nz], open, coarse_sweeps,
        }
    }

    pub fn describe(&self) -> String {
        self.levels.iter().map(|l| format!("{}×{}", l.nx, l.ny)).collect::<Vec<_>>().join(" → ") + &format!(" (×{} levels; coarsest {} line sweeps)", self.levels[0].nz, self.coarse_sweeps)
    }

    /// One V-cycle on level `l`, solving for `psi[l]` with `rhs[l]`.
    fn vcycle(&mut self, l: usize, pre: u32, post: u32) {
        let last = self.levels.len() - 1;
        if l == last {
            // Symmetric line SOR pairs (red, black, black, red).
            let w = if self.levels[l].nx * self.levels[l].ny > 4 { 98_304 } else { 65_536 }; // ω 1.5
            for _ in 0..self.coarse_sweeps / 2 {
                self.levels[l].line_sweep(&mut self.psi[l], &self.rhs[l], w, None, false, &mut self.dp);
                self.levels[l].line_sweep(&mut self.psi[l], &self.rhs[l], w, None, true, &mut self.dp);
            }
            return;
        }
        for _ in 0..pre { self.levels[l].line_sweep(&mut self.psi[l], &self.rhs[l], 65_536, None, false, &mut self.dp); }
        self.levels[l].residual(&self.psi[l], &self.rhs[l], &mut self.res[l], None);
        self.restrict(l);
        self.psi[l + 1].iter_mut().for_each(|v| *v = 0);
        self.vcycle(l + 1, pre, post);
        self.prolong_add(l);
        for _ in 0..post { self.levels[l].line_sweep(&mut self.psi[l], &self.rhs[l], 65_536, None, true, &mut self.dp); }
    }

    fn restrict(&mut self, l: usize) {
        let (rx, ry) = self.ratios[l];
        let (f, c) = (&self.levels[l], &self.levels[l + 1]);
        let rc = &mut self.rhs[l + 1];
        rc.iter_mut().for_each(|v| *v = 0);
        for y in 0..f.ny { for x in 0..f.nx {
            let fb = f.idx(x, y, 0);
            let cb = c.idx(x / rx, y / ry, 0);
            for z in 0..f.nz { rc[cb + z] += self.res[l][fb + z] }
        }}
    }

    fn prolong_add(&mut self, l: usize) {
        let (rx, ry) = self.ratios[l];
        let (f, c) = (&self.levels[l], &self.levels[l + 1]);
        let (lo, hi) = self.psi.split_at_mut(l + 1);
        let pc = &hi[0];
        let pf = &mut lo[l];
        let open = self.open;
        // Value of coarse neighbour (X+dx, Y+dy) for interpolation: reflect
        // at a closed side or a solid cell, odd-reflect at an open side.
        let nb = |own: i64, xx: isize, yy: isize, z: usize| -> i64 {
            if xx < 0 || yy < 0 || xx >= c.nx as isize || yy >= c.ny as isize { return if open { -own } else { own } }
            let k = c.idx(xx as usize, yy as usize, z);
            if c.active[k] { pc[k] } else { own }
        };
        for y in 0..f.ny { for x in 0..f.nx {
            let (cx_, cy_) = (x / rx, y / ry);
            let ddx: isize = if rx == 2 { if x % 2 == 0 { -1 } else { 1 } } else { 0 };
            let ddy: isize = if ry == 2 { if y % 2 == 0 { -1 } else { 1 } } else { 0 };
            for z in 0..f.nz {
                let i = f.idx(x, y, z);
                if !f.active[i] { continue }
                let a = pc[c.idx(cx_, cy_, z)];
                let v = match (ddx != 0, ddy != 0) {
                    (true, true) => {
                        let bx = nb(a, cx_ as isize + ddx, cy_ as isize, z);
                        let by = nb(a, cx_ as isize, cy_ as isize + ddy, z);
                        let bd = nb(a, cx_ as isize + ddx, cy_ as isize + ddy, z);
                        (9 * a as i128 + 3 * bx as i128 + 3 * by as i128 + bd as i128 + 8) >> 4
                    }
                    (true, false) => (3 * a as i128 + nb(a, cx_ as isize + ddx, cy_ as isize, z) as i128 + 2) >> 2,
                    (false, true) => (3 * a as i128 + nb(a, cx_ as isize, cy_ as isize + ddy, z) as i128 + 2) >> 2,
                    _ => a as i128,
                };
                pf[i] += v as i64;
            }
        }}
    }

    /// z = M r: one V-cycle from zero.
    pub fn precondition(&mut self, r: &[i64], z: &mut [i64], pre: u32, post: u32) {
        self.rhs[0].copy_from_slice(r);
        self.psi[0].iter_mut().for_each(|v| *v = 0);
        self.vcycle(0, pre, post);
        z.copy_from_slice(&self.psi[0]);
    }
}

/// A ratio n/d as a mantissa q and a shift s: n/d ≈ q · 2^-s, s = 40.
fn ratio(n: i128, d: i128) -> (i128, u32) {
    if d == 0 || n == 0 { return (0, 0) }
    let room = n.unsigned_abs().leading_zeros().saturating_sub(2).min(40);
    let k = 40 - room;
    let den = d >> k;
    // d is tiny beside n: the quotient itself fits, with no fraction needed.
    if den == 0 { return (n / d, 0) }
    ((n << room) / den, 40)
}

/// Solve Aψ = b in place to `|r_i| ≤ tol_z`. `max_iters` caps the work.
pub fn solve(op: &Op, mg: Option<&mut Mg>, solver: Solver, psi: &mut [i64], b: &[i64], tol: &[i64], max_iters: u32) -> SolveStats {
    let n = op.len();
    let mut r = vec![0i64; n];
    let mut dp = vec![0i64; op.nz];
    let mut st = SolveStats::default();
    match solver {
        Solver::Sor { omega_q16 } | Solver::LineSor { omega_q16 } => {
            let line = matches!(solver, Solver::LineSor { .. });
            loop {
                let (ok0, w0) = op.residual(psi, b, &mut r, Some(tol));
                st.worst = w0;
                if ok0 { st.converged = true; break }
                if st.iters >= max_iters { break }
                loop {
                    let (ok, _) = if line { op.line_sweep(psi, b, omega_q16, Some(tol), false, &mut dp) } else { op.sor_sweep(psi, b, omega_q16, tol) };
                    st.iters += 1;
                    if ok || st.iters >= max_iters { break }
                }
            }
        }
        Solver::Mg { pre, post } => {
            let mg = mg.expect("multigrid hierarchy");
            mg.rhs[0].copy_from_slice(b);
            mg.psi[0].copy_from_slice(psi);
            loop {
                let (ok, w) = op.residual(&mg.psi[0], b, &mut r, Some(tol));
                st.worst = w;
                if ok { st.converged = true; break }
                if st.iters >= max_iters { break }
                mg.vcycle(0, pre, post);
                st.iters += 1;
            }
            psi.copy_from_slice(&mg.psi[0]);
        }
        Solver::Pcg => {
            let mg = mg.expect("multigrid hierarchy");
            let mut z = vec![0i64; n];
            let mut p = vec![0i64; n];
            let mut q = vec![0i64; n];
            let mut zold = vec![0i64; n];
            let (ok, w) = op.residual(psi, b, &mut r, Some(tol));
            st.worst = w;
            if ok { st.converged = true; return st }
            mg.precondition(&r, &mut z, 1, 1);
            p.copy_from_slice(&z);
            let mut rho: i128 = r.iter().zip(&z).map(|(&a, &b)| a as i128 * b as i128).sum();
            loop {
                if st.iters >= max_iters { break }
                op.apply(&p, &mut q);
                let pq: i128 = p.iter().zip(&q).map(|(&a, &b)| a as i128 * b as i128).sum();
                if pq <= 0 || rho == 0 { break }
                let (am, ash) = ratio(rho, pq);
                for i in 0..n {
                    psi[i] += ((am * p[i] as i128 + if ash > 0 { 1i128 << (ash - 1) } else { 0 }) >> ash) as i64;
                }
                st.iters += 1;
                // True residual (exact), so integer rounding never drifts it.
                let (ok, w) = op.residual(psi, b, &mut r, Some(tol));
                st.worst = w;
                if ok { st.converged = true; break }
                zold.copy_from_slice(&z);
                mg.precondition(&r, &mut z, 1, 1);
                // Flexible (Polak–Ribière) β: the V-cycle is not exactly
                // symmetric (bilinear prolongation, summed restriction).
                let rho_new: i128 = r.iter().zip(&z).map(|(&a, &b)| a as i128 * b as i128).sum();
                let rz_old: i128 = r.iter().zip(&zold).map(|(&a, &b)| a as i128 * b as i128).sum();
                let (bm, bsh) = ratio(rho_new - rz_old, rho);
                for i in 0..n {
                    p[i] = z[i] + ((bm * p[i] as i128 + if bsh > 0 { 1i128 << (bsh - 1) } else { 0 }) >> bsh) as i64;
                }
                rho = rho_new;
            }
        }
    }
    st
}

// Checkpoints (WO14): every field, read-only (`crate::ck`).
crate::ck_fields!(Op { nx, ny, nz, cx, cy, cz, gx, gy, diag, active, inv_diag, tcp, tinv });
crate::ck_fields!(Mg { levels, ratios, psi, rhs, res, dp, open, coarse_sweeps });
