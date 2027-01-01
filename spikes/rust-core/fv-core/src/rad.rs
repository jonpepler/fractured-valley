//! Radiation: one system for heat, light and ionising radiation.
//!
//! Energy leaves matter as **packets**, each a fixed amount of energy in one
//! band: infrared, red, green, blue, or ionising (Monte Carlo radiative
//! transfer; Lucy 1999). A packet travels in a straight line, cell by cell,
//! and is absorbed, reflected or scattered by what it meets, by each
//! material's own coefficients for that band; or it leaves the box and is
//! counted as escaped. Every packet ends up somewhere within the tick, so
//! what was emitted equals what was absorbed plus what escaped, exactly.
//!
//! Sources:
//! - **hot matter** radiates its excess over the surroundings
//!   (εσ(T⁴ − T_ambient⁴)), split between bands by Planck's law: a warm wall
//!   gives almost only infrared, a fire's soot glows red to yellow, the sun
//!   is white. Soot is not grey: it absorbs as κ_λ ∝ λ^−0.83, and by
//!   Kirchhoff's law emits by the same κ_λ, so its light leans further
//!   toward the visible than a grey body's, and smoke stops visible light
//!   more readily than heat. Brightness is energy the source gives up;
//! - **radioactive matter** turns decay energy into heat where it is, and its
//!   penetrating share into ionising packets that pass through air and are
//!   stopped by dense matter;
//! - **the sky**: sunlight and skylight enter at the top of the box (counted
//!   as coming in).
//!
//! The visible light arriving at each cell is kept, per band, as the light
//! the renderer draws. A scene at night is lit only by what the simulation
//! itself emitted.

use crate::cell::Cell;
use crate::rng::{hash, Stream};
use crate::substance::*;
use crate::tables::{k_index, tables};
use crate::units::*;
use crate::world::{Tally, World, B, BRICK_CELLS, TICK};
use core::sync::atomic::{AtomicI64, Ordering::Relaxed};
use std::sync::OnceLock;

pub const IR: usize = 0;
pub const RED: usize = 1;
pub const GREEN: usize = 2;
pub const BLUE: usize = 3;
pub const IONISING: usize = 4;

/// Smallest infrared packet, µJ (1.5 J in a 10 cm cell; scaled with the
/// cell's volume, so it stays the same share of what a cell holds). Hot
/// cells send many; warm cells send one now and then.
pub const QUANTUM: i64 = 1_500 * CELL_VOLUME_ML;
/// The most one infrared packet may cool the open water, or the grass, leaves
/// or twigs, that sends it by, mK: the packet shrinks below [`QUANTUM`] when
/// there is little of them, so a thin film or a light scrap doesn't lose its
/// heat in lumps that read as whole degrees. And the most one packet may warm
/// a light solid by before it gives a share instead of all ([`share_met`]).
pub const QUANTUM_STEP_MK: i64 = 500;
/// The energy (µJ) that warms a store of heat capacity `cap` (nJ/K) by
/// [`QUANTUM_STEP_MK`], and at least the smallest packet.
#[inline]
pub fn step_energy(cap: i64) -> i64 { (cap / (1_000_000 / QUANTUM_STEP_MK)).max(VISIBLE_QUANTUM) }
/// The heat capacity (nJ/K) of what light warms first in a cell's solid: its
/// surface layer, or all of it where it has none.
#[inline]
fn lit_capacity(c: &Cell, subs: &[Substance]) -> i64 { let k = c.skin_capacity(subs).0; if k > 0 { k } else { c.solid_capacity(subs).0 } }
/// Whether a packet of `energy` is too big to land whole in the see-through
/// solid of cell `c`: 1.5 J warms 49 mg of grass by 15 K (bug 85).
#[inline]
pub fn too_big(c: &Cell, subs: &[Substance], energy: i64) -> bool { energy > VISIBLE_QUANTUM && c.has_solid() && energy > step_energy(lit_capacity(c, subs)) }
/// What becomes of a packet too big for a cell's light solid, as shares of
/// 2³²: (taken, scattered, other). It interacts with chance `prob`; of that
/// `k_solid` of `k` is with the solid, which scatters `albedo` of it and
/// absorbs the rest: `taken`, given up for certain. The rest of the packet
/// then scatters off the solid with chance scattered / (2³² − taken), meets
/// the cell's soot or drops with other / (2³² − taken), and else passes.
/// Every store gets on average what a packet landing whole gives it.
#[inline]
pub fn share_met(prob: u64, k: i64, k_solid: i64, albedo: u64) -> (u64, u64, u64) {
    let solid = div_i128(prob as i128 * k_solid as i128, k as i128) as i64;
    let scattered = Fraction(albedo).of(solid);
    ((solid - scattered) as u64, scattered as u64, prob - solid as u64)
}
/// Smallest visible-light packet, µJ (0.5 mJ in a 10 cm cell).
pub const VISIBLE_QUANTUM: i64 = CELL_VOLUME_ML / 2;
/// Most packets one cell sends per tick (larger packets beyond this).
pub const MAX_PER_CELL: i64 = 48;
pub const MAX_STEPS: usize = 200;
pub const MAX_BOUNCES: u8 = 4;
pub(crate) const ONE: i64 = 1 << 16;
/// One cell in positions (Q16), for the sim.
pub const ONE_Q16: i64 = ONE;

/// Light from the sky, per tick.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Sky {
    /// Direct sunlight on a surface facing the sun, W/m².
    pub sun_w_m2: i64,
    /// Direction the sunlight travels (Q16 unit vector).
    pub sun_dir: [i64; 3],
    /// Diffuse skylight on a flat surface, W/m².
    pub sky_w_m2: i64,
    /// Direct moonlight on a surface facing the moon, µW/m² (0: no moon).
    pub moon_uw_m2: i64,
    /// Direction the moonlight travels (Q16 unit vector).
    pub moon_dir: [i64; 3],
    /// A clear sky sends down the heat radiation of a sky much colder than
    /// the air ([`sky_temperature`]); an overcast one, of cloud at about
    /// the air's temperature.
    pub clear: bool,
}

fn unit_q16(d: [f64; 3]) -> [i64; 3] {
    let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    d.map(|v| (v / n * ONE as f64) as i64)
}

impl Sky {
    /// A clear night with no moon: only the sky's heat radiation.
    pub const NIGHT: Sky = Sky { sun_w_m2: 0, sun_dir: [0, 0, -ONE], sky_w_m2: 0, moon_uw_m2: 0, moon_dir: [0, 0, -ONE], clear: true };
    /// A clear late afternoon: sun ~35° up, from the south-west.
    pub fn afternoon() -> Sky {
        Sky { sun_w_m2: 700, sun_dir: unit_q16([0.47, 0.58, -0.66]), sky_w_m2: 90, ..Sky::NIGHT }
    }
    /// A clear night under a full moon ~50° up. The full moon is about
    /// 14 magnitudes (×4×10⁵) fainter than the sun (apparent magnitudes
    /// −12.7 and −26.7), so ~3.4 mW/m² above the air, ~2.4 mW/m² through
    /// it, near the measured full moon of about 0.25 lux (e.g. Kyba et al.
    /// 2017, Sci. Rep. 7, 6765). Of that 2.4 mW/m², 59% goes to the infrared
    /// band, so the visible bands give about 0.14 lux on flat ground and 0.18
    /// facing the moon (WO28, fv-render/README.md). Moonlight is sunlight
    /// reflected by the moon, slightly redder (see [`MOON_REFLECTANCE`]).
    pub fn moon() -> Sky {
        Sky { moon_uw_m2: 2_400, moon_dir: unit_q16([-0.45, -0.35, -0.77]), ..Sky::NIGHT }
    }
}

/// Sunlight and skylight on open level ground, W/m²: the direct beam times
/// the cosine of the sun's zenith angle, plus the diffuse skylight (global
/// horizontal irradiance). Moonlight is too faint to count (µW/m²). In
/// integers, so the same on any CPU or GPU. What opens living leaves'
/// stomata (`chem::stomatal_um_s`): one figure for the whole world, from
/// the sky alone, shade not counted.
pub fn daylight_w_m2(sky: &Sky) -> i64 {
    sky.sun_w_m2.max(0) * (-sky.sun_dir[2]).max(0) / ONE + sky.sky_w_m2.max(0)
}

/// The moon's reflectance per band [infrared, red, green, blue], in
/// thousandths: it rises with wavelength, ~0.08 at 450 nm, ~0.10 at 550 nm,
/// ~0.12 at 650 nm and more in the near infrared (ROLO lunar model, Kieffer
/// & Stone 2005, Astron. J. 129, 2887). Only the ratios matter here: they
/// turn sunlight's colour into moonlight's.
pub const MOON_REFLECTANCE: [i64; 4] = [160, 120, 100, 80];

/// The sky's effective temperature for heat radiation, for air at
/// `air`: a clear sky radiates like a black body at T_sky = 0.0552·T^1.5
/// (Swinbank 1963, Q. J. R. Meteorol. Soc. 89, 339; T in kelvin), about
/// 18 K below the air at 15 °C; cloud radiates at about the air's
/// temperature.
pub fn sky_temperature(sky: &Sky, air: Temperature) -> Temperature {
    if !sky.clear { return air }
    // Integer only: in mK, 0.0552·T^1.5 = 552·t·√(1000·t) / 10⁷, with the
    // root in 16.16 fixed point, rounded to the nearest mK.
    let t = air.0.clamp(0, 4_000_000);
    let q = crate::tables::isqrt(((1_000 * t) as u64) << 32) as i128;
    let d = 10_000_000i128 << 16;
    Temperature(((552 * t as i128 * q + d / 2) / d) as i64)
}

/// The sky's effective temperature under part cloud: `cloud` is the share of
/// the sky covered, in thousandths (0 clear, 1000 overcast). Cloud and clear
/// sky are blended by their heat, not their temperatures: the sky's
/// emissivity is ε = n + (1 − n)·ε_clear (Crawford & Duchon 1999, J. Appl.
/// Meteorol. 38, 474, a linear relation in the clear-sky share, as read in
/// Herrero & Polo 2012, Hydrol. Earth Syst. Sci. 16, 3139, §3.2.2; they took
/// the share from sunlight, so by day), with ε_clear = (T_sky/T)⁴ from
/// [`sky_temperature`]'s clear sky, and T_eff = T·ε^¼. Clear gives
/// `sky_temperature`'s clear value, overcast the air.
pub fn sky_temperature_cloud(air: Temperature, cloud: i64) -> Temperature {
    let n = cloud.clamp(0, 1000) as i128;
    let t = air.0.clamp(0, 4_000_000) as i128;
    if t == 0 { return Temperature(0) }
    if n == 1000 { return Temperature(t as i64) }
    let clear = Sky { sun_w_m2: 0, sun_dir: [0, 0, 0], sky_w_m2: 0, moon_uw_m2: 0, moon_dir: [0, 0, 0], clear: true };
    let tc = sky_temperature(&clear, Temperature(t as i64)).0 as i128;
    if n == 0 { return Temperature(tc as i64) }
    // Integer only, in millionths: ε_clear = (tc/t)⁴, ε, then ε^¼ by two
    // exact square roots.
    const M: i128 = 1_000_000;
    let r = tc * M / t;
    let e_clear = r * r / M * r / M * r / M;
    let e = (n * M + (1000 - n) * e_clear) / 1000;
    let q = crate::tables::isqrt(crate::tables::isqrt((e * M) as u64) * M as u64) as i128;
    Temperature(((t * q + M / 2) / M) as i64)
}

#[derive(Clone, Copy, Debug)]
struct Packet {
    pos: [i64; 3],
    dir: [i64; 3],
    energy: i64,
    band: u8,
    bounces: u8,
    /// Temperature of the spectrum it was emitted with, in kelvin: soot's
    /// infrared κ depends on where in the infrared the light lies.
    kelvin: u16,
    stream: Stream,
}

/// Per-cell results of a tick's radiation, kept between ticks for the renderer.
pub struct Light {
    /// Visible light arriving at each cell this tick, µJ, per band [red, green, blue].
    pub incident: Vec<[i64; 3]>,
    /// Energy each cell emitted this tick (for the renderer's glow), µJ, per band [red, green, blue].
    pub glow: Vec<[i64; 3]>,
    /// Ionising energy absorbed by each cell this tick (dose), µJ.
    pub dose: Vec<i64>,
    /// View only, kept when [`Light::record_bands`] is set: what each cell
    /// absorbed this tick, µJ, per band group [infrared, visible] (its
    /// solid and gas together, after what it reflected). Never read by the
    /// simulation.
    pub absorbed: Vec<[i64; 2]>,
    /// Tally [`Light::absorbed`] (off by default: it costs a little per packet).
    pub record_bands: bool,
    /// The steady sources' share of `absorbed`, per part as last traced
    /// (view only).
    pub(crate) steady_bands: [Vec<[i64; 2]>; STEADY_PARTS],
    /// Working space for the field method, kept between ticks.
    pub(crate) field: Option<Box<crate::field::Scratch>>,
    /// The light from steady sources, a part traced each tick and all
    /// parts deposited every tick (packet method; see [`STEADY_EVERY`]).
    /// Part of the state.
    pub steady: Option<Box<Steady>>,
    /// What cells of the full box a sparse world doesn't hold (clear air)
    /// absorbed this tick, µJ to their gas, by dense index (in no order):
    /// light that stopped there at the step cap. The window gives it to the
    /// coarse cell holding it (`Levels::window_back`). Empty in a full box.
    pub implicit: Vec<(u32, i64)>,
    /// Asked for (Some) by the sim for a detailed window: this tick's own
    /// light (not the steady sources') that left the box by a side or its
    /// floor, for the valley to walk on ([`walk_outside`]), in packet order.
    /// It is still booked as gone in the window's tally; the valley books
    /// back what it absorbs.
    pub hand_back: Option<Vec<HandBack>>,
    /// With [`Light::hand_back`]: the window's own infrared that left by a
    /// side or the floor this tick, booked as gone (µJ).
    pub ir_out_sides: i64,
    /// The land seen outward from each side cell ([`Horizon`]): derived
    /// from the box and its generator, never saved.
    pub horizon: Horizon,
    /// The tick `horizon` was fixed for before sleeping pieces' cells stood in
    /// the grid ([`fix_horizon`]): the land beyond the sides is worked out
    /// from the grid's own cells, not a log lying at its edge. Not saved.
    pub horizon_fixed: Option<u64>,
}

/// Sunlight, moonlight, skylight, the sky's heat and the surroundings' heat
/// through the box's sides change over minutes, not ticks. So each of them
/// is traced once every this many ticks, and what it deposits then is
/// deposited again, unchanged, on each tick until it is next traced. The
/// sources are split into this many parts by where they enter the box
/// ([`steady_part`]: 2×2 tiles on every face of the box), and on tick t
/// only part t % STEADY_EVERY is traced afresh, replacing that part's
/// last result: every tick does about the same work, and every tick
/// deposits the sum of the parts' latest results, one tick's worth of
/// every steady source. Every tick books exactly what it deposits (what
/// came in is what was absorbed plus what left), so the books stay exact.
/// When there is no cache yet (or the world changed size) every part is
/// traced on that tick. What it costs: their light follows changes in the
/// world (a leaf burning away) up to 0.15 s late.
pub const STEADY_EVERY: u64 = 4;
/// The parts the steady sources are split into (one traced each tick).
pub const STEADY_PARTS: usize = STEADY_EVERY as usize;

/// Which part of the steady sources the cell at (x, y, z) belongs to (its
/// surroundings, its sky column if it is on top, its sunward sides): on
/// each face of the box the four parts tile it in 2×2 squares.
#[inline]
pub fn steady_part(x: usize, y: usize, z: usize) -> usize { ((x & 1) | (y & 1) << 1) ^ (3 * (z & 1)) }

/// A steady random source's energy for one tick, as [`STEADY_EVERY`]
/// packets (the rest in the last): traced together and deposited on each
/// tick until traced again, they make the same total as one packet a tick
/// would.
pub fn split_steady(e: i64) -> [i64; STEADY_EVERY as usize] {
    let n = STEADY_EVERY as i64;
    core::array::from_fn(|k| if k as i64 == n - 1 { e - e / n * (n - 1) } else { e / n })
}

/// What one part of the steady sources deposits each tick, as it was last
/// traced. Sparse: a part reaches only cells at surfaces lit from outside
/// (about 3–7 % of the cells in the test scenes), so it keeps just those,
/// 44 bytes each, instead of 40 bytes for every cell.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct SteadyPart {
    /// The cells it deposits in, ascending; a cell where every one of the
    /// five is 0 is left out.
    pub cells: Vec<u32>,
    /// Per such cell, µJ: into its surface (or solid), into its gas, and the
    /// visible light (red, green, blue) that reached it.
    pub deposits: Vec<[i64; 5]>,
    /// Per brick, µJ: what came in through the box's edge, what went out.
    pub edge: Vec<(i64, i64)>,
}

