//! Trees and shrubs: a self-organising branch graph whose matter is cells.
//!
//! Design note §2.1–2.2, tree-architecture.md §4 (Pałubicki et al. 2009 with
//! LIGNUM-style booking), ecophysiology.md "Implications".
//!
//! - A [`Tree`] holds **no conserved quantity**. Its wood is WOOD cells (a
//!   thin branch is a WOOD cell at a low fill share: share = cross-section /
//!   cell face), its leaves are LEAVES cells at partial fill around young
//!   shoot tips, its roots and its reserves (starch) are organic mass of
//!   WOOD's composition inside SOIL cells. The tree keeps *mirrors* — what
//!   it put in which cell — and reads the cells back each step, so fire,
//!   browsing or cutting show up as lost tissue.
//! - Every change to cells goes through [`crate::book::clock_edit`]; all
//!   arithmetic is integer; randomness is [`fv_core::rng::hash`].
//! - A cell holds one tree's tissue of one kind: a bud refuses any cell that
//!   isn't empty air or this tree's own leaves (which it then drops).
//!
//! The yearly cycle (temperate calendar, [`crate::calendar`]):
//! - **Leaf-out** (air ≥ 8 °C in spring): buds extend by an extended
//!   Borchert–Honda split of a vigour paid from reserves; deciduous shoots
//!   re-leaf, evergreens drop needles older than their lifespan.
//! - **Every few days**: absorbed PAR × LUE × temperature, limited by soil
//!   water in the root zone, goes into reserves (organic mass in root soil
//!   cells); transpiration leaves as vapour; maintenance respiration (leaves,
//!   fine roots, live sapwood, Q10 = 2) is paid from reserves.
//! - **Summer builds**: reserves above a buffer go to leaves, wood (pipe
//!   model: each segment's new ring ∝ the leaf mass it supports × its
//!   length) and roots, with 25 % growth respiration.
//! - **Midsummer**: Takenaka shedding — a branch whose light can't pay its
//!   upkeep for `shade_years` running falls as litter.
//! - **Autumn** (air < 7 °C): deciduous leaves fall as litter.
//! - **New year**: mortality (background 4.6/max_age, carbon starvation).

use crate::book::*;
use crate::calendar;
use crate::grass::{self, Column};
use crate::light;
use crate::species::{Species, SPECIES, UG};
use fv_core::cell::*;
use fv_core::rng::hash;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::Mass;
use fv_core::world::World;
use std::collections::HashMap;
use std::sync::OnceLock;

pub const NIL: u16 = u16::MAX;
/// A tree steps when this many days have built up (or an event is due).
pub const TREE_EVERY: u32 = 5;
/// Days between refreshes of the leaves' light while leaves are out.
pub const LIGHT_EVERY: u32 = 15;
/// Days between summer builds.
pub const BUILD_EVERY: u32 = 15;
/// Leaf-out when the air reaches this (milli-°C), in spring.
pub const LEAF_OUT_MC: i64 = 8_000;
/// Leaf fall when the air drops below this after midsummer.
pub const FALL_MC: i64 = 7_000;
/// No structural growth below this.
pub const GROWTH_MC: i64 = 5_000;
/// No wood or root growth after this day of year.
pub const LAST_BUILD_DOY: u32 = 270;
/// The Takenaka shedding check, once a year after this day.
pub const CHECK_DOY: u32 = 196;
/// Gross assimilate per unit of the species' (net) LUE: 2 for NPP/GPP ≈ 0.5
/// (Waring 1998), × 2 **light-catch stand-in**: the engine's LEAVES optics
/// (σ 6000/m at 0.3 % solid ⇒ ~0.009 m² one-sided leaf area per 3 g, an
/// LMA of ~330 g/m² against ~70 for oak) absorb ~1/5 of real foliage's light
/// per gram. Calibrated so an open-grown oak reaches the literature's
/// 5–12 m and 10–20 cm at 20 years; goes when the LEAVES row is decided.
pub const GROSS_X: i64 = 4;
/// The part of GROSS_X that is NPP/GPP (water use is per unit of NPP).
pub const NPP_X: i64 = 2;
/// Maintenance respiration at 20 °C, per 100 000 of the mass a day (Ryan
/// 1991: 0.218 g C/g N/day; leaves ~2 % N, fine roots ~1 % N, about a third
/// of root mass fine; sapwood ~1/8 of wood N 0.15 %).
pub const LEAF_RM: i64 = 600;
pub const ROOT_RM: i64 = 150;
pub const WOOD_RM: i64 = 12;
/// Fine roots dying, per 100 000 of root mass a day (fine roots ~1/3 of
/// roots, turning over ~1/yr). Respired at once: **stand-in for WO22's
/// decomposers**.
pub const ROOT_TURN: i64 = 90;
/// Most organic mass (roots + reserves) a tree puts in one soil cell, µg.
pub const SPOT_CAP: i64 = 100 * UG;
/// A branch whose light per gram of leaf is below this share of the tree's
/// mean (per mille) counts a bad season, as one that can't pay its upkeep.
pub const SHED_REL_PERMILLE: i64 = 250;
/// Root mass kept per unit of leaf mass, per mille (functional balance).
pub const ROOT_PER_LEAF: i64 = 1_500;
/// Share of spare reserves spent at leaf-out, per mille.
pub const FLUSH_PERMILLE: i64 = 850;
pub const MAX_NODES: usize = 20_000;

/// The 26 neighbour directions.
const fn make_dirs() -> [[i64; 3]; 26] {
    let mut out = [[0i64; 3]; 26];
    let mut n = 0;
    let mut z = -1;
    while z <= 1 {
        let mut y = -1;
        while y <= 1 {
            let mut x = -1;
            while x <= 1 {
                if !(x == 0 && y == 0 && z == 0) { out[n] = [x, y, z]; n += 1 }
                x += 1;
            }
            y += 1;
        }
        z += 1;
    }
    out
}
pub const DIRS: [[i64; 3]; 26] = make_dirs();
/// The code of straight up.
pub const UP: u8 = 21;

fn nrm(d: [i64; 3]) -> i64 { [0, 1_000, 1_414, 1_732][d.iter().filter(|v| **v != 0).count()] }
/// A direction scaled to length ~16.
fn unit16(d: [i64; 3]) -> [i64; 3] { let n = nrm(d).max(1); [d[0] * 16_000 / n, d[1] * 16_000 / n, d[2] * 16_000 / n] }
fn dot(a: [i64; 3], b: [i64; 3]) -> i64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn add3(a: [i64; 3], b: [i64; 3]) -> [i64; 3] { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
fn p3(p: [u16; 3]) -> [i64; 3] { [p[0] as i64, p[1] as i64, p[2] as i64] }
fn u3(p: [i64; 3]) -> [u16; 3] { [p[0] as u16, p[1] as u16, p[2] as u16] }
fn us3(p: [u16; 3]) -> [usize; 3] { [p[0] as usize, p[1] as usize, p[2] as usize] }
/// The axis a direction runs mostly along (z first on ties).
fn main_axis(d: [i64; 3]) -> usize { if d[2] != 0 { 2 } else if d[0] != 0 { 0 } else { 1 } }

/// Soil cells for roots, nearest first: (dx, dy, depth). Depth 0, the top
/// soil cell, is the grass's (its roots and litter): trees root below it.
fn root_offsets() -> &'static [[i64; 3]] {
    static O: OnceLock<Vec<[i64; 3]>> = OnceLock::new();
    O.get_or_init(|| {
        let mut v = Vec::new();
        for dz in 1..grass::ROOT_CELLS as i64 { for dy in -12..=12i64 { for dx in -12..=12i64 { v.push([dx, dy, dz]) } } }
        v.sort_by_key(|o| o[0] * o[0] + o[1] * o[1] + 4 * o[2] * o[2]);
        v
    })
}
/// Columns of the water zone, nearest first.
fn disc() -> &'static [[i64; 2]] {
    static O: OnceLock<Vec<[i64; 2]>> = OnceLock::new();
    O.get_or_init(|| {
        let mut v = Vec::new();
        for dy in -16..=16i64 { for dx in -16..=16i64 { if dx * dx + dy * dy <= 256 { v.push([dx, dy]) } } }
        v.sort_by_key(|o| o[0] * o[0] + o[1] * o[1]);
        v
    })
}
/// Cells around a shoot tip a leaf clump fills, ahead of the tip first.
fn clump(dir: u8) -> &'static [[i64; 3]] {
    static O: OnceLock<Vec<Vec<[i64; 3]>>> = OnceLock::new();
    &O.get_or_init(|| {
        (0..26).map(|k| {
            let d = DIRS[k];
            let mut v = Vec::new();
            for z in -2..=2i64 { for y in -2..=2i64 { for x in -2..=2i64 { if x != 0 || y != 0 || z != 0 { v.push([x, y, z]) } } } }
            v.sort_by_key(|o| { let e = [2 * o[0] - d[0], 2 * o[1] - d[1], 2 * o[2] - d[2]]; dot(e, e) });
            v
        }).collect()
    })[dir as usize]
}
/// Cells around an axis cell, in the plane across `axis`, nearest first.
fn ring(axis: usize) -> &'static [[i64; 3]] {
    static O: OnceLock<Vec<Vec<[i64; 3]>>> = OnceLock::new();
    &O.get_or_init(|| {
        (0..3).map(|ax| {
            let (u, v) = match ax { 0 => (1, 2), 1 => (0, 2), _ => (0, 1) };
            let mut out = Vec::new();
            for a in -2..=2i64 { for b in -2..=2i64 { if a != 0 || b != 0 { let mut o = [0; 3]; o[u] = a; o[v] = b; out.push(o) } } }
            out.sort_by_key(|o| dot(*o, *o));
            out
        }).collect()
    })[axis]
}
/// The diffuse sky as 7 directions (zenith and 6 at 35°), Q16: brightness
/// for steering buds.
const SKY: [[i64; 3]; 7] = [[0, 0, 65_536], [53_687, 0, 37_591], [26_843, 46_495, 37_591], [-26_843, 46_495, 37_591], [-53_687, 0, 37_591], [-26_843, -46_495, 37_591], [26_843, -46_495, 37_591]];

