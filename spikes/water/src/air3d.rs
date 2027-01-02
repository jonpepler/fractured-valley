//! Work order 7: buoyant (anelastic) air on brief 17's coarse levels, the
//! minimum that exercises the pressure solve (`crate::press3d`) with real
//! right-hand sides. Not the 3-D shower: no microphysics, radiation or
//! boundary weather beyond a fixed inflow profile.
//!
//! **Grid.** `nx × ny` square columns `dx` wide over `nz` stretched levels;
//! velocities on faces (Arakawa C), mm/s. Cells may be solid (terrain).
//!
//! **State per cell (integers):**
//! - `m`: dry air, µg. Moved only by integer face fluxes, so its book is
//!   exact whatever the pressure solve did. An i64, so at most 9.2 million
//!   tonnes a cell: a box of cells 4,096 m wide is within it, one of 4,915 m
//!   isn't, and its sums overflow.
//! - `e`: energy relative to one constant reference, `m·(c_p·T + g·z) −
//!   m·s₀` with `s₀ = c_p·θ₀`, µJ. Because `s₀` is a single constant and the
//!   air is booked exactly, `e`'s book is exact too. It is an i128: i64 holds
//!   a 409.6 m cell's (the absolute energy not even that: brief 17 D6), but not
//!   a high cell's 1,638.4 m wide or more, 2.5·10¹⁹ µJ (WO31 bug 106). For a dry
//!   adiabatic parcel `c_p·T + g·z` is conserved, so `e` is advected as is.
//! - `q`: water vapour, µg, a passive tracer here (books exact).
//!
//! **Each step, in this order:**
//! 1. θ′ per cell from `e/m` against the base state at its level.
//! 2. Predictor: `u* = u − (u·∇)u·dt` (advective form; second-order
//!    limited upwind by default, first-order upwind with `mom2` off) plus
//!    buoyancy `g·θ′/θ₀` on vertical faces; with open sides, u, v, w are
//!    then relaxed toward the boundary state near the edges (`relax_cols`).
//! 3. Face mass fluxes `F* = ρ₀·A·u*·dt` (µg, integer).
//! 4. Projection (anelastic, ∇·(ρ₀u) = 0): solve `Aψ = b` where `b` is the
//!    net outflow each cell still needs: half its air surplus over the base
//!    state (so mass left unbalanced by a loose solve is drawn back next
//!    step, as fv-core's flow does) minus what `F*` already takes.
//! 5. `F = F* + c·Δψ` on each face; a per-cell limiter scales a donor's
//!    outflows so it never sends more air than it holds.
//! 6. Flux-form donor-cell transport of `m`, `e`, `q` (each face one
//!    integer of each); inflow at open sides brings the base profile and is
//!    booked, outflow is booked.
//! 7. Face velocities from the final fluxes.

use crate::press3d::{solve, Mg, Op, SolveStats, Solver};
use std::time::Instant;

pub const CP: i64 = 1_004;
pub const RD: f64 = 287.0;
pub const G_MM: i64 = 9_810;
/// Reference potential temperature, mK.
pub const THETA0: i64 = 300_000;

