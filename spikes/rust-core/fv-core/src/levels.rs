//! Two levels: 10 cm cells and 40 cm cells, with Berger–Colella refluxing
//! (decision 10.2; spike B, research/world-scale-2026-11-27).
//!
//! # What is coarse
//!
//! Each 8³ brick of the world is either **refined** (its 10 cm cells are the
//! state and are stepped by every phase, as today) or **coarse**. A coarse
//! brick's *gas* lives on the coarse level: its 2³ coarse cells of 40 cm,
//! each holding the exact sum of its 64 children's gas masses (every
//! species) and gas energy (`Cell::energy`, with the vapour's latent heat).
//! Its *solids* stay at 10 cm in the world's cells, frozen: substance,
//! bonds, solid parts, water, the solid's two energies, the nuclear store,
//! `lit` and `front` are kept as they were when the brick went coarse, and
//! nothing changes them until it is refined again. A coarse brick's world
//! cells hold those kept solids plus a *ghost* of the coarse gas (see
//! below); the ghost is derived, so the books, the hash and a checkpoint
//! count the coarse cells, not the ghost.
//!
//! The coarse level covers the whole box: a coarse cell over a refined
//! brick ("covered") holds the exact integer sum of its children
//! (restriction), refreshed after every coarse step.
//!
//! # A coarse step (every [`SUBCYCLE`] = 4 fine ticks, 200 ms)
//!
//! In Berger–Colella's order:
//! 1. at the start: the coarse flow steps, and the coarse fluxes are worked
//!    out from the *old* coarse state on every face between two uncovered
//!    coarse cells (and between an uncovered cell and the box's outside);
//! 2. four fine ticks. Every fine phase skips coarse bricks. A fine face
//!    whose other side is in a coarse brick sees a ghost there: the kept
//!    solid of that 10 cm cell, with the coarse cell's *old* gas and gas
//!    energy spread over its children by gas room. The fine phase's own
//!    face rule runs unchanged; what the ghost side would have gained or
//!    lost goes into that coarse cell's **register** (one signed i64 per
//!    conserved field: each gas, and energy, which takes every thermal store
//!    the face touches on the ghost side, so the kept solids stay frozen).
//!    Radiation runs over the whole box with the ghosts as cells; whatever
//!    it changes in a coarse brick's cells (any energy store, the nuclear
//!    store) is folded into the register's energy and the cells are put
//!    back, so coarse cells exchange light as volumes of their ghost cells.
//! 3. at the end: uncovered coarse cells get their coarse fluxes plus the
//!    register (refluxing);
//! 4. coarse local sources: none. No reactions and no flames at 40 cm (a lit
//!    40 cm cell burns 64 L at once and overshoots: spike B);
//! 5. restrict: covered coarse cells become the exact sum of their children;
//! 6. regrid, every [`Params::regrid_every`] coarse steps.
//!
//! # Positivity, by construction
//!
//! A coarse cell beside the fine level lets its own coarse faces take at
//! most 7/16 of each gas it holds (its flux limiter), and the fine faces
//! pulling from its ghost at most another 7/16 over the whole coarse step:
//! before each fine phase, each ghost cell's limiter (diffusion) or outflow
//! scaling (carrying) is tightened so that this phase cannot take more of
//! any gas than is left of the coarse cell's budget, shared among its ghost
//! cells on the level edge. So no coarse cell can be emptied, whatever the
//! wind does. Energy follows its gas (carried heat is the gas's share of
//! it); conduction and light are checked, every coarse step.
//!
//! # The coarse level's physics (near field, reduced)
//!
//! Per face between two coarse cells, from the old state, over 200 ms:
//! heat conduction through the gas, gas mixing (still air, turbulence from
//! the face's speed, buoyant churn), the pressure push of gas beyond what
//! fits, and carrying by the coarse flow (upwind, a share |u|·dt/dx of the
//! donor). Each uses fv-core's per-face rule with the 40 cm cell's sizes
//! (face 16×, edge 4×, volume 64×, step 4×; see [`coarse_face`]). One flux
//! limiter over all of a cell's faces keeps ≥ 1/8 of each gas (≥ 9/16
//! beside the fine level, above).
//!
//! **Wind follows the levels** (decision 10.7 A): the coarse level has its
//! own flow on blocks of 2³ coarse cells (80 cm), stepped once per coarse
//! step with the coarse cells' temperatures, openness, over-volume and fuel
//! drag ([`CoarseFlow`], `Flow::step`'s rules at the coarse sizes). There is
//! no velocity register: fine faces on the level edge use the fine flow, coarse
//! faces the coarse flow. In a whole box the fine flow covers the whole box
//! (it reads the ghosts where the gas is coarse); on the sparse pool
//! (`Params::sparse`) it covers the pool's window, with the coarse flow as
//! its boundary condition beyond it (see "Sparse pool" below).
//!
//! # Regrid (from the previous state, bricks in key order)
//!
//! A brick is *tagged* (wanted at 10 cm) when, at the regrid:
//! - it is refined and holds an active fire: a lit cell, a cell the flame
//!   reaches with fuel gas over [`Tags::fuel_gas`] (the reach alone runs
//!   through a whole smoky plume), or volatile or char hotter
//!   than [`Tags::hot_solid`] (ignition), or a bond (bonded solids never go
//!   coarse: structure and falling bodies work at 10 cm only);
//! - the gas temperature or soot across its own cells spreads more than
//!   [`Tags::t_spread`] / [`Tags::soot_spread`];
//! - one of its coarse cells differs from a face neighbour by as much;
//! - it is coarse and one of its coarse cells holds fuel (kept solid fuel or
//!   fuel gas) whose gas warmed by more than [`Tags::rise`] since the last
//!   regrid (fire refines ahead of itself);
//! - a command touched it.
//!
//! Tags grow by [`Params::buffer`] bricks (so a fire's bricks refine the
//! bricks ahead of it), and a brick stays refined [`Params::keep`] regrids
//! after its last tag. Everything else goes coarse, moving air included.
//!
//! **Prolong** (coarse → fine): each gas and the gas's sensible heat
//! (energy less the vapour's latent heat, which then follows each child's
//! vapour exactly) by spike B's limited linear profile with the fair
//! remainder, when the coarse cell and its neighbours are all open air;
//! where kept solids take room, flat by each child's gas room, with the
//! same fair remainder. Solids are the kept ones. Restriction is the exact
//! sum.

use crate::cell::{Cell, CHAR, VOLATILE};
use crate::ledger::{Books, Totals};
use crate::rng::{mix, Hasher};
use crate::sim::Command;
use crate::substance::*;
use crate::transport::{self, carried, scale_gas, Flux, FaceVelocity, FULL, ENTRAINMENT_PERMILLE, AIR_CONDUCTIVITY, MIX_QUANTUM_UL, SEEP_DIVISOR, STILL_MIX_UL, TURBULENT_MIX_NL_PER_MM_S};
use crate::units::*;
use crate::world::{Tally, World, B, BRICK_CELLS, TICK};

/// Refinement ratio.
pub const R: usize = 4;
/// Coarse cells along a brick's edge.
pub const CPB: usize = B / R;
/// Children of a coarse cell.
pub const KIDS: usize = R * R * R;
/// Fine ticks per coarse step.
pub const SUBCYCLE: u64 = 4;
/// Conserved fields on the coarse level: each gas, then the gas energy.
pub const NF: usize = GASES + 1;
pub const ENERGY: usize = GASES;
/// A coarse cell's edge, mm.
pub const COARSE_MM: i64 = CELL_MM * R as i64;
/// A coarse step.
pub const COARSE_DT: Duration = Duration(TICK.0 * SUBCYCLE as i64);

pub type Fields = [i64; NF];

/// When a brick is wanted at 10 cm (see the module docs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tags {
    /// Gas temperature spread inside a brick, or between face-neighbour coarse cells, mK.
    pub t_spread: i64,
    /// Soot spread, µg per litre of gas room.
    pub soot_spread: i64,
    /// Fuel gas over this many µg per litre is a reaction going on.
    pub fuel_gas: i64,
    /// A coarse cell holding fuel whose gas warmed this much since the last regrid, mK.
    pub rise: i64,
    /// Solid fuel at or above this surface (or core) temperature stays fine.
    pub hot_solid: Temperature,
}

impl Default for Tags {
    fn default() -> Tags { Tags { t_spread: 10_000, soot_spread: 2_000, fuel_gas: 100, rise: 1_000, hot_solid: crate::chem::IGNITION } }
}

/// The order bricks are visited in by the regrid and the level edge (the
/// results must not depend on it: tests run all three).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order { Canonical, Reverse, Shuffled(u64) }

/// How far ahead of a fire, in bricks (0.8 m each), the world is always at
/// 10 cm: a fire is never held coarse within its reach (decision 10.2, "fire
/// refines ahead of itself"). fv-core's flames burn fuel gas aloft in a
/// leaning plume 2–3 bricks ahead of the ground front (stage 4, row 4).
pub const FIRE_REACH_BRICKS: i32 = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Params {
    /// Apply the register at the end of a coarse step (refluxing). Off is a
    /// test switch: the coarse side then ignores what crossed the level
    /// edge, and the books show the leak.
    pub reflux: bool,
    /// Coarse steps between regrids (0: never). The regrid must fall on a
    /// coarse step's end (registers empty, covered cells restricted).
    pub regrid_every: u64,
    /// Regrids a brick stays refined after its last tag.
    pub keep: u32,
    /// Bricks of buffer around tagged bricks.
    pub buffer: i32,
    pub tags: Tags,
    /// If set, the bricks wanted at 10 cm at every regrid (a fixed patch),
    /// instead of the tags.
    pub fixed: Option<Vec<bool>>,
    pub order: Order,
    /// The sparse pool: only refined bricks and the ring of coarse bricks
    /// around them (their ghosts) hold 10 cm cells; every other coarse
    /// brick keeps only its kept solids ([`crate::world::Kept`]), and the
    /// fine flow, radiation, structure and falling bodies run over the
    /// window of the world those bricks span (see "Sparse pool" above).
    pub sparse: bool,
    /// Sparse pool: bricks of coarse ring kept resident around refined
    /// bricks (1: the ghosts the fine phases read; more widens the window
    /// and what the fine flow and radiation see at 10 cm).
    pub ring: i32,
}

impl Default for Params {
    fn default() -> Params { Params { reflux: true, regrid_every: 2, keep: 3, buffer: 1, tags: Tags::default(), fixed: None, order: Order::Canonical, sparse: false, ring: 1 } }
}

/// One face between a refined cell and a ghost, seen from the refined cell.
#[derive(Clone, Copy, Debug)]
struct Edge { fine: u32, ghost: u32, c: u32, x: u16, y: u16, z: u16, axis: u8, dir: i8 }

/// What a coarse cell's faces need of it.
#[derive(Clone, Copy, Debug, Default)]
pub struct CSide {
    /// Gas temperature, mK.
    pub t: i64,
    /// Gas room, mL (the children's).
    pub room: i64,
    /// Every child lets air through.
    pub permeable: bool,
    /// Gas beyond what fits at this temperature, µg.
    pub excess: i64,
    /// The gas's heat capacity, nJ/K.
    pub cap: i64,
    /// Mean fuel-bed drag of the children (as `flow::bed_drag`).
    pub drag: i64,
}

/// The coarse level's flow: `Flow::step`'s rules on blocks of 2³ coarse
/// cells (80 cm), one step per coarse step (200 ms).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CoarseFlow {
    pub n: [usize; 3],
    pub vel: Vec<[i32; 3]>,
    pub pressure: Vec<i64>,
    pub wind: [i64; 2],
}

/// Coarse cells along a coarse-flow block's edge.
const CR: usize = 2;
const BLOCK_MM: i64 = CR as i64 * COARSE_MM;
const BLOCK_FACE_MM2: i64 = BLOCK_MM * BLOCK_MM;
/// Share of motion kept per coarse step, of 256: (245/256)⁴, as four fine ticks.
const KEEP_C: i64 = 215;
const G: i64 = 9_807;

impl CoarseFlow {
    pub fn new(nc: [usize; 3]) -> CoarseFlow {
        let n = [nc[0] / CR, nc[1] / CR, nc[2] / CR];
        let len = n[0] * n[1] * n[2];
        CoarseFlow { n, vel: vec![[0; 3]; len], pressure: vec![0; len], wind: [0, 0] }
    }
    fn zero(&mut self) { self.vel.fill([0; 3]); self.pressure.fill(0); self.wind = [0, 0] }
    #[inline]
    fn ci(&self, x: usize, y: usize, z: usize) -> usize { (z * self.n[1] + y) * self.n[0] + x }

    /// Velocity across the + face of block (x, y, z) (−1 or the last block:
    /// the box's edge: wind at the sides, closed floor, free top).
    pub fn block_face(&self, x: i64, y: i64, z: i64, axis: usize) -> i64 {
        let n = [self.n[0] as i64, self.n[1] as i64, self.n[2] as i64];
        let p = [x, y, z];
        if p[axis] < 0 || p[axis] >= n[axis] - 1 {
            if axis == 2 {
                if p[axis] < 0 { return 0 }
                return self.vel[self.ci(x as usize, y as usize, z as usize)][2] as i64;
            }
            return self.wind[axis];
        }
        self.vel[self.ci(x as usize, y as usize, z as usize)][axis] as i64
    }

    /// The + face of coarse cell (x, y, z) along `axis`, mm/s (as `Flow::face`).
    pub fn cell_face(&self, x: i64, y: i64, z: i64, axis: usize) -> i64 {
        let r = CR as i64;
        let p = [x, y, z];
        let b = [x.div_euclid(r), y.div_euclid(r), z.div_euclid(r)];
        let k = (p[axis] + 1).rem_euclid(r);
        if k == 0 { return self.block_face(b[0], b[1], b[2], axis) }
        let mut lo = b;
        lo[axis] -= 1;
        (self.block_face(b[0], b[1], b[2], axis) * k + self.block_face(lo[0], lo[1], lo[2], axis) * (r - k)) / r
    }

