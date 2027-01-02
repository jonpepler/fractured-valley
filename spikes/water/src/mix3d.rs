//! Work order 10, items 4 and 1 (with item 3's drag): sub-grid turbulent
//! mixing for the 3-D air, and surface drag.
//!
//! **The closure: Smagorinsky–Lilly** (Smagorinsky 1963, *Mon. Wea. Rev.*
//! 91, 99–164; Lilly 1962, *Tellus* 14, 148–172), the first-order closure
//! of cloud-resolving models (e.g. Bryan, Wyngaard & Fritsch 2003, *Mon.
//! Wea. Rev.* 131, 2394–2416, on convection at 125 m–1 km; the 3-D half of
//! the Met Office's grey-zone blended scheme, Boutle et al. 2014, *Mon.
//! Wea. Rev.* 142, 1655–1668). Per cell:
//!
//! ```text
//! K_m = (C_s Δ)² · √max(0, |S|² − N²/Pr),   K_h = K_m / Pr
//! ```
//!
//! with Δ = (dx·dx·dz)^⅓, C_s = 0.18 at 102.4 m and finer (Lilly) and 0.25 at
//! 409.6 m and coarser (the grey zone, where the grid-scale mode must be
//! damped; Deardorff's 0.21–0.25), Pr = ⅓, |S|² = 2 S_ij S_ij from the
//! resolved wind, and N² = (g/θ₀)·∂θ_v/∂z from the moist buoyancy the
//! predictor used (θ̄ + θ′ with vapour and condensate). Unstable air
//! (N² < 0, a sunlit surface layer) mixes even without shear; stable air
//! mixes only where |S|² exceeds N²/Pr (a Richardson number below Pr = ⅓).
//!
//! **Scalars** (`e`, which is moist static energy per dry air with the
//! latent heat from 0 K, so mixing it mixes toward the moist adiabat; `q`;
//! `qc`; not falling precipitation) move by explicit face fluxes
//! `F = ν·min(m_a, m_b)·(φ_a − φ_b)`, φ per µg of dry air, ν = K_h·dt/d²
//! capped at ⅛ per face: each face one integer of each field, so the books
//! are exact, and no cell gives more than ¾ of what it holds (nothing goes
//! negative). The cap binds in strong updrafts at 409.6 m (`capped` counts
//! it), which only limits the mixing there. Dry air itself is
//! not mixed (the pressure solve owns it). An anisotropic option (`aniso`:
//! sideways length C_s·dx, as Bryan's CM1 offers for flat cells) is kept
//! for comparison (WO10: it widens cores a little more at C_s 0.25 but
//! delays onset; the isotropic default is the better trade there).
//!
//! **Momentum**: u, v, w diffuse with K_m, explicitly with the same cap,
//! free-slip at walls and the domain's edges (momentum is not booked).
//!
//! **Surface drag** (item 3): the bulk law τ = ρ·C_d·|V|·V on the lowest
//! air cell, C_d = (κ / ln(z₁/z₀))² for that cell's centre height z₁ and
//! roughness z₀ (Garratt 1992, *The atmospheric boundary layer*, ch. 3),
//! applied implicitly (V/(1 + C_d|V|dt/dz)) so it never reverses the wind.
//! Neutral C_d; the kinetic energy it takes is not booked (motion's energy
//! is not tracked in `air3d`, as for buoyancy's work).

use crate::air3d::{Air, G_MM, THETA0};

pub struct Mix {
    /// C_s in thousandths; K_h/K_m (1/Pr).
    pub cs_milli: i64,
    pub kh_over_km: i64,
    /// Largest ν per face, ppm (⅛).
    pub nu_max_ppm: i64,
    /// (C_s Δ)² per level, mm².
    l2: Vec<i64>,
    /// Horizontal (C_s·dx)², mm², when `aniso` (the anisotropic form for
    /// flat cells, dx ≫ dz, as Bryan's CM1 offers): sideways mixing over the
    /// column width, vertical over Δ.
    lh2: i64,
    pub aniso: bool,
    /// θ̄ per level, mK.
    thbase: Vec<i64>,
    /// Drag coefficient per column, ppm (0: no drag).
    pub cd_ppm: Vec<i64>,
    /// Momentum mixing on (scalars always).
    pub momentum: bool,
    /// K_h per cell last call, mm²/s (reports and frames).
    pub kh: Vec<i64>,
    /// Face-calls where the cap bound.
    pub capped: u64,
    pub ns: u128,
}