/// A step's face mass fluxes (µg over the step) and the buoyancy θ′ (mK)
/// they were predicted with.
pub struct Faces {
    pub fu: Vec<i64>,
    pub fv: Vec<i64>,
    pub fw: Vec<i64>,
    pub th: Vec<i64>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Books {
    pub m_in: i128,
    pub m_out: i128,
    pub e_in: i128,
    pub e_out: i128,
    pub q_in: i128,
    pub q_out: i128,
    /// Buoyancy's work on the air, moved out of `e` into motion, µJ (the
    /// energy book is Σe + `work`; the motion's own energy is not tracked).
    pub work: i128,
}

pub struct Air {
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    /// Column width, mm.
    pub dx: i64,
    /// Level depths and centre heights, mm.
    pub dz: Vec<i64>,
    pub zc: Vec<i64>,
    pub open: bool,
    pub solid: Vec<bool>,
    pub op: Op,
    pub mg: Mg,
    pub m: Vec<i64>,
    pub m0: Vec<i64>,
    pub e: Vec<i128>,
    pub q: Vec<i64>,
    /// Cloud and precipitation (rain or snow), µg; carried like `q`.
    pub qc: Vec<i64>,
    pub qr: Vec<i64>,
    /// Face velocities, mm/s: u on (nx+1)·ny·nz x-faces, v on nx·(ny+1)·nz,
    /// w on nx·ny·(nz+1) (index z = face under cell z).
    pub u: Vec<i64>,
    pub v: Vec<i64>,
    pub w: Vec<i64>,
    pub psi: Vec<i64>,
    /// Flux per (mm/s · ms) through a side face at level z, and through the
    /// face above level z: ρ₀·A·10³ (µg).
    kx: Vec<i64>,
    kz: Vec<i64>,
    /// c_p·π per level, mJ/(kg·K); base state's e/m per level, mJ/kg.
    pub cpi: Vec<i64>,
    pub abase: Vec<i64>,
    /// Inflow vapour, parts per 10⁹ of air, per level.
    pub qbase: Vec<i64>,
    /// Inflow wind at open sides, mm/s along x, per level.
    pub wind: Vec<i64>,
    pub books: Books,
    /// Per-level tolerance on |r| (µg) for the solve.
    pub tol: Vec<i64>,
    /// Tolerance as parts per 10⁹ of a cell's air per step.
    pub tol_ppb: i64,
    pub solver: Solver,
    pub warm: bool,
    pub max_iters: u32,
    pub last: SolveStats,
    pub ns_solve: u128,
    pub ns_total: u128,
    pub iters_total: u64,
    pub steps: u64,
    /// Largest |r| left by a solve, as a share of the cell's air (ppm).
    pub worst_ppm: f64,
    /// When set, each step's system is kept: (b, ψ it started from, ψ after).
    pub keep: bool,
    /// Energy by a limited second-order flux (MUSCL, MC limiter) instead of donor cell.
    pub second_order: bool,
    pub systems: Vec<(Vec<i64>, Vec<i64>, Vec<i64>)>,
    /// Moisture physics (`crate::moist3d`), run after transport each step;
    /// when set, buoyancy is the moist one (virtual θ and condensate loading).
    pub moist: Option<Box<crate::moist3d::Moist>>,
    /// Moist convection (`crate::conv3d`, WO10), run after transport and
    /// before the microphysics, when set (409.6 m and coarser).
    pub conv: Option<Box<crate::conv3d::Conv>>,
    /// Sub-grid mixing and surface drag (`crate::mix3d`, WO10), run at the
    /// end of the step, when set.
    pub mix: Option<Box<crate::mix3d::Mix>>,
    /// Per face component (u, v, w): the face touches a solid cell. Derived
    /// from `solid` at the start of each `predict` (scratch).
    fblk: [Vec<bool>; 3],
    /// Momentum advection: limited second order (see `adv2`) when set
    /// (the default), WO7's first-order upwind when not.
    pub mom2: bool,
    pub mom_limiter: Limiter,
    /// Open sides: width of the relaxation zone, columns (0: none), and the
    /// relaxation time at the edge, ms (see `relax`).
    pub relax_cols: usize,
    pub relax_tau_ms: i64,
    /// The state open sides are relaxed toward; `None`: u = `wind`, v = 0.
    pub bound: Option<Bound>,
}

/// What lies beyond the open sides, per level: the hook that seeded
/// boundary weather (decision 17.5, D5 B) will drive. u, v in mm/s; θ′ in
/// mK; vapour in parts per 10⁹ of air. Only u and v are used so far
/// (momentum relaxation books nothing); `th` and `q` are carried for the
/// boundary weather, which must book what relaxing them adds or removes.
#[derive(Clone, Debug, Default)]
pub struct Bound {
    pub u: Vec<i64>,
    pub v: Vec<i64>,
    pub th: Vec<i64>,
    pub q: Vec<i64>,
}

/// Slope limiter for the momentum advection, of two one-sided differences
/// (both TVD, Sweby 1984). `Superbee` (Roe 1985), the default, sits on the
/// upper edge of the TVD region and keeps the bubble's peaks best (it
/// passes WO9's gate on w max and θ′max at 102.4 and 51.2 m; MC leaves
/// θ′max at 51.2 m 3 mK under first order's); `Mc` (monotonised central,
/// van Leer 1977, as the energy's MUSCL) is smoother and squares off less.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limiter { Mc, Superbee }

impl Limiter {
    #[inline]
    fn of(self, a: i128, b: i128) -> i128 {
        if a == 0 || b == 0 || (a > 0) != (b > 0) { return 0 }
        let (x, y) = (a.abs(), b.abs());
        let m = match self {
            Limiter::Mc => (2 * x).min(2 * y).min((x + y) / 2),
            Limiter::Superbee => (2 * x).min(y).max(x.min(2 * y)),
        };
        if a > 0 { m } else { -m }
    }
}

/// One direction of the momentum predictor's advection, `a·∂φ/∂s·dt`
/// (mm/s), second order and limited.
///
/// Advective form, kept from WO7 (the predictor needs a tendency at each
/// face, and the projection that follows removes divergence anyway): the
/// derivative is the difference of φ at the two midpoints around the point,
/// each reconstructed from its upwind point with a limited slope
/// weighted by (1 − c)/2, c the local Courant number. This is Fromm's /
/// Lax–Wendroff's second-order upwind scheme with a flux limiter
/// (`Limiter`), the reconstruction the energy's MUSCL flux uses, so it is TVD in 1-D
/// for c ≤ 1 with the forward step, and reduces to first-order upwind where
/// the limiter acts. Flux form on the staggered grid would need mass fluxes
/// at the momentum faces; here it would add no book (momentum is not
/// booked) and the change stays inside the predictor.
///
/// `p`: φ at the points −2…2 along s (2 is the face being predicted);
/// `k`: 0 = not a usable value (outside, or a blocked tangential neighbour:
/// `p` then holds what first-order upwind uses), 1 = a boundary value (a
/// wall's or edge's normal velocity: used in slopes, has none itself), 2 =
/// interior. `h`: distances between consecutive points, mm (non-uniform on
/// stretched levels: the slopes are rescaled to the next interval and the
/// difference is over the midpoints' spacing). Where a slope can't be
/// formed it is zero: first order there.
fn adv2(lim: Limiter, a: i64, dt: i64, p: [i64; 5], k: [u8; 5], h: [i64; 4]) -> i128 {
    // The same integers in i64 when nothing overflows (checked), else in
    // i128: either way the result is the same exact quotient.
    adv2_narrow(lim, a, dt, p, k, h).map(|v| v as i128).unwrap_or_else(|| adv2_wide(lim, a, dt, p, k, h))
}

fn adv2_narrow(lim: Limiter, a: i64, dt: i64, p: [i64; 5], k: [u8; 5], h: [i64; 4]) -> Option<i64> {
    if a == 0 { return Some(0) }
    let (a, p, k, h) = if a > 0 { (a, p, k, h) } else {
        (a.checked_neg()?, [p[4], p[3], p[2], p[1], p[0]], [k[4], k[3], k[2], k[1], k[0]], [h[3], h[2], h[1], h[0]])
    };
    const Q: i64 = 1024;
    let slope = |m: i64, c: i64, n: i64, hm: i64, hp: i64| -> Option<i64> {
        let b = if hm == hp { c.checked_sub(m)? } else { c.checked_sub(m)?.checked_mul(hp)? / hm };
        let v = lim.of(n.checked_sub(c)? as i128, b as i128);
        i64::try_from(v).ok()
    };
    let ad = a.checked_mul(dt)?;
    let lw = |s: i64, h: i64| -> Option<i64> { let hh = 1000i64.checked_mul(h)?; Some(s.checked_mul(Q)?.checked_mul((hh - ad).max(0))? / (2 * hh)) };
    let fp = p[2].checked_mul(Q)?.checked_add(if k[1] >= 1 && k[3] >= 1 { lw(slope(p[1], p[2], p[3], h[1], h[2])?, h[2])? } else { 0 })?;
    let fm = p[1].checked_mul(Q)?.checked_add(if k[1] == 2 && k[0] >= 1 { lw(slope(p[0], p[1], p[2], h[0], h[1])?, h[1])? } else { 0 })?;
    let num = ad.checked_mul(fp.checked_sub(fm)?)?.checked_mul(2)?;
    Some(num / 1000i64.checked_mul(Q)?.checked_mul(h[1] + h[2])?)
}

fn adv2_wide(lim: Limiter, a: i64, dt: i64, p: [i64; 5], k: [u8; 5], h: [i64; 4]) -> i128 {
    if a == 0 { return 0 }
    let (a, p, k, h) = if a > 0 { (a, p, k, h) } else {
        (-a, [p[4], p[3], p[2], p[1], p[0]], [k[4], k[3], k[2], k[1], k[0]], [h[3], h[2], h[1], h[0]])
    };
    const Q: i128 = 1024;
    let (a, dt) = (a as i128, dt as i128);
    let slope = |m: i64, c: i64, n: i64, hm: i64, hp: i64| lim.of((n - c) as i128, if hm == hp { (c - m) as i128 } else { (c - m) as i128 * hp as i128 / hm as i128 });
    let lw = |s: i128, h: i64| { let hh = 1000 * h as i128; s * Q * (hh - a * dt).max(0) / (2 * hh) };
    let fp = p[2] as i128 * Q + if k[1] >= 1 && k[3] >= 1 { lw(slope(p[1], p[2], p[3], h[1], h[2]), h[2]) } else { 0 };
    let fm = p[1] as i128 * Q + if k[1] == 2 && k[0] >= 1 { lw(slope(p[0], p[1], p[2], h[0], h[1]), h[1]) } else { 0 };
    a * dt * (fp - fm) * 2 / (1000 * Q * (h[1] + h[2]) as i128)
}

/// `v·amt/of`, rounded toward zero: the share of a cell's energy `v` that `amt` µg of its `of` µg
/// of air carry. In two parts, as a wide cell's energy times its air is past 128 bits.
#[inline]
pub fn part(v: i128, amt: i64, of: i64) -> i128 { let of = of as i128; v / of * amt as i128 + v % of * amt as i128 / of }

/// 24 levels to ~10 km: 120 m at the ground, ×1.1 a level, at most 800 m.
pub fn stretched_levels() -> Vec<i64> {
    (0..24).map(|k| ((120_000.0 * 1.1f64.powi(k)).round() as i64).min(800_000)).collect()
}

impl Air {
    /// Still air over the base state: θ̄(z) = θ₀ + `lapse_mk_per_km`·z
    /// (0: neutral), hydrostatic, p = 1000 hPa at z = 0.
    pub fn new(nx: usize, ny: usize, dx: i64, dz: Vec<i64>, solid: Vec<bool>, open: bool, lapse_mk_per_km: i64, solver: Solver, tol_ppb: i64) -> Air {
        let th = move |z_mm: f64| (THETA0 as f64 + lapse_mk_per_km as f64 * z_mm / 1e6) / 1000.0;
        Air::new_sounding(nx, ny, dx, dz, solid, open, &th, solver, tol_ppb)
    }

