//! Daily light at plant cells on the growth clock (design note §3.3, plan B).
//!
//! For each cell and each of the day's beams ([`crate::calendar::beams`]),
//! march from the cell towards the light and attenuate by what lies in the
//! way, with the engine's own optics: a permeable cell's solid blades
//! attenuate by κ = σ·share/4 per metre (fv-core `rad::band_kappa`), an
//! opaque cell stops the beam. The cell itself then absorbs its share.
//!
//! This is a second evaluation of light from the same matter, like a cache;
//! it must stay within the gate of the engine's own field (ruling R2).

use crate::calendar::{Beam, ONE};
use fv_core::cell::Cell;
use fv_core::rad::absorb_table;
use fv_core::substance::*;
use fv_core::units::Fraction;
use fv_core::world::World;

/// A permeable cell's attenuation, Q16 per metre: the engine's κ for solids.
pub fn kappa(c: &Cell, subs: &[Substance]) -> i64 {
    let sub = &subs[c.substance as usize];
    let share = c.solid_share(subs).0 as i64;
    sub.surface_per_volume * share / Fraction::ONE.0 as i64 * ONE / 4
}

/// The share of visible light a substance's solid absorbs (not scattered),
/// out of 1000: one minus the mean of its R, G, B albedos.
pub fn absorptance_permille(s: &Substance) -> i64 {
    let a = &s.optics.albedo;
    let mean = (a[1].0 as u128 + a[2].0 as u128 + a[3].0 as u128) / 3;
    1_000 - (mean * 1_000 / Fraction::ONE.0 as u128) as i64
}

/// e^(−τ) out of 2³², τ in Q16.
fn transmit(tau_q16: i64) -> u64 {
    let i = (tau_q16 >> 8).clamp(0, 4095) as usize;
    Fraction::ONE.0 - absorb_table()[i]
}

/// Step along a ray, in Q16 cells.
const STEP: i64 = ONE / 2;
/// Step length in metres × Q16, for a 10 cm cell: 0.05 m.
const STEP_M_Q16: i64 = CELL_MM * ONE / 2 / 1_000;

/// The fraction of a beam along `dir` (towards the light) that reaches cell
/// `p` from outside it, out of 2³². Rays leaving the box are unshaded.
pub fn reach(w: &World, p: [usize; 3], dir: [i64; 3]) -> u64 {
    let subs = &w.subs;
    let len = (dir[0].abs()).max(dir[1].abs()).max(dir[2].abs());
    if len == 0 { return 0 }
    // Normalise so the largest component moves STEP a step.
    let d = [dir[0] * STEP / len, dir[1] * STEP / len, dir[2] * STEP / len];
    // Metres per step along the ray: STEP_M · |dir| / max component.
    let norm = crate::calendar::isqrt(dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]);
    let step_m = STEP_M_Q16 * norm / len;
    let mut pos = [p[0] as i64 * ONE + ONE / 2, p[1] as i64 * ONE + ONE / 2, p[2] as i64 * ONE + ONE / 2];
    let start = [p[0] as i64, p[1] as i64, p[2] as i64];
    let mut tau = 0i64;
    loop {
        for k in 0..3 { pos[k] += d[k] }
        let c = [pos[0].div_euclid(ONE), pos[1].div_euclid(ONE), pos[2].div_euclid(ONE)];
        if c == start { continue }
        if !w.inside(c[0], c[1], c[2]) { break }
        let cell = w.get(c[0] as usize, c[1] as usize, c[2] as usize);
        if cell.substance == NONE && cell.water.0 == 0 { continue }
        if cell.opaque(subs) { return 0 }
        tau += kappa(cell, subs) * step_m / ONE;
        if tau >= 4096 << 8 { return 0 }
    }
    transmit(tau)
}

/// PAR energy (J) cell `p` absorbs over the day from `beams`.
pub fn absorbed_j(w: &World, p: [usize; 3], beams: &[Beam]) -> i64 {
    let subs = &w.subs;
    let c = w.get(p[0], p[1], p[2]);
    let s = &subs[c.substance as usize];
    if c.substance == NONE { return 0 }
    let area_m2_q16 = CELL_MM * CELL_MM * ONE / 1_000_000; // a face, m², Q16
    let ab = absorptance_permille(s);
    let mut total = 0i64;
    for b in beams {
        let r = reach(w, p, b.dir);
        if r == 0 { continue }
        let (ax, ay, az) = (b.dir[0].abs(), b.dir[1].abs(), b.dir[2].abs());
        let norm = crate::calendar::isqrt(b.dir[0] * b.dir[0] + b.dir[1] * b.dir[1] + b.dir[2] * b.dir[2]).max(1);
        // A cube's cross-section seen along the beam: (|dx|+|dy|+|dz|)·a².
        let proj_q16 = area_m2_q16 * (ax + ay + az) / norm;
        let intercept = if c.opaque(subs) {
            // An opaque cell catches light on its faces towards the beam: it
            // can only be reached through open faces, which `reach` checked
            // along the ray; take the top face's share (most plant cells
            // that are opaque are soil under a gap, lit from above).
            (area_m2_q16 * az / norm) as i128 * Fraction::ONE.0 as i128
        } else {
            // Mean path through the cube along the beam: V / cross-section.
            let path_m_q16 = (CELL_MM * ONE / 1_000) * norm / (ax + ay + az).max(1);
            let tau = kappa(c, subs) * path_m_q16 / ONE;
            proj_q16 as i128 * (Fraction::ONE.0 - transmit(tau)) as i128
        };
        // J = (J/m²) × m² × reach × intercepted × absorptance.
        let e = b.j_per_m2 as i128 * intercept / ONE as i128 / Fraction::ONE.0 as i128;
        total += (e * r as i128 / Fraction::ONE.0 as i128 * ab as i128 / 1_000) as i64;
    }
    total
}

