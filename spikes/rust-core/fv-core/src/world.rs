//! The world: a bounded box of cells, stored brick by brick.
//!
//! Cells are grouped into bricks of 8×8×8 so a brick's cells sit together in
//! memory, which lets each thread (or peer) own whole bricks. Every phase of a
//! tick reads only `cells` (the previous state) and writes only its own
//! bricks of `next`, then the two swap (decision 2.7b), so any split of the
//! bricks between threads or peers gives the same bits.
//!
//! The box is a *bounded space*: outside its sides and top is still air at
//! the ambient temperature, and anything that crosses the edge is counted in
//! the [`Books`](crate::ledger::Books). Below its floor is the fixed bottom of
//! the world (nothing crosses it).
//!
//! The bricks sit in a pool ([`BrickIndex`]): each brick's key (its integer
//! brick coordinates) has a slot, its 512 cells are stored together in that
//! slot, and each slot knows its 26 neighbours' slots. Bricks that nothing
//! can change sleep and are not stepped ([`crate::sleep`]).

use crate::cell::Cell;
use crate::substance::{Substance, table};
use crate::units::*;

pub const B: usize = 8;
pub const BRICK_CELLS: usize = B * B * B;
/// One tick.
pub const TICK: Duration = milliseconds(50);

/// What crossed the box's edge during a tick, gathered per brick so each
/// thread writes only its own.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// Energy that came in (negative: went out), including latent heat carried by vapour.
    pub energy_in: i64,
    /// Mass of each gas that came in (negative: went out).
    pub gas_in: [i64; crate::substance::GASES],
    /// Energy that arrived as radiation from outside (sunlight, sky).
    pub radiation_in: i64,
    /// Energy that left as radiation (escaped to the sky).
    pub radiation_out: i64,
}

impl Tally {
    pub fn add(&mut self, o: &Tally) {
        self.energy_in += o.energy_in;
        for k in 0..self.gas_in.len() { self.gas_in[k] += o.gas_in[k] }
        self.radiation_in += o.radiation_in;
        self.radiation_out += o.radiation_out;
    }
}

/// No brick there: an empty entry in the neighbour table.
pub const NO_SLOT: u32 = u32::MAX;

/// The step (dx, dy, dz), in bricks, to each of a brick's 26 neighbours, in
/// the neighbour table's order: dz outermost, then dy, then dx, each from
/// −1 to +1, skipping the brick itself (fv-gpu's pool uses the same order).
pub const NEIGHBOUR_STEPS: [[i32; 3]; 26] = neighbour_steps();

const fn neighbour_steps() -> [[i32; 3]; 26] {
    let mut out = [[0; 3]; 26];
    let mut n = 0;
    let mut dz = -1;
    while dz <= 1 {
        let mut dy = -1;
        while dy <= 1 {
            let mut dx = -1;
            while dx <= 1 {
                if !(dx == 0 && dy == 0 && dz == 0) { out[n] = [dx, dy, dz]; n += 1 }
                dx += 1;
            }
            dy += 1;
        }
        dz += 1;
    }
    out
}

/// The six face neighbours' entries in the neighbour table (−x, +x, −y, +y, −z, +z).
pub const FACE_STEPS: [usize; 6] = [12, 13, 10, 15, 4, 21];

/// The brick pool's index: which bricks exist, the slot each one's cells
/// are stored in, and each slot's 26 neighbours.
///
/// Bricks are named by their integer brick coordinates (the key). Keys are
/// kept sorted in a fixed order (z, then y, then x), and a brick's slot is
/// its key's place in that order, so the same set of bricks gives the same
/// slots and the same table however it was put together. The table is
/// rebuilt in key order whenever the set changes ([`BrickIndex::build`],
/// [`World::rebuild_index`]). A dense box has every brick, so its slots are
/// the box's brick indices, in the order the cells have always been stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrickIndex {
    /// Each slot's brick key, in key order.
    pub keys: Vec<[i32; 3]>,
    /// Each slot's neighbour slots, in [`NEIGHBOUR_STEPS`] order
    /// ([`NO_SLOT`]: no brick there).
    pub neighbours: Vec<[u32; 26]>,
    /// The smallest key on each axis (the lookup grid's corner).
    pub lo: [i32; 3],
    /// The lookup grid's size in bricks.
    pub dims: [usize; 3],
    /// Slot per brick over the keys' bounding box, x fastest ([`NO_SLOT`]: none).
    lookup: Vec<u32>,
    /// Every brick of the bounding box is present (so a brick's slot is its
    /// place in the box, and the lookup can be skipped).
    pub full: bool,
    /// A sparse pool's keys spread far apart (their bounding box much
    /// larger than the pool): the slots by key instead of `lookup`.
    map: Option<rustc_hash::FxHashMap<[i32; 3], u32>>,
}

impl BrickIndex {
    /// The index of a set of bricks, given in any order (repeats ignored).
    pub fn build(keys: impl IntoIterator<Item = [i32; 3]>) -> BrickIndex {
        let mut keys: Vec<[i32; 3]> = keys.into_iter().collect();
        keys.sort_unstable_by_key(|k| (k[2], k[1], k[0]));
        keys.dedup();
        let (mut lo, mut hi) = ([0i32; 3], [-1i32; 3]);
        if let Some(&first) = keys.first() {
            lo = first;
            hi = first;
            for k in &keys { for a in 0..3 { lo[a] = lo[a].min(k[a]); hi[a] = hi[a].max(k[a]) } }
        }
        let dims = [0, 1, 2].map(|a| (hi[a] - lo[a] + 1).max(0) as usize);
        let mut index = BrickIndex { keys, neighbours: Vec::new(), lo, dims, lookup: vec![NO_SLOT; dims[0] * dims[1] * dims[2]], full: false, map: None };
        for s in 0..index.keys.len() {
            let at = index.grid(index.keys[s]).expect("a key lies in its own bounds");
            index.lookup[at] = s as u32;
        }
        index.full = index.keys.len() == index.lookup.len();
        index.neighbours = index.keys.iter().map(|k| NEIGHBOUR_STEPS.map(|d| index.slot([k[0] + d[0], k[1] + d[1], k[2] + d[2]]).map_or(NO_SLOT, |s| s as u32))).collect();
        index
    }

    /// The index of some of the bricks of a box `dims` bricks from the
    /// origin (keys inside it, any order): the lookup grid is the whole box,
    /// so [`BrickIndex::slot_from_corner`] works for any brick of it
    /// ([`NO_SLOT`] for one not in the set). Used by the sparse pool
    /// ([`crate::levels`]): 4 bytes per brick of the box (8 mB per cell).
    pub fn build_in(keys: impl IntoIterator<Item = [i32; 3]>, dims: [usize; 3]) -> BrickIndex {
        let mut keys: Vec<[i32; 3]> = keys.into_iter().collect();
        keys.sort_unstable_by_key(|k| (k[2], k[1], k[0]));
        keys.dedup();
        let whole = dims[0] * dims[1] * dims[2];
        // The lookup grid: the whole box when every brick is there, else
        // the keys' bounding box, or a map when that is much larger than
        // the pool (clusters far apart): the lookup costs what the pool does.
        let (mut lo, mut hi) = ([0i32; 3], [-1i32; 3]);
        if let Some(&first) = keys.first() {
            lo = first;
            hi = first;
            for k in &keys { for a in 0..3 { lo[a] = lo[a].min(k[a]); hi[a] = hi[a].max(k[a]) } }
        }
        let (lo, gdims) = if keys.len() == whole { ([0; 3], dims) } else { (lo, [0, 1, 2].map(|a| (hi[a] - lo[a] + 1).max(0) as usize)) };
        let span = gdims[0] * gdims[1] * gdims[2];
        let use_map = keys.len() != whole && span > 4 * keys.len() + 4_096;
        let mut index = BrickIndex { keys, neighbours: Vec::new(), lo, dims: gdims, lookup: if use_map { Vec::new() } else { vec![NO_SLOT; span] }, full: false, map: None };
        if use_map {
            index.map = Some(index.keys.iter().enumerate().map(|(s, k)| (*k, s as u32)).collect());
        } else {
            for s in 0..index.keys.len() {
                let at = index.grid(index.keys[s]).expect("a key lies in the box");
                index.lookup[at] = s as u32;
            }
        }
        index.full = index.keys.len() == whole;
        index.neighbours = index.keys.iter().map(|k| NEIGHBOUR_STEPS.map(|d| index.slot([k[0] + d[0], k[1] + d[1], k[2] + d[2]]).map_or(NO_SLOT, |s| s as u32))).collect();
        index
    }

    /// Every brick of a box `bx`×`by`×`bz` bricks from the origin.
    pub fn dense(bx: usize, by: usize, bz: usize) -> BrickIndex {
        BrickIndex::build((0..bz as i32).flat_map(|z| (0..by as i32).flat_map(move |y| (0..bx as i32).map(move |x| [x, y, z]))))
    }

    /// Number of bricks (slots).
    pub fn len(&self) -> usize { self.keys.len() }
    pub fn is_empty(&self) -> bool { self.keys.is_empty() }

    #[inline]
    fn grid(&self, k: [i32; 3]) -> Option<usize> {
        let mut at = 0usize;
        for a in (0..3).rev() {
            let v = k[a] - self.lo[a];
            if v < 0 || v as usize >= self.dims[a] { return None }
            at = at * self.dims[a] + v as usize;
        }
        Some(at)
    }

    /// The slot holding brick `k`, if there is one.
    #[inline]
    pub fn slot(&self, k: [i32; 3]) -> Option<usize> {
        if let Some(m) = &self.map { return m.get(&k).map(|&s| s as usize) }
        let s = self.lookup[self.grid(k)?];
        (s != NO_SLOT).then_some(s as usize)
    }

