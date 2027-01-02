//! The nursery: grow one tree on its own in a small flat soil box, keep what
//! it became ([`Grown`]: its tissue cells, root organic and graph, relative to
//! its base), and transplant it into another world
//! ([`crate::flora::Flora::transplant`]) without growing that world for years.
//!
//! - [`grow`] is deterministic: the same species, years and seed give the
//!   same [`Grown`], byte for byte ([`Grown::encode`]), so callers can cache
//!   it on disk.
//! - A transplant is a command edit: every gram and joule it brings in is
//!   booked as command input (`Books::commands`, `Books::commands_mass`), as
//!   the exact difference of the touched cells' totals, so the books stay
//!   exact by construction.

use crate::book::{set_temps, temps_of, tissue_parts};
use crate::flora::Flora;
use crate::grass;
use crate::species::SPECIES;
use crate::tree::Tree;
use fv_core::cell::*;
use fv_core::ledger::Totals;
use fv_core::rad::Sky;
use fv_core::rng::hash;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::{celsius, Energy, Mass};
use fv_core::world::World;
use std::collections::{BTreeMap, HashSet};

/// The day of year the nursery plants on (spring, as the tree tests do).
pub const PLANT_DOY: u32 = 100;
/// The day of year a grown tree is lifted (midsummer: leaves out).
pub const LIFT_DOY: u32 = 200;
/// Day of year a bare tree is lifted ([`grow_bare`]): 1 March, leaves down
/// and buds shut.
pub const BARE_LIFT_DOY: u32 = 60;
/// Soil top of the nursery box (stone 0–1, soil 2–5).
const SOIL_TOP: usize = 5;

/// Summary figures of a grown tree, read in the nursery when it was lifted.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct GrownStats {
    /// Height of its highest tissue cell above the soil top, cells.
    pub height_cells: u32,
    /// Stem diameter at 1.3 m (13 cells), mm.
    pub dbh_mm: u32,
    /// Wood (WOOD and KINDLING) and leaf dry mass in its cells, µg.
    pub wood: i64,
    pub leaves: i64,
    /// Its explicit root and reserve mass, µg.
    pub roots: i64,
    pub reserve: i64,
}

/// A tree grown in the nursery, ready to transplant.
#[derive(Clone, Debug)]
pub struct Grown {
    pub species: u8,
    /// Whole years grown (from spring planting, lifted at midsummer
    /// [`LIFT_DOY`] of year `years`, so `years` + ~0.3 seasons old).
    pub years: u32,
    pub seed: u64,
    /// Day of year it was lifted.
    pub doy: u32,
    /// Its record, as in the nursery (its base is re-anchored on transplant).
    pub tree: Tree,
    /// Every tissue cell it holds (WOOD, KINDLING, LEAVES), relative to its
    /// base (the top soil cell under the stem), with the cell's contents.
    pub cells: Vec<([i16; 3], Cell)>,
    /// Its roots and reserves: (dx, dy, depth below the column's top soil
    /// cell, dry µg of WOOD's composition), summing to `roots + reserve`.
    pub roots: Vec<(i16, i16, u8, i64)>,
    pub stats: GrownStats,
}

/// Whole organic matter (volatile + char) of a cell as dry tissue of WOOD's
/// composition, µg (as the tree code reads its root cells).
fn organic_dry(w: &World, p: [usize; 3]) -> i64 {
    let c = w.get(p[0], p[1], p[2]);
    let comp = w.subs[WOOD as usize].composition;
    (c.solid[VOLATILE].0 + c.solid[CHAR].0).max(0) * 1_000 / (comp[VOLATILE] + comp[CHAR]).max(1)
}

/// The coordinates of world index `i`.
fn pos(w: &World, i: usize) -> (usize, usize, usize) {
    let (ox, oy, oz) = w.brick_origin(i / fv_core::world::BRICK_CELLS);
    let (lx, ly, lz) = World::local_xyz(i % fv_core::world::BRICK_CELLS);
    (ox + lx, oy + ly, oz + lz)
}

