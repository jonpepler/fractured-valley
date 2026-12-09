//! Work order 9 (brief 17 D3, decision 17.3): moisture and bulk
//! microphysics for the 3-D coarse air (`crate::air3d`).
//!
//! **Three water fields**, carried by the air's face fluxes (`Air::q`,
//! `Air::qc`, `Air::qr`, µg): vapour, cloud (condensate that moves with the
//! air) and precipitation (condensate that also falls). Cloud and
//! precipitation are liquid or ice by temperature alone: the ice share `f`
//! ramps linearly from 0 at 0 °C to 1 at −20 °C (Grabowski 1998's
//! temperature split), so precipitation is rain, snow or a mix, and it
//! freezes and melts as its air crosses the ramp.
//!
//! **One energy, from 0 K** (decision 14.4). `Air::e` is the cell's total
//! energy relative to fixed references (µJ):
//!
//! ```text
//! e = m_d·(c_pd·T + g z − c_pd·θ₀)                         dry air
//!   + q_v·(c_v·T + L₀ + D + g z − H_W)                       vapour
//!   + (q_c + q_r)·((1−f)·(c_w·T + D) + f·c_i·T + g z − H_W)  condensate
//! ```
//!
//! with every water phase's enthalpy counted from ice at 0 K, as in
//! `crate::ice` (brief 14): ice `c_i·T`, liquid `c_w·T + D` with
//! `D = (c_i − c_w)·T_m + L_f`, vapour `c_v·T + L₀ + D`, where
//! `L₀` (fv-core's `LATENT_HEAT_VAPOUR`, 3 121 kJ/kg) is the latent heat
//! of vaporisation referenced to 0 K (Kirchhoff, decision 14.4: L(T) =
//! L₀ − (c_w − c_v)·T, 2 488 kJ/kg at 0 °C with c_v = 1 870). `H_W` is one constant subtracted from every water phase (so i64
//! holds a 409.6 m cell), a reference only: water's books are exact, so its
//! energy books are too. Phase changes move mass between fields at
//! constant `e`: the latent heat appears as warmth through the temperature
//! diagnosis, never as a separate source. Water carries `g z` like the air,
//! so falling precipitation heats the air it falls through (friction).
//!
//! **Each step after transport, per cell in a fixed order:**
//! 1. Saturation adjustment: Magnus saturation over water and over ice,
//!    blended by `f`, from integer tables per 0.1 K; one linearised
//!    Clausius–Clapeyron step `dm = (q_v − q_s)/(1 + L²q_s/(c_p R_v T²))`,
//!    evaporating no more cloud than there is.
//! 2. Kessler (1969) warm rain with Klemp & Wilhelmson's (1978)
//!    coefficients (applied to ice too, by the temperature split):
//!    autoconversion 10⁻³ s⁻¹ above 0.5 g/kg, accretion 2.2 s⁻¹·q_c·q_r^0.875,
//!    and precipitation evaporating (or subliming) into subsaturated air at
//!    (1 − RH)·q_r over 600 s, never past saturation.
//! 3. Fall: a share v_t·dt/dz of each cell's precipitation drops into the
//!    cell below with its energy; rain falls at 5 m/s and snow at 1 m/s
//!    (blended by `f`). From the lowest air cell it lands on the ground
//!    (`landed`), for the surface model to put into brief 14's stores.
//!
//! Every transfer is one integer of mass and one of energy, so air, water
//! and energy books are exact; masses never go negative.
//!
//! **Buoyancy** for the predictor: θ′ of the cell against the base state,
//! plus θ₀·(0.608·q_v′ − q_c − q_r) (virtual temperature and condensate
//! loading, mixing ratios against dry air).
//!
//! f64 appears only in the one-off tables (saturation, pressure, q^0.875),
//! which in the engine would be baked constants.

use crate::air3d::{Air, CP, G_MM, THETA0};