impl SteadyPart {
    /// Deposits nothing (its edge: `bricks` zeros).
    pub fn empty(bricks: usize) -> SteadyPart { SteadyPart { cells: Vec::new(), deposits: Vec::new(), edge: vec![(0, 0); bricks] } }
    /// From each of `n` cells' deposits (cells with nothing are left out).
    pub fn gather(n: usize, f: impl Fn(usize) -> [i64; 5], edge: Vec<(i64, i64)>) -> SteadyPart {
        let mut p = SteadyPart { cells: Vec::new(), deposits: Vec::new(), edge };
        for i in 0..n {
            let d = f(i);
            if d != [0; 5] { p.cells.push(i as u32); p.deposits.push(d) }
        }
        p
    }
    /// As [`SteadyPart::gather`], on the thread pool when `par` (the same
    /// result: cells stay in order).
    pub fn gather_par(n: usize, par: bool, f: impl Fn(usize) -> [i64; 5] + Sync, edge: Vec<(i64, i64)>) -> SteadyPart {
        #[cfg(feature = "parallel")]
        if par && n >= PAR_MIN_CELLS {
            use rayon::prelude::*;
            let (cells, deposits) = (0..n).into_par_iter().with_min_len(BRICK_CELLS).filter_map(|i| { let d = f(i); (d != [0; 5]).then_some((i as u32, d)) }).unzip();
            return SteadyPart { cells, deposits, edge };
        }
        let _ = par;
        SteadyPart::gather(n, f, edge)
    }
    /// The cells it deposits in and what: (cell, [to_solid, to_gas, light ×3]), in cell order.
    pub fn iter(&self) -> impl Iterator<Item = (usize, [i64; 5])> + '_ { self.cells.iter().zip(&self.deposits).map(|(&i, &d)| (i as usize, d)) }
    /// What it deposits in cell `i`.
    pub fn get(&self, i: usize) -> [i64; 5] { self.cells.binary_search(&(i as u32)).map_or([0; 5], |k| self.deposits[k]) }
}

/// What the steady sources deposit each tick: the sum of the parts (see
/// [`STEADY_EVERY`]).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Steady {
    /// Cells it was made for.
    pub n: usize,
    /// The tick each part was last traced on.
    pub traced: [u64; STEADY_PARTS],
    pub parts: [SteadyPart; STEADY_PARTS],
}

impl Steady {
    /// Cells it was made for.
    pub fn cells(&self) -> usize { self.n }
    /// A cache for `n` cells and `bricks` bricks that deposits nothing, each part traced on `tick`.
    pub fn empty(n: usize, bricks: usize, tick: u64) -> Steady { Steady { n, traced: [tick; STEADY_PARTS], parts: core::array::from_fn(|_| SteadyPart::empty(bricks)) } }
    /// What all the parts deposit in cell `i`: (to_solid, to_gas, light).
    pub fn cell(&self, i: usize) -> (i64, i64, [i64; 3]) {
        let mut out = (0, 0, [0; 3]);
        for p in &self.parts {
            let d = p.get(i);
            out.0 += d[0];
            out.1 += d[1];
            for b in 0..3 { out.2[b] += d[2 + b] }
        }
        out
    }
    /// What came in and went out at brick `b`'s edge, all parts together.
    pub fn edge(&self, b: usize) -> (i64, i64) { self.parts.iter().fold((0, 0), |a, p| (a.0 + p.edge[b].0, a.1 + p.edge[b].1)) }
}

impl Light {
    pub fn new(n: usize) -> Light { Light { incident: vec![[0; 3]; n], glow: vec![[0; 3]; n], dose: vec![0; n], absorbed: Vec::new(), record_bands: false, steady_bands: Default::default(), field: None, steady: None, implicit: Vec::new(), hand_back: None, ir_out_sides: 0, horizon: Horizon::default(), horizon_fixed: None } }
}

/// How radiation travels. Both keep the same books and give the same kind
/// of [`Light`]; they differ in how light gets from where it is emitted to
/// where it lands.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Radiation {
    /// Monte Carlo packets (this file).
    #[cfg_attr(not(feature = "field-light"), default)]
    Packets,
    /// A field of radiant energy in fixed directions (discrete ordinates,
    /// [`crate::field`]).
    #[cfg_attr(feature = "field-light", default)]
    Field,
}

/// One tick of radiation, by the chosen method.
/// Runs `f`, a radiation of `w`, with `w.radiate_as`'s cells in the grid in
/// place of its own (bug 88: sleeping pieces' cells), and leaves them
/// settled in `radiate_as` and the grid's own cells as they were, their
/// flames spent (a flame is zero between ticks). For a radiation done
/// elsewhere that falls back to the CPU's.
pub fn with_stand_ins(w: &mut World, f: impl FnOnce(&mut World)) {
    if w.radiate_as.is_empty() { return f(w) }
    let stand = core::mem::take(&mut w.radiate_as);
    let own: Vec<Cell> = stand.iter().map(|&(i, c)| core::mem::replace(&mut w.cells[i], c)).collect();
    w.wake_for_radiation(stand.iter().map(|&(i, _)| i));
    f(w);
    w.radiate_as = stand.into_iter().zip(own).map(|((i, _), o)| (i, core::mem::replace(&mut w.cells[i], Cell { flame: Energy::ZERO, ..o }))).collect();
}

pub fn radiate_by(mode: Radiation, w: &mut World, sky: &Sky, light: &mut Light) {
    match mode {
        Radiation::Packets => radiate(w, sky, light),
        // (Its windows hold every brick: nothing stops outside them.)
        Radiation::Field => { light.implicit.clear(); refresh_horizon(w, light); crate::field::radiate(w, sky, light) }
    }
}

struct Trig { cos: Vec<i64>, sin: Vec<i64> }
fn trig() -> &'static Trig {
    static T: OnceLock<Trig> = OnceLock::new();
    T.get_or_init(|| {
        let n = 1024;
        let a = |i: usize| 2.0 * core::f64::consts::PI * i as f64 / n as f64;
        Trig {
            cos: (0..n).map(|i| (libm::cos(a(i)) * ONE as f64).round() as i64).collect(),
            sin: (0..n).map(|i| (libm::sin(a(i)) * ONE as f64).round() as i64).collect(),
        }
    })
}

/// The direction table (1024 angles, Q16): cos and sin, as the packets
/// draw them (for the GPU's copy).
pub fn trig_q16() -> (&'static [i64], &'static [i64]) { let t = trig(); (&t.cos, &t.sin) }

/// 1 − e^(−τ) for τ = i/256, i < 4096, out of 2³².
pub fn absorb_table() -> &'static Vec<u64> {
    static T: OnceLock<Vec<u64>> = OnceLock::new();
    T.get_or_init(|| (0..4096).map(|i| Fraction::from_f64(-libm::expm1(-(i as f64) / 256.0)).0).collect())
}

/// `n / d`, integer division (no float in a tick; it used to guess with a
/// float quotient and correct it, which gave the same integer).
#[inline]
fn quotient(n: i64, d: i64) -> i64 {
    n / d
}

#[inline]
fn isqrt(v: u64) -> u64 {
    if v == 0 { return 0 }
    // Integer only (no float in a tick): Newton from a power of two at or
    // above the root, which falls monotonically to ⌊√v⌋.
    let mut x = 1u64 << ((64 - v.leading_zeros() + 1) / 2);
    loop {
        let y = (x + v / x) / 2;
        if y >= x { return x }
        x = y;
    }
}

fn isotropic(s: &mut Stream) -> [i64; 3] {
    let z = (s.below(2 * ONE as u64 + 1) as i64) - ONE;
    let r = isqrt(((ONE * ONE - z * z).max(0)) as u64) as i64;
    let a = s.below(1024) as usize;
    let t = trig();
    [r * t.cos[a] / ONE, r * t.sin[a] / ONE, z]
}

/// Cosine-weighted direction leaving a face whose outward normal is `sign` along `axis`.
fn lambert(s: &mut Stream, axis: usize, sign: i64) -> [i64; 3] {
    let u = s.below(ONE as u64) as i64;
    let r = isqrt((u * ONE) as u64) as i64;
    let n = isqrt(((ONE - u) * ONE) as u64) as i64;
    let a = s.below(1024) as usize;
    let t = trig();
    let (p, q) = (r * t.cos[a] / ONE, r * t.sin[a] / ONE);
    let mut d = [0i64; 3];
    d[axis] = n.max(1) * sign;
    d[(axis + 1) % 3] = p;
    d[(axis + 2) % 3] = q;
    d
}

/// How many of a cell's six faces look onto something light passes through.
pub(crate) fn exposed(w: &World, x: usize, y: usize, z: usize) -> i64 {
    let mut n = 0;
    for axis in 0..3 { for dir in [-1i64, 1] {
        let mut p = [x as i64, y as i64, z as i64];
        p[axis] += dir;
        if !w.inside(p[0], p[1], p[2]) { n += i64::from(!(axis == 2 && dir < 0)); continue }
        if !w.get(p[0] as usize, p[1] as usize, p[2] as usize).opaque(&w.subs) { n += 1 }
    }}
    n
}

/// How much of a band a material reflects or scatters (the rest it
/// absorbs). Infrared follows the material's emissivity, so by Kirchhoff's
/// law it emits exactly as well as it absorbs: matter that soaked up more
/// heat radiation than it could give off would heat without limit.
pub fn band_albedo(s: &Substance, band: usize) -> u64 {
    if band == IR { return Fraction::ONE.0 - s.optics.emissivity.0 }
    s.optics.albedo[band].0
}

/// Albedo of water drops: they scatter light almost entirely and absorb
/// about 60 % of infrared.
pub fn drop_albedo(band: usize) -> u64 { if band == IR { Fraction::ONE.0 * 2 / 5 } else { Fraction::ONE.0 * 99 / 100 } }

/// One part of a cell that radiates: its area (in cell faces, Q16), its
/// temperature, its albedo per band, and which store it draws from.
/// `most`: the most it may send this tick (µJ): half the heat its store holds
/// above the surroundings. A thin hot layer radiating for a whole tick at its
/// starting temperature could otherwise send more than it has.
/// `water`: open water, sending up from its surface (1) or down from its
/// bottom into its bed (−1); 0 for everything else. `cap`: the heat capacity
/// (nJ/K) that limits its infrared packets (open water's, and that of grass,
/// leaves and twigs), or `i64::MAX`.
#[derive(Copy, Clone)]
pub(crate) struct Emitter { pub area_q16: i128, pub t: Temperature, pub albedo: [u64; 4], pub from_gas: bool, pub most: i64, pub soot: bool, pub water: i8, pub cap: i64 }

/// How open water treats a band: what it reflects of what it meets (the
/// rest it absorbs). Infrared by its emissivity; visible light it barely
/// scatters, and so neither does it glow (Kirchhoff).
pub fn water_albedo(band: usize) -> u64 { if band == IR { Fraction::ONE.0 - WATER_EMISSIVITY.0 } else { 0 } }

/// Absorption of open water, Q16 per metre of water, per band.
pub fn water_kappa(band: usize) -> i64 { WATER_KAPPA_MILLI_PER_M[band] * ONE / 1_000 }

/// Optical depth (Q16) of the open water lying in a cell's bottom, along a
/// ray that starts at height `z0` in the cell (Q16 of its height), rises
/// `dz` and runs `len` (both Q16 cell lengths): only the part of the path
/// below the water's surface passes through water.
pub(crate) fn water_tau(c: &Cell, band: usize, z0: i64, dz: i64, len: i64) -> i64 {
    let h = c.water_depth_q16();
    if h == 0 || band >= 4 { return 0 }
    let (lo, hi) = (z0.min(z0 + dz), z0.max(z0 + dz));
    if lo >= h { return 0 }
    let in_water = if hi <= h { len as i128 } else { div_i128(len as i128 * (h - lo) as i128, (hi - lo).max(1) as i128) };
    div_i128(div_i128(water_kappa(band) as i128 * in_water, ONE as i128) * CELL_MM as i128, 1_000).min(i64::MAX as i128 / 2) as i64
}

/// The height `z0` (Q16 of the cell) a packet heading along `dz` starts from.
/// One off the bed below starts a unit up; in a film one or two units deep
/// (15 to 46 mg in a 10 cm cell) that is its whole depth, and the film met
/// none of its bed's heat and froze (bug 71). It starts from the bed.
#[inline]
pub fn from_bed(z0: i64, dz: i64) -> i64 { if z0 == 1 && dz > 0 { 0 } else { z0 } }

/// Whether a packet starting at `z0` along `dz` is leaving the open water that
/// sent it: down from its bottom, or up from the top of a full cell. (From the
/// top of any less it starts above the surface.)
#[inline]
pub fn leaves_water(z0: i64, dz: i64) -> bool { if dz < 0 { z0 == 0 } else { z0 >= ONE - 1 } }

impl Emitter {
    /// How its emission splits between bands: soot's own spectrum, or grey.
    pub fn shares(&self) -> [u64; 4] { if self.soot { soot_shares(self.t) } else { grey_shares(self.t) } }
    /// What it sends this tick (µJ) before its albedo: σT⁴ over its area
    /// (all of it: what comes back from its surroundings, the sky included,
    /// arrives as radiation too), and for soot times κ_P(T)/κ_ref, its
    /// Planck-mean κ against the 1 per metre per mg/L its area is counted
    /// in, so the sum over bands is 4V∫κ_λB_λ dλ.
    pub fn energy(&self, _ambient: Temperature) -> i64 {
        let full = tables().sigma_t4[k_index(self.t.0)] as i128;
        if full <= 0 { return 0 }
        // Blackbody power over this area (µW): µW/m² × faces × face area.
        let mut power = div_i128(div_i128(full * self.area_q16, ONE as i128) * FACE_MM2 as i128, 1_000_000);
        if self.soot { power = power * soot_planck_mean(self.t) as i128 >> 32 }
        (Power(power as i64) * TICK).0.min(self.most)
    }
}

/// Soot's Planck-mean κ at `t` against κ_ref = 1 per metre per mg/L, out of 2³².
pub(crate) fn soot_planck_mean(t: Temperature) -> u64 { tables().soot_emission[k_index(t.0)].iter().sum() }

/// Soot's κ in band `band` for light from a source at `kelvin`, Q16 per
/// metre per µg of soot per mL (= mg/L). See [`crate::tables::SOOT_C`].
#[inline]
pub(crate) fn soot_kappa(band: usize, kelvin: usize) -> i64 {
    let t = tables();
    if band == IR { t.soot_kappa_ir[kelvin.min(crate::tables::MAX_K)] } else { t.soot_kappa_vis[band - 1] }
}

/// Kelvin of a temperature, as packets carry it.
#[inline]
fn kelvin(t: Temperature) -> u16 { k_index(t.0) as u16 }
/// The sun's surface, for sunlight and skylight.
pub const SUN_K: u16 = 5_778;

/// Planck's split between bands for a grey body at `t`.
pub(crate) fn grey_shares(t: Temperature) -> [u64; 4] { tables().bands[k_index(t.0)] }
/// The split for glowing soot at `t` (see [`crate::tables::Tables::soot_bands`]).
pub(crate) fn soot_shares(t: Temperature) -> [u64; 4] { tables().soot_bands[k_index(t.0)] }

/// A cell's emitters (at most four), held inline: no allocation per cell.
#[derive(Copy, Clone, Default)]
pub(crate) struct Emitters { n: usize, list: [Option<Emitter>; 4] }
impl Emitters {
    fn push(&mut self, e: Emitter) { self.list[self.n] = Some(e); self.n += 1 }
}
impl IntoIterator for Emitters {
    type Item = Emitter;
    type IntoIter = core::iter::Flatten<core::array::IntoIter<Option<Emitter>, 4>>;
    fn into_iter(self) -> Self::IntoIter { self.list.into_iter().flatten() }
}

