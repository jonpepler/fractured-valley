//! Spike for brief 17: a coarse, moist atmosphere in which cloud and rain
//! emerge from conservation laws. A vertical x–z slice, 1 m deep, over a
//! ridge, with a prescribed wind (the climate level's coarse wind would
//! supply it in the engine).
//!
//! State per cell (all integers, µg and µJ):
//! - `air`: dry air mass, fixed, because the wind is built from a stream
//!   function, so every cell's in- and outflows of air sum to exactly zero;
//! - `vap`, `cld`, `rain`: water vapour, cloud water and rain;
//! - `e`: moist static energy, m_air·(c_p·T + g·z) + L_v·m_vapour. Phase
//!   changes leave it unchanged (condensing turns latent heat into warmth),
//!   so condensation and evaporation are exact in the books by construction.
//!
//! Each step, in this order:
//! 1. **Advection, flux form.** Each face carries an integer air mass; it
//!    takes the sender's vapour, cloud and energy in proportion (upwind).
//!    The step keeps the air Courant number under 1, so nothing goes
//!    negative.
//! 2. **Rain falls** at its terminal velocity, also in flux form, into the
//!    cell below or onto the ground (booked as precipitation per column).
//! 3. **Saturation adjustment** (Magnus saturation, linearised Clausius–
//!    Clapeyron step): vapour above saturation condenses to cloud; cloud in
//!    subsaturated air evaporates.
//! 4. **Kessler warm rain** (Kessler 1969; Klemp & Wilhelmson 1978):
//!    autoconversion k₁·(q_c − a), accretion k₂·q_c·q_r^0.875, and rain
//!    evaporating into subsaturated air (never past saturation).
//!
//! Air enters on the left with a set profile (booked as inflow of water and
//! energy from outside) and leaves on the right (booked as outflow).
//!
//! Not here: buoyancy and the wind's response to heating (the climate
//! level's wind and its projection do that), radiation, ice, surface
//! fluxes. They are the next steps in brief 17.

/// Physical constants: J/(kg·K), J/kg, m/s².
pub const CP: i64 = 1_005;
pub const LV: i64 = 2_501_000;
pub const G: i64 = 981; // cm/s²