/// Specific heats, J/(kg·K): dry air (as `air3d`), vapour (fv-core's), liquid, ice.
pub const CPD: i64 = CP;
pub const CV: i64 = fv_core::substance::GAS_SPECIFIC_HEAT[fv_core::substance::Gas::Vapour as usize].0;
pub const CW: i64 = 4_186;
pub const CI: i64 = 2_100;
/// Latent heat of vaporisation referenced to 0 K (decision 14.4), and of fusion, J/kg.
pub const L0: i64 = fv_core::substance::LATENT_HEAT_VAPOUR.0 * 1_000;
pub const LF: i64 = 334_000;
/// Melting point, mK; the ice ramp's cold end, mK.
pub const TM: i64 = 273_150;
pub const T_ICE: i64 = 253_150;
/// D = (c_i − c_w)·T_m + L_f: liquid's enthalpy at 0 K above ice's, mJ/kg.
pub const D_MJ: i64 = (CI - CW) * TM + LF * 1_000;
/// The water reference, J/kg. A whole number of kJ/kg, so the reference
/// energy of any mass is a whole number of µJ (`h_ref`).
pub const H_W: i64 = 3_436_000;
/// Gas constant of vapour, J/(kg·K).
pub const RV: i64 = 461;

/// The water reference's energy for `m` µg, µJ (exact: H_W is whole kJ/kg).
pub fn h_ref(m: i64) -> i64 { m * (H_W / 1_000) }

#[derive(Clone, Copy, Debug, Default)]
pub struct MoistBooks {
    /// Precipitation that reached the ground, µg, and the energy it took out
    /// of the air, µJ (relative, without its g·z, which stays as heat).
    pub to_ground_m: i128,
    pub to_ground_e: i128,
    /// Energy added at the surface by the sun (sensible heat and the
    /// evaporated water's energy), µJ, and water evaporated into the air, µg.
    pub from_surface_e: i128,
    pub from_surface_m: i128,
    /// Totals of the processes (for reports): condensed, evaporated (net of
    /// cloud), autoconverted, accreted, precipitation evaporated, µg.
    pub condensed: i128,
    pub cloud_evap: i128,
    pub auto: i128,
    pub accr: i128,
    pub rain_evap: i128,
}

pub struct Moist {
    /// Saturation vapour pressure over water and over ice, mPa, per 0.1 K from 150 K.
    es_l: Vec<i64>,
    es_i: Vec<i64>,
    /// Base-state pressure per level, mPa.
    pub p: Vec<i64>,
    /// Base-state θ per level, mK.
    pub thbase: Vec<i64>,
    /// Base vapour per level, parts per 10⁹ of dry air (the buoyancy's reference).
    pub qv0: Vec<i64>,
    /// q^0.875 for q in millionths (0..=100 000), as millionths.
    pow78: Vec<i64>,
    /// Precipitation landed per column this step: (µg, µJ relative without g·z, ice share ‰).
    pub landed: Vec<(i64, i64, i64)>,
    pub books: MoistBooks,
    /// Lowest air cell per column (None: the column is solid).
    pub bottom: Vec<Option<usize>>,
    /// Rain and snow fall speeds, mm/s.
    pub vt_rain: i64,
    pub vt_snow: i64,
    /// Kessler's autoconversion threshold, millionths of the dry air (0.5 g/kg).
    /// A coarse cell's cloud water is a mean over sub-grid cloud, so coarse
    /// levels may lower it (Pincus & Klein 2000).
    pub qc0: i128,
    /// Sub-grid total water for autoconversion: half-width of a uniform
    /// distribution of q_v + q_c about the cell mean, ‰ of q_s (0: off, the
    /// cell mean alone, as WO9). Kessler's rate is then its mean over the
    /// distribution, so a coarse cell rains from its cloudiest part (Smith
    /// 1990's uniform PDF; Pincus & Klein 2000; Morrison & Gettelman 2008's
    /// in-cloud water). Only the rate changes; it is capped by q_c as before.
    pub sgs_width: i128,
    /// Time spent in `micro` and `buoyancy_mk`, ns (reports only).
    pub ns: std::cell::Cell<u128>,
    /// WO14: the statistical cloud scheme in the saturation adjustment
    /// (`SgsCloud`); None: all-or-nothing, as WO9–WO13.
    pub sgs_cloud: Option<SgsCloud>,
}

