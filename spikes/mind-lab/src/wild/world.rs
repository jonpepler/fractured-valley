//! **The stand-in world** (brief 18, D2): a 2D map several days' walk across, from a seed, with
//! terrain, water, light, wind, weather, smells on the wind, seasonal food, game, predators,
//! wildfire, hearths and bodies. Integers only; chance only from `hash(seed, time, id, salt)`.
//!
//! Minds never read this module: they get `sense::Feed`s built from it (`feed`) and hand back
//! `sense::Do`s. Everything here is "world truth".
//!
//! **Time.** The world advances in steps of `TICK` seconds (4 minutes, the minds' coarse tick);
//! inside each, hazards (fire, the danger channel, movement) advance in `SUBS` sub-steps of `SUB`
//! seconds. Hazard state only changes at sub-step boundaries, so a danger check every 1–2 physics
//! ticks (50 ms) would read exactly what a check every sub-step reads.

use super::fixed::{self, bearing, cos, dist, roll, sin};
use super::sense::{Act, Danger, Do, Handle, Outcome};
use super::terrain::{Feat, Terrain, PATCH, STREAM_DRY};
use crate::people::talk::Say;
use crate::rng::{hash, StateHasher};
use std::hash::{Hash, Hasher};

pub const TICK: u64 = 240;
pub const SUBS: u64 = 16;
pub const SUB: u64 = TICK / SUBS;
pub const DAY_S: u64 = 86_400;
pub const HOUR: u64 = 3_600;
pub const YEAR_D: u64 = 365;
/// The world starts at 6 in the morning of the spring equinox.
pub const START: u64 = 6 * HOUR;
/// The map, in patches (300 m): 156 × 126 km.
pub const MAP: (i32, i32) = (520, 420);
/// Latitude (4096ths of a turn): 50°.
pub const LAT: i32 = 569;
/// A smell block is this many patches square.
pub const SMELL_B: i32 = 4;
/// Reach for eating, drinking, washing, tending (m); arrival for a walk.
pub const REACH: i32 = 25;
pub const ARRIVE: i32 = 10;
/// Shelter of a hut, and the warmth of a hearth, reach this far (m).
pub const SHELTER_M: i32 = 12;
pub const HEARTH_M: i32 = 20;
/// Wounds at which a body is down.
pub const DOWN: u8 = 3;
/// The short-term energy store's size (J): hunger reads how empty it is. Chosen so that hunger
/// rises at today's lab rate (about 300 per mille a day) at a resting day's burn.
pub const FED_CAP: i64 = 32_000_000;
/// Death: core below this (m°C); water short by this much (ml); a burn dose this high.
pub const DEAD_COLD: i32 = 30_000;
pub const DEAD_DRY: i32 = 9_000;
pub const DEAD_BURN: i32 = 40;

/// What a place is (the world's own label).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum What { Lake(u16), Reach(u32), Spring, Rock, Tree, Plant(u8), Wood, Hut(u8), Hearth(u8), Carcass,
    /// Note 03 (switch `wells`): a village's well, drawing on groundwater (per mille full), and a
    /// village's water store at the hut (ml), filled by people carrying water home.
    Well(u8), Store(u8),
    /// Note 03 (switch `larder`): a village's stored food at the hut (kJ), what is left of the
    /// winter's stores at the spring equinox.
    Larder(u8) }
impl What {
    pub fn from_feat(f: Feat) -> What {
        match f { Feat::Lake(s) => What::Lake(s), Feat::Reach(fl) => What::Reach(fl), Feat::Spring => What::Spring, Feat::Rock => What::Rock, Feat::Tree => What::Tree, Feat::Plant(s) => What::Plant(s), Feat::Wood => What::Wood }
    }
    pub fn water(self) -> bool { matches!(self, What::Lake(_) | What::Reach(_) | What::Spring | What::Well(_) | What::Store(_)) }
    /// Water that never fails: big lakes and rivers.
    pub fn lasting(self) -> bool { matches!(self, What::Lake(s) if s >= 6) || matches!(self, What::Reach(f) if f >= STREAM_DRY) }
    pub fn food(self) -> bool { matches!(self, What::Plant(_) | What::Carcass | What::Larder(_)) }
    pub fn wood(self) -> bool { matches!(self, What::Wood | What::Tree) }
}

/// A place: a natural feature (generator key) or a made one (registry key).
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Place {
    pub key: u64, pub what: What, pub x: i32, pub y: i32, pub patch: u32,
    /// Water (per mille full), food (mouthfuls), dead wood or a hearth's fuel (g), meat (kJ).
    pub amount: i32, pub cap: i32,
    /// Still there (a carcass is gone once eaten or rotted).
    pub on: bool,
    /// A hearth burning, and the world time it last went out (embers relight easily).
    pub lit: bool, pub out_at: u64,
    /// The day it last dried or filled (water), was made (carcass).
    pub since: u32,
    /// Dynamic water: the groundwater below which it runs dry; a plant: days early (−) or late.
    pub thr: i32,
    /// Burnt: no regrowth before this day.
    pub burnt: u32,
}

/// Why a body died.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Cause { Cold, Hunger, Thirst, Fire, Predator }

/// A person's body.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Body {
    pub x: i32, pub y: i32, pub alive: bool, pub died: Option<(u32, Cause)>,
    /// Walking pace (mm/s), home village, look.
    pub pace: i32, pub village: u8, pub face: u32, pub wanderer: bool,
    /// Energy (J): the short-term store and reserves; water short (ml); core (m°C).
    pub fed: i64, pub fat: i64, pub dry: i32, pub core: i32,
    pub wet: i32, pub dirt: i32, pub pain: i32, pub wounds: u8, pub burn: i32,
    pub asleep: bool, pub slept_at: u64,
    pub carry: i32,
    pub act: Act,
    /// Proprioception since the last feed (m).
    pub moved: (i64, i64),
    pub posture: super::sense::Posture,
    /// The last net heat flow at the skin (W), and the danger channel's last and peak reading.
    pub skin_w: i32, pub danger: Danger, pub peak: Danger,
    pub outcomes: Vec<Outcome>,
    /// What this body's senses last delivered (for sending changes): what was in view, the smells.
    pub seen: Vec<(Handle, super::sense::Felt, super::sense::Look)>,
    pub smelt: [u16; 4],
    pub fed_at: u64,
    /// Books: energy eaten and burnt (J), water drunk and lost (ml), wood gathered and fed (g).
    pub eaten: i64, pub burnt_j: i64, pub drunk: i64, pub lost: i64, pub got_g: i64, pub fed_g: i64,
    /// The starting stores, for the books.
    pub e0: i64, pub w0: i64,
}
impl Body {
    pub fn energy_gap(&self) -> i64 { self.e0 + self.eaten - self.burnt_j - (self.fed + self.fat) }
    pub fn water_gap(&self) -> i64 { self.w0 + self.lost - self.drunk - self.dry as i64 }
    pub fn down(&self) -> bool { self.wounds >= DOWN }
}

/// A herd of game.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Herd { pub x: i32, pub y: i32, pub n: i32, pub winter: (i32, i32), pub summer: (i32, i32), pub face: u32, pub ran: bool }
/// A pack of predators.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Pack { pub x: i32, pub y: i32, pub den: (i32, i32), pub hunger: i32, pub face: u32, pub calm_until: u64, pub attacks: u32 }
/// A burning patch: its heat (0..1000) and the sub-steps of fuel left.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Burn { pub patch: u32, pub heat: i32, pub left: i32 }

/// The weather: one state for the region, renewed every 3 hours from the hash and the last state.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Weather {
    pub block: u64, pub wet: bool, pub rain: i32, pub wind_from: i32, pub wind: i32, pub cloud: i32,
    /// Blocks of cold snap left; fuel dryness (per mille); groundwater (per mille).
    pub snap: i32, pub dry: i32, pub ground: i32,
}

/// A sound made: where, how loud at 1 m (tenths of a dB), whose voice, the words, to whom.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Sound { pub x: i32, pub y: i32, pub db10: i32, pub voice: u32, pub words: Option<Say>, pub to: u32, pub by: u32 }

/// The world's switches. The stand-in world is new; these let parts of it be studied apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switches { pub fire: bool, pub predators: bool, pub snaps: bool,
    /// World corrections (long-sims note 03), each off by default and hashed only when on:
    /// `lakes`: lakes can be drunk from along their shores (`Terrain::add_shores`), and a walk
    /// blocked by water follows the shore round it (`World::move_sub`).
    /// `fire2`: wildfire spread fitted to published field rules (`World::fire_sub2`).
    /// `food2`: gathering at published return rates (Simms 1985), each patch keeping its energy;
    /// a kill is a whole deer's energy.
    /// `wells`: villages arrive with their water (12.36): 0 none, 1 a well each, 2 a store at the
    /// hut filled by carrying water, 3 one or the other by village (by the seed's hash).
    /// `larder`: each village starts with stored food at the hut (`LARDER_DAYS` of half rations).
    pub lakes: bool, pub fire2: bool, pub food2: bool, pub wells: u8, pub larder: bool,
    /// Long-sims note 04 (12.41: the stand-in's food and fire are scaffolding), each off by
    /// default and hashed only when on:
    /// `hunt2`: game that can be caught (`World::game`): a herd notices a walker at `NOTICE_WALK` (280 m), someone
    /// standing still at `NOTICE_STILL` (180 m) and a runner at 450 m (not 450 m for all); it bolts 400 m a tick for
    /// `TIRE_BURSTS` ticks, then tires and runs only `TIRED_RUN` m a tick (a walker's pace: it
    /// keeps its distance but stays near, so it can be stalked again) until it has rested; herds keep to their summer range from day `SUMMER2.0` to `SUMMER2.1` after the
    /// spring equinox (early May to late October), and regrow a head every `REGROW2_DAYS` days. A
    /// strike lands less often alone (`STRIKE_ALONE`) and more with company (`STRIKE_COMPANY`),
    /// and a miss scatters the herd (it bolts afresh).
    /// `fire3`: with `fire2`, a patch's front advances at its fastest burning neighbour's rate
    /// (the minimum travel time), not the sum of all of theirs; progress no neighbour pushes is
    /// lost.
    /// `larder2`: with `larder`, stored food spoils slowly (`LARDER_SPOIL` per mille a day) and
    /// is eaten at a gathered food's rate (`LARDER_BITE2`), not 4.3 times roots'.
    /// `hunters` (a hand-written practice, with `bridge::BridgeCfg::hunters`): a hunter can pick
    /// up meat from a carcass (`MEAT_LOAD` at most) and put it into a larder at a hut.
    pub hunt2: bool, pub fire3: bool, pub larder2: bool, pub hunters: bool }
impl Default for Switches { fn default() -> Self { Switches { fire: true, predators: true, snaps: true, lakes: false, fire2: false, food2: false, wells: 0, larder: false, hunt2: false, fire3: false, larder2: false, hunters: false } } }
impl Hash for Switches {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.fire.hash(h); self.predators.hash(h); self.snaps.hash(h);
        if self.lakes { 0x1au8.hash(h); }
        if self.fire2 { 0x1bu8.hash(h); }
        if self.food2 { 0x1cu8.hash(h); }
        if self.wells != 0 { (0x1du8, self.wells).hash(h); }
        if self.larder { 0x1eu8.hash(h); }
        if self.hunt2 { 0x1fu8.hash(h); }
        if self.fire3 { 0x20u8.hash(h); }
        if self.larder2 { 0x21u8.hash(h); }
        if self.hunters { 0x22u8.hash(h); }
    }
}

/// World-side counts for measures (never read by a mind).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct WorldStats {
    pub fires_started: u32, pub lightning: u32, pub escaped_hearths: u32, pub spotting: u32, pub patches_burnt: u32,
    pub attacks: u32, pub kills_game: u32, pub hunts_hit: u32, pub lit_ok: u32, pub lit_failed: u32, pub snaps: u32,
    pub wood_burnt_g: i64, pub heat_kj: i64,
}

