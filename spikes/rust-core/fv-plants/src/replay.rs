//! Plan A replayed (ruling R2): what [`crate::light::engine_absorbed`]
//! measures, worked out without running radiation ticks.
//!
//! Plan A lights a copy of the world by a sun alone and sums, over its
//! counted ticks, the visible light each asked-for cell absorbs. With the
//! packet method all of that light comes from the steady sources (the sun
//! beams that enter at the box's top and sunward sides): nothing in the
//! measuring copy glows, and the sky sends nothing else. Each counted tick
//! deposits the latest trace of each of the four steady parts, and a part's
//! trace on tick T is:
//!
//! - the **direct** light: one beam per source, attenuated cell by cell by
//!   exactly its expected share. It is the same on every tick (a beam's
//!   path and energy don't depend on the tick);
//! - the **scattered** light: what the beam scatters leaves as random
//!   packets whose streams are seeded by the tick.
//!
//! So the counted ticks absorb `ticks` × the direct light plus a weighted
//! sum of a few part-traces' scattered light. This module walks the same
//! beams and packets as fv-core's radiation (a faithful copy of its walk:
//! the same integer steps, the same random draws), and only the light that
//! can end up visible: no infrared packets, no emission, no settling, no
//! copy of the world, and each beam's direct light walked once per sample
//! instead of on every tick. [`Scatter::Exact`] gives plan A's answer bit
//! for bit (`tests/light_fast.rs`); [`Scatter::PerPart`] and
//! [`Scatter::OnePart`] trace fewer of the scattered packets (scaled up to
//! the same weight), which only adds Monte Carlo noise to the scattered
//! share; the direct light stays exact.
//!
//! Only for a full box with the packet method; anything else falls back to
//! plan A itself ([`replay_supported`]).

use crate::calendar::{Beam, ONE};
use fv_core::rad::{self, band_albedo, drop_albedo, water_albedo, water_kappa, MAX_BOUNCES, MAX_STEPS, SUN_K};
use fv_core::rng::{hash, Stream};
use fv_core::substance::*;
use fv_core::units::{div_i128, Fraction, Power};
use fv_core::world::{World, B, BRICK_CELLS, TICK};

/// Which of plan A's scattered packets the replay traces.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Scatter {
    /// All of them, with plan A's weights: plan A's answer, bit for bit.
    Exact,
    /// One trace of each steady part (the one plan A weights most), weighted
    /// as all of that part's traces: a quarter to a third of the packets.
    PerPart,
    /// One trace of one part (a quarter of the sources, 2×2-tiled), its
    /// scattered light weighted ×4: about a twelfth of the packets.
    OnePart,
}

/// How plant light is measured (ruling R2, plan A).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Method {
    /// The engine's radiation run on a copy ([`crate::light::engine_absorbed`]).
    PlanA,
    /// Its answer by replay ([`engine_absorbed_replay`]).
    Replay(Scatter),
}

impl Method {
    /// The growth clock's default: the replay with one trace of each steady
    /// part's scattered light, within the R2 gate of plan A (p90 per-cell
    /// difference 2–5 % on the test scenes, `tests/light_fast.rs`).
    pub const DEFAULT: Method = Method::Replay(Scatter::PerPart);
}

/// The PAR (J over the day) each of `cells` absorbs from `beams`, by `m`.
pub fn measure(sim: &fv_core::sim::Sim, cells: &[[usize; 3]], beams: &[Beam], ticks_per_beam: u32, m: Method) -> Vec<i64> {
    match m {
        Method::PlanA => crate::light::engine_absorbed(sim, cells, beams, ticks_per_beam),
        Method::Replay(s) if replay_supported(sim) => engine_absorbed_replay(sim, cells, beams, ticks_per_beam, s),
        // A generated valley: near the plants only.
        Method::Replay(s) => crate::near::absorbed_near(sim, cells, beams, ticks_per_beam, s),
    }
}

/// Whether [`engine_absorbed_replay`] can replay the world's radiation (a
/// world that holds every brick itself, the packet method); otherwise it
/// runs plan A itself.
pub fn replay_supported(sim: &fv_core::sim::Sim) -> bool {
    let w = &sim.world;
    sim.radiation == rad::Radiation::Packets && w.index.full && w.gen.is_none() && w.kept.is_empty()
}

/// Plan A's answer ([`crate::light::engine_absorbed`], same arguments), by
/// replay: bit for bit with [`Scatter::Exact`].
pub fn engine_absorbed_replay(sim: &fv_core::sim::Sim, cells: &[[usize; 3]], beams: &[Beam], ticks_per_beam: u32, scatter: Scatter) -> Vec<i64> {
    if !replay_supported(sim) { return crate::light::engine_absorbed(sim, cells, beams, ticks_per_beam) }
    replay_lit(&sim.world, cells, beams, ticks_per_beam, scatter, &|_, _| true)
}