/// Work order 14: a statistical cloud scheme (Sommeria & Deardorff 1977;
/// Smith 1990). The saturation adjustment condenses the mean over a
/// sub-grid distribution of the saturation deficit's linear form
/// s = (q_v − q_s(T)) + γ·q_c (γ = 1 + L²q_s/(c_p R_v T²), the adjustment's
/// own factor), so q_c = E[max(s, 0)]/γ instead of max(s̄, 0)/γ: a cell whose
/// mean is just short of saturation holds its sub-grid cumulus. The
/// distribution is uniform or symmetric triangular about s̄, with
/// half-width b = q_s · `b_permille`(z/z_i)/1 000, closed form:
///
/// - uniform: E = 0 (s̄ ≤ −b), (s̄ + b)²/(4b) (|s̄| < b), s̄ (s̄ ≥ b);
/// - triangular: E = 0, (s̄ + b)³/(6b²) (−b < s̄ ≤ 0), s̄ + (b − s̄)³/(6b²) (0 < s̄ < b), s̄.
///
/// z is the height above the column's ground and z_i the column's mixed
/// layer depth from the step before: the base of the lowest cell whose θ_v
/// exceeds the lowest air's by `dthv` mK. The width table is fitted once
/// per configuration from a 102.4 m reference (`scripts/fit_sgs.py`, WO14).
/// Only the split between vapour and cloud changes; every move is one
/// integer at constant energy, so the books stay exact.
#[derive(Clone, Debug)]
pub struct SgsCloud {
    /// Triangular (true) or uniform (false).
    pub tri: bool,
    /// Half-width per bin of z/z_i, ‰ of q_s; bins `bin` ‰ of z_i wide; the
    /// last bin holds beyond the table.
    pub b_permille: Vec<i64>,
    pub bin: i64,
    /// θ_v excess that marks the mixed layer's top, mK.
    pub dthv: i64,
    /// Each column's z_i (mm), used this step, and being found for the next.
    pub zi: Vec<i64>,
    zi_next: Vec<i64>,
    /// Each column's ground: the base of its lowest air cell, mm.
    pub zb: Vec<i64>,
    /// WO14's gradient closure, ‰: when above 0 the width is σ = c·Δ·|∇s̄|
    /// (Sommeria & Deardorff 1977's closure on the grid's own gradients)
    /// and the table above is not used. Uniform half-width √3·σ.
    pub grad_c: i64,
    /// Each cell's s (ppb) from the step before, used this step (i64::MIN:
    /// none yet, or not air), and being stored for the next.
    pub sbar: Vec<i64>,
    sbar_next: Vec<i64>,
}

impl SgsCloud {
    /// For `air`'s columns, z_i starting at `zi0` mm.
    pub fn new(air: &Air, tri: bool, b_permille: Vec<i64>, bin: i64, dthv: i64, zi0: i64) -> SgsCloud {
        let n = air.nx * air.ny;
        let nz = air.nz;
        let zb = (0..n).map(|c| {
            let k = (0..nz).find(|&k| !air.solid[c * nz + k]).unwrap_or(0);
            air.dz[..k].iter().sum()
        }).collect();
        SgsCloud { tri, b_permille, bin, dthv, zi: vec![zi0; n], zi_next: vec![zi0; n], zb, grad_c: 0, sbar: Vec::new(), sbar_next: Vec::new() }
    }

    /// WO14's gradient closure: half-width √3·σ, σ = `c_permille`‰ of Δ·|∇s̄|
    /// from the cell's neighbours (uniform distribution).
    pub fn gradient(air: &Air, c_permille: i64) -> SgsCloud {
        let mut sc = SgsCloud::new(air, false, vec![0], 100, 500, 1_000_000);
        sc.grad_c = c_permille;
        sc.sbar = vec![i64::MIN; air.m.len()];
        sc.sbar_next = vec![i64::MIN; air.m.len()];
        sc
    }

    /// Δ·|∇s̄| at cell `i` (ppb): centred differences of last step's s over
    /// the neighbours in x, y and z, halved; one-sided where one neighbour is
    /// missing (an edge or solid), 0 where both are. Fixed order x, y, z.
    pub fn grad(&self, air: &Air, i: usize) -> i128 {
        let (nx, ny, nz) = (air.nx, air.ny, air.nz);
        let k = i % nz;
        let c = i / nz;
        let (x, y) = (c % nx, c / nx);
        let s0 = self.sbar[i];
        let get = |j: usize| { let v = self.sbar[j]; if v == i64::MIN { None } else { Some(v as i128) } };
        let diff = |lo: Option<i128>, hi: Option<i128>| -> i128 {
            match (lo, hi) {
                (Some(a), Some(b)) => (b - a) / 2,
                (Some(a), None) => s0 as i128 - a,
                (None, Some(b)) => b - s0 as i128,
                (None, None) => 0,
            }
        };
        let gx = diff(if x > 0 { get(i - nz) } else { None }, if x + 1 < nx { get(i + nz) } else { None });
        let gy = diff(if y > 0 { get(i - nx * nz) } else { None }, if y + 1 < ny { get(i + nx * nz) } else { None });
        let gz = diff(if k > 0 { get(i - 1) } else { None }, if k + 1 < nz { get(i + 1) } else { None });
        crate::cloudfrac::isqrt((gx * gx + gy * gy + gz * gz) as u128) as i128
    }