    /// Still air over a base state with potential temperature `theta(z)`
    /// (z in mm, θ in K), hydrostatic, p = 1000 hPa at z = 0.
    pub fn new_sounding(nx: usize, ny: usize, dx: i64, dz: Vec<i64>, solid: Vec<bool>, open: bool, theta: &dyn Fn(f64) -> f64, solver: Solver, tol_ppb: i64) -> Air {
        let nz = dz.len();
        let n = nx * ny * nz;
        let mut zc = vec![0i64; nz];
        let mut top = 0i64;
        for k in 0..nz { zc[k] = top + dz[k] / 2; top += dz[k] }
        // Base state, set up once in f64 (in the engine: baked constants).
        let cp = CP as f64;
        let pi_at = |z_mm: f64| { // integrate dπ/dz = −g/(c_p θ̄)
            let steps = 400;
            let h = z_mm / 1000.0 / steps as f64;
            let mut pi = 1.0;
            for s in 0..steps { let zm = (s as f64 + 0.5) * h; pi -= 9.81 / (cp * theta(zm * 1000.0)) * h }
            pi
        };
        let rho_at = |z_mm: f64| { let pi = pi_at(z_mm); 1e5 * pi.powf(cp / RD) / (RD * theta(z_mm) * pi) };
        let dxm = dx as f64 / 1000.0;
        let mut kx = vec![0i64; nz];
        let mut kz = vec![0i64; nz];
        let mut cpi = vec![0i64; nz];
        let mut abase = vec![0i64; nz];
        let mut m0z = vec![0i64; nz];
        for k in 0..nz {
            let z = zc[k] as f64;
            let rho = rho_at(z);
            m0z[k] = (rho * dxm * dxm * dz[k] as f64 / 1000.0 * 1e9).round() as i64;
            kx[k] = (rho * dxm * dz[k] as f64 / 1000.0 * 1e3).round() as i64;
            if k + 1 < nz { kz[k] = (rho_at((zc[k] + dz[k] / 2) as f64) * dxm * dxm * 1e3).round() as i64 }
            let pi = pi_at(z);
            cpi[k] = (cp * pi * 1000.0).round() as i64;
            // e/m of the base state: c_p θ̄ π + g z − c_p θ₀, mJ/kg.
            abase[k] = ((cp * theta(z) * pi + 9.81 * z / 1000.0 - cp * THETA0 as f64 / 1000.0) * 1000.0).round() as i64;
        }
        let mut m = vec![0i64; n];
        let mut e = vec![0i128; n];
        for c in 0..nx * ny { for k in 0..nz {
            let i = c * nz + k;
            if solid[i] { continue }
            m[i] = m0z[k];
            e[i] = m0z[k] as i128 * abase[k] as i128 / 1_000_000;
        }}
        let op = Op::build(nx, ny, dx, &dz, &solid, open);
        let mg = Mg::new(op.clone(), open);
        let tol = m0z.iter().map(|&mz| (mz as i128 * tol_ppb as i128 / 1_000_000_000).max(1) as i64).collect();
                Air {
            nx, ny, nz, dx, dz, zc, open, solid, op, mg,
            m0: m.clone(), m, e, q: vec![0; n], qc: vec![0; n], qr: vec![0; n],
            u: vec![0; (nx + 1) * ny * nz], v: vec![0; nx * (ny + 1) * nz], w: vec![0; nx * ny * (nz + 1)],
            psi: vec![0; n], kx, kz, cpi, abase, qbase: vec![0; nz], wind: vec![0; nz],
            books: Books::default(), tol, tol_ppb, solver, warm: true, max_iters: 200_000,
            last: SolveStats::default(), ns_solve: 0, ns_total: 0, iters_total: 0, steps: 0, worst_ppm: 0.0, keep: false, systems: vec![], second_order: true, moist: None, conv: None, mix: None,
            mom2: true, mom_limiter: Limiter::Superbee, relax_cols: 4, relax_tau_ms: 60_000, bound: None, fblk: [vec![], vec![], vec![]],
        }
    }

    pub fn set_tol_ppb(&mut self, ppb: i64) {
        self.tol_ppb = ppb;
        for k in 0..self.nz { self.tol[k] = (self.m0z(k) as i128 * ppb as i128 / 1_000_000_000).max(1) as i64 }
    }
    fn m0z(&self, k: usize) -> i64 { (0..self.nx * self.ny).map(|c| self.m0[c * self.nz + k]).max().unwrap_or(1) }

    #[inline] pub fn ci(&self, x: usize, y: usize, z: usize) -> usize { (y * self.nx + x) * self.nz + z }
    #[inline] pub fn ui(&self, x: usize, y: usize, z: usize) -> usize { (y * (self.nx + 1) + x) * self.nz + z }
    #[inline] pub fn vi(&self, x: usize, y: usize, z: usize) -> usize { (y * self.nx + x) * self.nz + z }
    #[inline] pub fn wi(&self, x: usize, y: usize, z: usize) -> usize { (y * self.nx + x) * (self.nz + 1) + z }