/// The radiating parts of a cell. A surface radiates from its exposed
/// faces; airy matter radiates from 4κV (the same κ light is stopped by):
/// blades (σ·share/4 per metre), soot (counted at κ_ref = 1 per metre per
/// mg/L, its Planck mean at 1 400 K; [`Emitter::energy`] scales it to its
/// own temperature) and water drops
/// (0.15 per metre per mg/L). Soot and drops are capped at a black cube's
/// six faces; blades aren't (dense moss emits as much as it absorbs).
pub(crate) fn emitters(c: &Cell, subs: &[Substance], faces: i64, ambient: Temperature) -> Emitters {
    let s = &subs[c.substance as usize];
    // What the surface store and the gas hold above the surroundings, halved
    // (the gas's shared between soot and drops).
    let surface_cap = HeatCapacity(lit_capacity(c, subs));
    let surface_store = if c.skin_capacity(subs).0 > 0 { c.skin } else { c.solid_energy };
    let _ = ambient;
    let solid_most = (surface_store.0 / 2).max(0);
    // Never below 0: gas below 0 K is an impossible state (`World::impossible`).
    debug_assert!(c.energy >= c.latent(), "gas below 0 K: energy {} µJ, latent {} µJ", c.energy.0, c.latent().0);
    let gas_most = ((c.energy - c.latent()).0 / 4).max(0);
    let one = Fraction::ONE.0 as i128;
    let solid_albedo = [0, 1, 2, 3].map(|b| band_albedo(s, b));
    if c.opaque(subs) {
        let mut out = Emitters::default();
        out.push(Emitter { area_q16: faces as i128 * ONE as i128, t: c.surface_temperature(subs), albedo: solid_albedo, from_gas: false, most: solid_most, soot: false, water: 0, cap: i64::MAX });
        return out;
    }
    let cap = 6 * ONE as i128;
    let share = c.solid_share(subs).0 as i128;
    let mut out = Emitters::default();
    if c.open_water() {
        // Open water radiates from its surface (the cell's floor area, one
        // face) and, as any layer does, from its bottom into the bed it lies
        // on, which radiates back into it: the two nearly cancel at the same
        // temperature, and contact carries the rest. It emits only what its
        // depth would absorb (Kirchhoff, with the Lambert mean path of twice
        // the depth): a film microns thin is nearly transparent to infrared,
        // and emitting a whole face's worth froze it (bug 71). τ ≥ 16 is
        // opaque, so deep water emits exactly as it did.
        let albedo = [0, 1, 2, 3].map(water_albedo);
        let t = c.surface_temperature(subs);
        let d = c.water_depth_q16();
        let tau2 = water_tau(c, IR, 0, d, d).saturating_mul(2);
        let caught = if tau2 >> 8 >= 4096 { ONE as i128 } else { (ONE as i128 * absorb_table()[(tau2 >> 8) as usize] as i128) >> 32 };
        out.push(Emitter { area_q16: caught, t, albedo, from_gas: false, most: solid_most / 2, soot: false, water: 1, cap: surface_cap.0 });
        out.push(Emitter { area_q16: caught, t, albedo, from_gas: false, most: solid_most / 2, soot: false, water: -1, cap: surface_cap.0 });
    } else if c.has_solid() {
        // 4κV = σ·share·L³ = σ·share·L faces (L in m: 0.1 at 10 cm). Not
        // capped at a black cube's six: emission starts throughout the cell
        // and the walk takes back what doesn't get out, so what leaves is
        // never more than its faces' worth; the full 4κV is what balances
        // the κ it absorbs with (`band_kappa`, uncapped). Capped, a cell
        // thicker than six faces (moss at 60, dense grass) took in more than
        // it gave and warmed itself (WO25, 24 Dec).
        out.push(Emitter { area_q16: div_i128(div_i128(s.surface_per_volume as i128 * share, one) * ONE as i128 * CELL_MM as i128, 1_000), t: c.surface_temperature(subs), albedo: solid_albedo, from_gas: false, most: solid_most, soot: false, water: 0, cap: surface_cap.0 });
    }
    let tg = c.gas_temperature();
    // Soot: 4κV = 4 × (1 per m per mg/L) × mg/V × V = 0.004 m² per mg,
    // whatever the cell: 0.4 faces of 0.01 m² per mg = µg/2500 at 10 cm.
    let soot = div_i128(c.gas[Gas::Soot as usize].0 as i128 * ONE as i128, 2_500 * FACE_MM2 as i128 / 10_000);
    if soot > 0 { out.push(Emitter { area_q16: soot.min(cap), t: tg, albedo: [0; 4], from_gas: true, most: gas_most, soot: true, water: 0, cap: i64::MAX }) }
    // Drops: 4 × 0.15 per m per mg/L: 0.0006 m² per mg = µg/16 667 faces at 10 cm.
    let drops = div_i128(c.gas[Gas::Droplets as usize].0 as i128 * ONE as i128, 16_667 * FACE_MM2 as i128 / 10_000);
    if drops > 0 { out.push(Emitter { area_q16: drops.min(cap), t: tg, albedo: [0, 1, 2, 3].map(drop_albedo), from_gas: true, most: gas_most, soot: false, water: 0, cap: i64::MAX }) }
    out
}

/// A cell's emission this tick. Returns (energy the solid sends, energy the
/// gas sends, the visible part per band, decay heat the solid keeps).
/// Packets go into `out`. Deterministic: the same cell, tick and seed always
/// give the same packets.
fn emit(w: &World, i: usize, x: usize, y: usize, z: usize, out: &mut Vec<Packet>) -> (i64, i64, [i64; 3], i64) {
    let c = &w.cells[i];
    let subs = &w.subs;
    let opaque = c.opaque(subs);
    let faces = if opaque { exposed(w, x, y, z) } else { 6 };
    let mut stream = Stream(hash(w.seed, w.tick, w.dense_index(x, y, z) as u64, 0x5ad));
    let mut glow = [0i64; 3];
    // Decay: heat where it happens, the penetrating share as ionising packets.
    let mut local_decay = 0;
    if c.nuclear.0 > 0 {
        let s = &subs[c.substance as usize];
        let decayed = ((c.nuclear.0 as u128 * s.decay_per_tick as u128) >> 64) as i64;
        let pen = s.penetrating.of(decayed);
        local_decay = decayed - pen;
        push_split(out, pen, IONISING as u8, &mut stream, |s| (centre(x, y, z, s), isotropic(s)));
    }
    if faces == 0 { return (0, 0, glow, local_decay) }
    let (mut from_solid, mut from_gas, mut gas_expected) = (0, 0, 0);
    for e in emitters(c, subs, faces, w.ambient) {
        let energy = e.energy(w.ambient);
        if energy <= 0 { continue }
        if e.from_gas { gas_expected += unrolled(energy, e.shares(), e.albedo) }
        let start = if e.water > 0 { Start::WaterTop(c.water_depth_q16()) } else if e.water < 0 { Start::WaterBottom } else if opaque && !e.from_gas { Start::Face } else { Start::Volume };
        let sent = send(w, x, y, z, start, energy, e.most, e.cap, e.shares(), e.albedo, kelvin(e.t), &mut stream, &mut glow, out);
        if e.from_gas { from_gas += sent } else { from_solid += sent }
    }
    // A flame's own light, set from the heat it released (see chem): its
    // radiant share, less what the gas's soot and drops send by their
    // temperature (that share is all the flame radiates), never below 0.
    // Less what they send on average, not what they sent this tick: their
    // packets go in whole quanta by chance, and a tick that rolled high
    // would have cut the flame's light to nothing and never paid it back
    // (a small flame sent 134 % of its share and flickered).
    if c.flame.0 > 0 {
        // At most the gas's heat, less what its soot and drops already sent
        // (a quarter of it at most, so never below 0 while the gas is above 0 K).
        debug_assert!(c.energy >= c.latent(), "gas below 0 K at ({x}, {y}, {z}): energy {} µJ, latent {} µJ", c.energy.0, c.latent().0);
        let flame = (c.flame.0 - gas_expected).max(0).min(((c.energy - c.latent()).0 - from_gas).max(0));
        from_gas += send(w, x, y, z, Start::Volume, flame, (c.energy - c.latent()).0.max(0) / 2, i64::MAX, soot_shares(crate::chem::FLAME_GLOW), [0; 4], kelvin(crate::chem::FLAME_GLOW), &mut stream, &mut glow, out);
    }
    (from_solid, from_gas, glow, local_decay)
}

/// Turns `energy` of emission, split between bands by `shares`, into packets, each band
/// weighted by how well the emitter emits there (`1 − albedo`); returns how
/// much was actually sent. Each band gets its own packet size: visible light is a tiny
/// share of a fire's output but it is what lights a scene, so it travels as
/// many small packets (millijoules) while infrared goes as fewer big ones.
/// Small amounts go as one packet now and then (on average exactly their
/// emission).
/// Where a source's packets set out from.
#[derive(Copy, Clone)]
enum Start {
    /// Anywhere in the cell, any direction (airy matter, flames).
    Volume,
    /// Just outside one of an opaque cell's exposed faces.
    Face,
    /// From the surface of open water this deep (Q16 of the cell), upward.
    WaterTop(i64),
    /// From the bottom of open water, downward into its bed.
    WaterBottom,
}

/// What [`send`] sends of `energy` on average, before its quanta are rolled:
/// each band's share × (1 − albedo).
fn unrolled(energy: i64, shares: [u64; 4], albedo: [u64; 4]) -> i64 {
    if energy <= 0 { return 0 }
    (0..4).map(|b| Fraction(Fraction(Fraction::ONE.0 - albedo[b]).of(Fraction(shares[b]).of(energy)) as u64).0 as i64).filter(|&e| e > 0).sum()
}

/// `budget`: the most the store can give. Below a whole packet, a band
/// sends one packet by chance (fair on average); it only takes that chance
/// when the store can afford the whole packet, so a nearly empty store can't
/// go negative.
#[allow(clippy::too_many_arguments)]
fn send(w: &World, x: usize, y: usize, z: usize, start: Start, energy: i64, budget: i64, cap: i64, shares: [u64; 4], albedo: [u64; 4], kelvin: u16, stream: &mut Stream, glow: &mut [i64; 3], out: &mut Vec<Packet>) -> i64 {
    if energy <= 0 { return 0 }
    // An infrared packet from open water or a see-through solid carries at
    // most what cools it (heat capacity `cap`, nJ/K) by QUANTUM_STEP_MK: a
    // thin film (bug 71) or a scrap of grass (bug 85) sends smaller lumps,
    // not whole quanta that read as degrees.
    let ir_quantum = QUANTUM.min(step_energy(cap));
    let mut sent_total = 0;
    for band in 0..4 {
        // Each band: the blackbody share, times how well it emits there
        // (1 − albedo, Kirchhoff).
        let e_band = Fraction(Fraction(Fraction::ONE.0 - albedo[band]).of(Fraction(shares[band]).of(energy)) as u64).0 as i64;
        if e_band <= 0 { continue }
        let quantum = if band == IR { ir_quantum } else { VISIBLE_QUANTUM };
        let (count, size, sent) = if e_band >= quantum * MAX_PER_CELL {
            (MAX_PER_CELL, e_band / MAX_PER_CELL, e_band)
        } else {
            let whole = e_band / quantum;
            let roll = stream.below(quantum as u64) < (e_band % quantum) as u64;
            let affordable = sent_total + (whole + 1) * quantum <= budget;
            let extra = i64::from(roll && affordable);
            (whole + extra, quantum, (whole + extra) * quantum)
        };
        let mut left = sent;
        for n in 0..count {
            let e = if n == count - 1 { left } else { size };
            left -= e;
            if (1..=3).contains(&band) { glow[band - 1] += e }
            let (pos, dir) = match start {
                Start::Face => face_start(w, x, y, z, stream),
                Start::Volume => (centre(x, y, z, stream), isotropic(stream)),
                Start::WaterTop(h) => {
                    let mut pos = centre(x, y, z, stream);
                    // Just above the surface (a full cell's: its last step up).
                    pos[2] = z as i64 * ONE + (h + 1).clamp(0, ONE - 1);
                    (pos, lambert(stream, 2, 1))
                }
                Start::WaterBottom => {
                    let mut pos = centre(x, y, z, stream);
                    pos[2] = z as i64 * ONE;
                    (pos, lambert(stream, 2, -1))
                }
            };
            out.push(Packet { pos, dir, energy: e, band: band as u8, bounces: 0, kelvin, stream: Stream(stream.next()) });
        }
        sent_total += sent;
    }
    sent_total
}


fn centre(x: usize, y: usize, z: usize, s: &mut Stream) -> [i64; 3] {
    [x as i64 * ONE + s.below(ONE as u64) as i64, y as i64 * ONE + s.below(ONE as u64) as i64, z as i64 * ONE + s.below(ONE as u64) as i64]
}

/// Start just outside one of an opaque cell's exposed faces, heading out.
fn face_start(w: &World, x: usize, y: usize, z: usize, s: &mut Stream) -> ([i64; 3], [i64; 3]) {
    let mut options = [(0usize, 0i64); 6];
    let mut n = 0;
    for axis in 0..3 { for dir in [-1i64, 1] {
        let mut p = [x as i64, y as i64, z as i64];
        p[axis] += dir;
        let open = if w.inside(p[0], p[1], p[2]) { !w.get(p[0] as usize, p[1] as usize, p[2] as usize).opaque(&w.subs) } else { !(axis == 2 && dir < 0) };
        if open { options[n] = (axis, dir); n += 1 }
    }}
    let (axis, dir) = options[s.below(n.max(1) as u64) as usize];
    let mut pos = centre(x, y, z, s);
    pos[axis] = if dir > 0 { (p_of(x, y, z, axis) + 1) * ONE + 1 } else { p_of(x, y, z, axis) * ONE - 1 };
    (pos, lambert(s, axis, dir))
}
fn p_of(x: usize, y: usize, z: usize, axis: usize) -> i64 { [x, y, z][axis] as i64 }

/// Split `energy` into packets of one band, from positions/directions `f` gives.
fn push_split(out: &mut Vec<Packet>, energy: i64, band: u8, s: &mut Stream, mut f: impl FnMut(&mut Stream) -> ([i64; 3], [i64; 3])) {
    if energy <= 0 { return }
    let count = (energy / QUANTUM).clamp(1, MAX_PER_CELL);
    let mut left = energy;
    for n in 0..count {
        let e = if n == count - 1 { left } else { energy / count };
        left -= e;
        let (pos, dir) = f(s);
        out.push(Packet { pos, dir, energy: e, band, bounces: 0, kelvin: 0, stream: Stream(s.next()) });
    }
}

struct Deposits { gas: Vec<AtomicI64>, solid: Vec<AtomicI64>, light: Vec<[AtomicI64; 3]>, dose: Vec<AtomicI64>, bands: Option<Vec<[AtomicI64; 2]>>, implicit: std::sync::Mutex<Vec<(u32, i64)>>,
    /// Where packets leaving by a side or the floor are handed back ([`Light::hand_back`]).
    exits: Option<std::sync::Mutex<Vec<HandBack>>>,
    /// Infrared that left by a side or the floor while `exits` is asked for.
    ir_out: AtomicI64 }

impl Deposits {
    /// `e` µJ to the gas of the full box's cell at `cell`, which a sparse
    /// world doesn't hold (clear air: what stops there stops in its gas).
    #[cold]
    fn to_implicit(&self, w: &World, cell: [i64; 3], e: i64) {
        if e != 0 { self.implicit.lock().unwrap().push((w.dense_index(cell[0] as usize, cell[1] as usize, cell[2] as usize) as u32, e)) }
    }
    /// View only: book `e` µJ absorbed in cell `i` from band `b` (see [`Light::absorbed`]).
    #[inline]
    fn band(&self, i: usize, b: usize, e: i64) {
        if let Some(bands) = &self.bands {
            if b == IR { bands[i][0].fetch_add(e, Relaxed); } else if b < IONISING { bands[i][1].fetch_add(e, Relaxed); }
        }
    }
}

/// What a packet meets in a permeable cell.
#[derive(Copy, Clone, PartialEq, Eq)]
enum Meets { Solid, Gas }

/// A cell's attenuation of a (non-ionising) band per metre, Q16, by what
/// does it: its solid's blades, its soot and its drops.
fn band_kappa(c: &Cell, subs: &[Substance], band: usize, kelvin: usize) -> (i64, i64, i64) {
    let sub = &subs[c.substance as usize];
    let share = c.solid_share(subs).0 as i64;
    let k_solid = sub.surface_per_volume * share / Fraction::ONE.0 as i64 * ONE / 4;
    let soot = c.gas[Gas::Soot as usize].0;
    let k_soot = if soot == 0 { 0 } else { soot * soot_kappa(band, kelvin) / CELL_VOLUME_ML };
    let k_drop = c.gas[Gas::Droplets as usize].0 * ONE * 15 / (100 * CELL_VOLUME_ML); // 0.15 per metre per mg/L
    (k_solid, k_soot, k_drop)
}

/// View only: a cell's attenuation of visible band `band` (1 red, 2 green,
/// 3 blue) per metre, Q16, by all it holds that light meets (its solid,
/// soot and drops), as [`band_kappa`] has them. Never read by the simulation.
pub fn visible_kappa(c: &Cell, subs: &[Substance], band: usize) -> i64 {
    let (k_solid, k_soot, k_drop) = band_kappa(c, subs, band, SUN_K as usize);
    k_solid + k_soot + k_drop
}

/// What a cell does to a band as light passes through it: attenuation per
/// metre (Q16), and if it interacts, what it met and the albedo of that.
/// `kelvin`: the temperature of the light's source (soot's infrared κ).
fn volume_optics(c: &Cell, subs: &[Substance], band: usize, kelvin: usize, s: &mut Stream) -> (i64, Meets, u64) {
    let sub = &subs[c.substance as usize];
    if band == IONISING {
        // Mass attenuation: κ = μ·ρ. (per-mille cm²/g) × (mg per L) → per metre.
        let mass = (c.solid_mass().0 + c.water.0 + c.gas_mass().0) / CELL_VOLUME_ML;
        let mu = if c.substance == NONE { 60 } else { sub.optics.ionising_cm2_per_g };
        return (mu * mass / 1_000 * ONE / 10_000, if c.has_solid() { Meets::Solid } else { Meets::Gas }, 0);
    }
    let (k_solid, k_soot, k_drop) = band_kappa(c, subs, band, kelvin);
    let total = k_solid + k_soot + k_drop;
    if total == 0 { return (0, Meets::Gas, 0) }
    // Which of them does it meet? In proportion to each one's attenuation.
    let r = s.below(total as u64) as i64;
    if r < k_solid { return (total, Meets::Solid, band_albedo(sub, band)) }
    if r < k_solid + k_soot { return (total, Meets::Gas, 0) }
    (total, Meets::Gas, drop_albedo(band))
}

/// A cell's optics, as `trace` needs them often: light passes straight
/// through it, or it stops light at its surface.
const OPTIC_CLEAR: u8 = 1;
const OPTIC_OPAQUE: u8 = 2;

/// Each cell's optics flags. A clear cell is one where [`volume_optics`]
/// finds nothing to meet in any band but ionising (no solid share, soot or
/// drops) and no open water lies: a packet crosses it without drawing a
/// random number, so `trace` can step over it without reading the cell.
///
/// And per brick, whether every cell in it is clear: light that isn't
/// ionising crosses such a brick in a straight line, meeting nothing, so a
/// walk crosses it in one step (see [`step_box`]).
struct Optics { cell: Vec<u8>, clear_brick: Vec<bool> }
fn optics(w: &World) -> Optics {
    let cell = cell_optics(w);
    let clear_brick = cell.chunks(BRICK_CELLS).map(|b| b.iter().all(|&o| o == OPTIC_CLEAR)).collect();
    Optics { cell, clear_brick }
}