/// State the world corrections and seeded know-how add (long-sims note 03). Empty unless a mode
/// uses it, and then hashed; an empty one hashes nothing, so earlier runs keep their hashes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ext {
    /// Per body, the side a walk blocked by water is following the shore on (−1, 0 none, +1).
    pub detour: Vec<i8>,
    /// World correction `fire2`: how far (mm) the fire front has crept into each patch not yet
    /// alight, sorted by patch.
    pub front: Vec<(u32, i64)>,
    /// Switch `wells`: who carries a water skin, the water each carries (ml), and the books of
    /// carried water (ml): filled from sources, poured into stores, spilt, drunk from stores.
    pub skin: Vec<bool>, pub water: Vec<i32>, pub filled: i64, pub poured: i64, pub spilt: i64, pub store_drunk: i64,
    /// Switch `larder`: what was put in the larders at the start, and eaten from them (kJ).
    pub larder0: i64, pub larder_eaten: i64,
}
impl Hash for Ext {
    fn hash<H: Hasher>(&self, h: &mut H) {
        if *self == Ext::default() { return; }
        0xe7u8.hash(h); self.detour.hash(h); self.front.hash(h);
        (&self.skin, &self.water, self.filled, self.poured, self.spilt, self.store_drunk, self.larder0, self.larder_eaten).hash(h);
    }
}

/// State note 04's switches add. Empty unless a mode uses it, and then hashed (and saved, by
/// `wild::save`, only for modes that use it), so earlier runs and files are unchanged.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ext2 {
    /// `hunt2`: per herd, how tired it is from running (ticks of flight, resting off).
    pub herd_tired: Vec<i32>,
    /// `larder2`: stored food spoilt (kJ).
    pub larder_spoilt: i64,
    /// `hunters`: meat each body carries (kJ), and the books of carried meat (kJ): taken from
    /// carcasses, put into larders, dropped (put down with no larder in reach).
    pub meat: Vec<i32>, pub meat_taken: i64, pub meat_put: i64, pub meat_dropped: i64,
}
impl Hash for Ext2 {
    fn hash<H: Hasher>(&self, h: &mut H) {
        if *self == Ext2::default() { return; }
        0xe8u8.hash(h); self.herd_tired.hash(h); self.larder_spoilt.hash(h);
        (&self.meat, self.meat_taken, self.meat_put, self.meat_dropped).hash(h);
    }
}

#[derive(Clone, Debug)]
pub struct World {
    pub seed: u64,
    pub sw: Switches,
    pub t: u64,
    pub terrain: std::sync::Arc<Terrain>,
    pub places: Vec<Place>,
    /// The first made place (huts, hearths, then the registry of carcasses).
    pub made0: usize,
    /// Places by 8 × 8-patch bucket (natural features only), for sight.
    pub buckets: std::sync::Arc<Vec<Vec<u32>>>,
    pub bw: i32,
    pub bodies: Vec<Body>,
    pub herds: Vec<Herd>,
    pub packs: Vec<Pack>,
    pub fuel: Vec<u8>,
    pub burning: Vec<Burn>,
    pub weather: Weather,
    /// Smell traces on the wind (smoke, ripe food, people, rot), per smell block.
    pub smell: [Vec<u16>; 4],
    pub sounds: Vec<Sound>,
    pub heard_now: Vec<Sound>,
    /// Each village: its hut's and hearth's place index.
    pub huts: Vec<(usize, usize)>,
    pub stats: WorldStats,
    /// Handles to what they name, sorted (rebuilt, never saved).
    pub index: Vec<(u64, Target)>,
    pub ext: Ext,
    pub ext2: Ext2,
}

pub const BUCKET: i32 = 8;

impl World {
    /// The world for a seed, with people per village from the seed (15–30 each) and `wanderers`.
    pub fn build(seed: u64, sw: Switches, map: (i32, i32)) -> World {
        let mut terrain = Terrain::build(seed, map.0, map.1);
        if sw.lakes { terrain.add_shores(seed); }
        let mut places: Vec<Place> = terrain.features.iter().map(|f| {
            let what = What::from_feat(f.feat);
            let (amount, cap, thr) = match what {
                What::Lake(_) | What::Reach(_) | What::Spring => (1000, 1000, if what.lasting() { -1 } else { 150 + roll(seed, f.key, 0, 0x7e1, 500) as i32 }),
                What::Plant(s) => { let cap = if sw.food2 { PLANT_CAP[s as usize] * BITE_KJ[s as usize] / BITE_KJ2[s as usize] } else { PLANT_CAP[s as usize] }; (if s == 3 { cap } else { 0 }, cap, roll(seed, f.key, 0, 0x7e2, 31) as i32 - 15) }
                What::Wood => (30_000, 60_000, 0),
                What::Tree => (8_000, 12_000, 0),
                _ => (0, 0, 0),
            };
            Place { key: f.key, what, x: f.x, y: f.y, patch: f.patch, amount, cap, on: true, lit: false, out_at: 0, since: 0, thr, burnt: 0 }
        }).collect();
        let made0 = places.len();
        let mut huts = vec![];
        for (k, &p) in terrain.villages.iter().enumerate() {
            let (cx, cy) = terrain.centre(p as usize);
            let hut = places.len();
            places.push(Place { key: hash(seed, k as u64, 1, 0x4a7), what: What::Hut(k as u8), x: cx, y: cy, patch: p, amount: 0, cap: 0, on: true, lit: false, out_at: 0, since: 0, thr: 0, burnt: 0 });
            places.push(Place { key: hash(seed, k as u64, 2, 0x4a7), what: What::Hearth(k as u8), x: cx + 6, y: cy, patch: p, amount: 40_000, cap: 40_000, on: true, lit: true, out_at: 0, since: 0, thr: 0, burnt: 0 });
            huts.push((hut, hut + 1));
        }
        // Note 03: each village's water know-how in the world: a well, or a store at the hut.
        if sw.wells != 0 {
            for (k, &p) in terrain.villages.iter().enumerate() {
                let (cx, cy) = terrain.centre(p as usize);
                if village_well(seed, sw.wells, k) {
                    places.push(Place { key: hash(seed, k as u64, 3, 0x4a7), what: What::Well(k as u8), x: cx + 14, y: cy + 10, patch: p, amount: 1000, cap: 1000, on: true, lit: false, out_at: 0, since: 0, thr: WELL_THR, burnt: 0 });
                } else {
                    places.push(Place { key: hash(seed, k as u64, 4, 0x4a7), what: What::Store(k as u8), x: cx - 6, y: cy + 4, patch: p, amount: STORE_START, cap: STORE_CAP, on: true, lit: false, out_at: 0, since: 0, thr: 0, burnt: 0 });
                }
            }
        }
        if sw.larder {
            for (k, &p) in terrain.villages.iter().enumerate() {
                let (cx, cy) = terrain.centre(p as usize);
                places.push(Place { key: hash(seed, k as u64, 5, 0x4a7), what: What::Larder(k as u8), x: cx + 4, y: cy - 8, patch: p, amount: 0, cap: 0, on: true, lit: false, out_at: 0, since: 0, thr: 0, burnt: 0 });
            }
        }
        let bw = (map.0 + BUCKET - 1) / BUCKET;
        let bh = (map.1 + BUCKET - 1) / BUCKET;
        let mut buckets = vec![vec![]; (bw * bh) as usize];
        for (i, p) in places.iter().enumerate().take(made0) { let (px, py) = (p.x / PATCH / BUCKET, p.y / PATCH / BUCKET); buckets[(py * bw + px) as usize].push(i as u32); }
        let fuel = terrain.veg.clone();
        let nv = terrain.villages.len();
        // Game: two herds near each village, and four roaming far from any.
        let mut herds = vec![];
        for k in 0..nv + 2 {
            for j in 0..2 {
                let (hx, hy) = if k < nv { let c = terrain.centre(terrain.villages[k] as usize); (c.0 + (roll(seed, k as u64, j, 0x4e1, 16_000) as i32 - 8_000), c.1 + (roll(seed, k as u64, j, 0x4e2, 16_000) as i32 - 8_000)) }
                    else { ((roll(seed, k as u64, j, 0x4e3, map.0 as u64 - 40) as i32 + 20) * PATCH, (roll(seed, k as u64, j, 0x4e4, map.1 as u64 - 40) as i32 + 20) * PATCH) };
                let (hx, hy) = (hx.clamp(PATCH * 5, (map.0 - 5) * PATCH), hy.clamp(PATCH * 5, (map.1 - 5) * PATCH));
                let summer = high_ground(&terrain, hx, hy, seed, k as u64 * 2 + j);
                herds.push(Herd { x: hx, y: hy, n: 8 + roll(seed, k as u64, j, 0x4e5, 12) as i32, winter: (hx, hy), summer, face: face(seed, 0x4e6, (k * 2 + j as usize) as u64), ran: false });
            }
        }
        let mut packs = vec![];
        if sw.predators {
            for k in 0..nv + 2 {
                let (ax, ay) = if k < nv { terrain.centre(terrain.villages[k] as usize) } else { ((map.0 / 2) * PATCH, (map.1 / 2) * PATCH) };
                let a = roll(seed, k as u64, 0, 0x9a1, 4096) as i32;
                let r = 12_000 + roll(seed, k as u64, 0, 0x9a2, 15_000) as i64;
                let (dx, dy) = fixed::along(a, r);
                let den = ((ax as i64 + dx).clamp(PATCH as i64 * 3, (map.0 as i64 - 3) * PATCH as i64) as i32, (ay as i64 + dy).clamp(PATCH as i64 * 3, (map.1 as i64 - 3) * PATCH as i64) as i32);
                packs.push(Pack { x: den.0, y: den.1, den, hunger: 300, face: face(seed, 0x9a3, k as u64), calm_until: 0, attacks: 0 });
            }
        }
        let sb = ((map.0 / SMELL_B) * (map.1 / SMELL_B)) as usize;
        let weather = Weather { block: 0, wet: false, rain: 0, wind_from: 3072, wind: 40, cloud: 300, snap: 0, dry: 300, ground: 700 };
        let ext2 = Ext2 { herd_tired: if sw.hunt2 { vec![0; herds.len()] } else { vec![] }, ..Ext2::default() };
        World { seed, sw, t: START, terrain: std::sync::Arc::new(terrain), places, made0, buckets: std::sync::Arc::new(buckets), bw, bodies: vec![], herds, packs, fuel, burning: vec![],
            weather, smell: [vec![0; sb], vec![0; sb], vec![0; sb], vec![0; sb]], sounds: vec![], heard_now: vec![], huts, stats: WorldStats::default(), index: vec![], ext: Ext::default(), ext2 }
    }
    /// Rebuild the handle index (after bodies or places are added, or a load).
    pub fn reindex(&mut self) {
        let mut v: Vec<(u64, Target)> = self.places.iter().enumerate().map(|(i, p)| (p.key, Target::Place(i))).collect();
        for i in 0..self.bodies.len() { v.push((self.handle_of_body(i).0, Target::Body(i))); }
        for k in 0..self.herds.len() { v.push((self.handle_of_herd(k).0, Target::Herd(k))); }
        for k in 0..self.packs.len() { v.push((self.handle_of_pack(k).0, Target::Pack(k))); }
        v.sort_by_key(|x| x.0);
        self.index = v;
    }

    /// Add a person's body at a point, of a village (or a wanderer starting there).
    pub fn add_body(&mut self, x: i32, y: i32, village: u8, wanderer: bool) -> usize {
        let i = self.bodies.len();
        let pace = 1150 + roll(self.seed, i as u64, 0, 0xba1, 201) as i32;
        let fed = FED_CAP * (500 + roll(self.seed, i as u64, 0, 0xba2, 400) as i64) / 1000;
        let fat = 250_000_000 + roll(self.seed, i as u64, 0, 0xba3, 100_000_000) as i64;
        let dry = roll(self.seed, i as u64, 0, 0xba4, 1200) as i32;
        self.bodies.push(Body { x, y, alive: true, died: None, pace, village, face: face(self.seed, 0xface, i as u64), wanderer, fed, fat, dry, core: 37_000, wet: 0, dirt: 0, pain: 0, wounds: 0, burn: 0,
            asleep: false, slept_at: 0, carry: 0, act: Act::Stay, moved: (0, 0), posture: super::sense::Posture::Still, skin_w: 0, danger: Danger::default(), peak: Danger::default(), outcomes: vec![], seen: vec![], smelt: [0; 4], fed_at: self.t,
            eaten: 0, burnt_j: 0, drunk: 0, lost: 0, got_g: 0, fed_g: 0, e0: fed + fat, w0: dry as i64 });
        if self.sw.lakes { self.ext.detour.push(0); }
        if self.sw.wells != 0 { self.ext.skin.push(false); self.ext.water.push(0); }
        if self.sw.hunters { self.ext2.meat.push(0); }
        self.reindex();
        i
    }

    pub fn day(&self) -> u32 { (self.t / DAY_S) as u32 }
    pub fn doy(&self) -> i32 { (self.day() as u64 % YEAR_D) as i32 }