/// The replay in a full box `w`, counting beam `b`'s light on cell `k` of
/// `cells` only where `lit(b, k)`: false where something beyond the box
/// stands in that beam's way.
pub fn replay_lit(w: &World, cells: &[[usize; 3]], beams: &[Beam], ticks_per_beam: u32, scatter: Scatter, lit: &(dyn Fn(&Beam, usize) -> bool + Sync)) -> Vec<i64> {
    let bands = fv_core::tables::tables().bands[SUN_K as usize];
    let vis = (bands[1] + bands[2] + bands[3]) as i128;
    let per_m2_tick_uj = crate::light::MEASURE_SUN_W_M2 as i128 * vis * (TICK.0 as i128 * 1_000) / Fraction::ONE.0 as i128;
    let ticks = ticks_per_beam.max(1) as u64;
    let optic = Optics::of(w);
    // Asked-for cell → its slot (several cells may repeat: each gets the sum).
    let mut slot = vec![u32::MAX; w.cells.len()];
    let mut uniq: Vec<usize> = Vec::new();
    let at: Vec<usize> = cells.iter().map(|p| {
        let i = w.idx(p[0], p[1], p[2]);
        if slot[i] == u32::MAX { slot[i] = uniq.len() as u32; uniq.push(i) }
        slot[i] as usize
    }).collect();
    let plan = schedule(w.tick, ticks, scatter);
    // The direct light on plan A's own schedule, whatever `scatter` is:
    // cheap beside the scattering, and side beams start at a fresh point
    // of their face each trace, so one trace a part leaves their stripes.
    let direct_plan = schedule(w.tick, ticks, Scatter::Exact);
    let one = |b: &Beam| -> Vec<i64> {
        let mut out = vec![0i64; cells.len()];
        let n = crate::calendar::isqrt(b.dir[0] * b.dir[0] + b.dir[1] * b.dir[1] + b.dir[2] * b.dir[2]);
        if n == 0 || b.j_per_m2 <= 0 { return out }
        let travel = b.dir.map(|v| -v * ONE / n);
        let mut sum = vec![0i64; uniq.len()];
        let mut r = Run { w, optic: &optic, slot: &slot, sum: &mut sum, ws: 0 };
        // The direct light of each part-trace read, by its weight: side
        // beams start at a fresh point of their face each trace
        // (`rad::side_sun`), so it isn't the same in every trace.
        let scale = if scatter == Scatter::Exact { 1 } else { SPREAD };
        if scatter == Scatter::Exact {
            for s in direct_plan.iter().filter(|s| s.direct > 0) {
                for src in sources(w, travel, crate::light::MEASURE_SUN_W_M2, Some(s.part), s.tick, Start::Engine) { r.direct(&src, s.direct) }
            }
        } else {
            // Beams from the top start at the same points in every trace.
            for src in sources(w, travel, crate::light::MEASURE_SUN_W_M2, None, w.tick, Start::Top) { r.direct(&src, ticks as i64 * SPREAD) }
            for m in 0..SPREAD {
                for src in sources(w, travel, crate::light::MEASURE_SUN_W_M2, None, w.tick, Start::Sides(m)) { r.direct(&src, ticks as i64) }
            }
        }
        // The scattered light of each part-trace read, by its weight.
        for s in plan.iter().filter(|s| s.scatter > 0) {
            r.ws = s.scatter * scale;
            for src in sources(w, travel, crate::light::MEASURE_SUN_W_M2, Some(s.part), s.tick, Start::Engine) { r.scattered(&src) }
        }
        for (k, &j) in at.iter().enumerate() {
            if !lit(b, k) { continue }
            out[k] = (sum[j] as i128 * b.j_per_m2 as i128 / (ticks as i128 * scale as i128 * per_m2_tick_uj).max(1)) as i64;
        }
        out
    };
    crate::light::beam_lanes(beams, cells.len(), one)
}

/// Points on each side face the direct light is traced from, evenly spread,
/// unless the replay is to be exact. From the one or two random points the
/// engine's ticks give, the quick replay was 12 to 27 % off plan A over 1,024
/// ticks (at the 90th percentile of cells); from 16 even ones, 4 to 10 %.
const SPREAD: i64 = 16;

/// Which of the sun's beams to make, and where those on the sides start.
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Start {
    /// All, the side ones from the point radiation picks that tick.
    Engine,
    /// Only those from the top of the box.
    Top,
    /// Only those from the sides, from the `m`th of an even spread of points.
    Sides(i64),
}

