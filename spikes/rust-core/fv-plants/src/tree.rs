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
use crate::ground::{self, Key};
use crate::light;
use crate::season::Season;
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
/// [`BUILD_EVERY`], but for the test that a tree's size doesn't hang on it
/// (`tests/build_interval.rs`), which sets it for its own process. Nothing
/// else may.
#[doc(hidden)]
pub static BUILD_EVERY_IN_TEST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(BUILD_EVERY);
fn build_every() -> u32 { BUILD_EVERY_IN_TEST.load(std::sync::atomic::Ordering::Relaxed) }
/// What a build may spend of `spare` sugar: half for every 15 days between
/// builds. As a flat half a build, frequent builds left nothing for spring,
/// when shoots lengthen: a six-year birch built every 10 days had a sixth
/// of the wood of one built every 30.
fn spends(spare: i64) -> i64 {
    // 2^(−k/15), Q16.
    const LEFT: [i64; 15] = [65_536, 62_576, 59_751, 57_052, 54_476, 52_016, 49_667, 47_424, 45_283, 43_238, 41_285, 39_421, 37_641, 35_941, 34_318];
    let d = build_every() as usize;
    let left = LEFT[d % 15] >> (d / 15).min(16);
    (spare as i128 * (65_536 - left) as i128 >> 16) as i64
}
/// Warmth from leaf-out until the leaves are 90 % grown, per mille of the
/// warmth leaf-out took: 620 (Hubbard Brook Forest: budburst at 179 °C·days,
/// 90 % of leaf expansion at 290, about 11 days apart).
pub const UNFOLD_PERMILLE: i64 = 620;
/// The least of its leaves a tree shows on the day they come out, per mille.
pub const FIRST_LEAVES_PERMILLE: i64 = 200;
/// The day of year species `sp`'s leaves come out ([`Species::leaf_out_dd`]).
pub fn leaf_out_doy(s: &Season, sp: &Species) -> u32 { (0..182).find(|&d| s.degree_days(d) >= sp.leaf_out_dd).unwrap_or(182) }
/// How far this spring's leaves have grown by `doy`, per mille.
fn unfolded(s: &Season, sp: &Species, doy: u32) -> i64 {
    let over = s.degree_days(doy) - sp.leaf_out_dd;
    // 900 ‰ after UNFOLD_PERMILLE of the warmth leaf-out took.
    let grown = over * 900 * 1_000 / (sp.leaf_out_dd * UNFOLD_PERMILLE).max(1);
    grown.clamp(FIRST_LEAVES_PERMILLE, 1_000)
}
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
/// NPP/GPP ≈ 0.5 (Waring 1998): gross assimilate is this many times the
/// species' (net) LUE; water use is per unit of NPP.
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
/// A year in which the stem's diameter grows less than this (µm), or than a
/// tenth of the most the species can (`Species::ring_max_um`), is a stress
/// year. In the gap model ForClim three in a row bring on stress mortality
/// (Bugmann 2001, *Climatic Change* 51:259–305, fig. 14: 0.3 mm or 10 %).
/// `starve_years` spreads that three over the species by shade tolerance.
pub const SLOW_GROWTH_UM: u32 = 300;
/// Chance a year of dying once it is stressed that long, per million: 0.368,
/// or 1 % surviving ten such years (JABOWA's; Huston 1991, ORNL,
/// CONF-9005211).
pub const STRESS_DEATH_PPM: u64 = 368_000;
/// Where that diameter is measured, cells above the soil top: near the
/// ground, so seedlings have one too.
pub const RING_CELLS: i64 = 2;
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

/// Soil cells down that hold a tree's own root wood.
const TREE_ROOT_CELLS: i64 = 4;
/// Soil cells for roots, nearest first: (dx, dy, depth). Depth 0, the top
/// soil cell, is the grass's (its roots and litter) and the seed bed's:
/// trees root below it.
fn root_offsets() -> &'static [[i64; 3]] {
    static O: OnceLock<Vec<[i64; 3]>> = OnceLock::new();
    O.get_or_init(|| {
        let mut v = Vec::new();
        for dz in 1..TREE_ROOT_CELLS { for dy in -12..=12i64 { for dx in -12..=12i64 { v.push([dx, dy, dz]) } } }
        v.sort_by_key(|o| o[0] * o[0] + o[1] * o[1] + 4 * o[2] * o[2]);
        v
    })
}
/// Lateral root spread against crown radius: the longest roots of young
/// open-grown trees reach 1.7–3.8 × the crown's radius by species, 2.9 × on
/// average (Gilman 1988, *J. Arboric.* 14:85–89), ×10.
pub const ROOT_SPREAD_X10: i64 = 29;
/// The widest water zone, cells (6 m): a cost bound, reached by a crown 2 m
/// in radius. The weather's draw ([`potential_transpiration`]) counts no
/// more crown than the zone covers ground.
pub const ROOT_SPREAD_MAX: i64 = 60;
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
    /// Its stem's diameter at the last year's end, µm, at [`RING_CELLS`]
    /// above the soil (0: not measured yet).
    pub stem_um: u32,
    /// [`Tree::npp_year`] at its last build, µg: what it made since is what
    /// the next build shares out.
    pub built_npp: i64,
    /// The leaves this spring's store pays for, and how many of them are out
    /// so far, per mille of a full crown (equal once all are).
    pub leaf_aim: u16,
    pub leaf_open: u16,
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
pub(crate) type Own = HashMap<usize, (u16, u8, u8)>;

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