    /// The slot holding the brick at brick coordinates (x, y, z) counted from
    /// the grid's corner (unchecked beyond the lookup's own bounds; [`NO_SLOT`]
    /// if there is none). The hot path for a box from the origin.
    #[inline]
    pub fn slot_from_corner(&self, x: usize, y: usize, z: usize) -> u32 {
        // A full box's slots are in key order, which is its own order.
        if self.full { return ((z * self.dims[1] + y) * self.dims[0] + x) as u32 }
        self.slot([x as i32, y as i32, z as i32]).map_or(NO_SLOT, |s| s as u32)
    }
}

/// A brick's cells as [`World::brick_ref`] finds them: resident, kept
/// solids, or outside air.
pub enum BrickRef<'a> { Cells(&'a [Cell]), Kept(&'a Kept), Air(&'a Cell) }

impl BrickRef<'_> {
    /// Cell `l` of the brick (index `(z * B + y) * B + x`).
    #[inline]
    pub fn cell(&self, l: usize) -> &Cell {
        match self { BrickRef::Cells(c) => &c[l], BrickRef::Kept(k) => k.cell(l), BrickRef::Air(a) => a }
    }
}

/// A cell's kept solid: everything but its gas, gas energy and flame
/// (which a coarse brick holds on the coarse level).
pub fn kept_of(c: &Cell) -> Cell {
    let mut k = *c;
    k.gas = Default::default();
    k.energy = Energy::ZERO;
    k.flame = Energy::ZERO;
    // (Nobody fills a cell of the coarse level: `World::fill`.)
    k.filled = 0;
    k
}

/// What a coarse brick that holds no 10 cm cells keeps of them (see
/// [`crate::levels`], sparse mode): its kept solids ([`kept_of`]), as one
/// cell when they are all the same (a material and its state); else the
/// distinct cells and, per place in the brick, which one is there (a byte
/// a cell: grass on a floor of air is two cells and 512 bytes); else (more
/// than 256 distinct cells) the most common one and the cells that differ
/// from it, by their place in the brick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kept {
    Uniform(Cell),
    Palette { cells: Vec<Cell>, at: Box<[u8; BRICK_CELLS]> },
    Mixed { base: Cell, cells: Vec<(u16, Cell)> },
}

impl Kept {
    /// The kept solids of a brick's 512 cells.
    pub fn of(cells: &[Cell]) -> Kept {
        debug_assert_eq!(cells.len(), BRICK_CELLS);
        let kept: Vec<Cell> = cells.iter().map(kept_of).collect();
        // Distinct cells in the order first met.
        let mut palette: Vec<Cell> = Vec::new();
        let mut at = Box::new([0u8; BRICK_CELLS]);
        let mut seen: std::collections::HashMap<Cell, u8> = Default::default();
        let mut fits = true;
        for (l, c) in kept.iter().enumerate() {
            let k = match seen.get(c) { Some(&k) => k, None => {
                if palette.len() == 256 { fits = false; break }
                palette.push(*c);
                seen.insert(*c, (palette.len() - 1) as u8);
                (palette.len() - 1) as u8
            }};
            at[l] = k;
        }
        if fits {
            if palette.len() == 1 { return Kept::Uniform(palette[0]) }
            palette.shrink_to_fit();
            return Kept::Palette { cells: palette, at };
        }
        // The most common kept cell (ties: the one first in the brick).
        let mut count: std::collections::HashMap<Cell, (u32, u16)> = Default::default();
        for (l, c) in kept.iter().enumerate() { count.entry(*c).or_insert((0, l as u16)).0 += 1 }
        let (base, _) = count.iter().max_by_key(|(_, &(n, first))| (n, core::cmp::Reverse(first))).map(|(c, v)| (*c, *v)).expect("a brick has cells");
        let cells: Vec<(u16, Cell)> = kept.iter().enumerate().filter(|(_, c)| **c != base).map(|(l, c)| (l as u16, *c)).collect();
        if cells.is_empty() { Kept::Uniform(base) } else { Kept::Mixed { base, cells } }
    }

    /// The kept cell at place `l` in the brick.
    #[inline]
    pub fn cell(&self, l: usize) -> &Cell {
        match self {
            Kept::Uniform(c) => c,
            Kept::Palette { cells, at } => &cells[at[l] as usize],
            Kept::Mixed { base, cells } => match cells.binary_search_by_key(&(l as u16), |e| e.0) { Ok(i) => &cells[i].1, Err(_) => base },
        }
    }

    /// The brick's 512 kept cells.
    pub fn expand(&self) -> Vec<Cell> {
        match self {
            Kept::Uniform(c) => vec![*c; BRICK_CELLS],
            Kept::Palette { cells, at } => at.iter().map(|&k| cells[k as usize]).collect(),
            Kept::Mixed { base, cells } => { let mut v = vec![*base; BRICK_CELLS]; for (l, c) in cells { v[*l as usize] = *c } v }
        }
    }

    /// Bytes held (for memory reports).
    pub fn bytes(&self) -> usize {
        core::mem::size_of::<Kept>() + match self { Kept::Uniform(_) => 0, Kept::Palette { cells, .. } => cells.capacity() * core::mem::size_of::<Cell>() + BRICK_CELLS, Kept::Mixed { cells, .. } => cells.capacity() * core::mem::size_of::<(u16, Cell)>() }
    }

    pub fn hash(&self) -> u64 {
        let mut h = crate::rng::Hasher::new(0x6b65_7074);
        match self {
            Kept::Uniform(c) => { h.u64(0); h.cell(c) }
            Kept::Palette { .. } => {
                // By place, so the same cells hash the same however they're held.
                h.u64(1);
                for l in 0..BRICK_CELLS { h.cell(self.cell(l)) }
            }
            Kept::Mixed { base, cells } => { h.u64(cells.len() as u64); h.cell(base); for (l, c) in cells { h.u64(*l as u64); h.cell(c) } }
        }
        h.finish()
    }

    /// Calls `f(cell, copies)` for each distinct kept cell (for totals).
    pub fn each(&self, mut f: impl FnMut(&Cell, i128)) {
        match self {
            Kept::Uniform(c) => f(c, BRICK_CELLS as i128),
            Kept::Palette { cells, at } => {
                let mut n = vec![0i128; cells.len()];
                for &k in at.iter() { n[k as usize] += 1 }
                for (c, n) in cells.iter().zip(n) { f(c, n) }
            }
            Kept::Mixed { base, cells } => { f(base, (BRICK_CELLS - cells.len()) as i128); for (_, c) in cells { f(c, 1) } }
        }
    }
}

