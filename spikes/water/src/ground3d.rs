//! Work order 10, item 3: the ground under the 3-D air, replacing WO9's
//! prescribed surface energy with a surface energy balance per column, and
//! coupling the air to brief 14's stores (WO8's code, through its public
//! functions only): infiltration into the soil and groundwater
//! (`Soil::step`, Green–Ampt), and melting of the snowpack (`Frost::snow`,
//! `snow_e`, with `ice`'s enthalpy functions and `Frost`'s drainage rule).
//! The wind's drag on the ground is in `mix3d`.
//!
//! **Radiation (decision 17.4, the surface end of the column).** Decision
//! 10.9.1's quiet-land column is not built yet, so this is written as the
//! surface end of 17.4's column, with fv-core's own sky:
//! - sunlight `S = S₀τ·cos i·T_cloud`: S₀τ = 1 020 W/m² (1 361 W/m² through
//!   a clear sky's transmission of 0.75), cos i from the sun's direction and
//!   the ground's normal, and the model's own cloud above the column
//!   shading it, `T_cloud = 1/(1 + ¾(1 − g)τ_c)` (two-stream for a
//!   conservative scattering layer, Meador & Weaver 1980), τ_c = 3·LWP/(2ρ_w
//!   r_e) with r_e = 10 µm (Stephens 1978), g = 0.85;
//! - the sky's longwave: σT_sky⁴ with `fv_core::rad::sky_temperature`
//!   (Swinbank 1963) of the lowest air, blended toward σT_air⁴ by the cloud
//!   cover n = LWP/(LWP + 10 g/m²);
//! - the surface's own emission σT_s⁴ (ε = 1); albedo 0.2 (land), 0.06
//!   (water), 0.8 (snow).
//!
//! **Turbulent fluxes**, bulk (Garratt 1992): H = ρc_p·C_h·U·(T_s − T_a −
//! g z₁/c_p) and E = ρ·C_h·U·β·(q_s(T_s) − q_a), with C_h the neutral
//! (κ/ln(z₁/z₀))² of the lowest air cell, U = √(|V|² + (2 m/s)²) (a
//! constant gust floor, day and night: a stand-in, not Beljaars 1995's
//! form, whose gust is 1.2·w* and so 0 in stable air; the planet's
//! sphere.rs has that form), with Louis's stability functions
//! (Louis 1979; constants b = c = d = 5 of Louis, Tiedtke & Geleyn 1982)
//! stability correction, β the soil's wetness ((θ − θ_r)/(θ_fc − θ_r))
//! through a surface resistance r_s,min/β (none over water and snow). E < 0 is dew (frost below 0 °C): vapour leaves
//! the air onto the ground. Evaporation is drawn from standing water, then
//! snow (sublimation), then soil.
//!
//! **The ground's heat.** A surface slab per column, heat capacity C =
//! 10⁵ J/(m²·K) (the diurnal skin of moist soil), restored toward a deep
//! temperature with the force-restore flux G = C·(2π/1 day)·(T_g − T_d)
//! (Deardorff 1978, *J. Geophys. Res.* 83, 1889–1903). Under snow the
//! surface is the snowpack: its net energy goes into `snow_e`, and liquid
//! beyond what the pack holds drains into the surface water at the melting
//! point, as `Frost` does it.
//!
//! **Books, exact (each exchange one integer):** the slab's energy, the
//! surface water's and the snow's enthalpy (from ice at 0 K) change only by:
//! net radiation in; H and the vapour's enthalpy to the air (or back, as
//! dew); the deep flux; precipitation landed; water entering the subsurface
//! (infiltration, with its enthalpy) or leaving it (seepage, and the soil
//! water that evaporates, both at the deep temperature: soil water has no
//! enthalpy in brief 14's model, so the subsurface is an energy reservoir at
//! T_d); and heat carried over the edges. Evaporated vapour enters the air
//! with exactly the energy the ground gave it (less the water reference).

use crate::air3d::{Air, G_MM};
use crate::ice::{e_im, e_lm, e_water, state, Frost, L_F, T_M};
use crate::moist3d::{h_ref, Moist, CPD};
use crate::soil::Soil;
use crate::Grid;

