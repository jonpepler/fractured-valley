//! Snow and ice by enthalpy (Voller & Cross 1981), per column of a `Grid`.
//!
//! Energies are enthalpies from ice at 0 K: water of mass m at T holds
//! m·c_i·T as ice, plus L_f once melted, plus c_w per kelvin above melting.
//! So freezing and melting are just where a column's enthalpy crosses a
//! line (decision 4.2: derived, never a hand-set threshold), and every
//! transfer moves one integer of mass and one of energy.
//!
//! Per column, beside the surface water `Grid::m` (liquid only, which flows):
//! - `water_e`: the liquid's enthalpy, µJ;
//! - `ice`: ice floating on it, µg, held at the melting point (isothermal
//!   ice), so its enthalpy is `ice · E_IM`;
//! - `snow`, `snow_e`: a snowpack (water equivalent, µg) and its enthalpy;
//!   its liquid part above a holding capacity drains into the surface water.
//!
//! Heat with the air (the weather's job; here a `Sky` given by the caller):
//! the surface's net radiation and turbulent exchange, linearised about the
//! air's temperature: Q = h·(T_eq − T_s) with h = h_conv + 4εσT³ and
//! T_eq = T_air + (absorbed sun + sky longwave − σT_air⁴)/h.
//! Under ice, the heat leaving the water passes through the ice first
//! (Stefan's law with a surface resistance): Q = (T_m − T_eq)/(h_ice/k_i + 1/h),
//! and it freezes Q/L_f of water a second.
//!
//! Units: µg, µJ, mK, mW/m², mm² (areas), ms. The stores (`ice`, `snow`,
//! the grid's water) are in the grid's mass unit (2^`mass_shift` µg, work
//! order 12); enthalpies are worked out on their µg, in i128.

use crate::Grid;

/// Melting point, mK.
pub const T_M: i64 = 273_150;
/// Specific heats, J/(kg·K), and latent heat of fusion, J/kg.
pub const C_ICE: i64 = 2_100;
pub const C_WATER: i64 = 4_186;
pub const L_F: i64 = 334_000;
/// Ice's conductivity (mW/(m·K)) and density (g/L).
pub const K_ICE: i64 = 2_220;
pub const RHO_ICE: i64 = 917;
/// σ·10²⁶ (W/(m²·K⁴) with T in mK).
const SIGMA_E26: i128 = 5_670_374;

/// Enthalpy of m µg of ice at T mK, µJ. Enthalpies are i128: liquid at
/// 0 °C is ≈ 907 µJ per µg, so an i64 overflows above ≈ 1·10¹⁶ µg (46 mm
/// on a 409.6 m column), far below what a coarse column's i64 mass holds.
pub fn e_ice(m: i64, t: i64) -> i128 { e_ice_w(m as i128, t) }
/// Of m µg at the melting point as ice, and as water.
pub fn e_im(m: i64) -> i128 { e_ice(m, T_M) }
pub fn e_lm(m: i64) -> i128 { e_lm_w(m as i128) }
/// Of m µg of water at T ≥ T_M.
pub fn e_water(m: i64, t: i64) -> i128 { e_water_w(m as i128, t) }

/// Temperature (mK) and liquid share (thousandths) of m µg holding e µJ.
pub fn state(m: i64, e: i128) -> (i64, i64) { state_w(m as i128, e) }

// The same for masses past i64 (a coarse column's, in µg).
fn e_ice_w(m: i128, t: i64) -> i128 { m * C_ICE as i128 * t as i128 / 1_000_000 }
fn e_im_w(m: i128) -> i128 { e_ice_w(m, T_M) }
fn e_lm_w(m: i128) -> i128 { e_im_w(m) + m * L_F as i128 / 1_000 }
fn e_water_w(m: i128, t: i64) -> i128 { e_lm_w(m) + m * C_WATER as i128 * (t - T_M) as i128 / 1_000_000 }
fn state_w(m: i128, e: i128) -> (i64, i64) {
    if m <= 0 { return (T_M, 0) }
    let (im, lm) = (e_im_w(m), e_lm_w(m));
    if e <= im { ((e * 1_000_000 / (m * C_ICE as i128)) as i64, 0) }
    else if e < lm { (T_M, ((e - im) * 1_000 / (lm - im)) as i64) }
    else { (T_M + ((e - lm) * 1_000_000 / (m * C_WATER as i128)) as i64, 1_000) }
}