// ---------------------------------------------------------------------
// The sweep: every cell's light from a beam in one pass over the box.
// ---------------------------------------------------------------------

/// Transmittance out of 2³² as the sweep carries it.
const T_ONE: u64 = 1 << 32;
/// A cell that stops light, in [`Optic::kappa`].
const OPAQUE: i32 = -1;

/// e^(−τ) out of 2³², τ in Q16, rounded to the table's nearest step (the
/// sweep multiplies one per cell, so truncating would bias it).
#[inline]
fn transmit_round(tab: &[u64], tau_q16: i64) -> u64 {
    let i = ((tau_q16 + 128) >> 8).clamp(0, 4095) as usize;
    Fraction::ONE.0 - tab[i]
}

/// How the sweep turns the light reaching a cell into light it absorbs.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Model {
    /// `false`: as [`absorbed_j`] (the cube's cross-section along the beam,
    /// lit by what reaches its centre). `true`: by the flux through the
    /// cell's face across the sweep's axis, less what leaves through the
    /// next layer — energy-conserving, so a uniform slab absorbs exactly
    /// 1 − e^(−τ/sin h), as the engine's beams do.
    pub layer: bool,
    /// Absorptance weighted by sunlight's visible bands (as the engine
    /// absorbs it) instead of the plain mean of R, G, B albedos.
    pub sun_weighted: bool,
    /// Of the light a permeable cell scatters, the share it takes back
    /// itself (the engine's scattered packets are mostly caught by the
    /// nearest leaves): r = 1 − e^(−κ·L) over this scatter length L, mm
    /// (0: none), and its absorptance becomes a + (1 − a)·r.
    pub recapture_mm: i64,
}

impl Model {
    /// The march's model ([`absorbed_j`]), swept.
    pub const MARCH: Model = Model { layer: false, sun_weighted: false, recapture_mm: 0 };
    /// Calibrated against the engine's own light field (examples/light_check.rs).
    pub const ENGINE: Model = Model { layer: true, sun_weighted: true, recapture_mm: 400 };
}

/// Visible absorptance out of 1000, weighted by the sun's red, green and blue shares.
pub fn absorptance_sun_permille(s: &Substance) -> i64 {
    let bands = fv_core::tables::tables().bands[fv_core::rad::SUN_K as usize];
    let (mut num, mut den) = (0u128, 0u128);
    for b in 1..4 {
        num += bands[b] as u128 * (Fraction::ONE.0 - s.optics.albedo[b].0) as u128;
        den += bands[b] as u128;
    }
    (num * 1_000 / Fraction::ONE.0 as u128 / den.max(1)) as i64
}

/// Each cell's optics as the sweep reads them, gathered once from the world
/// (x fastest, then y, then z).
pub struct Optic {
    pub dims: [usize; 3],
    /// κ, Q16 per metre ([`kappa`]); `OPAQUE` (−1) for a cell that stops light.
    pub kappa: Vec<i32>,
    /// Absorptance out of 1000 of a cell with matter in it; 0 for air.
    pub ab: Vec<u16>,
    pub model: Model,
}

impl Optic {
    pub fn of(w: &World, model: Model) -> Optic {
        let subs = &w.subs;
        let abs: Vec<u16> = subs.iter().map(|s| if model.sun_weighted { absorptance_sun_permille(s) } else { absorptance_permille(s) }.clamp(0, 1_000) as u16).collect();
        let tab = absorb_table();
        let dims = [w.nx, w.ny, w.nz];
        let n = dims[0] * dims[1] * dims[2];
        let (mut ks, mut ab) = (vec![0i32; n], vec![0u16; n]);
        let mut i = 0;
        for z in 0..dims[2] { for y in 0..dims[1] { for x in 0..dims[0] {
            let c = w.get(x, y, z);
            if c.substance != NONE {
                ab[i] = abs[c.substance as usize];
                ks[i] = if c.opaque(subs) { OPAQUE } else { kappa(c, subs).clamp(0, i32::MAX as i64) as i32 };
                if ks[i] > 0 && model.recapture_mm > 0 {
                    let r = (T_ONE - transmit_round(tab, ks[i] as i64 * model.recapture_mm / 1_000)) as u128;
                    let a = ab[i] as u128;
                    ab[i] = (a + (((1_000 - a) * r) >> 32)) as u16;
                }
            } else if c.water.0 != 0 && c.opaque(subs) {
                ks[i] = OPAQUE;
            }
            i += 1;
        }}}
        Optic { dims, kappa: ks, ab, model }
    }
    #[inline]
    pub fn index(&self, p: [usize; 3]) -> usize { p[0] + self.dims[0] * (p[1] + self.dims[1] * p[2]) }
}