/// The nursery box for `years` of growth: width and height in cells.
pub fn box_size(years: u32) -> (usize, usize) {
    let n = if years <= 6 { 32 } else if years <= 12 { 48 } else { 64 };
    // Up to 15 m above the soil, less for a young tree.
    let h = (16 + 7 * years as usize).min(150);
    (n, SOIL_TOP + 1 + h + 4)
}

/// The flat nursery world: 2 cells of stone, 4 of moist soil, air above.
fn nursery_world(n: usize, nz: usize, seed: u64) -> Sim {
    let mut w = World::new(n, n, nz, seed, celsius(12));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1_000, 2, celsius(12), &subs);
    let soil = Cell::solid_of(SOIL, 1_000, 150, celsius(12), &subs);
    for y in 0..w.ny { for x in 0..w.nx {
        for z in 0..2 { w.set(x, y, z, stone) }
        for z in 2..=SOIL_TOP { w.set(x, y, z, soil) }
    }}
    Sim::new(w, Sky::afternoon())
}

/// A flora seed whose first tree (id 0 at (c, c)) escapes background
/// mortality for `years` + 1 new years (the draw is a hash of the tree's
/// seed; see `tree::new_year`). Starvation can still kill it.
fn spared(seed: u64, species: u8, c: usize, years: u32) -> u64 {
    let max_age = SPECIES[species as usize].max_age.max(1) as u64;
    (0u64..).map(|k| if k == 0 { seed } else { hash(seed, k, 0x5afe, 0) }).find(|&fs| {
        let ts = hash(fs, 0, c as u64, c as u64);
        (1..=years as u64 + 1).all(|y| hash(ts, 0, y, 0xdead) % 1_000_000 >= 4_600_000 / max_age)
    }).unwrap()
}

/// Grows a tree of `species` for `years` on its own in a flat soil box
/// (planted in spring, lifted at midsummer of its last year) and keeps
/// what it became. Deterministic in its arguments.
pub fn grow(species: u8, years: u32, seed: u64) -> Grown { grow_until(species, years, seed, LIFT_DOY) }

/// As [`grow`], lifted bare on [`BARE_LIFT_DOY`] of the winter after: for a
/// world that starts between then and leaf-out. A deciduous tree lifted in
/// leaf has already leafed out that year, so placed in March it would keep
/// its old leaves until autumn; a bare one comes into leaf in spring.
pub fn grow_bare(species: u8, years: u32, seed: u64) -> Grown { grow_until(species, years, seed, 365 + BARE_LIFT_DOY) }

/// Grows a tree and lifts it on day `lift_day` counted from 1 January of
/// year `years` (past 365: in the year after).
fn grow_until(species: u8, years: u32, seed: u64, lift_day: u32) -> Grown {
    assert!((species as usize) < SPECIES.len(), "no species {species}");
    let (n, nz) = box_size(years);
    let mut sim = nursery_world(n, nz, seed);
    let c = n / 2;
    let mut flora = Flora::new(&sim, spared(seed, species, c, years + (lift_day > 365) as u32), PLANT_DOY);
    flora.tree_light_every = 30;
    let before: Vec<Cell> = sim.world.cells.clone();
    flora.plant_tree(&mut sim, c, c, species).expect("the nursery has room");
    flora.grow_days(&mut sim, years * 365 + (lift_day - PLANT_DOY));
    sim.sync();
    lift(&sim, &flora, &before, species, years, seed)
}

