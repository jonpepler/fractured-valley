//! Moving air: buoyancy, wind and a pressure solve (Stam's stable fluids),
//! on a grid of blocks of 2×2×2 cells (20 cm at 10 cm cells).
//!
//! The flow carries no energy of its own in the books (brief 06, decision 2):
//! air at 1 m/s in a cell has ~0.6 mJ of motion against ~300 J of heat, and a
//! pressure projection doesn't conserve motion anyway. The flow only says
//! *where* gas goes; `transport::advect` moves it, conserving every
//! milligram and joule. A test checks the motion stays negligible next to
//! the heat it moves.
//!
//! Hot air is lighter, so it rises (Boussinesq buoyancy). Wind enters from the
//! box's sides. A pressure solve then makes the flow go around solid matter
//! and pull fresh air in under a plume, rather than piling up.

use crate::rng::hash;
use crate::substance::{GRASS, LEAVES};
use crate::transport::FaceVelocity;
use crate::world::{World, TICK};

/// Cells along a block's edge: 2 (20 cm blocks at 10 cm cells). Experiments
/// can set it at build time to 4 or 8 (`FV_WIND_FR=4`): the flow's
/// resolution only steers where gas goes, so the books hold at any value
/// (research/fluid-audit-2026-11-29). fv-gpu's kernels assume 2.
pub const FR: usize = parse_fr(option_env!("FV_WIND_FR"));
/// Cells in a block.
const FR3: i64 = (FR * FR * FR) as i64;

const fn parse_fr(v: Option<&str>) -> usize {
    let Some(v) = v else { return 2 };
    let b = v.as_bytes();
    assert!(b.len() == 1 && (b[0] == b'2' || b[0] == b'4' || b[0] == b'8'), "FV_WIND_FR must be 2, 4 or 8 (a divisor of the 8-cell brick)");
    (b[0] - b'0') as usize
}
/// A block's face, mm².
const BLOCK_FACE_MM2: i64 = (FR * FR) as i64 * crate::substance::FACE_MM2;
/// Gravity, mm/s².
const G: i64 = 9_807;
/// Share of motion kept each tick (eddy viscosity), out of 256.
pub const KEEP: i64 = 245;
/// The same in air sheltered from the wind (exposure 0), linear in the
/// exposure between: sub-grid drag from walls and furnishings, which a
/// 20 cm block doesn't resolve, damps sheltered air faster than open air.
/// Air through a single opening exchanges only about Q ≈ 0.025·A·U (A the
/// opening's area, U the wind: BS 5925:1991, after Warren & Parkins 1985,
/// single-sided ventilation), a few mm/s on average in a room 3 m deep
/// behind a 0.4 × 0.8 m door in a 0.5 m/s wind. `FV_KEEP_INDOORS` sets it
/// at build time for measurements (it is `KEEP` to switch it off).
pub const KEEP_INDOORS: i64 = parse_keep(option_env!("FV_KEEP_INDOORS"), 230);
const fn parse_keep(v: Option<&str>, default: i64) -> i64 {
    let Some(v) = v else { return default };
    let b = v.as_bytes();
    let (mut i, mut n) = (0, 0i64);
    while i < b.len() { assert!(b[i] >= b'0' && b[i] <= b'9', "FV_KEEP_INDOORS must be a whole number"); n = n * 10 + (b[i] - b'0') as i64; i += 1 }
    assert!(n <= 256, "FV_KEEP_INDOORS is out of 256");
    n
}
/// The share kept at a face whose two blocks' exposures sum to `e2` (of 2 × EXPOSE_ONE).
pub fn keep_at(e2: i64) -> i64 { KEEP_INDOORS + (KEEP - KEEP_INDOORS) * e2 / (2 * EXPOSE_ONE) }
/// The coarse level's, between its own `keep_open` (four ticks' worth) where
/// exposed and four ticks of `KEEP_INDOORS` sheltered.
pub fn keep_at_coarse(e2: i64, keep_open: i64) -> i64 {
    let k = KEEP_INDOORS;
    let shut = k * k / 256 * k / 256 * k / 256;
    shut + (keep_open - shut) * e2 / (2 * EXPOSE_ONE)
}
/// Rounds of the pressure solve each tick (each a red and a black half,
/// [`red_black_sor`]). It starts from the last tick's pressure (a plume's
/// draw changes little from one tick to the next).
pub const PRESSURE_ROUNDS: usize = 10;
/// Extra corrections (each an aggregate correction and its rounds) of a
/// new window's first pressure solve, which has no last tick's to start from.
pub const FRESH_CYCLES: usize = 6;
/// Fewer blocks than this are worked on one thread: each block's work is
/// small (the pressure solve's 20 sweeps a tick each touch a block's six
/// neighbours), and handing it to the pool costs more than it saves,
/// above all in the browser, where every hand-off wakes a Web Worker.
/// The result is the same either way.
#[cfg(feature = "parallel")]
const PAR_MIN: usize = 4096;
/// The pressure solve's over-relaxation, in quarters: ω = 7/4.
pub const OVER_RELAX: i64 = 7;
/// The pressure is kept in 1/16 mm/s: a velocity correction under 1 mm/s
/// still moves the pressure, so the over term's push on small anomalies
/// (under ~0.2 %) is not lost to rounding (issue #36).
pub const PRESSURE_UNIT: i64 = 16;
/// The over term asks a block to send out its excess gas over this many
/// ticks (a sixth each tick). At half a tick, with the solve now reaching
/// its targets, a room open only through its door breathed through it in
/// a growing oscillation (issue #36). At four, a hut open through a 10 cm
/// hole rang through it undamped (±213 mm/s in the hole, 1.65 s a swing):
/// the over term is the spring of a loop whose mass is the air kept moving
/// in the hole, and the solve moves a nearly closed room's pressure level
/// only slowly, so its push at the hole lags the room's excess by about
/// four ticks; a spring that lags feeds the swing, the more the stiffer
/// it is, faster than the eddy damping and the hole's loss
/// ([`orifice_drag`]) take it out. Six softens the spring enough that the
/// hut rings down (±8 mm/s by 30 s). It works around the lag rather than
/// removing it: the real fix is a solve that moves a nearly closed room's
/// level as fast as an open one's (#49). The coarse level keeps four of
/// its own steps (`levels::OVER_STEPS`).
pub const OVER_TICKS: i64 = 6;
/// The fastest a face of the flow carries air, mm/s: a 5 m/s wind's gusts
/// (±40 %, 7 m/s) with room. (At 3.8 m/s, the box's sides took a 5 m/s
/// wind's gusts while the faces inside were held under them, and the air
/// piled up at the windward side; #36b.)
pub const MAX_SPEED: i64 = 7_600;
/// The strongest wind a checkpoint or save may say there is, mm/s, along
/// each axis: 100 m/s. The box's sides carry the wind as it is, beyond
/// [`MAX_SPEED`] (`face_of`), and a window's new blocks start from those
/// faces (`Levels::update_window`), so a saved flow's velocity is within it
/// too. (A bound on what is read, not a rule of the flow.)
pub const MAX_WIND: i64 = 100_000;
/// The largest pressure a checkpoint or save may give a flow block (1/16
/// mm/s), either way: 2^44. The solve sums six faces' `p · k`, each `k` at
/// most 1 000 (a face's give, per mille) × 64 (its open area: an 8-cell
/// block's face, `FV_WIND_FR=8`; the coarse flow's `FLOW_FACES` is 64 too),
/// so a block past 2^44 would carry it past an i64 (2^63 / 384 000 is
/// 2.4 × 10^13): a flow that had got there was already overflowing. A real
/// one is far within it: neighbours differ by at most what turns a face
/// past [`MAX_SPEED`], 7 600 × 16 × 1 000 / give (at the least give, 1),
/// some 1.2 × 10^8, and the box's sides and top are at zero pressure, at
/// most 32 768 blocks away (65 536 cells at 2 a block): 4 × 10^12, under
/// 2^42. (A bound on what is read, not a rule of the flow.)
pub const MAX_PRESSURE: i64 = 1 << 44;
/// The most sub-steps of air motion a tick takes: eight of 10 cm, 16 m/s of
/// outflow from a cell (two faces at [`MAX_SPEED`]), so a smaller cell takes
/// more (each carries at most one cell's worth: speed·dt/dx ≤ 1). A tick
/// takes as few as its flow allows (`transport::advect_steps`): one or two
/// in a breeze or a fire's plume.
pub const ADVECT_STEPS: i64 = 8 * 100 / crate::substance::CELL_MM;
/// The most the wind at the box's sides changes its average in a tick, mm/s
/// along each axis (#36b): 0.5 m/s², so 0.5 to 5 m/s comes in over 9 s.
/// At once, the air inside, still at the old wind, was pushed by the new
/// wind's pressure at the sides and piled up there (10 % at 5 m/s).
pub const WIND_RAMP: i64 = 100;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Flow {
    pub cx: usize,
    pub cy: usize,
    pub cz: usize,
    /// Velocity across each block's + faces, mm/s: [x, y, z] per block.
    pub vel: Vec<[i32; 3]>,
    /// Prevailing wind at the box's sides, mm/s [x, y] (this tick, with gusts).
    pub wind: [i64; 2],
    /// The wind's average, mm/s [x, y]: the scene sets it.
    pub wind_mean: [i64; 2],
    /// The average as the box's sides have it (#36b): it eases toward
    /// `wind_mean` by at most [`WIND_RAMP`] a tick ([`Flow::tick_wind`]),
    /// so a change of wind comes in over seconds; `None` before the first
    /// tick (the box starts in `wind_mean` itself).
    pub wind_now: Option<[i64; 2]>,
    /// Last tick's pressure per block, where this tick's solve starts.
    pub pressure: Vec<i64>,
    /// A window of the world instead of the whole box (the sparse pool,
    /// [`crate::levels`]): where it sits, and the coarse flow beyond it.
    /// `None`: the whole box, as always.
    pub edge: Option<Box<FlowEdge>>,
    /// Derived from the cells' openness, kept while it is unchanged
    /// (recomputed only when the terrain changes): how exposed each block
    /// is to the box's wind ([`exposure`]).
    pub exposure: Exposure,
    /// Derived from the cells' openness, kept while it is unchanged: the
    /// pressure solve's coarse correction ([`Aggregates`]).
    pub agg: Aggregates,
}

/// Each block's distance, in blocks, from air the box's wind reaches (see
/// [`exposure`]), and the open cells it was worked out from. Derived, not
/// state: it is a function of the cells' openness, so it is never compared
/// or hashed (two flows are equal whatever their caches hold).
#[derive(Clone, Debug, Default)]
pub struct Exposure { key: (Vec<u64>, Vec<u8>), pub dist: Vec<u8> }
impl PartialEq for Exposure { fn eq(&self, _: &Exposure) -> bool { true } }
impl Eq for Exposure {}
impl core::hash::Hash for Exposure { fn hash<H: core::hash::Hasher>(&self, _: &mut H) {} }

/// What a block's cells give the flow ([`Measure::block`]): its open cells'
/// mean temperature, mK, its open cells (a bit each), the gas it holds
/// beyond what fits (as a volume, mL), its fuel beds' drag, 1/m × 1000 (see
/// [`bed_drag`]), and the leaves' own, by layer from the bottom, as
/// [`leaf_fade`] counts it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Gathered { pub temp: i64, pub mask: u64, pub over: i64, pub drag: i64, pub leaf: [i64; FR] }

/// What a flow's cells are measured against (its first cell in the box, `o`).
pub struct Measure<'a> {
    w: &'a World,
    o: [usize; 3],
    /// A cell's volume of fresh air, µg.
    fresh: i64,
    /// A generated world: the background each cell is measured against
    /// ([`crate::gen::Generator::quiet_gas`], what the generator makes of
    /// its matter), measured once per height for open air (a whole cell
    /// of gas room, no water: most cells), and per cell for the rest.
    air_bg: Vec<(i64, i64)>,
}

