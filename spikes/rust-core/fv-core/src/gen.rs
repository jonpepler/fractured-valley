//! A procedural world: a seed, a canonical edit log and coarse state fields
//! (decision 10.1). Fine 10 cm cells are a cache, built from these three
//! when something wakes them and folded back into them when it goes quiet.
//!
//! - [`Generator`]: a pure, integer-only function from a brick key to its
//!   512 cells ([`GenBrick`]), the same bits on every machine and in any
//!   order. A valley along y with a meandering river, hills either side and
//!   an endless plateau beyond the rims (the world has no edge), soil over
//!   stone, grass on dry ground, open water in the river and hollows below
//!   the water level, and trees (a 20 cm trunk and a ball of leaves, bonded
//!   as [`crate::scene::natural_bonds`] says). Every cell is at the
//!   background climate ([`Generator::quiet`]): air and plants at the
//!   lapse rate's temperature for their brick layer and a set humidity;
//!   ground and water at one ground temperature, moist pores saturated, so
//!   still ground is a fixed point of fv-core's physics and sleeps. Quiet
//!   air and deep stone come out as one cell per brick
//!   ([`GenBrick::Uniform`]), found from a bound on the terrain's height
//!   without generating the brick.
//! - [`Edits`]: the cells that differ from what the generator makes, in
//!   64 m regions, each brick packed as a compact diff against its
//!   generated cells. A region is canonical and hashed on its own; with a
//!   store, regions live in files and only those read lately stay in memory.
//! - [`Coarse`]: per coarse cell (40 cm or 1.6 m), the air's deviation from
//!   the background climate: energy and each gas, stored only where nonzero.
//!   Folding a quiet brick ([`Edits::fold`]) keeps its matter in the edit log
//!   and moves the rest of its state, exactly, to the coarse field.
//! - [`Save`]: the three together, as bytes: the save game and what a
//!   joining peer receives.

use std::collections::BTreeMap;

use crate::cell::{Cell, BOND_X, BOND_Y, BOND_Z, CHAR, MINERAL, VOLATILE};
use crate::ledger::Totals;
use crate::rng::{hash, Hasher};
use crate::scene::{natural_bonds, noise};
use crate::substance::*;
use crate::units::*;
use crate::world::{World, B, BRICK_CELLS};

const BI: i64 = B as i64;

// ------------------------------------------------------------- params ----

/// The background climate every generated cell starts in.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Climate {
    /// Air (and ground) temperature at z = 0.
    pub t0: Temperature,
    /// How much colder it gets per km of height, mK (6 500: the standard atmosphere).
    pub lapse_mk_per_km: i64,
    /// Water vapour per litre of air, µg (8 600: ~50 % humidity at 20 °C).
    pub vapour_per_l: i64,
    /// The temperature of solid matter (anything air doesn't blow through)
    /// and open water, at every depth: one value, so still ground holds no
    /// gradient and can sleep (`crate::sleep`). By default the air's at the
    /// valley floor.
    pub ground: Temperature,
}

/// How far from the origin a generated world read from a save or a
/// checkpoint may reach (cells, either way): 2^18 cells (26 km at 10 cm)
/// across and 2^15 (3.3 km) up and down, far beyond the 1 km valley. The
/// generator's parameters are checked against it ([`Params::check`]), and
/// every brick a save holds or a checkpoint's box covers must lie within it.
pub const SAVE_REACH_XY: i64 = 1 << 18;
pub const SAVE_REACH_Z: i64 = 1 << 15;

/// Whether brick `key` (world bricks) lies within a save's reach.
pub fn in_save_reach(key: [i32; 3]) -> bool {
    let fits = |k: i32, reach: i64| k as i64 * BI >= -reach && (k as i64 + 1) * BI <= reach;
    fits(key[0], SAVE_REACH_XY) && fits(key[1], SAVE_REACH_XY) && fits(key[2], SAVE_REACH_Z)
}

/// The terrain's shape and contents. All lengths are in cells.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Params {
    pub climate: Climate,
    /// x of the river's mean course.
    pub valley_x: i64,
    /// How far the river swings either side of its mean course.
    pub meander: i64,
    /// Length along y of one swing feature.
    pub meander_scale: i64,
    /// Height of the valley floor at the river.
    pub floor_z: i64,
    /// Distance from the river to the rim; beyond it is plateau.
    pub half_width: i64,
    /// How much higher the rim is than the floor.
    pub rim_rise: i64,
    /// Detail: (feature size, peak-to-peak height) per octave of value noise.
    pub octaves: [(i64, i64); 4],
    /// The river's channel: half its width and its depth at the middle.
    pub river_half_width: i64,
    pub river_depth: i64,
    /// The river's water stands this high above its channel's middle (its
    /// surface follows the valley's larger hills along its course).
    pub river_fill: i64,
    /// No longer used (open water is worked out at rest: see
    /// [`Generator::water_top`]); kept so old saves read.
    pub water_level: i64,
    /// The valley's fall along its river, cells per 10 000 cells (1 km):
    /// its floor falls toward +y, from `floor_z` at row 0.
    pub fall: i64,
    /// The river's discharge, L/s.
    pub river_flow: i64,
    /// The river's Manning roughness, thousandths.
    pub river_n_milli: i64,
    /// Lakes are filled on a fixed grid of square tiles this many cells on
    /// a side (from (0, 0)), each over itself and `tile_margin` cells
    /// around it, wider than the largest noise feature (see
    /// [`Generator::lake_fill`]). Both multiples of [`LAKE_SAMPLE`].
    pub lake_tile: i64,
    pub tile_margin: i64,
    /// Soil thickness (min, max) over stone, and the size of its variation.
    pub soil: (i64, i64),
    pub soil_scale: i64,
    /// A tree in one grid square of this size in `tree_one_in`.
    pub tree_grid: i64,
    pub tree_one_in: i64,
    pub trunk_height: i64,
    pub crown_radius: i64,
    /// Moisture per mille of the solid: grass, soil, living wood and leaves (as in `scene`).
    pub moisture: [i64; 4],
    /// How dry the season is, per mille: 1 000 the height of a dry season,
    /// 0 a wet one. It sets the dead fuel's moisture and how much of the
    /// grass has cured ([`Params::dead_fuel`]); the weather may drive it
    /// later. Negative: no dead fuel, every plant living (saves from before
    /// it, which have no such word, read so).
    pub dryness: i64,
}

impl Params {
    /// The default lake tile and its margin, cells (`lake_tile`,
    /// `tile_margin`).
    pub const DEFAULT_LAKES: (i64, i64) = (10_240, 2_560);
}

impl Default for Params {
    /// The 1 km valley of spike C (`genedits`, `walk`) in fv-core materials.
    fn default() -> Params {
        Params {
            climate: Climate { t0: celsius(15), lapse_mk_per_km: 6_500, vapour_per_l: FRESH_AIR_PER_L[Gas::Vapour as usize].0, ground: Temperature(celsius(15).0 - 6_500 * 120 * CELL_MM / 1_000_000) },
            valley_x: 5_000, meander: 1_500, meander_scale: 2_000,
            floor_z: 120, half_width: 5_000, rim_rise: 250,
            octaves: [(2_400, 80), (600, 30), (150, 8), (30, 2)],
            river_half_width: 60, river_depth: 15, river_fill: 11, water_level: 118,
            fall: 30, river_flow: 5_000, river_n_milli: 35, lake_tile: Params::DEFAULT_LAKES.0, tile_margin: Params::DEFAULT_LAKES.1,
            soil: (6, 12), soil_scale: 200,
            tree_grid: 80, tree_one_in: 12, trunk_height: 40, crown_radius: 15,
            moisture: [1_200, 150, 900, 1_400],
            dryness: 1_000,
        }
    }
}

impl Params {
    fn to_words(&self) -> Vec<i64> {
        let c = &self.climate;
        let mut v = vec![c.t0.0, c.lapse_mk_per_km, c.vapour_per_l, c.ground.0, self.valley_x, self.meander, self.meander_scale, self.floor_z, self.half_width, self.rim_rise];
        for (s, a) in self.octaves { v.push(s); v.push(a) }
        v.extend([self.river_half_width, self.river_depth, self.river_fill, self.water_level, self.soil.0, self.soil.1, self.soil_scale, self.tree_grid, self.tree_one_in, self.trunk_height, self.crown_radius]);
        v.extend(self.moisture);
        v.extend([self.fall, self.river_flow, self.river_n_milli]);
        v.extend([self.lake_tile, self.tile_margin]);
        // Written only when there is dead fuel, so a world without it saves as before.
        if self.dryness >= 0 { v.push(self.dryness) }
        v
    }
    /// How many words [`Params::to_words`] gives (with dead fuel).
    fn words() -> usize { Params::default().to_words().len() }

    fn try_from_words(v: &[i64]) -> Result<Params, String> {
        if !(v.len() == Params::words() || v.len() == Params::words() - 1) { return Err(format!("a save's generator has {} parameters; this build's has {}", v.len(), Params::words())) }
        let mut i = 0;
        let mut n = || { i += 1; v[i - 1] };
        Ok(Params {
            climate: Climate { t0: Temperature(n()), lapse_mk_per_km: n(), vapour_per_l: n(), ground: Temperature(n()) },
            valley_x: n(), meander: n(), meander_scale: n(), floor_z: n(), half_width: n(), rim_rise: n(),
            octaves: [(n(), n()), (n(), n()), (n(), n()), (n(), n())],
            river_half_width: n(), river_depth: n(), river_fill: n(), water_level: n(), soil: (n(), n()), soil_scale: n(),
            tree_grid: n(), tree_one_in: n(), trunk_height: n(), crown_radius: n(),
            moisture: [n(), n(), n(), n()],
            fall: n(), river_flow: n(), river_n_milli: n(), lake_tile: n(), tile_margin: n(),
            dryness: if v.len() == Params::words() { n() } else { -1 },
        })
    }

    /// Whether a generator can be made from these parameters and work
    /// anywhere within a save's reach ([`SAVE_REACH_XY`], [`SAVE_REACH_Z`])
    /// without panicking or taking unbounded time or memory: what a save
    /// read from outside is held to ([`Save::try_import`]). Each bound is
    /// far wider than any world made so far (the default is the 1 km
    /// valley); together they keep the ground within the `i16` cells a lake
    /// tile stores, a lake tile to at most 6 × 6 km² (with its margin; about
    /// 2.5 times the default's), the river's reach to at most a million
    /// rows upstream and 200 000 down, and every divisor nonzero.
    pub fn check(&self) -> Result<(), String> {
        let c = &self.climate;
        let within = |name: &str, v: i64, lo: i64, hi: i64| if v >= lo && v <= hi { Ok(()) } else { Err(format!("a save's generator parameter {name} = {v}, outside {lo}..={hi}")) };
        // Temperatures: -100 °C to 100 °C (mK).
        within("t0", c.t0.0, 173_150, 373_150)?;
        within("ground", c.ground.0, 173_150, 373_150)?;
        within("lapse_mk_per_km", c.lapse_mk_per_km, -20_000, 20_000)?;
        within("vapour_per_l", c.vapour_per_l, 0, 1_000_000)?;
        within("valley_x", self.valley_x, -SAVE_REACH_XY, SAVE_REACH_XY)?;
        within("meander", self.meander, -(1 << 16), 1 << 16)?;
        within("meander_scale", self.meander_scale, 1, 1 << 20)?;
        within("floor_z", self.floor_z, -4_096, 4_096)?;
        within("half_width", self.half_width, 1, 1 << 20)?;
        within("rim_rise", self.rim_rise, -4_096, 4_096)?;
        for &(s, a) in &self.octaves { within("an octave's size", s, 1, 1 << 20)?; within("an octave's height", a, -2_048, 2_048)? }
        within("river_half_width", self.river_half_width, 1, 256)?;
        within("river_depth", self.river_depth, 0, 256)?;
        within("river_fill", self.river_fill, -4_096, 4_096)?;
        within("water_level", self.water_level, -SAVE_REACH_Z, SAVE_REACH_Z)?;
        within("soil.0", self.soil.0, 0, 256)?;
        within("soil.1", self.soil.1, self.soil.0, 256)?;
        within("soil_scale", self.soil_scale, 1, 1 << 20)?;
        within("tree_grid", self.tree_grid, 1, 1 << 16)?;
        within("tree_one_in", self.tree_one_in, -(1 << 20), 1 << 20)?;
        within("trunk_height", self.trunk_height, 0, 256)?;
        within("crown_radius", self.crown_radius, 0, 64)?;
        for &m in &self.moisture { within("moisture", m, 0, 100_000)? }
        // Faster than the river's least fall (`river_reach`), at most 4 %.
        within("fall", self.fall, MIN_FALL_UM * 10_000 / CELL_UM + 1, 400)?;
        within("river_flow", self.river_flow, 0, 50_000)?;
        within("river_n_milli", self.river_n_milli, 10, 200)?;
        within("lake_tile", self.lake_tile, LAKE_SAMPLE, 16_384)?;
        within("tile_margin", self.tile_margin, 0, 4_096)?;
        if self.lake_tile % LAKE_SAMPLE != 0 || self.tile_margin % LAKE_SAMPLE != 0 { return Err("a save's lake tiles and margins aren't whole samples".into()) }
        // (Negative only when the save has no such word: see `to_words`.)
        if self.dryness != -1 { within("dryness", self.dryness, 0, 1 << 20)? }
        let (up, down) = river_reach(self);
        within("the river's reach upstream", up, 0, 1_000_000)?;
        within("the river's reach downstream", down, 0, 200_000)?;
        // A river block reads the raw blocks from its own to its reach
        // downstream (`river_block`): all of them kept at once, or each is
        // worked out again for every block (some 50 raw blocks, 17 s and
        // more a brick, past the cache's 48). Within the cache, one to spare.
        let raw = (RIVER_BLOCK + down) / RIVER_BLOCK + 1;
        if raw > RIVER_BLOCKS_KEPT as i64 - 1 { return Err(format!("a save's river reaches {down} rows downstream, {raw} river blocks, more than the generator keeps ({})", RIVER_BLOCKS_KEPT - 1)) }
        // The ground's height anywhere a lake tile or the river's bed may be
        // worked out (rows up to the reach and a tile beyond the save's),
        // with the bed cut at most a cell per 500 rows of reach below the
        // natural ground and the river's water above it: within i16 cells.
        let rows = SAVE_REACH_XY + up + down + self.lake_tile + self.tile_margin + 2 * RIVER_BLOCK;
        let detail: i64 = self.octaves.iter().map(|&(_, a)| a.abs() / 2 + 1).sum();
        let high = self.floor_z.abs() + self.rim_rise.abs() + self.river_depth + rows * self.fall / 10_000 + detail + up / 500 + down / 500 + LEVEE + 64;
        if high > 30_000 { return Err(format!("a save's generator could make ground {high} cells high, beyond what a lake tile holds")) }
        Ok(())
    }

    /// Whether the ground was made under trees rather than grass: crowns
    /// cover at least [`WOODED`] of it.
    fn wooded(&self) -> bool {
        self.tree_one_in > 0 && 3_142 * self.crown_radius * self.crown_radius >= WOODED * self.tree_grid * self.tree_grid * self.tree_one_in
    }

    /// The dead fuel's moisture (per mille of its solid) and the share of
    /// the grass that has cured (per mille), from [`Params::dryness`]:
    /// 80 ‰ and 800 ‰ at the height of a dry season, 400 ‰ and 200 ‰ in a
    /// wet one. Dead fine fuel comes to equilibrium with the air within
    /// hours: 5–10 % on a dry summer afternoon, over 30 % (above where litter
    /// and cured grass stop carrying a fire, ~25–35 %) after rain (Rothermel
    /// 1972; Anderson 1982). By late summer annual grassland is fully cured
    /// and perennial pasture mostly so (Cheney & Sullivan 2008).
    pub fn dead_fuel(&self) -> Option<(i64, i64)> {
        if self.dryness < 0 { return None }
        let d = self.dryness.min(1_000);
        Some((400 - d * 320 / 1_000, 200 + d * 600 / 1_000))
    }
}

/// µm per cell.
const CELL_UM: i64 = CELL_MM * 1_000;

// ------------------------------------------------------- water at rest ----

/// The generator's water at rest (decision 14.6, the water spike's
/// §15.7): what it paints is still from the first tick, but for the
/// river's steady flow. Every number is a function of the seed, the
/// parameters and the absolute position only: nothing depends on where a
/// world, a table or the player is, or on what was worked out before.
///
/// - **The river** falls along the valley. Its bed (the channel's middle) is
///   the natural ground's, cut down wherever that would rise or fall less
///   than [`MIN_FALL_UM`] a row going downstream (+y), so it never ponds:
///   bed(y) = min over y' ≤ y of nat(y') − (y − y')·MIN_FALL. The valley
///   falls faster than that (`fall`), so a point further upstream than the
///   river's upstream reach (the noise's whole range over the difference of
///   the two falls) can never be the minimum, and the bed is worked out from
///   there: the same at any row wherever the work starts. Its water stands
///   at the lowest whole cell at which its channel carries its discharge
///   (`river_flow`) for the bed's slope over ±25 m, each 10 cm strip across
///   it by Manning (as a shallow-water grid conveys it), raised to the
///   highest such level downstream (a backwater: a 1-D steady profile).
///   Since the bed falls at least MIN_FALL a row and the normal depth is
///   bounded, only the downstream reach can be higher. Rows are worked out
///   in blocks of [`RIVER_BLOCK`].
/// - **Lakes**, on a fixed grid of tiles (`lake_tile` cells, from (0, 0)):
///   over each tile and a margin wider than the largest noise feature
///   (`tile_margin`, 256 m), the ground sampled every 40 cm (the middle
///   cell of each 4 × 4 square, as the water spike samples it) is filled to
///   the height where its water spills (Priority-Flood, Barnes et al.
///   2014), with the margin's edge and the river's water as the outlets.
///   So every closed hollow is full to its spill height, and a hollow
///   beside the river stands at the river's level. Beyond the valley's rim
///   (`half_width` from the river) the plateau drains: it is level but for
///   the noise, so where a hollow there spills would depend on ground any
///   distance away, and no margin would do. The valley's sides fall toward
///   the river (5 %) faster than the noise rises over the margin, so in the
///   valley it does. The tile keeps its own
///   squares; the tests check that a wider margin, or a window across a
///   tile's edge, gives the same water.
///
/// Integer only, the same on every machine and thread count; built on
/// first use and shared by every generator of the same seed and
/// parameters, a few tiles and blocks at a time.
struct Water {
    /// Unique among the process's water caches (for the per-thread shortcut).
    id: u64,
    /// Rows upstream that can lower the bed, and downstream that can raise
    /// the water (see [`Generator::river_reach`]).
    up: i64,
    down: i64,
    /// Bed and normal-depth surface per block of rows.
    raw: std::sync::Mutex<Kept<i64, RawBlock>>,
    /// The river's rows per block.
    rivers: std::sync::Mutex<Kept<i64, Vec<RiverRow>>>,
    /// Only what the lake lookups read of each tile (see [`LakeTops`]).
    lakes: std::sync::Mutex<Kept<(i64, i64), LakeTops>>,
}

/// A block of rows before the backwater: each row's bed (µm) and the
/// surface (cells) at which its channel carries the discharge.
struct RawBlock { bed: Vec<i64>, normal: Vec<i64> }

type Slot<T> = std::sync::Arc<std::sync::OnceLock<std::sync::Arc<T>>>;

/// A few things worked out once and kept, least recently used dropped.
struct Kept<K, T> { cap: usize, clock: u64, items: Vec<(K, u64, Slot<T>)> }

impl<K: PartialEq + Copy, T> Kept<K, T> {
    fn new(cap: usize) -> Self { Kept { cap, clock: 0, items: Vec::new() } }
}

/// The thing for `k`, built (outside the lock) if it isn't kept.
fn kept<K: PartialEq + Copy, T>(m: &std::sync::Mutex<Kept<K, T>>, k: K, build: impl FnOnce() -> T) -> std::sync::Arc<T> {
    let slot = {
        let mut g = m.lock().expect("water cache");
        g.clock += 1;
        let now = g.clock;
        if let Some(e) = g.items.iter_mut().find(|e| e.0 == k) { e.1 = now; e.2.clone() } else {
            if g.items.len() >= g.cap {
                let old = (0..g.items.len()).min_by_key(|&i| g.items[i].1).unwrap();
                g.items.swap_remove(old);
            }
            let s: Slot<T> = Default::default();
            g.items.push((k, now, s.clone()));
            s
        }
    };
    slot.get_or_init(|| std::sync::Arc::new(build())).clone()
}

/// One row of the river (see [`Generator::river_row`]).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct RiverRow {
    /// The bed's surface at the channel's middle, µm.
    pub bed_um: i64,
    /// The top of the water at the channel's middle (cells, a surface).
    pub top: i64,
    /// Its depth there, mm.
    pub depth_mm: i64,
}

/// The river's bed falls at least this much a row going downstream: 0.2 %.
pub const MIN_FALL_UM: i64 = CELL_UM / 500;
/// Rows each side the bed's slope is taken over, for the normal depth.
pub const SLOPE_ROWS: i64 = 250;
/// Cells each side of the river's channel raised to its water, if lower.
pub const LEVEE: i64 = 16;
/// Cells between lake samples.
pub const LAKE_SAMPLE: i64 = 4;
/// Rows of the river worked out (and kept) together.
pub const RIVER_BLOCK: i64 = 4_096;
/// Lake tiles and river blocks kept per seed and parameters (a lake tile of
/// 1 km keeps 13 MB: its water tops, not its fill and ground).
const LAKE_TILES_KEPT: usize = 4;
const RIVER_BLOCKS_KEPT: usize = 48;

/// One lake tile's water at rest (see [`Generator::lake_fill`]).
pub struct LakeTile {
    /// The first sample's corner (cells), and samples across and along.
    x0: i64,
    y0: i64,
    nx: usize,
    ny: usize,
    /// Per sample: the top of the water at rest over it (cells, a surface:
    /// the ground's top where it is dry), and the ground's top.
    fill: Vec<i16>,
    ground: Vec<i16>,
}