/// What the air does to the surface this step.
#[derive(Clone, Copy, Debug)]
pub struct Sky {
    /// Air temperature, mK.
    pub t_air: i64,
    /// Sunlight reaching the surface and longwave from the sky, mW/m².
    pub sun: i64,
    pub sky_lw: i64,
    /// Turbulent exchange coefficient, mW/(m²·K).
    pub h_conv: i64,
    /// Precipitation, µm of water per hour, falling as snow if the air is
    /// at or below the melting point.
    pub precip_um_per_h: i64,
}

/// σT⁴, mW/m², T in mK.
fn emit(t: i64) -> i64 { (SIGMA_E26 * (t as i128).pow(4) / 100_000_000_000_000_000_000_000) as i64 }

#[derive(Clone, Copy, Debug, Default)]
pub struct HeatBooks {
    /// Energy into the columns from the air (− out), µJ.
    pub from_air: i128,
    /// Enthalpy brought by precipitation, µJ, and its mass, µg.
    pub precip_e: i128,
    pub precip_m: i128,
}

pub struct Frost {
    pub water_e: Vec<i128>,
    pub ice: Vec<i64>,
    /// The ice's enthalpy, µJ (at the melting point, so ≈ ice·E_IM; kept
    /// explicitly so every transfer is one exact integer).
    pub ice_e: Vec<i128>,
    pub snow: Vec<i64>,
    pub snow_e: Vec<i128>,
    /// Albedo of water, ice and snow, thousandths.
    pub albedo: [i64; 3],
    /// Liquid a snowpack holds before draining, thousandths of its mass.
    pub snow_holds: i64,
    pub books: HeatBooks,
    m_before: Vec<i64>,
    owed_precip: Vec<i64>,
}

impl Frost {
    /// Surface water of `grid` at `t_water` mK, no ice, no snow.
    pub fn new(grid: &Grid, t_water: i64) -> Frost {
        let n = grid.m.len();
        Frost {
            water_e: grid.m.iter().map(|&m| e_water_w(grid.ug(m as i128), t_water)).collect(),
            ice: vec![0; n], ice_e: vec![0; n], snow: vec![0; n], snow_e: vec![0; n],
            albedo: [60, 500, 800], snow_holds: 50, books: HeatBooks::default(),
            m_before: grid.m.clone(), owed_precip: vec![0; n],
        }
    }

    /// The water held as liquid, ice and snow, µg.
    pub fn water_total(&self, grid: &Grid) -> i128 {
        grid.total() + self.ice.iter().map(|&v| v as i128).sum::<i128>() + self.snow.iter().map(|&v| v as i128).sum::<i128>()
    }
    /// The enthalpy they hold, µJ.
    pub fn energy_total(&self) -> i128 {
        self.water_e.iter().sum::<i128>() + self.ice_e.iter().sum::<i128>() + self.snow_e.iter().sum::<i128>()
    }
    /// Ice thickness, µm.
    pub fn ice_um(&self, grid: &Grid, c: usize) -> i64 { (self.ice[c] as i128 * 1_000 / (RHO_ICE as i128 * grid.col_area() as i128)) as i64 }

    /// Call before `grid.step`: notes the masses so the step's flows can
    /// carry their heat.
    pub fn before_flow(&mut self, grid: &Grid) { self.m_before.copy_from_slice(&grid.m) }