#[derive(Clone)]
pub struct World {
    /// Extra downward force on cells from bodies standing on them (WO24,
    /// `fv-body`): µN per cell, added to the cell's own weight in the
    /// structure check. Empty unless bodies are used, and an empty map
    /// changes nothing (every hash as before).
    ///
    /// The contract:
    /// - **Written before every [`crate::sim::Sim::step`]** by whoever steps
    ///   bodies (`fv_body::Bodies::write_loads`), rebuilt from the bodies'
    ///   own state; the step clears it after the structure check and the
    ///   falling pieces, so a load lasts one tick and the caller can't make
    ///   it outlive its tick. Not saved in a checkpoint and not hashed: it
    ///   is derived, so a world imported from a checkpoint gets it from the
    ///   bodies before its first step, as the original did.
    /// - **Read on structure ticks only** (every `Sim::structure_every`):
    ///   the load that tick, not a peak since the last check. A body on a
    ///   plank only between two checks is not seen.
    /// - **A load wakes its brick**: at the start of the step, a nonzero
    ///   load, and one that ended since last tick, touches its cell's brick
    ///   ([`crate::sleep::Sleep::touch`]); a load starting, ending or
    ///   changing counts as a change round a settled piece
    ///   (`Bodies::forget_changed`).
    /// - Only cells in resident bricks, inside the box, at the fine level,
    ///   carry a load: other keys are dropped at the start of the step (a
    ///   key outside the box or in a brick not resident is a caller's
    ///   mistake: `debug_assert`; one in a coarse brick of the levels is
    ///   dropped quietly, and the levels don't refine a brick for it). A
    ///   load on an open cell, or on ground held as bulk, does nothing.
    /// - A load adds weight only: it never changes which cells are solved or
    ///   in what order (BTreeMap order throughout).
    /// - On the sparse pool each window's structure runs on its own reused
    ///   window world: the step assigns that world's `body_loads` (the
    ///   loads on the window's cells, in its coordinates) just before its
    ///   `settle_full` and clears it just after, and never uses its
    ///   `body_loads_was`, so a reused window world starts each settle with
    ///   both maps empty.
    pub body_loads: std::collections::BTreeMap<[usize; 3], i64>,
    /// The loads last tick (derived: for waking the bricks of loads that ended).
    /// Never used on the sparse pool's window worlds (their `body_loads` is
    /// assigned per window before `settle_full` and cleared after, so both
    /// maps are empty at the start of every settle).
    pub(crate) body_loads_was: std::collections::BTreeMap<[usize; 3], i64>,
    /// Where sleeping pieces lie, by grid cell ([`crate::bodies::Lying`]):
    /// derived from the sleepers' poses and cells (rebuilt by
    /// `Bodies::step` when they change), so not saved or hashed. Bugs 88
    /// and 109: the grid's readers (light, rain, wind) see a piece here.
    pub lying: std::collections::BTreeMap<[usize; 3], crate::bodies::Lying>,
    /// The ground and grass each sleeper's cells touch: piece id → (its
    /// cell, the grid cell, how many of its 64 samples). Derived as `lying`.
    pub lying_touch: std::collections::BTreeMap<u64, Vec<(u32, [usize; 3], u8)>>,
    /// What `lying` was built from: each sleeper's id, cell count and pose
    /// bits, and each grid cell the build looked at with its substance and
    /// whether it held solid matter then (matter placed or burnt away under
    /// a sleeper changes what it touches, not its pose).
    pub lying_key: (Vec<(u64, usize, [u32; 7])>, Vec<([usize; 3], u8, bool)>),
    /// For a radiation done elsewhere on the state it keeps (the GPU's
    /// whole tick): the cells it sees in place of the grid's this tick,
    /// (cell index, cell), which it leaves settled (their energies after
    /// radiation) while the grid's own cells keep theirs. Set and emptied
    /// by `Sim` round that radiation (`Bodies::occupants`); empty between
    /// ticks, so not saved or hashed.
    pub radiate_as: Vec<(usize, crate::cell::Cell)>,
    /// Sunlight and skylight on open level ground this tick, W/m²
    /// ([`crate::rad::daylight_w_m2`] of the sim's sky): what opens living
    /// leaves' stomata in the reaction (`chem::stomatal_um_s`). Derived:
    /// [`crate::sim::Sim::step`] writes it from its sky (which a checkpoint
    /// keeps) before the reaction, so it is not saved or hashed. Zero (dark)
    /// in a new world, for a caller running `chem::react` on its own.
    pub daylight_w_m2: i64,
    /// The cells a held flame touched this tick ([`crate::cell::Cell::held_flame`]),
    /// cleared at the tick's end: not saved or hashed.
    pub held_flames: Vec<(usize, usize, usize)>,
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    pub bx: usize,
    pub by: usize,
    pub bz: usize,
    pub subs: Vec<Substance>,
    /// The state at the start of the current phase, 512 cells per brick
    /// slot (see [`BrickIndex`]).
    pub cells: Vec<Cell>,
    /// Scratch for the phase being computed.
    pub next: Vec<Cell>,
    /// Per-brick edge crossings for the current tick.
    pub tallies: Vec<Tally>,
    pub seed: u64,
    pub tick: u64,
    /// The temperature of the surroundings beyond the box.
    pub ambient: Temperature,
    /// The air outside the box, at `ambient`.
    pub outside_air: Cell,
    /// Which brick is in which slot, and each slot's neighbours.
    pub index: BrickIndex,
    /// Which bricks are stepped (derived state, not part of the hash or a
    /// checkpoint: see [`crate::sleep`]).
    pub sleep: crate::sleep::Sleep,
    /// Bricks held on the coarse level ([`crate::levels`]): while
    /// `any_skip` is set, [`World::run_phase`] leaves them alone (their
    /// `next` holds their cells) and [`World::map_cells`] works out values
    /// only for bricks in `skip_needed` (stepped, or beside a stepped one).
    /// Off (the default) nothing is skipped.
    pub skip: Vec<bool>,
    pub skip_needed: Vec<bool>,
    /// Cells written through [`World::set`] and [`World::get_mut`] so far (a
    /// count, derived: not saved or hashed). [`crate::sim::Sim`] compares it
    /// with its count at the end of the last tick to tell an edit from
    /// outside the tick (a player's, a plant's) from the tick's own moves,
    /// and then traces the steady light afresh (`rad::STEADY_EVERY`).
    pub writes: u64,
    pub any_skip: bool,
    /// Sparse pool: of a skipped brick in `skip_needed`, the cells (bit per
    /// cell) within 2 of a stepped one, the only ones [`World::map_cells`]
    /// works out (no stepped cell reads further). Empty: every cell of a
    /// brick in `skip_needed`.
    pub needed_cells: Vec<[u64; 8]>,
    /// Sparse pool ([`crate::levels`], sparse mode): the coarse bricks that
    /// hold no 10 cm cells, by key, with their kept solids. Empty for a
    /// whole box (the default). Such a brick has no slot: [`World::get`]
    /// gives its kept solid (no gas), and phases see it as a closed face.
    pub kept: std::collections::BTreeMap<[i32; 3], Kept>,
    /// A generated world ([`crate::gen`]): a brick that isn't resident and
    /// has no entry in `kept` is the generator's, with the edit log on top
    /// (`kept` stays empty). None: a box built cell by cell.
    pub gen: Option<Box<GenSource>>,
    /// Edits to coarse bricks' solids being collected (see
    /// [`crate::sim::Sim::edit_kept`]): `None` outside such a call.
    pub kept_edits: Option<Box<KeptEdits>>,
    /// Whether the sim steps this world on two levels (`Sim::levels`).
    pub levelled: bool,
    /// The bricks (by slot) holding fat, where the reaction looks for it
    /// burning ([`crate::chem::beside`]). Derived: the sim lists them at the
    /// start of a tick.
    pub fat_bricks: Vec<usize>,
    /// The cells living bodies fill ([`Cell::filled`]), and maybe some that
    /// no longer are. Derived: never saved or hashed; `None` until it is asked
    /// for ([`World::filled`]), as in a world just loaded.
    pub(crate) filled_at: Option<Vec<[usize; 3]>>,
}

/// Changes to the solids of coarse bricks ([`crate::levels`]), collected
/// between ticks and written back together by
/// [`crate::levels::Levels::write_kept`].
#[derive(Clone, Debug, Default)]
pub struct KeptEdits {
    /// Changed cells of bricks that hold no 10 cm cells: by brick, then by
    /// place in the brick. Only what changed is held.
    pub away: rustc_hash::FxHashMap<[i32; 3], rustc_hash::FxHashMap<u16, Cell>>,
    /// Which resident bricks (by slot) are coarse.
    pub coarse: Vec<bool>,
    /// Slots of resident coarse bricks written to, each with its cells' air
    /// (gases and their heat) as it was before: it mustn't change.
    pub ghosts: std::collections::BTreeMap<usize, Vec<([Mass; crate::substance::GASES], Energy)>>,
}

/// Where a generated world's bricks come from when they aren't resident:
/// the generator and the edit log ([`crate::gen::Edits`]). A brick that
/// matches its generated content is not stored at all; an edited one is
/// stored as its edited cells, each the kept solid with the generated
/// cell's gas (so a cell whose kept solid is as generated is no edit).
/// The kept solids of the bricks read are cached (derived, never saved).
pub struct GenSource {
    pub gen: crate::gen::Generator,
    /// The generator's key of the box's brick (0, 0, 0).
    pub corner: [i32; 3],
    pub edits: crate::gen::Edits,
    /// The cache for the box's own bricks, one slot each (x fastest over
    /// `dims`): read with a plain load, so threads reading it never contend
    /// as they did on the lock. Empty when the box is unknown or too big.
    dense: Vec<std::sync::OnceLock<Box<Kept>>>,
    dims: [usize; 3],
    /// How many of `dense`'s slots are filled (so counting them is no scan).
    filled: std::sync::atomic::AtomicUsize,
    /// The cache for any other brick.
    cache: std::sync::RwLock<rustc_hash::FxHashMap<[i32; 3], Box<Kept>>>,
}

/// The most box bricks given a slot each (16 bytes a brick: 64 MB).
const DENSE_KEPT_MAX: usize = 4 << 20;

impl Clone for GenSource {
    fn clone(&self) -> GenSource { GenSource::new(self.gen.clone(), self.corner, self.edits.clone()).with_box(self.dims) }
}

impl GenSource {
    pub fn new(gen: crate::gen::Generator, corner: [i32; 3], edits: crate::gen::Edits) -> GenSource {
        GenSource { gen, corner, edits, dense: Vec::new(), dims: [0; 3], filled: Default::default(), cache: Default::default() }
    }

    /// The same, with a cache slot for each of a box of `bricks` bricks from
    /// box brick (0, 0, 0). (Only where the cache lives: what it holds is
    /// the same.)
    pub fn with_box(mut self, bricks: [usize; 3]) -> GenSource {
        let n = bricks[0].saturating_mul(bricks[1]).saturating_mul(bricks[2]);
        if n > 0 && n <= DENSE_KEPT_MAX {
            self.dims = bricks;
            self.dense = (0..n).map(|_| std::sync::OnceLock::new()).collect();
        }
        self
    }

    /// Box brick `k`'s slot in `dense`, if it has one.
    #[inline]
    fn dense_slot(&self, k: [i32; 3]) -> Option<usize> {
        let [x, y, z] = k;
        let d = self.dims;
        (x >= 0 && y >= 0 && z >= 0 && (x as usize) < d[0] && (y as usize) < d[1] && (z as usize) < d[2])
            .then(|| (z as usize * d[1] + y as usize) * d[0] + x as usize)
    }

    /// Box brick `k`'s kept solids, worked out afresh.
    fn kept_now(&self, k: [i32; 3]) -> Kept {
        match self.cells(k) {
            crate::gen::GenBrick::Uniform(c) => Kept::Uniform(kept_of(&c)),
            crate::gen::GenBrick::Cells(v) => Kept::of(&v[..]),
        }
    }

    /// The generator's key of box brick `k`.
    #[inline]
    pub fn gkey(&self, k: [i32; 3]) -> [i32; 3] { [k[0] + self.corner[0], k[1] + self.corner[1], k[2] + self.corner[2]] }

    /// Box brick `k` as generated, with its edits: whole cells (the gas
    /// as generated).
    pub fn cells(&self, k: [i32; 3]) -> crate::gen::GenBrick { self.edits.apply(&self.gen, self.gkey(k)) }

    /// Box brick `k`'s kept solids (generated, with its edits), cached.
    pub fn kept(&self, k: [i32; 3]) -> &Kept {
        if let Some(i) = self.dense_slot(k) {
            return self.dense[i].get_or_init(|| {
                self.filled.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                Box::new(self.kept_now(k))
            });
        }
        if let Some(b) = self.cache.read().expect("cache").get(&k) {
            // Safety: entries are boxed and only removed through `&mut self`,
            // so the box outlives this shared borrow.
            return unsafe { &*(b.as_ref() as *const Kept) };
        }
        let kept = self.kept_now(k);
        let mut m = self.cache.write().expect("cache");
        let b = m.entry(k).or_insert_with(|| Box::new(kept));
        unsafe { &*(b.as_ref() as *const Kept) }
    }

    /// Whether box brick `k` has an edit.
    pub fn edited(&self, k: [i32; 3]) -> bool { self.edits.has(self.gkey(k)) }