impl core::fmt::Debug for LakeTile {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "LakeTile {{ corner: ({}, {}), samples: {}×{} }}", self.x0, self.y0, self.nx, self.ny)
    }
}

impl core::fmt::Debug for Generator {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Generator").field("seed", &self.seed).field("params", &self.params).field("tag", &String::from_utf8_lossy(&self.tag.tag)).finish()
    }
}

impl LakeTile {
    /// The sample holding column (x, y), if the tile covers it.
    fn sample(&self, x: i64, y: i64) -> Option<usize> {
        let (i, j) = ((x - self.x0).div_euclid(LAKE_SAMPLE), (y - self.y0).div_euclid(LAKE_SAMPLE));
        (i >= 0 && j >= 0 && (i as usize) < self.nx && (j as usize) < self.ny).then(|| j as usize * self.nx + i as usize)
    }

    /// The highest cell of lake water over column (x, y): its sample's
    /// water top less one, where the sample is under water (`i64::MIN`
    /// where it's dry or outside the tile).
    pub fn lake_top(&self, x: i64, y: i64) -> i64 { self.sample(x, y).map_or(i64::MIN, |k| self.top_of(k)) }

    fn top_of(&self, k: usize) -> i64 { if self.fill[k] > self.ground[k] { self.fill[k] as i64 - 1 } else { i64::MIN } }

    /// The highest [`LakeTile::lake_top`] over columns x0..=x1, y0..=y1 (of
    /// this tile): what [`LakeTops`] gives the generator (and is tested against).
    #[cfg(test)]
    fn lake_top_max(&self, x0: i64, y0: i64, x1: i64, y1: i64) -> i64 {
        let (i0, j0) = ((x0 - self.x0).div_euclid(LAKE_SAMPLE).max(0), (y0 - self.y0).div_euclid(LAKE_SAMPLE).max(0));
        let (i1, j1) = ((x1 - self.x0).div_euclid(LAKE_SAMPLE).min(self.nx as i64 - 1), (y1 - self.y0).div_euclid(LAKE_SAMPLE).min(self.ny as i64 - 1));
        let mut m = i64::MIN;
        for j in j0..=j1 { for i in i0..=i1 { m = m.max(self.top_of(j as usize * self.nx + i as usize)) } }
        m
    }

    /// The samples: (corner x, corner y, columns, rows) in cells and
    /// samples, and per sample its water's top and ground's top (cells).
    pub fn samples(&self) -> (i64, i64, usize, usize, &[i16], &[i16]) { (self.x0, self.y0, self.nx, self.ny, &self.fill, &self.ground) }

    /// What the lookups read of this tile, in half the memory.
    fn tops(&self) -> LakeTops {
        let top = self.fill.iter().zip(&self.ground).map(|(&f, &g)| if f > g { f } else { LakeTops::DRY }).collect();
        LakeTops { x0: self.x0, y0: self.y0, nx: self.nx, ny: self.ny, top }
    }
}

/// The lake tiles this thread has used while it holds a [`LakePin`] (by
/// water cache and tile), and the samples it filled meanwhile.
struct Pinned { tiles: std::collections::BTreeMap<(u64, (i64, i64)), std::sync::Arc<LakeTops>>, filled: u64 }

thread_local! { static PINNED: std::cell::RefCell<Option<Pinned>> = const { std::cell::RefCell::new(None) }; }

/// While held, every lake tile this thread uses is kept, not only the last
/// few: an import, which walks its box's bricks in key order (z, y, x),
/// fills each tile of a box wider than the few kept once, not once a row
/// (a cache only: the same lookups). It costs a tile's tops (13 MB at the
/// defaults) for each tile the box touches. Dropped, they go.
pub struct LakePin(());

impl LakePin {
    /// Pins this thread's lake tiles (see [`LakePin`]); `None` if they
    /// already are (the outer pin keeps them).
    pub fn new() -> Option<LakePin> {
        PINNED.with(|p| { let mut p = p.borrow_mut(); if p.is_some() { None } else { *p = Some(Pinned { tiles: Default::default(), filled: 0 }); Some(LakePin(())) } })
    }
    /// The lake samples this thread has filled since it was pinned.
    pub fn filled(&self) -> u64 { PINNED.with(|p| p.borrow().as_ref().map_or(0, |m| m.filled)) }
}

impl Drop for LakePin {
    fn drop(&mut self) { PINNED.with(|p| *p.borrow_mut() = None) }
}

/// A lake tile as the generator keeps it: per sample only the water's top
/// where it is under water ([`LakeTops::DRY`] where it's dry), so its
/// lookups give exactly [`LakeTile`]'s in half the memory. (Under water,
/// the fill is above the ground, so never [`LakeTops::DRY`] itself.)
struct LakeTops { x0: i64, y0: i64, nx: usize, ny: usize, top: Vec<i16> }

impl LakeTops {
    const DRY: i16 = i16::MIN;

    fn sample(&self, x: i64, y: i64) -> Option<usize> {
        let (i, j) = ((x - self.x0).div_euclid(LAKE_SAMPLE), (y - self.y0).div_euclid(LAKE_SAMPLE));
        (i >= 0 && j >= 0 && (i as usize) < self.nx && (j as usize) < self.ny).then(|| j as usize * self.nx + i as usize)
    }

    /// As [`LakeTile::lake_top`].
    fn lake_top(&self, x: i64, y: i64) -> i64 { self.sample(x, y).map_or(i64::MIN, |k| self.top_of(k)) }

    fn top_of(&self, k: usize) -> i64 { let t = self.top[k]; if t != LakeTops::DRY { t as i64 - 1 } else { i64::MIN } }

    /// The highest [`LakeTops::lake_top`] over columns x0..=x1, y0..=y1 (of this tile).
    fn lake_top_max(&self, x0: i64, y0: i64, x1: i64, y1: i64) -> i64 {
        let (i0, j0) = ((x0 - self.x0).div_euclid(LAKE_SAMPLE).max(0), (y0 - self.y0).div_euclid(LAKE_SAMPLE).max(0));
        let (i1, j1) = ((x1 - self.x0).div_euclid(LAKE_SAMPLE).min(self.nx as i64 - 1), (y1 - self.y0).div_euclid(LAKE_SAMPLE).min(self.ny as i64 - 1));
        let mut m = i64::MIN;
        for j in j0..=j1 { for i in i0..=i1 { m = m.max(self.top_of(j as usize * self.nx + i as usize)) } }
        m
    }
}

/// The conveyance of water standing at `surface_um` over strips 10 cm wide
/// whose ground tops are `floor` (µm): Σ d^(5/3) over the strips, d in mm
/// (as the cube root of d⁵, mm^(5/3)). With Manning's n (thousandths) on a
/// slope of S_ppm per million the strips carry Σ × √S_ppm × 10³ / (10⁶ × n)
/// L/s (Σ d^(5/3) √S / n × 0.1 m). Never less for lower ground.
fn conveyance(floor: &[i64], surface_um: i64) -> u128 {
    floor.iter().map(|&f| d53(((surface_um - f).max(0) / 1_000) as u64)).sum()
}

/// ⌊∛(d⁵)⌋, from a table for the usual depths.
fn d53(d: u64) -> u128 {
    static TABLE: std::sync::OnceLock<Vec<u128>> = std::sync::OnceLock::new();
    let t = TABLE.get_or_init(|| (0..8_192u128).map(|d| icbrt(d * d * d * d * d)).collect());
    match t.get(d as usize) { Some(&v) => v, None => { let d = d as u128; icbrt(d * d * d * d * d) } }
}

/// ⌊∛v⌋ in integers.
fn icbrt(v: u128) -> u128 {
    let (mut lo, mut hi) = (0u128, 1u128);
    while hi * hi * hi <= v { hi *= 2 }
    while hi - lo > 1 { let m = (lo + hi) / 2; if m * m * m <= v { lo = m } else { hi = m } }
    lo
}

/// Priority-Flood (Barnes et al. 2014) on an `nx × ny` lattice of ground
/// tops: each sample's height of water at rest, the lowest level its water
/// can spill at. Outlets: the lattice's edge (at its ground) and every
/// sample with a river level (`river`, else `i16::MIN`) at that level.
/// Four neighbours; a bucket queue by level, so it is linear in the samples.
fn fill_to_spill(ground: &[i16], river: &[i16], nx: usize, ny: usize) -> Vec<i16> {
    let n = nx * ny;
    let lo = *ground.iter().min().unwrap_or(&0) as i64;
    let hi = ground.iter().copied().chain(river.iter().copied()).max().unwrap_or(0) as i64;
    let mut buckets: Vec<Vec<u32>> = vec![Vec::new(); (hi - lo + 1) as usize];
    let mut fill = vec![i16::MAX; n];
    let push = |fill: &mut Vec<i16>, buckets: &mut Vec<Vec<u32>>, k: usize, f: i16| {
        if f < fill[k] { fill[k] = f; buckets[(f as i64 - lo) as usize].push(k as u32) }
    };
    for k in 0..n {
        let (x, y) = (k % nx, k / nx);
        if river[k] != i16::MIN { push(&mut fill, &mut buckets, k, ground[k].max(river[k])) }
        else if x == 0 || y == 0 || x == nx - 1 || y == ny - 1 { push(&mut fill, &mut buckets, k, ground[k]) }
    }
    let mut level = 0;
    while level < buckets.len() {
        let Some(k) = buckets[level].pop() else { level += 1; continue };
        let k = k as usize;
        let f = (level as i64 + lo) as i16;
        if fill[k] < f { continue }
        let (x, y) = (k % nx, k / nx);
        for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
            let (a, b) = (x as i64 + dx, y as i64 + dy);
            if a < 0 || b < 0 || a >= nx as i64 || b >= ny as i64 { continue }
            let m = b as usize * nx + a as usize;
            // The river's water stands at its own level, whatever is beside it.
            if river[m] != i16::MIN { continue }
            let g = ground[m].max(f);
            if g < fill[m] {
                fill[m] = g;
                let at = (g as i64 - lo) as usize;
                buckets[at].push(m as u32);
            }
        }
    }
    fill
}

/// A fall of `um` µm over `rows` rows, per million.
fn slope_ppm(um: i64, rows: i64) -> i64 { um * 1_000_000 / (rows * CELL_UM) }

/// What [`conveyance`] × √S_ppm × 10³ × the strips' width (mm) must reach
/// to carry the river's discharge: Q (L/s) × 10⁶ × n (thousandths) × 100.
fn discharge_need(p: &Params) -> u128 { p.river_flow as u128 * 1_000_000 * p.river_n_milli as u128 * 100 }

/// The process's water caches, one per seed and parameters while a
/// generator uses it.
fn water_for(seed: u64, params: &Params) -> std::sync::Arc<Water> {
    use std::sync::{Arc, Mutex, Weak};
    static ALL: Mutex<Vec<(u64, Vec<i64>, Weak<Water>)>> = Mutex::new(Vec::new());
    static IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let words = params.to_words();
    let mut all = ALL.lock().expect("water caches");
    all.retain(|e| e.2.strong_count() > 0);
    if let Some(w) = all.iter().find(|e| e.0 == seed && e.1 == words).and_then(|e| e.2.upgrade()) { return w }
    let (up, down) = river_reach(params);
    let w = Arc::new(Water {
        id: IDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed), up, down,
        raw: Mutex::new(Kept::new(RIVER_BLOCKS_KEPT)), rivers: Mutex::new(Kept::new(RIVER_BLOCKS_KEPT)), lakes: Mutex::new(Kept::new(LAKE_TILES_KEPT)),
    });
    all.push((seed, words, Arc::downgrade(&w)));
    w
}

/// The river's reach (rows): how far upstream a low point can still lower
/// the bed, and how far downstream a row's water can still raise it.
///
/// Upstream: with u(y) = nat(y)·µm + MIN_FALL·y, the bed is
/// min over y' ≤ y of u(y') − MIN_FALL·y. The valley's floor falls `fall`
/// cells a km, so u(y') − u(y) ≥ (y − y')·(fall − MIN_FALL) − (1 + R) cells
/// for the noise's whole range R (and a cell for rounding the fall): beyond
/// `up` rows upstream, no u is below u(y) itself, so it can't be the minimum.
///
/// Downstream: the water stands between 1 and k cells above the bed's cell,
/// k the depth at which the bare parabola of the channel (the least of any
/// row's cross-sections: natural ground lower than it only widens one)
/// carries the discharge at the least slope. The bed falls at least
/// MIN_FALL a row, so `down` = k cells of fall on, no row's water reaches
/// higher than this row's.
fn river_reach(p: &Params) -> (i64, i64) {
    let r = p.river_half_width;
    assert!(r >= 1, "the river has a channel");
    let lean = p.fall * CELL_UM - MIN_FALL_UM * 10_000;
    assert!(lean > 0, "the valley must fall faster than the river's least fall ({} cells a km)", MIN_FALL_UM * 10_000 / CELL_UM);
    let range: i64 = p.octaves.iter().map(|&(_, a)| a.abs()).sum();
    let up = (CELL_UM * (2 + range) * 10_000 + lean - 1) / lean + 1;
    let floor: Vec<i64> = (-r + 1..r).map(|d| p.river_depth * d * d / (r * r) * CELL_UM).collect();
    let root = crate::tables::isqrt((slope_ppm(MIN_FALL_UM, 1) * 1_000_000) as u64) as u128;
    let need = discharge_need(p);
    let mut k = 1;
    while conveyance(&floor, k * CELL_UM) * root * (CELL_MM as u128) < need { k += 1 }
    let down = (k * CELL_UM + MIN_FALL_UM - 1) / MIN_FALL_UM + 1;
    (up, down)
}

// ------------------------------------------------------------ generated ----

/// One brick's generated cells: one cell for all 512, or each of them.
/// Canonical: `Cells` never holds 512 equal cells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenBrick {
    Uniform(Cell),
    Cells(Box<[Cell; BRICK_CELLS]>),
}

impl GenBrick {
    /// The cell at local index `l` (x fastest, as in a world brick).
    #[inline]
    pub fn cell(&self, l: usize) -> &Cell {
        match self { GenBrick::Uniform(c) => c, GenBrick::Cells(v) => &v[l] }
    }

    /// The 512 cells, in local index order.
    pub fn to_cells(&self) -> Box<[Cell; BRICK_CELLS]> {
        match self { GenBrick::Uniform(c) => Box::new([*c; BRICK_CELLS]), GenBrick::Cells(v) => v.clone() }
    }

    /// Writes the 512 cells into a brick's slice of a world.
    pub fn write(&self, out: &mut [Cell]) {
        match self { GenBrick::Uniform(c) => out.fill(*c), GenBrick::Cells(v) => out.copy_from_slice(&v[..]) }
    }

    /// The canonical form of 512 cells.
    pub fn of(cells: Box<[Cell; BRICK_CELLS]>) -> GenBrick {
        if cells.iter().all(|c| *c == cells[0]) { GenBrick::Uniform(cells[0]) } else { GenBrick::Cells(cells) }
    }

    pub fn is_uniform(&self) -> bool { matches!(self, GenBrick::Uniform(_)) }

    /// Every store in the brick, as the books count them.
    pub fn totals(&self, subs: &[Substance]) -> Totals {
        let mut t = Totals::default();
        match self {
            GenBrick::Uniform(c) => {
                t.add(c, subs);
                let n = BRICK_CELLS as i128;
                for v in [&mut t.thermal, &mut t.chemical, &mut t.nuclear, &mut t.solid_mass, &mut t.water_mass] { *v *= n }
                for g in t.gas_mass.iter_mut() { *g *= n }
            }
            GenBrick::Cells(v) => for c in v.iter() { t.add(c, subs) },
        }
        t
    }

    /// The brick's hash: its 512 cells in order, whichever way it is held.
    pub fn hash(&self) -> u64 {
        let mut h = Hasher::new(0x6e6b);
        for l in 0..BRICK_CELLS { h.cell(self.cell(l)) }
        h.finish()
    }

    /// How many different cells the brick holds.
    pub fn distinct(&self) -> usize {
        match self {
            GenBrick::Uniform(_) => 1,
            GenBrick::Cells(v) => { let mut pal: Vec<&Cell> = Vec::new(); for c in v.iter() { if !pal.contains(&c) { pal.push(c) } } pal.len() }
        }
    }

    /// Bytes this brick takes held as a palette (distinct cells, then a
    /// byte per place) or as one cell: what materialised storage costs.
    pub fn palette_bytes(&self) -> usize {
        let head = core::mem::size_of::<Cell>() + 16;
        match self {
            GenBrick::Uniform(_) => head,
            GenBrick::Cells(v) => {
                let mut pal: Vec<&Cell> = Vec::new();
                for c in v.iter() { if !pal.contains(&c) { pal.push(c) } }
                head + pal.len() * core::mem::size_of::<Cell>() + BRICK_CELLS
            }
        }
    }
}

// What a generated cell is made of, before it becomes a `Cell`.
const M_AIR: u8 = 0;
const M_STONE: u8 = 1;
const M_SOIL: u8 = 2;
const M_GRASS: u8 = 3;
const M_WOOD: u8 = 4;
const M_LEAVES: u8 = 5;
const M_WATER: u8 = 6;
/// Dead fuel, at the dead fuel's moisture ([`Params::dead_fuel`]): cured
/// grass (two cells tall, half a grass cell's fuel in each: 0.5 kg/m²);
/// dead foliage and fine twigs in a crown and along its trunk below it
/// (bonded as leaves are); leaf litter and fallen twigs two cells deep on
/// the ground under a crown (0.6 kg/m²; loose: bonded to nothing).
const M_GRASS_DEAD: u8 = 7;
const M_LEAVES_DEAD: u8 = 8;
const M_LITTER: u8 = 9;
/// Soil below the top 20 cm ([`M_SOIL`]), a kind for each 20 cm down.
const M_DEEP_SOIL: u8 = 10;
/// Organic matter in soil by 20 cm layer from the ground down, per mille of
/// its dry mass, the last for all below 1 m: the SOIL row's 60 at the top,
/// then falling as measured under temperate grassland (41, 23, 15, 12 and
/// 9 % of the first metre's carbon by layer) and temperate deciduous forest
/// (52, 21, 13, 8 and 6 %): Jobbágy & Jackson 2000, Ecol. Appl. 10:423–436,
/// tables 3 and 4.
const SOIL_ORGANIC: [[i64; 6]; 2] = [[60, 34, 22, 18, 13, 10], [60, 24, 15, 9, 7, 4]];
/// A valley is wooded, for its soil, when crowns cover this much of it, per
/// mille: the FAO's line for forest, a tenth.
const WOODED: i64 = 100;
const MATERIALS: usize = 15;
const SUBSTANCE_OF: [u8; MATERIALS] = [NONE, STONE, SOIL, GRASS, WOOD, LEAVES, NONE, GRASS, LEAVES, LEAVES, SOIL, SOIL, SOIL, SOIL, SOIL];
/// Of a crown's foliage, the share dead (per mille): the dead needles and
/// twigs a living crown holds.
const CROWN_DEAD: u64 = 150;


// Salts for the generator's hashes, one per feature.
const S_MEANDER: u64 = 0x6d65_616e;
const S_OCTAVE: u64 = 0x6f63_7400;
const S_SOIL: u64 = 0x736f_696c;
const S_TREE: u64 = 0x7472_6565;
const S_DEAD: u64 = 0x6465_6164;

#[derive(Copy, Clone, Debug)]
struct Tree { x: i64, y: i64, crown_z: i64 }

/// The most generated bricks [`Generator::ground_hash`] hashes: each is
/// made again when a save is written and read (some tens of µs each).
pub const GROUND_SAMPLE: usize = 64;

/// The columns of a box [`Generator::ground_hash`] hashes the ground of,
/// so that a box nobody has edited has its land's shape in it.
pub const GROUND_COLUMNS: usize = 8;

/// [`GROUND_COLUMNS`] columns (cells) spread over a box (`corner` and
/// `bricks`, in bricks: four along x by two along y, each in the middle of
/// its eighth or quarter), each with its surface brick: the brick of its
/// ground's height, within the box's layers. None for an empty box.
fn ground_columns(gen: &Generator, corner: [i32; 3], bricks: [u64; 3]) -> Vec<(i64, i64, [i32; 3])> {
    if bricks.iter().any(|&b| b == 0 || b > 1 << 30) { return Vec::new() }
    let (lo, n) = (corner.map(|v| v as i64 * BI), bricks.map(|b| b as i64 * BI));
    let top = corner[2] as i64 + bricks[2] as i64 - 1;
    (0..GROUND_COLUMNS as i64).map(|c| {
        let (i, j) = (c % 4, c / 4);
        let (x, y) = (lo[0] + (2 * i + 1) * n[0] / 8, lo[1] + (2 * j + 1) * n[1] / 4);
        let bz = gen.height(x, y).div_euclid(BI).clamp(corner[2] as i64, top);
        (x, y, [x.div_euclid(BI) as i32, y.div_euclid(BI) as i32, bz as i32])
    }).collect()
}

/// How a save's ground hash (`FVGH`) is checked on loading
/// ([`Save::try_import_within_as`]): over which bricks besides the edited
/// ones, which box's columns, and for whom.
#[derive(Clone, Copy, Debug, Default)]
pub struct GroundCheck<'a> {
    /// A checkpoint's resident bricks (generator keys), as the writer was
    /// given them ([`Save::export_parts_with`]).
    pub also: &'a [[i32; 3]],
    /// The box whose columns were hashed (corner and size, bricks).
    pub over: Option<([i32; 3], [u64; 3])>,
    /// A file the player chose themselves: any tag this build reads may be
    /// tried for the ground with the save's hash, and a refusal says the
    /// file is unharmed ([`ground_refused`]). Else a peer's: only the tags
    /// a peer may send ([`GenTag::from_a_peer`]).
    pub own_file: bool,
}

/// How a save refused for its ground begins ([`Save::try_import_within_as`]):
/// no generator this build has makes the ground it was saved on.
pub const GROUND_REFUSED: &str = "this valley's ground was made by a different version of the game";

/// The tag a save refused for its ground was saved as, from the refusal
/// (`why`), if it is one: for the page to offer to open it anyway.
pub fn ground_refused(why: &str) -> Option<&str> {
    let rest = why.strip_prefix(GROUND_REFUSED)?.strip_prefix(" (saved as ")?;
    rest.get(..4).filter(|_| rest.get(4..5) == Some(")"))
}