pub struct Slice {
    pub nx: usize,
    pub nz: usize,
    /// Column width and layer height, m.
    pub dx: i64,
    pub dz: i64,
    pub ground: Vec<i64>, // m, per column
    pub solid: Vec<bool>,
    pub air: Vec<i64>,
    pub vap: Vec<i64>,
    pub cld: Vec<i64>,
    pub rain: Vec<i64>,
    pub e: Vec<i64>,
    /// Stream function at cell corners ((nx+1)·(nz+1)), µg/s of air per m of depth.
    psi: Vec<i64>,
    /// The inflow profile per layer: (air flux µg/s, vapour per air, e per air).
    inflow: Vec<(i64, i64, i64)>,
    /// Saturation vapour pressure, Pa, per 0.1 K from 200 K.
    es: Vec<i64>,
    /// Pressure per layer, Pa.
    pub p: Vec<i64>,
    pub books: AtmosBooks,
    /// q^0.875 for q in millionths (0..=100 000), as millionths: Kessler's
    /// accretion exponent, as an integer table (baked constants in the engine).
    pow78: Vec<i64>,
    /// Rain that reached the ground, per column, µg.
    pub ground_rain: Vec<i64>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AtmosBooks {
    pub water_in: i128,
    pub water_out: i128,
    pub energy_in: i128,
    pub energy_out: i128,
    pub rain_ground: i128,
}

impl Slice {
    /// A ridge `h0` m high and `a` m half-width (Witch of Agnesi) at the
    /// middle; wind `u0` m/s at the ground; air at `t0` K at sea level with
    /// a 6.5 K/km lapse rate and relative humidity `rh` (thousandths); `t0` in mK.
    pub fn ridge(nx: usize, nz: usize, dx: i64, dz: i64, h0: i64, a: i64, u0: i64, t0: i64, rh: i64) -> Slice {
        let n = nx * nz;
        let xm = (nx as i64 * dx) / 2;
        let ground: Vec<i64> = (0..nx).map(|i| { let x = i as i64 * dx + dx / 2 - xm; h0 * a * a / (a * a + x * x) }).collect();
        let solid: Vec<bool> = (0..n).map(|c| { let (i, k) = (c % nx, c / nx); (k as i64 * dz + dz / 2) < ground[i] }).collect();
        // Integer tables, built once (in the engine they'd be baked constants).
        let es: Vec<i64> = (0..1_200).map(|i| { let t = 200.0 + i as f64 / 10.0 - 273.15; (610.94 * (17.625 * t / (t + 243.04)).exp()) as i64 }).collect();
        let p: Vec<i64> = (0..nz).map(|k| (101_325.0 * (-((k as f64 + 0.5) * dz as f64) / 8_000.0).exp()) as i64).collect();
        let t0k = t0 as f64 / 1e3; // t0 is in mK
        let rho = |k: usize| p[k] as f64 / (287.0 * (t0k - 0.0065 * (k as f64 + 0.5) * dz as f64));
        let mut s = Slice { nx, nz, dx, dz, ground: ground.clone(), solid, air: vec![0; n], vap: vec![0; n], cld: vec![0; n], rain: vec![0; n], e: vec![0; n], psi: vec![0; (nx + 1) * (nz + 1)], inflow: vec![], es, p: p.clone(), books: AtmosBooks::default(), ground_rain: vec![0; nx], pow78: (0..=100_000).map(|x| (1e6 * (x as f64 / 1e6).powf(0.875)) as i64).collect() };
        // Air, vapour and energy per cell from the profile.
        for c in 0..n {
            if s.solid[c] { continue }
            let k = c / nx;
            let z = (k as f64 + 0.5) * dz as f64;
            let t = t0k - 0.0065 * z;
            let m_air = (rho(k) * dx as f64 * dz as f64 * 1e9) as i64; // µg in a 1 m deep cell
            s.air[c] = m_air;
            let qv = s.qsat_milli(t, k) * rh / 1_000; // vapour per air, millionths
            s.vap[c] = (m_air as i128 * qv as i128 / 1_000_000) as i64;
            s.e[c] = s.energy_of(m_air, t, z, s.vap[c]);
        }
        // Stream function: terrain-following, ψ = M·(z − h)·Z/(Z − h) above the
        // ground, 0 below, with M = ρ_s·u0 (per m of depth). Integer at corners.
        let ztop = nz as f64 * dz as f64;
        let rho_s = rho(0);
        for kk in 0..=nz { for ii in 0..=nx {
            let x = ii as f64 * dx as f64 - xm as f64;
            let h = h0 as f64 * (a * a) as f64 / ((a * a) as f64 + x * x);
            let z = kk as f64 * dz as f64;
            let v = if z <= h { 0.0 } else { rho_s * u0 as f64 * (z - h) * ztop / (ztop - h) };
            s.psi[kk * (nx + 1) + ii] = (v * 1e9) as i64; // µg/s
        }}
        // Solid cells: all four corners at ψ = 0, so no air crosses their faces
        // (and every cell, fluid or solid, stays exactly divergence-free).
        for c in 0..n { if s.solid[c] { let (i, k) = (c % nx, c / nx); for (di, dk) in [(0, 0), (1, 0), (0, 1), (1, 1)] { s.psi[(k + dk) * (nx + 1) + i + di] = 0 } } }
        // Inflow profile at the left edge: air flux through each left face, with
        // the profile's vapour and energy per µg of air (parts per 10¹²).
        for k in 0..nz {
            let f = s.psi[(k + 1) * (nx + 1)] - s.psi[k * (nx + 1)];
            let c = k * nx;
            let (qv, ev) = if s.air[c] > 0 { ((s.vap[c] as i128 * 1_000_000_000_000 / s.air[c] as i128) as i64, (s.e[c] as i128 * 1_000_000 / s.air[c] as i128) as i64) } else { (0, 0) };
            s.inflow.push((f, qv, ev));
        }
        s
    }

    /// Moist static energy of a cell, µJ: m_air·(c_p·T + g·z) + L_v·m_vap.
    pub fn energy_of(&self, m_air: i64, t: f64, z: f64, vap: i64) -> i64 {
        // µg·J/(kg·K)·K = 10⁻⁹ kg·J/kg = nJ → µJ /1000. Same for g·z and L_v.
        ((m_air as f64 * (CP as f64 * t + 9.81 * z) + LV as f64 * vap as f64) / 1_000.0) as i64
    }

    /// Temperature, mK, from the integer state.
    pub fn temp_mk(&self, c: usize) -> i64 {
        let k = c / self.nx;
        let z_cm = (k as i64 * self.dz * 100 + self.dz * 50) as i128;
        // e·1000 = m(c_p·T + g z) + L·vap, all nJ.
        let sens = self.e[c] as i128 * 1_000 - (LV as i128 * self.vap[c] as i128) - self.air[c] as i128 * G as i128 * z_cm / 10_000;
        (sens * 1_000 / (CP as i128 * self.air[c] as i128)) as i64
    }