/// Reads the nursery's tree 0 out of its world.
fn lift(sim: &Sim, flora: &Flora, before: &[Cell], species: u8, years: u32, seed: u64) -> Grown {
    let w = &sim.world;
    let t = &flora.trees[0];
    let b = [t.base[0] as i64, t.base[1] as i64, t.base[2] as i64];
    let mut idx = t.claimed_cells(w);
    idx.sort_unstable();
    let mut cells = Vec::new();
    for i in idx {
        let cell = w.cells[i];
        if !matches!(cell.substance, WOOD | KINDLING | LEAVES) || cell.solid_mass().0 <= 0 { continue }
        let (x, y, z) = pos(w, i);
        let rel = [x as i64 - b[0], y as i64 - b[1], z as i64 - b[2]];
        cells.push(([rel[0] as i16, rel[1] as i16, rel[2] as i16], cell));
    }
    // Roots and reserves: the tree's explicit figures, spread over its root
    // cells in proportion to the organic matter it added to each.
    let rc = t.root_cells(w, &flora.columns, &flora.col_at);
    let added: Vec<i64> = rc.iter().map(|p| {
        let old = before[w.idx(p[0], p[1], p[2])];
        let comp = w.subs[WOOD as usize].composition;
        let was = (old.solid[VOLATILE].0 + old.solid[CHAR].0).max(0) * 1_000 / (comp[VOLATILE] + comp[CHAR]).max(1);
        (organic_dry(w, *p) - was).max(0)
    }).collect();
    let total = t.roots + t.reserve;
    let sum: i128 = added.iter().map(|&a| a as i128).sum();
    let mut share: Vec<i64> = if sum > 0 {
        added.iter().map(|&a| (total as i128 * a as i128 / sum) as i64).collect()
    } else {
        let k = rc.len().max(1) as i64;
        rc.iter().map(|_| total / k).collect()
    };
    let rest = total - share.iter().sum::<i64>();
    if let Some(f) = share.first_mut() { *f += rest }
    let roots = rc.iter().zip(share).map(|(p, m)| {
        let top = flora.columns[flora.col_at[p[1] * w.nx + p[0]] as usize].top as usize;
        ((p[0] as i64 - b[0]) as i16, (p[1] as i64 - b[1]) as i16, (top - p[2]) as u8, m)
    }).collect();
    let stats = GrownStats {
        height_cells: t.height_cells(w) as u32, dbh_mm: t.stem_diameter_mm(w, 13) as u32,
        wood: t.wood_mass(w), leaves: t.leaf_mass(w), roots: t.roots, reserve: t.reserve,
    };
    Grown { species, years, seed, doy: flora.doy(), tree: t.clone(), cells, roots, stats }
}

const MAGIC: &[u8; 4] = b"FVG1";
/// The same, of a tree with ice in a cell: such a cell has [`ICE_FOLLOWS`]
/// set in its bonds' byte and its ice straight after its water (as
/// `fv_core::checkpoint` writes one). A tree without ice is as it always was.
const MAGIC_ICE: &[u8; 4] = b"FVGI";
const ICE_FOLLOWS: u8 = 1 << 7;

fn put_cell(o: &mut Vec<u8>, c: &Cell) {
    let icy = c.ice.0 != 0;
    o.extend_from_slice(&[c.substance, c.bonds | if icy { ICE_FOLLOWS } else { 0 }, c.marks()]);
    o.extend_from_slice(&c.front.to_le_bytes());
    for m in c.solid { o.extend_from_slice(&m.0.to_le_bytes()) }
    o.extend_from_slice(&c.water.0.to_le_bytes());
    if icy { o.extend_from_slice(&c.ice.0.to_le_bytes()) }
    for m in c.gas { o.extend_from_slice(&m.0.to_le_bytes()) }
    for e in [c.energy, c.solid_energy, c.skin, c.nuclear] { o.extend_from_slice(&e.0.to_le_bytes()) }
}