    pub fn handle_of_place(&self, i: usize) -> Handle { Handle(self.places[i].key) }
    pub fn handle_of_body(&self, i: usize) -> Handle { Handle(hash(self.seed, i as u64, 0, 0xb0d1)) }
    pub fn handle_of_herd(&self, k: usize) -> Handle { Handle(hash(self.seed, k as u64, 0, 0x4e7d)) }
    pub fn handle_of_pack(&self, k: usize) -> Handle { Handle(hash(self.seed, k as u64, 0, 0x9ac4)) }
    pub fn handle_of_flame(&self, patch: u32) -> Handle { Handle(hash(self.seed, patch as u64, 0, 0xf1a3)) }
    /// What a handle names, for applying acts (`None`: nothing the world knows).
    pub fn resolve(&self, h: Handle) -> Option<Target> {
        if let Ok(k) = self.index.binary_search_by_key(&h.0, |x| x.0) { return Some(self.index[k].1); }
        self.burning.iter().find(|b| self.handle_of_flame(b.patch) == h).map(|b| Target::Flame(b.patch))
    }
    pub fn target_xy(&self, t: Target) -> (i32, i32) {
        match t { Target::Place(i) => (self.places[i].x, self.places[i].y), Target::Body(i) => (self.bodies[i].x, self.bodies[i].y), Target::Herd(k) => (self.herds[k].x, self.herds[k].y),
            Target::Pack(k) => (self.packs[k].x, self.packs[k].y), Target::Flame(p) => self.terrain.centre(p as usize) }
    }

    // ------------------------------------------------------------------ sky, air, weather

    /// The sky now: the sun's height (sin, Q12), its bearing, the light level (0..1000, cloud
    /// included) and the moon's light (Q12, 0 none .. 4096 a full moon overhead).
    pub fn sky(&self) -> Sky { sky_at(self.t, self.weather.cloud) }

    /// Air temperature at a patch now (tenths of a degree C).
    pub fn temp_dc(&self, patch: usize) -> i32 {
        let s = self.sky();
        let summer = summer(self.doy());
        let tr = &self.terrain;
        let mut t = 80 + 90 * summer / 1000;
        // The day's swing lags the sun by about two hours.
        let h = ((self.t % DAY_S) as i64 - 43_200 - 7_200) * 4096 / DAY_S as i64;
        t += 55 * cos(h as i32) / 4096;
        t -= 65 * (tr.height[patch] as i32 - 200) / 1000;
        if s.sun < 0 && self.weather.cloud < 400 && self.weather.wind < 30 { t -= (tr.hollow[patch] as i32).min(60) * 2 / 3 + 10; }
        if self.weather.snap > 0 { t -= 130; }
        if self.weather.wet { t -= 15; }
        t
    }
    /// Wind at a patch (dm/s), with this sub-step's gust.
    pub fn wind_at(&self, patch: usize, sub: u64) -> i32 {
        let tr = &self.terrain;
        let f = (1000 + tr.expo[patch] as i32 * 6 - tr.hollow[patch] as i32 * 4).clamp(300, 2200);
        let base = self.weather.wind * f / 1000;
        let (px, py) = (patch as i32 % tr.w / 16, patch as i32 / tr.w / 16);
        let g = roll(self.seed, self.t / SUB + sub, (py * 64 + px) as u64, 0x6057, 1000) as i32;
        base + if g > 850 { base * (g - 850) / 190 } else { 0 }
    }
    /// Rain at a patch (per mille): wetter where the wind climbs, drier in a ridge's lee.
    pub fn rain_at(&self, patch: usize) -> i32 {
        if !self.weather.wet { return 0; }
        let tr = &self.terrain;
        let (x, y) = (patch as i32 % tr.w, patch as i32 / tr.w);
        let (dx, dy) = fixed::along(self.weather.wind_from, 3);
        let (ux, uy) = ((x + dx as i32).clamp(0, tr.w - 1), (y + dy as i32).clamp(0, tr.h - 1));
        let climb = tr.height[patch] as i32 - tr.height[tr.idx(ux, uy)] as i32;
        (self.weather.rain * (1000 + climb * 8).clamp(250, 2500) / 1000).min(1000)
    }
    fn weather_step(&mut self) {
        let b = self.t / (3 * HOUR);
        if b == self.weather.block { return; }
        self.weather.block = b;
        let doy = self.doy();
        let season = (doy as usize * 4 / 365).min(3);
        let r = |salt: u64, m: u64| roll(self.seed, b, 0, salt, m) as i32;
        let start = [190, 70, 210, 240][season];
        let was = self.weather.wet;
        self.weather.wet = if was { r(1, 1000) < 680 } else { r(1, 1000) < start };
        if self.weather.wet && !was { self.weather.rain = 250 + r(2, 750); }
        if !self.weather.wet { self.weather.rain = 0; }
        // Wind wanders, pulled back towards the west.
        let drift = r(3, 801) - 400;
        let back = (3072 - self.weather.wind_from + 2048).rem_euclid(4096) - 2048;
        self.weather.wind_from = (self.weather.wind_from + drift + back / 6).rem_euclid(4096);
        self.weather.wind = (self.weather.wind + r(4, 41) - 20 + if self.weather.wet { 6 } else { -3 }).clamp(5, 160);
        self.weather.cloud = if self.weather.wet { 850 + r(5, 150) } else { r(5, 650) };
        // Cold snaps: in winter, now and then, for two to six days.
        if self.sw.snaps {
            if self.weather.snap > 0 { self.weather.snap -= 1; }
            else if (season == 3 || doy < 20) && r(6, 1000) < 9 { self.weather.snap = 16 + r(7, 33); self.stats.snaps += 1; }
        }
        // Dry storms light fires: a front breaking a long dry spell in summer.
        if self.sw.fire && self.weather.wet && !was && self.weather.dry > 650 && season == 1 {
            let k = 1 + r(8, 3);
            for j in 0..k {
                let p = roll(self.seed, b, j as u64, 0x11e, self.fuel.len() as u64) as usize;
                if self.ignite(p as u32) { self.stats.lightning += 1; }
            }
        }
    }
    /// Per tick: fuel dryness and groundwater follow rain, sun and season.
    fn moisture_step(&mut self) {
        let season = (self.doy() as usize * 4 / 365).min(3);
        let tk = self.t / TICK;
        let wt = &mut self.weather;
        if wt.wet { wt.dry = (wt.dry - 30 * wt.rain / 1000 - 2).max(0); wt.ground = (wt.ground + 3 * wt.rain / 1000 + 1).min(1000); }
        else {
            let every = [6u64, 3, 5, 18][season];
            if tk % every == 0 { wt.dry = (wt.dry + 1).min(1000); }
            let g = [20u64, 3, 9, 60][season];
            if tk % g == 0 { wt.ground = (wt.ground - 1).max(0); }
        }
    }

    // ------------------------------------------------------------------ fire

