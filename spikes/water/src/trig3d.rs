//! Work order 13: a deterministic stochastic trigger for resolved
//! convection at 409.6 m.
//!
//! **Why.** At 409.6 m the air resolves deep convection only coarsely (the
//! grey zone). Its boundary layer is smooth over each 409.6 m column, so
//! thermals reach cloud base in few places and late: first rain 30 min after
//! the same-area 102.4 m reference's, and on a common 409.6 m grid 3.5 cores
//! per 100 km² against its 4.6 (WO10's "3 against 24" counted the reference
//! on its own, finer grid; `results/weather-wo13.md`). Kilometre-scale models
//! have the same bias and fix it by putting back the sub-grid variability of
//! the boundary layer as random, spatially correlated perturbations:
//! - Kober & Craig 2016, *J. Atmos. Sci.* 73, 2893–2911 (physically based
//!   stochastic perturbations, "PSP"): θ and q perturbations in the boundary
//!   layer whose amplitude is the sub-grid variance implied by the surface
//!   fluxes, on a correlation length of a few grid lengths, renewed on the
//!   eddy turnover time (10 min);
//! - Hirt et al. 2019, *Mon. Wea. Rev.* 147, 3917–3934 (PSP2: the same, with
//!   time-correlated fields and zero mean over the domain);
//! - Clark et al. 2021, *Q. J. R. Meteorol. Soc.* 147, 1877–1898 (stochastic
//!   boundary-layer perturbations in the Met Office's 1.5 km model);
//! - Plant & Craig 2008, *J. Atmos. Sci.* 65, 87–105: the number of clouds in
//!   a grid box is random (Poisson, from equilibrium statistics), so a
//!   deterministic grid-mean trigger is too uniform at small Δx; and the
//!   stochastic trigger of Bright & Mullen 2002, *Wea. Forecasting* 17,
//!   99–114 (random temperature perturbation in Kain–Fritsch's trigger).
//!
//! **The scheme (integer, books exact by construction).**
//! - A seeded field η(x, y, t) in [−1000, 1000] ‰: values at the nodes of a
//!   lattice of side `len_mm` in **world** coordinates, hashed (SplitMix64)
//!   from the world seed, the node and a time window of `tau_ms`; smoothstep
//!   (C¹) between nodes, linear between windows. (Plain bilinear weights would
//!   make the net exchange below, the Laplacian of η, vanish inside every
//!   lattice cell and sit on the lattice's lines.) It depends only on world
//!   position, time and seed: the same on every machine and for every
//!   observer, never on players, and the same field at 409.6 m and 102.4 m.
//! - Sub-grid thermals gather the surface's heat and vapour into some places
//!   at the expense of others. That is put back as a zero-sum exchange
//!   between neighbouring columns' lowest air: across each face between
//!   columns a and b the air at each level from the higher of their two
//!   lowest air levels up to `depth_mm` (shared by thickness) exchanges, per step,
//!   - heat F_e = α_θ · (η_a − η_b)/4 · H̄ · A · dt, H̄ the two columns'
//!     mean positive sensible flux,
//!   - vapour F_q = α_q · (η_a − η_b)/4 · Ē/L · A · dt (Ē their mean
//!     positive latent flux), carried with vapour's energy at the level's
//!     base-state temperature (as the surface's evaporation brings it).
//!   Summed over a column's four faces this is α·(η − η̄_neighbours)·H, a
//!   discrete Laplacian of η. With smoothstep weights
//!   and a 1.6 km lattice at 409.6 m its spread is about 6 % of α·H (sd
//!   60 ‰ against η's 420; 99th percentile 171 ‰), so the recommended
//!   α = 5 000 ‰ varies a column's heating by ±0.3 H (sd), ±0.9 H at the
//!   99th percentile.
//! - Each face moves one integer of energy and one of vapour, taken from one
//!   cell and given to the other, so air, water and energy are exact; a face
//!   moves at most 1/16 of the donor's vapour, so nothing goes negative.
//!   Fluxes are computed from the state at the start of the call and
//!   applied together: no dependence on order or threads.
//! - Optionally the same field multiplies `conv3d`'s Troen–Mahrt excess
//!   (`mult`: 1 + α_c·η, at least 0), as Bright & Mullen's trigger.

use crate::air3d::Air;
use crate::moist3d::Moist;