/// Maintenance respiration's temperature factor, per mille of its 20 °C
/// rate: Q10 = 2 (linear between the powers of two).
pub fn q10_permille(mc: i64) -> i64 {
    let off = mc - 20_000;
    let n = off.div_euclid(10_000);
    let r = off.rem_euclid(10_000);
    let base = if n >= 0 { 1_000i64 << n.min(4) } else { 1_000i64 >> (-n).min(10) };
    base + base * r / 10_000
}

pub const F_TIP_DEAD: u8 = 1;
pub const F_DEAD: u8 = 2;
/// The node starts a lateral branch (its order is its parent's + 1); a node
/// without it continues its parent's axis.
pub const F_LATERAL: u8 = 4;
/// A lateral that outgrows a stalled tip this many times over takes over
/// the axis (reiteration).
pub const TAKEOVER: i64 = 4;

/// One segment of the branch graph: 1–3 cells along one of 26 directions.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub parent: u16,
    /// Its first axis cell.
    pub start: [u16; 3],
    pub dir: u8,
    pub len: u8,
    /// Branch order (0: the stem).
    pub order: u8,
    pub flags: u8,
    /// The tree's season it grew in.
    pub born: u16,
    /// Seasons running its branch couldn't pay its upkeep (Takenaka).
    pub low: u8,
    /// PAR its leaves absorb a day, J (light cache).
    pub light: u32,
    /// The last non-zero `light` (remembered through a leafless winter).
    pub q_last: u32,
}

impl Node {
    pub fn axis(&self, k: usize) -> [i64; 3] { let d = DIRS[self.dir as usize]; add3(p3(self.start), [d[0] * k as i64, d[1] * k as i64, d[2] * k as i64]) }
    pub fn end(&self) -> [i64; 3] { self.axis(self.len as usize - 1) }
    pub fn dead(&self) -> bool { self.flags & F_DEAD != 0 }
}

/// A cell holding this tree's wood or leaves, and how much it put there (µg dry).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Spot { pub cell: [u16; 3], pub node: u16, pub kind: u8, pub mass: u32 }

/// A soil cell holding this tree's roots (µg dry, WOOD's composition).
/// Its reserves are not mirrored: they are whatever organic mass the cell
/// holds above the soil's own composition, less the roots ([`spot_reserve`]).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct RootSpot { pub cell: [u16; 3], pub roots: u32 }

/// Running totals, µg (reporting only: not saved, nothing depends on them).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeStats { pub gross: i64, pub maint: i64, pub growth_resp: i64, pub transpired: i64, pub litter: i64, pub shed_branches: u32, pub npp_last: i64 }

/// Organic mass (volatile + char) a soil cell holds above its own base
/// composition (the share its mineral would carry as plain soil), µg.
pub fn excess_organic(w: &World, p: [usize; 3]) -> i64 {
    let c = w.get(p[0], p[1], p[2]);
    let comp = w.subs[SOIL as usize].composition;
    let base = c.solid[MINERAL].0 * (comp[VOLATILE] + comp[CHAR]) / comp[MINERAL].max(1);
    (c.solid[VOLATILE].0 + c.solid[CHAR].0 - base).max(0)
}
/// Dry tissue of WOOD's composition a soil cell's excess organic stands for, µg.
fn excess_dry(w: &World, p: [usize; 3]) -> i64 {
    let c = w.subs[WOOD as usize].composition;
    excess_organic(w, p) * 1_000 / (c[VOLATILE] + c[CHAR]).max(1)
}
/// A root cell's reserves: its excess organic less the roots, µg dry.
pub fn spot_reserve(w: &World, r: &RootSpot) -> i64 { (excess_dry(w, us3(r.cell)) - r.roots as i64).max(0) }

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Death { Background, Starvation }

#[derive(Clone, Debug)]
pub struct Tree {
    pub species: u8,
    pub id: u32,
    pub seed: u64,
    /// The top soil cell under the stem.
    pub base: [u16; 3],
    pub alive: bool,
    pub death: Option<Death>,
    pub age_days: u32,
    /// Seasons since planting (advances on 1 January).
    pub year: u16,
    pub nodes: Vec<Node>,
    pub spots: Vec<Spot>,
    pub roots: Vec<RootSpot>,
    /// Next of [`root_offsets`] to try for a new root cell.
    pub next_root: u32,
    pub pending: u32,
    pub light_age: u32,
    pub last_doy: u32,
    pub leaves_on: bool,
    /// `year + 1` of the last leaf-out, shedding check, summer build day.
    pub flushed: u16,
    pub checked: u16,
    pub last_build: u32,
    /// PAR the leaves absorb a day, J (Σ node light; derived, not saved).
    pub apar_j: i64,
    /// Assimilate made this season, µg (sets next spring's shoot budget).
    pub npp_year: i64,
    pub stress_days: u32,
    pub stress_years: u8,
    pub stats: TreeStats,
}

/// What lies in a cell, for a growing tree.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Probe { Free, OwnLeaf(usize), OwnWood(usize), Blocked }

impl Tree {
    pub fn species(&self) -> &'static Species { &SPECIES[self.species as usize] }
    pub fn leaf_mass(&self) -> i64 { self.spots.iter().filter(|s| s.kind == LEAVES).map(|s| s.mass as i64).sum() }
    pub fn wood_mass(&self) -> i64 { self.spots.iter().filter(|s| s.kind == WOOD).map(|s| s.mass as i64).sum() }
    pub fn root_mass(&self) -> i64 { self.roots.iter().map(|r| r.roots as i64).sum() }
    /// Reserves: organic mass in its root cells beyond soil and roots, µg.
    pub fn reserve(&self, w: &World) -> i64 { self.roots.iter().map(|r| spot_reserve(w, r)).sum() }
    pub fn live_nodes(&self) -> usize { self.nodes.iter().filter(|n| !n.dead()).count() }
    /// Height of the highest cell it holds above the soil top, cells.
    pub fn height_cells(&self) -> i64 { self.spots.iter().map(|s| s.cell[2] as i64 - self.base[2] as i64).max().unwrap_or(0) }
    /// Height of the lowest leaf cell above the soil top, cells.
    pub fn crown_base_cells(&self) -> i64 { self.spots.iter().filter(|s| s.kind == LEAVES).map(|s| s.cell[2] as i64 - self.base[2] as i64).min().unwrap_or(0) }
    /// Stem diameter, mm, at `h` cells above the soil top: this tree's wood
    /// in that horizontal layer within 3 cells of the base, as one disc.
    pub fn stem_diameter_mm(&self, h: i64) -> i64 {
        let z = self.base[2] as i64 + h;
        let full = 500 * UG; // WOOD's full cell
        let m: i64 = self.spots.iter().filter(|s| s.kind == WOOD && s.cell[2] as i64 == z
            && (s.cell[0] as i64 - self.base[0] as i64).abs() <= 3 && (s.cell[1] as i64 - self.base[1] as i64).abs() <= 3).map(|s| s.mass as i64).sum();
        let area_mm2 = m * (CELL_MM * CELL_MM) / full;
        calendar::isqrt(area_mm2 * 4_000 / 3_142)
    }
    /// Heap and struct bytes this tree takes.
    pub fn memory_bytes(&self) -> usize {
        std::mem::size_of::<Tree>() + self.nodes.capacity() * std::mem::size_of::<Node>() + self.spots.capacity() * std::mem::size_of::<Spot>() + self.roots.capacity() * std::mem::size_of::<RootSpot>()
    }

