//! Trees and shrubs: a self-organising branch graph whose matter is cells.
//!
//! Design note §2.1–2.2, tree-architecture.md §4 (Pałubicki et al. 2009 with
//! LIGNUM-style booking), ecophysiology.md "Implications" and §6 (seeds).
//!
//! - A [`Tree`] holds **no conserved quantity and no cell lists**. Its wood
//!   is WOOD cells (a thin branch is a WOOD cell at a low fill share), its
//!   leaves LEAVES cells around young shoots, its roots and reserves organic
//!   mass of WOOD's composition in SOIL cells. Which cells are whose is
//!   *re-derived* by rasterising the graph: a node's footprint is its axis
//!   cells, the ring positions it has claimed round them, and the leaf-clump
//!   positions it has claimed round its tip (a count and a skip mask each).
//!   Masses are read from those cells, so fire, browsing or cutting show up
//!   as lost tissue. Root cells are the first `next_root` of a fixed offset
//!   list round the base, less a skip mask.
//! - Every change to cells goes through [`crate::book::clock_edit`]; all
//!   arithmetic is integer; randomness is [`fv_core::rng::hash`].
//! - A cell holds one tree's tissue of one kind: a bud or a ring refuses any
//!   cell that isn't empty air or this tree's own leaves (which it drops).
//!
//! The yearly cycle (temperate calendar, [`crate::calendar`]):
//! - **Leaf-out** (air ≥ 8 °C in spring): buds extend by an extended
//!   Borchert–Honda split of a vigour paid from reserves; deciduous shoots
//!   re-leaf, evergreens drop needles older than their lifespan.
//! - **Every few days**: absorbed PAR × LUE × temperature, limited by soil
//!   water in the root zone, goes into reserves (organic mass in root soil
//!   cells); transpiration leaves as vapour; maintenance respiration (leaves,
//!   fine roots, live sapwood, Q10 = 2) is paid from reserves.
//! - **Summer builds**: reserves above a buffer go to leaves, fine roots
//!   (functional balance), wood (pipe model) and more roots, with 25 %
//!   growth respiration.
//! - **Midsummer**: Takenaka shedding; above the node budget the weakest
//!   branches go too.
//! - **Autumn**: deciduous leaves fall as litter; mature trees set seed
//!   (see [`disperse`]).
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
/// Days between measurements of the leaves' light while leaves are out, by
/// default (see `Flora::tree_light_every`): the engine's own radiation is
/// costly, and between measurements the light follows the calendar's PAR.
pub const LIGHT_EVERY: u32 = 30;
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
/// Seed set, once a year after this day.
pub const SEED_DOY: u32 = 260;
/// Gross assimilate per unit of the species' (net) LUE: `NPP_X` (2) for
/// NPP/GPP ≈ 0.5 (Waring 1998), × `LIGHT_CATCH_X`, a **labelled stand-in**
/// for the engine's LEAVES optics: σ 6000/m at 0.3 % solid gives ~0.009 m²
/// of one-sided leaf area per 3 g, an LMA of ~330 g/m² against ~70 for oak
/// (Wright et al. 2004), so a gram of engine leaf catches ~1/4.7 of the
/// light a gram of real oak leaf does. 4 is that ratio rounded down. Set it
/// to 1 once the LEAVES row carries a real LMA.
pub const LIGHT_CATCH_X: i64 = 4;
/// The part of the gross factor that is NPP/GPP (water use is per unit of NPP).
pub const NPP_X: i64 = 2;
pub const GROSS_X: i64 = NPP_X * LIGHT_CATCH_X;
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
/// Most organic surplus (roots + reserves) a tree keeps in one soil cell, µg.
pub const SPOT_CAP: i64 = 100 * UG;
/// A branch whose light per gram of leaf is below this share of the tree's
/// mean (per mille) counts a bad season, as one that can't pay its upkeep.
pub const SHED_REL_PERMILLE: i64 = 500;
/// Root mass kept per unit of leaf mass, per mille (functional balance).
pub const ROOT_PER_LEAF: i64 = 1_500;
/// Share of spare reserves spent at leaf-out, per mille.
pub const FLUSH_PERMILLE: i64 = 850;
/// The node budget: above 9/10 of it the weakest branches are shed at
/// midsummer, and buds stop adding nodes at it.
pub const MAX_NODES: usize = 800;
/// Leaf-clump positions a node can claim (of [`clump`]'s order).
pub const CLUMP_MAX: u8 = 32;
/// Ring positions round a segment's axis (of [`ring`]'s order).
pub const RING_MAX: u8 = 24;
/// Seed set: share of the season's assimilate, per mille (ecophysiology §6: 2 %).
pub const SEED_PERMILLE: i64 = 20;
/// Most seed cohorts one tree spreads in a year.
pub const SEED_COHORTS: i64 = 32;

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
fn scale3(a: [i64; 3], k: i64) -> [i64; 3] { [a[0] * k, a[1] * k, a[2] * k] }
fn p3(p: [u16; 3]) -> [i64; 3] { [p[0] as i64, p[1] as i64, p[2] as i64] }
fn us(p: [i64; 3]) -> [usize; 3] { [p[0] as usize, p[1] as usize, p[2] as usize] }
/// The axis a direction runs mostly along (z first on ties).
fn main_axis(d: [i64; 3]) -> usize { if d[2] != 0 { 2 } else if d[0] != 0 { 0 } else { 1 } }

/// Soil cells for roots, nearest first: (dx, dy, depth). Depth 0, the top
/// soil cell, is the grass's (its roots and litter) and the seed bed's:
/// trees root below it.
fn root_offsets() -> &'static [[i64; 3]] {
    static O: OnceLock<Vec<[i64; 3]>> = OnceLock::new();
    O.get_or_init(|| {
        let mut v = Vec::new();
        for dz in 1..grass::ROOT_CELLS as i64 { for dy in -12..=12i64 { for dx in -12..=12i64 { v.push([dx, dy, dz]) } } }
        v.sort_by_key(|o| o[0] * o[0] + o[1] * o[1] + 4 * o[2] * o[2]);
        v
    })
}
/// Lateral root spread against crown radius: tree roots typically reach
/// 1.5–3 × the crown's radius (Stone & Kalisz 1991, *For. Ecol. Manage.*
/// 46:59–102; Gilman 1988, *J. Arboric.* 14:85–89); we take 2 ×.
pub const ROOT_SPREAD_X: i64 = 2;
/// The widest water zone, cells (3 m): a cost bound, reached by a crown
/// 1.5 m in radius. Past it a tree's
/// rain catch stops growing.
pub const ROOT_SPREAD_MAX: i64 = 30;
/// Columns of the water zone, nearest first.
fn disc() -> &'static [[i64; 2]] {
    static O: OnceLock<Vec<[i64; 2]>> = OnceLock::new();
    O.get_or_init(|| {
        let m = ROOT_SPREAD_MAX;
        let mut v = Vec::new();
        for dy in -m..=m { for dx in -m..=m { if dx * dx + dy * dy <= m * m { v.push([dx, dy]) } } }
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
            v.truncate(CLUMP_MAX as usize);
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
/// for steering buds, and ground light for germination.
const SKY: [[i64; 3]; 7] = [[0, 0, 65_536], [53_687, 0, 37_591], [26_843, 46_495, 37_591], [-26_843, 46_495, 37_591], [-53_687, 0, 37_591], [-26_843, -46_495, 37_591], [26_843, -46_495, 37_591]];

/// The share of open sky light reaching cell `p`, per mille (the 7 sky beams).
pub fn sky_permille(w: &World, p: [usize; 3]) -> i64 {
    let s: u128 = SKY.iter().map(|d| light::reach(w, p, *d) as u128).sum();
    (s * 1_000 / (7u128 << 32)) as i64
}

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
/// Apical control of a young excurrent stem, /256.
pub const EXCURRENT_LAMBDA: i128 = 200;
/// Longest segment a merge of straight old chains makes, cells.
pub const MERGE_MAX: u8 = 10;
pub const F_MERGED: u8 = 8;

/// One segment of the branch graph: 1–5 cells along one of 26 directions.
/// Its cells are derived: it starts `1 + hops` cells from its parent's last
/// axis cell (the tree's base for the first node) along `dir`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub parent: u16,
    pub born: u16,
    /// Own wood stepped over before its first cell (a thick parent's rings).
    pub hops: u8,
    pub dir: u8,
    pub len: u8,
    /// Branch order (0: the stem); follows from `F_LATERAL` along the graph.
    pub order: u8,
    pub flags: u8,
    /// Seasons running its branch couldn't pay its upkeep (Takenaka).
    pub low: u8,
    /// Ring positions claimed round its axis, and which of them it skipped.
    pub rings: u8,
    /// Leaf-clump positions claimed round its tip, and which it skipped.
    pub leaf_n: u8,
    pub ring_skip: u32,
    pub leaf_skip: u32,
    /// PAR its leaves absorbed a day at the last refresh with leaves on, J
    /// (kept through a leafless winter: it steers next spring's growth).
    pub q: u32,
}

impl Node {
    pub fn dead(&self) -> bool { self.flags & F_DEAD != 0 }
}

/// Seed lying in the soil bank: organic mass in the top soil cell `cell`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Seed { pub cell: [u16; 3], pub species: u8, pub age: u8, pub mass: u32 }

/// Running totals, µg (reporting only: not saved, nothing depends on them).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct TreeStats { pub gross: i64, pub maint: i64, pub growth_resp: i64, pub transpired: i64, pub litter: i64, pub shed_branches: u32, pub npp_last: i64, pub seed_set: i64, pub pruned: u32 }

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
    /// Root mass and reserve (starch) mass, µg: plant state, kept explicitly
    /// (WO22's rot decays soil humus below any "base share", so they can't be
    /// read as the soil's organic surplus). Both are organic mass of WOOD's
    /// composition in the root cells, capped by the organic matter those
    /// cells hold.
    pub roots: i64,
    pub reserve: i64,
    /// Root cells: the first `next_root` of [`root_offsets`] that have soil,
    /// less those in `root_skip` (already someone's when reached).
    pub next_root: u32,
    pub root_skip: Vec<u64>,
    pub pending: u32,
    pub light_age: u32,
    pub last_doy: u32,
    pub leaves_on: bool,
    /// `year + 1` of the last leaf-out, shedding check, seed set.
    pub flushed: u16,
    pub checked: u16,
    pub seeded: u16,
    pub last_build: u32,
    /// Assimilate made this season, µg (sets next spring's shoot budget).
    pub npp_year: i64,
    pub stress_days: u32,
    pub stress_years: u8,
    /// Day of year the nodes' light was measured on (their `q` is scaled by
    /// the day's PAR against that day's until the next measurement).
    pub q_doy: u16,
    /// PAR the leaves absorb a day, J (Σ node light × the day's PAR ratio;
    /// derived, not saved).
    pub apar_j: i64,
    pub stats: TreeStats,
}

/// What lies in a cell, for a growing tree: free air, this tree's own
/// tissue (node, kind, position: 255 for an axis cell), or anything else.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Probe { Free, Own(u16, u8, u8), Blocked }

/// The cells each node occupies (derived from the graph).
type Own = HashMap<usize, (u16, u8, u8)>;

/// Cells a segment grows in once the graph has this many nodes: 2–5
/// (coarser as the tree grows, so a mature tree stays within the budget).
pub fn seg_len(sp: &Species, nodes: usize) -> i64 { (sp.seg_len as i64 + nodes as i64 / 150).min(5) }

/// Leaf mass node `i` carries when fully leafed, µg: its length × the
/// species' leaf per shoot cell, × the coarsening factor (as segments grow
/// coarser each node stands for proportionally more twigs and leaves).
fn leaf_target(t: &Tree, i: usize) -> i64 {
    let sp = t.species();
    t.nodes[i].len as i64 * sp.leaf_per_cell * seg_len(sp, t.nodes.len()) / sp.seg_len.max(1) as i64
}

impl Tree {
    pub fn species(&self) -> &'static Species { &SPECIES[self.species as usize] }
    pub fn live_nodes(&self) -> usize { self.nodes.iter().filter(|n| !n.dead()).count()  }

    /// First axis cell of each node.
    pub fn starts(&self) -> Vec<[i64; 3]> {
        let mut s = Vec::with_capacity(self.nodes.len());
        for n in &self.nodes {
            let from = if n.parent == NIL { p3(self.base) } else { let p = &self.nodes[n.parent as usize]; add3(s[n.parent as usize], scale3(DIRS[p.dir as usize], p.len as i64 - 1)) };
            s.push(add3(from, scale3(DIRS[n.dir as usize], 1 + n.hops as i64)));
        }
        s
    }
    fn axis(&self, starts: &[[i64; 3]], i: usize, k: usize) -> [i64; 3] { add3(starts[i], scale3(DIRS[self.nodes[i].dir as usize], k as i64)) }
    fn end(&self, starts: &[[i64; 3]], i: usize) -> [i64; 3] { self.axis(starts, i, self.nodes[i].len as usize - 1) }