/// Where cell `c` (inside the box) is held, or `None` for a cell of the
/// full box a sparse world doesn't hold: clear air at its background, which
/// a walk crosses as a clear brick and which is never opaque.
#[inline]
fn held(w: &World, c: [i64; 3]) -> Option<usize> {
    let (x, y, z) = (c[0] as usize, c[1] as usize, c[2] as usize);
    if w.index.full { Some(w.idx(x, y, z)) } else { w.try_idx(x, y, z) }
}

/// A held cell's (clear brick, clear cell) flags; both for one not held.
#[inline]
fn clear_at(optic: &Optics, i: Option<usize>) -> (bool, bool) {
    match i { Some(i) => (optic.clear_brick[i / BRICK_CELLS], optic.cell[i] & OPTIC_CLEAR != 0), None => (true, true) }
}

/// The most cells a walk crosses in one brick-wide step.
const BRICK_STEP_MOST: usize = 3 * B;

/// One step of a walk from `pos` (in `cell`) along `dir`: across the cell,
/// or, when `may_cross_brick` and the cell's brick is all clear (`clear_brick`),
/// across the whole brick. Returns the step's length (Q16 cell lengths, at
/// least 1), the axis it leaves by, and the box crossed (first and last
/// cell, inclusive). The ray is the same straight line either way; a brick
/// crossed in one step rounds its position once instead of once a cell.
fn step_box(clear_brick: bool, cell: [i64; 3], pos: [i64; 3], dir: [i64; 3], may_cross_brick: bool) -> (i64, usize, [i64; 3], [i64; 3]) {
    let (lo, hi) = if may_cross_brick && clear_brick {
        let lo = cell.map(|c| c.div_euclid(B as i64) * B as i64);
        (lo, lo.map(|c| c + B as i64 - 1))
    } else { (cell, cell) };
    // Distance to the box's exit along the ray, in Q16 cell lengths.
    let mut t_exit = i64::MAX;
    let mut exit_axis = 0;
    for a in 0..3 {
        if dir[a] == 0 { continue }
        let edge = if dir[a] > 0 { (hi[a] + 1) * ONE - pos[a] } else { pos[a] - lo[a] * ONE + 1 };
        let t = quotient(edge * ONE, dir[a].abs());
        if t < t_exit { t_exit = t; exit_axis = a }
    }
    (t_exit.max(1), exit_axis, lo, hi)
}

/// Moves `pos` by a step from `step_box` and returns the cell it enters
/// (just past the box on the exit axis, where `pos` is put on its face;
/// still in the box on the others) and how many cells that crossed.
fn step_on(pos: &mut [i64; 3], dir: [i64; 3], cell: [i64; 3], t_exit: i64, exit_axis: usize, lo: [i64; 3], hi: [i64; 3]) -> ([i64; 3], usize) {
    for a in 0..3 { pos[a] += dir[a] * t_exit / ONE }
    let mut next = if lo == hi { cell } else { core::array::from_fn(|a| pos[a].div_euclid(ONE).clamp(lo[a], hi[a])) };
    let step = if dir[exit_axis] > 0 { 1 } else { -1 };
    next[exit_axis] = if step > 0 { hi[exit_axis] + 1 } else { lo[exit_axis] - 1 };
    pos[exit_axis] = if step > 0 { next[exit_axis] * ONE } else { next[exit_axis] * ONE + ONE - 1 };
    (next, (0..3).map(|a| (next[a] - cell[a]).unsigned_abs() as usize).sum())
}

/// A packet of a detailed window's own light (flames, embers, hot surfaces)
/// that left the window's box by a side or its floor
/// ([`Light::hand_back`]): the valley walks it on to the ground it reaches
/// ([`walk_outside`]). Positions are in the window's cells (Q16) until the
/// sim moves them into the valley's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandBack { pub pos: [i64; 3], pub dir: [i64; 3], pub energy: i64, pub band: u8, pub bounces: u8, pub kelvin: u16, pub stream: u64 }

/// How a handed-back packet ended: µJ that left the valley's box (out of its
/// top or sides) and µJ still travelling at the walk's limit (counted as
/// gone, on their own line). In the sim's tick total, also the windows'
/// infrared that left by their sides or floors and isn't walked yet
/// (`infrared`, booked as gone).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WalkedOut { pub gone: i64, pub limit: i64, pub infrared: i64 }

/// The most cells a handed-back packet crosses outside its window: 25.6 m.
pub const OUTSIDE_STEPS: usize = 256;

/// Walks a handed-back packet through the valley's cells (`cell_at`: the
/// cell there, or None past the valley's box) until it is absorbed, leaves
/// or reaches [`OUTSIDE_STEPS`]. A brick `clear_brick` says is all clear air
/// is crossed in one step. A see-through cell (grass, leaves, drops) takes
/// its expected share of what crosses it, by its κ, never a whole packet,
/// so a light blade isn't heated a packet at a time (bug 85); what it
/// scatters and what an opaque face reflects go on as new walks, up to
/// [`MAX_BOUNCES`], after which they are absorbed where they are.
/// `deposit(cell, to solid, to gas, band, arrived)` takes what is absorbed,
/// and what arrived there (for the view: what lit it, reflected light too). Integers;
/// the same packet always ends the same way.
pub fn walk_outside(hb: &HandBack, subs: &[Substance], cell_at: &dyn Fn([i64; 3]) -> Option<Cell>, clear_brick: &dyn Fn([i64; 3]) -> bool, deposit: &mut dyn FnMut([i64; 3], i64, i64, usize, i64)) -> WalkedOut {
    let tab = absorb_table();
    let mut out = WalkedOut::default();
    let mut stream = Stream(hb.stream);
    let mut todo: Vec<([i64; 3], [i64; 3], i64, u8)> = vec![(hb.pos, hb.dir, hb.energy, hb.bounces)];
    let b = hb.band as usize;
    while let Some((mut pos, dir, mut e, bounces)) = todo.pop() {
        let mut cell = pos.map(|v| v.div_euclid(ONE));
        // A share scattered or reflected: on as a new walk, or kept here.
        let spawn = |todo: &mut Vec<_>, at: [i64; 3], c: [i64; 3], d: [i64; 3], r: i64, deposit: &mut dyn FnMut([i64; 3], i64, i64, usize, i64)| {
            if r <= 0 { return }
            if bounces < MAX_BOUNCES { todo.push((at, d, r, bounces + 1)) } else { deposit(c, r, 0, b, 0) }
        };
        let mut n = 0;
        let mut done = false;
        while n < OUTSIDE_STEPS {
            n += 1;
            let Some(c) = cell_at(cell) else { out.gone += e; done = true; break };
            let clear = clear_brick(cell);
            let (t_exit, exit_axis, lo, hi) = step_box(clear, cell, pos, dir, n + B <= OUTSIDE_STEPS);
            if !clear && !c.opaque(subs) {
                let (k_solid, k_soot, k_drop) = band_kappa(&c, subs, b, hb.kelvin as usize);
                let k = k_solid + k_soot + k_drop;
                let tau_water = if c.open_water() { water_tau(&c, b, pos[2] - cell[2] * ONE, dir[2] * t_exit / ONE, t_exit) } else { 0 };
                if k > 0 || tau_water > 0 {
                    let tau_volume = div_i128(div_i128(k as i128 * t_exit as i128, ONE as i128) * CELL_MM as i128, 1_000) as i64;
                    let tau = tau_volume.saturating_add(tau_water);
                    let met = Fraction(tab[((tau >> 8) as usize).min(4095)]).of(e);
                    if met > 0 {
                        e -= met;
                        let sub = &subs[c.substance as usize];
                        let m_water = div_i128(met as i128 * tau_water as i128, tau.max(1) as i128) as i64;
                        let m_volume = met - m_water;
                        let m_solid = if k > 0 { div_i128(m_volume as i128 * k_solid as i128, k as i128) as i64 } else { 0 };
                        let m_soot = if k > 0 { div_i128(m_volume as i128 * k_soot as i128, k as i128) as i64 } else { 0 };
                        let m_drop = m_volume - m_solid - m_soot;
                        let (r_water, r_solid, r_drop) = (Fraction(water_albedo(b)).of(m_water), Fraction(band_albedo(sub, b)).of(m_solid), Fraction(drop_albedo(b)).of(m_drop));
                        deposit(cell, m_water - r_water + m_solid - r_solid, m_soot + m_drop - r_drop, b, met);
                        let at = centre(cell[0] as usize, cell[1] as usize, cell[2] as usize, &mut stream);
                        let d = isotropic(&mut stream);
                        spawn(&mut todo, at, cell, d, r_water + r_solid + r_drop, deposit);
                    }
                    if e <= 0 { done = true; break }
                }
            }
            let (next, crossed) = step_on(&mut pos, dir, cell, t_exit, exit_axis, lo, hi);
            n += crossed - 1;
            let step = if dir[exit_axis] > 0 { 1 } else { -1 };
            // An opaque cell ahead takes what is left at its surface and
            // reflects its albedo's share, diffusely.
            if let Some(nc) = cell_at(next).filter(|nc| nc.opaque(subs)) {
                let sub = &subs[nc.substance as usize];
                let r = Fraction(band_albedo(sub, b)).of(e);
                deposit(next, e - r, 0, b, e);
                let mut from = pos;
                from[exit_axis] = if step > 0 { next[exit_axis] * ONE - 1 } else { next[exit_axis] * ONE + ONE };
                let d = lambert(&mut stream, exit_axis, -step);
                spawn(&mut todo, from, next, d, r, deposit);
                done = true;
                break;
            }
            cell = next;
        }
        if !done { out.limit += e }
    }
    out
}

/// A cell's optics flags (see [`Optics`]).
fn optic_flag(c: &Cell, subs: &[Substance]) -> u8 {
    if c.opaque(subs) { return OPTIC_OPAQUE }
    let sub = &subs[c.substance as usize];
    let share = c.solid_share(subs).0 as i64;
    let k_solid = sub.surface_per_volume * share / Fraction::ONE.0 as i64 * ONE / 4;
    let k_drop = c.gas[Gas::Droplets as usize].0 * ONE * 15 / (100 * CELL_VOLUME_ML);
    if k_solid == 0 && k_drop == 0 && c.gas[Gas::Soot as usize].0 == 0 && !c.open_water() { OPTIC_CLEAR } else { 0 }
}

/// Light that isn't ionising crosses cell `c` meeting nothing, it emits
/// none, and the structure check finds nothing there (no solid at all, no
/// soot, drops, open water or decay): a sparse window needn't hold a brick
/// of such cells (see [`held`]).
pub(crate) fn clear_cell(c: &Cell, subs: &[Substance]) -> bool { optic_flag(c, subs) == OPTIC_CLEAR && c.nuclear.0 == 0 && c.substance == NONE && !c.has_solid() }

fn cell_optics(w: &World) -> Vec<u8> {
    let subs = &w.subs;
    let flag = |c: &Cell| -> u8 { optic_flag(c, subs) };
    #[cfg(feature = "parallel")]
    if crate::world::parallel() {
        use rayon::prelude::*;
        return w.cells.par_iter().map(flag).collect();
    }
    w.cells.iter().map(flag).collect()
}

fn trace(w: &World, optic: &Optics, p: Packet, dep: &Deposits, tally: &mut Tally, steps: &mut u32) { trace_capped(w, optic, p, dep, tally, steps, packet_steps(w)) }

/// The most cells a packet crosses before it stops where it is: [`MAX_STEPS`],
/// or in a big box twice the most a straight path crosses (nx + ny + nz),
/// there and back after a bounce. At 200 alone, skylight crossing a tall box
/// at a slant stopped in the air and warmed it: 45 % of the visible light
/// in a 128 × 128 box with 10 m of air over the ground (27 Dec).
pub fn packet_steps(w: &World) -> usize { MAX_STEPS.max(2 * (w.nx + w.ny + w.nz)) }

/// A walk's position must lie in its cell (or on the cell's faces).
#[cfg(test)]
fn walk_check(cell: [i64; 3], pos: [i64; 3]) {
    for a in 0..3 { assert!(pos[a] >= cell[a] * ONE - 1 && pos[a] <= (cell[a] + 1) * ONE, "position {pos:?} is outside cell {cell:?}") }
}

/// [`trace`] with at most `max_steps` cells crossed (tests set it low).
#[allow(clippy::too_many_arguments)]
fn trace_capped(w: &World, optic: &Optics, mut p: Packet, dep: &Deposits, tally: &mut Tally, steps: &mut u32, max_steps: usize) {
    let subs = &w.subs;
    let tab = absorb_table();
    let mut cell = p.pos.map(|v| v.div_euclid(ONE));
    // Cells crossed so far (a brick-wide step counts every cell it crosses).
    let mut n = 0;
    while n < max_steps {
        n += 1;
        *steps += 1;
        if !w.inside(cell[0], cell[1], cell[2]) {
            tally.radiation_out += p.energy;
            // By a side or the floor, from a window: its visible light the
            // valley walks on; its infrared stays gone, counted on its own
            // (bug 95: the infrared waits for a way to warm the coarse
            // ground rather than its air).
            if let Some(x) = dep.exits.as_ref().filter(|_| cell[2] < w.nz as i64) {
                if (RED..=BLUE).contains(&(p.band as usize)) {
                    x.lock().unwrap().push(HandBack { pos: p.pos, dir: p.dir, energy: p.energy, band: p.band, bounces: p.bounces, kelvin: p.kelvin, stream: p.stream.0 });
                } else if p.band as usize == IR {
                    dep.ir_out.fetch_add(p.energy, Relaxed);
                }
            }
            return
        }
        let at = held(w, cell);
        let (clear_brick, clear) = clear_at(optic, at);
        // Ionising light interacts in clear cells too: it never skips a brick.
        let (t_exit, exit_axis, lo, hi) = step_box(clear_brick, cell, p.pos, p.dir, p.band as usize != IONISING && n + BRICK_STEP_MOST <= max_steps);
        // Does it interact inside this cell? (Not in clear air.)
        if !clear || p.band as usize == IONISING {
        // (A window with ionising sources keeps its full box.)
        let i = at.expect("ionising light in a sparse world");
        let c = &w.cells[i];
        // Grass, leaves or twigs too light to take the packet whole take its
        // expected share of it, and the rest goes on: scattered, stopped by
        // the cell's soot or drops, or through, each by its own odds.
        let big = (p.band as usize) < 4 && too_big(c, subs, p.energy);
        let kappa = if big { band_kappa(c, subs, p.band as usize, p.kelvin as usize) } else { (0, 0, 0) };
        if kappa.0 > 0 {
            let (band, k) = (p.band as usize, kappa.0 + kappa.1 + kappa.2);
            let tau = div_i128(div_i128(k as i128 * t_exit as i128, ONE as i128) * CELL_MM as i128, 1_000) as i64;
            let albedo = if p.bounces < MAX_BOUNCES { band_albedo(&subs[c.substance as usize], band) } else { 0 };
            let (taken, scattered, other) = share_met(tab[((tau >> 8) as usize).min(4095)], k, kappa.0, albedo);
            let took = Fraction(taken).of(p.energy);
            if (1..=3).contains(&band) { dep.light[i][band - 1].fetch_add(took, Relaxed); }
            dep.solid[i].fetch_add(took, Relaxed);
            dep.band(i, band, took);
            p.energy -= took;
            if p.energy <= 0 { return }
            let u = p.stream.below(Fraction::ONE.0 - taken);
            if u < scattered + other {
                if (1..=3).contains(&band) { dep.light[i][band - 1].fetch_add(p.energy, Relaxed); }
                let scatters = u < scattered || {
                    let soot = (p.stream.below((kappa.1 + kappa.2) as u64) as i64) < kappa.1;
                    !soot && p.bounces < MAX_BOUNCES && p.stream.chance(drop_albedo(band))
                };
                if scatters {
                    p.bounces += 1;
                    p.dir = isotropic(&mut p.stream);
                    continue;
                }
                absorb(dep, i, &p, Meets::Gas);
                return;
            }
        } else {
        let (k, meets, albedo) = volume_optics(c, subs, p.band as usize, p.kelvin as usize, &mut p.stream);
        // Open water lying in the cell's bottom takes its share of every packet
        // whose path dips below its surface, rather than a whole packet now
        // and then (bug 71). Visible light gives up what its own path meets,
        // as a sunbeam does. An infrared packet is a face's worth of light at
        // one random angle, so its own grazing path would dump degrees into a
        // thin film at once: it gives the slab's diffuse share (the Lambert
        // mean path of twice the depth, the same share its emission uses).
        // What the albedo turns back goes on with the packet. A packet
        // leaving the water it was sent from (down from its bottom, or up
        // from the top of a full cell) crosses none of it: the emission is
        // already what gets out ([`leaves_water`]).
        let (z0, dz) = (from_bed(p.pos[2] - cell[2] * ONE, p.dir[2]), p.dir[2] * t_exit / ONE);
        if c.open_water() && (p.band as usize) < 4 && !leaves_water(z0, p.dir[2]) {
            let band = p.band as usize;
            let tau_water = water_tau(c, band, z0, dz, t_exit);
            if tau_water > 0 {
                let d = c.water_depth_q16();
                let tau = if band == IR { water_tau(c, band, 0, d, d).saturating_mul(2) } else { tau_water };
                let met = Fraction(tab[((tau >> 8) as usize).min(4095)]).of(p.energy);
                let took = met - Fraction(water_albedo(band)).of(met);
                if took > 0 {
                    if (1..=3).contains(&band) { dep.light[i][band - 1].fetch_add(took, Relaxed); }
                    dep.solid[i].fetch_add(took, Relaxed);
                    dep.band(i, band, took);
                    p.energy -= took;
                    if p.energy <= 0 { return }
                }
            }
        }
        if k > 0 {
            let tau_volume = div_i128(div_i128(k as i128 * t_exit as i128, ONE as i128) * CELL_MM as i128, 1_000) as i64; // κ (Q16 /m) × length (cells × edge in m)
            let prob = tab[((tau_volume >> 8) as usize).min(4095)];
            if p.stream.chance(prob) {
                if (1..=3).contains(&(p.band as usize)) { dep.light[i][p.band as usize - 1].fetch_add(p.energy, Relaxed); }
                if p.bounces < MAX_BOUNCES && p.stream.chance(albedo) {
                    p.bounces += 1;
                    p.dir = isotropic(&mut p.stream);
                    continue;
                }
                absorb(dep, i, &p, meets);
                return;
            }
        }
        }
        }
        // Move to the next cell.
        let (next, crossed) = step_on(&mut p.pos, p.dir, cell, t_exit, exit_axis, lo, hi);
        n += crossed - 1;
        #[cfg(test)] walk_check(next, p.pos);
        let step = if p.dir[exit_axis] > 0 { 1 } else { -1 };
        // An opaque cell ahead stops light at its surface (ionising passes into it).
        if p.band as usize != IONISING && w.inside(next[0], next[1], next[2]) {
            if let Some(j) = held(w, next).filter(|&j| optic.cell[j] & OPTIC_OPAQUE != 0) {
                let n = &w.cells[j];
                let sub = &subs[n.substance as usize];
                if (1..=3).contains(&(p.band as usize)) { dep.light[j][p.band as usize - 1].fetch_add(p.energy, Relaxed); }
                if p.bounces < MAX_BOUNCES && p.stream.chance(band_albedo(sub, p.band as usize)) {
                    p.bounces += 1;
                    p.dir = lambert(&mut p.stream, exit_axis, -step);
                    p.pos[exit_axis] = if step > 0 { next[exit_axis] * ONE - 1 } else { next[exit_axis] * ONE + ONE };
                    // Back in the last cell before the wall (after a
                    // brick-wide step, not the cell the step began in).
                    cell = next;
                    cell[exit_axis] -= step;
                    #[cfg(test)] walk_check(cell, p.pos);
                    continue;
                }
                absorb(dep, j, &p, Meets::Solid);
                return;
            }
        }
        cell = next;
    }
    // Still travelling after its longest path: it stops where it is.
    if w.inside(cell[0], cell[1], cell[2]) {
        let Some(i) = held(w, cell) else { dep.to_implicit(w, cell, p.energy); return };
        let meets = if optic.cell[i] & OPTIC_OPAQUE != 0 { Meets::Solid } else { Meets::Gas };
        absorb(dep, i, &p, meets);
        return;
    }
    tally.radiation_out += p.energy;
}

