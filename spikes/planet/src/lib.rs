//! A whole-planet weather level (decision 20, WO17): a 64 × 64 torus of
//! ~105 km cells with latitude repeated twice along y, an integer energy
//! balance and a two-layer thermal shallow-water flow with moisture.
//!
//! Units (all i64): air mass in mPa (column weight), velocity in µm/s,
//! energy in J/m², temperature in mK, water in units of 2 mg/m² (so the
//! latent heat of one unit is exactly [`LAT`] = 5 J), height in m.
//!
//! One tick is four gather passes, each a pure function of the previous
//! buffers, so any split across threads or GPU invocations gives the same
//! bits: `diag` (cell temperatures), `u_pass` and `v_pass` (momentum,
//! forward–backward), `cell_pass` (transport, column physics, rivers,
//! kinetic-energy debit).

pub mod fixed;
pub mod gpu;

use fixed::md;
use rayon::prelude::*;

// ── constants ─────────────────────────────────────────────────────────────
pub const DT: i64 = 120; // s (the coupled gravity waves reach ~450 m/s)
pub const TPD: i64 = 86_400 / DT; // ticks per day
pub const YEAR: i64 = 365;
pub const DX_MM: i64 = 104_857_600; // 2^20 × 10 cm
pub const DX_UM: i64 = DX_MM * 1000;
pub const CP: i64 = 1004;
pub const G_MM: i64 = 9810; // g in mm/s²; also mPa per (kg/m² × 1000)
/// g × the layers' fixed reference heights (2 800 m, 10 000 m), J/kg.
pub const GZ1: i64 = 27_468;
pub const GZ2: i64 = 98_100;
/// R × DT × 1000, the pressure-gradient numerator.
pub const RDT: i64 = 287 * DT * 1000;
pub const LAT: i64 = 5; // J per water unit (2 mg × 2.5 MJ/kg)
pub const M_MIN: i64 = 8_000_000; // a layer never thinner than 8 kPa
/// Surface heat capacities (J/m²/K): 50 m of sea, an effective 2.4 m of soil.
pub const C_SEA: i64 = 209_000_000;
pub const C_LAND: i64 = 10_000_000;
pub const SOIL_CAP: i64 = 75_000_000; // 150 kg/m²
pub const SEA_DEPTH: i64 = 1_500_000_000_000; // 3 000 m of water, units

// ── the world ─────────────────────────────────────────────────────────────
#[derive(Clone, Debug)]
pub struct Params {
    pub n: usize,
    pub seed: u64,
    pub tilt_mdeg: i64,
    /// Coriolis f0 in 1e-9 s⁻¹.
    pub f0_nano: i64,
    pub land_pct: usize,
}

impl Params {
    /// The spike's default: 64 × 64, Earth's tilt, f0 scaled from Earth's by
    /// Earth's circumference over the world's, which keeps Earth's thermal
    /// Rossby number on a smaller planet.
    pub fn new(seed: u64) -> Params { Params::sized(seed, 64) }
    /// A world of n × n partitions, f0 scaled to its own circumference.
    pub fn sized(seed: u64, n: usize) -> Params { Params { n, seed, tilt_mdeg: 23_440, f0_nano: f0_scaled(n), land_pct: 35 } }
}
/// Earth's 2Ω × Earth's circumference / the world's (n cells of DX).
pub fn f0_scaled(n: usize) -> i64 { 145_842 * 40_030_000_000 / (n as i64 * DX_MM) }

/// What never changes after world creation.
#[derive(Clone)]
pub struct Fixed {
    pub n: usize,
    pub land: Vec<bool>,
    pub zs: Vec<i64>,
    /// River step: the neighbouring cell a land cell drains to (towards the
    /// nearest sea), or itself for sea.
    pub next: Vec<u32>,
    /// f × DT in Q24 at u faces (row centres) and v faces (row edges).
    pub fu: Vec<i64>,
    pub fv: Vec<i64>,
    pub insol: Vec<i64>,
    /// Momentum mixing time between the layers (s) by half-row (2j: row
    /// j's south edge, 2j + 1: its centre): deep convection's momentum
    /// transport, 1 day at the equator to 10 days beyond ~25°.
    pub tau_v: Vec<i64>,
    pub qs: Vec<i64>,
}