/// The day's absorbed PAR per cell, J (dense, [`Optic`] order).
pub struct Field { pub dims: [usize; 3], pub j: Vec<i64> }

impl Field {
    #[inline]
    pub fn at(&self, p: [usize; 3]) -> i64 { self.j[p[0] + self.dims[0] * (p[1] + self.dims[1] * p[2])] }
    /// Every cell that absorbed something: (x, y, z) and J.
    pub fn nonzero(&self) -> impl Iterator<Item = ([usize; 3], i64)> + '_ {
        let [nx, ny, _] = self.dims;
        self.j.iter().enumerate().filter(|(_, &e)| e != 0).map(move |(i, &e)| ([i % nx, i / nx % ny, i / (nx * ny)], e))
    }
}

/// The PAR every cell absorbs over the day from `beams`, by the engine-
/// calibrated [`Model::ENGINE`], in one sweep per beam instead of a march
/// per cell per beam.
pub fn sweep(w: &World, beams: &[Beam]) -> Field { sweep_optic(&Optic::of(w, Model::ENGINE), beams) }

/// [`sweep`] with [`absorbed_j`]'s model ([`Model::MARCH`]).
pub fn sweep_march(w: &World, beams: &[Beam]) -> Field { sweep_optic(&Optic::of(w, Model::MARCH), beams) }

/// The sweep on optics already gathered (reuse them across days while the
/// cells don't change).
///
/// For a beam, the box is cut into layers across its dominant axis and
/// walked from the light's side. A cell's incoming transmittance is the
/// previous layer's outgoing transmittance, sampled bilinearly where the
/// ray from the cell's centre crosses that layer's centre plane (the
/// lateral shift is the same for every cell, so the four weights are fixed
/// per beam); its outgoing transmittance is that times e^(−κ·ℓ), ℓ the
/// path across one layer, or 0
/// if the cell is opaque. Outside the box's sides the light is unshaded, as
/// in [`reach`]. Integers only; the result depends on nothing but the cells
/// and the beams.
///
/// Cost: O(cells × beams), a few multiplies per cell. What it gives up
/// against the march: the interpolation blurs a shadow's edge by about
/// √(layers crossed)·(lateral shift) cells; a cell's total stays close.
pub fn sweep_optic(o: &Optic, beams: &[Beam]) -> Field {
    let dims = o.dims;
    let m = o.model;
    let mut out = vec![0i64; o.kappa.len()];
    let tab = absorb_table();
    let stride = [1usize, dims[0], dims[0] * dims[1]];
    let area_m2_q16 = CELL_MM * CELL_MM * ONE / 1_000_000;
    let mut prev: Vec<u64> = Vec::new();
    let mut cur: Vec<u64> = Vec::new();
    for b in beams {
        let dir = b.dir;
        let (ax, ay, az) = (dir[0].abs(), dir[1].abs(), dir[2].abs());
        let a = if ax >= ay && ax >= az { 0 } else if ay >= az { 1 } else { 2 };
        let len = dir[a].abs();
        if len == 0 { continue }
        let (u, v) = match a { 0 => (1, 2), 1 => (0, 2), _ => (0, 1) };
        let (nu, nv, na) = (dims[u], dims[v], dims[a]);
        let norm = crate::calendar::isqrt(dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).max(1);
        // Path across one layer, m × Q16.
        let layer_m_q16 = (CELL_MM * ONE / 1_000) * norm / len;
        // What a cell intercepts, m² × Q16: the cube's cross-section and
        // the opaque top face (march model), or the face across the axis.
        let (proj_q16, opaque_q16) = if m.layer {
            let f = area_m2_q16 * len / norm;
            (f, f)
        } else {
            (area_m2_q16 * (ax + ay + az) / norm, area_m2_q16 * az / norm)
        };
        let path_m_q16 = if m.layer { layer_m_q16 } else { (CELL_MM * ONE / 1_000) * norm / (ax + ay + az).max(1) };
        // J per unit transmittance per Q32 interception: j × m².
        let jp = b.j_per_m2 as i128 * proj_q16 as i128;
        let jo = b.j_per_m2 as i128 * opaque_q16 as i128;
        // Lateral shift towards the light per layer, Q16 cells, split into
        // a whole cell and the bilinear weight.
        let split = |d: i64| -> (isize, u64) {
            let off = d * ONE / len;
            let i = if off >= ONE { 0 } else { off.div_euclid(ONE) };
            (i as isize, (off - i * ONE) as u64)
        };
        let (iu, fu) = split(dir[u]);
        let (iv, fv) = split(dir[v]);
        let (gu, gv) = (ONE as u64 - fu, ONE as u64 - fv);
        // Padded layers: a border of unshaded light all round.
        let pw = nu + 2;
        prev.clear(); prev.resize(pw * (nv + 2), T_ONE);
        cur.clear(); cur.resize(pw * (nv + 2), T_ONE);
        let toward = dir[a] > 0;
        for k in 0..na {
            let la = if toward { na - 1 - k } else { k };
            for vv in 0..nv {
                let row0 = ((vv as isize + iv + 1) as usize) * pw;
                let row1 = row0 + pw;
                let base = la * stride[a] + vv * stride[v];
                let crow = (vv + 1) * pw;
                for uu in 0..nu {
                    let c0 = (uu as isize + iu + 1) as usize;
                    let t_lo = (gu * prev[row0 + c0] + fu * prev[row0 + c0 + 1]) >> 16;
                    let t_hi = (gu * prev[row1 + c0] + fu * prev[row1 + c0 + 1]) >> 16;
                    let t_in = (gv * t_lo + fv * t_hi) >> 16;
                    let i = base + uu * stride[u];
                    let kap = o.kappa[i];
                    let ab = o.ab[i] as u64;
                    if kap == 0 {
                        cur[crow + uu + 1] = t_in;
                        continue;
                    }
                    if kap == OPAQUE {
                        cur[crow + uu + 1] = 0;
                        if ab != 0 && t_in != 0 {
                            out[i] += (jo * t_in as i128 / ONE as i128 * ab as i128 / 1_000 / T_ONE as i128) as i64;
                        }
                        continue;
                    }
                    // Through one layer.
                    let t = transmit_round(tab, kap as i64 * layer_m_q16 / ONE);
                    cur[crow + uu + 1] = ((t_in as u128 * t as u128) >> 32) as u64;
                    if ab == 0 || t_in == 0 { continue }
                    let hit = if m.layer { T_ONE - t } else { Fraction::ONE.0 - transmit(kap as i64 * path_m_q16 / ONE) };
                    // J = j × m² × intercepted × reach × absorptance.
                    let e = jp * hit as i128 / ONE as i128 / T_ONE as i128;
                    out[i] += (e * t_in as i128 / T_ONE as i128 * ab as i128 / 1_000) as i64;
                }
            }
            core::mem::swap(&mut prev, &mut cur);
        }
    }
    Field { dims, j: out }
}

