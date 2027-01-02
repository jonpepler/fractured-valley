//! Work order 10, item 1 (decision 17.2): a conserving moist convective
//! scheme for the 409.6 m air levels and coarser, where convection is only
//! partly resolved ("grey zone"; WO9's towers were one column wide).
//!
//! **Status (decision 17.10, provisional, 8 Dec):** this is the 1.6 km levels'
//! closure. At 409.6 m it is superseded by WO13's seeded storm trigger
//! (`trig3d`): cut at cloud base there, the plumes leave a one-level cloud
//! layer and start cloud early (`results/weather-wo13.md`). It stays behind
//! `shower --conv`.
//!
//! **The scheme: one bulk entraining plume per column (mass flux), with a
//! CAPE closure.** After Tiedtke (1989, *Mon. Wea. Rev.* 117, 1779–1800:
//! bulk mass flux, entrainment ε, compensating subsidence, rain-out in the
//! updraft) and Kain & Fritsch (1990, *J. Atmos. Sci.* 47, 2784–2802; Kain
//! 2004, *J. Appl. Meteor.* 43, 170–181: the dilute parcel, the trigger
//! through a capped layer, and the closure that removes the column's CAPE
//! over a time scale τ). Simplified: no downdraft (the rain the plume makes
//! falls through the resolved air and evaporates there, `moist3d`, which
//! drives resolved downdrafts) and no separate shallow scheme: a plume that
//! stops below its condensation level is a dry thermal, and mixes the
//! boundary layer (the same plume as an eddy-diffusivity/mass-flux updraft,
//! Siebesma et al. 2007, *J. Atmos. Sci.* 64, 1230–1248).
//!
//! **Each call, per column (fixed order; integer only):**
//! 1. *Diagnose.* A plume leaves the column's lowest air cell with that
//!    cell's composition and rises level by level. At each level it mixes
//!    with the cell there (it takes in ε·dz of its mass flux of that cell's
//!    air and gives back as much of its own, ε = 2·10⁻⁴ m⁻¹, Simpson's 0.2/R
//!    for R = 1 km), is brought to saturation equilibrium (the same
//!    saturation and energy as `moist3d`), and rains out c₀·dz of its
//!    condensate above 0.5 g/kg (c₀ = 2·10⁻³ m⁻¹, Lord et al. 1982). Its
//!    buoyancy is the difference in virtual temperature (with condensate
//!    loading) from the cell. Its top is the last buoyant level: either the
//!    top of the first buoyant stretch (a dry or shallow thermal), or, if it
//!    crosses a negative stretch with less than `cin_max` of inhibition
//!    within `cin_depth`, the level of neutral buoyancy of the deep plume.
//! 2. *Closure.* The mass flux A (µg over the step) is the one that removes
//!    CAPE·dt/τ, estimated from what unit flux does: compensating subsidence
//!    warms the cells it passes (their dry static energy gradient), and the
//!    source cell takes in the air above it (its moist static energy
//!    gradient), both lowering the plume's buoyancy. A is capped at a third
//!    of any cell's air on the way (positivity).
//! 3. *Transfer,* every exchange one integer of each field from the
//!    column's state at the start: the source cell gives A of its air
//!    (all its fields) to the plume; at each level the plume and the cell
//!    exchange ε·dz·A both ways; its rain-out goes into that cell's
//!    precipitation (`qr`, which then falls and evaporates in `moist3d`)
//!    with its energy at the plume's temperature; at the top the whole
//!    plume is put into the cell (vapour and cloud by its equilibrium:
//!    detrained cloud spreads as an anvil in the resolved flow); and between
//!    the source and the top each cell sends A of its air to the cell below
//!    (compensating subsidence). Every cell's air is unchanged (nothing for
//!    the pressure solve to balance); air, energy (moist static: `e`
//!    already holds g·z and the latent heat from 0 K) and water are moved,
//!    never made, so the books are exact; no field goes negative.
//!
//! **Scale.** At 102.4 m the shower is resolved (WO9) and the scheme is
//! off. Where σ ≥ 1 (409.6 m, and up to Δx ≈ 1.77 km), (1 − σ)² would
//! switch it off entirely; WO10's own extension (not in Arakawa & Wu or
//! Grell & Freitas) keeps the dry and shallow part at full strength: a
//! condensing plume is cut at its cloud base, with the unscaled closure.
//! The sub-grid thermals then deliver the boundary layer's moisture to cloud
//! base, which brings the resolved onset forward. τ is the tuned number
//! (`tau_ms`, 40 min); onset changes sharply between 40 and 45 min.