impl<'a> Measure<'a> {
    /// For a flow of `cz` blocks' height.
    pub fn new(w: &'a World, o: [usize; 3], cz: usize) -> Measure<'a> {
        let mut m = Measure { w, o, fresh: crate::substance::FRESH_AIR.iter().map(|m| m.0).sum(), air_bg: Vec::new() };
        if let Some(g) = w.gen.as_ref() {
            let z0 = g.corner[2] as i64 * crate::world::B as i64;
            m.air_bg = (0..cz * FR).map(|lz| {
                let (t, mass) = g.gen.quiet_gas(crate::substance::CELL_VOLUME_ML, false, z0 + (o[2] + lz) as i64);
                m.gas(t.0, mass, crate::substance::CELL_VOLUME_ML, w.reference(o[2] + lz / FR * FR))
            }).collect();
        }
        m
    }

    /// The background's open air at each height of the flow (none but in a
    /// generated world): its temperature and the gas beyond what fits.
    pub fn air(&self) -> &[(i64, i64)] { &self.air_bg }

    /// A cell's gas measured against the reference air `(t_ref, fresh_ref)`
    /// of a cell's gas room of `ml` mL: its temperature (at least 1 mK) and
    /// the gas beyond what fits at it, as millilitres of fresh air.
    #[inline]
    fn gas(&self, t: i64, mass: i64, ml: i64, (t_ref, fresh_ref): (crate::units::Temperature, i64)) -> (i64, i64) {
        // Gas below 0 K is impossible (`World::first_impossible`): a
        // debug build stops here. Under 1 mK it is measured at 1 mK.
        debug_assert!(t >= 0 || mass == 0, "flow measured gas at {t} mK: an impossible state (see first_impossible)");
        let t = t.max(1);
        let fits = crate::units::div_i128(fresh_ref as i128 * ml as i128 * t_ref.0 as i128, crate::substance::CELL_VOLUME_ML as i128 * t as i128) as i64;
        (t, (mass - fits) * crate::substance::CELL_VOLUME_ML / self.fresh.max(1))
    }

    /// Block (x, y, z) of the flow, its cells given by `cell(x, y, z)` (cells of the box).
    #[inline]
    pub fn block<F: Fn(usize, usize, usize) -> crate::cell::Cell>(&self, [x, y, z]: [usize; 3], cell: &F) -> Gathered {
        let (w, o) = (self.w, self.o);
        let bgen = w.gen.as_ref().map(|g| (&g.gen, g.corner[2] as i64 * crate::world::B as i64));
        let (mut sum, mut cnt, mut over, mut dr) = (0i64, 0i64, 0i64, 0i64);
        let mut leaf = [0i64; FR];
        let rf = if w.gen.is_some() { w.reference(o[2] + z * FR) } else { (w.ambient, self.fresh) };
        // A generated world: each cell is also measured as its background,
        // and the block counts only how far it is off that, as the coarse
        // flow does, so still background air stays still when refined (it
        // isn't all at the lapse-rate air's temperature and humidity:
        // ground, its pores and the air in grass differ).
        let (mut bsum, mut bover, mut mask) = (0i64, 0i64, 0u64);
        for d in 0..FR3 as usize {
            let (cx_, cy_, cz_) = (o[0] + x * FR + d % FR, o[1] + y * FR + d / FR % FR, o[2] + z * FR + d / (FR * FR));
            let c = &cell(cx_, cy_, cz_);
            if crate::transport::carries(c, &w.subs) { mask |= 1 << d }
            if !c.permeable(&w.subs) { continue }
            dr += bed_drag(c, &w.subs);
            leaf[d / (FR * FR)] += leaf_drag(c, &w.subs);
            let ml = c.gas_volume_ml(&w.subs);
            let (t, ov) = self.gas(c.gas_temperature().0, c.gas_mass().0, ml, rf);
            sum += t;
            cnt += 1;
            over += ov;
            if let Some((g, z0)) = bgen {
                let water = c.open_water();
                let (tb, ob) = if !water && ml == crate::substance::CELL_VOLUME_ML { self.air_bg[cz_ - o[2]] } else { let (t, m) = g.quiet_gas(ml, water, z0 + cz_ as i64); self.gas(t.0, m, ml, rf) };
                bsum += tb;
                bover += ob;
            }
        }
        let temp = if cnt == 0 { w.ambient.0 } else if bgen.is_some() {
            // Against its own background, as if that were the ambient.
            (sum - bsum) / cnt + w.ambient.0
        } else { sum / cnt };
        // (At most 16 bits a layer, as the coarse level and the shader keep it.)
        Gathered { temp, mask, over: over - bover, drag: dr / FR3, leaf: leaf.map(|l| layer(l.min(0xffff), FR * FR)) }
    }
}

/// Where a windowed [`Flow`] sits and what is beyond its sides: the box's
/// own edges (wind, closed floor, free top) where it reaches them, and
/// elsewhere the coarse flow, as a boundary condition (its velocity across
/// the window's faces, and open air at zero pressure).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FlowEdge {
    /// The window's first cell in the box (whole bricks).
    pub origin: [i64; 3],
    /// Whether each side (−x, +x, −y, +y, −z, +z) is the box's own edge.
    pub domain: [bool; 6],
    /// The coarse level's flow (as of the current coarse step).
    pub coarse: crate::levels::CoarseFlow,
    /// The other windows' flows (the sparse pool's other clusters), each
    /// with its own edge; held by the first window's.
    pub others: Vec<Flow>,
    /// The window's cells (lo, hi exclusive, in the box) where that isn't the
    /// flow's box: a window whose air another's flow covers has a flow of
    /// no blocks. (A save from before 29 Dec 2026 may bring a split window's
    /// flow that reaches a brick beyond it and gives the transport only its
    /// core's faces; the next tick's `Levels::update_window` joins them.)
    /// None: its whole box.
    pub core: Option<[[i64; 3]; 2]>,
}

impl FlowEdge {
    /// The coarse flow's velocity across the + face of cell (x, y, z) of
    /// the box along `axis` (linear inside a coarse cell, as `Flow::face`).
    pub fn cell_face(&self, x: i64, y: i64, z: i64, axis: usize) -> i64 {
        let r = crate::levels::R as i64;
        let p = [x, y, z];
        let c = p.map(|v| v.div_euclid(r));
        let k = (p[axis] + 1).rem_euclid(r);
        if k == 0 { return self.coarse.cell_face(c[0], c[1], c[2], axis) }
        let mut lo = c;
        lo[axis] -= 1;
        (self.coarse.cell_face(c[0], c[1], c[2], axis) * k + self.coarse.cell_face(lo[0], lo[1], lo[2], axis) * (r - k)) / r
    }
}

impl Flow {
    pub fn new(w: &World) -> Flow {
        // A pool's flow covers its windows, set by the levels (none yet).
        let (cx, cy, cz) = if w.index.full { (w.nx / FR, w.ny / FR, w.nz / FR) } else { (0, 0, 0) };
        Flow { cx, cy, cz, vel: vec![[0; 3]; cx * cy * cz], wind: [0, 0], wind_mean: [500, 120], wind_now: None, pressure: vec![0; cx * cy * cz], edge: None, exposure: Exposure::default(), agg: Aggregates::default() }
    }

    #[inline]
    fn ci(&self, x: usize, y: usize, z: usize) -> usize { (z * self.cy + y) * self.cx + x }

    /// Where [`exposure`] starts, per block (its distance there, or
    /// `EXPOSE_REACH` for none): open blocks with an open path straight up
    /// out of the top (each face up through the column open) or an open
    /// face on a side, or on the floor where that is inside the box
    /// (`open_floor`). Out of the box's own top and sides the wind is there
    /// (0). Out of a window's side, top or floor inside the box, as exposed
    /// as the coarse level's block beyond (its distance in 80 cm blocks,
    /// four 20 cm blocks each, as (1/4)⁴ there is a quarter per 20 cm here):
    /// air sealed indoors stays still on the sparse pool as in the whole
    /// box, wherever the window's edge falls.
    ///
    /// (Relaxing to rest everywhere, a box whose sides take the pressure
    /// solve's push lost the wind it was given: inside it the air moved at a
    /// third of the wind; issue #36.)
    pub fn expose_seed(&self, open: &[bool], area: &[[i64; 6]], open_floor: bool) -> Vec<u8> {
        let (n, none) = ([self.cx, self.cy, self.cz], EXPOSE_REACH as u8);
        let e = self.edge.as_deref();
        let domain = e.map_or([true; 6], |e| e.domain);
        let beyond = |p: [usize; 3], side: usize| -> u8 {
            let Some(e) = e.filter(|_| !domain[side]) else { return 0 };
            let (axis, up) = (side / 2, side % 2 == 1);
            let mut c = [0i64; 3];
            for a in 0..3 { c[a] = e.origin[a] + (p[a] * FR) as i64 }
            if up { c[axis] += FR as i64 } else { c[axis] -= 1 }
            let b = c.map(|v| v.div_euclid(crate::world::B as i64));
            e.coarse.exposure_at(b).map_or(none, |d| (d as usize * 4).min(none as usize) as u8)
        };
        let mut seed = vec![none; open.len()];
        for y in 0..n[1] { for x in 0..n[0] {
            // The open path down from the top, while each face up is open.
            let mut sky = Some(beyond([x, y, n[2] - 1], 5));
            for z in (0..n[2]).rev() {
                let i = self.ci(x, y, z);
                if !open[i] || area[i][5] == 0 { sky = None }
                if !open[i] { continue }
                let p = [x, y, z];
                let mut d = sky.unwrap_or(none);
                let on = [x == 0, x + 1 == n[0], y == 0, y + 1 == n[1], z == 0 && open_floor];
                for side in 0..5 { if on[side] && area[i][side] > 0 { d = d.min(beyond(p, side)) } }
                seed[i] = d;
            }
        }}
        seed
    }

    /// What the flow keeps while its blocks' open cells (`masks`) stay as
    /// they are: how exposed each block is to the wind ([`Flow::expose_seed`]:
    /// in a window, as exposed as the coarse level is beyond its sides, top
    /// and floor inside the box), and the pressure solve's coarse correction.
    /// Each worked out again only when those, or that, have changed.
    fn derive(&mut self, masks: &[u64], open: &[bool], area: &[[i64; 6]]) {
        let n = [self.cx, self.cy, self.cz];
        let ci = |x: usize, y: usize, z: usize| (z * n[1] + y) * n[0] + x;
        let open_floor = self.edge.as_ref().is_some_and(|e| !e.domain[4]);
        let seed = self.expose_seed(open, area, open_floor);
        if self.exposure.key.0 != masks || self.exposure.key.1 != seed || self.exposure.dist.len() != masks.len() {
            let dist = exposure(&seed, open, area, n, &ci);
            self.exposure = Exposure { key: (masks.to_vec(), seed), dist };
        }
        if self.agg.key != masks || self.agg.len() == 0 {
            self.agg = build_aggregates(open, area, n, open_floor, &ci);
            self.agg.key = masks.to_vec();
        }
    }

    /// [`Flow::derive`] from the masks alone, for a port of the step: it
    /// reads `exposure` and `agg` then.
    pub fn derive_from(&mut self, masks: &[u64]) {
        let n = [self.cx, self.cy, self.cz];
        let open_floor = self.edge.as_ref().is_some_and(|e| !e.domain[4]);
        let open: Vec<bool> = masks.iter().map(|&m| m != 0).collect();
        let area = self.per_block(&self.coordinates(), |_, x, y, z| open_area(masks, n, [x, y, z], open_floor));
        self.derive(masks, &open, &area);
    }

    /// The coarse flow across the + face of block `p` (window blocks) along `axis`.
    #[cold]
    fn window_bc(&self, e: &FlowEdge, p: [i64; 3], axis: usize) -> i64 {
        let fr = FR as i64;
        let mut c = [0i64; 3];
        for k in 0..3 { c[k] = e.origin[k] + p[k] * fr + if k == axis { fr - 1 } else { 0 } }
        e.cell_face(c[0], c[1], c[2], axis)
    }

    /// Velocity across the + face of block (x, y, z) along `axis`, where the
    /// block may be −1 (the box's lower edge) or the last block (upper edge).
    #[inline]
    pub fn block_face(&self, x: i64, y: i64, z: i64, axis: usize) -> i64 { self.face_of(x, y, z, axis, true) }