    /// θ′ of a cell against the base state at its level, mK.
    pub fn theta_mk(&self, i: usize) -> i64 {
        if self.m[i] == 0 { return 0 }
        let k = i % self.nz;
        let s = (self.e[i] * 1_000_000 / self.m[i] as i128) as i64; // mJ/kg
        ((s - self.abase[k]) as i128 * 1000 / self.cpi[k] as i128) as i64
    }

    /// Adds θ′ (mK) to a cell at constant air mass.
    pub fn add_theta(&mut self, i: usize, th_mk: i64) {
        let k = i % self.nz;
        self.e[i] += self.m[i] as i128 * (th_mk as i128 * self.cpi[k] as i128 / 1000) / 1_000_000;
    }

    pub fn total(&self) -> (i128, i128, i128) {
        (self.m.iter().map(|&v| v as i128).sum(), self.e.iter().sum(), self.q.iter().chain(&self.qc).chain(&self.qr).map(|&v| v as i128).sum())
    }

    /// The step allowed by the integer state: Courant ≤ 0.7, at most `dt_max`.
    pub fn max_dt(&self, dt_max: i64) -> i64 {
        let mut rate = 0i64; // 10⁻⁹ /s
        for y in 0..self.ny { for x in 0..self.nx { for z in 0..self.nz {
            let ux = self.u[self.ui(x, y, z)].abs().max(self.u[self.ui(x + 1, y, z)].abs());
            let vy = self.v[self.vi(x, y, z)].abs().max(self.v[self.vi(x, y + 1, z)].abs());
            let wz = self.w[self.wi(x, y, z)].abs().max(self.w[self.wi(x, y, z + 1)].abs());
            let r = (ux + vy) * 1_000_000_000 / self.dx + wz * 1_000_000_000 / self.dz[z];
            rate = rate.max(r);
        }}}
        if rate == 0 { return dt_max }
        (700_000_000_000 / rate / 100 * 100).clamp(100, dt_max)
    }

    /// One step of `dt` ms: the phases below in order. A nested or
    /// coupled driver may call the phases itself.
    pub fn step(&mut self, dt: i64) {
        let t0 = Instant::now();
        let mut f = self.predict(dt);
        let b = self.rhs(&f);
        self.solve_psi(&b);
        self.correct(&mut f);
        self.limit(&mut f);
        self.transport(&f, dt);
        if let Some(mut mo) = self.moist.take() {
            if let Some(mut cv) = self.conv.take() { cv.run(self, &mo, dt, None); self.conv = Some(cv) }
            mo.micro(self, dt);
            self.moist = Some(mo);
        }
        if let Some(mut mx) = self.mix.take() { mx.run(self, &f.th, dt, None); self.mix = Some(mx) }
        self.steps += 1;
        self.ns_total += t0.elapsed().as_nanos();
    }

    /// θ′ used for buoyancy per cell, mK (0 in solid cells).
    pub fn buoyancy_mk(&self) -> Vec<i64> {
        if let Some(mo) = &self.moist { return mo.buoyancy_mk(self) }
        (0..self.m.len()).map(|i| if self.solid[i] { 0 } else { self.theta_mk(i) }).collect()
    }