    /// Node `i`'s wood cells: axis (position 255), then claimed rings.
    fn wood_cells(&self, starts: &[[i64; 3]], i: usize, out: &mut Vec<([i64; 3], u8)>) {
        let n = &self.nodes[i];
        for k in 0..n.len as usize { out.push((self.axis(starts, i, k), 255)) }
        let rg = ring(main_axis(DIRS[n.dir as usize]));
        for r in 0..n.rings as usize {
            if n.ring_skip >> r & 1 != 0 { continue }
            for k in 0..n.len as usize { out.push((add3(self.axis(starts, i, k), rg[r]), r as u8)) }
        }
    }
    /// Node `i`'s joints: the cells it stepped over from its parent's last
    /// axis cell to its first (`hops`), and, where it runs diagonally (so
    /// consecutive axis cells share only an edge or a corner, and the
    /// engine's bonds join faces only), a cell on the face path between
    /// each two (stepping x, then y, then z). Wood there makes the branch
    /// one bonded piece with its parent (see [`bond_structure`]).
    fn joint_cells(&self, starts: &[[i64; 3]], i: usize, out: &mut Vec<[i64; 3]>) {
        let n = &self.nodes[i];
        let d = DIRS[n.dir as usize];
        let nz = d.iter().filter(|v| **v != 0).count();
        let mut a = add3(starts[i], scale3(d, -(1 + n.hops as i64)));
        // The cells it stepped over to start (a thick parent's wood, which
        // may since have gone) join it to its parent too.
        for k in 1..=n.hops as i64 { out.push(add3(a, scale3(d, k))) }
        if nz < 2 { return }
        for _ in 0..(n.hops as usize + n.len as usize) {
            let mut c = a;
            let mut k = 0;
            for ax in 0..3 { if d[ax] != 0 { c[ax] += d[ax]; k += 1; if k < nz { out.push(c) } } }
            a = add3(a, d);
        }
    }
    /// Node `i`'s claimed leaf cells.
    fn leaf_cells(&self, starts: &[[i64; 3]], i: usize, out: &mut Vec<([i64; 3], u8)>) {
        let n = &self.nodes[i];
        let e = self.end(starts, i);
        let cl = clump(n.dir);
        for p in 0..n.leaf_n as usize { if n.leaf_skip >> p & 1 == 0 { out.push((add3(e, cl[p]), p as u8)) } }
    }
    /// Every cell the tree occupies, by owner, derived from the graph in a
    /// fixed order: all axis cells first, then claimed ring positions in
    /// node order, then claimed leaf positions; a cell already taken is
    /// skipped (so a lateral's axis beside a thick parent stays the
    /// lateral's). Returns the map and each node's cells.
    fn footprint(&self, w: &World, starts: &[[i64; 3]]) -> (Own, Vec<Vec<([i64; 3], u8)>>) {
        let mut m = Own::new();
        let mut per: Vec<Vec<([i64; 3], u8)>> = vec![Vec::new(); self.nodes.len()];
        let put = |m: &mut Own, per: &mut Vec<Vec<([i64; 3], u8)>>, i: usize, c: [i64; 3], kind: u8, pos: u8| {
            if !w.inside(c[0], c[1], c[2]) { return }
            let k = w.idx(c[0] as usize, c[1] as usize, c[2] as usize);
            if m.contains_key(&k) { return }
            m.insert(k, (i as u16, kind, pos));
            per[i].push((c, kind));
        };
        for i in 0..self.nodes.len() {
            if self.nodes[i].dead() { continue }
            for k in 0..self.nodes[i].len as usize { put(&mut m, &mut per, i, self.axis(starts, i, k), WOOD, 255) }
        }
        // Joints (position 254), where they are free or hold wood.
        let mut jv = Vec::new();
        for i in 0..self.nodes.len() {
            if self.nodes[i].dead() { continue }
            jv.clear();
            self.joint_cells(starts, i, &mut jv);
            for &c in &jv {
                if !w.inside(c[0], c[1], c[2]) { continue }
                let cell = w.get(c[0] as usize, c[1] as usize, c[2] as usize);
                let free = cell.substance == NONE && cell.solid_mass().0 == 0 && cell.water.0 == 0;
                if free || is_kind(cell.substance, WOOD) { put(&mut m, &mut per, i, c, WOOD, 254) }
            }
        }
        let mut v = Vec::new();
        for i in 0..self.nodes.len() {
            if self.nodes[i].dead() { continue }
            v.clear();
            self.wood_cells(starts, i, &mut v);
            for &(c, pos) in &v { if pos != 255 { put(&mut m, &mut per, i, c, WOOD, pos) } }
        }
        for i in 0..self.nodes.len() {
            if self.nodes[i].dead() { continue }
            v.clear();
            self.leaf_cells(starts, i, &mut v);
            for &(c, pos) in &v { put(&mut m, &mut per, i, c, LEAVES, pos) }
        }
        (m, per)
    }
    fn own_map(&self, w: &World, starts: &[[i64; 3]]) -> Own { self.footprint(w, starts).0 }
    /// Leaf and wood mass of each node, read from its cells (µg).
    pub fn node_masses(&self, w: &World, starts: &[[i64; 3]]) -> (Vec<i64>, Vec<i64>) {
        let (_, per) = self.footprint(w, starts);
        let mut l = vec![0; self.nodes.len()];
        let mut wd = vec![0; self.nodes.len()];
        for (i, cells) in per.iter().enumerate() {
            for &(c, k) in cells { if k == LEAVES { l[i] += mass_as(w, c, LEAVES) } else { wd[i] += mass_as(w, c, WOOD) } }
        }
        (l, wd)
    }
    pub fn leaf_mass(&self, w: &World) -> i64 { self.node_masses(w, &self.starts()).0.iter().sum() }
    pub fn wood_mass(&self, w: &World) -> i64 { self.node_masses(w, &self.starts()).1.iter().sum() }
    /// Every tissue cell it holds, with its kind (cells holding it now).
    fn tissue(&self, w: &World, starts: &[[i64; 3]]) -> Vec<([i64; 3], u8)> {
        let (_, per) = self.footprint(w, starts);
        per.into_iter().flatten().filter(|&(c, k)| mass_as(w, c, k) > 0).collect()
    }
    /// The ground its crown covers, cells (its crown projection): the
    /// columns under its live shoots and leaf clumps (from the graph
    /// alone, no cells read). At least the stem's own.
    pub fn crown_area_cells(&self) -> i64 {
        let starts = self.starts();
        let mut under: Vec<[i64; 2]> = Vec::new();
        let mut v = Vec::new();
        for i in 0..self.nodes.len() {
            if self.nodes[i].dead() { continue }
            for k in 0..self.nodes[i].len as usize { let c = self.axis(&starts, i, k); under.push([c[0], c[1]]) }
            v.clear();
            self.leaf_cells(&starts, i, &mut v);
            for (c, _) in &v { under.push([c[0], c[1]]) }
        }
        under.sort_unstable();
        under.dedup();
        under.len().max(1) as i64
    }
    /// Radius, cells, of a disc of its crown's area (rounded up).
    pub fn crown_radius_cells(&self) -> i64 { calendar::isqrt(self.crown_area_cells() * 1_000 / 3_142 - 1) + 1 }
    /// Height of the highest cell it holds above the soil top, cells.
    pub fn height_cells(&self, w: &World) -> i64 { self.tissue(w, &self.starts()).iter().map(|(c, _)| c[2] - self.base[2] as i64).max().unwrap_or(0) }
    /// Crown base above the soil top, cells: the height below which 5 % of
    /// its leaf mass lies.
    pub fn crown_base_cells(&self, w: &World) -> i64 {
        let mut v: Vec<(i64, i64)> = self.tissue(w, &self.starts()).iter().filter(|(_, k)| *k == LEAVES).map(|(c, _)| (c[2] - self.base[2] as i64, mass_as(w, *c, LEAVES))).collect();
        v.sort_unstable();
        let total: i64 = v.iter().map(|x| x.1).sum();
        let mut acc = 0;
        for (h, m) in v { acc += m; if acc * 20 >= total { return h } }
        0
    }
    /// Stem diameter, mm, at `h` cells above the soil top: the thickest
    /// single segment crossing that layer (its wood there as one disc).
    /// A tree forked below `h` reports its thickest stem.
    pub fn stem_diameter_mm(&self, w: &World, h: i64) -> i64 {
        let z = self.base[2] as i64 + h;
        let full = w.subs[WOOD as usize].full_mass.0;
        let (_, per) = self.footprint(w, &self.starts());
        let m = per.iter().map(|cells| cells.iter().filter(|(c, k)| *k == WOOD && c[2] == z).map(|(c, _)| mass_as(w, *c, WOOD)).sum::<i64>()).max().unwrap_or(0);
        calendar::isqrt(m * (CELL_MM * CELL_MM) / full * 4_000 / 3_142)
    }
    /// Its root cells, nearest first.
    pub fn root_cells(&self, w: &World, cols: &[Column], col_at: &[u32]) -> Vec<[usize; 3]> {
        let offs = root_offsets();
        let mut v = Vec::new();
        for k in 0..(self.next_root as usize).min(offs.len()) {
            if self.root_skip.get(k / 64).map_or(false, |b| b >> (k % 64) & 1 != 0) { continue }
            if let Some(c) = root_cell(w, cols, col_at, self.base, offs[k]) { v.push(c) }
        }
        v
    }
    /// Its reserves, µg (explicit state; the arguments are kept for callers).
    pub fn reserve(&self, _w: &World, _cols: &[Column], _col_at: &[u32]) -> i64 { self.reserve }
    /// Its root and reserve mass in each of its root cells (an even share;
    /// remainder to the first), µg.
    pub fn per_root_cell(&self, w: &World, cols: &[Column], col_at: &[u32]) -> Vec<([usize; 3], i64)> {
        let rc = self.root_cells(w, cols, col_at);
        let n = rc.len().max(1) as i64;
        let all = self.roots + self.reserve;
        rc.iter().enumerate().map(|(k, c)| (*c, all / n + if k == 0 { all % n } else { 0 })).collect()
    }
    /// Bytes this tree takes in memory (struct and heap).
    pub fn memory_bytes(&self) -> usize {
        std::mem::size_of::<Tree>() + self.nodes.capacity() * std::mem::size_of::<Node>() + self.root_skip.capacity() * 8
    }

    /// Which nodes carry leaves: shoots younger than the species' leafy
    /// years, and every shoot tip (a bud always leafs out).
    fn leafy_set(&self) -> Vec<bool> {
        let mut tip = vec![true; self.nodes.len()];
        for n in &self.nodes { if n.parent != NIL && !n.dead() { tip[n.parent as usize] = false } }
        self.nodes.iter().enumerate().map(|(i, n)| !n.dead() && (tip[i] || self.year.saturating_sub(n.born) < self.species().leafy_years)).collect()
    }
    fn children(&self) -> Vec<Vec<usize>> {
        let mut v = vec![Vec::new(); self.nodes.len()];
        for (i, n) in self.nodes.iter().enumerate() { if n.parent != NIL && !n.dead() { v[n.parent as usize].push(i) } }
        v
    }
    /// Maintenance respiration a day at 20 °C, µg.
    fn rm_day(leaf: i64, wood: i64, roots: i64) -> i64 {
        ((leaf as i128 * LEAF_RM as i128 + roots as i128 * ROOT_RM as i128 + wood as i128 * WOOD_RM as i128) / 100_000) as i64
    }

    /// Reads its cells back: claimed leaf or ring cells that no longer hold
    /// its tissue are given up; roots can't exceed what the soil holds.
    /// Changes no matter.
    pub fn sync(&mut self, w: &World, rc: &[[usize; 3]]) {
        let starts = self.starts();
        for i in 0..self.nodes.len() {
            if self.nodes[i].dead() { continue }
            let mut v = Vec::new();
            self.leaf_cells(&starts, i, &mut v);
            for (c, p) in v { if mass_as(w, c, LEAVES) == 0 { self.nodes[i].leaf_skip |= 1 << p } }
        }
        // Roots and reserves can't exceed the organic matter their cells hold
        // (rot or fire may have taken some): scale both down if they do.
        let have: i64 = rc.iter().map(|p| organic_dry(w, *p)).sum();
        let mine = self.roots + self.reserve;
        if mine > have {
            self.roots = (self.roots as i128 * have as i128 / mine as i128) as i64;
            self.reserve = (self.reserve as i128 * have as i128 / mine as i128) as i64;
        }
        self.apar_j = if self.leaves_on { self.nodes.iter().filter(|n| !n.dead()).map(|n| n.q as i64).sum() } else { 0 };
    }

    /// Absorbed PAR on day `doy`: the measured light × the day's PAR against
    /// the measurement day's (the crown's geometry changes slowly; the
    /// calendar's light doesn't).
    fn apar_on(&self, doy: u32) -> i64 {
        let then = calendar::par_j(self.q_doy as u32).max(1);
        (self.apar_j as i128 * calendar::par_j(doy) as i128 / then as i128) as i64
    }

    /// Whether its leaf light wants refreshing on day `doy` (leaves out, and
    /// `every` days old (new leaves come due at once) or the midsummer
    /// shedding check is due).
    pub fn light_due(&self, doy: u32, every: u32) -> bool {
        self.alive && self.leaves_on && (self.light_age >= every || (doy >= CHECK_DOY && self.checked != self.year + 1 && self.flushed == self.year + 1))
    }
    /// The leaf cells a light refresh measures (up to four per node, evenly
    /// spaced through its clump), and per node (node, its leaf cells, samples).
    pub fn light_samples(&self, w: &World) -> (Vec<[usize; 3]>, Vec<(u16, u32, u32)>) {
        let starts = self.starts();
        let (_, per) = self.footprint(w, &starts);
        let mut cells = Vec::new();
        let mut meta = Vec::new();
        for (i, list) in per.iter().enumerate() {
            let v: Vec<[i64; 3]> = list.iter().filter(|(c, k)| *k == LEAVES && mass_as(w, *c, LEAVES) > 0).map(|(c, _)| *c).collect();
            if v.is_empty() { continue }
            let n = v.len();
            let samples = n.min(4);
            for k in 0..samples { cells.push(us(v[k * n / samples])) }
            meta.push((i as u16, n as u32, samples as u32));
        }
        (cells, meta)
    }
    /// Takes the measured daily PAR of the cells [`Tree::light_samples`]
    /// gave (J/day each, from the engine's own radiation: ruling R2, plan A)
    /// as each node's light, scaled to its cell count. Nodes without leaves
    /// keep their last light.
    pub fn apply_light(&mut self, meta: &[(u16, u32, u32)], got: &[i64], doy: u32) {
        self.q_doy = doy as u16;
        let mut at = 0;
        let mut total = 0i64;
        for &(i, n, samples) in meta {
            let sum: i64 = got[at..at + samples as usize].iter().sum();
            at += samples as usize;
            let l = (sum * n as i64 / samples.max(1) as i64).clamp(0, u32::MAX as i64);
            self.nodes[i as usize].q = l as u32;
            total += l;
        }
        self.apar_j = total;
        self.light_age = 0;
    }
    /// Every cell its graph claims (world indices), holding its tissue or not.
    pub fn claimed_cells(&self, w: &World) -> Vec<usize> { self.footprint(w, &self.starts()).0.into_keys().collect() }
    /// Its WOOD cells holding wood now.
    pub fn wood_cells_now(&self, w: &World) -> Vec<[usize; 3]> {
        self.tissue(w, &self.starts()).into_iter().filter(|(_, k)| *k == WOOD).map(|(c, _)| us(c)).collect()
    }