/// One part-trace to walk: its part, the tick it is traced on, and the
/// weights its direct and scattered light are counted with.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Sample { pub part: usize, pub tick: u64, pub direct: i64, pub scatter: i64 }

/// The part-traces plan A's counted ticks read (ticks `start + STEADY_EVERY`
/// on, `ticks` of them; the first tick, with no cache yet, traces every
/// part), each weighted by how many counted ticks read it; thinned as
/// `scatter` says. Each part's direct weights add up to `ticks`, and so do
/// its scattered weights (×4 in all for [`Scatter::OnePart`]).
pub fn schedule(start: u64, ticks: u64, scatter: Scatter) -> Vec<Sample> {
    let warm = rad::STEADY_EVERY;
    let mut all: Vec<Sample> = Vec::new();
    for t in warm..warm + ticks {
        for p in 0..rad::STEADY_PARTS {
            let last = (1..=t).rev().find(|&u| (start + u) % rad::STEADY_EVERY == p as u64).unwrap_or(0);
            let key = start + last;
            match all.iter_mut().find(|s| s.part == p && s.tick == key) {
                Some(s) => { s.direct += 1; s.scatter += 1 }
                None => all.push(Sample { part: p, tick: key, direct: 1, scatter: 1 }),
            }
        }
    }
    if scatter == Scatter::Exact { return all }
    let mut out = Vec::new();
    for p in 0..rad::STEADY_PARTS {
        // The part's most-read trace carries the part's whole weight.
        let best = all.iter().filter(|s| s.part == p).max_by_key(|s| (s.direct, std::cmp::Reverse(s.tick))).copied().expect("every part is read");
        let ws = match scatter { Scatter::PerPart => ticks as i64, _ => if p == best_part(&all) { 4 * ticks as i64 } else { 0 } };
        out.push(Sample { part: p, tick: best.tick, direct: ticks as i64, scatter: ws });
    }
    out
}

/// The part whose most-read trace is read most (the lowest on a tie).
fn best_part(all: &[Sample]) -> usize {
    (0..rad::STEADY_PARTS).max_by_key(|&p| (all.iter().filter(|s| s.part == p).map(|s| s.direct).max().unwrap_or(0), std::cmp::Reverse(p))).unwrap_or(0)
}

/// A sun beam as fv-core's radiation starts it (`rad::Beam`).
#[derive(Copy, Clone, Debug)]
pub struct Source { pos: [i64; 3], dir: [i64; 3], energy: [i64; 4], seed: u64 }

/// The steady part `part`'s (all parts': `None`) sun beams on tick `tick` for a sun of `sun_w_m2`
/// travelling along `travel` (Q16), as radiation's steady sources make them
/// (`sky_packets`' sun beam at every top column, `side_sun` at every open
/// cell on the box's sunward sides); a full box with every brick awake.
pub fn sources(w: &World, travel: [i64; 3], sun_w_m2: i64, part: Option<usize>, tick: u64, start: Start) -> Vec<Source> {
    let bands = fv_core::tables::tables().bands[SUN_K as usize];
    let mut out = Vec::new();
    let top = w.nz as i64 * ONE - 1;
    // Sunlight per column: on a horizontal face, W/m² × face × cos(zenith).
    let cos_z = (-travel[2]).max(0);
    let sun_mj = (Power(sun_w_m2 * FACE_MM2 * cos_z / ONE) * TICK).0;
    let sun = bands.map(|share| Fraction(share).of(sun_mj).max(0));
    let z = w.nz - 1;
    if !matches!(start, Start::Sides(_)) && sun.iter().any(|&e| e > 0) {
        for y in 0..w.ny { for x in 0..w.nx {
            if part.is_some_and(|p| rad::steady_part(x, y, z) != p) { continue }
            let mut stream = Stream(hash(w.seed, tick, (y * w.nx + x) as u64, 0x5ca));
            // (`sky_packets` draws the skylight's start first.)
            stream.below(ONE as u64);
            stream.below(ONE as u64);
            out.push(Source { pos: [x as i64 * ONE + ONE / 2, y as i64 * ONE + ONE / 2, top], dir: travel, energy: sun, seed: stream.next() });
        }}
    }
    // Low sun through the sunward sides: every open cell on them.
    for axis in 0..2 {
        let toward = travel[axis];
        if start == Start::Top || toward == 0 { continue }
        let n_axis = [w.nx, w.ny][axis];
        let edge = if toward > 0 { 0 } else { n_axis - 1 };
        let cos = toward.abs();
        let e_total = (Power(sun_w_m2 * FACE_MM2 * cos / ONE) * TICK).0;
        let e = bands.map(|share| Fraction(share).of(e_total).max(0));
        if e.iter().all(|&v| v == 0) { continue }
        let other = [w.ny, w.nx][axis];
        for z in 0..w.nz { for o in 0..other {
            let (x, y) = if axis == 0 { (edge, o) } else { (o, edge) };
            if part.is_some_and(|p| rad::steady_part(x, y, z) != p) { continue }
            if w.get(x, y, z).opaque(&w.subs) { continue }
            // From a point on the face picked afresh each tick (`rad::side_sun`).
            let mut stream = Stream(hash(w.seed, tick, w.dense_index(x, y, z) as u64, 0x5ce + axis as u64));
            let mut pos = [x as i64 * ONE, y as i64 * ONE, z as i64 * ONE];
            // Or, for the `m`th of an even spread, that point moved on by the
            // R2 sequence's steps (1/ρ and 1/ρ², ρ the plastic number).
            let m = if let Start::Sides(m) = start { m } else { 0 };
            for (k, step) in (0..3).filter(|&k| k != axis).zip([49_471i64, 37_345]) { pos[k] += (stream.below(ONE as u64) as i64 + m * step) % ONE }
            pos[axis] = if toward > 0 { 1 } else { n_axis as i64 * ONE - 2 };
            out.push(Source { pos, dir: travel, energy: e, seed: stream.0 });
        }}
    }
    out
}

