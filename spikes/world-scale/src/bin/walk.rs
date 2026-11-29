//! Spike C: a walkable 1 km² valley built from seed + edits + coarse fields,
//! measured along a scripted walk past a small fire.
//!
//!     cargo run --release --bin walk            # the walk, the rerun and the fine-all-along reference
//!     cargo test --release --bin walk           # the checks, on a small world
//!
//! What it is (brief 10, D1 option C and D4 option B, on the CPU):
//! - **Generated:** terrain, soil, green grass, a dry meadow and a few trees,
//!   from a seed, in integer maths (genedits' generator plus trees). Nothing is
//!   stored for ground nobody has changed.
//! - **Edited:** a canonical edit log of (material, fuel) per changed cell:
//!   digs, placed blocks, and fuel burnt by the fire (folded in when a brick
//!   sleeps, or written directly by the far-field fire).
//! - **Coarse:** 6.4 m cells over the whole valley holding the *deviation* of
//!   heat, O₂ and combustion products from a generated background climate
//!   (a steady lapse rate). Only cells that deviate are stored; they diffuse
//!   and relax toward the background every 64 ticks (3.2 s), and what relaxes
//!   is booked to a climate reservoir.
//! - **Fine:** 8³ bricks of 10 cm cells. Bricks within `r_res` of the observer
//!   are *materialised* (materials only, 1 B a cell). A brick is *awake*
//!   (full state, simulated every tick) only where something deviates from
//!   ambient: a fire, its plume, a dig. Quiet air and ambient ground are never
//!   awake, so they cost nothing per tick.
//! - **Far-field fire:** when the observer walks off, burning bricks fold and
//!   their 6.4 m column carries on as a sweep at a fixed rate of spread. It
//!   burns the meadow's dry grass cell by cell into the edit log and books
//!   the heat, O₂ and products into the coarse cell. When the observer
//!   returns, the front row is re-ignited at 10 cm with heat drawn from the
//!   coarse cell.
//!
//! The fine physics is a **stand-in for fv-core**, not fv-core: integer heat
//! conduction (µ-exact, antisymmetric faces, a buoyant upward term between
//! gas cells), O₂/product diffusion between gas cells, and one combustion
//! reaction (fuel + O₂ → 2 products, 15 J/mg). It keeps fv-core's contract:
//! integer stores, each pass reads the previous tick and writes only its own
//! brick, books exact. Costs are reported for the stand-in and scaled to
//! fv-core and to the M4 Pro GPU numbers of store §25.
use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        LIVE.fetch_add(l.size(), Relaxed);
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        LIVE.fetch_sub(l.size(), Relaxed);
        System.dealloc(p, l)
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        LIVE.fetch_add(n, Relaxed);
        LIVE.fetch_sub(l.size(), Relaxed);
        System.realloc(p, l, n)
    }
}
#[global_allocator]
static A: Counting = Counting;

// ---------------------------------------------------------------- world ----

const SEED: u64 = 0x5eed_0f_7a11e7;
const B: i64 = 8; // brick side, cells
const W: i64 = 10_000; // cells across: 1 km at 10 cm
const DEPTH: i64 = 640; // 64 m of height
const BZ: i64 = DEPTH / B;
const CB: i64 = 64; // coarse cell side, fine cells (6.4 m)
const CW: i64 = (W + CB - 1) / CB;
const CD: i64 = DEPTH / CB;
const NOM: i64 = CB * CB * CB; // fine cells per coarse cell (nominal litres)
const RIVER_LEVEL: i64 = 118;
const PLUME_BRICKS: i64 = 2;

const AIR: u8 = 0;
const STONE: u8 = 1;
const SOIL: u8 = 2;
const GRASS: u8 = 3; // green: carries fuel but never ignites in this stand-in
const ASH: u8 = 4;
const WOOD: u8 = 5; // trunks: solid, not burnt by this stand-in
const ORE: u8 = 6;
const WATER: u8 = 7;
const DRY: u8 = 8; // the meadow's dry grass
const LEAF: u8 = 9;

/// Gas-filled cells (they hold O₂ and products, and mix).
fn porous(m: u8) -> bool { matches!(m, AIR | GRASS | ASH | DRY | LEAF) }
/// Heat capacity, mJ/K per cell. Burnables and ash share one value so a
/// cell's ambient energy doesn't change when it burns out.
fn cap(m: u8) -> i64 {
    match m {
        AIR => 1_200,
        GRASS | ASH | DRY | LEAF => 3_000,
        WOOD => 1_000_000,
        WATER => 4_200_000,
        _ => 2_000_000,
    }
}
/// Fuel the generator gives a cell, mg.
fn gen_fuel(m: u8) -> i64 { match m { DRY | GRASS => 4_000, LEAF => 3_000, WOOD => 400_000, _ => 0 } }
fn ignite_mk(m: u8) -> i64 { match m { DRY => 500_000, LEAF => 550_000, _ => i64::MAX } }
fn burn_max(m: u8) -> i64 { match m { DRY => 40, LEAF => 30, _ => 0 } }
const HEAT: i64 = 15_000; // mJ per mg of fuel burnt
const O2_BG: i64 = 280; // mg per litre of gas
const P_BG: i64 = 1;
const G_GAS: i64 = 120; // mJ/K per tick across a gas–gas face
const G_SOLID: i64 = 10; // any face touching a solid
const G_RISE: i64 = 200; // extra, upward only, when the lower gas is hotter
fn t_bg(z: i64) -> i64 { 288_000 - z * 65 / 100 } // mK: 6.5 K/km lapse
fn e_amb(m: u8, z: i64) -> i64 { cap(m) * t_bg(z) / 1000 }

/// The energy a gas cell takes from its coarse cell's temperature deviation.
fn amb_share(m: u8, dt_mk: i64) -> i64 { if porous(m) { cap(m) * dt_mk / 1000 } else { 0 } }

fn hash(seed: u64, x: u64, y: u64, z: u64) -> u64 {
    let mut h = seed ^ x.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ y.wrapping_mul(0xc2b2_ae3d_27d4_eb4f) ^ z.wrapping_mul(0x1656_67b1_9e37_79f9);
    h ^= h >> 33; h = h.wrapping_mul(0xff51_afd7_ed55_8ccd); h ^= h >> 33; h = h.wrapping_mul(0xc4ce_b9fe_1a85_ec53); h ^ (h >> 33)
}
fn noise(seed: u64, x: i64, y: i64, scale: i64) -> i64 {
    let (gx, gy) = (x.div_euclid(scale), y.div_euclid(scale));
    let (fx, fy) = (x.rem_euclid(scale) * 1000 / scale, y.rem_euclid(scale) * 1000 / scale);
    let v = |a: i64, b: i64| (hash(seed, a as u64, b as u64, 0x7e1) % 1000) as i64;
    let s = |t: i64| t * t * (3000 - 2 * t) / 1_000_000;
    let (sx, sy) = (s(fx), s(fy));
    let top = v(gx, gy) * (1000 - sx) + v(gx + 1, gy) * sx;
    let bot = v(gx, gy + 1) * (1000 - sx) + v(gx + 1, gy + 1) * sx;
    (top * (1000 - sy) + bot * sy) / 1_000_000
}
/// Ground height, cells (as genedits).
fn height(x: i64, y: i64) -> i64 {
    let across = (x - W / 2 - (noise(SEED ^ 1, 0, y, 2_000) - 500) * 3).abs();
    let valley = 120 + across * 250 / (W / 2);
    let detail = (noise(SEED, x, y, 2_400) - 500) * 80 / 1000 + (noise(SEED ^ 2, x, y, 600) - 500) * 30 / 1000
        + (noise(SEED ^ 3, x, y, 150) - 500) * 8 / 1000 + (noise(SEED ^ 4, x, y, 30) - 500) * 2 / 1000;
    (valley + detail).clamp(20, DEPTH - 80)
}

/// A tree in each 8 m grid cell with probability 1/12: a 30 cm trunk 4 m
/// tall and a 1.5 m ball of leaves on top. It fits inside its grid cell.
#[derive(Clone, Copy)]
struct Tree { x: i64, y: i64, base: i64 }
const TG: i64 = 80;
fn tree_in(gx: i64, gy: i64) -> Option<Tree> {
    if hash(SEED ^ 21, gx as u64, gy as u64, 0) % 12 != 0 { return None }
    let x = gx * TG + 20 + (hash(SEED ^ 22, gx as u64, gy as u64, 0) % 40) as i64;
    let y = gy * TG + 20 + (hash(SEED ^ 23, gx as u64, gy as u64, 0) % 40) as i64;
    if x >= W || y >= W { return None }
    let base = height(x, y);
    if base <= RIVER_LEVEL { return None }
    Some(Tree { x, y, base })
}
const TRUNK: i64 = 40;
const CROWN_R: i64 = 15;