    /// A deterministic byte encoding for checkpoints and hashing. Leaves
    /// out what is re-derived from cells: tissue masses (read back by
    /// [`Tree::sync_mirrors`] at the next step), reserves (the root cells'
    /// organic surplus), `apar_j` (Σ node light) and the report-only stats.
    pub fn encode(&self, out: &mut Vec<u8>) {
        let u8_ = |o: &mut Vec<u8>, v: u8| o.push(v);
        let u16_ = |o: &mut Vec<u8>, v: u16| o.extend_from_slice(&v.to_le_bytes());
        let u32_ = |o: &mut Vec<u8>, v: u32| o.extend_from_slice(&v.to_le_bytes());
        u8_(out, 1); // format version
        u8_(out, self.species);
        u32_(out, self.id);
        out.extend_from_slice(&self.seed.to_le_bytes());
        for v in self.base { u16_(out, v) }
        u8_(out, self.alive as u8);
        u8_(out, match self.death { None => 0, Some(Death::Background) => 1, Some(Death::Starvation) => 2 });
        u32_(out, self.age_days);
        u16_(out, self.year);
        u32_(out, self.next_root);
        u32_(out, self.pending);
        u32_(out, self.light_age);
        u16_(out, self.last_doy as u16);
        u8_(out, self.leaves_on as u8);
        u16_(out, self.flushed);
        u16_(out, self.checked);
        u32_(out, self.last_build);
        out.extend_from_slice(&self.npp_year.to_le_bytes());
        u32_(out, self.stress_days);
        u8_(out, self.stress_years);
        u32_(out, self.nodes.len() as u32);
        for n in &self.nodes {
            u16_(out, n.parent);
            for v in n.start { u16_(out, v) }
            for v in [n.dir, n.len, n.order, n.flags] { u8_(out, v) }
            u16_(out, n.born);
            u8_(out, n.low);
            u32_(out, n.light);
            u32_(out, n.q_last);
        }
        u32_(out, self.spots.len() as u32);
        for sp in &self.spots { for v in sp.cell { u16_(out, v) } u16_(out, sp.node); u8_(out, sp.kind) }
        u32_(out, self.roots.len() as u32);
        for r in &self.roots { for v in r.cell { u16_(out, v) } u32_(out, r.roots) }
    }

    /// Reads a tree written by [`Tree::encode`]; returns it and the bytes
    /// used. Masses are zero until the next [`Tree::sync_mirrors`].
    pub fn decode(b: &[u8]) -> Option<(Tree, usize)> {
        let mut at = 0usize;
        macro_rules! take { ($n:expr) => {{ let s = b.get(at..at + $n)?; at += $n; s }} }
        let u8_ = |s: &[u8]| s[0];
        let u16_ = |s: &[u8]| u16::from_le_bytes([s[0], s[1]]);
        let u32_ = |s: &[u8]| u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
        if u8_(take!(1)) != 1 { return None }
        let species = u8_(take!(1));
        if species as usize >= SPECIES.len() { return None }
        let id = u32_(take!(4));
        let seed = u64::from_le_bytes(take!(8).try_into().ok()?);
        let base = [u16_(take!(2)), u16_(take!(2)), u16_(take!(2))];
        let alive = u8_(take!(1)) != 0;
        let death = match u8_(take!(1)) { 0 => None, 1 => Some(Death::Background), _ => Some(Death::Starvation) };
        let age_days = u32_(take!(4));
        let year = u16_(take!(2));
        let next_root = u32_(take!(4));
        let pending = u32_(take!(4));
        let light_age = u32_(take!(4));
        let last_doy = u16_(take!(2)) as u32;
        let leaves_on = u8_(take!(1)) != 0;
        let flushed = u16_(take!(2));
        let checked = u16_(take!(2));
        let last_build = u32_(take!(4));
        let npp_year = i64::from_le_bytes(take!(8).try_into().ok()?);
        let stress_days = u32_(take!(4));
        let stress_years = u8_(take!(1));
        let n = u32_(take!(4)) as usize;
        let mut nodes = Vec::with_capacity(n.min(MAX_NODES));
        for _ in 0..n {
            let parent = u16_(take!(2));
            let start = [u16_(take!(2)), u16_(take!(2)), u16_(take!(2))];
            let f = take!(4);
            let (dir, len, order, flags) = (f[0], f[1], f[2], f[3]);
            if dir >= 26 || len == 0 { return None }
            let born = u16_(take!(2));
            let low = u8_(take!(1));
            let light = u32_(take!(4));
            let q_last = u32_(take!(4));
            nodes.push(Node { parent, start, dir, len, order, flags, born, low, light, q_last });
        }
        let n = u32_(take!(4)) as usize;
        let mut spots = Vec::with_capacity(n.min(1 << 20));
        for _ in 0..n {
            let cell = [u16_(take!(2)), u16_(take!(2)), u16_(take!(2))];
            let node = u16_(take!(2));
            let kind = u8_(take!(1));
            if node as usize >= nodes.len() { return None }
            spots.push(Spot { cell, node, kind, mass: 0 });
        }
        let n = u32_(take!(4)) as usize;
        let mut roots = Vec::with_capacity(n.min(1 << 16));
        for _ in 0..n { let cell = [u16_(take!(2)), u16_(take!(2)), u16_(take!(2))]; roots.push(RootSpot { cell, roots: u32_(take!(4)) }) }
        let apar_j = nodes.iter().map(|n| n.light as i64).sum();
        Some((Tree { species, id, seed, base, alive, death, age_days, year, nodes, spots, roots, next_root, pending, light_age, last_doy, leaves_on, flushed, checked, last_build, apar_j, npp_year, stress_days, stress_years, stats: TreeStats::default() }, at))
    }

    fn own_map(&self, w: &World) -> HashMap<usize, usize> {
        self.spots.iter().enumerate().map(|(i, s)| (w.idx(s.cell[0] as usize, s.cell[1] as usize, s.cell[2] as usize), i)).collect()
    }

    /// Spots of each node, by kind (CSR-free: a Vec per node).
    fn spots_by_node(&self, kind: u8) -> Vec<Vec<usize>> {
        let mut v = vec![Vec::new(); self.nodes.len()];
        for (i, s) in self.spots.iter().enumerate() { if s.kind == kind && (s.node as usize) < v.len() { v[s.node as usize].push(i) } }
        v
    }
    fn children(&self) -> Vec<Vec<usize>> {
        let mut v = vec![Vec::new(); self.nodes.len()];
        for (i, n) in self.nodes.iter().enumerate() { if n.parent != NIL && !n.dead() { v[n.parent as usize].push(i) } }
        v
    }
    /// Which nodes carry leaves: shoots younger than the species' leafy
    /// years, and every shoot tip (a bud always leafs out).
    fn leafy_set(&self) -> Vec<bool> {
        let mut tip = vec![true; self.nodes.len()];
        for n in &self.nodes { if n.parent != NIL && !n.dead() { tip[n.parent as usize] = false } }
        self.nodes.iter().enumerate().map(|(i, n)| !n.dead() && (tip[i] || self.year.saturating_sub(n.born) < self.species().leafy_years)).collect()
    }

    /// Maintenance respiration a day at 20 °C, µg.
    fn rm_day(&self) -> i64 {
        ((self.leaf_mass() as i128 * LEAF_RM as i128 + self.root_mass() as i128 * ROOT_RM as i128 + self.wood_mass() as i128 * WOOD_RM as i128) / 100_000) as i64
    }

    /// Reads its cells back: tissue that is gone (burnt, eaten, cut) is
    /// forgotten. Changes no matter.
    pub fn sync_mirrors(&mut self, w: &World) {
        // A cell holds one tree's tissue of one kind, so its mass is read
        // from the cell (the spot's `mass` is only a cache of that).
        for s in self.spots.iter_mut() {
            let c = w.get(s.cell[0] as usize, s.cell[1] as usize, s.cell[2] as usize);
            s.mass = if c.substance != s.kind { 0 } else { c.solid_mass().0.clamp(0, u32::MAX as i64) as u32 };
        }
        self.spots.retain(|s| s.mass > 0);
        for r in self.roots.iter_mut() { r.roots = r.roots.min(excess_dry(w, us3(r.cell)) as u32) }
        self.apar_j = self.nodes.iter().map(|n| n.light as i64).sum();
    }

    /// Refreshes each node's daily absorbed PAR from its leaf cells (up to
    /// four sampled per node, scaled to its cell count).
    pub fn refresh_light(&mut self, w: &World, doy: u32) {
        let beams = calendar::beams(doy);
        let by = self.spots_by_node(LEAVES);
        let mut total = 0i64;
        for (i, list) in by.iter().enumerate() {
            let mut l = 0i64;
            if !list.is_empty() {
                let n = list.len();
                let samples = n.min(4);
                let mut sum = 0i64;
                for k in 0..samples { let s = &self.spots[list[k * n / samples]]; sum += light::absorbed_j(w, us3(s.cell), &beams) }
                l = sum * n as i64 / samples as i64;
            }
            let nd = &mut self.nodes[i];
            nd.light = l.clamp(0, u32::MAX as i64) as u32;
            if l > 0 { nd.q_last = nd.light }
            total += l;
        }
        self.apar_j = total;
        self.light_age = 0;
    }

    fn probe(&self, w: &World, own: &HashMap<usize, usize>, p: [i64; 3]) -> Probe {
        if !w.inside(p[0], p[1], p[2]) { return Probe::Blocked }
        let i = w.idx(p[0] as usize, p[1] as usize, p[2] as usize);
        if let Some(&s) = own.get(&i) { return if self.spots[s].kind == LEAVES { Probe::OwnLeaf(s) } else { Probe::OwnWood(s) } }
        let c = w.get(p[0] as usize, p[1] as usize, p[2] as usize);
        if c.substance == NONE && c.solid_mass().0 == 0 && c.water.0 == 0 { Probe::Free } else { Probe::Blocked }
    }