    /// Phases 1–3: buoyancy, the momentum predictor, and the predicted face
    /// mass fluxes over `dt`.
    pub fn predict(&mut self, dt: i64) -> Faces {
        let (nx, ny, nz) = (self.nx, self.ny, self.nz);
        let _n = nx * ny * nz;
        let th = self.buoyancy_mk();
        self.fblk_update();
        // ---- 2. predictor ----
        let mut us = self.u.clone();
        let mut vs = self.v.clone();
        let mut ws = self.w.clone();
        let adv = |a: i64, diff: i64, dist: i64| -> i128 { a as i128 * diff as i128 * dt as i128 / (dist as i128 * 1000) };
        for y in 0..ny { for x in 0..=nx { for z in 0..nz {
            let f = self.ui(x, y, z);
            let blocked = (x > 0 && self.solid[self.ci(x - 1, y, z)]) || (x < nx && self.solid[self.ci(x, y, z)]);
            if blocked { us[f] = 0; continue }
            if x == 0 || x == nx { us[f] = if self.open { self.bound.as_ref().map_or(self.wind[z], |b| b.u[z]) } else { 0 }; continue }
            let u0 = self.u[f];
            let vb = (self.v[self.vi(x - 1, y, z)] + self.v[self.vi(x - 1, y + 1, z)] + self.v[self.vi(x, y, z)] + self.v[self.vi(x, y + 1, z)]) / 4;
            let wb = (self.w[self.wi(x - 1, y, z)] + self.w[self.wi(x - 1, y, z + 1)] + self.w[self.wi(x, y, z)] + self.w[self.wi(x, y, z + 1)]) / 4;
            let mut d: i128 = 0;
            if self.mom2 { d = self.adv2_face(0, x, y, z, u0, [u0, vb, wb], dt) } else {
            d += if u0 > 0 { adv(u0, u0 - self.u[self.ui(x - 1, y, z)], self.dx) } else { adv(u0, self.u[self.ui(x + 1, y, z)] - u0, self.dx) };
            if ny > 1 {
                d += if vb > 0 { let nb = if y > 0 { self.u[self.ui(x, y - 1, z)] } else { u0 }; adv(vb, u0 - nb, self.dx) }
                     else { let nb = if y + 1 < ny { self.u[self.ui(x, y + 1, z)] } else { u0 }; adv(vb, nb - u0, self.dx) };
            }
            d += if wb > 0 { if z > 0 { adv(wb, u0 - self.u[f - 1], self.zc[z] - self.zc[z - 1]) } else { 0 } }
                 else if z + 1 < nz { adv(wb, self.u[f + 1] - u0, self.zc[z + 1] - self.zc[z]) } else { 0 };
            }
            us[f] = u0 - d as i64;
        }}}
        for y in 0..=ny { for x in 0..nx { for z in 0..nz {
            let f = self.vi(x, y, z);
            if ny == 1 || y == 0 || y == ny { vs[f] = 0; continue }
            if self.solid[self.ci(x, y - 1, z)] || self.solid[self.ci(x, y, z)] { vs[f] = 0; continue }
            let v0 = self.v[f];
            let ub = (self.u[self.ui(x, y - 1, z)] + self.u[self.ui(x + 1, y - 1, z)] + self.u[self.ui(x, y, z)] + self.u[self.ui(x + 1, y, z)]) / 4;
            let wb = (self.w[self.wi(x, y - 1, z)] + self.w[self.wi(x, y - 1, z + 1)] + self.w[self.wi(x, y, z)] + self.w[self.wi(x, y, z + 1)]) / 4;
            let mut d: i128 = 0;
            if self.mom2 { d = self.adv2_face(1, x, y, z, v0, [ub, v0, wb], dt) } else {
            d += if v0 > 0 { adv(v0, v0 - self.v[self.vi(x, y - 1, z)], self.dx) } else { adv(v0, self.v[self.vi(x, y + 1, z)] - v0, self.dx) };
            d += if ub > 0 { let nb = if x > 0 { self.v[self.vi(x - 1, y, z)] } else { v0 }; adv(ub, v0 - nb, self.dx) }
                 else { let nb = if x + 1 < nx { self.v[self.vi(x + 1, y, z)] } else { v0 }; adv(ub, nb - v0, self.dx) };
            d += if wb > 0 { if z > 0 { adv(wb, v0 - self.v[f - 1], self.zc[z] - self.zc[z - 1]) } else { 0 } }
                 else if z + 1 < nz { adv(wb, self.v[f + 1] - v0, self.zc[z + 1] - self.zc[z]) } else { 0 };
            }
            vs[f] = v0 - d as i64;
        }}}
        for y in 0..ny { for x in 0..nx { for z in 0..=nz {
            let f = self.wi(x, y, z);
            if z == 0 || z == nz { ws[f] = 0; continue }
            let (a, b) = (self.ci(x, y, z - 1), self.ci(x, y, z));
            if self.solid[a] || self.solid[b] { ws[f] = 0; continue }
            let w0 = self.w[f];
            let ub = (self.u[self.ui(x, y, z - 1)] + self.u[self.ui(x + 1, y, z - 1)] + self.u[self.ui(x, y, z)] + self.u[self.ui(x + 1, y, z)]) / 4;
            let vb = (self.v[self.vi(x, y, z - 1)] + self.v[self.vi(x, y + 1, z - 1)] + self.v[self.vi(x, y, z)] + self.v[self.vi(x, y + 1, z)]) / 4;
            let mut d: i128 = 0;
            if self.mom2 { d = self.adv2_face(2, x, y, z, w0, [ub, vb, w0], dt) } else {
            d += if w0 > 0 { adv(w0, w0 - self.w[f - 1], self.dz[z - 1]) } else { adv(w0, self.w[f + 1] - w0, self.dz[z]) };
            let wn = |xx: usize, yy: usize| self.w[self.wi(xx, yy, z)];
            d += if ub > 0 { let nb = if x > 0 { wn(x - 1, y) } else { w0 }; adv(ub, w0 - nb, self.dx) }
                 else { let nb = if x + 1 < nx { wn(x + 1, y) } else { w0 }; adv(ub, nb - w0, self.dx) };
            if ny > 1 {
                d += if vb > 0 { let nb = if y > 0 { wn(x, y - 1) } else { w0 }; adv(vb, w0 - nb, self.dx) }
                     else { let nb = if y + 1 < ny { wn(x, y + 1) } else { w0 }; adv(vb, nb - w0, self.dx) };
            }
            }
            let buoy = G_MM as i128 * ((th[a] + th[b]) / 2) as i128 * dt as i128 / (THETA0 as i128 * 1000);
            ws[f] = w0 - d as i64 + buoy as i64;
        }}}
        if self.open && self.relax_cols > 0 { self.relax(&mut us, &mut vs, &mut ws, dt) }
        // ---- 3. fluxes ----
        let fu: Vec<i64> = (0..us.len()).map(|f| (self.kx[f % nz] as i128 * us[f] as i128 * dt as i128) as i64).collect();
        let fv: Vec<i64> = (0..vs.len()).map(|f| (self.kx[f % nz] as i128 * vs[f] as i128 * dt as i128) as i64).collect();
        let fw: Vec<i64> = (0..ws.len()).map(|f| { let z = f % (nz + 1); if z == 0 || z == nz { 0 } else { (self.kz[z - 1] as i128 * ws[f] as i128 * dt as i128) as i64 } }).collect();
        Faces { fu, fv, fw, th }
    }

    /// A face velocity for the momentum stencils: component `c` (0 u, 1 v,
    /// 2 w) at (x, y, z); `normal`: the stencil runs along the component.
    /// `None` outside the grid; kind as in `adv2`.
    fn fblk_update(&mut self) {
        let (nx, ny, nz) = (self.nx, self.ny, self.nz);
        let sol = |x: isize, y: isize, z: isize| x >= 0 && y >= 0 && z >= 0 && (x as usize) < nx && (y as usize) < ny && (z as usize) < nz && self.solid[self.ci(x as usize, y as usize, z as usize)];
        let mut b = [vec![false; (nx + 1) * ny * nz], vec![false; nx * (ny + 1) * nz], vec![false; nx * ny * (nz + 1)]];
        for y in 0..ny as isize { for x in 0..=nx as isize { for z in 0..nz as isize { b[0][self.ui(x as usize, y as usize, z as usize)] = sol(x - 1, y, z) || sol(x, y, z) } } }
        for y in 0..=ny as isize { for x in 0..nx as isize { for z in 0..nz as isize { b[1][self.vi(x as usize, y as usize, z as usize)] = sol(x, y - 1, z) || sol(x, y, z) } } }
        for y in 0..ny as isize { for x in 0..nx as isize { for z in 0..=nz as isize { b[2][self.wi(x as usize, y as usize, z as usize)] = sol(x, y, z - 1) || sol(x, y, z) } } }
        self.fblk = b;
    }

    fn face_at(&self, c: usize, x: isize, y: isize, z: isize, normal: bool) -> Option<(i64, u8)> {
        let (nx, ny, nz) = (self.nx as isize, self.ny as isize, self.nz as isize);
        let (ex, ey, ez) = ((c == 0) as isize, (c == 1) as isize, (c == 2) as isize);
        if x < 0 || y < 0 || z < 0 || x >= nx + ex || y >= ny + ey || z >= nz + ez { return None }
        let (xu, yu, zu) = (x as usize, y as usize, z as usize);
        // `fblk`: the face touches a solid cell (set at the start of `predict`).
        let (v, edge, blocked) = match c {
            0 => { let f = self.ui(xu, yu, zu); (self.u[f], x == 0 || x == nx, self.fblk[0][f]) }
            1 => { let f = self.vi(xu, yu, zu); (self.v[f], y == 0 || y == ny, self.fblk[1][f]) }
            _ => { let f = self.wi(xu, yu, zu); (self.w[f], z == 0 || z == nz, self.fblk[2][f]) }
        };
        Some((v, if edge || blocked { normal as u8 } else { 2 }))
    }