    /// [`Flow::block_face`]; on the box's sides, with the last solve's push
    /// across them (`pushed`) or as given (the wind).
    #[inline]
    fn face_of(&self, x: i64, y: i64, z: i64, axis: usize, pushed: bool) -> i64 {
        let n = [self.cx as i64, self.cy as i64, self.cz as i64];
        let p = [x, y, z];
        // Faces on the box's edge: the wind at the sides, closed at the floor, free at the top.
        if p[axis] < 0 || p[axis] >= n[axis] - 1 {
            // A window's side inside the box: the coarse flow there.
            if let Some(e) = &self.edge {
                if !e.domain[axis * 2 + (p[axis] >= 0) as usize] { return self.window_bc(e, p, axis) }
            }
            if axis == 2 {
                if p[axis] < 0 { return 0 }
                return self.vel[self.ci(x as usize, y as usize, z as usize)][2] as i64;
            }
            let given = self.wind[axis];
            if !pushed { return given }
            // The pressure solve counts open air at zero pressure beyond the
            // box's sides, so a side takes the solve's push as any face does:
            // the wind less the pressure inside on a lower side, plus it on
            // an upper. (Held at the wind, the sides fed the edge blocks a
            // divergence the solve took to drain through them, and the air
            // beside them ran tens of per cent from its background.)
            let mut q = p;
            q[axis] = q[axis].clamp(0, n[axis] - 1);
            let Some(&pr) = self.pressure.get(self.ci(q[0] as usize, q[1] as usize, q[2] as usize)) else { return given };
            let m = MAX_SPEED.max(given.abs());
            let pr = pr / PRESSURE_UNIT;
            return (if p[axis] < 0 { given - pr } else { given + pr }).clamp(-m, m);
        }
        self.vel[self.ci(x as usize, y as usize, z as usize)][axis] as i64
    }

    /// `f(i, x, y, z)` for every block `i` at (x, y, z), in block order (on
    /// worker threads with the `parallel` feature: each block's value depends
    /// only on the arrays the loop reads, so any split gives the same bits).
    fn per_block<T: Send>(&self, at_xyz: &[[u16; 3]], f: impl Fn(usize, usize, usize, usize) -> T + Sync) -> Vec<T> {
        let n = at_xyz.len();
        let at = |i: usize| { let [x, y, z] = at_xyz[i]; f(i, x as usize, y as usize, z as usize) };
        #[cfg(feature = "parallel")]
        {
            use rayon::prelude::*;
            if crate::world::parallel() && n >= PAR_MIN {
                return (0..n).into_par_iter().with_min_len(64).map(at).collect();
            }
        }
        (0..n).map(at).collect()
    }

    /// Every block's (x, y, z), in block order.
    fn coordinates(&self) -> Vec<[u16; 3]> {
        let mut out = Vec::with_capacity(self.cx * self.cy * self.cz);
        for z in 0..self.cz { for y in 0..self.cy { for x in 0..self.cx { out.push([x as u16, y as u16, z as u16]) } } }
        out
    }

    /// One tick of air motion, from the cells' temperatures and solidity.
    pub fn step(&mut self, w: &World) { self.tick_wind(w); self.step_with(w, |x, y, z| *w.get(x, y, z)) }

    /// Every window's flow (a sparse pool's), each from `cell`, all in
    /// this tick's wind (a change of wind reaches every window at once).
    ///
    /// `held(x, y, z)`: whether the cell is in a brick the coarse level
    /// holds (no 10 cm cells). The window's solve asks no outflow of its
    /// blocks' gas beyond what fits there: the coarse level sends that out
    /// itself, and its ghosts show it only as of the coarse step's start,
    /// so the window, asking for it every tick on that stale excess, drew
    /// a coarse cell four times too far and the next step back, growing
    /// (66–126 %, WO31 bug 19).
    /// The whole box's flow under the levels (no windows: one window over
    /// the box, as a sparse pool holding every brick): `step_windows`'
    /// rules.
    pub fn step_levels<F: Fn(usize, usize, usize) -> crate::cell::Cell + Sync, H: Fn(usize, usize, usize) -> bool + Sync>(&mut self, w: &World, cell: F, held: H) {
        self.tick_wind(w);
        self.step_held(w, &cell, Some(&held));
    }

    pub fn step_windows<F: Fn(usize, usize, usize) -> crate::cell::Cell + Sync, H: Fn(usize, usize, usize) -> bool + Sync>(&mut self, w: &World, cell: F, held: H) {
        self.tick_wind(w);
        self.step_held(w, &cell, Some(&held));
        let (wind, wind_mean, wind_now) = (self.wind, self.wind_mean, self.wind_now);
        // (A flow of no blocks: another window's covers its air.)
        if let Some(e) = self.edge.as_mut() { for o in e.others.iter_mut() {
            (o.wind, o.wind_mean, o.wind_now) = (wind, wind_mean, wind_now);
            if !o.vel.is_empty() { o.step_held(w, &cell, Some(&held)) }
        } }
    }

    /// This tick's wind at the box's sides (`wind`, from `wind_now`): the
    /// average eases toward `wind_mean` by at most [`WIND_RAMP`] along each
    /// axis, then slow gusts of ±40 %. Once a tick, before the flow's step
    /// (`step` and `step_windows` call it; fv-gpu's flow too).
    pub fn tick_wind(&mut self, w: &World) -> [i64; 2] {
        let now = match self.wind_now {
            None => self.wind_mean,
            Some(n) => core::array::from_fn(|k| n[k] + (self.wind_mean[k] - n[k]).clamp(-WIND_RAMP, WIND_RAMP)),
        };
        self.wind_now = Some(now);
        let g = (hash(w.seed, w.tick / 40, 0, 0x91) % 801) as i64 - 400;
        self.wind = [now[0] + now[0] * g / 1000, now[1] + now[1] * g / 1000];
        self.wind
    }

    /// The average wind the box's sides have now (`wind_now`, or before the
    /// first tick `wind_mean`).
    pub fn wind_base(&self) -> [i64; 2] { self.wind_now.unwrap_or(self.wind_mean) }

    /// [`Flow::step`] with the cells given by `cell(x, y, z)` (cells of
    /// the box; a window's are offset by its origin), for a sparse pool
    /// whose window holds coarse bricks without 10 cm cells.
    pub fn step_with<F: Fn(usize, usize, usize) -> crate::cell::Cell + Sync>(&mut self, w: &World, cell: F) {
        self.step_held(w, cell, None::<&fn(usize, usize, usize) -> bool>)
    }