/// The PAR the cells `ps` absorb over the day ([`sweep`] for the whole box,
/// read at `ps`).
pub fn absorbed_at(w: &World, ps: &[[usize; 3]], beams: &[Beam]) -> Vec<i64> {
    let f = sweep(w, beams);
    ps.iter().map(|&p| f.at(p)).collect()
}

// ---------------------------------------------------------------------
// Plan A (ruling R2): the engine's own radiation in a measuring mode.
// ---------------------------------------------------------------------

/// The sun's power in the measuring sky, W/m² (any value: the result is
/// scaled to each beam's energy; large enough for whole-µJ resolution).
pub const MEASURE_SUN_W_M2: i64 = 1_000;

/// Plan A: the PAR (J over the day) each of `cells` absorbs from `beams`,
/// by the engine's own radiation. For each beam, a throwaway copy of the
/// world (its heat is not kept) is lit by a sky of the sun alone, shining
/// along the beam at [`MEASURE_SUN_W_M2`]; only the radiation phase runs,
/// `ticks_per_beam` ticks after the steady cache fills, and what each cell
/// absorbs of visible light (all scattering included) is averaged and
/// scaled from µJ per tick to the beam's J/m² facing it.
///
/// The diffuse sky comes as beams too ([`crate::calendar::beams`]: six at
/// 35° and the zenith), each run as a sun: the engine's own sky term is a
/// fixed W/m² of random packets in a bluer band mix, with no way to say how
/// much of it there is per day; directional sky beams keep it determinate.
///
/// Deterministic: the copy keeps the world's seed and each tick's number,
/// so the same world and beams give the same answer (the engine's packets
/// are seeded by both). Its sun beams start at column centres, so a single
/// direction aliases per cell (±30 % in dense crowns); the day's spread of
/// beam directions averages much of that out.
///
/// It measures in a cheaper copy than the world itself ([`measuring_world`]:
/// clear-air bricks dropped, the surroundings' and sky's heat off), copied
/// once, and runs a few beams at once; every cell's answer is the same, bit
/// for bit, as measuring in a full copy per beam
/// ([`engine_absorbed_reference`], `tests/light.rs`). Its cost is about
/// (4 + `ticks_per_beam`) ticks of radiation per beam over the bricks that
/// hold matter.
pub fn engine_absorbed(sim: &fv_core::sim::Sim, cells: &[[usize; 3]], beams: &[Beam], ticks_per_beam: u32) -> Vec<i64> {
    use fv_core::rad::{self, Light, Sky};
    let bands = fv_core::tables::tables().bands[fv_core::rad::SUN_K as usize];
    let vis = (bands[1] + bands[2] + bands[3]) as i128;
    let per_m2_tick_uj = MEASURE_SUN_W_M2 as i128 * vis * (fv_core::world::TICK.0 as i128 * 1_000) / Fraction::ONE.0 as i128;
    let ticks = ticks_per_beam.max(1) as u64;
    let base = measuring_world_of(sim, cells);
    let ix: Vec<usize> = cells.iter().map(|p| base.idx(p[0], p[1], p[2])).collect();
    let ab: Vec<i64> = cells.iter().map(|p| absorptance_sun_permille(&base.subs[base.get(p[0], p[1], p[2]).substance as usize])).collect();
    let start = sim.world.tick;
    let mode = sim.radiation;
    // One beam: what each cell absorbed of it, scaled to the beam's J.
    let one = |b: &Beam| -> Vec<i64> {
        let mut out = vec![0i64; cells.len()];
        let n = crate::calendar::isqrt(b.dir[0] * b.dir[0] + b.dir[1] * b.dir[1] + b.dir[2] * b.dir[2]);
        if n == 0 || b.j_per_m2 <= 0 { return out }
        let travel = b.dir.map(|v| -v * ONE / n);
        let sky = Sky { sun_w_m2: MEASURE_SUN_W_M2, sun_dir: travel, sky_w_m2: 0, ..Sky::NIGHT };
        let mut w = base.clone();
        let mut light = Light::new(w.cells.len());
        light.record_bands = true;
        let mut sum = vec![0i64; cells.len()];
        let warm = rad::STEADY_EVERY;
        for t in 0..warm + ticks {
            w.tick = start + t;
            rad::radiate_by(mode, &mut w, &sky, &mut light);
            if t < warm { continue }
            for (k, &i) in ix.iter().enumerate() {
                sum[k] += match light.absorbed.get(i) {
                    Some(a) => a[1],
                    None => (light.incident[i][0] + light.incident[i][1] + light.incident[i][2]) * ab[k] / 1_000,
                };
            }
        }
        for k in 0..cells.len() {
            out[k] = (sum[k] as i128 * b.j_per_m2 as i128 / (ticks as i128 * per_m2_tick_uj).max(1)) as i64;
        }
        out
    };
    // The beams are independent (each its own copy, its own steady cache).
    beam_lanes(beams, cells.len(), one)
}