    /// Whether `cells`, box brick `k`'s (its 10 cm cells, or its kept
    /// solids), are shaped as generated: every cell of the same matter,
    /// with the same solids and bonds, as the generator made it. Heat and
    /// water may differ: they don't change what stands (bug 69).
    pub fn shaped_as_generated(&self, k: [i32; 3], cells: &BrickRef) -> bool {
        let g = self.gen.brick(self.gkey(k));
        (0..BRICK_CELLS).all(|l| { let (a, b) = (cells.cell(l), g.cell(l)); a.substance == b.substance && a.solid == b.solid && a.bonds == b.bonds })
    }

    /// Whether box brick `k`, which holds no 10 cm cells, is shaped as
    /// generated: no edit, or edits of heat and water only.
    pub fn kept_shaped_as_generated(&self, k: [i32; 3]) -> bool {
        !self.edited(k) || self.shaped_as_generated(k, &BrickRef::Kept(self.kept(k)))
    }

    /// Records box brick `k`'s cells as its kept solids (leaving the pool):
    /// only the cells whose kept solid differs from the generated one.
    pub fn record(&mut self, k: [i32; 3], cells: &[Cell]) {
        let gk = self.gkey(k);
        let g = self.gen.brick(gk);
        let kept = cells.iter().enumerate().map(|(l, c)| {
            let gc = g.cell(l);
            (l, Cell { gas: gc.gas, energy: gc.energy, flame: Energy::ZERO, ..kept_of(c) })
        });
        self.edits.record_cells(&self.gen, &g, gk, kept);
        self.forget(k);
    }

    /// Drops brick `k` from the cache (its edits changed).
    pub fn forget(&mut self, k: [i32; 3]) {
        if let Some(i) = self.dense_slot(k) { if self.dense[i].take().is_some() { *self.filled.get_mut() -= 1 } }
        self.cache.get_mut().expect("cache").remove(&k);
    }
    /// Drops the whole cache.
    pub fn forget_all(&mut self) {
        if *self.filled.get_mut() > 0 { for s in &mut self.dense { s.take(); } }
        *self.filled.get_mut() = 0;
        self.cache.get_mut().expect("cache").clear()
    }
    /// Bricks cached.
    pub fn cached(&self) -> usize { self.filled.load(std::sync::atomic::Ordering::Relaxed) + self.cache.read().expect("cache").len() }
    /// Bytes the cache holds (estimated).
    pub fn cache_bytes(&self) -> usize {
        self.dense.len() * std::mem::size_of::<std::sync::OnceLock<Box<Kept>>>()
            + self.dense.iter().filter_map(|s| s.get()).map(|k| k.bytes()).sum::<usize>()
            + self.cache.read().expect("cache").values().map(|k| k.bytes() + 48).sum::<usize>()
    }
}

/// Whether a cell holds an impossible amount: a negative mass or a
/// negative energy store, or more water (liquid and frozen) than its pores
/// (or the cell) can hold. The one test for grid cells ([`World::first_impossible`]) and the
/// cells of falling and sleeping pieces (`Bodies::first_impossible`).
pub fn impossible(c: &Cell, subs: &[Substance]) -> bool {
    unsound(c) || c.water.0 + c.ice.0 > c.water_capacity(subs).0
}

/// How far past 0 °C a store may be with water left unfrozen, or ice
/// unmelted, mK. The reaction holds each store at 0 °C while the latent
/// heat is paid ([`crate::chem::freeze_and_melt`]), and what comes after it
/// in the tick moves it on: so past this, and past [`PHASE_COLD`] or
/// [`PHASE_HOT`] µJ too, since one packet of light moves a drop of water by
/// kelvins.
pub const PHASE_MARGIN: i64 = 500;
/// The heat a cell may be short of 0 °C by, µJ, with liquid water in it:
/// four packets of heat radiation ([`crate::rad::QUANTUM`]) [U].
pub const PHASE_COLD: i64 = 6_000_000;
/// The heat beyond 0 °C a cell with ice in it may hold, µJ: what a face
/// turned to a big fire (200 kW/m²) takes in a tick, 100 J on 10 cm [U].
pub const PHASE_HOT: i64 = 200 * TICK.0 * crate::substance::FACE_MM2;

/// The heat beyond 0 °C the surface layer of a cell with ice in it may hold
/// beside something above boiling ([`World::by_heat`]), µJ: what a cell full of
/// steam at 100 °C (0.598 g a litre, IAPWS-95) gives as it settles there in one
/// tick, 1 350 J on 10 cm [U: that one cell's is the most]. Measured beside
/// burning moss: 195 J on brick, six ticks running on soil.
pub const PHASE_STEAM: i64 = 598 * crate::substance::CELL_VOLUME_ML * crate::substance::LATENT_HEAT_AT_BOILING.0;

/// Whether a cell holds liquid water well below 0 °C, or ice well above it:
/// a store (its surface layer or its core, all of a puddle) past 0 °C by more
/// than [`PHASE_MARGIN`] and more heat than a tick brings, with more
/// latent heat still to pay or give than that. The surface layer freezes and
/// melts only its own share of the water a tick, so it is judged by that,
/// and only where that share would have held it at 0 °C and most of the water is
/// in the wrong phase: where most has frozen (or melted) already, the
/// surface has used up its share and is given another by the core's each tick, and catches
/// up in a few (soil put down at −33 °C).
pub fn wrong_phase(c: &Cell, subs: &[Substance]) -> bool { wrong_phase_past(c, subs, PHASE_HOT) }

/// [`wrong_phase`], its surface layer with ice let hold `hot` µJ beyond 0 °C.
fn wrong_phase_past(c: &Cell, subs: &[Substance], hot: i64) -> bool {
    if c.water.0 <= 0 && c.ice.0 <= 0 { return false }
    let (cs, ct) = (c.skin_capacity(subs).0.max(0), c.solid_capacity(subs).0);
    let melt = crate::chem::MELT.0;
    for skin in [true, false] {
        let cap = if skin { cs } else { ct - cs };
        if cap <= 0 { continue }
        let t = if skin { c.surface_temperature(subs) } else { c.solid_temperature(subs) }.0;
        let (held, past, tick) = if t < melt { (c.water.0, melt - t, PHASE_COLD) } else { (c.ice.0, t - melt, if skin { hot } else { PHASE_HOT }) };
        if held <= 0 || past <= PHASE_MARGIN || skin && held * 2 < c.water.0 + c.ice.0 { continue }
        let share = if skin { mul_div(held, cs, ct) as i64 } else { held };
        let (heat, latent) = (mul_div(cap, past, 1_000_000), wide_mul(share, crate::substance::LATENT_HEAT_FUSION.0));
        if heat > tick as i128 && latent > if skin { heat } else { tick as i128 } { return true }
    }
    false
}

/// [`impossible`] but for more water than the cell has room for: what a
/// checkpoint may not hold. The engine allows a cell more water than its
/// pores hold (a `Put` of a solid with more moisture than its pores take,
/// or a solid put where water was), and no phase drains it: it lasts until
/// evaporation takes it down (iron with any moisture, stone above 3.8 ‰,
/// until they dry), and a checkpoint taken meanwhile holds it as it is.
pub fn unsound(c: &Cell) -> bool {
    c.gas.iter().any(|m| m.0 < 0) || c.solid.iter().any(|m| m.0 < 0) || c.water.0 < 0 || c.ice.0 < 0
        || c.energy.0 < 0 || c.solid_energy.0 < 0 || c.skin.0 < 0 || c.nuclear.0 < 0
        // Gas colder than absolute zero: less energy than its vapour's
        // latent heat (the gas's energy holds both).
        || c.energy < c.latent()
}

/// Whether a cell's gas store holds heat with no gas to hold it: nothing
/// can take it out again (no gas, no temperature, no flow), and it is left
/// behind when matter comes in (WO31 bug 118). Not in [`impossible`]: a
/// save made before the check may hold a little, and still opens.
pub fn stranded(c: &Cell) -> bool { c.energy.0 != 0 && c.gas.iter().all(|m| m.0 == 0) }

/// The most a cell read from outside (a checkpoint or a save) may hold of
/// any one mass but its water, µg: 100 kg, some thirteen times a cell of
/// iron. (Queued `Gas` commands are held to it too.)
pub const MAX_CELL_MASS: i64 = 100_000_000_000;
/// The most water, liquid and frozen, a cell read from outside may hold, µg: 2^39 (550 kg).
/// A `Put` of a dense solid takes its moisture as a u16 per mille of the
/// solid's mass, whatever its pores hold, and the water stays until it
/// evaporates ([`unsound`]): iron, the heaviest solid (7.87 kg a cell), at
/// 65 535 ‰ holds 516 kg. (An airy cell's water is held to its pores,
/// `Cell::solid_of`: at most 1 kg.)
///
/// A safety bound, not a physical one: the largest product a step makes
/// from a cell's masses is its solid's heat capacity times a share per
/// mille (`Cell::skin_given`: its surface layer, at most 1 000 ‰). The
/// largest heat capacity a cell may have is water's 4 186 J/kg K a µg,
/// with each of its solid's three parts at [`MAX_CELL_MASS`] at the
/// largest specific heat any crate's substance has (fv-rot's flesh and fat,
/// 2 000 J/kg K; char 1 000): some 2.3·10^15 + 5·10^14 nJ/K, times 1 000
/// 2.8·10^18, under a third of an i64. The margin lets a cell hold more
/// for a tick while water is squeezed together (the product passes an i64
/// only past some 2 080 kg).
/// (Bugs 101 and 102: at 2^50 that product overflowed.)
pub const MAX_CELL_WATER: i64 = 1 << 39;
/// The most of the gas's energy store, µJ: 2^56 (72 GJ, some forty times
/// what 100 kg of wood gives burning). (Queued `Heat` commands are held to
/// it too.)
pub const MAX_CELL_ENERGY: i64 = 1 << 56;
/// The most of the solid's stores (its core and its surface layer), µJ,
/// which hold its water's heat too: 2^61 (2.3·10^18), a thousand times
/// what [`MAX_CELL_WATER`] of water holds at 1 000 K. A cell's three stores together stay within
/// an i64.
pub const MAX_SOLID_ENERGY: i64 = 1 << 61;
/// The most nuclear energy a cell read from outside may hold, µJ: 2^62
/// (a cell of rock holds some 5·10^17; it only ever decays).
pub const MAX_CELL_NUCLEAR: i64 = 1 << 62;
/// The hottest air a checkpoint may say it has, mK: 100 000 K (its
/// ambient, a temperature a command puts, a coarse cell's).
pub const MAX_CELL_T: i64 = 100_000_000;