/// SplitMix64 (Steele, Lea & Flood 2014): integer, the same everywhere.
#[inline]
pub fn mix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TrigBooks {
    /// Heat and vapour moved across faces (each face's |F| once), µJ and µg.
    pub heat: i128,
    pub vapour: i128,
}

pub struct Trigger {
    pub seed: u64,
    /// Lattice side, mm (world coordinates), and window, ms.
    pub len_mm: i64,
    pub tau_ms: i64,
    /// Amplitudes, ‰: heat, vapour, and `conv3d`'s excess multiplier.
    pub a_heat: i64,
    pub a_vap: i64,
    pub a_conv: i64,
    /// Vertical-velocity tendency amplitude, ‰ of (1 m/s per window).
    pub a_w: i64,
    /// Depth the exchange is spread over, mm above the higher of the two
    /// columns' lowest air (0: that level only).
    pub depth_mm: i64,
    /// World position of the grid's corner (mm), so a patch or a moved map
    /// sees the same field.
    pub x0_mm: i64,
    pub y0_mm: i64,
    /// η per column at the last call, ‰ (reports, frames, `conv3d`).
    pub eta: Vec<i64>,
    /// Run every `every` steps, with their summed dt.
    pub every: u32,
    /// Smoothstep (cubic Hermite) weights between lattice nodes, the default.
    /// A column's net exchange is the discrete Laplacian of η; with plain
    /// bilinear weights (`false`, the first WO13 sweep) that is zero inside
    /// every lattice cell, so the forcing sat on the lattice's lines.
    pub smooth: bool,
    calls: u32,
    acc_dt: i64,
    /// The window and its and the next window's fields (see `field`).
    cache: (i64, Vec<i64>, Vec<i64>),
    pub books: TrigBooks,
    pub ns: u128,
}

impl Trigger {
    pub fn new(ncols: usize, seed: u64) -> Trigger {
        Trigger { seed, len_mm: 1_600_000, tau_ms: 600_000, a_heat: 1_000, a_vap: 1_000, a_conv: 0, a_w: 0, depth_mm: 0, x0_mm: 0, y0_mm: 0, eta: vec![0; ncols], every: 4, smooth: true, calls: 0, acc_dt: 0, cache: (i64::MIN, vec![], vec![]), books: TrigBooks::default(), ns: 0 }
    }

    /// The lattice value at node (i, j) in window w, ‰ in [−1000, 1000].
    #[inline]
    fn node(&self, i: i64, j: i64, w: i64) -> i64 {
        let h = mix64(self.seed ^ mix64((i as u64).wrapping_mul(0x1F1F_1F1F) ^ mix64((j as u64) ^ mix64(w as u64 ^ 0x5EED))));
        (h % 2_001) as i64 - 1_000
    }

    /// η at world position (x, y) mm and time t ms, ‰.
    /// Interpolation weight for a position f ‰ across a lattice cell:
    /// smoothstep 3f² − 2f³, or f itself when not `smooth`.
    #[inline]
    fn wt(&self, f: i64) -> i64 { if self.smooth { f * f * (3_000 - 2 * f) / 1_000_000 } else { f } }

    pub fn eta_at(&self, x: i64, y: i64, t: i64) -> i64 {
        let l = self.len_mm;
        let (i, j) = (x.div_euclid(l), y.div_euclid(l));
        let (fx, fy) = (self.wt(x.rem_euclid(l) * 1_000 / l), self.wt(y.rem_euclid(l) * 1_000 / l)); // ‰
        let w = t.div_euclid(self.tau_ms);
        let ft = t.rem_euclid(self.tau_ms) * 1_000 / self.tau_ms;
        let at = |w: i64| -> i64 {
            let a = self.node(i, j, w) * (1_000 - fx) + self.node(i + 1, j, w) * fx;
            let b = self.node(i, j + 1, w) * (1_000 - fx) + self.node(i + 1, j + 1, w) * fx;
            (a * (1_000 - fy) + b * fy) / 1_000_000
        };
        (at(w) * (1_000 - ft) + at(w + 1) * ft) / 1_000
    }