/// The sum over `beams` of `one(beam)` (each `len` long), a few beams at
/// once: radiation has serial parts, and these keep the cores busy through
/// them. Integer sums, so the order beams finish in doesn't matter.
pub(crate) fn beam_lanes(beams: &[Beam], len: usize, one: impl Fn(&Beam) -> Vec<i64> + Sync) -> Vec<i64> {
    let lanes = if fv_core::world::parallel() { std::thread::available_parallelism().map_or(1, |n| n.get()).min(BEAM_LANES).min(beams.len()).max(1) } else { 1 };
    let mut out = vec![0i64; len];
    if lanes <= 1 {
        for b in beams { for (o, v) in out.iter_mut().zip(one(b)) { *o += v } }
        return out;
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let parts: Vec<Vec<i64>> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..lanes).map(|_| s.spawn(|| {
            let mut acc = vec![0i64; len];
            loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(b) = beams.get(k) else { break };
                for (o, v) in acc.iter_mut().zip(one(b)) { *o += v }
            }
            acc
        })).collect();
        hs.into_iter().map(|h| h.join().expect("a beam's radiation")).collect()
    });
    for p in parts { for (o, v) in out.iter_mut().zip(p) { *o += v } }
    out
}

/// Beams run at once by [`engine_absorbed`] (each holds a copy of the
/// measuring world).
const BEAM_LANES: usize = 4;

/// A cell in which light that isn't ionising meets nothing and which emits
/// nothing (conservatively: no substance, solid, water, soot, drops, flame
/// or nuclear store).
fn clear_air(c: &Cell, subs: &[Substance]) -> bool {
    c.substance == NONE && !c.has_solid() && c.water.0 == 0 && c.nuclear.0 == 0 && c.flame.0 == 0
        && c.gas[Gas::Soot as usize].0 == 0 && c.gas[Gas::Droplets as usize].0 == 0 && !c.opaque(subs)
}