    /// [`Flow::step_with`] under the levels (`held` given): asking no
    /// outflow of the excess gas of blocks in bricks `held` says the coarse
    /// level holds (see `step_windows`), and a new flow's first solve
    /// corrected further (`FRESH_CYCLES`).
    pub fn step_held<F: Fn(usize, usize, usize) -> crate::cell::Cell + Sync, H: Fn(usize, usize, usize) -> bool + Sync>(&mut self, w: &World, cell: F, held: Option<&H>) {
        let (cx, cy, cz) = (self.cx, self.cy, self.cz);
        let o = self.edge.as_ref().map_or([0; 3], |e| e.origin.map(|v| v as usize));
        let open_floor = self.edge.as_ref().is_some_and(|e| !e.domain[4]);
        let free_top = self.edge.as_ref().is_none_or(|e| e.domain[5]);
        // Each block's (x, y, z), so the loops below needn't divide for it.
        let xyz = self.coordinates();
        // Wind: this tick's, as `tick_wind` left it.
        // Each block's mean temperature over its open cells, openness, how
        // much gas it holds beyond what fits, drag and leaves ([`Measure`]).
        let measure = Measure::new(w, o, cz);
        let gathered = self.per_block(&xyz, |_, x, y, z| { let g = measure.block([x, y, z], &cell); (g.temp, g.mask, g.over, g.drag, g.leaf) });
        let temp: Vec<i64> = gathered.iter().map(|g| g.0).collect();
        // A block is open if air is carried through any of its cells; each
        // of its faces lets air through its open part, so it carries its
        // velocity × open area ([`open_area`]): the divergence and the
        // pressure solve count each face by its area, as carrying does.
        let masks: Vec<u64> = gathered.iter().map(|g| g.1).collect();
        let open: Vec<bool> = masks.iter().map(|&m| m != 0).collect();
        let area: Vec<[i64; 6]> = self.per_block(&xyz, |_, x, y, z| open_area(&masks, [cx, cy, cz], [x, y, z], open_floor));
        self.derive(&masks, &open, &area);
        let exposed: Vec<i64> = self.exposure.dist.iter().map(|&d| EXPOSED[d as usize]).collect();
        let over_ml: Vec<i64> = gathered.iter().map(|g| g.2).collect();
        let drag: Vec<i64> = gathered.iter().map(|g| g.3).collect();
        // How much of the wind's push reaches each block: its exposure, less
        // what the leaves above take ([`leaf_fade`], the mean of its layers).
        let pushed: Vec<i64> = if gathered.iter().all(|g| g.4 == [0; FR]) && self.edge.is_none() { exposed.clone() } else {
            let mut pushed = exposed.clone();
            for y in 0..cy { for x in 0..cx {
                // (Out of a window's top inside the box: the coarse level's leaves.)
                let mut s = self.edge.as_ref().filter(|_| !free_top).map_or(0, |e| e.coarse.leaves_above([o[0] + x * FR, o[1] + y * FR, o[2] + cz * FR]));
                for z in (0..cz).rev() {
                    let i = self.ci(x, y, z);
                    if s == 0 && gathered[i].4 == [0; FR] { continue }
                    let mut f = 0;
                    for l in gathered[i].4.iter().rev() { f += leaf_fade(s + l); s += 2 * l }
                    pushed[i] = exposed[i] * (f / FR as i64) / FADE_ONE;
                }
            }}
            pushed
        };
        let amb = w.ambient.0;
        // Air carries its own motion (Stam's self-advection): a face's
        // velocity is what arrives there from upstream, so air near the
        // ground starts from rest and a plume speeds up as it rises, drawing
        // air in along its height rather than all at its foot.
        self.vel = self.carried(&xyz);
        // Forces: buoyancy on vertical faces, damping, and a little turbulence
        // in hot air so plumes flicker and break rather than stand still.
        // Also how freely each block's + faces let air through (permille).
        let forced = self.per_block(&xyz, |i, x, y, z| {
            let mut vel = self.vel[i];
            let mut give_face = [1_000i64; 3];
            for axis in 0..3 {
                let mut q = [x, y, z];
                q[axis] += 1;
                let up_ok = q[axis] < [cx, cy, cz][axis];
                let j = if up_ok { self.ci(q[0], q[1], q[2]) } else { i };
                // Damping of the motion beyond the background flow: the wind
                // × how exposed the air on both sides is to it ([`exposure`]),
                // less what leaves above take of its push.
                // (In a window too the box's wind: relaxed to the coarse flow
                // across its faces, a window's air ran behind the whole box's
                // and a sparse pool's fire behind the all-10 cm one.)
                let bg = if axis >= 2 || pushed[i] + pushed[j] == 0 { 0 } else { self.wind[axis] * (pushed[i] + pushed[j]) / (2 * EXPOSE_ONE) };
                // (Sheltered air damps faster: `KEEP_INDOORS` where exposure is
                // 0, `KEEP` where it is 1; switched off while they're equal.)
                let keep = if KEEP_INDOORS == KEEP { KEEP } else { keep_at(exposed[i] + exposed[j]) };
                let mut v = bg + (vel[axis] as i64 - bg) * keep / 256;
                if !(open[i] && up_ok && open[j] && area[i][axis * 2 + 1] > 0) { vel[axis] = 0; continue }
                let t = (temp[i] + temp[j]) / 2;
                if axis == 2 {
                    // g·ΔT/T·dt, in mm/s
                    v += G * (t - amb) / amb * TICK.0 / 1_000;
                }
                let hot = (t - amb).max(0) / 1_000; // kelvin above ambient
                if hot > 20 {
                    // (Numbered by the block's place in the box, so a window's
                    // turbulence is the whole box's.)
                    let gi = match &self.edge { None => i, Some(_) => ((o[2] / FR + z) * (w.ny / FR) + o[1] / FR + y) * (w.nx / FR) + o[0] / FR + x };
                    let h = hash(w.seed, w.tick / 3, gi as u64, axis as u64);
                    v += ((h % 201) as i64 - 100) * hot.min(600) / 100;
                }
                let v = v.clamp(-MAX_SPEED, MAX_SPEED);
                // Through a fuel bed the air pushes past the fuel elements:
                // drag c·|u|·u, taken implicitly over the tick (stable at any
                // c), and the face lets the pressure push it only as much.
                // A narrow opening (a hole, a gap at a door's lintel) loses
                // the motion of the air through it as well ([`orifice_drag`]).
                let k = give(drag[i] + drag[j] + orifice_drag(masks[i], masks[j], area[i][axis * 2 + 1], axis), v);
                vel[axis] = (v * k / 1_000) as i32;
                give_face[axis] = k;
            }
            (vel, give_face)
        });
        self.vel = forced.iter().map(|f| f.0).collect();
        let give_face: Vec<[i64; 3]> = forced.iter().map(|f| f.1).collect();
        // Pressure: make the flow divergence-free through open blocks.
        // (The solve's push across the box's sides is worked out afresh: the
        // sides as given, the wind.)
        let mut p = core::mem::take(&mut self.pressure);
        let div = self.per_block(&xyz, |i, x, y, z| {
            if !open[i] { return 0 }
            let (xi, yi, zi) = (x as i64, y as i64, z as i64);
            // Each face by its open area (of FR² cell faces).
            let f = |x, y, z, a: usize, side: usize| self.face_of(x, y, z, a, false) * area[i][side];
            let d = f(xi, yi, zi, 0, 1) - f(xi - 1, yi, zi, 0, 0)
                + f(xi, yi, zi, 1, 3) - f(xi, yi - 1, zi, 1, 2)
                + f(xi, yi, zi, 2, 5) - f(xi, yi, zi - 1, 2, 4);
            // A block holding more gas than fits should send the extra out
            // over the next few ticks: ask for that much net outflow, an
            // `OVER_TICKS`th of it each tick, through a block face of (2 cells)²:
            // v [mm/s] = mL × 10³ mm³ / (OVER_TICKS × dt [s] × A [mm²]),
            // counted in cell faces as `d` is (× FR²).
            let want = if held.is_some_and(|h| h(o[0] + x * FR, o[1] + y * FR, o[2] + z * FR)) { 0 } else { over_ml[i] * 1_000_000 * (FR * FR) as i64 / (OVER_TICKS * TICK.0 * BLOCK_FACE_MM2) };
            // At most what its open faces carry at [`MAX_SPEED`]: the flow
            // can't do more. (Asked for more, the solve's faces were cut at
            // the clamp, the rest piled up in the next blocks, and they asked
            // for more again, until the whole window ran at the clamp.)
            let most = MAX_SPEED * area[i].iter().sum::<i64>();
            d - want.clamp(-most, most)
        });
        if p.len() != div.len() { p = vec![0; div.len()] }
        // (No pressure anywhere while the flow is off balance somewhere:
        // the flow is new, its pressure as `Flow::new` leaves it.)
        // (Only where the levels hold some of it: a flow they hold none of
        // runs as one without levels.)
        let some_held = || held.is_some_and(|h| xyz.iter().any(|b| { let [x, y, z] = b.map(|v| v as usize); h(o[0] + x * FR, o[1] + y * FR, o[2] + z * FR) }));
        let fresh = held.is_some() && p.iter().all(|&v| v == 0) && div.iter().any(|&d| d != 0) && some_held();
        // Red-black over-relaxed Gauss-Seidel (`red_black_sor`): each
        // block's value from its neighbours' as the solve has them.
        for (i, o) in open.iter().enumerate() { if !o { p[i] = 0 } }
        let colours = colours_of(&xyz, &open);
        let gs = |i: usize, p: &[i64]| -> i64 {
            let [x, y, z] = xyz[i].map(|v| v as usize);
            // Σ k·(p_j − p_i) = div over the faces, each face weighted
            // by how freely it lets air through (k, permille) and its open area.
            let (mut sum, mut cnt) = (0i64, 0i64);
            for (axis, dx, dy, dz) in [(0usize, -1i64, 0i64, 0i64), (0, 1, 0, 0), (1, 0, -1, 0), (1, 0, 1, 0), (2, 0, 0, -1), (2, 0, 0, 1)] {
                let (a, b, c) = (x as i64 + dx, y as i64 + dy, z as i64 + dz);
                // The face's open area.
                let ar = area[i][axis * 2 + (dx + dy + dz > 0) as usize];
                let inside = a >= 0 && b >= 0 && c >= 0 && (a as usize) < cx && (b as usize) < cy && (c as usize) < cz;
                if !inside {
                    // Sides and top: open air at zero pressure; floor: closed
                    // (a window's sides inside the box: open, like the sides).
                    if c < 0 && !open_floor { continue }
                    cnt += 1_000 * ar;
                    continue;
                }
                let j = self.ci(a as usize, b as usize, c as usize);
                if !open[j] { continue }
                let k = if dx + dy + dz > 0 { give_face[i][axis] } else { give_face[j][axis] } * ar;
                sum += p[j] * k;
                cnt += k;
            }
            if cnt > 0 { (sum - div[i] * 1_000 * PRESSURE_UNIT) / cnt } else { p[i] }
        };
        // One update buffer for every half-round of both solves this tick
        // (allocation only: never kept, compared or hashed).
        let mut upd = Vec::new();
        red_black_sor_into(&mut p, &colours, PRESSURE_ROUNDS, &gs, &mut upd);
        // Each tick's solve starts from the last tick's pressure and
        // corrects it once by the aggregates. A new window's starts from
        // none, and so left its flow a fifth to a half off balance: the
        // cells of a newly refined region lost or gained 15 % of their air
        // in that tick (WO31 bug 19, round a walker, t33). It corrects
        // FRESH_CYCLES times more, each with its rounds (the solve only,
        // not the flow's time: a fire's plume isn't moved on).
        for cycle in 0..=(if fresh { FRESH_CYCLES } else { 0 }) {
            if cycle > 0 { red_black_sor_into(&mut p, &colours, PRESSURE_ROUNDS, &gs, &mut upd) }
            // The residual of each open block's equation: (Σ k·p_j − div) − Σk · p_i.
            let resid = |i: usize, p: &[i64]| -> i64 {
                let [x, y, z] = xyz[i].map(|v| v as usize);
                let (mut sum, mut cnt) = (0i64, 0i64);
                for (axis, dx, dy, dz) in [(0usize, -1i64, 0i64, 0i64), (0, 1, 0, 0), (1, 0, -1, 0), (1, 0, 1, 0), (2, 0, 0, -1), (2, 0, 0, 1)] {
                    let (a, b, c) = (x as i64 + dx, y as i64 + dy, z as i64 + dz);
                    let ar = area[i][axis * 2 + (dx + dy + dz > 0) as usize];
                    let inside = a >= 0 && b >= 0 && c >= 0 && (a as usize) < cx && (b as usize) < cy && (c as usize) < cz;
                    if !inside { if c < 0 && !open_floor { continue } cnt += 1_000 * ar; continue }
                    let j = self.ci(a as usize, b as usize, c as usize);
                    if !open[j] { continue }
                    let k = if dx + dy + dz > 0 { give_face[i][axis] } else { give_face[j][axis] } * ar;
                    sum += p[j] * k;
                    cnt += k;
                }
                (sum - div[i] * 1_000 * PRESSURE_UNIT) - cnt * p[i]
            };
            let r: Vec<i64> = self.per_block(&xyz, |i, _, _, _| if open[i] { resid(i, &p) } else { 0 });
            let e = self.agg.correct(&r);
            for i in 0..p.len() { if open[i] { p[i] += e[i] } }
            red_black_sor_into(&mut p, &colours, 1, &gs, &mut upd);
        }
        // Subtract the pressure gradient across interior open faces.
        self.vel = self.per_block(&xyz, |i, x, y, z| {
            let mut vel = self.vel[i];
            for axis in 0..3 {
                let mut r = [x, y, z];
                r[axis] += 1;
                if r[axis] >= [cx, cy, cz][axis] {
                    // The top face of the top block: free outflow.
                    if axis == 2 && open[i] && free_top { vel[2] = (vel[2] as i64 + p[i] / PRESSURE_UNIT).clamp(-MAX_SPEED, MAX_SPEED) as i32 }
                    continue;
                }
                let j = self.ci(r[0], r[1], r[2]);
                if !(open[i] && open[j] && area[i][axis * 2 + 1] > 0) { vel[axis] = 0; continue }
                let v = vel[axis] as i64 - (p[j] - p[i]) * give_face[i][axis] / (1_000 * PRESSURE_UNIT);
                vel[axis] = v.clamp(-MAX_SPEED, MAX_SPEED) as i32;
            }
            vel
        });
        self.pressure = p;
    }

    /// Every face's velocity after carrying the flow along itself for a tick:
    /// trace back from the face along the local velocity and take what was
    /// there (semi-Lagrangian, Stam 1999, "Stable fluids"). In fixed point,
    /// 1/1024 of a block; a tick moves air at most a block (19 cm at the
    /// fastest), so a trace never leaves the block next door.
    fn carried(&self, xyz: &[[u16; 3]]) -> Vec<[i32; 3]> {
        const Q: i64 = 1_024;
        let block_mm = FR as i64 * crate::substance::CELL_MM;
        let n = [self.cx as i64, self.cy as i64, self.cz as i64];
        // (Each block face worked out once, so the trace reads an array.)
        let table = self.face_table();
        // One component's velocity at a face index, clamped to the box.
        let at = |p: [i64; 3], a: usize| -> i64 {
            let mut q = p;
            for k in 0..3 { q[k] = if k == a { q[k].clamp(-1, n[k] - 1) } else { q[k].clamp(0, n[k] - 1) } }
            table.get(q, a)
        };
        self.per_block(xyz, |_, x, y, z| {
            let mut out = [0i32; 3];
            for a in 0..3 {
                let p = [x as i64, y as i64, z as i64];
                // The velocity at this face: its own component, and the
                // others averaged from the four faces around it.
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
                // Where that air was a tick ago, in face-index units × Q.
                let mut f = [0i64; 3];
                for k in 0..3 { f[k] = p[k] * Q - u[k] * TICK.0 * Q / (1_000 * block_mm) }
                // Trilinear interpolation of this component there.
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
                // (÷ Q³ rounding down; in 64 bits when it fits, as it does.)
                out[a] = match i64::try_from(v) { Ok(v) => v.div_euclid(Q * Q * Q), Err(_) => v.div_euclid((Q * Q * Q) as i128) as i64 } as i32;
            }
            out
        })
    }

    /// Every block face ([`Flow::block_face`]), worked out once: along its
    /// axis from −1 (the box's lower edge) to the last block.
    fn face_table(&self) -> FaceTable {
        let n = [self.cx as i64, self.cy as i64, self.cz as i64];
        let faces = core::array::from_fn(|a| {
            let mut m = n;
            m[a] += 1;
            let mut v = Vec::with_capacity((m[0] * m[1] * m[2]) as usize);
            for z in 0..m[2] { for y in 0..m[1] { for x in 0..m[0] {
                let mut q = [x, y, z];
                q[a] -= 1;
                v.push(self.block_face(q[0], q[1], q[2], a));
            }}}
            v
        });
        FaceTable { n, faces }
    }

    /// [`FaceVelocity::face`] on every cell's + faces, in cell index order
    /// (as `World::map_cells`), for a flow over the whole box: each block
    /// face worked out once. `None` for a window.
    pub fn cell_faces(&self, w: &World) -> Option<Vec<[i64; 3]>> {
        if self.edge.is_some() || self.vel.is_empty() || !w.index.full || [w.nx, w.ny, w.nz] != [self.cx * FR, self.cy * FR, self.cz * FR] { return None }
        let t = self.face_table();
        let fr = FR as i64;
        Some(w.map_cells(|x, y, z, _| {
            let p = [x as i64, y as i64, z as i64];
            let b = p.map(|v| v.div_euclid(fr));
            core::array::from_fn(|axis| {
                // As `face_local`: on a block face, its value; inside, linear between.
                let k = (p[axis] + 1).rem_euclid(fr);
                if k == 0 { return t.get(b, axis) }
                let mut lo = b;
                lo[axis] -= 1;
                (t.get(b, axis) * k + t.get(lo, axis) * (fr - k)) / fr
            })
        }))
    }

    /// Each block's open cells (bit `x + 2y + 4z`, as [`balance_block`]
    /// reads them): those air is carried through, from the world's cells.
    fn masks_in(&self, w: &World, xyz: &[[u16; 3]]) -> Vec<u64> {
        let o = self.edge.as_ref().map_or([0; 3], |e| e.origin.map(|v| v as usize));
        // (A block lies inside one brick, B being a multiple of FR: its
        // brick is looked up once.)
        const _: () = assert!(crate::world::B % FR == 0);
        self.per_block(xyz, |_, x, y, z| {
            let c0 = [o[0] + x * FR, o[1] + y * FR, o[2] + z * FR];
            let brick = w.brick_ref(c0[0] / crate::world::B, c0[1] / crate::world::B, c0[2] / crate::world::B);
            let mut m = 0u64;
            for d in 0..FR3 as usize {
                let (lx, ly, lz) = (c0[0] % crate::world::B + d % FR, c0[1] % crate::world::B + d / FR % FR, c0[2] % crate::world::B + d / (FR * FR));
                let c = brick.cell((lz * crate::world::B + ly) * crate::world::B + lx);
                if crate::transport::carries(c, &w.subs) { m |= 1 << d }
            }
            m
        })
    }