    /// Call after `grid.step`: each face's mass carries its sender's
    /// enthalpy per µg (one integer per face; edge outflow leaves with its heat).
    pub fn carry(&mut self, grid: &Grid) -> i128 {
        let (nx, ny) = (grid.nx, grid.ny);
        let spec = |c: usize, f: i64| -> i128 { if self.m_before[c] <= 0 { 0 } else { f as i128 * self.water_e[c] / self.m_before[c] as i128 } };
        let mut de = vec![0i128; nx * ny];
        let mut left = 0i128;
        for j in 0..ny { for i in 0..=nx {
            let f = grid.fx_m[j * (nx + 1) + i];
            if f == 0 { continue }
            let (l, r) = (if i > 0 { Some(j * nx + i - 1) } else { None }, if i < nx { Some(j * nx + i) } else { None });
            let e = if f > 0 { l.map(|c| spec(c, f)).unwrap_or(0) } else { -r.map(|c| spec(c, -f)).unwrap_or(0) };
            if let Some(c) = l { de[c] -= e } else { left -= e }
            if let Some(c) = r { de[c] += e } else { left += e }
        }}
        for j in 0..=ny { for i in 0..nx {
            let f = grid.fy_m[j * nx + i];
            if f == 0 { continue }
            let (l, r) = (if j > 0 { Some((j - 1) * nx + i) } else { None }, if j < ny { Some(j * nx + i) } else { None });
            let e = if f > 0 { l.map(|c| spec(c, f)).unwrap_or(0) } else { -r.map(|c| spec(c, -f)).unwrap_or(0) };
            if let Some(c) = l { de[c] -= e } else { left -= e }
            if let Some(c) = r { de[c] += e } else { left += e }
        }}
        for (c, d) in de.iter().enumerate() { self.water_e[c] += d }
        left // energy that left over the edges (+ out)
    }