    /// `adv2` in each direction for face component `c` at (x, y, z), value
    /// `p0`, advected by `vel` (the face's own and the averaged others).
    fn adv2_face(&self, c: usize, x: usize, y: usize, z: usize, p0: i64, vel: [i64; 3], dt: i64) -> i128 {
        let nz = self.nz as isize;
        let (xi, yi, zi) = (x as isize, y as isize, z as isize);
        let mut d = 0i128;
        for dir in 0..3 {
            if dir == 1 && self.ny == 1 { continue }
            let a = vel[dir];
            if a == 0 { continue }
            let mut p = [p0; 5];
            let mut k = [0u8, 0, 2, 0, 0];
            let skip = if a > 0 { 2isize } else { -2 }; // the downwind far point is never read
            for o in [-2isize, -1, 1, 2] {
                if o == skip { continue }
                let (px, py, pz) = match dir { 0 => (xi + o, yi, zi), 1 => (xi, yi + o, zi), _ => (xi, yi, zi + o) };
                if let Some((v, kk)) = self.face_at(c, px, py, pz, dir == c) { p[(o + 2) as usize] = v; k[(o + 2) as usize] = kk }
            }
            let h = if dir < 2 { [self.dx; 4] } else if c == 2 {
                // w points are the level faces: spacing dz.
                let hf = |j: isize| self.dz[j.clamp(0, nz - 1) as usize];
                [hf(zi - 2), hf(zi - 1), hf(zi), hf(zi + 1)]
            } else {
                let hc = |j: isize| { let j = j.clamp(0, (nz - 2).max(0)) as usize; if j + 1 < self.nz { self.zc[j + 1] - self.zc[j] } else { self.dz[j] } };
                [hc(zi - 2), hc(zi - 1), hc(zi), hc(zi + 1)]
            };
            d += adv2(self.mom_limiter, a, dt, p, k, h);
        }
        d
    }

    /// Relaxation zone inside each open side (Davies 1976, *Q. J. R.
    /// Meteorol. Soc.* 102, 405–418): u, v, w of the predictor are nudged
    /// toward the boundary state, `φ −= (φ − φ_b)·dt/τ·r(s)`, where s is the
    /// distance from the edge in columns and `r = (1 − s/relax_cols)²`
    /// ramps from 1 at the edge to 0 inside; τ = `relax_tau_ms` at the edge
    /// (the step is capped at τ there: never past the target). w is relaxed
    /// toward 0. Momentum only: no book changes.
    fn relax(&self, us: &mut [i64], vs: &mut [i64], ws: &mut [i64], dt: i64) {
        let (nx, ny, nz) = (self.nx, self.ny, self.nz);
        let n2 = 2 * self.relax_cols as i64;
        let tau = self.relax_tau_ms.max(1);
        let ub = |z: usize| self.bound.as_ref().map_or(self.wind[z], |b| b.u[z]);
        let vb = |z: usize| self.bound.as_ref().map_or(0, |b| b.v[z]);
        // Distance from the nearest open side in half columns: faces at
        // 2·i, cell centres at 2·i + 1.
        let dist = |s2x: i64, s2y: i64| if ny > 1 { s2x.min(s2y) } else { s2x };
        let nudge = |phi: &mut i64, target: i64, s2: i64| {
            if s2 >= n2 { return }
            let r = (n2 - s2) * (n2 - s2); // of n2²
            let num = (dt as i128 * r as i128).min(tau as i128 * (n2 * n2) as i128);
            *phi -= ((*phi - target) as i128 * num / (tau as i128 * (n2 * n2) as i128)) as i64;
        };
        let cx = |x: usize| 2 * (x.min(nx - 1 - x) as i64) + 1;
        let cy = |y: usize| 2 * (y.min(ny - 1 - y) as i64) + 1;
        for y in 0..ny { for x in 1..nx { for z in 0..nz {
            let f = self.ui(x, y, z);
            if self.solid[self.ci(x - 1, y, z)] || self.solid[self.ci(x, y, z)] { continue }
            nudge(&mut us[f], ub(z), dist(2 * x.min(nx - x) as i64, cy(y)));
        }}}
        if ny > 1 { for y in 1..ny { for x in 0..nx { for z in 0..nz {
            let f = self.vi(x, y, z);
            if self.solid[self.ci(x, y - 1, z)] || self.solid[self.ci(x, y, z)] { continue }
            nudge(&mut vs[f], vb(z), dist(cx(x), 2 * y.min(ny - y) as i64));
        }}}}
        for y in 0..ny { for x in 0..nx { for z in 1..nz {
            let f = self.wi(x, y, z);
            if self.solid[self.ci(x, y, z - 1)] || self.solid[self.ci(x, y, z)] { continue }
            nudge(&mut ws[f], 0, dist(cx(x), cy(y)));
        }}}
    }

    /// Phase 4a: the projection's right-hand side, the outflow each cell
    /// still needs (half its air surplus less what the faces already take).
    pub fn rhs(&self, f: &Faces) -> Vec<i64> {
        let (nx, ny, nz) = (self.nx, self.ny, self.nz);
        let n = nx * ny * nz;
        let (fu, fv, fw) = (&f.fu, &f.fv, &f.fw);
        let mut b = vec![0i64; n];
        for y in 0..ny { for x in 0..nx { for z in 0..nz {
            let i = self.ci(x, y, z);
            if self.solid[i] { continue }
            let out = fu[self.ui(x + 1, y, z)] - fu[self.ui(x, y, z)] + fv[self.vi(x, y + 1, z)] - fv[self.vi(x, y, z)] + fw[self.wi(x, y, z + 1)] - fw[self.wi(x, y, z)];
            b[i] = (self.m[i] - self.m0[i]) / 2 - out;
        }}}
        if !self.open {
            // A closed box: make Σb = 0 exactly (the system is singular).
            let act: Vec<usize> = (0..n).filter(|&i| !self.solid[i]).collect();
            let tot: i128 = act.iter().map(|&i| b[i] as i128).sum();
            let (qd, rem) = (tot / act.len() as i128, tot % act.len() as i128);
            for (j, &i) in act.iter().enumerate() { b[i] -= (qd + if (j as i128) < rem.abs() { rem.signum() } else { 0 }) as i64 }
        }
        b
    }

    /// Phase 4b: solve Aψ = b (warm-started unless `warm` is off).
    pub fn solve_psi(&mut self, b: &[i64]) {
        let b = b.to_vec();
        if !self.warm { self.psi.iter_mut().for_each(|v| *v = 0) }
        let start = if self.keep { self.psi.clone() } else { vec![] };
        let ts = Instant::now();
        let mgref = match self.solver { Solver::Mg { .. } | Solver::Pcg => Some(&mut self.mg), _ => None };
        self.last = solve(&self.op, mgref, self.solver, &mut self.psi, &b, &self.tol, self.max_iters);
        self.ns_solve += ts.elapsed().as_nanos();
        self.iters_total += self.last.iters as u64;
        if self.keep { self.systems.push((b.clone(), start, self.psi.clone())) }
    }