    /// E[max(s, 0)] for mean `s` and half-width `b` (any one unit).
    #[inline]
    pub fn mean_pos(&self, s: i128, b: i128) -> i128 {
        if b <= 0 || s >= b { return s.max(0) }
        if s <= -b { return 0 }
        if !self.tri { return (s + b) * (s + b) / (4 * b) }
        if s <= 0 { let u = s + b; u * u / b * u / (6 * b) } else { let u = b - s; s + u * u / b * u / (6 * b) }
    }
}

impl Moist {
    /// Tables for `air`'s base state; vapour reference `qv0` per level (ppb).
    pub fn new(air: &Air, qv0: Vec<i64>) -> Moist {
        let n0 = 1_900; // 150 K .. 340 K
        let es_l = (0..n0).map(|i| { let t = 150.0 + i as f64 / 10.0 - 273.15; (611.2 * (17.67 * t / (t + 243.5)).exp() * 1000.0).round() as i64 }).collect();
        let es_i = (0..n0).map(|i| { let t = 150.0 + i as f64 / 10.0 - 273.15; (611.2 * (22.46 * t / (t + 272.62)).exp() * 1000.0).round() as i64 }).collect();
        let p = air.cpi.iter().map(|&c| { let pi = c as f64 / (CPD as f64 * 1000.0); (1e5 * pi.powf(CPD as f64 / 287.0) * 1000.0).round() as i64 }).collect();
        // θ̄ from the base state's e/m: abase = c_p θ̄ π + g z − c_p θ₀ (mJ/kg).
        let thbase = (0..air.nz).map(|k| {
            let num = air.abase[k] as i128 - G_MM as i128 * air.zc[k] as i128 / 1_000 + CPD as i128 * THETA0 as i128;
            (num * 1_000 / air.cpi[k] as i128) as i64
        }).collect();
        let bottom = (0..air.nx * air.ny).map(|c| (0..air.nz).map(|z| c * air.nz + z).find(|&i| !air.solid[i])).collect();
        Moist {
            es_l, es_i, p, thbase, qv0,
            pow78: (0..=100_000).map(|x| (1e6 * (x as f64 / 1e6).powf(0.875)).round() as i64).collect(),
            landed: vec![(0, 0, 0); air.nx * air.ny], books: MoistBooks::default(), bottom,
            vt_rain: 5_000, vt_snow: 1_000, qc0: 500, sgs_width: 0, ns: std::cell::Cell::new(0), sgs_cloud: None,
        }
    }

    /// g·z of level k, mJ/kg.
    #[inline] pub fn gz(air: &Air, k: usize) -> i64 { G_MM * air.zc[k] / 1_000 }

    /// Ice share of condensate at T mK, thousandths.
    #[inline] pub fn ice_share(t: i64) -> i64 { if t >= TM { 0 } else if t <= T_ICE { 1_000 } else { (TM - t) * 1_000 / (TM - T_ICE) } }