/// What tracing one beam cost, counted in cell steps (for profiling; see
/// [`walks`]): its own steps, those in cells that aren't clear (`busy`),
/// its scatters and their steps (all, and the longest one's). `slots`: how
/// many of its first scatters a caller would hand to other threads; the
/// longest of those, and the steps of the rest (`overflow_steps`).
#[derive(Copy, Clone, Default, Debug)]
pub struct Walk { pub slots: u32, pub steps: u32, pub busy: u32, pub scatters: u32, pub scatter_steps: u32, pub longest_scatter: u32, pub slots_longest: u32, pub overflow_steps: u32 }

/// Light from a directional source (the sun or moon): every band together,
/// along one straight path. It isn't a random packet: in each cell it
/// crosses, each band loses exactly its expected share, 1 − e^(−τ), and that
/// share is split by what it met, in proportion to each one's attenuation,
/// into what is absorbed (by the solid or the gas) and what is scattered. A
/// first opaque face takes all that is left the same way. What is scattered
/// leaves as one ordinary packet per band (random direction, as any
/// reflection), so it costs no more than before. Every split is in whole µJ
/// with the remainder carried on, so the books stay exact.
#[derive(Copy, Clone)]
struct Beam { pos: [i64; 3], dir: [i64; 3], energy: [i64; 4], kelvin: u16, seed: u64 }

fn trace_beam(w: &World, optic: &Optics, beam: &Beam, dep: &Deposits, tally: &mut Tally, walk: &mut Walk) {
    let subs = &w.subs;
    let tab = absorb_table();
    let (mut pos, dir, mut e) = (beam.pos, beam.dir, beam.energy);
    let mut stream = Stream(beam.seed);
    let mut cell = pos.map(|v| v.div_euclid(ONE));
    // A scattered or reflected share sets off as an ordinary packet.
    let scatter = |stream: &mut Stream, pos: [i64; 3], dir: [i64; 3], band: usize, energy: i64, tally: &mut Tally, walk: &mut Walk| {
        if energy > 0 {
            let mut steps = 0;
            trace(w, optic, Packet { pos, dir, energy, band: band as u8, bounces: 1, kelvin: beam.kelvin, stream: Stream(stream.next()) }, dep, tally, &mut steps);
            if walk.scatters >= walk.slots { walk.overflow_steps += steps } else { walk.slots_longest = walk.slots_longest.max(steps) }
            walk.scatters += 1;
            walk.scatter_steps += steps;
            walk.longest_scatter = walk.longest_scatter.max(steps);
        }
    };
    // Cells crossed so far (a brick-wide step counts every cell it crosses).
    let mut n = 0;
    // A straight beam crosses at most nx + ny + nz cells of the box: with
    // packets' cap (200) a low sun's beams stopped short of the far ground in
    // a big box and left it dark (WO28, 24 Dec).
    let cap = MAX_STEPS.max(w.nx + w.ny + w.nz);
    while n < cap {
        n += 1;
        if e.iter().all(|&v| v == 0) { return }
        walk.steps += 1;
        if !w.inside(cell[0], cell[1], cell[2]) { tally.radiation_out += e.iter().sum::<i64>(); return }
        let at = held(w, cell);
        let (clear_brick, clear) = clear_at(optic, at);
        let (t_exit, exit_axis, lo, hi) = step_box(clear_brick, cell, pos, dir, n + BRICK_STEP_MOST <= cap);
        if !clear {
            let i = at.expect("a cell that isn't clear is held");
            walk.busy += 1;
            let c = &w.cells[i];
            let sub = &subs[c.substance as usize];
            for b in 0..4 {
                if e[b] == 0 { continue }
                let (k_solid, k_soot, k_drop) = band_kappa(c, subs, b, beam.kelvin as usize);
                let k = k_solid + k_soot + k_drop;
                let tau_water = if c.open_water() { water_tau(c, b, pos[2] - cell[2] * ONE, dir[2] * t_exit / ONE, t_exit) } else { 0 };
                if k == 0 && tau_water == 0 { continue }
                let tau_volume = div_i128(div_i128(k as i128 * t_exit as i128, ONE as i128) * CELL_MM as i128, 1_000) as i64;
                let tau = tau_volume.saturating_add(tau_water);
                let met = Fraction(tab[((tau >> 8) as usize).min(4095)]).of(e[b]);
                if met <= 0 { continue }
                e[b] -= met;
                if (1..=3).contains(&b) { dep.light[i][b - 1].fetch_add(met, Relaxed); }
                // What it met: the water, by its share of τ; the rest by attenuation.
                let m_water = div_i128(met as i128 * tau_water as i128, tau.max(1) as i128) as i64;
                let m_volume = met - m_water;
                let m_solid = if k > 0 { div_i128(m_volume as i128 * k_solid as i128, k as i128) as i64 } else { 0 };
                let m_soot = if k > 0 { div_i128(m_volume as i128 * k_soot as i128, k as i128) as i64 } else { 0 };
                let m_drop = m_volume - m_solid - m_soot;
                let (r_water, r_solid, r_drop) = (Fraction(water_albedo(b)).of(m_water), Fraction(band_albedo(sub, b)).of(m_solid), Fraction(drop_albedo(b)).of(m_drop));
                dep.solid[i].fetch_add(m_water - r_water + m_solid - r_solid, Relaxed);
                dep.gas[i].fetch_add(m_soot + m_drop - r_drop, Relaxed);
                dep.band(i, b, m_water - r_water + m_solid - r_solid + m_soot + m_drop - r_drop);
                let at = centre(cell[0] as usize, cell[1] as usize, cell[2] as usize, &mut stream);
                let d = isotropic(&mut stream);
                scatter(&mut stream, at, d, b, r_water + r_solid + r_drop, tally, walk);
            }
        }
        // Move to the next cell.
        let (next, crossed) = step_on(&mut pos, dir, cell, t_exit, exit_axis, lo, hi);
        n += crossed - 1;
        let step = if dir[exit_axis] > 0 { 1 } else { -1 };
        // An opaque cell ahead takes what is left at its surface.
        if w.inside(next[0], next[1], next[2]) {
            if let Some(j) = held(w, next).filter(|&j| optic.cell[j] & OPTIC_OPAQUE != 0) {
                let sub = &subs[w.cells[j].substance as usize];
                let mut from = pos;
                from[exit_axis] = if step > 0 { next[exit_axis] * ONE - 1 } else { next[exit_axis] * ONE + ONE };
                for b in 0..4 {
                    if e[b] == 0 { continue }
                    if (1..=3).contains(&b) { dep.light[j][b - 1].fetch_add(e[b], Relaxed); }
                    let r = Fraction(band_albedo(sub, b)).of(e[b]);
                    dep.solid[j].fetch_add(e[b] - r, Relaxed);
                    dep.band(j, b, e[b] - r);
                    let d = lambert(&mut stream, exit_axis, -step);
                    scatter(&mut stream, from, d, b, r, tally, walk);
                }
                return;
            }
        }
        cell = next;
    }
    // Still travelling after its longest path: it stops where it is.
    if w.inside(cell[0], cell[1], cell[2]) {
        let Some(i) = held(w, cell) else { dep.to_implicit(w, cell, e.iter().sum::<i64>()); return };
        let store = if optic.cell[i] & OPTIC_OPAQUE != 0 { &dep.solid[i] } else { &dep.gas[i] };
        store.fetch_add(e.iter().sum::<i64>(), Relaxed);
        for b in 0..4 { dep.band(i, b, e[b]) }
        return;
    }
    tally.radiation_out += e.iter().sum::<i64>();
}

#[inline]
fn absorb(dep: &Deposits, i: usize, p: &Packet, meets: Meets) {
    let store = if meets == Meets::Solid { &dep.solid[i] } else { &dep.gas[i] };
    store.fetch_add(p.energy, Relaxed);
    if p.band as usize == IONISING { dep.dose[i].fetch_add(p.energy, Relaxed); }
    dep.band(i, p.band as usize, p.energy);
}

/// Sunlight and skylight entering at the top: one packet per band per column
/// for the sun (fixed direction: no noise), one skylight packet per column.
fn sky_packets(w: &World, sky: &Sky, x: usize, y: usize, out: &mut Vec<Packet>, beams: &mut Vec<Beam>) -> i64 {
    let mut stream = Stream(hash(w.seed, w.tick, (y * w.nx + x) as u64, 0x5ca));
    let top = w.nz as i64 * ONE - 1;
    let pos = [x as i64 * ONE + stream.below(ONE as u64) as i64, y as i64 * ONE + stream.below(ONE as u64) as i64, top];
    // Sun and moon are directional: one beam per column, from its centre.
    let centre_top = [x as i64 * ONE + ONE / 2, y as i64 * ONE + ONE / 2, top];
    let mut total = 0;
    // Sunlight per column: irradiance on a horizontal cell face = W/m² × face × cos(zenith).
    let cos_z = (-sky.sun_dir[2]).max(0);
    let sun_mj = (Power(sky.sun_w_m2 * FACE_MM2 * cos_z / ONE) * TICK).0;
    let bands = tables().bands[5_778];
    let sun = bands.map(|share| Fraction(share).of(sun_mj).max(0));
    if sun.iter().any(|&e| e > 0) {
        beams.push(Beam { pos: centre_top, dir: sky.sun_dir, energy: sun, kelvin: SUN_K, seed: stream.next() });
        total += sun.iter().sum::<i64>();
    }
    // Skylight: bluer, from a random direction across the sky.
    let sky_mj = (Power(sky.sky_w_m2 * FACE_MM2) * TICK).0;
    if sky_mj > 0 {
        for (k, e) in split_steady(sky_mj).into_iter().enumerate() {
            let at = if k == 0 { pos } else { [x as i64 * ONE + stream.below(ONE as u64) as i64, y as i64 * ONE + stream.below(ONE as u64) as i64, top] };
            let r = stream.below(100);
            let band = if r < 45 { IR } else if r < 60 { RED } else if r < 77 { GREEN } else { BLUE };
            let d = lambert(&mut stream, 2, -1);
            if e > 0 { out.push(Packet { pos: at, dir: d, energy: e, band: band as u8, bounces: 0, kelvin: SUN_K, stream: Stream(stream.next()) }) }
        }
        total += sky_mj;
    }
    // Moonlight: sunlight's bands × the moon's reflectance, a few µJ per
    // column per tick, rounded by chance to whole µJ (fair on average).
    if sky.moon_uw_m2 > 0 {
        let e = moon_split(sky, -sky.moon_dir[2], |_| stream.below(1_000)).map(|e| e.max(0));
        if e.iter().any(|&e| e > 0) {
            beams.push(Beam { pos: centre_top, dir: sky.moon_dir, energy: e, kelvin: SUN_K, seed: stream.next() });
            total += e.iter().sum::<i64>();
        }
    }
    // The sky's own heat radiation, diffuse, at its effective temperature.
    let t_sky = sky_temperature(sky, w.ambient);
    let ir = (Power(tables().sigma_t4[k_index(t_sky.0)] * FACE_MM2 / 1_000_000) * TICK).0;
    if ir > 0 {
        for (k, e) in split_steady(ir).into_iter().enumerate() {
            let at = if k == 0 { pos } else { [x as i64 * ONE + stream.below(ONE as u64) as i64, y as i64 * ONE + stream.below(ONE as u64) as i64, top] };
            let d = lambert(&mut stream, 2, -1);
            if e > 0 { out.push(Packet { pos: at, dir: d, energy: e, band: IR as u8, bounces: 0, kelvin: kelvin(t_sky), stream: Stream(stream.next()) }) }
        }
        total += ir;
    }
    total
}

/// The box's four sides, in the order [`Horizon`] keeps them: (axis, the
/// outward direction along it).
pub const SIDES: [(usize, i64); 4] = [(0, -1), (0, 1), (1, -1), (1, 1)];

/// A side cell that lies below the land just outside it: it sees no sky.
pub const HORIZON_CLOSED: i32 = i32::MAX;

/// How far out (cells) the land is read cell by cell, with its edits
/// (buildings, digging, trees), and how far the generator's ground is read
/// beyond that (205 m).
const HORIZON_NEAR: i64 = 16;
const HORIZON_FAR: i64 = 2_048;

/// The land beyond the box's sides, as each side cell sees it straight
/// outward: the sine (Q16) of the highest land's elevation above the cell's
/// centre, or [`HORIZON_CLOSED`]. Light from the side's open air comes from
/// the sky above it and from the land (infrared at the air's temperature,
/// no light) below it.
///
/// - **A generated world**: the top opaque cell of each column out to
///   [`HORIZON_NEAR`], from its kept solids and edits, then the generator's
///   ground out to [`HORIZON_FAR`] (every 4 cells, the step doubling every
///   16 samples). A cell is closed when the column just outside it rises
///   to its top or higher (a tunnel's mouth at the box's edge).
/// - **A box built cell by cell**: flat open ground at each side's foot,
///   the height of the side's own column: the horizon is level above its
///   top opaque cell and closed below it.
///
/// Named approximations: one azimuth per cell (oblique light uses the
/// straight-out profile); only a column's top counts, so an overhang
/// outside is not seen; edits farther than [`HORIZON_NEAR`] are not seen;
/// the horizon is never below level (on a ridge, what lies below level is
/// land farther than [`HORIZON_FAR`], not sky); light the land outside
/// reflects is not counted.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Horizon {
    /// What the horizon was worked out from ([`horizon_key`]); 0 before it is.
    key: u64,
    nz: usize,
    /// Per side ([`SIDES`]), per cell along it (y on the x sides, x on the
    /// y sides), per height: `along * nz + z`.
    sides: [Vec<i32>; 4],
    /// Set by [`window_horizon`]: a detailed window's, from its parent.
    window: bool,
}

impl Horizon {
    /// Side `side`'s cell `along` it at height `z`.
    #[inline]
    pub fn at(&self, side: usize, along: usize, z: usize) -> i32 {
        self.sides[side].get(along * self.nz + z).copied().unwrap_or(0)
    }
    /// The four sides one after another (the GPU's buffer).
    pub fn flat(&self) -> Vec<i32> { self.sides.iter().flatten().copied().collect() }
}

/// The share (Q16) of what a side face takes in that comes from the sky
/// above a horizon of sine `seen` (Q16), in every direction alike: of
/// cosine-weighted directions, those from higher than it,
/// (acos s − s√(1 − s²)) / π. Half for a level horizon, none when closed.
/// The packets get it by drawing directions ([`surroundings`]); the field
/// method ([`crate::field`]) takes it whole. Tabulated every 1/64 of the
/// sine (worked out once, off line), straight lines between.
pub(crate) fn sky_share_q16(seen: i32) -> i64 {
    const SHARE: [i64; 65] = [32768, 32116, 31464, 30813, 30162, 29512, 28862, 28214, 27566, 26920, 26276, 25633, 24991, 24352, 23715, 23080, 22447, 21817, 21190, 20566, 19945, 19328, 18714, 18104, 17497, 16895, 16297, 15704, 15115, 14531, 13953, 13380, 12812, 12251, 11695, 11146, 10604, 10068, 9540, 9019, 8506, 8002, 7505, 7018, 6540, 6071, 5613, 5165, 4728, 4303, 3890, 3489, 3102, 2729, 2372, 2030, 1705, 1399, 1113, 849, 609, 396, 216, 77, 0];
    if seen == HORIZON_CLOSED { return 0 }
    let s = (seen as i64).clamp(0, 65_536);
    let (k, f) = ((s / 1_024) as usize, s % 1_024);
    if k >= 64 { return 0 }
    SHARE[k] + (SHARE[k + 1] - SHARE[k]) * f / 1_024
}

