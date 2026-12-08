//! Bucket stores under the surface layer: soil water and groundwater.
//!
//! Per column, two stores beside the surface water (`Grid::m`):
//! - **soil water** `w` (µg) in a soil layer `depth` thick with porosity
//!   `theta_s`; it fills by infiltration and drains by percolation;
//! - **groundwater** `g` (µg) in an aquifer below it, whose water table
//!   gives a head; it flows sideways between columns by Darcy's law, and
//!   seeps out to the surface where the table reaches the ground.
//!
//! Rates (all per column, one integer transfer each, so the books stay exact):
//! - **Infiltration**, Green–Ampt (1911): f = Ks·(1 + ψ·Δθ/F), with F the
//!   water in the soil above its residual content (cumulative infiltration
//!   for a soil that started at residual), limited by the surface water and
//!   the soil's room.
//! - **Percolation** to groundwater: Ks·((θ − θ_fc)/(θ_s − θ_fc))², a
//!   gravity drainage above field capacity.
//! - **Darcy** between columns: K_aq·b̄·Δhead/dx across each face, with b̄
//!   the mean saturated thickness; the sender is limited to what it holds.
//! - **Seepage**: groundwater above the aquifer's top (the ground) leaves to
//!   the surface.
//! - **Evaporation** from the surface water and the soil at a potential rate
//!   given by the caller (from the weather), the soil's scaled by θ/θ_fc;
//!   booked as leaving to the air.
//!
//! Units: masses in the grid's mass unit (µg unless `Grid::with_mass_unit`), lengths µm (depths, heads) or mm (dx), time ms,
//! conductivities nm/s, contents in thousandths.

use crate::Grid;

#[derive(Clone, Copy, Debug)]
pub struct SoilType {
    /// Soil layer thickness, µm.
    pub depth: i64,
    /// Saturated, field-capacity and residual water content, thousandths.
    pub theta_s: i64,
    pub theta_fc: i64,
    pub theta_r: i64,
    /// Saturated hydraulic conductivity, nm/s.
    pub ks: i64,
    /// Green–Ampt wetting-front suction head, µm.
    pub psi: i64,
}

impl SoilType {
    /// A loam (Rawls, Brakensiek & Miller 1983 table: Ks 3.4 mm/h, ψ 88.9 mm,
    /// porosity 0.463, residual 0.027; field capacity ~0.27).
    pub const LOAM: SoilType = SoilType { depth: 1_000_000, theta_s: 463, theta_fc: 270, theta_r: 27, ks: 944, psi: 88_900 };
    /// A sand (Ks 117.8 mm/h, ψ 49.5 mm, porosity 0.437, residual 0.020).
    pub const SAND: SoilType = SoilType { depth: 1_000_000, theta_s: 437, theta_fc: 100, theta_r: 20, ks: 32_722, psi: 49_500 };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SoilBooks { pub infiltrated: i128, pub percolated: i128, pub seeped: i128, pub evaporated: i128 }

pub struct Soil {
    pub ty: SoilType,
    /// Soil water per column, µg.
    pub w: Vec<i64>,
    /// Groundwater per column, µg.
    pub g: Vec<i64>,
    /// Aquifer: its base (µm) and its porosity (thousandths), and its
    /// conductivity (nm/s). Its top is the bottom of the soil.
    pub base: Vec<i64>,
    pub aq_porosity: i64,
    pub aq_k: i64,
    /// Where each column's soil starts (its lowest ground, µm).
    pub ground: Vec<i64>,
    pub books: SoilBooks,
}

impl Soil {
    /// Soil and an aquifer `aq_thick` µm deep under every column of `grid`,
    /// starting at residual soil water and an empty aquifer.
    pub fn new(grid: &Grid, ty: SoilType, aq_thick: i64, aq_porosity: i64, aq_k: i64) -> Soil {
        let n = grid.m.len();
        let a = grid.col_area();
        let ground: Vec<i64> = (0..n).map(|c| grid.cells[c].z[0]).collect();
        let base = ground.iter().map(|z| z - ty.depth - aq_thick).collect();
        Soil { ty, w: vec![ty.theta_r * ty.depth / 1_000 * a; n], g: vec![0; n], base, aq_porosity, aq_k, ground, books: SoilBooks::default() }
    }

    /// Mass units per µm of water over a column (µg at the grid's default unit).
    fn area(grid: &Grid) -> i64 { grid.col_area() }

    /// Soil water content, thousandths.
    pub fn theta(&self, grid: &Grid, c: usize) -> i64 { self.w[c] * 1_000 / (self.ty.depth * Self::area(grid)) }

    /// The water table's height, µm.
    pub fn head(&self, grid: &Grid, c: usize) -> i64 { self.base[c] + self.g[c] * 1_000 / (self.aq_porosity * Self::area(grid)) }

    /// Groundwater capacity of a column (up to the bottom of the soil), µg.
    fn g_cap(&self, grid: &Grid, c: usize) -> i64 { (self.ground[c] - self.ty.depth - self.base[c]) * self.aq_porosity / 1_000 * Self::area(grid) }