/// The world [`engine_absorbed`] measures in: a copy that gives every
/// cell exactly the visible light the world itself would (so the same
/// answer, bit for bit), at less cost:
///
/// - every brick awake (as before);
/// - the surroundings and the sky at 0 K: their heat radiation is
///   infrared only and its packets draw from their own random streams, so
///   no visible deposit changes; it was most of the packets traced;
/// - (packet method, a dense box without nuclear stores) only the bricks
///   that hold something besides clear air, and those of the cells asked
///   for: radiation treats a brick the world doesn't hold as clear air,
///   crossed in one step as a clear held brick is, seeds every stream by
///   the full box's index, and still lets the sun in at the box's top and
///   sides there, so what it does in the held bricks is unchanged, while
///   its per-cell work shrinks to them;
/// - solids too cool to glow at 0 K: they emitted infrared only, on their
///   own streams, and now emit nothing (light-path optics read mass, never
///   heat);
/// - no second cell buffer (radiation settles in place).
///
/// The cells' heat drifts in the copy as before; that changes only the
/// infrared they emit.
///
/// A world that doesn't hold all its bricks itself (a generated world or a
/// sparse pool of the levels: bricks the generator still has, coarse
/// bricks with only kept solids) is first made a plain box the way the
/// engine lights its windows ([`fv_core::levels::Levels::window_world`]):
/// the bricks it holds, and for every other brick its kept solids with the
/// coarse level's gas spread over them (`Levels::ghost_brick`), held only
/// if light meets something there (every brick, for the field method).
fn measuring_world_of(sim: &fv_core::sim::Sim, cells: &[[usize; 3]]) -> World {
    let w0 = &sim.world;
    let whole = w0.gen.is_none() && w0.kept.is_empty() && w0.index.full;
    if whole { return measuring_world(w0.clone(), cells, sim.radiation) }
    measuring_world(lit_box(w0, sim.levels.as_deref(), cells, sim.radiation), cells, sim.radiation)
}

/// `w0` as a box of its own: every brick it holds, those of `cells`, and
/// every other brick light meets something in, from its kept solids and the
/// coarse level's gas; no generator and no kept bricks behind it. Bricks
/// light can't reach are left out too (treated as clear air): a brick of
/// opaque cells only, walled in by such bricks or the box's floor and sides
/// (the light that would enter there from the side meets only buried faces
/// and leaves again: no cell asked for is changed). The field method keeps
/// every brick.
fn lit_box(w0: &World, lv: Option<&fv_core::levels::Levels>, cells: &[[usize; 3]], mode: fv_core::rad::Radiation) -> World {
    use fv_core::world::{B, BRICK_CELLS};
    let subs = &w0.subs;
    let nb = [w0.bx, w0.by, w0.bz];
    let ghost = |k: [i32; 3], buf: &mut [Cell]| match lv {
        Some(lv) => lv.ghost_brick(w0, k, buf),
        None => { let r = w0.brick_ref(k[0] as usize, k[1] as usize, k[2] as usize); for (l, o) in buf.iter_mut().enumerate() { *o = *r.cell(l) } }
    };
    // Per brick: 0 clear air, 1 opaque throughout, 2 anything else.
    const CLEAR: u8 = 0;
    const SOLID: u8 = 1;
    let mut class = vec![2u8; nb[0] * nb[1] * nb[2]];
    let at = |k: [usize; 3]| (k[2] * nb[1] + k[1]) * nb[0] + k[0];
    let mut buf = vec![w0.outside_air; BRICK_CELLS];
    for z in 0..nb[2] { for y in 0..nb[1] { for x in 0..nb[0] {
        let k = [x as i32, y as i32, z as i32];
        let b: &[Cell] = match w0.index.slot(k) {
            Some(s) => &w0.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS],
            None => { ghost(k, &mut buf); &buf }
        };
        class[at([x, y, z])] = if b.iter().all(|c| clear_air(c, subs)) { CLEAR } else if b.iter().all(|c| c.opaque(subs)) { SOLID } else { 2 };
    }}}
    let mut need = std::collections::BTreeSet::new();
    for p in cells { need.insert([p[0] / B, p[1] / B, p[2] / B]); }
    let all = mode != fv_core::rad::Radiation::Packets;
    let buried = |k: [usize; 3]| class[at(k)] == SOLID && (0..3).all(|a| [-1i64, 1].iter().all(|&d| {
        let q = k[a] as i64 + d;
        if q < 0 || q >= nb[a] as i64 { return !(a == 2 && d > 0) }
        let mut n = k;
        n[a] = q as usize;
        class[at(n)] == SOLID
    }));
    let mut keys = Vec::new();
    let mut fill: std::collections::BTreeMap<[i32; 3], Vec<Cell>> = Default::default();
    for z in 0..nb[2] { for y in 0..nb[1] { for x in 0..nb[0] {
        let (k, ku) = ([x as i32, y as i32, z as i32], [x, y, z]);
        let held = w0.index.slot(k).is_some();
        if !(all || held || need.contains(&ku) || (class[at(ku)] != CLEAR && !buried(ku))) { continue }
        keys.push(k);
        if !held { ghost(k, &mut buf); fill.insert(k, buf.clone()); }
    }}}
    let mut w = w0.clone();
    w.gen = None;
    w.kept.clear();
    w.repool(keys, |_, k| fill.remove(&k).expect("a brick gathered"));
    w
}