/// The hottest any of a cell's stores read from outside may be, mK: 2^48
/// (2.8·10^11 K). Not a physical bound: a store with almost no capacity
/// left reads millions of kelvin in a run (a skin burnt to its last µg of
/// char, some 500 nJ/K, holding 50 J reads 10^8 K). What overflows is the
/// heat flow across a face, conductance × ΔT / 1 000 in an i64
/// (`phys::heat`, `units`' `Conductance × TempDelta`): with a conductance
/// within 2^24 µW/K (iron's half-cell is 10^7, open water's film 1.2·10^7)
/// that holds while ΔT is within 2^49, and a temperature within this bound
/// keeps every difference of two within it. The temperature itself (energy
/// × 10^6 / capacity, `units`' `Energy / HeatCapacity`) fits an i64 far
/// beyond it.
pub const MAX_STORE_T: i64 = 1 << 48;

/// The hottest a store holding water may be, mK, and still be read without
/// the check that it stays within [`MAX_STORE_T`] once dry
/// ([`out_of_bounds`]): 1 000 K, below the some 1 350 K (L₀ / (c_w − c_v))
/// above which boiling leaves the rest of the store hotter.
pub const DRIES_HOTTER: i64 = 1_000_000;

/// Why a cell of substance `id` can't be loaded with only `known`
/// substances in the table: a save holds only a substance's number, so
/// another crate's must be passed in (`checkpoint::import_with`).
pub fn unknown_substance(id: u8, known: usize) -> String {
    format!("this save holds substance {id}, and only {known} are known: pass the other crates' substances to `import_with`")
}

/// Every bond a cell may have: it holds them in the low three bits of a byte, and a save says with
/// the top one that ice follows (`checkpoint::ICE_FOLLOWS`).
pub const ALL_BONDS: u8 = crate::cell::BOND_X | crate::cell::BOND_Y | crate::cell::BOND_Z;

/// Why a cell read from outside is beyond what the simulation's checked
/// arithmetic is sure to handle (a mass past [`MAX_CELL_MASS`] (its water
/// [`MAX_CELL_WATER`]), an energy store past [`MAX_CELL_ENERGY`] (the
/// solid's [`MAX_SOLID_ENERGY`], the nuclear [`MAX_CELL_NUCLEAR`]), or
/// either below zero; a store hotter than [`MAX_STORE_T`], or holding
/// more than rounding leaves in a store with no capacity; a substance
/// this build doesn't have), if it is: what a checkpoint or save is held
/// to. Every cell a simulation makes is within it.
pub fn out_of_bounds(c: &Cell, subs: &[Substance]) -> Option<String> {
    if c.substance as usize >= subs.len() { return Some(unknown_substance(c.substance, subs.len())) }
    if c.bonds > ALL_BONDS { return Some("a cell bonded in a way there isn't".into()) }
    if c.solid.iter().chain(c.gas.iter()).any(|m| m.0 < 0 || m.0 > MAX_CELL_MASS) || ![c.water.0, c.ice.0].iter().all(|m| (0..=MAX_CELL_WATER).contains(m)) || c.water.0 + c.ice.0 > MAX_CELL_WATER { return Some("a cell's mass out of bounds".into()) }
    // (What a front caught with goes with it: `chem` sets both and clears both.)
    if c.caught > 0 && c.front == 0 { return Some("a cell holding what its front caught with, with no front".into()) }
    if !(0..=MAX_CELL_ENERGY).contains(&c.energy.0) || [c.solid_energy, c.skin].iter().any(|e| !(0..=MAX_SOLID_ENERGY).contains(&e.0)) || !(0..=MAX_CELL_NUCLEAR).contains(&c.nuclear.0) { return Some("a cell's energy out of bounds".into()) }
    // Each store's temperature (as `Cell::gas_temperature`,
    // `solid_temperature` and `surface_temperature` work it out) within
    // [`MAX_STORE_T`]. A store with no capacity (an air cell's surface
    // layer, a cell's gas with no gas) is held as if it had the least a
    // store can have, 1 nJ/K: it may keep what rounding leaves it (up to
    // 281 J), but no more, so the first µg that gives it a capacity (dew on
    // an air cell) can't take it past the bound. (Capacities and the latent
    // heat can't overflow with masses so bounded.)
    let hot = |e: i64, cap: i64| e as i128 * 1_000_000 > MAX_STORE_T as i128 * cap.max(1) as i128;
    if hot(c.energy.0 - c.latent().0, c.gas_capacity().0) || hot(c.solid_energy.0, c.core_capacity(subs).0) || hot(c.skin.0, c.skin_capacity(subs).0) { return Some("a cell's temperature out of bounds".into()) }
    // And once its water has gone. Water leaving a store takes away its
    // own heat capacity, c_w (4 186 J/kg K) a kg, but from a store its
    // heat at most as vapour, c_v·T + L₀ (1 870 J/kg K and 3 121 kJ/kg):
    // less than the c_w·T it held above L₀ / (c_w − c_v), some 1 350 K;
    // and evaporating from a puddle takes it from the air, none from the
    // water's own store. So a drying store's temperature can rise without
    // bound as its last water goes: a 600 g puddle holding 72 GJ read,
    // then overflowed its temperature as it boiled away in its first step,
    // and one holding 2.3 PJ (900 000 K) the heat flow beside it. Held so:
    // its heat over what it can hold dry, down to a last µg of water, is a
    // temperature an i64 holds (energy × 10^6 / capacity, `units`'
    // `Energy / HeatCapacity`); and above [`DRIES_HOTTER`], where boiling
    // heats it, within [`MAX_STORE_T`] too, as the heat flow needs. (A
    // store with no capacity left reads another's temperature.) A real
    // store is far within both: water alone at 100 °C holds some 1.6 MJ a
    // litre, a 38 GJ store would be needed to overflow, and no store holding
    // water lasts long above its boiling point.
    let mut dry = *c;
    // (Its ice melts to water first.)
    dry.water = Mass((c.water.0 + c.ice.0).min(1));
    dry.ice = Mass(0);
    let past = |e: i64, cap: i64, most: i64| cap > 0 && e as i128 * 1_000_000 > most as i128 * cap as i128;
    let drying = |e: i64, now: i64, cap: i64| past(e, cap, i64::MAX) || c.water.0 + c.ice.0 > 0 && past(e, now, DRIES_HOTTER) && past(e, cap, MAX_STORE_T);
    if drying(c.solid_energy.0, c.core_capacity(subs).0, dry.core_capacity(subs).0) || drying(c.skin.0, c.skin_capacity(subs).0, dry.skin_capacity(subs).0) { return Some("a cell's temperature out of bounds once its water is gone".into()) }
    None
}

impl World {
    /// The first cell holding an impossible amount (a negative mass or a
    /// negative energy store, gas with less energy than its vapour's latent
    /// heat (below 0 K), or more water than its pores, or the cell, can
    /// hold), or liquid water well below 0 °C or ice well above it
    /// ([`wrong_phase`]), if any. The books can balance with energy in the wrong
    /// place; this catches the worst of that.
    pub fn first_impossible(&self) -> Option<(usize, usize, usize)> {
        let subs = &self.subs;
        self.first_where_at(|c| impossible(c, subs) || wrong_phase(c, subs), |at, c| impossible(c, subs) || self.wrong_phase_at(at, c))
    }

    /// Whether `c`, lying at `at`, holds water or ice in the wrong phase
    /// ([`wrong_phase`]), by what is round it: its surface layer may be warmer
    /// for a tick beside something above boiling ([`PHASE_STEAM`]).
    pub fn wrong_phase_at(&self, at: [usize; 3], c: &Cell) -> bool {
        wrong_phase(c, &self.subs) && (wrong_phase_past(c, &self.subs, PHASE_STEAM) || !self.by_heat(at))
    }

    /// Whether anything in the cell at `at`, or in one it shares a face with,
    /// is above boiling: its air, or its solid's surface.
    pub fn by_heat(&self, at: [usize; 3]) -> bool {
        let hot = |p: [i64; 3]| self.inside(p[0], p[1], p[2]) && {
            let c = self.get(p[0] as usize, p[1] as usize, p[2] as usize);
            c.gas_temperature() > crate::chem::BOIL || c.surface_temperature(&self.subs) > crate::chem::BOIL
        };
        let p = at.map(|v| v as i64);
        hot(p) || (0..3).any(|a| [-1, 1].iter().any(|d| { let mut q = p; q[a] += d; hot(q) }))
    }

    /// The first cell, resident or kept, that is `bad`, if any.
    pub fn first_where(&self, bad: impl Fn(&Cell) -> bool) -> Option<(usize, usize, usize)> { self.first_where_at(bad, |_, _| true) }

    /// The first that is `bad` and, asked only of those, `so` where it is.
    fn first_where_at(&self, bad: impl Fn(&Cell) -> bool, so: impl Fn([usize; 3], &Cell) -> bool) -> Option<(usize, usize, usize)> {
        let at = |o: (usize, usize, usize), l: usize| { let p = World::local_xyz(l); [o.0 + p.0, o.1 + p.1, o.2 + p.2] };
        for (i, c) in self.cells.iter().enumerate() {
            if !bad(c) { continue }
            let p = at(self.brick_origin(i / BRICK_CELLS), i % BRICK_CELLS);
            if so(p, c) { return Some((p[0], p[1], p[2])) }
        }
        for (k, kept) in &self.kept {
            for l in 0..BRICK_CELLS {
                let c = kept.cell(l);
                if !bad(c) { continue }
                let p = at((k[0] as usize * B, k[1] as usize * B, k[2] as usize * B), l);
                if so(p, c) { return Some((p[0], p[1], p[2])) }
            }
        }
        None
    }

