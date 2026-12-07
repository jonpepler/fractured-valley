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

use crate::cell::{Cell, BOND_X, BOND_Y, BOND_Z};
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
    /// Open water fills everything above the ground up to this height.
    pub water_level: i64,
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
            soil: (6, 12), soil_scale: 200,
            tree_grid: 80, tree_one_in: 12, trunk_height: 40, crown_radius: 15,
            moisture: [1_200, 150, 900, 1_400],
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
        v
    }
    fn from_words(v: &[i64]) -> Params {
        let mut i = 0;
        let mut n = || { i += 1; v[i - 1] };
        Params {
            climate: Climate { t0: Temperature(n()), lapse_mk_per_km: n(), vapour_per_l: n(), ground: Temperature(n()) },
            valley_x: n(), meander: n(), meander_scale: n(), floor_z: n(), half_width: n(), rim_rise: n(),
            octaves: [(n(), n()), (n(), n()), (n(), n()), (n(), n())],
            river_half_width: n(), river_depth: n(), river_fill: n(), water_level: n(), soil: (n(), n()), soil_scale: n(),
            tree_grid: n(), tree_one_in: n(), trunk_height: n(), crown_radius: n(),
            moisture: [n(), n(), n(), n()],
        }
    }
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
const MATERIALS: usize = 7;
const SUBSTANCE_OF: [u8; MATERIALS] = [NONE, STONE, SOIL, GRASS, WOOD, LEAVES, NONE];

// Salts for the generator's hashes, one per feature.
const S_MEANDER: u64 = 0x6d65_616e;
const S_OCTAVE: u64 = 0x6f63_7400;
const S_SOIL: u64 = 0x736f_696c;
const S_TREE: u64 = 0x7472_6565;

#[derive(Copy, Clone, Debug)]
struct Tree { x: i64, y: i64, crown_z: i64 }