/// The scenario's own generated features: where the dry meadow is.
#[derive(Clone, Copy, Debug)]
struct Meadow { x: i64, y: i64, r: i64 }

fn material(x: i64, y: i64, z: i64, h: i64, tree: Option<Tree>, m: &Meadow) -> u8 {
    if let Some(t) = tree {
        if z > h {
            let (dx, dy) = (x - t.x, y - t.y);
            if dx.abs() <= 1 && dy.abs() <= 1 && z <= t.base + TRUNK { return WOOD }
            let dz = z - (t.base + TRUNK + 5);
            if dx * dx + dy * dy + dz * dz <= CROWN_R * CROWN_R { return LEAF }
        }
    }
    if z > h { return if z <= RIVER_LEVEL { WATER } else { AIR } }
    if z == h {
        if h <= RIVER_LEVEL { return SOIL }
        let (dx, dy) = (x - m.x, y - m.y);
        return if dx * dx + dy * dy <= m.r * m.r { DRY } else { GRASS };
    }
    if z > h - 8 { return SOIL }
    if hash(SEED ^ 9, x as u64, y as u64, z as u64) % 200 == 0 { return ORE }
    STONE
}

type BKey = (i64, i64, i64);
type CKey = (i64, i64, i64);
fn ckey_of(k: BKey) -> CKey { (k.0 * B / CB, k.1 * B / CB, k.2 * B / CB) }
fn idx(x: i64, y: i64, z: i64) -> usize { ((z * B + y) * B + x) as usize }

/// Generate one brick's materials: 64 columns of height + tree lookups.
fn generate(k: BKey, m: &Meadow, out: &mut [u8; 512]) {
    let tree = tree_in(k.0 * B / TG, k.1 * B / TG);
    for y in 0..B { for x in 0..B {
        let (wx, wy) = (k.0 * B + x, k.1 * B + y);
        let h = height(wx, wy);
        for z in 0..B { out[idx(x, y, z)] = material(wx, wy, k.2 * B + z, h, tree, m) }
    }}
}

/// Brick layers (inclusive) a brick column's surface spans: every brick
/// holding both solid and non-solid cells, including tree crowns.
fn surface_span(bx: i64, by: i64) -> (i64, i64) {
    let (mut lo, mut hi) = (i64::MAX, i64::MIN);
    for y in 0..B { for x in 0..B {
        let h = height(bx * B + x, by * B + y);
        lo = lo.min(h); hi = hi.max(h.max(RIVER_LEVEL));
    }}
    if let Some(t) = tree_in(bx * B / TG, by * B / TG) {
        let (x0, y0) = (bx * B, by * B);
        if t.x + CROWN_R >= x0 && t.x - CROWN_R < x0 + B && t.y + CROWN_R >= y0 && t.y - CROWN_R < y0 + B {
            hi = hi.max(t.base + TRUNK + 5 + CROWN_R);
        }
    }
    (lo.div_euclid(B), hi.div_euclid(B))
}

// ------------------------------------------------------------- edit log ----

/// One edited cell: what it is now, and the fuel it holds. `gfuel` is the
/// generated fuel, kept only for the books (not part of the canonical log).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Edit { mat: u8, fuel: i64, gfuel: i64 }

#[derive(Default, Clone)]
struct Edits { bricks: BTreeMap<BKey, BTreeMap<u16, Edit>> }
impl Edits {
    /// Record a cell's state against its generated state (dropping no-ops).
    fn set(&mut self, k: BKey, i: usize, gen_mat: u8, mat: u8, fuel: i64) {
        let b = self.bricks.entry(k).or_default();
        if mat == gen_mat && fuel == gen_fuel(gen_mat) { b.remove(&(i as u16)); } else {
            b.insert(i as u16, Edit { mat, fuel, gfuel: gen_fuel(gen_mat) });
        }
        if b.is_empty() { self.bricks.remove(&k); }
    }
    fn get(&self, k: BKey, i: usize) -> Option<Edit> { self.bricks.get(&k).and_then(|b| b.get(&(i as u16)).copied()) }
    fn cells(&self) -> usize { self.bricks.values().map(|b| b.len()).sum() }
    /// Canonical bytes: per brick in key order, the key, then each changed
    /// cell's index, material and fuel.
    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for (k, b) in &self.bricks {
            for v in [k.0 as u16, k.1 as u16, k.2 as u16, b.len() as u16] { out.extend_from_slice(&v.to_le_bytes()) }
            for (&i, e) in b { out.extend_from_slice(&i.to_le_bytes()); out.push(e.mat); out.extend_from_slice(&(e.fuel as u32).to_le_bytes()) }
        }
        out
    }
}

// --------------------------------------------------------------- coarse ----

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct Dev { e: i64, o2: i64, p: i64 }
impl Dev { fn is_zero(&self) -> bool { self.e == 0 && self.o2 == 0 && self.p == 0 } }

/// Far-field fire on a 6.4 m column: a sweep through its 64 × 64 fine
/// columns, from the side the fire came in, `progress` fine columns done.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct FarFire { dir: u8, progress: i64, spread: bool }
fn sweep(dir: u8, k: i64) -> (i64, i64) {
    let (row, along) = (k / CB, k % CB);
    match dir { 0 => (row, along), 1 => (CB - 1 - row, along), 2 => (along, row), _ => (along, CB - 1 - row) }
}

// ---------------------------------------------------------------- fine -----

/// The far side of an awake brick's face that isn't another awake brick:
/// its cells' ambient state (generated + edits + the coarse cell's share),
/// fixed between regrids. Fluxes into it are booked to `ck`.
struct Face { t: [i64; 64], o2: [i64; 64], p: [i64; 64], porous: [bool; 64], ck: CKey }
enum Nbr { Wall, Awake(usize), Quiet(Box<Face>) }

struct Brick {
    key: BKey,
    mat: [u8; 512],
    gmat: [u8; 512],
    e: [i64; 512],
    fuel: [i64; 512],
    o2: [i64; 512],
    p: [i64; 512],
    t: [i64; 512],
    nbr: [Nbr; 6],
    burning: u32,
}
fn face_cell(f: usize, x: i64, y: i64, z: i64) -> usize { (match f { 0 | 1 => y * B + z, 2 | 3 => x * B + z, _ => x * B + y }) as usize }
const DIRS: [(i64, i64, i64); 6] = [(-1, 0, 0), (1, 0, 0), (0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1)];

// ------------------------------------------------------------- scenario ----