/// Cell stores (one entry per cell) and face velocities.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct State {
    pub tick: i64,
    pub m1: Vec<i64>, pub m2: Vec<i64>,
    pub h1: Vec<i64>, pub h2: Vec<i64>,
    pub q: Vec<i64>,
    pub hs: Vec<i64>,
    pub soil: Vec<i64>, pub sea: Vec<i64>, pub river: Vec<i64>,
    /// West-face u and south-face v of each cell, per layer.
    pub u1: Vec<i64>, pub v1: Vec<i64>, pub u2: Vec<i64>, pub v2: Vec<i64>,
}

/// Per-cell results of a tick: the open terms (sunlight absorbed, infrared
/// to space), the rain, and the internal heat → kinetic energy transfer.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Out { pub sun: Vec<i64>, pub olr: Vec<i64>, pub rain: Vec<i64>, pub ke: Vec<i64> }

pub struct Planet { pub p: Params, pub f: Fixed, pub s: State, pub out: Out, pub sun_total: i128, pub olr_total: i128, pub ke_total: i128, pool: Option<rayon::ThreadPool> }

// ── world creation ────────────────────────────────────────────────────────
fn temp_to_static(m: i64, t_mk: i64, gz: i64) -> i64 { md(m, CP * t_mk / 1000 + gz, G_MM) }

impl Planet {
    pub fn new(p: Params) -> Planet {
        let n = p.n;
        let nn = n * n;
        // land: WO16b's global plan field, periodic with a world of n partitions
        let per = (n as i64) << 20;
        let field: Vec<i64> = (0..nn).map(|c| {
            let (i, j) = ((c % n) as i64, (c / n) as i64);
            drainage::plan::land_field(p.seed, (i << 20) + (1 << 19), (j << 20) + (1 << 19), per)
        }).collect();
        let mut sorted = field.clone();
        sorted.sort();
        let thr = sorted[nn * (100 - p.land_pct) / 100];
        let top = *sorted.last().unwrap();
        let land: Vec<bool> = field.iter().map(|&v| v >= thr).collect();
        let zs: Vec<i64> = field.iter().map(|&v| if v >= thr { 50 + (v - thr) * 1_400 / (top - thr).max(1) } else { 0 }).collect();
        // rivers: breadth-first from the sea, each land cell stepping to the
        // first neighbour (W, E, S, N) one step nearer the sea
        let mut dist = vec![u32::MAX; nn];
        let mut queue = std::collections::VecDeque::new();
        for c in 0..nn { if !land[c] { dist[c] = 0; queue.push_back(c) } }
        while let Some(c) = queue.pop_front() {
            for nb in neighbours(n, c) { if dist[nb] == u32::MAX { dist[nb] = dist[c] + 1; queue.push_back(nb) } }
        }
        let next: Vec<u32> = (0..nn).map(|c| if !land[c] { c as u32 } else { neighbours(n, c).into_iter().find(|&nb| dist[nb] + 1 == dist[c]).unwrap() as u32 }).collect();
        let f0 = p.f0_nano as i128;
        let cor = |num: u64| -> i64 { (f0 * DT as i128 * fixed::sincos((num << 32) / (2 * n as u64)).0 as i128 / 1_000_000_000 >> 6) as i64 };
        let fu = (0..n).map(|j| cor(2 * j as u64 + 1)).collect();
        let fv = (0..n).map(|j| cor(2 * j as u64)).collect();
        let tau_v = (0..2 * n).map(|h| {
            let s = fixed::sincos(((h as u64) << 32) / (2 * n as u64)).0.abs(); // |sin φ|, Q30
            let w = (s * 4).min(fixed::Q30); // reaches 1 at |sin φ| = ¼ (~14°)
            86_400 + md(9 * 86_400, md(w, w, fixed::Q30), fixed::Q30)
        }).collect();
        let fx = Fixed { n, land, zs, next, fu, fv, tau_v, insol: fixed::insolation(n, p.tilt_mdeg), qs: fixed::qsat_table() };

        // a start near equilibrium: temperature by latitude, air at rest, 60 % humid
        let mut s = State { tick: 0, m1: vec![0; nn], m2: vec![0; nn], h1: vec![0; nn], h2: vec![0; nn], q: vec![0; nn], hs: vec![0; nn],
            soil: vec![0; nn], sea: vec![0; nn], river: vec![0; nn], u1: vec![0; nn], v1: vec![0; nn], u2: vec![0; nn], v2: vec![0; nn] };
        for c in 0..nn {
            let j = c / n;
            let sp = fixed::sincos(((2 * j as u64 + 1) << 32) / (2 * n as u64)).0;
            let s2 = (sp as i128 * sp as i128 >> 30) as i64; // sin²φ, Q30
            let ts = 308_000 - md(45_000, s2, fixed::Q30); // near the equilibrium (~286 K mean)
            let t1 = ts - 18_000 - 6 * fx.zs[c];
            let t2 = ts - 60_000;
            let ps = 95_000_000 - fx.zs[c] * 11_000;
            s.m1[c] = ps / 2;
            s.m2[c] = ps - ps / 2;
            s.h1[c] = temp_to_static(s.m1[c], t1, GZ1);
            s.h2[c] = temp_to_static(s.m2[c], t2, GZ2);
            s.hs[c] = md(if fx.land[c] { C_LAND } else { C_SEA }, ts, 1000);
            let qsat = md(qs_at(&fx.qs, t1) * 4 / 3, s.m1[c], 19_620);
            s.q[c] = qsat * 6 / 10;
            if fx.land[c] { s.soil[c] = SOIL_CAP / 2 } else { s.sea[c] = SEA_DEPTH }
        }
        Planet { p, f: fx, s, out: Out { sun: vec![0; nn], olr: vec![0; nn], rain: vec![0; nn], ke: vec![0; nn] }, sun_total: 0, olr_total: 0, ke_total: 0, pool: None }
    }