    /// Phase 5: add the pressure's correction c·Δψ to every face.
    pub fn correct(&self, fl: &mut Faces) {
        let (nx, ny, nz) = (self.nx, self.ny, self.nz);
        let _n = nx * ny * nz;
        let (fu, fv, fw) = (&mut fl.fu, &mut fl.fv, &mut fl.fw);
        let p = &self.psi;
        for y in 0..ny { for x in 0..=nx { for z in 0..nz {
            let f = self.ui(x, y, z);
            if x > 0 && x < nx {
                let a = self.ci(x - 1, y, z);
                fu[f] += (self.op.cx[a] as i128 * (p[a] - p[a + nz]) as i128) as i64;
            } else if self.open {
                let c = self.ci(x.min(nx - 1), y, z);
                if self.solid[c] { continue }
                let g = 2 * self.dz[z] as i128;
                fu[f] += if x == 0 { (g * -p[c] as i128) as i64 } else { (g * p[c] as i128) as i64 };
            }
        }}}
        for y in 0..=ny { for x in 0..nx { for z in 0..nz {
            if ny == 1 { break }
            let f = self.vi(x, y, z);
            if y > 0 && y < ny {
                let a = self.ci(x, y - 1, z);
                fv[f] += (self.op.cy[a] as i128 * (p[a] - p[a + nx * nz]) as i128) as i64;
            } else if self.open {
                let c = self.ci(x, y.min(ny - 1), z);
                if self.solid[c] { continue }
                let g = 2 * self.dz[z] as i128;
                fv[f] += if y == 0 { (g * -p[c] as i128) as i64 } else { (g * p[c] as i128) as i64 };
            }
        }}}
        for c in 0..nx * ny { for z in 1..nz {
            let a = c * nz + z - 1;
            fw[c * (nz + 1) + z] += (self.op.cz[a] as i128 * (p[a] - p[a + 1]) as i128) as i64;
        }}
    }

    /// Phase 5b: no donor sends more air than it holds.
    pub fn limit(&self, fl: &mut Faces) {
        let (nx, ny, nz) = (self.nx, self.ny, self.nz);
        let n = nx * ny * nz;
        let (fu, fv, fw) = (&mut fl.fu, &mut fl.fv, &mut fl.fw);
        let mut out = vec![0i128; n];
        let donor_u = |s: &Air, x: usize, y: usize, z: usize, f: i64| -> Option<usize> {
            if f > 0 { if x > 0 { Some(s.ci(x - 1, y, z)) } else { None } } else if f < 0 { if x < s.nx { Some(s.ci(x, y, z)) } else { None } } else { None }
        };
        let donor_v = |s: &Air, x: usize, y: usize, z: usize, f: i64| -> Option<usize> {
            if f > 0 { if y > 0 { Some(s.ci(x, y - 1, z)) } else { None } } else if f < 0 { if y < s.ny { Some(s.ci(x, y, z)) } else { None } } else { None }
        };
        for y in 0..ny { for x in 0..=nx { for z in 0..nz { let f = fu[self.ui(x, y, z)]; if let Some(d) = donor_u(self, x, y, z, f) { out[d] += f.unsigned_abs() as i128 } }}}
        for y in 0..=ny { for x in 0..nx { for z in 0..nz { let f = fv[self.vi(x, y, z)]; if let Some(d) = donor_v(self, x, y, z, f) { out[d] += f.unsigned_abs() as i128 } }}}
        for c in 0..nx * ny { for z in 1..nz { let f = fw[c * (nz + 1) + z]; if f != 0 { let d = if f > 0 { c * nz + z - 1 } else { c * nz + z }; out[d] += f.unsigned_abs() as i128 } }}
        let scale = |f: &mut i64, d: usize, m: &[i64]| { if out[d] > m[d] as i128 { *f = (*f as i128 * m[d] as i128 / out[d]) as i64 } };
        let m_old = &self.m;
        for y in 0..ny { for x in 0..=nx { for z in 0..nz { let fi = self.ui(x, y, z); let f = fu[fi]; if let Some(d) = donor_u(self, x, y, z, f) { scale(&mut fu[fi], d, &m_old) } }}}
        for y in 0..=ny { for x in 0..nx { for z in 0..nz { let fi = self.vi(x, y, z); let f = fv[fi]; if let Some(d) = donor_v(self, x, y, z, f) { scale(&mut fv[fi], d, &m_old) } }}}
        for c in 0..nx * ny { for z in 1..nz { let fi = c * (nz + 1) + z; let f = fw[fi]; if f != 0 { let d = if f > 0 { c * nz + z - 1 } else { c * nz + z }; scale(&mut fw[fi], d, &m_old) } }}
    }