    /// One coarse step from the coarse cells (`Flow::step` at 80 cm and 200 ms).
    fn step(&mut self, sides: &[CSide], fields: &[Fields], nc: [usize; 3], ambient: Temperature, seed: u64, tick: u64, wind_mean: [i64; 2]) {
        let [cx, cy, cz] = self.n;
        let len = cx * cy * cz;
        let g = (crate::rng::hash(seed, tick / 40, 0, 0x91) % 801) as i64 - 400;
        self.wind = [wind_mean[0] + wind_mean[0] * g / 1000, wind_mean[1] + wind_mean[1] * g / 1000];
        let fresh: i64 = FRESH_AIR.iter().map(|m| m.0).sum();
        let amb = ambient.0;
        let dt = COARSE_DT.0;
        let xyz: Vec<[usize; 3]> = (0..len).map(|i| [i % cx, i / cx % cy, i / (cx * cy)]).collect();
        let cidx = |x: usize, y: usize, z: usize| (z * nc[1] + y) * nc[0] + x;
        let gathered: Vec<(i64, bool, i64, i64)> = xyz.iter().map(|&[x, y, z]| {
            let (mut sum, mut cnt, mut over, mut dr) = (0i64, 0i64, 0i64, 0i64);
            for d in 0..CR * CR * CR {
                let c = cidx(x * CR + d % CR, y * CR + d / CR % CR, z * CR + d / (CR * CR));
                let s = &sides[c];
                if !s.permeable { continue }
                dr += s.drag;
                let t = s.t.max(1);
                sum += t;
                cnt += 1;
                let mass: i64 = fields[c][..GASES].iter().sum();
                let fits = div_i128(fresh as i128 * s.room as i128 * amb as i128, CELL_VOLUME_ML as i128 * t as i128) as i64;
                over += (mass - fits) * CELL_VOLUME_ML / fresh.max(1);
            }
            let r3 = (CR * CR * CR) as i64;
            (if cnt > 0 { sum / cnt } else { amb }, cnt >= r3 / 2, over, dr / r3)
        }).collect();
        let temp: Vec<i64> = gathered.iter().map(|g| g.0).collect();
        let open: Vec<bool> = gathered.iter().map(|g| g.1).collect();
        self.vel = self.carried(&xyz);
        let forced: Vec<([i32; 3], [i64; 3])> = (0..len).map(|i| {
            let [x, y, z] = xyz[i];
            let mut vel = self.vel[i];
            let mut give_face = [1_000i64; 3];
            for axis in 0..3 {
                let mut v = vel[axis] as i64 * KEEP_C / 256;
                let mut q = [x, y, z];
                q[axis] += 1;
                let up_ok = q[axis] < self.n[axis];
                let j = if up_ok { self.ci(q[0], q[1], q[2]) } else { i };
                if !(open[i] && up_ok && open[j]) { vel[axis] = 0; continue }
                let t = (temp[i] + temp[j]) / 2;
                if axis == 2 { v += G * (t - amb) / amb * dt / 1_000 }
                let hot = (t - amb).max(0) / 1_000;
                if hot > 20 {
                    let h = crate::rng::hash(seed, tick / 3, i as u64, axis as u64);
                    v += ((h % 201) as i64 - 100) * hot.min(600) / 100;
                }
                let v = v.clamp(-crate::flow::MAX_SPEED, crate::flow::MAX_SPEED);
                let k = give(gathered[i].3 + gathered[j].3, v, dt);
                vel[axis] = (v * k / 1_000) as i32;
                give_face[axis] = k;
            }
            (vel, give_face)
        }).collect();
        self.vel = forced.iter().map(|f| f.0).collect();
        let give_face: Vec<[i64; 3]> = forced.iter().map(|f| f.1).collect();
        let div: Vec<i64> = (0..len).map(|i| {
            let [x, y, z] = xyz[i];
            if !open[i] { return 0 }
            let (xi, yi, zi) = (x as i64, y as i64, z as i64);
            let d = self.block_face(xi, yi, zi, 0) - self.block_face(xi - 1, yi, zi, 0)
                + self.block_face(xi, yi, zi, 1) - self.block_face(xi, yi - 1, zi, 1)
                + self.block_face(xi, yi, zi, 2) - self.block_face(xi, yi, zi - 1, 2);
            d - gathered[i].2 * 1_000_000 / (2 * dt * BLOCK_FACE_MM2)
        }).collect();
        let mut p = core::mem::take(&mut self.pressure);
        if p.len() != len { p = vec![0; len] }
        for _ in 0..crate::flow::PRESSURE_ROUNDS {
            p = (0..len).map(|i| {
                let [x, y, z] = xyz[i];
                if !open[i] { return 0 }
                let (mut sum, mut cnt) = (0i64, 0i64);
                for (axis, dx, dy, dz) in [(0usize, -1i64, 0i64, 0i64), (0, 1, 0, 0), (1, 0, -1, 0), (1, 0, 1, 0), (2, 0, 0, -1), (2, 0, 0, 1)] {
                    let (a, b, c) = (x as i64 + dx, y as i64 + dy, z as i64 + dz);
                    let inside = a >= 0 && b >= 0 && c >= 0 && (a as usize) < cx && (b as usize) < cy && (c as usize) < cz;
                    if !inside {
                        if c < 0 { continue }
                        cnt += 1_000;
                        continue;
                    }
                    let j = self.ci(a as usize, b as usize, c as usize);
                    if !open[j] { continue }
                    let k = if dx + dy + dz > 0 { give_face[i][axis] } else { give_face[j][axis] };
                    sum += p[j] * k;
                    cnt += k;
                }
                if cnt > 0 { (sum - div[i] * 1_000) / cnt } else { 0 }
            }).collect();
        }
        self.vel = (0..len).map(|i| {
            let [x, y, z] = xyz[i];
            let mut vel = self.vel[i];
            for axis in 0..3 {
                let mut r = [x, y, z];
                r[axis] += 1;
                if r[axis] >= self.n[axis] {
                    if axis == 2 && open[i] { vel[2] = (vel[2] as i64 + p[i]).clamp(-crate::flow::MAX_SPEED, crate::flow::MAX_SPEED) as i32 }
                    continue;
                }
                let j = self.ci(r[0], r[1], r[2]);
                if !(open[i] && open[j]) { vel[axis] = 0; continue }
                let v = vel[axis] as i64 - (p[j] - p[i]) * give_face[i][axis] / 1_000;
                vel[axis] = v.clamp(-crate::flow::MAX_SPEED, crate::flow::MAX_SPEED) as i32;
            }
            vel
        }).collect();
        self.pressure = p;
    }

    /// Self-advection over one coarse step (as `Flow::carried`).
    fn carried(&self, xyz: &[[usize; 3]]) -> Vec<[i32; 3]> {
        const Q: i64 = 1_024;
        let n = [self.n[0] as i64, self.n[1] as i64, self.n[2] as i64];
        let at = |p: [i64; 3], a: usize| -> i64 {
            let mut q = p;
            for k in 0..3 { q[k] = if k == a { q[k].clamp(-1, n[k] - 1) } else { q[k].clamp(0, n[k] - 1) } }
            self.block_face(q[0], q[1], q[2], a)
        };
        xyz.iter().map(|&[x, y, z]| {
            let mut out = [0i32; 3];
            for a in 0..3 {
                let p = [x as i64, y as i64, z as i64];
                let mut u = [0i64; 3];
                for b in 0..3 {
                    if b == a { u[b] = at(p, a); continue }
                    let mut s = 0;
                    for (da, db) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                        let mut q = p;
                        q[a] += da;
                        q[b] -= db;
                        s += at(q, b);
                    }
                    u[b] = s / 4;
                }
                let mut f = [0i64; 3];
                for k in 0..3 { f[k] = p[k] * Q - u[k] * COARSE_DT.0 * Q / (1_000 * BLOCK_MM) }
                let (base, frac) = (f.map(|v| v.div_euclid(Q)), f.map(|v| v.rem_euclid(Q)));
                let mut v: i128 = 0;
                for corner in 0..8 {
                    let mut q = base;
                    let mut wgt: i128 = 1;
                    for k in 0..3 {
                        let hi = corner >> k & 1 == 1;
                        if hi { q[k] += 1 }
                        wgt *= if hi { frac[k] } else { Q - frac[k] } as i128;
                    }
                    v += wgt * at(q, a) as i128;
                }
                out[a] = v.div_euclid((Q * Q * Q) as i128) as i32;
            }
            out
        }).collect()
    }
}

/// `flow::give` over `dt_ms`.
fn give(c_milli2: i64, u: i64, dt_ms: i64) -> i64 {
    if c_milli2 <= 0 { return 1_000 }
    let x = c_milli2 as i128 * u.unsigned_abs() as i128 * dt_ms as i128 / 2;
    (1_000_000_000_000i128 / (1_000_000_000 + x)) as i64
}

/// `transport::conducted` over a coarse step.
fn conducted(linear: i64, g: i64, ca: i64, cb: i64) -> i64 {
    if ca <= 0 || cb <= 0 { return 0 }
    let gdt = (6 * g * COARSE_DT.0) as i128 * (1i128 << 32);
    let x = div_i128(gdt, ca as i128) + div_i128(gdt, cb as i128);
    div_i128(linear as i128 * (1i128 << 32), (1i128 << 32) + x) as i64
}

/// `transport::buoyant_churn` with a coarse cell's edge as the eddy (an
/// exact integer square root).
fn churn(t: i64, ambient: i64) -> i64 {
    let dt = (t - ambient).max(0) as i128;
    if dt == 0 { return 0 }
    let v2 = div_i128(9_807i128 * COARSE_MM as i128 * dt, ambient.max(1) as i128);
    crate::tables::isqrt(v2 as u64) as i64
}

/// |u|·dt/dx at the coarse level, of 2³².
#[inline]
fn share_c(u: i64) -> u64 { div_u128(u.unsigned_abs() as u128 * COARSE_DT.0 as u128 * (1u128 << 32), COARSE_MM as u128 * 1_000) as u64 }

#[inline]
fn face_share_c(total: u64, u: i64) -> Fraction {
    let s = share_c(u);
    if total <= Fraction::ONE.0 { return Fraction(s) }
    Fraction(div_u128(s as u128 * Fraction::ONE.0 as u128, total as u128) as u64)
}

/// `transport::carry_from` for a coarse cell.
fn carry_c(f: &Fields, t: i64, share: Fraction, sign: i64) -> Flux {
    let mut out = Flux::default();
    for k in 0..GASES {
        let m = share.of_mass(Mass(f[k]));
        out.gas[k] = Mass(m.0 * sign);
        out.carried += Energy(carried(k, m, Temperature(t)).0 * sign);
    }
    out
}

fn add_flux(a: &mut Flux, b: &Flux) {
    a.energy += b.energy;
    a.carried += b.carried;
    for k in 0..GASES { a.gas[k] += b.gas[k] }
}

/// A coarse cell's side, from its fields.
pub fn coarse_side(f: &Fields, room: i64, permeable: bool, drag: i64, ambient: Temperature) -> CSide {
    let mut cap = 0i64;
    for k in 0..GASES { cap += (Mass(f[k]) * GAS_SPECIFIC_HEAT[k]).0 }
    let latent = (Mass(f[Gas::Vapour as usize]) * LATENT_HEAT_VAPOUR).0;
    let t = if cap > 0 { (Energy(f[ENERGY] - latent) / HeatCapacity(cap)).0 } else { 0 };
    let fresh: i64 = FRESH_AIR.iter().map(|m| m.0).sum();
    let mass: i64 = f[..GASES].iter().sum();
    let fits = if t > 0 { div_i128(fresh as i128 * room as i128 * ambient.0 as i128, CELL_VOLUME_ML as i128 * t as i128) as i64 } else { i64::MAX };
    CSide { t, room, permeable, excess: (mass - fits).max(0), cap, drag }
}

/// Conduction, mixing, pressure and carrying across one face between two
/// coarse cells over a coarse step, lower cell first: fv-core's face rules
/// (`transport::diffuse_face`, `advect`) at 40 cm and 200 ms. `u` is the
/// coarse flow's velocity across the face (mm/s, + toward the upper
/// cell); `total_lo`/`total_hi` each side's whole outflow share; `outside`
/// marks the box's surroundings on the upper or lower side (−1 / +1, 0: none),
/// which gives as a large reservoir does.
#[allow(clippy::too_many_arguments)]
pub fn coarse_face(lo: &Fields, a: &CSide, hi: &Fields, b: &CSide, u: i64, axis: usize, total_lo: u64, total_hi: u64, outside: i64, ambient: Temperature) -> Flux {
    let mut f = Flux::default();
    // Conduction through the gas: two half-cells of 2·k·L in series is k·L.
    let g = AIR_CONDUCTIVITY * COARSE_MM;
    let linear = ((Conductance(g) * (Temperature(a.t) - Temperature(b.t))) * COARSE_DT).0;
    f.energy = Energy(conducted(linear, g, a.cap, b.cap));
    if a.room > 0 && b.room > 0 {
        // Mixing: still-air exchange grows with the edge, turbulent with the
        // face, both over four fine ticks; counted in thousandths of a cell.
        let ch = churn(a.t.max(b.t), ambient.0);
        let ch = if axis == 2 { ch } else { ch * ENTRAINMENT_PERMILLE / 1_000 };
        let q = MIX_QUANTUM_UL * KIDS as i64;
        let per_tick = STILL_MIX_UL * R as i64 + (u.abs() + ch) * TURBULENT_MIX_NL_PER_MM_S * (R * R) as i64 / 1_000;
        let mut ul = per_tick * SUBCYCLE as i64 / q * q;
        if !(a.permeable && b.permeable) { ul = ul / SEEP_DIVISOR / q * q }
        let ul = ul.min(a.room.min(b.room) * 1_000 / 8 / q * q) as i128;
        for k in 0..GASES {
            let out_a = Mass(div_i128(lo[k] as i128 * ul, a.room as i128 * 1_000) as i64);
            let out_b = Mass(div_i128(hi[k] as i128 * ul, b.room as i128 * 1_000) as i64);
            f.gas[k] += out_a - out_b;
            f.carried += carried(k, out_a, Temperature(a.t)) - carried(k, out_b, Temperature(b.t));
        }
        // Pressure: the overpressure relaxes as it does over four fine
        // ticks of an eighth each (1 − (7/8)⁴ = 1695/4096).
        if a.excess > 0 || b.excess > 0 {
            let both_solid = !a.permeable && !b.permeable;
            let vol = a.room.min(b.room) as i128;
            let over = div_i128(a.excess as i128 * vol, a.room as i128) - div_i128(b.excess as i128 * vol, b.room as i128);
            let push = div_i128(over * 1_695, 4_096 * if both_solid { SEEP_DIVISOR as i128 } else { 1 }) as i64;
            let (from, from_side, sign) = if push >= 0 { (lo, a, 1) } else { (hi, b, -1) };
            let total: i64 = from[..GASES].iter().sum();
            if total > 0 && push != 0 {
                let push = push.abs().min(total / 8);
                for k in 0..GASES {
                    let m = Mass(mul_div(push, from[k], total) as i64);
                    f.gas[k] += Mass(m.0 * sign);
                    f.carried += Energy(carried(k, m, Temperature(from_side.t)).0 * sign);
                }
            }
        }
    }
    // Carrying, upwind from the old state.
    if u != 0 && a.permeable && b.permeable {
        let c = if u > 0 {
            // The outside below gives speed·dt/dx of itself; a cell its scaled share.
            let s = if outside < 0 { Fraction(share_c(u).min(Fraction::ONE.0)) } else { face_share_c(total_lo, u) };
            carry_c(lo, a.t, s, 1)
        } else {
            let s = if outside > 0 { Fraction(share_c(u).min(Fraction::ONE.0)) } else { face_share_c(total_hi, u) };
            carry_c(hi, b.t, s, -1)
        };
        add_flux(&mut f, &c);
    }
    f
}