    /// Run the CPU passes on a pool of `threads` threads (0: rayon's global pool).
    pub fn with_threads(mut self, threads: usize) -> Planet {
        self.pool = if threads == 0 { None } else { Some(rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap()) };
        self
    }

    pub fn step(&mut self) {
        match self.pool.take() {
            Some(pool) => { pool.install(|| self.step_inner()); self.pool = Some(pool) }
            None => self.step_inner(),
        }
    }

    fn step_inner(&mut self) {
        let (f, s) = (&self.f, &self.s);
        let d = diag(f, s);
        let (u1, u2) = u_pass(f, s, &d);
        let (v1, v2) = v_pass(f, s, &d, &u1, &u2);
        let (ns, out) = cell_pass(f, s, &d, &u1, &v1, &u2, &v2);
        self.sun_total += out.sun.iter().map(|&x| x as i128).sum::<i128>();
        self.olr_total += out.olr.iter().map(|&x| x as i128).sum::<i128>();
        self.ke_total += out.ke.iter().map(|&x| x as i128).sum::<i128>();
        self.s = ns;
        self.out = out;
    }

    pub fn day(&self) -> i64 { self.s.tick / TPD }

    /// Total energy: surface and air heat, latent heat in vapour, and the
    /// air's kinetic energy (J/m², summed over cells).
    pub fn energy(&self) -> i128 {
        let s = &self.s;
        let n = self.f.n;
        (0..n * n).map(|c| {
            (s.hs[c] + s.h1[c] + s.h2[c] + LAT * s.q[c]) as i128
                + ke(s.m1[c], s.u1[c], s.v1[c]) as i128 + ke(s.m2[c], s.u2[c], s.v2[c]) as i128
        }).sum()
    }
    /// Total water: vapour, soil, rivers and sea (units of 2 mg/m², summed).
    pub fn water(&self) -> i128 {
        let s = &self.s;
        (0..s.q.len()).map(|c| (s.q[c] + s.soil[c] + s.river[c] + s.sea[c]) as i128).sum()
    }
    pub fn air(&self) -> i128 { self.s.m1.iter().chain(&self.s.m2).map(|&x| x as i128).sum() }