#[derive(Clone, Copy, Debug, Default)]
pub struct GroundBooks {
    /// Net radiation absorbed by the ground (slab and snow), µJ.
    pub rad_in: i128,
    /// Sensible heat to the air, µJ.
    pub sensible: i128,
    /// Water evaporated (− dew) into the air, µg, and its enthalpy from
    /// 0 K, µJ (what the ground gave; the air gets it less `h_ref`).
    pub evap_m: i128,
    pub evap_e: i128,
    /// Dew and frost deposited, µg (included, negatively, in `evap_m`).
    pub dew_m: i128,
    /// To the deep ground, µJ.
    pub to_deep: i128,
    /// Enthalpy of water that went into the subsurface (infiltration), and
    /// that came out of it (seepage, and soil water that evaporated), µJ.
    pub sub_out: i128,
    pub sub_in: i128,
    /// Snow melted and drained into the surface water, µg.
    pub melt_m: i128,
}

pub struct Ground {
    /// Slab heat capacity, J/(m²·K); restoring period, ms; deep temperature
    /// and the slab's reference, mK.
    pub c_slab: i64,
    pub tau_ms: i64,
    pub t_deep: i64,
    /// The slab's energy above C·A·T_deep, µJ, per column.
    pub eg: Vec<i128>,
    /// Neutral transfer coefficient per column, ppm, and roughness, mm.
    pub ch_ppm: Vec<i64>,
    pub z0_mm: Vec<i64>,
    /// Sunlight through a clear sky at normal incidence, mW/m².
    pub sun_mw: i64,
    /// Albedo of land, water and snow, thousandths.
    pub albedo: [i64; 3],
    pub books: GroundBooks,
    /// Surface temperature and net radiation per column last step (reports).
    pub ts: Vec<i64>,
    pub rn: Vec<i64>,
    /// Sensible and latent heat flux per column last step, mW/m².
    pub flux: Vec<(i64, i64)>,
    pub ns: u128,
}

/// σT⁴, mW/m², T in mK (as `ice`).
fn emit(t: i64) -> i64 { (5_670_374i128 * (t as i128).pow(4) / 100_000_000_000_000_000_000_000) as i64 }

impl Ground {
    /// For `air`'s columns with roughness `z0_mm`; the slab starts at, and
    /// is restored toward, `t_deep` mK.
    pub fn new(air: &Air, z0_mm: &[i64], t_deep: i64) -> Ground {
        let nz = air.nz;
        let n = air.nx * air.ny;
        let ch_ppm = (0..n).map(|c| {
            let Some(k) = (0..nz).find(|&k| !air.solid[c * nz + k]) else { return 0 };
            let z1 = (air.dz[k] / 2) as f64;
            let r = 0.4 / (z1 / z0_mm[c].max(1) as f64).ln().max(1.0);
            (r * r * 1e6).round() as i64
        }).collect();
        Ground {
            c_slab: 100_000, tau_ms: 86_400_000, t_deep, eg: vec![0; n], ch_ppm, z0_mm: z0_mm.to_vec(),
            sun_mw: 1_020_000, albedo: [200, 60, 800], books: GroundBooks::default(),
            ts: vec![t_deep; n], rn: vec![0; n], flux: vec![(0, 0); n], ns: 0,
        }
    }

    /// The slab's temperature in column c, mK.
    pub fn t_slab(&self, a_mm2: i128, c: usize) -> i64 { self.t_deep + (self.eg[c] * 1_000 / (self.c_slab as i128 * a_mm2)) as i64 }

    /// The ground's energy: slab, surface water and snow, µJ.
    pub fn energy(&self, water_e: &[i128], frost: &Frost) -> i128 {
        self.eg.iter().sum::<i128>() + water_e.iter().sum::<i128>() + frost.snow_e.iter().sum::<i128>()
    }