impl Mix {
    /// For `air`, roughness `z0_mm` per column (empty: no drag). `bottom`:
    /// the lowest air level per column.
    pub fn new(air: &Air, z0_mm: &[i64]) -> Mix {
        // C_s: Lilly's 0.18 where convection is resolved (102.4 m and
        // finer); 0.25 in the grey zone (409.6 m and coarser; Deardorff's
        // 0.21–0.25 range), where the grid-scale mode must be damped.
        let cs_milli = if air.dx >= 409_600 { 250 } else { 180 };
        let l2 = (0..air.nz).map(|k| {
            let d = (air.dx as f64 * air.dx as f64 * air.dz[k] as f64).cbrt();
            let l = cs_milli as f64 / 1000.0 * d;
            (l * l).round() as i64
        }).collect();
        let thbase = (0..air.nz).map(|k| {
            let num = air.abase[k] as i128 - G_MM as i128 * air.zc[k] as i128 / 1_000 + crate::air3d::CP as i128 * THETA0 as i128;
            (num * 1_000 / air.cpi[k] as i128) as i64
        }).collect();
        let nz = air.nz;
        let cd_ppm = (0..air.nx * air.ny).map(|c| {
            let Some(&z0) = z0_mm.get(c) else { return 0 };
            let Some(k) = (0..nz).find(|&k| !air.solid[c * nz + k]) else { return 0 };
            let z1 = (air.dz[k] / 2) as f64;
            let r = 0.4 / (z1 / z0.max(1) as f64).ln().max(1.0);
            (r * r * 1e6).round() as i64
        }).collect();
        let lh2 = { let l = cs_milli as f64 / 1000.0 * air.dx as f64; (l * l).round() as i64 };
        Mix { cs_milli, kh_over_km: 3, nu_max_ppm: 125_000, l2, lh2, aniso: false, thbase, cd_ppm, momentum: true, kh: vec![0; air.m.len()], capped: 0, ns: 0 }
    }

    /// The same with C_s = `cs_milli` thousandths.
    pub fn with_cs(mut self, air: &Air, cs_milli: i64) -> Mix {
        for k in 0..air.nz { self.l2[k] = self.l2[k] * cs_milli * cs_milli / (self.cs_milli * self.cs_milli) }
        self.lh2 = self.lh2 * cs_milli * cs_milli / (self.cs_milli * self.cs_milli);
        self.cs_milli = cs_milli;
        self
    }