    /// The first store that's impossible (negative, or a layer too thin), if any.
    pub fn first_impossible(&self) -> Option<(usize, &'static str)> {
        let s = &self.s;
        for c in 0..s.q.len() {
            for (v, name, lo) in [(s.m1[c], "m1", M_MIN), (s.m2[c], "m2", M_MIN), (s.h1[c], "h1", 1), (s.h2[c], "h2", 1), (s.q[c], "vapour", 0),
                (s.hs[c], "surface heat", 1), (s.soil[c], "soil", 0), (s.sea[c], "sea", 0), (s.river[c], "river", 0)] {
                if v < lo { return Some((c, name)) }
            }
        }
        None
    }

    /// Cell-centred diagnostics for renders: (surface T, lower-layer T, upper T) in mK.
    pub fn temps(&self) -> Diag { diag(&self.f, &self.s) }
}

pub fn neighbours(n: usize, c: usize) -> [usize; 4] {
    let (i, j) = (c % n, c / n);
    [j * n + (i + n - 1) % n, j * n + (i + 1) % n, ((j + n - 1) % n) * n + i, ((j + 1) % n) * n + i]
}

#[inline(always)]
pub fn qs_at(qs: &[i64], t_mk: i64) -> i64 { qs[((t_mk / 100 - fixed::QS_T0_DK).clamp(0, fixed::QS_LEN as i64 - 1)) as usize] }

/// A cell's kinetic energy in one layer (J/m²), from its mass and its own
/// west and south faces.
#[inline(always)]
pub fn ke(m: i64, u: i64, v: i64) -> i64 { md(m, u * u + v * v, 19_620_000_000_000_000) }

// ── pass 0: temperatures ──────────────────────────────────────────────────
pub struct Diag { pub t1: Vec<i64>, pub t2: Vec<i64>, pub ts: Vec<i64> }

#[inline(always)]
pub fn layer_t(h: i64, m: i64, gz: i64) -> i64 { (md(h, G_MM, m) - gz) * 1000 / CP }
#[inline(always)]
pub fn surface_t(hs: i64, land: bool) -> i64 { md(hs, 1000, if land { C_LAND } else { C_SEA }) }

fn diag(f: &Fixed, s: &State) -> Diag {
    let nn = f.n * f.n;
    let t1 = (0..nn).into_par_iter().map(|c| layer_t(s.h1[c], s.m1[c], GZ1)).collect();
    let t2 = (0..nn).into_par_iter().map(|c| layer_t(s.h2[c], s.m2[c], GZ2)).collect();
    let ts = (0..nn).into_par_iter().map(|c| surface_t(s.hs[c], f.land[c])).collect();
    Diag { t1, t2, ts }
}

// ── passes 1 and 2: momentum ──────────────────────────────────────────────
/// The acceleration (µm/s per tick) on the face from cell a to cell b (b is
/// east or north of a) from pressure gradients, for both layers: the
/// two-level σ form, −∇Φ_k − R·T_k·∇ps/ps, with the layers centred at σ = ¾
/// and ¼ so Φ1 = g·zs + R·ln(4/3)·T1 and Φ2 = g·zs + R·ln 2·(T1 + T2). It's
/// hydrostatically consistent: a resting isothermal column over a slope in
/// balance feels no force in either layer (tests/rest.rs).
#[inline(always)]
pub fn pgf(f: &Fixed, s: &State, d: &Diag, a: usize, b: usize) -> (i64, i64) {
    let (psa, psb) = (s.m1[a] + s.m2[a], s.m1[b] + s.m2[b]);
    let (t1a, t1b, t2a, t2b) = (d.t1[a], d.t1[b], d.t2[a], d.t2[b]);
    let t1f = (t1a + t1b) / 2;
    let t2f = (t2a + t2b) / 2;
    let psf = (psa + psb) / 2;
    let dps = psb - psa;
    let dz = f.zs[b] - f.zs[a];
    let zterm = md(dz, G_MM * DT * 1_000_000, DX_MM); // g Δz / dx × DT, µm/s
    let a1 = md(t1f * dps, RDT * 1000, psf * DX_MM) + md(t1b - t1a, K_LN43, DX_MM) + zterm;
    let a2 = md(t2f * dps, RDT * 1000, psf * DX_MM) + md((t1b - t1a) + (t2b - t2a), K_LN2, DX_MM) + zterm;
    (-a1, -a2)
}
/// R · ln(4/3) · DT and R · ln 2 · DT, with the logarithms in millionths
/// (temperatures are in mK, so these give µm/s per tick over DX_MM).
pub const K_LN43: i64 = 287 * 287_682 * DT;
pub const K_LN2: i64 = 287 * 693_147 * DT;

