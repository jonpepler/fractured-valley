//! Work order 9 (brief 17, build item 1): the 3-D shower. Moist buoyant
//! air (`air3d` + `moist3d`) over the generated valley, coupled at the
//! ground to brief 14's stores: surface water (`Grid`), its enthalpy and
//! snowpack (`ice::Frost`), and soil water (`soil::Soil`, used as the
//! source of evaporation from land).
//!
//! **The surface (prescribed by time of day; 17.4's radiation is not in).**
//! Each column's available energy is `Q = Q₀·max(0, n̂·ŝ)`: the sun's
//! direction ŝ at latitude 45° N at an equinox, from a table per minute,
//! against the ground's normal n̂ from the terrain (so slopes facing the
//! sun get more). It splits into sensible heat H and evaporation LE by a
//! Bowen ratio β = H/LE: 0.1 over standing water, and from 0.2 (soil at
//! field capacity) to 2.0 (soil at its residual water) over land. H goes
//! into the column's lowest air cell; LE evaporates water, first from the
//! surface water (with its enthalpy), then from the soil.
//!
//! **Precipitation** that lands (`Moist::landed`) goes into the snowpack
//! (`Frost::snow`) if it is mostly ice or there is already snow, else into
//! the surface water (`Grid::m`), with exactly the energy it took out of
//! the air plus the water reference (`moist3d::h_ref`), which turns the
//! air's relative energy into brief 14's enthalpy from ice at 0 K. The
//! surface water then flows (`Grid::step`) and carries its enthalpy, face
//! by face, as `Frost::carry` does. The surface water's enthalpy is kept
//! here in i128 (`water_e`): `Frost::water_e` was i64, which overflowed
//! above ~46 mm of water on a 409.6 m column (deeper than the generated
//! river and lakes). WO8 has since made `Frost`'s enthalpies i128
//! (fractured-valley 2078988), so this copy can go back into `Frost`.
//!
//! **Books, every step, exact (checked in `bin/shower.rs` and the tests):**
//! - air: m unchanged (closed box); Σe + work = start + from the surface −
//!   to the ground; water q + qc + qr = start + evaporated − landed;
//! - ground: water in surface water, soil, groundwater and snow = start +
//!   landed − evaporated; enthalpy of surface water and snow = start +
//!   landed (as enthalpy) − what evaporation took from the surface water −
//!   heat carried over the edges;
//! - total water across air and ground is constant: what leaves one
//!   arrives in the other as the same integer.
//!
//! **Work order 10:** with `ground` set (`crate::ground3d`), the surface
//! energy balance, dew, infiltration and snowmelt replace the prescribed
//! surface below; with `Air::conv` and `Air::mix`, the plumes see the
//! surface fluxes and the wind drags on the ground. Without `ground` the
//! WO9 surface is unchanged (its runs reproduce bit for bit).
//!
//! Limits of the prescribed surface (WO9; `ground` lifts all but the first):
//! - soil water has no enthalpy in brief 14's model, so evaporation from
//!   soil takes the vapour's whole energy from the sun;
//! - the surface energy is prescribed, not drawn from the model air (no
//!   radiation yet, decision 17.4), and the ground has no heat store;
//! - infiltration is off (rain stays as surface water, so it shows as wet
//!   ground and evaporates later);
//! - snow is laid on the pack but not melted (the snowpack's heat exchange
//!   comes with radiation, brief 17's build item 3);
//! - no surface drag on the wind.

use crate::air3d::Air;
use crate::ice::Frost;
use crate::moist3d::{h_ref, Moist};
use crate::soil::{Soil, SoilType};
use crate::Grid;