    /// An empty box of fresh air. Sizes are rounded up to whole bricks.
    pub fn new(nx: usize, ny: usize, nz: usize, seed: u64, ambient: Temperature) -> World {
        let (bx, by, bz) = (nx.div_ceil(B), ny.div_ceil(B), nz.div_ceil(B));
        let subs = table();
        let outside_air = Cell::air(ambient, &subs);
        let index = BrickIndex::dense(bx, by, bz);
        let n = index.len() * BRICK_CELLS;
        let sleep = crate::sleep::Sleep::new(index.len());
        World {
            nx: bx * B, ny: by * B, nz: bz * B, bx, by, bz, subs,
            cells: vec![outside_air; n], next: vec![outside_air; n], tallies: vec![Tally::default(); index.len()],
            seed, tick: 0, ambient, outside_air, sleep,
            skip: vec![false; index.len()], skip_needed: vec![true; index.len()], any_skip: false, writes: 0, index,
            kept: Default::default(), needed_cells: Vec::new(), gen: None, kept_edits: None, levelled: false, fat_bricks: Vec::new(), body_loads: Default::default(), body_loads_was: Default::default(), lying: Default::default(), lying_touch: Default::default(), lying_key: Default::default(), radiate_as: Vec::new(), daylight_w_m2: 0, held_flames: Vec::new(), filled_at: None,
        }
    }

    /// A box with no resident brick yet (a sparse pool, to be filled with
    /// [`World::repool`] and kept solids).
    pub fn new_pool(nx: usize, ny: usize, nz: usize, seed: u64, ambient: Temperature) -> World {
        let (bx, by, bz) = (nx.div_ceil(B), ny.div_ceil(B), nz.div_ceil(B));
        let subs = table();
        let outside_air = Cell::air(ambient, &subs);
        let index = BrickIndex::build_in(core::iter::empty(), [bx, by, bz]);
        World {
            nx: bx * B, ny: by * B, nz: bz * B, bx, by, bz, subs, cells: Vec::new(), next: Vec::new(), tallies: Vec::new(),
            seed, tick: 0, ambient, outside_air, sleep: crate::sleep::Sleep::new(0),
            skip: Vec::new(), skip_needed: Vec::new(), any_skip: false, writes: 0, index, kept: Default::default(), needed_cells: Vec::new(), gen: None, kept_edits: None, levelled: false, fat_bricks: Vec::new(), body_loads: Default::default(), body_loads_was: Default::default(), lying: Default::default(), lying_touch: Default::default(), lying_key: Default::default(), radiate_as: Vec::new(), daylight_w_m2: 0, held_flames: Vec::new(), filled_at: None,
        }
    }

    /// Rebuilds the brick index from its keys, in key order (the regrid
    /// step a changed set of bricks needs). The dense box's set never
    /// changes, so its slots, and so its cells, stay where they are.
    pub fn rebuild_index(&mut self) {
        if !self.kept.is_empty() || !self.index.full {
            let index = BrickIndex::build_in(self.index.keys.iter().copied(), [self.bx, self.by, self.bz]);
            assert_eq!(index.keys, self.index.keys, "a rebuilt index keeps every brick in its slot");
            self.index = index;
            return;
        }
        let index = BrickIndex::build(self.index.keys.iter().copied());
        assert_eq!(index.keys, self.index.keys, "a rebuilt index keeps every brick in its slot");
        self.index = index;
    }

    pub fn bricks(&self) -> usize { self.index.len() }

    /// [`World::reference`] for cell `c` at height `z`, as the generator's
    /// background climate holds it ([`crate::gen::Generator::quiet`]): in a
    /// generated world, ground and open water are at the ground temperature,
    /// and moist ground's pores hold air saturated with vapour at it; open
    /// air is at the lapse rate's temperature with the climate's humidity.
    /// A box: the ambient and fresh air for every cell.
    #[inline]
    pub fn reference_cell(&self, c: &Cell, z: usize) -> (Temperature, i64) {
        let Some(g) = &self.gen else { return self.reference(z) };
        if !(c.open_water() || !c.permeable(&self.subs)) { return self.reference(z) }
        let t = g.gen.params().climate.ground;
        let air = g.gen.air_gas(crate::substance::CELL_VOLUME_ML);
        let vap = crate::substance::Gas::Vapour as usize;
        let mut m: i64 = air.iter().map(|m| m.0).sum();
        if (c.water.0 > 0 || c.ice.0 > 0) && !c.open_water() {
            m += crate::tables::tables().saturated_at(t).saturating_mul(crate::substance::CELL_VOLUME_ML) / 1_000 - air[vap].0;
        }
        (t, m)
    }

    /// The air a cell at height `z` (box cells) is measured against: its
    /// temperature and the gas mass of a cell's volume of it, µg. The
    /// ambient and fresh air in a box; in a generated world the background
    /// climate at that height (the lapse rate, the climate's humidity), so
    /// still background air holds no overpressure and no buoyancy.
    #[inline]
    pub fn reference(&self, z: usize) -> (Temperature, i64) {
        match &self.gen {
            None => (self.ambient, crate::substance::FRESH_AIR.iter().map(|m| m.0).sum()),
            Some(g) => (g.gen.background(g.corner[2] as i64 * B as i64 + z as i64), g.gen.air_gas(crate::substance::CELL_VOLUME_ML).iter().map(|m| m.0).sum()),
        }
    }