pub const TAU_SEA: i64 = 43_200; // lower-layer drag: half a day over sea
pub const TAU_LAND: i64 = 21_600; // a quarter day over land
pub const TAU_UP: i64 = 2_592_000; // 30 days aloft
pub const VISC: i64 = 50_000 * DT * 10_000 / 10_995_116_278; // ν DT / dx² in 1e-4 (ν = 5×10⁴ m²/s)

/// First-order upwind advection of a face component w by the flow (ua
/// along the axis, ub across): its change over a tick.
#[inline(always)]
fn advect(w: i64, w_back: i64, w_fwd: i64, w_side_back: i64, w_side_fwd: i64, ua: i64, ub: i64) -> i64 {
    let dx = if ua > 0 { w - w_back } else { w_fwd - w };
    let dy = if ub > 0 { w - w_side_back } else { w_side_fwd - w };
    -(md(ua, dx * DT, DX_UM) + md(ub, dy * DT, DX_UM))
}

#[inline(always)]
fn idx(n: usize, i: usize, j: usize) -> usize { (j % n) * n + (i % n) }

/// One layer's new u at the west face of cell c.
#[inline(always)]
fn u_face(f: &Fixed, u: &[i64], v: &[i64], c: usize, accel: i64, tau: i64) -> i64 {
    let n = f.n;
    let (i, j) = (c % n, c / n);
    let w = u[c];
    let vbar = (v[idx(n, i + n - 1, j)] + v[c] + v[idx(n, i + n - 1, j + 1)] + v[idx(n, i, j + 1)]) / 4;
    let (ue, uw, un, us) = (u[idx(n, i + 1, j)], u[idx(n, i + n - 1, j)], u[idx(n, i, j + 1)], u[idx(n, i, j + n - 1)]);
    let cor = md(vbar, f.fu[j], 1 << 24);
    let adv = advect(w, uw, ue, us, un, w, vbar);
    let visc = md(ue + uw + un + us - 4 * w, VISC, 10_000);
    let drag = w * DT / tau;
    w + accel + cor + adv + visc - drag
}

/// One layer's new v at the south face of cell c, using the new u for Coriolis.
#[inline(always)]
fn v_face(f: &Fixed, u_old: &[i64], u_new: &[i64], v: &[i64], c: usize, accel: i64, tau: i64) -> i64 {
    let n = f.n;
    let (i, j) = (c % n, c / n);
    let w = v[c];
    let s = idx(n, i, j + n - 1);
    let s_e = idx(n, i + 1, j + n - 1);
    let e = idx(n, i + 1, j);
    let ubar_new = (u_new[s] + u_new[s_e] + u_new[c] + u_new[e]) / 4;
    let ubar = (u_old[s] + u_old[s_e] + u_old[c] + u_old[e]) / 4;
    let (vn, vs, ve, vw) = (v[idx(n, i, j + 1)], v[s], v[e], v[idx(n, i + n - 1, j)]);
    let cor = -md(ubar_new, f.fv[j], 1 << 24);
    let adv = advect(w, vs, vn, vw, ve, w, ubar);
    let visc = md(vn + vs + ve + vw - 4 * w, VISC, 10_000);
    let drag = w * DT / tau;
    w + accel + cor + adv + visc - drag
}