    fn new_spot(&mut self, w: &World, own: &mut HashMap<usize, usize>, p: [i64; 3], node: usize, kind: u8) -> usize {
        let s = self.spots.len();
        self.spots.push(Spot { cell: u3(p), node: node as u16, kind, mass: 0 });
        own.insert(w.idx(p[0] as usize, p[1] as usize, p[2] as usize), s);
        s
    }
}

/// The soil column under (x, y), if any.
fn column_at<'a>(cols: &'a [Column], col_at: &[u32], nx: usize, x: i64, y: i64) -> Option<(usize, &'a Column)> {
    if x < 0 || y < 0 || x as usize >= nx { return None }
    let k = y as usize * nx + x as usize;
    match col_at.get(k) { Some(&c) if c != u32::MAX => Some((c as usize, &cols[c as usize])), _ => None }
}

/// Whether litter of `kind` can land in cell `at`: grass or leaf litter
/// there, open air, or soil (the fallback), with its water still in its pores.
fn lands(w: &World, at: [usize; 3], parts: [i64; 3], kind: u8) -> bool {
    let mut c = *w.get(at[0], at[1], at[2]);
    match c.substance {
        GRASS | LEAVES | SOIL => {}
        NONE if c.solid_mass().0 == 0 => c.substance = kind,
        _ => return false,
    }
    for k in 0..3 { c.solid[k].0 += parts[k] }
    c.water.0 <= c.water_capacity(&w.subs).0
}

/// Whether adding `parts` to a soil cell keeps its water within its pores.
fn fits(w: &World, at: [usize; 3], parts: [i64; 3]) -> bool {
    let mut c = *w.get(at[0], at[1], at[2]);
    for k in 0..3 { c.solid[k].0 += parts[k] }
    c.water.0 <= c.water_capacity(&w.subs).0
}

fn wilt_room(c: &Cell, subs: &[Substance]) -> i64 { c.water_capacity(subs).0 * grass::WILT_PERMILLE / 1_000 }

fn zone_available(w: &World, zone: &[[usize; 3]]) -> i64 {
    zone.iter().map(|p| { let c = w.get(p[0], p[1], p[2]); (c.water.0 - wilt_room(c, &w.subs)).max(0) }).sum()
}

/// Takes up to `m` µg of water from the zone, nearest first, never below wilting.
fn take_zone(w: &mut World, zone: &[[usize; 3]], mut m: i64) -> i64 {
    let mut got = 0;
    for p in zone {
        if m <= 0 { break }
        let room = { let c = w.get(p[0], p[1], p[2]); (c.water.0 - wilt_room(c, &w.subs)).max(0) };
        let t = room.min(m);
        if t > 0 { w.get_mut(p[0], p[1], p[2]).water.0 -= t; m -= t; got += t }
    }
    got
}

/// What one tree-step will do, worked out from the cells before any change.
#[derive(Default)]
struct Plan {
    /// Every cell the step may change (distinct).
    cells: Vec<[usize; 3]>,
    /// Soil cells of the root zone, nearest first.
    zone: Vec<[usize; 3]>,
    /// Soil cells new root spots may take, in order, with their offset index.
    new_roots: Vec<([usize; 3], u32)>,
    /// Spots whose matter falls as litter, with the cells it may land in
    /// (the ground layer above the soil, else the top soil cell).
    drops: Vec<usize>,
    landing: HashMap<usize, Vec<[usize; 3]>>,
    /// Tissue to build: spot, dry µg (in order of priority).
    adds: Vec<(usize, i64)>,
    /// Reserves turned into roots, µg.
    root_add: i64,
    moisten: bool,
}

/// Plants a seedling on the soil column at (x, y). Its first mass is the
/// column's own soil organic matter (the seed lying there): a twig and its
/// first leaves moved out of the top soil cell.
/// Grass in the way becomes litter. Returns None if there is no room.
pub fn plant(sim: &mut Sim, cols: &mut [Column], col_at: &[u32], x: usize, y: usize, species: u8, id: u32, seed: u64, doy: u32) -> Option<Tree> {
    let nx = sim.world.nx;
    let (ci, col) = column_at(cols, col_at, nx, x as i64, y as i64)?;
    let col = *col;
    if col.soil < 2 || col.top as usize + 3 >= sim.world.nz { return None }
    let sp = &SPECIES[species as usize];
    let base = col.soil_at(0);
    let stem = [x, y, base[2] + 1];
    {
        let c = sim.world.get(stem[0], stem[1], stem[2]);
        if !(c.substance == GRASS || (c.substance == NONE && c.solid_mass().0 == 0 && c.water.0 == 0)) { return None }
    }
    let mut t = Tree {
        species, id, seed, base: [base[0] as u16, base[1] as u16, base[2] as u16], alive: true, death: None, age_days: 0, year: 0,
        nodes: vec![Node { parent: NIL, start: [stem[0] as u16, stem[1] as u16, stem[2] as u16], dir: UP, len: 1, order: 0, flags: 0, born: 0, low: 0, light: 0, q_last: 0 }],
        spots: Vec::new(), roots: vec![RootSpot { cell: { let r = col.soil_at(1); [r[0] as u16, r[1] as u16, r[2] as u16] }, roots: 0 }], next_root: 1,
        pending: 0, light_age: LIGHT_EVERY, last_doy: doy, leaves_on: (60..250).contains(&doy), flushed: 1, checked: 0, last_build: 0,
        apar_j: 0, npp_year: 0, stress_days: 0, stress_years: 0, stats: TreeStats::default(),
    };
    let mut own = HashMap::new();
    let ws = t.new_spot(&sim.world, &mut own, p3(t.nodes[0].start), 0, WOOD);
    // Leaf cells: the first free cells of the tip's clump.
    let twig = sp.seed / 4;
    let leaf = if t.leaves_on { sp.seed - twig } else { 0 };
    let cap = sim.world.subs[LEAVES as usize].full_mass.0 * sp.clump_permille / 1_000;
    let mut leaf_cells = Vec::new();
    let mut left = leaf;
    for off in clump(UP) {
        if left <= 0 { break }
        let p = add3(p3(t.nodes[0].start), *off);
        if p[2] <= base[2] as i64 { continue }
        if t.probe(&sim.world, &own, p) == Probe::Free {
            let s = t.new_spot(&sim.world, &mut own, p, 0, LEAVES);
            let m = left.min(cap);
            leaf_cells.push((s, m));
            left -= m;
        }
    }
    let mut cells = vec![base, stem];
    for &(s, _) in &leaf_cells { cells.push(us3(t.spots[s].cell)) }
    let r = clock_edit(sim, &cells, 0, |w| {
        let mut f = Flows::default();
        let g = w.get(stem[0], stem[1], stem[2]).substance == GRASS;
        if g {
            // The grass under the seedling: its tissue into the soil, its water dries off.
            let parts = w.get(stem[0], stem[1], stem[2]).solid;
            let water = w.get(stem[0], stem[1], stem[2]).water.0;
            let c = w.get_mut(stem[0], stem[1], stem[2]);
            c.solid = [Mass(0); 3];
            c.water.0 = 0;
            c.substance = NONE;
            let b = w.get_mut(base[0], base[1], base[2]);
            for k in 0..3 { b.solid[k].0 += parts[k].0 }
            f.vapour_out += water; // the cut grass's water dries off
        }
        w.get_mut(stem[0], stem[1], stem[2]).substance = WOOD;
        if !move_tissue(w, base, stem, WOOD, twig) { w.get_mut(stem[0], stem[1], stem[2]).substance = NONE; return f }
        for &(s, m) in &leaf_cells {
            let p = us3(t.spots[s].cell);
            w.get_mut(p[0], p[1], p[2]).substance = LEAVES;
            if move_tissue(w, base, p, LEAVES, m) { t.spots[s].mass = m as u32 } else { w.get_mut(p[0], p[1], p[2]).substance = NONE }
        }
        t.spots[ws].mass = twig as u32;
        f
    });
    if r.is_err() || t.spots[ws].mass == 0 { return None }
    t.spots.retain(|s| s.mass > 0);
    let _ = ci;
    Some(t)
}