/// The bytes, where it is in them, and whether cells may hold ice (FVGI).
struct Rd<'a>(&'a [u8], usize, bool);
impl Rd<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> { let s = self.0.get(self.1..self.1 + n)?; self.1 += n; Some(s) }
    fn u8(&mut self) -> Option<u8> { Some(self.take(1)?[0]) }
    fn u16(&mut self) -> Option<u16> { Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?)) }
    fn i16(&mut self) -> Option<i16> { Some(i16::from_le_bytes(self.take(2)?.try_into().ok()?)) }
    fn u32(&mut self) -> Option<u32> { Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?)) }
    fn i64(&mut self) -> Option<i64> { Some(i64::from_le_bytes(self.take(8)?.try_into().ok()?)) }
    fn u64(&mut self) -> Option<u64> { Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?)) }
    fn cell(&mut self) -> Option<Cell> {
        let (substance, bonds, marks) = (self.u8()?, self.u8()?, self.u8()?);
        let icy = self.2 && bonds & ICE_FOLLOWS != 0;
        let bonds = if icy { bonds & !ICE_FOLLOWS } else { bonds };
        let mut c = Cell { substance, bonds, front: self.u16()?, ..Cell::default() };
        c.set_marks(marks);
        for m in c.solid.iter_mut() { *m = Mass(self.i64()?) }
        c.water = Mass(self.i64()?);
        if icy { c.ice = Mass(self.i64()?) }
        for m in c.gas.iter_mut() { *m = Mass(self.i64()?) }
        c.energy = Energy(self.i64()?);
        c.solid_energy = Energy(self.i64()?);
        c.skin = Energy(self.i64()?);
        c.nuclear = Energy(self.i64()?);
        Some(c)
    }
}

impl Grown {
    /// A deterministic byte encoding (for a cache on disk).
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Vec::new();
        o.extend_from_slice(if self.cells.iter().any(|(_, c)| c.ice.0 != 0) { MAGIC_ICE } else { MAGIC });
        o.push(self.species);
        o.extend_from_slice(&self.years.to_le_bytes());
        o.extend_from_slice(&self.seed.to_le_bytes());
        o.extend_from_slice(&self.doy.to_le_bytes());
        let s = &self.stats;
        o.extend_from_slice(&s.height_cells.to_le_bytes());
        o.extend_from_slice(&s.dbh_mm.to_le_bytes());
        for v in [s.wood, s.leaves, s.roots, s.reserve] { o.extend_from_slice(&v.to_le_bytes()) }
        let mut t = Vec::new();
        self.tree.encode(&mut t);
        o.extend_from_slice(&(t.len() as u32).to_le_bytes());
        o.extend_from_slice(&t);
        o.extend_from_slice(&(self.cells.len() as u32).to_le_bytes());
        for (r, c) in &self.cells {
            for v in r { o.extend_from_slice(&v.to_le_bytes()) }
            put_cell(&mut o, c);
        }
        o.extend_from_slice(&(self.roots.len() as u32).to_le_bytes());
        for &(dx, dy, d, m) in &self.roots {
            o.extend_from_slice(&dx.to_le_bytes());
            o.extend_from_slice(&dy.to_le_bytes());
            o.push(d);
            o.extend_from_slice(&m.to_le_bytes());
        }
        o
    }

    /// [`Grown::decode`], saying why a file can't be read.
    pub fn decode_why(b: &[u8]) -> Result<Grown, Unreadable> {
        if b.len() < 4 || (&b[..4] != MAGIC && &b[..4] != MAGIC_ICE) { return Err(Unreadable::NotATree) }
        // The tree's version is its record's first byte, after the head.
        match b.get(TREE_AT) {
            Some(&v) if v > crate::tree::FORMAT => return Err(Unreadable::Newer(v)),
            Some(&v) if v < crate::tree::FORMAT_OLDEST => return Err(Unreadable::Older(v)),
            _ => {}
        }
        Grown::decode(b).ok_or(Unreadable::Damaged)
    }

    /// Reads a tree written by [`Grown::encode`] (None if it can't:
    /// [`Grown::decode_why`] says why).
    pub fn decode(b: &[u8]) -> Option<Grown> {
        let mut r = Rd(b, 0, false);
        let ice = match r.take(4)? { m if m == MAGIC => false, m if m == MAGIC_ICE => true, _ => return None };
        r.2 = ice;
        let species = r.u8()?;
        if species as usize >= SPECIES.len() { return None }
        let years = r.u32()?;
        let seed = r.u64()?;
        let doy = r.u32()?;
        let stats = GrownStats { height_cells: r.u32()?, dbh_mm: r.u32()?, wood: r.i64()?, leaves: r.i64()?, roots: r.i64()?, reserve: r.i64()? };
        let tl = r.u32()? as usize;
        let (tree, used) = Tree::decode(r.take(tl)?)?;
        if used != tl { return None }
        let n = r.u32()? as usize;
        let mut cells = Vec::with_capacity(n.min(1 << 20));
        for _ in 0..n { let rel = [r.i16()?, r.i16()?, r.i16()?]; cells.push((rel, r.cell()?)) }
        let n = r.u32()? as usize;
        let mut roots = Vec::with_capacity(n.min(1 << 20));
        for _ in 0..n { roots.push((r.i16()?, r.i16()?, r.u8()?, r.i64()?)) }
        if r.1 != b.len() { return None }
        Some(Grown { species, years, seed, doy, tree, cells, roots, stats })
    }
}