    fn probe(&self, w: &World, own: &Own, p: [i64; 3]) -> Probe {
        if !w.inside(p[0], p[1], p[2]) { return Probe::Blocked }
        let i = w.idx(p[0] as usize, p[1] as usize, p[2] as usize);
        if let Some(&(n, k, pos)) = own.get(&i) { return Probe::Own(n, k, pos) }
        let c = w.get(p[0] as usize, p[1] as usize, p[2] as usize);
        if c.substance == NONE && c.solid_mass().0 == 0 && c.water.0 == 0 { Probe::Free } else { Probe::Blocked }
    }

    /// A deterministic byte encoding for checkpoints and hashing. Leaves
    /// out what is re-derived from cells (all masses, reserves, `apar_j`)
    /// and the report-only stats.
    pub fn encode(&self, out: &mut Vec<u8>) {
        let u16_ = |o: &mut Vec<u8>, v: u16| o.extend_from_slice(&v.to_le_bytes());
        let u32_ = |o: &mut Vec<u8>, v: u32| o.extend_from_slice(&v.to_le_bytes());
        out.push(4); // format version
        out.push(self.species);
        u32_(out, self.id);
        out.extend_from_slice(&self.seed.to_le_bytes());
        for v in self.base { u16_(out, v) }
        out.push(self.alive as u8);
        out.push(match self.death { None => 0, Some(Death::Background) => 1, Some(Death::Starvation) => 2 });
        u32_(out, self.age_days);
        u16_(out, self.year);
        out.extend_from_slice(&self.roots.to_le_bytes());
        out.extend_from_slice(&self.reserve.to_le_bytes());
        u32_(out, self.next_root);
        out.push(self.root_skip.len() as u8);
        for b in &self.root_skip { out.extend_from_slice(&b.to_le_bytes()) }
        u32_(out, self.pending);
        u32_(out, self.light_age);
        u16_(out, self.q_doy);
        u16_(out, self.last_doy as u16);
        out.push(self.leaves_on as u8);
        u16_(out, self.flushed);
        u16_(out, self.checked);
        u16_(out, self.seeded);
        u32_(out, self.last_build);
        out.extend_from_slice(&self.npp_year.to_le_bytes());
        u32_(out, self.stress_days);
        out.push(self.stress_years);
        u16_(out, self.nodes.len() as u16);
        for n in &self.nodes {
            u16_(out, n.parent);
            u16_(out, n.born);
            out.extend_from_slice(&[n.hops, n.dir, n.len, n.order, n.flags, n.low, n.rings, n.leaf_n]);
            u32_(out, n.ring_skip);
            u32_(out, n.leaf_skip);
            u32_(out, n.q);
        }
    }

    /// Reads a tree written by [`Tree::encode`]; returns it and the bytes used.
    pub fn decode(b: &[u8]) -> Option<(Tree, usize)> {
        let mut at = 0usize;
        macro_rules! take { ($n:expr) => {{ let s = b.get(at..at + $n)?; at += $n; s }} }
        let u16_ = |s: &[u8]| u16::from_le_bytes([s[0], s[1]]);
        let u32_ = |s: &[u8]| u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
        let i64_ = |s: &[u8]| i64::from_le_bytes(s.try_into().unwrap());
        if take!(1)[0] != 4 { return None }
        let species = take!(1)[0];
        if species as usize >= SPECIES.len() { return None }
        let id = u32_(take!(4));
        let seed = u64::from_le_bytes(take!(8).try_into().ok()?);
        let base = [u16_(take!(2)), u16_(take!(2)), u16_(take!(2))];
        let alive = take!(1)[0] != 0;
        let death = match take!(1)[0] { 0 => None, 1 => Some(Death::Background), _ => Some(Death::Starvation) };
        let age_days = u32_(take!(4));
        let year = u16_(take!(2));
        let roots = i64_(take!(8));
        let reserve = i64_(take!(8));
        let next_root = u32_(take!(4));
        let nskip = take!(1)[0] as usize;
        let mut root_skip = Vec::with_capacity(nskip);
        for _ in 0..nskip { root_skip.push(u64::from_le_bytes(take!(8).try_into().ok()?)) }
        let pending = u32_(take!(4));
        let light_age = u32_(take!(4));
        let q_doy = u16_(take!(2));
        let last_doy = u16_(take!(2)) as u32;
        let leaves_on = take!(1)[0] != 0;
        let flushed = u16_(take!(2));
        let checked = u16_(take!(2));
        let seeded = u16_(take!(2));
        let last_build = u32_(take!(4));
        let npp_year = i64_(take!(8));
        let stress_days = u32_(take!(4));
        let stress_years = take!(1)[0];
        let n = u16_(take!(2)) as usize;
        let mut nodes = Vec::with_capacity(n);
        for i in 0..n {
            let parent = u16_(take!(2));
            let born = u16_(take!(2));
            let f = take!(8);
            let (hops, dir, len, order, flags, low, rings, leaf_n) = (f[0], f[1], f[2], f[3], f[4], f[5], f[6], f[7]);
            if dir >= 26 || len == 0 || rings > RING_MAX || leaf_n > CLUMP_MAX || (parent != NIL && parent as usize >= i) { return None }
            let ring_skip = u32_(take!(4));
            let leaf_skip = u32_(take!(4));
            let q = u32_(take!(4));
            nodes.push(Node { parent, born, hops, dir, len, order, flags, low, rings, leaf_n, ring_skip, leaf_skip, q });
        }
        let apar_j = if leaves_on { nodes.iter().filter(|n| !n.dead()).map(|n| n.q as i64).sum() } else { 0 };
        Some((Tree { species, id, seed, base, alive, death, age_days, year, nodes, roots, reserve, next_root, root_skip, pending, light_age, last_doy, leaves_on, flushed, checked, seeded, last_build, npp_year, stress_days, stress_years, q_doy, apar_j, stats: TreeStats::default() }, at))
    }
}

/// Encodes a seed bank (count, then cell, species, age, mass each).
pub fn encode_seeds(seeds: &[Seed], out: &mut Vec<u8>) {
    out.extend_from_slice(&(seeds.len() as u32).to_le_bytes());
    for s in seeds {
        for v in s.cell { out.extend_from_slice(&v.to_le_bytes()) }
        out.push(s.species);
        out.push(s.age);
        out.extend_from_slice(&s.mass.to_le_bytes());
    }
}
/// Reads a seed bank written by [`encode_seeds`]; returns it and the bytes used.
pub fn decode_seeds(b: &[u8]) -> Option<(Vec<Seed>, usize)> {
    let n = u32::from_le_bytes(b.get(0..4)?.try_into().ok()?) as usize;
    let mut out = Vec::with_capacity(n.min(1 << 16));
    let mut at = 4;
    for _ in 0..n {
        let s = b.get(at..at + 12)?;
        let cell = [u16::from_le_bytes([s[0], s[1]]), u16::from_le_bytes([s[2], s[3]]), u16::from_le_bytes([s[4], s[5]])];
        if s[6] as usize >= SPECIES.len() { return None }
        out.push(Seed { cell, species: s[6], age: s[7], mass: u32::from_le_bytes([s[8], s[9], s[10], s[11]]) });
        at += 12;
    }
    Some((out, at))
}

/// Dry mass of `kind` tissue in cell `c` (0 if the cell holds something else).
fn mass_as(w: &World, c: [i64; 3], kind: u8) -> i64 {
    if !w.inside(c[0], c[1], c[2]) { return 0 }
    let cell = w.get(c[0] as usize, c[1] as usize, c[2] as usize);
    if is_kind(cell.substance, kind) { cell.solid_mass().0.max(0) } else { 0 }
}

/// Whether a cell's substance is a tree tissue of `kind`: a tree's wood is
/// WOOD or, while thin, KINDLING (see [`wood_substance`]).
fn is_kind(substance: u8, kind: u8) -> bool { substance == kind || (kind == WOOD && substance == KINDLING) }

/// The substance a cell of tree wood holding `dry` µg is: WOOD once a WOOD
/// cell that full would be opaque (≥ 5 % solid, ~62 g in a 10 cm cell),
/// KINDLING below that.
///
/// Why: a thin WOOD cell is permeable "fine fuel" to the engine, and the
/// engine gives fine fuel a skin of Rothermel's heating share of its heat
/// capacity, exp(−138/σ) with σ in 1/ft. WOOD's σ is 60/m (a log seen at
/// 10 cm), so a 1 g twig in a WOOD cell gets a skin of ~0.05 % of its heat
/// capacity (~1.5 mJ/K): sunlight on it heated it hundreds of kelvin a
/// tick, it ignited, and pyrolysis drove its skin negative. KINDLING (σ
/// 700/m, twigs) has WOOD's composition, specific heat and chemical energy,
/// so relabelling between them changes no book; it gives a twig a skin of
/// about half its heat capacity, as a real twig has.
pub fn wood_substance(subs: &[Substance], dry: i64) -> u8 {
    let mut c = Cell { substance: WOOD, ..Cell::default() };
    c.solid = tissue_parts(subs, WOOD, dry.max(0)).map(Mass);
    if c.opaque(subs) { WOOD } else { KINDLING }
}

/// The soil column under (x, y), if any.
fn column_at<'a>(cols: &'a [Column], col_at: &[u32], nx: usize, x: i64, y: i64) -> Option<(usize, &'a Column)> {
    if x < 0 || y < 0 || x as usize >= nx { return None }
    let k = y as usize * nx + x as usize;
    match col_at.get(k) { Some(&c) if c != u32::MAX => Some((c as usize, &cols[c as usize])), _ => None }
}
fn root_cell(w: &World, cols: &[Column], col_at: &[u32], base: [u16; 3], o: [i64; 3]) -> Option<[usize; 3]> {
    let (_, c) = column_at(cols, col_at, w.nx, base[0] as i64 + o[0], base[1] as i64 + o[1])?;
    if (o[2] as usize) < c.soil as usize { Some(c.soil_at(o[2] as usize)) } else { None }
}

/// Organic mass (volatile + char) a soil cell holds above its own base
/// composition (the share its mineral would carry as plain soil), µg.
pub fn excess_organic(w: &World, p: [usize; 3]) -> i64 {
    let c = w.get(p[0], p[1], p[2]);
    let comp = w.subs[SOIL as usize].composition;
    let base = c.solid[MINERAL].0 * (comp[VOLATILE] + comp[CHAR]) / comp[MINERAL].max(1);
    (c.solid[VOLATILE].0 + c.solid[CHAR].0 - base).max(0)
}
/// The root share of each of `n` root cells (remainder to the first).
fn root_share(roots: i64, n: usize, k: usize) -> i64 { if n == 0 { 0 } else { roots / n as i64 + if k == 0 { roots % n as i64 } else { 0 } } }
/// All the organic matter (volatile + char) a cell holds, as dry tissue of
/// WOOD's composition, µg.
fn organic_dry(w: &World, p: [usize; 3]) -> i64 {
    let c = w.get(p[0], p[1], p[2]);
    let comp = w.subs[WOOD as usize].composition;
    (c.solid[VOLATILE].0 + c.solid[CHAR].0).max(0) * 1_000 / (comp[VOLATILE] + comp[CHAR]).max(1)
}
/// What plain soil of this cell's mineral would hold as organic, as dry
/// tissue (only a ceiling for how much a tree piles in: never read as roots).
fn base_dry(w: &World, p: [usize; 3]) -> i64 {
    let c = w.get(p[0], p[1], p[2]);
    let s = w.subs[SOIL as usize].composition;
    let comp = w.subs[WOOD as usize].composition;
    c.solid[MINERAL].0 * (s[VOLATILE] + s[CHAR]) / s[MINERAL].max(1) * 1_000 / (comp[VOLATILE] + comp[CHAR]).max(1)
}

/// Whether adding `parts` to a soil cell keeps its water within its pores.
fn fits(w: &World, at: [usize; 3], parts: [i64; 3]) -> bool {
    let mut c = *w.get(at[0], at[1], at[2]);
    for k in 0..3 { c.solid[k].0 += parts[k] }
    c.water.0 <= c.water_capacity(&w.subs).0
}
/// Whether litter of `kind` can land in cell `at`: grass or leaf litter
/// there, open air, or soil (the fallback), with its water still in its pores.
fn lands(w: &World, at: [usize; 3], parts: [i64; 3], kind: u8) -> bool {
    let mut c = *w.get(at[0], at[1], at[2]);
    match c.substance {
        GRASS | LEAVES | SOIL => {}
        NONE if c.solid_mass().0 == 0 => c.substance = if kind == WOOD { wood_substance(&w.subs, parts[0] + parts[1] + parts[2]) } else { kind },
        _ => return false,
    }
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
    /// Root cells, and soil cells new ones may take (with their offset index).
    roots: Vec<[usize; 3]>,
    new_roots: Vec<([usize; 3], u32)>,
    /// Cells whose tissue falls as litter, with the cells it may land in
    /// (the ground layer above the soil, else the top soil cell).
    drops: Vec<([i64; 3], u8, Vec<[usize; 3]>)>,
    /// Tissue to build: cell, kind, dry µg (in order of priority).
    adds: Vec<([i64; 3], u8, i64)>,
    /// Wood already planned per cell (so two allocations can't overfill it).
    planned: HashMap<usize, i64>,
    /// Reserves turned into roots, µg.
    root_add: i64,
    /// Tissue cells whose water follows their mass.
    moisten: Vec<([i64; 3], u8)>,
}