    /// The balanced inner faces ([`balance_block`]) of every block of this
    /// flow and its other windows that needs them, against the world's
    /// cells as they are: each block's first cell in the box, and its faces.
    pub fn inner_faces(&self, w: &World) -> Vec<([usize; 3], [i32; 12])> {
        let mut out = self.own_inner_faces(w);
        if let Some(e) = &self.edge { for f in &e.others { out.extend(f.own_inner_faces(w)) } }
        out
    }

    fn own_inner_faces(&self, w: &World) -> Vec<([usize; 3], [i32; 12])> {
        if FR != 2 || self.vel.is_empty() { return Vec::new() }
        let xyz = self.coordinates();
        let masks = self.masks_in(w, &xyz);
        let n = [self.cx, self.cy, self.cz];
        let o = self.edge.as_ref().map_or([0; 3], |e| e.origin.map(|v| v as usize));
        let open_floor = self.edge.as_ref().is_some_and(|e| !e.domain[4]);
        let mask = |q: [usize; 3]| masks[self.ci(q[0], q[1], q[2])];
        let face = |q: [i64; 3], a: usize| self.block_face(q[0], q[1], q[2], a);
        // (A block whose cells and neighbours' cells are all open, off the
        // box's floor, is whole: skipped without working it out.)
        let whole = |x: usize, y: usize, z: usize| -> bool {
            if z == 0 && !open_floor { return false }
            let p = [x, y, z];
            (0..6).all(|side| { let (a, up) = (side / 2, side % 2 == 1); let mut q = p; if up { if q[a] + 1 >= n[a] { return true } q[a] += 1 } else { if q[a] == 0 { return true } q[a] -= 1 } mask(q) == 0xff })
        };
        let per = self.per_block(&xyz, |i, x, y, z| if masks[i] == 0 || masks[i] == 0xff && whole(x, y, z) { None } else { balance_block(n, [x, y, z], open_floor, &mask, &face) });
        per.into_iter().enumerate().filter_map(|(i, g)| g.map(|g| { let [x, y, z] = xyz[i]; ([o[0] + x as usize * FR, o[1] + y as usize * FR, o[2] + z as usize * FR], g) })).collect()
    }

    /// [`FaceVelocity::face`] against the world's cells as they are: a
    /// face inside a block that isn't all open is its balanced face
    /// ([`balance_block`]), as carrying moves air across it.
    pub fn face_in(&self, w: &World, x: i64, y: i64, z: i64, axis: usize) -> i64 {
        if let Some(v) = self.balanced_face(w, x, y, z, axis) { return v }
        if let Some(e) = &self.edge { for f in &e.others { if let Some(v) = f.balanced_face(w, x, y, z, axis) { return v } } }
        self.face(x, y, z, axis)
    }

    /// A face inside one of this flow's blocks that needs balancing: its balanced value.
    fn balanced_face(&self, w: &World, x: i64, y: i64, z: i64, axis: usize) -> Option<i64> {
        if FR != 2 || self.vel.is_empty() { return None }
        let o = self.edge.as_ref().map_or([0; 3], |e| e.origin);
        let l = [x - o[0], y - o[1], z - o[2]];
        let n = [self.cx, self.cy, self.cz];
        if (0..3).any(|k| l[k] < 0 || l[k] >= (n[k] * FR) as i64) || (l[axis] + 1) % FR as i64 == 0 { return None }
        let b = [l[0] as usize / FR, l[1] as usize / FR, l[2] as usize / FR];
        let open_floor = self.edge.as_ref().is_some_and(|e| !e.domain[4]);
        let ou = o.map(|v| v as usize);
        let mask = |q: [usize; 3]| {
            let mut m = 0u64;
            for d in 0..8 {
                let c = w.get(ou[0] + q[0] * FR + d % 2, ou[1] + q[1] * FR + d / 2 % 2, ou[2] + q[2] * FR + d / 4);
                if crate::transport::carries(c, &w.subs) { m |= 1 << d }
            }
            m
        };
        let face = |q: [i64; 3], a: usize| self.block_face(q[0], q[1], q[2], a);
        let g = balance_block(n, b, open_floor, &mask, &face)?;
        let d = (l[0] as usize % FR) | (l[1] as usize % FR) << 1 | (l[2] as usize % FR) << 2;
        let s = axis * 4 + match axis { 0 => d >> 1, 1 => (d & 1) | (d >> 2) << 1, _ => d & 3 };
        Some(g[s] as i64)
    }

    /// Whether no air crosses any face of the cells in the box `lo..hi`
    /// (cell coordinates inside the box): every block face that
    /// [`FaceVelocity::face`] reads for those faces is zero (see
    /// [`crate::sleep`]).
    pub fn still_in(&self, lo: [usize; 3], hi: [usize; 3]) -> bool {
        let fr = FR as i64;
        for a in 0..3 {
            let mut b_lo: [i64; 3] = core::array::from_fn(|k| (lo[k] as i64).div_euclid(fr));
            let b_hi: [i64; 3] = core::array::from_fn(|k| (hi[k] as i64 - 1).div_euclid(fr));
            // A cell's − face is its lower neighbour's + face, which may read
            // the block below that one too.
            b_lo[a] = (lo[a] as i64 - 1).div_euclid(fr) - 1;
            for z in b_lo[2]..=b_hi[2] { for y in b_lo[1]..=b_hi[1] { for x in b_lo[0]..=b_hi[0] {
                if self.block_face(x, y, z, a) != 0 { return false }
            }}}
        }
        true
    }

    /// Largest speed anywhere, mm/s.
    pub fn max_speed(&self) -> i64 { self.vel.iter().flat_map(|v| v.iter()).map(|v| (*v as i64).abs()).max().unwrap_or(0) }

    /// Kinetic energy of all the moving air, µJ (for the negligibility test).
    pub fn kinetic(&self) -> i64 {
        // ½·m·v² per block face, with ~1.2 mg of air per mL of block
        // (9.6 g in a 10 cm-cell block of 8 L).
        let mut e: i128 = 0;
        for v in &self.vel { for a in v { e += (*a as i128) * (*a as i128) } }
        let block_mg = 1_200 * FR3 as i128 * crate::substance::CELL_VOLUME_ML as i128 / 1_000;
        (e * block_mg / 2 / 1_000_000) as i64 // mg·(mm/s)² = 10⁻¹² J → µJ
    }
}

/// [`Flow::face_table`]: the + face of each block along each axis, the
/// block along that axis from −1 on.
struct FaceTable { n: [i64; 3], faces: [Vec<i64>; 3] }
impl FaceTable {
    #[inline]
    fn get(&self, q: [i64; 3], a: usize) -> i64 {
        let n = self.n;
        let (m0, m1) = (n[0] + (a == 0) as i64, n[1] + (a == 1) as i64);
        let mut q = q;
        q[a] += 1;
        self.faces[a][((q[2] * m1 + q[1]) * m0 + q[0]) as usize]
    }
}

/// The pressure solve: red-black over-relaxed Gauss-Seidel, `rounds` times
/// over the red blocks (`colours[0]`, x + y + z even) and then the black
/// (`colours[1]`). Each block of a colour takes `gs(i, p)`, its value from
/// its neighbours (all of the other colour, so any order or split of a
/// colour gives the same bits), over-relaxed by ω = 7/4 in integers:
/// p + (gs − p)·7/4, truncating toward zero. Blocks in neither colour
/// (closed) keep their value. `map(ids, f)`: `f` over `ids`, in order
/// (on worker threads if it likes). The coarse flow uses this; the 10 cm
/// flow uses its twin [`red_black_sor_into`], the same arithmetic with a
/// reused buffer. A change to either must be made to both, and to
/// fv-gpu's `flow_pressure` (their port).
/// (Ten Jacobi rounds left a wind switched on over still air 0.5 % off its
/// background for several ticks: issue #36.)
pub fn red_black_sor(p: &mut [i64], colours: &[Vec<usize>; 2], rounds: usize, gs: &(dyn Fn(usize, &[i64]) -> i64 + Sync), map: &dyn Fn(&[usize], &(dyn Fn(usize) -> i64 + Sync)) -> Vec<i64>) {
    for round in 0..2 * rounds {
        let ids = &colours[round % 2];
        let q: &[i64] = p;
        let upd = map(ids, &|i| q[i] + (gs(i, q) - q[i]) * OVER_RELAX / 4);
        for (k, &i) in ids.iter().enumerate() { p[i] = upd[k] }
    }
}

/// [`red_black_sor`]'s twin for the 10 cm flow (a change to either must be
/// made to both, and to fv-gpu's `flow_pressure`), the same bits: each half-round
/// still works out every update of its colour from the `p` the half-round
/// started with (into `upd`, a buffer kept across half-rounds and calls),
/// and only then writes them, so a block reads only the other colour's
/// values from the previous half-round. With the `parallel` feature both
/// passes run on worker threads in a few large chunks (fewer hand-offs
/// than one hand-off per 64 blocks), and the write is a scatter over the colour's
/// indices, each written at most once.
fn red_black_sor_into(p: &mut [i64], colours: &[Vec<usize>; 2], rounds: usize, gs: &(dyn Fn(usize, &[i64]) -> i64 + Sync), upd: &mut Vec<i64>) {
    // Each colour strictly increasing and in range (as `colours_of` builds
    // them): no index twice, so the parallel scatter below writes each
    // element of `p` at most once. Checked in release too: it is what makes
    // the scatter sound, and costs one pass per call against 2 × rounds.
    for ids in colours {
        assert!(ids.windows(2).all(|w| w[0] < w[1]) && ids.last().is_none_or(|&l| l < p.len()), "red_black_sor_into: a colour not strictly increasing or out of range");
    }
    debug_assert!(disjoint_sorted(&colours[0], &colours[1]), "red_black_sor_into: the colours overlap");
    for round in 0..2 * rounds {
        let ids = &colours[round % 2];
        let n = ids.len();
        upd.clear();
        upd.resize(n, 0);
        {
            let q: &[i64] = p;
            let f = |i: usize| q[i] + (gs(i, q) - q[i]) * OVER_RELAX / 4;
            #[cfg(feature = "parallel")]
            if crate::world::parallel() && n >= PAR_MIN {
                use rayon::prelude::*;
                let c = sor_chunk(n);
                upd.par_chunks_mut(c).zip(ids.par_chunks(c)).for_each(|(u, ids)| for (o, &i) in u.iter_mut().zip(ids) { *o = f(i) });
                // Scatter: chunk k of `ids` and of `upd` together; indices
                // are distinct (asserted above), so no element of `p` is
                // written by two chunks, and nothing reads `p` meanwhile.
                let dst = SyncPtr(p.as_mut_ptr());
                ids.par_chunks(c).zip(upd.par_chunks(c)).for_each(|(ids, u)| {
                    let d = dst.get();
                    // SAFETY: every `i` < p.len() (asserted above) and each
                    // is written by exactly one chunk (strictly increasing).
                    for (&i, &v) in ids.iter().zip(u) { unsafe { *d.add(i) = v } }
                });
                continue;
            }
            for (o, &i) in upd.iter_mut().zip(ids) { *o = f(i) }
        }
        for (&i, &v) in ids.iter().zip(upd.iter()) { p[i] = v }
    }
}

/// Chunk length for [`red_black_sor_into`]'s passes: about four chunks per
/// worker (so faster cores can take up a slow one's share), at least 4096.
#[cfg(feature = "parallel")]
fn sor_chunk(n: usize) -> usize { n.div_ceil(4 * rayon::current_num_threads().max(1)).max(4096) }

/// A raw pointer handed to worker threads for [`red_black_sor_into`]'s
/// scatter (each thread writes its own, disjoint, elements).
#[cfg(feature = "parallel")]
#[derive(Clone, Copy)]
struct SyncPtr(*mut i64);
#[cfg(feature = "parallel")]
unsafe impl Send for SyncPtr {}
#[cfg(feature = "parallel")]
unsafe impl Sync for SyncPtr {}
#[cfg(feature = "parallel")]
impl SyncPtr { fn get(self) -> *mut i64 { self.0 } }

/// Whether two strictly increasing lists share no element.
fn disjoint_sorted(a: &[usize], b: &[usize]) -> bool {
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] { return false }
        if a[i] < b[j] { i += 1 } else { j += 1 }
    }
    true
}