    /// The spatial field of window w at the grid's column centres, ‰.
    fn window(&self, air: &Air, w: i64) -> Vec<i64> {
        let (nx, ny, dx, l) = (air.nx, air.ny, air.dx, self.len_mm);
        let mut out = vec![0i64; nx * ny];
        for j in 0..ny { for i in 0..nx {
            let (x, y) = (self.x0_mm + i as i64 * dx + dx / 2, self.y0_mm + j as i64 * dx + dx / 2);
            let (li, lj) = (x.div_euclid(l), y.div_euclid(l));
            let (fx, fy) = (self.wt(x.rem_euclid(l) * 1_000 / l), self.wt(y.rem_euclid(l) * 1_000 / l));
            let a = self.node(li, lj, w) * (1_000 - fx) + self.node(li + 1, lj, w) * fx;
            let b = self.node(li, lj + 1, w) * (1_000 - fx) + self.node(li + 1, lj + 1, w) * fx;
            out[j * nx + i] = (a * (1_000 - fy) + b * fy) / 1_000_000;
        }}
        out
    }

    /// Fills `eta` for the grid's columns at time t (equal to `eta_at` at
    /// each column's centre). The two windows' spatial fields are cached and
    /// rebuilt only when the window changes, so a step costs one blend per column.
    pub fn field(&mut self, air: &Air, t: i64) {
        let w = t.div_euclid(self.tau_ms);
        let ft = t.rem_euclid(self.tau_ms) * 1_000 / self.tau_ms;
        if self.cache.0 != w || self.cache.1.len() != air.nx * air.ny {
            let a = if self.cache.0 + 1 == w && self.cache.2.len() == air.nx * air.ny { std::mem::take(&mut self.cache.2) } else { self.window(air, w) };
            self.cache = (w, a, self.window(air, w + 1));
        }
        let (a, b) = (&self.cache.1, &self.cache.2);
        for c in 0..self.eta.len() { self.eta[c] = (a[c] * (1_000 - ft) + b[c] * ft) / 1_000 }
    }