fn measuring_world(mut w: World, cells: &[[usize; 3]], mode: fv_core::rad::Radiation) -> World {
    use fv_core::world::BRICK_CELLS;
    w.wake_all();
    if mode != fv_core::rad::Radiation::Packets { return w }
    w.ambient = fv_core::units::Temperature(0);
    let sparse = w.index.full && w.kept.is_empty() && w.gen.is_none() && !w.cells.iter().any(|c| c.nuclear.0 > 0);
    if sparse {
        let subs = &w.subs;
        let mut keep: Vec<bool> = w.cells.chunks(BRICK_CELLS).map(|b| b.iter().any(|c| !clear_air(c, subs))).collect();
        for p in cells { keep[w.idx(p[0], p[1], p[2]) / BRICK_CELLS] = true }
        if keep.iter().any(|&k| !k) {
            let keys: Vec<[i32; 3]> = (0..w.bricks()).filter(|&b| keep[b]).map(|b| w.index.keys[b]).collect();
            w.repool(keys, |_, _| unreachable!("every brick kept is held"));
        }
    }
    // Solids too cool to glow (no visible share at their temperature, with
    // a wide margin for what the measuring light warms them by) emit only
    // infrared, on their own random streams: at 0 K they emit nothing.
    let glow_k = (0..fv_core::tables::MAX_K).find(|&k| fv_core::tables::tables().bands[k][1..4].iter().any(|&v| v > 0)).unwrap_or(fv_core::tables::MAX_K) as i64;
    let cool_mk = (glow_k - 300).max(0) * 1_000;
    let subs = w.subs.clone();
    for c in w.cells.iter_mut() {
        if c.surface_temperature(&subs).0 < cool_mk && c.solid_temperature(&subs).0 < cool_mk {
            c.skin = fv_core::units::Energy(0);
            c.solid_energy = fv_core::units::Energy(0);
        }
    }
    w.next = Vec::new();
    w
}

/// [`engine_absorbed`] as first written (a full copy of the world per
/// beam, every source of light traced): the reference the fast path is
/// tested against (`tests/light.rs`, `examples/engine_light_speed.rs`).
#[doc(hidden)]
pub fn engine_absorbed_reference(sim: &fv_core::sim::Sim, cells: &[[usize; 3]], beams: &[Beam], ticks_per_beam: u32) -> Vec<i64> {
    use fv_core::rad::{self, Light, Sky};
    let bands = fv_core::tables::tables().bands[fv_core::rad::SUN_K as usize];
    // Visible energy per tick on a m² facing the sun, µJ: W/m² × visible
    // share × the tick in µs (TICK is in ms).
    let vis = (bands[1] + bands[2] + bands[3]) as i128;
    let per_m2_tick_uj = MEASURE_SUN_W_M2 as i128 * vis * (fv_core::world::TICK.0 as i128 * 1_000) / Fraction::ONE.0 as i128;
    let ticks = ticks_per_beam.max(1) as u64;
    let mut out = vec![0i64; cells.len()];
    for b in beams {
        let n = crate::calendar::isqrt(b.dir[0] * b.dir[0] + b.dir[1] * b.dir[1] + b.dir[2] * b.dir[2]);
        if n == 0 || b.j_per_m2 <= 0 { continue }
        let travel = b.dir.map(|v| -v * ONE / n);
        let sky = Sky { sun_w_m2: MEASURE_SUN_W_M2, sun_dir: travel, sky_w_m2: 0, ..Sky::NIGHT };
        let mut w = sim.world.clone();
        w.wake_all();
        let start = w.tick;
        let mut light = Light::new(w.cells.len());
        light.record_bands = true;
        let ix: Vec<usize> = cells.iter().map(|p| w.idx(p[0], p[1], p[2])).collect();
        let ab: Vec<i64> = cells.iter().map(|p| absorptance_sun_permille(&w.subs[w.get(p[0], p[1], p[2]).substance as usize])).collect();
        let mut sum = vec![0i64; cells.len()];
        let warm = rad::STEADY_EVERY;
        for t in 0..warm + ticks {
            w.tick = start + t;
            rad::radiate_by(sim.radiation, &mut w, &sky, &mut light);
            if t < warm { continue }
            for (k, &i) in ix.iter().enumerate() {
                // Absorbed visible light; or, if the method keeps no bands, incident × absorptance.
                sum[k] += match light.absorbed.get(i) {
                    Some(a) => a[1],
                    None => (light.incident[i][0] + light.incident[i][1] + light.incident[i][2]) * ab[k] / 1_000,
                };
            }
        }
        // J = (µJ per tick, averaged) / (µJ per tick per m² facing) × J/m² facing.
        for k in 0..cells.len() {
            out[k] += (sum[k] as i128 * b.j_per_m2 as i128 / (ticks as i128 * per_m2_tick_uj).max(1)) as i64;
        }
    }
    out
}