/// The bricks of `keys` [`Generator::ground_hash`] hashes: once each, in
/// key order (z, y, x), at most [`GROUND_SAMPLE`] spread evenly over them.
fn ground_sample(keys: &[[i32; 3]]) -> Vec<[i32; 3]> {
    let mut k = keys.to_vec();
    k.sort_unstable_by_key(|k| (k[2], k[1], k[0]));
    k.dedup();
    let n = k.len();
    if n <= GROUND_SAMPLE { return k }
    (0..GROUND_SAMPLE).map(|i| k[i * n / GROUND_SAMPLE]).collect()
}

/// A generator tag, a save's first four bytes: which generator made its
/// ground. Ground nobody touched is never saved but made again on loading,
/// so whatever changes what the generator makes from the same seed and
/// parameters (a substance's row it reads, the soil, a tree) needs a new
/// tag, today's first in [`GEN_TAGS`], and the old ways kept here for the
/// worlds saved with them. (`tests/gen.rs`'
/// `each_generator_tag_makes_the_ground_it_always_made` pins each.)
#[derive(Debug, PartialEq, Eq)]
pub struct GenTag {
    pub tag: [u8; 4],
    /// Soil as rich at every depth as at the top (before 28 December 2026).
    pub even_soil: bool,
    /// The substance rows of before 27 December 2026
    /// ([`table_before_27_dec`]), for the ground and for the world run.
    pub rows_before_27_dec: bool,
    /// A peer may send a world of it (`fv-wasm`'s sandbox): else it opens
    /// from the player's own file only. Every tag here may: the tag is in
    /// the bytes, read by a checked reader, and the joiner runs the world
    /// on the rows its host does (an FVGR from a peer since 28 Dec 2026,
    /// so a friend can join a valley opened from before 27 Dec).
    pub from_a_peer: bool,
    /// The builds that wrote it.
    pub made_by: &'static str,
}

/// Every generator tag this build reads, today's first: what each one's
/// ground differs in from today's.
pub static GEN_TAGS: [GenTag; 3] = [
    GenTag { tag: *b"FVG3", even_soil: false, rows_before_27_dec: false, from_a_peer: true, made_by: "since 53879637 (28 Dec 2026): soil poorer with depth" },
    GenTag { tag: *b"FVG2", even_soil: true, rows_before_27_dec: false, from_a_peer: true, made_by: "13 to 28 Dec 2026 (de23b416 to 53879637); read as e9c6e32 on made it" },
    GenTag { tag: *b"FVGR", even_soil: true, rows_before_27_dec: true, from_a_peer: true, made_by: "never: an FVG2 world from before e9c6e32 (27 Dec 2026), once this build has opened it as one" },
];

/// The tag of a world from before e9c6e32: its grass and leaves the rows
/// of before then (`GEN_TAGS[2]`).
pub static FVGR: &GenTag = &GEN_TAGS[2];

/// The world's generator: a seed and its parameters.
#[derive(Clone)]
pub struct Generator {
    /// Read-only (see [`Generator::seed`], [`Generator::params`]): the water
    /// worked out for them is kept with them.
    seed: u64,
    params: Params,
    pub subs: Vec<Substance>,
    /// The terrain's detail (its octaves of noise) differs by at most this
    /// many cells between a brick column's middle and any of the 9 × 9
    /// columns of the brick and its +x, +y neighbours: a bound worked out
    /// from the parameters (see [`Generator::new`]), checked by the tests.
    slack: i64,
    /// Which generator makes the ground: today's, or an older one a world
    /// saved with it keeps ([`GEN_TAGS`]).
    tag: &'static GenTag,
    /// The water at rest, worked out on first use and shared by every
    /// generator of the same seed and parameters.
    water: std::sync::Arc<Water>,
}

/// A bound on how much integer value noise (`scene::noise`) changes between
/// two columns `d` steps apart (Manhattan) at feature size `scale`: the
/// exact blend changes by at most 1.5 × 999 / scale a step (smoothstep's
/// slope is at most 1.5), and the integer one is within 6 of the exact one
/// (the rounded fraction moves smoothstep by at most 2.5, then the blend
/// rounds once).
fn noise_bound(scale: i64, d: i64) -> i64 { (1500 * d + scale - 1) / scale + 12 }

impl Generator {
    pub fn new(seed: u64, params: Params) -> Generator {
        // Over a 9 × 9 patch sampled at its middle: |dx| + |dy| ≤ 8. Each
        // octave's term is rounded toward zero, so it can move one more.
        let slack = params.octaves.iter().map(|&(s, a)| (noise_bound(s, 8) * a + 999) / 1000 + 1).sum();
        assert!(params.lake_tile > 0 && params.lake_tile % LAKE_SAMPLE == 0 && params.tile_margin >= 0 && params.tile_margin % LAKE_SAMPLE == 0, "lake tiles and margins are whole samples");
        Generator { seed, params, subs: table(), slack, tag: &GEN_TAGS[0], water: water_for(seed, &params) }
    }

    /// This generator, but its soil as rich at every depth as at the top, as
    /// all of them made it until 28 December 2026: for a world saved then
    /// (an `FVG2`), which goes on being made, and saved, as it was.
    pub fn with_even_soil(self) -> Generator { self.with_tag(&GEN_TAGS[1]) }
    /// See [`Generator::with_even_soil`].
    pub fn even_soil(&self) -> bool { self.tag.even_soil }

    /// This generator as tag `tag`'s made the ground (one of [`GEN_TAGS`]),
    /// its substances that tag's rows (any added after the table kept).
    pub fn with_tag(self, tag: &'static GenTag) -> Generator {
        let mut subs = Generator::rows(tag);
        subs.extend_from_slice(self.subs.get(subs.len()..).unwrap_or(&[]));
        Generator { tag, subs, ..self }
    }
    /// See [`Generator::with_tag`].
    pub fn tag(&self) -> &'static GenTag { self.tag }
    /// Tag `tag`'s substance table, before any added to it.
    pub fn rows(tag: &GenTag) -> Vec<Substance> { if tag.rows_before_27_dec { table_before_27_dec() } else { table() } }

    pub fn seed(&self) -> u64 { self.seed }
    pub fn params(&self) -> &Params { &self.params }
    /// The terrain's detail (its octaves of noise) differs by at most this
    /// many cells between a brick column's middle and any of the 9 × 9
    /// columns of the brick and its +x, +y neighbours: a bound worked out
    /// from the parameters, checked by the tests.
    pub fn slack(&self) -> i64 { self.slack }

    /// A hash of the ground this generator makes, as a save keeps it to
    /// tell, on loading, whether the ground made again is the ground it was
    /// saved on (`FVGH`, [`Save::export_parts_with`]): every material's
    /// generated cell at two heights (what it makes of each substance row
    /// it reads: mass, porosity, water, heat); the generated bricks of at
    /// most [`GROUND_SAMPLE`] of `keys` (a save's edited and resident
    /// bricks: the ground it is the difference from), spread evenly over
    /// them in key order; and, for a box (`over`: its corner and size, in
    /// bricks), the ground's height and surface brick at
    /// [`GROUND_COLUMNS`] columns spread over it, so the land's shape is in
    /// it where nothing is edited. The same keys, in any order, give the
    /// same hash. The rows only the run reads (stomata, strength) aren't in
    /// it: they change with the engine, under every tag at once.
    pub fn ground_hash(&self, keys: &[[i32; 3]], over: Option<([i32; 3], [u64; 3])>) -> u64 { self.ground_hash_of(&ground_sample(keys), over) }

    /// [`Generator::ground_hash`] of keys already sampled
    /// ([`ground_sample`]): at most [`GROUND_SAMPLE`] + [`GROUND_COLUMNS`]
    /// bricks made, whatever the save holds.
    fn ground_hash_of(&self, sample: &[[i32; 3]], over: Option<([i32; 3], [u64; 3])>) -> u64 {
        let mut h = Hasher::new(0x6772_6e64);
        for z in [0, 4 * BI * BI] { for m in 0..MATERIALS { h.cell(&self.prototype(m as u8, z)) } }
        for &k in sample.iter().take(GROUND_SAMPLE) {
            for v in k { h.u64(v as i64 as u64) }
            h.u64(self.brick(k).hash());
        }
        if let Some((corner, bricks)) = over {
            for (x, y, k) in ground_columns(self, corner, bricks) {
                for v in [x, y, self.height(x, y)] { h.u64(v as u64) }
                for v in k { h.u64(v as i64 as u64) }
                h.u64(self.brick(k).hash());
            }
        }
        h.finish()
    }

    /// The background temperature of air at height `z` (cells): the lapse
    /// rate, taken at the middle of the cell's brick layer so that a brick
    /// of quiet air is one cell.
    pub fn background(&self, z: i64) -> Temperature {
        let c = &self.params.climate;
        let mid_mm = (z.div_euclid(BI) * BI + BI / 2) * CELL_MM;
        Temperature(c.t0.0 - (c.lapse_mk_per_km as i128 * mid_mm as i128 / 1_000_000) as i64)
    }

    /// The background air's gas, for a gas space of `vol` mL.
    pub fn air_gas(&self, vol: i64) -> [Mass; GASES] {
        let mut g = [Mass(0); GASES];
        for k in 0..GASES {
            let per_l = if k == Gas::Vapour as usize { self.params.climate.vapour_per_l } else { FRESH_AIR_PER_L[k].0 };
            g[k] = Mass(per_l * vol / 1000);
        }
        g
    }

    /// A cell's matter (substance, bonds, solid, water, decay, fire front)
    /// with the background air in its gas space (saturated in moist
    /// ground), at the background
    /// temperature: the air's at height `z` for a cell air blows through,
    /// the ground's for any other and for open water. Generation builds
    /// every cell this way, so a cell whose matter is as generated comes
    /// back as generated.
    pub fn quiet(&self, c: &Cell, z: i64) -> Cell {
        let mut q = *c;
        q.flame = Energy(0);
        let vol = q.gas_volume_ml(&self.subs);
        q.gas = self.air_gas(vol);
        let ground = q.open_water() || !q.permeable(&self.subs);
        let t = if ground { self.params.climate.ground } else { self.background(z) };
        // Moist ground's pores hold air saturated at its temperature, as
        // `chem` would bring them to (else it evaporates forever and never
        // sleeps).
        if ground && (q.water.0 > 0 || q.ice.0 > 0) && !q.open_water() {
            q.gas[Gas::Vapour as usize] = Mass(crate::tables::tables().saturated_at(t).saturating_mul(vol) / 1_000);
        }
        q.set_temperature(t, &self.subs);
        q
    }

    /// What [`Generator::quiet`] gives a permeable cell's gas, without
    /// building the cell: its gas temperature and gas mass (µg), from the
    /// cell's gas room `vol` (mL), whether it is open water, and its height
    /// `z`. Exactly `quiet(c, z)`'s `gas_temperature()` and `gas_mass()` for
    /// any permeable `c` (its gas is the background air for `vol`; the
    /// latent heat added to its energy is taken off again).
    pub fn quiet_gas(&self, vol: i64, open_water: bool, z: i64) -> (Temperature, i64) {
        let gas = self.air_gas(vol);
        let t = if open_water { self.params.climate.ground } else { self.background(z) };
        let mut cap = HeatCapacity::ZERO;
        for k in 0..GASES { cap += gas[k] * GAS_SPECIFIC_HEAT[k] }
        let tg = if cap.0 <= 0 { Temperature(0) } else { (cap * t) / cap };
        (tg, gas.iter().map(|m| m.0).sum())
    }

    /// The generated cell of each material at height `z` (bonds unset).
    fn prototype(&self, m: u8, z: i64) -> Cell {
        let (s, t, mo) = (&self.subs, self.background(z), &self.params.moisture);
        let raw = match m {
            M_AIR => Cell::default(),
            M_STONE => Cell::solid_of(STONE, 1000, s[STONE as usize].typical_moisture, t, s),
            M_SOIL => Cell::solid_of(SOIL, 1000, mo[1], t, s),
            M_GRASS => Cell { living: true, ..Cell::solid_of(GRASS, 1000, mo[0], t, s) },
            M_DEEP_SOIL.. => {
                // Poorer in organic matter, mineral in its place: the same mass.
                let mut c = Cell::solid_of(SOIL, 1000, mo[1], t, s);
                let of = s[SOIL as usize].composition;
                let all = c.solid_mass().0;
                for k in [VOLATILE, CHAR] { c.solid[k].0 = all * SOIL_ORGANIC[self.params.wooded() as usize][(m - M_DEEP_SOIL) as usize + 1] / 1_000 * of[k] / (of[VOLATILE] + of[CHAR]) }
                c.solid[MINERAL].0 = all - c.solid[VOLATILE].0 - c.solid[CHAR].0;
                c.set_temperature(t, s);
                c
            }
            M_WOOD => Cell::solid_of(WOOD, 1000, mo[2], t, s),
            M_LEAVES => Cell { living: true, ..Cell::solid_of(LEAVES, 1000, mo[3], t, s) },
            M_GRASS_DEAD | M_LEAVES_DEAD | M_LITTER => {
                let dead = self.params.dead_fuel().map_or(mo[0], |d| d.0);
                // Cured grass stands two cells tall, half a grass cell's fuel in each.
                let share = if m == M_GRASS_DEAD { 500 } else { 1000 };
                Cell::solid_of(SUBSTANCE_OF[m as usize], share, dead, t, s)
            }
            _ => Cell::puddle(CELL_MM, t, s),
        };
        self.quiet(&raw, z)
    }

    // ------------------------------------------------------ terrain ----

    /// Ground height at a column: the top cell of soil (cells).
    pub fn height(&self, x: i64, y: i64) -> i64 {
        let rx = self.river_x(y);
        let h = self.natural(x, y, rx);
        let across = (x - rx).abs();
        self.channel(h, across, &self.river_row(y))
    }

    /// The ground `across` cells from the river's middle over its row `r`, from the natural ground `h`: in the channel, cut to the
    /// bed where it's higher; on its banks ([`LEVEE`] cells), no lower than
    /// the river's water, so the river stays in its channel.
    fn channel(&self, h: i64, across: i64, r: &RiverRow) -> i64 {
        let w = self.params.river_half_width;
        if across < w { h.min(self.carved(r.bed_um, across)) } else if across < w + LEVEE { h.max(r.top - 1) } else { h }
    }

    /// The ground before the river's bed is cut (river middle `rx`).
    fn natural(&self, x: i64, y: i64, rx: i64) -> i64 { self.base((x - rx).abs()) + self.fall_at(y) + self.detail(x, y) }

    /// The channel's ground `across` cells from its middle, over a bed
    /// whose surface is at `bed_um` µm: the channel's parabola from it.
    fn carved(&self, bed_um: i64, across: i64) -> i64 {
        let r = self.params.river_half_width;
        bed_um.div_euclid(CELL_UM) - 1 + self.params.river_depth * across * across / (r * r)
    }

    /// How far the valley floor has fallen at row y, from row 0 (where it
    /// is at `floor_z`).
    fn fall_at(&self, y: i64) -> i64 { (-y * self.params.fall).div_euclid(10_000) }

    /// The trees (trunk corner x, y and the height of the top of the
    /// trunk) whose trunk or crown reach into columns x0..=x1, y0..=y1.
    pub fn trees(&self, x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<[i64; 3]> {
        self.trees_near(x0, y0, x1, y1).iter().map(|t| [t.x, t.y, t.crown_z]).collect()
    }

    /// Where the river's middle is at row y.
    pub fn river_x(&self, y: i64) -> i64 {
        let p = &self.params;
        p.valley_x + (noise(self.seed ^ S_MEANDER, 0, y, p.meander_scale) - 500) * p.meander / 500
    }

    /// The highest cell of the river's water at row y (its steady flow; see
    /// [`Generator::river_row`]).
    pub fn river_surface(&self, y: i64) -> i64 { self.river_row(y).top - 1 }

    /// The highest cell of open water over column (x, y): water fills every
    /// cell above the ground up to it (none if it is the ground's own
    /// height or below). Water at rest: every closed hollow full to its
    /// spill height, and the river at its steady flow.
    pub fn water_top(&self, x: i64, y: i64) -> i64 {
        let rx = self.river_x(y);
        let river = if (x - rx).abs() < self.params.river_half_width { self.river_surface(y) } else { i64::MIN };
        river.max(self.lake_top(x, y))
    }

    /// The highest cell of lake water over column (x, y) (`i64::MIN` where
    /// its sample is dry; see [`Generator::lake_fill`]).
    pub fn lake_top(&self, x: i64, y: i64) -> i64 { self.with_lake_tile(x, y, |t| t.lake_top(x, y)) }

    /// The highest [`Generator::lake_top`] over columns x0..=x1, y0..=y1.
    fn lake_top_max(&self, x0: i64, y0: i64, x1: i64, y1: i64) -> i64 {
        let t = self.params.lake_tile;
        let mut m = i64::MIN;
        for j in y0.div_euclid(t)..=y1.div_euclid(t) {
            for i in x0.div_euclid(t)..=x1.div_euclid(t) { m = m.max(self.with_lake_tile(i * t, j * t, |l| l.lake_top_max(x0, y0, x1, y1))) }
        }
        m
    }

    /// The lake tile holding column (x, y): the grid's tile, filled over it
    /// and its margin (worked out afresh: what the lookups read of it is
    /// kept instead, see [`LakeTops`]).
    pub fn lake_tile(&self, x: i64, y: i64) -> LakeTile {
        let t = self.params.lake_tile;
        let key = (x.div_euclid(t), y.div_euclid(t));
        self.lake_fill(key.0 * t, key.1 * t, (key.0 + 1) * t, (key.1 + 1) * t, self.params.tile_margin)
    }

    /// The lookups' part of the lake tile holding column (x, y) (worked out
    /// on first use; a few are kept, and while this thread holds a
    /// [`LakePin`], every one it has used).
    fn lake_tops(&self, x: i64, y: i64) -> std::sync::Arc<LakeTops> {
        let t = self.params.lake_tile;
        let key = (x.div_euclid(t), y.div_euclid(t));
        let id = self.water.id;
        if let Some(p) = PINNED.with(|p| p.borrow().as_ref().and_then(|m| m.tiles.get(&(id, key)).cloned())) { return p }
        let tops = kept(&self.water.lakes, key, || {
            let side = ((t + 2 * self.params.tile_margin) / LAKE_SAMPLE) as u64;
            PINNED.with(|p| if let Some(m) = p.borrow_mut().as_mut() { m.filled += side * side });
            self.lake_tile(x, y).tops()
        });
        PINNED.with(|p| if let Some(m) = p.borrow_mut().as_mut() { m.tiles.insert((id, key), tops.clone()); });
        tops
    }

    /// `f` of the lake tile holding (x, y), through a per-thread shortcut
    /// to the last one.
    fn with_lake_tile<R>(&self, x: i64, y: i64, f: impl FnOnce(&LakeTops) -> R) -> R {
        use std::cell::RefCell;
        thread_local! { static LAST: RefCell<Option<(u64, (i64, i64), std::sync::Arc<LakeTops>)>> = const { RefCell::new(None) }; }
        let t = self.params.lake_tile;
        let key = (x.div_euclid(t), y.div_euclid(t));
        let id = self.water.id;
        LAST.with(|l| {
            let hit = matches!(&*l.borrow(), Some(e) if e.0 == id && e.1 == key);
            if !hit { let tile = self.lake_tops(x, y); *l.borrow_mut() = Some((id, key, tile)) }
            f(&l.borrow().as_ref().unwrap().2)
        })
    }

    /// The water at rest over the samples of columns x0..x1, y0..y1 (cells,
    /// whole samples), filled over them and `margin` cells around (see
    /// [`Water`]): what [`Generator::lake_tile`] keeps for its tile, and,
    /// for the tests, any other window.
    pub fn lake_fill(&self, x0: i64, y0: i64, x1: i64, y1: i64, margin: i64) -> LakeTile {
        for v in [x0, y0, x1, y1, margin] { assert_eq!(v.rem_euclid(LAKE_SAMPLE), 0, "lake windows are whole samples") }
        let (sx, sy) = (x0 - margin, y0 - margin);
        let (nx, ny) = (((x1 - x0 + 2 * margin) / LAKE_SAMPLE) as usize, ((y1 - y0 + 2 * margin) / LAKE_SAMPLE) as usize);
        let p = &self.params;
        let rows: Vec<(i64, i64, RiverRow)> = (0..ny).map(|j| { let y = sy + j as i64 * LAKE_SAMPLE + LAKE_SAMPLE / 2; (y, self.river_x(y), self.river_row(y)) }).collect();
        // The ground at each sample's middle cell, with the river's channel cut;
        // the river's water where it runs.
        let row_of = |j: usize| -> Vec<(i16, i16)> {
            let (y, rx, r) = rows[j];
            // (`detail` along the row, its noise's lattice values worked out
            // once each, not four times a sample an octave: the same numbers.)
            let detail = self.detail_row(sx + LAKE_SAMPLE / 2, LAKE_SAMPLE, nx, y);
            (0..nx).map(|i| {
                let x = sx + i as i64 * LAKE_SAMPLE + LAKE_SAMPLE / 2;
                let across = (x - rx).abs();
                let h = self.channel(self.base(across) + self.fall_at(y) + detail[i], across, &r);
                let top = i16::try_from(h + 1).expect("ground within i16 cells");
                // The river's water stands at its level; beyond the rim the
                // plateau drains (see `Water`).
                // (Fills are taken from these, so they fit too; a lake tile and
                // its kept tops store each exactly.)
                debug_assert!(across >= p.river_half_width || i16::try_from(r.top).is_ok(), "the river's water at {} cells is beyond what a lake tile stores", r.top);
                let seed = if across < p.river_half_width { r.top as i16 } else if across >= p.half_width { top } else { i16::MIN };
                (top, seed)
            }).collect()
        };
        let mut hs: Vec<Vec<(i16, i16)>> = vec![Vec::new(); ny];
        // Plain threads, not rayon: a rayon worker waiting here could pick up
        // a brick that waits on this very tile. (Not in the browser: plain
        // threads can't start there, so its rows go one by one; each row is
        // worked out alone, so the result is the same.)
        #[cfg(all(feature = "parallel", not(target_arch = "wasm32")))]
        {
            let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 16);
            let per = ny.div_ceil(threads).max(1);
            let row_of = &row_of;
            std::thread::scope(|s| for (c, chunk) in hs.chunks_mut(per).enumerate() {
                s.spawn(move || for (k, r) in chunk.iter_mut().enumerate() { *r = row_of(c * per + k) });
            });
        }
        #[cfg(not(all(feature = "parallel", not(target_arch = "wasm32"))))]
        for (j, r) in hs.iter_mut().enumerate() { *r = row_of(j) }
        let mut ground = Vec::with_capacity(nx * ny);
        let mut river = Vec::with_capacity(nx * ny);
        for r in hs { for (h, s) in r { ground.push(h); river.push(s) } }
        let fill = fill_to_spill(&ground, &river, nx, ny);
        // Keep the window's own samples.
        let (m, cx, cy) = ((margin / LAKE_SAMPLE) as usize, ((x1 - x0) / LAKE_SAMPLE) as usize, ((y1 - y0) / LAKE_SAMPLE) as usize);
        let crop = |v: &[i16]| -> Vec<i16> { (m..m + cy).flat_map(|j| v[j * nx + m..j * nx + m + cx].iter().copied()).collect() };
        LakeTile { x0, y0, nx: cx, ny: cy, fill: crop(&fill), ground: crop(&ground) }
    }