/// The world's generator: a seed and its parameters.
#[derive(Clone, Debug)]
pub struct Generator {
    pub seed: u64,
    pub params: Params,
    pub subs: Vec<Substance>,
    /// The terrain's detail (its octaves of noise) differs by at most this
    /// many cells between a brick column's middle and any of the 9 × 9
    /// columns of the brick and its +x, +y neighbours: a bound worked out
    /// from the parameters (see [`Generator::new`]), checked by the tests.
    pub slack: i64,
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
        Generator { seed, params, subs: table(), slack }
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
        if ground && q.water.0 > 0 && !q.open_water() {
            q.gas[Gas::Vapour as usize] = Mass(crate::tables::tables().saturated_at(t).saturating_mul(vol) / 1_000);
        }
        q.set_temperature(t, &self.subs);
        q
    }

    /// The generated cell of each material at height `z` (bonds unset).
    fn prototype(&self, m: u8, z: i64) -> Cell {
        let (s, t, mo) = (&self.subs, self.background(z), &self.params.moisture);
        let raw = match m {
            M_AIR => Cell::default(),
            M_STONE => Cell::solid_of(STONE, 1000, s[STONE as usize].typical_moisture, t, s),
            M_SOIL => Cell::solid_of(SOIL, 1000, mo[1], t, s),
            M_GRASS => Cell::solid_of(GRASS, 1000, mo[0], t, s),
            M_WOOD => Cell::solid_of(WOOD, 1000, mo[2], t, s),
            M_LEAVES => Cell::solid_of(LEAVES, 1000, mo[3], t, s),
            _ => Cell::puddle(CELL_MM, t, s),
        };
        self.quiet(&raw, z)
    }

    // ------------------------------------------------------ terrain ----

    /// Ground height at a column: the top cell of soil (cells).
    pub fn height(&self, x: i64, y: i64) -> i64 {
        self.base((x - self.river_x(y)).abs()) + self.detail(x, y)
    }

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

    /// The height of the river's water at row y: its channel's middle,
    /// without the small octaves, plus `river_fill`.
    pub fn river_surface(&self, y: i64) -> i64 {
        let p = &self.params;
        let x = self.river_x(y);
        let big: i64 = p.octaves[..2].iter().enumerate().map(|(i, &(s, a))| (noise(self.seed ^ (S_OCTAVE + i as u64), x, y, s) - 500) * a / 1000).sum();
        p.floor_z - p.river_depth + p.river_fill + big
    }

    /// The top of open water over column (x, y) at row y's river middle `rx`
    /// and surface `rs` (water fills whatever lies between ground and it).
    #[inline]
    fn wet_top(&self, x: i64, rx: i64, rs: i64) -> i64 {
        let p = &self.params;
        if (x - rx).abs() < p.river_half_width { p.water_level.max(rs) } else { p.water_level }
    }

    /// The valley's profile at `across` cells from the river: the floor, the
    /// river's channel cut into it, rising to the rim, then plateau. Never
    /// lower further from the river.
    fn base(&self, across: i64) -> i64 {
        let p = &self.params;
        let mut h = p.floor_z + across.min(p.half_width) * p.rim_rise / p.half_width.max(1);
        let r = p.river_half_width;
        if across < r { h -= p.river_depth * (r * r - across * across) / (r * r) }
        h
    }

    /// Hills and hollows: octaves of value noise.
    fn detail(&self, x: i64, y: i64) -> i64 {
        self.params.octaves.iter().enumerate().map(|(i, &(s, a))| (noise(self.seed ^ (S_OCTAVE + i as u64), x, y, s) - 500) * a / 1000).sum()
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
        if base + 1 <= p.water_level || (x - self.river_x(y)).abs() < p.river_half_width + 2 { return None }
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
        if z <= h { return M_SOIL }
        let r = self.params.crown_radius;
        for t in trees {
            if (x == t.x || x == t.x + 1) && (y == t.y || y == t.y + 1) && z <= t.crown_z { return M_WOOD }
            let (dx, dy, dz) = (2 * (x - t.x) - 1, 2 * (y - t.y) - 1, 2 * (z - t.crown_z));
            if z > h + 1 && dx * dx + dy * dy + dz * dz <= 4 * r * r { return M_LEAVES }
        }
        if z <= wet { return M_WATER }
        if z == h + 1 { return M_GRASS }
        M_AIR
    }

    /// Brick layers (inclusive) that a brick column may hold anything but
    /// uniform stone or air in: below the first every brick is uniform
    /// stone, above the last uniform air.
    pub fn column_span(&self, bx: i32, by: i32) -> (i32, i32) {
        let (x0, y0) = (bx as i64 * BI, by as i64 * BI);
        let (lo, hi, top, wet) = self.patch_bounds(x0, y0, &self.trees_near(x0, y0, x0 + BI, y0 + BI));
        // A layer is uniform stone when its top cell is sure to be stone
        // (see `brick`), and uniform air when it starts above everything.
        let first = (lo - self.params.soil.1 - (BI - 1)).div_euclid(BI) + 1;
        let last = top.max(hi + 1).max(wet).div_euclid(BI);
        (first as i32, last as i32)
    }

    /// Bounds on ground height over the 9 × 9 columns of a brick and its +x,
    /// +y neighbours, the top of any tree reaching into them, and the top
    /// of any open water over them.
    /// The valley's profile is exact from each row's distance to the river
    /// (it never falls going away from the river); the detail is its value
    /// at the middle column, give or take `slack`.
    fn patch_bounds(&self, x0: i64, y0: i64, trees: &[Tree]) -> (i64, i64, i64, i64) {
        let (mut near, mut far, mut wet) = (i64::MAX, i64::MIN, self.params.water_level);
        for y in y0..=y0 + BI {
            let c = self.river_x(y);
            let (a, b) = ((x0 - c).abs(), (x0 + BI - c).abs());
            let n = if c >= x0 && c <= x0 + BI { 0 } else { a.min(b) };
            near = near.min(n);
            far = far.max(a.max(b));
            if n < self.params.river_half_width { wet = wet.max(self.river_surface(y)) }
        }
        let d = self.detail(x0 + BI / 2, y0 + BI / 2);
        let top = trees.iter().map(|t| t.crown_z + self.params.crown_radius).max().unwrap_or(i64::MIN);
        (self.base(near) + d - self.slack, self.base(far) + d + self.slack, top, wet)
    }

    /// The generated brick at `key` (brick coordinates; any i32).
    pub fn brick(&self, key: [i32; 3]) -> GenBrick {
        let (x0, y0, z0) = (key[0] as i64 * BI, key[1] as i64 * BI, key[2] as i64 * BI);
        let trees = self.trees_near(x0, y0, x0 + BI, y0 + BI);
        let (lo, hi, top, wet) = self.patch_bounds(x0, y0, &trees);
        let wl = self.params.water_level;
        // Above everything: air.
        if z0 > hi + 1 && z0 > wet && z0 > top { return GenBrick::Uniform(self.prototype(M_AIR, z0)) }
        // Deep: stone, bonded on all three + faces (the cells beyond are stone or soil).
        if z0 + BI - 1 <= lo - self.params.soil.1 {
            let mut c = self.prototype(M_STONE, z0);
            c.bonds = BOND_X | BOND_Y | BOND_Z;
            return GenBrick::Uniform(c);
        }
        // Under open water, clear of trees.
        if z0 > hi && z0 + BI - 1 <= wl && trees.is_empty() { return GenBrick::Uniform(self.prototype(M_WATER, z0)) }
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
            let (rx, rs) = (self.river_x(wy), self.river_surface(wy));
            for x in 0..P {
                let wx = x0 + x as i64;
                let (h, soil, wet) = (self.base((wx - rx).abs()) + self.detail(wx, wy), self.soil_depth(wx, wy), self.wet_top(wx, rx, rs));
                for z in 0..P { mat[(z * P + y) * P + x] = self.material(wx, wy, z0 + z as i64, h, soil, wet, trees) }
            }
        }
        let protos: [Cell; MATERIALS] = core::array::from_fn(|m| self.prototype(m as u8, z0));
        let mut cells = Box::new([protos[M_AIR as usize]; BRICK_CELLS]);
        for z in 0..B { for y in 0..B { for x in 0..B {
            let m = mat[(z * P + y) * P + x];
            let mut c = protos[m as usize];
            let a = SUBSTANCE_OF[m as usize];
            if a != NONE {
                for (n, bit) in [(mat[(z * P + y) * P + x + 1], BOND_X), (mat[(z * P + y + 1) * P + x], BOND_Y), (mat[((z + 1) * P + y) * P + x], BOND_Z)] {
                    let b = SUBSTANCE_OF[n as usize];
                    if b != NONE && natural_bonds(a, b) { c.bonds |= bit }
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
        w.gen = Some(Box::new(crate::world::GenSource::new(self.clone(), corner, edits)));
        w
    }

    /// A box of the world, `bricks` bricks from brick `corner`, as an
    /// fv-core [`World`]: generated, with `edits` on top. Bonds across the
    /// box's faces are cut (as `scene::bond_all` leaves them), and the air
    /// beyond the box is at the background temperature of its top layer.
    pub fn world(&self, edits: &Edits, corner: [i32; 3], bricks: [usize; 3]) -> World {
        let top = (corner[2] as i64 + bricks[2] as i64) * BI - 1;
        let mut w = World::new(bricks[0] * B, bricks[1] * B, bricks[2] * B, self.seed, self.background(top));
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

/// A cell's fields, in the order the diff encodes them.
const FIELDS: usize = 19;
fn fields(c: &Cell) -> [i64; FIELDS] {
    [c.substance as i64, c.bonds as i64, c.lit as i64, c.front as i64, c.solid[0].0, c.solid[1].0, c.solid[2].0, c.water.0,
     c.gas[0].0, c.gas[1].0, c.gas[2].0, c.gas[3].0, c.gas[4].0, c.gas[5].0, c.gas[6].0,
     c.energy.0, c.solid_energy.0, c.skin.0, c.nuclear.0]
}
fn from_fields(f: &[i64; FIELDS]) -> Cell {
    Cell {
        substance: f[0] as u8, bonds: f[1] as u8, lit: f[2] != 0, front: f[3] as u16,
        solid: [Mass(f[4]), Mass(f[5]), Mass(f[6])], water: Mass(f[7]),
        gas: core::array::from_fn(|k| Mass(f[8 + k])),
        energy: Energy(f[15]), solid_energy: Energy(f[16]), skin: Energy(f[17]), nuclear: Energy(f[18]), flame: Energy(0),
    }
}

/// The fields that are the cell's matter (the rest, its gas and heat, a
/// quiet cell takes from the background: [`Generator::quiet`]).
const MATTER: u32 = 0b1111 | 0b1111 << 4 | 1 << 18;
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
/// The fields a palette entry holds: its matter less its bonds.
const ENTRY: u32 = MATTER & !(1 << 1);

fn put_var(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 { out.push(v as u8 | 0x80); v >>= 7 }
    out.push(v as u8);
}
fn put_zig(out: &mut Vec<u8>, v: i64) { put_var(out, ((v << 1) ^ (v >> 63)) as u64) }
struct Rd<'a>(&'a [u8], usize);
impl Rd<'_> {
    fn var(&mut self) -> u64 {
        let (mut v, mut s) = (0u64, 0);
        loop {
            let b = self.0[self.1];
            self.1 += 1;
            v |= ((b & 0x7f) as u64) << s;
            if b < 0x80 { return v }
            s += 7;
        }
    }
    fn zig(&mut self) -> i64 { let v = self.var(); ((v >> 1) as i64) ^ -((v & 1) as i64) }
    fn tag(&mut self, t: &[u8; 4]) { assert_eq!(&self.0[self.1..self.1 + 4], t, "not a {} section", String::from_utf8_lossy(t)); self.1 += 4 }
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
    for c in cells.values() { if proto(c).is_none() && gen.quiet(c, z) == *c { *seen.entry(entry(c)).or_default() += 1 } }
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
        let quiet = gen.quiet(c, z) == *c;
        if quiet && seen[&entry(c)] > 1 {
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

/// [`pack`]'s bytes back to cells.
fn unpack(gen: &Generator, key: [i32; 3], g: &GenBrick, bytes: &[u8]) -> BTreeMap<u16, Cell> {
    let mut r = Rd(bytes, 0);
    let z = key[2] as i64 * BI;
    let mut b = BTreeMap::new();
    let mut palette: Vec<Cell> = Vec::new();
    let mut l = 0i64;
    for _ in 0..r.var() {
        l += r.var() as i64;
        let form = r.0[r.1];
        r.1 += 1;
        let c = match form {
            FORM_NEW | FORM_PAL => {
                let c = if form == FORM_NEW {
                    let mut f = [0i64; FIELDS];
                    for (i, v) in f.iter_mut().enumerate() { if ENTRY & 1 << i != 0 { *v = r.zig() } }
                    let c = gen.quiet(&from_fields(&f), z);
                    palette.push(c);
                    c
                } else { palette[r.var() as usize] };
                let bonds = r.0[r.1];
                r.1 += 1;
                Cell { bonds, ..c }
            }
            FORM_DIFF | FORM_QUIET => {
                let mask = r.var() as u32;
                let mut f = fields(g.cell(l as usize));
                for (i, v) in f.iter_mut().enumerate() { if mask & 1 << i != 0 { *v = v.wrapping_add(r.zig()) } }
                let c = from_fields(&f);
                if form == FORM_QUIET { gen.quiet(&c, z) } else { c }
            }
            _ => {
                let bonds = r.0[r.1];
                r.1 += 1;
                Cell { bonds, ..gen.prototype(form - FORM_PROTO, z) }
            }
        };
        b.insert(l as u16, c);
    }
    assert_eq!(r.1, bytes.len(), "trailing bytes in a packed brick");
    b
}

/// Steps over one packed brick (no generator needed): its cell count.
fn skip_packed(r: &mut Rd) -> u64 {
    let n = r.var();
    for _ in 0..n {
        r.var();
        let form = r.0[r.1];
        r.1 += 1;
        match form {
            FORM_NEW => { for _ in 0..ENTRY.count_ones() { r.var(); } r.1 += 1 }
            FORM_PAL => { r.var(); r.1 += 1 }
            FORM_DIFF | FORM_QUIET => { let mask = r.var() as u32; for _ in 0..mask.count_ones() { r.var(); } }
            _ => r.1 += 1,
        }
    }
    n
}

/// A region's canonical bytes: its key, then each brick's key (as the
/// step from the last, from the region's corner) and packed cells.
fn region_bytes(rk: RKey, r: &Region) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"FVR1");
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

/// [`region_bytes`] back: the key, the region and its cell count.
fn parse_region(bytes: &[u8]) -> (RKey, Region, u64) {
    let mut r = Rd(bytes, 0);
    r.tag(b"FVR1");
    let x = r.zig() as i32;
    let y = r.zig() as i32;
    let mut reg = Region::default();
    let mut last = [x as i64 * REGION_BRICKS as i64, y as i64 * REGION_BRICKS as i64, 0];
    let mut cells = 0;
    for _ in 0..r.var() {
        for a in 0..3 { last[a] += r.zig() }
        let key = last.map(|v| v as i32);
        assert_eq!(rkey(key), (y, x), "a brick outside its region");
        let at = r.1;
        let n = skip_packed(&mut r);
        assert!(n > 0, "an empty brick in a region");
        cells += n;
        assert!(reg.bricks.last_key_value().map_or(true, |(k, _)| *k < Ord3::of(key)), "region out of order");
        reg.bricks.insert(Ord3::of(key), r.0[at..r.1].into());
    }
    assert_eq!(r.1, bytes.len(), "trailing bytes in a region");
    ((y, x), reg, cells)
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

fn sync_dir(dir: &std::path::Path) -> Result<(), StoreError> {
    std::fs::File::open(dir).and_then(|f| f.sync_all()).map_err(io_err(dir))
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
        if bytes.get(..4) != Some(b"FVR1") { return Err(mismatch("not a region file".into())) }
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
    pub fn export(&self, gen: &Generator) -> Vec<u8> {
        let _ = gen;
        let mut out = Vec::new();
        out.extend_from_slice(b"FVE2");
        put_var(&mut out, self.index.len() as u64);
        for &rk in self.index.keys() {
            let b = region_bytes(rk, &self.peek(rk).expect("indexed"));
            put_var(&mut out, b.len() as u64);
            out.extend_from_slice(&b);
        }
        out
    }

    pub fn import(gen: &Generator, bytes: &[u8]) -> Edits { let mut r = Rd(bytes, 0); let e = Edits::read(gen, &mut r); assert_eq!(r.1, bytes.len(), "trailing bytes in an edit log"); e }

    fn read(gen: &Generator, r: &mut Rd) -> Edits {
        r.tag(b"FVE2");
        let mut e = Edits::default();
        let loaded = e.loaded.get_mut().expect("regions");
        for _ in 0..r.var() {
            let n = r.var() as usize;
            let bytes = &r.0[r.1..r.1 + n];
            r.1 += n;
            let (rk, reg, cells) = parse_region(bytes);
            assert!(e.index.last_key_value().map_or(true, |(k, _)| *k < rk), "edit log out of order");
            assert!(cells > 0, "an empty region in an edit log");
            let (hash, len) = (bytes_hash(bytes), n as u64);
            let _ = reg.canon.set((hash, len));
            let mut delta = Totals::default();
            for (k, b) in &reg.bricks { let key = k.key(); let g = gen.brick(key); add_delta(&mut delta, &brick_delta(gen, key, &g, &unpack(gen, key, &g, b)), 1) }
            e.index.insert(rk, Entry { hash, len, cells, bricks: reg.bricks.len() as u64, z: z_range(&reg), delta });
            loaded.insert(rk, std::sync::Arc::new(Region { dirty: true, ..reg }));
        }
        e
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

    pub fn import(bytes: &[u8]) -> Coarse { Coarse::read(&mut Rd(bytes, 0)) }

    fn read(r: &mut Rd) -> Coarse {
        r.tag(b"FVC1");
        let mut c = Coarse::new(r.var() as i64);
        for _ in 0..r.var() {
            let k = [r.zig() as i32, r.zig() as i32, r.zig() as i32];
            let d = Dev { energy: r.zig(), gas: core::array::from_fn(|_| r.zig()) };
            c.cells.insert(Ord3::of(k), d);
        }
        c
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
    pub fn export_parts(gen: &Generator, edits: &Edits, coarse: &Coarse) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"FVG1");
        put_var(&mut out, gen.seed);
        let words = gen.params.to_words();
        put_var(&mut out, words.len() as u64);
        for v in words { put_zig(&mut out, v) }
        out.extend(edits.export(gen));
        out.extend(coarse.export());
        out
    }

    pub fn import(bytes: &[u8]) -> Save {
        let mut r = Rd(bytes, 0);
        r.tag(b"FVG1");
        let seed = r.var();
        let n = r.var() as usize;
        let words: Vec<i64> = (0..n).map(|_| r.zig()).collect();
        let gen = Generator::new(seed, Params::from_words(&words));
        let edits = Edits::read(&gen, &mut r);
        let coarse = Coarse::read(&mut r);
        assert_eq!(r.1, bytes.len(), "trailing bytes in a save");
        Save { gen, edits, coarse }
    }

    pub fn hash(&self) -> u64 {
        let mut h = Hasher::new(self.gen.seed);
        for v in self.gen.params.to_words() { h.u64(v as u64) }
        h.u64(self.edits.hash());
        h.u64(self.coarse.hash());
        h.finish()
    }
}