/// Test scenes for the light gate (ruling R2): built from engine matter
/// only, shared by the tests and `examples/light_check.rs`.
pub mod scenes {
    use fv_core::cell::Cell;
    use fv_core::rng::hash;
    use fv_core::substance::*;
    use fv_core::units::celsius;
    use fv_core::world::World;

    /// Ground at `g` (soil below, a grass layer on top) over a box.
    pub fn ground(nx: usize, ny: usize, nz: usize, g: usize, seed: u64) -> World {
        let mut w = World::new(nx, ny, nz, seed, celsius(18));
        let subs = w.subs.clone();
        let t = celsius(18);
        let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
        let grass = Cell::solid_of(GRASS, 1000, 600, t, &subs);
        for y in 0..w.ny { for x in 0..w.nx {
            for z in 0..g { w.set(x, y, z, soil) }
            w.set(x, y, g, grass);
        }}
        w
    }

    /// An ellipsoid crown of LEAVES at fill `fill_permille` (1000 = 3 kg/m³),
    /// centre `c`, horizontal radius `r`, vertical radius `rz`; one cell in
    /// five left open, as gaps between leaf clumps.
    pub fn crown(w: &mut World, c: [i64; 3], r: i64, rz: i64, fill_permille: i64, seed: u64) -> usize {
        let subs = w.subs.clone();
        let leaves = Cell::solid_of(LEAVES, fill_permille, 1400, celsius(18), &subs);
        let mut n = 0;
        for z in (c[2] - rz).max(0)..=(c[2] + rz).min(w.nz as i64 - 1) {
            for y in (c[1] - r).max(0)..=(c[1] + r).min(w.ny as i64 - 1) {
                for x in (c[0] - r).max(0)..=(c[0] + r).min(w.nx as i64 - 1) {
                    let (dx, dy, dz) = (x - c[0], y - c[1], z - c[2]);
                    if dx * dx * rz * rz + dy * dy * rz * rz + dz * dz * r * r > r * r * rz * rz { continue }
                    if hash(seed, x as u64, y as u64, z as u64) % 5 == 0 { continue }
                    if w.get(x as usize, y as usize, z as usize).substance != NONE { continue }
                    w.set(x as usize, y as usize, z as usize, leaves);
                    n += 1;
                }
            }
        }
        n
    }

    /// A 2×2 WOOD trunk from the ground at `g` up to `top`.
    pub fn trunk(w: &mut World, x: usize, y: usize, g: usize, top: usize) {
        let subs = w.subs.clone();
        let wood = Cell::solid_of(WOOD, 1000, 900, celsius(18), &subs);
        for z in g + 1..top { for dy in 0..2 { for dx in 0..2 { w.set(x + dx, y + dy, z, wood) } } }
    }

    /// A lone crown over bare soil-and-grass ground.
    pub fn lone_crown(n: usize, nz: usize, fill_permille: i64) -> World {
        let g = 3;
        let mut w = ground(n, n, nz, g, 11);
        let c = [n as i64 / 2, n as i64 / 2, 24];
        trunk(&mut w, n / 2, n / 2, g, 24);
        crown(&mut w, c, 9, 7, fill_permille, 11);
        w
    }

    /// Grass under a crown (the same as [`lone_crown`]; the grass is the
    /// layer at z = 3).
    pub fn grass_under_crown(n: usize, nz: usize, fill_permille: i64) -> World { lone_crown(n, nz, fill_permille) }

    /// An east–west stone wall, 2 cells thick and `h` high, across the box
    /// at y = n/2: its north face looks north, so the grass at its north
    /// foot is in its shadow from a southern sun.
    pub fn north_wall(n: usize, nz: usize, h: usize) -> World {
        let g = 3;
        let mut w = ground(n, n, nz, g, 5);
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
        for x in 0..w.nx { for y in n / 2..n / 2 + 2 { for z in g + 1..g + 1 + h { w.set(x, y, z, stone) } } }
        w
    }

    /// A forest-sized box: `crowns` dense crowns on trunks over grass.
    pub fn forest(nx: usize, ny: usize, nz: usize, crowns: usize, r: i64, fill_permille: i64) -> (World, usize) {
        let g = 3;
        let mut w = ground(nx, ny, nz, g, 3);
        let mut cells = 0;
        for k in 0..crowns {
            let h = hash(3, k as u64, 1, 2);
            let x = (r as u64 + h % (nx as u64 - 2 * r as u64)) as i64;
            let y = (r as u64 + (h >> 20) % (ny as u64 - 2 * r as u64)) as i64;
            let rz = r * 3 / 2;
            let top = (nz as i64 - rz - 2 - (h >> 40) as i64 % 20).max(rz + 8);
            trunk(&mut w, x as usize, y as usize, g, (top - r / 2) as usize);
            cells += crown(&mut w, [x, y, top], r, rz, fill_permille, k as u64);
        }
        (w, cells)
    }
}