/// Children of a coarse cell, as a cell's 64 children are numbered:
/// (z·4 + y)·4 + x within the coarse cell.
#[inline]
fn kid_xyz(c3: [usize; 3], k: usize) -> [usize; 3] { [c3[0] * R + k % R, c3[1] * R + k / R % R, c3[2] * R + k / (R * R)] }

/// The fair remainder: `r` units to the children with the largest
/// fractional parts (`frac`), ties broken by a hash of the child's global
/// coordinates and the field, so any traversal gives the same.
fn place_remainder(out: &mut [i64; KIDS], frac: &[i128; KIDS], r: i64, gc: [usize; 3], field: usize) {
    if r <= 0 { return }
    let key = |k: usize| {
        let g = [gc[0] + k % R, gc[1] + k / R % R, gc[2] + k / (R * R)];
        mix((g[0] as u64) | (g[1] as u64) << 20 | (g[2] as u64) << 40 | (field as u64) << 60)
    };
    let mut idx: Vec<usize> = (0..KIDS).collect();
    idx.sort_by(|&a, &b| frac[b].cmp(&frac[a]).then(key(a).cmp(&key(b))));
    for &k in idx.iter().take(r as usize) { out[k] += 1 }
}

/// How a remainder is placed (spike B; `IndexOrder` only to measure its bias).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remainder { IndexOrder, Fair }

/// A coarse cell's content `p` as 64 children summing exactly to it: a
/// limited linear profile (spike B). `nb[axis] = (minus, plus)` neighbour
/// contents (None: no slope on that axis). `gc` is the global fine
/// coordinate of child 0.
pub fn prolong(p: i64, nb: [(Option<i64>, Option<i64>); 3], gc: [usize; 3], field: usize, mode: Remainder) -> [i64; KIDS] {
    let mut s = [0i128; 3];
    for a in 0..3 {
        let (Some(m), Some(pl)) = nb[a] else { continue };
        let (d1, d2) = ((pl - p) as i128, (p - m) as i128);
        s[a] = if d1.signum() == d2.signum() { d1.signum() * d1.abs().min(d2.abs()) } else { 0 };
    }
    let p8 = 8 * p as i128;
    let sum_abs: i128 = s.iter().map(|v| v.abs()).sum();
    if 3 * sum_abs > p8 { for v in s.iter_mut() { *v = if p8 > 0 { *v * p8 / (3 * sum_abs) } else { 0 } } }
    let mut out = [0i64; KIDS];
    let mut frac = [0i128; KIDS];
    let mut given = 0i64;
    for k in 0..KIDS {
        let o = [(k % 4) as i128 * 2 - 3, ((k / 4) % 4) as i128 * 2 - 3, (k / 16) as i128 * 2 - 3];
        let v = p8 + s[0] * o[0] + s[1] * o[1] + s[2] * o[2];
        out[k] = v.div_euclid(512) as i64;
        frac[k] = v.rem_euclid(512);
        given += out[k];
    }
    let r = p - given;
    match mode {
        Remainder::Fair => place_remainder(&mut out, &frac, r, gc, field),
        Remainder::IndexOrder => for k in 0..r.max(0) as usize { out[k] += 1 },
    }
    out
}

/// `p` shared by gas room: child k gets ⌊p·room_k/Σroom⌋, and the
/// remainder by the fair rule.
fn share_by_room(p: i64, rooms: &[i64; KIDS], gc: [usize; 3], field: usize) -> [i64; KIDS] {
    let total: i128 = rooms.iter().map(|&r| r as i128).sum();
    let mut out = [0i64; KIDS];
    if total <= 0 { return out }
    let mut frac = [0i128; KIDS];
    let mut given = 0i64;
    for k in 0..KIDS {
        let v = p as i128 * rooms[k] as i128;
        out[k] = v.div_euclid(total) as i64;
        frac[k] = v.rem_euclid(total);
        given += out[k];
    }
    // Only children with room take a remainder (a zero fraction sorts last;
    // with r < the number of children with room it never reaches them).
    place_remainder(&mut out, &frac, p - given, gc, field);
    out
}

/// The two levels' state (see the module docs).
#[derive(Clone, Debug)]
pub struct Levels {
    pub p: Params,
    /// Coarse cells per axis.
    pub nc: [usize; 3],
    /// Bricks per axis.
    pub nb: [usize; 3],
    /// Every coarse cell's gases and gas energy: uncovered ones are state,
    /// covered ones the sum of their children (as of the last coarse step).
    pub coarse: Vec<Fields>,
    /// Per brick: coarse.
    pub is_coarse: Vec<bool>,
    /// Per brick: regrids since it was last tagged.
    pub age: Vec<u32>,
    /// Per coarse cell: gas temperature at the last regrid, mK.
    pub last_t: Vec<i64>,
    pub flow: CoarseFlow,
    /// Fine ticks done in the current coarse step.
    pub sub: u64,
    /// Coarse steps done.
    pub steps: u64,
    /// What the fine level moved across the level edge this coarse step,
    /// per coarse cell (from the coarse side).
    pub register: Vec<Fields>,
    /// Each gas pulled from each coarse cell's ghost so far this step (gross).
    pub pulled: Vec<[i64; GASES]>,
    /// The coarse fluxes of this step, from its old state.
    pub dc: Vec<Fields>,
    /// What this step's coarse faces exchange with the outside (booked at its end).
    pub edge_tally: Tally,
    /// Per brick: a command reached it while coarse.
    pub touched: Vec<bool>,
    // Derived within a coarse step.
    edges: Vec<Edge>,
    ghosts_of: Vec<u32>,
    beside: Vec<bool>,
    /// The ghost cells of coarse bricks (brick by brick, in `coarse_list` order).
    saved: Vec<Cell>,
    coarse_list: Vec<usize>,
    /// Counters for cost measurements (not state).
    pub fine_cell_steps: u64,
    pub coarse_cell_steps: u64,
    pub regrids_changed: u64,
    /// The first coarse cell found negative after a coarse step: (step, cell).
    pub first_negative: Option<(u64, usize)>,
    /// Sparse pool: what each coarse cell's kept solids give its faces and
    /// the regrid (gas room, openness, drag, solid fuel), worked out when
    /// its brick went coarse (kept solids don't change while coarse).
    geo: Vec<Geo>,
    /// Sparse pool: the windows (lowest and highest brick key, inclusive)
    /// that the fine flow, radiation and structure cover: one per cluster
    /// of resident bricks, in key order of their corners.
    pub windows: Vec<[[i32; 3]; 2]>,
    /// Sparse pool: where falling pieces' cells are (cells): the bricks around
    /// them and below them are refined at every coarse step's end, so a
    /// piece always lands in 10 cm cells.
    pub hold: Vec<[usize; 3]>,
    /// Sparse pool: bricks to refine at the next coarse step's end (coarse
    /// cells the structure check found in a loose piece).
    pub refine_soon: Vec<usize>,
    /// Loose pieces the structure check found holding coarse cells, waiting
    /// for their bricks to refine (a count, for tests; not state).
    pub deferred: u64,
}

/// A coarse cell's kept solids, as its faces and the regrid see them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Geo { room: i64, permeable: bool, drag: i64, fuel: bool }

/// Each field's budget for the fine level's pulls over a coarse step, and
/// what the coarse faces may take, of 16ths of the old content.
const EDGE_SHARE_16: i64 = 7;

impl Levels {
    /// The levels over `w`, with the bricks in `coarse` held coarse (their
    /// gas folded into coarse cells: exact sums).
    pub fn new(w: &World, p: Params, coarse: &[bool]) -> Levels {
        assert!(w.index.full, "levels need a whole box");
        let nb = [w.bx, w.by, w.bz];
        let nc = [w.nx / R, w.ny / R, w.nz / R];
        let n = nc[0] * nc[1] * nc[2];
        let bricks = nb[0] * nb[1] * nb[2];
        assert_eq!(coarse.len(), bricks);
        let mut lv = Levels {
            p, nc, nb, coarse: vec![[0; NF]; n], is_coarse: coarse.to_vec(), age: vec![u32::MAX / 2; bricks], last_t: vec![0; n],
            flow: CoarseFlow::new(nc), sub: 0, steps: 0, register: vec![[0; NF]; n], pulled: vec![[0; GASES]; n], dc: vec![[0; NF]; n],
            edge_tally: Tally::default(), touched: vec![false; bricks], edges: Vec::new(), ghosts_of: vec![0; n], beside: vec![false; n],
            saved: Vec::new(), coarse_list: Vec::new(), fine_cell_steps: 0, coarse_cell_steps: 0, regrids_changed: 0, first_negative: None,
            geo: Vec::new(), windows: vec![[[0; 3], [nb[0] as i32 - 1, nb[1] as i32 - 1, nb[2] as i32 - 1]]], hold: Vec::new(), refine_soon: Vec::new(), deferred: 0,
        };
        for b in 0..bricks { assert!(!coarse[b] || lv.may_coarsen(w, b), "brick {b} holds bonded solids or a fire: it can't be coarse") }
        lv.restrict_all(w);
        if lv.p.sparse { lv.geo = (0..n).map(|c| lv.geo_of(w, c)).collect() }
        let sides = lv.sides(w);
        for c in 0..n { lv.last_t[c] = sides[c].t }
        lv
    }

    /// The levels' arrays for `w`'s box, nothing worked out (a checkpoint fills them).
    fn blank(w: &World, p: Params) -> Levels {
        let nb = [w.bx, w.by, w.bz];
        let nc = [w.nx / R, w.ny / R, w.nz / R];
        let n = nc[0] * nc[1] * nc[2];
        let bricks = nb[0] * nb[1] * nb[2];
        Levels {
            p, nc, nb, coarse: vec![[0; NF]; n], is_coarse: vec![false; bricks], age: vec![u32::MAX / 2; bricks], last_t: vec![0; n],
            flow: CoarseFlow::new(nc), sub: 0, steps: 0, register: vec![[0; NF]; n], pulled: vec![[0; GASES]; n], dc: vec![[0; NF]; n],
            edge_tally: Tally::default(), touched: vec![false; bricks], edges: Vec::new(), ghosts_of: vec![0; n], beside: vec![false; n],
            saved: Vec::new(), coarse_list: Vec::new(), fine_cell_steps: 0, coarse_cell_steps: 0, regrids_changed: 0, first_negative: None,
            geo: vec![Geo::default(); n], windows: vec![[[0; 3], [nb[0] as i32 - 1, nb[1] as i32 - 1, nb[2] as i32 - 1]]], hold: Vec::new(), refine_soon: Vec::new(), deferred: 0,
        }
    }

    /// A coarse cell's [`Geo`] from its children's cells (resident).
    fn geo_of(&self, w: &World, c: usize) -> Geo {
        let subs = &w.subs;
        let (mut room, mut permeable, mut drag, mut fuel) = (0i64, true, 0i64, false);
        for i in self.kids(w, c) {
            let cell = &w.cells[i];
            room += cell.gas_volume_ml(subs);
            permeable &= cell.permeable(subs);
            drag += crate::flow::bed_drag(cell, subs);
            fuel |= cell.solid[VOLATILE].0 > 0 || cell.solid[CHAR].0 > 0;
        }
        Geo { room, permeable, drag: drag / KIDS as i64, fuel }
    }

    /// Brick `g`'s key (bricks are numbered over the box, x fastest).
    #[inline]
    pub fn gkey(&self, g: usize) -> [i32; 3] { [(g % self.nb[0]) as i32, (g / self.nb[0] % self.nb[1]) as i32, (g / (self.nb[0] * self.nb[1])) as i32] }
    #[inline]
    pub fn gidx(&self, k: [i32; 3]) -> usize { (k[2] as usize * self.nb[1] + k[1] as usize) * self.nb[0] + k[0] as usize }
    /// Every brick of the box.
    pub fn box_bricks(&self) -> usize { self.nb[0] * self.nb[1] * self.nb[2] }
    /// The box brick held in world slot `s` (the same number in a whole box).
    #[inline]
    fn g_of(&self, w: &World, s: usize) -> usize { if w.index.full { s } else { self.gidx(w.index.keys[s]) } }

    #[inline]
    pub fn cidx(&self, x: usize, y: usize, z: usize) -> usize { (z * self.nc[1] + y) * self.nc[0] + x }
    #[inline]
    pub fn cxyz(&self, c: usize) -> [usize; 3] { [c % self.nc[0], c / self.nc[0] % self.nc[1], c / (self.nc[0] * self.nc[1])] }
    #[inline]
    pub fn brick_of_coarse(&self, c: usize) -> usize { let [x, y, z] = self.cxyz(c); ((z / CPB) * self.nb[1] + y / CPB) * self.nb[0] + x / CPB }
    #[inline]
    pub fn covered(&self, c: usize) -> bool { !self.is_coarse[self.brick_of_coarse(c)] }
    pub fn any_coarse(&self) -> bool { self.is_coarse.iter().any(|&c| c) }
    pub fn coarse_bricks(&self) -> usize { self.is_coarse.iter().filter(|&&c| c).count() }
    /// The coarse cell over fine cell (x, y, z).
    #[inline]
    pub fn coarse_of(&self, x: usize, y: usize, z: usize) -> usize { self.cidx(x / R, y / R, z / R) }