    pub fn burning_at(&self, p: u32) -> Option<usize> { self.burning.binary_search_by_key(&p, |b| b.patch).ok() }
    /// Set a patch alight. (`fire2`: a new fire, or a spot fire, takes some minutes to establish:
    /// its heat ramps up from nothing.)
    pub fn ignite(&mut self, p: u32) -> bool { self.ignite_at(p, if self.sw.fire2 { 0 } else { 200 }) }
    /// Set a patch alight with this heat (0..1000).
    pub fn ignite_at(&mut self, p: u32, heat0: i32) -> bool {
        let tr = &self.terrain;
        if (p as usize) >= self.fuel.len() || tr.water[p as usize] != 0 || self.fuel[p as usize] < 20 { return false; }
        match self.burning.binary_search_by_key(&p, |b| b.patch) {
            Ok(_) => false,
            Err(k) => {
                self.burning.insert(k, Burn { patch: p, heat: heat0, left: self.fuel[p as usize] as i32 * 2 }); self.stats.fires_started += (self.burning.len() == 1) as u32;
                if self.sw.fire2 { if let Ok(q) = self.ext.front.binary_search_by_key(&p, |x| x.0) { self.ext.front.remove(q); } }
                true
            }
        }
    }
    /// One hazard sub-step of wildfire: burning patches heat up, burn down, spread (faster
    /// downwind and uphill, slower in rain), and throw embers downwind in gusts.
    fn fire_sub(&mut self, sub: u64) {
        if self.burning.is_empty() { if self.sw.fire2 { self.ext.front.clear(); } return; }
        if self.sw.fire2 { return self.fire_sub2(sub); }
        let tr = self.terrain.clone();
        let dry = self.weather.dry;
        let wto = (self.weather.wind_from + 2048) % 4096;
        let mut new: Vec<u32> = vec![];
        let st = self.t / SUB + sub;
        for k in 0..self.burning.len() {
            let b = self.burning[k];
            let p = b.patch as usize;
            let rain = self.rain_at(p);
            let wind = self.wind_at(p, sub);
            let (x, y) = (p as i32 % tr.w, p as i32 / tr.w);
            for (n, (dx, dy)) in [(0, -1), (1, 0), (0, 1), (-1, 0), (1, -1), (1, 1), (-1, 1), (-1, -1)].into_iter().enumerate() {
                let (nx, ny) = (x + dx, y + dy);
                if !tr.inside(nx, ny) { continue; }
                let j = tr.idx(nx, ny);
                if tr.water[j] != 0 || self.fuel[j] < 20 || self.burning_at(j as u32).is_some() { continue; }
                let dir = bearing(dx as i64, dy as i64);
                let align = (cos(dir - wto)).max(0) as i64 * wind as i64 / 4096;
                let up = (tr.height[j] as i64 - tr.height[p] as i64).max(0);
                let mut c = 420i64 * dry as i64 / 1000 * (100 + align * 6) / 100 * self.fuel[j] as i64 / 128 * (1000 + up * 12) / 1000 * b.heat as i64 / 1000;
                if rain > 0 { c = c * (1000 - rain as i64) / 10_000; }
                if (roll(self.seed, st, (p * 8 + n) as u64, 0xf5e, 100_000) as i64) < c { new.push(j as u32); }
            }
            // Embers on a gust.
            if b.heat > 500 && wind > 60 {
                let c = 3 * (wind as i64 - 40) / 20 * dry as i64 / 1000;
                if (roll(self.seed, st, p as u64, 0xf5f, 100_000) as i64) < c {
                    let far = 2 + roll(self.seed, st, p as u64, 0xf60, 7) as i64;
                    let a = wto + roll(self.seed, st, p as u64, 0xf61, 601) as i32 - 300;
                    let (dx, dy) = fixed::along(a, far);
                    let (nx, ny) = (x + dx as i32, y + dy as i32);
                    if tr.inside(nx, ny) { new.push(tr.idx(nx, ny) as u32); self.stats.spotting += 1; }
                }
            }
        }
        for b in self.burning.iter_mut() {
            b.left -= 1;
            b.heat = if b.left > 40 { (b.heat + 60).min(1000) } else { (b.heat - 25).max(0) };
        }
        let raining = self.weather.wet;
        let mut out = vec![];
        for b in self.burning.iter_mut() { if raining { b.left -= 3; } if b.left <= 0 || b.heat <= 0 { out.push(b.patch); } }
        for p in out {
            if let Some(k) = self.burning_at(p) { self.burning.remove(k); }
            self.fuel[p as usize] = 0;
            self.stats.patches_burnt += 1;
            let day = self.day();
            for pl in self.places.iter_mut().filter(|q| q.patch == p) {
                if matches!(pl.what, What::Plant(_)) { pl.amount = 0; pl.burnt = day + 60; }
                if pl.what.wood() { pl.amount = pl.amount.min(2_000); }
            }
        }
        new.sort_unstable(); new.dedup();
        for p in new { self.ignite(p); }
    }
    /// Dead fine-fuel moisture (%) at a patch now (`fire2`): from the season's dryness (4 % at its
    /// driest, 24 % at its wettest), wetter by night (humidity recovers: Cruz & Alexander 2019)
    /// and in rain.
    pub fn fuel_moisture(&self, p: usize) -> i64 {
        let mut m = 4 + (1000 - self.weather.dry as i64) * 20 / 1000;
        if self.sky().sun < 0 { m += 6; }
        if self.rain_at(p) > 0 { m += 20; }
        m.clamp(0, 40)
    }
    /// Head-fire rate of spread (m/h) at a patch for a wind of `u` km/h (`fire2`). Grass: Cheney et
    /// al. 1998, R = (0.054 + 0.269 U) φM km/h (0.209 U below 5 km/h), scaled by curing (none
    /// below half cured; here the season's dryness stands for curing). Forest and scrub: the
    /// "10 % rule" (Cruz & Alexander 2019), 10 % of the wind, by the same moisture factor taken
    /// relative to 5 %, at most 3 km/h. Thin fuel spreads slower.
    pub fn head_rate(&self, p: usize, u: i64) -> i64 {
        let m = self.fuel_moisture(p) as usize;
        let phi = if u <= 10 { PHI_M_LO[m.min(40)] } else { PHI_M_HI[m.min(40)] } as i64;
        let forest = self.terrain.veg[p] >= 150;
        let r = if forest { (100 * u * phi / 583).min(3_000) } else {
            let base = if u >= 5 { 54 + 269 * u } else { 209 * u };
            let cure = ((self.weather.dry as i64 - 500) * 2).clamp(0, 1000);
            base * phi / 1000 * cure / 1000
        };
        r * (self.fuel[p] as i64).min(128) / 128
    }
    /// One hazard sub-step of wildfire, fitted to field rules (`fire2`; store's world-api.md, "Fire
    /// spread for the stand-in"). Each burning patch pushes the front into each neighbour at the
    /// rate for that direction × the time, and the neighbour catches when the front has crossed
    /// the distance between them (minimum travel time, as Phoenix and FARSITE do), not by a roll
    /// that moves a front at least a patch a step. Direction: an ellipse of length-to-breadth
    /// LB = 1 + 0.0012 U^2.154 (Alexander 1985), head at the downwind end, back rate = head / HB,
    /// spread from the rear focus. Slope: ×exp(0.069 θ) upslope, ÷ the same downslope, never below
    /// the back rate (McArthur). Spotting: none in grass; from forest only on severe days (head ≥
    /// 1.5 km/h), about 3 spot fires per km of front per hour, landing 0.3–2 km downwind, each
    /// establishing over some minutes.
    fn fire_sub2(&mut self, sub: u64) {
        let tr = self.terrain.clone();
        let wto = (self.weather.wind_from + 2048) % 4096;
        let st = self.t / SUB + sub;
        let mut add: Vec<(u32, i64)> = vec![];
        let mut spots: Vec<u32> = vec![];
        for k in 0..self.burning.len() {
            let b = self.burning[k];
            let p = b.patch as usize;
            let u = self.wind_at(p, sub) as i64 * 36 / 100;
            let (x, y) = (p as i32 % tr.w, p as i32 / tr.w);
            for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0), (1, -1), (1, 1), (-1, 1), (-1, -1)] {
                let (nx, ny) = (x + dx, y + dy);
                if !tr.inside(nx, ny) { continue; }
                let j = tr.idx(nx, ny);
                if tr.water[j] != 0 || self.fuel[j] < 20 || self.burning_at(j as u32).is_some() { continue; }
                let head = self.head_rate(j, u);
                if head <= 0 { continue; }
                let lb = LB_PM[u.clamp(0, 100) as usize] as i64;
                let sq = ((lb * lb - 1_000_000).max(0) as u64).isqrt() as i64;
                let hb = (lb + sq) * 1000 / (lb - sq).max(1);
                let back = head * 1000 / hb.max(1000);
                let (a, c) = ((head + back) / 2, (head - back) / 2);
                let dir = bearing(dx as i64, dy as i64);
                let cs = cos(dir - wto) as i64;
                let mut r = (a * a - c * c) / (a - c * cs / 4096).max(1);
                // Slope.
                let d_m: i64 = if dx != 0 && dy != 0 { 424 } else { 300 };
                let grade = (tr.height[j] as i64 - tr.height[p] as i64) * 1000 / d_m;
                let sl = SLOPE_PM[(grade.unsigned_abs() as usize / 50).min(20)] as i64;
                r = if grade >= 0 { r * sl / 1000 } else { (r * 1000 / sl).max(back) };
                // An establishing fire spreads as it is: its heat per mille.
                // (Progress counts in straight-patch metres: a diagonal neighbour is 424 m off.)
                let mm = r * b.heat.clamp(0, 1000) as i64 / 1000 * SUB as i64 * 1000 / 3600 * 300 / d_m;
                if mm > 0 { add.push((j as u32, mm)); }
            }
            // Embers: forest only, on severe days, from the head (the patch downwind is unburnt).
            let (hx, hy) = fixed::along(wto, 1);
            let (hx, hy) = (x + hx as i32, y + hy as i32);
            let at_head = tr.inside(hx, hy) && { let q = tr.idx(hx, hy); self.fuel[q] >= 20 && self.burning_at(q as u32).is_none() };
            if at_head && tr.veg[p] >= 150 && b.heat > 500 {
                let head = self.head_rate(p, u);
                if head >= 1_500 {
                    // ~3 per km per hour from a 0.3 km patch, over one 15 s sub-step: 1 in 267 at 1.5 km/h.
                    let c = 375 * head / 1_500;
                    if (roll(self.seed, st, p as u64, 0xf62, 100_000) as i64) < c {
                        let mut far = 1i64;
                        while far < 7 && roll(self.seed, st, p as u64 * 8 + far as u64, 0xf63, 1000) < 500 { far += 1; }
                        let a = wto + roll(self.seed, st, p as u64, 0xf64, 341) as i32 - 170;
                        let (sx, sy) = fixed::along(a, far);
                        let (nx, ny) = (x + sx as i32, y + sy as i32);
                        if tr.inside(nx, ny) { spots.push(tr.idx(nx, ny) as u32); self.stats.spotting += 1; }
                    }
                }
            }
        }
        add.sort_unstable();
        if self.sw.fire3 {
            // (`fire3`: the fastest neighbour's push, not the sum; progress nothing pushes is lost.)
            let mut best: Vec<(u32, i64)> = vec![];
            for (j, mm) in add { match best.last_mut() { Some(b) if b.0 == j => b.1 = b.1.max(mm), _ => best.push((j, mm)) } }
            self.ext.front.retain(|f| best.binary_search_by_key(&f.0, |b| b.0).is_ok());
            add = best;
        }
        let mut catch: Vec<u32> = vec![];
        for (j, mm) in add {
            let q = match self.ext.front.binary_search_by_key(&j, |x| x.0) { Ok(q) => q, Err(q) => { self.ext.front.insert(q, (j, 0)); q } };
            self.ext.front[q].1 += mm;
            // Caught once the front has crossed from a neighbour's centre (the shortest way, 300 m).
            if self.ext.front[q].1 >= 300_000 { catch.push(j); }
        }
        for b in self.burning.iter_mut() {
            b.left -= 1;
            b.heat = if b.left > 40 { (b.heat + 40).min(1000) } else { (b.heat - 25).max(0) };
        }
        let raining = self.weather.wet;
        let mut out = vec![];
        for b in self.burning.iter_mut() { if raining { b.left -= 3; } if b.left <= 0 || (b.heat <= 0 && b.left <= 40) { out.push(b.patch); } }
        for p in out {
            if let Some(k) = self.burning_at(p) { self.burning.remove(k); }
            self.fuel[p as usize] = 0;
            self.stats.patches_burnt += 1;
            let day = self.day();
            for pl in self.places.iter_mut().filter(|q| q.patch == p) {
                if matches!(pl.what, What::Plant(_)) { pl.amount = 0; pl.burnt = day + 60; }
                if pl.what.wood() { pl.amount = pl.amount.min(2_000); }
            }
        }
        // A patch the front reaches catches at once; a spot fire establishes over some minutes.
        catch.sort_unstable(); catch.dedup();
        for p in catch { self.ignite_at(p, 600); }
        spots.sort_unstable(); spots.dedup();
        for p in spots { self.ignite_at(p, 0); }
    }
    /// Radiant heat (W/m²) at a point from burning patches within 1.5 km, and the bearing of the
    /// strongest.
    pub fn fire_heat(&self, x: i32, y: i32) -> (i32, i32) {
        let tr = &self.terrain;
        let (mut tot, mut best, mut from) = (0i64, 0i64, 0i32);
        for b in &self.burning {
            let (cx, cy) = tr.centre(b.patch as usize);
            let (dx, dy) = ((cx - x) as i64, (cy - y) as i64);
            if dx.abs() > 1500 || dy.abs() > 1500 { continue; }
            let d = dist(dx, dy).max(150);
            let f = b.heat as i64 * 20 * 22_500 / (d * d);
            tot += f;
            if f > best { best = f; from = bearing(dx, dy); }
        }
        (tot.min(60_000) as i32, from)
    }

    // ------------------------------------------------------------------ the tick

    /// One tick (`TICK` seconds). `dos[i]`: what body `i`'s mind chose this tick (`None`: carry
    /// on). `reflex(i, danger)`: body `i`'s reflexes, read at every hazard sub-step (the danger
    /// channel); a reflex can replace what the body is doing.
    pub fn step(&mut self, dos: &mut [Option<Do>], reflex: &mut dyn FnMut(usize, &Danger) -> Option<Act>) {
        self.weather_step();
        self.moisture_step();
        let tk = self.t / TICK;
        if self.t % DAY_S < TICK { self.daily(); }
        if tk % 15 == 0 { self.hourly(); }
        // What minds chose.
        let mut said: Vec<Sound> = vec![];
        for (i, d) in dos.iter_mut().enumerate() {
            let Some(d) = d.take() else { continue };
            let b = &mut self.bodies[i];
            if !b.alive { continue; }
            if let Some(sp) = d.say {
                said.push(Sound { x: b.x, y: b.y, db10: sp.loud as i32 * 10, voice: b.face, words: Some(sp.words), to: sp.to, by: i as u32 + 1 });
            }
            b.act = d.act;
            b.asleep = matches!(d.act, Act::Sleep) && !b.down();
            if b.asleep && b.slept_at == 0 { b.slept_at = self.t; }
            if !b.asleep { b.slept_at = 0; }
        }
        // Hazard sub-steps: fire, movement, the danger channel and reflexes.
        let mut walked = vec![0i64; self.bodies.len()];
        for s in 0..SUBS {
            if self.sw.fire { self.fire_sub(s); }
            for i in 0..self.bodies.len() {
                if !self.bodies[i].alive { continue; }
                let d = self.danger_at(i, s);
                let b = &mut self.bodies[i];
                let prev = b.danger;
                b.danger = Danger { growing: d.heat > prev.heat, ..d };
                b.peak = Danger { heat: b.peak.heat.max(d.heat), heat_ahead: b.peak.heat_ahead.max(d.heat_ahead), smoke: b.peak.smoke.max(d.smoke), from: if d.heat >= b.peak.heat { d.from } else { b.peak.from }, growing: b.peak.growing || b.danger.growing, chill: b.peak.chill.max(d.chill) };
                if d.any() { let dd = b.danger; if let Some(a) = reflex(i, &dd) { let b = &mut self.bodies[i]; b.act = a; b.asleep = false; b.slept_at = 0; } }
                walked[i] += self.move_sub(i, s);
                self.burn_sub(i);
            }
        }
        // Acts that use something, at the tick's end.
        for i in 0..self.bodies.len() { if self.bodies[i].alive { self.use_act(i); } }
        for i in 0..self.bodies.len() { if self.bodies[i].alive { self.body_tick(i, walked[i]); } }
        self.hearths();
        self.game();
        if self.sw.predators { self.predators(&mut said); }
        self.smells();
        self.heard_now = std::mem::replace(&mut self.sounds, said);
        self.t += TICK;
    }

    /// The danger channel for a body at a sub-step: heat here and a stride ahead, smoke, chill.
    fn danger_at(&self, i: usize, sub: u64) -> Danger {
        let b = &self.bodies[i];
        let _ = sub;
        let (heat, from) = if self.burning.is_empty() { (0, 0) } else { self.fire_heat(b.x, b.y) };
        let ahead = match b.act {
            Act::Walk { bearing: br, .. } => { let (dx, dy) = fixed::along(br as i32, 300); if self.burning.is_empty() { 0 } else { self.fire_heat(b.x + dx as i32, b.y + dy as i32).0 } }
            _ => 0,
        };
        let tr = &self.terrain;
        let p = tr.patch_of(b.x, b.y);
        let blk = self.smell_block(p);
        let smoke = (self.smell[0][blk] as i32 - 150).max(0).min(1000);
        let chill = ((36_000 - b.core) / 10).clamp(0, 1000);
        Danger { heat: heat.min(60_000) as u16, heat_ahead: ahead.min(60_000) as u16, smoke: smoke as u16, from: from as u16, growing: false, chill: chill as u16 }
    }
    fn burn_sub(&mut self, i: usize) {
        let f = self.bodies[i].danger.heat as i32;
        let b = &mut self.bodies[i];
        if f > 1_700 { b.pain = (b.pain + (f - 1_700) / 60).min(1000); }
        if f > 5_000 { b.burn += (f - 5_000) / 1_000; }
        if b.burn >= DEAD_BURN && b.alive { b.alive = false; b.died = Some(((self.t / DAY_S) as u32, Cause::Fire)); }
    }
    /// Move a body for one sub-step by its act; returns metres moved.
    fn move_sub(&mut self, i: usize, _s: u64) -> i64 {
        let b = &self.bodies[i];
        if b.asleep || b.down() { return 0; }
        let (bx, by) = (b.x, b.y);
        let (goal, run): (Option<(i32, i32)>, bool) = match b.act {
            Act::Walk { bearing: br, secs } => { if secs == 0 { (None, false) } else { let (dx, dy) = fixed::along(br as i32, 10_000); (Some((bx + dx as i32, by + dy as i32)), false) } }
            Act::WalkTo(h) | Act::Eat(h) | Act::Drink(h) | Act::Wash(h) | Act::PickUp(h) | Act::LightFire(h) | Act::Tend(h) | Act::Strike(h) => {
                let near = if matches!(b.act, Act::WalkTo(_)) { ARRIVE } else { REACH - 5 };
                match self.resolve(h) { Some(t) if self.can_walk_to(i, h, t) => { let (tx, ty) = self.target_xy(t); if dist((tx - bx) as i64, (ty - by) as i64) <= near as i64 { (None, false) } else { (Some((tx, ty)), false) } } _ => (None, false) }
            }
            Act::Flee { from, run } => { let (dx, dy) = fixed::along(from as i32 + 2048, 10_000); (Some((bx + dx as i32, by + dy as i32)), run) }
            _ => (None, false),
        };
        let Some((gx, gy)) = goal else { return 0 };
        let tr = self.terrain.clone();
        let pace = b.pace as i64 * if run { 25 } else { 10 } / 10;
        let carrying = b.carry > 0 || self.ext.water.get(i).is_some_and(|&w| w > 0) || self.ext2.meat.get(i).is_some_and(|&m| m > 0);
        let mut step = pace * SUB as i64 / 1000 * if carrying { 85 } else { 100 } / 100;
        let (dx, dy) = ((gx - bx) as i64, (gy - by) as i64);
        let d = dist(dx, dy).max(1);
        let near = match b.act { Act::WalkTo(_) => ARRIVE as i64, Act::Walk { .. } | Act::Flee { .. } => 0, _ => (REACH - 5) as i64 };
        // Uphill is slower.
        let p0 = tr.patch_of(bx, by);
        let (ax, ay) = (bx as i64 + dx * step / d, by as i64 + dy * step / d);
        let p1 = tr.patch_of(ax as i32, ay as i32);
        let climb = (tr.height[p1] as i64 - tr.height[p0] as i64).max(0) * step / PATCH as i64;
        step = step * 1000 / (1000 + climb * 60);
        if tr.water[p1] == 1 { step /= 2; }
        let step = step.min((d - near).max(0));
        // Lakes can't be walked into: try the way straight on, then turning further and further
        // either side until one is clear.
        let b0 = bearing(dx, dy);
        let mut to = None;
        let clear = |turn: i32| -> Option<(i32, i32)> {
            let (sx, sy) = fixed::along(b0 + turn, step);
            let (nx, ny) = ((bx as i64 + sx) as i32, (by as i64 + sy) as i32);
            let (nx, ny) = (nx.clamp(PATCH, (tr.w - 1) * PATCH - 1), ny.clamp(PATCH, (tr.h - 1) * PATCH - 1));
            (tr.water[tr.patch_of(nx, ny)] != 2 || tr.water[p0] == 2).then_some((nx, ny))
        };
        if self.sw.lakes {
            // (World correction `lakes`.) Blocked by water: follow the shore on one side, turning
            // up to right round (the other side if that one is closed), keeping that side until
            // the way ahead is clear (a bug walk).
            let side = self.ext.detour[i];
            let side = if side != 0 { side } else if roll(self.seed, i as u64, self.t / HOUR, 0xde70, 2) == 0 { 1 } else { -1 };
            if let Some(q) = clear(0) { to = Some(q); self.ext.detour[i] = 0; }
            else {
                for sd in [side, -side] {
                    for k in 1..=8 { if let Some(q) = clear(sd as i32 * k * 256) { to = Some(q); break; } }
                    if to.is_some() { self.ext.detour[i] = sd; break; }
                }
            }
            let Some((nx, ny)) = to else {
                // Hemmed in: the walk fails.
                let h = match self.bodies[i].act { Act::WalkTo(h) | Act::Eat(h) | Act::Drink(h) | Act::Wash(h) | Act::PickUp(h) | Act::LightFire(h) | Act::Tend(h) | Act::Strike(h) => Some(h), _ => None };
                let b = &mut self.bodies[i];
                if let Some(h) = h { b.outcomes.push(Outcome::Failed(h)); }
                b.act = Act::Stay;
                return 0;
            };
            return self.moved_to(i, bx, by, nx, ny);
        }
        for turn in [0, 256, -256, 512, -512, 768, -768, 1024, -1024] {
            if let Some(q) = clear(turn) { to = Some(q); break; }
        }
        let Some((nx, ny)) = to else { return 0 };
        self.moved_to(i, bx, by, nx, ny)
    }
    fn moved_to(&mut self, i: usize, bx: i32, by: i32, nx: i32, ny: i32) -> i64 {
        let tr = &self.terrain;
        let b = &mut self.bodies[i];
        b.moved.0 += (nx - bx) as i64; b.moved.1 += (ny - by) as i64;
        b.x = nx; b.y = ny;
        if tr.water[tr.patch_of(nx, ny)] == 1 { b.wet = (b.wet + 40).min(1000); }
        if let Act::Walk { bearing: br, secs } = b.act { b.act = Act::Walk { bearing: br, secs: secs.saturating_sub(SUB as u32) }; }
        dist((nx - bx) as i64, (ny - by) as i64)
    }
    /// Walking to a thing: places always (they don't move, and a mind can remember them); a body
    /// or an animal only while it is in this body's view.
    fn can_walk_to(&self, i: usize, h: Handle, t: Target) -> bool {
        match t { Target::Place(_) => true, _ => self.bodies[i].seen.binary_search_by_key(&h, |s| s.0).is_ok() }
    }
    fn within(&self, i: usize, t: Target, r: i32) -> bool { let b = &self.bodies[i]; let (x, y) = self.target_xy(t); dist((x - b.x) as i64, (y - b.y) as i64) <= r as i64 }
    /// Acts that take or give something, if the body is within reach.
    fn use_act(&mut self, i: usize) {
        let b = &self.bodies[i];
        if b.asleep || b.down() { return; }
        let act = b.act;
        let (h, kind) = match act {
            Act::Eat(h) => (h, 0), Act::Drink(h) => (h, 1), Act::Wash(h) => (h, 2), Act::PickUp(h) => (h, 3), Act::LightFire(h) => (h, 4), Act::Tend(h) => (h, 5), Act::Strike(h) => (h, 6),
            Act::WalkTo(h) => { if let Some(t) = self.resolve(h) { if self.within(i, t, ARRIVE + 2) { self.bodies[i].outcomes.push(Outcome::Arrived(h)); self.bodies[i].act = Act::Stay; } } return; }
            Act::PutDown => {
                // (`hunters`) Meat carried goes into a larder within reach, else is dropped.
                if let Some(&mt) = self.ext2.meat.get(i) { if mt > 0 {
                    let (bx, by) = (self.bodies[i].x, self.bodies[i].y);
                    let ld = (self.made0..self.places.len()).find(|&k| matches!(self.places[k].what, What::Larder(_)) && dist((self.places[k].x - bx) as i64, (self.places[k].y - by) as i64) <= REACH as i64);
                    if let Some(k) = ld { self.places[k].amount += mt; self.ext2.meat_put += mt as i64; self.bodies[i].outcomes.push(Outcome::Fed { h: Handle(self.places[k].key), g: mt }); } else { self.ext2.meat_dropped += mt as i64; }
                    self.ext2.meat[i] = 0;
                    self.bodies[i].act = Act::Stay;
                    return;
                } }
                // Water carried is poured into a store within reach, else spilt.
                if let Some(&w) = self.ext.water.get(i) { if w > 0 {
                    let (bx, by) = (self.bodies[i].x, self.bodies[i].y);
                    let st = (self.made0..self.places.len()).find(|&k| matches!(self.places[k].what, What::Store(_)) && dist((self.places[k].x - bx) as i64, (self.places[k].y - by) as i64) <= REACH as i64);
                    let room = st.map_or(0, |k| (self.places[k].cap - self.places[k].amount).max(0));
                    let into = w.min(room);
                    if let Some(k) = st { self.places[k].amount += into; self.bodies[i].outcomes.push(Outcome::Fed { h: Handle(self.places[k].key), g: into }); }
                    self.ext.poured += into as i64; self.ext.spilt += (w - into) as i64; self.ext.water[i] = 0;
                    self.bodies[i].act = Act::Stay;
                    return;
                } }
                let b = &mut self.bodies[i]; b.carry = 0; b.act = Act::Stay; return;
            }
            _ => return,
        };
        let Some(t) = self.resolve(h) else { self.bodies[i].outcomes.push(Outcome::Failed(h)); self.bodies[i].act = Act::Stay; return };
        let reach = if kind == 6 { 40 } else { REACH };
        if !self.within(i, t, reach) { return; }
        let day = self.day();
        let fail = |w: &mut World| { w.bodies[i].outcomes.push(Outcome::Failed(h)); w.bodies[i].act = Act::Stay; };
        match (kind, t) {
            (0, Target::Place(p)) if self.places[p].what.food() && self.places[p].on && self.places[p].amount > 0 => {
                let pl = &mut self.places[p];
                let kj = match pl.what { What::Plant(s) => { pl.amount -= 1; if self.sw.food2 { BITE_KJ2[s as usize] } else { BITE_KJ[s as usize] } } What::Carcass => { let k = pl.amount.min(1_500); pl.amount -= k; if pl.amount <= 0 { pl.on = false; } k }
                    What::Larder(_) => { let k = pl.amount.min(if self.sw.larder2 { LARDER_BITE2 } else { 1_500 }); pl.amount -= k; self.ext.larder_eaten += k as i64; k } _ => 0 };
                let b = &mut self.bodies[i];
                b.fed += kj as i64 * 1000; b.eaten += kj as i64 * 1000;
                if b.fed > FED_CAP { b.fat += b.fed - FED_CAP; b.fed = FED_CAP; }
                b.dirt = (b.dirt + 5).min(1000);
                b.outcomes.push(Outcome::Ate { h, kj });
            }
            (1, Target::Place(p)) if matches!(self.places[p].what, What::Store(_)) && self.places[p].amount > 0 => {
                // From the store at the hut: water carried there.
                let b = &mut self.bodies[i];
                let ml = b.dry.clamp(0, 2_500).min(self.places[p].amount);
                b.dry -= ml; b.drunk += ml as i64;
                b.outcomes.push(Outcome::Drank { h, ml });
                self.places[p].amount -= ml; self.ext.store_drunk += ml as i64;
            }
            (1, Target::Place(p)) if self.places[p].what.water() && self.places[p].amount > 0 => {
                let b = &mut self.bodies[i];
                let ml = b.dry.clamp(0, 2_500);
                b.dry -= ml; b.drunk += ml as i64;
                b.outcomes.push(Outcome::Drank { h, ml });
                let pl = &mut self.places[p];
                if !pl.what.lasting() { pl.amount = (pl.amount - ml / 400).max(0); }
            }
            (2, Target::Place(p)) if self.places[p].what.water() && !matches!(self.places[p].what, What::Store(_)) && self.places[p].amount > 0 => {
                let b = &mut self.bodies[i];
                b.dirt = (b.dirt - 200).max(0); b.wet = (b.wet + 300).min(1000);
                b.outcomes.push(Outcome::Washed(h)); b.act = Act::Stay;
            }
            (3, Target::Place(p)) if self.places[p].what.water() && !matches!(self.places[p].what, What::Store(_)) && self.places[p].amount > 0 && self.ext.skin.get(i) == Some(&true) && self.ext.water[i] == 0 => {
                // Filling a water skin.
                let ml = SKIN_ML;
                let pl = &mut self.places[p];
                if !pl.what.lasting() { pl.amount = (pl.amount - ml / 400).max(0); }
                self.ext.water[i] = ml; self.ext.filled += ml as i64;
                let b = &mut self.bodies[i];
                b.outcomes.push(Outcome::Got { h, g: ml }); b.act = Act::Stay;
            }
            (3, Target::Place(p)) if self.places[p].what == What::Carcass && self.places[p].on && self.places[p].amount > 0 && self.ext2.meat.get(i) == Some(&0) => {
                // (`hunters`) Taking meat from a carcass to carry home.
                let pl = &mut self.places[p];
                let kj = pl.amount.min(MEAT_LOAD);
                pl.amount -= kj; if pl.amount <= 0 { pl.on = false; }
                self.ext2.meat[i] = kj; self.ext2.meat_taken += kj as i64;
                let b = &mut self.bodies[i];
                b.outcomes.push(Outcome::Got { h, g: kj }); b.act = Act::Stay;
            }
            (3, Target::Place(p)) if self.places[p].what.wood() && self.places[p].amount > 0 && self.bodies[i].carry < 10_000 => {
                let g = self.places[p].amount.min(5_000).min(10_000 - self.bodies[i].carry);
                self.places[p].amount -= g;
                let b = &mut self.bodies[i];
                b.carry += g; b.got_g += g as i64;
                b.outcomes.push(Outcome::Got { h, g }); b.act = Act::Stay;
            }
            (5, Target::Place(p)) | (4, Target::Place(p)) if matches!(self.places[p].what, What::Hearth(_)) => {
                let g = self.bodies[i].carry;
                if g > 0 { self.places[p].amount += g; let b = &mut self.bodies[i]; b.carry = 0; b.fed_g += g as i64; b.outcomes.push(Outcome::Fed { h, g }); }
                if kind == 4 && !self.places[p].lit {
                    // Striking a spark or blowing on embers: whether it catches is the world's.
                    let pl = &self.places[p];
                    let rain = self.rain_at(pl.patch as usize);
                    let wind = self.wind_at(pl.patch as usize, 0);
                    let embers = self.t.saturating_sub(pl.out_at) < HOUR;
                    let tinder = (rain * 6 / 10 + self.bodies[i].wet / 4 + wind * 3).clamp(0, 900);
                    let odds = if pl.amount < 300 { 0 } else if embers { 950 - tinder / 3 } else { 800 - tinder };
                    let ok = (roll(self.seed, self.t, i as u64, 0x11f, 1000) as i32) < odds;
                    if ok { self.places[p].lit = true; self.stats.lit_ok += 1; } else { self.stats.lit_failed += 1; }
                    self.bodies[i].outcomes.push(Outcome::Lit { h, caught: ok });
                }
                self.bodies[i].act = Act::Stay;
            }
            (6, Target::Herd(k)) => {
                let others = (0..self.bodies.len()).filter(|&j| j != i && self.bodies[j].alive && !self.bodies[j].asleep && dist((self.bodies[j].x - self.herds[k].x) as i64, (self.bodies[j].y - self.herds[k].y) as i64) <= 150).count() as i32;
                // (`hunt2`: alone, a strike seldom lands; company helps more; a miss scatters the
                // herd, which bolts afresh.)
                let odds = if self.sw.hunt2 { STRIKE_ALONE + STRIKE_COMPANY * others.min(3) } else { 250 + 150 * others.min(3) };
                let hit = self.herds[k].n > 0 && (roll(self.seed, self.t, i as u64, 0x4e8, 1000) as i32) < odds;
                if self.sw.hunt2 && !hit { self.ext2.herd_tired[k] = 0; }
                if hit {
                    self.herds[k].n -= 1; self.stats.hunts_hit += 1;
                    let (x, y) = (self.herds[k].x, self.herds[k].y);
                    self.add_carcass(x, y, day);
                }
                self.herds[k].ran = true;
                self.bodies[i].outcomes.push(Outcome::Struck { h, hit });
            }
            (6, Target::Pack(k)) => { self.packs[k].calm_until = self.t + 4 * HOUR; self.bodies[i].outcomes.push(Outcome::Struck { h, hit: true }); }
            (6, Target::Body(j)) => { self.bodies[j].pain = (self.bodies[j].pain + 150).min(1000); self.bodies[i].outcomes.push(Outcome::Struck { h, hit: true }); }
            _ => fail(self),
        }
        let _ = day;
    }
    fn add_carcass(&mut self, x: i32, y: i32, day: u32) {
        let n = self.places.len();
        let key = hash(self.seed, n as u64, self.t, 0xca2c);
        let patch = self.terrain.patch_of(x, y) as u32;
        let meat = if self.sw.food2 { CARCASS_KJ2 } else { 60_000 };
        self.places.push(Place { key, what: What::Carcass, x, y, patch, amount: meat, cap: meat, on: true, lit: false, out_at: 0, since: day, thr: 0, burnt: 0 });
        self.stats.kills_game += 1;
        let k = self.index.binary_search_by_key(&key, |x| x.0).unwrap_or_else(|e| e);
        self.index.insert(k, (key, Target::Place(n)));
    }

    /// A body's tick: energy and heat, water, wetness, dirt, pain, death.
    fn body_tick(&mut self, i: usize, walked: i64) {
        let tr = self.terrain.clone();
        let p = tr.patch_of(self.bodies[i].x, self.bodies[i].y);
        let temp = self.temp_dc(p);
        let rain = self.rain_at(p);
        let wind = self.wind_at(p, 0);
        let sky = self.sky();
        let (bx, by) = (self.bodies[i].x, self.bodies[i].y);
        let sheltered = self.huts.iter().any(|&(h, _)| { let q = &self.places[h]; dist((q.x - bx) as i64, (q.y - by) as i64) <= SHELTER_M as i64 });
        let hearth_w: i64 = self.places[self.made0..].iter().filter(|q| matches!(q.what, What::Hearth(_)) && q.lit).map(|q| {
            let d = dist((q.x - bx) as i64, (q.y - by) as i64);
            if d >= HEARTH_M as i64 { 0 } else { hearth_power(q) / 30 * (HEARTH_M as i64 - d) / HEARTH_M as i64 }
        }).sum();
        let fire_w = self.bodies[i].danger.heat as i64 * 3 / 10;
        let b = &mut self.bodies[i];
        let running = matches!(b.act, Act::Flee { run: true, .. }) && walked > 0;
        let mut m: i64 = if b.asleep { 70 } else if running { 650 } else if walked > 0 { 280 } else { 95 };
        if b.carry > 0 && walked > 0 { m += 60; }
        if b.core < 36_800 { m += ((36_800 - b.core) as i64 * 600 / 1000).min(300); }
        let (air, wind) = if sheltered { (temp + 40, 0) } else { (temp, wind) };
        // Conductance of a clothed body (mW/K): more in wind, half as much again soaked.
        let mut c = 3_500i64 * (1000 + wind as i64 * 8) / 1000 * (1000 + b.wet as i64 / 2) / 1000;
        if b.asleep { c = c * 8 / 10; }
        let loss = c * (330 - air as i64) / 10_000;
        let sun = if sheltered { 0 } else { (sky.level as i64 * 120 / 1000).max(0) };
        let gain = sun + hearth_w + fire_w;
        let net = m + gain - loss;
        b.skin_w = (gain - loss) as i32;
        // Heat: a warm body sheds a surplus by loosening clothes (up to twice the loss again), and
        // sweats what is left; otherwise the core warms or cools.
        let mut sweat = 0;
        if net > 0 && b.core >= 37_000 { sweat = ((net - 2 * loss.max(0)).max(0) / 10) as i32; } else { b.core = (b.core + (net * 8 / 7) as i32).min(38_500); }
        // Energy: burn the short-term store first, then reserves.
        let j = m * TICK as i64;
        b.burnt_j += j;
        let from_fed = j.min(b.fed);
        b.fed -= from_fed; b.fat -= j - from_fed;
        // Water.
        let loss_ml = 7 + sweat + if running { 10 } else if walked > 0 { 3 } else { 0 };
        b.dry += loss_ml; b.lost += loss_ml as i64;
        // Wet, dirt, pain.
        if !sheltered && rain > 0 { b.wet = (b.wet + rain / 20).min(1000); }
        b.wet = (b.wet - 8 - (wind / 10) - (hearth_w / 20) as i32).max(0);
        b.dirt = (b.dirt + (4 * walked / PATCH as i64) as i32 - if rain > 300 { 2 } else { 0 }).clamp(0, 1000);
        b.pain = b.pain * 9 / 10;
        b.posture = if b.asleep || b.down() { super::sense::Posture::Lying } else if running { super::sense::Posture::Running } else if walked > 0 { super::sense::Posture::Walking } else { super::sense::Posture::Still };
        let day = (self.t / DAY_S) as u32;
        let cause = if b.core < DEAD_COLD { Some(Cause::Cold) } else if b.fat <= 0 { Some(Cause::Hunger) } else if b.dry >= DEAD_DRY { Some(Cause::Thirst) } else { None };
        if let Some(c) = cause { b.alive = false; b.died = Some((day, c)); }
        // A night's sleep heals a wound.
        if b.asleep && b.slept_at > 0 && self.t - b.slept_at == 5 * HOUR - (5 * HOUR) % TICK { b.wounds = b.wounds.saturating_sub(1); }
    }
    /// Hearths burn their fuel; rain can put out a low one; a burning hearth in a gale on dry
    /// ground can set the land alight.
    fn hearths(&mut self) {
        let wet = self.weather.wet;
        let dry = self.weather.dry;
        for k in self.made0..self.places.len() {
            if !matches!(self.places[k].what, What::Hearth(_)) || !self.places[k].lit { continue; }
            let patch = self.places[k].patch as usize;
            let rain = self.rain_at(patch);
            let gust = self.wind_at(patch, roll(self.seed, self.t, k as u64, 0x6a5, SUBS));
            let pl = &mut self.places[k];
            let g = pl.amount.min(80);
            pl.amount -= g;
            self.stats.wood_burnt_g += g as i64;
            self.stats.heat_kj += g as i64 * 16;
            let drown = wet && pl.amount < 1_000 && (roll(self.seed, self.t, k as u64, 0x6a6, 1000) as i32) < rain / 25;
            if pl.amount <= 0 || drown { pl.lit = false; pl.out_at = self.t; continue; }
            if self.sw.fire && gust > 90 && dry > 550 && (roll(self.seed, self.t, k as u64, 0x6a7, 100_000) as i32) < (gust - 80) / 4 {
                let (x, y) = (patch as i32 % self.terrain.w, patch as i32 / self.terrain.w);
                let (dx, dy) = fixed::along((self.weather.wind_from + 2048) % 4096, 1);
                let p2 = self.terrain.idx((x + dx as i32).clamp(0, self.terrain.w - 1), (y + dy as i32).clamp(0, self.terrain.h - 1));
                if self.ignite(p2 as u32) { self.stats.escaped_hearths += 1; }
            }
        }
    }
    /// Once a day: plants fruit in their season (frost spoils), wood and fuel regrow, carcasses
    /// rot, herds grow.
    fn daily(&mut self) {
        let doy = self.doy();
        let day = self.day();
        let tr = self.terrain.clone();
        // Frost at dawn, by patch.
        let dawn_t = { let mut w2 = self.t; w2 -= w2 % DAY_S; w2 + 5 * HOUR };
        let snap = self.weather.snap > 0;
        let summer = summer(doy);
        for k in 0..self.made0 {
            let pl = &self.places[k];
            if let What::Plant(s) = pl.what {
                let s = s as usize;
                let shift = pl.thr + (tr.height[pl.patch as usize] as i32 - 200).max(0) / 25;
                let (a, b) = PLANT_SEASON[s];
                let d = doy - shift;
                let inside = if a <= b { d >= a && d < b } else { d >= a || d < b };
                let frost = { let t = 80 + 90 * summer / 1000 - 55 - 65 * (tr.height[pl.patch as usize] as i32 - 200) / 1000 - (tr.hollow[pl.patch as usize] as i32).min(60) * 2 / 3 - if snap { 130 } else { 0 }; t < 0 };
                let _ = dawn_t;
                let pl = &mut self.places[k];
                if day < pl.burnt { pl.amount = 0; continue; }
                let grow = if self.sw.food2 { PLANT_GROW[s] * BITE_KJ[s] / BITE_KJ2[s] } else { PLANT_GROW[s] };
                if inside { pl.amount = (pl.amount + grow).min(pl.cap); if frost && s <= 1 { pl.amount /= 2; } }
                else if s == 3 { pl.amount = (pl.amount + if self.sw.food2 { BITE_KJ[3] / BITE_KJ2[3] } else { 1 }).min(pl.cap); }
                else { pl.amount = pl.amount * 7 / 10; }
            } else if self.places[k].what.wood() {
                let pl = &mut self.places[k];
                pl.amount = (pl.amount + if pl.what == What::Wood { 2_000 } else { 400 }).min(pl.cap);
            }
        }
        for k in self.made0..self.places.len() {
            let pl = &mut self.places[k];
            if pl.what == What::Carcass && pl.on { pl.amount = pl.amount * 6 / 10 - 2_000; if pl.amount <= 0 || day > pl.since + 4 { pl.on = false; pl.amount = 0; } }
        }
        if day % 5 == 0 { for (f, v) in self.fuel.iter_mut().zip(tr.veg.iter()) { if *f < *v { *f += 1; } } }
        let regrow = if self.sw.hunt2 { REGROW2_DAYS } else { 20 };
        if day % regrow == 0 { for h in self.herds.iter_mut() { if h.n < 30 { h.n += 1; } } }
        if self.sw.larder2 {
            for k in self.made0..self.places.len() {
                if !matches!(self.places[k].what, What::Larder(_)) { continue; }
                let pl = &mut self.places[k];
                let lost = (pl.amount as i64 * LARDER_SPOIL / 1000) as i32;
                pl.amount -= lost; self.ext2.larder_spoilt += lost as i64;
            }
        }
    }
    /// Once an hour: water that can run dry follows the groundwater, with a flush after rain.
    fn hourly(&mut self) {
        let g = self.weather.ground;
        let wet = self.weather.wet;
        let day = self.day();
        for k in 0..self.made0 {
            let pl = &mut self.places[k];
            if !pl.what.water() || pl.what.lasting() { continue; }
            let want = ((g - pl.thr) * 1000 / (1000 - pl.thr).max(1)).clamp(0, 1000) + if wet { 150 } else { 0 };
            let was = pl.amount > 0;
            pl.amount = (pl.amount + (want.min(1000) - pl.amount).clamp(-60, 200)).clamp(0, 1000);
            if was != (pl.amount > 0) { pl.since = day; }
        }
        // Wells draw on the groundwater too, from deep down (they fail only in a drought).
        for k in self.made0..self.places.len() {
            let pl = &mut self.places[k];
            if !matches!(pl.what, What::Well(_)) { continue; }
            let want = ((g - pl.thr) * 1000 / (1000 - pl.thr).max(1)).clamp(0, 1000);
            let was = pl.amount > 0;
            pl.amount = (pl.amount + (want - pl.amount).clamp(-60, 200)).clamp(0, 1000);
            if was != (pl.amount > 0) { pl.since = day; }
        }
    }
    /// Game drifts towards its season's ground, grazes, and runs from people close by.
    fn game(&mut self) {
        let hunt2 = self.sw.hunt2;
        let summer_on = if hunt2 { (SUMMER2.0..=SUMMER2.1).contains(&self.doy()) } else { (100..=280).contains(&self.doy()) };
        let tk = self.t / TICK;
        for k in 0..self.herds.len() {
            let h = &self.herds[k];
            if h.n <= 0 { continue; }
            let (hx, hy) = (h.x, h.y);
            // (`hunt2`: how near before the herd notices someone depends on how they move.)
            let notice = |b: &Body| -> i64 { if !hunt2 { 450 } else { match b.posture { super::sense::Posture::Running => 450, super::sense::Posture::Walking => NOTICE_WALK, super::sense::Posture::Still => NOTICE_STILL, super::sense::Posture::Lying => 0 } } };
            let near = self.bodies.iter().filter(|b| b.alive && !b.asleep && b.posture != super::sense::Posture::Lying).map(|b| ((b.x - hx) as i64, (b.y - hy) as i64, notice(b))).filter(|&(dx, dy, r)| dx.abs() < 500 && dy.abs() < 500 && dist(dx, dy) < r).map(|(dx, dy, _)| (dx, dy)).min_by_key(|&(dx, dy)| (dist(dx, dy), dx, dy));
            // (`hunt2`: a herd bolts at full speed for a few ticks, then tires.)
            let run = if hunt2 {
                let t = &mut self.ext2.herd_tired[k];
                if near.is_some() { *t = (*t + 1).min(TIRE_MAX); if *t > TIRE_BURSTS { TIRED_RUN } else { 400 } } else { if tk % TIRE_REST == 0 { *t = (*t - 1).max(0); } 400 }
            } else { 400 };
            let h = &mut self.herds[k];
            let (tx, ty) = if summer_on { h.summer } else { h.winter };
            let (mut dx, mut dy) = if let Some((ax, ay)) = near { let d = dist(ax, ay).max(1); (-ax * run / d, -ay * run / d) } else {
                let (gx, gy) = ((tx - h.x) as i64, (ty - h.y) as i64);
                let d = dist(gx, gy).max(1);
                let v = 60.min(d);
                (gx * v / d, gy * v / d)
            };
            dx += roll(self.seed, tk, k as u64, 0x4e9, 161) as i64 - 80;
            dy += roll(self.seed, tk, k as u64, 0x4ea, 161) as i64 - 80;
            let tr = &self.terrain;
            let to = |dx: i64, dy: i64| ((h.x as i64 + dx).clamp(PATCH as i64 * 2, (tr.w as i64 - 2) * PATCH as i64) as i32, (h.y as i64 + dy).clamp(PATCH as i64 * 2, (tr.h as i64 - 2) * PATCH as i64) as i32);
            let (nx, ny) = to(dx, dy);
            if tr.water[tr.patch_of(nx, ny)] != 2 { h.x = nx; h.y = ny; }
            else if hunt2 && near.is_some() {
                // (`hunt2`: a fleeing herd that meets a lake turns along its shore.)
                let (b0, r) = (bearing(dx, dy), dist(dx, dy));
                for turn in [512, -512, 1024, -1024, 1536, -1536] {
                    let (ex, ey) = fixed::along(b0 + turn, r);
                    let (nx, ny) = to(ex, ey);
                    if tr.water[tr.patch_of(nx, ny)] != 2 { h.x = nx; h.y = ny; break; }
                }
            }
            h.ran = near.is_some();
        }
    }
    /// Predators: by day at the den; by night hungry packs hunt game, and stalk a person alone,
    /// out of a fire's light. Fire, company, a shout or a blow sends them off.
    fn predators(&mut self, said: &mut Vec<Sound>) {
        let night = self.sky().sun < -200;
        let tk = self.t / TICK;
        for k in 0..self.packs.len() {
            self.packs[k].hunger = (self.packs[k].hunger + 1).min(1000);
            let (px, py) = (self.packs[k].x, self.packs[k].y);
            // Shouts near by send it off.
            if self.heard_now.iter().any(|s| s.db10 >= 850 && dist((s.x - px) as i64, (s.y - py) as i64) < 400) { self.packs[k].calm_until = self.packs[k].calm_until.max(self.t + HOUR); }
            let calm = self.t < self.packs[k].calm_until;
            let mut goal = self.packs[k].den;
            if night && !calm && self.packs[k].hunger > 250 {
                // A lone person within 700 m, not by a burning hearth, nobody awake within 150 m.
                let lone = (0..self.bodies.len()).filter(|&i| {
                    let b = &self.bodies[i];
                    if !b.alive { return false; }
                    let d = dist((b.x - px) as i64, (b.y - py) as i64);
                    if d > 700 || self.packs[k].hunger < 500 { return false; }
                    let by_fire = self.places[self.made0..].iter().any(|q| matches!(q.what, What::Hearth(_)) && q.lit && dist((q.x - b.x) as i64, (q.y - b.y) as i64) < 60);
                    let company = self.bodies.iter().enumerate().any(|(j, o)| j != i && o.alive && !o.asleep && dist((o.x - b.x) as i64, (o.y - b.y) as i64) < 150);
                    !by_fire && !company
                }).min_by_key(|&i| (dist((self.bodies[i].x - px) as i64, (self.bodies[i].y - py) as i64), i));
                if let Some(i) = lone {
                    let (bx, by) = (self.bodies[i].x, self.bodies[i].y);
                    if dist((bx - px) as i64, (by - py) as i64) <= 60 {
                        let b = &mut self.bodies[i];
                        if b.down() { b.alive = false; b.died = Some(((self.t / DAY_S) as u32, Cause::Predator)); }
                        else { b.pain = (b.pain + 450).min(1000); b.wounds += 1; b.asleep = false; b.slept_at = 0; }
                        self.packs[k].hunger -= 300; self.packs[k].calm_until = self.t + 2 * HOUR; self.packs[k].attacks += 1; self.stats.attacks += 1;
                        said.push(Sound { x: px, y: py, db10: 950, voice: self.packs[k].face, words: None, to: 0, by: 0 });
                    }
                    goal = (bx, by);
                } else if let Some(h) = (0..self.herds.len()).filter(|&h| self.herds[h].n > 0).min_by_key(|&h| (dist((self.herds[h].x - px) as i64, (self.herds[h].y - py) as i64), h)) {
                    let (hx, hy) = (self.herds[h].x, self.herds[h].y);
                    if dist((hx - px) as i64, (hy - py) as i64) < 120 && (roll(self.seed, tk, k as u64, 0x9a5, 1000) as i32) < 120 {
                        self.herds[h].n -= 1; self.packs[k].hunger -= 600; self.packs[k].calm_until = self.t + 6 * HOUR;
                        let day = self.day(); self.add_carcass(hx, hy, day);
                    }
                    if dist((hx - px) as i64, (hy - py) as i64) < 8_000 { goal = (hx, hy); }
                }
                if roll(self.seed, tk, k as u64, 0x9a6, 1000) < 15 { said.push(Sound { x: px, y: py, db10: 1050, voice: self.packs[k].face, words: None, to: 0, by: 0 }); }
            }
            let pk = &mut self.packs[k];
            let (gx, gy) = ((goal.0 - pk.x) as i64, (goal.1 - pk.y) as i64);
            let d = dist(gx, gy).max(1);
            let v = (if night { 350 } else { 200 }).min(d);
            pk.x += (gx * v / d) as i32; pk.y += (gy * v / d) as i32;
        }
    }
    /// Smell traces carried downwind: emitted, moved with the wind, faded.
    fn smells(&mut self) {
        let (bw, bh) = (self.terrain.w / SMELL_B, self.terrain.h / SMELL_B);
        let blk = |x: i32, y: i32| { let (px, py) = ((x / PATCH / SMELL_B).clamp(0, bw - 1), (y / PATCH / SMELL_B).clamp(0, bh - 1)); (py * bw + px) as usize };
        let mut add = [vec![0u32; (bw * bh) as usize], vec![0u32; (bw * bh) as usize], vec![0u32; (bw * bh) as usize], vec![0u32; (bw * bh) as usize]];
        for b in &self.burning { let (x, y) = self.terrain.centre(b.patch as usize); add[0][blk(x, y)] += 2 * b.heat as u32; }
        for q in &self.places {
            match q.what {
                What::Hearth(_) if q.lit => add[0][blk(q.x, q.y)] += 60,
                What::Plant(_) if q.amount > 0 => add[1][blk(q.x, q.y)] += q.amount as u32,
                What::Carcass if q.on => { add[1][blk(q.x, q.y)] += 30; if self.day() > q.since + 1 { add[3][blk(q.x, q.y)] += 80; } }
                _ => {}
            }
        }
        for b in self.bodies.iter().filter(|b| b.alive) { add[2][blk(b.x, b.y)] += 12 + b.dirt as u32 / 50; }
        // Carried by the wind: each block takes what was upwind of it (bilinear, Q8).
        let (wx, wy) = fixed::along((self.weather.wind_from + 2048) % 4096, self.weather.wind as i64 * TICK as i64 * 256 / 10 / (PATCH * SMELL_B) as i64);
        let decay = [870i64, 720, 820, 800];
        for f in 0..4 {
            let old = &self.smell[f];
            let mut new = vec![0u16; old.len()];
            for y in 0..bh { for x in 0..bw {
                let (sx, sy) = (x as i64 * 256 - wx, y as i64 * 256 - wy);
                let (ix, iy) = (sx.div_euclid(256), sy.div_euclid(256));
                let (fx, fy) = (sx.rem_euclid(256), sy.rem_euclid(256));
                let at = |a: i64, b: i64| if a < 0 || b < 0 || a >= bw as i64 || b >= bh as i64 { 0 } else { old[(b * bw as i64 + a) as usize] as i64 };
                let v = (at(ix, iy) * (256 - fx) * (256 - fy) + at(ix + 1, iy) * fx * (256 - fy) + at(ix, iy + 1) * (256 - fx) * fy + at(ix + 1, iy + 1) * fx * fy) / 65_536;
                let k = (y * bw + x) as usize;
                new[k] = ((v * decay[f] / 1000) + add[f][k] as i64).min(60_000) as u16;
            } }
            self.smell[f] = new;
        }
    }
    pub fn smell_block(&self, patch: usize) -> usize {
        let tr = &self.terrain;
        let (bw, bh) = (tr.w / SMELL_B, tr.h / SMELL_B);
        let (x, y) = ((patch as i32 % tr.w / SMELL_B).min(bw - 1), (patch as i32 / tr.w / SMELL_B).min(bh - 1));
        (y * bw + x) as usize
    }

    /// The world's state hash (everything that changes; the terrain is rebuilt from the seed).
    pub fn hash_into(&self, h: &mut StateHasher) {
        self.seed.hash(h); self.sw.hash(h); self.t.hash(h);
        self.places.hash(h); self.made0.hash(h); self.bodies.hash(h); self.herds.hash(h); self.packs.hash(h);
        self.fuel.hash(h); self.burning.hash(h); self.weather.hash(h); self.smell.hash(h); self.sounds.hash(h); self.heard_now.hash(h); self.stats.hash(h); self.ext.hash(h); self.ext2.hash(h);
        for &(a, b) in &self.huts { (a as u64, b as u64).hash(h); }
    }
    pub fn state_hash(&self) -> u64 { let mut h = StateHasher::new(self.seed); self.hash_into(&mut h); h.finish() }
    /// Energy and water books summed over bodies (must be 0), and wood.
    /// Note 03: the carried-water books (must both be 0): what was filled is poured, spilt or
    /// still carried; what was poured is drunk or still in the stores.
    /// Note 03, `larder`: fill each village's larder for its people (once, after bodies are added).
    pub fn fill_larders(&mut self) {
        for k in self.made0..self.places.len() {
            let What::Larder(v) = self.places[k].what else { continue };
            let n = self.bodies.iter().filter(|b| b.village == v && !b.wanderer).count() as i64;
            let kj = n * LARDER_DAYS * 5_000;
            self.places[k].amount = kj as i32; self.places[k].cap = kj as i32; self.ext.larder0 += kj;
        }
    }
    /// The larders' book (must be 0): put in, less eaten, less what is left.
    /// `hunters`: the carried-meat book (must be 0): taken, less put, dropped and still carried.
    pub fn meat_gap(&self) -> i64 { self.ext2.meat_taken - self.ext2.meat_put - self.ext2.meat_dropped - self.ext2.meat.iter().map(|&m| m as i64).sum::<i64>() }
    pub fn larder_gap(&self) -> i64 { self.ext.larder0 + self.ext2.meat_put - self.ext.larder_eaten - self.ext2.larder_spoilt - self.places[self.made0..].iter().filter(|q| matches!(q.what, What::Larder(_))).map(|q| q.amount as i64).sum::<i64>() }
    pub fn carried_gaps(&self) -> (i64, i64) {
        let carried: i64 = self.ext.water.iter().map(|&w| w as i64).sum();
        let stores: i64 = self.places[self.made0..].iter().filter(|q| matches!(q.what, What::Store(_))).map(|q| (q.amount - STORE_START) as i64).sum();
        (self.ext.filled - self.ext.poured - self.ext.spilt - carried, self.ext.poured - self.ext.store_drunk - stores)
    }
    pub fn gaps(&self) -> (i64, i64) { (self.bodies.iter().map(|b| b.energy_gap()).sum(), self.bodies.iter().map(|b| b.water_gap()).sum()) }
}