    /// Heat, freezing, melting and precipitation for `dt` ms.
    pub fn step(&mut self, grid: &mut Grid, sky: Sky, dt: i64) {
        // Mass units per µm over the column; enthalpies of a store of m units
        // are of its µg (m·2^sh), and a mass from an energy is rounded down to whole units.
        let a = grid.col_area();
        let sh = grid.mass_shift;
        let w = |m: i64| (m as i128) << sh;
        let e_ice = |m: i64, t: i64| e_ice_w(w(m), t);
        let e_im = |m: i64| e_im_w(w(m));
        let e_lm = |m: i64| e_lm_w(w(m));
        let e_water = |m: i64, t: i64| e_water_w(w(m), t);
        let state = |m: i64, e: i128| state_w(w(m), e);
        let t_air = sky.t_air;
        let h = sky.h_conv + (4 * SIGMA_E26 * (t_air as i128).pow(3) / 100_000_000_000_000_000_000) as i64; // + 4σT³, mW/m²K
        let net_rad_at_air = |albedo: i64| sky.sun * (1_000 - albedo) / 1_000 + sky.sky_lw - emit(t_air);
        let t_eq = |albedo: i64| t_air + net_rad_at_air(albedo) * 1_000 / h; // mK
        // µJ from mW/m² over a column for dt.
        let joules = |q_mw: i64| -> i128 { q_mw as i128 * (grid.dx as i128 * grid.dx as i128) * dt as i128 / 1_000_000 };
        for c in 0..grid.m.len() {
            // Precipitation, with the air's temperature, exactly owed.
            if sky.precip_um_per_h > 0 {
                self.owed_precip[c] += sky.precip_um_per_h * dt;
                let mm = self.owed_precip[c] / 3_600_000 * a;
                self.owed_precip[c] %= 3_600_000;
                if mm > 0 {
                    if t_air <= T_M {
                        let e = e_ice(mm, t_air);
                        self.snow[c] += mm; self.snow_e[c] += e;
                        self.books.precip_e += e;
                    } else {
                        let e = e_water(mm, t_air);
                        // Rain lands in the snowpack if there is one, else in the water.
                        if self.snow[c] > 0 { self.snow[c] += mm; self.snow_e[c] += e } else { grid.m[c] += mm; self.water_e[c] += e }
                        self.books.precip_e += e;
                    }
                    self.books.precip_m += mm as i128;
                }
            }
            if self.snow[c] > 0 {
                // The snowpack's surface exchanges with the air; it shades what's
                // under it. The step never carries the pack past T_eq (a thin
                // pack would otherwise overshoot and swing): q is clamped at the
                // enthalpy the pack would hold at T_eq.
                let (ts, _) = state(self.snow[c], self.snow_e[c]);
                let teq = t_eq(self.albedo[2]);
                let q = joules(h * (teq - ts) / 1_000);
                let at_eq = if teq <= T_M { e_ice(self.snow[c], teq) } else { e_water(self.snow[c], teq) };
                let q = if q > 0 { q.min((at_eq - self.snow_e[c]).max(0)) } else { q.max((at_eq - self.snow_e[c]).min(0)) };
                self.snow_e[c] += q;
                self.books.from_air += q;
                // Snow lying on liquid water warmer than the melting point takes
                // that warmth, as much as melting it needs.
                let spare = (self.water_e[c] - e_lm(grid.m[c])).max(0);
                let need = (e_lm(self.snow[c]) - self.snow_e[c]).max(0);
                let give = spare.min(need);
                if give > 0 { self.water_e[c] -= give; self.snow_e[c] += give }
                // Liquid beyond what the pack holds drains, at the melting point.
                let liquid_e = self.snow_e[c] - e_im(self.snow[c]);
                if liquid_e > 0 {
                    let liquid = ((liquid_e * 1_000 / L_F as i128) >> sh).min(i64::MAX as i128) as i64;
                    let liquid = liquid.min(self.snow[c]);
                    let keep = self.snow[c] * self.snow_holds / 1_000;
                    let drain = if liquid >= self.snow[c] { self.snow[c] } else { (liquid - keep).max(0) };
                    if drain > 0 {
                        let e = if drain == self.snow[c] { self.snow_e[c] } else { e_lm(drain) };
                        self.snow[c] -= drain; self.snow_e[c] -= e;
                        grid.m[c] += drain; self.water_e[c] += e;
                    }
                }
                continue;
            }
            let m = grid.m[c];
            if m <= 0 && self.ice[c] <= 0 { continue }
            let (tw, _) = state(m, self.water_e[c]);
            if self.ice[c] > 0 || tw <= T_M {
                // Water at the melting point under ice (or about to grow it):
                // heat leaves through the ice by Stefan's law.
                let hi = self.ice_um(grid, c);
                let g = (K_ICE as i128 * h as i128 * 1_000_000 / (hi as i128 * h as i128 + K_ICE as i128 * 1_000_000)) as i64; // mW/m²K
                let albedo = if self.ice[c] > 0 { self.albedo[1] } else { self.albedo[0] };
                let q_out = joules(g * (T_M - t_eq(albedo)) / 1_000); // µJ leaving the water through the ice
                // First any warmth above the melting point, then latent heat.
                let spare = (self.water_e[c] - e_lm(m)).max(0);
                if q_out > 0 {
                    let from_sensible = q_out.min(spare);
                    self.water_e[c] -= from_sensible;
                    let latent = q_out - from_sensible;
                    let freeze = ((latent * 1_000 / L_F as i128) >> sh).min(m as i128) as i64;
                    if freeze > 0 {
                        // Water at the melting point becomes ice at the melting point.
                        let e_move = e_lm(freeze);
                        grid.m[c] -= freeze; self.water_e[c] -= e_move;
                        let e_ice_add = e_im(freeze);
                        self.ice[c] += freeze; self.ice_e[c] += e_ice_add;
                        // e_lm − e_im of it left as heat.
                        let out = e_move - e_ice_add;
                        self.books.from_air -= from_sensible + out;
                    } else {
                        self.books.from_air -= from_sensible;
                    }
                } else if q_out < 0 {
                    // Warming: melt the ice first, then warm the water.
                    let gain = -q_out;
                    let melt = ((gain * 1_000 / L_F as i128) >> sh).min(self.ice[c] as i128) as i64;
                    let e_from_ice = if melt == self.ice[c] { self.ice_e[c] } else { self.ice_e[c] * melt as i128 / self.ice[c] as i128 };
                    let e_melt = (e_lm(melt) - e_from_ice).min(gain);
                    self.ice[c] -= melt; self.ice_e[c] -= e_from_ice;
                    grid.m[c] += melt; self.water_e[c] += e_from_ice + e_melt;
                    let rest = gain - e_melt;
                    self.water_e[c] += rest;
                    self.books.from_air += e_melt + rest;
                }
            } else {
                // Open water above freezing.
                let q = joules(h * (t_eq(self.albedo[0]) - tw) / 1_000);
                // Don't cool it past the melting point in one step: the rest freezes next step.
                let q = q.max(e_lm(m) - self.water_e[c]);
                self.water_e[c] += q;
                self.books.from_air += q;
            }
        }
    }
}

// Checkpoints (WO14): every field, read-only (`crate::ck`).
crate::ck_fields!(Frost { water_e, ice, ice_e, snow, snow_e, albedo, snow_holds, books, m_before, owed_precip });