use crate::air3d::{part, Air, G_MM};
use crate::moist3d::{Moist, CPD, CV, CW, LF, L0, RV};

#[derive(Clone, Copy, Debug, Default)]
pub struct ConvBooks {
    /// Air lifted by plumes, µg (each µg once per call).
    pub lifted: i128,
    /// Condensate the plumes rained out into the resolved precipitation, µg.
    pub rain: i128,
    /// Column-calls with an active plume: dry, and moist (condensing).
    pub dry: u64,
    pub moist: u64,
}

/// What a column's plume did on the last call (for reports and frames).
#[derive(Clone, Copy, Debug, Default)]
pub struct Plume {
    /// Lowest level with condensate in the plume (0: none), and the top.
    pub base: u8,
    pub top: u8,
    /// Mass flux, mg/(m²·s).
    pub flux: i64,
}

pub struct Conv {
    /// Entrainment, parts per 10⁹ of the mass flux per mm of rise: a
    /// constant (deep plumes) plus `c_eps`/z above the ground in thousandths
    /// (Siebesma et al. 2007's ε = c_ε/z for boundary-layer thermals, c_ε = 0.4).
    pub eps_ppb_mm: i64,
    pub c_eps: i64,
    /// Rain-out, parts per 10⁹ of the condensate above `qn_crit` per mm.
    pub c0_ppb_mm: i64,
    /// Condensate the plume keeps, ppb of its dry air.
    pub qn_crit: i64,
    /// Closure time scale, ms.
    pub tau_ms: i64,
    /// Largest inhibition a plume may cross, mJ/kg, and how high it may look
    /// for its level of free convection, mm above the ground.
    pub cin_max: i64,
    pub cin_depth: i64,
    /// Scale awareness (Arakawa & Wu 2013, *J. Atmos. Sci.* 70, 1977–1992;
    /// Grell & Freitas 2014, *Atmos. Chem. Phys.* 14, 5233–5250): a moist
    /// plume's flux is scaled by (1 − σ)², σ = πR²/Δx² the share of the
    /// column a convective updraft of radius `plume_r_mm` covers. Where σ ≥ 1
    /// (R = 1 km: Δx ≤ 1.77 km, so 409.6 m) moist convection is left to the
    /// resolved flow, and a plume that reaches its condensation level stops
    /// there: the sub-grid thermals deliver the boundary layer's moisture to
    /// cloud base, and the resolved air builds the cloud.
    pub plume_r_mm: i64,
    /// Surface fluxes per column, set by the surface model before each step:
    /// sensible heat and evaporation's latent heat, mW/m². The plume's
    /// trigger diagnosis starts from the source cell plus Troen & Mahrt's
    /// (1986, *Boundary-Layer Meteorol.* 37, 129–148) thermal excess,
    /// θ_ex = b·(w'θ')₀/w_s and q_ex = b·(w'q')₀/w_s with b = 6.5 and w_s
    /// = `ws_mm_s`: the surface layer's thermals are warmer and moister than
    /// the cell's mean. The excess is used only to decide whether and how
    /// high a plume rises (as Kain–Fritsch's trigger perturbation); what is
    /// moved is the cells' own air.
    pub surface: Vec<(i64, i64)>,
    pub ws_mm_s: i64,
    /// WO13 item 4: where σ ≥ 1, stop a condensing plume at the level
    /// *below* its condensation level (it detrains unsaturated there), not
    /// at it: cloud then forms only where the resolved air rises.
    pub below_base: bool,
    /// WO13 item 4: where σ ≥ 1, let a condensing plume rise through up to
    /// `spread_mm` above its condensation level and detrain in equal parts
    /// over that layer (a shallow cumulus layer), not all at its base (0: WO10).
    pub spread_mm: i64,
    /// WO13: a per-column multiplier of the Troen–Mahrt excess, ‰ (set by
    /// `trig3d`'s stochastic trigger; `None` is 1).
    pub mult: Option<Vec<i64>>,
    /// Run every `every` air steps, with their summed dt.
    pub every: u32,
    calls: u32,
    acc_dt: i64,
    pub books: ConvBooks,
    pub plumes: Vec<Plume>,
    /// Time spent, ns (reports only).
    pub ns: u128,
}