    /// The river at row y: its bed and the top of its water (see [`Water`]),
    /// worked out a block of rows at a time and kept.
    pub fn river_row(&self, y: i64) -> RiverRow {
        use std::cell::RefCell;
        thread_local! { static LAST: RefCell<Option<(u64, i64, std::sync::Arc<Vec<RiverRow>>)>> = const { RefCell::new(None) }; }
        let b = y.div_euclid(RIVER_BLOCK);
        let i = (y - b * RIVER_BLOCK) as usize;
        let id = self.water.id;
        LAST.with(|l| {
            if let Some(e) = &*l.borrow() { if e.0 == id && e.1 == b { return e.2[i] } }
            let rows = kept(&self.water.rivers, b, || self.river_block(b));
            let r = rows[i];
            *l.borrow_mut() = Some((id, b, rows));
            r
        })
    }

    /// Rows the river's bed can be lowered from upstream, and its water
    /// raised from downstream (see `river_reach`): a row's numbers depend
    /// on the ground of those rows only.
    pub fn river_reach(&self) -> (i64, i64) { (self.water.up, self.water.down) }

    /// The river's rows y0..y1, its bed's running minimum begun at row
    /// `start` and its backwater taken from row `end` (exclusive) up. The
    /// same as [`Generator::river_row`] for any `start` at least
    /// [`SLOPE_ROWS`] + the upstream reach above y0 and `end` the
    /// downstream reach past y1 (what the tests check).
    pub fn river_profile(&self, y0: i64, y1: i64, start: i64, end: i64) -> Vec<RiverRow> {
        assert!(start <= y0 - SLOPE_ROWS && end >= y1 && y1 >= y0);
        let bed = self.beds(start, y0 - SLOPE_ROWS, end + SLOPE_ROWS);
        let s = SLOPE_ROWS as usize;
        let normal: Vec<i64> = (0..(end - y0) as usize).map(|i| self.normal_top(y0 + i as i64, bed[s + i], bed[i], bed[2 * s + i])).collect();
        self.backwater(&bed[s..], &normal, (y1 - y0) as usize)
    }

    /// Block b of the river's rows.
    fn river_block(&self, b: i64) -> Vec<RiverRow> {
        let w = &self.water;
        let hi = (b + 1) * RIVER_BLOCK;
        let mut bed = Vec::new();
        let mut normal = Vec::new();
        for k in b..=(hi + w.down).div_euclid(RIVER_BLOCK) {
            let raw = kept(&w.raw, k, || self.raw_block(k));
            if k == b { bed = raw.bed.clone() }
            normal.extend_from_slice(&raw.normal);
        }
        self.backwater(&bed, &normal, RIVER_BLOCK as usize)
    }

    /// Block k's beds and normal surfaces, before the backwater.
    fn raw_block(&self, k: i64) -> RawBlock {
        let lo = k * RIVER_BLOCK;
        let n = RIVER_BLOCK as usize;
        let bed = self.beds(lo - SLOPE_ROWS - self.water.up, lo - SLOPE_ROWS, lo + RIVER_BLOCK + SLOPE_ROWS);
        let s = SLOPE_ROWS as usize;
        let normal = (0..n).map(|i| self.normal_top(lo + i as i64, bed[s + i], bed[i], bed[2 * s + i])).collect();
        RawBlock { bed: bed[s..s + n].to_vec(), normal }
    }

    /// The river's bed (µm at the channel's middle) over rows y0..y1: the
    /// natural ground's, never falling less than MIN_FALL a row from row
    /// `start` on.
    fn beds(&self, start: i64, y0: i64, y1: i64) -> Vec<i64> {
        assert!(start <= y0);
        let mut out = Vec::with_capacity((y1 - y0).max(0) as usize);
        let mut b = 0;
        for y in start..y1 {
            let rx = self.river_x(y);
            let nat = (self.natural(rx, y, rx) + 1) * CELL_UM;
            b = if y == start { nat } else { nat.min(b - MIN_FALL_UM) };
            if y >= y0 { out.push(b) }
        }
        out
    }

    /// The lowest whole cell at which row y's channel (bed `bed` µm)
    /// carries the discharge at the bed's slope from `up` to `down`
    /// (±SLOPE_ROWS rows), each 10 cm strip across it by Manning, as a
    /// shallow-water grid conveys it. (Its banks are raised to its water
    /// afterwards: see `channel`.)
    fn normal_top(&self, y: i64, bed: i64, up: i64, down: i64) -> i64 {
        let p = &self.params;
        let r = p.river_half_width;
        let s_ppm = slope_ppm(up - down, 2 * SLOPE_ROWS).max(slope_ppm(MIN_FALL_UM, 1));
        let root = crate::tables::isqrt((s_ppm * 1_000_000) as u64) as u128; // √S_ppm × 10³
        let rx = self.river_x(y);
        let floor: Vec<i64> = (-r + 1..r).map(|d| (self.natural(rx + d, y, rx).min(self.carved(bed, d.abs())) + 1) * CELL_UM).collect();
        let need = discharge_need(p);
        let mut t = bed.div_euclid(CELL_UM) + 1;
        while conveyance(&floor, t * CELL_UM) * root * (CELL_MM as u128) < need { t += 1 }
        t
    }

    /// Rows from beds and normal surfaces (row i of each the same row): the
    /// water raised to the highest normal surface at or below it, of
    /// all those given (enough to reach the downstream reach), first `n`.
    fn backwater(&self, bed: &[i64], normal: &[i64], n: usize) -> Vec<RiverRow> {
        let mut top = normal.to_vec();
        for i in (0..top.len() - 1).rev() { top[i] = top[i].max(top[i + 1]) }
        (0..n).map(|i| RiverRow { bed_um: bed[i], top: top[i], depth_mm: (top[i] * CELL_UM - bed[i]) / 1_000 }).collect()
    }

    /// The valley's profile at `across` cells from the river: the floor, the
    /// river's channel cut into it, rising to the rim, then plateau. Never
    /// lower further from the river.
    fn base(&self, across: i64) -> i64 {
        let p = &self.params;
        // (Plus `fall_at`: see `natural`.)
        let mut h = p.floor_z + across.min(p.half_width) * p.rim_rise / p.half_width.max(1);
        let r = p.river_half_width;
        if across < r { h -= p.river_depth * (r * r - across * across) / (r * r) }
        h
    }

    /// Hills and hollows: octaves of value noise.
    fn detail(&self, x: i64, y: i64) -> i64 {
        self.params.octaves.iter().enumerate().map(|(i, &(s, a))| (noise(self.seed ^ (S_OCTAVE + i as u64), x, y, s) - 500) * a / 1000).sum()
    }

    /// [`Generator::detail`] at `n` columns `x0`, `x0 + step`, … of row `y`,
    /// exactly: each octave's lattice values (`scene::noise`'s hashes) along
    /// the row worked out once, where `detail` hashes four a column.
    fn detail_row(&self, x0: i64, step: i64, n: usize, y: i64) -> Vec<i64> {
        let mut out = vec![0i64; n];
        if n == 0 { return out }
        let x1 = x0 + (n as i64 - 1) * step;
        for (o, &(scale, a)) in self.params.octaves.iter().enumerate() {
            let seed = self.seed ^ (S_OCTAVE + o as u64);
            let v = |gx: i64, gy: i64| (hash(seed, gx as u64, gy as u64, 0x7e1) % 1000) as i64;
            let sm = |t: i64| t * t * (3000 - 2 * t) / 1_000_000;
            let gy = y.div_euclid(scale);
            let sy = sm(y.rem_euclid(scale) * 1000 / scale);
            let g0 = x0.div_euclid(scale);
            let g1 = x1.div_euclid(scale) + 1;
            let near: Vec<i64> = (g0..=g1).map(|g| v(g, gy)).collect();
            let far: Vec<i64> = (g0..=g1).map(|g| v(g, gy + 1)).collect();
            for (i, d) in out.iter_mut().enumerate() {
                let x = x0 + i as i64 * step;
                let k = (x.div_euclid(scale) - g0) as usize;
                let sx = sm(x.rem_euclid(scale) * 1000 / scale);
                let top = near[k] * (1000 - sx) + near[k + 1] * sx;
                let bot = far[k] * (1000 - sx) + far[k + 1] * sx;
                *d += ((top * (1000 - sy) + bot * sy) / 1_000_000 - 500) * a / 1000;
            }
        }
        out
    }

    fn soil_depth(&self, x: i64, y: i64) -> i64 {
        let (lo, hi) = self.params.soil;
        lo + noise(self.seed ^ S_SOIL, x, y, self.params.soil_scale) * (hi - lo) / 1000
    }

    /// The tree in grid square (gx, gy), if it has one.
    fn tree(&self, gx: i64, gy: i64) -> Option<Tree> {
        let p = &self.params;
        if p.tree_one_in <= 0 || hash(self.seed ^ S_TREE, gx as u64, gy as u64, 0) % p.tree_one_in as u64 != 0 { return None }
        // The crown stays inside its square, so a brick looks in at most 4 squares.
        let margin = p.crown_radius + 2;
        let room = (p.tree_grid - 2 * margin).max(1) as u64;
        let x = gx * p.tree_grid + margin + (hash(self.seed ^ S_TREE, gx as u64, gy as u64, 1) % room) as i64;
        let y = gy * p.tree_grid + margin + (hash(self.seed ^ S_TREE, gx as u64, gy as u64, 2) % room) as i64;
        let base = self.height(x, y);
        if self.water_top(x, y) > base || (x - self.river_x(y)).abs() < p.river_half_width + 2 { return None }
        Some(Tree { x, y, crown_z: base + p.trunk_height })
    }

    /// The trees whose trunk or crown reach into columns x0..=x1, y0..=y1.
    fn trees_near(&self, x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<Tree> {
        let (g, r) = (self.params.tree_grid, self.params.crown_radius);
        let mut out = Vec::new();
        for gy in y0.div_euclid(g)..=y1.div_euclid(g) { for gx in x0.div_euclid(g)..=x1.div_euclid(g) {
            if let Some(t) = self.tree(gx, gy) {
                if t.x + 1 + r >= x0 && t.x - r <= x1 && t.y + 1 + r >= y0 && t.y - r <= y1 { out.push(t) }
            }
        }}
        out
    }

    /// What is at (x, y, z), given the column's ground height and soil depth.
    #[inline]
    fn material(&self, x: i64, y: i64, z: i64, h: i64, soil: i64, wet: i64, trees: &[Tree]) -> u8 {
        if z <= h - soil { return M_STONE }
        if z <= h { return match (h - z) / 2 { _ if self.tag.even_soil => M_SOIL, 0 => M_SOIL, d => M_DEEP_SOIL + (d - 1).min(4) as u8 } }
        let r = self.params.crown_radius;
        let dead = self.params.dead_fuel();
        let roll = |share: u64| hash(self.seed ^ S_DEAD, x as u64, y as u64, z as u64) % 1_000 < share;
        for t in trees {
            if (x == t.x || x == t.x + 1) && (y == t.y || y == t.y + 1) && z <= t.crown_z { return M_WOOD }
            let (dx, dy, dz) = (2 * (x - t.x) - 1, 2 * (y - t.y) - 1, 2 * (z - t.crown_z));
            if z > h + 1 && dx * dx + dy * dy + dz * dz <= 4 * r * r { return if dead.is_some() && roll(CROWN_DEAD) { M_LEAVES_DEAD } else { M_LEAVES } }
            // Dead lower branches round the trunk, from above the litter at
            // the trunk's foot (and above the litter where they stand) to the
            // crown, out of any water: every cell within one of the trunk,
            // and half of those one further out but the corners, 0.6 kg a
            // metre: the ladder a surface fire climbs. (On a slope an outer
            // one may rest on litter, unbonded.)
            let foot = t.crown_z - self.params.trunk_height;
            if dead.is_some() && z > foot.max(h) + 2 && z > wet && z < t.crown_z - r {
                let (ax, ay) = (dx.abs(), dy.abs());
                if ax.max(ay) == 3 || (ax.max(ay) == 5 && ax.min(ay) <= 3 && roll(500)) { return M_LEAVES_DEAD }
            }
        }
        if z <= wet { return M_WATER }
        if z == h + 1 {
            let Some((_, cured)) = dead else { return M_GRASS };
            // Leaf litter on the ground under a crown; elsewhere grass, part cured.
            if trees.iter().any(|t| { let (dx, dy) = (2 * (x - t.x) - 1, 2 * (y - t.y) - 1); dx * dx + dy * dy <= 4 * r * r }) { return M_LITTER }
            return if roll(cured as u64) { M_GRASS_DEAD } else { M_GRASS };
        }
        // The upper half of a cured tuft, or of the litter under a crown.
        if z == h + 2 && z - 1 > wet {
            let Some((_, cured)) = dead else { return M_AIR };
            if trees.iter().any(|t| { let (dx, dy) = (2 * (x - t.x) - 1, 2 * (y - t.y) - 1); dx * dx + dy * dy <= 4 * r * r }) { return M_LITTER }
            if hash(self.seed ^ S_DEAD, x as u64, y as u64, (z - 1) as u64) % 1_000 < cured as u64 { return M_GRASS_DEAD }
        }
        M_AIR
    }

    /// How far above the ground (cells) the grass reaches: cured grass
    /// stands two cells tall.
    fn grass_top(&self) -> i64 { if self.params.dead_fuel().is_some() { 2 } else { 1 } }

    /// Brick layers (inclusive) that a brick column may hold anything but
    /// uniform stone or air in: below the first every brick is uniform
    /// stone, above the last uniform air.
    pub fn column_span(&self, bx: i32, by: i32) -> (i32, i32) {
        let (x0, y0) = (bx as i64 * BI, by as i64 * BI);
        let (lo, hi, top, wet) = self.patch_bounds(x0, y0, &self.trees_near(x0, y0, x0 + BI, y0 + BI));
        // A layer is uniform stone when its top cell is sure to be stone
        // (see `brick`), and uniform air when it starts above everything.
        let first = (lo - self.params.soil.1 - (BI - 1)).div_euclid(BI) + 1;
        let last = top.max(hi + self.grass_top()).max(wet).div_euclid(BI);
        (first as i32, last as i32)
    }

    /// Bounds on ground height over the 9 × 9 columns of a brick and its +x,
    /// +y neighbours, the top of any tree reaching into them, and the top
    /// of any open water over them.
    /// The valley's profile is exact from each row's distance to the river
    /// (it never falls going away from the river); the detail is its value
    /// at the middle column, give or take `slack`.
    fn patch_bounds(&self, x0: i64, y0: i64, trees: &[Tree]) -> (i64, i64, i64, i64) {
        let (mut lo, mut hi, mut wet) = (i64::MAX, i64::MIN, self.lake_top_max(x0, y0, x0 + BI, y0 + BI));
        let d = self.detail(x0 + BI / 2, y0 + BI / 2);
        for y in y0..=y0 + BI {
            let c = self.river_x(y);
            let (a, b) = ((x0 - c).abs(), (x0 + BI - c).abs());
            let n = if c >= x0 && c <= x0 + BI { 0 } else { a.min(b) };
            let f = self.fall_at(y);
            lo = lo.min(self.base(n) + f + d - self.slack);
            hi = hi.max(self.base(a.max(b)) + f + d + self.slack);
            let r = self.river_row(y);
            // The cut channel is no lower than its bed, the banks no lower than its water.
            if n < self.params.river_half_width { lo = lo.min(self.carved(r.bed_um, 0)) }
            if n < self.params.river_half_width + LEVEE { hi = hi.max(r.top - 1) }
            if n < self.params.river_half_width { wet = wet.max(self.river_surface(y)) }
        }
        let top = trees.iter().map(|t| t.crown_z + self.params.crown_radius).max().unwrap_or(i64::MIN);
        (lo, hi, top, wet)
    }

    /// The generated brick at `key` (brick coordinates; any i32).
    pub fn brick(&self, key: [i32; 3]) -> GenBrick {
        let (x0, y0, z0) = (key[0] as i64 * BI, key[1] as i64 * BI, key[2] as i64 * BI);
        let trees = self.trees_near(x0, y0, x0 + BI, y0 + BI);
        let (lo, hi, top, wet) = self.patch_bounds(x0, y0, &trees);
        // Above everything: air.
        if z0 > hi + self.grass_top() && z0 > wet && z0 > top { return GenBrick::Uniform(self.prototype(M_AIR, z0)) }
        // Deep: stone, bonded on all three + faces (the cells beyond are stone or soil).
        if z0 + BI - 1 <= lo - self.params.soil.1 {
            let mut c = self.prototype(M_STONE, z0);
            c.bonds = BOND_X | BOND_Y | BOND_Z;
            return GenBrick::Uniform(c);
        }
        self.brick_full(key, &trees)
    }

    /// The same brick, cell by cell (no shortcut): what [`Generator::brick`]
    /// must equal.
    pub fn brick_cells(&self, key: [i32; 3]) -> GenBrick {
        let (x0, y0) = (key[0] as i64 * BI, key[1] as i64 * BI);
        self.brick_full(key, &self.trees_near(x0, y0, x0 + BI, y0 + BI))
    }

    fn brick_full(&self, key: [i32; 3], trees: &[Tree]) -> GenBrick {
        const P: usize = B + 1;
        let (x0, y0, z0) = (key[0] as i64 * BI, key[1] as i64 * BI, key[2] as i64 * BI);
        // Materials over the brick and one cell beyond on each + side (for bonds).
        let mut mat = [0u8; P * P * P];
        for y in 0..P {
            let wy = y0 + y as i64;
            for x in 0..P {
                let wx = x0 + x as i64;
                let (h, soil, wet) = (self.height(wx, wy), self.soil_depth(wx, wy), self.water_top(wx, wy));
                for z in 0..P { mat[(z * P + y) * P + x] = self.material(wx, wy, z0 + z as i64, h, soil, wet, trees) }
            }
        }
        let protos: [Cell; MATERIALS] = core::array::from_fn(|m| self.prototype(m as u8, z0));
        let mut cells = Box::new([protos[M_AIR as usize]; BRICK_CELLS]);
        for z in 0..B { for y in 0..B { for x in 0..B {
            let m = mat[(z * P + y) * P + x];
            let mut c = protos[m as usize];
            let a = SUBSTANCE_OF[m as usize];
            if a != NONE && m != M_LITTER {
                for (n, bit) in [(mat[(z * P + y) * P + x + 1], BOND_X), (mat[(z * P + y + 1) * P + x], BOND_Y), (mat[((z + 1) * P + y) * P + x], BOND_Z)] {
                    let b = SUBSTANCE_OF[n as usize];
                    if b != NONE && n != M_LITTER && natural_bonds(a, b) { c.bonds |= bit }
                }
            }
            cells[(z * B + y) * B + x] = c;
        }}}
        GenBrick::of(cells)
    }

    /// A box of the world, `bricks` bricks from brick `corner`, as a sparse
    /// pool with no brick resident: every brick is this generator's, with
    /// `edits` on top, until the levels refine it (`Sim::enable_levels_gen`).
    /// The air beyond the box, and the levels' one ambient, is at the
    /// background temperature of brick layer `ambient_layer` (a key).
    pub fn pool(&self, edits: Edits, corner: [i32; 3], bricks: [usize; 3], ambient_layer: i32) -> World {
        let mut w = World::new_pool(bricks[0] * B, bricks[1] * B, bricks[2] * B, self.seed, self.background(ambient_layer as i64 * BI));
        if self.tag.rows_before_27_dec { w.subs = Generator::rows(self.tag) }
        w.gen = Some(Box::new(crate::world::GenSource::new(self.clone(), corner, edits).with_box(bricks)));
        w
    }

    /// A box of the world, `bricks` bricks from brick `corner`, as an
    /// fv-core [`World`]: generated, with `edits` on top. Bonds across the
    /// box's faces are cut (as `scene::bond_all` leaves them), and the air
    /// beyond the box is at the background temperature of its top layer.
    pub fn world(&self, edits: &Edits, corner: [i32; 3], bricks: [usize; 3]) -> World {
        let top = (corner[2] as i64 + bricks[2] as i64) * BI - 1;
        let mut w = World::new(bricks[0] * B, bricks[1] * B, bricks[2] * B, self.seed, self.background(top));
        if self.tag.rows_before_27_dec { w.subs = Generator::rows(self.tag) }
        for bz in 0..bricks[2] { for by in 0..bricks[1] { for bx in 0..bricks[0] {
            let key = [corner[0] + bx as i32, corner[1] + by as i32, corner[2] + bz as i32];
            let s = w.index.slot_from_corner(bx, by, bz) as usize;
            edits.apply(self, key).write(&mut w.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS]);
            w.sleep.touch(s);
        }}}
        let (nx, ny, nz) = (w.nx, w.ny, w.nz);
        for z in 0..nz { for y in 0..ny { for x in 0..nx {
            let cut = (if x == nx - 1 { BOND_X } else { 0 }) | (if y == ny - 1 { BOND_Y } else { 0 }) | (if z == nz - 1 { BOND_Z } else { 0 });
            if cut != 0 { let i = w.idx(x, y, z); w.cells[i].bonds &= !cut }
        }}}
        w.next.clone_from(&w.cells);
        w
    }
}

