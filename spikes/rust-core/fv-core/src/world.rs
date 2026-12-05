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
        let mut index = BrickIndex { keys, neighbours: Vec::new(), lo, dims, lookup: vec![NO_SLOT; dims[0] * dims[1] * dims[2]], full: false };
        for s in 0..index.keys.len() {
            let at = index.grid(index.keys[s]).expect("a key lies in its own bounds");
            index.lookup[at] = s as u32;
        }
        index.full = index.keys.len() == index.lookup.len();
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
        let s = self.lookup[self.grid(k)?];
        (s != NO_SLOT).then_some(s as usize)
    }

    /// The slot holding the brick at brick coordinates (x, y, z) counted from
    /// the grid's corner (unchecked beyond the lookup's own bounds; [`NO_SLOT`]
    /// if there is none). The hot path for a box from the origin.
    #[inline]
    pub fn slot_from_corner(&self, x: usize, y: usize, z: usize) -> u32 {
        let at = (z * self.dims[1] + y) * self.dims[0] + x;
        // A full box's slots are in key order, which is its own order.
        if self.full { return at as u32 }
        self.lookup[at]
    }
}

#[derive(Clone)]
pub struct World {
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
    pub any_skip: bool,
}

impl World {
    /// The first cell holding an impossible amount (a negative mass or a
    /// negative energy store), if any. The books can balance with energy in
    /// the wrong place; this catches the worst of that.
    pub fn first_impossible(&self) -> Option<(usize, usize, usize)> {
        let i = self.cells.iter().position(|c| {
            c.gas.iter().any(|m| m.0 < 0) || c.solid.iter().any(|m| m.0 < 0) || c.water.0 < 0
                || c.energy.0 < 0 || c.solid_energy.0 < 0 || c.skin.0 < 0 || c.nuclear.0 < 0
        })?;
        let b = i / crate::world::BRICK_CELLS;
        let (ox, oy, oz) = self.brick_origin(b);
        let (lx, ly, lz) = World::local_xyz(i % crate::world::BRICK_CELLS);
        Some((ox + lx, oy + ly, oz + lz))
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
            skip: vec![false; index.len()], skip_needed: vec![true; index.len()], any_skip: false, index,
        }
    }

    /// Rebuilds the brick index from its keys, in key order (the regrid
    /// step a changed set of bricks needs). The dense box's set never
    /// changes, so its slots, and so its cells, stay where they are.
    pub fn rebuild_index(&mut self) {
        let index = BrickIndex::build(self.index.keys.iter().copied());
        assert_eq!(index.keys, self.index.keys, "a rebuilt index keeps every brick in its slot");
        self.index = index;
    }

    pub fn bricks(&self) -> usize { self.index.len() }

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

    pub fn get(&self, x: usize, y: usize, z: usize) -> &Cell { &self.cells[self.idx(x, y, z)] }
    /// A cell to change. The change wakes its brick and the bricks around it
    /// at the start of the next phase that steps (see [`crate::sleep`]).
    pub fn get_mut(&mut self, x: usize, y: usize, z: usize) -> &mut Cell { let i = self.idx(x, y, z); self.sleep.touch(i / BRICK_CELLS); &mut self.cells[i] }
    pub fn set(&mut self, x: usize, y: usize, z: usize, c: Cell) { let i = self.idx(x, y, z); self.sleep.touch(i / BRICK_CELLS); self.cells[i] = c }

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
            return Neighbour::Inside(&self.cells[self.idx(p[0] as usize, p[1] as usize, p[2] as usize)]);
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
        let (lv, needed) = (self.any_skip, &self.skip_needed);
        let some = |i: usize| { let b = i / BRICK_CELLS; if s.active[b] && (!lv || needed[b]) { at(i) } else { T::default() } };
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
        h.finish()
    }

    /// One brick's hash: its cells in order, from a seed of its index.
    pub fn brick_hash(&self, b: usize) -> u64 {
        let mut h = crate::rng::Hasher::new(b as u64);
        for c in &self.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS] { h.cell(c) }
        h.finish()
    }
}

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