/// Exposure to the wind, of [`EXPOSE_ONE`]: 1 in air open to the wind,
/// and a quarter of it for each block (20 cm) further in through open
/// faces: 1/16 at 40 cm from an opening, 1/1024 at 1 m, and 0 from
/// [`EXPOSE_REACH`] blocks in. Integers. (At 9/16 a block, still under 1/16
/// within 1 m, the far half of a room with a door in a side wall was held at
/// wind × e ≈ 9–50 mm/s and moved at 6 mm/s; a quarter keeps the wind to a
/// band about a door's width around it.)
pub const EXPOSE_ONE: i64 = 4_096;
pub const EXPOSED: [i64; EXPOSE_REACH + 1] = exposed_table();
/// Blocks in from the open air at which exposure reaches 0.
pub const EXPOSE_REACH: usize = 7;
const fn exposed_table() -> [i64; EXPOSE_REACH + 1] {
    let mut t = [0i64; EXPOSE_REACH + 1];
    let mut e = EXPOSE_ONE;
    let mut d = 0;
    while d <= EXPOSE_REACH { t[d] = e; e = e * 4 / 16; d += 1 }
    assert!(t[EXPOSE_REACH] == 0 && t[EXPOSE_REACH - 1] > 0);
    t
}

/// Each block's distance in blocks (capped at [`EXPOSE_REACH`]) from the
/// `src` blocks through open faces (a face with open area): a breadth-first
/// search from all of them at once, in block order. Its exposure to the
/// wind is `EXPOSED[distance]`: the eddy damping relaxes the motion beyond
/// the wind × that, so air in the open moves with the wind, a doorway lets
/// a little in, and a closed room's or a cave's air relaxes to rest.
pub fn exposure(seed: &[u8], open: &[bool], area: &[[i64; 6]], n: [usize; 3], ci: &dyn Fn(usize, usize, usize) -> usize) -> Vec<u8> {
    let mut at = vec![[0usize; 3]; open.len()];
    for z in 0..n[2] { for y in 0..n[1] { for x in 0..n[0] { at[ci(x, y, z)] = [x, y, z] } } }
    exposure_from(seed, open, area, EXPOSE_REACH, &|i, side| {
        let (axis, up) = (side / 2, side % 2 == 1);
        let mut q = at[i];
        if up { if q[axis] + 1 >= n[axis] { return None } q[axis] += 1 } else { if q[axis] == 0 { return None } q[axis] -= 1 }
        Some(ci(q[0], q[1], q[2]))
    })
}

/// [`exposure_from`] with every source (`src`) at distance 0.
pub fn exposure_by(src: &[bool], open: &[bool], area: &[[i64; 6]], reach: usize, nb: &dyn Fn(usize, usize) -> Option<usize>) -> Vec<u8> {
    let seed: Vec<u8> = src.iter().map(|&s| if s { 0 } else { reach as u8 }).collect();
    exposure_from(&seed, open, area, reach, nb)
}

/// Each open block's distance, in blocks through open faces, from where
/// the wind reaches: the least over the blocks of its seed (`seed[i]`,
/// `reach` for none) plus the path's length, capped at `reach`. `nb(i,
/// side)` is block `i`'s neighbour across face `side` (−x, +x, −y, +y, −z,
/// +z), if there is one. A search by distance, nearest first. (The coarse
/// flow's too; the GPU's rounds of relaxing reach the same distances.)
pub fn exposure_from(seed: &[u8], open: &[bool], area: &[[i64; 6]], reach: usize, nb: &dyn Fn(usize, usize) -> Option<usize>) -> Vec<u8> {
    let mut dist: Vec<u8> = (0..open.len()).map(|i| if open[i] { seed[i].min(reach as u8) } else { reach as u8 }).collect();
    let mut at: Vec<Vec<usize>> = vec![Vec::new(); reach];
    for i in 0..open.len() { if (dist[i] as usize) < reach { at[dist[i] as usize].push(i) } }
    for d0 in 0..reach {
        let d = d0 + 1;
        let now = core::mem::take(&mut at[d0]);
        if d >= reach { continue }
        for i in now {
            if dist[i] as usize != d0 { continue }
            for side in 0..6 {
                if area[i][side] == 0 { continue }
                let Some(j) = nb(i, side) else { continue };
                if !open[j] || dist[j] as usize <= d { continue }
                dist[j] = d as u8;
                at[d].push(j);
            }
        }
    }
    dist
}

/// The open blocks of each colour for [`red_black_sor`], in block order:
/// red (x + y + z even), black.
pub fn colours_of(xyz: &[[u16; 3]], open: &[bool]) -> [Vec<usize>; 2] {
    // Each colour is a filter of 0..len (strictly increasing, no index
    // twice), by the parity of x + y + z: no block is in both.
    let c: [Vec<usize>; 2] = core::array::from_fn(|c| (0..xyz.len()).filter(|&i| open[i] && (xyz[i][0] as usize + xyz[i][1] as usize + xyz[i][2] as usize) % 2 == c).collect());
    debug_assert!(c.iter().all(|ids| ids.windows(2).all(|w| w[0] < w[1])) && disjoint_sorted(&c[0], &c[1]), "colours_of: a colour repeats a block or the colours overlap");
    c
}

/// A block's faces (−x, +x, −y, +y, −z, +z): how many of their FR² cell
/// faces let air through, from the blocks' open cells (`masks`, bit
/// `x + y·FR + z·FR²` per cell): both cells open; beyond the flow, the
/// block's own cell, but nothing through the box's floor (unless
/// `open_floor`, a window's floor inside the box).
pub fn open_area(masks: &[u64], n: [usize; 3], p: [usize; 3], open_floor: bool) -> [i64; 6] {
    let ci = |q: [usize; 3]| (q[2] * n[1] + q[1]) * n[0] + q[0];
    let bit = |l: [usize; 3]| l[0] + l[1] * FR + l[2] * FR * FR;
    let i = ci(p);
    let mut a = [0i64; 6];
    if masks[i] == 0 { return a }
    for axis in 0..3 { for upper in [false, true] {
        let (b1, b2) = ((axis + 1) % 3, (axis + 2) % 3);
        let j = if upper { (p[axis] + 1 < n[axis]).then(|| { let mut q = p; q[axis] += 1; ci(q) }) }
            else { (p[axis] > 0).then(|| { let mut q = p; q[axis] -= 1; ci(q) }) };
        if j.is_none() && axis == 2 && !upper && !open_floor { continue }
        let mut cnt = 0;
        for u in 0..FR { for v in 0..FR {
            let mut l = [0usize; 3];
            l[b1] = u;
            l[b2] = v;
            l[axis] = if upper { FR - 1 } else { 0 };
            if masks[i] >> bit(l) & 1 == 0 { continue }
            let ok = match j { Some(j) => { let mut m = l; m[axis] = if upper { 0 } else { FR - 1 }; masks[j] >> bit(m) & 1 == 1 }, None => true };
            if ok { cnt += 1 }
        }}
        a[axis * 2 + upper as usize] = cnt;
    }}
    a
}

/// Gauss-Seidel sweeps of [`balance_block`]'s potential (#55).
pub const BALANCE_SWEEPS: usize = 8;

/// A block's 12 inner cell faces (slot `axis·4 + the other two bits of the
/// lower cell`), balanced so that each open cell's net outflow is its share
/// of the block's, or `None` for a block whose cells and faces are all
/// open (its inner faces are the mean of its faces, as `Flow::face` gives)
/// or that has no open cell. FR = 2 only.
///
/// The flow's blocks are 2³ cells, its solve balances each block by its
/// faces' open areas, and carrying moves air across every open cell face
/// at the velocity the flow gives it (a block face's to each of its open
/// cell faces). Where a block is partly closed, the mean of its faces
/// inside it doesn't balance its cells: a cell beside stone took in its
/// open face's air and sent out half of it, and air ran up to 70 % from its
/// background at the foot of a ramp. So each inner open face starts at
/// that mean; each connected set of the block's open cells takes the net
/// of its outer faces, shared by cells (the remainder to the first in
/// breadth-first order); what a cell is off is spread over the set's open
/// inner faces by a potential (#55); and what is left passes to its parent
/// along a breadth-first spanning tree of the open inner faces, leaves first.
/// Integers, per block: any order or split gives the same.
///
/// `mask(b)`: block `b`'s open cells (bit `x + 2y + 4z`), any block of the
/// flow; `face(b, axis)`: the + face of block `b` (which may be −1 along
/// `axis`), as [`Flow::block_face`].
pub fn balance_block(n: [usize; 3], p: [usize; 3], open_floor: bool, mask: &dyn Fn([usize; 3]) -> u64, face: &dyn Fn([i64; 3], usize) -> i64) -> Option<[i32; 12]> {
    if FR != 2 { return None }
    let m = mask(p);
    if m == 0 { return None }
    let open = |d: usize| m >> d & 1 == 1;
    let pi = [p[0] as i64, p[1] as i64, p[2] as i64];
    // Each cell's net outflow through the block's faces.
    let mut out = [0i64; 8];
    let mut whole = m == 0xff;
    let mut nb_mask = [0u64; 6];
    for axis in 0..3 { for upper in [false, true] {
        let mut q = pi;
        q[axis] += if upper { 1 } else { -1 };
        let inside = q[axis] >= 0 && (q[axis] as usize) < n[axis];
        nb_mask[axis * 2 + upper as usize] = if inside { mask([q[0] as usize, q[1] as usize, q[2] as usize]) } else if axis == 2 && !upper && !open_floor { 0 } else { u64::MAX };
    }}
    let bf: [[i64; 2]; 3] = core::array::from_fn(|axis| { let mut lo = pi; lo[axis] -= 1; [face(lo, axis), face(pi, axis)] });
    for d in 0..8 {
        if !open(d) { continue }
        for axis in 0..3 {
            let bit = 1 << axis;
            let upper = d & bit != 0;
            if nb_mask[axis * 2 + upper as usize] >> (d ^ bit) & 1 == 0 { whole = false; continue }
            let v = bf[axis][upper as usize];
            out[d] += if upper { v } else { -v };
        }
    }
    if whole { return None }
    let slot = |axis: usize, d: usize| axis * 4 + match axis { 0 => d >> 1, 1 => (d & 1) | (d >> 2) << 1, _ => d & 3 };
    let mut g = [0i64; 12];
    for d in 0..8 { for axis in 0..3 {
        let bit = 1 << axis;
        if d & bit != 0 || !(open(d) && open(d | bit)) { continue }
        let v = (bf[axis][0] + bf[axis][1]) / FR as i64;
        g[slot(axis, d)] = v;
        out[d] += v;
        out[d | bit] -= v;
    }}
    let mut seen = [false; 8];
    for root in 0..8 {
        if seen[root] || !open(root) { continue }
        let (mut order, mut len) = ([0usize; 8], 1);
        order[0] = root;
        let mut parent = [(0usize, 0usize, 0usize); 8];
        seen[root] = true;
        let mut k = 0;
        while k < len {
            let d = order[k];
            k += 1;
            for axis in 0..3 {
                let e = d ^ (1 << axis);
                if seen[e] || !open(e) { continue }
                seen[e] = true;
                parent[e] = (d, d & e, axis);
                order[len] = e;
                len += 1;
            }
        }
        let order = &order[..len];
        let net: i64 = order.iter().map(|&d| out[d]).sum();
        let share = net.div_euclid(len as i64);
        let mut r = [0i64; 8];
        for &d in order { r[d] = out[d] - share }
        r[root] -= net - share * len as i64;
        // Spread over every open inner face of the set (#55): each is one
        // cell face, so in proportion to their open areas, as the solve
        // shares a block's flow among its faces. A potential φ with
        // Σₑ (φ_d − φₑ) = r_d over each cell's open neighbours,
        // `BALANCE_SWEEPS` Gauss-Seidel sweeps in breadth-first order;
        // each inner face carries φ_upper − φ_lower more. (Along the tree
        // alone, a cell beside a trunk sent its whole excess through one
        // face: 1.8 m/s in a 0.5 m/s wind.) What's left (rounding, and the
        // sweeps not having converged) goes along the tree, exactly.
        let mut phi = [0i64; 8];
        for _ in 0..BALANCE_SWEEPS {
            for &d in order {
                let (mut sum, mut deg) = (r[d], 0i64);
                for axis in 0..3 { let e = d ^ (1 << axis); if open(e) { sum += phi[e]; deg += 1 } }
                if deg > 0 { phi[d] = sum.div_euclid(deg) }
            }
        }
        for &d in order { for axis in 0..3 {
            let bit = 1 << axis;
            if d & bit != 0 || !open(d | bit) { continue }
            let f = phi[d | bit] - phi[d];
            g[slot(axis, d)] += f;
            r[d] += f;
            r[d | bit] -= f;
        }}
        for &d in order.iter().skip(1).rev() {
            let (pa, lo, axis) = parent[d];
            // Change d's net outflow by −r[d] through the face to its parent.
            if lo == d { g[slot(axis, lo)] -= r[d] } else { g[slot(axis, lo)] += r[d] }
            r[pa] += r[d];
            r[d] = 0;
        }
    }
    // No face faster than the flow's limit: where the balance would need
    // more (a block's flow squeezed through few open faces) the face holds
    // at the limit, and that cell is off its share by the rest (as a block
    // face held at the limit is).
    Some(g.map(|v| v.clamp(-MAX_SPEED, MAX_SPEED) as i32))
}