// ------------------------------------------------------------ edit log ----

/// A brick key in the brick index's order: z, then y, then x.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Ord3(i32, i32, i32);
impl Ord3 {
    fn of(k: [i32; 3]) -> Ord3 { Ord3(k[2], k[1], k[0]) }
    fn key(self) -> [i32; 3] { [self.2, self.1, self.0] }
}

/// Bricks along x and y in an edit region: 80 bricks of 0.8 m, 64 m.
/// Bricks along x and y in an edit region: 80 bricks of 0.8 m, 64 m.
pub const REGION_BRICKS: i32 = 80;

/// The region (x, y) holding brick `key`: 64 m × 64 m, every height.
pub fn region_of(key: [i32; 3]) -> [i32; 2] { [key[0].div_euclid(REGION_BRICKS), key[1].div_euclid(REGION_BRICKS)] }

/// A region key in the index's order: y, then x.
type RKey = (i32, i32);
fn rkey(key: [i32; 3]) -> RKey { let [x, y] = region_of(key); (y, x) }

/// One region's edited bricks, each packed ([`pack`]: about 1–6 bytes a
/// cell). `canon` caches the hash and length of the region's canonical
/// bytes ([`region_bytes`]); `dirty` says they differ from its file.
#[derive(Clone, Default)]
struct Region {
    bricks: BTreeMap<Ord3, Box<[u8]>>,
    canon: std::sync::OnceLock<(u64, u64)>,
    dirty: bool,
}

/// What the index holds for each region with an edit: its canonical
/// bytes' hash and length (as last written, for a region in memory that
/// has changed since), its edited cells and bricks, the lowest and highest
/// brick layer (as last written), and `delta`: what its edited bricks add
/// to a generated world's books when the levels don't cover them (their
/// kept solids with the background air, less their generated cells: see
/// `Levels::untracked_edits`), kept up to date.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
struct Entry { hash: u64, len: u64, cells: u64, bricks: u64, z: [i32; 2], delta: Totals }

/// What went wrong with an edit store.
#[derive(Debug)]
pub enum StoreError {
    Io { path: std::path::PathBuf, err: std::io::Error },
    /// A file that isn't what the index says (corrupt, or another world's).
    Mismatch { path: std::path::PathBuf, what: String },
    /// Bytes that aren't an edit index.
    Format(String),
    /// [`Edits::set_store`] onto a directory with files in it.
    NotEmpty(std::path::PathBuf),
}

impl core::fmt::Display for StoreError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            StoreError::Io { path, err } => write!(f, "edit store: {}: {err}", path.display()),
            StoreError::Mismatch { path, what } => write!(f, "edit store: {} does not match the index ({what}): corrupt, or not this world's (the check is a 64-bit hash, not a cryptographic one)", path.display()),
            StoreError::Format(s) => write!(f, "edit store: not an edit index ({s})"),
            StoreError::NotEmpty(p) => write!(f, "edit store: {} is not empty (a store holds one edit log's files only)", p.display()),
        }
    }
}
impl std::error::Error for StoreError {}

fn io_err(path: &std::path::Path) -> impl FnOnce(std::io::Error) -> StoreError + '_ { move |err| StoreError::Io { path: path.to_path_buf(), err } }

/// The cells that differ from what the generator makes, in 64 m regions
/// ([`REGION_BRICKS`]). Canonical: a region's bytes depend only on its
/// cells (bricks in the brick index's order, z, then y, then x, then cells
/// in order), so equal worlds give equal bytes and hashes, region by
/// region, whatever the order of the edits that made them.
///
/// Every region is in memory unless the log has a store (an empty
/// directory, [`Edits::set_store`]). Then [`Edits::evict`] (each coarse
/// step) and [`Edits::flush`] write every changed region to a new file
/// named by its hash, then the index (`index.fvi`), and only then delete
/// the files the index no longer names: the store on disk is always a
/// whole edit log as it was at one write, whatever the moment a crash
/// comes. Regions [`Edits::evict`] doesn't keep leave memory and are read
/// again (checked against the index) when a brick in them is. A region
/// whose cells are all back as generated stops existing: no entry, no
/// file. The index is enough to check a region read from anywhere, so a
/// peer can join with the index and fetch only the regions it reads. The
/// check is a 64-bit hash: it catches corruption, not a peer in bad faith.
#[derive(Default)]
pub struct Edits {
    /// Every region with an edit, as it is now (hash and length as last written).
    index: BTreeMap<RKey, Entry>,
    /// The index as the store's `index.fvi` holds it (or is about to).
    disk: BTreeMap<RKey, Entry>,
    loaded: std::sync::RwLock<BTreeMap<RKey, std::sync::Arc<Region>>>,
    /// Guards nothing: only serialises region file reads, so threads asking
    /// for the same region at once read it once. A panic while reading
    /// poisons it, which is ignored (there's no state behind it to spoil).
    reading: std::sync::Mutex<()>,
    store: Option<std::path::PathBuf>,
    /// Files to delete once the index no longer names them.
    stale: Vec<String>,
    /// `disk` differs from `index.fvi`.
    index_stale: bool,
    /// The last write to the store that failed (the regions stay in memory).
    failed: Option<String>,
    /// Region files read (a counter, not state).
    reads: std::sync::atomic::AtomicU64,
}

impl Clone for Edits {
    /// A copy in memory, without the store (every region is read in; give
    /// the copy its own store with [`Edits::set_store`]).
    fn clone(&self) -> Edits {
        let loaded = self.index.keys().map(|&rk| (rk, self.peek(rk).expect("indexed"))).collect();
        let loaded: BTreeMap<RKey, std::sync::Arc<Region>> = loaded;
        let loaded = loaded.into_iter().map(|(rk, r)| (rk, std::sync::Arc::new(Region { dirty: true, ..(*r).clone() }))).collect();
        Edits { index: self.index.clone(), loaded: std::sync::RwLock::new(loaded), ..Edits::default() }
    }
}

impl PartialEq for Edits {
    /// The same regions with the same bytes.
    fn eq(&self, o: &Edits) -> bool {
        self.index.keys().eq(o.index.keys())
            && self.index.keys().all(|&rk| region_bytes(rk, &self.peek(rk).expect("indexed")) == region_bytes(rk, &o.peek(rk).expect("indexed")))
    }
}
impl Eq for Edits {}

impl core::fmt::Debug for Edits {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Edits {{ regions: {}, bricks: {}, cells: {}, hash: {:016x} }}", self.regions(), self.bricks(), self.cells(), self.hash())
    }
}

/// One region's summary ([`Edits::summaries`]).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct RegionSummary {
    pub region: [i32; 2],
    /// The lowest and highest brick layer with an edit.
    pub z: [i32; 2],
    /// What its edited bricks add to a generated world's books while the
    /// levels don't cover them.
    pub delta: Totals,
}

/// A cell's fields, in the order the diff encodes them. Ice is last, so a
/// diff's mask from before cells held it reads the same.
const FIELDS: usize = 21;
fn fields(c: &Cell) -> [i64; FIELDS] {
    [c.substance as i64, c.bonds as i64, c.marks() as i64, c.front as i64, c.solid[0].0, c.solid[1].0, c.solid[2].0, c.water.0,
     c.gas[0].0, c.gas[1].0, c.gas[2].0, c.gas[3].0, c.gas[4].0, c.gas[5].0, c.gas[6].0,
     c.energy.0, c.solid_energy.0, c.skin.0, c.nuclear.0, c.caught as i64, c.ice.0]
}
fn from_fields(f: &[i64; FIELDS]) -> Cell {
    let mut c = Cell {
        substance: f[0] as u8, bonds: f[1] as u8, front: f[3] as u16,
        solid: [Mass(f[4]), Mass(f[5]), Mass(f[6])], water: Mass(f[7]),
        gas: core::array::from_fn(|k| Mass(f[8 + k])),
        energy: Energy(f[15]), solid_energy: Energy(f[16]), skin: Energy(f[17]), nuclear: Energy(f[18]), caught: f[19] as u16, ice: Mass(f[20]), flame: Energy(0), ..Cell::default()
    };
    c.set_marks(f[2] as u8);
    c
}

/// The fields that are the cell's matter (the rest, its gas and heat, a
/// quiet cell takes from the background: [`Generator::quiet`]).
const MATTER: u32 = 0b1111 | 0b1111 << 4 | 1 << 18 | 1 << ICE;
/// Ice's field, the last.
const ICE: usize = FIELDS - 1;
/// How an edited cell is written: every field that differs from the
/// generated cell; only its matter's difference (a quiet cell); a quiet
/// cell's matter whole, as a new entry in the brick's palette, with its
/// bonds; a palette entry's index with its bonds; or a generated material
/// (`FORM_PROTO` + which) with its bonds.
const FORM_DIFF: u8 = 0;
const FORM_QUIET: u8 = 1;
const FORM_NEW: u8 = 2;
const FORM_PAL: u8 = 3;
const FORM_PROTO: u8 = 4;
/// The fields a palette entry holds: its matter less its bonds, and less
/// its ice: a cell with ice is never a palette entry (it is written as its
/// matter's difference), so an entry is as before cells held ice and old
/// edit logs read unchanged.
const ENTRY: u32 = MATTER & !(1 << 1) & !(1 << ICE);

fn put_var(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 { out.push(v as u8 | 0x80); v >>= 7 }
    out.push(v as u8);
}
fn put_zig(out: &mut Vec<u8>, v: i64) { put_var(out, ((v << 1) ^ (v >> 63)) as u64) }
/// A reader for bytes from a save or a checkpoint, which may be corrupt or
/// crafted: it never panics. Past the end (or after any other error it is
/// told of, [`Rd::fail`]) it gives zeros and keeps the first error, so a
/// parse can run on and check once, with [`Rd::ok`] or [`Rd::done`]; and
/// before anything is allocated from a count it read ([`Rd::count`]).
#[derive(Clone)]
pub(crate) struct Rd<'a> {
    pub(crate) b: &'a [u8], pub(crate) at: usize, err: Option<String>,
    /// The bytes' own tag says cells with ice may be in them (a
    /// checkpoint's: `checkpoint::get_cell`).
    pub(crate) ice: bool,
}
impl<'a> Rd<'a> {
    pub(crate) fn new(b: &'a [u8]) -> Rd<'a> { Rd { b, at: 0, err: None, ice: false } }
    /// Notes an error (the first is kept) and stops reading.
    pub(crate) fn fail(&mut self, why: impl Into<String>) { if self.err.is_none() { self.err = Some(why.into()) } self.at = self.b.len() }
    pub(crate) fn failed(&self) -> bool { self.err.is_some() }
    pub(crate) fn ok(&self) -> Result<(), String> { match &self.err { Some(e) => Err(e.clone()), None => Ok(()) } }
    /// [`Rd::ok`], and every byte read.
    pub(crate) fn done(&self, what: &str) -> Result<(), String> {
        self.ok()?;
        if self.at != self.b.len() { return Err(format!("trailing bytes in {what}")) }
        Ok(())
    }
    pub(crate) fn left(&self) -> usize { self.b.len() - self.at }
    /// The next `n` bytes (none, and an error, if there aren't so many).
    pub(crate) fn bytes(&mut self, n: u64) -> &'a [u8] {
        if n > self.left() as u64 { self.fail("ends early"); return &[] }
        let s = &self.b[self.at..self.at + n as usize];
        self.at += n as usize;
        s
    }
    pub(crate) fn take<const N: usize>(&mut self) -> [u8; N] {
        let mut a = [0; N];
        if N > self.left() { self.fail("ends early"); return a }
        a.copy_from_slice(&self.b[self.at..self.at + N]);
        self.at += N;
        a
    }
    pub(crate) fn byte(&mut self) -> u8 { self.take::<1>()[0] }
    pub(crate) fn u64(&mut self) -> u64 { u64::from_le_bytes(self.take()) }
    pub(crate) fn i64(&mut self) -> i64 { i64::from_le_bytes(self.take()) }
    pub(crate) fn i128(&mut self) -> i128 { i128::from_le_bytes(self.take()) }
    pub(crate) fn var128(&mut self) -> u128 {
        let (mut v, mut s) = (0u128, 0);
        loop {
            let b = self.byte();
            if self.failed() { return 0 }
            if s >= 128 { self.fail("a number too long"); return 0 }
            v |= ((b & 0x7f) as u128) << s;
            if b < 0x80 { return v }
            s += 7;
        }
    }
    pub(crate) fn var(&mut self) -> u64 {
        let (mut v, mut s) = (0u64, 0);
        loop {
            let b = self.byte();
            if self.failed() { return 0 }
            if s >= 64 { self.fail("a number too long"); return 0 }
            v |= ((b & 0x7f) as u64) << s;
            if b < 0x80 { return v }
            s += 7;
        }
    }
    /// A flow's velocity (mm/s, a word): within [`crate::flow::MAX_WIND`],
    /// else an error. (Not [`crate::flow::MAX_SPEED`], the most the flow
    /// gives a face inside the box: the box's sides carry the wind as it
    /// is, and a window's new blocks start from them.)
    pub(crate) fn speed(&mut self) -> i32 { let v = self.i64(); self.speed_of(v) }
    /// An amount of matter or energy in a coarse cell or a deviation from
    /// the background (µg, µJ): within 2^56 either way, else an error (a
    /// coarse cell holds far less; the simulation's checked arithmetic
    /// needs the room).
    pub(crate) fn amount(&mut self, v: i64) -> i64 {
        if v.unsigned_abs() > 1 << 56 { self.fail(format!("an amount of {v} out of bounds")); return 0 }
        v
    }
    /// A temperature (mK): within 0..=[`crate::world::MAX_CELL_T`], else an error.
    pub(crate) fn temperature(&mut self, v: i64) -> i64 {
        if !(0..=crate::world::MAX_CELL_T).contains(&v) { self.fail(format!("a temperature of {v} mK out of bounds")); return 0 }
        v
    }
    /// [`Rd::speed`] of a value read otherwise.
    /// A flow block's pressure (1/16 mm/s, a word): within
    /// [`crate::flow::MAX_PRESSURE`], else an error.
    pub(crate) fn pressure(&mut self) -> i64 { let v = self.i64(); self.pressure_of(v) }
    /// [`Rd::pressure`] of a value read otherwise.
    pub(crate) fn pressure_of(&mut self, v: i64) -> i64 {
        if v.unsigned_abs() > crate::flow::MAX_PRESSURE as u64 { self.fail(format!("a flow pressure of {v}")); return 0 }
        v
    }
    /// A running total of the books (µJ or µg, 16 bytes): within
    /// [`crate::ledger::MAX_BOOK`] either way, else an error.
    pub(crate) fn book(&mut self) -> i128 {
        let v = self.i128();
        if v.unsigned_abs() > crate::ledger::MAX_BOOK as u128 { self.fail(format!("a total of the books of {v} out of bounds")); return 0 }
        v
    }
    pub(crate) fn speed_of(&mut self, v: i64) -> i32 {
        if v.unsigned_abs() > crate::flow::MAX_WIND as u64 { self.fail(format!("a flow velocity of {v} mm/s")); return 0 }
        v as i32
    }
    pub(crate) fn zig(&mut self) -> i64 { let v = self.var(); ((v >> 1) as i64) ^ -((v & 1) as i64) }
    pub(crate) fn zig128(&mut self) -> i128 { let u = self.var128(); ((u >> 1) as i128) ^ -((u & 1) as i128) }
    /// Whether the next bytes are `t` (read past them if so).
    pub(crate) fn next_is(&mut self, t: &[u8; 4]) -> bool {
        if self.b.get(self.at..self.at + 4) == Some(&t[..]) { self.at += 4; true } else { false }
    }
    pub(crate) fn tag(&mut self, t: &[u8; 4]) { if !self.next_is(t) { self.fail(format!("not a {} section", String::from_utf8_lossy(t))) } }
    /// Count `n` (read from the bytes) of items each at least `min` bytes:
    /// refused (0, and an error) if the bytes left can't hold them, so
    /// nothing is allocated for more items than the bytes could hold.
    pub(crate) fn count(&mut self, n: u64, min: usize, what: &str) -> usize {
        if self.failed() { return 0 }
        if n > (self.left() / min.max(1)) as u64 { self.fail(format!("{what}: {n} can't fit in the {} bytes left", self.left())); return 0 }
        n as usize
    }
}

/// Puts `cell` at `l` of a brick's edited cells: kept if it differs from
/// the generated cell (its flame dropped: derived), dropped if not.
fn put_cell_in(m: &mut BTreeMap<u16, Cell>, generated: &GenBrick, l: usize, mut cell: Cell) {
    cell.flame = Energy(0);
    if cell == *generated.cell(l) { m.remove(&(l as u16)); } else { m.insert(l as u16, cell); }
}

/// A brick's edited cells, packed against its generated cells: the count,
/// then per cell the step from the last cell's index and the cell. A quiet
/// cell of a generated material is written as that material and its bonds
/// (2 bytes); another quiet cell as its matter's difference from the
/// generated cell; any other cell as every field's difference (which
/// fields differ, then each difference as a zigzag varint).
fn pack(gen: &Generator, key: [i32; 3], g: &GenBrick, cells: &BTreeMap<u16, Cell>) -> Box<[u8]> {
    let mut out = Vec::new();
    put_var(&mut out, cells.len() as u64);
    let z = key[2] as i64 * BI;
    let protos: [Cell; MATERIALS] = core::array::from_fn(|m| gen.prototype(m as u8, z));
    let proto = |c: &Cell| protos.iter().position(|p| Cell { bonds: c.bonds, ..*p } == *c);
    let entry = |c: &Cell| { let f = fields(c); core::array::from_fn::<i64, FIELDS, _>(|i| if ENTRY & 1 << i != 0 { f[i] } else { 0 }) };
    // A quiet cell's matter found in two or more cells of the brick goes in its palette.
    let mut seen: BTreeMap<[i64; FIELDS], u32> = BTreeMap::new();
    for c in cells.values() { if proto(c).is_none() && c.caught == 0 && c.ice.0 == 0 && gen.quiet(c, z) == *c { *seen.entry(entry(c)).or_default() += 1 } }
    let mut palette: BTreeMap<[i64; FIELDS], u64> = BTreeMap::new();
    let mut prev = 0i64;
    for (&l, c) in cells {
        put_var(&mut out, (l as i64 - prev) as u64);
        prev = l as i64;
        // A generated material, quiet, with its bonds: two bytes.
        if let Some(m) = proto(c) {
            out.push(FORM_PROTO + m as u8);
            out.push(c.bonds);
            continue;
        }
        // (A cell whose front holds what it caught with isn't quiet: the
        // palette and quiet forms keep only the matter's first fields. The
        // palette holds no ice either.)
        let quiet = c.caught == 0 && gen.quiet(c, z) == *c;
        if quiet && c.ice.0 == 0 && seen[&entry(c)] > 1 {
            let n = palette.len() as u64;
            match palette.get(&entry(c)) {
                Some(&i) => { out.push(FORM_PAL); put_var(&mut out, i) }
                None => {
                    let f = entry(c);
                    out.push(FORM_NEW);
                    for i in 0..FIELDS { if ENTRY & 1 << i != 0 { put_zig(&mut out, f[i]) } }
                    palette.insert(f, n);
                }
            }
            out.push(c.bonds);
            continue;
        }
        // Quiet (background air and temperature): its matter only.
        let (now, was) = (fields(c), fields(g.cell(l as usize)));
        let mut mask = 0u32;
        for f in 0..FIELDS { if now[f] != was[f] && (!quiet || MATTER & 1 << f != 0) { mask |= 1 << f } }
        out.push(if quiet { FORM_QUIET } else { FORM_DIFF });
        put_var(&mut out, mask as u64);
        for f in 0..FIELDS { if mask & 1 << f != 0 { put_zig(&mut out, now[f].wrapping_sub(was[f])) } }
    }
    out.into_boxed_slice()
}

/// [`pack`]'s bytes back to cells (bytes [`try_unpack`] has passed, or
/// this build's own).
fn unpack(gen: &Generator, key: [i32; 3], g: &GenBrick, bytes: &[u8]) -> BTreeMap<u16, Cell> {
    try_unpack(gen, key, g, bytes, false).unwrap_or_else(|e| panic!("{e}"))
}