#[derive(Clone, Copy, Debug, Default)]
pub struct SurfBooks {
    /// Sensible heat into the air, µJ.
    pub sensible: i128,
    /// Water evaporated into the air, µg: from surface water and from soil.
    pub evap_open: i128,
    pub evap_soil: i128,
    /// The vapour's energy as it entered the air (relative), µJ.
    pub evap_e_air: i128,
    /// Enthalpy that evaporation took out of the surface water, µJ.
    pub evap_e_ground: i128,
    /// Precipitation put into the surface water and the snowpack, µg, and
    /// the enthalpy it brought, µJ.
    pub landed_m: i128,
    pub landed_e: i128,
    pub landed_snow_m: i128,
    /// Heat carried over the surface water's edges, µJ.
    pub edge_e: i128,
}

pub struct Shower {
    pub air: Air,
    pub grid: Grid,
    /// The snowpack (brief 14's `Frost`; only its snow is used here).
    pub frost: Frost,
    pub soil: Soil,
    /// The surface water's enthalpy from ice at 0 K, µJ, per column. Kept
    /// in i128 here (see the module comment; `Frost` is now i128 too).
    pub water_e: Vec<i128>,
    /// Time of day, ms since midnight (local solar).
    pub t: i64,
    /// Peak available energy for a surface facing the sun, mW/m².
    pub q0: i64,
    /// Sun direction (east, north, up), millionths, per minute of the day.
    sun: Vec<[i64; 3]>,
    /// Ground normal per column (east, north, up), millionths.
    pub normal: Vec<[i64; 3]>,
    pub books: SurfBooks,
    /// Water standing on a column above which it counts as open water, in
    /// the grid's mass unit (µg by default).
    pub wet_min: i64,
    /// Precipitation landed but less than one of the grid's mass units, per
    /// column, µg (WO14; always 0 at the default unit).
    pub owed: Vec<i64>,
    /// Available energy per column last step, mW/m² (for reports and frames).
    pub q_last: Vec<i64>,
    /// WO10 item 3: when set, the surface energy balance, infiltration and
    /// snowmelt (`crate::ground3d`) replace the prescribed surface above.
    pub ground: Option<crate::ground3d::Ground>,
    /// WO13: the stochastic trigger (`crate::trig3d`), off when `None`.
    pub trig: Option<crate::trig3d::Trigger>,
    /// Sensible and latent flux per column this step, mW/m² (either surface).
    pub flux: Vec<(i64, i64)>,
}

impl Shower {
    /// Couples `air` (with `air.moist` set) to ground `grid` (same columns),
    /// ground heights `ground` per column (µm, for the normals), soil water
    /// per column as thousandths of field capacity, and water at `t_water` mK.
    pub fn new(air: Air, grid: Grid, ground: &[i64], soil_wet: &[i64], t_water: i64, t0: i64) -> Shower {
        assert!(air.moist.is_some());
        assert_eq!((grid.nx, grid.ny), (air.nx, air.ny));
        let frost = Frost::new(&grid, t_water);
        let mut soil = Soil::new(&grid, SoilType::LOAM, 4_000_000, 300, 1_000);
        let a = grid.col_area(); // mass units per µm over a column (µg at the default unit)
        let ty = soil.ty;
        let (res_w, fc_w) = (ty.theta_r * ty.depth / 1_000 * a, ty.theta_fc * ty.depth / 1_000 * a);
        for c in 0..soil.w.len() { soil.w[c] = res_w + ((fc_w - res_w) as i128 * soil_wet[c] as i128 / 1_000) as i64 }
        // Sun: latitude 45° N, declination 0 (equinox), local solar time.
        let lat = 45f64.to_radians();
        let sun = (0..24 * 60).map(|mi| {
            let h = ((mi as f64 / 60.0) - 12.0) * 15f64.to_radians();
            let s = [-h.sin(), -lat.sin() * h.cos(), lat.cos() * h.cos()];
            s.map(|v| (v * 1e6).round() as i64)
        }).collect();
        let (nx, ny, dx) = (air.nx, air.ny, air.dx as f64);
        let hgt = |i: isize, j: isize| ground[(j.clamp(0, ny as isize - 1) as usize) * nx + i.clamp(0, nx as isize - 1) as usize] as f64 / 1_000.0; // mm
        let normal = (0..nx * ny).map(|c| {
            let (i, j) = ((c % nx) as isize, (c / nx) as isize);
            let gx = (hgt(i + 1, j) - hgt(i - 1, j)) / (2.0 * dx);
            let gy = (hgt(i, j + 1) - hgt(i, j - 1)) / (2.0 * dx);
            let l = (1.0 + gx * gx + gy * gy).sqrt();
            [-gx / l, -gy / l, 1.0 / l].map(|v| (v * 1e6).round() as i64)
        }).collect();
        let n = nx * ny;
        let water_e = grid.m.iter().map(|&m| grid.ug(m as i128) * (crate::ice::C_ICE as i128 * crate::ice::T_M as i128 + crate::ice::L_F as i128 * 1_000 + crate::ice::C_WATER as i128 * (t_water - crate::ice::T_M) as i128) / 1_000_000).collect();
        Shower { air, grid, frost, soil, water_e, t: t0, q0: 600_000, sun, normal, books: SurfBooks::default(), wet_min: a / 1_000, owed: vec![0; n], q_last: vec![0; n], ground: None, trig: None, flux: vec![(0, 0); n] }
    }