/// The sine (Q16) of the elevation of a height `dh2` above, at a distance
/// `s2` out (both in half cells).
fn elevation_q16(dh2: i64, s2: i64) -> i32 {
    let r = crate::tables::isqrt((dh2 * dh2 + s2 * s2) as u64) as i64;
    (dh2 * 65_536 / r.max(1)) as i32
}

/// The sine (Q16) of a [`lambert`] direction's elevation, looking back
/// along it: a packet heading down came from that high. Its directions are
/// unit vectors in Q16, so this is −d.z.
#[inline]
fn came_from_q16(d: [i64; 3]) -> i32 { (-d[2]) as i32 }

/// The top face (cells, from the box's floor) of the highest opaque cell of
/// box column (x, y); 0 if none.
fn top_opaque_inside(w: &World, x: usize, y: usize) -> i64 {
    (0..w.nz).rev().find(|&z| w.get(x, y, z).opaque(&w.subs)).map_or(0, |z| z as i64 + 1)
}

/// What the horizon depends on: the box's size, where it lies in the
/// generator's world (`origin`: its brick (0, 0, 0) as a brick of the
/// generator's own box) and the edits of every region its near land lies
/// in.
fn horizon_key(g: &crate::world::GenSource, origin: [i32; 3], dims: [usize; 3]) -> u64 {
    let c = [g.corner[0] + origin[0], g.corner[1] + origin[1], g.corner[2] + origin[2]];
    let mut h = hash(dims[0] as u64, dims[1] as u64, dims[2] as u64, 0x40_e1);
    h = hash(h, c[0] as u32 as u64, c[1] as u32 as u64, c[2] as u32 as u64);
    let near = (HORIZON_NEAR as i32 + B as i32 - 1) / B as i32;
    let lo = crate::gen::region_of([c[0] - near, c[1] - near, 0]);
    let hi = crate::gen::region_of([c[0] + (dims[0] / B) as i32 + near, c[1] + (dims[1] / B) as i32 + near, 0]);
    for ry in lo[1]..=hi[1] { for rx in lo[0]..=hi[0] {
        h = hash(h, rx as u32 as u64, ry as u32 as u64, g.edits.region_hash([rx, ry]).unwrap_or(0));
    }}
    h | 1
}

/// Works the box's horizon out again if what it depends on changed (see
/// [`Horizon`]): from its generator if it has one, else as flat ground at
/// its sides' feet (worked out afresh each tick: a column scan per side
/// cell). Kept as it is when [`window_horizon`] set it for this box.
pub fn refresh_horizon(w: &World, light: &mut Light) {
    if light.horizon_fixed == Some(w.tick) { return }
    if light.horizon.window && light.horizon.nz == w.nz && light.horizon.sides[0].len() == w.ny * w.nz && light.horizon.sides[2].len() == w.nx * w.nz { return }
    light.horizon = match w.gen.as_deref() {
        Some(g) => {
            let dims = [w.nx, w.ny, w.nz];
            let key = horizon_key(g, [0; 3], dims);
            if key == light.horizon.key && !light.horizon.window { return }
            build_horizon(dims, &w.subs, key, |s, a, x, y| land_out(g, [0; 3], dims, &w.subs, s, a, x, y))
        }
        None => flat_horizon(w),
    }
}

/// Works out the horizon from the grid's own cells and keeps it for this
/// tick's radiation, before sleeping pieces' cells stand in the grid
/// (`Bodies::occupy`): a box with no generator takes its sides' land from
/// its edge columns, and a log lying at the edge is not land beyond it.
pub fn fix_horizon(w: &World, light: &mut Light) {
    light.horizon_fixed = None;
    refresh_horizon(w, light);
    light.horizon_fixed = Some(w.tick);
}

/// The horizon of a detailed window, box `ww`, whose brick (0, 0, 0) is
/// brick `lo` of the generated world `parent`: the land beyond its sides is
/// the parent's, as generated with its edits (the parent's live cells are
/// not read: a change there is seen once it is in the edit log). Without a
/// generator the window gets flat ground at its sides' feet.
pub fn window_horizon(parent: &World, lo: [i32; 3], ww: &World, light: &mut Light) {
    let Some(g) = parent.gen.as_deref() else { light.horizon = flat_horizon(ww); light.horizon.window = true; return };
    let dims = [ww.nx, ww.ny, ww.nz];
    let key = horizon_key(g, lo, dims);
    if key == light.horizon.key && light.horizon.window { return }
    light.horizon = build_horizon(dims, &ww.subs, key, |s, a, x, y| land_out(g, lo, dims, &ww.subs, s, a, x, y));
    light.horizon.window = true;
}

fn flat_horizon(w: &World) -> Horizon {
    let nz = w.nz;
    let mut sides: [Vec<i32>; 4] = Default::default();
    for (s, &(axis, dir)) in SIDES.iter().enumerate() {
        let len = [w.ny, w.nx][axis];
        let edge = if dir < 0 { 0 } else { [w.nx, w.ny][axis] - 1 };
        let mut v = vec![0i32; len * nz];
        for a in 0..len {
            let (ex, ey) = if axis == 0 { (edge, a) } else { (a, edge) };
            let top = top_opaque_inside(w, ex, ey);
            for z in 0..top.min(nz as i64) as usize { v[a * nz + z] = HORIZON_CLOSED }
        }
        sides[s] = v;
    }
    Horizon { key: 0, nz, sides, window: false }
}

/// The land seen outward from side `side`'s edge column (ex, ey) of a box
/// of `dims` cells whose brick (0, 0, 0) is brick `origin` of `g`'s box:
/// (distance, top face height), both in cells from the box's floor.
fn land_out(g: &crate::world::GenSource, origin: [i32; 3], dims: [usize; 3], subs: &[Substance], side: usize, _a: usize, ex: usize, ey: usize) -> Vec<(i64, i64)> {
    let (axis, dir) = SIDES[side];
    let bi = B as i64;
    // The edge column in g's box's cells.
    let (bx0, by0) = (origin[0] as i64 * bi + ex as i64, origin[1] as i64 * bi + ey as i64);
    let out = |s: i64| -> (i64, i64) { if axis == 0 { (bx0 + dir * s, by0) } else { (bx0, by0 + dir * s) } };
    let z0 = (g.corner[2] + origin[2]) as i64 * bi;
    let (gx0, gy0) = (g.corner[0] as i64 * bi, g.corner[1] as i64 * bi);
    let top_brick = (dims[2] / B) as i32 - 1 + origin[2];
    let mut land: Vec<(i64, i64)> = Vec::with_capacity(80);
    for s in 1..=HORIZON_NEAR {
        let (x, y) = out(s);
        let (bx, by) = (x.div_euclid(bi) as i32, y.div_euclid(bi) as i32);
        let (lx, ly) = (x.rem_euclid(bi) as usize, y.rem_euclid(bi) as usize);
        let span = g.gen.column_span(bx + g.corner[0], by + g.corner[1]).1 - g.corner[2];
        let mut top = 0;
        'col: for bz in (origin[2]..=span.max(top_brick)).rev() {
            let k = g.kept([bx, by, bz]);
            for lz in (0..B).rev() {
                if k.cell((lz * B + ly) * B + lx).opaque(subs) { top = bz as i64 * bi + lz as i64 + 1 - origin[2] as i64 * bi; break 'col }
            }
        }
        land.push((s, top));
    }
    let (mut s, mut step, mut k) = (HORIZON_NEAR, 4, 0);
    while s < HORIZON_FAR {
        s += step;
        k += 1;
        if k % 16 == 0 { step *= 2 }
        let (x, y) = out(s);
        land.push((s, g.gen.height(gx0 + x, gy0 + y) + 1 - z0));
    }
    land
}

fn build_horizon(dims: [usize; 3], _subs: &[Substance], key: u64, land: impl Fn(usize, usize, usize, usize) -> Vec<(i64, i64)>) -> Horizon {
    let [nx, ny, nz] = dims;
    let mut sides: [Vec<i32>; 4] = Default::default();
    for (s, &(axis, dir)) in SIDES.iter().enumerate() {
        let len = [ny, nx][axis];
        let edge = if dir < 0 { 0 } else { [nx, ny][axis] - 1 };
        let mut v = vec![0i32; len * nz];
        for a in 0..len {
            let (ex, ey) = if axis == 0 { (edge, a) } else { (a, edge) };
            let prof = land(s, a, ex, ey);
            for (z, h) in v[a * nz..(a + 1) * nz].iter_mut().enumerate() {
                let z = z as i64;
                if prof[0].1 > z { *h = HORIZON_CLOSED; continue }
                // No lower than level: below it lies land beyond the last sample.
                *h = prof.iter().map(|&(d, top)| elevation_q16(2 * (top - z) - 1, 2 * d)).max().unwrap_or(0).max(0);
            }
        }
        sides[s] = v;
    }
    Horizon { key, nz, sides, window: false }
}

/// Heat radiation from the surroundings beyond the box's sides, at the air's
/// temperature (the land around continues at it), and the sky's light from
/// above the horizontal, onto edge cell (x, y, z) through its outward side
/// faces (an opaque one lies against the land outside: no sky). An open cell gets it as packets that
/// travel in; an opaque cell absorbs its share (its emissivity) at its
/// face, returned as the second value. Returns (energy sent in as packets,
/// energy absorbed at faces).
fn surroundings(w: &World, sky: &Sky, hz: &Horizon, c: &Cell, x: usize, y: usize, z: usize, out: &mut Vec<Packet>) -> (i64, i64) {
    let opaque = c.opaque(&w.subs);
    let e_face = (Power(tables().sigma_t4[k_index(w.ambient.0)] * FACE_MM2 / 1_000_000) * TICK).0;
    let t_sky = sky_temperature(sky, w.ambient);
    let e_sky = (Power(tables().sigma_t4[k_index(t_sky.0)] * FACE_MM2 / 1_000_000) * TICK).0;
    let sky_mj = (Power(sky.sky_w_m2 * FACE_MM2) * TICK).0;
    let (mut sent, mut absorbed) = (0, 0);
    let mut stream = Stream(hash(w.seed, w.tick, w.dense_index(x, y, z) as u64, 0x5d6));
    for (side, (axis, dir)) in SIDES.into_iter().enumerate() {
        let p = [x as i64, y as i64][axis] + dir;
        let seen = hz.at(side, [y, x][axis], z);
        if p >= 0 && p < [w.nx, w.ny][axis] as i64 { continue }
        if opaque {
            let s = &w.subs[c.substance as usize];
            absorbed += Fraction(Fraction::ONE.0 - band_albedo(s, IR)).of(e_face);
        } else {
            for part in 0..STEADY_EVERY as usize {
                let mut pos = centre(x, y, z, &mut stream);
                pos[axis] = if dir < 0 { [x, y][axis] as i64 * ONE } else { ([x, y][axis] as i64 + 1) * ONE - 1 };
                // Through open air, what came from above the land outside
                // ([`Horizon`]) came from the sky beyond, and the rest from
                // the land beyond (at the air's temperature).
                let d = lambert(&mut stream, axis, -dir);
                let from_sky = seen != HORIZON_CLOSED && came_from_q16(d) > seen;
                let (e, k) = if from_sky { (e_sky, kelvin(t_sky)) } else { (e_face, kelvin(w.ambient)) };
                let e = split_steady(e)[part];
                if e > 0 { out.push(Packet { pos, dir: d, energy: e, band: IR as u8, bounces: 0, kelvin: k, stream: Stream(stream.next()) }) }
                sent += e;
                // The sky's light, as the top lets it in ([`sky_packets`]):
                // what comes from the open sky beyond, the same per face as
                // the top's, so a side face with a level horizon takes half
                // of it, as a vertical face under an even sky does. (What
                // comes from the land would be its reflected light: not
                // counted.)
                if from_sky && sky_mj > 0 {
                    let r = stream.below(100);
                    let band = if r < 45 { IR } else if r < 60 { RED } else if r < 77 { GREEN } else { BLUE };
                    let e = split_steady(sky_mj)[part];
                    if e > 0 { out.push(Packet { pos, dir: d, energy: e, band: band as u8, bounces: 0, kelvin: SUN_K, stream: Stream(stream.next()) }) }
                    sent += e;
                }
            }
        }
    }
    (sent, absorbed)
}

/// Moonlight through one face whose cosine to the moon is `cos` (Q16), split
/// between bands as sunlight × the moon's reflectance: whole µJ per band,
/// the fraction rounded by chance with `roll(band)` in 0..1000 (fair on
/// average).
pub fn moon_split(sky: &Sky, cos: i64, mut roll: impl FnMut(usize) -> u64) -> [i64; 4] {
    let nj = sky.moon_uw_m2 as i128 * FACE_MM2 as i128 * cos.max(0) as i128 / ONE as i128 * TICK.0 as i128 / 1_000_000;
    let weight: [i128; 4] = core::array::from_fn(|b| Fraction(tables().bands[5_778][b]).of(1_000_000) as i128 * MOON_REFLECTANCE[b] as i128);
    let sum: i128 = weight.iter().sum();
    core::array::from_fn(|b| {
        let part = nj * weight[b] / sum.max(1);
        (part / 1_000) as i64 + i64::from((roll(b) as i128) < part % 1_000)
    })
}

/// Moonlight entering through a side face of the box, like [`side_sun`].
fn side_moon(w: &World, sky: &Sky, x: usize, y: usize, z: usize, axis: usize, beams: &mut Vec<Beam>) -> i64 {
    let mut stream = Stream(hash(w.seed, w.tick, w.dense_index(x, y, z) as u64, 0x5cf + axis as u64));
    let e = moon_split(sky, sky.moon_dir[axis].abs(), |_| stream.below(1_000)).map(|e| e.max(0));
    // From a point on the face picked afresh each tick, as [`side_sun`]'s:
    // from the centres, a moon below 45° left every few rows of ground
    // dark (one beam per cell of the face, landing 1.5 cells apart at 33°).
    let mut pos = [x as i64 * ONE, y as i64 * ONE, z as i64 * ONE];
    for k in 0..3 { if k != axis { pos[k] += stream.below(ONE as u64) as i64 } }
    pos[axis] = if sky.moon_dir[axis] > 0 { 1 } else { [w.nx, w.ny][axis] as i64 * ONE - 2 };
    if e.iter().all(|&e| e == 0) { return 0 }
    beams.push(Beam { pos, dir: sky.moon_dir, energy: e, kelvin: SUN_K, seed: stream.next() });
    e.iter().sum()
}

/// Direct sunlight entering through a side face of the box (an open-air
/// cell on the sunward edge): W/m² × face × the sun's angle to that face.
fn side_sun(w: &World, sky: &Sky, x: usize, y: usize, z: usize, axis: usize, beams: &mut Vec<Beam>) -> i64 {
    if sky.sun_w_m2 == 0 { return 0 }
    let mut stream = Stream(hash(w.seed, w.tick, w.dense_index(x, y, z) as u64, 0x5ce + axis as u64));
    let cos = sky.sun_dir[axis].abs();
    let e_total = (Power(sky.sun_w_m2 * FACE_MM2 * cos / ONE) * TICK).0;
    // From a point on the face picked afresh each tick, not its centre: a
    // low sun carries each side beam far across the ground, and beams from
    // the centres all landed on the same few lines, leaving the ground
    // between them dark (stripes 6 cells apart at 7°).
    let mut pos = [x as i64 * ONE, y as i64 * ONE, z as i64 * ONE];
    for k in 0..3 { if k != axis { pos[k] += stream.below(ONE as u64) as i64 } }
    pos[axis] = if sky.sun_dir[axis] > 0 { 1 } else { [w.nx, w.ny][axis] as i64 * ONE - 2 };
    let e = tables().bands[5_778].map(|share| Fraction(share).of(e_total).max(0));
    if e.iter().all(|&e| e == 0) { return 0 }
    beams.push(Beam { pos, dir: sky.sun_dir, energy: e, kelvin: SUN_K, seed: stream.0 });
    e.iter().sum()
}

/// The steady sources one brick found this tick, by part (only the parts
/// traced this tick).
#[derive(Default)]
struct SteadyWork { packets: [Vec<Packet>; STEADY_PARTS], beams: [Vec<Beam>; STEADY_PARTS], sky_in: [i64; STEADY_PARTS] }