/// [`unpack`], or why the bytes aren't a packed brick. With `bounded`,
/// every cell also within [`crate::world::out_of_bounds`]'s bounds, and it
/// never panics; without, any cell of a substance the generator has (as
/// an edit log may hold, made by hand), and the generator's own checked
/// arithmetic may panic on extreme values.
fn try_unpack(gen: &Generator, key: [i32; 3], g: &GenBrick, bytes: &[u8], bounded: bool) -> Result<BTreeMap<u16, Cell>, String> {
    let mut r = Rd::new(bytes);
    let z = key[2] as i64 * BI;
    let mut b = BTreeMap::new();
    let mut palette: Vec<Cell> = Vec::new();
    let mut l = 0i64;
    let sane = |c: &Cell| {
        if (c.substance as usize) >= gen.subs.len() { return Err(format!("a packed brick's cell: {}", crate::world::unknown_substance(c.substance, gen.subs.len()))) }
        if c.bonds > crate::world::ALL_BONDS { return Err("a packed brick's cell: bonded in a way there isn't".into()) }
        match crate::world::out_of_bounds(c, &gen.subs).filter(|_| bounded) { None => Ok(()), Some(why) => Err(format!("a packed brick's cell: {why}")) }
    };
    let n = r.var();
    // (Each cell takes two bytes at least.)
    for _ in 0..r.count(n, 2, "a packed brick's cells") {
        let step = r.var();
        if step >= BRICK_CELLS as u64 || l + step as i64 >= BRICK_CELLS as i64 { r.fail("a packed brick's cell beyond the brick"); break }
        l += step as i64;
        let form = r.byte();
        if r.failed() { break }
        let c = match form {
            FORM_NEW | FORM_PAL => {
                let c = if form == FORM_NEW {
                    let mut f = [0i64; FIELDS];
                    for (i, v) in f.iter_mut().enumerate() { if ENTRY & 1 << i != 0 { *v = r.zig() } }
                    let c = from_fields(&f);
                    sane(&c)?;
                    let c = gen.quiet(&c, z);
                    palette.push(c);
                    c
                } else {
                    let i = r.var();
                    match palette.get(i as usize).filter(|_| i < palette.len() as u64) { Some(&c) => c, None => return Err(format!("a packed brick's palette entry {i} of {}", palette.len())) }
                };
                let bonds = r.byte();
                Cell { bonds, ..c }
            }
            FORM_DIFF | FORM_QUIET => {
                let mask = r.var() as u32;
                let mut f = fields(g.cell(l as usize));
                for (i, v) in f.iter_mut().enumerate() { if mask & 1 << i != 0 { *v = v.wrapping_add(r.zig()) } }
                let c = from_fields(&f);
                sane(&c)?;
                if form == FORM_QUIET { gen.quiet(&c, z) } else { c }
            }
            _ if ((form - FORM_PROTO) as usize) < MATERIALS => {
                let bonds = r.byte();
                Cell { bonds, ..gen.prototype(form - FORM_PROTO, z) }
            }
            _ => return Err(format!("a packed brick's cell of unknown form {form}")),
        };
        sane(&c)?;
        b.insert(l as u16, c);
    }
    r.done("a packed brick")?;
    Ok(b)
}

/// Steps over one packed brick (no generator needed): its cell count, and
/// `ice` set if any of its cells holds ice.
fn skip_packed(r: &mut Rd, ice: &mut bool) -> u64 {
    let n = r.var();
    let n = r.count(n, 2, "a packed brick's cells");
    for _ in 0..n {
        r.var();
        let form = r.byte();
        match form {
            FORM_NEW => { for _ in 0..ENTRY.count_ones() { r.var(); } r.byte(); }
            FORM_PAL => { r.var(); r.byte(); }
            FORM_DIFF | FORM_QUIET => { let mask = r.var() as u32; *ice |= mask & 1 << ICE != 0; for _ in 0..mask.count_ones() { r.var(); } }
            _ => { r.byte(); }
        }
        if r.failed() { return 0 }
    }
    n as u64
}

/// A region's tag, and the tag of one with ice in a cell: the same, but a
/// cell's mask may have [`ICE`]'s bit. A build from before cells held ice
/// refuses it by its tag, and a region without ice is as it always was.
const REGION: &[u8; 4] = b"FVR1";
const REGION_ICE: &[u8; 4] = b"FVR2";

/// A region's canonical bytes: its key, then each brick's key (as the
/// step from the last, from the region's corner) and packed cells.
fn region_bytes(rk: RKey, r: &Region) -> Vec<u8> {
    let mut out = Vec::new();
    let mut ice = false;
    for b in r.bricks.values() { skip_packed(&mut Rd::new(b), &mut ice); }
    out.extend_from_slice(if ice { REGION_ICE } else { REGION });
    put_zig(&mut out, rk.1 as i64);
    put_zig(&mut out, rk.0 as i64);
    put_var(&mut out, r.bricks.len() as u64);
    let mut last = [rk.1 as i64 * REGION_BRICKS as i64, rk.0 as i64 * REGION_BRICKS as i64, 0];
    for (k, b) in &r.bricks {
        let key = k.key();
        for a in 0..3 { put_zig(&mut out, key[a] as i64 - last[a]); last[a] = key[a] as i64 }
        out.extend_from_slice(b);
    }
    out
}

/// [`region_bytes`] back: the key, the region and its cell count (bytes
/// this build wrote or checked).
fn parse_region(bytes: &[u8]) -> (RKey, Region, u64) { try_parse_region(bytes).unwrap_or_else(|e| panic!("{e}")) }

/// [`parse_region`], or why the bytes aren't a region: never panics.
fn try_parse_region(bytes: &[u8]) -> Result<(RKey, Region, u64), String> {
    let mut r = Rd::new(bytes);
    let icy = bytes.get(..4) == Some(REGION_ICE);
    let mut ice = false;
    r.tag(if icy { REGION_ICE } else { REGION });
    let x = r.zig() as i32;
    let y = r.zig() as i32;
    let mut reg = Region::default();
    let mut last = [x as i64 * REGION_BRICKS as i64, y as i64 * REGION_BRICKS as i64, 0];
    let mut cells = 0;
    let n = r.var();
    // (Each brick takes four bytes at least: its key's three steps and its count.)
    for _ in 0..r.count(n, 4, "a region's bricks") {
        for a in 0..3 { last[a] = last[a].wrapping_add(r.zig()) }
        let key = last.map(|v| v as i32);
        if r.failed() { break }
        if rkey(key) != (y, x) { return Err("a brick outside its region".into()) }
        let at = r.at;
        let n = skip_packed(&mut r, &mut ice);
        if r.failed() { break }
        if n == 0 { return Err("an empty brick in a region".into()) }
        cells += n;
        if !reg.bricks.last_key_value().map_or(true, |(k, _)| *k < Ord3::of(key)) { return Err("region out of order".into()) }
        reg.bricks.insert(Ord3::of(key), r.b[at..r.at].into());
    }
    r.done("a region")?;
    if ice != icy { return Err(if ice { "ice in a region whose tag says it holds none" } else { "no ice in a region whose tag says it holds some" }.into()) }
    Ok(((y, x), reg, cells))
}

/// The hash of a region's bytes.
fn bytes_hash(b: &[u8]) -> u64 {
    let mut h = Hasher::new(0xed17_0001);
    h.u64(b.len() as u64);
    for c in b.chunks(8) { let mut w = [0u8; 8]; w[..c.len()].copy_from_slice(c); h.u64(u64::from_le_bytes(w)) }
    h.finish()
}

fn canon(rk: RKey, r: &Region) -> (u64, u64) { *r.canon.get_or_init(|| { let b = region_bytes(rk, r); (bytes_hash(&b), b.len() as u64) }) }

/// What brick `key`'s edited cells add to a generated world's books while
/// the levels don't cover it: each cell's kept solids with the background
/// air for them, less the generated cell (as `Levels` counts a brick it
/// doesn't cover; a generated cell's air is the background for its matter,
/// so the cells not edited add nothing).
fn brick_delta(gen: &Generator, key: [i32; 3], g: &GenBrick, cells: &BTreeMap<u16, Cell>) -> Totals {
    let mut t = Totals::default();
    for (&l, c) in cells {
        let z = key[2] as i64 * BI + (l as i64 / (BI * BI));
        let k = crate::world::kept_of(c);
        let q = gen.quiet(&k, z);
        t.add(&k, &gen.subs);
        t.thermal += q.energy.0 as i128;
        for j in 0..GASES { t.gas_mass[j] += q.gas[j].0 as i128; t.chemical += (q.gas[j] * GAS_CHEMICAL[j]).0 as i128 }
        t.add_n(g.cell(l as usize), &gen.subs, -1);
    }
    t
}

fn add_delta(t: &mut Totals, d: &Totals, sign: i128) {
    for (a, b) in t.words_mut().into_iter().zip(d.words()) { *a += sign * b }
}

/// The lowest and highest brick layer of a region (its keys are z first).
fn z_range(r: &Region) -> [i32; 2] {
    match (r.bricks.first_key_value(), r.bricks.last_key_value()) { (Some((a, _)), Some((b, _))) => [a.0, b.0], _ => [0, 0] }
}

/// A region file's name: its key and its bytes' hash.
fn file_name(rk: RKey, hash: u64) -> String { format!("r{}_{}_{hash:016x}.fvr", rk.1, rk.0) }

/// A checked reader for bytes from outside (an index).
struct Ck<'a>(&'a [u8], usize);
impl Ck<'_> {
    fn var(&mut self) -> Result<u128, StoreError> {
        let (mut v, mut s) = (0u128, 0);
        loop {
            let b = *self.0.get(self.1).ok_or_else(|| StoreError::Format("ends early".into()))?;
            self.1 += 1;
            if s > 126 { return Err(StoreError::Format("a number too long".into())) }
            v |= ((b & 0x7f) as u128) << s;
            if b < 0x80 { return Ok(v) }
            s += 7;
        }
    }
    fn u64(&mut self) -> Result<u64, StoreError> { u64::try_from(self.var()?).map_err(|_| StoreError::Format("a number too big".into())) }
    fn zig(&mut self) -> Result<i128, StoreError> { let v = self.var()?; Ok(((v >> 1) as i128) ^ -((v & 1) as i128)) }
    fn i32(&mut self) -> Result<i32, StoreError> { i32::try_from(self.zig()?).map_err(|_| StoreError::Format("a key too big".into())) }
}
fn put_zig128(out: &mut Vec<u8>, v: i128) {
    let mut u = ((v << 1) ^ (v >> 127)) as u128;
    while u >= 0x80 { out.push(u as u8 | 0x80); u >>= 7 }
    out.push(u as u8);
}

/// An index's canonical bytes.
fn index_bytes_of(entries: impl Iterator<Item = (RKey, Entry)>, n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"FVI2");
    put_var(&mut out, n as u64);
    for (rk, e) in entries {
        put_zig(&mut out, rk.1 as i64);
        put_zig(&mut out, rk.0 as i64);
        for v in [e.hash, e.len, e.cells, e.bricks] { put_var(&mut out, v) }
        put_zig(&mut out, e.z[0] as i64);
        put_zig(&mut out, e.z[1] as i64);
        for v in e.delta.words() { put_zig128(&mut out, v) }
    }
    out
}

fn parse_index(bytes: &[u8]) -> Result<BTreeMap<RKey, Entry>, StoreError> {
    let mut r = Ck(bytes, 0);
    if bytes.get(..4) != Some(b"FVI2") { return Err(StoreError::Format("no FVI2 tag".into())) }
    r.1 = 4;
    let n = r.u64()?;
    let mut index = BTreeMap::new();
    for _ in 0..n {
        let x = r.i32()?;
        let y = r.i32()?;
        let (hash, len, cells, bricks) = (r.u64()?, r.u64()?, r.u64()?, r.u64()?);
        let z = [r.i32()?, r.i32()?];
        let mut w = [0i128; Totals::WORDS];
        for v in w.iter_mut() { *v = r.zig()? }
        if index.last_key_value().is_some_and(|(k, _): (&RKey, _)| *k >= (y, x)) { return Err(StoreError::Format("regions out of order".into())) }
        if cells == 0 || bricks == 0 { return Err(StoreError::Format("an empty region".into())) }
        index.insert((y, x), Entry { hash, len, cells, bricks, z, delta: Totals::from_words(&w) });
    }
    if r.1 != bytes.len() { return Err(StoreError::Format("trailing bytes".into())) }
    Ok(index)
}

/// Flushes the directory's entries (renames and removals) to disk. Windows
/// can't open a directory as a file (Access is denied) and has no such
/// flush: NTFS journals renames itself, so there it does nothing.
fn sync_dir(dir: &std::path::Path) -> Result<(), StoreError> {
    #[cfg(windows)]
    { let _ = dir; Ok(()) }
    #[cfg(not(windows))]
    { std::fs::File::open(dir).and_then(|f| f.sync_all()).map_err(io_err(dir)) }
}

/// Writes `bytes` to `dir/name` whole or not at all: a temporary file,
/// flushed to disk, then renamed.
fn write_whole(dir: &std::path::Path, name: &str, bytes: &[u8]) -> Result<(), StoreError> {
    use std::io::Write;
    let p = dir.join(name);
    let tmp = dir.join(format!("{name}.tmp"));
    let res = std::fs::File::create(&tmp).and_then(|mut f| { f.write_all(bytes)?; f.sync_all() }).and_then(|_| std::fs::rename(&tmp, &p));
    if res.is_err() { let _ = std::fs::remove_file(&tmp); }
    res.map_err(io_err(&p))
}

/// The box a save is read for (a checkpoint's generated world: its corner
/// and size, bricks), and the most lake samples its footprint may make the
/// generator fill (`None`: as many as the box needs, for a file of the
/// player's own; a peer's is held to a ceiling: `checkpoint::Limits`).
#[derive(Clone, Copy, Debug)]
pub struct GenBox { pub corner: [i32; 3], pub bricks: [u64; 3], pub max_lake_samples: Option<u64>, pub check: Option<GenCheck> }

/// What a generated world must be, given its generator's parameters and
/// seed, its corner and its size (bricks): `Err` with why if not.
pub type GenCheck = fn(&Params, u64, [i32; 3], [u64; 3]) -> Result<(), String>;

impl GenBox {
    /// Whether world brick `key` is one of the box's.
    pub fn holds(&self, key: [i32; 3]) -> bool { (0..3).all(|a| key[a] as i64 >= self.corner[a] as i64 && (key[a] as i64) < self.corner[a] as i64 + self.bricks[a] as i64) }

    /// The lake samples the generator fills for the box: each lake tile
    /// its columns touch, widened by the brick each side a brick's lookups
    /// read beyond it (`LakeBudget::add`), each tile with its margin
    /// (((lake_tile + 2·tile_margin) / LAKE_SAMPLE)² samples). Everything an
    /// import generates (the edited bricks, the resident ones, the levels'
    /// background) lies in the box, so this is all it fills.
    pub fn lake_samples(&self, p: &Params) -> u64 {
        let (t, side) = (p.lake_tile, ((p.lake_tile + 2 * p.tile_margin) / LAKE_SAMPLE) as u64);
        let tiles = |a: usize| { let lo = self.corner[a] as i64 * BI - BI; let hi = (self.corner[a] as i64 + self.bricks[a] as i64) * BI + BI; (hi.div_euclid(t) - lo.div_euclid(t) + 1) as u64 };
        tiles(0).saturating_mul(tiles(1)).saturating_mul(side * side)
    }

    /// Why a save can't be read for this box, if its footprint asks the
    /// generator for more lake samples than it may.
    fn check(&self, p: &Params, seed: u64) -> Result<(), String> {
        if let Some(c) = self.check { c(p, seed, self.corner, self.bricks)? }
        let n = self.lake_samples(p);
        match self.max_lake_samples { Some(m) if n > m => Err(format!("a generated box over {n} lake samples, more than a world sent by a peer may make the generator fill ({m})")), _ => Ok(()) }
    }
}

/// The most lake samples an edit log read from untrusted bytes may make the
/// generator fill (`Edits::try_import_bounded`): 81 default lake tiles'
/// worth, each tile with its margin ((10 240 + 2 × 2 560) / 4)², some
/// 1.5 × 10^7 samples, about a second to fill (0.9 to 1.1 s, 2026-12-25,
/// 4 cores). A tile is 1 km at the defaults, the valley's width: the
/// 256 m valley the page offers touches one to four, and a box of 65 536
/// cells a side, the largest a checkpoint holds, 8 a side at most, 9 with
/// the brick each side that a brick's lookups are counted over
/// ([`LakeBudget::add`]): 81. Every brick an edit log holds has its tiles
/// filled as it is read, so a crafted one spreading a brick into each of
/// many tiles would otherwise cost a second a tile.
const MAX_LAKE_SAMPLES: u64 = 81 * (((Params::DEFAULT_LAKES.0 + 2 * Params::DEFAULT_LAKES.1) / LAKE_SAMPLE) * ((Params::DEFAULT_LAKES.0 + 2 * Params::DEFAULT_LAKES.1) / LAKE_SAMPLE)) as u64;

/// The lake tiles an edit log's bricks have asked for so far, and their
/// samples (see [`MAX_LAKE_SAMPLES`]).
#[derive(Default)]
struct LakeBudget { tiles: std::collections::BTreeSet<(i64, i64)>, samples: u64 }

impl LakeBudget {
    /// Brick `key`'s lake tiles: those its columns and the next brick's
    /// along x and y lie in (what `Generator::brick` reads of the lakes).
    fn add(&mut self, gen: &Generator, key: [i32; 3]) -> Result<(), String> {
        let p = gen.params();
        let (t, side) = (p.lake_tile, ((p.lake_tile + 2 * p.tile_margin) / LAKE_SAMPLE) as u64);
        let (x0, y0) = (key[0] as i64 * BI - BI, key[1] as i64 * BI - BI);
        for j in y0.div_euclid(t)..=(y0 + 3 * BI).div_euclid(t) { for i in x0.div_euclid(t)..=(x0 + 3 * BI).div_euclid(t) {
            if self.tiles.insert((i, j)) { self.samples += side * side }
        }}
        if self.samples > MAX_LAKE_SAMPLES { return Err(format!("an edit log over {} lake tiles, more than a save may make the generator fill", self.tiles.len())) }
        Ok(())
    }
}

impl Edits {
    pub fn new() -> Edits { Edits::default() }

    /// Edited cells.
    pub fn cells(&self) -> usize { self.index.values().map(|e| e.cells as usize).sum() }
    /// Bricks with an edited cell.
    pub fn bricks(&self) -> usize { self.index.values().map(|e| e.bricks as usize).sum() }
    /// Regions with an edited cell.
    pub fn regions(&self) -> usize { self.index.len() }
    /// Regions in memory.
    pub fn loaded_regions(&self) -> usize { self.loaded.read().expect("regions").len() }
    pub fn is_empty(&self) -> bool { self.index.is_empty() }

    /// Region `rk`, read from its file into memory if it isn't there.
    fn region(&self, rk: RKey) -> Option<std::sync::Arc<Region>> {
        if let Some(r) = self.loaded.read().expect("regions").get(&rk) { return Some(r.clone()) }
        let e = self.index.get(&rk)?;
        // Looked for again once reading is ours, so threads racing for it read its file once.
        let _reading = self.reading.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(r) = self.loaded.read().expect("regions").get(&rk) { return Some(r.clone()) }
        let r = std::sync::Arc::new(self.read_file(rk, e));
        Some(self.loaded.write().expect("regions").entry(rk).or_insert(r).clone())
    }

    /// Region `rk`, without keeping it in memory if it wasn't.
    fn peek(&self, rk: RKey) -> Option<std::sync::Arc<Region>> {
        if let Some(r) = self.loaded.read().expect("regions").get(&rk) { return Some(r.clone()) }
        let e = self.index.get(&rk)?;
        Some(std::sync::Arc::new(self.read_file(rk, e)))
    }

    /// A region not in memory, from its file. A region read while bricks
    /// are being read can't be done without, so a missing or mismatched
    /// file stops the world here, saying which and why.
    fn read_file(&self, rk: RKey, e: &Entry) -> Region {
        match self.try_read_file(rk, e) { Ok(r) => r, Err(err) => panic!("{err}") }
    }

    fn try_read_file(&self, rk: RKey, e: &Entry) -> Result<Region, StoreError> {
        self.reads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = self.store.as_ref().expect("an edited region neither in memory nor stored");
        let p = dir.join(file_name(rk, e.hash));
        let bytes = std::fs::read(&p).map_err(io_err(&p))?;
        let mismatch = |what: String| StoreError::Mismatch { path: p.clone(), what };
        if (bytes_hash(&bytes), bytes.len() as u64) != (e.hash, e.len) { return Err(mismatch("its bytes' hash".into())) }
        if ![REGION, REGION_ICE].iter().any(|t| bytes.get(..4) == Some(&t[..])) { return Err(mismatch("not a region file".into())) }
        let (k, r, cells) = parse_region(&bytes);
        if (k, cells, r.bricks.len() as u64) != (rk, e.cells, e.bricks) { return Err(mismatch("its key or counts".into())) }
        let _ = r.canon.set((e.hash, e.len));
        Ok(r)
    }

    /// Whether brick `key` has an edited cell.
    pub fn has(&self, key: [i32; 3]) -> bool { self.region(rkey(key)).is_some_and(|r| r.bricks.contains_key(&Ord3::of(key))) }

    /// The keys of the bricks with an edited cell, in region order, then
    /// key order (regions not in memory are read, not kept).
    pub fn keys(&self) -> Vec<[i32; 3]> {
        let mut out = Vec::new();
        for &rk in self.index.keys() { out.extend(self.peek(rk).expect("indexed").bricks.keys().map(|k| k.key())) }
        out
    }

    /// The keys of region (x, y)'s edited bricks (read into memory if it
    /// isn't there: its bricks are about to be read).
    pub fn keys_in(&self, region: [i32; 2]) -> Vec<[i32; 3]> {
        self.region((region[1], region[0])).map_or_else(Vec::new, |r| r.bricks.keys().map(|k| k.key()).collect())
    }

    /// Each region with an edit: its layers and what it adds to the books
    /// (from the index: no region is read).
    pub fn summaries(&self) -> Vec<RegionSummary> {
        let loaded = self.loaded.read().expect("regions");
        self.index.iter().map(|(&rk, e)| RegionSummary {
            region: [rk.1, rk.0],
            z: loaded.get(&rk).map_or(e.z, |r| z_range(r)),
            delta: e.delta,
        }).collect()
    }

    /// Calls `f` with each edited brick's key and cells, region by region
    /// (regions not in memory are read, not kept).
    pub fn for_each(&self, gen: &Generator, mut f: impl FnMut([i32; 3], &BTreeMap<u16, Cell>)) {
        for &rk in self.index.keys() {
            let r = self.peek(rk).expect("indexed");
            for (k, b) in &r.bricks { let key = k.key(); f(key, &unpack(gen, key, &gen.brick(key), b)) }
        }
    }

    /// The edited cell at local index `l` of brick `key`, if any.
    pub fn get(&self, gen: &Generator, key: [i32; 3], l: usize) -> Option<Cell> {
        let r = self.region(rkey(key))?;
        let b = r.bricks.get(&Ord3::of(key))?;
        unpack(gen, key, &gen.brick(key), b).get(&(l as u16)).copied()
    }