/// Inner face slot `s` of a block ([`balance_block`]): the axis and the
/// lower cell's bits (x + 2y + 4z).
pub fn inner_slot(s: usize) -> (usize, usize) {
    let (axis, k) = (s / 4, s % 4);
    (axis, match axis { 0 => k << 1, 1 => (k & 1) | (k >> 1) << 2, _ => k })
}

/// Drag of a fuel bed on the air through it, as a rate per metre of travel
/// per m/s (1/m, × 1000): the force per volume is ρ·c·|u|·u, with
/// c = ½·C_d·a and a the fuel's frontal area per volume. For thin, randomly
/// oriented fuel (grass, twigs, leaves) a = σβ/4 (surface per volume σ,
/// packing ratio β), as WFDS treats a grass bed (Mell et al. 2007, Int. J.
/// Wildland Fire 16:1–22); C_d ≈ 1 for a cylinder at the Reynolds numbers
/// of a fire's air through it (10–10³). So c = σβ/8: a kindling bed
/// (σ = 700/m, β = 0.04) holds air rising at 2 m/s through it with
/// ~14 m/s² of drag, more than its buoyancy. Blades and leaves shelter each
/// other far more: [`foliage_drag`].
pub fn bed_drag(c: &crate::cell::Cell, subs: &[crate::substance::Substance]) -> i64 {
    let s = &subs[c.substance as usize];
    if !c.permeable(subs) || s.surface_per_volume == 0 { return 0 }
    let beta = c.solid_share(subs).0 as i128; // of 2³²
    if c.substance == GRASS || c.substance == LEAVES { return leaf_drag(c, subs) }
    (s.surface_per_volume as i128 * beta * 1_000 / (8 * (1i128 << 32))) as i64
}

/// [`bed_drag`] of blades and leaves, which shelter each other; 0 of
/// anything else (twigs too: [U], a bare crown's shelter isn't counted).
pub fn leaf_drag(c: &crate::cell::Cell, subs: &[crate::substance::Substance]) -> i64 {
    if c.substance != GRASS && c.substance != LEAVES { return 0 }
    let one_sided = (subs[c.substance as usize].surface_per_volume as i128 * c.solid_share(subs).0 as i128 * 1_000 / (2 * (1i128 << 32))) as i64;
    if c.substance == GRASS { foliage_drag(one_sided) } else { one_sided * TREE_LEAF_DRAG / 1_000 }
}
/// Tree leaves' drag per one-sided area, ‰: 0.15, what Baldocchi & Meyers
/// 1988 took for an oak and hickory wood; in the field Amiro 1990
/// (Boundary-Layer Meteorol. 52:227) found aspen 0.14, spruce 0.13, pine 0.17
/// (all as gathered in arXiv 2411.01570, table A.2). At any density: theirs
/// are whole crowns, gaps and all.
pub const TREE_LEAF_DRAG: i64 = 150;

/// How much of the wind reaches down through leaves, of [`FADE_ONE`]:
/// exp(−4.88·ζ), ζ the leaves' drag area above ([`leaf_drag`] × depth).
/// Inside plants wind is driven only by what comes down through those above:
/// u(z)/u(h) = exp(−ζ/(2·(u*/u(h))²)), u*/u(h) = 0.32 for a closed canopy
/// (Massman 1997, Boundary-Layer Meteorol. 83:407, as Wohlfahrt & Cernusca
/// 2002 give it: `tests/wind_in_grass.rs`). `s` is ζ in units of 1/80 000:
/// twice the four cells' drag of each layer of a block above (1/m × 1000,
/// as if 10 cm deep: [`layer`]), so 4.88·ζ is s / 2¹⁴ (4.8828 = 1/(2 × 0.32²)). Integers;
/// exactly [`FADE_ONE`] with no leaves above.
pub fn leaf_fade(s: i64) -> i64 {
    if s <= 0 { return FADE_ONE }
    if s >= 10 << 14 { return 0 }
    let mut r = FADE_ONE;
    for (k, t) in FADE.iter().enumerate() { if s >> k & 1 == 1 { r = r * t / FADE_ONE } }
    r
}
pub const FADE_ONE: i64 = 32_768;
/// A layer's leaves as [`leaf_fade`] counts them (once, not twice): four
/// cells' drag as if 10 cm deep, from the sum over its `cells`.
pub fn layer(drag: i64, cells: usize) -> i64 { drag * 4 * crate::substance::CELL_MM / (cells as i64 * 100) }
/// exp(−2ᵏ / 2¹⁴) of [`FADE_ONE`].
pub const FADE: [i64; 18] = [32_766, 32_764, 32_760, 32_752, 32_736, 32_704, 32_640, 32_513, 32_260, 31_760, 30_783, 28_918, 25_520, 19_875, 12_055, 4_435, 600, 11];

/// The drag (as [`bed_drag`]) of grass with `a` of one-sided blade
/// area per volume (1/m × 1000). Blades shelter each other: in a hay meadow
/// whose wind was measured by height, the drag per area fell from 0.43 at
/// 1 m²/m³ to 0.07 above 20 (Wohlfahrt & Cernusca 2002, Boundary-Layer
/// Meteorol. 103:391, eq. 8 and appendix A), where σβ/8 is 0.25 at any
/// density. [`FOLIAGE_DRAG`] is their fitted curve times the area; past
/// their thickest layer, 40 m²/m³, it goes on at their last value, 0.065.
pub fn foliage_drag(a: i64) -> i64 {
    let k = FOLIAGE_DRAG.iter().rposition(|p| p.0 <= a).unwrap_or(0);
    let (a0, c0) = FOLIAGE_DRAG[k];
    match FOLIAGE_DRAG.get(k + 1) {
        Some(&(a1, c1)) => c0 + (a - a0) * (c1 - c0) / (a1 - a0),
        None => c0 + (a - a0) * 65 / 1_000,
    }
}
/// [`foliage_drag`]'s points: one-sided area per volume and drag, both 1/m × 1000.
pub const FOLIAGE_DRAG: [(i64, i64); 11] = [(0, 0), (1_000, 434), (2_000, 726), (3_000, 922), (5_000, 1_124), (7_000, 1_193), (10_000, 1_215), (15_000, 1_275), (20_000, 1_441), (30_000, 1_976), (40_000, 2_604)];

/// The pressure lost by air through a narrow opening between two blocks,
/// as a drag on the face like a fuel bed's ([`bed_drag`], 1/m × 1000 for
/// the two blocks together): a jet through an opening of area a in a
/// passage of area A contracts past its edge (the vena contracta) and
/// expands again beyond it, and the eddies of that expansion take
/// Δp = ζ·½ρu² (u the speed in the opening; Borda–Carnot). For a thin
/// sharp-edged orifice ζ = (1 − σ + 0.707·√(1 − σ))², σ = a/A (Idelchik,
/// Handbook of Hydraulic Resistance, diagram 4-15): 1.86 for a hole a
/// quarter of its passage, 1 at a half, 0 where the passage doesn't
/// narrow. Spread over the length L of the block-to-block path it is the
/// drag ζ/(2L)·|u|·u (c = ζ/2L). The face's open area is `a`, A the
/// smaller of the two blocks' widest open sections across the axis (so
/// air along a floor or a ramp, as wide as its passage, loses nothing).
/// A 10 cm hole into a 20 cm block's passage: ζ ≈ 1.86, about 5 % of the
/// air's speed through it a tick at 0.2 m/s. It is the loss that takes a
/// room's breathing through a hole out (with `OVER_TICKS` softened so the
/// over term doesn't feed it faster); alone it halved the hut's ringing.
/// Integers.
pub fn orifice_drag(mask_i: u64, mask_j: u64, a: i64, axis: usize) -> i64 {
    if a <= 0 { return 0 }
    let wide = |m: u64| -> i64 {
        let mut best = 0;
        for s in 0..FR {
            let mut n = 0;
            for d in 0..FR3 as usize {
                let l = [d % FR, d / FR % FR, d / (FR * FR)];
                if l[axis] == s && m >> d & 1 == 1 { n += 1 }
            }
            best = best.max(n);
        }
        best
    };
    let big = wide(mask_i).min(wide(mask_j));
    if a >= big { return 0 }
    // ζ in thousandths, σ = a/big.
    let rest = (big - a) * 1_000 / big; // 1 − σ, ‰
    let r = rest + 707 * isqrt(rest * 1_000) / 1_000;
    let zeta = r * r / 1_000;
    // c = ζ / (2L), and `give` takes the two blocks' sum (2c), × 1000: ζ‰ / L [mm] × 1000.
    zeta * 1_000 / (FR as i64 * crate::substance::CELL_MM)
}

/// ⌊√n⌋, integers.
pub const fn isqrt(n: i64) -> i64 {
    if n <= 0 { return 0 }
    let mut x = n;
    let mut y = (x + 1) / 2;
    while y < x { x = y; y = (x + n / x) / 2 }
    x
}

/// Share of a face's velocity (and of the pressure's push on it) that drag
/// leaves after a tick, permille: 1/(1 + c·|u|·dt), with c summed over the
/// two blocks' drag (each block is half the way) in 1/m × 1000, u in mm/s.
fn give(c_milli2: i64, u: i64) -> i64 {
    if c_milli2 <= 0 { return 1_000 }
    // c/2 [1/m] × |u| [m/s] × dt [s] = c_milli2/2000 × u/1000 × dt_ms/1000
    let x = c_milli2 as i128 * u.unsigned_abs() as i128 * TICK.0 as i128 / 2;
    (1_000_000_000_000i128 / (1_000_000_000 + x)) as i64
}

impl FaceVelocity for Flow {
    fn as_flow(&self) -> Option<&Flow> { Some(self) }
    /// A cell's + face along `axis`: on a block face, that face's velocity;
    /// inside a block, linear between the block's two faces.
    fn face(&self, x: i64, y: i64, z: i64, axis: usize) -> i64 {
        if let Some(e) = &self.edge {
            // A window: its own faces, another window's, or the coarse flow beyond them.
            if let Some(v) = self.window_face(x, y, z, axis) { return v }
            for o in &e.others { if let Some(v) = o.window_face(x, y, z, axis) { return v } }
            return e.cell_face(x, y, z, axis);
        }
        self.face_local(x, y, z, axis)
    }
}

impl Flow {
    /// A window's velocity across the + face of cell (x, y, z) along `axis`,
    /// this window's or another's, if any window gives that face (none
    /// where only the coarse flow does). A flow without windows is one
    /// window over the whole box (as a sparse pool holding every brick).
    pub fn any_window_face(&self, x: i64, y: i64, z: i64, axis: usize) -> Option<i64> {
        let Some(e) = self.edge.as_ref() else {
            let n = [self.cx as i64 * FR as i64, self.cy as i64 * FR as i64, self.cz as i64 * FR as i64];
            let l = [x, y, z];
            let ok = (0..3).all(|k| if k == axis { l[k] >= -1 && l[k] < n[k] } else { l[k] >= 0 && l[k] < n[k] });
            return ok.then(|| self.face_local(x, y, z, axis));
        };
        self.window_face(x, y, z, axis).or_else(|| e.others.iter().find_map(|o| o.window_face(x, y, z, axis)))
    }