/// Plants a seedling on the soil column at (x, y). Its first mass is the
/// column's own soil organic matter (a seed lying there): a twig and its
/// first leaves moved out of the top soil cell. Grass in the way goes into
/// the soil. Returns None if there is no room.
#[allow(clippy::too_many_arguments)]
pub fn plant(sim: &mut Sim, cols: &[Column], col_at: &[u32], x: usize, y: usize, species: u8, id: u32, seed: u64, doy: u32) -> Option<Tree> {
    plant_through(sim, cols, col_at, x, y, species, id, seed, doy, false)
}

/// [`plant`], also through loose leaf litter on the ground cell when
/// `litter_ok` (the caller has checked no living tree holds it): the litter
/// goes into the soil like grass does.
#[allow(clippy::too_many_arguments)]
pub fn plant_through(sim: &mut Sim, cols: &[Column], col_at: &[u32], x: usize, y: usize, species: u8, id: u32, seed: u64, doy: u32, litter_ok: bool) -> Option<Tree> {
    let nx = sim.world.nx;
    let (_, col) = column_at(cols, col_at, nx, x as i64, y as i64)?;
    let col = *col;
    if col.soil < 2 || col.top as usize + 3 >= sim.world.nz { return None }
    let sp = &SPECIES[species as usize];
    let base = col.soil_at(0);
    let stem = [x, y, base[2] + 1];
    {
        let c = sim.world.get(stem[0], stem[1], stem[2]);
        if !(c.substance == GRASS || (litter_ok && c.substance == LEAVES) || (c.substance == NONE && c.solid_mass().0 == 0 && c.water.0 == 0)) { return None }
        let b = sim.world.get(base[0], base[1], base[2]);
        let parts = tissue_parts(&sim.world.subs, WOOD, sp.seed);
        if (0..3).any(|k| b.solid[k].0 < parts[k] * 2) { return None }
    }
    let mut t = Tree {
        species, id, seed, base: [base[0] as u16, base[1] as u16, base[2] as u16], alive: true, death: None, age_days: 0, year: 0,
        nodes: vec![Node { parent: NIL, born: 0, hops: 0, dir: UP, len: 1, order: 0, flags: 0, low: 0, rings: 0, leaf_n: 0, ring_skip: 0, leaf_skip: 0, q: 0 }],
        roots: 0, reserve: 0, next_root: 0, root_skip: Vec::new(),
        pending: 0, light_age: u32::MAX / 2, last_doy: doy, leaves_on: (60..250).contains(&doy), flushed: 1, checked: 0, seeded: 0, last_build: 0,
        npp_year: 0, stress_days: 0, stress_years: 0, q_doy: doy as u16, apar_j: 0, stats: TreeStats::default(),
    };
    let twig = sp.seed / 4;
    let leaf = if t.leaves_on { sp.seed - twig } else { 0 };
    let cap = sim.world.subs[LEAVES as usize].full_mass.0 * sp.clump_permille / 1_000;
    let starts = t.starts();
    let own = t.own_map(&sim.world, &starts);
    let mut leaf_cells = Vec::new();
    let mut left = leaf;
    let cl = clump(UP);
    for p in 0..CLUMP_MAX as usize {
        if left <= 0 { break }
        let c = add3(starts[0], cl[p]);
        t.nodes[0].leaf_n = p as u8 + 1;
        if c[2] > base[2] as i64 && t.probe(&sim.world, &own, c) == Probe::Free {
            let m = left.min(cap);
            leaf_cells.push((us(c), m));
            left -= m;
        } else { t.nodes[0].leaf_skip |= 1 << p }
    }
    let mut cells = vec![base, stem];
    for &(c, _) in &leaf_cells { cells.push(c) }
    let mut ok = false;
    let r = clock_edit(sim, &cells, 0, |w| {
        let mut f = Flows::default();
        let mut kept_water = 0i64;
        if matches!(w.get(stem[0], stem[1], stem[2]).substance, GRASS | LEAVES) {
            // Grass or litter under the seedling: its tissue into the soil;
            // its water stays for the new stem (a dry stem would cook in the
            // sun, WO22/WO31 22 Dec) and only what the stem can't hold dries off.
            let parts = w.get(stem[0], stem[1], stem[2]).solid;
            let c = w.get_mut(stem[0], stem[1], stem[2]);
            c.solid = [Mass(0); 3];
            kept_water = c.water.0;
            c.water.0 = 0;
            c.substance = NONE;
            let b = w.get_mut(base[0], base[1], base[2]);
            for k in 0..3 { b.solid[k].0 += parts[k].0 }
        }
        w.get_mut(stem[0], stem[1], stem[2]).substance = wood_substance(&w.subs, twig);
        if !move_tissue(w, base, stem, WOOD, twig) {
            w.get_mut(stem[0], stem[1], stem[2]).substance = NONE;
            f.vapour_out += kept_water;
            return f
        }
        // The live stem holds wood's own moisture (900 ‰), first from the
        // grass's water, then drawn from the soil below.
        let want = twig * 900 / 1_000;
        let keep = kept_water.min(want);
        w.get_mut(stem[0], stem[1], stem[2]).water.0 += keep;
        f.vapour_out += kept_water - keep;
        if keep < want { crate::book::move_water(w, base, stem, want - keep); }
        for &(c, m) in &leaf_cells {
            w.get_mut(c[0], c[1], c[2]).substance = LEAVES;
            if !move_tissue(w, base, c, LEAVES, m) { w.get_mut(c[0], c[1], c[2]).substance = NONE }
        }
        ok = true;
        f
    });
    if r.is_err() || !ok { return None }
    Some(t)
}

/// What a tree-step asks of the flora afterwards.
#[derive(Copy, Clone, Debug, Default)]
pub struct After { pub seed_mass: i64 }

/// One tree-step for `days` days ending on day of year `doy`. Returns what
/// the booked edit did (None if the tree didn't step: dead, or its days are
/// still building up) and any seed to spread.
///
/// `water`: this step's allowance of soil water (see [`crate::water`]),
/// shared by demand with the grass and other trees; None draws freely.
#[allow(clippy::too_many_arguments)]
pub fn step(sim: &mut Sim, t: &mut Tree, cols: &[Column], col_at: &[u32], doy: u32, days: u32, rot_on: bool, water: Option<&mut crate::water::Allot>) -> (Option<Result<Booked, Undone>>, After) {
    let mut after = After::default();
    if !t.alive { return (None, after) }
    t.age_days += days;
    t.pending += days;
    t.light_age = t.light_age.saturating_add(days);
    if doy < t.last_doy { new_year(t) }
    t.last_doy = doy;
    if !t.alive { return (None, after) }
    let sp = t.species();
    let mc = calendar::air_mc(doy);
    let yr = t.year + 1;
    let flush = t.flushed != yr && (60..182).contains(&doy) && mc >= LEAF_OUT_MC;
    let fall = sp.deciduous && t.leaves_on && doy >= 182 && mc < FALL_MC;
    let check = !flush && t.checked != yr && doy >= CHECK_DOY && t.leaves_on && t.flushed == yr;
    let build = !flush && !check && t.leaves_on && t.flushed == yr && mc >= GROWTH_MC && doy <= LAST_BUILD_DOY && t.age_days >= t.last_build + BUILD_EVERY;
    if t.pending < TREE_EVERY && !(flush || fall || check) { return (None, after) }
    let d = t.pending as i64;
    t.pending = 0;
    let rc = t.root_cells(&sim.world, cols, col_at);
    // Leaf light comes from the flora's batched engine measurement
    // ([`crate::flora::Flora`] refreshes due trees before stepping them).
    t.sync(&sim.world, &rc);
    let backup = t.clone();
    let plan = make_plan(&sim.world, t, cols, col_at, rc, doy, flush, fall, check, build);
    let cap = t.apar_on(doy) as i128 * d as i128 * 1_000_000;
    let r = clock_edit(sim, &plan.cells, cap, |w| exec(w, t, &plan, doy, d, rot_on, water));
    match r {
        Ok(_) => {
            tidy(t);
            if t.nodes.capacity() > t.nodes.len() + 32 { t.nodes.shrink_to_fit() }
            if t.seeded != yr && doy >= SEED_DOY && t.year >= sp.repro_age {
                t.seeded = yr;
                after.seed_mass = t.npp_year * SEED_PERMILLE / 1_000;
            }
        }
        Err(_) => *t = backup,
    }
    (Some(r), after)
}

/// Background mortality, drawn once a year (on 1 January, as the tree's
/// `year` turns to `year`): a chance of 4.6 / `max_age` (so 1 % of trees
/// reach their maximum age), from the tree's seed, id and year alone.
pub fn background_death(seed: u64, id: u32, year: u16, sp: &Species) -> bool {
    let h = hash(seed, id as u64, year as u64, 0xdead);
    (h % 1_000_000) < (4_600_000 / sp.max_age.max(1)) as u64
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
    if background_death(t.seed, t.id, t.year, sp) { t.alive = false; t.death = Some(Death::Background); return }
    if t.stress_years >= sp.starve_years && (h >> 32) % 1_000_000 < 370_000 { t.alive = false; t.death = Some(Death::Starvation) }
}

/// Coarsens the old skeleton: a node whose only child continues it in the
/// same direction, with no gap, both past their leafy years and with no
/// leaf claims, the same ring claims, and the child not a tip, absorbs the
/// child (up to [`MERGE_MAX`] cells). Every derived cell stays the same
/// tree's: the merged axis and rings are the union of the two.
fn merge_chains(t: &mut Tree) {
    let sp = t.species();
    let n = t.nodes.len();
    let kids = t.children();
    let mut merged_into: Vec<usize> = (0..n).collect();
    let old = |nd: &Node, year: u16| year.saturating_sub(nd.born) >= sp.leafy_years;
    let mut any = false;
    for c in 1..n {
        let nd = t.nodes[c];
        if nd.dead() || nd.flags & (F_LATERAL | F_MERGED) != 0 || nd.hops != 0 || kids[c].is_empty() { continue }
        let p = merged_into[nd.parent as usize];
        let pd = t.nodes[p];
        let p_kids = kids[nd.parent as usize].len();
        if p_kids != 1 || pd.dir != nd.dir || pd.len + nd.len > MERGE_MAX { continue }
        if !old(&pd, t.year) || !old(&nd, t.year) || pd.leaf_n != 0 || nd.leaf_n != 0 { continue }
        if pd.rings != nd.rings || pd.ring_skip != nd.ring_skip { continue }
        let q = &mut t.nodes[p];
        q.len += nd.len;
        q.flags = (q.flags & F_LATERAL) | (nd.flags & F_TIP_DEAD);
        q.q = nd.q;
        t.nodes[c].flags |= F_MERGED;
        merged_into[c] = p;
        any = true;
    }
    if !any { return }
    let mut remap = vec![NIL; n];
    let mut out = Vec::with_capacity(n);
    for (i, nd) in t.nodes.iter().enumerate() { if nd.flags & F_MERGED == 0 { remap[i] = out.len() as u16; out.push(*nd) } }
    for nd in out.iter_mut() { if nd.parent != NIL { nd.parent = remap[merged_into[nd.parent as usize]] } }
    t.nodes = out;
}

/// After a successful step: drop shed nodes (whole subtrees, so the
/// survivors' derived cells don't move).
fn tidy(t: &mut Tree) {
    if !t.nodes.iter().any(|n| n.dead()) { return }
    let mut remap = vec![NIL; t.nodes.len()];
    let mut out = Vec::with_capacity(t.nodes.len());
    for (i, n) in t.nodes.iter().enumerate() { if !n.dead() { remap[i] = out.len() as u16; out.push(*n) } }
    for n in out.iter_mut() { if n.parent != NIL { n.parent = remap[n.parent as usize] } }
    t.nodes = out;
}

/// The soil cells a tree draws water from, nearest first: every soil cell
/// down to [`grass::DEEP_CELLS`] (tree roots go far deeper than grass's)
/// under the columns within its lateral root spread: [`ROOT_SPREAD_X`] ×
/// its crown radius, while its root mass reaches that far
/// (2 + √(roots / 10 g) cells), at least 2 and at most [`ROOT_SPREAD_MAX`].
pub fn water_zone(w: &World, t: &Tree, cols: &[Column], col_at: &[u32]) -> Vec<[usize; 3]> {
    let (bx, by) = (t.base[0] as i64, t.base[1] as i64);
    let by_roots = 2 + calendar::isqrt(t.roots / UG / 10);
    let r = (ROOT_SPREAD_X * t.crown_radius_cells()).min(by_roots).clamp(2, ROOT_SPREAD_MAX);
    let mut zone = Vec::new();
    for o in disc() {
        if o[0] * o[0] + o[1] * o[1] > r * r { break }
        if let Some((_, c)) = column_at(cols, col_at, w.nx, bx + o[0], by + o[1]) {
            for k in 0..grass::soil_depth(w, c) { zone.push(c.soil_at(k)) }
        }
    }
    zone
}

/// Drought stress starts where the soil gives under 1/[`DROUGHT_X`] of the
/// weather's draw: stomata nearly shut, little left for the tree's upkeep.
pub const DROUGHT_X: i64 = 4;