    /// Changes brick `key`'s edited cells with `f` (given its generated
    /// cells `g`). A region left with no edit stops existing.
    fn edit_brick(&mut self, gen: &Generator, key: [i32; 3], g: &GenBrick, f: impl FnOnce(&mut BTreeMap<u16, Cell>)) {
        let (rk, ok) = (rkey(key), Ord3::of(key));
        let old: Option<Box<[u8]>> = self.region(rk).and_then(|r| r.bricks.get(&ok).cloned());
        let mut cells = old.as_ref().map_or_else(BTreeMap::new, |b| unpack(gen, key, g, b));
        let (n0, d0) = (cells.len() as u64, brick_delta(gen, key, g, &cells));
        f(&mut cells);
        let new = if cells.is_empty() { None } else { Some(pack(gen, key, g, &cells)) };
        if new == old { return }
        let loaded = self.loaded.get_mut().expect("regions");
        let r = std::sync::Arc::make_mut(loaded.entry(rk).or_default());
        r.canon = Default::default();
        r.dirty = true;
        let e = self.index.entry(rk).or_default();
        e.cells = e.cells + cells.len() as u64 - n0;
        add_delta(&mut e.delta, &d0, -1);
        add_delta(&mut e.delta, &brick_delta(gen, key, g, &cells), 1);
        match new {
            Some(b) => { if r.bricks.insert(ok, b).is_none() { e.bricks += 1 } }
            None => { r.bricks.remove(&ok); e.bricks -= 1 }
        }
        if r.bricks.is_empty() {
            loaded.remove(&rk);
            self.index.remove(&rk);
        }
    }

    /// Records cells of brick `key` (local index, cell), given that brick's
    /// generated cells: each kept if it differs from them, dropped if not.
    pub fn record_cells(&mut self, gen: &Generator, generated: &GenBrick, key: [i32; 3], cells: impl IntoIterator<Item = (usize, Cell)>) {
        self.edit_brick(gen, key, generated, |m| for (l, c) in cells { put_cell_in(m, generated, l, c) })
    }

    /// Records cell `l` of brick `key` as `cell` ([`Edits::record_cells`]).
    pub fn set_against(&mut self, gen: &Generator, generated: &GenBrick, key: [i32; 3], l: usize, cell: Cell) {
        self.record_cells(gen, generated, key, [(l, cell)])
    }

    /// Records one changed cell at world cell (x, y, z).
    pub fn set(&mut self, gen: &Generator, x: i64, y: i64, z: i64, cell: Cell) {
        let key = [x.div_euclid(BI) as i32, y.div_euclid(BI) as i32, z.div_euclid(BI) as i32];
        let l = ((z.rem_euclid(BI) * BI + y.rem_euclid(BI)) * BI + x.rem_euclid(BI)) as usize;
        self.set_against(gen, &gen.brick(key), key, l, cell);
    }

    /// Records a whole brick's cells as they are now (each kept only where
    /// it differs from the generated cell).
    pub fn record(&mut self, gen: &Generator, key: [i32; 3], cells: &[Cell]) {
        let g = gen.brick(key);
        self.record_cells(gen, &g, key, cells.iter().copied().enumerate())
    }

    /// Folds a brick that has gone quiet: each cell's matter goes to the
    /// edit log (only where it differs from the generated cell), with the
    /// background air and temperature in it; what its gas and heat held
    /// beyond that goes to the coarse field. Nothing is made or lost:
    /// the cells' totals equal the folded cells' plus what the coarse field
    /// gained ([`Coarse::totals`]).
    pub fn fold(&mut self, gen: &Generator, key: [i32; 3], cells: &[Cell], coarse: &mut Coarse) {
        assert_eq!(cells.len(), BRICK_CELLS);
        let g = gen.brick(key);
        let z0 = key[2] as i64 * BI;
        let mut acc: BTreeMap<Ord3, Dev> = BTreeMap::new();
        let mut quiet = Vec::with_capacity(BRICK_CELLS);
        for (l, c) in cells.iter().enumerate() {
            let (lx, ly, lz) = World::local_xyz(l);
            let q = gen.quiet(c, z0 + lz as i64);
            let d = Dev::between(c, &q);
            if !d.is_zero() {
                let p = [key[0] as i64 * BI + lx as i64, key[1] as i64 * BI + ly as i64, z0 + lz as i64];
                acc.entry(Ord3::of(coarse.key_of(p))).or_default().add(&d);
            }
            quiet.push((l, q));
        }
        self.record_cells(gen, &g, key, quiet);
        for (k, d) in acc { coarse.add(k.key(), d) }
    }

    /// Brick `key` as it is now: generated, then the edits on top.
    pub fn apply(&self, gen: &Generator, key: [i32; 3]) -> GenBrick {
        let g = gen.brick(key);
        let Some(r) = self.region(rkey(key)) else { return g };
        let Some(b) = r.bricks.get(&Ord3::of(key)) else { return g };
        let mut cells = g.to_cells();
        for (l, c) in unpack(gen, key, &g, b) { cells[l as usize] = c }
        GenBrick::of(cells)
    }

    /// Region `rk`'s canonical bytes' hash and length, as it is now.
    fn entry_now(&self, rk: RKey) -> (u64, u64) {
        match self.loaded.read().expect("regions").get(&rk) {
            Some(r) => canon(rk, r),
            None => { let e = &self.index[&rk]; (e.hash, e.len) }
        }
    }

    /// The canonical bytes: every region's ([`Edits::region_file`]), in
    /// the index's order (y, then x).
    pub fn export(&self, gen: &Generator) -> Vec<u8> { self.export_keyed(gen, &mut Vec::new()) }

    /// [`Edits::export`], each edited brick's key put in `keys` (each
    /// region read once).
    fn export_keyed(&self, gen: &Generator, keys: &mut Vec<[i32; 3]>) -> Vec<u8> {
        let _ = gen;
        let mut out = Vec::new();
        out.extend_from_slice(b"FVE2");
        put_var(&mut out, self.index.len() as u64);
        for &rk in self.index.keys() {
            let reg = self.peek(rk).expect("indexed");
            keys.extend(reg.bricks.keys().map(|k| k.key()));
            let b = region_bytes(rk, &reg);
            put_var(&mut out, b.len() as u64);
            out.extend_from_slice(&b);
        }
        out
    }

    pub fn import(gen: &Generator, bytes: &[u8]) -> Edits { Edits::try_import(gen, bytes).unwrap_or_else(|e| panic!("{e}")) }

    /// [`Edits::import`], or why the bytes aren't an edit log for `gen`
    /// (every brick is unpacked and checked here, and lies within
    /// [`SAVE_REACH_XY`] and [`SAVE_REACH_Z`]). Its cells may hold any
    /// amounts ([`Edits::try_import_bounded`] holds them to what a
    /// simulation can step).
    pub fn try_import(gen: &Generator, bytes: &[u8]) -> Result<Edits, String> { Edits::try_import_as(gen, bytes, false, None) }

    /// [`Edits::try_import`], every cell within
    /// [`crate::world::out_of_bounds`]'s bounds: never panics.
    pub fn try_import_bounded(gen: &Generator, bytes: &[u8]) -> Result<Edits, String> { Edits::try_import_as(gen, bytes, true, None) }

    /// [`Edits::try_import_bounded`] for a box (`within`): every edited
    /// brick one of its own, and its footprint within what it may fill.
    pub fn try_import_within(gen: &Generator, bytes: &[u8], within: &GenBox) -> Result<Edits, String> { Edits::try_import_as(gen, bytes, true, Some(within)) }

    fn try_import_as(gen: &Generator, bytes: &[u8], bounded: bool, within: Option<&GenBox>) -> Result<Edits, String> {
        let mut r = Rd::new(bytes);
        let e = Edits::try_read(gen, &mut r, bounded, within)?;
        r.done("an edit log")?;
        Ok(e)
    }

    fn try_read(gen: &Generator, r: &mut Rd, bounded: bool, within: Option<&GenBox>) -> Result<Edits, String> {
        r.tag(b"FVE2");
        if let Some(b) = within { b.check(gen.params(), gen.seed())? }
        let mut e = Edits::default();
        let mut lakes = LakeBudget::default();
        let loaded = e.loaded.get_mut().expect("regions");
        let n = r.var();
        // (Each region takes five bytes at least: its length and its tag.)
        for _ in 0..r.count(n, 5, "an edit log's regions") {
            let n = r.var();
            let bytes = r.bytes(n);
            r.ok()?;
            let (rk, reg, cells) = try_parse_region(bytes)?;
            if !e.index.last_key_value().map_or(true, |(k, _)| *k < rk) { return Err("edit log out of order".into()) }
            if cells == 0 { return Err("an empty region in an edit log".into()) }
            let (hash, len) = (bytes_hash(bytes), n);
            let _ = reg.canon.set((hash, len));
            let mut delta = Totals::default();
            for (k, b) in &reg.bricks {
                let key = k.key();
                if !in_save_reach(key) { return Err(format!("an edited brick at {key:?}, beyond a save's reach")) }
                // (Each brick's lake tiles, before the generator fills one.)
                // For a box, one of its own bricks: the engine records an
                // edit only for a brick of its box (`GenSource::record_cells`,
                // from the box's keys), and a world's corner is fixed when
                // it is made (`Generator::pool`), so a save never holds
                // another, and the box's footprint is all the generator
                // fills (`GenBox::lake_samples`, checked above). Without a
                // box: at most `MAX_LAKE_SAMPLES`.
                match within {
                    Some(b) if !b.holds(key) => return Err(format!("an edited brick at {key:?}, outside the world's box")),
                    Some(_) => {}
                    None if bounded => lakes.add(gen, key)?,
                    None => {}
                }
                let g = gen.brick(key);
                add_delta(&mut delta, &brick_delta(gen, key, &g, &try_unpack(gen, key, &g, b, bounded)?), 1)
            }
            e.index.insert(rk, Entry { hash, len, cells, bricks: reg.bricks.len() as u64, z: z_range(&reg), delta });
            loaded.insert(rk, std::sync::Arc::new(Region { dirty: true, ..reg }));
        }
        r.ok()?;
        Ok(e)
    }

    /// The hash of the whole log: each region's key and the hash of its
    /// canonical bytes, in the index's order.
    pub fn hash(&self) -> u64 {
        let mut h = Hasher::new(0xed17);
        for &rk in self.index.keys() {
            h.u64(rk.1 as i64 as u64);
            h.u64(rk.0 as i64 as u64);
            h.u64(self.entry_now(rk).0);
        }
        h.finish()
    }

    /// The hash of region (x, y)'s canonical bytes, if it has an edit.
    pub fn region_hash(&self, region: [i32; 2]) -> Option<u64> {
        let rk = (region[1], region[0]);
        self.index.contains_key(&rk).then(|| self.entry_now(rk).0)
    }

    /// Bytes the log holds in memory: the regions in memory (packed cells
    /// plus map overhead, estimated) and the index.
    pub fn memory_bytes(&self) -> usize {
        let loaded = self.loaded.read().expect("regions");
        let regions: usize = loaded.values().map(|r| 96 + r.bricks.values().map(|b| b.len() + 48).sum::<usize>()).sum();
        regions + (self.index.len() + self.disk.len()) * 300
    }

    /// The totals of every edited cell minus its generated cell: what the
    /// edits add to a generated world's books.
    pub fn totals_delta(&self, gen: &Generator) -> (Totals, Totals) {
        let (mut now, mut was) = (Totals::default(), Totals::default());
        self.for_each(gen, |key, b| {
            let g = gen.brick(key);
            for (&l, c) in b { now.add(c, &gen.subs); was.add(g.cell(l as usize), &gen.subs) }
        });
        (now, was)
    }

    // ------------------------------------------------ region files ----

    /// Keeps the regions in directory `dir` from now on (it must be empty
    /// or not yet exist): written at the next [`Edits::flush`] or
    /// [`Edits::evict`]. A log restored from a checkpoint, or a copy, has
    /// no store until given one.
    pub fn set_store(&mut self, dir: impl Into<std::path::PathBuf>) -> Result<(), StoreError> {
        let dir = dir.into();
        if std::fs::read_dir(&dir).map(|mut d| d.next().is_some()).unwrap_or(false) { return Err(StoreError::NotEmpty(dir)) }
        std::fs::create_dir_all(&dir).map_err(io_err(&dir))?;
        // Every region must be in memory or in the new store's files.
        for rk in self.index.keys().copied().collect::<Vec<_>>() { self.region(rk); }
        for r in self.loaded.get_mut().expect("regions").values_mut() { std::sync::Arc::make_mut(r).dirty = true }
        self.disk.clear();
        self.stale.clear();
        self.index_stale = true;
        self.store = Some(dir);
        Ok(())
    }

    /// Opens the log kept in directory `dir`: its index (regions are read
    /// as they are needed). Files the index doesn't name (left by a crash
    /// mid-write) are deleted.
    pub fn open(dir: impl Into<std::path::PathBuf>) -> Result<Edits, StoreError> {
        let dir = dir.into();
        let p = dir.join("index.fvi");
        let bytes = std::fs::read(&p).map_err(io_err(&p))?;
        let e = Edits::from_index(&bytes, &dir)?;
        let named: std::collections::HashSet<String> = e.disk.iter().map(|(&rk, en)| file_name(rk, en.hash)).collect();
        for f in std::fs::read_dir(&dir).map_err(io_err(&dir))?.flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            if name.ends_with(".tmp") || (name.ends_with(".fvr") && !named.contains(&name)) { std::fs::remove_file(f.path()).map_err(io_err(&f.path()))? }
        }
        Ok(e)
    }

    /// A log from its index ([`Edits::index_bytes`]) whose region files
    /// are, or will be put, in `dir` before they are read: a joining peer
    /// fetches only the regions it reads ([`Edits::stored_file_name`]),
    /// and each is checked against the index.
    pub fn from_index(bytes: &[u8], dir: impl Into<std::path::PathBuf>) -> Result<Edits, StoreError> {
        let index = parse_index(bytes)?;
        Ok(Edits { disk: index.clone(), index, store: Some(dir.into()), ..Edits::default() })
    }

    /// The index's canonical bytes: per region with an edit, its key, its
    /// file's hash and length, its edited cells and bricks, layers and
    /// what it adds to the books. With a store, the index of the files
    /// as last written (what a peer can fetch); call [`Edits::flush`]
    /// first for the log as it is now.
    pub fn index_bytes(&self) -> Vec<u8> {
        if self.store.is_some() { return index_bytes_of(self.disk.iter().map(|(&k, &e)| (k, e)), self.disk.len()) }
        let loaded = self.loaded.read().expect("regions");
        let now = self.index.iter().map(|(&rk, &e)| {
            let r = &loaded[&rk];
            let (hash, len) = canon(rk, r);
            (rk, Entry { hash, len, z: z_range(r), ..e })
        });
        index_bytes_of(now, self.index.len())
    }

    /// The regions (x, y) with an edit, in the index's order.
    pub fn region_keys(&self) -> Vec<[i32; 2]> { self.index.keys().map(|&(y, x)| [x, y]).collect() }

    /// Region (x, y)'s canonical bytes (what its file holds), if it has an edit.
    pub fn region_file(&self, region: [i32; 2]) -> Option<Vec<u8>> {
        let rk = (region[1], region[0]);
        self.index.contains_key(&rk).then(|| region_bytes(rk, &self.peek(rk).expect("indexed")))
    }

    /// The name of region (x, y)'s file in the store as last written.
    pub fn stored_file_name(&self, region: [i32; 2]) -> Option<String> {
        let rk = (region[1], region[0]);
        self.disk.get(&rk).map(|e| file_name(rk, e.hash))
    }

    /// Region files read so far (a counter, not state).
    pub fn file_reads(&self) -> u64 { self.reads.load(std::sync::atomic::Ordering::Relaxed) }

    /// Whether the log keeps its regions in files.
    pub fn stored(&self) -> bool { self.store.is_some() }

    /// The last write to the store that failed during a step, if any (the
    /// regions it would have written stay in memory; nothing is lost).
    pub fn store_failure(&self) -> Option<&str> { self.failed.as_deref() }

    /// Writes every changed region (each to a new file), then the index,
    /// then deletes the files the index no longer names.
    fn write_dirty(&mut self) -> Result<(), StoreError> {
        let dir = self.store.clone().expect("a store");
        let dirty: Vec<RKey> = self.loaded.get_mut().expect("regions").iter().filter(|(_, r)| r.dirty).map(|(&k, _)| k).collect();
        for &rk in &dirty {
            let r = self.loaded.get_mut().expect("regions").get_mut(&rk).expect("loaded");
            let bytes = region_bytes(rk, r);
            let (hash, len) = (bytes_hash(&bytes), bytes.len() as u64);
            let name = file_name(rk, hash);
            if self.disk.get(&rk).map(|e| e.hash) != Some(hash) && !dir.join(&name).exists() { write_whole(&dir, &name, &bytes)? }
            let z = z_range(r);
            let rm = std::sync::Arc::make_mut(r);
            rm.dirty = false;
            let _ = rm.canon.set((hash, len));
            let e = self.index.get_mut(&rk).expect("indexed");
            (e.hash, e.len, e.z) = (hash, len, z);
            let e = *e;
            if let Some(old) = self.disk.insert(rk, e) { if old.hash != hash { self.stale.push(file_name(rk, old.hash)) } }
            self.index_stale = true;
        }
        let gone: Vec<RKey> = self.disk.keys().copied().filter(|rk| !self.index.contains_key(rk)).collect();
        for rk in gone { let e = self.disk.remove(&rk).expect("on disk"); self.stale.push(file_name(rk, e.hash)); self.index_stale = true }
        if !self.index_stale { return Ok(()) }
        if !dirty.is_empty() { sync_dir(&dir)? }
        write_whole(&dir, "index.fvi", &self.index_bytes())?;
        sync_dir(&dir)?;
        self.index_stale = false;
        let named: std::collections::HashSet<String> = self.disk.iter().map(|(&rk, e)| file_name(rk, e.hash)).collect();
        for name in core::mem::take(&mut self.stale) {
            if named.contains(&name) { continue }
            let p = dir.join(&name);
            match std::fs::remove_file(&p) {
                Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(StoreError::Io { path: p, err }),
                _ => {}
            }
        }
        Ok(())
    }

    /// Writes every changed region and the index to the store (if any).
    pub fn flush(&mut self) -> Result<(), StoreError> {
        if self.store.is_none() { return Ok(()) }
        self.write_dirty()
    }

    /// With a store: writes every changed region and the index
    /// ([`Edits::flush`]), then drops from memory every region `keep`
    /// (given its x, y) does not keep. What the regions hold is unchanged,
    /// so this changes no result and no hash. Returns the regions dropped
    /// (none if the write failed: then all stay in memory).
    pub fn evict(&mut self, keep: impl Fn([i32; 2]) -> bool) -> Result<usize, StoreError> {
        if self.store.is_none() { return Ok(0) }
        self.write_dirty()?;
        let loaded = self.loaded.get_mut().expect("regions");
        let drop: Vec<RKey> = loaded.keys().copied().filter(|&(y, x)| !keep([x, y])).collect();
        for rk in &drop { loaded.remove(rk); }
        Ok(drop.len())
    }

    /// [`Edits::evict`] during a step: a failed write is noted
    /// ([`Edits::store_failure`]) and the regions stay in memory.
    pub fn evict_or_note(&mut self, keep: impl Fn([i32; 2]) -> bool) {
        if let Err(err) = self.evict(keep) { self.failed = Some(err.to_string()) }
    }

    /// Bytes in the store's files as last written (regions and index).
    pub fn disk_bytes(&self) -> u64 {
        let Some(dir) = &self.store else { return 0 };
        let index = std::fs::metadata(dir.join("index.fvi")).map_or(0, |m| m.len());
        self.disk.values().map(|e| e.len).sum::<u64>() + index
    }
}

// ------------------------------------------------------------ coarse ----

/// What a region's state holds beyond the background climate: thermal
/// energy (with vapour's latent heat) and each gas.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Dev {
    pub energy: i64,
    pub gas: [i64; GASES],
}

impl Dev {
    pub fn is_zero(&self) -> bool { self.energy == 0 && self.gas.iter().all(|&g| g == 0) }
    pub fn add(&mut self, o: &Dev) { self.energy += o.energy; for k in 0..GASES { self.gas[k] += o.gas[k] } }
    pub fn sub(&mut self, o: &Dev) { self.energy -= o.energy; for k in 0..GASES { self.gas[k] -= o.gas[k] } }
    /// What cell `c` holds beyond cell `q` (same matter).
    pub fn between(c: &Cell, q: &Cell) -> Dev {
        Dev { energy: c.thermal().0 - q.thermal().0, gas: core::array::from_fn(|k| c.gas[k].0 - q.gas[k].0) }
    }
    /// This deviation as the books count it.
    pub fn add_to(&self, t: &mut Totals) {
        t.thermal += self.energy as i128;
        for k in 0..GASES {
            t.gas_mass[k] += self.gas[k] as i128;
            t.chemical += (Mass(self.gas[k]) * GAS_CHEMICAL[k]).0 as i128;
        }
    }
    fn map(&self, f: impl Fn(i64) -> i64) -> Dev { Dev { energy: f(self.energy), gas: self.gas.map(f) } }
}

/// The coarse field: per coarse cell (`side` fine cells across: 4 for
/// 40 cm, 16 for 1.6 m), the deviation from the background climate. Only
/// nonzero cells are stored, so quiet air costs nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coarse {
    pub side: i64,
    cells: BTreeMap<Ord3, Dev>,
}

impl Coarse {
    pub fn new(side: i64) -> Coarse {
        assert!(side > 0 && (side % BI == 0 || BI % side == 0), "a coarse cell nests with bricks");
        Coarse { side, cells: BTreeMap::new() }
    }

    /// The coarse cell holding fine cell `p`.
    pub fn key_of(&self, p: [i64; 3]) -> [i32; 3] { p.map(|v| v.div_euclid(self.side) as i32) }

    /// Stored (nonzero) cells.
    pub fn len(&self) -> usize { self.cells.len() }
    pub fn is_empty(&self) -> bool { self.cells.is_empty() }
    pub fn get(&self, k: [i32; 3]) -> Dev { self.cells.get(&Ord3::of(k)).copied().unwrap_or_default() }
    pub fn iter(&self) -> impl Iterator<Item = ([i32; 3], &Dev)> { self.cells.iter().map(|(k, d)| (k.key(), d)) }