/// Where a saved tree's record starts: magic, species, years, seed, day of
/// year, six figures and the record's length ([`Grown::encode`]).
const TREE_AT: usize = 4 + 1 + 4 + 8 + 4 + (4 + 4 + 4 * 8) + 4;

/// Why a saved tree can't be read ([`Grown::decode_why`]).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Unreadable {
    /// Not a saved tree at all.
    NotATree,
    /// Saved by a newer build than this one (its tree version).
    Newer(u8),
    /// Saved by a build too old for this one.
    Older(u8),
    /// The right version, but cut short or changed.
    Damaged,
}
impl std::fmt::Display for Unreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (from, to) = (crate::tree::FORMAT_OLDEST, crate::tree::FORMAT);
        match self {
            Unreadable::NotATree => write!(f, "not a saved tree"),
            Unreadable::Newer(v) => write!(f, "saved by a newer build (tree version {v}; this build reads {from} to {to}): build with newer fv-plants"),
            Unreadable::Older(v) => write!(f, "saved by an older build (tree version {v}; this build reads {from} to {to}): grow it again"),
            Unreadable::Damaged => write!(f, "damaged: the file is cut short or changed"),
        }
    }
}

/// Why a transplant was refused (see [`Flora::transplant_why`]).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// No soil column at (x, y), or too little soil under it.
    NoSoil,
    /// A tissue cell would fall outside the world.
    Outside,
    /// A tissue cell's place holds something other than air or loose
    /// grass or leaf litter (or another living tree's tissue).
    Blocked,
    /// A root cell's place isn't soil.
    NoRootSoil,
    /// The edit would leave a cell impossible (water over its pores).
    Impossible,
    /// A falling or sleeping piece is in the way (`Sim::place` refused).
    PieceThere,
    /// Its ground is held at 40 cm (a generated valley's) and the engine is
    /// inside a coarse step: ask again after the next tick.
    Later,
}

impl Flora {
    /// Puts a tree grown in the nursery on the soil column at (x, y) (see
    /// [`Flora::transplant_why`]). Returns its id, or None if refused.
    pub fn transplant(&mut self, sim: &mut Sim, g: &Grown, x: usize, y: usize) -> Option<u32> {
        self.transplant_why(sim, g, x, y).ok()
    }