/// One tree-step for `days` days ending on day of year `doy`. Returns what
/// the booked edit did, or None if the tree didn't step (dead, or its days
/// are still building up).
pub fn step(sim: &mut Sim, t: &mut Tree, cols: &mut [Column], col_at: &[u32], doy: u32, days: u32) -> Option<Result<Booked, Undone>> {
    if !t.alive { return None }
    t.age_days += days;
    t.pending += days;
    t.light_age += days;
    if doy < t.last_doy { new_year(t) }
    t.last_doy = doy;
    if !t.alive { return None }
    let sp = t.species();
    let mc = calendar::air_mc(doy);
    let yr = t.year + 1;
    let flush = t.flushed != yr && (60..182).contains(&doy) && mc >= LEAF_OUT_MC;
    let fall = sp.deciduous && t.leaves_on && doy >= 182 && mc < FALL_MC;
    let check = !flush && t.checked != yr && doy >= CHECK_DOY && t.leaves_on && t.flushed == yr;
    let build = !flush && !check && t.leaves_on && t.flushed == yr && mc >= GROWTH_MC && doy <= LAST_BUILD_DOY && t.age_days >= t.last_build + BUILD_EVERY;
    if t.pending < TREE_EVERY && !(flush || fall || check) { return None }
    let d = t.pending as i64;
    t.pending = 0;
    t.sync_mirrors(&sim.world);
    if t.leaves_on && (t.light_age >= LIGHT_EVERY || check) { t.refresh_light(&sim.world, doy) }
    let backup = t.clone();
    let plan = make_plan(&sim.world, t, cols, col_at, doy, flush, fall, check, build);
    let cap = t.apar_j as i128 * d as i128 * 1_000_000;
    let r = clock_edit(sim, &plan.cells, cap, |w| exec(w, t, &plan, doy, d));
    match r {
        Ok(_) => tidy(t),
        Err(_) => *t = backup,
    }
    Some(r)
}

/// 1 January: last season's tallies, then mortality (no matter changes:
/// a dead tree's cells simply stay as standing dead wood).
fn new_year(t: &mut Tree) {
    t.year += 1;
    let sp = t.species();
    t.stats.npp_last = t.npp_year;
    t.npp_year = 0;
    if t.stress_days > 60 { t.stress_years = t.stress_years.saturating_add(1) } else { t.stress_years = 0 }
    t.stress_days = 0;
    let h = hash(t.seed, t.id as u64, t.year as u64, 0xdead);
    if (h % 1_000_000) < (4_600_000 / sp.max_age.max(1)) as u64 { t.alive = false; t.death = Some(Death::Background); return }
    if t.stress_years >= sp.starve_years && (h >> 32) % 1_000_000 < 370_000 { t.alive = false; t.death = Some(Death::Starvation) }
}

/// After a successful step: forget empty spots and drop shed nodes.
fn tidy(t: &mut Tree) {
    t.spots.retain(|s| s.mass > 0);
    if !t.nodes.iter().any(|n| n.dead()) { return }
    let mut remap = vec![NIL; t.nodes.len()];
    let mut out = Vec::with_capacity(t.nodes.len());
    for (i, n) in t.nodes.iter().enumerate() { if !n.dead() { remap[i] = out.len() as u16; out.push(*n) } }
    for n in out.iter_mut() { if n.parent != NIL { n.parent = remap[n.parent as usize] } }
    t.nodes = out;
    // A spot of a shed node that couldn't fall stays as dead matter, forgotten.
    t.spots.retain(|s| remap[s.node as usize] != NIL);
    for s in t.spots.iter_mut() { s.node = remap[s.node as usize] }
}

#[allow(clippy::too_many_arguments)]
fn make_plan(w: &World, t: &mut Tree, cols: &[Column], col_at: &[u32], doy: u32, flush: bool, fall: bool, check: bool, build: bool) -> Plan {
    let sp = t.species();
    let nx = w.nx;
    let mut plan = Plan::default();
    let (bx, by) = (t.base[0] as i64, t.base[1] as i64);
    // The water zone: grows with the root mass.
    let roots_g = t.root_mass() / UG;
    let r = (2 + calendar::isqrt(roots_g / 10)).min(16);
    for o in disc() {
        if o[0] * o[0] + o[1] * o[1] > r * r { break }
        if let Some((_, c)) = column_at(cols, col_at, nx, bx + o[0], by + o[1]) { for k in 0..c.soil as usize { plan.zone.push(c.soil_at(k)) } }
    }
    // Where new root spots may go.
    let offs = root_offsets();
    let mut k = t.next_root as usize;
    while plan.new_roots.len() < 6 && k < offs.len() {
        let o = offs[k];
        if let Some((_, c)) = column_at(cols, col_at, nx, bx + o[0], by + o[1]) {
            if (o[2] as usize) < c.soil as usize { plan.new_roots.push((c.soil_at(o[2] as usize), k as u32 + 1)) }
        }
        k += 1;
    }
    let mut own = t.own_map(w);
    let year = t.year;
    let lf = w.subs[LEAVES as usize].full_mass.0;
    let cap_leaf = lf * sp.clump_permille / 1_000;

    if fall {
        for (i, s) in t.spots.iter().enumerate() { if s.kind == LEAVES { plan.drops.push(i) } }
        t.leaves_on = false;
        t.apar_j = 0;
        for n in t.nodes.iter_mut() { n.light = 0 }
    }
    if check {
        t.checked = year + 1;
        shed_plan(t, &mut plan, doy);
    }
    if flush {
        t.flushed = year + 1;
        t.leaves_on = true;
        t.light_age = LIGHT_EVERY; // light the new leaves at the next step
        if !sp.deciduous {
            // Needles older than their lifespan fall.
            let leafy = t.leafy_set();
            for (i, s) in t.spots.iter().enumerate() {
                if s.kind == LEAVES && !leafy[s.node as usize] { plan.drops.push(i) }
            }
        }
        let spare = t.reserve(w) - t.rm_day() * 20;
        let spend = spare.max(0) * FLUSH_PERMILLE / 1_000;
        let deficit = leaf_deficit(t, cap_leaf);
        let cost_exist = deficit * 4 / 3;
        let (cells, scale) = if spend <= cost_exist {
            (0, if deficit > 0 { spend * 3 / 4 * 1_000 / deficit } else { 1_000 })
        } else {
            { let c1 = (sp.leaf_per_cell + sp.twig_per_cell) * 4 / 3; (((spend - cost_exist + c1 / 2) / c1).min(4 * MAX_NODES as i64), 1_000) }
        };
        if cells > 0 { extend_plan(w, t, &mut own, &mut plan, cells, doy) }
        leaves_plan(w, t, &mut own, &mut plan, scale, cap_leaf);
        plan.moisten = true;
    }
    if build {
        t.last_build = t.age_days;
        // Keep enough for winter upkeep and next spring's leaves and shoots.
        // Keep winter upkeep, next spring's leaves, and the leaf share of
        // this season's production for next spring's shoots (vigour ∝ production).
        let buffer = t.rm_day() * 30 + if sp.deciduous { t.leaf_mass() * 4 / 3 } else { t.leaf_mass() / 3 } + t.npp_year * sp.alloc[0] / 256;
        let spend = (t.reserve(w) - buffer).max(0) / 2;
        if spend > 0 {
            let deficit = leaf_deficit(t, cap_leaf);
            let leaf_budget = (spend * sp.alloc[0] / 256).min(deficit * 4 / 3);
            if deficit > 0 && leaf_budget > 0 {
                let scale = (leaf_budget * 3 / 4 * 1_000 / deficit).min(1_000);
                leaves_plan(w, t, &mut own, &mut plan, scale, cap_leaf);
            }
            let mut rest = spend - leaf_budget;
            // Functional balance (Brouwer 1963): roots first, up to ROOT_PER_LEAF
            // × the leaf mass they supply; then wood and roots by allocation.
            let root_need = ((t.leaf_mass() * ROOT_PER_LEAF / 1_000 - t.root_mass()).max(0) * 4 / 3).min(rest);
            rest -= root_need;
            let wood = rest * sp.alloc[1] / (sp.alloc[1] + sp.alloc[2]) * 3 / 4;
            if wood > 0 { wood_plan(w, t, &mut own, &mut plan, wood) }
            plan.root_add = root_need + rest - wood * 4 / 3;
        }
        plan.moisten = true;
    }

    // Landing cells for litter: the ground layer under each falling spot
    // (the cell above the top soil cell), else that soil cell.
    plan.drops.sort_unstable();
    plan.drops.dedup();
    let base_col = column_at(cols, col_at, nx, bx, by).map(|(i, _)| i);
    for &s in &plan.drops {
        let c = t.spots[s].cell;
        let hit = column_at(cols, col_at, nx, c[0] as i64, c[1] as i64).filter(|(_, col)| col.soil > 0).map(|(i, _)| i).or(base_col);
        if let Some(ci) = hit {
            let col = &cols[ci];
            let mut cells = Vec::new();
            let g = col.grass_at();
            if g[2] < w.nz && !own.contains_key(&w.idx(g[0], g[1], g[2])) { cells.push(g) }
            cells.push(col.soil_at(0));
            plan.landing.insert(s, cells);
        }
    }

    // Every cell the step may touch.
    let mut cells: Vec<[usize; 3]> = Vec::new();
    cells.extend(plan.zone.iter().copied());
    cells.extend(t.roots.iter().map(|r| us3(r.cell)));
    cells.extend(plan.new_roots.iter().map(|r| r.0));
    if flush || fall || check || build { cells.extend(t.spots.iter().map(|s| us3(s.cell))) }
    for l in plan.landing.values() { cells.extend(l.iter().copied()) }
    let mut keyed: Vec<(usize, [usize; 3])> = cells.into_iter().map(|p| (w.idx(p[0], p[1], p[2]), p)).collect();
    keyed.sort_unstable_by_key(|k| k.0);
    keyed.dedup_by_key(|k| k.0);
    plan.cells = keyed.into_iter().map(|k| k.1).collect();
    plan
}