    /// Each face's water carries its sender's enthalpy per µg (as
    /// `Frost::carry`, in i128). Returns what left over the edges.
    fn carry(&mut self, m_before: &[i64]) -> i128 {
        let (nx, ny) = (self.grid.nx, self.grid.ny);
        let we = &self.water_e;
        let spec = |c: usize, f: i64| -> i128 { if m_before[c] <= 0 { 0 } else { f as i128 * we[c] / m_before[c] as i128 } };
        let mut de = vec![0i128; nx * ny];
        let mut left = 0i128;
        for j in 0..ny { for i in 0..=nx {
            let f = self.grid.fx_m[j * (nx + 1) + i];
            if f == 0 { continue }
            let (l, r) = (if i > 0 { Some(j * nx + i - 1) } else { None }, if i < nx { Some(j * nx + i) } else { None });
            let e = if f > 0 { l.map(|c| spec(c, f)).unwrap_or(0) } else { -r.map(|c| spec(c, -f)).unwrap_or(0) };
            if let Some(c) = l { de[c] -= e } else { left -= e }
            if let Some(c) = r { de[c] += e } else { left += e }
        }}
        for j in 0..=ny { for i in 0..nx {
            let f = self.grid.fy_m[j * nx + i];
            if f == 0 { continue }
            let (l, r) = (if j > 0 { Some((j - 1) * nx + i) } else { None }, if j < ny { Some(j * nx + i) } else { None });
            let e = if f > 0 { l.map(|c| spec(c, f)).unwrap_or(0) } else { -r.map(|c| spec(c, -f)).unwrap_or(0) };
            if let Some(c) = l { de[c] -= e } else { left -= e }
            if let Some(c) = r { de[c] += e } else { left += e }
        }}
        for (c, d) in de.iter().enumerate() { self.water_e[c] += d }
        left
    }

    /// The ground's enthalpy: surface water and snowpack, µJ (and, with
    /// `ground`, its slab's heat above the deep temperature).
    pub fn ground_energy(&self) -> i128 {
        self.water_e.iter().sum::<i128>() + self.frost.snow_e.iter().map(|&v| v as i128).sum::<i128>() + self.ground.as_ref().map_or(0, |g| g.eg.iter().sum::<i128>())
    }

    /// What the ground's energy has gained since the start by its books, µJ:
    /// `ground_energy()` must equal its start plus this, every step.
    pub fn ground_energy_booked(&self) -> i128 {
        let b = self.books;
        let mut d = b.landed_e - b.evap_e_ground - b.edge_e;
        if let Some(g) = &self.ground { let gb = g.books; d += gb.rad_in - gb.sensible - gb.evap_e - gb.to_deep + gb.sub_in - gb.sub_out }
        d
    }