/// The most water the day's weather can draw from the ground a tree's crown
/// covers, µg a day: Makkink's reference evapotranspiration, 0.65 ·
/// Δ/(Δ + γ) · R_s / λ (de Bruin 1987), with Δ/(Δ + γ) taken as 0.65
/// (its value near 17 °C) and λ = 2.45 MJ/kg. The light alone would ask for
/// several times this, while `LIGHT_CATCH_X` stands in for the leaves'
/// optics.
pub fn potential_transpiration(t: &Tree, doy: u32) -> i64 {
    // µg a day per cell face (1/100 m²): J/m² ÷ 100 ÷ 2.45 J/mg × 1 000 µg/mg.
    calendar::global_j(doy) / 100 * 1_000 / 245 * 100 * 65 / 100 * 65 / 100 * t.crown_area_cells()
}

/// The water a tree wants for the step [`step`] would take with `days`
/// more days (µg): transpiration for the gross growth its light allows,
/// and never more than the weather can draw ([`potential_transpiration`]).
/// Zero when it won't step, or has no leaves out.
pub fn water_demand(t: &Tree, doy: u32, days: u32) -> i64 {
    if !t.alive || !t.leaves_on || t.pending + days < TREE_EVERY { return 0 }
    let sp = t.species();
    let d = (t.pending + days) as i64;
    let ft = grass::f_temp(calendar::air_mc(doy));
    let gross = t.apar_on(doy) * d * sp.lue_x10 * GROSS_X / 10 * ft / 1_000;
    (gross * sp.transpiration / NPP_X).min(potential_transpiration(t, doy) * d)
}

#[allow(clippy::too_many_arguments)]
fn make_plan(w: &World, t: &mut Tree, cols: &[Column], col_at: &[u32], rc: Vec<[usize; 3]>, doy: u32, flush: bool, fall: bool, check: bool, build: bool) -> Plan {
    let sp = t.species();
    let nx = w.nx;
    let mut plan = Plan { roots: rc, ..Plan::default() };
    let (bx, by) = (t.base[0] as i64, t.base[1] as i64);
    plan.zone = water_zone(w, t, cols, col_at);
    // Where new root cells may go.
    let offs = root_offsets();
    let mut k = t.next_root as usize;
    while plan.new_roots.len() < 6 && k < offs.len() {
        if let Some(c) = root_cell(w, cols, col_at, t.base, offs[k]) { plan.new_roots.push((c, k as u32)) }
        k += 1;
    }
    let any = flush || fall || check || build;
    if flush { merge_chains(t) }
    let mut starts = t.starts();
    let mut own = if any { t.own_map(w, &starts) } else { Own::new() };
    let lf = w.subs[LEAVES as usize].full_mass.0;
    let cap_leaf = lf * sp.clump_permille / 1_000;
    let tissue_before = if any { t.tissue(w, &starts) } else { Vec::new() };

    if fall {
        for i in 0..t.nodes.len() { drop_leaves(w, t, &starts, i, &mut plan) }
        t.leaves_on = false;
        t.apar_j = 0;
    }
    if check {
        t.checked = t.year + 1;
        shed_plan(w, t, &starts, &mut plan, doy);
    }
    if flush {
        t.flushed = t.year + 1;
        t.leaves_on = true;
        t.light_age = u32::MAX / 2; // light the new leaves at the next step
        if !sp.deciduous {
            // Needles older than their lifespan fall.
            let leafy = t.leafy_set();
            for i in 0..t.nodes.len() { if !leafy[i] { drop_leaves(w, t, &starts, i, &mut plan) } }
        }
        let (l, wd) = t.node_masses(w, &starts);
        let (leaf, wood): (i64, i64) = (l.iter().sum(), wd.iter().sum());
        let spare = t.reserve - Tree::rm_day(leaf, wood, t.roots) * 20;
        let spend = spare.max(0) * FLUSH_PERMILLE / 1_000;
        let deficit = leaf_deficit(t, &l, sp.deciduous);
        let cost_exist = deficit * 4 / 3;
        // An under-built stem is thickened before any new extension.
        let stem = stem_deficits(w, t, &starts, &wd);
        let stem_wood = stem_plan(w, t, &mut own, &starts, &mut plan, &stem, (spend - cost_exist).max(0) * 3 / 4);
        let spend = spend - stem_wood * 4 / 3;
        let (cells, scale) = if spend <= cost_exist {
            (0, if deficit > 0 { spend * 3 / 4 * 1_000 / deficit } else { 1_000 })
        } else {
            let c1 = (sp.leaf_per_cell + sp.twig_per_cell) * 4 / 3;
            (((spend - cost_exist + c1 / 2) / c1).min(10_000), 1_000)
        };
        if cells > 0 && t.live_nodes() < MAX_NODES {
            extend_plan(w, t, &mut own, &mut starts, &mut plan, cells);
        }
        let (l, _) = t.node_masses(w, &starts);
        leaves_plan(w, t, &mut own, &starts, &mut plan, &l, scale, cap_leaf, sp.deciduous);
    }
    if build {
        t.last_build = t.age_days;
        let (l, wd) = t.node_masses(w, &starts);
        let (leaf, wood): (i64, i64) = (l.iter().sum(), wd.iter().sum());
        // Keep winter upkeep, next spring's leaves, and the leaf share of this
        // season's production (capped at the leaf mass) for next spring's shoots.
        let upkeep = Tree::rm_day(leaf, wood, t.roots) * 30;
        let reserve = t.reserve;
        // Fine roots are upkeep, not investment (functional balance, Brouwer
        // 1963): they are kept up to ROOT_PER_LEAF × the leaf mass from
        // reserves above winter upkeep, before next spring's leaves are set
        // aside — without them the water zone shrinks and the tree declines.
        let root_first = ((leaf * ROOT_PER_LEAF / 1_000 - t.roots).max(0) * 4 / 3).min((reserve - upkeep).max(0) / 2);
        plan.root_add = root_first;
        let buffer = upkeep + if sp.deciduous { leaf * 4 / 3 } else { leaf / 3 } + (t.npp_year * sp.alloc[0] / 256).min(leaf);
        let spend = (reserve - root_first - buffer).max(0) / 2;
        if spend > 0 {
            let deficit = leaf_deficit(t, &l, false);
            let leaf_budget = (spend * sp.alloc[0] / 256).min(deficit * 4 / 3);
            if deficit > 0 && leaf_budget > 0 {
                let scale = (leaf_budget * 3 / 4 * 1_000 / deficit).min(1_000);
                leaves_plan(w, t, &mut own, &starts, &mut plan, &l, scale, cap_leaf, false);
            }
            let mut rest = spend - leaf_budget;
            // Functional balance (Brouwer 1963): roots first, up to ROOT_PER_LEAF
            // × the leaf mass they supply (without them the water zone shrinks
            // and the tree declines); then the stem's mechanical minimum; then
            // wood (pipe model) and roots by allocation.
            let root_need = ((leaf * ROOT_PER_LEAF / 1_000 - t.roots).max(0) * 4 / 3 - root_first).max(0).min(rest);
            rest -= root_need;
            let stem = stem_deficits(w, t, &starts, &wd);
            rest -= stem_plan(w, t, &mut own, &starts, &mut plan, &stem, rest * 3 / 4) * 4 / 3;
            let wood_add = rest * sp.alloc[1] / (sp.alloc[1] + sp.alloc[2]) * 3 / 4;
            if wood_add > 0 { wood_plan(w, t, &mut own, &starts, &mut plan, &l, wood_add) }
            plan.root_add = root_first + root_need + rest - wood_add * 4 / 3;
        }
    }
    if flush || build { for &(c, k) in &tissue_before { plan.moisten.push((c, k)) } for &(c, k, _) in &plan.adds { plan.moisten.push((c, k)) } }
    // Leaves no longer joined face to face to the stem (the twig they grew
    // on is gone) hang on nothing: they fall as litter.
    if any && !fall { drop_unjoined_leaves(w, t, &tissue_before, &mut plan) }

    // Landing cells for litter: the ground layer under each falling cell
    // (the cell above the top soil cell), else that soil cell.
    let base_col = column_at(cols, col_at, nx, bx, by).map(|(i, _)| i);
    for d in plan.drops.iter_mut() {
        let c = d.0;
        let hit = column_at(cols, col_at, nx, c[0], c[1]).filter(|(_, col)| col.soil > 0).map(|(i, _)| i).or(base_col);
        if let Some(ci) = hit {
            let col = &cols[ci];
            let g = col.grass_at();
            if g[2] < w.nz && !own.contains_key(&w.idx(g[0], g[1], g[2])) { d.2.push(g) }
            d.2.push(col.soil_at(0));
        }
    }

    // Every cell the step may touch.
    let mut cells: Vec<[usize; 3]> = Vec::new();
    cells.extend(plan.zone.iter().copied());
    cells.extend(plan.roots.iter().copied());
    cells.extend(plan.new_roots.iter().map(|r| r.0));
    for &(c, _) in &tissue_before { cells.push(us(c)) }
    for (c, _, l) in &plan.drops { cells.push(us(*c)); cells.extend(l.iter().copied()) }
    for (c, _, _) in &plan.adds { cells.push(us(*c)) }
    let mut keyed: Vec<(usize, [usize; 3])> = cells.into_iter().map(|p| (w.idx(p[0], p[1], p[2]), p)).collect();
    keyed.sort_unstable_by_key(|k| k.0);
    keyed.dedup_by_key(|k| k.0);
    plan.cells = keyed.into_iter().map(|k| k.1).collect();
    plan
}