    fn order(&self, n: usize) -> Vec<usize> {
        let mut v: Vec<usize> = (0..n).collect();
        match self.p.order {
            Order::Canonical => {}
            Order::Reverse => v.reverse(),
            Order::Shuffled(seed) => { let mut s = seed; for i in (1..n).rev() { s = mix(s); v.swap(i, (s % (i as u64 + 1)) as usize) } }
        }
        v
    }

    /// The world cells of coarse cell `c` (its 64 children), in child order.
    fn kids(&self, w: &World, c: usize) -> [usize; KIDS] {
        let c3 = self.cxyz(c);
        core::array::from_fn(|k| { let g = kid_xyz(c3, k); w.idx(g[0], g[1], g[2]) })
    }

    /// Whether brick `b` may be held coarse: no bonded solid, no fire.
    /// Bricks with fire: a lit cell, a flame, or fuel at or above the hot-solid tag.
    pub fn fire_bricks(&self, w: &World) -> Vec<bool> {
        let subs = &w.subs;
        let hot = self.p.tags.hot_solid;
        (0..w.bricks()).map(|b| w.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS].iter().any(|c| c.lit || c.flame.0 != 0
            || ((c.solid[VOLATILE].0 > 0 || c.solid[CHAR].0 > 0) && (c.surface_temperature(subs) >= hot || c.solid_temperature(subs) >= hot)))).collect()
    }

    /// Bricks within [`FIRE_REACH_BRICKS`] of a brick with fire (Chebyshev
    /// distance, in brick keys): these are always at 10 cm.
    pub fn near_fire(&self, w: &World) -> Vec<bool> {
        let fire = self.fire_bricks(w);
        let r = FIRE_REACH_BRICKS;
        let mut near = vec![false; self.box_bricks()];
        for b in 0..w.bricks() {
            if !fire[b] { continue }
            let k = w.index.keys[b];
            for dz in -r..=r { for dy in -r..=r { for dx in -r..=r {
                if let Some(g) = self.in_box([k[0] + dx, k[1] + dy, k[2] + dz]) { near[g] = true }
            }}}
        }
        near
    }

    /// The box brick at key `k`, if it is inside the box.
    #[inline]
    fn in_box(&self, k: [i32; 3]) -> Option<usize> {
        (0..3).all(|a| k[a] >= 0 && (k[a] as usize) < self.nb[a]).then(|| self.gidx(k))
    }

    /// Refines every coarse brick within reach of a fire (at a coarse step's end).
    pub fn refine_near_fire(&mut self, w: &mut World) {
        let near = self.near_fire(w);
        let n = self.box_bricks();
        if !(0..n).any(|b| near[b] && self.is_coarse[b]) { return }
        let want: Vec<bool> = (0..n).map(|b| self.is_coarse[b] && !near[b]).collect();
        self.set_coarse(w, &want);
    }

    /// (`b`: a brick of the box.)
    pub fn may_coarsen(&self, w: &World, b: usize) -> bool {
        let Some(s) = w.index.slot(self.gkey(b)) else { return true }; // already coarse, without cells
        let cells = &w.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS];
        if self.p.sparse {
            // The sparse pool: bonded cells only as rigid ground; no decay
            // (a coarse brick's kept solids don't change).
            return cells.iter().all(|c| !c.lit && c.flame.0 == 0 && c.nuclear.0 == 0) && self.rigid_ground(w, s);
        }
        cells.iter().all(|c| c.bonds == 0 && !c.lit && c.flame.0 == 0)
    }

    /// Whether resident brick `s`'s bonded cells are all rigid ground,
    /// which may go coarse on the sparse pool: rock, soil or ore, each
    /// standing on ground (or the bottom of the world) and under nothing
    /// heavier than loose grass. Such ground carries only its own weight,
    /// which never changes while it is coarse (anything that would load it
    /// refines it first: a command, a fire within reach, a falling piece),
    /// so the structure check can hold it fixed (`structure::settle_with`).
    pub fn rigid_ground(&self, w: &World, s: usize) -> bool {
        let (ox, oy, oz) = w.brick_origin(s);
        for l in 0..BRICK_CELLS {
            let c = &w.cells[s * BRICK_CELLS + l];
            let (lx, ly, lz) = World::local_xyz(l);
            let (x, y, z) = (ox + lx, oy + ly, oz + lz);
            if !has_bond(w, x, y, z) { continue }
            if !is_ground(c) { return false }
            // Standing on bonded ground all the way down to the floor.
            if lz == 0 { if !self.floor_below(w, x, y, z, None) { return false } }
            else if !bonded_ground_below(w, x, y, z) { return false }
            if !loose_above(w, x, y, z) { return false }
        }
        true
    }

    /// Whether the ground cell at (x, y, z) stands on bonded ground down to
    /// the bottom of the world (a column of rock, soil or ore, each bonded to
    /// the one above). `valid` (by box brick) shortens the walk: a coarse
    /// brick already found standing is enough.
    pub fn floor_below(&self, w: &World, x: usize, y: usize, z: usize, valid: Option<&[u8]>) -> bool {
        let mut z = z;
        while z > 0 {
            if !bonded_ground_below(w, x, y, z) { return false }
            z -= 1;
            if let Some(v) = valid {
                if z % B == B - 1 {
                    let g = self.gidx([(x / B) as i32, (y / B) as i32, (z / B) as i32]);
                    if self.is_coarse[g] && v[g] == 1 { return true }
                }
            }
        }
        true
    }

    /// At a regrid: coarse bricks of bonded ground whose ground no longer
    /// stands on ground to the floor, or has something heavier than grass
    /// on it (a refined brick below or above changed), bottom up.
    pub fn fallen_ground(&self, w: &World) -> Vec<usize> {
        let n = self.box_bricks();
        // 0: not checked (or nothing bonded), 1: standing, 2: not.
        let mut valid = vec![0u8; n];
        let mut out = Vec::new();
        let mut gs: Vec<usize> = (0..n).filter(|&g| self.is_coarse[g]).collect();
        gs.sort_by_key(|&g| { let k = self.gkey(g); (k[2], k[1], k[0]) });
        for g in gs {
            let k = self.gkey(g);
            let (ox, oy, oz) = (k[0] as usize * B, k[1] as usize * B, k[2] as usize * B);
            let mut bonded = false;
            let mut ok = true;
            for j in 0..B * B {
                let (x, y) = (ox + j % B, oy + j / B);
                if has_bond(w, x, y, oz) {
                    bonded = true;
                    if !self.floor_below(w, x, y, oz, Some(&valid)) { ok = false; break }
                }
                let top = w.get(x, y, oz + B - 1);
                if is_ground(top) && !loose_above(w, x, y, oz + B - 1) { ok = false; break }
            }
            if !bonded && ok { continue }
            valid[g] = if ok { 1 } else { 2 };
            if !ok { out.push(g) }
        }
        out
    }

    /// Sum of each child's gas and gas energy into every covered coarse cell
    /// (`all`: every coarse cell, from the world's cells).
    fn restrict_cells(&mut self, w: &World, all: bool) {
        for c in 0..self.coarse.len() {
            if !all && !self.covered(c) { continue }
            let mut s = [0i64; NF];
            for i in self.kids(w, c) {
                let cell = &w.cells[i];
                for k in 0..GASES { s[k] += cell.gas[k].0 }
                s[ENERGY] += cell.energy.0;
            }
            self.coarse[c] = s;
        }
    }
    fn restrict_all(&mut self, w: &World) { self.restrict_cells(w, true) }

    /// Every coarse cell's side (gas room, openness and drag from its children).
    pub fn sides(&self, w: &World) -> Vec<CSide> {
        let subs = &w.subs;
        (0..self.coarse.len()).map(|c| {
            if self.p.sparse && !self.covered(c) {
                let g = &self.geo[c];
                return coarse_side(&self.coarse[c], g.room, g.permeable, g.drag, w.ambient);
            }
            let (mut room, mut perm, mut drag) = (0i64, true, 0i64);
            for i in self.kids(w, c) {
                let cell = &w.cells[i];
                room += cell.gas_volume_ml(subs);
                perm &= cell.permeable(subs);
                drag += crate::flow::bed_drag(cell, subs);
            }
            coarse_side(&self.coarse[c], room, perm, drag / KIDS as i64, w.ambient)
        }).collect()
    }

    // ───────────────────────────────────────────── a coarse step's start

    /// Called before each fine tick's first phase.
    pub fn begin_tick(&mut self, w: &mut World, fine: &mut crate::flow::Flow) {
        if self.sub == 0 {
            self.start_step(w, fine);
            // The window's fine flow sees the coarse flow beyond its sides.
            if let Some(e) = fine.edge.as_mut() {
                e.coarse = self.flow.clone();
                for o in e.others.iter_mut() { if let Some(oe) = o.edge.as_mut() { oe.coarse = self.flow.clone() } }
            }
        }
        self.set_skip(w);
    }

    fn set_skip(&self, w: &mut World) {
        let any = self.any_coarse();
        w.any_skip = any;
        let coarse: Vec<bool> = (0..w.bricks()).map(|s| self.is_coarse[self.g_of(w, s)]).collect();
        w.skip.copy_from_slice(&coarse);
        if any {
            for b in 0..w.bricks() {
                w.skip_needed[b] = !coarse[b] || w.index.neighbours[b].iter().any(|&n| n != crate::world::NO_SLOT && !coarse[n as usize]);
            }
        } else { w.skip_needed.fill(true) }
        // Sparse pool: of a coarse brick beside the fine level, only the
        // cells within 2 of a refined brick are worked out (see `needed_cells`).
        if self.p.sparse && any {
            let mut m = vec![[0u64; 8]; w.bricks()];
            for b in 0..w.bricks() {
                if !coarse[b] || !w.skip_needed[b] { m[b] = [u64::MAX; 8]; continue }
                for (j, d) in crate::world::NEIGHBOUR_STEPS.iter().enumerate() {
                    let nb = w.index.neighbours[b][j];
                    if nb == crate::world::NO_SLOT || coarse[nb as usize] { continue }
                    let range = |a: usize| match d[a] { -1 => 0..2, 1 => B - 2..B, _ => 0..B };
                    for z in range(2) { for y in range(1) { for x in range(0) {
                        let l = (z * B + y) * B + x;
                        m[b][l / 64] |= 1 << (l % 64);
                    }}}
                }
            }
            w.needed_cells = m;
        } else { w.needed_cells.clear() }
    }

    fn start_step(&mut self, w: &mut World, fine: &crate::flow::Flow) {
        let n = self.coarse.len();
        self.register.iter_mut().for_each(|r| *r = [0; NF]);
        self.pulled.iter_mut().for_each(|r| *r = [0; GASES]);
        self.dc.iter_mut().for_each(|r| *r = [0; NF]);
        self.edge_tally = Tally::default();
        self.find_edges(w);
        if !self.any_coarse() { self.flow.zero(); self.saved.clear(); self.coarse_list.clear(); return }
        let sides = self.sides(w);
        self.flow.step(&sides, &self.coarse, self.nc, w.ambient, w.seed, w.tick, fine.wind_mean);
        self.coarse_fluxes(w, &sides);
        let _ = n;
        self.write_ghosts(w, &sides);
    }

    /// The faces between refined cells and ghosts, in brick order.
    fn find_edges(&mut self, w: &World) {
        let n = self.coarse.len();
        self.edges.clear();
        self.ghosts_of = vec![0; n];
        self.beside = vec![false; n];
        if !self.any_coarse() { return }
        let mut seen = std::collections::BTreeSet::new();
        for b in 0..w.bricks() {
            if self.is_coarse[self.g_of(w, b)] { continue }
            let (ox, oy, oz) = w.brick_origin(b);
            for (k, &f) in crate::world::FACE_STEPS.iter().enumerate() {
                let nbr = w.index.neighbours[b][f];
                if nbr == crate::world::NO_SLOT || !self.is_coarse[self.g_of(w, nbr as usize)] { continue }
                let (axis, dir) = (k / 2, if k % 2 == 1 { 1i64 } else { -1 });
                let layer = if dir > 0 { B - 1 } else { 0 };
                for j in 0..B * B {
                    let (u, v) = (j % B, j / B);
                    let l = match axis { 0 => [layer, u, v], 1 => [u, layer, v], _ => [u, v, layer] };
                    let (x, y, z) = (ox + l[0], oy + l[1], oz + l[2]);
                    let mut g = [x as i64, y as i64, z as i64];
                    g[axis] += dir;
                    let (gx, gy, gz) = (g[0] as usize, g[1] as usize, g[2] as usize);
                    let ghost = w.idx(gx, gy, gz);
                    let c = self.coarse_of(gx, gy, gz);
                    self.edges.push(Edge { fine: w.idx(x, y, z) as u32, ghost: ghost as u32, c: c as u32, x: x as u16, y: y as u16, z: z as u16, axis: axis as u8, dir: dir as i8 });
                    if seen.insert(ghost) { self.ghosts_of[c] += 1 }
                    self.beside[c] = true;
                }
            }
        }
    }

    /// The coarse fluxes of this step, from the old state, on faces between
    /// two uncovered coarse cells and between an uncovered cell and the
    /// outside; limited so each cell keeps ≥ 1/8 of each gas (9/16 beside
    /// the fine level).
    fn coarse_fluxes(&mut self, w: &World, sides: &[CSide]) {
        let n = self.coarse.len();
        let nc = self.nc;
        let amb = w.ambient;
        let out_cell = w.outside_air;
        let mut outside: Fields = [0; NF];
        for k in 0..GASES { outside[k] = out_cell.gas[k].0 * KIDS as i64 }
        outside[ENERGY] = out_cell.energy.0 * KIDS as i64;
        let out_side = coarse_side(&outside, CELL_VOLUME_ML * KIDS as i64, true, 0, amb);
        let face_u = |c3: [usize; 3], axis: usize, dir: i64| -> i64 {
            let mut p = [c3[0] as i64, c3[1] as i64, c3[2] as i64];
            if dir < 0 { p[axis] -= 1 }
            self.flow.cell_face(p[0], p[1], p[2], axis)
        };
        // Each uncovered cell's whole outflow share (as `outflow_share`).
        let total: Vec<u64> = (0..n).map(|c| {
            if self.covered(c) { return 0 }
            let c3 = self.cxyz(c);
            let mut t = 0u64;
            for axis in 0..3 {
                let (plus, minus) = (face_u(c3, axis, 1), face_u(c3, axis, -1));
                if plus > 0 { t += share_c(plus) }
                if minus < 0 { t += share_c(-minus) }
            }
            t
        }).collect();
        // Raw face fluxes: (lower cell or usize::MAX for outside, upper cell or MAX, flux).
        let mut faces: Vec<(usize, usize, Flux)> = Vec::new();
        for c in 0..n {
            if self.covered(c) { continue }
            let c3 = self.cxyz(c);
            for axis in 0..3 {
                for dir in [-1i64, 1] {
                    let mut q = [c3[0] as i64, c3[1] as i64, c3[2] as i64];
                    q[axis] += dir;
                    let inside = q.iter().zip(nc).all(|(&v, m)| v >= 0 && (v as usize) < m);
                    let u = face_u(c3, axis, dir);
                    if inside {
                        if dir < 0 { continue } // each inside face once, from its lower cell
                        let nn = self.cidx(q[0] as usize, q[1] as usize, q[2] as usize);
                        if self.covered(nn) { continue } // the fine level's
                        let f = coarse_face(&self.coarse[c], &sides[c], &self.coarse[nn], &sides[nn], u, axis, total[c], total[nn], 0, amb);
                        faces.push((c, nn, f));
                    } else {
                        // The box's edge: outside the top, or a side next to open air; the floor is closed.
                        let floor = axis == 2 && dir < 0;
                        let top = axis == 2 && dir > 0;
                        if !(top || (!floor && sides[c].permeable)) { continue }
                        if dir > 0 {
                            faces.push((c, usize::MAX, coarse_face(&self.coarse[c], &sides[c], &outside, &out_side, u, axis, total[c], 0, 1, amb)));
                        } else {
                            faces.push((usize::MAX, c, coarse_face(&outside, &out_side, &self.coarse[c], &sides[c], u, axis, 0, total[c], -1, amb)));
                        }
                    }
                }
            }
        }
        // The limiter: gross outflow of each gas against what each cell may give.
        let mut leaving = vec![[0i64; GASES]; n];
        for (lo, hi, f) in &faces {
            for k in 0..GASES {
                let g = f.gas[k].0;
                if g > 0 && *lo != usize::MAX { leaving[*lo][k] += g }
                if g < 0 && *hi != usize::MAX { leaving[*hi][k] -= g }
            }
        }
        let ppm: Vec<i64> = (0..n).map(|c| {
            if self.covered(c) { return FULL }
            let mut p = FULL;
            for k in 0..GASES {
                let can = if self.beside[c] { self.coarse[c][k].max(0) * EDGE_SHARE_16 / 16 } else { self.coarse[c][k].max(0) * 7 / 8 };
                if leaving[c][k] > can { p = p.min(mul_div(can, FULL, leaving[c][k]) as i64) }
            }
            p
        }).collect();
        for (lo, hi, mut f) in faces {
            let p = match (lo, hi) { (usize::MAX, h) => ppm[h], (l, usize::MAX) => ppm[l], (l, h) => ppm[l].min(ppm[h]) };
            scale_gas(&mut f, p);
            let e = f.energy.0 + f.carried.0;
            if lo != usize::MAX {
                for k in 0..GASES { self.dc[lo][k] -= f.gas[k].0 }
                self.dc[lo][ENERGY] -= e;
            } else { transport::tally_edge(&mut self.edge_tally, &f, 1) }
            if hi != usize::MAX {
                for k in 0..GASES { self.dc[hi][k] += f.gas[k].0 }
                self.dc[hi][ENERGY] += e;
            } else { transport::tally_edge(&mut self.edge_tally, &f, -1) }
        }
    }

    /// Writes each coarse brick's ghost cells: the kept solids, with the
    /// coarse cell's gas and gas energy shared by gas room.
    fn write_ghosts(&mut self, w: &mut World, sides: &[CSide]) {
        self.coarse_list = (0..w.bricks()).filter(|&b| self.is_coarse[self.g_of(w, b)]).collect();
        self.saved.clear();
        let subs = w.subs.clone();
        for &b in &self.coarse_list.clone() {
            let (ox, oy, oz) = w.brick_origin(b);
            for l in 0..BRICK_CELLS {
                let (lx, ly, lz) = World::local_xyz(l);
                let (x, y, z) = (ox + lx, oy + ly, oz + lz);
                let c = self.coarse_of(x, y, z);
                let i = b * BRICK_CELLS + l;
                let mut cell = w.cells[i];
                let room = cell.gas_volume_ml(&subs) as i128;
                let total = sides[c].room as i128;
                for k in 0..GASES { cell.gas[k] = Mass(if total > 0 { (self.coarse[c][k] as i128 * room / total) as i64 } else { 0 }) }
                cell.energy = Energy(if total > 0 { (self.coarse[c][ENERGY] as i128 * room / total) as i64 } else { 0 });
                cell.flame = Energy::ZERO;
                w.cells[i] = cell;
                w.next[i] = cell;
                self.saved.push(cell);
            }
        }
        self.coarse_cell_steps += self.coarse.iter().enumerate().filter(|(c, _)| !self.covered(*c)).count() as u64;
    }

    // ───────────────────────────────────────────── the fine phases

    /// Each gas's budget left for pulls from coarse cell `c`, per ghost cell.
    fn allowance(&self, c: usize) -> [i64; GASES] {
        let g = self.ghosts_of[c].max(1) as i64;
        core::array::from_fn(|k| ((self.coarse[c][k].max(0) * EDGE_SHARE_16 / 16 - self.pulled[c][k]).max(0)) / g)
    }

    /// Books the ghost side of an edge face's flux: gas to the register,
    /// every thermal store to its energy.
    fn book(&mut self, c: usize, d: &Cell) {
        let r = &mut self.register[c];
        for k in 0..GASES {
            r[k] += d.gas[k].0;
            if d.gas[k].0 < 0 { self.pulled[c][k] -= d.gas[k].0 }
        }
        r[ENERGY] += d.energy.0 + d.solid_energy.0 + d.skin.0;
    }

    /// The diffusion phase with the level edge.
    pub fn diffuse(&mut self, w: &mut World, vel: &dyn FaceVelocity) {
        let mut p = transport::prepare(w, vel);
        if !self.edges.is_empty() {
            // Tighten each ghost's limiter to what its coarse cell has left.
            let mut gross: std::collections::BTreeMap<u32, ([i64; GASES], u32)> = Default::default();
            for e in &self.edges {
                let Some((f, _)) = p.faces.get(w, e.fine as usize, e.x as usize, e.y as usize, e.z as usize, e.axis as usize, e.dir as i64) else { continue };
                let g = gross.entry(e.ghost).or_insert(([0; GASES], e.c));
                for k in 0..GASES { let ch = f.gas[k].0 * e.dir as i64; if ch < 0 { g.0[k] -= ch } }
            }
            for (ghost, (gr, c)) in gross {
                let allow = self.allowance(c as usize);
                let mut ppm = FULL;
                for k in 0..GASES { if gr[k] > allow[k] { ppm = ppm.min(mul_div(allow[k], FULL, gr[k]) as i64) } }
                let l = &mut p.limits[ghost as usize];
                *l = (*l).min(ppm);
            }
        }
        let p = p;
        w.run_phase(|w, b, out, tally| transport::diffuse_brick(w, &p, b, out, tally));

        for idx in self.order(self.edges.len()) {
            let e = self.edges[idx];
            let Some((mut f, ni)) = p.faces.get(w, e.fine as usize, e.x as usize, e.y as usize, e.z as usize, e.axis as usize, e.dir as i64) else { continue };
            debug_assert_eq!(ni, e.ghost as usize);
            scale_gas(&mut f, p.limits[e.fine as usize].min(p.limits[e.ghost as usize]));
            let mut d = Cell::default();
            transport::apply(&mut d, &p.sides[e.ghost as usize], &f, e.dir as i64);
            self.book(e.c as usize, &d);
        }
    }

    /// Carrying with the level edge (as `transport::advect`).
    pub fn advect(&mut self, w: &mut World, vel: &dyn FaceVelocity, steps: i64) {
        let cv = transport::CellVelocity::new(w, vel);
        let mut total = transport::advect_totals(w, &cv, steps);
        let outside_t = w.outside_air.gas_temperature();
        for _ in 0..steps {
            let air = transport::advect_air(w);
            if !self.edges.is_empty() {
                // Scale each ghost's outflow into the fine level to its budget.
                let mut out: std::collections::BTreeMap<u32, (u128, u32)> = Default::default();
                for e in &self.edges {
                    let (fi, gi) = (e.fine as usize, e.ghost as usize);
                    if !air[fi].permeable || !air[gi].permeable { continue }
                    let u = transport::signed_face_velocity(w, &cv, e.x as usize, e.y as usize, e.z as usize, e.axis as usize, e.dir as i64);
                    // Air leaves the ghost toward the fine cell.
                    if !((e.dir > 0 && u < 0) || (e.dir < 0 && u > 0)) { continue }
                    let o = out.entry(e.ghost).or_insert((0, e.c));
                    o.0 += transport::share_of_speed(u.abs(), steps) as u128;
                }
                for (ghost, (s, c)) in out {
                    let allow = self.allowance(c as usize);
                    let gas = &w.cells[ghost as usize].gas;
                    let mut need: u128 = 0;
                    for k in 0..GASES {
                        let m = s * gas[k].0.max(0) as u128;
                        if m == 0 { continue }
                        need = need.max(if allow[k] <= 0 { u64::MAX as u128 } else { m.div_ceil(allow[k] as u128) });
                    }
                    let need = need.min(u64::MAX as u128) as u64;
                    let t = &mut total[ghost as usize];
                    if need > Fraction::ONE.0 && need > *t { *t = need }
                }
            }
            // The edge faces' fluxes, from this sub-step's starting state.
            let mut booked: Vec<(usize, Cell)> = Vec::new();
            for idx in self.order(self.edges.len()) {
                let e = self.edges[idx];
                if !air[e.fine as usize].permeable { continue }
                let Some((f, edge)) = transport::advect_face(w, &cv, &total, &air, steps, outside_t, e.fine as usize, e.x as usize, e.y as usize, e.z as usize, e.axis as usize, e.dir as i64) else { continue };
                debug_assert!(!edge);
                let mut d = Cell::default();
                transport::carry_apply(&mut d, &f, e.dir as i64);
                booked.push((e.c as usize, d));
            }
            transport::advect_substep(w, &cv, steps, &total, &air);
            for (c, d) in booked { self.book(c, &d) }
        }
    }

    /// After radiation (which runs over every brick, the ghosts as cells):
    /// whatever it changed in a coarse brick goes to the register's energy,
    /// and the ghost cells are put back.
    pub fn after_radiation(&mut self, w: &mut World) {
        for (s, &b) in self.coarse_list.iter().enumerate() {
            for l in 0..BRICK_CELLS {
                let i = b * BRICK_CELLS + l;
                let was = self.saved[s * BRICK_CELLS + l];
                let now = w.cells[i];
                debug_assert_eq!((now.gas, now.water, now.solid), (was.gas, was.water, was.solid), "radiation moved mass in a coarse brick");
                let d = (now.thermal().0 + now.nuclear.0) - (was.thermal().0 + was.nuclear.0);
                if d != 0 {
                    let (ox, oy, oz) = w.brick_origin(b);
                    let (lx, ly, lz) = World::local_xyz(l);
                    let c = self.coarse_of(ox + lx, oy + ly, oz + lz);
                    self.register[c][ENERGY] += d;
                }
                w.cells[i] = was;
                w.next[i] = was;
            }
        }
    }

    /// A command to a cell of a coarse brick goes to its coarse cell (and
    /// the brick is refined at the next regrid). Returns false for a cell
    /// of a refined brick (the caller applies it as usual).
    pub fn command(&mut self, w: &World, books: &mut Books, cmd: Command) -> bool {
        let (x, y, z) = match cmd { Command::Heat { x, y, z, .. } | Command::Gas { x, y, z, .. } => (x as usize, y as usize, z as usize) };
        if x >= w.nx || y >= w.ny || z >= w.nz { return false }
        let b = self.gidx([(x / B) as i32, (y / B) as i32, (z / B) as i32]);
        if !self.is_coarse[b] { return false }
        self.touched[b] = true;
        let c = self.coarse_of(x, y, z);
        match cmd {
            Command::Heat { energy, .. } => {
                self.register[c][ENERGY] += energy.0;
                books.commands += energy.0 as i128;
            }
            Command::Gas { mass, .. } => {
                let ghost = &if self.p.sparse && w.try_idx(x, y, z).is_none() { self.ghost_cell(w, x, y, z) } else { *w.get(x, y, z) };
                if ghost.gas_volume_ml(&w.subs) > 0 && mass.0 > 0 {
                    let fuel = Gas::Fuel as usize;
                    let heat = (mass * GAS_SPECIFIC_HEAT[fuel]) * ghost.gas_temperature();
                    self.register[c][fuel] += mass.0;
                    self.register[c][ENERGY] += heat.0;
                    books.commands += (heat + mass * GAS_CHEMICAL[fuel]).0 as i128;
                    books.commands_mass += mass.0 as i128;
                }
            }
        }
        true
    }

    // ───────────────────────────────────────────── a coarse step's end

    /// Called after each fine tick (its tallies booked).
    pub fn end_tick(&mut self, w: &mut World, books: &mut Books) {
        self.fine_cell_steps += (self.box_bricks() - self.coarse_bricks()) as u64 * BRICK_CELLS as u64;
        self.sub += 1;
        if self.sub < SUBCYCLE { return }
        self.sub = 0;
        // Reflux: old + coarse fluxes + what the fine level moved across the edge.
        for c in 0..self.coarse.len() {
            if self.covered(c) { continue }
            for f in 0..NF {
                let v = self.coarse[c][f] + self.dc[c][f] + if self.p.reflux { self.register[c][f] } else { 0 };
                self.coarse[c][f] = v;
                if v < 0 && self.first_negative.is_none() { self.first_negative = Some((self.steps, c)) }
            }
        }
        books.record(&self.edge_tally);
        self.edge_tally = Tally::default();
        self.register.iter_mut().for_each(|r| *r = [0; NF]);
        self.pulled.iter_mut().for_each(|r| *r = [0; GASES]);
        self.dc.iter_mut().for_each(|r| *r = [0; NF]);
        // Restrict.
        self.restrict_cells(w, false);
        self.steps += 1;
        if self.p.regrid_every > 0 && self.steps % self.p.regrid_every == 0 { self.regrid(w) }
        // Decision 10.2: fire refines ahead of itself, whatever the regrid
        // settings (a fixed patch, or no regrid) say.
        self.refine_near_fire(w);
        if self.p.sparse { self.refine_held(w) }
    }

    // ───────────────────────────────────────────── regrid

    /// Which bricks the tags want at 10 cm now (and the ages updated).
    fn wanted(&mut self, w: &World) -> Vec<bool> {
        let nbk = self.box_bricks();
        let subs = &w.subs;
        let t = self.p.tags;
        let sides = self.sides(w);
        let reach = crate::chem::flame_reach(w);
        let mut tag = vec![false; nbk];
        let mut pinned = vec![false; nbk];
        let density = |m: i64, room: i64| if room > 0 { div_i128(m as i128 * 1_000, room as i128) as i64 } else { 0 };
        // The spreads are the air's. On the sparse pool the gas in the pores
        // of rock and soil (under a quarter of a cell's or coarse cell's
        // volume) doesn't count: it follows its solid, and its temperature,
        // from a few millilitres of gas, wanders by tens of kelvin.
        let open_fine = if self.p.sparse { CELL_VOLUME_ML / 4 } else { 1 };
        let open_coarse = if self.p.sparse { CELL_VOLUME_ML * KIDS as i64 / 4 } else { 1 };
        let soot = Gas::Soot as usize;
        for b in self.order(nbk) {
            if self.touched[b] { tag[b] = true }
            if !self.is_coarse[b] {
                let s = w.index.slot(self.gkey(b)).expect("a refined brick is resident");
                let cells = &w.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS];
                let (mut tmin, mut tmax, mut smin, mut smax) = (i64::MAX, i64::MIN, i64::MAX, i64::MIN);
                let rigid = self.p.sparse && self.rigid_ground(w, s);
                for (l, c) in cells.iter().enumerate() {
                    if c.bonds != 0 && !rigid { pinned[b] = true }
                    let room = c.gas_volume_ml(subs);
                    let fuel_solid = c.solid[VOLATILE].0 > 0 || c.solid[CHAR].0 > 0;
                    // The flame's reach runs through any gas holding a trace of
                    // fuel joined to a flame (a whole smoky plume): it counts
                    // where there is fuel gas enough to burn.
                    let fuel_gas = density(c.gas[Gas::Fuel as usize].0, room) > t.fuel_gas;
                    if c.lit || c.flame.0 != 0 || (reach[s * BRICK_CELLS + l] > 0 && fuel_gas) || fuel_gas
                        || (fuel_solid && (c.surface_temperature(subs) >= t.hot_solid || c.solid_temperature(subs) >= t.hot_solid)) {
                        tag[b] = true
                    }
                    if room >= open_fine {
                        let tg = c.gas_temperature().0;
                        let s = density(c.gas[soot].0, room);
                        tmin = tmin.min(tg); tmax = tmax.max(tg); smin = smin.min(s); smax = smax.max(s);
                    }
                }
                if tmax > tmin && (tmax - tmin > t.t_spread || smax - smin > t.soot_spread) {
                    tag[b] = true
                }
            }
        }
        // Coarse cells: differences to face neighbours, and fuel warming up.
        for c in self.order(self.coarse.len()) {
            let b = self.brick_of_coarse(c);
            let c3 = self.cxyz(c);
            let me = &sides[c];
            if me.room >= open_coarse {
                for axis in 0..3 {
                    for dir in [-1i64, 1] {
                        let mut q = [c3[0] as i64, c3[1] as i64, c3[2] as i64];
                        q[axis] += dir;
                        if !q.iter().zip(self.nc).all(|(&v, m)| v >= 0 && (v as usize) < m) { continue }
                        let nn = self.cidx(q[0] as usize, q[1] as usize, q[2] as usize);
                        let o = &sides[nn];
                        if o.room < open_coarse { continue }
                        if (me.t - o.t).abs() > t.t_spread || (density(self.coarse[c][soot], me.room) - density(self.coarse[nn][soot], o.room)).abs() > t.soot_spread {
                            tag[b] = true
                        }
                    }
                }
            }
            if self.is_coarse[b] {
                let fuel = self.coarse[c][Gas::Fuel as usize] > 0 || if self.p.sparse { self.geo[c].fuel } else { self.kids(w, c).iter().any(|&i| w.cells[i].solid[VOLATILE].0 > 0 || w.cells[i].solid[CHAR].0 > 0) };
                if fuel && me.t - self.last_t[c] > t.rise {
                    tag[b] = true
                }
            }
        }
        for c in 0..self.coarse.len() { self.last_t[c] = sides[c].t }
        self.touched.fill(false);
        if self.p.sparse { for g in self.fallen_ground(w) { tag[g] = true } }
        // Buffer, then the hysteresis.
        let bf = self.p.buffer;
        let mut dil = vec![false; nbk];
        for b in 0..nbk {
            if !tag[b] { continue }
            let k = self.gkey(b);
            for dz in -bf..=bf { for dy in -bf..=bf { for dx in -bf..=bf {
                if let Some(s) = self.in_box([k[0] + dx, k[1] + dy, k[2] + dz]) { dil[s] = true }
            }}}
        }
        for b in 0..nbk { if dil[b] { self.age[b] = 0 } else { self.age[b] = self.age[b].saturating_add(1) } }
        (0..nbk).map(|b| pinned[b] || self.age[b] < self.p.keep.max(1)).collect()
    }

    /// Regrid now (at a coarse step's end).
    pub fn regrid(&mut self, w: &mut World) {
        assert_eq!(self.sub, 0, "a regrid falls between coarse steps");
        let want_fine = match &self.p.fixed { Some(f) => { let f = f.clone(); let _ = self.wanted(w); f } None => self.wanted(w) };
        let want_coarse: Vec<bool> = want_fine.iter().map(|&f| !f).collect();
        self.set_coarse(w, &want_coarse);
    }

    /// Makes exactly the bricks in `want` coarse (those that may be): new
    /// coarse bricks fold into their coarse cells (already their sums), new
    /// refined ones are prolonged from the coarse level.
    pub fn set_coarse(&mut self, w: &mut World, want: &[bool]) {
        assert_eq!(self.sub, 0, "the levels change between coarse steps");
        // Never coarse within reach of a fire (decision 10.2), whatever is asked.
        let near = self.near_fire(w);
        let n = self.box_bricks();
        let want: Vec<bool> = (0..n).map(|b| want[b] && !near[b] && (self.is_coarse[b] || self.may_coarsen(w, b))).collect();
        if want == self.is_coarse { return }
        self.regrids_changed += 1;
        let refine: Vec<usize> = self.order(n).into_iter().filter(|&b| self.is_coarse[b] && !want[b]).collect();
        // New coarse bricks' cells: the exact sums of their children.
        self.restrict_cells(w, false);
        // Prolong reads only the coarse level, so the order doesn't matter.
        let sides = self.sides(w);
        if self.p.sparse {
            // New coarse bricks' kept solids, then the pool: refined bricks
            // and the ring around them.
            for b in 0..n { if want[b] && !self.is_coarse[b] { self.note_geo(w, b) } }
            self.repool(w, &want);
        }
        for b in refine { self.prolong_brick(w, b, &sides) }
        self.is_coarse = want;
        self.find_edges(w);
        self.set_skip(w);
    }

    /// Refines brick `b`: its kept solids, with its coarse cells' gas and
    /// gas energy prolonged into them.
    fn prolong_brick(&self, w: &mut World, b: usize, sides: &[CSide]) {
        let k = self.gkey(b);
        let (ox, oy, oz) = (k[0] as usize * B, k[1] as usize * B, k[2] as usize * B);
        let full_room = CELL_VOLUME_ML * KIDS as i64;
        let vap = Gas::Vapour as usize;
        let latent = |m: i64| (Mass(m) * LATENT_HEAT_VAPOUR).0;
        let subs = w.subs.clone();
        for k in 0..CPB * CPB * CPB {
            let c3 = [ox / R + k % CPB, oy / R + k / CPB % CPB, oz / R + k / (CPB * CPB)];
            let c = self.cidx(c3[0], c3[1], c3[2]);
            let kids = self.kids(w, c);
            let rooms: [i64; KIDS] = core::array::from_fn(|j| w.cells[kids[j]].gas_volume_ml(&subs));
            let gc = [c3[0] * R, c3[1] * R, c3[2] * R];
            // The value of each field: gases, then the gas's sensible heat
            // (its whole energy in the unphysical case of less than its
            // vapour's latent heat, shared flat).
            let sensible = |f: &Fields| f[ENERGY] - latent(f[vap]);
            let raw = sensible(&self.coarse[c]) < 0;
            let value = |c: usize, f: usize| if f < GASES { self.coarse[c][f] } else { sensible(&self.coarse[c]) };
            let flat = raw || sides[c].room != full_room || rooms.iter().any(|&r| r != CELL_VOLUME_ML);
            let mut out = [[0i64; KIDS]; NF];
            for f in 0..NF {
                let p = if raw && f == ENERGY { self.coarse[c][ENERGY] } else { value(c, f) };
                out[f] = if flat { share_by_room(p, &rooms, gc, f) } else {
                    let mut nb = [(None, None); 3];
                    for a in 0..3 {
                        let get = |dir: i64| {
                            let mut q = [c3[0] as i64, c3[1] as i64, c3[2] as i64];
                            q[a] += dir;
                            if !q.iter().zip(self.nc).all(|(&v, m)| v >= 0 && (v as usize) < m) { return None }
                            let nn = self.cidx(q[0] as usize, q[1] as usize, q[2] as usize);
                            (sides[nn].room == full_room && (f < GASES || sensible(&self.coarse[nn]) >= 0)).then(|| value(nn, f))
                        };
                        nb[a] = (get(-1), get(1));
                    }
                    prolong(p, nb, gc, f, Remainder::Fair)
                };
            }
            for j in 0..KIDS {
                let i = kids[j];
                let mut cell = w.cells[i];
                for g in 0..GASES { cell.gas[g] = Mass(out[g][j]) }
                cell.energy = Energy(if raw { out[ENERGY][j] } else { out[ENERGY][j] + latent(out[vap][j]) });
                w.cells[i] = cell;
                w.next[i] = cell;
            }
            debug_assert!((0..GASES).all(|f| out[f].iter().sum::<i64>() == self.coarse[c][f]));
        }
    }

    // ───────────────────────────────────────────── books, hash, checks

    /// The totals with the coarse level: a coarse brick's gas and gas energy
    /// are its coarse cells' (old, plus the register mid-step), not its ghosts'.
    pub fn adjust_totals(&self, w: &World, t: &mut Totals) {
        // A sparse pool's coarse bricks without cells: their kept solids.
        for kept in w.kept.values() { kept.each(|c, n| t.add_n(c, &w.subs, n)) }
        if !self.any_coarse() { return }
        for b in 0..w.bricks() {
            if !self.is_coarse[self.g_of(w, b)] { continue }
            for c in &w.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS] {
                t.thermal -= c.energy.0 as i128;
                for k in 0..GASES { t.gas_mass[k] -= c.gas[k].0 as i128; t.chemical -= (c.gas[k] * GAS_CHEMICAL[k]).0 as i128 }
            }
        }
        for (c, f) in self.coarse.iter().enumerate() {
            if self.covered(c) { continue }
            let r = if self.p.reflux { self.register[c] } else { [0; NF] };
            t.thermal += (f[ENERGY] + r[ENERGY]) as i128;
            for k in 0..GASES {
                t.gas_mass[k] += (f[k] + r[k]) as i128;
                t.chemical += (Mass(f[k] + r[k]) * GAS_CHEMICAL[k]).0 as i128;
            }
        }
    }

    /// The first uncovered coarse cell holding a negative amount (now, with
    /// the register so far), or the first found after any coarse step.
    pub fn first_impossible(&self) -> Option<usize> {
        if let Some((_, c)) = self.first_negative { return Some(c) }
        (0..self.coarse.len()).find(|&c| !self.covered(c) && (0..NF).any(|f| self.coarse[c][f] + self.register[c][f] < 0))
    }

    /// A hash of the level state (folded into `Sim::hash` while any brick is coarse).
    pub fn hash(&self) -> u64 {
        let mut h = Hasher::new(self.steps ^ self.sub << 56);
        for (b, &c) in self.is_coarse.iter().enumerate() { if c { h.u64(b as u64) } }
        for a in &self.age { h.u64(*a as u64) }
        for c in 0..self.coarse.len() {
            if self.covered(c) { continue }
            for f in 0..NF { h.u64(self.coarse[c][f] as u64); h.u64(self.register[c][f] as u64); h.u64(self.dc[c][f] as u64) }
            for k in 0..GASES { h.u64(self.pulled[c][k] as u64) }
        }
        for t in &self.last_t { h.u64(*t as u64) }
        for v in &self.flow.vel { for a in v { h.u64(*a as u64) } }
        for v in &self.flow.pressure { h.u64(*v as u64) }
        // A sparse pool's window (a whole box's is the whole box: no change).
        let whole = [[0; 3], [self.nb[0] as i32 - 1, self.nb[1] as i32 - 1, self.nb[2] as i32 - 1]];
        if self.p.sparse && self.windows != [whole] { h.u64(self.windows.len() as u64); for k in self.windows.iter().flatten().flatten() { h.u64(*k as u64) } }
        h.finish()
    }

    // ───────────────────────────────────────────── checkpoints

    /// The level state as bytes (appended to a checkpoint).
    pub fn export(&self, out: &mut Vec<u8>) {
        let mut put = |v: i64| out.extend_from_slice(&v.to_le_bytes());
        let p = &self.p;
        put(p.reflux as i64); put(p.regrid_every as i64); put(p.keep as i64); put(p.buffer as i64);
        for v in [p.tags.t_spread, p.tags.soot_spread, p.tags.fuel_gas, p.tags.rise, p.tags.hot_solid.0] { put(v) }
        match &p.fixed { None => put(-1), Some(f) => { put(f.len() as i64); for &v in f { put(v as i64) } } }
        match p.order { Order::Canonical => { put(0); put(0) } Order::Reverse => { put(1); put(0) } Order::Shuffled(s) => { put(2); put(s as i64) } }
        put(self.sub as i64); put(self.steps as i64);
        for &c in &self.is_coarse { put(c as i64) }
        for &a in &self.age { put(a as i64) }
        for &t in &self.touched { put(t as i64) }
        for c in 0..self.coarse.len() {
            for f in 0..NF { put(self.coarse[c][f]); put(self.register[c][f]); put(self.dc[c][f]) }
            for k in 0..GASES { put(self.pulled[c][k]) }
            put(self.last_t[c]);
        }
        let t = &self.edge_tally;
        put(t.energy_in); for v in t.gas_in { put(v) } put(t.radiation_in); put(t.radiation_out);
        for v in &self.flow.vel { for a in v { put(*a as i64) } }
        for v in &self.flow.pressure { put(*v) }
        put(self.flow.wind[0]); put(self.flow.wind[1]);
        // The sparse pool: its ring, window and coarse cells' kept solids.
        if self.p.sparse {
            put(1); put(self.p.ring as i64);
            put(self.windows.len() as i64);
            for k in self.windows.iter().flatten().flatten() { put(*k as i64) }
            for g in &self.geo { put(g.room); put(g.permeable as i64); put(g.drag); put(g.fuel as i64) }
        }
    }

    /// The level state from `export`'s bytes, over the world it was saved with.
    pub fn import(bytes: &[u8], w: &mut World) -> Levels { Levels::import_with(bytes, w, false) }

    /// [`Levels::import`], of a sparse pool's levels when `sparse`.
    pub fn import_with(bytes: &[u8], w: &mut World, sparse: bool) -> Levels {
        let mut at = 0usize;
        let mut get = || { let v = i64::from_le_bytes(bytes[at..at + 8].try_into().unwrap()); at += 8; v };
        let reflux = get() != 0;
        let regrid_every = get() as u64;
        let keep = get() as u32;
        let buffer = get() as i32;
        let tags = Tags { t_spread: get(), soot_spread: get(), fuel_gas: get(), rise: get(), hot_solid: Temperature(get()) };
        let fixed = match get() { -1 => None, n => Some((0..n).map(|_| get() != 0).collect()) };
        let order = match (get(), get()) { (0, _) => Order::Canonical, (1, _) => Order::Reverse, (_, s) => Order::Shuffled(s as u64) };
        let p = Params { reflux, regrid_every, keep, buffer, tags, fixed, order, sparse: false, ring: 1 };
        let bricks = w.bx * w.by * w.bz;
        let mut lv = if w.index.full { Levels::new(w, p, &vec![false; bricks]) } else { Levels::blank(w, p) };
        lv.sub = get() as u64;
        lv.steps = get() as u64;
        for b in 0..bricks { lv.is_coarse[b] = get() != 0 }
        for b in 0..bricks { lv.age[b] = get() as u32 }
        for b in 0..bricks { lv.touched[b] = get() != 0 }
        for c in 0..lv.coarse.len() {
            for f in 0..NF { lv.coarse[c][f] = get(); lv.register[c][f] = get(); lv.dc[c][f] = get() }
            for k in 0..GASES { lv.pulled[c][k] = get() }
            lv.last_t[c] = get();
        }
        lv.edge_tally.energy_in = get();
        for k in 0..GASES { lv.edge_tally.gas_in[k] = get() }
        lv.edge_tally.radiation_in = get();
        lv.edge_tally.radiation_out = get();
        for v in lv.flow.vel.iter_mut() { for a in v.iter_mut() { *a = get() as i32 } }
        for v in lv.flow.pressure.iter_mut() { *v = get() }
        lv.flow.wind = [get(), get()];
        if sparse {
            assert_eq!(get(), 1, "a sparse pool's level state");
            lv.p.sparse = true;
            lv.p.ring = get() as i32;
            let n = get() as usize;
            lv.windows = (0..n).map(|_| { let mut win = [[0i32; 3]; 2]; for k in win.iter_mut().flatten() { *k = get() as i32 } win }).collect();
            lv.geo = (0..lv.coarse.len()).map(|_| Geo { room: get(), permeable: get() != 0, drag: get(), fuel: get() != 0 }).collect();
        }
        // Derived: the edge, and (mid-step) the ghosts as the world holds them.
        lv.find_edges(w);
        lv.coarse_list = (0..w.bricks()).filter(|&b| lv.is_coarse[lv.g_of(w, b)]).collect();
        lv.saved = lv.coarse_list.iter().flat_map(|&b| w.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS].to_vec()).collect();
        // A skipped brick's `next` holds its cells.
        for &b in &lv.coarse_list { let r = b * BRICK_CELLS..(b + 1) * BRICK_CELLS; let (c, n) = (&w.cells, &mut w.next); n[r.clone()].copy_from_slice(&c[r]) }
        lv.set_skip(w);
        lv
    }
}