/// A parcel's state at a level: temperature mK, ice share ‰, vapour and
/// condensate µg.
#[derive(Clone, Copy, Debug)]
struct Eq { t: i64, f: i64, qv: i64, qn: i64 }

/// Saturation equilibrium of `md` µg of dry air with energy `e` and total
/// water `w` at level k, at constant energy (as `Moist::micro`'s step,
/// iterated three times).
fn equil(mo: &Moist, air: &Air, k: usize, md: i64, e: i128, w: i64) -> Eq {
    let (t, _) = mo.temp_of(air, k, md, e, w, 0);
    let qs = mo.qsat(t, k, 0) as i128;
    if (w as i128) * 1_000_000_000 <= qs * md as i128 { return Eq { t, f: 0, qv: w, qn: 0 } }
    let mut qn = 0i64;
    for _ in 0..3 {
        let (t, f) = mo.temp_of(air, k, md, e, w - qn, qn);
        let qs = mo.qsat(t, k, f) as i128;
        let sat = md as i128 * qs / 1_000_000_000;
        let l = L0 as i128 - (CW - CV) as i128 * t as i128 / 1_000 + LF as i128 * f as i128 / 1_000;
        let tt = t as i128;
        let gamma = 1_000 + l * l * qs / (CPD as i128 * RV as i128 * tt * tt);
        let dm = ((w - qn) as i128 - sat) * 1_000 / gamma;
        qn = (qn as i128 + dm).clamp(0, w as i128) as i64;
    }
    let (t, f) = mo.temp_of(air, k, md, e, w - qn, qn);
    Eq { t, f, qv: w - qn, qn }
}

/// Virtual temperature with condensate loading, mK.
#[inline]
fn tv(t: i64, md: i64, qv: i64, qn: i64) -> i64 {
    let md = md.max(1) as i128;
    let rv = qv as i128 * 1_000_000_000 / md;
    let rn = qn as i128 * 1_000_000_000 / md;
    (t as i128 * (1_000_000_000 + 608 * rv / 1_000 - rn) / 1_000_000_000) as i64
}

#[inline]
fn share(v: i64, amt: i64, m: i64) -> i64 { if m <= 0 { 0 } else { (v as i128 * amt as i128 / m as i128) as i64 } }

/// Scale of the closure's sensitivity (fixed point).
const S: i128 = 1 << 60;

impl Conv {
    pub fn new(ncols: usize) -> Conv {
        Conv {
            eps_ppb_mm: 200, c_eps: 400, c0_ppb_mm: 2_000, qn_crit: 500_000, tau_ms: 2_400_000,
            cin_max: 10_000, cin_depth: 3_000_000, plume_r_mm: 1_000_000, surface: vec![(0, 0); ncols], ws_mm_s: 1_500, mult: None, below_base: false, spread_mm: 0, every: 4, calls: 0, acc_dt: 0,
            books: ConvBooks::default(), plumes: vec![Plume::default(); ncols], ns: 0,
        }
    }

    /// One call after the air's transport (before `Moist::micro`). `skip`:
    /// columns the scheme leaves alone (a nested patch's covered columns).
    pub fn run(&mut self, air: &mut Air, mo: &Moist, dt: i64, skip: Option<&[bool]>) {
        self.acc_dt += dt;
        self.calls += 1;
        if self.calls < self.every { return }
        let dt = self.acc_dt;
        self.calls = 0;
        self.acc_dt = 0;
        let t0 = std::time::Instant::now();
        let nz = air.nz;
        for c in 0..air.nx * air.ny {
            self.plumes[c] = Plume::default();
            if skip.is_some_and(|s| s[c]) { continue }
            let Some(b) = mo.bottom[c] else { continue };
            self.column(air, mo, c, b % nz, dt);
        }
        self.ns += t0.elapsed().as_nanos();
    }