    /// Surface fluxes for one step, before the air's step. `sun`: the
    /// sun's direction (east, north, up) in millionths; `normal` per column.
    /// Vapour, heat and dew go into and out of each column's lowest air
    /// cell, booked in `mo.books` as the surface's (relative energy).
    #[allow(clippy::too_many_arguments)]
    pub fn surface(&mut self, air: &mut Air, mo: &mut Moist, grid: &mut Grid, water_e: &mut [i128], frost: &mut Frost, soil: &mut Soil,
                   sun: [i64; 3], normal: &[[i64; 3]], wet_min: i64, dt: i64) {
        let t0 = std::time::Instant::now();
        let (nx, ny, nz) = (air.nx, air.ny, air.nz);
        let a_mm2 = air.dx as i128 * air.dx as i128;
        let ty = soil.ty;
        // The ground's stores (surface water, soil, snow) are in the grid's
        // mass unit, 2^`sh` µg (WO12); the air's water is in µg. Whatever
        // crosses between them is a whole number of units.
        let sh = grid.mass_shift;
        let ug = |u: i64| (u as i128) << sh;
        let (res_w, fc_w) = (ty.theta_r * ty.depth / 1_000 * grid.col_area(), ty.theta_fc * ty.depth / 1_000 * grid.col_area());
        let joules = |q_mw: i64| -> i128 { q_mw as i128 * a_mm2 * dt as i128 / 1_000_000 }; // mW/m² over the column for dt → µJ
        for c in 0..nx * ny {
            let Some(i) = mo.bottom[c] else { continue };
            let k = i % nz;
            // ---- the air above ----
            let (ta, _) = mo.temp(air, i);
            let qa = (air.q[i] as i128 * 1_000_000_000 / air.m[i] as i128) as i64; // ppb
            let lwp = ((0..nz).map(|z| air.qc[c * nz + z] as i128).sum::<i128>() / a_mm2) as i64; // µg/mm² = g/m²
            let (x, y) = (c % nx, c / nx);
            let ub = (air.u[air.ui(x, y, k)] + air.u[air.ui(x + 1, y, k)]) / 2;
            let vb = if ny > 1 { (air.v[air.vi(x, y, k)] + air.v[air.vi(x, y + 1, k)]) / 2 } else { 0 };
            // Wind plus a constant 2 m/s gust floor, day and night: mm/s.
            // (A stand-in. Beljaars 1995, *Q. J. R. Meteorol. Soc.* 121,
            // 255–270, scales it as 1.2·w*, 0 in stable air; this spike
            // keeps one value, about a daytime w* of 1.7 m/s.)
            let speed = crate::mix3d::isqrt((ub as i128 * ub as i128 + vb as i128 * vb as i128 + 4_000_000) as u128) as i64;
            let rho_milli = (air.m[i] as i128 * 1_000 / (a_mm2 * air.dz[k] as i128)) as i64; // µg/mm³ = kg/m³; ·10³
            let z1 = air.dz[k] / 2; // mm above the ground
            // ---- the surface ----
            let snowy = frost.snow[c] > 0;
            let open = !snowy && grid.m[c] > wet_min;
            let ts = if snowy { state(ug(frost.snow[c]) as i64, frost.snow_e[c]).0.min(T_M) } else { self.t_slab(a_mm2, c) };
            let alb = if snowy { self.albedo[2] } else if open { self.albedo[1] } else { self.albedo[0] };
            // Sunlight with the cloud's shading.
            let nrm = normal[c];
            let cosi = ((nrm[0] * sun[0] + nrm[1] * sun[1] + nrm[2] * sun[2]) / 1_000_000).max(0);
            let t_cloud = 1_000_000i128 * 1_000_000 / (1_000_000 + 16_875 * lwp as i128); // ppm: 1/(1 + ¾·0.15·0.15·LWP)
            let s_in = (self.sun_mw as i128 * cosi as i128 / 1_000_000 * t_cloud / 1_000_000) as i64;
            // The sky's longwave: clear (Swinbank, fv-core) blended toward the air by cloud.
            let tsky = fv_core::rad::sky_temperature(&fv_core::rad::Sky::NIGHT, fv_core::units::Temperature(ta)).0;
            let n_ppm = (lwp as i128 * 1_000_000 / (lwp as i128 + 10)) as i64;
            let lw_in = (emit(tsky) as i128 * (1_000_000 - n_ppm) as i128 / 1_000_000 + emit(ta) as i128 * n_ppm as i128 / 1_000_000) as i64;
            let rn = s_in * (1_000 - alb) / 1_000 + lw_in - emit(ts);
            // Turbulent fluxes.
            let dth = ts - ta - G_MM * z1 / 1_000 / CPD; // mK: T_s − (T_a + g z₁/c_p)
            // Stability (Louis 1979, *Boundary-Layer Meteorol.* 17, 187–202;
            // b = c = d = 5 from Louis, Tiedtke & Geleyn 1982): unstable F = 1 + 2b|Ri|/(1 + 3bc·C_n·√(|Ri|z/z₀)),
            // at most 10; stable F = 1/(1 + 2b·Ri/√(1 + d·Ri)). Ri_b from
            // the surface and the lowest air; ppm.
            let cn = self.ch_ppm[c] as i128;
            let ri = -(G_MM as i128 * z1 as i128 * dth as i128 * 1_000_000 / (ta.max(1) as i128 * (speed as i128 * speed as i128))); // ppm
            let f = if ri < 0 {
                let sq = crate::mix3d::isqrt((-ri * z1 as i128 / self.z0_mm[c].max(1) as i128 * 1_000_000) as u128) as i128; // √(|Ri|z/z₀)·10⁶
                let den = 1_000_000 + 75 * cn * sq / 1_000_000;
                (1_000_000 + 10 * (-ri) * 1_000_000 / den).min(10_000_000)
            } else {
                let sq = crate::mix3d::isqrt(((1_000_000 + 5 * ri) * 1_000_000) as u128) as i128; // √(1 + 5Ri)·10⁶
                1_000_000i128 * 1_000_000 / (1_000_000 + 10 * ri * 1_000_000 / sq)
            };
            let ch = cn * f / 1_000_000;
            let h_mw = (rho_milli as i128 * CPD as i128 * ch * speed as i128 * dth as i128 / 1_000_000_000_000) as i64; // kg/m³·10³ · J/kgK · ppm · mm/s · mK → mW/m²
            let f_ice = if ts < T_M { 1_000 } else { 0 };
            let qs = mo.qsat(ts, k, f_ice);
            let beta = if snowy || open { 1_000 } else { ((soil.w[c] - res_w) as i128 * 1_000 / (fc_w - res_w).max(1) as i128).clamp(0, 1_000) as i64 };
            let dq = qs - qa;
            // Land evaporates through a surface resistance r_s = r_s,min/β
            // (Jarvis 1976; Noilhan & Planton 1989, *Mon. Wea. Rev.* 117,
            // 536–549: r_s,min ≈ 40–100 s/m for grass and crops; 60 here):
            // E = ρΔq/(r_a + r_s) = ρC_hUΔq·β/(β + C_hU·r_s,min). None over
            // water, snow, or for dew.
            let k = ch * speed as i128; // C_h·U, 10⁻⁹ m/s
            let fac = if snowy || open || dq < 0 { 1_000 } else if beta == 0 { 0 } else { 1_000 * beta as i128 * 1_000_000 / (beta as i128 * 1_000_000 + 60 * k) };
            // µg/(m²·s) = ρ·C_h·U·fac·Δq (kg/m³·10³ · ppm · mm/s · ‰ · ppb).
            let e_flux = rho_milli as i128 * k * fac * dq as i128 / 1_000_000_000_000_000;
            let mut m_ev = (e_flux * a_mm2 * dt as i128 / 1_000_000_000) as i64; // µg this step (− dew): µg/(m²s)·m²·s
            // Dew takes at most half the lowest cell's vapour (nothing negative),
            // in whole units of the ground's stores.
            m_ev = m_ev.max(-(air.q[i] / 2));
            if m_ev < 0 { m_ev = -((-m_ev >> sh) << sh) }
            // ---- energy and water ----
            let rad = joules(rn);
            let sens = joules(h_mw);
            self.books.rad_in += rad;
            self.books.sensible += sens;
            // What the surface store gives the air as vapour (abs. enthalpy), and where the water comes from.
            let (mut v_abs, mut store_e) = (0i128, 0i128); // vapour's enthalpy; part of it the water carried itself
            if m_ev > 0 {
                // Each store gives whole units (`from_*` in units; m_ev µg).
                let want = m_ev >> sh;
                let from_open = want.min(grid.m[c]);
                let from_snow = (want - from_open).min(frost.snow[c]);
                let from_soil = (want - from_open - from_snow).min((soil.w[c] - res_w).max(0));
                m_ev = (from_open + from_snow + from_soil) << sh;
                if from_open > 0 {
                    let e_w = water_e[c] * from_open as i128 / grid.m[c] as i128;
                    grid.take(c, from_open); water_e[c] -= e_w; store_e += e_w;
                }
                if from_snow > 0 {
                    let e_s = frost.snow_e[c] * from_snow as i128 / frost.snow[c] as i128;
                    frost.snow[c] -= from_snow; frost.snow_e[c] -= e_s; store_e += e_s;
                }
                if from_soil > 0 {
                    soil.w[c] -= from_soil; soil.books.evaporated += from_soil as i128;
                    let e_sub = e_water(ug(from_soil) as i64, self.t_deep);
                    self.books.sub_in += e_sub; store_e += e_sub;
                }
            }
            if m_ev != 0 {
                // The vapour's energy at the air's temperature (relative, without g·z, as WO9).
                let v_rel = mo.vapour_energy(air, i, m_ev);
                v_abs = v_rel as i128 + h_ref(m_ev) as i128;
                air.q[i] += m_ev;
                air.e[i] += v_rel;
                mo.books.from_surface_e += v_rel as i128;
                mo.books.from_surface_m += m_ev as i128;
                self.books.evap_m += m_ev as i128;
                self.books.evap_e += v_abs;
                if m_ev < 0 {
                    // Dew or frost lands on the surface water or the snow with the enthalpy it had.
                    let d = -m_ev >> sh; // units (m_ev is whole units, above)
                    self.books.dew_m += ug(d);
                    if snowy || ts < T_M { frost.snow[c] += d; frost.snow_e[c] -= v_abs } else { grid.m[c] += d; grid.books.rain += d as i128; water_e[c] -= v_abs }
                    v_abs = 0; store_e = 0; // the deposit holds its own energy; no latent term on the slab
                }
            }
            air.e[i] += sens as i64;
            mo.books.from_surface_e += sens;
            // The surface store takes the net: radiation − sensible − (vapour's enthalpy − what its water carried).
            let net = rad - sens - (v_abs - store_e);
            if snowy && frost.snow[c] > 0 {
                frost.snow_e[c] += net;
            } else {
                self.eg[c] += net;
            }
            // Force-restore toward the deep ground (the slab, also under snow).
            // C·A·ΔT (J/(m²K)·mm²·mK = 10⁻⁹ J·10⁻³… = µJ·10⁻³ after /10⁶ for mm²) · 2π·dt/τ, µJ.
            let tg = self.t_slab(a_mm2, c);
            let g = self.c_slab as i128 * a_mm2 * (tg - self.t_deep) as i128 / 1_000 * 6_283_185 * dt as i128 / (1_000_000 * self.tau_ms as i128);
            self.eg[c] -= g;
            self.books.to_deep += g;
            self.ts[c] = ts;
            self.rn[c] = rn;
            self.flux[c] = (h_mw, (e_flux * 5 / 2) as i64); // L ≈ 2.5 MJ/kg: µg/(m²s) → mW/m²
        }
        self.ns += t0.elapsed().as_nanos();
    }