/// The version [`Tree::encode`] writes, and the oldest [`Tree::decode`] reads.
pub const FORMAT: u8 = 6;
pub const FORMAT_OLDEST: u8 = 4;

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
    pub(crate) fn axis(&self, starts: &[[i64; 3]], i: usize, k: usize) -> [i64; 3] { add3(starts[i], scale3(DIRS[self.nodes[i].dir as usize], k as i64)) }
    pub(crate) fn end(&self, starts: &[[i64; 3]], i: usize) -> [i64; 3] { self.axis(starts, i, self.nodes[i].len as usize - 1) }

    /// The cells node `i` stepped over to go on from its parent's tip (a
    /// side twig had grown across the way), when it continues that axis:
    /// they are part of the stem and thicken with it.
    fn stepped_over(&self, starts: &[[i64; 3]], i: usize) -> Vec<[i64; 3]> {
        let n = &self.nodes[i];
        if n.flags & F_LATERAL != 0 { return Vec::new() }
        (1..=n.hops as i64).map(|k| add3(starts[i], scale3(DIRS[n.dir as usize], -k))).collect()
    }
    /// Node `i`'s wood cells: axis (position 255), then claimed rings.
    fn wood_cells(&self, starts: &[[i64; 3]], i: usize, out: &mut Vec<([i64; 3], u8)>) {
        let n = &self.nodes[i];
        for k in 0..n.len as usize { out.push((self.axis(starts, i, k), 255)) }
        let rg = ring(main_axis(DIRS[n.dir as usize]));
        for r in 0..n.rings as usize {
            if n.ring_skip >> r & 1 != 0 { continue }
            for c in self.stepped_over(starts, i) { out.push((add3(c, rg[r]), r as u8)) }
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
    /// Whether node `i` is on a side branch growing out of node `j`'s axis,
    /// anywhere along it, or further out: shedding `j` then sheds `i` too
    /// (branches are shed whole, from their base).
    fn grows_from(&self, i: usize, j: usize) -> bool {
        if self.nodes[j].order >= self.nodes[i].order { return false }
        let up = |p: usize| match self.nodes[p].parent { NIL => None, q => Some(q as usize) };
        // The foot of `j`'s axis: a side branch's first node, or the tree's.
        let mut foot = j;
        while self.nodes[foot].flags & F_LATERAL == 0 { match up(foot) { Some(q) => foot = q, None => break } }
        // Parents come before their children.
        let mut p = i;
        while p > foot { match up(p) { Some(q) => p = q, None => return false } }
        p == foot
    }
    /// Every cell the tree occupies, by owner, derived from the graph in a
    /// fixed order: all axis cells first, then claimed ring positions in
    /// node order, then claimed leaf positions; a cell already taken is
    /// skipped (so a lateral's axis beside a thick parent stays the
    /// lateral's), except that a thicker stem takes in its own side branches
    /// where they are in its way: a cell of a branch that grows out of an
    /// axis, which that axis stepped over or claimed as a ring, is the
    /// axis's. (Not one of another branch's: shedding the axis would cut a
    /// living twig off.) Returns the map and each node's cells.
    pub(crate) fn footprint(&self, w: &World, starts: &[[i64; 3]]) -> (Own, Vec<Vec<([i64; 3], u8)>>) {
        let mut m = Own::new();
        let mut per: Vec<Vec<([i64; 3], u8)>> = vec![Vec::new(); self.nodes.len()];
        let put = |m: &mut Own, per: &mut Vec<Vec<([i64; 3], u8)>>, i: usize, c: [i64; 3], kind: u8, pos: u8| {
            if !w.inside(c[0], c[1], c[2]) { return }
            let k = w.key(c[0] as usize, c[1] as usize, c[2] as usize);
            if m.contains_key(&k) { return }
            m.insert(k, (i as u16, kind, pos));
            per[i].push((c, kind));
        };
        // Cells stems take from their side branches: who, and as what.
        let mut stem: HashMap<[i64; 3], (usize, u8)> = HashMap::new();
        let mut v = Vec::new();
        for i in 0..self.nodes.len() {
            let n = &self.nodes[i];
            if n.dead() || (n.rings == 0 && n.hops == 0) { continue }
            v.clear();
            self.wood_cells(starts, i, &mut v);
            v.retain(|c| c.1 != 255);
            for c in self.stepped_over(starts, i) { v.push((c, 254)) }
            for &(c, pos) in &v {
                let e = stem.entry(c).or_insert((i, pos));
                if n.order < self.nodes[e.0].order { *e = (i, pos) }
            }
        }
        // `i`'s wood cell `c`, or the lower-order stem's that took it in.
        let owner = |i: usize, c: [i64; 3], pos: u8| match stem.get(&c) {
            Some(&(j, q)) if self.grows_from(i, j) => (j, q),
            _ => (i, pos),
        };
        for i in 0..self.nodes.len() {
            if self.nodes[i].dead() { continue }
            for k in 0..self.nodes[i].len as usize {
                let c = self.axis(starts, i, k);
                let (j, pos) = owner(i, c, 255);
                put(&mut m, &mut per, j, c, WOOD, pos)
            }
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
                let free = cell.substance == NONE && cell.solid_mass().0 == 0 && cell.water.0 == 0 && cell.ice.0 == 0;
                if free || is_kind(cell.substance, WOOD) { let (j, pos) = owner(i, c, 254); put(&mut m, &mut per, j, c, WOOD, pos) }
            }
        }
        for i in 0..self.nodes.len() {
            if self.nodes[i].dead() { continue }
            v.clear();
            self.wood_cells(starts, i, &mut v);
            for &(c, pos) in &v { if pos != 255 { let (j, pos) = owner(i, c, pos); put(&mut m, &mut per, j, c, WOOD, pos) } }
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
    /// The cell its stem stands in, on the soil.
    fn stem_foot(&self) -> [i64; 3] { [self.base[0] as i64, self.base[1] as i64, self.base[2] as i64 + 1] }
    /// Its cells above ground that nothing links to its stem: none, in a tree
    /// that has grown undisturbed since its last building step.
    pub fn loose_cells(&self, w: &World) -> usize {
        let set: std::collections::HashSet<[i64; 3]> = self.tissue(w, &self.starts()).into_iter().map(|c| c.0).collect();
        set.len() - joined_to(self.stem_foot(), &set).len()
    }
    /// The ground its crown covers, cells (its crown projection): the
    /// columns under its live shoots and leaf clumps (from the graph
    /// alone, no cells read). At least the stem's own.
    pub fn crown_area_cells(&self) -> i64 { self.crown_columns().len().max(1) as i64 }
    /// The columns under its live shoots and leaf clumps, `[x, y]`, in order;
    /// some may lie outside the world.
    pub fn crown_columns(&self) -> Vec<[i64; 2]> {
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
        under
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
    pub fn stem_diameter_mm(&self, w: &World, h: i64) -> i64 { self.stem_diameter_um(w, h) / 1_000 }
    /// [`Tree::stem_diameter_mm`], µm.
    pub fn stem_diameter_um(&self, w: &World, h: i64) -> i64 {
        let z = self.base[2] as i64 + h;
        let full = w.subs[WOOD as usize].full_mass.0;
        let (_, per) = self.footprint(w, &self.starts());
        let m = per.iter().map(|cells| cells.iter().filter(|(c, k)| *k == WOOD && c[2] == z).map(|(c, _)| mass_as(w, *c, WOOD)).sum::<i64>()).max().unwrap_or(0);
        calendar::isqrt((m as i128 * (CELL_MM * CELL_MM) as i128 * 4_000 * 1_000_000 / full as i128 / 3_142) as i64)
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
    fn apar_on(&self, s: &Season, doy: u32) -> i64 {
        let then = s.par_j(self.q_doy as u32).max(1);
        (self.apar_j as i128 * s.par_j(doy) as i128 / then as i128) as i64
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
    /// The bricks it needs at 10 cm to live and grow (see [`crate::ground`]):
    /// the soil it draws water from, and every cell it holds with room round
    /// it for the next build.
    pub fn ground(&self, w: &World, cols: &[Column], col_at: &[u32]) -> std::collections::BTreeSet<[i32; 3]> {
        let mut out = Default::default();
        let at = |c: [usize; 3]| [c[0] as i64, c[1] as i64, c[2] as i64];
        for c in water_zone(w, self, cols, col_at).into_iter().chain(self.root_cells(w, cols, col_at)) { ground::bricks(w, at(c), at(c), &mut out) }
        let starts = self.starts();
        for i in 0..self.nodes.len() {
            if self.nodes[i].dead() { continue }
            // Rings and leaves stand off the axis; joints lie before its start.
            let n = &self.nodes[i];
            let off = ground::GROW_ROOM + clump(n.dir).iter().flatten().chain(ring(main_axis(DIRS[n.dir as usize])).iter().flatten()).map(|v| v.abs()).max().unwrap_or(0);
            let (a, b) = (add3(starts[i], scale3(DIRS[n.dir as usize], -(1 + n.hops as i64))), self.end(&starts, i));
            ground::bricks(w, core::array::from_fn(|k| a[k].min(b[k]) - off), core::array::from_fn(|k| a[k].max(b[k]) + off), &mut out);
        }
        out
    }
    /// Every cell its graph claims (world indices), holding its tissue or not.
    pub fn claimed_cells(&self, w: &World) -> Vec<usize> { self.footprint(w, &self.starts()).0.into_keys().collect() }
    /// Its WOOD cells holding wood now.
    pub fn wood_cells_now(&self, w: &World) -> Vec<[usize; 3]> {
        self.tissue(w, &self.starts()).into_iter().filter(|(_, k)| *k == WOOD).map(|(c, _)| us(c)).collect()
    }

    fn probe(&self, w: &World, own: &Own, p: [i64; 3]) -> Probe {
        if !w.inside(p[0], p[1], p[2]) { return Probe::Blocked }
        let i = w.key(p[0] as usize, p[1] as usize, p[2] as usize);
        let c = w.get(p[0] as usize, p[1] as usize, p[2] as usize);
        if let Some(&(n, k, pos)) = own.get(&i) {
            // A leaf position something else has filled since (another
            // tree's wood, say) is no longer its own to grow into.
            if k == LEAVES && !matches!(c.substance, NONE | LEAVES) { return Probe::Blocked }
            return Probe::Own(n, k, pos)
        }
        if c.substance == NONE && c.solid_mass().0 == 0 && c.water.0 == 0 && c.ice.0 == 0 { Probe::Free } else { Probe::Blocked }
    }

    /// Whether a shoot can take one step along `d` from the cell `a` and stay
    /// one piece: the joints between ([`Tree::joint_cells`]) are free or its
    /// own. Past another tree's twig it can't. (It once grew on regardless,
    /// took that twig for its own joint, and hung on nothing when the
    /// neighbour shed it.)
    fn can_join(&self, w: &World, own: &Own, a: [i64; 3], d: [i64; 3]) -> bool {
        let mut c = a;
        for ax in 0..3 {
            if d[ax] == 0 { continue }
            c[ax] += d[ax];
            if c != add3(a, d) && self.probe(w, own, c) == Probe::Blocked { return false }
        }
        true
    }

    /// A deterministic byte encoding for checkpoints and hashing. Leaves
    /// out what is re-derived from cells (all masses, reserves, `apar_j`)
    /// and the report-only stats.
    pub fn encode(&self, out: &mut Vec<u8>) {
        let u16_ = |o: &mut Vec<u8>, v: u16| o.extend_from_slice(&v.to_le_bytes());
        let u32_ = |o: &mut Vec<u8>, v: u32| o.extend_from_slice(&v.to_le_bytes());
        out.push(FORMAT);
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
        u32_(out, self.stem_um);
        out.extend_from_slice(&self.built_npp.to_le_bytes());
        u16_(out, self.leaf_aim);
        u16_(out, self.leaf_open);
        u16_(out, self.nodes.len() as u16);
        // (Taken apart whole, so a new field fails to compile until it is here.)
        for &Node { parent, born, hops, dir, len, order, flags, low, rings, leaf_n, ring_skip, leaf_skip, q } in &self.nodes {
            u16_(out, parent);
            u16_(out, born);
            out.extend_from_slice(&[hops, dir, len, order, flags, low, rings, leaf_n]);
            u32_(out, ring_skip);
            u32_(out, leaf_skip);
            u32_(out, q);
        }
    }

    /// Reads a tree written by [`Tree::encode`]; returns it and the bytes used.
    pub fn decode(b: &[u8]) -> Option<(Tree, usize)> {
        let mut at = 0usize;
        macro_rules! take { ($n:expr) => {{ let s = b.get(at..at + $n)?; at += $n; s }} }
        let u16_ = |s: &[u8]| u16::from_le_bytes([s[0], s[1]]);
        let u32_ = |s: &[u8]| u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
        let i64_ = |s: &[u8]| i64::from_le_bytes(s.try_into().unwrap());
        // Version 4 had no stem diameter or last build's income.
        let version = take!(1)[0];
        // (Version 5 had no leaf aim: its leaves are all out.)
        if !(FORMAT_OLDEST..=FORMAT).contains(&version) { return None }
        let species = take!(1)[0];
        if species as usize >= SPECIES.len() { return None }
        let id = u32_(take!(4));
        let seed = u64::from_le_bytes(take!(8).try_into().ok()?);
        let base = [u16_(take!(2)), u16_(take!(2)), u16_(take!(2))];
        // (Only what `encode` writes: a damaged flag mustn't pass as a good one.)
        let alive = match take!(1)[0] { 0 => false, 1 => true, _ => return None };
        let death = match take!(1)[0] { 0 => None, 1 => Some(Death::Background), 2 => Some(Death::Starvation), _ => return None };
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
        let leaves_on = match take!(1)[0] { 0 => false, 1 => true, _ => return None };
        let flushed = u16_(take!(2));
        let checked = u16_(take!(2));
        let seeded = u16_(take!(2));
        let last_build = u32_(take!(4));
        let npp_year = i64_(take!(8));
        let stress_days = u32_(take!(4));
        let stress_years = take!(1)[0];
        let (stem_um, built_npp) = if version >= 5 { (u32_(take!(4)), i64_(take!(8))) } else { (0, npp_year) };
        let (leaf_aim, leaf_open) = if version >= 6 { (u16_(take!(2)), u16_(take!(2))) } else { (0, 0) };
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
        Some((Tree { species, id, seed, base, alive, death, age_days, year, nodes, roots, reserve, next_root, root_skip, pending, light_age, last_doy, leaves_on, flushed, checked, seeded, last_build, npp_year, stress_days, stress_years, stem_um, built_npp, leaf_aim, leaf_open, q_doy, apar_j, stats: TreeStats::default() }, at))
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
pub(crate) fn mass_as(w: &World, c: [i64; 3], kind: u8) -> i64 {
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
    c.water.0 + c.ice.0 <= c.water_capacity(&w.subs).0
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
    c.water.0 + c.ice.0 <= c.water_capacity(&w.subs).0
}

fn zone_available(w: &World, zone: &[[usize; 3]], wilt: i64) -> i64 { zone.iter().map(|&p| crate::water::above(w, p, wilt)).sum() }
/// [`take_zone`] within the step's allowance, where there is one, drawing
/// evenly on the whole zone.
fn take_share(w: &mut World, zone: &[[usize; 3]], m: i64, wilt: i64, water: &mut Option<&mut crate::water::Allot>) -> i64 {
    let Some(a) = water.as_deref_mut() else { return take_zone(w, zone, m, wilt) };
    let room: Vec<i64> = zone.iter().map(|&p| a.room(w, p)).collect();
    let all: i64 = room.iter().sum();
    let m = m.min(all);
    if m <= 0 { return 0 }
    let mut got = 0;
    for (&p, &r) in zone.iter().zip(&room) { got += a.take(w, p, (r as i128 * m as i128 / all as i128) as i64) }
    // The rounding, nearest first.
    for &p in zone { if got >= m { break } got += a.take(w, p, m - got) }
    got
}
/// Takes up to `m` µg of water from the zone, nearest first, never below `wilt`.
fn take_zone(w: &mut World, zone: &[[usize; 3]], mut m: i64, wilt: i64) -> i64 {
    let mut got = 0;
    for p in zone {
        if m <= 0 { break }
        let room = crate::water::above(w, *p, wilt);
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
    /// Ground-layer cells round the stem, each with the top soil cell under
    /// it: a thickening trunk may take these from grass and loose litter
    /// (none that another living tree claims).
    ground: Vec<([i64; 3], [usize; 3])>,
    /// Of those, the ones it takes this step: what lies there goes into the
    /// soil under it as the wood is laid.
    clears: Vec<([i64; 3], [usize; 3])>,
}

impl Plan {
    /// The soil under ground-layer cell `c` near the stem, if `c` holds only
    /// something of `kinds` (which a trunk pushes aside).
    fn loose_ground(&self, w: &World, c: [i64; 3], kinds: &[u8]) -> Option<[usize; 3]> {
        let &(_, soil) = self.ground.iter().find(|g| g.0 == c)?;
        kinds.contains(&w.get(us(c)[0], us(c)[1], us(c)[2]).substance).then_some(soil)
    }
    fn clear(&mut self, c: [i64; 3], soil: [usize; 3]) { if !self.clears.iter().any(|q| q.0 == c) { self.clears.push((c, soil)) } }
}

/// Plants a seedling on the soil column at (x, y). Its first mass is the
/// column's own soil organic matter (a seed lying there): a twig and its
/// first leaves moved out of the top soil cell. Grass in the way goes into
/// the soil. Returns None if there is no room.
#[allow(clippy::too_many_arguments)]
pub fn plant(sim: &mut Sim, cols: &[Column], col_at: &[u32], x: usize, y: usize, species: u8, id: u32, seed: u64, doy: u32) -> Option<Tree> {
    plant_through(sim, cols, col_at, x, y, species, id, seed, doy, false)
}

/// The soil cell a seedling of `species` would stand on at (x, y), or None
/// where it can't start: too little soil, or something other than grass (or
/// litter, if `litter_ok`) on it. Reads ground held at 40 cm too.
pub fn seedbed(w: &World, cols: &[Column], col_at: &[u32], x: usize, y: usize, species: u8, litter_ok: bool) -> Option<[usize; 3]> {
    let (_, col) = column_at(cols, col_at, w.nx, x as i64, y as i64)?;
    if col.soil < 2 || col.top as usize + 3 >= w.nz { return None }
    let base = col.soil_at(0);
    let c = w.get(x, y, base[2] + 1);
    if !(c.substance == GRASS || (litter_ok && c.substance == LEAVES) || (c.substance == NONE && c.solid_mass().0 == 0 && c.water.0 == 0 && c.ice.0 == 0)) { return None }
    // Room for its first leaves: air, or the top of a tall tuft.
    let c = w.get(x, y, base[2] + 2);
    if !(c.substance == GRASS || (c.substance == NONE && c.solid_mass().0 == 0 && c.water.0 == 0 && c.ice.0 == 0)) { return None }
    let b = w.get(base[0], base[1], base[2]);
    let parts = tissue_parts(&w.subs, WOOD, SPECIES[species as usize].seed);
    if (0..3).any(|k| b.solid[k].0 < parts[k] * 2) { return None }
    Some(base)
}

/// The bricks a seedling on soil cell `base` needs at 10 cm: the soil its
/// first roots draw on, and room for its first shoot (see [`Tree::ground`]).
pub fn seedling_ground(w: &World, cols: &[Column], col_at: &[u32], base: [usize; 3]) -> std::collections::BTreeSet<[i32; 3]> {
    let mut out = Default::default();
    let b = [base[0] as i64, base[1] as i64, base[2] as i64];
    let r = ground::GROW_ROOM;
    ground::bricks(w, [b[0] - r, b[1] - r, b[2]], [b[0] + r, b[1] + r, b[2] + 1 + r], &mut out);
    for dy in -2..=2 { for dx in -2..=2 {
        if let Some((_, c)) = column_at(cols, col_at, w.nx, b[0] + dx, b[1] + dy) {
            let d = grass::soil_depth(w, c) as i64;
            if d > 0 { let t = c.soil_at(0); let t = [t[0] as i64, t[1] as i64, t[2] as i64]; ground::bricks(w, [t[0], t[1], t[2] - d + 1], t, &mut out) }
        }
    }}
    out
}

/// [`plant`], also through loose leaf litter on the ground cell when
/// `litter_ok` (the caller has checked no living tree holds it): the litter
/// goes into the soil like grass does.
#[allow(clippy::too_many_arguments)]
pub fn plant_through(sim: &mut Sim, cols: &[Column], col_at: &[u32], x: usize, y: usize, species: u8, id: u32, seed: u64, doy: u32, litter_ok: bool) -> Option<Tree> {
    let base = seedbed(&sim.world, cols, col_at, x, y, species, litter_ok)?;
    let sp = &SPECIES[species as usize];
    let stem = [x, y, base[2] + 1];
    let mut t = Tree {
        species, id, seed, base: [base[0] as u16, base[1] as u16, base[2] as u16], alive: true, death: None, age_days: 0, year: 0,
        nodes: vec![Node { parent: NIL, born: 0, hops: 0, dir: UP, len: 1, order: 0, flags: 0, low: 0, rings: 0, leaf_n: 0, ring_skip: 0, leaf_skip: 0, q: 0 }],
        roots: 0, reserve: 0, next_root: 0, root_skip: Vec::new(),
        pending: 0, light_age: u32::MAX / 2, last_doy: doy, leaves_on: (60..250).contains(&doy), flushed: (60..250).contains(&doy) as u16, checked: 0, seeded: 0, last_build: 0,
        npp_year: 0, stress_days: 0, stress_years: 0, stem_um: 0, built_npp: 0, leaf_aim: 0, leaf_open: 0, q_doy: doy as u16, apar_j: 0, stats: TreeStats::default(),
    };
    let twig = sp.seed / 4;
    let leaf = if t.leaves_on { sp.seed - twig } else { 0 };
    // Planted out of season, the rest of its seed waits as its store, in the
    // soil under it, for spring's first leaves.
    if !t.leaves_on { t.reserve = sp.seed - twig; t.next_root = 1 }
    let cap = sim.world.subs[LEAVES as usize].full_mass.0 * sp.clump_permille / 1_000;
    let starts = t.starts();
    let own = t.own_map(&sim.world, &starts);
    // Grass standing two cells tall (a generated valley's cured tufts) goes
    // into the soil too, or the first leaves would hang over it, joined to
    // nothing.
    let over = [stem[0], stem[1], stem[2] + 1];
    let tall = sim.world.get(over[0], over[1], over[2]).substance == GRASS;
    let mut leaf_cells = Vec::new();
    let mut left = leaf;
    let cl = clump(UP);
    for p in 0..CLUMP_MAX as usize {
        if left <= 0 { break }
        let c = add3(starts[0], cl[p]);
        t.nodes[0].leaf_n = p as u8 + 1;
        if c[2] > base[2] as i64 && (t.probe(&sim.world, &own, c) == Probe::Free || (tall && us(c) == over)) {
            let m = left.min(cap);
            leaf_cells.push((us(c), m));
            left -= m;
        } else { t.nodes[0].leaf_skip |= 1 << p }
    }
    let mut cells = vec![base, stem];
    if tall { cells.push(over) }
    for &(c, _) in &leaf_cells { if !cells.contains(&c) { cells.push(c) } }
    let mut ok = false;
    let r = clock_edit(sim, &cells, 0, |w| {
        let mut f = Flows::default();
        if tall && !push_under(w, over, base, &mut f) { return f }
        let mut kept_water = 0i64;
        if matches!(w.get(stem[0], stem[1], stem[2]).substance, GRASS | LEAVES) {
            // Grass or litter under the seedling: its tissue into the soil;
            // its water stays for the new stem (a dry stem would cook in the
            // sun, WO22/WO31 22 Dec) and only what the stem can't hold dries off.
            let parts = w.get(stem[0], stem[1], stem[2]).solid;
            let c = w.get_mut(stem[0], stem[1], stem[2]);
            c.solid = [Mass(0); 3];
            crate::book::thaw(c);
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
/// `held`: ground cells at its foot that other living trees claim
/// ([`ground_held`]), which its trunk leaves alone.
#[allow(clippy::too_many_arguments)]
pub fn step(s: &Season, sim: &mut Sim, t: &mut Tree, cols: &[Column], col_at: &[u32], doy: u32, days: u32, rot_on: bool, water: Option<&mut crate::water::Allot>, held: &[[i64; 3]]) -> (Option<Result<Booked, Undone>>, After) {
    let mut after = After::default();
    if !t.alive { return (None, after) }
    let due = due(s, t, doy, days);
    t.age_days += days;
    t.pending += days;
    t.light_age = t.light_age.saturating_add(days);
    if doy < t.last_doy { new_year(&sim.world, t) }
    t.last_doy = doy;
    if !t.alive { return (None, after) }
    let sp = t.species();
    if !due.steps { return (None, after) }
    let Due { flush, unfold, fall, check, build, .. } = due;
    let yr = t.year + 1;
    let d = t.pending as i64;
    t.pending = 0;
    let rc = t.root_cells(&sim.world, cols, col_at);
    // Leaf light comes from the flora's batched engine measurement
    // ([`crate::flora::Flora`] refreshes due trees before stepping them).
    t.sync(&sim.world, &rc);
    let backup = t.clone();
    let plan = make_plan(s, &sim.world, t, cols, col_at, rc, doy, flush, unfold, fall, check, build, held);
    let cap = t.apar_on(s, doy) as i128 * d as i128 * 1_000_000;
    let r = clock_edit(sim, &plan.cells, cap, |w| exec(s, w, t, &plan, doy, d, rot_on, water));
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
fn new_year(w: &World, t: &mut Tree) {
    t.year += 1;
    let sp = t.species();
    t.stats.npp_last = t.npp_year;
    t.npp_year = 0;
    t.built_npp = 0;
    let stem = t.stem_diameter_um(w, RING_CELLS) as u32;
    let slow = t.stem_um > 0 && stem < t.stem_um + SLOW_GROWTH_UM.max(sp.ring_max_um / 10);
    t.stem_um = stem;
    if slow || t.stress_days > 60 { t.stress_years = t.stress_years.saturating_add(1) } else { t.stress_years = 0 }
    t.stress_days = 0;
    let h = hash(t.seed, t.id as u64, t.year as u64, 0xdead);
    if background_death(t.seed, t.id, t.year, sp) { t.alive = false; t.death = Some(Death::Background); return }
    if t.stress_years >= sp.starve_years && (h >> 32) % 1_000_000 < STRESS_DEATH_PPM { t.alive = false; t.death = Some(Death::Starvation) }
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
/// under the columns within its lateral root spread: [`ROOT_SPREAD_X10`] / 10 ×
/// its crown radius, at least 2 and at most [`ROOT_SPREAD_MAX`].
pub fn water_zone(w: &World, t: &Tree, cols: &[Column], col_at: &[u32]) -> Vec<[usize; 3]> {
    let (bx, by) = (t.base[0] as i64, t.base[1] as i64);
    let r = (ROOT_SPREAD_X10 * t.crown_radius_cells() / 10).clamp(2, ROOT_SPREAD_MAX);
    let mut zone = Vec::new();
    for o in disc() {
        if o[0] * o[0] + o[1] * o[1] > r * r { break }
        if let Some((_, c)) = column_at(cols, col_at, w.nx, bx + o[0], by + o[1]) {
            for k in 0..grass::soil_depth(w, c) { zone.push(c.soil_at(k)) }
        }
    }
    zone
}

/// The most water the day's weather can draw from the ground a tree's crown
/// covers, µg a day ([`crate::water::potential_ug`]).
pub fn potential_transpiration(s: &Season, t: &Tree, doy: u32) -> i64 {
    // Crown wider than the widest root zone has no ground to draw from.
    let ground = t.crown_area_cells().min(ROOT_SPREAD_MAX * ROOT_SPREAD_MAX * 3_142 / 1_000);
    crate::water::potential_ug(s.reference_um(doy)) * ground
}

/// Water a tree transpires over `d` days if it gets all it wants (µg), and
/// its gross growth then (µg): what its light allows, no more than the
/// weather can draw ([`potential_transpiration`]), and its stomata closing
/// in dry soil (`open`, per mille: [`crate::water::open_permille`]).
fn transpiration_need(s: &Season, t: &Tree, doy: u32, d: i64, open: i64) -> (i64, i64) {
    let sp = t.species();
    let gross = t.apar_on(s, doy) * d * sp.lue_x10 * NPP_X / 10 * grass::f_temp(s.air_mc(doy)) / 1_000;
    let need = (gross * sp.transpiration / NPP_X).min(potential_transpiration(s, t, doy) * d);
    let need = (need as i128 * open.clamp(0, 1_000) as i128 / 1_000) as i64;
    (need, gross.min(need * NPP_X / sp.transpiration))
}

/// What a tree does in the step that adds `days` days ending on `doy`.
#[derive(Copy, Clone, Debug, Default)]
struct Due { flush: bool, unfold: bool, fall: bool, check: bool, build: bool, steps: bool }
/// Works that out from the tree as it is before the step.
fn due(s: &Season, t: &Tree, doy: u32, days: u32) -> Due {
    let mc = s.trend_mc(doy);
    let yr = t.year + 1 + (doy < t.last_doy) as u16;
    let flush = t.flushed != yr && (60..182).contains(&doy) && s.degree_days(doy) >= t.species().leaf_out_dd;
    let unfold = !flush && t.leaves_on && t.flushed == yr && t.leaf_open < t.leaf_aim;
    let fall = t.species().deciduous && t.leaves_on && doy >= 182 && mc < FALL_MC;
    let check = !flush && t.checked != yr && doy >= CHECK_DOY && t.leaves_on && t.flushed == yr;
    let build = !flush && !unfold && !check && t.leaves_on && t.flushed == yr && mc >= GROWTH_MC && doy <= LAST_BUILD_DOY && t.age_days + days >= t.last_build + build_every();
    Due { flush, unfold, fall, check, build, steps: t.pending + days >= TREE_EVERY || flush || fall || check }
}

/// Whether the step that adds `days` days lays new tissue.
pub fn builds(s: &Season, t: &Tree, doy: u32, days: u32) -> bool { let d = due(s, t, doy, days); t.alive && (d.flush || d.unfold || d.build) }

/// The water a tree wants from each cell of its zone in the step [`step`]
/// would take with `days` more days (µg), and its zone's relative
/// extractable water, per mille: transpiration, and, when it builds or
/// comes into leaf, what its tissue lacks and what new tissue from its
/// reserves will hold. Nothing when it won't step.
pub fn water_wants(s: &Season, w: &World, t: &Tree, cols: &[Column], col_at: &[u32], doy: u32, days: u32) -> (crate::water::Want, i64) {
    let due = due(s, t, doy, days);
    if !t.alive || !due.steps || !(t.leaves_on || due.flush) { return (Default::default(), 1_000) }
    let zone = water_zone(w, t, cols, col_at);
    let sp = t.species();
    let open = crate::water::open_permille(w, &zone, sp.dry_permille, sp.wilt_permille);
    let mut want = if t.leaves_on { transpiration_need(s, t, doy, (t.pending + days) as i64, open).0 } else { 0 };
    if due.flush || due.unfold || due.build {
        for (c, kind) in t.tissue(w, &t.starts()) {
            let p = us(c);
            want += (moist_target(w, w.get(p[0], p[1], p[2]), kind) - grass::wetness(w.get(p[0], p[1], p[2]))).max(0);
        }
        want += t.reserve.max(0) * w.subs[LEAVES as usize].typical_moisture / 1_000;
    }
    (crate::water::Want { cells: crate::water::spread(w, &zone, want, sp.wilt_permille), wilt: sp.wilt_permille }, open)
}
/// The water live tissue of `kind` in `cell` holds, µg.
fn moist_target(w: &World, cell: &Cell, kind: u8) -> i64 {
    (cell.solid_mass().0 * w.subs[kind as usize].typical_moisture / 1_000).min(cell.water_capacity(&w.subs).0)
}

#[allow(clippy::too_many_arguments)]
fn make_plan(s: &Season, w: &World, t: &mut Tree, cols: &[Column], col_at: &[u32], rc: Vec<[usize; 3]>, doy: u32, flush: bool, unfold: bool, fall: bool, check: bool, build: bool, held: &[[i64; 3]]) -> Plan {
    let sp = t.species();
    let nx = w.nx;
    let mut plan = Plan { roots: rc, ..Plan::default() };
    for dy in -2..=2 { for dx in -2..=2 {
        if let Some((_, col)) = column_at(cols, col_at, w.nx, t.base[0] as i64 + dx, t.base[1] as i64 + dy) {
            let g = col.grass_at();
            let c = g.map(|v| v as i64);
            if col.soil > 0 && g[2] < w.nz && !held.contains(&c) { plan.ground.push((c, col.soil_at(0))) }
        }
    } }
    let (bx, by) = (t.base[0] as i64, t.base[1] as i64);
    plan.zone = water_zone(w, t, cols, col_at);
    // Where new root cells may go.
    let offs = root_offsets();
    let mut k = t.next_root as usize;
    while plan.new_roots.len() < 6 && k < offs.len() {
        if let Some(c) = root_cell(w, cols, col_at, t.base, offs[k]) { plan.new_roots.push((c, k as u32)) }
        k += 1;
    }
    let any = flush || unfold || fall || check || build;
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
        shed_plan(s, w, t, &starts, &mut plan, doy);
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
        let room = if sp.deciduous { leaf_room(w, t) } else { i64::MAX / 2_000 };
        let deficit = leaf_deficit(t, &l, sp.deciduous);
        let cost_exist = deficit.min(room) * 4 / 3;
        // An under-built stem is thickened before any new extension.
        let stem = stem_deficits(w, t, &starts, &wd);
        let stem_wood = stem_plan(w, t, &mut own, &starts, &mut plan, &stem, (spend - cost_exist).max(0) * 3 / 4);
        let spend = spend - stem_wood * 4 / 3;
        let (cells, scale) = if spend <= cost_exist {
            (0, if deficit > 0 { (spend * 3 / 4 * 1_000 / deficit).min(1_000) } else { 1_000 })
        } else {
            let c1 = (sp.leaf_per_cell + sp.twig_per_cell) * 4 / 3;
            (((spend - cost_exist + c1 / 2) / c1).min(10_000), 1_000)
        };
        if cells > 0 && t.live_nodes() < MAX_NODES {
            extend_plan(w, t, &mut own, &mut starts, &mut plan, cells);
        }
        let (l, _) = t.node_masses(w, &starts);
        // No more leaf than the stem can feed.
        let all = leaf_deficit(t, &l, sp.deciduous);
        let scale = if all > 0 { scale.min((room as i128 * 1_000 / all as i128).min(1_000) as i64) } else { scale };
        // Broad leaves grow out over the next weeks ([`unfolded`]); this
        // step shows the first of them.
        let first = if sp.deciduous { unfolded(s, sp, doy) } else { 1_000 };
        leaves_plan(w, t, &mut own, &starts, &mut plan, &l, scale * first / 1_000, cap_leaf, sp.deciduous);
        t.leaf_aim = if sp.deciduous { scale as u16 } else { 0 };
        t.leaf_open = (t.leaf_aim as i64 * first / 1_000) as u16;
    }
    if unfold {
        let now = (t.leaf_aim as i64 * unfolded(s, sp, doy) / 1_000) as u16;
        if now > t.leaf_open {
            // Each leafy node up to its share of what the spring pays for.
            let (l, _) = t.node_masses(w, &starts);
            let missing: Vec<i64> = (0..t.nodes.len()).map(|i| { let full = leaf_target(t, i); full - (full * now as i64 / 1_000 - l[i]).max(0) }).collect();
            leaves_plan(w, t, &mut own, &starts, &mut plan, &missing, 1_000, cap_leaf, false);
            t.leaf_open = now;
            t.light_age = u32::MAX / 2; // more leaves to light
        }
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
        let root_first = ((leaf * ROOT_PER_LEAF / 1_000 - t.roots).max(0) * 4 / 3).min(spends((reserve - upkeep).max(0)));
        plan.root_add = root_first;
        let buffer = upkeep + if sp.deciduous { leaf * 4 / 3 } else { leaf / 3 } + (t.npp_year * sp.alloc[0] / 256).min(leaf);
        let spare = spends((reserve - root_first - buffer).max(0));
        // Wood and roots get their share of what it made since the last
        // build (net: half the gross, `NPP_X`) as it comes in; the leaf
        // share is what it stores for spring. Before this, wood waited
        // until all of next spring's leaves and shoots were set aside, and
        // a tree with a good income grew no stem in some years.
        let made = (t.npp_year - t.built_npp).max(0) / NPP_X;
        t.built_npp = t.npp_year;
        let shares = (made * (sp.alloc[1] + sp.alloc[2]) / 256).min((reserve - root_first - upkeep).max(0));
        let spend = spare.max(shares);
        if spend > 0 {
            let deficit = leaf_deficit(t, &l, false);
            let fill = if sp.deciduous { deficit.min((leaf_room(w, t) - leaf).max(0)) } else { deficit };
            let leaf_budget = (spare * sp.alloc[0] / 256).min(fill * 4 / 3);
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
    if flush || unfold || build { for &(c, k) in &tissue_before { plan.moisten.push((c, k)) } for &(c, k, _) in &plan.adds { plan.moisten.push((c, k)) } }
    // Leaves and twigs no longer joined face to face to the stem (what they
    // grew on, or a leaf between them, is gone) hang on nothing: they fall as
    // litter.
    if any { drop_unjoined(w, t, &tissue_before, &mut plan) }

    // Landing cells for litter: the ground layer under each falling cell
    // (the cell above the top soil cell), else that soil cell.
    let base_col = column_at(cols, col_at, nx, bx, by).map(|(i, _)| i);
    for d in plan.drops.iter_mut() {
        let c = d.0;
        let hit = column_at(cols, col_at, nx, c[0], c[1]).filter(|(_, col)| col.soil > 0).map(|(i, _)| i).or(base_col);
        if let Some(ci) = hit {
            let col = &cols[ci];
            let g = col.grass_at();
            if g[2] < w.nz && !own.contains_key(&w.key(g[0], g[1], g[2])) { d.2.push(g) }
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
    for (c, soil) in &plan.clears { cells.push(us(*c)); cells.push(*soil) }
    let mut keyed: Vec<(usize, [usize; 3])> = cells.into_iter().map(|p| (w.key(p[0], p[1], p[2]), p)).collect();
    keyed.sort_unstable_by_key(|k| k.0);
    keyed.dedup_by_key(|k| k.0);
    plan.cells = keyed.into_iter().map(|k| k.1).collect();
    plan
}

/// The cells of `set` that chains of shared faces link to `from`.
fn joined_to(from: [i64; 3], set: &std::collections::HashSet<[i64; 3]>) -> std::collections::HashSet<[i64; 3]> {
    let mut joined = std::collections::HashSet::new();
    if !set.contains(&from) { return joined }
    let mut stack = vec![from];
    joined.insert(from);
    while let Some(c) = stack.pop() {
        for d in [[1i64, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
            let q = add3(c, d);
            if set.contains(&q) && joined.insert(q) { stack.push(q) }
        }
    }
    joined
}

/// Leaves and wood that no chain of face-joined tissue (now, or built this
/// step) links to the stem drop as litter. A leaf's clump position is given
/// up; a branch whose axis hangs on nothing falls whole, with all it carries.
fn drop_unjoined(w: &World, t: &mut Tree, tissue: &[([i64; 3], u8)], plan: &mut Plan) {
    let mut set: std::collections::HashSet<[i64; 3]> = tissue.iter().map(|x| x.0).collect();
    // What falls goes first, as it does in the step: a shoot that grows
    // through its own leaf stands where the leaf was. (Taken the other way
    // round, a shoot growing in summer, with the leaves out, seemed to have a
    // gap in it, and all but its first cell was given up.)
    let falls: std::collections::HashSet<[i64; 3]> = plan.drops.iter().map(|d| d.0).collect();
    set.retain(|c| !falls.contains(c));
    // Only what will be laid holds anything up, by the rules it is laid by
    // ([`may_lay`], and while the reserves last): a twig that only a leaf too
    // thin to exist would have joined isn't built either.
    let bare = Cell::default();
    let mut left = t.reserve;
    for &(c, kind, d) in &plan.adds {
        let d = d.min(left * 3 / 4);
        if d <= 0 { break }
        let p = us(c);
        let cell = if falls.contains(&c) { &bare } else { w.get(p[0], p[1], p[2]) };
        let clear = !set.contains(&c) && plan.clears.iter().any(|q| q.0 == c) && matches!(cell.substance, GRASS | LEAVES | KINDLING);
        // (A flat third more for breathing, so the last few cells before the
        // savings run out can be misjudged. A twig left loose by that falls at
        // the next step; one loose for longer: look here first.)
        if set.contains(&c) || may_lay(w, cell, kind, d, clear) { set.insert(c); left -= d * 4 / 3 }
    }
    // Again until nothing is loose: a branch that falls takes wood with it
    // that may have held up another twig or leaf. (Looked at once, that one
    // hung on nothing for the five days to the next step.)
    while drop_loose(w, t, &mut set, plan) {}
}

/// One round of [`drop_unjoined`] on the cells `set` that stand or will be
/// built. Whether anything fell.
fn drop_loose(w: &World, t: &mut Tree, set: &mut std::collections::HashSet<[i64; 3]>, plan: &mut Plan) -> bool {
    let joined = joined_to(t.stem_foot(), set);
    if joined.len() == set.len() { return false }
    let loose = |c: &[i64; 3]| set.contains(c) && !joined.contains(c);
    let starts = t.starts();
    let mut gone: std::collections::HashSet<[i64; 3]> = set.iter().filter(|c| !joined.contains(*c)).copied().collect();
    // Branches first: a loose axis takes its whole subtree with it.
    let mut falls = vec![false; t.nodes.len()];
    if !joined.is_empty() {
        let (_, per) = t.footprint(w, &starts);
        for i in 1..t.nodes.len() {
            if t.nodes[i].dead() { continue }
            let wood: Vec<[i64; 3]> = per[i].iter().filter(|x| x.1 == WOOD).map(|x| x.0).collect();
            let axis: Vec<[i64; 3]> = (0..t.nodes[i].len as usize).map(|k| t.axis(&starts, i, k)).filter(|c| wood.contains(c) && set.contains(c)).collect();
            falls[i] = falls[t.nodes[i].parent as usize] || (!axis.is_empty() && axis.iter().all(|c| loose(c)));
            for &c in &wood {
                if !(falls[i] || loose(&c)) || !set.contains(&c) { continue }
                // Only what stands there now: what was to be built isn't.
                if mass_as(w, c, WOOD) > 0 { plan.drops.push((c, WOOD, Vec::new())) }
                gone.insert(c);
            }
        }
    }
    let mut v = Vec::new();
    for i in 0..t.nodes.len() {
        if t.nodes[i].dead() { continue }
        v.clear();
        t.leaf_cells(&starts, i, &mut v);
        for &(c, pos) in &v {
            if !(falls[i] || loose(&c)) || !set.contains(&c) { continue }
            // A place planned but not laid is given up too: kept, it would count
            // a neighbour's leaf that grew there later as its own.
            if mass_as(w, c, LEAVES) > 0 { plan.drops.push((c, LEAVES, Vec::new())) }
            t.nodes[i].leaf_skip |= 1 << pos;
            gone.insert(c);
        }
        if falls[i] { t.nodes[i].flags |= F_DEAD; t.nodes[i].leaf_n = 0; t.nodes[i].leaf_skip = 0; t.stats.shed_branches += 1 }
    }
    // (With no stem to join, only the leaves fall.)
    if joined.is_empty() { return false }
    plan.adds.retain(|a| !gone.contains(&a.0));
    set.retain(|c| !gone.contains(c));
    true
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

/// The least wood or leaf a new cell is laid with, µg. The engine reads a
/// bond under 1 N as burnt away. A cell's bond is its fill × its strength ×
/// 0.01 m², so at the weakest living strengths asked for (twigs 20 kPa,
/// leaves 10 kPa: `tests/stand.rs`) it takes 5 ‰ of a full twig cell and 10 ‰
/// of a full leaf cell; a quarter to a third more for margin.
fn least_new(w: &World, kind: u8) -> i64 {
    let (thin, least) = if kind == WOOD { (KINDLING, 150) } else { (kind, 80) };
    w.subs[thin as usize].full_mass.0 / least
}
/// Whether a tree lays `d` µg of `kind` in `cell`: its own kind is there, or
/// nothing is, or what is there makes way (`clear`: grass or litter at its
/// foot); and a new cell isn't too thin to hold on ([`least_new`]).
fn may_lay(w: &World, cell: &Cell, kind: u8, d: i64, clear: bool) -> bool {
    let empty = cell.substance == NONE && cell.solid_mass().0 == 0 && cell.water.0 == 0 && cell.ice.0 == 0;
    (clear || empty || is_kind(cell.substance, kind)) && (d >= least_new(w, kind) || !clear && cell.solid_mass().0 > 0)
}

/// The most leaf a stem can feed, µg: real crowns carry leaf in proportion
/// to the stem's cross-section. 0.068 g × D², D the stem's diameter at the
/// foot in mm (young silver birch, 180 trees: *Plants* 2023, 12:1607, table 3;
/// their exponent is 1.982 ± 0.09, so the square allows 3 to 9 % more, most in
/// the thickest stems). D is worked out from the diameter at breast
/// height as they found it, since our stems flare at the foot; a tree too
/// short for that is measured at the foot. Seedlings thinner than any they
/// measured (3.9 mm) have no limit. [U] for oak and hazel, which take birch's
/// figure; spruce, which keeps its needles for years, has none.
fn leaf_room(w: &World, t: &Tree) -> i64 {
    let dbh = t.stem_diameter_um(w, 13);
    let d0 = if dbh > 0 { (dbh + 6_627) * 1_000 / 611 } else { (1..=2).map(|h| t.stem_diameter_um(w, h)).max().unwrap_or(0) }; // µm
    if d0 < 3_900 { return i64::MAX / 2_000 }
    (68_000i128 * d0 as i128 * d0 as i128 / 1_000_000) as i64
}

/// Plans leaves for every leafy node: `scale` per mille of each deficit,
/// first topping up its own leaf cells, then claiming clump positions.
#[allow(clippy::too_many_arguments)]
fn leaves_plan(w: &World, t: &mut Tree, own: &mut Own, starts: &[[i64; 3]], plan: &mut Plan, l: &[i64], scale: i64, cap: i64, _all: bool) {
    let sp = t.species();
    let leafy = t.leafy_set();
    // Cells holding its tissue now or getting some this step.
    let mut solid: std::collections::HashSet<usize> = plan.adds.iter().map(|a| w.key(a.0[0] as usize, a.0[1] as usize, a.0[2] as usize)).collect();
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
            // Too little yet to start a leaf: the place stays anyone's.
            if cap.min(need) < least_new(w, LEAVES) { break }
            t.nodes[i].leaf_n += 1;
            // Only where it touches the tree face to face: the engine bonds
            // faces only, and a clump cell joined by an edge or a corner
            // would hang on nothing (see `bond_structure`).
            let touches = [[1i64, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]].iter().any(|d| {
                let q = add3(c, *d);
                w.inside(q[0], q[1], q[2]) && solid.contains(&w.key(q[0] as usize, q[1] as usize, q[2] as usize))
            });
            if c[2] > t.base[2] as i64 && touches && t.probe(w, own, c) == Probe::Free {
                own.insert(w.key(c[0] as usize, c[1] as usize, c[2] as usize), (i as u16, LEAVES, p as u8));
                solid.insert(w.key(c[0] as usize, c[1] as usize, c[2] as usize));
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
    let key = w.key(p[0] as usize, p[1] as usize, p[2] as usize);
    if let Some(&(j, LEAVES, pos)) = own.get(&key) {
        if mass_as(w, p, LEAVES) > 0 { plan.drops.push((p, LEAVES, Vec::new())) }
        // Nor does the leaf this step was going to lay there: laid first, it
        // kept the wood out, and the shoot's segment stayed without any.
        plan.adds.retain(|a| a.0 != p || a.1 != LEAVES);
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
            if (0..=hops as i64).any(|j| !t.can_join(w, own, add3(from, scale3(*d, j)), *d)) { continue }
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
            if !t.can_join(w, own, at, d) { break }
            at = add3(at, d);
        }
        if axis.is_empty() { break }
        let ni = t.nodes.len();
        let flags = if !terminal && seg == 0 { F_LATERAL } else { 0 };
        t.nodes.push(Node { parent: prev as u16, born: t.year, hops, dir: k as u8, len: axis.len() as u8, order, flags, low: 0, rings: 0, leaf_n: 0, ring_skip: 0, leaf_skip: 0, q: t.nodes[prev].q });
        starts.push(s);
        for &c in &axis {
            displace(w, t, own, starts, plan, c);
            own.insert(w.key(c[0] as usize, c[1] as usize, c[2] as usize), (ni as u16, WOOD, 255));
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
            own.insert(w.key(c[0] as usize, c[1] as usize, c[2] as usize), (ni as u16, WOOD, 254));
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
    let weights: Vec<i128> = (0..n).map(|i| if t.nodes[i].dead() { 0 } else { lsub[i] as i128 * (t.nodes[i].len as usize + t.stepped_over(starts, i).len()) as i128 }).collect();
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
    joints.retain(|c| w.inside(c[0], c[1], c[2]) && own.get(&w.key(c[0] as usize, c[1] as usize, c[2] as usize)) == Some(&(i as u16, WOOD, 254)));
    let put = |plan: &mut Plan, c: [i64; 3], want: i64| -> i64 {
        let key = w.key(c[0] as usize, c[1] as usize, c[2] as usize);
        let room = (full - mass_as(w, c, WOOD) - plan.planned.get(&key).copied().unwrap_or(0)).max(0);
        let x = room.min(want);
        if x > 0 {
            if let Some(soil) = plan.loose_ground(w, c, &[GRASS, LEAVES]) { plan.clear(c, soil) }
            plan.adds.push((c, WOOD, x));
            *plan.planned.entry(key).or_insert(0) += x;
        }
        x
    };
    // Axis cells first, evenly, up to full.
    // A cell thinner than a new twig first (a speck holds no bond: see
    // `bond_structure`), then all of them evenly.
    let twig = t.species().twig_per_cell;
    for &c in axis.iter().chain(joints.iter()) {
        if a <= 0 { break }
        if !w.inside(c[0], c[1], c[2]) { continue }
        let key = w.key(c[0] as usize, c[1] as usize, c[2] as usize);
        let have = mass_as(w, c, WOOD) + plan.planned.get(&key).copied().unwrap_or(0);
        if have < twig { a -= put(plan, c, (twig - have).min(a)) }
    }
    let per = a / (len + joints.len()) as i64;
    for &c in axis.iter().chain(joints.iter()) { if w.inside(c[0], c[1], c[2]) { a -= put(plan, c, per) } }
    // Then rings round the axis (and the cells it stepped over): claimed
    // positions first, then new ones.
    let axis: Vec<[i64; 3]> = t.stepped_over(starts, i).into_iter().chain(axis).collect();
    let rg = ring(main_axis(DIRS[t.nodes[i].dir as usize]));
    let mut r = 0usize;
    while a > 0 && r < RING_MAX as usize {
        if r >= t.nodes[i].rings as usize {
            // Claim position r where its cells are free (or own leaves, or
            // a side branch it grows round, or grass and litter at the foot
            // of the stem); skip it only if none is. Not for a few grams.
            if a < twig { break }
            let free: Vec<bool> = axis.iter().map(|&c| add3(c, rg[r])).map(|p| match t.probe(w, own, p) {
                Probe::Free | Probe::Own(_, LEAVES, _) => true,
                Probe::Own(n, WOOD, _) => t.grows_from(n as usize, i),
                Probe::Blocked => plan.loose_ground(w, p, &[GRASS, LEAVES, KINDLING]).is_some(),
                _ => false,
            }).collect();
            t.nodes[i].rings = r as u8 + 1;
            if !free.iter().any(|f| *f) { t.nodes[i].ring_skip |= 1 << r; r += 1; continue }
            for (k, &c) in axis.iter().enumerate() {
                if !free[k] { continue }
                let p = add3(c, rg[r]);
                displace(w, t, own, starts, plan, p);
                // A fallen twig there goes the way of the grass.
                if !own.contains_key(&w.key(p[0] as usize, p[1] as usize, p[2] as usize)) {
                    if let Some(soil) = plan.loose_ground(w, p, &[KINDLING]) { plan.clear(p, soil) }
                }
                own.insert(w.key(p[0] as usize, p[1] as usize, p[2] as usize), (i as u16, WOOD, r as u8));
            }
        }
        if t.nodes[i].ring_skip >> r & 1 == 0 {
            // Spread evenly over the position's cells that are this node's.
            let mine: Vec<[i64; 3]> = axis.iter().map(|&c| add3(c, rg[r])).filter(|p| w.inside(p[0], p[1], p[2]) && own.get(&w.key(p[0] as usize, p[1] as usize, p[2] as usize)).map_or(false, |o| o.0 as usize == i && o.1 == WOOD)).collect();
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
fn shed_plan(s: &Season, w: &World, t: &mut Tree, starts: &[[i64; 3]], plan: &mut Plan, doy: u32) {
    let sp = t.species();
    let n = t.nodes.len();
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
    // The season so far: its days with leaves, and respiration over them.
    let first = if sp.deciduous { leaf_out_doy(s, sp).min(doy) } else { 1 };
    let days = (doy as i64 - first as i64).max(1);
    let warmth: i64 = (first..doy).map(|d| q10_permille(s.air_mc(d))).sum();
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
        // Its income: its share, by the light it took in, of what the tree
        // really made this season (short of water, far less than the light
        // alone would give; the branches' incomes add up to the tree's).
        let gross = (t.npp_year as i128 * qsub[i] as i128 / qsub[0].max(1) as i128) as i64;
        // Its upkeep over the same days: maintenance plus rebuilding its
        // leaves (4/3 of their mass over a ~150-day season, or over their
        // lifespan for evergreens).
        let upkeep = ((lsub[i] as i128 * LEAF_RM as i128 + wsub[i] as i128 * WOOD_RM as i128) * warmth as i128 / 100_000_000) as i64
            + (lsub[i] as i128 * 4 * days as i128 / 3 / rebuild_days as i128) as i64;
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
/// Moves what lies in ground cell `p` into the soil cell under it, with as
/// much of its water as the soil has room for (the rest dries off), and
/// leaves air. False, with nothing changed, if the soil can't take it.
fn push_under(w: &mut World, p: [usize; 3], soil: [usize; 3], f: &mut Flows) -> bool {
    let mut cell = *w.get(p[0], p[1], p[2]);
    crate::book::thaw(&mut cell);
    let parts = [cell.solid[0].0, cell.solid[1].0, cell.solid[2].0];
    if w.get(soil[0], soil[1], soil[2]).substance != SOIL || !lands(w, soil, parts, LEAVES) { return false }
    let b = w.get_mut(soil[0], soil[1], soil[2]);
    for k in 0..3 { b.solid[k].0 += parts[k] }
    let b = w.get(soil[0], soil[1], soil[2]);
    let sinks = (b.water_capacity(&w.subs).0 - b.water.0 - b.ice.0).clamp(0, cell.water.0);
    w.get_mut(soil[0], soil[1], soil[2]).water.0 += sinks;
    f.vapour_out += cell.water.0 - sinks;
    let q = w.get_mut(p[0], p[1], p[2]);
    q.solid = [Mass(0); 3];
    q.water.0 = 0;
    q.ice.0 = 0;
    q.substance = NONE;
    true
}

/// Ground-layer cells within 2 of tree `k`'s stem that other living trees
/// claim (a seedling at its foot).
pub fn ground_held(w: &World, trees: &[Tree], k: usize, cols: &[Column], col_at: &[u32]) -> Vec<[i64; 3]> {
    let me = &trees[k];
    let mut near = Vec::new();
    for dy in -2..=2 { for dx in -2..=2 {
        if let Some((_, col)) = column_at(cols, col_at, w.nx, me.base[0] as i64 + dx, me.base[1] as i64 + dy) { near.push(col.grass_at().map(|v| v as i64)) }
    } }
    let Some(top) = near.iter().map(|c| c[2]).max() else { return near };
    let mut held = Vec::new();
    let (mut wood, mut joints, mut leaves) = (Vec::new(), Vec::new(), Vec::new());
    for (j, t) in trees.iter().enumerate() {
        if j == k || !t.alive { continue }
        let starts = t.starts();
        for i in 0..t.nodes.len() {
            // Nothing a node claims lies more than a clump's reach below it.
            if t.nodes[i].dead() || starts[i][2].min(t.end(&starts, i)[2]) > top + 8 { continue }
            wood.clear(); joints.clear(); leaves.clear();
            t.wood_cells(&starts, i, &mut wood);
            t.joint_cells(&starts, i, &mut joints);
            t.leaf_cells(&starts, i, &mut leaves);
            held.extend(wood.iter().chain(&leaves).map(|c| c.0).chain(joints.iter().copied()).filter(|c| near.contains(c)));
        }
    }
    held
}

fn exec(s: &Season, w: &mut World, t: &mut Tree, plan: &Plan, doy: u32, days: i64, rot_on: bool, mut water: Option<&mut crate::water::Allot>) -> Flows {
    let sp = t.species();
    let mut f = Flows::default();
    let mc = s.air_mc(doy);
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
    let apar = t.apar_on(s, doy);
    if t.leaves_on && apar > 0 && ft > 0 {
        // No more than the weather can draw through its crown: growth is
        // paid for in water, and the sun and air limit that too. In drying
        // soil its stomata close: it lives on its reserves, and starves when
        // they no longer pay its upkeep (above). Days with its whole root
        // zone at wilting count as well. (Counting those days is our own rule, not
        // sourced. The sourced one, too little stem growth, is in
        // `new_year`.)
        let (avail, open) = match water.as_deref() {
            Some(a) => (plan.zone.iter().map(|&p| a.room(w, p)).sum(), a.open),
            None => (zone_available(w, &plan.zone, sp.wilt_permille), crate::water::open_permille(w, &plan.zone, sp.dry_permille, sp.wilt_permille)),
        };
        let (need, mut gross) = transpiration_need(s, t, doy, days, open);
        if need > avail { gross = avail * NPP_X / sp.transpiration }
        // (Frozen ground gives no water, but isn't drought.)
        let frozen = || plan.zone.iter().any(|&p| { let c = w.get(p[0], p[1], p[2]); c.ice.0 > 0 && c.water.0 + c.ice.0 > c.water_capacity(&w.subs).0 * sp.wilt_permille / 1_000 });
        if open <= 0 && !frozen() { t.stress_days += days as u32 }
        let dep = deposit(w, t, &mut rc, plan, gross, &mut rot, &mut f);
        let want = dep * sp.transpiration / NPP_X;
        let tr = take_share(w, &plan.zone, want, sp.wilt_permille, &mut water);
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
            crate::book::thaw(c);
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
    let mut cleared: Vec<[i64; 3]> = Vec::new();
    for &(c, kind, d) in &plan.adds {
        let total = t.reserve;
        let p = us(c);
        let cell = *w.get(p[0], p[1], p[2]);
        // Grass or litter at its foot that the trunk spreads over.
        let clear = plan.clears.iter().find(|q| q.0 == c && !cleared.contains(&c) && matches!(cell.substance, GRASS | LEAVES | KINDLING)).map(|q| q.1);
        let d = d.min(total * 3 / 4);
        if d <= 0 {  break }
        if !may_lay(w, &cell, kind, d, clear.is_some()) {  continue }
        // Too little to hold any organic matter (a few µg, all of it
        // mineral by rounding): a speck the engine can't carry. Skip it.
        let parts = tissue_parts(&w.subs, kind, d);
        if parts[VOLATILE] == 0 || parts[CHAR] == 0 {  continue }
        if let Some(soil) = clear { if !push_under(w, p, soil, &mut f) { continue } cleared.push(c) }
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
            let Some(wsrc) = pick(w, &plan.zone, &mut rot, |cell| cell.water.0 >= water) else {  continue };
            let Some(msrc) = pick(w, &plan.zone, &mut rot, |cell| cell.solid[MINERAL].0 >= parts[MINERAL] * 50) else {  continue };
            w.get_mut(p[0], p[1], p[2]).substance = LEAVES;
            if let Some(fl) = add_tissue(w, p, LEAVES, d, msrc, wsrc) {
                f.add(fl);
                let gr = respire_reserves(w, &rc, &mut t.reserve, d * 4 / 3, &mut f);
                t.stats.growth_resp += (gr - d).max(0);
            }
        }
        // Nothing built: the cell stays air.
        let c = w.get_mut(p[0], p[1], p[2]);
        if c.solid_mass().0 == 0 && c.water.0 == 0 && c.ice.0 == 0 { c.substance = NONE;  }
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
            // (By what stands there now: a twig may have taken its leaf's place.)
            let cell = w.get(p[0], p[1], p[2]);
            if !is_kind(cell.substance, kind) || !seen.insert(p) { want.push(0); continue }
            let target = moist_target(w, cell, kind);
            let have = cell.water.0 + cell.ice.0;
            if have > target {
                f.vapour_out += have - target;
                let c = w.get_mut(p[0], p[1], p[2]);
                crate::book::thaw(c);
                c.water.0 = target;
                want.push(0);
            } else { want.push(target - have); need += target - have }
        }
        let mut got = take_share(w, &plan.zone, need, sp.wilt_permille, &mut water);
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
        // Ground held at 40 cm takes no seed until something refines it: the
        // tree keeps it.
        if !editable(sim, cell) { continue }
        match lands.iter_mut().find(|l| l.0 == cell) { Some(l) => l.1 += u * sp.seed, None => lands.push((cell, u * sp.seed)) }
    }
    if lands.is_empty() { return 0 }
    let mut cells: Vec<[usize; 3]> = rc.clone();
    for l in &lands { cells.push(l.0) }
    let mut keyed: Vec<(usize, [usize; 3])> = cells.iter().map(|p| (w.key(p[0], p[1], p[2]), *p)).collect();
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
    let open = gc.substance == GRASS || (gc.substance == NONE && gc.solid_mass().0 == 0 && gc.water.0 == 0 && gc.ice.0 == 0)
        || (gc.substance == LEAVES && !owned.contains(&w.key(g[0], g[1], g[2])));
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

/// Marks the leaf cells a tree holds as living, or dead if it is
/// (`Cell::living`; see [`crate::flora::Flora::mark_living`]). Its places may
/// be in bricks the world holds no cells of (a dead tree's ground isn't held
/// at 10 cm), so only inside `Sim::edit_kept`.
pub fn mark_living(w: &mut World, t: &Tree) {
    for p in t.footprint(w, &t.starts()).1.into_iter().flatten().map(|(c, _)| us(c)) {
        let c = *w.get(p[0], p[1], p[2]);
        if c.substance != LEAVES || c.living == t.alive { continue }
        match w.try_idx(p[0], p[1], p[2]) {
            // (Moves no matter: the brick sleeps on.)
            Some(i) if w.at_10cm(p[0], p[1], p[2]) => w.cells[i].living = t.alive,
            _ => w.set(p[0], p[1], p[2], fv_core::cell::Cell { living: t.alive, ..c }),
        }
    }
}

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
            if w.inside(r[0], r[1], r[2]) && w.try_idx(r[0] as usize, r[1] as usize, r[2] as usize).is_some() && empty(w, r) { w.get_mut(r[0] as usize, r[1] as usize, r[2] as usize).bonds &= !bits[ax] }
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

#[cfg(test)]
mod foot {
    use super::*;
    use fv_core::rad::Sky;
    use fv_core::units::celsius;

    fn field() -> Sim {
        let mut w = World::new(16, 16, 24, 11, celsius(12));
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1_000, 2, celsius(12), &subs);
        let soil = Cell::solid_of(SOIL, 1_000, 150, celsius(12), &subs);
        for y in 0..16 { for x in 0..16 { for z in 0..2 { w.set(x, y, z, stone) } for z in 2..6 { w.set(x, y, z, soil) } } }
        Sim::new(w, Sky::afternoon())
    }

    #[test]
    fn what_a_trunk_pushes_aside_goes_into_the_soil() {
        let mut w = field().world;
        let subs = w.subs.clone();
        for kind in [GRASS, LEAVES, KINDLING] {
            w.set(4, 4, 6, Cell::solid_of(kind, 100, 1_000, celsius(12), &subs));
            let all = |w: &World| { let (a, b) = (w.get(4, 4, 6), w.get(4, 4, 5)); [a.solid[0].0 + b.solid[0].0, a.solid[1].0 + b.solid[1].0, a.solid[2].0 + b.solid[2].0, a.water.0 + b.water.0] };
            let before = all(&w);
            let mut f = Flows::default();
            assert!(push_under(&mut w, [4, 4, 6], [4, 4, 5], &mut f));
            let after = all(&w);
            assert_eq!(before[..3], after[..3], "every gram of tissue is in the soil");
            assert_eq!(before[3], after[3] + f.vapour_out, "its water too, or booked as vapour");
            assert_eq!(w.get(4, 4, 6).substance, NONE);
        }
        // No soil under it: nothing moves.
        w.set(4, 4, 6, Cell::solid_of(GRASS, 100, 1_000, celsius(12), &subs));
        let m = w.get(4, 4, 6).solid_mass().0;
        assert!(!push_under(&mut w, [4, 4, 6], [4, 4, 8], &mut Flows::default()));
        assert_eq!(w.get(4, 4, 6).solid_mass().0, m);
    }

    #[test]
    fn a_trunk_leaves_a_seedling_at_its_foot_alone() {
        let mut sim = field();
        let mut f = crate::flora::Flora::new(&sim, 1, 120);
        f.plant_tree(&mut sim, 8, 8, 0).expect("planted");
        f.plant_tree(&mut sim, 10, 8, 0).expect("planted");
        let held = ground_held(&sim.world, &f.trees, 0, &f.columns, &f.col_at);
        assert!(held.contains(&[10, 8, 6]), "the seedling's stem is held: {held:?}");
        let theirs = f.trees[1].claimed_cells(&sim.world);
        for c in &held { assert!(theirs.contains(&sim.world.idx(c[0] as usize, c[1] as usize, c[2] as usize)), "{c:?} is the seedling's") }
        // A dead one holds nothing.
        f.trees[1].alive = false;
        assert!(ground_held(&sim.world, &f.trees, 0, &f.columns, &f.col_at).is_empty());
    }

    #[test]
    fn a_tree_does_not_grow_into_anothers_wood() {
        let mut sim = field();
        let mut f = crate::flora::Flora::new(&sim, 1, 120);
        f.plant_tree(&mut sim, 8, 8, 0).expect("planted");
        let t = &f.trees[0];
        let own = t.own_map(&sim.world, &t.starts());
        let (&i, _) = own.iter().filter(|(_, o)| o.1 == LEAVES).min_by_key(|(i, _)| **i).expect("it has leaves");
        let p = (0..24).flat_map(|z| (0..16).flat_map(move |y| (0..16).map(move |x| [x, y, z]))).find(|p| sim.world.idx(p[0], p[1], p[2]) == i).unwrap();
        let at = p.map(|v| v as i64);
        assert!(matches!(t.probe(&sim.world, &own, at), Probe::Own(_, LEAVES, _)));
        let wood = Cell::solid_of(WOOD, 500, 900, celsius(12), &sim.world.subs.clone());
        sim.world.set(p[0], p[1], p[2], wood);
        assert!(t.probe(&sim.world, &own, at) == Probe::Blocked, "another tree's wood is there now");
    }

    #[test]
    fn a_thick_branch_takes_in_its_own_twigs_but_not_anothers() {
        let mut sim = field();
        let mut f = crate::flora::Flora::new(&sim, 1, 120);
        f.plant_tree(&mut sim, 8, 8, 0).expect("planted");
        let mut t = f.trees[0].clone();
        let dir = |d: [i64; 3]| DIRS.iter().position(|e| *e == d).unwrap() as u8;
        let node = |parent, d, len, order, flags, rings| Node { parent, born: 0, hops: 0, dir: dir(d), len, order, flags, low: 0, rings, leaf_n: 0, ring_skip: 0, leaf_skip: 0, q: 0 };
        t.nodes = vec![
            node(NIL, [0, 0, 1], 3, 0, 0, 0),                // trunk, z 6–8
            node(0, [1, 0, 0], 3, 1, F_LATERAL, 8),          // a thick branch, x 9–11 at z 8
            node(0, [0, 0, 1], 1, 0, 0, 0),                  // trunk goes on
            node(2, [1, 0, 0], 2, 1, F_LATERAL, 0),          // a second branch above it
            node(3, [0, 1, -1], 1, 2, F_LATERAL, 0),         // its twig, down beside the first
            node(1, [0, -1, 0], 1, 2, F_LATERAL, 0),         // the first branch's own twig
            node(1, [1, 0, 0], 1, 1, 0, 8),                  // the first branch goes on
        ];
        let starts = t.starts();
        assert_eq!((starts[4], starts[5]), ([10, 9, 8], [11, 7, 8]), "both twigs touch the first branch");
        let own = t.own_map(&sim.world, &starts);
        let who = |c: [i64; 3]| own[&sim.world.idx(c[0] as usize, c[1] as usize, c[2] as usize)].0;
        assert_eq!(who(starts[5]), 1, "its own twig's foot is taken in");
        assert!(t.grows_from(5, 6) && t.grows_from(5, 1), "a twig from further back along the same branch is its own too");
        assert!(!t.grows_from(4, 6) && t.grows_from(4, 2), "but not another branch's; the trunk's are all");
        assert_eq!(who(starts[4]), 4, "the other branch's twig keeps its foot, so shedding the first can't cut it off");
    }
}