    /// Water the ground gave the air (net of dew), µg.
    pub fn evaporated(&self) -> i128 { self.books.evap_open + self.books.evap_soil + self.ground.as_ref().map_or(0, |g| g.books.evap_m) }

    pub fn moist(&self) -> &Moist { self.air.moist.as_ref().unwrap() }

    /// Water in the ground's stores, µg.
    pub fn ground_water(&self) -> i128 {
        let u = self.soil.total(&self.grid) + self.frost.ice.iter().map(|&v| v as i128).sum::<i128>() + self.frost.snow.iter().map(|&v| v as i128).sum::<i128>();
        self.grid.ug(u) + self.owed.iter().map(|&v| v as i128).sum::<i128>()
    }

    /// Water in the air, µg.
    pub fn air_water(&self) -> i128 { self.air.total().2 }

    /// One step of `dt` ms: surface fluxes, the air's step, landing, the ground's step.
    pub fn step(&mut self, dt: i64) {
        let (nx, ny) = (self.air.nx, self.air.ny);
        let a = self.grid.col_area();
        let sh = self.grid.mass_shift;
        let ty = self.soil.ty;
        let (res_w, fc_w) = (ty.theta_r * ty.depth / 1_000 * a, ty.theta_fc * ty.depth / 1_000 * a);
        let s = self.sun[((self.t / 60_000) as usize) % self.sun.len()];
        // ---- surface fluxes ----
        let mut mo = self.air.moist.take().unwrap();
        if let Some(mut g) = self.ground.take() {
            g.surface(&mut self.air, &mut mo, &mut self.grid, &mut self.water_e, &mut self.frost, &mut self.soil, s, &self.normal, self.wet_min, dt);
            for c in 0..nx * ny { self.q_last[c] = g.rn[c]; self.flux[c] = g.flux[c] }
            if let Some(cv) = self.air.conv.as_mut() {
                // The plumes' trigger sees the surface's sensible and latent fluxes.
                for c in 0..nx * ny { cv.surface[c] = (g.flux[c].0.max(0), g.flux[c].1.max(0)) }
            }
            self.ground = Some(g);
        } else {
        if let Some(cv) = self.air.conv.as_mut() { cv.surface.iter_mut().for_each(|v| *v = (0, 0)) }
        self.flux.iter_mut().for_each(|v| *v = (0, 0));
        for c in 0..nx * ny {
            let Some(i) = mo.bottom[c] else { self.q_last[c] = 0; continue };
            let nrm = self.normal[c];
            let cosi = ((nrm[0] * s[0] + nrm[1] * s[1] + nrm[2] * s[2]) / 1_000_000).max(0);
            let q = self.q0 * cosi / 1_000_000; // mW/m²
            self.q_last[c] = q;
            if q == 0 { continue }
            let open = self.grid.m[c] > self.wet_min;
            // Bowen ratio β, thousandths.
            let beta = if open { 100 } else {
                let wet = ((self.soil.w[c] - res_w) as i128 * 1_000 / (fc_w - res_w) as i128).clamp(0, 1_000) as i64;
                200 + 1_800 * (1_000 - wet) / 1_000
            };
            let e_q = (q as i128 * a as i128 * dt as i128 / 1_000_000) as i64; // µJ
            let le = (e_q as i128 * 1_000 / (1_000 + beta) as i128) as i64;
            let h = e_q - le;
            // The plumes' trigger sees the surface fluxes (`conv3d`), mW/m².
            let lm = (q as i128 * 1_000 / (1_000 + beta) as i128) as i64;
            self.flux[c] = (q - lm, lm);
            if let Some(cv) = self.air.conv.as_mut() { cv.surface[c] = (q - lm, lm) }
            // Evaporation: the latent heat at the air's temperature.
            let (t, _) = mo.temp(&self.air, i);
            let l = crate::moist3d::L0 - (crate::moist3d::CW - crate::moist3d::CV) * t / 1_000; // J/kg
            let want = (le as i128 * 1_000 / l as i128) as i64 >> sh; // whole mass units
            let from_open = want.min(self.grid.m[c]);
            let from_soil = (want - from_open).min((self.soil.w[c] - res_w).max(0));
            if from_open > 0 {
                let e_w = self.water_e[c] * from_open as i128 / self.grid.m[c] as i128;
                self.grid.take(c, from_open);
                self.water_e[c] -= e_w;
                self.books.evap_e_ground += e_w;
                self.books.evap_open += self.grid.ug(from_open as i128);
            }
            if from_soil > 0 {
                self.soil.w[c] -= from_soil;
                self.soil.books.evaporated += from_soil as i128;
                self.books.evap_soil += self.grid.ug(from_soil as i128);
            }
            let m = (from_open + from_soil) << sh; // µg
            let ev = if m > 0 { mo.vapour_energy(&self.air, i, m) } else { 0 };
            self.air.q[i] += m;
            self.air.e[i] += h + ev;
            self.books.sensible += h as i128;
            self.books.evap_e_air += ev as i128;
            mo.books.from_surface_e += (h + ev) as i128;
            mo.books.from_surface_m += m as i128;
        }
        }
        // ---- WO13: the stochastic trigger (zero-sum, after the surface) ----
        if let Some(mut tg) = self.trig.take() {
            tg.apply(&mut self.air, &mo, &self.flux, self.t, dt);
            if let Some(cv) = self.air.conv.as_mut() { if tg.a_conv != 0 { cv.mult = Some(tg.conv_mult()) } }
            self.trig = Some(tg);
        }
        self.air.moist = Some(mo);
        // ---- the air ----
        self.air.step(dt);
        // ---- precipitation into the ground's stores ----
        let mo = self.air.moist.as_ref().unwrap();
        for c in 0..nx * ny {
            let (m, el, f) = mo.landed[c];
            if m == 0 { continue }
            let e = el + h_ref(m); // enthalpy from ice at 0 K
            // Whole mass units go into the stores; less than a unit waits in
            // `owed` (counted as ground water), its energy already with the store.
            let tot = self.owed[c] + m;
            let u = tot >> sh;
            self.owed[c] = tot - (u << sh);
            if f >= 500 || self.frost.snow[c] > 0 {
                self.frost.snow[c] += u; self.frost.snow_e[c] += e as i128;
                self.books.landed_snow_m += m as i128;
            } else {
                self.grid.m[c] += u; self.water_e[c] += e as i128;
            }
            self.grid.books.rain += u as i128;
            self.frost.books.precip_m += u as i128; self.frost.books.precip_e += e as i128;
            self.books.landed_m += m as i128; self.books.landed_e += e as i128;
        }
        // ---- snowmelt and infiltration (WO10) ----
        if let Some(mut g) = self.ground.take() { g.below(&mut self.grid, &mut self.water_e, &mut self.frost, &mut self.soil, dt); self.ground = Some(g) }
        // ---- the ground: surface water flows, carrying its enthalpy ----
        let mut left = dt;
        while left > 0 {
            let gdt = self.grid.cfl_ms().min(left);
            let m_before = self.grid.m.clone();
            self.grid.step(gdt);
            self.books.edge_e += self.carry(&m_before);
            left -= gdt;
        }
        // Snow is put on the pack (above) but not melted here: the
        // snowpack's heat exchange is build item 2 (with radiation, 17.4).
        self.t += dt;
    }
}

// Checkpoints (WO14): every field, read-only (`crate::ck`).
crate::ck_fields!(Shower { air, grid, frost, soil, water_e, t, q0, sun, normal, books, wet_min, owed, q_last, ground, trig, flux });