fn u_pass(f: &Fixed, s: &State, d: &Diag) -> (Vec<i64>, Vec<i64>) {
    let n = f.n;
    (0..n * n).into_par_iter().map(|c| {
        let (i, j) = (c % n, c / n);
        let a = idx(n, i + n - 1, j);
        let (a1, a2) = pgf(f, s, d, a, c);
        let tau = if f.land[a] || f.land[c] { TAU_LAND } else { TAU_SEA };
        let mix = (s.u2[c] - s.u1[c]) * DT / f.tau_v[2 * j + 1];
        (u_face(f, &s.u1, &s.v1, c, a1 + mix, tau), u_face(f, &s.u2, &s.v2, c, a2 - mix, TAU_UP))
    }).unzip()
}

fn v_pass(f: &Fixed, s: &State, d: &Diag, u1: &[i64], u2: &[i64]) -> (Vec<i64>, Vec<i64>) {
    let n = f.n;
    (0..n * n).into_par_iter().map(|c| {
        let (i, j) = (c % n, c / n);
        let a = idx(n, i, j + n - 1);
        let (a1, a2) = pgf(f, s, d, a, c);
        let tau = if f.land[a] || f.land[c] { TAU_LAND } else { TAU_SEA };
        let mix = (s.v2[c] - s.v1[c]) * DT / f.tau_v[2 * j];
        (v_face(f, &s.u1, u1, &s.v1, c, a1 + mix, tau), v_face(f, &s.u2, u2, &s.v2, c, a2 - mix, TAU_UP))
    }).unzip()
}

// ── pass 3: transport and column physics ─────────────────────────────────
/// Mass flux (mPa per tick) across a face from cell a to cell b at velocity
/// w, centred mass, limited to an eighth of the donor.
#[inline(always)]
pub fn mass_flux(ma: i64, mb: i64, w: i64) -> i64 {
    let fm = md((ma + mb) / 2, w * DT, DX_UM);
    if fm > 0 { fm.min(ma / 8) } else { fm.max(-(mb / 8)) }
}

/// What crosses one face (a → b): mass, heat, vapour.
#[inline(always)]
fn face(ma: i64, mb: i64, ha: i64, hb: i64, qa: i64, qb: i64, w: i64) -> (i64, i64, i64) {
    let fm = mass_flux(ma, mb, w);
    if fm >= 0 { (fm, md(fm, ha, ma), md(fm, qa, ma)) } else { (fm, md(fm, hb, mb), md(fm, qb, mb)) }
}

/// Infrared emission ε σ T⁴ over one tick (J/m²), ε in permille.
#[inline(always)]
pub fn emit(t_mk: i64, eps: i64) -> i64 {
    let t = t_mk / 100; // 0.1 K
    let t2 = t * t;
    md(md(t2, t2 * 567 * DT, 100_000_000_000_000), eps, 1000)
}

pub const EPS1: i64 = 520;
pub const EPS2: i64 = 520;
pub const OCEAN_K: i64 = 10; // W/m²/K between neighbouring sea cells (ocean heat transport)
pub const KSH: i64 = 6; // W/m²/K base sensible-heat coefficient
pub const TAU_C: i64 = 10_800; // convective relaxation (3 h)
pub const D_SCALE: i64 = 10_000; // J/kg of instability at which convection runs at full rate


#[allow(clippy::too_many_arguments)]
fn cell_pass(f: &Fixed, s: &State, d: &Diag, u1: &[i64], v1: &[i64], u2: &[i64], v2: &[i64]) -> (State, Out) {
    let n = f.n;
    let nn = n * n;
    let day = ((s.tick / TPD) % YEAR) as usize;
    let cells: Vec<[i64; 13]> = (0..nn).into_par_iter().map(|c| cell(f, s, d, u1, v1, u2, v2, c, day)).collect();
    let col = |k: usize| cells.iter().map(|x| x[k]).collect::<Vec<i64>>();
    let ns = State { tick: s.tick + 1, m1: col(0), m2: col(1), h1: col(2), h2: col(3), q: col(4), hs: col(5), soil: col(6), sea: col(7), river: col(8),
        u1: u1.to_vec(), v1: v1.to_vec(), u2: u2.to_vec(), v2: v2.to_vec() };
    (ns, Out { sun: col(9), olr: col(10), rain: col(11), ke: col(12) })
}