    /// [`Flora::transplant`], saying why a refusal was made.
    ///
    /// Its tissue cells go where they stood relative to its base, each at the
    /// temperature of the air it replaces and holding that air's gas (scaled
    /// to its pores); loose grass or leaf litter there goes into the soil of
    /// its column (its water too, up to the soil's room; the rest is
    /// removed). Its roots and reserves go into the matching soil cells as
    /// organic matter of WOOD's composition (the volatile and char parts: its
    /// mineral was the soil's own), at their temperature. Everything that
    /// came in (or went) is booked as command input, so the books stay
    /// exact. Its record is re-anchored, given a fresh id and the flora's
    /// day; its light is measured afresh at its next step.
    pub fn transplant_why(&mut self, sim: &mut Sim, g: &Grown, x: usize, y: usize) -> Result<u32, Refusal> {
        sim.sync();
        let subs = sim.world.subs.clone();
        let (nx, ny) = (sim.world.nx, sim.world.ny);
        if x >= nx || y >= ny { return Err(Refusal::NoSoil) }
        let col_of = |cols: &[grass::Column], col_at: &[u32], x: i64, y: i64| -> Option<grass::Column> {
            if x < 0 || y < 0 || x as usize >= nx || y as usize >= ny { return None }
            let k = col_at[y as usize * nx + x as usize];
            if k == u32::MAX { None } else { Some(cols[k as usize]) }
        };
        let col = col_of(&self.columns, &self.col_at, x as i64, y as i64).ok_or(Refusal::NoSoil)?;
        if col.soil < 2 { return Err(Refusal::NoSoil) }
        let base = col.soil_at(0);
        let b = [base[0] as i64, base[1] as i64, base[2] as i64];

        // Its ground at 10 cm (on a generated valley, see `crate::ground`).
        if sim.levels.is_some() {
            let mut keys = std::collections::BTreeSet::new();
            let r = crate::ground::GROW_ROOM;
            for (rel, _) in &g.cells {
                let p: [i64; 3] = core::array::from_fn(|k| b[k] + rel[k] as i64);
                if !sim.world.inside(p[0], p[1], p[2]) { return Err(Refusal::Outside) }
                crate::ground::bricks(&sim.world, p.map(|v| v - r), p.map(|v| v + r), &mut keys);
            }
            let mut there = g.tree.clone();
            there.base = [base[0] as u16, base[1] as u16, base[2] as u16];
            keys.extend(there.ground(&sim.world, &self.columns, &self.col_at));
            if crate::ground::hold(sim, &keys) == crate::ground::Ground::Later { return Err(Refusal::Later) }
        }

        // Cells living trees hold.
        let mut owned = HashSet::new();
        for t in self.trees.iter().filter(|t| t.alive) { owned.extend(t.claimed_cells(&sim.world)) }

        // The new state of every touched cell, by world index.
        let mut new: BTreeMap<usize, Cell> = BTreeMap::new();
        let mut soil_cells: Vec<usize> = Vec::new();
        let mut displaced_cols: Vec<usize> = Vec::new();
        let mut tissue: Vec<(usize, Cell)> = Vec::with_capacity(g.cells.len());
        for (rel, cell) in &g.cells {
            let p = [b[0] + rel[0] as i64, b[1] + rel[1] as i64, b[2] + rel[2] as i64];
            if !sim.world.inside(p[0], p[1], p[2]) { return Err(Refusal::Outside) }
            let p = [p[0] as usize, p[1] as usize, p[2] as usize];
            let i = sim.world.idx(p[0], p[1], p[2]);
            let mut here = sim.world.cells[i];
            let t = temps_of(&here, &subs, sim.world.ambient).gas;
            crate::book::thaw(&mut here);
            let air = here.substance == NONE && here.solid_mass().0 == 0 && here.water.0 == 0 && here.ice.0 == 0;
            if !air {
                // Loose grass or leaf litter on the ground of its column.
                if !matches!(here.substance, GRASS | LEAVES) || owned.contains(&i) { return Err(Refusal::Blocked) }
                let Some(c2) = col_of(&self.columns, &self.col_at, p[0] as i64, p[1] as i64) else { return Err(Refusal::Blocked) };
                if c2.grass_at() != p || c2.soil == 0 { return Err(Refusal::Blocked) }
                let s = c2.soil_at(0);
                let si = sim.world.idx(s[0], s[1], s[2]);
                let soil = new.entry(si).or_insert(sim.world.cells[si]);
                for k in 0..3 { soil.solid[k].0 += here.solid[k].0 }
                let room = (soil.water_capacity(&subs).0 - soil.water.0 - soil.ice.0).max(0);
                soil.water.0 += here.water.0.min(room);
                if !soil_cells.contains(&si) { soil_cells.push(si) }
                displaced_cols.push(self.col_at[p[1] * nx + p[0]] as usize);
            }
            // The tissue, at the temperature of what it replaces, with that
            // cell's gas scaled to its own pores.
            let mut c = *cell;
            let old_vol = here.gas_volume_ml(&subs).max(1);
            let vol = c.gas_volume_ml(&subs).max(0);
            for k in 0..GASES { c.gas[k] = Mass((here.gas[k].0 as i128 * vol as i128 / old_vol as i128) as i64) }
            c.lit = false;
            c.front = 0;
            c.caught = 0;
            c.flame = Energy(0);
            c.set_temperature(t, &subs);
            tissue.push((i, c));
        }

        // Roots and reserves into the soil, where they sat in the nursery.
        let mut tree = g.tree.clone();
        tree.base = [base[0] as u16, base[1] as u16, base[2] as u16];
        let mut want: Vec<[usize; 3]> = Vec::with_capacity(g.roots.len());
        for &(dx, dy, d, m) in &g.roots {
            let Some(c2) = col_of(&self.columns, &self.col_at, b[0] + dx as i64, b[1] + dy as i64) else { return Err(Refusal::NoRootSoil) };
            if d as usize >= c2.soil as usize { return Err(Refusal::NoRootSoil) }
            let p = c2.soil_at(d as usize);
            want.push(p);
            let si = sim.world.idx(p[0], p[1], p[2]);
            let soil = new.entry(si).or_insert(sim.world.cells[si]);
            if soil.substance != SOIL { return Err(Refusal::NoRootSoil) }
            let parts = tissue_parts(&subs, WOOD, m);
            soil.solid[VOLATILE].0 += parts[VOLATILE];
            soil.solid[CHAR].0 += parts[CHAR];
            if !soil_cells.contains(&si) { soil_cells.push(si) }
        }
        // The re-anchored record must find the same root cells.
        let mut have = tree.root_cells(&sim.world, &self.columns, &self.col_at);
        let mut w2 = want.clone();
        have.sort_unstable();
        w2.sort_unstable();
        if have != w2 { return Err(Refusal::NoRootSoil) }
        // Soil cells stay at their temperatures with what they now hold.
        for &si in &soil_cells {
            let t = temps_of(&sim.world.cells[si], &subs, sim.world.ambient);
            let c = new.get_mut(&si).unwrap();
            crate::book::refreeze(c, &sim.world.cells[si], t.core);
            set_temps(c, &subs, t);
        }
        for (i, c) in &tissue {
            if new.insert(*i, *c).is_some() { return Err(Refusal::Blocked) }
        }
        // (Wet tissue or soil set below 0 °C has its water frozen at once.)
        for c in new.values_mut() { fv_core::chem::freeze_and_melt(c, &subs) }
        if new.values().any(|c| fv_core::world::impossible(c, &subs)) { return Err(Refusal::Impossible) }

        // Write, booking the difference as command input.
        let (mut before, mut after) = (Totals::default(), Totals::default());
        let mut done: Vec<(usize, Cell)> = Vec::with_capacity(new.len());
        for (&i, c) in &new {
            let old = sim.world.cells[i];
            let (px, py, pz) = pos(&sim.world, i);
            if sim.place(px, py, pz, *c).is_err() {
                for (j, o) in done.into_iter().rev() { let (qx, qy, qz) = pos(&sim.world, j); sim.world.set(qx, qy, qz, o) }
                sim.bodies.dirty = true;
                return Err(Refusal::PieceThere)
            }
            before.add(&old, &subs);
            after.add(c, &subs);
            done.push((i, old));
        }
        sim.books.commands += after.energy() - before.energy();
        sim.books.commands_mass += after.mass() - before.mass();

        for k in displaced_cols { let c = &mut self.columns[k]; c.n.found(c.live, 0, &mut self.nitrogen); c.live = 0 }
        let id = self.next_id;
        self.next_id += 1;
        tree.id = id;
        tree.last_doy = self.doy();
        tree.pending = 0;
        tree.light_age = u32::MAX / 2;
        tree.stats = Default::default();
        tree.sync(&sim.world, &want);
        // It stands: bonded and anchored on its roots, as it grew.
        crate::tree::bond_structure(&mut sim.world, &tree, &self.columns, &self.col_at);
        sim.edit_kept(|w, _| crate::tree::mark_living(w, &tree));
        self.trees.push(tree);
        Ok(id)
    }
}