const CLEAR: u8 = 1;
const OPAQUE: u8 = 2;
/// Soot or open water: read the cell itself.
const SPECIAL: u8 = 4;

/// Each cell's optics flags and each brick's all-clear flag, as radiation's
/// `optics` makes them, with each cell's blade and drop attenuation (Q16
/// per metre, as fv-core `rad::band_kappa`) and each substance's albedo per
/// band gathered once.
struct Optics { cell: Vec<u8>, clear_brick: Vec<bool>, k_solid: Vec<i64>, k_drop: Vec<i64>, albedo: Vec<[u64; 4]> }

impl Optics {
    fn of(w: &World) -> Optics {
        let subs = &w.subs;
        let n = w.cells.len();
        let (mut cell, mut k_solid, mut k_drop) = (vec![0u8; n], vec![0i64; n], vec![0i64; n]);
        for (i, c) in w.cells.iter().enumerate() {
            let (ks, _, kd) = band_kappa(c, subs, 1, SUN_K as usize);
            k_solid[i] = ks;
            k_drop[i] = kd;
            let soot = c.gas[Gas::Soot as usize].0 != 0;
            cell[i] = if c.opaque(subs) { OPAQUE } else if ks == 0 && kd == 0 && !soot && !c.open_water() { CLEAR } else { 0 };
            if soot || c.open_water() { cell[i] |= SPECIAL }
        }
        let clear_brick = cell.chunks(BRICK_CELLS).map(|b| b.iter().all(|&o| o == CLEAR)).collect();
        let albedo = subs.iter().map(|s| [0, 1, 2, 3].map(|b| band_albedo(s, b))).collect();
        Optics { cell, clear_brick, k_solid, k_drop, albedo }
    }
    /// fv-core `rad::band_kappa` of held cell `i` for sunlight's band `band`.
    #[inline]
    fn kappa(&self, w: &World, i: usize, band: usize) -> (i64, i64, i64) {
        if self.cell[i] & SPECIAL != 0 { return band_kappa(&w.cells[i], &w.subs, band, SUN_K as usize) }
        (self.k_solid[i], 0, self.k_drop[i])
    }
}

/// fv-core `rad::band_kappa`: a cell's attenuation of a band per metre, Q16
/// (solid blades, soot, drops).
#[inline]
fn band_kappa(c: &fv_core::cell::Cell, subs: &[Substance], band: usize, kelvin: usize) -> (i64, i64, i64) {
    let sub = &subs[c.substance as usize];
    let share = c.solid_share(subs).0 as i64;
    let k_solid = sub.surface_per_volume * share / Fraction::ONE.0 as i64 * ONE / 4;
    let soot = c.gas[Gas::Soot as usize].0;
    let k_soot = if soot == 0 { 0 } else { soot * soot_kappa(band, kelvin) / CELL_VOLUME_ML };
    let k_drop = c.gas[Gas::Droplets as usize].0 * ONE * 15 / (100 * CELL_VOLUME_ML);
    (k_solid, k_soot, k_drop)
}

#[inline]
fn soot_kappa(band: usize, kelvin: usize) -> i64 {
    let t = fv_core::tables::tables();
    if band == 0 { t.soot_kappa_ir[kelvin.min(fv_core::tables::MAX_K)] } else { t.soot_kappa_vis[band - 1] }
}