/// Everything that happens to one cell in a tick, from the old state and the
/// new velocities: [m1, m2, h1, h2, q, hs, soil, sea, river, sun, olr,
/// rain, heat turned into kinetic energy].
#[allow(clippy::too_many_arguments)]
#[inline(always)]
pub fn cell(f: &Fixed, s: &State, d: &Diag, u1: &[i64], v1: &[i64], u2: &[i64], v2: &[i64], c: usize, day: usize) -> [i64; 13] {
    let n = f.n;
    let (i, j) = (c % n, c / n);
    let w = idx(n, i + n - 1, j);
    let e = idx(n, i + 1, j);
    let so = idx(n, i, j + n - 1);
    let no = idx(n, i, j + 1);
    let land = f.land[c];

    // transport: fluxes in at W and S faces, out at E and N faces
    let (mut m1, mut m2, mut h1, mut h2, mut q) = (s.m1[c], s.m2[c], s.h1[c], s.h2[c], s.q[c]);
    for (a, b, wl, inflow) in [(w, c, u1[c], true), (c, e, u1[e], false), (so, c, v1[c], true), (c, no, v1[no], false)] {
        let (fm, fh, fq) = face(s.m1[a], s.m1[b], s.h1[a], s.h1[b], s.q[a], s.q[b], wl);
        if inflow { m1 += fm; h1 += fh; q += fq } else { m1 -= fm; h1 -= fh; q -= fq }
    }
    for (a, b, wl, inflow) in [(w, c, u2[c], true), (c, e, u2[e], false), (so, c, v2[c], true), (c, no, v2[no], false)] {
        let (fm, fh, _) = face(s.m2[a], s.m2[b], s.h2[a], s.h2[b], 0, 0, wl);
        if inflow { m2 += fm; h2 += fh } else { m2 -= fm; h2 -= fh }
    }

    // the layers are fixed halves of the column's mass (σ = ½): what the
    // horizontal flow leaves out of balance crosses the interface. Rising
    // air takes the lower layer's static energy up and its vapour condenses
    // (rain, latent heat aloft); sinking air brings dry upper air down.
    let mut rain = 0;
    let x = m1 - (m1 + m2) / 2;
    if x > 0 {
        let hx = md(h1, x, m1);
        let qx = md(q, x, m1);
        m1 -= x; m2 += x; h1 -= hx; q -= qx;
        h2 += hx + LAT * qx;
        rain += qx;
    } else if x < 0 {
        let hx = md(h2, -x, m2);
        m2 += x; m1 -= x; h2 -= hx; h1 += hx;
    }

    // ocean heat transport between neighbouring sea cells (old temperatures)
    let mut hs = s.hs[c];
    if !land {
        for nb in [w, e, so, no] {
            if !f.land[nb] { hs += md(d.ts[nb] - d.ts[c], OCEAN_K * DT, 1000) }
        }
    }

    // rivers: a sixteenth of each land cell's river moves one step a tick
    let (mut soil, mut sea) = (s.soil[c], s.sea[c]);
    let mut river = if land { s.river[c] - s.river[c] / 16 } else { 0 };
    for nb in [w, e, so, no] {
        if f.land[nb] && f.next[nb] as usize == c {
            let moved = s.river[nb] / 16;
            if land { river += moved } else { sea += moved }
        }
    }

    // temperatures now
    let t1 = layer_t(h1, m1, GZ1);
    let t2 = layer_t(h2, m2, GZ2);
    let ts = surface_t(hs, land);

    // sunlight: 16 % reflected by cloud, 8 % absorbed aloft, 12 % below
    let sun_top = f.insol[day * n + j] * DT / 1000;
    let a2 = sun_top * 8 / 100;
    let a1 = sun_top * 12 / 100;
    let at_ground = sun_top - sun_top * 16 / 100 - a1 - a2;
    let icy = if land { ts < 271_000 } else { ts < 271_200 };
    let albedo = if icy { 550 } else if land { 200 } else { 60 };
    let a_s = at_ground * (1000 - albedo) / 1000;
    h1 += a1;
    h2 += a2;
    hs += a_s;
    let sun = a1 + a2 + a_s;

    // infrared: grey two-layer, the lower layer's emissivity rising with vapour
    let eps1 = (EPS1 + q / 20_000).min(960);
    let eps2 = EPS2;
    let up0 = emit(ts, 1000);
    let e1 = emit(t1, eps1);
    let e2 = emit(t2, eps2);
    let ab1 = md(up0, eps1, 1000);
    let up1 = up0 - ab1 + e1;
    let ab2 = md(up1, eps2, 1000);
    let olr = up1 - ab2 + e2;
    let ab1d = md(e2, eps1, 1000);
    let dn1 = e2 - ab1d + e1;
    hs += dn1 - up0;
    h1 += ab1 + ab1d - 2 * e1;
    let rad2 = ab2 - 2 * e2;
    h2 += rad2;

    // surface wind speed (mm/s), with a gustiness floor
    let speed = 5_000 + ((u1[c].abs() + u1[e].abs() + v1[c].abs() + v1[no].abs()) / 2) / 1000;

    // sensible heat between the ground and the lower layer, which is
    // extrapolated down to the ground at 6.5 K/km
    let ta = t1 + 6_500 * (2_800 - f.zs[c]) / 1000;
    let k = KSH + speed / 1000;
    let k = if ts > ta { 3 * k } else { k };
    let sh = md(ts - ta, k * DT, 1000);
    hs -= sh;
    h1 += sh;

    // evaporation (sea, or the soil bucket)
    let q1_ppm = md(q, 19_620, m1);
    let dq = (qs_at(&f.qs, ts) - q1_ppm * 3 / 2).max(0);
    let mut ev = md(speed * dq, 78 * DT, 100_000_000);
    if land { ev = md(ev, soil, SOIL_CAP).min(soil); soil -= ev } else { ev = ev.min(sea); sea -= ev }
    q += ev;
    hs -= LAT * ev;

    // large-scale condensation in the lower layer
    let qsat1 = md(qs_at(&f.qs, t1) * 4 / 3, m1, 19_620);
    if q > qsat1 {
        let cond = (q - qsat1) / 2;
        q -= cond;
        h1 += LAT * cond;
        rain += cond;
    }

    // convection (Betts–Miller-like): where the lower layer's moist static
    // energy beats the upper layer's dry static energy, a notional updraft
    // carries it up and compensating descent brings upper air down. Net:
    // the lower layer's vapour rains out, its latent heat warms the upper
    // layer, and the dry exchange warms the lower layer.
    let s1 = md(h1, G_MM, m1);
    let s2 = md(h2, G_MM, m2);
    let mse1 = s1 + md(q, LAT * G_MM, m1);
    let inst = mse1 - s2;
    if inst > 0 {
        let xc = md(m1, inst.min(D_SCALE) * DT, D_SCALE * TAU_C); // notional mPa
        let qx = md(q, xc, m1);
        let dry = md(xc, s2 - s1, G_MM); // J/m² down to the lower layer
        q -= qx;
        h1 += dry;
        h2 += LAT * qx - dry;
        rain += qx;
    }
    // rain reaches the ground
    if land {
        soil += rain;
        if soil > SOIL_CAP { river += soil - SOIL_CAP; soil = SOIL_CAP }
    } else {
        sea += rain;
    }

    // kinetic energy comes from (and friction returns it to) the layer's heat
    let dk1 = ke(m1, u1[c], v1[c]) - ke(s.m1[c], s.u1[c], s.v1[c]);
    let dk2 = ke(m2, u2[c], v2[c]) - ke(s.m2[c], s.u2[c], s.v2[c]);
    h1 -= dk1;
    h2 -= dk2;

    [m1, m2, h1, h2, q, hs, soil, sea, river, sun, olr, rain, dk1 + dk2]
}