    /// After the air's step and the landing of precipitation: the snowpack
    /// drains what it can't hold, and the soil takes in surface water
    /// (`Soil::step`); the enthalpy of water entering or leaving the
    /// subsurface is booked.
    pub fn below(&mut self, grid: &mut Grid, water_e: &mut [i128], frost: &mut Frost, soil: &mut Soil, dt: i64) {
        let t0 = std::time::Instant::now();
        let n = grid.m.len();
        let sh = grid.mass_shift;
        let ug = |u: i64| (u as i128) << sh;
        // Snowmelt: liquid beyond what the pack holds drains at the melting
        // point (as `Frost::step`).
        for c in 0..n {
            if frost.snow[c] <= 0 { continue }
            let liquid_e = frost.snow_e[c] - e_im(ug(frost.snow[c]) as i64);
            if liquid_e <= 0 { continue }
            let liquid = (((liquid_e * 1_000 / L_F as i128) >> sh).min(frost.snow[c] as i128)) as i64; // units
            let keep = frost.snow[c] * frost.snow_holds / 1_000;
            let drain = if liquid >= frost.snow[c] { frost.snow[c] } else { (liquid - keep).max(0) };
            if drain > 0 {
                let e = if drain == frost.snow[c] { frost.snow_e[c] } else { e_lm(ug(drain) as i64) };
                frost.snow[c] -= drain; frost.snow_e[c] -= e;
                grid.m[c] += drain; grid.books.rain += drain as i128; water_e[c] += e;
                self.books.melt_m += ug(drain);
            }
        }
        // Infiltration, percolation, groundwater and seepage (WO8's soil).
        let before = grid.m.clone();
        let rain0 = grid.books.rain;
        soil.step(grid, dt, 0);
        debug_assert_eq!(grid.books.rain, rain0);
        for c in 0..n {
            let d = grid.m[c] - before[c];
            if d < 0 {
                let e = if before[c] > 0 { water_e[c] * (-d) as i128 / before[c] as i128 } else { 0 };
                water_e[c] -= e;
                self.books.sub_out += e;
            } else if d > 0 {
                let e = e_water(ug(d) as i64, self.t_deep);
                water_e[c] += e;
                self.books.sub_in += e;
            }
        }
        self.ns += t0.elapsed().as_nanos();
    }
}