    /// Saturation mixing ratio at T (K, as f64 for the table index) and layer k, millionths.
    fn qsat_milli(&self, t: f64, k: usize) -> i64 { self.qsat_mk((t * 1_000.0) as i64, k) }

    /// Saturation mixing ratio at T mK in layer k, millionths: 0.622·e_s/(p − e_s).
    pub fn qsat_mk(&self, t_mk: i64, k: usize) -> i64 {
        let i = ((t_mk - 200_000) / 100).clamp(0, self.es.len() as i64 - 2) as usize;
        let f = ((t_mk - 200_000) % 100).clamp(0, 99);
        let es = self.es[i] + (self.es[i + 1] - self.es[i]) * f / 100;
        622_000 * es / (self.p[k] - es).max(1)
    }

    pub fn water(&self) -> i128 { self.vap.iter().chain(&self.cld).chain(&self.rain).map(|&v| v as i128).sum() }
    pub fn energy(&self) -> i128 { self.e.iter().map(|&v| v as i128).sum() }

    /// The longest stable step, ms: air Courant number ≤ 0.8, rain ≤ 0.8 of a layer.
    pub fn max_dt_ms(&self, vt: i64) -> i64 {
        let mut worst = 0i128; // largest outflow per µg of air, per s (×10⁹)
        for c in 0..self.nx * self.nz {
            if self.air[c] == 0 { continue }
            let (i, k) = (c % self.nx, c / self.nx);
            let fl = self.psi[(k + 1) * (self.nx + 1) + i] - self.psi[k * (self.nx + 1) + i];
            let fr = self.psi[(k + 1) * (self.nx + 1) + i + 1] - self.psi[k * (self.nx + 1) + i + 1];
            let fb = -(self.psi[k * (self.nx + 1) + i + 1] - self.psi[k * (self.nx + 1) + i]);
            let ft = -(self.psi[(k + 1) * (self.nx + 1) + i + 1] - self.psi[(k + 1) * (self.nx + 1) + i]);
            let out = (-fl).max(0) + fr.max(0) + (-fb).max(0) + ft.max(0);
            worst = worst.max(out as i128 * 1_000_000_000 / self.air[c] as i128);
        }
        let adv = if worst > 0 { (800_000_000_000i128 / worst) as i64 } else { i64::MAX };
        adv.min(800 * self.dz / vt.max(1))
    }