    /// One call at the end of the air's step: `th` is the buoyancy θ′ (mK)
    /// the predictor used; `skip` per column (a nested patch's covered columns).
    pub fn run(&mut self, air: &mut Air, th: &[i64], dt: i64, skip: Option<&[bool]>) {
        let t0 = std::time::Instant::now();
        let (nx, ny, nz) = (air.nx, air.ny, air.nz);
        let n = nx * ny * nz;
        let mask: Vec<bool> = (0..n).map(|i| air.solid[i] || skip.is_some_and(|s| s[i / nz])).collect();
        let sk = |i: usize| mask[i];
        // ---- K per cell ----
        let uc = |x: usize, y: usize, z: usize| (air.u[air.ui(x, y, z)] + air.u[air.ui(x + 1, y, z)]) / 2;
        let vc = |x: usize, y: usize, z: usize| (air.v[air.vi(x, y, z)] + air.v[air.vi(x, y + 1, z)]) / 2;
        let wc = |x: usize, y: usize, z: usize| (air.w[air.wi(x, y, z)] + air.w[air.wi(x, y, z + 1)]) / 2;
        let mut kh = vec![0i64; n];
        let mut km = vec![0i64; n];
        let mut khh = vec![0i64; n];
        let mut kmh = vec![0i64; n];
        for y in 0..ny { for x in 0..nx { for z in 0..nz {
            let i = air.ci(x, y, z);
            if sk(i) { continue }
            let dx = air.dx as i128;
            // Gradients in 10⁻⁶ /s.
            let g = |d: i64, dist: i64| d as i128 * 1_000_000 / dist.max(1) as i128;
            let ux = g(air.u[air.ui(x + 1, y, z)] - air.u[air.ui(x, y, z)], air.dx);
            let vy = if ny > 1 { g(air.v[air.vi(x, y + 1, z)] - air.v[air.vi(x, y, z)], air.dx) } else { 0 };
            let wz = g(air.w[air.wi(x, y, z + 1)] - air.w[air.wi(x, y, z)], air.dz[z]);
            // Centred cross derivatives over open neighbours (one-sided at edges).
            let open = |xx: isize, yy: isize, zz: isize| xx >= 0 && yy >= 0 && zz >= 0 && (xx as usize) < nx && (yy as usize) < ny && (zz as usize) < nz && !air.solid[air.ci(xx as usize, yy as usize, zz as usize)];
            let (xi, yi, zi) = (x as isize, y as isize, z as isize);
            let along = |f: &dyn Fn(usize, usize, usize) -> i64, dir: usize| -> i128 {
                let (a, b) = match dir { 0 => ((xi - 1, yi, zi), (xi + 1, yi, zi)), 1 => ((xi, yi - 1, zi), (xi, yi + 1, zi)), _ => ((xi, yi, zi - 1), (xi, yi, zi + 1)) };
                let (lo, hi) = (if open(a.0, a.1, a.2) { a } else { (xi, yi, zi) }, if open(b.0, b.1, b.2) { b } else { (xi, yi, zi) });
                if lo == hi { return 0 }
                let dist = match dir { 0 | 1 => (hi.0 - lo.0 + hi.1 - lo.1) as i64 * air.dx, _ => air.zc[hi.2 as usize] - air.zc[lo.2 as usize] };
                g(f(hi.0 as usize, hi.1 as usize, hi.2 as usize) - f(lo.0 as usize, lo.1 as usize, lo.2 as usize), dist)
            };
            let uy = if ny > 1 { along(&uc, 1) } else { 0 };
            let vx = if ny > 1 { along(&vc, 0) } else { 0 };
            let uz = along(&uc, 2);
            let wx = along(&wc, 0);
            let vz = if ny > 1 { along(&vc, 2) } else { 0 };
            let wy = if ny > 1 { along(&wc, 1) } else { 0 };
            let s2 = 2 * (ux * ux + vy * vy + wz * wz) + (uy + vx) * (uy + vx) + (uz + wx) * (uz + wx) + (vz + wy) * (vz + wy); // 10⁻¹² /s²
            // N² from θ_v = θ̄ + θ′ (moist), 10⁻¹² /s².
            let thv = |k: usize| self.thbase[k] as i128 + th[c_of(air, i) * nz + k] as i128;
            let (lo, hi) = (if z > 0 && !air.solid[i - 1] { z - 1 } else { z }, if z + 1 < nz && !air.solid[i + 1] { z + 1 } else { z });
            let n2 = if lo == hi { 0 } else { 9_810_000_000_000i128 * 1_000 * (thv(hi) - thv(lo)) / ((air.zc[hi] - air.zc[lo]) as i128 * THETA0 as i128) };
            let arg = s2 - n2 * self.kh_over_km as i128;
            if arg <= 0 { continue }
            let rate = isqrt(arg as u128) as i128; // 10⁻⁶ /s
            let k_m = (self.l2[z] as i128 * rate / 1_000_000) as i64; // mm²/s
            km[i] = k_m;
            kh[i] = k_m * self.kh_over_km;
            kmh[i] = if self.aniso { (self.lh2 as i128 * rate / 1_000_000) as i64 } else { k_m };
            khh[i] = kmh[i] * self.kh_over_km;
            let _ = dx;
        }}}
        // ---- scalars: e, q, qc ----
        let m = air.m.clone();
        let wide = |v: &[i64]| v.iter().map(|&x| x as i128).collect::<Vec<_>>();
        let fields: [Vec<i128>; 3] = [air.e.clone(), wide(&air.q), wide(&air.qc)];
        let mut d = [vec![0i128; n], vec![0i128; n], vec![0i128; n]];
        let nu = |k: i64, dist: i64, capped: &mut u64| -> i64 {
            let v = (k as i128 * dt as i128 * 1_000 / (dist as i128 * dist as i128)) as i64; // ppm
            if v > self.nu_max_ppm { *capped += 1; self.nu_max_ppm } else { v }
        };
        let mut capped = 0u64;
        let face = |a: usize, b: usize, dist: i64, horiz: bool, d: &mut [Vec<i128>; 3], capped: &mut u64| {
            let kk = if horiz { &khh } else { &kh };
            let k = (kk[a] + kk[b]) / 2;
            if k == 0 { return }
            let v = nu(k, dist, capped);
            if v == 0 { return }
            let mm = m[a].min(m[b]) as i128;
            for f in 0..3 {
                let x = &fields[f];
                let ds = x[a] * 1_000_000_000 / m[a] as i128 - x[b] * 1_000_000_000 / m[b] as i128;
                let fl = v as i128 * mm * ds / 1_000_000_000_000_000;
                d[f][a] -= fl; d[f][b] += fl;
            }
        };
        for y in 0..ny { for x in 0..nx { for z in 0..nz {
            let a = air.ci(x, y, z);
            if sk(a) { continue }
            if x + 1 < nx { let b = air.ci(x + 1, y, z); if !sk(b) { face(a, b, air.dx, true, &mut d, &mut capped) } }
            if y + 1 < ny { let b = air.ci(x, y + 1, z); if !sk(b) { face(a, b, air.dx, true, &mut d, &mut capped) } }
            if z + 1 < nz { let b = a + 1; if !sk(b) { face(a, b, air.zc[z + 1] - air.zc[z], false, &mut d, &mut capped) } }
        }}}
        for i in 0..n { air.e[i] += d[0][i]; air.q[i] += d[1][i] as i64; air.qc[i] += d[2][i] as i64 }
        // ---- momentum ----
        if self.momentum { self.momentum(air, &km, &kmh, dt, &sk, &mut capped) }
        // ---- surface drag ----
        self.drag(air, dt, skip);
        self.kh = kh;
        self.capped += capped;
        self.ns += t0.elapsed().as_nanos();
    }