/// fv-core `rad::water_tau`.
fn water_tau(c: &fv_core::cell::Cell, band: usize, z0: i64, dz: i64, len: i64) -> i64 {
    let h = c.water_depth_q16();
    if h == 0 || band >= 4 { return 0 }
    let (lo, hi) = (z0.min(z0 + dz), z0.max(z0 + dz));
    if lo >= h { return 0 }
    let in_water = if hi <= h { len as i128 } else { div_i128(len as i128 * (h - lo) as i128, (hi - lo).max(1) as i128) };
    div_i128(div_i128(water_kappa(band) as i128 * in_water, ONE as i128) * CELL_MM as i128, 1_000).min(i64::MAX as i128 / 2) as i64
}

#[inline]
fn isqrt_u(v: u64) -> u64 {
    if v == 0 { return 0 }
    let mut x = 1u64 << ((64 - v.leading_zeros() + 1) / 2);
    loop { let y = (x + v / x) / 2; if y >= x { return x } x = y }
}

fn isotropic(s: &mut Stream) -> [i64; 3] {
    let z = (s.below(2 * ONE as u64 + 1) as i64) - ONE;
    let r = isqrt_u(((ONE * ONE - z * z).max(0)) as u64) as i64;
    let a = s.below(1024) as usize;
    let (cos, sin) = rad::trig_q16();
    [r * cos[a] / ONE, r * sin[a] / ONE, z]
}

fn lambert(s: &mut Stream, axis: usize, sign: i64) -> [i64; 3] {
    let u = s.below(ONE as u64) as i64;
    let r = isqrt_u((u * ONE) as u64) as i64;
    let n = isqrt_u(((ONE - u) * ONE) as u64) as i64;
    let a = s.below(1024) as usize;
    let (cos, sin) = rad::trig_q16();
    let (p, q) = (r * cos[a] / ONE, r * sin[a] / ONE);
    let mut d = [0i64; 3];
    d[axis] = n.max(1) * sign;
    d[(axis + 1) % 3] = p;
    d[(axis + 2) % 3] = q;
    d
}

fn centre(c: [i64; 3], s: &mut Stream) -> [i64; 3] {
    [c[0] * ONE + s.below(ONE as u64) as i64, c[1] * ONE + s.below(ONE as u64) as i64, c[2] * ONE + s.below(ONE as u64) as i64]
}

const BRICK_STEP_MOST: usize = 3 * B;

/// fv-core `rad::step_box`.
#[inline]
fn step_box(clear_brick: bool, cell: [i64; 3], pos: [i64; 3], dir: [i64; 3], may_cross_brick: bool) -> (i64, usize, [i64; 3], [i64; 3]) {
    let (lo, hi) = if may_cross_brick && clear_brick {
        let lo = cell.map(|c| c.div_euclid(B as i64) * B as i64);
        (lo, lo.map(|c| c + B as i64 - 1))
    } else { (cell, cell) };
    let mut t_exit = i64::MAX;
    let mut exit_axis = 0;
    for a in 0..3 {
        if dir[a] == 0 { continue }
        let edge = if dir[a] > 0 { (hi[a] + 1) * ONE - pos[a] } else { pos[a] - lo[a] * ONE + 1 };
        let t = edge * ONE / dir[a].abs();
        if t < t_exit { t_exit = t; exit_axis = a }
    }
    (t_exit.max(1), exit_axis, lo, hi)
}

/// fv-core `rad::step_on`.
#[inline]
fn step_on(pos: &mut [i64; 3], dir: [i64; 3], cell: [i64; 3], t_exit: i64, exit_axis: usize, lo: [i64; 3], hi: [i64; 3]) -> ([i64; 3], usize) {
    for a in 0..3 { pos[a] += dir[a] * t_exit / ONE }
    let mut next = if lo == hi { cell } else { core::array::from_fn(|a| pos[a].div_euclid(ONE).clamp(lo[a], hi[a])) };
    let step = if dir[exit_axis] > 0 { 1 } else { -1 };
    next[exit_axis] = if step > 0 { hi[exit_axis] + 1 } else { lo[exit_axis] - 1 };
    pos[exit_axis] = if step > 0 { next[exit_axis] * ONE } else { next[exit_axis] * ONE + ONE - 1 };
    (next, (0..3).map(|a| (next[a] - cell[a]).unsigned_abs() as usize).sum())
}

/// One beam's walks and its packets, adding the visible light absorbed in
/// the asked-for cells (scattered light weighted `ws`).
struct Run<'a> { w: &'a World, optic: &'a Optics, slot: &'a [u32], sum: &'a mut [i64], ws: i64 }