// ───────────────────────────────────────────── the sparse pool

/// # Sparse pool (`Params::sparse`)
///
/// The world's 10 cm cells cover only the refined bricks and the ring of
/// coarse bricks around them (every brick within one, the 26 neighbours):
/// the ring holds the ghosts the fine phases read across the level edge,
/// exactly as in a whole box. Every other coarse brick has no slot; the
/// world keeps its kept solids ([`crate::world::Kept`]: one cell for a
/// uniform brick, else the most common cell and the ones that differ),
/// and the coarse level its gas. Slots are rebuilt in key order at each
/// regrid that changes the levels ([`World::repool`]). A coarse cell's gas
/// room, openness, drag and solid fuel are noted when its brick goes coarse
/// (its kept solids don't change while it is coarse).
///
/// Phases that work brick by brick (diffusion, carrying, the reaction,
/// flame reach) run over the pool; a ring cell's face to a brick without
/// cells is closed (no refined cell reads that far).
///
/// The fine flow, radiation and the structure check need a box: they run
/// over **windows**, one per cluster of resident bricks (bricks joined
/// through their 26 neighbours; clusters within a brick of each other
/// share one), each the smallest box of bricks holding its cluster. So two
/// fires far apart cost what each costs alone, not the ground between them.
/// Coarse bricks inside a window without cells take part as their ghosts
/// (kept solids, with the coarse gas spread by gas room). A window's box is
/// kept between ticks and refreshed from the pool (derived state).
/// Beyond a window:
/// - its fine flow takes the coarse flow as its boundary: the coarse
///   velocity across the window's faces, and open air at zero pressure
///   (the box's own sides, floor and top as always, where the window
///   reaches them). Turbulence is numbered by place in the box;
/// - radiation sees what it sees beyond the box: still air at the ambient
///   temperature, sky and sun (a trade: coarse matter outside the windows
///   neither shades nor shines);
/// - the structure check sees the window's sides as the box's; coarse
///   bricks inside it are fixed anchors (`structure::settle_with`).
///
/// Falling pieces move in the box's own coordinates on the pool (so the
/// windows may move while they fall); the bricks around and below them are
/// refined at every coarse step's end, so they land in 10 cm cells.
///
/// **Quiet ground.** Bonded cells may go coarse when they are rigid ground
/// ([`Levels::rigid_ground`]): rock, soil or ore standing on ground and
/// under nothing heavier than loose grass, with no decay store. It carries
/// only its own weight, which can't change while coarse (whatever would
/// load it refines it first), so the structure check holds it fixed. A
/// bond from a refined cell into the ring that breaks is kept in the ring's
/// kept solid, and that brick refines at the next regrid. The regrid's
/// temperature and soot spreads count only open gas (cells and coarse
/// cells at least a quarter gas room): the few millilitres of gas in rock's
/// pores follow the rock, and their temperature wanders by tens of kelvin.
///
/// Checkpoints carry the resident keys and cells, the kept solids, the
/// windows and each window's flow and light.
///
/// What radiation should do instead (rad.rs, not changed here): run over
/// the pool's slots, with every column's sky and sun entering at the box's
/// top whatever is resident, and coarse cells taking part as volumes of
/// 40 cm (absorbing and emitting by their kept solids and gas), so nothing
/// depends on where the window falls.
impl Levels {
    /// Refines the bricks within one of a falling piece's cells, and every
    /// brick below them down to the floor (at a coarse step's end).
    fn refine_held(&mut self, w: &mut World) {
        if self.hold.is_empty() && self.refine_soon.is_empty() { return }
        let n = self.box_bricks();
        let mut fine = vec![false; n];
        for g in self.refine_soon.drain(..) { fine[g] = true }
        for p in &self.hold {
            let k = p.map(|v| (v / B) as i32);
            for dz in -1..=1 { for dy in -1..=1 { for dx in -1..=1 {
                for z in 0..=(k[2] + dz) { if let Some(g) = self.in_box([k[0] + dx, k[1] + dy, z]) { fine[g] = true } }
            }}}
        }
        if !(0..n).any(|g| fine[g] && self.is_coarse[g]) { return }
        let want: Vec<bool> = (0..n).map(|g| self.is_coarse[g] && !fine[g]).collect();
        self.set_coarse(w, &want);
    }