    fn momentum(&self, air: &mut Air, km: &[i64], kmh: &[i64], dt: i64, sk: &dyn Fn(usize) -> bool, capped: &mut u64) {
        let (nx, ny, nz) = (air.nx, air.ny, air.nz);
        let nu = |k: i64, dist: i64, capped: &mut u64| -> i128 {
            let v = (k as i128 * dt as i128 * 1_000 / (dist as i128 * dist as i128)) as i64;
            (if v > self.nu_max_ppm { *capped += 1; self.nu_max_ppm } else { v }) as i128
        };
        // u: faces x = 1..nx−1 between cells (x−1, x).
        let u0 = air.u.clone();
        for y in 0..ny { for x in 1..nx { for z in 0..nz {
            let (a, b) = (air.ci(x - 1, y, z), air.ci(x, y, z));
            if sk(a) || sk(b) { continue }
            let f = air.ui(x, y, z);
            let (k, kx) = ((km[a] + km[b]) / 2, (kmh[a] + kmh[b]) / 2);
            if k == 0 && kx == 0 { continue }
            let mut acc = 0i128;
            let mut nb = |g: Option<usize>, dist: i64| { if let Some(g) = g { acc += nu(if dist == air.dx { kx } else { k }, dist, capped) * (u0[g] - u0[f]) as i128 } };
            nb((x > 1 && !sk(air.ci(x - 2, y, z))).then(|| air.ui(x - 1, y, z)), air.dx);
            nb((x + 1 < nx && !sk(air.ci(x + 1, y, z))).then(|| air.ui(x + 1, y, z)), air.dx);
            if ny > 1 {
                nb((y > 0 && !sk(air.ci(x - 1, y - 1, z)) && !sk(air.ci(x, y - 1, z))).then(|| air.ui(x, y - 1, z)), air.dx);
                nb((y + 1 < ny && !sk(air.ci(x - 1, y + 1, z)) && !sk(air.ci(x, y + 1, z))).then(|| air.ui(x, y + 1, z)), air.dx);
            }
            if z > 0 { nb((!sk(a - 1) && !sk(b - 1)).then(|| f - 1), air.zc[z] - air.zc[z - 1]) }
            if z + 1 < nz { nb((!sk(a + 1) && !sk(b + 1)).then(|| f + 1), air.zc[z + 1] - air.zc[z]) }
            air.u[f] += (acc / 1_000_000) as i64;
        }}}
        if ny > 1 {
            let v0 = air.v.clone();
            for y in 1..ny { for x in 0..nx { for z in 0..nz {
                let (a, b) = (air.ci(x, y - 1, z), air.ci(x, y, z));
                if sk(a) || sk(b) { continue }
                let f = air.vi(x, y, z);
                let (k, kx) = ((km[a] + km[b]) / 2, (kmh[a] + kmh[b]) / 2);
                if k == 0 && kx == 0 { continue }
                let mut acc = 0i128;
                let mut nb = |g: Option<usize>, dist: i64| { if let Some(g) = g { acc += nu(if dist == air.dx { kx } else { k }, dist, capped) * (v0[g] - v0[f]) as i128 } };
                nb((y > 1 && !sk(air.ci(x, y - 2, z))).then(|| air.vi(x, y - 1, z)), air.dx);
                nb((y + 1 < ny && !sk(air.ci(x, y + 1, z))).then(|| air.vi(x, y + 1, z)), air.dx);
                nb((x > 0 && !sk(air.ci(x - 1, y - 1, z)) && !sk(air.ci(x - 1, y, z))).then(|| air.vi(x - 1, y, z)), air.dx);
                nb((x + 1 < nx && !sk(air.ci(x + 1, y - 1, z)) && !sk(air.ci(x + 1, y, z))).then(|| air.vi(x + 1, y, z)), air.dx);
                if z > 0 { nb((!sk(a - 1) && !sk(b - 1)).then(|| f - 1), air.zc[z] - air.zc[z - 1]) }
                if z + 1 < nz { nb((!sk(a + 1) && !sk(b + 1)).then(|| f + 1), air.zc[z + 1] - air.zc[z]) }
                air.v[f] += (acc / 1_000_000) as i64;
            }}}
        }
        let w0 = air.w.clone();
        for y in 0..ny { for x in 0..nx { for z in 1..nz {
            let (a, b) = (air.ci(x, y, z - 1), air.ci(x, y, z));
            if sk(a) || sk(b) { continue }
            let f = air.wi(x, y, z);
            let (k, kx) = ((km[a] + km[b]) / 2, (kmh[a] + kmh[b]) / 2);
            if k == 0 && kx == 0 { continue }
            let mut acc = 0i128;
            let mut nb = |g: Option<usize>, dist: i64| { if let Some(g) = g { acc += nu(if dist == air.dx { kx } else { k }, dist, capped) * (w0[g] - w0[f]) as i128 } };
            if z > 1 { nb((!sk(a - 1)).then(|| f - 1), air.dz[z - 1]) }
            if z + 1 < nz { nb((!sk(b + 1)).then(|| f + 1), air.dz[z]) }
            nb((x > 0 && !sk(air.ci(x - 1, y, z - 1)) && !sk(air.ci(x - 1, y, z))).then(|| air.wi(x - 1, y, z)), air.dx);
            nb((x + 1 < nx && !sk(air.ci(x + 1, y, z - 1)) && !sk(air.ci(x + 1, y, z))).then(|| air.wi(x + 1, y, z)), air.dx);
            if ny > 1 {
                nb((y > 0 && !sk(air.ci(x, y - 1, z - 1)) && !sk(air.ci(x, y - 1, z))).then(|| air.wi(x, y - 1, z)), air.dx);
                nb((y + 1 < ny && !sk(air.ci(x, y + 1, z - 1)) && !sk(air.ci(x, y + 1, z))).then(|| air.wi(x, y + 1, z)), air.dx);
            }
            air.w[f] += (acc / 1_000_000) as i64;
        }}}
    }