impl Run<'_> {
    #[inline]
    fn put(&mut self, i: usize, e: i64, weight: i64) {
        let s = self.slot[i];
        if s != u32::MAX { self.sum[s as usize] += e * weight }
    }

    #[inline]
    fn inside(&self, c: [i64; 3]) -> bool { self.w.inside(c[0], c[1], c[2]) }

    #[inline]
    fn held(&self, c: [i64; 3]) -> usize { self.w.idx(c[0] as usize, c[1] as usize, c[2] as usize) }

    /// What a band meets in held cell `i` along a step of `t_exit` from
    /// `pos`: (met, absorbed, scattered), µJ, of `e` (fv-core `trace_beam`).
    #[inline]
    fn meet(&self, i: usize, cell: [i64; 3], pos: [i64; 3], dir: [i64; 3], t_exit: i64, b: usize, e: i64) -> (i64, i64, i64) {
        let w = self.w;
        let (k_solid, k_soot, k_drop) = self.optic.kappa(w, i, b);
        let k = k_solid + k_soot + k_drop;
        let tau_water = if self.optic.cell[i] & SPECIAL != 0 && w.cells[i].open_water() { water_tau(&w.cells[i], b, pos[2] - cell[2] * ONE, dir[2] * t_exit / ONE, t_exit) } else { 0 };
        if k == 0 && tau_water == 0 { return (0, 0, 0) }
        let tau_volume = div_i128(div_i128(k as i128 * t_exit as i128, ONE as i128) * CELL_MM as i128, 1_000) as i64;
        let tau = tau_volume.saturating_add(tau_water);
        let met = Fraction(rad::absorb_table()[((tau >> 8) as usize).min(4095)]).of(e);
        if met <= 0 { return (0, 0, 0) }
        let m_water = div_i128(met as i128 * tau_water as i128, tau.max(1) as i128) as i64;
        let m_volume = met - m_water;
        let m_solid = if k > 0 { div_i128(m_volume as i128 * k_solid as i128, k as i128) as i64 } else { 0 };
        let m_soot = if k > 0 { div_i128(m_volume as i128 * k_soot as i128, k as i128) as i64 } else { 0 };
        let m_drop = m_volume - m_solid - m_soot;
        let sub = w.cells[i].substance as usize;
        let (r_water, r_solid, r_drop) = (Fraction(water_albedo(b)).of(m_water), Fraction(self.optic.albedo[sub][b]).of(m_solid), Fraction(drop_albedo(b)).of(m_drop));
        let r = r_water + r_solid + r_drop;
        (met, met - r, r)
    }

    /// A beam's direct light (fv-core `rad::trace_beam`, its visible bands,
    /// without what it scatters), `weight` times.
    fn direct(&mut self, src: &Source, weight: i64) {
        let (mut pos, dir, mut e) = (src.pos, src.dir, src.energy);
        e[0] = 0;
        let mut cell = pos.map(|v| v.div_euclid(ONE));
        let mut n = 0;
        // As far as a straight line crosses the box (`rad::trace_beam`).
        let cap = MAX_STEPS.max(self.w.nx + self.w.ny + self.w.nz);
        while n < cap {
            n += 1;
            if e.iter().all(|&v| v == 0) { return }
            if !self.inside(cell) { return }
            let i = self.held(cell);
            let (clear_brick, clear) = (self.optic.clear_brick[i / BRICK_CELLS], self.optic.cell[i] & CLEAR != 0);
            let (t_exit, exit_axis, lo, hi) = step_box(clear_brick, cell, pos, dir, n + BRICK_STEP_MOST <= cap);
            if !clear {
                for b in 1..4 {
                    if e[b] == 0 { continue }
                    let (met, absorbed, _) = self.meet(i, cell, pos, dir, t_exit, b, e[b]);
                    if met == 0 { continue }
                    e[b] -= met;
                    self.put(i, absorbed, weight);
                }
            }
            let (next, crossed) = step_on(&mut pos, dir, cell, t_exit, exit_axis, lo, hi);
            n += crossed - 1;
            if self.inside(next) {
                let j = self.held(next);
                if self.optic.cell[j] & OPAQUE != 0 {
                    let sub = self.w.cells[j].substance as usize;
                    for b in 1..4 { if e[b] != 0 { let r = Fraction(self.optic.albedo[sub][b]).of(e[b]); self.put(j, e[b] - r, weight) } }
                    return;
                }
            }
            cell = next;
        }
        if self.inside(cell) {
            let i = self.held(cell);
            for b in 1..4 { self.put(i, e[b], weight) }
        }
    }

    /// The visible light a beam scatters, traced as fv-core `rad::trace_beam`
    /// traces it (every band's random draws kept, so each visible packet's
    /// stream is the engine's; infrared packets not traced), weighted `ws`.
    fn scattered(&mut self, src: &Source) {
        let (mut pos, dir, mut e) = (src.pos, src.dir, src.energy);
        let mut stream = Stream(src.seed);
        let mut cell = pos.map(|v| v.div_euclid(ONE));
        let mut n = 0;
        // As far as a straight line crosses the box (`rad::trace_beam`).
        let cap = MAX_STEPS.max(self.w.nx + self.w.ny + self.w.nz);
        while n < cap {
            n += 1;
            // Once no visible light is left, nothing more it scatters is visible.
            if e[1] == 0 && e[2] == 0 && e[3] == 0 { return }
            if !self.inside(cell) { return }
            let i = self.held(cell);
            let (clear_brick, clear) = (self.optic.clear_brick[i / BRICK_CELLS], self.optic.cell[i] & CLEAR != 0);
            let (t_exit, exit_axis, lo, hi) = step_box(clear_brick, cell, pos, dir, n + BRICK_STEP_MOST <= cap);
            if !clear {
                for b in 0..4 {
                    if e[b] == 0 { continue }
                    let (met, _, r) = self.meet(i, cell, pos, dir, t_exit, b, e[b]);
                    if met == 0 { continue }
                    e[b] -= met;
                    let at = centre(cell, &mut stream);
                    let d = isotropic(&mut stream);
                    self.scatter(&mut stream, at, d, b, r);
                }
            }
            let (next, crossed) = step_on(&mut pos, dir, cell, t_exit, exit_axis, lo, hi);
            n += crossed - 1;
            let step = if dir[exit_axis] > 0 { 1 } else { -1 };
            if self.inside(next) {
                let j = self.held(next);
                if self.optic.cell[j] & OPAQUE != 0 {
                    let sub = self.w.cells[j].substance as usize;
                    let mut from = pos;
                    from[exit_axis] = if step > 0 { next[exit_axis] * ONE - 1 } else { next[exit_axis] * ONE + ONE };
                    for b in 0..4 {
                        if e[b] == 0 { continue }
                        let r = Fraction(self.optic.albedo[sub][b]).of(e[b]);
                        let d = lambert(&mut stream, exit_axis, -step);
                        self.scatter(&mut stream, from, d, b, r);
                    }
                    return;
                }
            }
            cell = next;
        }
    }

    /// A scattered share sets off as a packet (its stream drawn whether or
    /// not it is traced).
    #[inline]
    fn scatter(&mut self, stream: &mut Stream, pos: [i64; 3], dir: [i64; 3], band: usize, energy: i64) {
        if energy <= 0 { return }
        let s = Stream(stream.next());
        if band == 0 { return }
        self.packet(pos, dir, band, energy, s);
    }

    /// fv-core `rad::trace` for a visible packet scattered once already.
    fn packet(&mut self, mut pos: [i64; 3], mut dir: [i64; 3], band: usize, mut energy: i64, mut stream: Stream) {
        let w = self.w;
        let tab = rad::absorb_table();
        let mut bounces: u8 = 1;
        let mut cell = pos.map(|v| v.div_euclid(ONE));
        let mut n = 0;
        let most = rad::packet_steps(w);
        while n < most {
            n += 1;
            if !self.inside(cell) { return }
            let i = self.held(cell);
            let (clear_brick, clear) = (self.optic.clear_brick[i / BRICK_CELLS], self.optic.cell[i] & CLEAR != 0);
            let (t_exit, exit_axis, lo, hi) = step_box(clear_brick, cell, pos, dir, n + BRICK_STEP_MOST <= most);
            if !clear {
                let (k_solid, k_soot, k_drop) = self.optic.kappa(w, i, band);
                let k = k_solid + k_soot + k_drop;
                // Too big for the cell's light solid: it takes its share, and
                // the rest goes on (`rad::share_met`).
                if k_solid > 0 && rad::too_big(&w.cells[i], &w.subs, energy) {
                    let tau = div_i128(div_i128(k as i128 * t_exit as i128, ONE as i128) * CELL_MM as i128, 1_000) as i64;
                    let albedo = if bounces < MAX_BOUNCES { self.optic.albedo[w.cells[i].substance as usize][band] } else { 0 };
                    let (taken, scattered, other) = rad::share_met(tab[((tau >> 8) as usize).min(4095)], k, k_solid, albedo);
                    let took = Fraction(taken).of(energy);
                    self.put(i, took, self.ws);
                    energy -= took;
                    if energy <= 0 { return }
                    let u = stream.below(Fraction::ONE.0 - taken);
                    if u < scattered + other {
                        let scatters = u < scattered || {
                            let soot = (stream.below((k_soot + k_drop) as u64) as i64) < k_soot;
                            !soot && bounces < MAX_BOUNCES && stream.chance(drop_albedo(band))
                        };
                        if scatters {
                            bounces += 1;
                            dir = isotropic(&mut stream);
                            continue;
                        }
                        self.put(i, energy, self.ws);
                        return;
                    }
                } else {
                // `volume_optics`: what it meets, in proportion to attenuation.
                let mut albedo = 0u64;
                if k > 0 {
                    let r = stream.below(k as u64) as i64;
                    albedo = if r < k_solid { self.optic.albedo[w.cells[i].substance as usize][band] } else if r < k_solid + k_soot { 0 } else { drop_albedo(band) };
                }
                // Open water takes its share of every packet that dips into
                // it, and the rest goes on (bug 71; visible bands, by the
                // packet's own path).
                let (z0, dz) = (rad::from_bed(pos[2] - cell[2] * ONE, dir[2]), dir[2] * t_exit / ONE);
                if self.optic.cell[i] & SPECIAL != 0 && w.cells[i].open_water() && !rad::leaves_water(z0, dir[2]) {
                    let tau_water = water_tau(&w.cells[i], band, z0, dz, t_exit);
                    let met = Fraction(tab[((tau_water >> 8) as usize).min(4095)]).of(energy);
                    let took = met - Fraction(water_albedo(band)).of(met);
                    if took > 0 {
                        self.put(i, took, self.ws);
                        energy -= took;
                        if energy <= 0 { return }
                    }
                }
                if k > 0 {
                    let tau_volume = div_i128(div_i128(k as i128 * t_exit as i128, ONE as i128) * CELL_MM as i128, 1_000) as i64;
                    let prob = tab[((tau_volume >> 8) as usize).min(4095)];
                    if stream.chance(prob) {
                        if bounces < MAX_BOUNCES && stream.chance(albedo) {
                            bounces += 1;
                            dir = isotropic(&mut stream);
                            continue;
                        }
                        self.put(i, energy, self.ws);
                        return;
                    }
                }
                }
            }
            let (next, crossed) = step_on(&mut pos, dir, cell, t_exit, exit_axis, lo, hi);
            n += crossed - 1;
            let step = if dir[exit_axis] > 0 { 1 } else { -1 };
            if self.inside(next) {
                let j = self.held(next);
                if self.optic.cell[j] & OPAQUE != 0 {
                    if bounces < MAX_BOUNCES && stream.chance(self.optic.albedo[w.cells[j].substance as usize][band]) {
                        bounces += 1;
                        dir = lambert(&mut stream, exit_axis, -step);
                        pos[exit_axis] = if step > 0 { next[exit_axis] * ONE - 1 } else { next[exit_axis] * ONE + ONE };
                        cell = next;
                        cell[exit_axis] -= step;
                        continue;
                    }
                    self.put(j, energy, self.ws);
                    return;
                }
            }
            cell = next;
        }
        if self.inside(cell) {
            let i = self.held(cell);
            self.put(i, energy, self.ws);
        }
    }
}