/// Leaf cells holding leaves that no chain of face-joined tissue (now, or
/// built this step) links to the stem drop as litter; their clump
/// positions are given up.
fn drop_unjoined_leaves(w: &World, t: &mut Tree, tissue: &[([i64; 3], u8)], plan: &mut Plan) {
    let mut set: std::collections::HashSet<[i64; 3]> = tissue.iter().map(|x| x.0).collect();
    for a in &plan.adds { set.insert(a.0); }
    for d in &plan.drops { set.remove(&d.0); }
    let stem = [t.base[0] as i64, t.base[1] as i64, t.base[2] as i64 + 1];
    let mut joined = std::collections::HashSet::new();
    if set.contains(&stem) {
        let mut stack = vec![stem];
        joined.insert(stem);
        while let Some(c) = stack.pop() {
            for d in [[1i64, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
                let q = add3(c, d);
                if set.contains(&q) && joined.insert(q) { stack.push(q) }
            }
        }
    }
    let leafy: std::collections::HashSet<[i64; 3]> = tissue.iter().filter(|x| x.1 == LEAVES).map(|x| x.0).collect();
    let starts = t.starts();
    let mut v = Vec::new();
    for i in 0..t.nodes.len() {
        if t.nodes[i].dead() { continue }
        v.clear();
        t.leaf_cells(&starts, i, &mut v);
        for &(c, pos) in &v {
            if joined.contains(&c) || !leafy.contains(&c) || mass_as(w, c, LEAVES) == 0 { continue }
            plan.drops.push((c, LEAVES, Vec::new()));
            t.nodes[i].leaf_skip |= 1 << pos;
        }
    }
}

/// All of node `i`'s leaf cells fall; its clump is given up.
fn drop_leaves(w: &World, t: &mut Tree, starts: &[[i64; 3]], i: usize, plan: &mut Plan) {
    let mut v = Vec::new();
    t.leaf_cells(starts, i, &mut v);
    for (c, _) in v { if mass_as(w, c, LEAVES) > 0 { plan.drops.push((c, LEAVES, Vec::new())) } }
    t.nodes[i].leaf_n = 0;
    t.nodes[i].leaf_skip = 0;
}

/// Leaf mass the leafy nodes lack against their targets (all of it, for a
/// deciduous tree re-leafing in spring).
fn leaf_deficit(t: &Tree, l: &[i64], all: bool) -> i64 {
    let sp = t.species();
    let leafy = t.leafy_set();
    let _ = sp;
    (0..t.nodes.len()).filter(|&i| leafy[i]).map(|i| (leaf_target(t, i) - if all { 0 } else { l[i] }).max(0)).sum()
}

/// Plans leaves for every leafy node: `scale` per mille of each deficit,
/// first topping up its own leaf cells, then claiming clump positions.
#[allow(clippy::too_many_arguments)]
fn leaves_plan(w: &World, t: &mut Tree, own: &mut Own, starts: &[[i64; 3]], plan: &mut Plan, l: &[i64], scale: i64, cap: i64, _all: bool) {
    let sp = t.species();
    let leafy = t.leafy_set();
    // Cells holding its tissue now or getting some this step.
    let mut solid: std::collections::HashSet<usize> = plan.adds.iter().map(|a| w.idx(a.0[0] as usize, a.0[1] as usize, a.0[2] as usize)).collect();
    for &k in own.keys() { let c = &w.cells[k]; if matches!(c.substance, WOOD | KINDLING | LEAVES) && c.solid_mass().0 > 0 { solid.insert(k); } }
    for i in 0..t.nodes.len() {
        if !leafy[i] { continue }
        let n = t.nodes[i];
        let _ = sp;
        let mut need = (leaf_target(t, i) - l[i]).max(0) * scale / 1_000;
        let mut v = Vec::new();
        t.leaf_cells(starts, i, &mut v);
        for (c, _) in v {
            if need <= 0 { break }
            let a = (cap - mass_as(w, c, LEAVES)).max(0).min(need);
            if a > 0 { plan.adds.push((c, LEAVES, a)); need -= a }
        }
        let e = t.end(starts, i);
        let cl = clump(n.dir);
        while need > 0 && t.nodes[i].leaf_n < CLUMP_MAX {
            let p = t.nodes[i].leaf_n as usize;
            let c = add3(e, cl[p]);
            t.nodes[i].leaf_n += 1;
            // Only where it touches the tree face to face: the engine bonds
            // faces only, and a clump cell joined by an edge or a corner
            // would hang on nothing (see `bond_structure`).
            let touches = [[1i64, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]].iter().any(|d| {
                let q = add3(c, *d);
                w.inside(q[0], q[1], q[2]) && solid.contains(&w.idx(q[0] as usize, q[1] as usize, q[2] as usize))
            });
            if c[2] > t.base[2] as i64 && touches && t.probe(w, own, c) == Probe::Free {
                own.insert(w.idx(c[0] as usize, c[1] as usize, c[2] as usize), (i as u16, LEAVES, p as u8));
                solid.insert(w.idx(c[0] as usize, c[1] as usize, c[2] as usize));
                let a = cap.min(need);
                plan.adds.push((c, LEAVES, a));
                need -= a;
            } else { t.nodes[i].leaf_skip |= 1 << p }
        }
    }
}

/// Extended Borchert–Honda: `cells` of extension split from the base
/// acropetally by light (λ for the main axis), integer split with the
/// remainder to the laterals; each bud that gets cells grows segments.
fn extend_plan(w: &World, t: &mut Tree, own: &mut Own, starts: &mut Vec<[i64; 3]>, plan: &mut Plan, cells: i64) {
    let sp = t.species();
    let n = t.nodes.len();
    let kids = t.children();
    let q: Vec<i64> = t.nodes.iter().map(|nd| nd.q as i64 + 1).collect();
    let mut qs = q.clone();
    for i in (0..n).rev() { if t.nodes[i].dead() { qs[i] = 0; continue } for &c in &kids[i] { qs[i] += qs[c] } }
    let mut v = vec![0i64; n];
    v[0] = cells;
    let mut grows: Vec<(usize, bool, i64)> = Vec::new();
    // Excurrent youth: until the tree reaches the species' excurrent height
    // the stem's apical control is strong (λ ≥ EXCURRENT_LAMBDA) and no
    // lateral takes over a living leader.
    let young = graph_height(t, starts) < sp.excurrent_cells;
    for i in 0..n {
        if t.nodes[i].dead() || v[i] <= 0 { continue }
        let lam = if young && t.nodes[i].order == 0 { (sp.lambda as i128).max(EXCURRENT_LAMBDA) } else { sp.lambda as i128 };
        let mut main = kids[i].iter().copied().find(|&c| t.nodes[c].flags & F_LATERAL == 0);
        if main.is_none() && !(young && t.nodes[i].order == 0 && t.nodes[i].flags & F_TIP_DEAD == 0) {
            // Reiteration: a lateral far stronger than a stalled (or dead) tip becomes the axis.
            let best = kids[i].iter().copied().max_by_key(|&c| (qs[c], std::cmp::Reverse(c)));
            if let Some(b) = best {
                if t.nodes[i].flags & F_TIP_DEAD != 0 || qs[b] > q[i] * TAKEOVER {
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
    // Apical priority: the stem's buds grow first, then by branch order, so
    // a full node budget never starves the leader.
    let mut grows = grows;
    grows.sort_by_key(|&(i, terminal, _)| (t.nodes[i].order + (!terminal) as u8, i));
    for (i, terminal, c) in grows {
        if t.live_nodes() >= MAX_NODES { break }
        shoot_plan(w, t, own, starts, plan, i, terminal, c.min(sp.shoot_max as i64));
    }
}

/// The direction light comes from most, around `from` (length ~16).
fn brightness(w: &World, t: &Tree, own: &Own, from: [i64; 3]) -> [i64; 3] {
    let mut b = [0i64; 3];
    for d in DIRS {
        let c = add3(from, d);
        match t.probe(w, own, c) {
            Probe::Free | Probe::Own(_, LEAVES, _) => {
                let l: i64 = SKY.iter().map(|s| (light::reach(w, us(c), *s) >> 24) as i64).sum();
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

/// Takes cell `p` (own leaves there fall first) for node `i`.
fn displace(w: &World, t: &mut Tree, own: &mut Own, starts: &[[i64; 3]], plan: &mut Plan, p: [i64; 3]) {
    let key = w.idx(p[0] as usize, p[1] as usize, p[2] as usize);
    if let Some(&(j, LEAVES, pos)) = own.get(&key) {
        if mass_as(w, p, LEAVES) > 0 { plan.drops.push((p, LEAVES, Vec::new())) }
        t.nodes[j as usize].leaf_skip |= 1 << pos;
        own.remove(&key);
        let _ = starts;
    }
}

/// A bud at node `i` (its terminal bud, or a new lateral) grows `cells`
/// cells of shoot in segments, steered by its own direction, tropism and light.
#[allow(clippy::too_many_arguments)]
fn shoot_plan(w: &World, t: &mut Tree, own: &mut Own, starts: &mut Vec<[i64; 3]>, plan: &mut Plan, i: usize, terminal: bool, cells: i64) {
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
    let mut from = t.end(starts, i);
    let b16 = brightness(w, t, own, from);
    let mut prev = i;
    let mut left = cells;
    let mut seg = 0u64;
    let slen = seg_len(sp, t.nodes.len());
    while left > 0 && t.live_nodes() < MAX_NODES {
        let h = hash(t.seed, i as u64, t.year as u64, seg);
        let noise = [(h % 5) as i64 - 2, ((h >> 8) % 5) as i64 - 2, ((h >> 16) % 5) as i64 - 2];
        // Own direction (weight 8), gravitropism and phototropism (/16 each, × 16 = unit).
        let pref = [base[0] * 8 + b16[0] * sp.photo + noise[0], base[1] * 8 + b16[1] * sp.photo + noise[1], base[2] * 8 + grav * 16 + b16[2] * sp.photo + noise[2]];
        // Best free direction within 90° of the bud's own.
        let mut best: Option<(i64, usize, [i64; 3], u8)> = None;
        for (k, d) in DIRS.iter().enumerate() {
            let u = unit16(*d);
            if dot(u, base) <= 0 { continue }
            // Step over this tree's own wood (a thick parent's rings).
            let mut s = add3(from, *d);
            let mut hops = 0u8;
            while hops < 3 { if let Probe::Own(_, WOOD, _) = t.probe(w, own, s) { s = add3(s, *d); hops += 1 } else { break } }
            match t.probe(w, own, s) { Probe::Free | Probe::Own(_, LEAVES, _) => {} _ => continue }
            let score = dot(u, pref);
            if best.map_or(true, |b| score > b.0) { best = Some((score, k, s, hops)) }
        }
        let Some((_, k, s, hops)) = best else {
            if terminal && seg == 0 { t.nodes[i].flags |= F_TIP_DEAD }
            break;
        };
        let d = DIRS[k];
        let want = left.min(slen);
        let mut axis = Vec::new();
        let mut at = s;
        while (axis.len() as i64) < want {
            match t.probe(w, own, at) { Probe::Free | Probe::Own(_, LEAVES, _) => axis.push(at), _ => break }
            at = add3(at, d);
        }
        if axis.is_empty() { break }
        let ni = t.nodes.len();
        let flags = if !terminal && seg == 0 { F_LATERAL } else { 0 };
        t.nodes.push(Node { parent: prev as u16, born: t.year, hops, dir: k as u8, len: axis.len() as u8, order, flags, low: 0, rings: 0, leaf_n: 0, ring_skip: 0, leaf_skip: 0, q: t.nodes[prev].q });
        starts.push(s);
        for &c in &axis {
            displace(w, t, own, starts, plan, c);
            own.insert(w.idx(c[0] as usize, c[1] as usize, c[2] as usize), (ni as u16, WOOD, 255));
            plan.adds.push((c, WOOD, sp.twig_per_cell));
        }
        // Joints of a diagonal shoot, where free (see `Tree::joint_cells`).
        let mut joints = Vec::new();
        t.joint_cells(starts, ni, &mut joints);
        for c in joints {
            match t.probe(w, own, c) {
                Probe::Free | Probe::Own(_, LEAVES, _) => {}
                // Its own wood position, empty (a ring claimed but never
                // filled, or wood gone): a twig there too.
                Probe::Own(_, WOOD, _) if mass_as(w, c, WOOD) == 0 && !plan.adds.iter().any(|a| a.0 == c) => { plan.adds.push((c, WOOD, sp.twig_per_cell)); continue }
                _ => continue,
            }
            displace(w, t, own, starts, plan, c);
            own.insert(w.idx(c[0] as usize, c[1] as usize, c[2] as usize), (ni as u16, WOOD, 254));
            plan.adds.push((c, WOOD, sp.twig_per_cell));
        }
        prev = ni;
        from = *axis.last().unwrap();
        base = unit16(d);
        left -= axis.len() as i64;
        seg += 1;
    }
}

/// Pipe model: `wood` µg of new wood shared over the segments by the leaf
/// mass each supports × its length (remainder to the last), laid along its
/// axis cells and then outward in rings.
fn wood_plan(w: &World, t: &mut Tree, own: &mut Own, starts: &[[i64; 3]], plan: &mut Plan, l: &[i64], wood: i64) {
    let n = t.nodes.len();
    let mut lsub = l.to_vec();
    for i in (1..n).rev() { if !t.nodes[i].dead() && t.nodes[i].parent != NIL { let p = t.nodes[i].parent as usize; lsub[p] += lsub[i] } }
    let weights: Vec<i128> = (0..n).map(|i| if t.nodes[i].dead() { 0 } else { lsub[i] as i128 * t.nodes[i].len as i128 }).collect();
    let total: i128 = weights.iter().sum();
    if total == 0 { return }
    let last = (0..n).rev().find(|&i| weights[i] > 0).unwrap();
    let mut left = wood;
    for i in 0..n {
        if weights[i] == 0 { continue }
        let a = if i == last { left } else { (wood as i128 * weights[i] / total) as i64 };
        left -= a;
        if a <= 0 { continue }
        thicken(w, t, own, starts, plan, i, a);
    }
}

/// Lays up to `a` µg of new wood on node `i`: along its axis cells evenly up
/// to full, then outward ring by ring (claiming ring positions where their
/// cells are free or hold its own leaves). Returns what it placed.
fn thicken(w: &World, t: &mut Tree, own: &mut Own, starts: &[[i64; 3]], plan: &mut Plan, i: usize, mut a: i64) -> i64 {
    let full = w.subs[WOOD as usize].full_mass.0;
    let a0 = a;
    let len = t.nodes[i].len as usize;
    let axis: Vec<[i64; 3]> = (0..len).map(|k| t.axis(starts, i, k)).collect();
    // Its joints that are its own take wood with the axis.
    let mut joints = Vec::new();
    t.joint_cells(starts, i, &mut joints);
    joints.retain(|c| w.inside(c[0], c[1], c[2]) && own.get(&w.idx(c[0] as usize, c[1] as usize, c[2] as usize)) == Some(&(i as u16, WOOD, 254)));
    let put = |plan: &mut Plan, c: [i64; 3], want: i64| -> i64 {
        let key = w.idx(c[0] as usize, c[1] as usize, c[2] as usize);
        let room = (full - mass_as(w, c, WOOD) - plan.planned.get(&key).copied().unwrap_or(0)).max(0);
        let x = room.min(want);
        if x > 0 { plan.adds.push((c, WOOD, x)); *plan.planned.entry(key).or_insert(0) += x }
        x
    };
    // Axis cells first, evenly, up to full.
    // A cell thinner than a new twig first (a speck holds no bond: see
    // `bond_structure`), then all of them evenly.
    let twig = t.species().twig_per_cell;
    for &c in axis.iter().chain(joints.iter()) {
        if a <= 0 { break }
        if !w.inside(c[0], c[1], c[2]) { continue }
        let key = w.idx(c[0] as usize, c[1] as usize, c[2] as usize);
        let have = mass_as(w, c, WOOD) + plan.planned.get(&key).copied().unwrap_or(0);
        if have < twig { a -= put(plan, c, (twig - have).min(a)) }
    }
    let per = a / (len + joints.len()) as i64;
    for &c in axis.iter().chain(joints.iter()) { if w.inside(c[0], c[1], c[2]) { a -= put(plan, c, per) } }
    // Then rings round the axis: claimed positions first, then new ones.
    let rg = ring(main_axis(DIRS[t.nodes[i].dir as usize]));
    let mut r = 0usize;
    while a > 0 && r < RING_MAX as usize {
        if r >= t.nodes[i].rings as usize {
            // Claim position r where its cells are free (or own leaves);
            // skip it only if none is.
            let free: Vec<bool> = axis.iter().map(|&c| matches!(t.probe(w, own, add3(c, rg[r])), Probe::Free | Probe::Own(_, LEAVES, _))).collect();
            t.nodes[i].rings = r as u8 + 1;
            if !free.iter().any(|f| *f) { t.nodes[i].ring_skip |= 1 << r; r += 1; continue }
            for (k, &c) in axis.iter().enumerate() {
                if !free[k] { continue }
                let p = add3(c, rg[r]);
                displace(w, t, own, starts, plan, p);
                own.insert(w.idx(p[0] as usize, p[1] as usize, p[2] as usize), (i as u16, WOOD, r as u8));
            }
        }
        if t.nodes[i].ring_skip >> r & 1 == 0 {
            // Spread evenly over the position's cells that are this node's.
            let mine: Vec<[i64; 3]> = axis.iter().map(|&c| add3(c, rg[r])).filter(|p| w.inside(p[0], p[1], p[2]) && own.get(&w.idx(p[0] as usize, p[1] as usize, p[2] as usize)).map_or(false, |o| o.0 as usize == i && o.1 == WOOD)).collect();
            if !mine.is_empty() {
                let per = (a / mine.len() as i64).max(1);
                for &p in &mine { if a > 0 { a -= put(plan, p, per.min(a)) } }
            }
        }
        r += 1;
    }
    a0 - a
}

/// The main stem: node 0 and its axis continuations upward.
fn stem_chain(t: &Tree) -> Vec<usize> {
    let mut out = vec![0usize];
    let mut i = 0usize;
    loop {
        match (i + 1..t.nodes.len()).find(|&c| t.nodes[c].parent as usize == i && t.nodes[c].flags & F_LATERAL == 0 && !t.nodes[c].dead()) {
            Some(c) => { out.push(c); i = c }
            None => return out,
        }
    }
}

/// Height of the tree's highest axis cell above the soil top, cells (from
/// the graph alone).
fn graph_height(t: &Tree, starts: &[[i64; 3]]) -> i64 {
    (0..t.nodes.len()).filter(|&i| !t.nodes[i].dead()).map(|i| t.end(starts, i)[2].max(starts[i][2]) - t.base[2] as i64).max().unwrap_or(0)
}

/// Mechanical stability (elastic similarity, McMahon 1973 Science
/// 179:1201): a column of green wood buckles at H = 0.79 (E/ρ)^⅓ D^⅔ ≈
/// 170 m^⅓ · D^⅔ (E ≈ 10 GPa, ρ ≈ 1000 kg/m³ green); trees keep a safety
/// factor of ~4, so a stem carrying `h_mm` of tree above it needs at least
/// D = (h / 42.5 m)^1.5. Returns that diameter, mm.
pub fn stem_min_diameter_mm(h_mm: i64) -> i64 {
    let r_e6 = h_mm.max(0) * 1_000_000 / 42_500; // (h / 42.5 m) × 10⁶
    r_e6 * calendar::isqrt(r_e6) / 1_000_000
}

/// Wood the main stem lacks for the load above each of its cells (µg):
/// the elastic-similarity minimum cross-section against what each stem
/// segment holds per cell of length.
fn stem_deficits(w: &World, t: &Tree, starts: &[[i64; 3]], wd: &[i64]) -> Vec<(usize, i64)> {
    let full = w.subs[WOOD as usize].full_mass.0;
    let top = graph_height(t, starts);
    let mut out = Vec::new();
    for i in stem_chain(t) {
        let n = t.nodes[i].len as i64;
        let mut need = 0i64;
        for k in 0..n as usize {
            let h = t.axis(starts, i, k)[2] - t.base[2] as i64;
            let d = stem_min_diameter_mm((top - h) * CELL_MM);
            // Disc area (mm²) as wood per cell of length: area / face × full.
            need += d * d * 3_142 / 4_000 * full / (CELL_MM * CELL_MM);
        }
        let lack = need - wd[i];
        if lack > 0 { out.push((i, lack)) }
    }
    out
}

/// Lays up to `budget` µg of wood on the under-built stem, base first.
fn stem_plan(w: &World, t: &mut Tree, own: &mut Own, starts: &[[i64; 3]], plan: &mut Plan, deficits: &[(usize, i64)], budget: i64) -> i64 {
    let mut left = budget;
    for &(i, lack) in deficits {
        if left <= 0 { break }
        left -= thicken(w, t, own, starts, plan, i, lack.min(left));
    }
    budget - left
}

/// Takenaka shedding at midsummer: a lateral branch whose light can't pay
/// the upkeep of its leaves and wood, or is far below the tree's mean per
/// gram of leaf, counts a bad season; after `shade_years` running it is
/// shed (all its matter falls as litter). Above 9/10 of the node budget the
/// darkest branches go as well, until it is back under 4/5.
fn shed_plan(w: &World, t: &mut Tree, starts: &[[i64; 3]], plan: &mut Plan, doy: u32) {
    let sp = t.species();
    let n = t.nodes.len();
    let mc = calendar::air_mc(doy);
    let ft = grass::f_temp(mc);
    let q10 = q10_permille(mc);
    let (mut lsub, mut wsub) = t.node_masses(w, starts);
    let mut qsub: Vec<i64> = t.nodes.iter().map(|x| x.q as i64).collect();
    let mut size = vec![1i64; n];
    for i in (1..n).rev() {
        let p = t.nodes[i].parent;
        if p == NIL || t.nodes[i].dead() { continue }
        let p = p as usize;
        lsub[p] += lsub[i]; wsub[p] += wsub[i]; qsub[p] += qsub[i]; size[p] += size[i];
    }
    let mean_q = if lsub[0] > 0 { qsub[0] as i128 * 1_000_000 / lsub[0] as i128 } else { 0 };
    let rel = |i: usize| if lsub[i] > 0 { qsub[i] as i128 * 1_000_000 / lsub[i] as i128 } else { 0 };
    let rebuild_days = if sp.deciduous { 150 } else { 150 * sp.leafy_years as i64 };
    let mut shed = vec![false; n];
    let mut bases = Vec::new();
    for i in 1..n {
        let nd = t.nodes[i];
        if nd.dead() { continue }
        let p = nd.parent as usize;
        if shed[p] { shed[i] = true; continue }
        // Only the base of a branch is judged; and not a shoot born this season.
        if nd.order == 0 || nd.flags & F_LATERAL == 0 || nd.born >= t.year { continue }
        bases.push(i);
        let gross = qsub[i] * sp.lue_x10 * GROSS_X / 10 * ft / 1_000;
        // Upkeep: maintenance plus rebuilding its leaves (4/3 of their mass
        // over a ~150-day season, or over their lifespan for evergreens).
        let upkeep = (lsub[i] * LEAF_RM + wsub[i] * WOOD_RM) / 100_000 * q10 / 1_000 + lsub[i] * 4 / 3 / rebuild_days;
        let rel_dark = lsub[i] == 0 || rel(i) * 1_000 < mean_q * SHED_REL_PERMILLE as i128;
        if gross < upkeep || rel_dark { t.nodes[i].low = t.nodes[i].low.saturating_add(1) } else { t.nodes[i].low = 0 }
        if t.nodes[i].low >= sp.shade_years { shed[i] = true; t.stats.shed_branches += 1 }
    }
    // The node budget: shed the darkest branches (per gram of leaf).
    let mut live = (0..n).filter(|&i| !t.nodes[i].dead() && !shed[i]).count() as i64;
    if live > MAX_NODES as i64 * 9 / 10 {
        bases.sort_by_key(|&i| (rel(i), i));
        for &i in &bases {
            if live <= MAX_NODES as i64 * 4 / 5 { break }
            let p = t.nodes[i].parent as usize;
            if shed[i] || shed[p] { continue }
            shed[i] = true;
            live -= size[i];
            t.stats.pruned += 1;
        }
        // Mark the subtrees of newly shed bases.
        for i in 1..n { if !shed[i] && shed[t.nodes[i].parent as usize] { shed[i] = true } }
    }
    let (_, per) = t.footprint(w, starts);
    for i in 0..n {
        if !shed[i] { continue }
        for &(c, k) in &per[i] { if k == WOOD && mass_as(w, c, WOOD) > 0 { plan.drops.push((c, WOOD, Vec::new())) } }
        drop_leaves(w, t, starts, i, plan);
        t.nodes[i].flags |= F_DEAD;
    }
}

/// Respires up to `m` µg of reserves out of the root cells (nearest first,
/// never more than a cell's organic matter), lowering `reserve`.
fn respire_reserves(w: &mut World, rc: &[[usize; 3]], reserve: &mut i64, m: i64, f: &mut Flows) -> i64 {
    let mut left = m.min(*reserve);
    let mut got = 0;
    for &p in rc {
        if left <= 0 { break }
        let c = left.min(organic_dry(w, p));
        if c <= 0 { continue }
        let (fl, gone) = respire_as(w, p, WOOD, c, p);
        f.add(fl);
        left -= gone;
        got += gone;
    }
    *reserve -= got;
    got
}

/// Moves up to `m` µg of reserves out of the root cells into cell `to` as
/// wood (or seed), lowering `reserve`.
fn draw_reserves(w: &mut World, rc: &[[usize; 3]], reserve: &mut i64, to: [usize; 3], m: i64) -> i64 {
    let mut left = m.min(*reserve);
    let mut got = 0;
    for &p in rc {
        if left <= 0 { break }
        let c = left.min(organic_dry(w, p));
        if c <= 0 { continue }
        if move_tissue(w, p, to, WOOD, c) { left -= c; got += c }
    }
    *reserve -= got;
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
/// composition made from CO₂ and soil water in the root cells, taking new
/// root cells as it needs (each holds at most [`SPOT_CAP`] above what plain
/// soil of its mineral would).
fn deposit(w: &mut World, t: &mut Tree, rc: &mut Vec<[usize; 3]>, plan: &Plan, m: i64, rot: &mut usize, f: &mut Flows) -> i64 {
    let mut left = m;
    let mut got = 0;
    let mut k = 0;
    let mut cand = 0;
    while left > 0 {
        if k == rc.len() {
            let Some(&(cell, idx)) = plan.new_roots.get(cand) else { break };
            cand += 1;
            if idx < t.next_root { continue }
            t.next_root = idx + 1;
            rc.push(cell);
        }
        let p = rc[k];
        k += 1;
        let room = SPOT_CAP + base_dry(w, p) - organic_dry(w, p);
        if room <= 0 { continue }
        let c = left.min(room);
        let parts = tissue_parts(&w.subs, WOOD, c);
        if !fits(w, p, parts) { continue }
        let water = fixation_water(parts[VOLATILE] + parts[CHAR]);
        let Some(src) = pick(w, &plan.zone, rot, |cell| cell.water.0 >= water) else { break };
        if let Some(fl) = add_tissue(w, p, WOOD, c, p, src) { f.add(fl); left -= c; got += c }
    }
    t.reserve += got;
    got
}

/// The step itself, inside the booked edit.
fn exec(w: &mut World, t: &mut Tree, plan: &Plan, doy: u32, days: i64, rot_on: bool, mut water: Option<&mut crate::water::Allot>) -> Flows {
    let sp = t.species();
    let mut f = Flows::default();
    let mc = calendar::air_mc(doy);
    let q10 = q10_permille(mc);
    let ft = grass::f_temp(mc);
    let mut rot = 0usize;
    let mut rc = plan.roots.clone();

    // Maintenance respiration from reserves.
    let starts = t.starts();
    let (l, wd) = t.node_masses(w, &starts);
    let leaf: i64 = if t.leaves_on { l.iter().sum() } else { 0 };
    let wood: i64 = wd.iter().sum();
    let rm = ((leaf as i128 * LEAF_RM as i128 + t.roots as i128 * ROOT_RM as i128 + wood as i128 * WOOD_RM as i128) * q10 as i128 * days as i128 / 100_000_000) as i64;
    let got = respire_reserves(w, &rc, &mut t.reserve, rm, &mut f);
    t.stats.maint += got;
    if got < rm { t.stress_days += days as u32 }
    // Fine roots die. With rot on (WO22) the dead roots stay in the soil as
    // its organic matter for the rotters; without it they are respired here
    // (stand-in for decomposers), evenly over the root cells.
    let turn = t.roots * ROOT_TURN * days / 100_000;
    if rot_on { t.roots -= turn.min(t.roots) } else if turn > 0 && !rc.is_empty() {
        let mut gone_all = 0;
        for k in 0..rc.len() {
            let d = root_share(turn, rc.len(), k).min(organic_dry(w, rc[k]));
            if d <= 0 { continue }
            let (fl, gone) = respire_as(w, rc[k], WOOD, d, rc[k]);
            f.add(fl);
            gone_all += gone;
        }
        t.roots -= gone_all.min(t.roots);
    }
    // Assimilation, limited by soil water; transpiration.
    let apar = t.apar_on(doy);
    if t.leaves_on && apar > 0 && ft > 0 {
        let mut gross = apar * days * sp.lue_x10 * GROSS_X / 10 * ft / 1_000;
        let avail = match water.as_deref() { Some(a) => plan.zone.iter().map(|&p| a.room(w, p)).sum(), None => zone_available(w, &plan.zone) };
        // No more than the weather can draw through its crown: growth is
        // paid for in water, and the sun and air limit that too.
        let need = (gross * sp.transpiration / NPP_X).min(potential_transpiration(t, doy) * days);
        gross = gross.min(need * NPP_X / sp.transpiration);
        if need > avail {
            gross = avail * NPP_X / sp.transpiration;
            // Drought: days when the soil can't meet even a quarter of that
            // count towards starvation, as a carbon deficit does. A tree
            // that is merely water-limited still grows.
            if avail * DROUGHT_X < need { t.stress_days += days as u32 }
        }
        let dep = deposit(w, t, &mut rc, plan, gross, &mut rot, &mut f);
        let want = dep * sp.transpiration / NPP_X;
        let tr = match water.as_deref_mut() {
            Some(a) => { let mut got = 0; for &p in &plan.zone { if got >= want { break } got += a.take(w, p, want - got) } got }
            None => take_zone(w, &plan.zone, want),
        };
        f.vapour_out += tr;
        t.stats.transpired += tr;
        t.stats.gross += dep;
        t.npp_year += dep;
    }
    // Litter: whole cells of falling tissue go to the ground layer below
    // (into grass or leaf litter there; air becomes a litter cell of the
    // tissue's kind), else into the top soil cell.
    for (c, kind, land) in &plan.drops {
        let p = us(*c);
        let cell = *w.get(p[0], p[1], p[2]);
        if !is_kind(cell.substance, *kind) { continue }
        let parts = [cell.solid[0].0, cell.solid[1].0, cell.solid[2].0];
        let Some(&to) = land.iter().find(|&&q| lands(w, q, parts, *kind)) else { continue };
        {
            let c = w.get_mut(p[0], p[1], p[2]);
            c.solid = [Mass(0); 3];
            f.vapour_out += c.water.0;
            c.water.0 = 0;
            c.substance = NONE;
        }
        let as_sub = if *kind == WOOD { wood_substance(&w.subs, parts[0] + parts[1] + parts[2]) } else { *kind };
        let tc = w.get_mut(to[0], to[1], to[2]);
        if tc.substance == NONE { tc.substance = as_sub }
        for k in 0..3 { tc.solid[k].0 += parts[k] }
        t.stats.litter += parts[0] + parts[1] + parts[2];
    }
    // Building: twigs and leaves, then wood.
    for &(c, kind, d) in &plan.adds {
        let total = t.reserve;
        let p = us(c);
        let cell = *w.get(p[0], p[1], p[2]);
        if !(is_kind(cell.substance, kind) || (cell.substance == NONE && cell.solid_mass().0 == 0 && cell.water.0 == 0)) { continue }
        let d = d.min(total * 3 / 4);
        if d <= 0 { break }
        // Too little to hold any organic matter (a few µg, all of it
        // mineral by rounding): a speck the engine can't carry. Skip it.
        let parts = tissue_parts(&w.subs, kind, d);
        if parts[VOLATILE] == 0 || parts[CHAR] == 0 { continue }
        // Nor a new cell too thin to hold on: the engine reads a bond under
        // 1 N as burnt away. A cell's bond is its fill × its strength ×
        // 0.01 m², so at the weakest living strengths asked for (twigs
        // 20 kPa, leaves 10 kPa: `tests/stand.rs`) it takes 5 ‰ of a full
        // twig cell and 10 ‰ of a full leaf cell; a quarter to a third more
        // for margin.
        let (thin, least) = if kind == WOOD { (KINDLING, 150) } else { (kind, 80) };
        if cell.solid_mass().0 == 0 && d < w.subs[thin as usize].full_mass.0 / least { continue }
        if kind == WOOD {
            if w.get(p[0], p[1], p[2]).substance == NONE { w.get_mut(p[0], p[1], p[2]).substance = KINDLING }
            let moved = draw_reserves(w, &rc, &mut t.reserve, p, d);
            let gr = respire_reserves(w, &rc, &mut t.reserve, moved / 3, &mut f);
            t.stats.growth_resp += gr;
            // Thin wood is kindling, thick wood is WOOD (see `wood_substance`).
            let m = w.get(p[0], p[1], p[2]).solid_mass().0;
            if m > 0 { let sub = wood_substance(&w.subs, m); w.get_mut(p[0], p[1], p[2]).substance = sub }
        } else {
            let parts = tissue_parts(&w.subs, LEAVES, d);
            let water = fixation_water(parts[VOLATILE] + parts[CHAR]);
            let Some(wsrc) = pick(w, &plan.zone, &mut rot, |cell| cell.water.0 >= water) else { continue };
            let Some(msrc) = pick(w, &plan.zone, &mut rot, |cell| cell.solid[MINERAL].0 >= parts[MINERAL] * 50) else { continue };
            w.get_mut(p[0], p[1], p[2]).substance = LEAVES;
            if let Some(fl) = add_tissue(w, p, LEAVES, d, msrc, wsrc) {
                f.add(fl);
                let gr = respire_reserves(w, &rc, &mut t.reserve, d * 4 / 3, &mut f);
                t.stats.growth_resp += (gr - d).max(0);
            }
        }
        // Nothing built: the cell stays air.
        let c = w.get_mut(p[0], p[1], p[2]);
        if c.solid_mass().0 == 0 && c.water.0 == 0 { c.substance = NONE }
    }
    // Roots grow from reserves in place (25 % respired).
    let want = plan.root_add.min(t.reserve);
    if want > 0 {
        let gone = respire_reserves(w, &rc, &mut t.reserve, want / 4, &mut f);
        t.stats.growth_resp += gone;
        // The rest of it becomes root where it lies.
        let grow = (want - want / 4).min(t.reserve);
        t.reserve -= grow;
        t.roots += grow;
    }
    // Live tissue holds water from the soil (moisture of its substance).
    if !plan.moisten.is_empty() {
        let mut seen = std::collections::HashSet::new();
        let mut want = Vec::with_capacity(plan.moisten.len());
        let mut need = 0i64;
        for &(c, kind) in &plan.moisten {
            let p = us(c);
            if !seen.insert(p) { want.push(0); continue }
            let cell = w.get(p[0], p[1], p[2]);
            if !is_kind(cell.substance, kind) { want.push(0); continue }
            let target = (cell.solid_mass().0 * w.subs[kind as usize].typical_moisture / 1_000).min(cell.water_capacity(&w.subs).0);
            let have = cell.water.0;
            if have > target {
                f.vapour_out += have - target;
                w.get_mut(p[0], p[1], p[2]).water.0 = target;
                want.push(0);
            } else { want.push(target - have); need += target - have }
        }
        let mut got = take_zone(w, &plan.zone, need);
        for (k, &(c, _)) in plan.moisten.iter().enumerate() {
            if got <= 0 { break }
            let x = want[k].min(got);
            if x > 0 { let p = us(c); w.get_mut(p[0], p[1], p[2]).water.0 += x; got -= x }
        }
    }
    f
}

/// Clark 2Dt dispersal distances (p = 1), cells, at 64 quantiles:
/// F(r) = r²/(u + r²) ⇒ r = √(u·F/(1 − F)). Capped at 40 m.
fn ring_table(u: i64) -> [i64; 64] {
    let mut t = [0i64; 64];
    for (k, r) in t.iter_mut().enumerate() {
        let f2 = 2 * k as i64 + 1; // F = f2 / 128
        *r = calendar::isqrt(u * f2 / (128 - f2)).min(400);
    }
    t
}

/// Autumn seed set: `mass` µg of the tree's reserves leaves as seed, in up
/// to [`SEED_COHORTS`] cohorts of whole seedling units, each landing on a
/// top soil cell by the species' 2Dt kernel (5 % cached far off by animals
/// for oak and hazel). The seed is organic mass of WOOD's composition moved
/// from the root cells into the soil it lands on, and recorded in `bank`.
#[allow(clippy::too_many_arguments)]
pub fn disperse(sim: &mut Sim, t: &mut Tree, cols: &[Column], col_at: &[u32], bank: &mut Vec<Seed>, mass: i64, salt: u64) -> i64 {
    let sp = t.species();
    let w = &sim.world;
    let rc = t.root_cells(w, cols, col_at);
    let mass = mass.min(t.reserve / 2);
    let units = mass / sp.seed.max(1);
    if units <= 0 { return 0 }
    let cohorts = units.min(SEED_COHORTS);
    let table = ring_table(sp.dispersal_u);
    let (cos, sin) = fv_core::rad::trig_q16();
    let mut lands: Vec<([usize; 3], i64)> = Vec::new();
    for c in 0..cohorts {
        let u = units / cohorts + if c < units % cohorts { 1 } else { 0 };
        let h = hash(t.seed ^ salt, t.year as u64, c as u64, 0x5eed);
        let (x, y) = if sp.animal && h % 20 == 0 {
            (((h >> 8) % w.nx as u64) as i64, ((h >> 24) % w.ny as u64) as i64)
        } else {
            let r = table[((h >> 8) % 64) as usize];
            let a = ((h >> 16) % 1024) as usize;
            (t.base[0] as i64 + r * cos[a] / 65_536, t.base[1] as i64 + r * sin[a] / 65_536)
        };
        let Some((_, col)) = column_at(cols, col_at, w.nx, x, y) else { continue };
        if col.soil == 0 { continue }
        let cell = col.soil_at(0);
        match lands.iter_mut().find(|l| l.0 == cell) { Some(l) => l.1 += u * sp.seed, None => lands.push((cell, u * sp.seed)) }
    }
    if lands.is_empty() { return 0 }
    let mut cells: Vec<[usize; 3]> = rc.clone();
    for l in &lands { cells.push(l.0) }
    let mut keyed: Vec<(usize, [usize; 3])> = cells.iter().map(|p| (w.idx(p[0], p[1], p[2]), *p)).collect();
    keyed.sort_unstable_by_key(|k| k.0);
    keyed.dedup_by_key(|k| k.0);
    let cells: Vec<[usize; 3]> = keyed.into_iter().map(|k| k.1).collect();
    let mut reserve = t.reserve;
    let mut moved: Vec<i64> = vec![0; lands.len()];
    let r = clock_edit(sim, &cells, 0, |w| {
        for (k, l) in lands.iter().enumerate() {
            if !fits(w, l.0, tissue_parts(&w.subs, WOOD, l.1)) { continue }
            moved[k] = draw_reserves(w, &rc, &mut reserve, l.0, l.1);
        }
        Flows::default()
    });
    if r.is_err() { return 0 }
    t.reserve = reserve;
    let mut total = 0;
    for (k, l) in lands.iter().enumerate() {
        if moved[k] <= 0 { continue }
        total += moved[k];
        let cell = [l.0[0] as u16, l.0[1] as u16, l.0[2] as u16];
        match bank.iter_mut().find(|s| s.cell == cell && s.species == t.species && s.age == 0) {
            Some(s) => s.mass = (s.mass as i64 + moved[k]).min(u32::MAX as i64) as u32,
            None => bank.push(Seed { cell, species: t.species, age: 0, mass: moved[k].min(u32::MAX as i64) as u32 }),
        }
    }
    t.stats.seed_set += total;
    total
}

/// Degree-days above 5 °C from 1 January to `doy` (the calendar's air).
pub fn degree_days(doy: u32) -> i64 { (0..doy).map(|d| (calendar::air_mc(d) - 5_000).max(0)).sum::<i64>() / 1_000 }

/// Whether a seed of `sp` in top soil cell `cell` can germinate now: the
/// ground cell above is free (grass, air, or leaf litter not in `owned`, the
/// cells living trees hold), the soil holds at least half its field water,
/// and the ground gets at least the species' share of open sky.
pub fn can_germinate(w: &World, cell: [usize; 3], sp: &Species, owned: &std::collections::HashSet<usize>) -> Germ {
    let g = [cell[0], cell[1], cell[2] + 1];
    if g[2] + 3 >= w.nz { return Germ::Blocked }
    let gc = w.get(g[0], g[1], g[2]);
    // Grass, open air, or loose leaf litter nobody living owns: a seedling
    // comes up through it.
    let open = gc.substance == GRASS || (gc.substance == NONE && gc.solid_mass().0 == 0 && gc.water.0 == 0)
        || (gc.substance == LEAVES && !owned.contains(&w.idx(g[0], g[1], g[2])));
    if !open { return Germ::Blocked }
    let s = w.get(cell[0], cell[1], cell[2]);
    let field = s.water_capacity(&w.subs).0 * grass::FIELD_PERMILLE / 1_000;
    if s.water.0 * 2 < field { return Germ::Dry }
    // Light at the seedling's height, above the litter layer.
    if sky_permille(w, [g[0], g[1], g[2] + 1]) < sp.germ_light { return Germ::Dark }
    Germ::Yes
}

/// Why a seed did or didn't come up.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Germ { Yes, Blocked, Dry, Dark }

/// Records a tree as one standing structure in the engine's bonds (the
/// structure pass, `fv_core::structure`, drops whatever nothing holds):
/// every face between two of its tissue cells is bonded (wood, twigs and
/// leaves; diagonal shoots join through their joints, see
/// `Tree::joint_cells`), its stem is bonded to the soil cell under it, and
/// that soil cell to its root cells and they to each other, so the crown
/// hangs on the stem and the stem stands on its roots. Faces between its
/// cells and cells that are now empty lose their bond. Bonds hold no
/// matter or energy: the books don't change.
pub fn bond_structure(w: &mut World, t: &Tree, cols: &[Column], col_at: &[u32]) {
    let starts = t.starts();
    let (_, per) = t.footprint(w, &starts);
    let mut tissue: std::collections::HashSet<[i64; 3]> = std::collections::HashSet::new();
    // Any of its claimed cells holding plant tissue (a ring or joint
    // position may hold its own leaves until wood displaces them).
    for &(c, _) in per.iter().flatten() {
        let cell = w.get(c[0] as usize, c[1] as usize, c[2] as usize);
        if matches!(cell.substance, WOOD | KINDLING | LEAVES) && cell.integrity_permille(&w.subs) > 0 { tissue.insert(c); }
    }
    let bits = [BOND_X, BOND_Y, BOND_Z];
    let empty = |w: &World, q: [i64; 3]| { let c = w.get(q[0] as usize, q[1] as usize, q[2] as usize); c.substance == NONE && c.solid_mass().0 == 0 };
    let mut cells: Vec<[i64; 3]> = tissue.iter().copied().collect();
    cells.sort_unstable();
    for c in cells {
        for ax in 0..3 {
            let mut q = c;
            q[ax] += 1;
            if !w.inside(q[0], q[1], q[2]) { continue }
            let joined = tissue.contains(&q);
            let gone = empty(w, q);
            let b = &mut w.get_mut(c[0] as usize, c[1] as usize, c[2] as usize).bonds;
            if joined { *b |= bits[ax] } else if gone { *b &= !bits[ax] }
            // The face below or behind, from an empty cell: no bond.
            let mut r = c;
            r[ax] -= 1;
            if w.inside(r[0], r[1], r[2]) && empty(w, r) { w.get_mut(r[0] as usize, r[1] as usize, r[2] as usize).bonds &= !bits[ax] }
        }
    }
    // Anchored: stem to the soil under it, that soil to the root cells.
    let base = [t.base[0] as usize, t.base[1] as usize, t.base[2] as usize];
    if base[2] + 1 >= w.nz || w.get(base[0], base[1], base[2]).substance != SOIL { return }
    if tissue.contains(&[base[0] as i64, base[1] as i64, base[2] as i64 + 1]) { w.get_mut(base[0], base[1], base[2]).bonds |= BOND_Z }
    let mut roots: std::collections::HashSet<[usize; 3]> = t.root_cells(w, cols, col_at).into_iter().collect();
    roots.insert(base);
    let mut rs: Vec<[usize; 3]> = roots.iter().copied().collect();
    rs.sort_unstable();
    for r in rs {
        if w.get(r[0], r[1], r[2]).substance != SOIL { continue }
        for ax in 0..3 {
            let mut q = r;
            q[ax] += 1;
            if roots.contains(&q) && w.get(q[0], q[1], q[2]).substance == SOIL { w.get_mut(r[0], r[1], r[2]).bonds |= bits[ax] }
        }
    }
}