    /// Bulk drag at each side face's lowest open level (the lowest air of
    /// the higher of its two columns).
    fn drag(&self, air: &mut Air, dt: i64, skip: Option<&[bool]>) {
        let (nx, ny, nz) = (air.nx, air.ny, air.nz);
        let bots: Vec<Option<usize>> = (0..nx * ny).map(|c| (0..nz).find(|&k| !air.solid[c * nz + k])).collect();
        // V·10⁹·dz / (10⁹·dz + C_d·|V|·dt): ppm × mm/s × ms = 10⁻⁹ mm.
        let damp = |vel: i64, cd: i64, sp: i64, dz: i64| -> i64 {
            let num = 1_000_000_000i128 * dz as i128;
            (vel as i128 * num / (num + cd as i128 * sp as i128 * dt as i128)) as i64
        };
        let u0 = air.u.clone();
        let v0 = air.v.clone();
        for y in 0..ny { for x in 1..nx {
            let (ca, cb) = (y * nx + x - 1, y * nx + x);
            if skip.is_some_and(|s| s[ca] || s[cb]) { continue }
            let (Some(ka), Some(kb)) = (bots[ca], bots[cb]) else { continue };
            let k = ka.max(kb);
            let cd = (self.cd_ppm[ca] + self.cd_ppm[cb]) / 2;
            if cd == 0 { continue }
            let f = air.ui(x, y, k);
            let vb = if ny > 1 { (v0[air.vi(x - 1, y, k)] + v0[air.vi(x - 1, y + 1, k)] + v0[air.vi(x, y, k)] + v0[air.vi(x, y + 1, k)]) / 4 } else { 0 };
            let sp = isqrt((u0[f] as i128 * u0[f] as i128 + vb as i128 * vb as i128) as u128) as i64;
            air.u[f] = damp(u0[f], cd, sp, air.dz[k]);
        }}
        if ny > 1 { for y in 1..ny { for x in 0..nx {
            let (ca, cb) = ((y - 1) * nx + x, y * nx + x);
            if skip.is_some_and(|s| s[ca] || s[cb]) { continue }
            let (Some(ka), Some(kb)) = (bots[ca], bots[cb]) else { continue };
            let k = ka.max(kb);
            let cd = (self.cd_ppm[ca] + self.cd_ppm[cb]) / 2;
            if cd == 0 { continue }
            let f = air.vi(x, y, k);
            let ub = (u0[air.ui(x, y - 1, k)] + u0[air.ui(x + 1, y - 1, k)] + u0[air.ui(x, y, k)] + u0[air.ui(x + 1, y, k)]) / 4;
            let sp = isqrt((v0[f] as i128 * v0[f] as i128 + ub as i128 * ub as i128) as u128) as i64;
            air.v[f] = damp(v0[f], cd, sp, air.dz[k]);
        }}}
    }
}

/// Integer square root (floor).
pub fn isqrt(v: u128) -> u128 {
    if v < 2 { return v }
    // Newton from a power of two above the root: decreases to the floor.
    let bits = 128 - v.leading_zeros();
    let mut x = 1u128 << bits.div_ceil(2);
    loop {
        let y = (x + v / x) / 2;
        if y >= x { return x }
        x = y;
    }
}

#[inline]
fn c_of(air: &Air, i: usize) -> usize { i / air.nz }

// Checkpoints (WO14): every field, read-only (`crate::ck`).
crate::ck_fields!(Mix { cs_milli, kh_over_km, nu_max_ppm, l2, lh2, aniso, thbase, cd_ppm, momentum, kh, capped, ns });