    /// One step of dt ms; rain falls at `vt` m/s.
    pub fn step(&mut self, dt: i64, vt: i64) {
        let (nx, nz) = (self.nx, self.nz);
        let n = nx * nz;
        // 1. Advection. Each face's air is a difference of the stream function
        //    over the step, truncated at the corners first, so every cell's
        //    faces sum to exactly zero (its air never changes).
        let pdt: Vec<i64> = self.psi.iter().map(|&p| (p as i128 * dt as i128 / 1_000) as i64).collect();
        let mut dv = vec![0i64; n]; let mut dc = vec![0i64; n]; let mut dr = vec![0i64; n]; let mut de = vec![0i64; n];
        let share = |s: &Slice, c: usize, f: i64| -> (i64, i64, i64, i64) {
            let a = s.air[c] as i128;
            ((s.vap[c] as i128 * f as i128 / a) as i64, (s.cld[c] as i128 * f as i128 / a) as i64, (s.rain[c] as i128 * f as i128 / a) as i64, (s.e[c] as i128 * f as i128 / a) as i64)
        };
        // x faces (i = 0..=nx), between (i−1, k) and (i, k).
        for k in 0..nz { for i in 0..=nx {
            let f = pdt[(k + 1) * (nx + 1) + i] - pdt[k * (nx + 1) + i]; // µg of air this step
            if f == 0 { continue }
            let (from, to) = if f > 0 { (if i > 0 { Some(k * nx + i - 1) } else { None }, if i < nx { Some(k * nx + i) } else { None }) } else { (if i < nx { Some(k * nx + i) } else { None }, if i > 0 { Some(k * nx + i - 1) } else { None }) };
            let fa = f.abs();
            let (v, cl, r, e) = match from {
                Some(c) => share(self, c, fa),
                None => {
                    // Inflow at the left edge with the profile's contents.
                    let (_, qv, ev) = self.inflow[k];
                    let v = (fa as i128 * qv as i128 / 1_000_000_000_000) as i64;
                    let e = (fa as i128 * ev as i128 / 1_000_000) as i64;
                    self.books.water_in += v as i128; self.books.energy_in += e as i128;
                    (v, 0, 0, e)
                }
            };
            if let Some(c) = from { dv[c] -= v; dc[c] -= cl; dr[c] -= r; de[c] -= e }
            match to {
                Some(c) => { dv[c] += v; dc[c] += cl; dr[c] += r; de[c] += e }
                None => { if from.is_some() { self.books.water_out += (v + cl + r) as i128; self.books.energy_out += e as i128 } }
            }
        }}
        // z faces (k = 0..=nz), between (i, k−1) and (i, k): + upward.
        for k in 1..nz { for i in 0..nx {
            let f = -(pdt[k * (nx + 1) + i + 1] - pdt[k * (nx + 1) + i]);
            if f == 0 { continue }
            let (from, to) = if f > 0 { ((k - 1) * nx + i, k * nx + i) } else { (k * nx + i, (k - 1) * nx + i) };
            if self.air[from] == 0 || self.air[to] == 0 { continue }
            let (v, cl, r, e) = share(self, from, f.abs());
            dv[from] -= v; dc[from] -= cl; dr[from] -= r; de[from] -= e;
            dv[to] += v; dc[to] += cl; dr[to] += r; de[to] += e;
        }}
        for c in 0..n { self.vap[c] += dv[c]; self.cld[c] += dc[c]; self.rain[c] += dr[c]; self.e[c] += de[c] }
        // 2. Rain falls: a share vt·dt/dz of each cell's rain moves down a layer
        //    (onto the ground when the cell below is solid or the bottom).
        let frac = vt * dt; // m·ms; share = frac / (dz·1000)
        for k in 0..nz { for i in 0..nx {
            let c = k * nx + i;
            if self.rain[c] == 0 || self.air[c] == 0 { continue }
            let fall = (self.rain[c] as i128 * frac as i128 / (self.dz as i128 * 1_000)) as i64;
            self.rain[c] -= fall;
            if k == 0 || self.air[c - nx] == 0 { self.books.rain_ground += fall as i128; self.ground_rain[i] += fall } else { self.rain[c - nx] += fall }
        }}
        // 3–4. Saturation adjustment and Kessler, per cell.
        let dts = dt as i128; // ms
        for c in 0..n {
            if self.air[c] == 0 { continue }
            let k = c / nx;
            let a = self.air[c] as i128;
            let t = self.temp_mk(c);
            let qs = self.qsat_mk(t, k) as i128; // millionths
            let sat = a * qs / 1_000_000; // µg of vapour at saturation
            // Linearised: dm = (vap − sat)/(1 + L²·q_s/(c_p·R_v·T²)).
            // γ = 1 + L²·q_s/(c_p·R_v·T²), in thousandths (q_s millionths, T mK).
            let tk = t as i128;
            let gamma = 1_000 + 1_000 * LV as i128 * LV as i128 * qs / (CP as i128 * 461 * tk * tk);
            let excess = self.vap[c] as i128 - sat;
            let dm = if excess > 0 { excess * 1_000 / gamma } else { (excess * 1_000 / gamma).max(-(self.cld[c] as i128)) };
            self.vap[c] -= dm as i64; self.cld[c] += dm as i64; // e unchanged: latent heat becomes warmth
            // Kessler: autoconversion k1 = 10⁻³ /s above 0.5 g/kg; accretion k2 = 2.2 /s·q_r^0.875.
            let qc = self.cld[c] as i128 * 1_000_000 / a; // millionths
            let qr = self.rain[c] as i128 * 1_000_000 / a;
            let auto = if qc > 500 { (qc - 500) * a / 1_000_000 * dts / 1_000_000 } else { 0 };
            // Accretion k₂·q_c·q_r^0.875 (the exponent from an integer table).
            let qr78 = self.pow78[(qr as usize).min(100_000)] as i128;
            let accr = self.cld[c] as i128 * 22 / 10 * qr78 / 1_000_000 * dts / 1_000;
            let to_rain = (auto + accr).min(self.cld[c] as i128);
            self.cld[c] -= to_rain as i64; self.rain[c] += to_rain as i64;
            // Rain evaporates into subsaturated air: (1 − RH)·q_r over ~600 s,
            // never past saturation (the deficit after the adjustment above).
            let deficit = sat - self.vap[c] as i128;
            if deficit > 0 && self.rain[c] > 0 {
                let rh_def = (deficit * 1_000 / sat.max(1)).min(1_000); // thousandths below saturation
                let ev = (self.rain[c] as i128 * rh_def / 1_000 * dts / 600_000).min(deficit).min(self.rain[c] as i128);
                self.rain[c] -= ev as i64; self.vap[c] += ev as i64;
            }
        }
    }
}