/// Leaf mass the leafy nodes lack against their targets.
fn leaf_deficit(t: &Tree, cap_leaf: i64) -> i64 {
    let _ = cap_leaf;
    let sp = t.species();
    let by = t.spots_by_node(LEAVES);
    let leafy = t.leafy_set();
    let mut d = 0;
    for (i, n) in t.nodes.iter().enumerate() {
        if !leafy[i] { continue }
        let have: i64 = by[i].iter().map(|&s| t.spots[s].mass as i64).sum();
        d += (n.len as i64 * sp.leaf_per_cell - have).max(0);
    }
    d
}

/// Plans leaves for every leafy node: `scale` per mille of each deficit,
/// first topping up its own leaf cells, then free cells around its tip.
fn leaves_plan(w: &World, t: &mut Tree, own: &mut HashMap<usize, usize>, plan: &mut Plan, scale: i64, cap: i64) {
    let sp = t.species();
    let by = t.spots_by_node(LEAVES);
    let dropping: std::collections::HashSet<usize> = plan.drops.iter().copied().collect();
    let leafy = t.leafy_set();
    for i in 0..t.nodes.len() {
        let n = t.nodes[i];
        if !leafy[i] { continue }
        let list: Vec<usize> = by.get(i).cloned().unwrap_or_default().into_iter().filter(|s| !dropping.contains(s)).collect();
        let have: i64 = list.iter().map(|&s| t.spots[s].mass as i64).sum();
        let mut need = (n.len as i64 * sp.leaf_per_cell - have).max(0) * scale / 1_000;
        for &s in &list {
            if need <= 0 { break }
            let a = (cap - t.spots[s].mass as i64).max(0).min(need);
            if a > 0 { plan.adds.push((s, a)); need -= a }
        }
        let end = n.end();
        for off in clump(n.dir) {
            if need <= 0 { break }
            let p = add3(end, *off);
            if p[2] <= t.base[2] as i64 { continue }
            if t.probe(w, own, p) == Probe::Free {
                let s = t.new_spot(w, own, p, i, LEAVES);
                let a = cap.min(need);
                plan.adds.push((s, a));
                need -= a;
            }
        }
    }
}

/// Extended Borchert–Honda: `cells` of extension split from the base
/// acropetally by light (λ for the main axis), integer split with the
/// remainder to the laterals; each bud that gets cells grows segments.
fn extend_plan(w: &World, t: &mut Tree, own: &mut HashMap<usize, usize>, plan: &mut Plan, cells: i64, doy: u32) {
    let sp = t.species();
    let n = t.nodes.len();
    let kids = t.children();
    let q: Vec<i64> = t.nodes.iter().map(|nd| nd.light.max(nd.q_last) as i64 + 1).collect();
    let mut qs = q.clone();
    for i in (0..n).rev() { if t.nodes[i].dead() { qs[i] = 0; continue } for &c in &kids[i] { qs[i] += qs[c] } }
    let mut v = vec![0i64; n];
    v[0] = cells;
    let mut grows: Vec<(usize, bool, i64)> = Vec::new();
    let lam = sp.lambda as i128;
    for i in 0..n {
        let nd = t.nodes[i];
        if nd.dead() || v[i] <= 0 { continue }
        let mut main = kids[i].iter().copied().find(|&c| t.nodes[c].flags & F_LATERAL == 0);
        if main.is_none() {
            // Reiteration: a lateral far stronger than a stalled (or dead) tip becomes the axis.
            let best = kids[i].iter().copied().max_by_key(|&c| (qs[c], std::cmp::Reverse(c)));
            if let Some(b) = best {
                if nd.flags & F_TIP_DEAD != 0 || qs[b] > q[i] * TAKEOVER {
                    t.nodes[b].flags &= !F_LATERAL;
                    t.nodes[i].flags |= F_TIP_DEAD;
                    main = Some(b);
                }
            }
        }
        let nd = t.nodes[i];
        let lats: Vec<usize> = kids[i].iter().copied().filter(|&c| t.nodes[c].flags & F_LATERAL != 0).collect();
        let tip_ok = main.is_none() && nd.flags & F_TIP_DEAD == 0;
        let qm = if let Some(m) = main { qs[m] } else if tip_ok { q[i] } else { 0 };
        // Laterals: existing ones, plus a new bud on a shoot at least a season old.
        let mut lq: Vec<(Option<usize>, i64)> = lats.iter().map(|&c| (Some(c), qs[c])).collect();
        if lats.len() < sp.buds as usize && nd.order < sp.max_order && nd.born < t.year { lq.push((None, q[i])) }
        let ql: i64 = lq.iter().map(|x| x.1).sum();
        let vi = v[i];
        let vm = if qm == 0 { 0 } else if ql == 0 { vi } else {
            (vi as i128 * lam * qm as i128 / (lam * qm as i128 + (256 - lam) * ql as i128)) as i64
        };
        let vl = vi - vm;
        if vm > 0 { match main { Some(m) => v[m] += vm, None => grows.push((i, true, vm)) } }
        if vl > 0 && ql > 0 {
            let mut left = vl;
            for (k, &(c, qq)) in lq.iter().enumerate() {
                let share = if k + 1 == lq.len() { left } else { (vl as i128 * qq as i128 / ql as i128) as i64 };
                left -= share;
                if share <= 0 { continue }
                match c { Some(c) => v[c] += share, None => grows.push((i, false, share)) }
            }
        }
    }
    // Orders follow the (possibly re-iterated) axes.
    for i in 1..t.nodes.len() { let p = t.nodes[i].parent as usize; t.nodes[i].order = t.nodes[p].order + (t.nodes[i].flags & F_LATERAL != 0) as u8 }
    for (i, terminal, c) in grows {
        if t.nodes.len() >= MAX_NODES { break }
        shoot_plan(w, t, own, plan, i, terminal, c.min(sp.shoot_max as i64), doy);
    }
}

/// The direction light comes from most, around `from` (length ~16).
fn brightness(w: &World, t: &Tree, own: &HashMap<usize, usize>, from: [i64; 3]) -> [i64; 3] {
    let mut b = [0i64; 3];
    for d in DIRS {
        let c = add3(from, d);
        match t.probe(w, own, c) {
            Probe::Free | Probe::OwnLeaf(_) => {
                let l: i64 = SKY.iter().map(|s| (light::reach(w, [c[0] as usize, c[1] as usize, c[2] as usize], *s) >> 24) as i64).sum();
                let u = unit16(d);
                for k in 0..3 { b[k] += u[k] * l }
            }
            _ => {}
        }
    }
    let len = calendar::isqrt(dot(b, b));
    if len == 0 { return [0; 3] }
    [b[0] * 16 / len, b[1] * 16 / len, b[2] * 16 / len]
}

/// A bud at node `i` (its terminal bud, or a new lateral) grows `cells`
/// cells of shoot in segments, steered by its own direction, tropism and light.
#[allow(clippy::too_many_arguments)]
fn shoot_plan(w: &World, t: &mut Tree, own: &mut HashMap<usize, usize>, plan: &mut Plan, i: usize, terminal: bool, cells: i64, _doy: u32) {
    let sp = t.species();
    let p = t.nodes[i];
    let pd = DIRS[p.dir as usize];
    let order = if terminal { p.order } else { p.order + 1 };
    let mut base = if terminal { unit16(pd) } else {
        // A lateral: off the parent's axis, round the stem by phyllotaxis.
        let perp: Vec<usize> = (0..26).filter(|&k| dot(DIRS[k], pd) == 0).collect();
        let nlat = t.nodes.iter().filter(|n| n.parent as usize == i && n.flags & F_LATERAL != 0 && !n.dead()).count();
        let k = perp[((i as u64 * 5 + nlat as u64 * 3 + hash(t.seed, i as u64, t.year as u64, 0x1a7) % 8) as usize) % perp.len()];
        let side = unit16(DIRS[k]);
        if sp.angle == 0 { let s = add3(unit16(pd), side); let n = calendar::isqrt(dot(s, s)).max(1); [s[0] * 16 / n, s[1] * 16 / n, s[2] * 16 / n] } else { side }
    };
    let grav = if order == 0 { sp.grav_trunk } else { sp.grav_lateral };
    let mut from = p.end();
    let b16 = brightness(w, t, own, from);
    let mut prev = i;
    let mut left = cells;
    let mut seg = 0u64;
    while left > 0 && t.nodes.len() < MAX_NODES {
        let h = hash(t.seed, i as u64, t.year as u64, seg);
        let noise = [(h % 5) as i64 - 2, ((h >> 8) % 5) as i64 - 2, ((h >> 16) % 5) as i64 - 2];
        // Own direction (weight 8), gravitropism and phototropism (/16 each, × 16 = unit).
        let pref = [base[0] * 8 + b16[0] * sp.photo + noise[0],
                    base[1] * 8 + b16[1] * sp.photo + noise[1],
                    base[2] * 8 + grav * 16 + b16[2] * sp.photo + noise[2]];
        // Best free direction within 90° of the bud's own.
        let mut best: Option<(i64, usize, [i64; 3])> = None;
        for (k, d) in DIRS.iter().enumerate() {
            let u = unit16(*d);
            if dot(u, base) <= 0 { continue }
            // Step over this tree's own wood (a thick parent's rings).
            let mut s = add3(from, *d);
            let mut hops = 0;
            while hops < 3 { if let Probe::OwnWood(_) = t.probe(w, own, s) { s = add3(s, *d); hops += 1 } else { break } }
            match t.probe(w, own, s) { Probe::Free | Probe::OwnLeaf(_) => {} _ => continue }
            let score = dot(u, pref);
            if best.map_or(true, |b| score > b.0) { best = Some((score, k, s)) }
        }
        let Some((_, k, s)) = best else {
            if terminal && seg == 0 { t.nodes[i].flags |= F_TIP_DEAD }
            break;
        };
        let d = DIRS[k];
        let mut len = 0;
        let mut at = s;
        let want = left.min(sp.seg_len as i64);
        let mut axis = Vec::new();
        while len < want {
            match t.probe(w, own, at) {
                Probe::Free => axis.push((at, None)),
                Probe::OwnLeaf(ls) => axis.push((at, Some(ls))),
                _ => break,
            }
            len += 1;
            at = add3(at, d);
        }
        if len == 0 { break }
        let ni = t.nodes.len();
        let flags = if !terminal && seg == 0 { F_LATERAL } else { 0 };
        t.nodes.push(Node { parent: prev as u16, start: u3(s), dir: k as u8, len: len as u8, order, flags, born: t.year, low: 0, light: 0, q_last: t.nodes[prev].q_last });
        for (cell, leaf) in axis {
            if let Some(ls) = leaf { plan.drops.push(ls); own.remove(&w.idx(cell[0] as usize, cell[1] as usize, cell[2] as usize)); }
            let ws = t.new_spot(w, own, cell, ni, WOOD);
            plan.adds.push((ws, sp.twig_per_cell));
        }
        prev = ni;
        from = t.nodes[ni].end();
        base = unit16(d);
        left -= len;
        seg += 1;
    }
}