/// The steady sources at cell (x, y, z), holding `c`, of part `part`: the
/// surroundings' heat through the box's sides, the sky on the top layer, and
/// low sun and moon through the sunward sides. Returns what the cell
/// absorbed at its outward faces.
fn steady_sources(w: &World, sky: &Sky, hz: &Horizon, c: &Cell, x: usize, y: usize, z: usize, part: usize, sw: &mut SteadyWork) -> i64 {
    let (sl, bl, skyin) = (&mut sw.packets[part], &mut sw.beams[part], &mut sw.sky_in[part]);
    // The surroundings' heat radiation through the box's sides.
    let (sent_in, absorbed) = if x == 0 || y == 0 || x == w.nx - 1 || y == w.ny - 1 { surroundings(w, sky, hz, c, x, y, z, sl) } else { (0, 0) };
    *skyin += sent_in + absorbed;
    if z == w.nz - 1 { *skyin += sky_packets(w, sky, x, y, sl, bl) }
    // Low sun also crosses the box's sunward sides through open air.
    if !c.opaque(&w.subs) {
        for axis in 0..2 {
            let toward = sky.sun_dir[axis];
            let at_edge = [x, y][axis] == if toward > 0 { 0 } else { [w.nx, w.ny][axis] - 1 };
            if toward != 0 && at_edge { *skyin += side_sun(w, sky, x, y, z, axis, bl) }
            let toward = sky.moon_dir[axis];
            let at_edge = [x, y][axis] == if toward > 0 { 0 } else { [w.nx, w.ny][axis] - 1 };
            if sky.moon_uw_m2 > 0 && toward != 0 && at_edge { *skyin += side_moon(w, sky, x, y, z, axis, bl) }
        }
    }
    absorbed
}

/// The bricks of the full box a sparse world doesn't hold (clear air at its
/// background) that touch its sides or top, by dense brick: their cells
/// there are steady sources as a held clear cell would be. None in a full box.
fn implicit_edge_bricks(w: &World) -> Vec<usize> {
    if w.index.full { return Vec::new() }
    let mut out = Vec::new();
    for bz in 0..w.bz { for by in 0..w.by { for bx in 0..w.bx {
        let edge = bx == 0 || by == 0 || bx == w.bx - 1 || by == w.by - 1 || bz == w.bz - 1;
        if edge && w.try_idx(bx * B, by * B, bz * B).is_none() { out.push((bz * w.by + by) * w.bx + bx) }
    } } }
    out
}

/// Which parts of the steady sources tick `w.tick` traces: the one whose
/// turn it is, or all of them if `light` has no cache for this world yet.
pub fn steady_parts(w: &World, light: &Light) -> u8 {
    // Keyed by the full box (a split window holding only some bricks still
    // keeps its cache: it is the full box's).
    let valid = light.steady.as_ref().is_some_and(|s| s.cells() == w.dense_cells() && s.parts.iter().all(|p| p.edge.len() == w.dense_bricks()));
    if valid { 1 << (w.tick % STEADY_EVERY) } else { (1 << STEADY_PARTS) - 1 }
}

/// `n` fresh values (on the pool when `par`).
fn zeros<T: Send>(n: usize, par: bool, f: impl Fn() -> T + Sync) -> Vec<T> { map_n(n, par, |_| f()) }

/// Fewer cells than this are gathered on one thread: handing a pass this
/// cheap to the pool costs more than it saves (above all in the browser,
/// where each hand-off wakes a Web Worker).
#[cfg(feature = "parallel")]
const PAR_MIN_CELLS: usize = 1 << 16;

/// `f(i)` for `i` in `0..n`, in order (on the pool when `par` and `n` is
/// big enough).
fn map_n<T: Send>(n: usize, par: bool, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    #[cfg(feature = "parallel")]
    if par && n >= PAR_MIN_CELLS {
        use rayon::prelude::*;
        return (0..n).into_par_iter().with_min_len(BRICK_CELLS).map(&f).collect();
    }
    let _ = par;
    (0..n).map(f).collect()
}

/// Packets (or beams) traced in even shares, each `(origin brick, item)`
/// giving `(brick, energy that left the box)`: per share, the sums by
/// brick (in any order; the caller adds them up).
fn in_shares<T: Sync>(items: &[T], par: bool, f: impl Fn(&T) -> (u32, i64) + Sync) -> Vec<(u32, i64)> {
    const SHARE: usize = 256;
    let share = |c: &[T]| {
        let mut out: Vec<(u32, i64)> = Vec::new();
        for it in c {
            let (b, e) = f(it);
            if e == 0 { continue }
            match out.last_mut() { Some(l) if l.0 == b => l.1 += e, _ => out.push((b, e)) }
        }
        out
    };
    #[cfg(feature = "parallel")]
    if par && items.len() > SHARE {
        use rayon::prelude::*;
        return items.par_chunks(SHARE).flat_map_iter(share).collect();
    }
    let _ = par;
    items.chunks(SHARE).flat_map(share).collect()
}

/// One tick of radiation: emit, travel, absorb, and record the light.
pub fn radiate(w: &mut World, sky: &Sky, light: &mut Light) {
    let n = w.cells.len();
    let bricks = w.bricks();
    // The light's per-cell arrays are the held cells' (a split window's
    // light comes back from a save at its full box's size).
    if light.glow.len() != n { light.glow.resize(n, [0; 3]) }
    refresh_horizon(w, light);
    let horizon = std::mem::take(&mut light.horizon);
    let hz = &horizon;
    // On the thread pool unless asked not to (`world::THREADS`). Every
    // split below gives the same bits: deposits are integer atomic sums,
    // tallies integer sums, and gathers keep cell order.
    let par = crate::world::parallel();
    // 1. Every brick works out its cells' emission and packets.
    let mut packets: Vec<Vec<Packet>> = (0..bricks).map(|_| Vec::new()).collect();
    let mut steady_work: Vec<SteadyWork> = (0..bricks).map(|_| SteadyWork::default()).collect();
    let mut steady_absorbed = vec![0i64; n];
    // The parts of the steady sources traced afresh this tick (see STEADY_EVERY).
    let mask = steady_parts(w, light);
    let mut emitted = vec![[0i64; 2]; n]; // [from solid, from gas]
    let mut decay_heat = vec![0i64; n];
    {
        let wr: &World = w;
        let work = |b: usize, list: &mut Vec<Packet>, sw: &mut SteadyWork, sabs: &mut [i64], em: &mut [[i64; 2]], dh: &mut [i64], glow: &mut [[i64; 3]]| {
            let (ox, oy, oz) = wr.brick_origin(b);
            // A sleeping brick emits nothing and has no edge or top cells (see `sleep`).
            if !wr.sleep.is_awake(b) { glow.fill([0; 3]); return }
            for l in 0..BRICK_CELLS {
                let (lx, ly, lz) = World::local_xyz(l);
                let (x, y, z) = (ox + lx, oy + ly, oz + lz);
                let i = b * BRICK_CELLS + l;
                let (from_solid, from_gas, g, local) = emit(wr, i, x, y, z, list);
                em[l] = [from_solid, from_gas];
                dh[l] = local;
                glow[l] = g;
                // The steady sources, of the parts traced this tick.
                let part = steady_part(x, y, z);
                if mask & 1 << part == 0 { continue }
                // Absorbed at the face: the surface gains it.
                sabs[l] = steady_sources(wr, sky, hz, &wr.cells[i], x, y, z, part, sw);
            }
        };
        #[cfg(feature = "parallel")]
        if par {
            use rayon::prelude::*;
            packets.par_iter_mut().zip(steady_work.par_iter_mut()).zip(steady_absorbed.par_chunks_mut(BRICK_CELLS)).zip(emitted.par_chunks_mut(BRICK_CELLS)).zip(decay_heat.par_chunks_mut(BRICK_CELLS))
                .zip(light.glow.par_chunks_mut(BRICK_CELLS)).enumerate()
                .for_each(|(b, (((((list, sw), sa), em), dh), g))| work(b, list, sw, sa, em, dh, g));
        }
        if !(cfg!(feature = "parallel") && par) {
            for (b, (((((list, sw), sa), em), dh), g)) in packets.iter_mut().zip(steady_work.iter_mut()).zip(steady_absorbed.chunks_mut(BRICK_CELLS)).zip(emitted.chunks_mut(BRICK_CELLS)).zip(decay_heat.chunks_mut(BRICK_CELLS))
                .zip(light.glow.chunks_mut(BRICK_CELLS)).enumerate() { work(b, list, sw, sa, em, dh, g) }
        }
    }
    // The full box's edge bricks a sparse world doesn't hold: clear air at
    // its background, so steady sources only (it emits nothing and absorbs
    // nothing at a face), as such a held brick's. They follow the held
    // bricks in `steady_work`.
    let implicit = implicit_edge_bricks(w);
    for &d in &implicit {
        let mut sw = SteadyWork::default();
        let (ox, oy, oz) = (d % w.bx * B, d / w.bx % w.by * B, d / (w.bx * w.by) * B);
        for l in 0..BRICK_CELLS {
            let (lx, ly, lz) = World::local_xyz(l);
            let (x, y, z) = (ox + lx, oy + ly, oz + lz);
            if !(x == 0 || y == 0 || x == w.nx - 1 || y == w.ny - 1 || z == w.nz - 1) { continue }
            let part = steady_part(x, y, z);
            if mask & 1 << part == 0 { continue }
            steady_sources(w, sky, hz, &w.outside_air, x, y, z, part, &mut sw);
        }
        steady_work.push(sw);
    }
    // 2. Trace every packet; deposits are integer sums, so any order gives the same totals.
    let record_bands = light.record_bands;
    let deposits = || Deposits {
        gas: zeros(n, par, || AtomicI64::new(0)),
        solid: zeros(n, par, || AtomicI64::new(0)),
        light: zeros(n, par, || [AtomicI64::new(0), AtomicI64::new(0), AtomicI64::new(0)]),
        dose: zeros(n, par, || AtomicI64::new(0)),
        bands: record_bands.then(|| zeros(n, par, || [AtomicI64::new(0), AtomicI64::new(0)])),
        implicit: Default::default(),
        exits: None,
        ir_out: AtomicI64::new(0),
    };
    let mut dep = deposits();
    if light.hand_back.is_some() { dep.exits = Some(Default::default()) }
    let mut traced = vec![Tally::default(); bricks];
    let optic = optics(w);
    {
        let wr: &World = w;
        // Traced in even shares of packets rather than brick by brick: a
        // fire's few bricks emit most of them. (`trace` only adds to the
        // tally's `radiation_out`: each share's per-brick sums are added up.)
        let flat: Vec<(u32, &Packet)> = packets.iter().enumerate().flat_map(|(b, l)| l.iter().map(move |p| (b as u32, p))).collect();
        for (b, out) in in_shares(&flat, par, |&(b, p)| { let mut t = Tally::default(); trace(wr, &optic, *p, &dep, &mut t, &mut 0); (b, t.radiation_out) }) { traced[b as usize].radiation_out += out }
    }
    // The steady sources: this tick's parts traced afresh, each replacing
    // that part's last result; the others as last traced.
    let mut st = match light.steady.take() {
        Some(s) if mask.count_ones() == 1 => s,
        _ => Box::new(Steady::empty(w.dense_cells(), w.dense_bricks(), w.tick)),
    };
    for part in 0..STEADY_PARTS {
        if mask & 1 << part == 0 { continue }
        let sdep = deposits();
        let mut straced = vec![Tally::default(); steady_work.len()];
        {
            let wr: &World = w;
            // In even shares, as this tick's packets (sky beams start only
            // in the top bricks; `trace_beam` too only adds to `radiation_out`).
            let ps: Vec<(u32, &Packet)> = steady_work.iter().enumerate().flat_map(|(b, sw)| sw.packets[part].iter().map(move |p| (b as u32, p))).collect();
            for (b, out) in in_shares(&ps, par, |&(b, p)| { let mut t = Tally::default(); trace(wr, &optic, *p, &sdep, &mut t, &mut 0); (b, t.radiation_out) }) { straced[b as usize].radiation_out += out }
            let bs: Vec<(u32, &Beam)> = steady_work.iter().enumerate().flat_map(|(b, sw)| sw.beams[part].iter().map(move |x| (b as u32, x))).collect();
            for (b, out) in in_shares(&bs, par, |&(b, beam)| { let mut t = Tally::default(); trace_beam(wr, &optic, beam, &sdep, &mut t, &mut Walk::default()); (b, t.radiation_out) }) { straced[b as usize].radiation_out += out }
        }
        // What the surroundings gave at the box's sides belongs to the
        // part of the cell it fell on; the other parts' cells hold 0 here.
        let own = |i: usize| -> i64 {
            if steady_absorbed[i] == 0 { return 0 }
            let (ox, oy, oz) = w.brick_origin(i / BRICK_CELLS);
            let (lx, ly, lz) = World::local_xyz(i % BRICK_CELLS);
            if steady_part(ox + lx, oy + ly, oz + lz) == part { steady_absorbed[i] } else { 0 }
        };
        st.traced[part] = w.tick;
        // Kept by the full box's cells and bricks (the held ones in a full box).
        let mut edge = vec![(0i64, 0i64); w.dense_bricks()];
        for b in 0..bricks { edge[w.dense_brick_of(b)] = (steady_work[b].sky_in[part], straced[b].radiation_out) }
        for (k, &d) in implicit.iter().enumerate() { edge[d] = (steady_work[bricks + k].sky_in[part], straced[bricks + k].radiation_out) }
        let mut sp = SteadyPart::gather_par(n, par, |i| {
            let l = &sdep.light[i];
            [sdep.solid[i].load(Relaxed) + own(i), sdep.gas[i].load(Relaxed), l[0].load(Relaxed), l[1].load(Relaxed), l[2].load(Relaxed)]
        }, edge);
        // In dense order, as the full box's (the hash and `get` read it so),
        // with what stopped in cells the world doesn't hold (to their gas).
        if !w.index.full {
            let mut pairs: Vec<(u32, [i64; 5])> = sp.cells.iter().map(|&c| w.dense_of(c as usize) as u32).zip(sp.deposits.iter().copied()).collect();
            pairs.extend(sdep.implicit.into_inner().unwrap().into_iter().map(|(d, e)| (d, [0, e, 0, 0, 0])));
            pairs.sort_unstable_by_key(|p| p.0);
            pairs.dedup_by(|b, a| if a.0 == b.0 { a.1[1] += b.1[1]; true } else { false });
            pairs.retain(|p| p.1 != [0; 5]);
            (sp.cells, sp.deposits) = pairs.into_iter().unzip();
        }
        st.parts[part] = sp;
        // View only: this part's absorbed light by band (the surroundings'
        // heat absorbed at the box's sides is infrared).
        light.steady_bands[part] = match &sdep.bands {
            Some(b) => (0..n).map(|i| [b[i][0].load(Relaxed) + own(i), b[i][1].load(Relaxed)]).collect(),
            None => Vec::new(),
        };
    }
    // 3. Each cell gives up what it emitted and keeps what it absorbed:
    // this tick's packets and every part of the steady sources.
    let mut to_gas: Vec<i64> = map_n(n, par, |i| dep.gas[i].load(Relaxed));
    let mut to_solid: Vec<i64> = map_n(n, par, |i| dep.solid[i].load(Relaxed));
    light.incident = map_n(n, par, |i| [dep.light[i][0].load(Relaxed), dep.light[i][1].load(Relaxed), dep.light[i][2].load(Relaxed)]);
    light.dose = map_n(n, par, |i| dep.dose[i].load(Relaxed));
    if let Some(x) = dep.exits.take() {
        // In packet order (traced on any number of threads).
        let mut v = x.into_inner().unwrap();
        v.sort_unstable_by_key(|h| (h.stream, h.pos, h.dir, h.energy, h.band, h.bounces, h.kelvin));
        light.hand_back = Some(v);
        light.ir_out_sides = dep.ir_out.load(Relaxed);
    }
    // What stopped in cells the world doesn't hold goes to their gas, by
    // way of the window (see `Light::implicit`).
    light.implicit = dep.implicit.into_inner().unwrap();
    for p in &st.parts {
        for (d_i, d) in p.iter() {
            let Some(i) = w.held_of(d_i) else { light.implicit.push((d_i as u32, d[0] + d[1])); continue };
            to_solid[i] += d[0];
            to_gas[i] += d[1];
            for b in 0..3 { light.incident[i][b] += d[2 + b] }
        }
    }
    match &dep.bands {
        Some(b) => {
            light.absorbed = (0..n).map(|i| [b[i][0].load(Relaxed), b[i][1].load(Relaxed)]).collect();
            for sb in &light.steady_bands { if sb.len() == n { for i in 0..n { for k in 0..2 { light.absorbed[i][k] += sb[i][k] } } } }
        }
        None => light.absorbed.clear(),
    }
    let mut edge: Vec<(i64, i64)> = (0..bricks).map(|b| { let (i, o) = st.edge(w.dense_brick_of(b)); (i, traced[b].radiation_out + o) }).collect();
    // What crossed the box's edge at bricks it doesn't hold is booked with
    // its first brick: the books take the window's tallies as one sum.
    if !w.index.full && bricks > 0 {
        for d in 0..w.dense_bricks() {
            if w.held_of(d * BRICK_CELLS).is_some() { continue }
            let (i, o) = st.edge(d);
            edge[0].0 += i;
            edge[0].1 += o;
        }
    }
    light.steady = Some(st);
    light.horizon = horizon;
    settle(w, &to_solid, &to_gas, &emitted, &decay_heat, &edge);
}

/// The cost of tracing tick `w.tick`'s radiation, for profiling (nothing
/// in the world changes): each beam's [`Walk`] (`slots` scatters handed to
/// other threads, as fv-gpu does) and each packet's cell steps, this tick's
/// emission and the steady parts traced this tick, as [`radiate`] would.
pub struct Walks { pub beams: Vec<Walk>, pub steady: Vec<u32>, pub packets: Vec<u32> }