/// What a handle resolved to.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Target { Place(usize), Body(usize), Herd(usize), Pack(usize), Flame(u32) }

pub fn hearth_power(q: &Place) -> i64 { if q.lit && q.amount > 0 { 5_300 } else { 0 } }

/// Food plants: mouthfuls at most, grown a day in season, the season (days of the year from the
/// spring equinox), and the energy of a mouthful (kJ). Greens in spring, berries in summer, nuts
/// in autumn; roots all year but lean.
/// A plant place is a patch of plants (a 300 m patch), so it holds many ticks' eating.
pub const PLANT_CAP: [i32; 4] = [80, 140, 140, 40];
pub const PLANT_GROW: [i32; 4] = [14, 20, 18, 6];
pub const PLANT_SEASON: [(i32, i32); 4] = [(10, 95), (95, 185), (175, 265), (0, 365)];
/// What a 4-minute tick of gathering and eating at a patch yields (kJ).
pub const BITE_KJ: [i32; 4] = [1_000, 2_000, 3_000, 1_500];

/// `food2` (note 03): what a 4-minute tick of gathering yields (kJ), at post-encounter return
/// rates from Simms 1985 (J. Calif. Great Basin Anthrop. 7(1), tables 3 and 4): roots ~1,240
/// kcal/h (bitterroot 1,237), nuts ~1,400 (pinyon 841–1,408, Gambel oak acorns 1,488); Simms has
/// no greens or berries, so greens are set lower (~500) and berries at ~1,000, between seeds and
/// roots (a judgment, not a measurement). A patch keeps its energy (more, smaller mouthfuls).
pub const BITE_KJ2: [i32; 4] = [140, 280, 390, 345];
/// `food2`: a kill is a deer's whole energy (Simms 1985 table 4: 42,900 kcal a deer or bighorn).
pub const CARCASS_KJ2: i32 = 180_000;
/// `hunt2`: how near (m) a herd notices a walker and someone standing still (a runner: 450 m);
/// ticks it can bolt before it tires, its pace when tired (m a tick; a walker makes 276-324), at most
/// this many ticks of tiredness, and a tick of it rests off every `TIRE_REST` calm ticks.
pub const NOTICE_WALK: i64 = 280;
pub const NOTICE_STILL: i64 = 180;
pub const TIRE_BURSTS: i32 = 3;
/// `hunt2`: a strike's chance (per mille) alone, and added for each other person within 150 m of
/// the herd (up to three).
pub const STRIKE_ALONE: i32 = 100;
pub const STRIKE_COMPANY: i32 = 120;
pub const TIRED_RUN: i64 = 300;
pub const TIRE_MAX: i32 = 12;
pub const TIRE_REST: u64 = 8;
/// `hunt2`: herds keep to their summer range on these days after the spring equinox (early May
/// to late October), and a herd regrows a head every this many days (game drifting in from the
/// land around: scaffolding, 12.41).
pub const SUMMER2: (i32, i32) = (45, 215);
pub const REGROW2_DAYS: u32 = 5;
/// `larder2`: stored food spoils this much a day (per mille), and a 4-minute tick of eating it
/// gives this much (kJ, nuts' gathered rate under `food2`).
pub const LARDER_SPOIL: i64 = 10;
pub const LARDER_BITE2: i32 = 390;
/// `hunters`: meat one person carries home from a kill (kJ; about 15 kg of venison).
pub const MEAT_LOAD: i32 = 60_000;
/// `wells`: a well fails when the groundwater falls below this (per mille; a spring's is 150–650).
pub const WELL_THR: i32 = 60;
/// `wells`: a hut's store (ml): what it holds at most, and at the start (a day's water for a
/// village of 25 or so); a water skin holds `SKIN_ML`.
pub const STORE_CAP: i32 = 300_000;
pub const STORE_START: i32 = 60_000;
pub const SKIN_ML: i32 = 10_000;
/// `larder`: days of half rations (5 MJ a person-day) stored at the spring equinox.
pub const LARDER_DAYS: i64 = 20;
/// Does village `k` have a well (else a store filled by carrying), for `Switches::wells`?
pub fn village_well(seed: u64, mode: u8, k: usize) -> bool { match mode { 1 => true, 2 => false, _ => hash(seed, k as u64, 0, 0x3e11) % 2 == 0 } }