    /// Phases 6–7: move air, energy and water by the final face fluxes,
    /// book buoyancy's work, and set the face velocities from the fluxes.
    pub fn transport(&mut self, fl: &Faces, dt: i64) {
        let (nx, ny, nz) = (self.nx, self.ny, self.nz);
        let n = nx * ny * nz;
        let (fu, fv, fw, th) = (&fl.fu, &fl.fv, &fl.fw, &fl.th);
        let m_old = self.m.clone();
        let e_old = self.e.clone();
        let q_old = self.q.clone();
        let qc_old = self.qc.clone();
        let qr_old = self.qr.clone();
        // Energy's face value: donor cell (first order), or the donor's
        // e/m plus a limited slope (MUSCL with the monotonised-central limiter, second order) when
        // `second_order`. Either way each face moves one integer of e, so
        // the books are exact. Water stays donor-cell (never negative).
        let phi: Vec<i64> = (0..n).map(|i| if m_old[i] > 0 { (e_old[i] * 1_000_000 / m_old[i] as i128) as i64 } else { 0 }).collect();
        let so = self.second_order;
        let mv = |s: &mut Air, from: Option<usize>, to: Option<usize>, uu: Option<usize>, amt: i64, z: usize| {
            if amt == 0 { return }
            let (de, dq, dc, dr) = match from {
                Some(d) => {
                    let de = match (so, to, uu) {
                        (true, Some(r), Some(u)) => {
                            let (a, b) = (phi[r] - phi[d], phi[d] - phi[u]);
                            // Monotonised-central limiter (van Leer 1977): TVD.
                            let slope = if (a > 0) != (b > 0) || a == 0 || b == 0 { 0 } else {
                                let m = (2 * a.abs()).min(2 * b.abs()).min((a + b).abs() / 2);
                                if a > 0 { m } else { -m }
                            };
                            let pf = phi[d] as i128 + slope as i128 * (m_old[d] - amt) as i128 / (2 * m_old[d] as i128);
                            amt as i128 * pf / 1_000_000
                        }
                        _ => part(e_old[d], amt, m_old[d]),
                    };
                    let sh = |v: &[i64]| (v[d] as i128 * amt as i128 / m_old[d] as i128) as i64;
                    (de, sh(&q_old), sh(&qc_old), sh(&qr_old))
                }
                None => {
                    let de = amt as i128 * s.abase[z] as i128 / 1_000_000;
                    let dq = (amt as i128 * s.qbase[z] as i128 / 1_000_000_000) as i64;
                    s.books.m_in += amt as i128; s.books.e_in += de; s.books.q_in += dq as i128;
                    (de, dq, 0, 0)
                }
            };
            if let Some(d) = from { s.m[d] -= amt; s.e[d] -= de; s.q[d] -= dq; s.qc[d] -= dc; s.qr[d] -= dr }
            match to {
                Some(r) => { s.m[r] += amt; s.e[r] += de; s.q[r] += dq; s.qc[r] += dc; s.qr[r] += dr }
                None => { s.books.m_out += amt as i128; s.books.e_out += de; s.books.q_out += (dq + dc + dr) as i128 }
            }
        };
        let open_cell = |s: &Air, i: usize| if s.solid[i] { None } else { Some(i) };
        for y in 0..ny { for x in 0..=nx { for z in 0..nz {
            let f = fu[self.ui(x, y, z)];
            if f == 0 { continue }
            let l = if x > 0 { Some(self.ci(x - 1, y, z)) } else { None };
            let r = if x < nx { Some(self.ci(x, y, z)) } else { None };
            if f > 0 { let uu = if x > 1 { open_cell(self, self.ci(x - 2, y, z)) } else { None }; mv(self, l, r, uu, f, z) }
            else { let uu = if x + 1 < nx { open_cell(self, self.ci(x + 1, y, z)) } else { None }; mv(self, r, l, uu, -f, z) }
        }}}
        for y in 0..=ny { for x in 0..nx { for z in 0..nz {
            let f = fv[self.vi(x, y, z)];
            if f == 0 { continue }
            let l = if y > 0 { Some(self.ci(x, y - 1, z)) } else { None };
            let r = if y < ny { Some(self.ci(x, y, z)) } else { None };
            if f > 0 { let uu = if y > 1 { open_cell(self, self.ci(x, y - 2, z)) } else { None }; mv(self, l, r, uu, f, z) }
            else { let uu = if y + 1 < ny { open_cell(self, self.ci(x, y + 1, z)) } else { None }; mv(self, r, l, uu, -f, z) }
        }}}
        for c in 0..nx * ny { for z in 1..nz {
            let f = fw[c * (nz + 1) + z];
            if f == 0 { continue }
            let (lo, hi) = (c * nz + z - 1, c * nz + z);
            if f > 0 { let uu = if z > 1 { open_cell(self, lo - 1) } else { None }; mv(self, Some(lo), Some(hi), uu, f, z) }
            else { let uu = if z + 1 < nz { open_cell(self, hi + 1) } else { None }; mv(self, Some(hi), Some(lo), uu, -f, z) }
        }}
        // ---- buoyancy's work: static energy → motion ----
        // A rising warm parcel conserves θ, not c_p·T + g·z: the buoyancy's
        // work, F·b·h per face, leaves the two cells' energy (half each)
        // and is booked as motion. Without it θ′ would grow as 1/π aloft.
        for c in 0..nx * ny { for z in 1..nz {
            let f = fw[c * (nz + 1) + z];
            if f == 0 { continue }
            let (a, b) = (c * nz + z - 1, c * nz + z);
            let acc = G_MM as i128 * ((th[a] + th[b]) / 2) as i128; // mm/s² × θ₀ (mK)
            let wk = f as i128 * acc / THETA0 as i128 * (self.zc[z] - self.zc[z - 1]) as i128 / 1_000_000_000;
            let half = wk / 2;
            self.e[a] -= half;
            self.e[b] -= wk - half;
            self.books.work += wk;
        }}
        // ---- 7. velocities from the final fluxes ----
        let rdiv = |f: i64, k: i64| -> i64 { if k == 0 { 0 } else { let d = k as i128 * dt as i128; ((f as i128 * 2 + d * (f as i128).signum()) / (2 * d)) as i64 } };
        for f in 0..fu.len() { self.u[f] = rdiv(fu[f], self.kx[f % nz]) }
        for f in 0..fv.len() { self.v[f] = rdiv(fv[f], self.kx[f % nz]) }
        for f in 0..fw.len() { let z = f % (nz + 1); self.w[f] = if z == 0 || z == nz { 0 } else { rdiv(fw[f], self.kz[z - 1]) } }
        // Worst unbalanced air left by the solve, ppm of the cell's air.
        let mut worst = 0f64;
        for i in 0..n { if !self.solid[i] { let r = (self.m[i] - self.m0[i]) as f64 / self.m0[i] as f64 * 1e6; if r.abs() > worst { worst = r.abs() } } }
        self.worst_ppm = worst;
    }

    /// Bryan & Fritsch (2002)'s dry bubble: θ′ = A·cos²(πL/2), L < 1,
    /// L² = ((x−xc)/xr)² + ((y−yc)/xr)² (3-D only) + ((z−zc)/zr)².
    pub fn bubble(&mut self, xc: i64, yc: i64, zc: i64, xr: i64, zr: i64, amp_mk: i64) {
        for y in 0..self.ny { for x in 0..self.nx { for z in 0..self.nz {
            let i = self.ci(x, y, z);
            if self.solid[i] { continue }
            let px = (x as i64 * self.dx + self.dx / 2 - xc) as f64 / xr as f64;
            let py = if self.ny > 1 { (y as i64 * self.dx + self.dx / 2 - yc) as f64 / xr as f64 } else { 0.0 };
            let pz = (self.zc[z] - zc) as f64 / zr as f64;
            let l = (px * px + py * py + pz * pz).sqrt();
            if l < 1.0 {
                let c = (std::f64::consts::PI * l / 2.0).cos();
                self.add_theta(i, (amp_mk as f64 * c * c).round() as i64);
            }
        }}}
    }
}

/// Work order 9 (`crate::nest3d`): a nested driver turns face mass fluxes
/// back into velocities with the same factors `transport` uses.
impl Air {
    /// ρ₀·A·10³ (µg per mm/s·ms) of a side face at level `z`.
    pub fn k_side(&self, z: usize) -> i64 { self.kx[z] }
    /// The same for the face above level `z`.
    pub fn k_top(&self, z: usize) -> i64 { self.kz[z] }
}

// Checkpoints (WO14): every field, read-only (`crate::ck`).
crate::ck_fields!(Air { nx, ny, nz, dx, dz, zc, open, solid, op, mg, m, m0, e, q, qc, qr, u, v, w, psi, kx, kz, cpi, abase, qbase, wind, books, tol, tol_ppb, solver, warm, max_iters, last, ns_solve, ns_total, iters_total, steps, worst_ppm, keep, second_order, systems, moist, conv, mix, fblk, mom2, mom_limiter, relax_cols, relax_tau_ms, bound });