    /// Notes the kept solids of brick `g`'s coarse cells (it is resident).
    fn note_geo(&mut self, w: &World, g: usize) {
        let k = self.gkey(g);
        for j in 0..CPB * CPB * CPB {
            let c = self.cidx(k[0] as usize * CPB + j % CPB, k[1] as usize * CPB + j / CPB % CPB, k[2] as usize * CPB + j / (CPB * CPB));
            self.geo[c] = self.geo_of(w, c);
        }
    }

    /// Makes the pool the bricks refined in `coarse`'s complement and the
    /// ring around them; bricks leaving it keep only their kept solids, and
    /// bricks joining it get theirs back (their gas is written as ghosts at
    /// the next coarse step, or prolonged if they are being refined).
    fn repool(&mut self, w: &mut World, coarse: &[bool]) {
        let n = self.box_bricks();
        let mut res = vec![false; n];
        for g in 0..n {
            if coarse[g] { continue }
            let k = self.gkey(g);
            let r = self.p.ring.max(1);
            for dz in -r..=r { for dy in -r..=r { for dx in -r..=r {
                if let Some(h) = self.in_box([k[0] + dx, k[1] + dy, k[2] + dz]) { res[h] = true }
            }}}
        }
        for s in 0..w.bricks() {
            let k = w.index.keys[s];
            if !res[self.gidx(k)] {
                let kept = crate::world::Kept::of(&w.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS]);
                w.kept.insert(k, kept);
            }
        }
        let keys: Vec<[i32; 3]> = (0..n).filter(|&g| res[g]).map(|g| self.gkey(g)).collect();
        if keys == w.index.keys { return }
        let mut kept = core::mem::take(&mut w.kept);
        w.repool(keys, |_, k| kept.remove(&k).expect("a coarse brick without cells has kept solids").expand());
        w.kept = kept;
    }

    /// Turns a whole box into the sparse pool (at `Sim::enable_levels`).
    pub fn sparsify(&mut self, w: &mut World) {
        assert!(self.p.sparse);
        let coarse = self.is_coarse.clone();
        self.repool(w, &coarse);
        self.find_edges(w);
        self.set_skip(w);
    }

    /// A ghost cell of a coarse brick: its kept solid, with the coarse
    /// cell's gas and gas energy shared by gas room (as at a coarse step's start).
    pub fn ghost_cell(&self, w: &World, x: usize, y: usize, z: usize) -> Cell {
        let mut cell = crate::world::kept_of(w.get(x, y, z));
        let c = self.coarse_of(x, y, z);
        let room = cell.gas_volume_ml(&w.subs) as i128;
        let total = self.geo[c].room as i128;
        for k in 0..GASES { cell.gas[k] = Mass(if total > 0 { (self.coarse[c][k] as i128 * room / total) as i64 } else { 0 }) }
        cell.energy = Energy(if total > 0 { (self.coarse[c][ENERGY] as i128 * room / total) as i64 } else { 0 });
        cell
    }

    /// The cell at (x, y, z) as the window sees it: a resident cell (a
    /// coarse brick's is its ghost), or a ghost made from kept solids.
    #[inline]
    pub fn window_cell(&self, w: &World, x: usize, y: usize, z: usize) -> Cell {
        match w.try_idx(x, y, z) { Some(i) => w.cells[i], None => self.ghost_cell(w, x, y, z) }
    }

    /// The windows the pool's bricks need: the bounding boxes of its
    /// clusters (bricks joined through any of their 26 neighbours), merged
    /// while two lie within a brick of each other, in key order.
    pub fn clusters(&self, w: &World) -> Vec<[[i32; 3]; 2]> {
        let n = w.bricks();
        let mut seen = vec![false; n];
        let mut boxes: Vec<[[i32; 3]; 2]> = Vec::new();
        for s0 in 0..n {
            if seen[s0] { continue }
            seen[s0] = true;
            let mut stack = vec![s0];
            let (mut lo, mut hi) = (w.index.keys[s0], w.index.keys[s0]);
            while let Some(s) = stack.pop() {
                let k = w.index.keys[s];
                for a in 0..3 { lo[a] = lo[a].min(k[a]); hi[a] = hi[a].max(k[a]) }
                for &m in &w.index.neighbours[s] { if m != crate::world::NO_SLOT && !seen[m as usize] { seen[m as usize] = true; stack.push(m as usize) } }
            }
            boxes.push([lo, hi]);
        }
        // Merge boxes that overlap or lie within a brick of each other.
        let near = |a: &[[i32; 3]; 2], b: &[[i32; 3]; 2]| (0..3).all(|k| a[0][k] - 1 <= b[1][k] + 1 && b[0][k] - 1 <= a[1][k] + 1);
        'merge: loop {
            for i in 0..boxes.len() { for j in i + 1..boxes.len() {
                if near(&boxes[i], &boxes[j]) {
                    let b = boxes.remove(j);
                    for k in 0..3 { boxes[i][0][k] = boxes[i][0][k].min(b[0][k]); boxes[i][1][k] = boxes[i][1][k].max(b[1][k]) }
                    continue 'merge;
                }
            }}
            break;
        }
        boxes.sort_by_key(|b| (b[0][2], b[0][1], b[0][0], b[1][2], b[1][1], b[1][0]));
        boxes
    }

    /// Brings the windows up to the pool: each window's fine flow keeps
    /// the velocity and pressure of whichever old window held its blocks
    /// (the coarse flow's velocity and zero pressure elsewhere), and its
    /// light if it covers the same box (else the light starts afresh). The
    /// first window's flow and light are `flow` and `light`; the others'
    /// flows ride in its edge, and their lights in `lights`. Returns
    /// whether anything changed.
    pub fn update_window(&mut self, w: &World, flow: &mut crate::flow::Flow, light: &mut crate::rad::Light, lights: &mut Vec<crate::rad::Light>, bodies_in_flight: bool) -> bool {
        let _ = bodies_in_flight; // pieces fall in the box's own coordinates
        let wins = self.clusters(w);
        if flow.edge.is_some() && wins == self.windows { return false }
        let fr = crate::flow::FR;
        let (wind, wind_mean) = (flow.wind, flow.wind_mean);
        let mut first = core::mem::replace(flow, crate::flow::Flow { cx: 0, cy: 0, cz: 0, vel: Vec::new(), wind, wind_mean, pressure: Vec::new(), edge: None });
        let mut olds: Vec<crate::flow::Flow> = first.edge.as_mut().map(|e| core::mem::take(&mut e.others)).unwrap_or_default();
        olds.insert(0, first);
        let old_wins = if olds[0].edge.is_some() { self.windows.clone() } else { Vec::new() };
        let mut old_lights: Vec<Option<crate::rad::Light>> = core::iter::once(core::mem::replace(light, crate::rad::Light::new(0))).chain(lights.drain(..)).map(Some).collect();
        let bands = old_lights[0].as_ref().map_or(false, |l| l.record_bands);
        let mut flows = Vec::new();
        let mut new_lights = Vec::new();
        for win in &wins {
            let [lo, hi] = *win;
            let dims: [usize; 3] = core::array::from_fn(|a| ((hi[a] - lo[a] + 1).max(0) as usize) * B);
            let origin: [i64; 3] = core::array::from_fn(|a| lo[a] as i64 * B as i64);
            let domain = [lo[0] == 0, hi[0] as usize == self.nb[0] - 1, lo[1] == 0, hi[1] as usize == self.nb[1] - 1, lo[2] == 0, hi[2] as usize == self.nb[2] - 1];
            let (cx, cy, cz) = (dims[0] / fr, dims[1] / fr, dims[2] / fr);
            let edge = crate::flow::FlowEdge { origin, domain, coarse: self.flow.clone(), others: Vec::new() };
            let mut vel = vec![[0i32; 3]; cx * cy * cz];
            let mut pressure = vec![0i64; cx * cy * cz];
            for z in 0..cz { for y in 0..cy { for x in 0..cx {
                let i = (z * cy + y) * cx + x;
                let gb = [origin[0] / fr as i64 + x as i64, origin[1] / fr as i64 + y as i64, origin[2] / fr as i64 + z as i64];
                // The old flow holding this block (a whole box's flow, or a window's).
                let from = olds.iter().find_map(|o| {
                    let oo = o.edge.as_ref().map_or([0i64; 3], |e| e.origin);
                    let ob = [gb[0] - oo[0] / fr as i64, gb[1] - oo[1] / fr as i64, gb[2] - oo[2] / fr as i64];
                    let on = [o.cx as i64, o.cy as i64, o.cz as i64];
                    ((0..3).all(|a| ob[a] >= 0 && ob[a] < on[a]) && o.vel.len() == o.cx * o.cy * o.cz).then(|| { let j = ((ob[2] as usize * o.cy) + ob[1] as usize) * o.cx + ob[0] as usize; (o.vel[j], o.pressure[j]) })
                });
                match from {
                    Some((v, p)) => { vel[i] = v; pressure[i] = p }
                    None => for a in 0..3 {
                        let mut c = [gb[0] * fr as i64, gb[1] * fr as i64, gb[2] * fr as i64];
                        c[a] += fr as i64 - 1;
                        vel[i][a] = edge.cell_face(c[0], c[1], c[2], a) as i32;
                    },
                }
            }}}
            flows.push(crate::flow::Flow { cx, cy, cz, vel, wind, wind_mean, pressure, edge: Some(Box::new(edge)) });
            let kept = old_wins.iter().position(|o| o == win).and_then(|j| old_lights.get_mut(j).and_then(|l| l.take()));
            new_lights.push(kept.unwrap_or_else(|| { let mut l = crate::rad::Light::new(dims[0] * dims[1] * dims[2]); l.record_bands = bands; l }));
        }
        if flows.is_empty() {
            let edge = crate::flow::FlowEdge { origin: [0; 3], domain: [true; 6], coarse: self.flow.clone(), others: Vec::new() };
            flows.push(crate::flow::Flow { cx: 0, cy: 0, cz: 0, vel: Vec::new(), wind, wind_mean, pressure: Vec::new(), edge: Some(Box::new(edge)) });
            new_lights.push(crate::rad::Light::new(0));
        }
        let mut it = flows.into_iter();
        *flow = it.next().unwrap();
        flow.edge.as_mut().unwrap().others = it.collect();
        let mut lit = new_lights.into_iter();
        *light = lit.next().unwrap();
        *lights = lit.collect();
        self.windows = wins;
        true
    }

    /// Brings window `i`'s box up to date in `cache` (kept between ticks):
    /// the pool's bricks copied in, and the ghosts of coarse bricks without
    /// cells, worked out again only when a coarse step or a regrid changed
    /// them (and the box allocated again only when the window moved).
    pub fn refresh_window(&self, w: &World, i: usize, cache: &mut Option<WindowBox>) {
        let key = (self.windows[i], self.steps, self.regrids_changed);
        let [lo, _] = self.windows[i];
        let key_of = |ww: &World, s: usize| { let lk = ww.index.keys[s]; [lk[0] + lo[0], lk[1] + lo[1], lk[2] + lo[2]] };
        match cache {
            Some(c) if c.key == key => {
                let ww = &mut c.world;
                ww.tick = w.tick;
                ww.tallies.iter_mut().for_each(|t| *t = Tally::default());
                for s in 0..ww.bricks() {
                    let out = &mut ww.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS];
                    match w.index.slot(key_of_k(lo, ww_key(&c.keys, s))) {
                        Some(ws) => out.copy_from_slice(&w.cells[ws * BRICK_CELLS..(ws + 1) * BRICK_CELLS]),
                        None => out.copy_from_slice(&c.saved[c.at[s]..c.at[s] + BRICK_CELLS]),
                    }
                }
            }
            _ => {
                let same_box = cache.as_ref().is_some_and(|c| c.key.0 == key.0);
                let mut ww = if same_box { let mut c = cache.take().unwrap(); c.world.tick = w.tick; c.world.tallies.iter_mut().for_each(|t| *t = Tally::default()); c.world } else { self.window_world(w, i) };
                let mut saved = Vec::new();
                let mut at = vec![usize::MAX; ww.bricks()];
                for s in 0..ww.bricks() {
                    let k = key_of(&ww, s);
                    let out = &mut ww.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS];
                    match w.index.slot(k) {
                        Some(ws) => out.copy_from_slice(&w.cells[ws * BRICK_CELLS..(ws + 1) * BRICK_CELLS]),
                        None => {
                            for (l, o) in out.iter_mut().enumerate() {
                                let (lx, ly, lz) = World::local_xyz(l);
                                *o = self.ghost_cell(w, k[0] as usize * B + lx, k[1] as usize * B + ly, k[2] as usize * B + lz);
                            }
                            at[s] = saved.len();
                            saved.extend_from_slice(out);
                        }
                    }
                }
                let keys = ww.index.keys.clone();
                *cache = Some(WindowBox { world: ww, keys, at, saved, key });
            }
        }
    }

    /// A coarse cell's background: the gas its children's kept solids hold
    /// as fresh air at the ambient temperature (what it holds when nothing
    /// has happened there).
    pub fn background(&self, w: &World, c: usize) -> Fields {
        let c3 = self.cxyz(c);
        let mut f = [0i64; NF];
        for k in 0..KIDS {
            let g = kid_xyz(c3, k);
            let mut cell = crate::world::kept_of(w.get(g[0], g[1], g[2]));
            let vol = cell.gas_volume_ml(&w.subs);
            for j in 0..GASES { cell.gas[j] = Mass(FRESH_AIR[j].0 * vol / CELL_VOLUME_ML) }
            cell.energy = cell.gas_capacity() * w.ambient + cell.latent();
            for j in 0..GASES { f[j] += cell.gas[j].0 }
            f[ENERGY] += cell.energy.0;
        }
        f
    }

    /// The first window, if the pool holds any brick.
    pub fn window_opt(&self) -> Option<[[i32; 3]; 2]> { self.windows.first().copied() }

    /// Window `i` as a box of its own (its cells: the pool's, and ghosts
    /// for coarse bricks without cells), for radiation and the structure check.
    pub fn window_world(&self, w: &World, i: usize) -> World {
        let [lo, hi] = self.windows[i];
        let d: [usize; 3] = core::array::from_fn(|a| (hi[a] - lo[a] + 1) as usize);
        let mut ww = World::new(d[0] * B, d[1] * B, d[2] * B, w.seed, w.ambient);
        ww.tick = w.tick;
        for s in 0..ww.bricks() {
            let lk = ww.index.keys[s];
            let k = [lk[0] + lo[0], lk[1] + lo[1], lk[2] + lo[2]];
            let out = &mut ww.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS];
            match w.index.slot(k) {
                Some(ws) => out.copy_from_slice(&w.cells[ws * BRICK_CELLS..(ws + 1) * BRICK_CELLS]),
                None => for (l, o) in out.iter_mut().enumerate() {
                    let (lx, ly, lz) = World::local_xyz(l);
                    *o = self.ghost_cell(w, k[0] as usize * B + lx, k[1] as usize * B + ly, k[2] as usize * B + lz);
                },
            }
        }
        ww.next.copy_from_slice(&ww.cells);
        ww
    }

    /// Takes back what radiation, structure and bodies did in the window:
    /// refined bricks' cells as they are; whatever changed a coarse
    /// brick's cells goes to its coarse cells' registers (energy only:
    /// radiation moves no mass, and coarse bricks hold no bonds).
    pub fn window_back(&mut self, w: &mut World, wb: &WindowBox, i: usize) {
        let ww = &wb.world;
        let [lo, _] = self.windows[i];
        for s in 0..ww.bricks() {
            let lk = ww.index.keys[s];
            let k = [lk[0] + lo[0], lk[1] + lo[1], lk[2] + lo[2]];
            let g = self.gidx(k);
            let now = &ww.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS];
            let ws = w.index.slot(k);
            if !self.is_coarse[g] {
                let ws = ws.expect("a refined brick is resident");
                w.cells[ws * BRICK_CELLS..(ws + 1) * BRICK_CELLS].copy_from_slice(now);
                continue;
            }
            for (l, c) in now.iter().enumerate() {
                let (lx, ly, lz) = World::local_xyz(l);
                let (x, y, z) = (k[0] as usize * B + lx, k[1] as usize * B + ly, k[2] as usize * B + lz);
                let was = match ws { Some(ws) => w.cells[ws * BRICK_CELLS + l], None => wb.saved[wb.at[s] + l] };
                assert_eq!((c.gas, c.water, c.solid, c.substance), (was.gas, was.water, was.solid, was.substance), "the window changed matter in a coarse brick");
                if c.bonds != was.bonds {
                    // A bond from a refined cell into the ring's rigid ground broke:
                    // the kept solid keeps the change, and the brick is refined next.
                    let ws = ws.expect("only the ring touches refined cells");
                    w.cells[ws * BRICK_CELLS + l].bonds = c.bonds;
                    w.next[ws * BRICK_CELLS + l].bonds = c.bonds;
                    self.touched[g] = true;
                }
                let d = (c.thermal().0 + c.nuclear.0) - (was.thermal().0 + was.nuclear.0);
                if d != 0 { let cc = self.coarse_of(x, y, z); self.register[cc][ENERGY] += d }
            }
        }
    }

    /// Bytes the level state holds (for memory reports): the coarse level's arrays.
    pub fn bytes(&self) -> usize {
        let n = self.coarse.len();
        n * (3 * core::mem::size_of::<Fields>() + core::mem::size_of::<[i64; GASES]>() + 8 + core::mem::size_of::<Geo>() + 4 + 1)
            + self.flow.vel.len() * 12 + self.flow.pressure.len() * 8 + self.is_coarse.len() * 6
    }
}