/// `fire2`'s tables (computed once from the cited formulas): Cheney's moisture factor φM per
/// mille for dead fuel moisture 0..40 %, at winds up to 10 km/h and above; the length-to-breadth
/// ratio per mille for 0..100 km/h, capped at 8; McArthur's slope factor exp(0.069 θ) per mille
/// for grades 0, 50, .. 1000 per mille.
pub const PHI_M_LO: [i32; 41] = [1000, 898, 806, 723, 649, 583, 523, 470, 421, 378, 340, 305, 274, 239, 205, 171, 137, 103, 68, 34, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
pub const PHI_M_HI: [i32; 41] = [1000, 898, 806, 723, 649, 583, 523, 470, 421, 378, 340, 305, 273, 251, 228, 205, 182, 159, 137, 114, 91, 68, 45, 23, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
pub const LB_PM: [i32; 101] = [1000, 1001, 1005, 1013, 1024, 1038, 1057, 1079, 1106, 1136, 1171, 1210, 1253, 1301, 1353, 1410, 1471, 1536, 1607, 1682, 1761, 1846, 1935, 2029, 2128, 2231, 2340, 2453, 2572, 2695, 2823, 2957, 3095, 3239, 3388, 3542, 3701, 3865, 4034, 4209, 4389, 4574, 4764, 4960, 5161, 5367, 5579, 5796, 6019, 6246, 6480, 6719, 6963, 7213, 7468, 7729, 7995,
    8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000, 8000];
pub const SLOPE_PM: [i32; 21] = [1000, 1218, 1483, 1802, 2182, 2634, 3165, 3785, 4501, 5321, 6253, 7301, 8470, 9763, 11184, 12731, 14404, 16202, 18122, 20159, 22309];

pub fn face(seed: u64, salt: u64, i: u64) -> u32 { (hash(seed, i, 0, salt) as u32) | 1 }

/// Per mille from −1000 (midwinter) to 1000 (midsummer), a triangle wave (day 0 the spring equinox).
pub fn summer(doy: i32) -> i32 {
    let p = (doy - 91).rem_euclid(365);
    let d = p.min(365 - p);
    1000 - d * 2000 / 182
}

/// The sky at a time: the sun's height (sin, Q12) and bearing, the light level, the moon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sky { pub sun: i32, pub az: i32, pub level: i32, pub moon: i32 }
pub fn sky_at(t: u64, cloud: i32) -> Sky {
    let doy = ((t / DAY_S) % YEAR_D) as i64;
    let dec = 267 * sin((doy * 4096 / 365) as i32) / 4096;
    let h = ((t % DAY_S) as i64 - 43_200) * 4096 / DAY_S as i64;
    let sun = (sin(LAT) as i64 * sin(dec) as i64 / 4096 + cos(LAT) as i64 * cos(dec) as i64 / 4096 * cos(h as i32) as i64 / 4096) as i32;
    let az = (2048 + h as i32).clamp(400, 3696);
    let level = ((sun + 400) as i64 * 1000 / 4100).clamp(0, 1000) as i32 * (1000 - cloud / 2) / 1000;
    let ph = ((t / HOUR) % 709) as i64 * 4096 / 709;
    let hm = h - ph;
    let alt = (cos(LAT) as i64 * cos(hm as i32) as i64 / 4096).max(0);
    let full = (4096 - cos(ph as i32)) as i64 / 2;
    let moon = (alt * full / 4096) as i32 * (1000 - cloud) / 1000;
    Sky { sun, az, level, moon }
}

/// High ground near a point (a herd's summer range): the highest of a few seeded tries.
fn high_ground(tr: &Terrain, x: i32, y: i32, seed: u64, k: u64) -> (i32, i32) {
    let mut best = (x, y, i32::MIN);
    for j in 0..12u64 {
        let a = roll(seed, k, j, 0x4eb, 4096) as i32;
        let r = 6_000 + roll(seed, k, j, 0x4ec, 12_000) as i64;
        let (dx, dy) = fixed::along(a, r);
        let (nx, ny) = ((x as i64 + dx).clamp(PATCH as i64 * 3, (tr.w as i64 - 3) * PATCH as i64) as i32, (y as i64 + dy).clamp(PATCH as i64 * 3, (tr.h as i64 - 3) * PATCH as i64) as i32);
        let h = tr.ground(nx, ny);
        if h > best.2 && tr.water[tr.patch_of(nx, ny)] == 0 { best = (nx, ny, h); }
    }
    (best.0, best.1)
}