#[derive(Clone, Debug)]
struct Config {
    meadow: Meadow,
    /// Waypoints (cells) and speed to reach each, mm per tick.
    path: Vec<(i64, i64, i64, &'static str)>,
    r_res: i64,     // materialisation radius, cells
    r_fine: i64,    // a 6.4 m column is fine-owned if its centre is this close
    ignite_at: i64, // the fire starts when the observer is this close to the meadow
    ros: i64,       // far-field rate of spread, fine columns per coarse step
    fine_always: bool,
    books_every_tick: bool,
    digs: Vec<(i64, i64)>, // ticks and dig/place index
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
struct Books { climate: Dev, edit_out: Dev, injected: i64 }

struct World {
    cfg: Config,
    edits: Edits,
    coarse: BTreeMap<CKey, Dev>,
    far: BTreeMap<(i64, i64), FarFire>,
    far_done: BTreeSet<(i64, i64)>,
    resident: HashMap<BKey, Box<[u8; 512]>>, // materialised bricks (materials only)
    res_cols: HashMap<(i64, i64), (i64, i64)>,
    awake: Vec<Brick>, // sorted by key
    awake_ix: BTreeMap<BKey, usize>,
    books: Books,
    tick: i64,
    obs: (i64, i64), // mm
    seg: usize,
    ignited: bool,
    burnt_fine: i64,
    burnt_far: i64,
    last_burning: i64,
    fronts_back: usize, // far-field fronts handed back to 10 cm
    burnt_leaf: i64,
    // per tick costs
    gen_bricks: usize,
    gen_ns: u128,
}

#[derive(Default, Clone, Debug)]
struct Sample {
    tick: i64, seg: &'static str, x: i64, y: i64,
    resident: usize, awake: usize, awake_burning: usize, awake_air: usize, burning: u32, far: usize, coarse: usize, edits: usize,
    mem: usize, gen_ms: f64, gen_bricks: usize, phys_ms: f64, regrid_ms: f64, coarse_ms: f64, hash: u64,
}

impl World {
    fn new(cfg: Config) -> World {
        let obs = (cfg.path[0].0 * 100, cfg.path[0].1 * 100);
        World {
            cfg, edits: Edits::default(), coarse: BTreeMap::new(), far: BTreeMap::new(), far_done: BTreeSet::new(),
            resident: HashMap::new(), res_cols: HashMap::new(), awake: Vec::new(), awake_ix: BTreeMap::new(),
            books: Books::default(), tick: 0, obs, seg: 1, ignited: false, burnt_fine: 0, burnt_far: 0, last_burning: 0, fronts_back: 0, burnt_leaf: 0,
            gen_bricks: 0, gen_ns: 0,
        }
    }
    fn in_world(k: BKey) -> bool { k.0 >= 0 && k.1 >= 0 && k.2 >= 0 && k.0 < W / B && k.1 < W / B && k.2 < BZ }
    fn obs_cells(&self) -> (i64, i64) { (self.obs.0 / 100, self.obs.1 / 100) }
    fn dist2(&self, x: i64, y: i64) -> i64 { let (ox, oy) = self.obs_cells(); (x - ox).pow(2) + (y - oy).pow(2) }
    fn fine_owned(&self, c: (i64, i64)) -> bool {
        self.cfg.fine_always || self.dist2(c.0 * CB + CB / 2, c.1 * CB + CB / 2) <= self.cfg.r_fine.pow(2)
    }
    fn meadow_touches(&self, c: (i64, i64)) -> bool {
        let m = self.cfg.meadow;
        let nx = m.x.clamp(c.0 * CB, c.0 * CB + CB - 1);
        let ny = m.y.clamp(c.1 * CB, c.1 * CB + CB - 1);
        (nx - m.x).pow(2) + (ny - m.y).pow(2) <= m.r * m.r
    }

    /// A brick's current materials: generated, then edited.
    fn mats(&mut self, k: BKey) -> [u8; 512] {
        if let Some(m) = self.resident.get(&k) { return **m }
        let t = Instant::now();
        let mut m = [0u8; 512];
        generate(k, &self.cfg.meadow, &mut m);
        if let Some(b) = self.edits.bricks.get(&k) { for (&i, e) in b { m[i as usize] = e.mat } }
        self.gen_bricks += 1;
        self.gen_ns += t.elapsed().as_nanos();
        m
    }
    fn ensure_resident(&mut self, k: BKey) {
        if !self.resident.contains_key(&k) { let m = self.mats(k); self.resident.insert(k, Box::new(m)); }
    }
    /// A coarse cell's share for one fine gas cell: `e` is its mean air
    /// temperature deviation (mK, against air's heat capacity over the
    /// nominal volume), o2 and p are mg per litre. Solids get no share: the
    /// coarse field is the air's.
    fn share(&self, ck: CKey) -> Dev {
        let d = self.coarse.get(&ck).copied().unwrap_or_default();
        Dev { e: d.e * 1000 / (NOM * cap(AIR)), o2: d.o2 / NOM, p: d.p / NOM }
    }
    fn add_coarse(&mut self, ck: CKey, d: Dev) {
        if d.is_zero() { return }
        let c = self.coarse.entry(ck).or_default();
        c.e += d.e; c.o2 += d.o2; c.p += d.p;
        if c.is_zero() { self.coarse.remove(&ck); }
    }

    // ------------------------------------------------------ wake / sleep --

    /// Prolong: a brick's cells from generator + edits + its coarse cell's
    /// share. The share is taken out of the coarse cell, so the books hold.
    fn wake(&mut self, k: BKey) {
        if self.awake_ix.contains_key(&k) || !Self::in_world(k) { return }
        let t = Instant::now();
        let mut gmat = [0u8; 512];
        generate(k, &self.cfg.meadow, &mut gmat);
        self.gen_bricks += 1;
        self.gen_ns += t.elapsed().as_nanos();
        let mat = match self.resident.get(&k) { Some(m) => **m, None => {
            let mut m = gmat;
            if let Some(b) = self.edits.bricks.get(&k) { for (&i, e) in b { m[i as usize] = e.mat } }
            m
        }};
        let ck = ckey_of(k);
        let sh = self.share(ck);
        let mut b = Brick {
            key: k, mat, gmat, e: [0; 512], fuel: [0; 512], o2: [0; 512], p: [0; 512], t: [0; 512],
            nbr: [Nbr::Wall, Nbr::Wall, Nbr::Wall, Nbr::Wall, Nbr::Wall, Nbr::Wall], burning: 0,
        };
        let mut taken = Dev::default();
        for i in 0..512 {
            let z = k.2 * B + (i as i64) / (B * B);
            let m = mat[i];
            let se = amb_share(m, sh.e);
            b.e[i] = e_amb(m, z) + se; taken.e += se;
            b.fuel[i] = self.edits.get(k, i).map(|e| e.fuel).unwrap_or(gen_fuel(m));
            if porous(m) { b.o2[i] = O2_BG + sh.o2; b.p[i] = P_BG + sh.p; taken.o2 += sh.o2; taken.p += sh.p; }
        }
        self.add_coarse(ck, Dev { e: -taken.e, o2: -taken.o2, p: -taken.p });
        // Appended; `link` puts the pool back in key order before physics runs.
        self.awake_ix.insert(k, self.awake.len());
        self.awake.push(b);
    }
    fn reindex(&mut self) {
        self.awake_ix.clear();
        for (i, b) in self.awake.iter().enumerate() { self.awake_ix.insert(b.key, i); }
    }
    /// Restrict: a brick's deviations go to its coarse cell; its materials and
    /// fuel go to the edit log. Returns whether anything in it was burning.
    fn sleep(&mut self, pos: usize) -> bool {
        let b = self.awake.swap_remove(pos);
        self.awake_ix.remove(&b.key);
        if pos < self.awake.len() { self.awake_ix.insert(self.awake[pos].key, pos); }
        let ck = ckey_of(b.key);
        let mut d = Dev::default();
        for i in 0..512 {
            let z = b.key.2 * B + (i as i64) / (B * B);
            let m = b.mat[i];
            d.e += b.e[i] - e_amb(m, z);
            if porous(m) { d.o2 += b.o2[i] - O2_BG; d.p += b.p[i] - P_BG; }
            let mut nm = m;
            if gen_fuel(m) > 0 && b.fuel[i] == 0 && ignite_mk(m) < i64::MAX { nm = ASH }
            self.edits.set(b.key, i, b.gmat[i], nm, b.fuel[i]);
            if let Some(r) = self.resident.get_mut(&b.key) { r[i] = nm }
        }
        self.add_coarse(ck, d);
        b.burning > 0
    }

    /// Heat one cell to `t_mk`, drawing the energy from its coarse cell
    /// (a far-field front arriving back at 10 cm) or from outside (the
    /// scripted ignition).
    fn heat_cell(&mut self, x: i64, y: i64, z: i64, t_mk: i64, from_coarse: bool) {
        let k = (x.div_euclid(B), y.div_euclid(B), z.div_euclid(B));
        self.wake(k);
        let Some(&pos) = self.awake_ix.get(&k) else { return };
        let i = idx(x.rem_euclid(B), y.rem_euclid(B), z.rem_euclid(B));
        let b = &mut self.awake[pos];
        let want = cap(b.mat[i]) * t_mk / 1000;
        if want <= b.e[i] { return }
        let de = want - b.e[i];
        b.e[i] = want;
        if from_coarse { self.add_coarse(ckey_of(k), Dev { e: -de, ..Dev::default() }) } else { self.books.injected += de }
    }

    // ---------------------------------------------------------- regrid ----

    fn regrid(&mut self) {
        let (ox, oy) = self.obs_cells();
        let r = self.cfg.r_res;
        // 1. Residency: materialise surface bricks within r, drop those past r + 4 m.
        let (bx0, bx1) = ((ox - r).div_euclid(B).max(0), (ox + r).div_euclid(B).min(W / B - 1));
        let (by0, by1) = ((oy - r).div_euclid(B).max(0), (oy + r).div_euclid(B).min(W / B - 1));
        for by in by0..=by1 { for bx in bx0..=bx1 {
            if self.res_cols.contains_key(&(bx, by)) || self.dist2(bx * B + B / 2, by * B + B / 2) > r * r { continue }
            let t = Instant::now();
            let span = surface_span(bx, by);
            self.gen_ns += t.elapsed().as_nanos();
            self.res_cols.insert((bx, by), span);
            for bz in span.0..=span.1 { self.ensure_resident((bx, by, bz)) }
        }}
        let far_r = (r + 40).pow(2);
        let drop: Vec<(i64, i64)> = self.res_cols.keys().copied().filter(|&(bx, by)| self.dist2(bx * B + B / 2, by * B + B / 2) > far_r).collect();
        for c in drop {
            let (lo, hi) = self.res_cols.remove(&c).unwrap();
            for bz in lo..=hi { self.resident.remove(&(c.0, c.1, bz)); }
        }
        // Stray materialised bricks (neighbours of awake ones) far away.
        let stray: Vec<BKey> = self.resident.keys().copied().filter(|k| !self.res_cols.contains_key(&(k.0, k.1)) && !self.awake_ix.contains_key(k)
            && self.dist2(k.0 * B + B / 2, k.1 * B + B / 2) > far_r).collect();
        for k in stray { self.resident.remove(&k); }

        // 2. Ownership: awake bricks in far-owned columns fold; burning ones
        //    hand their column to the far-field fire.
        let mut pos = 0;
        while pos < self.awake.len() {
            let k = self.awake[pos].key;
            let c = (k.0 * B / CB, k.1 * B / CB);
            if !self.fine_owned(c) {
                if self.sleep(pos) { self.ignite_column(c, self.dir_from_meadow(c)) }
            } else { pos += 1 }
        }
        // 3. Far-field fronts in columns that are fine-owned again return to 10 cm.
        let back: Vec<((i64, i64), FarFire)> = self.far.iter().filter(|(c, _)| self.fine_owned(**c)).map(|(c, f)| (*c, *f)).collect();
        for (c, f) in back {
            self.far.remove(&c);
            self.fronts_back += 1;
            self.fine_band(c, f.dir, f.progress);
        }
        // 4. Sleep what has gone quiet.
        let mut pos = 0;
        while pos < self.awake.len() {
            if self.quiet(pos) { self.sleep(pos); } else { pos += 1 }
        }
        // 5. Wake by activity: a face whose cells differ from what's beyond it.
        let mut wake = BTreeSet::new();
        let mut far_ign = BTreeSet::new();
        for b in &self.awake {
            for f in 0..6 {
                let Nbr::Quiet(face) = &b.nbr[f] else { continue };
                let d = DIRS[f];
                let nk = (b.key.0 + d.0, b.key.1 + d.1, b.key.2 + d.2);
                let nc = (nk.0 * B / CB, nk.1 * B / CB);
                let mut active = false;
                let mut burning_edge = false;
                let sh = self.share(ckey_of(b.key));
                for i in 0..512 {
                    let (x, y, z) = ((i as i64) % B, (i as i64 / B) % B, i as i64 / (B * B));
                    let on = match f { 0 => x == 0, 1 => x == B - 1, 2 => y == 0, 3 => y == B - 1, 4 => z == 0, _ => z == B - 1 };
                    if !on { continue }
                    let j = face_cell(f, x, y, z);
                    // Only real activity spreads: the cell differs from what's
                    // beyond *and* from its own ambient (a step between two
                    // coarse cells' shares wakes nothing).
                    let m = b.mat[i];
                    let own = (e_amb(m, b.key.2 * B + z) + amb_share(m, sh.e)) * 1000 / cap(m);
                    if (b.t[i] - face.t[j]).abs() > 3_000 && (b.t[i] - own).abs() > 3_000 { active = true }
                    if porous(m) && face.porous[j] {
                        let (go, gp) = (b.o2[i] - O2_BG - sh.o2, b.p[i] - P_BG - sh.p);
                        if ((b.o2[i] - face.o2[j]).abs() > 30 && go.abs() > 30) || ((b.p[i] - face.p[j]).abs() > 30 && gp.abs() > 30) { active = true }
                    }
                    if b.fuel[i] > 0 && b.t[i] > ignite_mk(b.mat[i]) { burning_edge = true }
                }
                if !active && !burning_edge { continue }
                if self.fine_owned(nc) { wake.insert(nk); }
                else if burning_edge { far_ign.insert((nc, f as u8)); }
            }
        }
        for k in wake { if Self::in_world(k) && self.within_fine_layer(k) { self.wake(k) } }
        for (c, f) in far_ign {
            if c.0 < 0 || c.1 < 0 || c.0 >= CW || c.1 >= CW { continue }
            let dir = match f { 0 => 1, 1 => 0, 2 => 3, _ => 2 };
            self.ignite_column(c, dir);
        }
        // 6. Rebuild the index in key order: neighbour slots and quiet faces.
        self.link();
    }

    /// The 10 cm level covers the ground and up to `PLUME_BRICKS` bricks
    /// (1.6 m) of air above the highest surface brick; a plume above that
    /// is the coarse field's.
    fn within_fine_layer(&mut self, k: BKey) -> bool {
        let span = match self.res_cols.get(&(k.0, k.1)) { Some(s) => *s, None => surface_span(k.0, k.1) };
        k.2 >= span.0 - 1 && k.2 <= span.1 + PLUME_BRICKS
    }

    fn quiet(&self, pos: usize) -> bool {
        let b = &self.awake[pos];
        if b.burning > 0 { return false }
        let sh = self.share(ckey_of(b.key));
        for i in 0..512 {
            let m = b.mat[i];
            let z = b.key.2 * B + (i as i64) / (B * B);
            let amb = (e_amb(m, z) + amb_share(m, sh.e)) * 1000 / cap(m);
            // Gas within 1 K of ambient; inert solids within 20 K (their heat is
            // folded to the coarse air: the ground's warmth pattern is the
            // declared loss, and nothing in it is near a reaction threshold).
            let tol = if porous(m) { 1_000 } else { 20_000 };
            if (b.e[i] * 1000 / cap(m) - amb).abs() > tol { return false }
            if porous(m) && ((b.o2[i] - O2_BG - sh.o2).abs() > 10 || (b.p[i] - P_BG - sh.p).abs() > 10) { return false }
            if b.fuel[i] > 0 && ignite_mk(m) < i64::MAX && b.e[i] * 1000 / cap(m) > ignite_mk(m) { return false }
        }
        true
    }

    fn link(&mut self) {
        self.awake.sort_unstable_by_key(|b| b.key);
        self.reindex();
        let n = self.awake.len();
        for pos in 0..n {
            let k = self.awake[pos].key;
            for f in 0..6 {
                let d = DIRS[f];
                let nk = (k.0 + d.0, k.1 + d.1, k.2 + d.2);
                let nb = if !Self::in_world(nk) { Nbr::Wall } else if let Some(&j) = self.awake_ix.get(&nk) { Nbr::Awake(j) } else {
                    self.ensure_resident(nk);
                    let m = **self.resident.get(&nk).unwrap();
                    let ck = ckey_of(nk);
                    let sh = self.share(ck);
                    let mut face = Box::new(Face { t: [0; 64], o2: [0; 64], p: [0; 64], porous: [false; 64], ck });
                    // The neighbour's cells that touch face f (its opposite side).
                    for u in 0..B { for v in 0..B {
                        let (x, y, z) = match f { 0 => (B - 1, u, v), 1 => (0, u, v), 2 => (u, B - 1, v), 3 => (u, 0, v), 4 => (u, v, B - 1), _ => (u, v, 0) };
                        let i = idx(x, y, z);
                        let j = face_cell(f, x, y, z);
                        let mm = m[i];
                        let wz = nk.2 * B + z;
                        face.t[j] = (e_amb(mm, wz) + amb_share(mm, sh.e)) * 1000 / cap(mm);
                        face.porous[j] = porous(mm);
                        face.o2[j] = O2_BG + sh.o2;
                        face.p[j] = P_BG + sh.p;
                    }}
                    Nbr::Quiet(face)
                };
                self.awake[pos].nbr[f] = nb;
            }
        }
    }

    fn dir_from_meadow(&self, c: (i64, i64)) -> u8 {
        let (dx, dy) = (c.0 * CB + CB / 2 - self.cfg.meadow.x, c.1 * CB + CB / 2 - self.cfg.meadow.y);
        if dx.abs() >= dy.abs() { if dx >= 0 { 0 } else { 1 } } else if dy >= 0 { 2 } else { 3 }
    }
    fn ignite_column(&mut self, c: (i64, i64), dir: u8) {
        if !self.meadow_touches(c) || self.far.contains_key(&c) || self.far_done.contains(&c) { return }
        if self.fine_owned(c) { self.fine_band(c, dir, 0); return }
        // The sweep starts at the first row, from the side the fire came in,
        // that still has dry grass: where the front actually is.
        let mut start = None;
        'rows: for row in 0..CB { for a in 0..CB {
            let (lx, ly) = sweep(dir, row * CB + a);
            let (x, y) = (c.0 * CB + lx, c.1 * CB + ly);
            if x >= W || y >= W { continue }
            let z = height(x, y);
            let bk = (x.div_euclid(B), y.div_euclid(B), z.div_euclid(B));
            let i = idx(x.rem_euclid(B), y.rem_euclid(B), z.rem_euclid(B));
            let gm = material(x, y, z, z, None, &self.cfg.meadow);
            let (m, fuel) = match self.edits.get(bk, i) { Some(e) => (e.mat, e.fuel), None => (gm, gen_fuel(gm)) };
            if m == DRY && fuel > 0 { start = Some(row * CB); break 'rows }
        }}
        match start {
            Some(p) => { self.far.insert(c, FarFire { dir, progress: p, spread: false }); }
            None => { self.far_done.insert(c); }
        }
    }
    /// Re-ignite at 10 cm the next row of a sweep: dry grass with fuel left.
    fn fine_band(&mut self, c: (i64, i64), dir: u8, progress: i64) {
        for k in progress..(progress + CB).min(CB * CB) {
            let (lx, ly) = sweep(dir, k);
            let (x, y) = (c.0 * CB + lx, c.1 * CB + ly);
            if x >= W || y >= W { continue }
            let z = height(x, y);
            let bk = (x.div_euclid(B), y.div_euclid(B), z.div_euclid(B));
            let i = idx(x.rem_euclid(B), y.rem_euclid(B), z.rem_euclid(B));
            let (m, fuel) = match self.awake_ix.get(&bk) {
                Some(&p) => (self.awake[p].mat[i], self.awake[p].fuel[i]),
                None => { let mm = self.mats(bk)[i]; (mm, self.edits.get(bk, i).map(|e| e.fuel).unwrap_or(gen_fuel(mm))) }
            };
            if m == DRY && fuel > 0 { self.heat_cell(x, y, z, 700_000, true) }
        }
    }

    // ---------------------------------------------------------- physics ---

    fn physics(&mut self) {
        for b in self.awake.iter_mut() {
            for i in 0..512 { b.t[i] = b.e[i] * 1000 / cap(b.mat[i]) }
        }
        let n = self.awake.len();
        let mut out: Vec<([i64; 512], [i64; 512], [i64; 512], [i64; 512], [Dev; 6], u32, i64, i64)> = Vec::with_capacity(n);
        {
            let aw = &self.awake;
            for b in aw.iter() {
                let (mut ne, mut no2, mut np, mut nf) = (b.e, b.o2, b.p, b.fuel);
                let mut acc = [Dev::default(); 6];
                for z in 0..B { for y in 0..B { for x in 0..B {
                    let i = idx(x, y, z);
                    let (ta, pa) = (b.t[i], porous(b.mat[i]));
                    let (mut de, mut dox, mut dp) = (0i64, 0i64, 0i64);
                    for f in 0..6 {
                        let d = DIRS[f];
                        let (nx, ny, nz) = (x + d.0, y + d.1, z + d.2);
                        let inside = nx >= 0 && ny >= 0 && nz >= 0 && nx < B && ny < B && nz < B;
                        let (tb, pb, ob, qb, quiet) = if inside {
                            let j = idx(nx, ny, nz);
                            (b.t[j], porous(b.mat[j]), b.o2[j], b.p[j], false)
                        } else {
                            match &b.nbr[f] {
                                Nbr::Wall => continue,
                                Nbr::Awake(q) => {
                                    let o = &aw[*q];
                                    let j = idx(nx.rem_euclid(B), ny.rem_euclid(B), nz.rem_euclid(B));
                                    (o.t[j], porous(o.mat[j]), o.o2[j], o.p[j], false)
                                }
                                Nbr::Quiet(fc) => { let j = face_cell(f, x, y, z); (fc.t[j], fc.porous[j], fc.o2[j], fc.p[j], true) }
                            }
                        };
                        let both = pa && pb;
                        let g = if both { G_GAS } else { G_SOLID };
                        let mut fe = g * (ta - tb) / 1000;
                        if both && f == 5 { fe += G_RISE * (ta - tb).max(0) / 1000 }
                        if both && f == 4 { fe -= G_RISE * (tb - ta).max(0) / 1000 }
                        let (fo, fp) = if both { ((b.o2[i] - ob) / 8, (b.p[i] - qb) / 8) } else { (0, 0) };
                        de += fe; dox += fo; dp += fp;
                        if quiet { acc[f].e += fe; acc[f].o2 += fo; acc[f].p += fp; }
                    }
                    ne[i] -= de; no2[i] -= dox; np[i] -= dp;
                }}}
                // Reaction, on the cell's temperature at the start of the tick.
                let (mut burning, mut burnt, mut leaf) = (0u32, 0i64, 0i64);
                for i in 0..512 {
                    let m = b.mat[i];
                    if nf[i] > 0 && b.t[i] > ignite_mk(m) {
                        let df = nf[i].min(no2[i]).min(burn_max(m)).max(0);
                        nf[i] -= df; no2[i] -= df; np[i] += 2 * df; ne[i] += HEAT * df;
                        if df > 0 { burning += 1 }
                        burnt += df;
                        if m == LEAF { leaf += df }
                    }
                }
                out.push((ne, no2, np, nf, acc, burning, burnt, leaf));
            }
        }
        let mut book: Vec<(CKey, Dev)> = Vec::new();
        let mut any = false;
        for (b, (ne, no2, np, nf, acc, burning, burnt, leaf)) in self.awake.iter_mut().zip(out) {
            self.burnt_leaf += leaf;
            b.e = ne; b.o2 = no2; b.p = np; b.fuel = nf; b.burning = burning;
            self.burnt_fine += burnt;
            if burning > 0 { any = true }
            for f in 0..6 { if let Nbr::Quiet(fc) = &b.nbr[f] { if !acc[f].is_zero() { book.push((fc.ck, acc[f])) } } }
        }
        for (ck, d) in book { self.add_coarse(ck, d) }
        if any || !self.far.is_empty() { self.last_burning = self.tick }
    }

    // ---------------------------------------------------------- coarse ----

    /// Every 64 ticks: the far-field fire advances, then the coarse
    /// deviations diffuse (a face carries 1/8 of the difference) and relax
    /// 1/16 toward the background climate.
    fn coarse_step(&mut self) {
        let cols: Vec<((i64, i64), FarFire)> = self.far.iter().map(|(c, f)| (*c, *f)).collect();
        for (c, mut f) in cols {
            let end = (f.progress + self.cfg.ros).min(CB * CB);
            for k in f.progress..end {
                let (lx, ly) = sweep(f.dir, k);
                let (x, y) = (c.0 * CB + lx, c.1 * CB + ly);
                if x >= W || y >= W { continue }
                let z = height(x, y);
                let bk = (x.div_euclid(B), y.div_euclid(B), z.div_euclid(B));
                if self.awake_ix.contains_key(&bk) { continue }
                let i = idx(x.rem_euclid(B), y.rem_euclid(B), z.rem_euclid(B));
                let gm = material(x, y, z, z, None, &self.cfg.meadow); // the ground cell: trees don't reach it
                let (m, fuel) = match self.edits.get(bk, i) { Some(e) => (e.mat, e.fuel), None => (gm, gen_fuel(gm)) };
                if m != DRY || fuel == 0 { continue }
                self.edits.set(bk, i, gm, ASH, 0);
                if let Some(r) = self.resident.get_mut(&bk) { r[i] = ASH }
                self.add_coarse((c.0, c.1, z / CB), Dev { e: HEAT * fuel, o2: -fuel, p: 2 * fuel });
                self.burnt_far += fuel;
            }
            f.progress = end;
            if f.progress >= CB * CB && !f.spread {
                f.spread = true;
                for (d, (dx, dy)) in [(0u8, (1i64, 0i64)), (1, (-1, 0)), (2, (0, 1)), (3, (0, -1))] {
                    let n = (c.0 + dx, c.1 + dy);
                    if n.0 < 0 || n.1 < 0 || n.0 >= CW || n.1 >= CW { continue }
                    self.ignite_column(n, d);
                }
            }
            if f.progress >= CB * CB { self.far.remove(&c); self.far_done.insert(c); } else if self.far.contains_key(&c) { self.far.insert(c, f); }
        }
        // Diffuse and relax.
        let mut cand: BTreeSet<CKey> = BTreeSet::new();
        for &k in self.coarse.keys() {
            cand.insert(k);
            for d in DIRS { cand.insert((k.0 + d.0, k.1 + d.1, k.2 + d.2)); }
        }
        let get = |m: &BTreeMap<CKey, Dev>, k: CKey| m.get(&k).copied().unwrap_or_default();
        let mut next = BTreeMap::new();
        for k in cand {
            if k.0 < 0 || k.1 < 0 || k.2 < 0 || k.0 >= CW || k.1 >= CW || k.2 >= CD { continue }
            let a = get(&self.coarse, k);
            let mut v = a;
            for d in DIRS {
                let n = (k.0 + d.0, k.1 + d.1, k.2 + d.2);
                if n.0 < 0 || n.1 < 0 || n.2 < 0 || n.0 >= CW || n.1 >= CW || n.2 >= CD { continue }
                let b = get(&self.coarse, n);
                v.e += (b.e - a.e) / 8; v.o2 += (b.o2 - a.o2) / 8; v.p += (b.p - a.p) / 8;
            }
            // Relax 1/16; a residue too small to matter (under ~1 mK or ~0.02 mg/L
            // averaged over the cell) goes to the climate whole, so quiet air
            // returns to storing nothing.
            let snap = |x: i64, lim: i64| if x.abs() < lim { x } else { x / 16 };
            let r = Dev { e: snap(v.e, NOM), o2: snap(v.o2, NOM / 64), p: snap(v.p, NOM / 64) };
            self.books.climate.e += r.e; self.books.climate.o2 += r.o2; self.books.climate.p += r.p;
            v.e -= r.e; v.o2 -= r.o2; v.p -= r.p;
            if !v.is_zero() { next.insert(k, v); }
        }
        // Buoyancy: half of a cell's excess heat rises one layer a step
        // (6.4 m per 3.2 s); from the top layer it leaves to the climate.
        let rise: Vec<(CKey, i64)> = next.iter().filter(|(_, v)| v.e > 1).map(|(k, v)| (*k, v.e / 2)).collect();
        for (k, up) in rise {
            next.get_mut(&k).unwrap().e -= up;
            if k.2 + 1 >= CD { self.books.climate.e += up } else { next.entry((k.0, k.1, k.2 + 1)).or_default().e += up }
        }
        next.retain(|_, v| !v.is_zero());
        self.coarse = next;
    }

    // ------------------------------------------------------------ edits ---

    /// A dig (a 0.5 m ball to air) or a placed 0.5 m cube of stone, beside
    /// the path. Material that leaves or arrives is booked to `edit_out`.
    fn dig(&mut self, n: i64) {
        let (ox, oy) = self.obs_cells();
        let (x0, y0) = (ox + 20 + 10 * n, oy - 30);
        let h = height(x0, y0);
        let place = n % 2 == 1;
        for dz in -5..5 { for dy in -5..5 { for dx in -5..5 {
            if !place && dx * dx + dy * dy + dz * dz > 25 { continue }
            let (x, y, z) = (x0 + dx, y0 + dy, if place { h + 6 + dz } else { h + dz });
            let k = (x.div_euclid(B), y.div_euclid(B), z.div_euclid(B));
            let i = idx(x.rem_euclid(B), y.rem_euclid(B), z.rem_euclid(B));
            let nm = if place { STONE } else { AIR };
            if let Some(&p) = self.awake_ix.get(&k) {
                // What leaves with the old cell: its heat above ambient, its
                // fuel (as energy and mass), its gas above background.
                let b = &mut self.awake[p];
                let om = b.mat[i];
                let mut out = Dev { e: b.e[i] - e_amb(om, z) + HEAT * b.fuel[i], o2: b.fuel[i], p: 0 };
                if porous(om) { out.o2 += b.o2[i] - O2_BG; out.p += b.p[i] - P_BG; }
                b.mat[i] = nm; b.e[i] = e_amb(nm, z); b.fuel[i] = 0;
                if porous(nm) { b.o2[i] = O2_BG; b.p[i] = P_BG } else { b.o2[i] = 0; b.p[i] = 0 }
                self.books.edit_out.e += out.e; self.books.edit_out.o2 += out.o2; self.books.edit_out.p += out.p;
            } else {
                let gm = { let mut g = [0u8; 512]; generate(k, &self.cfg.meadow, &mut g); g[i] };
                let old_fuel = self.edits.get(k, i).map(|e| e.fuel).unwrap_or(gen_fuel(gm));
                self.books.edit_out.e += HEAT * old_fuel; self.books.edit_out.o2 += old_fuel;
                self.edits.set(k, i, gm, nm, 0);
                if let Some(r) = self.resident.get_mut(&k) { r[i] = nm }
            }
        }}}
    }

    // ------------------------------------------------------------ books ---

    /// Every conserved quantity, from scratch: energy (mJ) and mass (mg).
    /// Both are zero at the start and must stay zero.
    fn gaps(&self) -> (i64, i64) {
        let (mut e, mut m) = (0i64, 0i64);
        for b in &self.awake {
            for i in 0..512 {
                let z = b.key.2 * B + (i as i64) / (B * B);
                let fd = b.fuel[i] - b.gfuel(i);
                e += b.e[i] - e_amb(b.mat[i], z) + HEAT * fd;
                m += fd;
                if porous(b.mat[i]) { m += b.o2[i] - O2_BG + b.p[i] - P_BG }
            }
        }
        for (k, br) in &self.edits.bricks {
            if self.awake_ix.contains_key(k) { continue }
            for ed in br.values() { let fd = ed.fuel - ed.gfuel; e += HEAT * fd; m += fd; }
        }
        for d in self.coarse.values() { e += d.e; m += d.o2 + d.p }
        e += self.books.climate.e + self.books.edit_out.e - self.books.injected;
        m += self.books.climate.o2 + self.books.climate.p + self.books.edit_out.o2 + self.books.edit_out.p;
        (e, m)
    }
    /// Anything impossible: a negative store in a fine cell, or a coarse
    /// cell holding less O₂ than nothing.
    fn impossible(&self) -> Option<String> {
        for b in &self.awake { for i in 0..512 {
            if b.e[i] < 0 || b.fuel[i] < 0 || b.o2[i] < 0 || b.p[i] < 0 { return Some(format!("cell {:?}/{i}", b.key)) }
        }}
        for (k, d) in &self.coarse { if d.o2 + O2_BG * NOM < 0 || d.e + 1_200 * 200 * NOM < 0 { return Some(format!("coarse {k:?}")) } }
        None
    }

    fn state_hash(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mut mix = |v: i64| { h = hash(h, v as u64, 0, 0) };
        for b in self.edits.encode().chunks(8) { let mut w = [0u8; 8]; w[..b.len()].copy_from_slice(b); mix(i64::from_le_bytes(w)) }
        for (k, d) in &self.coarse { mix(k.0); mix(k.1); mix(k.2); mix(d.e); mix(d.o2); mix(d.p) }
        for (c, f) in &self.far { mix(c.0); mix(c.1); mix(f.dir as i64); mix(f.progress) }
        for b in &self.awake { mix(b.key.0); mix(b.key.1); mix(b.key.2); for i in 0..512 { mix(b.e[i] ^ (b.fuel[i] << 40) ^ (b.o2[i] << 20) ^ b.p[i]) } }
        mix(self.books.climate.e); mix(self.books.injected);
        h
    }

    // ------------------------------------------------------------- tick ---

    fn step(&mut self) -> Sample {
        self.tick += 1;
        self.gen_bricks = 0; self.gen_ns = 0;
        // Move the observer.
        if self.seg < self.cfg.path.len() {
            let (tx, ty, v, _) = self.cfg.path[self.seg];
            let (dx, dy) = (tx * 100 - self.obs.0, ty * 100 - self.obs.1);
            let d = ((dx * dx + dy * dy) as f64).sqrt() as i64; // scripted path only: not simulation state
            if d <= v { self.obs = (tx * 100, ty * 100); self.seg += 1 } else { self.obs.0 += dx * v / d; self.obs.1 += dy * v / d; }
        }
        let m = self.cfg.meadow;
        if !self.ignited && self.dist2(m.x, m.y) <= self.cfg.ignite_at.pow(2) {
            self.ignited = true;
            self.regrid();
            for dy in -1..=1 { for dx in -1..=1 { self.heat_cell(m.x + dx, m.y + dy, height(m.x + dx, m.y + dy), 800_000, false) } }
            self.link();
        }
        for &(t, n) in &self.cfg.digs.clone() { if t == self.tick { self.dig(n); self.link(); } }
        let mut s = Sample { tick: self.tick, ..Default::default() };
        let t = Instant::now();
        if self.tick % 10 == 0 { self.regrid() }
        s.regrid_ms = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        if self.tick % 64 == 0 { self.coarse_step() }
        s.coarse_ms = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        self.physics();
        s.phys_ms = t.elapsed().as_secs_f64() * 1e3;
        s.gen_ms = self.gen_ns as f64 / 1e6;
        s.gen_bricks = self.gen_bricks;
        if self.cfg.books_every_tick || self.tick % 10 == 0 {
            assert_eq!(self.gaps(), (0, 0), "books at tick {}", self.tick);
            assert_eq!(self.impossible(), None, "tick {}", self.tick);
        }
        let (x, y) = self.obs_cells();
        s.seg = self.cfg.path[(self.seg).min(self.cfg.path.len() - 1)].3;
        s.x = x; s.y = y;
        s.resident = self.resident.len();
        s.awake = self.awake.len();
        s.burning = self.awake.iter().map(|b| b.burning).sum();
        s.awake_burning = self.awake.iter().filter(|b| b.burning > 0).count();
        s.awake_air = self.awake.iter().filter(|b| b.burning == 0 && b.mat.iter().all(|&m| m == AIR)).count();
        s.far = self.far.len();
        s.coarse = self.coarse.len();
        s.edits = self.edits.cells();
        s.mem = LIVE.load(Relaxed);
        s
    }

    /// Fold everything still awake, so two runs can be compared on the log.
    fn settle(&mut self) { while !self.awake.is_empty() { let n = self.awake.len(); self.sleep(n - 1); } }
    fn burnt_cells(&self) -> BTreeSet<(BKey, u16)> {
        let mut s = BTreeSet::new();
        for (k, b) in &self.edits.bricks { for (&i, e) in b { if e.mat == ASH || (e.fuel < e.gfuel && gen_fuel(e.mat) > 0) { s.insert((*k, i)); } } }
        s
    }
}
impl Brick { fn gfuel(&self, i: usize) -> i64 { gen_fuel(self.gmat[i]) } }

// ------------------------------------------------------------------ run ----

/// The walk: along the valley's east slope, past a dry meadow, away, back at
/// a run, a pause, and away again.
fn valley_config() -> Config {
    let px = W / 2 + 900; // the path, 90 m east of the valley's axis
    let meadow = Meadow { x: px + 150, y: 3_000, r: 200 };
    Config {
        meadow,
        path: vec![
            (px, 2_400, 0, "start"),
            (px, 3_000, 75, "walk in (1.5 m/s)"),
            (px, 3_004, 1, "watch the fire (20 s)"),
            (px, 3_800, 75, "walk away (1.5 m/s)"),
            (px, 3_000, 300, "run back (6 m/s)"),
            (px, 3_006, 1, "watch again (30 s)"),
            (px, 1_800, 75, "walk away (1.5 m/s)"),
        ],
        r_res: 320, r_fine: 260, ignite_at: 250, ros: 0, fine_always: false, books_every_tick: false,
        digs: vec![(300, 0), (310, 1), (320, 2), (330, 3)],
    }
}

fn run(cfg: Config, label: &str, keep: bool) -> (World, Vec<Sample>) {
    let mut w = World::new(cfg);
    let mut samples = Vec::new();
    let t0 = Instant::now();
    let mut done_at: Option<i64> = None;
    while w.seg < w.cfg.path.len() || w.tick < w.last_burning + 200 {
        let mut s = w.step();
        if s.tick % 100 == 0 { s.hash = w.state_hash() }
        if s.tick % 500 == 0 && std::env::var("FV_TRACE").is_ok() {
            eprintln!("{label} t{} {} y{} awake {} ({} burning, {} air) burning {} far {} coarse {} phys {:.1} ms gen {:.2} regrid {:.1} burnt fine {:.1} kg far {:.1} kg, burnt radius {:.1} m", s.tick, s.seg, s.y / 10, s.awake, s.awake_burning, s.awake_air, s.burning, s.far, s.coarse, s.phys_ms, s.gen_ms, s.regrid_ms, w.burnt_fine as f64 / 1e6, w.burnt_far as f64 / 1e6,
                ((w.burnt_fine + w.burnt_far) as f64 / 4_000.0 / std::f64::consts::PI).sqrt() / 10.0);
        }
        if keep { samples.push(s) } else if s.tick % 100 == 0 { samples.push(s) }
        // At most 30 s after the path ends, burning or not.
        if w.seg >= w.cfg.path.len() { done_at.get_or_insert(w.tick); }
        if done_at.is_some_and(|t| w.tick > t + 600) { break }
    }
    eprintln!("{label}: {} ticks in {:.1} s", w.tick, t0.elapsed().as_secs_f64());
    (w, samples)
}

fn pct(v: &mut Vec<f64>, p: f64) -> f64 { if v.is_empty() { return 0.0 } v.sort_by(|a, b| a.partial_cmp(b).unwrap()); v[((v.len() - 1) as f64 * p) as usize] }

fn main() {
    let mut cfg = valley_config();
    // The far-field rate of spread, taken from the fine fire: measured on the
    // reference run below (fine all along) and fixed here as a constant.
    cfg.ros = std::env::var("FV_ROS").ok().and_then(|s| s.parse().ok()).unwrap_or(ROS_DEFAULT);

    let (mut a, sa) = run(cfg.clone(), "walk", true);
    let (mut b, sb) = run(cfg.clone(), "rerun", false);
    let mut rc = cfg.clone(); rc.fine_always = true;
    let (mut r, sr) = run(rc, "fine all along", true);
    report(&mut a, &sa, &mut b, &sb, &mut r, &sr);
}
const ROS_DEFAULT: i64 = 410;

fn report(a: &mut World, sa: &[Sample], b: &mut World, sb: &[Sample], r: &mut World, sr: &[Sample]) {
    println!("# Spike C: walkable 1 km² (`cargo run --release --bin walk`)\n");
    println!("Valley 1 km × 1 km × 64 m at 10 cm (seed {SEED:#x}); meadow {:?}; materialisation radius {} m, fine ownership {} m, far-field rate {} fine columns per 3.2 s.\n",
        a.cfg.meadow, a.cfg.r_res / 10, a.cfg.r_fine / 10, a.cfg.ros);
    // Along the walk.
    println!("## Along the walk\n");
    println!("| tick | segment | y (m) | resident bricks | awake bricks | awake cells | burning cells | far columns | coarse cells | edited cells | memory (MiB) | gen (ms) | physics (ms) | GPU est. 4 phases (ms) |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
    for s in sa.iter().filter(|s| s.tick % 200 == 0) {
        println!("| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {:.1} | {:.2} | {:.2} | {:.2} |", s.tick, s.seg, s.y / 10, s.resident, s.awake, s.awake * 512, s.burning, s.far, s.coarse, s.edits,
            s.mem as f64 / (1 << 20) as f64, s.gen_ms, s.phys_ms, s.awake as f64 * 512.0 / 110_592.0 * 10.0);
    }
    // Per segment summaries.
    println!("\n## Per segment\n");
    println!("| segment | ticks | max awake cells | physics mean / max (ms) | gen mean / p99 / max (ms) | regrid p99 / max (ms) | coarse step max (ms) | max memory (MiB) |");
    println!("|---|---|---|---|---|---|---|---|");
    let mut segs: Vec<&str> = Vec::new();
    for s in sa { if !segs.contains(&s.seg) { segs.push(s.seg) } }
    for g in segs {
        let v: Vec<&Sample> = sa.iter().filter(|s| s.seg == g).collect();
        let mut ph: Vec<f64> = v.iter().map(|s| s.phys_ms).collect();
        let mut ge: Vec<f64> = v.iter().map(|s| s.gen_ms).collect();
        let mut rg: Vec<f64> = v.iter().filter(|s| s.tick % 10 == 0).map(|s| s.regrid_ms).collect();
        let co = v.iter().map(|s| s.coarse_ms).fold(0.0, f64::max);
        let mean = |x: &Vec<f64>| x.iter().sum::<f64>() / x.len().max(1) as f64;
        println!("| {g} | {} | {} | {:.2} / {:.2} | {:.3} / {:.2} / {:.2} | {:.2} / {:.2} | {:.2} | {:.1} |", v.len(), v.iter().map(|s| s.awake).max().unwrap_or(0) * 512,
            mean(&ph), pct(&mut ph, 1.0), mean(&ge), pct(&mut ge, 0.99), pct(&mut ge, 1.0), pct(&mut rg, 0.99), pct(&mut rg, 1.0), co,
            v.iter().map(|s| s.mem).max().unwrap_or(0) as f64 / (1 << 20) as f64);
    }
    let worst = sa.iter().map(|s| s.gen_ms + s.phys_ms + s.regrid_ms + s.coarse_ms).fold(0.0, f64::max);
    let wt = sa.iter().max_by(|x, y| (x.gen_ms + x.phys_ms + x.regrid_ms + x.coarse_ms).partial_cmp(&(y.gen_ms + y.phys_ms + y.regrid_ms + y.coarse_ms)).unwrap()).unwrap();
    let pk = sa.iter().max_by_key(|s| s.awake).unwrap();
    let cells = pk.awake as f64 * 512.0;
    println!("\nPeak activity at tick {} ({}): {} awake bricks ({} with flames, {} all-air plume), {:.2} M cells.", pk.tick, pk.seg, pk.awake, pk.awake_burning, pk.awake_air, cells / 1e6);
    println!("- Stand-in physics: {:.1} ms on one thread, {:.0} ns per awake cell.", pk.phys_ms, pk.phys_ms * 1e6 / cells);
    println!("- fv-core at the same cell count (~100 ms per 110 592 cells on 4 threads, §23): ~{:.0} ms.", cells / 110_592.0 * 100.0);
    println!("- GPU, scaled from the M4 Pro (§25): diffusion ~{:.1} ms (3.0 ms per 110 592 cells), all four phases ~{:.1} ms (~10 ms per 110 592).", cells / 110_592.0 * 3.0, cells / 110_592.0 * 10.0);
    println!("- Awake state here: {} B per brick ({:.0} B per cell, i64 stores, one copy plus scratch); the compact layout (80 B per cell double-buffered at 160) would be {:.0} MiB.",
        std::mem::size_of::<Brick>(), std::mem::size_of::<Brick>() as f64 / 512.0, cells * 160.0 / (1 << 20) as f64);
    let log = a.edits.encode();
    let z = miniz_oxide::deflate::compress_to_vec(&log, 6);
    println!("- Edit log at the end of the walk: {} cells, {:.2} MiB raw, {:.2} MiB deflated.", a.edits.cells(), log.len() as f64 / (1 << 20) as f64, z.len() as f64 / (1 << 20) as f64);
    println!("\nWorst tick: **{worst:.1} ms** at tick {} ({}: gen {:.2}, physics {:.2}, regrid {:.2}, coarse {:.2}).", wt.tick, wt.seg, wt.gen_ms, wt.phys_ms, wt.regrid_ms, wt.coarse_ms);
    let pre: Vec<&Sample> = sa.iter().filter(|s| s.tick < 200).collect();
    let quiet_awake = pre.iter().map(|s| s.awake).max().unwrap_or(0);
    let quiet_phys = pre.iter().map(|s| s.phys_ms).fold(0.0, f64::max);
    let quiet_coarse = pre.iter().map(|s| s.coarse).max().unwrap_or(0);
    let quiet_mem = pre.last().map(|s| s.mem).unwrap_or(0);
    let quiet_res = pre.last().map(|s| s.resident).unwrap_or(0);
    println!("\nQuiet world (ticks 1–199, before any dig or fire): {} awake bricks, {} stored coarse cells, physics ≤ {:.3} ms, {} materialised bricks in {:.1} MiB ({:.0} B per materialised cell).",
        quiet_awake, quiet_coarse, quiet_phys, quiet_res, quiet_mem as f64 / (1 << 20) as f64, quiet_mem as f64 / (quiet_res.max(1) * 512) as f64);

    // Determinism.
    let ha: Vec<u64> = sa.iter().filter(|s| s.tick % 100 == 0).map(|s| s.hash).collect();
    let hb: Vec<u64> = sb.iter().map(|s| s.hash).collect();
    println!("\nRerun: {} of {} hashes (every 100 ticks) equal; final {:#018x} vs {:#018x}.", ha.iter().zip(&hb).filter(|(x, y)| x == y).count(), ha.len(), a.state_hash(), b.state_hash());

    // Far field against fine all along.
    let ba = a.burnt_cells();
    a.settle(); r.settle();
    let (ca, cr) = (a.burnt_cells(), r.burnt_cells());
    let _ = ba;
    let both = ca.intersection(&cr).count();
    println!("\n## Far field against fine all along (A4)\n");
    println!("| | walk (fine near, far-field away) | fine all along |\n|---|---|---|");
    println!("| fuel burnt at 10 cm (kg) | {:.2} | {:.2} |", a.burnt_fine as f64 / 1e6, r.burnt_fine as f64 / 1e6);
    println!("| fuel burnt by the far-field sweep (kg) | {:.2} | {:.2} |", a.burnt_far as f64 / 1e6, r.burnt_far as f64 / 1e6);
    println!("| of which leaves, at 10 cm (kg) | {:.2} | {:.2} |", a.burnt_leaf as f64 / 1e6, r.burnt_leaf as f64 / 1e6);
    println!("| cells burnt or part-burnt | {} | {} |", ca.len(), cr.len());
    println!("| far-field fronts handed back to 10 cm | {} | {} |", a.fronts_back, r.fronts_back);
    println!("| burnt in both | {both} | |");
    println!("| last tick with a flame or far front | {} | {} |", a.last_burning, r.last_burning);
    println!("| still at the end ({} ticks): awake bricks / burning cells | {} / {} | {} / {} |", sa.last().unwrap().tick, sa.last().unwrap().awake, sa.last().unwrap().burning, sr.last().unwrap().awake, sr.last().unwrap().burning);
    println!("| heat to the climate (MJ) | {:.1} | {:.1} |", a.books.climate.e as f64 / 1e9, r.books.climate.e as f64 / 1e9);
    println!("| peak awake cells | {} | {} |", sa.iter().map(|s| s.awake).max().unwrap() * 512, sr.iter().map(|s| s.awake).max().unwrap() * 512);
    let phys = |v: &[Sample]| v.iter().map(|s| s.phys_ms).sum::<f64>() / 1e3;
    println!("| physics CPU over the run (s) | {:.1} | {:.1} |", phys(sa), phys(sr));
    println!("| books (energy, mass) gap at the end | {:?} | {:?} |", a.gaps(), r.gaps());
}

// ---------------------------------------------------------------- tests ----

#[cfg(test)]
mod tests {
    use super::*;

    /// A small walk: 12 m materialisation, an 8 m meadow, out 40 m and back.
    fn small() -> Config {
        let px = W / 2 + 900;
        Config {
            meadow: Meadow { x: px + 60, y: 3_000, r: 50 },
            path: vec![(px, 2_900, 0, "start"), (px, 3_000, 75, "in"), (px, 3_400, 150, "away"), (px, 3_000, 150, "back"), (px, 2_700, 150, "away")],
            r_res: 120, r_fine: 90, ignite_at: 100, ros: 200, fine_always: false, books_every_tick: true,
            digs: vec![(20, 0), (25, 1)],
        }
    }

    #[test]
    fn a_brick_regenerates_to_the_same_bytes() {
        let m = Meadow { x: 0, y: 0, r: 0 };
        let (mut a, mut b) = ([0u8; 512], [0u8; 512]);
        for k in [(700, 375, 15), (700, 375, 16), (0, 0, 0), (1249, 1249, 40)] { generate(k, &m, &mut a); generate(k, &m, &mut b); assert_eq!(a, b) }
    }

    #[test]
    fn a_quiet_world_costs_nothing_per_tick() {
        let mut c = small(); c.ignite_at = 0; c.digs.clear();
        let mut w = World::new(c);
        for _ in 0..100 { w.step(); }
        assert!(!w.resident.is_empty());
        assert_eq!(w.awake.len(), 0);
        assert!(w.coarse.is_empty());
        assert_eq!(w.edits.cells(), 0);
    }

    #[test]
    fn books_stay_exact_through_fire_sleep_and_wake_and_a_rerun_matches() {
        let go = || {
            let mut w = World::new(small());
            let mut hs = Vec::new();
            let (mut far_seen, mut back) = (false, false);
            while w.seg < w.cfg.path.len() || w.tick < w.last_burning + 100 {
                w.step(); // checks the books and impossible() every tick
                if !w.far.is_empty() { far_seen = true }
                if far_seen && w.seg >= 4 { back = true }
                if w.tick % 50 == 0 { hs.push(w.state_hash()) }
                assert!(w.tick < 20_000);
            }
            assert!(w.ignited && w.burnt_fine > 0);
            assert!(far_seen, "the fire went far-field");
            assert!(back);
            assert!(w.fronts_back > 0, "a far-field front came back to 10 cm");
            w.settle();
            assert_eq!(w.gaps(), (0, 0));
            (hs, w.state_hash(), w.burnt_fine, w.burnt_far)
        };
        let a = go();
        let b = go();
        assert_eq!(a, b);
        assert!(a.3 > 0, "the far field burnt something");
    }

    #[test]
    fn sleep_then_wake_restores_ambient_exactly() {
        let mut c = small(); c.ignite_at = 0; c.digs.clear();
        let mut w = World::new(c);
        w.coarse.insert((78, 46, 2), Dev { e: 777_777_777_777, o2: -1_234_567, p: 99_999_999 });
        let g0 = w.gaps(); // the planted deviation, unbooked on purpose
        let k = (78 * 8, 46 * 8, 20); // open air
        w.wake(k);
        assert_eq!(w.gaps(), g0);
        let before = w.coarse.clone();
        let pos = w.awake_ix[&k];
        w.sleep(pos);
        assert_eq!(w.gaps(), g0);
        assert_ne!(before, w.coarse);
        assert_eq!(w.coarse[&(78, 46, 2)], Dev { e: 777_777_777_777, o2: -1_234_567, p: 99_999_999 });
        assert_eq!(w.edits.cells(), 0);
    }
}