    /// The sparse pool's regrid: the bricks in `keys` become the resident
    /// ones, in key order. A brick resident before keeps its cells; a new
    /// one gets `fill(key)`'s 512 cells. Every per-slot array is rebuilt
    /// (all awake, nothing skipped: the caller sets the skips).
    pub fn repool(&mut self, keys: Vec<[i32; 3]>, mut fill: impl FnMut(&World, [i32; 3]) -> Vec<Cell>) {
        let index = BrickIndex::build_in(keys, [self.bx, self.by, self.bz]);
        // (The old next-cell buffer goes first and the new one is made only
        // once the old cells have gone: two copies of the pool at most, not
        // four. `next` equals `cells` after a repool either way.)
        self.next = Vec::new();
        let mut cells = Vec::with_capacity(index.len() * BRICK_CELLS);
        for k in &index.keys {
            match self.index.slot(*k) {
                Some(s) => cells.extend_from_slice(&self.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS]),
                None => { let v = fill(self, *k); assert_eq!(v.len(), BRICK_CELLS); cells.extend_from_slice(&v) }
            }
        }
        let n = index.len();
        self.cells = cells;
        self.next = self.cells.clone();
        self.tallies = vec![Tally::default(); n];
        self.skip = vec![false; n];
        self.skip_needed = vec![true; n];
        self.needed_cells = Vec::new();
        self.any_skip = false;
        let enabled = self.sleep.enabled;
        self.sleep = crate::sleep::Sleep::new(n);
        self.sleep.enabled = enabled;
        self.index = index;
        self.wake_all();
    }

    /// Start of a step: drop the body loads no cell can carry (see
    /// [`World::body_loads`]; `coarse(cell)`: in a coarse brick of the
    /// levels), and wake the bricks of loads that are on or ended since
    /// last tick.
    pub(crate) fn begin_body_loads(&mut self, coarse: Option<&dyn Fn([usize; 3]) -> bool>) {
        if self.body_loads.is_empty() && self.body_loads_was.is_empty() { return }
        let (nx, ny, nz) = (self.nx, self.ny, self.nz);
        let resident = |w: &World, p: &[usize; 3]| p[0] < nx && p[1] < ny && p[2] < nz && w.try_idx(p[0], p[1], p[2]).is_some();
        debug_assert!(self.body_loads.keys().all(|p| resident(self, p)), "a body load outside the box's resident cells");
        let keep: std::collections::BTreeMap<[usize; 3], i64> = core::mem::take(&mut self.body_loads).into_iter()
            .filter(|(p, f)| *f > 0 && resident(self, p) && !coarse.is_some_and(|c| c(*p))).collect();
        self.body_loads = keep;
        let mut wake: Vec<usize> = self.body_loads.keys().copied()
            .chain(self.body_loads_was.keys().filter(|p| !self.body_loads.contains_key(*p)).copied())
            .filter_map(|p| if resident(self, &p) { self.try_idx(p[0], p[1], p[2]) } else { None })
            .map(|i| i / BRICK_CELLS).collect();
        wake.sort_unstable();
        wake.dedup();
        for b in wake { self.sleep.wake(b) }
    }

    /// End of a step's structure and falling pieces: the loads are spent.
    /// Clears the held-flame marks of this tick's commands (see
    /// [`crate::cell::Cell::held_flame`]), wherever the cells now are, so none
    /// outlives its tick, even in a cell the reaction didn't visit.
    pub(crate) fn clear_held_flames(&mut self) {
        for (x, y, z) in std::mem::take(&mut self.held_flames) {
            if let Some(i) = self.try_idx(x, y, z) { self.cells[i].held_flame = false }
        }
    }
    pub(crate) fn end_body_loads(&mut self) {
        if self.body_loads.is_empty() && self.body_loads_was.is_empty() { return }
        self.body_loads_was = core::mem::take(&mut self.body_loads);
    }

    /// The cell index of (x, y, z) if its brick is resident.
    #[inline]
    pub fn try_idx(&self, x: usize, y: usize, z: usize) -> Option<usize> {
        let s = self.index.slot_from_corner(x / B, y / B, z / B);
        (s != NO_SLOT).then(|| s as usize * BRICK_CELLS + ((z % B) * B + y % B) * B + x % B)
    }

    /// The kept solid of (x, y, z) in a brick that isn't resident (outside
    /// air if there is no record: never, in a consistent world).
    #[cold]
    fn kept_at(&self, x: usize, y: usize, z: usize) -> &Cell {
        let key = [(x / B) as i32, (y / B) as i32, (z / B) as i32];
        let l = ((z % B) * B + y % B) * B + x % B;
        if let Some(c) = self.kept_edits.as_ref().and_then(|e| e.away.get(&key)).and_then(|b| b.get(&(l as u16))) { return c }
        match self.kept.get(&key) {
            Some(k) => k.cell(l),
            None => match &self.gen { Some(g) => g.kept(key).cell(l), None => &self.outside_air },
        }
    }

    /// Cell (x, y, z)'s index as a full box of this size holds it (bricks in
    /// key order): what [`World::idx`] gives in a full box, whether or not
    /// this world holds the cell. Seeds per-cell random streams, so a world
    /// holding only some of its bricks draws as the full box would.
    #[inline]
    pub fn dense_index(&self, x: usize, y: usize, z: usize) -> usize {
        ((z / B * self.by + y / B) * self.bx + x / B) * BRICK_CELLS + ((z % B) * B + y % B) * B + x % B
    }

    /// Cells and bricks in the full box (held or not).
    pub fn dense_cells(&self) -> usize { self.dense_bricks() * BRICK_CELLS }
    pub fn dense_bricks(&self) -> usize { self.bx * self.by * self.bz }

    /// Held cell `i`'s [`World::dense_index`] (itself in a full box). Held
    /// bricks are in key order, as the full box's are, so this keeps order.
    #[inline]
    pub fn dense_of(&self, i: usize) -> usize {
        if self.index.full { return i }
        let (ox, oy, oz) = self.brick_origin(i / BRICK_CELLS);
        let (lx, ly, lz) = World::local_xyz(i % BRICK_CELLS);
        self.dense_index(ox + lx, oy + ly, oz + lz)
    }

    /// Held brick `b`'s place in the full box (itself in a full box).
    #[inline]
    pub fn dense_brick_of(&self, b: usize) -> usize { if self.index.full { b } else { self.dense_of(b * BRICK_CELLS) / BRICK_CELLS } }

    /// The held cell at dense index `d`, if its brick is held (itself in a full box).
    #[inline]
    pub fn held_of(&self, d: usize) -> Option<usize> {
        if self.index.full { return Some(d) }
        let (db, l) = (d / BRICK_CELLS, d % BRICK_CELLS);
        let (bx, by, bz) = (db % self.bx, db / self.bx % self.by, db / (self.bx * self.by));
        let (lx, ly, lz) = World::local_xyz(l);
        self.try_idx(bx * B + lx, by * B + ly, bz * B + lz)
    }

    #[inline]
    pub fn idx(&self, x: usize, y: usize, z: usize) -> usize {
        // The box starts at brick (0, 0, 0), the lookup grid's corner.
        let s = self.index.slot_from_corner(x / B, y / B, z / B) as usize;
        s * BRICK_CELLS + ((z % B) * B + y % B) * B + x % B
    }

    /// The coordinates of a brick's first cell.
    #[inline]
    pub fn brick_origin(&self, b: usize) -> (usize, usize, usize) {
        let k = self.index.keys[b];
        (k[0] as usize * B, k[1] as usize * B, k[2] as usize * B)
    }

    #[inline]
    pub fn local_xyz(l: usize) -> (usize, usize, usize) { (l % B, l / B % B, l / (B * B)) }

    pub fn inside(&self, x: i64, y: i64, z: i64) -> bool {
        x >= 0 && y >= 0 && z >= 0 && (x as usize) < self.nx && (y as usize) < self.ny && (z as usize) < self.nz
    }

    /// Brick (bx, by, bz)'s cells, looked up once for reading many of them
    /// ([`BrickRef::cell`] gives what [`World::get`] would, cell by cell).
    pub fn brick_ref(&self, bx: usize, by: usize, bz: usize) -> BrickRef<'_> {
        let s = self.index.slot_from_corner(bx, by, bz);
        if s != NO_SLOT { return BrickRef::Cells(&self.cells[s as usize * BRICK_CELLS..(s as usize + 1) * BRICK_CELLS]) }
        let key = [bx as i32, by as i32, bz as i32];
        match self.kept.get(&key) {
            Some(k) => BrickRef::Kept(k),
            None => match &self.gen { Some(g) => BrickRef::Kept(g.kept(key)), None => BrickRef::Air(&self.outside_air) },
        }
    }

    /// The cell at (x, y, z): for a brick of a sparse pool that isn't
    /// resident, its kept solid (with no gas: the gas is on the coarse level).
    pub fn get(&self, x: usize, y: usize, z: usize) -> &Cell {
        match self.try_idx(x, y, z) { Some(i) => &self.cells[i], None => self.kept_at(x, y, z) }
    }
    /// A cell to change. The change wakes its brick and the bricks around it
    /// at the start of the next phase that steps (see [`crate::sleep`]).
    pub fn get_mut(&mut self, x: usize, y: usize, z: usize) -> &mut Cell { let i = self.idx(x, y, z); self.wrote(i / BRICK_CELLS); &mut self.cells[i] }
    pub fn set(&mut self, x: usize, y: usize, z: usize, c: Cell) {
        let Some(i) = self.try_idx(x, y, z) else { return self.set_away(x, y, z, c) };
        self.wrote(i / BRICK_CELLS);
        // (How much of it a body fills is the place's, not the matter's: a
        // cell moved here from another place brings none along, and what is
        // written afresh has none till the bodies are next looked at.)
        let filled = c.filled.min(self.cells[i].filled);
        self.cells[i] = Cell { filled, ..c }
    }

    /// Says that a living body fills `sixteenths` of resident cell `at` (at
    /// most [`crate::cell::FILLED_MOST`]; 0: nobody does). It moves no air:
    /// whoever calls it does. The one way a cell comes to be filled.
    pub fn fill(&mut self, at: [usize; 3], sixteenths: u8) {
        let i = self.idx(at[0], at[1], at[2]);
        // (As it was, if nobody has asked yet: they would find it.)
        if self.filled_at.is_none() { self.filled(); }
        let new = self.cells[i].filled == 0 && sixteenths > 0;
        self.cells[i].filled = sixteenths.min(crate::cell::FILLED_MOST);
        // (A brick held coarse isn't stepped: its scratch stays the same.)
        if self.levelled { self.next[i].filled = self.cells[i].filled }
        self.sleep.touch(i / BRICK_CELLS);
        if new { if let Some(v) = self.filled_at.as_mut() { v.push(at) } }
    }

    /// The cells living bodies fill and how much of each, in order. The first
    /// time in a world it looks at every resident cell, then only at those
    /// it knows of.
    pub fn filled(&mut self) -> Vec<([usize; 3], u8)> {
        let mut known = self.filled_at.take().unwrap_or_else(|| {
            (0..self.cells.len()).filter(|&i| self.cells[i].filled > 0).map(|i| {
                let (o, l) = (self.brick_origin(i / BRICK_CELLS), World::local_xyz(i % BRICK_CELLS));
                [o.0 + l.0, o.1 + l.1, o.2 + l.2]
            }).collect()
        });
        // (In order but for those filled since the last time, at its end.)
        known.sort();
        known.dedup();
        let mut out = Vec::with_capacity(known.len());
        known.retain(|c| {
            let n = self.try_idx(c[0], c[1], c[2]).map_or(0, |i| self.cells[i].filled);
            if n > 0 { out.push((*c, n)) }
            n > 0
        });
        self.filled_at = Some(known);
        out
    }

    /// Which cells are filled is to be looked for afresh.
    pub(crate) fn forget_filled(&mut self) { self.filled_at = None }

    /// Whether it is known that no body fills any cell.
    pub fn none_filled(&self) -> bool { self.filled_at.as_ref().is_some_and(|v| v.is_empty()) }

    /// Resident brick `b` is going coarse: nobody fills a cell of it any more
    /// (what the levels note of its room is without them).
    pub(crate) fn unfill_brick(&mut self, b: usize) {
        for c in self.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS].iter_mut().chain(&mut self.next[b * BRICK_CELLS..(b + 1) * BRICK_CELLS]) { c.filled = 0 }
    }
    /// A cell of the resident brick in slot `b` is changing.
    #[inline]
    fn wrote(&mut self, b: usize) {
        if let Some(e) = self.kept_edits.as_mut() { if e.coarse[b] { let cells = &self.cells; e.ghosts.entry(b).or_insert_with(|| cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS].iter().map(|c| (c.gas, c.energy)).collect()); } }
        self.sleep.touch(b);
        self.writes += 1;
    }

    /// Changes a cell of a brick that holds no 10 cm cells: only its solid
    /// (its gas is on the coarse level), and only inside
    /// [`crate::sim::Sim::edit_kept`].
    #[cold]
    fn set_away(&mut self, x: usize, y: usize, z: usize, c: Cell) {
        let e = self.kept_edits.as_mut().expect("a cell of a brick that isn't resident is only changed inside Sim::edit_kept");
        // Gas dropped here would be mass the caller had booked, lost.
        assert!(kept_of(&c) == c, "a brick that isn't resident keeps no gas: {c:?}");
        let l = ((z % B) * B + y % B) * B + x % B;
        e.away.entry([(x / B) as i32, (y / B) as i32, (z / B) as i32]).or_default().insert(l as u16, c);
        self.writes += 1;
    }

    /// Whether the cell's brick is stepped at 10 cm: resident, and not held
    /// on the coarse level. A world doesn't know which of its bricks are
    /// coarse outside [`crate::sim::Sim::edit_kept`], so with levels on it
    /// can only be asked there.
    #[inline]
    pub fn at_10cm(&self, x: usize, y: usize, z: usize) -> bool {
        self.try_idx(x, y, z).is_some_and(|i| match &self.kept_edits {
            Some(e) => !e.coarse[i / BRICK_CELLS],
            None => { assert!(!self.levelled, "which bricks are coarse is only known inside Sim::edit_kept"); true }
        })
    }

    /// The neighbour of (x, y, z) one step along `axis` (0, 1, 2) in direction
    /// `dir` (−1 or +1): a cell inside the box, or what stands just outside it.
    ///
    /// Outside the top, and outside a side next to open air (or grass or
    /// leaves), is fresh air at the ambient temperature. Outside the floor,
    /// and outside a side next to solid matter, is a mirror of the edge cell,
    /// so nothing flows there: the ground continues unchanged beyond the box.
    #[inline]
    pub fn neighbour(&self, x: usize, y: usize, z: usize, axis: usize, dir: i64) -> Neighbour<'_> {
        let mut p = [x as i64, y as i64, z as i64];
        p[axis] += dir;
        if self.inside(p[0], p[1], p[2]) {
            // A brick of a sparse pool that isn't resident: nothing crosses
            // (only the far faces of the ghost ring, whose values no
            // refined cell reads, look there).
            return match self.try_idx(p[0] as usize, p[1] as usize, p[2] as usize) { Some(i) => Neighbour::Inside(&self.cells[i]), None => Neighbour::Mirror };
        }
        let edge = &self.cells[self.idx(x, y, z)];
        let floor = axis == 2 && dir < 0;
        let top = axis == 2 && dir > 0;
        if top || (!floor && edge.permeable(&self.subs)) { return Neighbour::Outside(&self.outside_air) }
        Neighbour::Mirror
    }

    /// Every brick's index, in order.
    pub fn brick_ids(&self) -> core::ops::Range<usize> { 0..self.bricks() }

    /// `f(x, y, z, i)` for every cell `i` at (x, y, z), collected in cell
    /// index order. Built on worker threads with the `parallel` feature (the
    /// vector is filled in place, with no serial pass to clear it first).
    ///
    /// Cells of a sleeping brick with no awake brick beside it get
    /// `T::default()` instead: no stepped brick reads that far (see
    /// [`crate::sleep`]), so skipping them changes nothing.
    pub fn map_cells<T: Send + Default>(&self, f: impl Fn(usize, usize, usize, usize) -> T + Sync) -> Vec<T> {
        let at = |i: usize| {
            let (ox, oy, oz) = self.brick_origin(i / BRICK_CELLS);
            let (lx, ly, lz) = World::local_xyz(i % BRICK_CELLS);
            f(ox + lx, oy + ly, oz + lz, i)
        };
        let s = &self.sleep;
        let (lv, needed, cells) = (self.any_skip, &self.skip_needed, &self.needed_cells);
        let some = |i: usize| {
            let b = i / BRICK_CELLS;
            let l = i % BRICK_CELLS;
            if s.active[b] && (!lv || (needed[b] && (cells.is_empty() || cells[b][l / 64] >> (l % 64) & 1 == 1))) { at(i) } else { T::default() }
        };
        let every = s.all_active && !lv;
        #[cfg(feature = "parallel")]
        {
            use rayon::prelude::*;
            if THREADS.load(core::sync::atomic::Ordering::Relaxed) != 1 {
                let all = (0..self.cells.len()).into_par_iter().with_min_len(BRICK_CELLS);
                return if every { all.map(at).collect() } else { all.map(some).collect() };
            }
        }
        if every { (0..self.cells.len()).map(at).collect() } else { (0..self.cells.len()).map(some).collect() }
    }

    /// [`World::map_cells`] into `out` (one for each cell, every one
    /// written, as `map_cells` would give them): for a phase that borrows
    /// memory another holds between ticks ([`crate::transport::Buf`]).
    pub fn map_cells_into<T: Send + Default>(&self, out: &mut [core::mem::MaybeUninit<T>], f: impl Fn(usize, usize, usize, usize) -> T + Sync) {
        assert_eq!(out.len(), self.cells.len());
        let at = |i: usize| {
            let (ox, oy, oz) = self.brick_origin(i / BRICK_CELLS);
            let (lx, ly, lz) = World::local_xyz(i % BRICK_CELLS);
            f(ox + lx, oy + ly, oz + lz, i)
        };
        let s = &self.sleep;
        let (lv, needed, cells) = (self.any_skip, &self.skip_needed, &self.needed_cells);
        let some = |i: usize| {
            let b = i / BRICK_CELLS;
            let l = i % BRICK_CELLS;
            if s.active[b] && (!lv || (needed[b] && (cells.is_empty() || cells[b][l / 64] >> (l % 64) & 1 == 1))) { at(i) } else { T::default() }
        };
        let every = s.all_active && !lv;
        #[cfg(feature = "parallel")]
        {
            use rayon::prelude::*;
            if THREADS.load(core::sync::atomic::Ordering::Relaxed) != 1 {
                let all = out.par_iter_mut().enumerate().with_min_len(BRICK_CELLS);
                if every { all.for_each(|(i, o)| { o.write(at(i)); }) } else { all.for_each(|(i, o)| { o.write(some(i)); }) }
                return;
            }
        }
        if every { for (i, o) in out.iter_mut().enumerate() { o.write(at(i)); } } else { for (i, o) in out.iter_mut().enumerate() { o.write(some(i)); } }
    }

    /// Run a phase: `f(world, brick, out)` fills one brick of `next` (and its
    /// tally) from `cells`. Then `next` becomes the state. Bricks may run on
    /// any thread in any order; the result is the same.
    ///
    /// A sleeping brick is not run: its `next` already holds its cells (see
    /// [`crate::sleep`]), and the phase would leave them as they are. For a
    /// watched brick, the cells the phase changed are noted.
    pub fn run_phase<F>(&mut self, f: F)
    where
        F: Fn(&World, usize, &mut [Cell], &mut Tally) + Sync,
    {
        let mut next = core::mem::take(&mut self.next);
        let mut tallies = core::mem::take(&mut self.tallies);
        let mut changed = core::mem::take(&mut self.sleep.changed);
        {
            let world: &World = self;
            let s = &world.sleep;
            let g = |b: usize, out: &mut [Cell], t: &mut Tally, ch: &mut [u64; 8]| {
                if !s.all_awake && !s.awake[b] { return }
                if world.any_skip && world.skip[b] { return }
                f(world, b, out, t);
                if s.any_watched && s.watched[b] { crate::sleep::note_changes(&world.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS], out, ch) }
            };
            #[cfg(feature = "parallel")]
            let done = {
                use rayon::prelude::*;
                if THREADS.load(core::sync::atomic::Ordering::Relaxed) != 1 {
                    next.par_chunks_mut(BRICK_CELLS).zip(tallies.par_iter_mut()).zip(changed.par_iter_mut()).enumerate().for_each(|(b, ((out, t), ch))| g(b, out, t, ch));
                    true
                } else { false }
            };
            #[cfg(not(feature = "parallel"))]
            let done = false;
            if !done {
                for (b, ((out, t), ch)) in next.chunks_mut(BRICK_CELLS).zip(tallies.iter_mut()).zip(changed.iter_mut()).enumerate() { g(b, out, t, ch) }
            }
        }
        core::mem::swap(&mut self.cells, &mut next);
        self.next = next;
        self.tallies = tallies;
        self.sleep.changed = changed;
    }

    /// A hash of the whole state, for comparing peers and runs: each brick's
    /// hash (see [`World::brick_hash`]), chained in brick order. A brick's
    /// hash depends only on its own cells, so any thread, peer or GPU can
    /// work them out in parallel, and a mismatch says which brick differs.
    pub fn hash(&self) -> u64 {
        let mut h = crate::rng::Hasher::new(self.seed ^ self.tick);
        for b in self.brick_ids() { h.u64(self.brick_hash(b)) }
        // A sparse pool: which bricks are resident, and the kept solids of the rest.
        if !self.index.full {
            for k in &self.index.keys { h.u64(key_bits(*k)) }
            for (k, kept) in &self.kept { h.u64(key_bits(*k)); h.u64(kept.hash()) }
            if let Some(g) = &self.gen { h.u64(g.edits.hash()) }
        }
        h.finish()
    }

    /// One brick's hash: its cells in order, from a seed of its index.
    pub fn brick_hash(&self, b: usize) -> u64 {
        let mut h = crate::rng::Hasher::new(b as u64);
        for c in &self.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS] { h.cell(c) }
        h.finish()
    }
}