/// Scenes for the replay's gate (`tests/light_fast.rs`, `examples/light_fast.rs`):
/// an open meadow and a forest edge (the dense woodland is
/// [`crate::light::scenes::forest`]).
pub mod scenes {
    use fv_core::cell::Cell;
    use fv_core::substance::*;
    use fv_core::world::World;

    /// Stone, soil and a full grass cell on every column (as `budget`'s plots).
    pub fn meadow(n: usize, nz: usize) -> World {
        let t = fv_core::units::celsius(12);
        let mut w = World::new(n, n, nz, 11, t);
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1_000, 2, t, &subs);
        let soil = Cell::solid_of(SOIL, 1_000, 150, t, &subs);
        let g = Cell::solid_of(GRASS, 1_000, 1_200, t, &subs);
        for y in 0..n { for x in 0..n {
            for z in 0..2 { w.set(x, y, z, stone) }
            for z in 2..=5 { w.set(x, y, z, soil) }
            w.set(x, y, 6, g);
        }}
        w
    }

    /// Crowns on the west half of a meadow-like box.
    pub fn edge(n: usize, nz: usize) -> World {
        let (mut w, _) = crate::light::scenes::forest(n, n, nz, 0, 7, 1000);
        for k in 0..6u64 {
            let h = fv_core::rng::hash(9, k, 1, 2);
            let x = 7 + (h % (n as u64 / 2 - 14)) as i64;
            let y = 7 + ((h >> 20) % (n as u64 - 14)) as i64;
            let top = nz as i64 - 14 - ((h >> 40) % 12) as i64;
            crate::light::scenes::trunk(&mut w, x as usize, y as usize, 3, (top - 3) as usize);
            crate::light::scenes::crown(&mut w, [x, y, top], 7, 10, 700, k);
        }
        w
    }
}