    /// One step: the zero-sum exchange of heat and vapour between
    /// neighbouring columns' lowest air, from the surface fluxes `flux`
    /// (sensible, latent; mW/m²) of this step. `t` is the time of day, ms.
    pub fn apply(&mut self, air: &mut Air, mo: &Moist, flux: &[(i64, i64)], t: i64, dt: i64) {
        // Every `every` steps, with their summed dt (the field changes on a
        // window of minutes, so this is the same forcing at a quarter of the cost).
        self.acc_dt += dt;
        self.calls += 1;
        if self.calls < self.every { return }
        let dt = self.acc_dt;
        self.calls = 0;
        self.acc_dt = 0;
        let t0 = std::time::Instant::now();
        self.field(air, t);
        if self.a_heat == 0 && self.a_vap == 0 && self.a_w == 0 { self.ns += t0.elapsed().as_nanos(); return }
        let (nx, ny, nz) = (air.nx, air.ny, air.nz);
        let area = air.dx as i128 * air.dx as i128 / 1_000_000; // m²
        // Faces in a fixed order: x faces, then y faces. Each face's level
        // is the higher of its two columns' lowest air levels; its deltas
        // (cell, energy, vapour) are applied after all faces are computed.
        let mut acc: Vec<(usize, i64, i64)> = Vec::with_capacity(4 * nx * ny);
        let adt = area as i64 * dt; // m²·ms
        let sv: Vec<i64> = (0..nz).map(|k| Moist::s_vap(mo.tbar(air, k), 0)).collect();
        let face = |a: usize, b: usize, acc: &mut Vec<(usize, i64, i64)>| {
            let (Some(ia), Some(ib)) = (mo.bottom[a], mo.bottom[b]) else { return };
            let k0 = (ia % nz).max(ib % nz);
            let d_eta = (self.eta[a] - self.eta[b]) as i128; // ‰, positive: into a
            if d_eta == 0 { return }
            let h = (flux[a].0.max(0) + flux[b].0.max(0)) as i128 / 2; // mW/m²
            let le = (flux[a].1.max(0) + flux[b].1.max(0)) as i128 / 2;
            if h == 0 && le == 0 { return }
            // Heat, µJ: α‰·Δη‰/4 · H[mW/m²] · A[m²] · dt[ms]; in i64
            // (H·A·dt summed over `every` steps < 10¹⁶, α·Δη < 10⁸ for α ≤ 50 000‰:
            // the product stays under 10¹⁷).
            let fe = (self.a_heat * d_eta as i64 * (h as i64 * adt / 4_000_000)) as i128;
            // Vapour, µg: E = LE/L, L ≈ 2.5 MJ/kg → µg = mW/m²·m²·ms / 2 500.
            let fq = (self.a_vap * d_eta as i64 * (le as i64 * adt / 10_000_000) / 1_000) as i128;
            // Spread over the levels from k0 up to `depth_mm` above the
            // higher ground (at least one level), by thickness.
            let z_top = air.zc[k0] - air.dz[k0] / 2 + self.depth_mm;
            let mut k1 = k0;
            while k1 + 1 < nz && air.zc[k1 + 1] < z_top { k1 += 1 }
            let dz_sum: i64 = (k0..=k1).map(|k| air.dz[k]).sum();
            for k in k0..=k1 {
                let (ca, cb) = (a * nz + k, b * nz + k);
                if air.solid[ca] || air.solid[cb] || air.m[ca] <= 0 || air.m[cb] <= 0 { continue }
                // Share by thickness in 2⁻²⁰ units: a multiply and a shift.
                let w = ((air.dz[k] << 20) / dz_sum) as i128;
                let fe_k = ((fe * w) >> 20) as i64;
                let fq_k = (fq * w) >> 20;
                let (don, rec) = if fq_k >= 0 { (cb, ca) } else { (ca, cb) };
                let fq_k = (fq_k.unsigned_abs() as i64).min(air.q[don] >> 4);
                // The vapour's energy at the level's base-state temperature
                // (as `Moist::vapour_energy`, without solving for T: a few
                // kelvin off changes it by under 0.3 %; the books take what is moved).
                let ev = if fq_k > 0 { (fq_k as i128 * sv[k] as i128 / 1_000_000) as i64 } else { 0 };
                // Positive fe: heat from b into a.
                acc.push((ca, fe_k, 0)); acc.push((cb, -fe_k, 0));
                if fq_k > 0 { acc.push((rec, ev, fq_k)); acc.push((don, -ev, -fq_k)) }
            }
        };
        for j in 0..ny { for i in 0..nx - 1 { face(j * nx + i, j * nx + i + 1, &mut acc) } }
        for j in 0..ny - 1 { for i in 0..nx { face(j * nx + i, (j + 1) * nx + i, &mut acc) } }
        for &(cell, e, q) in &acc {
            air.e[cell] += e as i128;
            air.q[cell] += q;
            if e > 0 { self.books.heat += e as i128 }
            if q > 0 { self.books.vapour += q as i128 }
        }
        debug_assert!(acc.iter().all(|&(c, _, _)| air.q[c] >= 0 && air.e[c] > 0));
        // Vertical velocity (Hirt et al. 2019's PSP2): a tendency on the w
        // faces inside the boundary layer, a_w·η·(1 m/s)/τ scaled by the
        // column's sensible flux up to 200 W/m². The pressure solve then
        // makes it a resolved overturning; w is momentum, not a booked field.
        if self.a_w != 0 {
            for c in 0..nx * ny {
                let Some(ib) = mo.bottom[c] else { continue };
                let k0 = ib % nz;
                let hf = (flux[c].0.max(0) as i128 * 1_000 / 200_000).min(1_000); // ‰
                if hf == 0 { continue }
                let dw = (self.a_w as i128 * self.eta[c] as i128 * hf * dt as i128 / (self.tau_ms as i128 * 1_000_000)) as i64; // mm/s
                if dw == 0 { continue }
                let z_top = air.zc[k0] - air.dz[k0] / 2 + self.depth_mm.max(1_000_000);
                let mut zf = k0 + 1;
                while zf < nz && air.zc[zf] < z_top { air.w[c * (nz + 1) + zf] += dw; zf += 1 }
            }
        }
        self.ns += t0.elapsed().as_nanos();
    }

    /// `conv3d`'s excess multiplier per column, ‰ (1 + α_c·η, at least 0).
    pub fn conv_mult(&self) -> Vec<i64> {
        self.eta.iter().map(|&e| (1_000 + self.a_conv * e / 1_000).max(0)).collect()
    }
}

// Checkpoints (WO14): every field, read-only (`crate::ck`).
crate::ck_fields!(Trigger { seed, len_mm, tau_ms, a_heat, a_vap, a_conv, a_w, depth_mm, x0_mm, y0_mm, eta, every, smooth, calls, acc_dt, cache, books, ns });