/// A window's box, kept between ticks (derived: not in the hash or a
/// checkpoint; rebuilt from the pool whenever it is missing or stale).
pub struct WindowBox {
    pub world: World,
    keys: Vec<[i32; 3]>,
    /// Per brick of the box: where its ghost cells start in `saved` (a
    /// coarse brick without cells), else `usize::MAX`.
    at: Vec<usize>,
    saved: Vec<Cell>,
    key: ([[i32; 3]; 2], u64, u64),
}

#[inline]
fn ww_key(keys: &[[i32; 3]], s: usize) -> [i32; 3] { keys[s] }
#[inline]
fn key_of_k(lo: [i32; 3], lk: [i32; 3]) -> [i32; 3] { [lk[0] + lo[0], lk[1] + lo[1], lk[2] + lo[2]] }

fn is_ground(c: &Cell) -> bool { c.substance == STONE || c.substance == SOIL || c.substance == ORE }

/// The cell under (x, y, z) is ground bonded to it.
fn bonded_ground_below(w: &World, x: usize, y: usize, z: usize) -> bool {
    let b = w.get(x, y, z - 1);
    is_ground(b) && b.bonds & crate::cell::BOND_Z != 0
}

/// Nothing heavier than loose grass rests on (x, y, z).
fn loose_above(w: &World, x: usize, y: usize, z: usize) -> bool {
    if z + 1 >= w.nz { return true }
    let a = w.get(x, y, z + 1);
    a.substance == NONE || is_ground(a) || (a.substance == GRASS && a.bonds == 0)
}

/// Whether (x, y, z) is bonded to any neighbour (its own bits are its + faces').
fn has_bond(w: &World, x: usize, y: usize, z: usize) -> bool {
    use crate::cell::{BOND_X, BOND_Y, BOND_Z};
    w.get(x, y, z).bonds != 0
        || (x > 0 && w.get(x - 1, y, z).bonds & BOND_X != 0)
        || (y > 0 && w.get(x, y - 1, z).bonds & BOND_Y != 0)
        || (z > 0 && w.get(x, y, z - 1).bonds & BOND_Z != 0)
}