/// Pipe model: `wood` µg of new wood shared over the segments by the leaf
/// mass each supports × its length (remainder to the last), rasterised as
/// fill along its axis cells and then outward in rings.
fn wood_plan(w: &World, t: &mut Tree, own: &mut HashMap<usize, usize>, plan: &mut Plan, wood: i64) {
    let n = t.nodes.len();
    let full = w.subs[WOOD as usize].full_mass.0;
    let by = t.spots_by_node(LEAVES);
    let mut lsub: Vec<i64> = (0..n).map(|i| by[i].iter().map(|&s| t.spots[s].mass as i64).sum()).collect();
    for i in (1..n).rev() { if !t.nodes[i].dead() && t.nodes[i].parent != NIL { let p = t.nodes[i].parent as usize; lsub[p] += lsub[i] } }
    let weights: Vec<i128> = (0..n).map(|i| if t.nodes[i].dead() { 0 } else { lsub[i] as i128 * t.nodes[i].len as i128 }).collect();
    let total: i128 = weights.iter().sum();
    if total == 0 { return }
    let last = (0..n).rev().find(|&i| weights[i] > 0).unwrap();
    let mut left = wood;
    let woods = t.spots_by_node(WOOD);
    for i in 0..n {
        if weights[i] == 0 { continue }
        let mut a = if i == last { left } else { (wood as i128 * weights[i] / total) as i64 };
        left -= a;
        if a <= 0 { continue }
        let nd = t.nodes[i];
        let mine: HashMap<[u16; 3], usize> = woods[i].iter().map(|&s| (t.spots[s].cell, s)).collect();
        let len = nd.len as usize;
        // Axis cells first, evenly, up to full.
        let mut axis_spots = Vec::new();
        for k in 0..len {
            let p = nd.axis(k);
            let s = match mine.get(&u3(p)) { Some(&s) => Some(s), None => claim_wood(w, t, own, plan, p, i) };
            if let Some(s) = s { axis_spots.push(s) }
        }
        let per = if axis_spots.is_empty() { 0 } else { a / axis_spots.len() as i64 };
        for &s in &axis_spots {
            let x = per.min((full - t.spots[s].mass as i64).max(0));
            if x > 0 { plan.adds.push((s, x)); a -= x }
        }
        // Then rings round the axis.
        if a > 0 {
            let ax = main_axis(DIRS[nd.dir as usize]);
            'rings: for off in ring(ax) {
                for k in 0..len {
                    if a <= 0 { break 'rings }
                    let p = add3(nd.axis(k), *off);
                    let s = match mine.get(&u3(p)) { Some(&s) => Some(s), None => claim_wood(w, t, own, plan, p, i) };
                    if let Some(s) = s {
                        let room = (full - t.spots[s].mass as i64).max(0);
                        let x = room.min(a);
                        if x > 0 { plan.adds.push((s, x)); a -= x }
                    }
                }
            }
        }
    }
}

/// A cell for node `i`'s wood: free air, or this tree's own leaves (which
/// fall as litter first: a thickening stem pushes its foliage out).
fn claim_wood(w: &World, t: &mut Tree, own: &mut HashMap<usize, usize>, plan: &mut Plan, p: [i64; 3], i: usize) -> Option<usize> {
    match t.probe(w, own, p) {
        Probe::Free => Some(t.new_spot(w, own, p, i, WOOD)),
        Probe::OwnLeaf(ls) => {
            plan.drops.push(ls);
            own.remove(&w.idx(p[0] as usize, p[1] as usize, p[2] as usize));
            Some(t.new_spot(w, own, p, i, WOOD))
        }
        _ => None,
    }
}

/// Takenaka shedding at midsummer: a lateral branch whose light can't pay
/// the upkeep of its leaves and wood counts a bad season; after
/// `shade_years` running it is shed (all its matter falls as litter).
fn shed_plan(t: &mut Tree, plan: &mut Plan, doy: u32) {
    let sp = t.species();
    let n = t.nodes.len();
    let mc = calendar::air_mc(doy);
    let ft = grass::f_temp(mc);
    let q10 = q10_permille(mc);
    let mut lsub = vec![0i64; n];
    let mut wsub = vec![0i64; n];
    let mut qsub: Vec<i64> = t.nodes.iter().map(|x| x.light as i64).collect();
    for s in &t.spots { if (s.node as usize) < n { if s.kind == LEAVES { lsub[s.node as usize] += s.mass as i64 } else { wsub[s.node as usize] += s.mass as i64 } } }
    for i in (1..n).rev() {
        let p = t.nodes[i].parent;
        if p == NIL || t.nodes[i].dead() { continue }
        let p = p as usize;
        lsub[p] += lsub[i]; wsub[p] += wsub[i]; qsub[p] += qsub[i];
    }
    // The tree's mean light per gram of leaf (relative shading, Pałubicki 2009).
    let mean_q = if lsub[0] > 0 { qsub[0] as i128 * 1_000_000 / lsub[0] as i128 } else { 0 };
    let mut shed = vec![false; n];
    for i in 1..n {
        let nd = t.nodes[i];
        if nd.dead() { continue }
        let p = nd.parent as usize;
        if shed[p] { shed[i] = true; continue }
        // Only the base of a branch is judged; and not a shoot born this season.
        if nd.order == 0 || nd.flags & F_LATERAL == 0 || nd.born >= t.year { continue }
        let gross = qsub[i] * sp.lue_x10 * GROSS_X / 10 * ft / 1_000;
        // Upkeep: maintenance plus rebuilding its leaves (4/3 of their mass
        // over a ~150-day season, or over their lifespan for evergreens).
        let rebuild_days = if sp.deciduous { 150 } else { 150 * sp.leafy_years as i64 };
        let upkeep = (lsub[i] * LEAF_RM + wsub[i] * WOOD_RM) / 100_000 * q10 / 1_000 + lsub[i] * 4 / 3 / rebuild_days;
        let rel_dark = lsub[i] == 0 || (qsub[i] as i128 * 1_000_000 / lsub[i] as i128) * 1_000 < mean_q * SHED_REL_PERMILLE as i128;
        if gross < upkeep || rel_dark { t.nodes[i].low = t.nodes[i].low.saturating_add(1) } else { t.nodes[i].low = 0 }
        if t.nodes[i].low >= sp.shade_years { shed[i] = true; t.stats.shed_branches += 1 }
    }
    for i in 0..n { if shed[i] { t.nodes[i].flags |= F_DEAD } }
    for (k, s) in t.spots.iter().enumerate() { if (s.node as usize) < n && shed[s.node as usize] { plan.drops.push(k) } }
}

/// Respires up to `m` µg of reserves (nearest root cells first).
fn respire_reserves(w: &mut World, t: &mut Tree, m: i64, f: &mut Flows) -> i64 {
    let mut left = m;
    let mut got = 0;
    for r in t.roots.iter_mut() {
        if left <= 0 { break }
        let c = left.min(spot_reserve(w, r));
        if c <= 0 { continue }
        let p = us3(r.cell);
        let (fl, gone) = respire_as(w, p, WOOD, c, p);
        f.add(fl);
        if gone == 0 { continue }
        left -= gone;
        got += gone;
    }
    got
}