    /// A window's face, if (x, y, z)'s + face along `axis` is one of its own.
    #[inline]
    fn window_face(&self, x: i64, y: i64, z: i64, axis: usize) -> Option<i64> {
        if self.vel.is_empty() { return None }
        let e = self.edge.as_ref()?;
        let l = [x - e.origin[0], y - e.origin[1], z - e.origin[2]];
        let (lo, n) = match e.core {
            Some([a, b]) => ([a[0] - e.origin[0], a[1] - e.origin[1], a[2] - e.origin[2]], [b[0] - e.origin[0], b[1] - e.origin[1], b[2] - e.origin[2]]),
            None => ([0; 3], [self.cx as i64 * FR as i64, self.cy as i64 * FR as i64, self.cz as i64 * FR as i64]),
        };
        let ok = (0..3).all(|k| if k == axis { l[k] >= lo[k] - 1 && l[k] < n[k] } else { l[k] >= lo[k] && l[k] < n[k] });
        ok.then(|| self.face_local(l[0], l[1], l[2], axis))
    }
}

impl Flow {
    #[inline]
    fn face_local(&self, x: i64, y: i64, z: i64, axis: usize) -> i64 {
        let p = [x, y, z];
        let b = [x.div_euclid(FR as i64), y.div_euclid(FR as i64), z.div_euclid(FR as i64)];
        // How far this face is into its block, in cells (0: on a block face).
        let k = (p[axis] + 1).rem_euclid(FR as i64);
        if k == 0 { return self.block_face(b[0], b[1], b[2], axis) }
        let mut lo = b;
        lo[axis] -= 1;
        // Linear between the block's two faces (the mean of them at FR = 2).
        let fr = FR as i64;
        (self.block_face(b[0], b[1], b[2], axis) * k + self.block_face(lo[0], lo[1], lo[2], axis) * (fr - k)) / fr
    }
}


/// The pressure solve's coarse correction: an aggregation V-cycle. Level 0 is the flow's blocks; each
/// next level joins, within each 2×2×2 cube of the level below, the nodes
/// connected through open faces (so a wall through a cube splits it). The
/// operator at each level sums the faces' open-area weights (Galerkin with
/// piecewise-constant prolongation). Integers, red-black SOR at each level.
#[derive(Clone, Debug, Default)]
pub struct Aggregates { levels: Vec<AggLevel>, key: Vec<u64> }
impl PartialEq for Aggregates { fn eq(&self, _: &Aggregates) -> bool { true } }
impl Eq for Aggregates {}
impl core::hash::Hash for Aggregates { fn hash<H: core::hash::Hasher>(&self, _: &mut H) {} }

#[derive(Clone, Debug, Default)]
struct AggLevel {
    /// Each node of the level below (level 0: each block) → its node here.
    parent: Vec<u32>,
    /// Per node: its cube's coordinates (colour by their parity), Σ weights, neighbours.
    coord: Vec<[u32; 3]>,
    diag: Vec<i64>,
    adj: Vec<Vec<(u32, i64)>>,
}

/// Levels of aggregation above the blocks (40, 80, 160 cm at 10 cm cells).
pub const AGG_LEVELS: usize = 3;
/// SOR rounds at the coarsest level (one down and one up at the others).
pub const AGG_COARSEST_ROUNDS: usize = 10;

/// A whole box's hierarchy from its blocks' open cells (as `Flow::step`
/// builds it; fv-gpu builds the same from the masks it reads back).
pub fn aggregates_of(masks: &[u64], n: [usize; 3]) -> Aggregates {
    let ci = |x: usize, y: usize, z: usize| (z * n[1] + y) * n[0] + x;
    let open: Vec<bool> = masks.iter().map(|&m| m != 0).collect();
    let area: Vec<[i64; 6]> = (0..masks.len()).map(|i| open_area(masks, n, [i % n[0], i / n[0] % n[1], i / (n[0] * n[1])], false)).collect();
    build_aggregates(&open, &area, n, false, &ci)
}

pub fn build_aggregates(open: &[bool], area: &[[i64; 6]], n: [usize; 3], open_floor: bool, ci: &dyn Fn(usize, usize, usize) -> usize) -> Aggregates {
    let mut coord = vec![[0u32; 3]; open.len()];
    for z in 0..n[2] { for y in 0..n[1] { for x in 0..n[0] { coord[ci(x, y, z)] = [x as u32, y as u32, z as u32] } } }
    let nb = |i: usize, side: usize| -> Option<usize> {
        let (axis, up) = (side / 2, side % 2 == 1);
        let mut q = coord[i].map(|v| v as i64);
        q[axis] += if up { 1 } else { -1 };
        (q[axis] >= 0 && q[axis] < n[axis] as i64).then(|| ci(q[0] as usize, q[1] as usize, q[2] as usize))
    };
    // Beyond the grid: open air at zero pressure, but the box's floor.
    let dirichlet = |i: usize, side: usize| nb(i, side).is_none() && !(side == 4 && !open_floor);
    build_aggregates_by(open, area, coord.clone(), &nb, &dirichlet)
}

/// [`build_aggregates`] over any blocks: their coordinates, `nb(i, side)`
/// block `i`'s neighbour across face `side` (−x, +x, −y, +y, −z, +z), and
/// `dirichlet(i, side)` whether that face opens on air at zero pressure.
/// (The coarse flow's too: one code path for both levels.)
pub fn build_aggregates_by(open: &[bool], area: &[[i64; 6]], coord: Vec<[u32; 3]>, nb: &dyn Fn(usize, usize) -> Option<usize>, dirichlet: &dyn Fn(usize, usize) -> bool) -> Aggregates {
    // Level 0's graph: the blocks.
    let len = open.len();
    let mut diag = vec![0i64; len];
    let mut adj: Vec<Vec<(u32, i64)>> = vec![Vec::new(); len];
    for i in 0..len {
        if !open[i] { continue }
        for side in 0..6 {
            let ar = area[i][side];
            if ar == 0 { continue }
            match nb(i, side) {
                None => { if dirichlet(i, side) { diag[i] += 1_000 * ar } }
                Some(j) => {
                    if !open[j] { continue }
                    diag[i] += 1_000 * ar;
                    adj[i].push((j as u32, 1_000 * ar));
                }
            }
        }
    }
    let mut levels = Vec::new();
    let (mut coord, mut diag, mut adj, mut live) = (coord, diag, adj, open.to_vec());
    for _ in 0..AGG_LEVELS {
        let m = coord.len();
        // Components within each cube, numbered in order of their first node.
        let mut parent = vec![u32::MAX; m];
        let mut ncoord = Vec::new();
        for i in 0..m {
            if !live[i] || parent[i] != u32::MAX { continue }
            let id = ncoord.len() as u32;
            let cube = coord[i].map(|v| v >> 1);
            ncoord.push(cube);
            let mut stack = vec![i];
            parent[i] = id;
            while let Some(a) = stack.pop() {
                for &(b, _) in &adj[a] {
                    let b = b as usize;
                    if parent[b] == u32::MAX && coord[b].map(|v| v >> 1) == cube { parent[b] = id; stack.push(b) }
                }
            }
        }
        let nn = ncoord.len();
        let mut ndiag = vec![0i64; nn];
        let mut nadj: Vec<std::collections::BTreeMap<u32, i64>> = vec![Default::default(); nn];
        for i in 0..m {
            if !live[i] { continue }
            let pi = parent[i];
            ndiag[pi as usize] += diag[i];
            for &(j, k) in &adj[i] {
                let pj = parent[j as usize];
                if pj == pi { ndiag[pi as usize] -= k } else { *nadj[pi as usize].entry(pj).or_insert(0) += k }
            }
        }
        let nadj: Vec<Vec<(u32, i64)>> = nadj.into_iter().map(|m| m.into_iter().collect()).collect();
        levels.push(AggLevel { parent: parent.clone(), coord: ncoord.clone(), diag: ndiag.clone(), adj: nadj.clone() });
        coord = ncoord;
        diag = ndiag;
        adj = nadj;
        live = vec![true; nn];
    }
    Aggregates { levels, key: Vec::new() }
}

impl Aggregates {
    pub fn len(&self) -> usize { self.levels.len() }
    /// The correction to the blocks' pressure for residuals `r` (per block).
    pub fn correct(&self, r: &[i64]) -> Vec<i64> {
        if self.levels.is_empty() { return vec![0; r.len()] }
        let l0 = &self.levels[0];
        let mut rc = vec![0i64; l0.coord.len()];
        for (i, &v) in r.iter().enumerate() { if l0.parent[i] != u32::MAX { rc[l0.parent[i] as usize] += v } }
        let e = self.vcycle(0, &rc);
        (0..r.len()).map(|i| if l0.parent[i] != u32::MAX { e[l0.parent[i] as usize] } else { 0 }).collect()
    }

    /// The hierarchy as fv-gpu reads it (u32 words): word 0 the number of
    /// levels, then each level's header offset; a level's header holds its
    /// node count, the count of the level below, and the offsets of its
    /// arrays: parent (per node below; u32::MAX for a closed block),
    /// colour (cube parity), diag (i64, 2 words), the neighbour lists
    /// (start per node, then node, weight lo, weight hi) and the children
    /// lists (start per node, then nodes below), and three i64 scratch
    /// arrays (x, b, r) at `scratch` onward, words of the flow's scratch.
    pub fn to_words(&self, scratch: u32) -> Vec<u32> {
        const H: usize = 12;
        let nl = self.levels.len();
        let mut w = vec![0u32; 1 + nl];
        w[0] = nl as u32;
        let mut sc = scratch;
        for (l, lv) in self.levels.iter().enumerate() {
            let n = lv.coord.len();
            let np = lv.parent.len();
            let h = w.len();
            w[1 + l] = h as u32;
            w.resize(h + H, 0);
            w[h] = n as u32;
            w[h + 1] = np as u32;
            w[h + 2] = w.len() as u32;
            w.extend(lv.parent.iter().copied());
            w[h + 3] = w.len() as u32;
            w.extend(lv.coord.iter().map(|q| (q[0] + q[1] + q[2]) % 2));
            w[h + 4] = w.len() as u32;
            for &d in &lv.diag { w.push(d as u32); w.push((d >> 32) as u32) }
            w[h + 5] = w.len() as u32;
            let mut at = 0u32;
            for a in &lv.adj { w.push(at); at += a.len() as u32 }
            w.push(at);
            w[h + 6] = w.len() as u32;
            for a in &lv.adj { for &(j, k) in a { w.push(j); w.push(k as u32); w.push((k >> 32) as u32) } }
            // Children: the nodes below of each node, in order.
            let mut kids: Vec<Vec<u32>> = vec![Vec::new(); n];
            for (c, &p) in lv.parent.iter().enumerate() { if p != u32::MAX { kids[p as usize].push(c as u32) } }
            w[h + 7] = w.len() as u32;
            let mut at = 0u32;
            for k in &kids { w.push(at); at += k.len() as u32 }
            w.push(at);
            w[h + 8] = w.len() as u32;
            for k in &kids { w.extend(k.iter().copied()) }
            for k in 0..3 { w[h + 9 + k] = sc; sc += 2 * n as u32 }
        }
        w
    }

    /// The scratch words [`Aggregates::to_words`] needs from `scratch` on.
    pub fn scratch_words(&self) -> usize { self.levels.iter().map(|l| 6 * l.coord.len()).sum() }

    fn sor(l: &AggLevel, x: &mut [i64], b: &[i64], rounds: usize) {
        for round in 0..2 * rounds {
            let c = (round % 2) as u32;
            for i in 0..x.len() {
                let q = l.coord[i];
                if (q[0] + q[1] + q[2]) % 2 != c || l.diag[i] <= 0 { continue }
                let s: i64 = l.adj[i].iter().map(|&(j, k)| k * x[j as usize]).sum();
                let gs = (b[i] + s) / l.diag[i];
                x[i] += (gs - x[i]) * OVER_RELAX / 4;
            }
        }
    }

    fn vcycle(&self, lv: usize, b: &[i64]) -> Vec<i64> {
        let l = &self.levels[lv];
        let mut x = vec![0i64; b.len()];
        if lv + 1 == self.levels.len() { Self::sor(l, &mut x, b, AGG_COARSEST_ROUNDS); return x }
        Self::sor(l, &mut x, b, 1);
        let r: Vec<i64> = (0..x.len()).map(|i| b[i] - (l.diag[i] * x[i] - l.adj[i].iter().map(|&(j, k)| k * x[j as usize]).sum::<i64>())).collect();
        let up = &self.levels[lv + 1];
        let mut rc = vec![0i64; up.coord.len()];
        for (i, &v) in r.iter().enumerate() { rc[up.parent[i] as usize] += v }
        let e = self.vcycle(lv + 1, &rc);
        for i in 0..x.len() { x[i] += e[up.parent[i] as usize] }
        Self::sor(l, &mut x, b, 1);
        x
    }
}