pub fn walks(w: &World, sky: &Sky, light: &Light, slots: u32) -> Walks {
    let n = w.cells.len();
    let mask = steady_parts(w, light);
    let (mut packets, mut steady, mut beams) = (Vec::new(), Vec::new(), Vec::new());
    for b in 0..w.bricks() {
        if !w.sleep.is_awake(b) { continue }
        let (ox, oy, oz) = w.brick_origin(b);
        for l in 0..BRICK_CELLS {
            let (lx, ly, lz) = World::local_xyz(l);
            let (x, y, z) = (ox + lx, oy + ly, oz + lz);
            let i = b * BRICK_CELLS + l;
            emit(w, i, x, y, z, &mut packets);
            if mask & 1 << steady_part(x, y, z) == 0 { continue }
            if x == 0 || y == 0 || x == w.nx - 1 || y == w.ny - 1 { surroundings(w, sky, &light.horizon, &w.cells[i], x, y, z, &mut steady); }
            if z == w.nz - 1 { sky_packets(w, sky, x, y, &mut steady, &mut beams); }
            if !w.cells[i].opaque(&w.subs) {
                for axis in 0..2 {
                    let toward = sky.sun_dir[axis];
                    if toward != 0 && [x, y][axis] == if toward > 0 { 0 } else { [w.nx, w.ny][axis] - 1 } { side_sun(w, sky, x, y, z, axis, &mut beams); }
                    let toward = sky.moon_dir[axis];
                    if sky.moon_uw_m2 > 0 && toward != 0 && [x, y][axis] == if toward > 0 { 0 } else { [w.nx, w.ny][axis] - 1 } { side_moon(w, sky, x, y, z, axis, &mut beams); }
                }
            }
        }
    }
    let dep = Deposits {
        gas: (0..n).map(|_| AtomicI64::new(0)).collect(), solid: (0..n).map(|_| AtomicI64::new(0)).collect(),
        light: (0..n).map(|_| [AtomicI64::new(0), AtomicI64::new(0), AtomicI64::new(0)]).collect(), dose: (0..n).map(|_| AtomicI64::new(0)).collect(), bands: None, implicit: Default::default(), exits: None, ir_out: AtomicI64::new(0),
    };
    let optic = optics(w);
    let mut t = Tally::default();
    let steps = |list: &[Packet], t: &mut Tally| list.iter().map(|p| { let mut k = 0; trace(w, &optic, *p, &dep, t, &mut k); k }).collect();
    Walks {
        packets: steps(&packets, &mut t),
        steady: steps(&steady, &mut t),
        beams: beams.iter().map(|b| { let mut k = Walk { slots, ..Default::default() }; trace_beam(w, &optic, b, &dep, &mut t, &mut k); k }).collect(),
    }
}

/// The end of a tick's radiation, whichever way it travelled: each cell
/// gives up what it emitted and keeps what it absorbed (indices are cell
/// indices), decay is taken from the nuclear store, the flame is spent, and
/// `edge[brick]` = (came in, went out) is booked on that brick's tally.
pub(crate) fn settle(w: &mut World, to_solid: &[i64], to_gas: &[i64], emitted: &[[i64; 2]], decay_heat: &[i64], edge: &[(i64, i64)]) {
    // Each cell's new state depends only on itself and its own entries, so
    // a world without a next-cell buffer (a split window's box) is settled
    // in place: the same arithmetic, with no second copy of its cells. One
    // with a buffer, or with watched bricks (which compare old and new),
    // steps into it as every phase does.
    if w.next.is_empty() && !w.sleep.any_watched {
        let subs = w.subs.clone();
        let (all_awake, any_skip) = (w.sleep.all_awake, w.any_skip);
        let awake = core::mem::take(&mut w.sleep.awake);
        let skip = core::mem::take(&mut w.skip);
        let mut tallies = core::mem::take(&mut w.tallies);
        let run = |b: usize, cells: &mut [Cell], tally: &mut Tally| {
            if !all_awake && !awake[b] { return }
            if any_skip && skip[b] { return }
            for (l, c) in cells.iter_mut().enumerate() { settle_cell(c, b * BRICK_CELLS + l, &subs, to_solid, to_gas, emitted, decay_heat) }
            if let Some(&(i, o)) = edge.get(b) {
                tally.radiation_out += o;
                tally.radiation_in += i;
            }
        };
        #[cfg(feature = "parallel")]
        if crate::world::parallel() {
            use rayon::prelude::*;
            w.cells.par_chunks_mut(BRICK_CELLS).zip(tallies.par_iter_mut()).enumerate().for_each(|(b, (c, t))| run(b, c, t));
        } else {
            for (b, (c, t)) in w.cells.chunks_mut(BRICK_CELLS).zip(tallies.iter_mut()).enumerate() { run(b, c, t) }
        }
        #[cfg(not(feature = "parallel"))]
        for (b, (c, t)) in w.cells.chunks_mut(BRICK_CELLS).zip(tallies.iter_mut()).enumerate() { run(b, c, t) }
        w.sleep.awake = awake;
        w.skip = skip;
        w.tallies = tallies;
        return;
    }
    w.run_phase(|wr, b, out, tally| {
        let base = b * BRICK_CELLS;
        for l in 0..BRICK_CELLS {
            let mut c = wr.cells[base + l];
            settle_cell(&mut c, base + l, &wr.subs, to_solid, to_gas, emitted, decay_heat);
            out[l] = c;
        }
        if let Some(&(i, o)) = edge.get(b) {
            tally.radiation_out += o;
            tally.radiation_in += i;
        }
    });
}

/// One cell's end of the tick's radiation (see [`settle`]).
#[inline]
fn settle_cell(c: &mut Cell, i: usize, subs: &[crate::substance::Substance], to_solid: &[i64], to_gas: &[i64], emitted: &[[i64; 2]], decay_heat: &[i64]) {
    let s = &subs[c.substance as usize];
    if c.nuclear.0 > 0 {
        let decayed = ((c.nuclear.0 as u128 * s.decay_per_tick as u128) >> 64) as i64;
        c.nuclear -= Energy(decayed);
    }
    // Surfaces (opaque cells' outer layer, or airy cells' solid) take
    // what arrived and give what they sent; decay heat stays inside.
    *c.surface_store(subs) += Energy(to_solid[i] - emitted[i][0]);
    if c.has_solid() { c.solid_energy += Energy(decay_heat[i]) } else { c.energy += Energy(decay_heat[i]) }
    // The steady light's share is up to three ticks old: where something
    // solid has come to rest since, it is for air that has gone, and goes
    // to the surface instead (bug 124: with no gas it could never leave).
    let into_gas = Energy(to_gas[i] - emitted[i][1]);
    if into_gas.0 != 0 && c.has_solid() && c.gas_mass().0 == 0 { *c.surface_store(subs) += into_gas } else { c.energy += into_gas }
    c.flame = Energy::ZERO;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Part cloud blends heat, not temperature: clear is Swinbank's sky
    /// (within 2 mK), overcast is the air, and half cloud sends down half
    /// the two's heat between them: σT⁴ of the result within 0.2 % of the mean
    /// of σT_air⁴ and σT_clear⁴, warmer than the mean of the temperatures.
    #[test]
    fn part_cloud_blends_the_skys_heat() {
        let clear = Sky { sun_w_m2: 0, sun_dir: [0, 0, 0], sky_w_m2: 0, moon_uw_m2: 0, moon_dir: [0, 0, 0], clear: true };
        for air in [celsius(-20), celsius(0), celsius(15), celsius(30)] {
            let tc = sky_temperature(&clear, air).0;
            assert!((sky_temperature_cloud(air, 0).0 - tc).abs() <= 2, "clear at {}", air.0);
            assert_eq!(sky_temperature_cloud(air, 1000).0, air.0);
            let half = sky_temperature_cloud(air, 500).0 as f64;
            let (a, c) = (air.0 as f64, tc as f64);
            let want = ((a.powi(4) + c.powi(4)) / 2.0).powf(0.25);
            assert!((half.powi(4) / want.powi(4) - 1.0).abs() < 0.002, "half at {}: {half} vs {want}", air.0);
            assert!(half > (a + c) / 2.0);
            let mut last = 0;
            for n in (0..=1000).step_by(100) { let v = sky_temperature_cloud(air, n).0; assert!(v >= last, "rises with cloud"); last = v; }
        }
    }

    /// A small flame sends its share of light on average, its soot's own
    /// glow included, within 0.02 of 0.30 (2/30): 50 µg of soot at 900 K and
    /// a 500 mJ share, below a few whole infrared quanta a tick. While the
    /// soot's rolled packets came off the share, a tick that rolled high cut
    /// the flame's light to nothing and nothing paid it back: it sent 134 %.
    #[test]
    fn a_small_flame_sends_its_share_of_light_on_average() {
        let mut w = World::new(8, 8, 8, 3, celsius(15));
        let subs = w.subs.clone();
        let mut c = Cell::air(Temperature(900_000), &subs);
        c.gas[crate::substance::Gas::Soot as usize] += Mass(50);
        c.set_temperature(Temperature(900_000), &subs);
        let share = 500_000;
        c.flame = Energy(share);
        w.set(4, 4, 4, c);
        let i = w.idx(4, 4, 4);
        let ticks = 4_000;
        let mut sent = 0i64;
        let mut out = Vec::new();
        for t in 0..ticks {
            w.tick = t;
            out.clear();
            sent += emit(&w, i, 4, 4, 4, &mut out).1;
        }
        let mean = sent as f64 / ticks as f64;
        assert!((mean / share as f64 - 1.0).abs() <= 2.0 / 30.0, "a 500 mJ flame sent {mean:.0} µJ a tick on average");
    }

    /// Bug 85: a packet too big for a light solid gives it a share for
    /// certain, and on average every store gets what packets small enough to
    /// land whole give it: 49 mg of grass, 1 g, and 1 g in smoke and mist, in
    /// infrared and red. Over 300,000 packets each, within 4 standard errors
    /// of the small ones' shares (one lands or doesn't: √(s(1−s)/n)).
    #[test]
    fn a_packet_too_big_for_a_scrap_gives_every_store_its_share_on_average() {
        use crate::substance::{Gas, GRASS};
        let t = celsius(15);
        for (mg, soot, drops) in [(49i64, 0i64, 0i64), (1_000, 0, 0), (1_000, 20_000, 400_000)] { for band in [IR, 1] {
            let mut w = World::new(8, 8, 8, 3, t);
            let subs = w.subs.clone();
            let mut c = Cell::solid_of(GRASS, 1000, 0, t, &subs);
            let all = c.solid_mass().0;
            for m in &mut c.solid { m.0 = m.0 * mg * 1_000 * CELL_VOLUME_ML / 1_000 / all }
            c.gas[Gas::Soot as usize] = Mass(soot);
            c.gas[Gas::Droplets as usize] = Mass(drops);
            c.set_temperature(t, &subs);
            let small = VISIBLE_QUANTUM;
            // Big for this cell, and with its remainder big after it.
            let big = 40 * step_energy(lit_capacity(&c, &subs));
            assert!(too_big(&c, &subs, big) && !too_big(&c, &subs, small));
            w.set(4, 4, 4, c);
            let i = w.idx(4, 4, 4);
            let optic = optics(&w);
            let n = 300_000u64;
            // (solid, gas, met by a visible band), as shares of what was sent.
            let run = |e: i64| -> [f64; 3] {
                let zeros = || (0..w.cells.len()).map(|_| AtomicI64::new(0)).collect::<Vec<_>>();
                let dep = Deposits { gas: zeros(), solid: zeros(), light: (0..w.cells.len()).map(|_| [AtomicI64::new(0), AtomicI64::new(0), AtomicI64::new(0)]).collect(), dose: zeros(), bands: None, implicit: Default::default(), exits: None, ir_out: AtomicI64::new(0) };
                let (mut out, mut k) = (Tally::default(), 0);
                for seed in 0..n {
                    let mut s = Stream(hash(seed, e as u64, band as u64, 0x7e6));
                    let mut pos = centre(4, 4, 4, &mut s);
                    pos[2] = 4 * ONE;
                    let dir = lambert(&mut s, 2, 1);
                    trace(&w, &optic, Packet { pos, dir, energy: e, band: band as u8, bounces: 0, kelvin: 288, stream: Stream(s.next()) }, &dep, &mut out, &mut k);
                }
                let (solid, gas, light) = (dep.solid[i].load(Relaxed), dep.gas[i].load(Relaxed), dep.light[i][0].load(Relaxed));
                assert_eq!(solid + gas + out.radiation_out, e * n as i64, "every µJ lands or leaves");
                [solid, gas, light].map(|v| v as f64 / (e * n as i64) as f64)
            };
            let (a, b) = (run(small), run(big));
            eprintln!("{mg} mg, soot {soot}, drops {drops} µg, band {band}: small {a:.5?}, big {b:.5?}");
            for k in 0..3 {
                // Light met more than once counts again: its share can pass 1.
                let se = 2f64.sqrt() * ((a[k] * (1.0 - a[k]).abs().max(0.25) + 1.0 / n as f64) / n as f64).sqrt();
                assert!((a[k] - b[k]).abs() <= 4.0 * se, "store {k}, {mg} mg, band {band}: {:.5} in big packets, {:.5} in small, se {se:.5}", b[k], a[k]);
            }
        } }
    }

    /// Bug 85: a light scrap sends its heat in lumps that cool it by at most
    /// half a kelvin, and as much of it on average as its area and
    /// temperature say.
    #[test]
    fn a_light_scrap_sends_its_heat_in_small_lumps_and_no_less_of_it() {
        use crate::substance::GRASS;
        let t = celsius(15);
        for mg in [49i64, 300, 1_000] {
            let mut w = World::new(8, 8, 8, 3, t);
            let subs = w.subs.clone();
            let mut c = Cell::solid_of(GRASS, 1000, 0, t, &subs);
            let all = c.solid_mass().0;
            for m in &mut c.solid { m.0 = m.0 * mg * 1_000 * CELL_VOLUME_ML / 1_000 / all }
            c.set_temperature(t, &subs);
            w.set(4, 4, 4, c);
            let i = w.idx(4, 4, 4);
            let expected: i64 = emitters(&c, &subs, 6, t).into_iter().map(|e| unrolled(e.energy(t), e.shares(), e.albedo)).sum();
            let (ticks, mut sent, mut lump, mut out) = (100_000, 0i64, 0, Vec::new());
            for k in 0..ticks {
                w.tick = k;
                out.clear();
                sent += emit(&w, i, 4, 4, 4, &mut out).0;
                lump = lump.max(out.iter().map(|p| p.energy).max().unwrap_or(0));
            }
            let step = lump as f64 * 1e6 / lit_capacity(&c, &subs) as f64;
            let mean = sent as f64 / ticks as f64;
            // One lump or none a tick, at worst: √(expected × lump / ticks).
            let se = (expected as f64 * lump as f64 / ticks as f64).sqrt();
            eprintln!("{mg} mg: {mean:.1} µJ a tick, expected {expected}, se {se:.1}; the biggest lump cools it {step:.0} mK");
            assert!(step <= QUANTUM_STEP_MK as f64, "a lump cools it {step:.0} mK");
            assert!((mean - expected as f64).abs() <= 4.0 * se, "{mg} mg sent {mean:.1} µJ a tick, expected {expected}");
        }
    }

    /// A packet that crosses a clear brick in one step and is reflected by
    /// a wall just beyond it walks on from the cell before the wall (not
    /// the cell the step began in), with the step cap near (so its next
    /// steps are cell by cell) or far; its energy all lands somewhere.
    #[test]
    fn a_packet_reflected_after_a_brick_wide_step_walks_on_from_beside_the_wall() {
        let mut w = World::new(32, 16, 16, 3, celsius(18));
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
        for z in 0..16 { for y in 0..16 { w.set(16, y, z, stone) } }
        let optic = optics(&w);
        assert!(optic.clear_brick[w.idx(8, 0, 0) / BRICK_CELLS] && optic.clear_brick[w.idx(8, 8, 8) / BRICK_CELLS]);
        assert!(optic.cell[w.idx(16, 4, 4)] & OPTIC_OPAQUE != 0);
        let n = w.cells.len();
        let mut reflected = 0;
        for cap in [26, 30, 40, MAX_STEPS] {
            for seed in 0..300u64 {
                let mut s = Stream(hash(seed, cap as u64, 0, 0x7e5));
                let pos = [8 * ONE + s.below(ONE as u64) as i64, 4 * ONE + s.below(8 * ONE as u64) as i64, 4 * ONE + s.below(8 * ONE as u64) as i64];
                let p = Packet { pos, dir: lambert(&mut s, 0, 1), energy: 1_000_000, band: IR as u8, bounces: 0, kelvin: 1_000, stream: Stream(s.next()) };
                let dep = Deposits {
                    gas: (0..n).map(|_| AtomicI64::new(0)).collect(), solid: (0..n).map(|_| AtomicI64::new(0)).collect(),
                    light: (0..n).map(|_| [AtomicI64::new(0), AtomicI64::new(0), AtomicI64::new(0)]).collect(), dose: (0..n).map(|_| AtomicI64::new(0)).collect(), bands: None, implicit: Default::default(), exits: None, ir_out: AtomicI64::new(0),
                };
                let (mut t, mut k) = (Tally::default(), 0);
                trace_capped(&w, &optic, p, &dep, &mut t, &mut k, cap);
                let wall: i64 = (0..16).flat_map(|z| (0..16).map(move |y| (y, z))).map(|(y, z)| dep.solid[w.idx(16, y, z)].load(Relaxed)).sum();
                if wall == 0 { reflected += 1 }
                let landed: i64 = dep.solid.iter().chain(dep.gas.iter()).map(|a| a.load(Relaxed)).sum::<i64>() + t.radiation_out;
                assert_eq!(landed, 1_000_000, "cap {cap}, seed {seed}");
            }
        }
        assert!(reflected > 0, "no packet was reflected");
    }
}