    /// Adds a deviation to coarse cell `k` (dropping the cell if it comes to zero).
    pub fn add(&mut self, k: [i32; 3], d: Dev) {
        let e = self.cells.entry(Ord3::of(k)).or_default();
        e.add(&d);
        if e.is_zero() { self.cells.remove(&Ord3::of(k)); }
    }

    /// Takes coarse cell `k`'s whole deviation.
    pub fn take(&mut self, k: [i32; 3]) -> Dev { self.cells.remove(&Ord3::of(k)).unwrap_or_default() }

    /// Every stored deviation, as the books count it.
    pub fn totals(&self, t: &mut Totals) { for d in self.cells.values() { d.add_to(t) } }

    /// Relaxes every cell toward the background: `1 / 2^shift` of each
    /// quantity (rounded toward zero) leaves, and a cell whose every
    /// quantity is within `tol` of zero leaves whole. Returns what left, for
    /// the caller to book to the climate (as spike C's reservoir).
    pub fn relax(&mut self, shift: u32, tol: &Dev) -> Dev {
        let mut out = Dev::default();
        self.cells.retain(|_, d| {
            let small = d.energy.abs() <= tol.energy && (0..GASES).all(|k| d.gas[k].abs() <= tol.gas[k]);
            let go = if small { *d } else { d.map(|v| v / (1i64 << shift)) };
            out.add(&go);
            d.sub(&go);
            !d.is_zero()
        });
        out
    }

    /// Wakes brick `key`: gives its share of each overlapping coarse cell's
    /// deviation (all of it for coarse cells inside the brick; the brick's
    /// fraction for larger ones) to `cells`, spread evenly over the cells
    /// with a gas space, energy into their gas. A share that would leave
    /// any store negative is halved until it doesn't; what isn't given stays
    /// in the coarse field. Exact either way.
    pub fn wake(&mut self, key: [i32; 3], cells: &mut [Cell], subs: &[Substance]) {
        assert_eq!(cells.len(), BRICK_CELLS);
        let (s, o) = (self.side, [key[0] as i64 * BI, key[1] as i64 * BI, key[2] as i64 * BI]);
        // Each coarse cell overlapping the brick, and the brick's cells in it.
        let mut groups: BTreeMap<Ord3, Vec<usize>> = BTreeMap::new();
        for l in 0..BRICK_CELLS {
            let (x, y, z) = World::local_xyz(l);
            groups.entry(Ord3::of(self.key_of([o[0] + x as i64, o[1] + y as i64, o[2] + z as i64]))).or_default().push(l);
        }
        let per_coarse = (s * s * s) as i64;
        for (ck, ls) in groups {
            let Some(&dev) = self.cells.get(&ck) else { continue };
            let targets: Vec<usize> = ls.iter().copied().filter(|&l| cells[l].gas_volume_ml(subs) > 0).collect();
            if targets.is_empty() { continue }
            let mut share = dev.map(|v| (v as i128 * ls.len() as i128 / per_coarse as i128) as i64);
            for _ in 0..64 {
                if share.is_zero() { break }
                if let Some(done) = spread(&share, &targets, cells) {
                    for (l, c) in done { cells[l] = c }
                    let e = self.cells.get_mut(&ck).expect("present");
                    e.sub(&share);
                    if e.is_zero() { self.cells.remove(&ck); }
                    break;
                }
                share = share.map(|v| v / 2);
            }
        }
    }

    pub fn export(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"FVC1");
        put_var(&mut out, self.side as u64);
        put_var(&mut out, self.cells.len() as u64);
        for (k, d) in &self.cells {
            for v in k.key() { put_zig(&mut out, v as i64) }
            put_zig(&mut out, d.energy);
            for g in d.gas { put_zig(&mut out, g) }
        }
        out
    }

    /// The coarse field's bytes back (with anything after them ignored, as
    /// always: see [`Coarse::try_import`]).
    pub fn import(bytes: &[u8]) -> Coarse { Coarse::try_import(bytes).unwrap_or_else(|e| panic!("{e}")) }

    /// [`Coarse::import`], or why the bytes aren't a coarse field: never
    /// panics.
    pub fn try_import(bytes: &[u8]) -> Result<Coarse, String> { Coarse::try_read(&mut Rd::new(bytes), false) }

    /// `bounded`: each deviation within 2^56 ([`Rd::amount`]).
    fn try_read(r: &mut Rd, bounded: bool) -> Result<Coarse, String> {
        r.tag(b"FVC1");
        let side = r.var();
        r.ok()?;
        // (At most a 6.5 km cell: the same bound as nesting, against overflow.)
        if !(side > 0 && side <= 1 << 16 && (side as i64 % BI == 0 || BI % side as i64 == 0)) { return Err(format!("a coarse field of {side}-cell cells, which don't nest with bricks")) }
        let mut c = Coarse::new(side as i64);
        let n = r.var();
        // (Each cell takes 4 + GASES bytes at least.)
        for _ in 0..r.count(n, 4 + GASES, "a coarse field's cells") {
            let k = [r.zig() as i32, r.zig() as i32, r.zig() as i32];
            let mut d = Dev { energy: r.zig(), gas: core::array::from_fn(|_| r.zig()) };
            if bounded { d.energy = r.amount(d.energy); for g in d.gas.iter_mut() { *g = r.amount(*g) } }
            c.cells.insert(Ord3::of(k), d);
        }
        r.ok()?;
        Ok(c)
    }

    pub fn hash(&self) -> u64 {
        let mut h = Hasher::new(0xc0a5 ^ self.side as u64);
        for (k, d) in &self.cells {
            for v in k.key() { h.u64(v as i64 as u64) }
            h.u64(d.energy as u64);
            for g in d.gas { h.u64(g as u64) }
        }
        h.finish()
    }

    /// Bytes held in memory (cells plus map overhead, estimated).
    pub fn memory_bytes(&self) -> usize { self.cells.len() * (core::mem::size_of::<Dev>() + 12 + 16) }
}

/// The cells after `share` is spread evenly over `targets` (remainders to
/// the first ones), or `None` if a store would go negative.
fn spread(share: &Dev, targets: &[usize], cells: &[Cell]) -> Option<Vec<(usize, Cell)>> {
    let n = targets.len() as i64;
    let part = |v: i64, i: i64| v.div_euclid(n) + if i < v.rem_euclid(n) { 1 } else { 0 };
    let mut out = Vec::with_capacity(targets.len());
    for (i, &l) in targets.iter().enumerate() {
        let mut c = cells[l];
        for k in 0..GASES { c.gas[k] = Mass(c.gas[k].0 + part(share.gas[k], i as i64)); if c.gas[k].0 < 0 { return None } }
        c.energy = Energy(c.energy.0 + part(share.energy, i as i64));
        if c.energy.0 < c.latent().0 { return None }
        out.push((l, c));
    }
    Some(out)
}

// -------------------------------------------------------------- save ----

/// The whole persistent world: generator (seed and parameters), edit log
/// and coarse field. The brick pool is never saved.
#[derive(Clone, Debug)]
pub struct Save {
    pub gen: Generator,
    pub edits: Edits,
    pub coarse: Coarse,
}

impl Save {
    pub fn export(&self) -> Vec<u8> { Save::export_parts(&self.gen, &self.edits, &self.coarse) }

    /// [`Save::export`] of a generator, edit log and coarse field held
    /// elsewhere (the edit log's regions not in memory are read, not kept).
    pub fn export_parts(gen: &Generator, edits: &Edits, coarse: &Coarse) -> Vec<u8> { Save::export_parts_with(gen, edits, coarse, &[], None) }

    /// [`Save::export_parts`], its ground's hash (`FVGH`,
    /// [`Generator::ground_hash`]) taken over the edited bricks and `also`
    /// (a checkpoint's resident bricks, which are kept as the difference
    /// from the generated ground too) and the columns of the box `over`
    /// (corner and size, bricks): what the reader must be given again
    /// ([`GroundCheck`]).
    pub fn export_parts_with(gen: &Generator, edits: &Edits, coarse: &Coarse, also: &[[i32; 3]], over: Option<([i32; 3], [u64; 3])>) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&gen.tag.tag);
        put_var(&mut out, gen.seed);
        let words = gen.params.to_words();
        put_var(&mut out, words.len() as u64);
        for v in words { put_zig(&mut out, v) }
        let mut keys = also.to_vec();
        out.extend(edits.export_keyed(gen, &mut keys));
        out.extend(coarse.export());
        // The ground's hash, last: a save from before has none.
        out.extend_from_slice(b"FVGH");
        out.extend_from_slice(&gen.ground_hash(&keys, over).to_le_bytes());
        out
    }

    pub fn import(bytes: &[u8]) -> Save { Save::try_import(bytes).unwrap_or_else(|e| panic!("{e}")) }

    /// [`Save::import`], or why the bytes aren't a save this build reads:
    /// refuses generator parameters outside [`Params::check`]'s bounds,
    /// and its cells and coarse field may hold any amounts (see
    /// [`Save::try_import_bounded`]).
    pub fn try_import(bytes: &[u8]) -> Result<Save, String> { Save::try_import_as(bytes, &[], false, None, false, GroundCheck { own_file: true, ..GroundCheck::default() }) }

    /// [`Save::import`], the generator's substances followed by `more`
    /// (`checkpoint::import_with`). Panics, saying why, as it does.
    pub fn import_with(bytes: &[u8], more: &[Substance]) -> Save { Save::try_import_with(bytes, more).unwrap_or_else(|e| panic!("{e}")) }

    /// [`Save::try_import`], the generator's substances followed by `more`.
    pub fn try_import_with(bytes: &[u8], more: &[Substance]) -> Result<Save, String> { Save::try_import_as(bytes, more, false, None, false, GroundCheck { own_file: true, ..GroundCheck::default() }) }

    /// [`Save::try_import`], the generator's substances followed by `more`
    /// (before the edits' cells are read), and every cell and coarse
    /// deviation within what a simulation can step
    /// ([`crate::world::out_of_bounds`], [`Rd::amount`]): never panics.
    /// What a checkpoint's save is held to.
    pub fn try_import_bounded(bytes: &[u8], more: &[Substance]) -> Result<Save, String> { Save::try_import_as(bytes, more, true, None, false, GroundCheck { own_file: true, ..GroundCheck::default() }) }

    /// [`Save::try_import_bounded`] for a box (a checkpoint's): see
    /// [`Edits::try_import_within`].
    pub fn try_import_within(bytes: &[u8], more: &[Substance], within: &GenBox) -> Result<Save, String> { Save::try_import_as(bytes, more, true, Some(within), false, GroundCheck { own_file: true, ..GroundCheck::default() }) }

    /// [`Save::try_import_within`], an `FVG2` world read as one from before
    /// e9c6e32 (27 Dec 2026: [`FVGR`]) when `before_27_dec`. (An FVG2 save
    /// can't say which it is: its ground is made again with the rows of
    /// either time, and its edits are kept as the difference from that
    /// ground. Read as today's unless told, or unless today's rows make an
    /// impossible cell of an edit, as an old world with touched grass may.)
    ///
    /// A save with its ground's hash (`FVGH`, [`Save::export_parts_with`])
    /// opens only on ground of that hash, taken as `ground` says: read as
    /// its tag says (and as above), else as the first other tag in
    /// [`GEN_TAGS`] whose ground has it (a peer's: of those a peer may
    /// send), else refused ([`GROUND_REFUSED`], naming its tag; a player's
    /// own file is unharmed, [`ground_refused`]). Each other tag's ground is
    /// hashed before anything is read again, over the same sample, so a
    /// save's work is bounded whatever hash it holds: at most
    /// [`GROUND_SAMPLE`] + [`GROUND_COLUMNS`] bricks made a tag, and the
    /// edits read once more, under the tag that has it. A save from before
    /// has no hash, and opens as it always did.
    pub fn try_import_within_as(bytes: &[u8], more: &[Substance], within: &GenBox, before_27_dec: bool, ground: GroundCheck) -> Result<Save, String> { Save::try_import_as(bytes, more, true, Some(within), before_27_dec, ground) }

    fn try_import_as(bytes: &[u8], more: &[Substance], bounded: bool, within: Option<&GenBox>, before_27_dec: bool, ground: GroundCheck) -> Result<Save, String> {
        if bytes.get(..4) == Some(b"FVG1") { return Err("an FVG1 save (a world from before water at rest: the same seed now makes other ground): this build reads FVG2 and FVG3, and FVGR".into()) }
        // Its tag says how its ground is made (`GEN_TAGS`): an FVG2, from
        // before soil got poorer with depth, has the same bytes as an FVG3.
        // (Not one of them: refused by `Rd::tag`, saying what it wanted.)
        let written = GEN_TAGS.iter().find(|t| bytes.get(..4) == Some(&t.tag[..])).unwrap_or(&GEN_TAGS[0]);
        let mut r = Rd::new(bytes);
        r.tag(&written.tag);
        let seed = r.var();
        let n = r.var();
        let n = r.count(n, 1, "a save's generator parameters");
        let words: Vec<i64> = (0..n).map(|_| r.zig()).collect();
        r.ok()?;
        let params = Params::try_from_words(&words)?;
        params.check()?;
        // (One generator for either reading: its water, and the lake tiles
        // the first filled, kept for the second.)
        let base = Generator::new(seed, params);
        let read = |tag: &'static GenTag, mut r: Rd| -> Result<(Save, Option<u64>), String> {
            let mut gen = if tag.tag == GEN_TAGS[0].tag { base.clone() } else { base.clone().with_tag(tag) };
            gen.subs.extend_from_slice(more);
            let edits = Edits::try_read(&gen, &mut r, bounded, within)?;
            let coarse = Coarse::try_read(&mut r, bounded)?;
            // Its ground's hash, if it has one (a save from before doesn't).
            let ground = if r.next_is(b"FVGH") {
                let h = r.u64();
                if r.failed() { return Err("a save's ground hash (FVGH) cut short".into()) }
                Some(h)
            } else { None };
            r.done("a save")?;
            Ok((Save { gen, edits, coarse }, ground))
        };
        let (save, hash) = match &written.tag {
            b"FVG2" if before_27_dec => read(FVGR, r.clone()),
            // (Refused as today's: read as from before e9c6e32, or refused
            // saying why it was as today's.)
            b"FVG2" => read(written, r.clone()).or_else(|e| read(FVGR, r.clone()).map_err(|_| e)),
            _ => read(written, r.clone()),
        }?;
        let Some(h) = hash else { return Ok(save) };
        // (The bricks the writer hashed: its edited ones and `also`, the
        // sample taken before any is made.)
        let mut keys = ground.also.to_vec();
        keys.extend(save.edits.keys());
        let sample = ground_sample(&keys);
        drop(keys);
        if save.gen.ground_hash_of(&sample, ground.over) == h { return Ok(save) }
        // Not the ground it was saved on: the first other tag's that is
        // (each tag's ground hashed first; the edits read again only under
        // the one that has it). A peer's: only the tags a peer may send.
        let tried = save.gen.tag;
        drop(save);
        for t in GEN_TAGS.iter().filter(|t| t.tag != tried.tag && (ground.own_file || t.from_a_peer)) {
            if base.clone().with_tag(t).ground_hash_of(&sample, ground.over) == h { return read(t, r.clone()).map(|(s, _)| s) }
        }
        let tags: Vec<String> = GEN_TAGS.iter().filter(|t| ground.own_file || t.from_a_peer).map(|t| String::from_utf8_lossy(&t.tag).into_owned()).collect();
        let said = String::from_utf8_lossy(&written.tag);
        Err(format!("{GROUND_REFUSED} (saved as {said}): no generator this build {} ({}) makes the ground it was saved on (its ground hash {h:#018x}){}", if ground.own_file { "has" } else { "takes from a peer" }, tags.join(", "), if ground.own_file { "; your file is unharmed" } else { "" }))
    }

    pub fn hash(&self) -> u64 {
        let mut h = Hasher::new(self.gen.seed);
        for v in self.gen.params.to_words() { h.u64(v as u64) }
        // (An FVG2 adds nothing, as before FVG3; an FVGR none either, the
        // FVG2 it was when saved, so it has the hash it had then.)
        if !self.gen.tag.even_soil { h.u64(u32::from_le_bytes(self.gen.tag.tag) as u64) }
        h.u64(self.edits.hash());
        h.u64(self.coarse.hash());
        h.finish()
    }
}

#[cfg(test)]
mod lake_tops_tests {
    use super::*;

    /// The v4 review's finding 4: parameters whose river reaches further
    /// downstream than the raw blocks the generator keeps (each river block
    /// worked them all out again: 93 s for one 4 kB save) are refused; the
    /// defaults' reach is far within (printed).
    #[test]
    fn a_river_reaching_past_the_kept_raw_blocks_is_refused() {
        let d = Params::default();
        let (up, down) = river_reach(&d);
        eprintln!("default reach: {up} rows up, {down} down; {} raw blocks of {}", (RIVER_BLOCK + down) / RIVER_BLOCK + 1, RIVER_BLOCKS_KEPT);
        assert!(d.check().is_ok());
        let slow = (5_000..20_000i64).step_by(50).map(|rf| Params { fall: 21, octaves: [(2_400, 60), (600, 30), (150, 5), (30, 2)], river_half_width: 1, river_depth: 0, river_flow: rf, river_n_milli: 200, ..d }).filter(|p| river_reach(p).1 <= 200_000).last().expect("the review's slow river");
        let why = slow.check().err().expect("refused");
        assert!(why.contains("more than the generator keeps"), "{why}");
    }

    /// Finding 7 of the v3 review: an edit log whose bricks lie in more lake
    /// tiles than a 65 536-cell box can (81 default tiles' samples) is
    /// refused as its bricks are read, before the generator fills the
    /// tiles; at the defaults the 82nd tile is refused. A box's worth reads.
    #[test]
    fn an_edit_log_over_more_lake_tiles_than_a_box_holds_is_refused() {
        let g = Generator::new(7, Params::default());
        let t = g.params().lake_tile;
        let brick = |i: i64, j: i64| [((i * t + 100) / BI) as i32, ((j * t + 100) / BI) as i32, 5];
        let mut b = LakeBudget::default();
        for j in 0..9 { for i in 0..9 { b.add(&g, brick(i, j)).unwrap_or_else(|e| panic!("tile {i}, {j}: {e}")) } }
        assert_eq!(b.tiles.len(), 81);
        let why = b.add(&g, brick(10, 0)).err().expect("refused");
        assert!(why.contains("lake tiles"), "{why}");
        // Bigger tiles, fewer of them: refused by their samples.
        let g = Generator::new(7, Params { lake_tile: 16_384, tile_margin: 4_096, ..Params::default() });
        let t = g.params().lake_tile;
        let mut b = LakeBudget::default();
        let n = (0..100).position(|i| b.add(&g, [((i * t + 100) / BI) as i32, 5, 5]).is_err()).expect("refused");
        assert!((20..81).contains(&n), "{n}");
    }

    /// A row's detail worked out along it (`detail_row`, the lake tiles'
    /// ground) is `detail`'s, column for column: across lattice lines and
    /// zero, both ways, at the lake samples' step and at 1.
    #[test]
    fn the_detail_along_a_row_is_the_detail_of_each_column() {
        for seed in [1u64, 7, 9] {
            let g = Generator::new(seed, Params::default());
            for y in [-10_241i64, -2_400, -31, -1, 0, 1, 29, 30, 149, 2_399, 5_000, 61_442] {
                for (x0, step, n) in [(-5_000i64, LAKE_SAMPLE, 4_000usize), (-62, 1, 200), (2_398, 1, 5), (10_240 * 3 + 2, LAKE_SAMPLE, 900)] {
                    let row = g.detail_row(x0, step, n, y);
                    for (i, d) in row.iter().enumerate() { let x = x0 + i as i64 * step; assert_eq!(*d, g.detail(x, y), "seed {seed}, ({x}, {y})") }
                }
            }
        }
    }

    /// The kept lookups ([`LakeTops`]) give exactly the full tile's, for
    /// every sample and for rectangles across tiles, whatever order the
    /// tiles are first asked for in.
    #[test]
    fn the_kept_lake_lookups_match_the_full_tiles() {
        let mut wet = 0;
        for seed in [1u64, 7, 42] {
            let params = Params { lake_tile: 1_024, tile_margin: 256, ..Params::default() };
            let t = params.lake_tile;
            let full: Vec<LakeTile> = [(0i64, 0i64), (1, 0), (0, 1), (1, 1)].iter().map(|&(i, j)| Generator::new(seed, params.clone()).lake_tile(i * t, j * t)).collect();
            let tile = |i: i64, j: i64| &full[(j * 2 + i) as usize];
            for order in [[(0i64, 0i64), (1, 0), (0, 1), (1, 1)], [(1, 1), (0, 1), (1, 0), (0, 0)]] {
                let g = Generator::new(seed, params.clone());
                for (i, j) in order {
                    let full = tile(i, j);
                    for y in (j * t..(j + 1) * t).step_by(3) {
                        for x in (i * t..(i + 1) * t).step_by(3) {
                            let want = full.lake_top(x, y);
                            assert_eq!(g.lake_top(x, y), want, "seed {seed}, column ({x}, {y})");
                            if want != i64::MIN { wet += 1 }
                        }
                    }
                }
                // Rectangles inside one tile and across the four.
                for k in 0..200i64 {
                    let h = |a: i64| { let z = (seed ^ (k as u64) << 8 ^ (a as u64) << 20).wrapping_mul(0x9E37_79B9_7F4A_7C15); ((z >> 29) % (2 * t as u64)) as i64 };
                    let (x0, y0) = (h(0), h(1));
                    let (x1, y1) = ((x0 + h(2) / 4).min(2 * t - 1), (y0 + h(3) / 4).min(2 * t - 1));
                    let mut want = i64::MIN;
                    for jj in y0.div_euclid(t)..=y1.div_euclid(t) { for ii in x0.div_euclid(t)..=x1.div_euclid(t) { want = want.max(tile(ii, jj).lake_top_max(x0, y0, x1, y1)) } }
                    assert_eq!(g.lake_top_max(x0, y0, x1, y1), want, "seed {seed}, ({x0}, {y0})..({x1}, {y1})");
                }
            }
        }
        assert!(wet > 0, "no lake anywhere: the test checks only dry ground");
    }
}