/// Moves up to `m` µg of reserves into cell `to` as wood.
fn draw_reserves(w: &mut World, t: &mut Tree, to: [usize; 3], m: i64) -> i64 {
    let mut left = m;
    let mut got = 0;
    for r in t.roots.iter_mut() {
        if left <= 0 { break }
        let c = left.min(spot_reserve(w, r));
        if c <= 0 { continue }
        if move_tissue(w, us3(r.cell), to, WOOD, c) { left -= c; got += c }
    }
    got
}

/// A zone cell (rotating from `from`) satisfying `ok`.
fn pick(w: &World, zone: &[[usize; 3]], from: &mut usize, ok: impl Fn(&Cell) -> bool) -> Option<[usize; 3]> {
    if zone.is_empty() { return None }
    for k in 0..zone.len() {
        let p = zone[(*from + k) % zone.len()];
        if ok(w.get(p[0], p[1], p[2])) { *from = (*from + k) % zone.len(); return Some(p) }
    }
    None
}

/// Puts `m` µg of new assimilate into reserves: organic mass of WOOD's
/// composition made from CO₂ and soil water in the root cells.
fn deposit(w: &mut World, t: &mut Tree, plan: &Plan, m: i64, rot: &mut usize, f: &mut Flows) -> i64 {
    let mut left = m;
    let mut got = 0;
    let mut k = 0;
    let mut cand = 0;
    while left > 0 {
        if k == t.roots.len() {
            // A new root cell.
            let Some(&(cell, next)) = plan.new_roots.get(cand) else { break };
            cand += 1;
            if t.roots.iter().any(|r| us3(r.cell) == cell) { continue }
            t.next_root = next;
            // A cell already holding someone's organic surplus isn't free.
            if excess_dry(w, cell) > UG { continue }
            t.roots.push(RootSpot { cell: [cell[0] as u16, cell[1] as u16, cell[2] as u16], roots: 0 });
        }
        let r = t.roots[k];
        k += 1;
        let room = SPOT_CAP - excess_dry(w, us3(r.cell)).max(r.roots as i64);
        if room <= 0 { continue }
        let c = left.min(room);
        let p = us3(r.cell);
        let parts = tissue_parts(&w.subs, WOOD, c);
        if !fits(w, p, parts) { continue }
        let water = fixation_water(parts[VOLATILE] + parts[CHAR]);
        let Some(src) = pick(w, &plan.zone, rot, |cell| cell.water.0 >= water) else { break };
        if let Some(fl) = add_tissue(w, p, WOOD, c, p, src) {
            f.add(fl);
            left -= c;
            got += c;
        }
    }
    got
}

/// The step itself, inside the booked edit.
fn exec(w: &mut World, t: &mut Tree, plan: &Plan, doy: u32, days: i64) -> Flows {
    let sp = t.species();
    let mut f = Flows::default();
    let mc = calendar::air_mc(doy);
    let q10 = q10_permille(mc);
    let ft = grass::f_temp(mc);
    let mut rot = 0usize;

    // Maintenance respiration from reserves.
    let leaf = if t.leaves_on { t.leaf_mass() } else { 0 };
    let rm = ((leaf as i128 * LEAF_RM as i128 + t.root_mass() as i128 * ROOT_RM as i128 + t.wood_mass() as i128 * WOOD_RM as i128) * q10 as i128 * days as i128 / 100_000_000) as i64;
    let got = respire_reserves(w, t, rm, &mut f);
    t.stats.maint += got;
    if got < rm { t.stress_days += days as u32 }
    // Fine roots die (respired: stand-in for decomposers).
    for k in 0..t.roots.len() {
        let r = t.roots[k];
        let d = r.roots as i64 * ROOT_TURN * days / 100_000;
        if d <= 0 { continue }
        let p = us3(r.cell);
        let (fl, gone) = respire_as(w, p, WOOD, d, p);
        f.add(fl);
        t.roots[k].roots -= gone as u32;
    }
    // Assimilation, limited by soil water; transpiration.
    if t.leaves_on && t.apar_j > 0 && ft > 0 {
        let mut gross = t.apar_j * days * sp.lue_x10 * GROSS_X / 10 * ft / 1_000;
        let avail = zone_available(w, &plan.zone);
        let need = gross * sp.transpiration / NPP_X;
        if need > avail { gross = avail * NPP_X / sp.transpiration }
        let dep = deposit(w, t, plan, gross, &mut rot, &mut f);
        let tr = take_zone(w, &plan.zone, dep * sp.transpiration / NPP_X);
        f.vapour_out += tr;
        t.stats.transpired += tr;
        t.stats.gross += dep;
        t.npp_year += dep;
    }
    // Litter: whole cells of falling tissue go to the ground layer below
    // (into grass or leaf litter there; air becomes a litter cell of the
    // tissue's kind), else into the top soil cell.
    for &s in &plan.drops {
        let sp_ = t.spots[s];
        let p = us3(sp_.cell);
        let cell = *w.get(p[0], p[1], p[2]);
        t.spots[s].mass = 0;
        if cell.substance != sp_.kind { continue }
        let parts = [cell.solid[0].0, cell.solid[1].0, cell.solid[2].0];
        let Some(land) = plan.landing.get(&s) else { continue };
        let Some(&to) = land.iter().find(|&&q| lands(w, q, parts, sp_.kind)) else { continue };
        {
            let c = w.get_mut(p[0], p[1], p[2]);
            c.solid = [Mass(0); 3];
            f.vapour_out += c.water.0;
            c.water.0 = 0;
            c.substance = NONE;
        }
        let tc = w.get_mut(to[0], to[1], to[2]);
        if tc.substance == NONE { tc.substance = sp_.kind }
        for k in 0..3 { tc.solid[k].0 += parts[k] }
        t.stats.litter += parts[0] + parts[1] + parts[2];
    }
    // Building: twigs and leaves, then wood.
    for &(s, d) in &plan.adds {
        let total = t.reserve(w);
        let sp_ = t.spots[s];
        let p = us3(sp_.cell);
        let c = *w.get(p[0], p[1], p[2]);
        if !(c.substance == sp_.kind || (c.substance == NONE && c.solid_mass().0 == 0 && c.water.0 == 0)) { continue }
        let d = d.min(total * 3 / 4);
        if d <= 0 { break }
        if sp_.kind == WOOD {
            w.get_mut(p[0], p[1], p[2]).substance = WOOD;
            let moved = draw_reserves(w, t, p, d);
            let gr = respire_reserves(w, t, moved / 3, &mut f);
            t.stats.growth_resp += gr;
            t.spots[s].mass += moved as u32;
        } else {
            let parts = tissue_parts(&w.subs, LEAVES, d);
            let water = fixation_water(parts[VOLATILE] + parts[CHAR]);
            let Some(wsrc) = pick(w, &plan.zone, &mut rot, |cell| cell.water.0 >= water) else { continue };
            let Some(msrc) = pick(w, &plan.zone, &mut rot, |cell| cell.solid[MINERAL].0 >= parts[MINERAL] * 50) else { continue };
            w.get_mut(p[0], p[1], p[2]).substance = LEAVES;
            if let Some(fl) = add_tissue(w, p, LEAVES, d, msrc, wsrc) {
                f.add(fl);
                let gr = respire_reserves(w, t, d * 4 / 3, &mut f);
                t.stats.growth_resp += (gr - d).max(0);
                t.spots[s].mass += d as u32;
            }
        }
        // Nothing built: the cell stays air.
        let c = w.get_mut(p[0], p[1], p[2]);
        if c.solid_mass().0 == 0 && c.water.0 == 0 { c.substance = NONE }
    }
    // Roots grow from reserves in place (25 % respired).
    let mut left = plan.root_add;
    for k in 0..t.roots.len() {
        if left <= 0 { break }
        let r = t.roots[k];
        let c = left.min(spot_reserve(w, &r));
        if c <= 0 { continue }
        let p = us3(r.cell);
        let (fl, gone) = respire_as(w, p, WOOD, c / 4, p);
        f.add(fl);
        t.stats.growth_resp += gone;
        t.roots[k].roots += (c - c / 4) as u32;
        left -= c;
    }
    // Live tissue holds water from the soil (moisture of its substance).
    if plan.moisten {
        let mut want = Vec::with_capacity(t.spots.len());
        let mut need = 0i64;
        for s in &t.spots {
            if s.mass == 0 { want.push(0); continue }
            let p = us3(s.cell);
            let c = w.get(p[0], p[1], p[2]);
            if c.substance != s.kind { want.push(0); continue }
            let target = (s.mass as i64 * w.subs[s.kind as usize].typical_moisture / 1_000).min(c.water_capacity(&w.subs).0);
            let have = c.water.0;
            if have > target {
                f.vapour_out += have - target;
                w.get_mut(p[0], p[1], p[2]).water.0 = target;
                want.push(0);
            } else { want.push(target - have); need += target - have }
        }
        let mut got = take_zone(w, &plan.zone, need);
        for (k, s) in t.spots.iter().enumerate() {
            if got <= 0 { break }
            let x = want[k].min(got);
            if x > 0 { let p = us3(s.cell); w.get_mut(p[0], p[1], p[2]).water.0 += x; got -= x }
        }
    }
    f
}