    /// Specific energies (mJ/kg, relative) at T mK, level gz, ice share f ‰:
    /// dry air, vapour, condensate.
    #[inline] pub fn s_vap(t: i64, gz: i64) -> i64 { CV * t + (L0 - H_W) * 1_000 + D_MJ + gz }
    #[inline] pub fn s_cond(t: i64, gz: i64, f: i64) -> i64 {
        // liquid: c_w T + D − H_W; ice: c_i T − H_W; blended by f.
        let liq = CW * t + D_MJ - H_W * 1_000;
        let ice = CI * t - H_W * 1_000;
        liq + ((ice - liq) as i128 * f as i128 / 1_000) as i64 + gz
    }

    /// Temperature (mK) and ice share (‰) of cell i from its energy.
    pub fn temp(&self, air: &Air, i: usize) -> (i64, i64) {
        self.temp_of(air, i % air.nz, air.m[i], air.e[i], air.q[i], air.qc[i] + air.qr[i])
    }

    /// Temperature (mK) and ice share (‰) of `md` µg of dry air with energy
    /// `e` µJ, vapour `qv` and condensate `qn` µg, at level k (a cell, or a
    /// parcel such as `conv3d`'s plume).
    pub fn temp_of(&self, air: &Air, k: usize, md: i64, e: i64, qv: i64, qn: i64) -> (i64, i64) {
        let gz = Self::gz(air, k);
        let (md, qv, qn) = (md as i128, qv as i128, qn as i128);
        if md == 0 { return (THETA0, 0) }
        let solve = |f: i64| -> i64 {
            // e·10⁶ = T·C + K, with T in mK.
            let c = md * CPD as i128 + qv * CV as i128 + qn * (CW as i128 + (CI - CW) as i128 * f as i128 / 1_000);
            let k0 = md * (gz as i128 - CPD as i128 * THETA0 as i128)
                + qv * ((L0 - H_W) as i128 * 1_000 + D_MJ as i128 + gz as i128)
                + qn * (D_MJ as i128 - H_W as i128 * 1_000 + gz as i128 - D_MJ as i128 * f as i128 / 1_000);
            ((e as i128 * 1_000_000 - k0) / c) as i64
        };
        let mut f = 0;
        let mut t = solve(0);
        if qn > 0 { for _ in 0..2 { f = Self::ice_share(t); t = solve(f) } }
        (t, f)
    }

    /// Saturation mixing ratio at T mK, level k, ice share f ‰: ppb of dry air.
    pub fn qsat(&self, t: i64, k: usize, f: i64) -> i64 {
        let x = (t - 150_000).clamp(0, (self.es_l.len() as i64 - 2) * 100);
        let (j, r) = ((x / 100) as usize, x % 100);
        let lerp = |tb: &[i64]| tb[j] + (tb[j + 1] - tb[j]) * r / 100;
        // Over ice below the melting point, by the same share as the condensate.
        let fs = if t >= TM { 0 } else { f.max(Self::ice_share(t)) };
        let es = lerp(&self.es_l) + ((lerp(&self.es_i) - lerp(&self.es_l)) as i128 * fs as i128 / 1_000) as i64;
        let p = self.p[k];
        (622_000_000i128 * es as i128 / (p - es).max(1) as i128) as i64
    }

    /// Buoyancy θ′ per cell, mK: θ′ + θ₀·(0.608·q_v′ − q_c − q_r).
    pub fn buoyancy_mk(&self, air: &Air) -> Vec<i64> {
        let t0 = std::time::Instant::now();
        let out = (0..air.m.len()).map(|i| {
            if air.solid[i] || air.m[i] == 0 { return 0 }
            let k = i % air.nz;
            let (t, _) = self.temp(air, i);
            let th = (t as i128 * CPD as i128 * 1_000 / air.cpi[k] as i128) as i64; // θ = c_p T / (c_p π)
            let md = air.m[i] as i128;
            let qv = air.q[i] as i128 * 1_000_000_000 / md - self.qv0[k] as i128; // ppb
            let qn = (air.qc[i] + air.qr[i]) as i128 * 1_000_000_000 / md;
            let load = THETA0 as i128 * (608 * qv / 1_000 - qn) / 1_000_000_000;
            th - self.thbase[k] + load as i64
        }).collect();
        self.ns.set(self.ns.get() + t0.elapsed().as_nanos());
        out
    }

    /// Adds `qv` µg of vapour to cell i at its current temperature.
    pub fn add_vapour(&self, air: &mut Air, i: usize, qv: i64) {
        let (t, _) = self.temp(air, i);
        let gz = Self::gz(air, i % air.nz);
        air.e[i] += (qv as i128 * Self::s_vap(t, gz) as i128 / 1_000_000) as i64;
        air.q[i] += qv;
    }

    /// Specific energy (mJ/kg, relative, without g·z) water vapour would have
    /// at the temperature of cell i: what the surface's evaporation brings.
    pub fn vapour_energy(&self, air: &Air, i: usize, m: i64) -> i64 {
        let (t, _) = self.temp(air, i);
        (m as i128 * Self::s_vap(t, 0) as i128 / 1_000_000) as i64
    }

    /// Phases after transport: saturation adjustment, Kessler, fall.
    pub fn micro(&mut self, air: &mut Air, dt: i64) { self.micro_skip(air, dt, None) }

    /// Base-state temperature of level k, mK (θ̄·π).
    pub fn tbar(&self, air: &Air, k: usize) -> i64 { (self.thbase[k] as i128 * air.cpi[k] as i128 / (CPD as i128 * 1_000)) as i64 }

    /// `micro`, leaving out the columns flagged in `skip` (a nested patch's
    /// covered coarse columns, which hold their children's sums).
    pub fn micro_skip(&mut self, air: &mut Air, dt: i64, skip: Option<&[bool]>) {
        let t0 = std::time::Instant::now();
        let (nz, n) = (air.nz, air.m.len());
        let dts = dt as i128;
        let mut sgs = self.sgs_cloud.take();
        // Per column (cells run column by column, lowest first): the lowest
        // air's θ_v (mK) and whether z_i has been found for the next step.
        let (mut thv_bot, mut found) = (0i128, false);
        for i in 0..n {
            if air.solid[i] || air.m[i] == 0 || skip.is_some_and(|s| s[i / nz]) { continue }
            let k = i % nz;
            let md = air.m[i] as i128;
            // 1. Saturation adjustment at constant e.
            let (t, f) = self.temp(air, i);
            let qs = self.qsat(t, k, f) as i128; // ppb
            let sat = md * qs / 1_000_000_000;
            let l = L0 as i128 - (CW - CV) as i128 * t as i128 / 1_000 + LF as i128 * f as i128 / 1_000; // J/kg
            let tt = t as i128;
            let gamma = 1_000 + l * l * qs / (CPD as i128 * RV as i128 * tt * tt);
            let excess = air.q[i] as i128 - sat;
            let mut b = 0i128;
            if let Some(sc) = sgs.as_mut().filter(|sc| sc.grad_c > 0) {
                // WO14's gradient closure: s (ppb) for the next step, and this
                // step's width from last step's field (σ = c·Δ·|∇s̄|, b = √3σ).
                let s_mass = excess + gamma * air.qc[i] as i128 / 1_000;
                sc.sbar_next[i] = (s_mass * 1_000_000_000 / md) as i64;
                if sc.sbar[i] != i64::MIN {
                    let sigma = sc.grad(air, i) * sc.grad_c as i128 / 1_000; // ppb
                    b = sigma * 1_732 / 1_000 * md / 1_000_000_000; // µg
                }
            } else if let Some(sc) = sgs.as_mut() {
                let c = i / nz;
                let zbase: i64 = air.zc[k] - air.dz[k] / 2 - sc.zb[c]; // this cell's base above the ground, mm
                // z_i for the next step: θ_v with condensate loading, against the lowest air's.
                if !found {
                    let th = tt * CPD as i128 * 1_000 / air.cpi[k] as i128;
                    let load = (608 * air.q[i] as i128 / 1_000 - air.qc[i] as i128 - air.qr[i] as i128) * 1_000_000 / md; // millionths
                    let thv = th + th * load / 1_000_000;
                    if mo_first_air(air, i) { thv_bot = thv; sc.zi_next[c] = i64::MAX }
                    else if thv > thv_bot + sc.dthv as i128 { sc.zi_next[c] = zbase; found = true }
                }
                if k + 1 == nz || air.solid[i + 1] { if !found { sc.zi_next[c] = air.dz.iter().sum::<i64>() - sc.zb[c] } found = false }
                let zi = sc.zi[c].max(1);
                let zmid = zbase + air.dz[k] / 2;
                let r = (zmid as i128 * 1_000 / zi as i128 / sc.bin as i128) as usize;
                let bp = sc.b_permille[r.min(sc.b_permille.len() - 1)] as i128;
                b = sat * bp / 1_000;
            }
            let dm = if b == 0 {
                if excess > 0 { excess * 1_000 / gamma } else { (excess * 1_000 / gamma).max(-(air.qc[i] as i128)) }
            } else {
                // WO14: q_c = E[max(s, 0)]/γ over the sub-grid distribution.
                let qc = air.qc[i] as i128;
                let s = excess + gamma * qc / 1_000;
                let target = sgs.as_ref().unwrap().mean_pos(s, b) * 1_000 / gamma;
                (target - qc).clamp(-qc, air.q[i] as i128)
            } as i64;
            air.q[i] -= dm; air.qc[i] += dm;
            if dm > 0 { self.books.condensed += dm as i128 } else { self.books.cloud_evap -= dm as i128 }
            // 2. Kessler: cloud → precipitation, precipitation → vapour (constant e).
            let qc = air.qc[i] as i128 * 1_000_000 / md; // millionths
            let qr = air.qr[i] as i128 * 1_000_000 / md;
            let excess_c = if self.sgs_width == 0 {
                (qc - self.qc0).max(0)
            } else {
                // E[max(q_t − q_s − q_c0, 0)] for q_t uniform on mean ± Δ (millionths).
                let qs_m = qs / 1_000;
                let qt = (air.q[i] as i128 + air.qc[i] as i128) * 1_000_000 / md;
                let d = (qs_m * self.sgs_width / 1_000).max(1);
                let a = qs_m + self.qc0;
                if a <= qt - d { qt - a } else if a >= qt + d { 0 } else { (qt + d - a) * (qt + d - a) / (4 * d) }
            };
            let auto = excess_c * md / 1_000_000 * dts / 1_000_000;
            let qr78 = self.pow78[(qr as usize).min(100_000)] as i128;
            let accr = air.qc[i] as i128 * 22 / 10 * qr78 / 1_000_000 * dts / 1_000;
            let to_p = (auto + accr).min(air.qc[i] as i128) as i64;
            air.qc[i] -= to_p; air.qr[i] += to_p;
            self.books.auto += auto.min(to_p as i128); self.books.accr += to_p as i128 - auto.min(to_p as i128);
            let deficit = sat - air.q[i] as i128;
            if deficit > 0 && air.qr[i] > 0 {
                let rh_def = (deficit * 1_000 / sat.max(1)).min(1_000);
                let ev = (air.qr[i] as i128 * rh_def / 1_000 * dts / 600_000).min(deficit).min(air.qr[i] as i128) as i64;
                air.qr[i] -= ev; air.q[i] += ev;
                self.books.rain_evap += ev as i128;
            }
        }
        if let Some(sc) = sgs.as_mut() {
            std::mem::swap(&mut sc.zi, &mut sc.zi_next);
            std::mem::swap(&mut sc.sbar, &mut sc.sbar_next);
        }
        self.sgs_cloud = sgs;
        // 3. Fall, from the state after the processes, all shares first.
        for v in self.landed.iter_mut() { *v = (0, 0, 0) }
        let mut moves: Vec<(usize, i64, i64, i64)> = Vec::new(); // (from, mass, energy, f)
        for i in 0..n {
            if air.qr[i] == 0 || air.solid[i] || skip.is_some_and(|s| s[i / nz]) { continue }
            let k = i % nz;
            let (t, f) = self.temp(air, i);
            let vt = self.vt_rain + (self.vt_snow - self.vt_rain) * f / 1_000;
            let amt = ((air.qr[i] as i128 * vt as i128 * dts / (air.dz[k] as i128 * 1_000)) as i64).min(air.qr[i]);
            if amt == 0 { continue }
            let e = (amt as i128 * Self::s_cond(t, Self::gz(air, k), f) as i128 / 1_000_000) as i64;
            moves.push((i, amt, e, f));
        }
        for (i, amt, e, f) in moves {
            let k = i % nz;
            air.qr[i] -= amt;
            if k > 0 && !air.solid[i - 1] {
                air.e[i] -= e;
                air.qr[i - 1] += amt; air.e[i - 1] += e;
            } else {
                // Lands: its energy without g·z leaves the air (g·z stays as heat).
                let el = e - (amt as i128 * Self::gz(air, k) as i128 / 1_000_000) as i64;
                air.e[i] -= el;
                let c = i / nz;
                let l = &mut self.landed[c];
                l.0 += amt; l.1 += el; l.2 = f;
                self.books.to_ground_m += amt as i128; self.books.to_ground_e += el as i128;
            }
        }
        self.ns.set(self.ns.get() + t0.elapsed().as_nanos());
    }
}

/// Whether cell i is its column's lowest air cell.
#[inline]
fn mo_first_air(air: &Air, i: usize) -> bool { i % air.nz == 0 || air.solid[i - 1] }

// Checkpoints (WO14): every field, read-only (`crate::ck`).
crate::ck_fields!(Moist { es_l, es_i, p, thbase, qv0, pow78, landed, books, bottom, vt_rain, vt_snow, qc0, sgs_width, ns, sgs_cloud });
crate::ck_fields!(SgsCloud { tri, b_permille, bin, dthv, zi, zi_next, zb, grad_c, sbar, sbar_next });