    fn column(&mut self, air: &mut Air, mo: &Moist, c: usize, k0: usize, dt: i64) {
        let nz = air.nz;
        let base = c * nz;
        let i0 = base + k0;
        if k0 + 1 >= nz || air.m[i0] <= 0 { return }
        // ---- 1. diagnose, with the whole source cell as the plume ----
        let p = air.m[i0];
        let mut e = air.e[i0];
        let mut w = air.q[i0] + air.qc[i0] + air.qr[i0];
        // Troen–Mahrt excess: ΔT = 6.5·H/(ρ c_p w_s), Δq = 6.5·E/(ρ L w_s),
        // as energy and water for the whole source mass (ρ cancels: per
        // unit mass, Δe = 6.5·H/(ρ w_s), i.e. 6.5·H·A·dz/(w_s·m)).
        let (mut hs, mut ls) = self.surface[c];
        if let Some(mu) = &self.mult { hs = hs * mu[c] / 1_000; ls = ls * mu[c] / 1_000 }
        if hs > 0 || ls > 0 {
            // Energy: ρc_pΔT·V = 6.5·H·V/w_s; with H in mW/m², V = A·dz,
            // w_s in mm/s: 6 500·H·A[m²]·dz[mm]/w_s µJ (≈ 0.8 K at 200 W/m²).
            let a_dz = air.dx as i128 * air.dx as i128 / 1_000_000 * air.dz[k0] as i128; // m²·mm
            let de = 6_500 * hs.max(0) as i128 * a_dz / self.ws_mm_s as i128; // µJ
            // Water: Δq·m = 6.5·E·V/w_s, E = LE/L with L ≈ 2.5 MJ/kg (µg).
            let dw = 6_500 * ls.max(0) as i128 * a_dz / (2_500 * self.ws_mm_s as i128);
            w += dw as i64;
            e += de + dw * Moist::s_vap(mo.temp(air, i0).0, Moist::gz(air, k0)) as i128 / 1_000_000;
        }
        let z0 = air.zc[k0];
        // Environment per level, filled as the plume rises: T, Tv.
        let mut te = [0i64; 64];
        let mut bpos = [false; 64];
        let mut contr = [0i64; 64];
        let env = |k: usize| -> (i64, i64) {
            let i = base + k;
            let (t, _) = mo.temp(air, i);
            (t, tv(t, air.m[i], air.q[i], air.qc[i] + air.qr[i]))
        };
        let (mut cape, mut cin) = (0i64, 0i64);
        let mut phase = 0u8; // 0 first buoyant stretch, 1 inhibition, 2 deep
        let mut top = 0usize;
        let mut kbase = 0usize;
        for k in k0 + 1..nz {
            let i = base + k;
            if air.solid[i] || air.m[i] <= 0 { break }
            // Mixing with the cell.
            let amt = self.entrain(air, k0, k, p);
            e += part(air.e[i], amt, air.m[i]) - part(e, amt, p);
            w += share(air.q[i] + air.qc[i] + air.qr[i], amt, air.m[i]) - share(w, amt, p);
            let mut s = equil(mo, air, k, p, e, w);
            let r = self.rainout(air, k, p, &s);
            if r > 0 { w -= r; e -= r as i128 * Moist::s_cond(s.t, Moist::gz(air, k), s.f) as i128 / 1_000_000; s.qn -= r }
            if s.qn > 0 && kbase == 0 { kbase = k }
            let (t_e, tv_e) = env(k);
            te[k] = t_e;
            let b = tv(s.t, p, s.qv, s.qn) - tv_e;
            let contrib = (9_810i128 * air.dz[k] as i128 * b as i128 / (t_e.max(1) as i128 * 1_000)) as i64; // mJ/kg
            if b > 0 {
                bpos[k] = true;
                contr[k] = contrib;
                cape += contrib;
                top = k;
                if phase == 1 { phase = 2 }
            } else {
                match phase {
                    // Trigger: the lowest air must be heated above the
                    // level over it (a sunlit, superadiabatic surface layer).
                    0 => { if top == 0 { return } phase = 1; cin -= contrib }
                    1 => cin -= contrib,
                    _ => break,
                }
                if phase == 1 && (cin > self.cin_max || air.zc[k] - z0 > self.cin_depth) { break }
            }
        }
        if top == 0 || cape <= 0 { return }
        // Scale awareness: (1 − σ)² on a moist plume; none at all where σ ≥ 1.
        let sigma = (3_141_593i128 * self.plume_r_mm as i128 * self.plume_r_mm as i128 / (air.dx as i128 * air.dx as i128)).min(1_000_000);
        let scale = (1_000_000 - sigma) * (1_000_000 - sigma) / 1_000_000; // ppm
        let mut truncated = false;
        let natural_top = top;
        if kbase > 0 && scale == 0 {
            truncated = true;
            // Stop at the condensation level (reached across at most
            // `cin_max` of inhibition, as Kain–Fritsch's trigger): cloud base
            // gets the boundary layer's moisture, the resolved air does the rest.
            top = if self.below_base { kbase - 1 } else { kbase };
            // WO13 item 4: or through a shallow cloud layer above the base.
            if self.spread_mm > 0 && !self.below_base {
                while top < natural_top && air.zc[top + 1] - air.zc[kbase] <= self.spread_mm { top += 1 }
            }
            if top <= k0 { return }
            cape = (k0 + 1..=top).filter(|&k| bpos[k]).map(|k| contr[k]).sum();
            if cape <= 0 { return }
        }
        let scale = if kbase > 0 && kbase <= top && !truncated { scale } else { 1_000_000 };
        // Only the levels up to the plume's top count; a deep plume's
        // inhibition is part of its path but not of its CAPE.
        // ---- 2. closure ----
        let h = |k: usize| (air.e[base + k] * 1_000_000 / air.m[base + k] as i128) as i64; // mJ/kg
        let sdry = |k: usize, t: i64| CPD * t + G_MM * air.zc[k] / 1_000; // mJ/kg
        let dh_src = (h(k0 + 1) - h(k0)) as i128;
        let m0 = air.m[i0] as i128;
        let mut g: i128 = 0;
        for k in k0 + 1..=top {
            if !bpos[k] { continue }
            let mk = air.m[base + k] as i128;
            let ds = if k < top {
                let tk1 = if te[k + 1] != 0 { te[k + 1] } else { mo.temp(air, base + k + 1).0 };
                (sdry(k + 1, tk1) - sdry(k, te[k])) as i128
            } else { 0 };
            let sens = ds * S / mk - dh_src * S / m0;
            g += 9_810 * air.dz[k] as i128 * sens / (te[k].max(1) as i128 * CPD as i128 * 1_000);
        }
        if g <= 0 { return }
        let target = cape as i128 * dt as i128 / self.tau_ms as i128; // mJ/kg
        let mut a = (target * S / g * scale / 1_000_000).min(i64::MAX as i128) as i64;
        for k in k0..=top { a = a.min(air.m[base + k] / 3) }
        if a <= 0 { return }
        // ---- 3. transfer ----
        // The plume's mass at each level: `a` up to `kd`, then (with
        // `spread_mm`, truncated plumes) detrained in equal parts from kd to
        // the top, so the subsidence between k + 1 and k is pm(k + 1) and
        // every cell still keeps its air. Without it, kd = top: as WO10.
        let kd = if truncated && self.spread_mm > 0 && kbase > k0 && kbase < top { kbase } else { top };
        let nd = (top - kd + 1) as i128;
        let pm = |k: usize| -> i64 { if k <= kd { a } else if k > top { 0 } else { (a as i128 * (top + 1 - k) as i128 / nd) as i64 } };
        // (Energy, second of the five, needs more than 64 bits in a wide cell: bug 106.)
        let old: Vec<[i128; 5]> = (k0..=top).map(|k| { let i = base + k; [air.m[i] as i128, air.e[i], air.q[i] as i128, air.qc[i] as i128, air.qr[i] as i128] }).collect();
        let o = |k: usize| old[k - k0];
        let mut d = vec![[0i128; 5]; top - k0 + 1];
        let take = |src: [i128; 5], amt: i64| -> [i128; 5] { let of = |v: i128| if src[0] <= 0 { 0 } else { part(v, amt, src[0] as i64) }; [amt as i128, of(src[1]), of(src[2]), of(src[3]), of(src[4])] };
        // Source → plume.
        let s0 = take(o(k0), a);
        for f in 0..5 { d[0][f] -= s0[f] }
        let (mut pe, mut pw) = (s0[1], (s0[2] + s0[3] + s0[4]) as i64);
        // Compensating subsidence: k + 1 → k.
        for k in k0..top {
            let sv = take(o(k + 1), pm(k + 1));
            for f in 0..5 { d[k + 1 - k0][f] -= sv[f]; d[k - k0][f] += sv[f] }
        }
        let mut rain = 0i64;
        let mut based = 0u8;
        for k in k0 + 1..=top {
            let j = k - k0;
            let p = pm(k);
            let amt = self.entrain(air, k0, k, p);
            if amt > 0 {
                // Plume → cell, split as the plume's equilibrium here.
                let s = equil(mo, air, k, p, pe, pw);
                let (de, dw) = (part(pe, amt, p), share(pw, amt, p));
                let dv = share(s.qv, dw, pw.max(1)).min(dw);
                d[j][0] += amt as i128; d[j][1] += de; d[j][2] += dv as i128; d[j][3] += (dw - dv) as i128;
                pe -= de; pw -= dw;
                // Cell → plume.
                let ce = take(o(k), amt);
                for f in 0..5 { d[j][f] -= ce[f] }
                pe += ce[1]; pw += (ce[2] + ce[3] + ce[4]) as i64;
            }
            let s = equil(mo, air, k, p, pe, pw);
            let r = self.rainout(air, k, p, &s);
            if r > 0 {
                let er = r as i128 * Moist::s_cond(s.t, Moist::gz(air, k), s.f) as i128 / 1_000_000;
                pw -= r; pe -= er;
                d[j][4] += r as i128; d[j][1] += er;
                rain += r;
            }
            if s.qn > 0 && based == 0 { based = k as u8 }
            if k == top {
                let s = equil(mo, air, k, p, pe, pw);
                let qn = s.qn.clamp(0, pw);
                d[j][0] += p as i128; d[j][1] += pe; d[j][2] += (pw - qn) as i128; d[j][3] += qn as i128;
            } else if k >= kd {
                // Detrain pm(k) − pm(k + 1) here, split as the plume's equilibrium.
                let dk = p - pm(k + 1);
                if dk > 0 {
                    let s = equil(mo, air, k, p, pe, pw);
                    let (de, dw) = (part(pe, dk, p), share(pw, dk, p));
                    let dv = share(s.qv, dw, pw.max(1)).min(dw);
                    d[j][0] += dk as i128; d[j][1] += de; d[j][2] += dv as i128; d[j][3] += (dw - dv) as i128;
                    pe -= de; pw -= dw;
                }
            }
        }
        for (j, dd) in d.iter().enumerate() {
            let i = base + k0 + j;
            air.m[i] += dd[0] as i64; air.e[i] += dd[1]; air.q[i] += dd[2] as i64; air.qc[i] += dd[3] as i64; air.qr[i] += dd[4] as i64;
            debug_assert!(air.m[i] > 0 && air.q[i] >= 0 && air.qc[i] >= 0 && air.qr[i] >= 0, "conv3d: negative at level {}", k0 + j);
        }
        self.books.lifted += a as i128;
        self.books.rain += rain as i128;
        if based > 0 { self.books.moist += 1 } else { self.books.dry += 1 }
        let area_m2 = (air.dx as i128 * air.dx as i128 / 1_000_000).max(1);
        self.plumes[c] = Plume { base: based, top: top as u8, flux: (a as i128 * 1_000 / (area_m2 * dt as i128)) as i64 };
    }