    /// The water in all three stores, µg.
    pub fn total(&self, grid: &Grid) -> i128 {
        grid.total() + self.w.iter().map(|&v| v as i128).sum::<i128>() + self.g.iter().map(|&v| v as i128).sum::<i128>()
    }

    /// One step of `dt` ms after the surface layer's step. `evap_um_per_h`
    /// is the potential evaporation rate (µm of water per hour).
    pub fn step(&mut self, grid: &mut Grid, dt: i64, evap_um_per_h: i64) {
        let ty = self.ty;
        let a = Self::area(grid);
        let n = grid.m.len();
        let cap_w = ty.theta_s * ty.depth / 1_000 * a;
        let res_w = ty.theta_r * ty.depth / 1_000 * a;
        let fc_w = ty.theta_fc * ty.depth / 1_000 * a;
        for c in 0..n {
            // Infiltration (Green–Ampt).
            let f_depth = ((self.w[c] - res_w) / a).max(1_000); // µm, at least 1 mm
            let dtheta = ty.theta_s - ty.theta_r;
            let rate = ty.ks as i128 * (1_000 * f_depth as i128 + ty.psi as i128 * dtheta as i128) / (1_000 * f_depth as i128); // nm/s
            let want = (rate * a as i128 * dt as i128 / 1_000_000) as i64;
            let inf = want.min(grid.m[c]).min((cap_w - self.w[c]).max(0)).max(0);
            grid.m[c] -= inf;
            self.w[c] += inf;
            self.books.infiltrated += inf as i128;
            // Percolation above field capacity.
            if self.w[c] > fc_w {
                let x = (self.w[c] - fc_w) as i128 * 1_000 / (cap_w - fc_w) as i128; // thousandths
                let perc = (ty.ks as i128 * x * x / 1_000_000 * a as i128 * dt as i128 / 1_000_000) as i64;
                let perc = perc.min(self.w[c] - fc_w).min((self.g_cap(grid, c) - self.g[c]).max(0)).max(0);
                self.w[c] -= perc;
                self.g[c] += perc;
                self.books.percolated += perc as i128;
            }
            // Evaporation: open water at the potential rate, then the soil.
            if evap_um_per_h > 0 {
                let pot = evap_um_per_h * a / 1_000 * dt / 3_600; // µg this step
                let from_open = pot.min(grid.m[c]);
                grid.m[c] -= from_open;
                let soil = ((pot - from_open) as i128 * self.theta(grid, c).min(ty.theta_fc) as i128 / ty.theta_fc as i128) as i64;
                let soil = soil.min(self.w[c] - res_w).max(0);
                self.w[c] -= soil;
                self.books.evaporated += (from_open + soil) as i128;
            }
        }
        // Groundwater: Darcy between columns, from the previous heads.
        let heads: Vec<i64> = (0..n).map(|c| self.head(grid, c)).collect();
        let (nx, ny) = (grid.nx, grid.ny);
        let mut flow = Vec::new(); // (from, to, mass)
        for c in 0..n {
            let (i, j) = (c % nx, c / nx);
            for d in [if i + 1 < nx { Some(c + 1) } else { None }, if j + 1 < ny { Some(c + nx) } else { None }].into_iter().flatten() {
                let (ha, hb) = (heads[c], heads[d]);
                if ha == hb { continue }
                let (from, to) = if ha > hb { (c, d) } else { (d, c) };
                let b = ((heads[c] - self.base[c]).max(0) + (heads[d] - self.base[d]).max(0)) / 2; // µm
                // K·b·(Δh/dx)·width·dt with width = dx: K (nm/s)·b (µm)·Δh (µm)·dt (ms)/10¹² µg.
                let q = self.aq_k as i128 * b as i128 * (ha - hb).abs() as i128 * dt as i128 / (1_000_000_000_000i128 << grid.mass_shift);
                flow.push((from, to, q as i64));
            }
        }
        // Limit each sender to what it holds.
        let mut out = vec![0i64; n];
        for &(f, _, q) in &flow { out[f] += q }
        for (f, t, q) in flow {
            let q = if out[f] > self.g[f] { (q as i128 * self.g[f] as i128 / out[f] as i128) as i64 } else { q };
            self.g[f] -= q;
            self.g[t] += q;
        }
        // Seepage: groundwater above the aquifer's top comes out at the surface.
        for c in 0..n {
            let over = self.g[c] - self.g_cap(grid, c);
            if over > 0 { self.g[c] -= over; grid.m[c] += over; self.books.seeped += over as i128 }
        }
    }
}

/// Green–Ampt's cumulative infiltration under ponding from a soil at
/// residual content, F(t) solving F − ψΔθ·ln(1 + F/ψΔθ) = Ks·t (metres,
/// seconds). For tests.
pub fn green_ampt_f(ks_m_s: f64, psi_m: f64, dtheta: f64, t: f64) -> f64 {
    let pd = psi_m * dtheta;
    let mut f = (ks_m_s * t).max(1e-6);
    for _ in 0..200 { f = ks_m_s * t + pd * (1.0 + f / pd).ln() }
    f
}