fn key_bits(k: [i32; 3]) -> u64 { (k[0] as u32 as u64) ^ ((k[1] as u32 as u64) << 21) ^ ((k[2] as u32 as u64) << 42) }

pub enum Neighbour<'a> {
    Inside(&'a Cell),
    Outside(&'a Cell),
    Mirror,
}

/// Runs `f` once per brick, on worker threads when the `parallel` feature is
/// on. Each call gets only its own brick's slice of `next` and its own tally.
pub fn run_bricks<F>(next: &mut [Cell], tallies: &mut [Tally], f: F)
where
    F: Fn(usize, &mut [Cell], &mut Tally) + Sync,
{
    #[cfg(feature = "parallel")]
    {
        use rayon::prelude::*;
        if THREADS.load(core::sync::atomic::Ordering::Relaxed) != 1 {
            next.par_chunks_mut(BRICK_CELLS).zip(tallies.par_iter_mut()).enumerate().for_each(|(b, (out, t))| f(b, out, t));
            return;
        }
    }
    for (b, (out, t)) in next.chunks_mut(BRICK_CELLS).zip(tallies.iter_mut()).enumerate() { f(b, out, t) }
}

/// 1 forces single-threaded running (for comparing against threads); anything
/// else uses the thread pool.
pub static THREADS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// Whether phases may use the thread pool now: the `parallel` feature is on
/// and [`THREADS`] isn't 1.
#[inline]
pub fn parallel() -> bool { cfg!(feature = "parallel") && THREADS.load(core::sync::atomic::Ordering::Relaxed) != 1 }