    /// Air a plume of `p` µg exchanges with the cell at level k (each way), µg.
    fn entrain(&self, air: &Air, k0: usize, k: usize, p: i64) -> i64 {
        let zg = (air.zc[k] - air.zc[k0] + air.dz[k0] / 2).max(1); // mm above the ground
        let eps = self.eps_ppb_mm as i128 + self.c_eps as i128 * 1_000_000 / zg as i128; // ppb per mm
        ((p as i128 * eps * air.dz[k] as i128 / 1_000_000_000) as i64).min(p)
    }

    /// Condensate the plume rains out at level k, µg.
    fn rainout(&self, air: &Air, k: usize, p: i64, s: &Eq) -> i64 {
        let keep = (p as i128 * self.qn_crit as i128 / 1_000_000_000) as i64;
        if s.qn <= keep { return 0 }
        let frac = (self.c0_ppb_mm as i128 * air.dz[k] as i128).min(1_000_000_000);
        ((s.qn - keep) as i128 * frac / 1_000_000_000) as i64
    }
}

// Checkpoints (WO14): every field, read-only (`crate::ck`).
crate::ck_fields!(Conv { eps_ppb_mm, c_eps, c0_ppb_mm, qn_crit, tau_ms, cin_max, cin_depth, plume_r_mm, surface, ws_mm_s, below_base, spread_mm, mult, every, calls, acc_dt, books, plumes, ns });
