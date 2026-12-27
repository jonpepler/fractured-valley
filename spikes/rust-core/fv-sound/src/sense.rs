//! Reading sound events off the world. [`Ears::sense`] is called once after
//! each tick with the [`Sim`] it watches. It only reads; its own memory
//! (last tick's water per brick, each piece's energy books, the vegetation
//! summaries) lives here, outside the world, so world hashes are the same
//! with sound on or off.
//!
//! Determinism: bricks are walked in slot order (the index keeps keys
//! sorted), pieces in their vector's order, and every number read is part
//! of the world's own deterministic state, so the events are identical on
//! any machine and thread count. The maps here are only ever *looked up*
//! during a walk, never iterated while emitting.

use crate::event::{isqrt, Event, Kind, AMBIENT};
use fv_core::cell::Cell;
use fv_core::sim::Sim;
use fv_core::substance::{self, Substance, CELL_MM, GRASS, LEAVES, MOSS};
use fv_core::world::{World, B, BRICK_CELLS};
use rustc_hash::FxHashMap;

// ---- tuning -----------------------------------------------------------------
// Constants marked [guess] were chosen to land near a published anchor but
// are not measured values, and the papers named weren't checked. Integer only.

/// Fire: acoustic power per flame energy held, pW per µJ. The thermoacoustic
/// efficiency of open turbulent flames is 10⁻⁷–10⁻⁵ of the heat release
/// [Strahle 1978]; a cell's `flame` store turns over in about a tick, so
/// power ≈ flame µJ × 20 /s × η. η = 3·10⁻⁷ [guess within the published
/// range] gives pW = µJ × 20 × 0.3 → ×6.
const FIRE_ROAR_PW_PER_UJ: i64 = 6;
/// Crackle: chance a lit cell pops this tick, in parts of 2³². 0.004 per
/// lit cell per tick ≈ a few pops a second from a small fire [guess;
/// campfires pop 1–10 times a second].
const CRACKLE_P_Q32: u64 = (0.004 * 4294967296.0) as u64;
/// Crackle: acoustic energy of one pop, pJ. 30 µJ ≈ a sharp snap heard
/// clearly metres away [guess].
const CRACKLE_PJ: i64 = 30_000_000;
/// Wind at the ear ([`Kind::WindOpen`]): intensity pW/m² = u³ / this, with
/// u in cm/s. 5 m/s → 40 dB of low rumble [guess; wind pseudo-noise rises
/// steeply with speed, Strasberg 1988].
const WIND_OPEN_DIV: i64 = 12_500;
/// Wind through vegetation: pW = veg g × (u cm/s)³ / this, per brick.
/// Calibrated so one exposed grassy brick at 5 m/s radiates ~5·10⁴ pW
/// (≈30 dB at 2 m); a 10×10 m meadow then sits in the 40s dB [guess;
/// trend after Fégeant 1999].
const WIND_VEG_DIV_GRASS: i64 = 800_000;
const WIND_VEG_DIV_LEAVES: i64 = 300_000;
const WIND_VEG_DIV_MOSS: i64 = 2_000_000;
/// Water arriving: pW per µg that arrived this tick. Moderate rain on one
/// brick (~4·10⁴ µg/tick) then radiates ~1.6·10⁵ pW ≈ 35 dB at 2 m [guess].
const WATER_PW_PER_UG: i64 = 4;
/// Boiling: pW per µg of water at or past the boil in the brick. A litre
/// (10⁹ µg) at a rolling boil → 10⁹ pW ≈ 60 dB at 1 m [guess].
const BOIL_PW_PER_UG: i64 = 1;
/// Boiling starts to sound from here (simmer), mK.
const BOIL_FROM_MK: i64 = 368_150; // 95 °C
/// One bubble's acoustic energy, pJ [guess], and its chance per boiling
/// cell per tick in parts of 2³².
const BUBBLE_PJ: i64 = 2_000_000;
const BUBBLE_P_Q32: u64 = (0.02 * 4294967296.0) as u64;
/// Impact: parts per million of the kinetic energy a piece lost this tick
/// that leave as sound, by the harder party. Akay's review puts impact
/// acoustic efficiency at 10⁻⁵–10⁻³ [Akay 1978]; these sit inside that.
fn impact_eff_ppm(material: u8) -> i64 {
    use fv_core::substance as s;
    match material {
        s::STONE | s::BRICK | s::ORE | s::MORTAR => 1000,
        s::IRON => 2000,
        s::WOOD | s::KINDLING => 300,
        s::SOIL => 30,
        _ => 10, // grass, leaves, moss: nearly silent
    }
}
/// A piece must lose at least this much, µJ, in a tick to knock (keeps the
/// constant rub of rest out) [guess].
const IMPACT_MIN_UJ: i64 = 20_000;
/// ... and at least one part in this many of the energy it had: the
/// physics' own rounding takes some 0.06 % a tick in free fall, which
/// knocked, faintly, a tick or two before the landing did.
const IMPACT_SHARE: i64 = 64;
/// Breaking loose: pJ of sound per 400 µg of what came loose [guess:
/// ~2.5·10⁷ pJ, a clear crack, when 10 kg lets go].
const BREAK_DIV: i64 = 400;
/// An awake brick's full 64 KB cell scan (vegetation, water, boiling, what
/// burns) runs every this many ticks, staggered by slot: fire's roar and
/// crackle still follow every tick through the cheap flames probe, while
/// the slow movers lag at most 0.4 s. Keeps a spreading fire's thousands of
/// awake bricks inside the event budget [cheap, plausible].
const FULL_EVERY: u64 = 8;
/// A brick never seen (world start, or newly resident) is learned within
/// this many ticks even while asleep, so standing grass finds its voice
/// within ~6 s of appearing without a first-tick scan of the whole world.
const UNKNOWN_EVERY: u64 = 128;
/// Wind through vegetation is voiced per tile of 4×4×4 bricks (3.2 m): a
/// grassy valley is thousands of bricks but only hundreds of tiles.
const TILE: i32 = 4;
/// What one brick holds that sounds, as last scanned.
#[derive(Copy, Clone, Default)]
struct BrickSound {
    /// Vegetation solid mass, µg, by kind.
    grass_ug: i64,
    leaf_ug: i64,
    moss_ug: i64,
    /// Vegetation cells with open air above them (within the brick; the top
    /// layer counts as open): a cheap stand-in for exposure to the wind.
    exposed: u16,
    /// Vegetation cells in all.
    veg_cells: u16,
    /// Their places in the world, summed (cells).
    veg_at: [i64; 3],
}

/// What the ears remember of one brick slot. Slots are cheap to index
/// (50 000 map lookups a tick blew the valley's budget); the key says when
/// a repool put another brick in the slot, so a stale summary is never used.
#[derive(Clone)]
struct SlotState {
    key: [i32; 3],
    valid: bool,
    veg: BrickSound,
    water_ug: i64,
    /// Solid matter, µg: when it grows, the water came with it.
    solid_ug: i64,
    /// What burns here (substance id), and the boiling water, as last scanned.
    fuel: u8,
    boil_ug: i64,
    boil_cells: u32,
    /// Water arriving here, as the last scan found it: the patter's power
    /// (the scan's influx averaged over its window) and the surface struck.
    water_pw: i64,
    surface: u8,
    /// Where the brick's water lies open, on average.
    wet_at: [i32; 3],
}

impl Default for SlotState {
    fn default() -> SlotState { SlotState { key: [i32::MIN; 3], valid: false, veg: BrickSound::default(), water_ug: 0, solid_ug: 0, fuel: 0, boil_ug: 0, boil_cells: 0, water_pw: 0, surface: 0, wet_at: [0; 3] } }
}

/// A 3.2 m tile's summed vegetation (see [`TILE`]). In a BTreeMap so the
/// emission walk is ordered, hence deterministic.
#[derive(Copy, Clone, Default)]
struct Tile {
    grass_ug: i64,
    leaf_ug: i64,
    moss_ug: i64,
    exposed: i64,
    veg_cells: i64,
    veg_at: [i64; 3],
}

fn tile_of(key: [i32; 3]) -> [i32; 3] { key.map(|v| v.div_euclid(TILE)) }

/// The sound sampler's own state. Create one per listener-independent
/// watcher (the events are the world's, not a listener's).
pub struct Ears {
    slots: Vec<SlotState>,
    tiles: std::collections::BTreeMap<[i32; 3], Tile>,
    /// Per piece id: (gravity_work, kinetic) at the end of the last tick.
    pieces: FxHashMap<u64, (i64, i64)>,
    /// Piece ids seen last tick (sorted; to tell new pieces).
    seen: Vec<u64>,
    started: bool,
}

impl Default for Ears {
    fn default() -> Ears { Ears::new() }
}

impl Ears {
    pub fn new() -> Ears {
        Ears { slots: Vec::new(), tiles: Default::default(), pieces: FxHashMap::default(), seen: Vec::new(), started: false }
    }

    /// Ask the sim to record each cell's flame heat release (`Sim::flames`,
    /// a probe the engine keeps outside its state: hashes and checkpoints
    /// are untouched, and nothing the tick computes reads it). Without it
    /// the fire's roar has nothing to follow — `cell.flame` is spent within
    /// the tick and reads 0 between ticks. Call once before the first tick
    /// (and again after loading a checkpoint). Left off with a
    /// `tick_all_hook` (the whole-tick GPU path), which refuses the probe.
    pub fn listen(sim: &mut Sim) {
        if sim.tick_all_hook.is_none() && sim.flames.is_none() { sim.flames = Some(Vec::new()) }
        if sim.bodies.broken.is_none() { sim.bodies.broken = Some(Vec::new()) }
    }

    /// Take the probes off again (their memory back).
    pub fn unlisten(sim: &mut Sim) {
        sim.flames = None;
        sim.bodies.broken = None;
    }

    /// Read this tick's sound events off the world. Call once after each
    /// [`Sim::step`]. The first call only takes stock (no events): sound
    /// starts with the next change, not with everything that already stood.
    pub fn sense(&mut self, sim: &Sim) -> Vec<Event> {
        let w = &sim.world;
        let subs: &[Substance] = &w.subs;
        // Each cell's flame heat release last tick, µJ (see [`Ears::listen`]).
        let flames: &[i64] = sim.flames.as_deref().unwrap_or(&[]);
        let first = !self.started;
        self.started = true;
        let mut ev: Vec<Event> = Vec::new();

        // ---- wind --------------------------------------------------------
        // This tick's wind at the box's sides, gusts included (the flow's
        // own number; it eases and gusts deterministically).
        let wind = sim.flow.wind;
        let u_mm = isqrt(wind[0] * wind[0] + wind[1] * wind[1]);
        let u_cm = u_mm / 10;
        if !first && u_cm >= 30 {
            // The rumble of moving air at the listener's own ears: ambient.
            let i = u_cm * u_cm * u_cm / WIND_OPEN_DIV;
            if i > 0 { ev.push(Event { kind: Kind::WindOpen, material: 0, material2: 0, at: AMBIENT, strength: i, seed: 0 }) }
        }

        // ---- bricks ------------------------------------------------------
        // Two tiers, so a spreading fire's thousands of awake bricks stay
        // inside the budget: every awake brick's flames are read every tick
        // (8 KB, the roar and crackle must follow the fire tick for tick),
        // while the full 64 KB cell scan (vegetation, water, boiling, what
        // burns) is staggered over FULL_EVERY ticks by slot.
        let nb = w.bricks();
        if self.slots.len() != nb {
            self.slots = vec![SlotState::default(); nb];
            self.tiles.clear();
        }
        for b in 0..nb {
            let key = w.index.keys[b];
            // Asleep either way (the levels' skip, or the sleep system): the
            // brick's cells are exactly last tick's, so nothing new sounds.
            let asleep = (w.any_skip && b < w.skip.len() && w.skip[b]) || (w.sleep.enabled && !w.sleep.is_awake(b));
            let known = self.slots[b].valid && self.slots[b].key == key;
            let turn = (b as u64).wrapping_add(w.tick);
            let full = if asleep { !known && turn % UNKNOWN_EVERY == 0 } else { !known || turn % FULL_EVERY == 0 };

            // Tier 1: the fire, every awake brick, every tick.
            if !asleep && !first {
                let slot = &self.slots[b];
                if let Some(f) = flames.get(b * BRICK_CELLS..(b + 1) * BRICK_CELLS) {
                    let flame_uj: i64 = f.iter().sum();
                    if flame_uj > 0 {
                        // Where the flames are, not the brick's middle: that
                        // is often in the ground, which would muffle them.
                        let origin = w.brick_origin(b);
                        let flaming = f.iter().filter(|v| **v > 0).count() as u64;
                        let mut sum = [0i64; 3];
                        for (l, _) in f.iter().enumerate().filter(|(_, v)| **v > 0) { let p = place(origin, l); for a in 0..3 { sum[a] += p[a] as i64 } }
                        let centre = sum.map(|s| (s / flaming as i64) as i32);
                        let fuel = if known { slot.fuel } else { 0 };
                        ev.push(Event { kind: Kind::FireRoar, material: fuel, material2: 0, at: centre, strength: flame_uj * FIRE_ROAR_PW_PER_UJ, seed: 0 });
                        // ... and crackles: each flaming cell may pop, by the
                        // world's own seeded chance (the same on every machine).
                        let h = fv_core::rng::hash(w.seed, w.tick, key_hash(key), 0x50_4f_50);
                        if (h >> 32) < flaming.saturating_mul(CRACKLE_P_Q32).min(u32::MAX as u64) {
                            let e = CRACKLE_PJ / 2 + (CRACKLE_PJ * ((h & 0xff) as i64)) / 170; // ×0.5–2
                            // One of the flaming cells, by the same draw.
                            let l = f.iter().enumerate().filter(|(_, v)| **v > 0).nth(((h >> 8) % flaming) as usize).map_or(0, |v| v.0);
                            ev.push(Event { kind: Kind::FireCrackle, material: fuel, material2: 0, at: place(origin, l), strength: e, seed: h });
                        }
                    }
                }
                // Water arriving patters while it keeps arriving: the rate
                // is the last scan's influx averaged over its window.
                if known && slot.water_pw > 0 {
                    ev.push(Event { kind: Kind::Water, material: slot.surface, material2: 0, at: slot.wet_at, strength: slot.water_pw, seed: 0 });
                }
                // Boiling water simmers, and sometimes a bubble sings (the
                // amount is the last full scan's, at most 0.4 s old).
                if known && slot.boil_ug > 0 {
                    ev.push(Event { kind: Kind::Boil, material: 0, material2: 0, at: slot.wet_at, strength: slot.boil_ug * BOIL_PW_PER_UG, seed: 0 });
                    let h = fv_core::rng::hash(w.seed, w.tick, key_hash(key), 0x42_55_42);
                    if (h >> 32) < (slot.boil_cells as u64).saturating_mul(BUBBLE_P_Q32).min(u32::MAX as u64) {
                        ev.push(Event { kind: Kind::Bubble, material: 0, material2: 0, at: slot.wet_at, strength: BUBBLE_PJ, seed: h });
                    }
                }
            }

            if !full { continue }

            // Tier 2: the full scan, this slot's turn.
            let (o0, o1, o2) = w.brick_origin(b);
            let cells = &w.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS];
            let brick_flames = flames.get(b * BRICK_CELLS..(b + 1) * BRICK_CELLS);
            let scanned = scan(cells, brick_flames, subs, [o0, o1, o2], w);

            // Water that arrived since the last scan becomes the patter
            // rate the ticks until the next scan will voice: the influx
            // averaged over the window it covered (a sleeping brick cannot
            // change, and a slot whose brick changed has no before).
            // Water that came inside new solid matter (a wet log landing or
            // put there) didn't fall as water: it makes no patter.
            let water_pw = if known && scanned.wet_surface && scanned.solid_ug <= self.slots[b].solid_ug {
                (scanned.water_ug - self.slots[b].water_ug).max(0) * WATER_PW_PER_UG / FULL_EVERY as i64
            } else { 0 };

            // The tile's vegetation follows the slot's.
            let old = &self.slots[b];
            if old.valid && old.veg.veg_cells > 0 { tile_sub(&mut self.tiles, tile_of(old.key), &old.veg) }
            if scanned.veg.veg_cells > 0 { tile_add(&mut self.tiles, tile_of(key), &scanned.veg) }
            self.slots[b] = SlotState { key, valid: true, veg: scanned.veg, water_ug: scanned.water_ug, solid_ug: scanned.solid_ug, fuel: scanned.fuel, boil_ug: scanned.boil_ug, boil_cells: scanned.boil_cells, water_pw, surface: scanned.surface, wet_at: scanned.wet_at };
        }

        // ---- wind through the vegetation, per 3.2 m tile ------------------
        if !first && u_cm >= 30 {
            for t in self.tiles.values() {
                if t.veg_cells <= 0 { continue }
                let centre = t.veg_at.map(|s| (s / t.veg_cells) as i32);
                emit_veg(&mut ev, u_cm, t, centre);
            }
        }

        // ---- falling pieces ---------------------------------------------
        // The engine books each piece's gravity work and kinetic energy in
        // µJ. What a piece dissipated this tick is (Δgravity work − Δkinetic):
        // ~0 in free fall, large when it hits (the engine heats its cells by
        // exactly this), so the knock's loudness is the collision's own
        // energy. A new piece id is something breaking loose.
        let mut now: Vec<u64> = Vec::with_capacity(sim.bodies.pieces.len());
        for p in &sim.bodies.pieces {
            now.push(p.id);
            let at = piece_cell(sim, p);
            let (pgw, pke) = match self.pieces.get(&p.id) {
                Some(&v) => v,
                None => {
                    // New this tick: it broke loose, if a bond broke beside
                    // it (a block put in the air just starts to fall).
                    if !first && broke_loose(sim, p, at) {
                        let mass_ug: i64 = p.cells.iter().map(|(_, c)| c.solid_mass().0 + c.water.0).sum();
                        let e = mass_ug / BREAK_DIV;
                        if e > 0 {
                            let m = p.cells.first().map_or(0, |(_, c)| c.substance);
                            ev.push(Event { kind: Kind::Break, material: m, material2: 0, at, strength: e, seed: fv_core::rng::hash(w.seed, w.tick, p.id, 0x4252) });
                        }
                    }
                    (p.gravity_work, p.kinetic)
                }
            };
            let diss = (p.gravity_work - pgw) - (p.kinetic - pke);
            if !first && diss >= IMPACT_MIN_UJ && diss.saturating_mul(IMPACT_SHARE) >= pke + (p.gravity_work - pgw) {
                // Only on contact: the engine also books some dissipation in
                // mid-air (tens of mJ in a fast fall — review), so a knock
                // needs grid solid within 60 cm under the piece's centre.
                // (A piece landing on another still-falling piece is missed:
                // a known gap, quiet and rare.)
                let hit = ground_under(w, subs, at);
                if hit != 0 {
                    let own = p.cells.first().map_or(0, |(_, c)| c.substance);
                    let eff = impact_eff_ppm(hit).max(impact_eff_ppm(own));
                    let strength = diss.saturating_mul(eff); // µJ × ppm = pJ
                    ev.push(Event { kind: Kind::Impact, material: hit, material2: own, at, strength, seed: fv_core::rng::hash(w.seed, w.tick, p.id, 0x494d50) });
                }
            }
            self.pieces.insert(p.id, (p.gravity_work, p.kinetic));
        }
        // Forget pieces that are gone (their last energy went into the grid
        // as heat on the tick they slept, which the diff above heard).
        now.sort_unstable();
        for id in core::mem::take(&mut self.seen) { if now.binary_search(&id).is_err() { self.pieces.remove(&id); } }
        self.seen = now;

        ev
    }

}

/// Cell `l` of the brick at `origin`, in the world.
fn place(origin: (usize, usize, usize), l: usize) -> [i32; 3] {
    [(origin.0 + l % B) as i32, (origin.1 + l / B % B) as i32, (origin.2 + l / (B * B)) as i32]
}

/// Whether a bond broke in the last tick within reach of the new piece `p`
/// (its middle at `at`): in the box of its cells, or two cells round it.
fn broke_loose(sim: &Sim, p: &fv_core::bodies::Piece, at: [i32; 3]) -> bool {
    let Some(broken) = sim.bodies.broken.as_deref() else { return false };
    let last = sim.world.tick.wrapping_sub(1);
    if !broken.iter().any(|(t, _)| *t == last) { return false }
    // (Its cells' offsets, as wide as they reach: the piece may have turned.)
    let reach = (0..3).map(|a| { let v = p.cells.iter().map(|(o, _)| o[a]); v.clone().max().unwrap_or(0) - v.min().unwrap_or(0) }).max().unwrap_or(0) + 2;
    broken.iter().any(|(t, c)| *t == last && (0..3).all(|a| (c[a] as i32 - at[a]).abs() <= reach))
}

fn tile_add(tiles: &mut std::collections::BTreeMap<[i32; 3], Tile>, tk: [i32; 3], v: &BrickSound) {
    let t = tiles.entry(tk).or_default();
    t.grass_ug += v.grass_ug;
    t.leaf_ug += v.leaf_ug;
    t.moss_ug += v.moss_ug;
    t.exposed += v.exposed as i64;
    t.veg_cells += v.veg_cells as i64;
    for a in 0..3 { t.veg_at[a] += v.veg_at[a] }
}

fn tile_sub(tiles: &mut std::collections::BTreeMap<[i32; 3], Tile>, tk: [i32; 3], v: &BrickSound) {
    if let Some(t) = tiles.get_mut(&tk) {
        t.grass_ug -= v.grass_ug;
        t.leaf_ug -= v.leaf_ug;
        t.moss_ug -= v.moss_ug;
        t.exposed -= v.exposed as i64;
        t.veg_cells -= v.veg_cells as i64;
        for a in 0..3 { t.veg_at[a] -= v.veg_at[a] }
        if t.veg_cells <= 0 { tiles.remove(&tk); }
    }
}

fn emit_veg(ev: &mut Vec<Event>, u_cm: i64, v: &Tile, centre: [i32; 3]) {
    // Sheltered vegetation (little open air above it) moves less [guess].
    let shelter_q8 = (64 + 192 * v.exposed / v.veg_cells.max(1)).min(256);
    let u3 = (u_cm * u_cm * u_cm) as i128;
    for (sub, ug, div) in [(GRASS, v.grass_ug, WIND_VEG_DIV_GRASS), (LEAVES, v.leaf_ug, WIND_VEG_DIV_LEAVES), (MOSS, v.moss_ug, WIND_VEG_DIV_MOSS)] {
        if ug <= 0 { continue }
        // pW = g × (cm/s)³ / div, sheltered down; in i128 (g × u³ can
        // pass i64 for a full brick in a storm).
        let p = (ug as i128 * u3 / (div as i128 * 1_000_000) * shelter_q8 as i128 / 256) as i64;
        if p > 0 { ev.push(Event { kind: Kind::WindVeg, material: sub, material2: 0, at: centre, strength: p, seed: 0 }) }
    }
}

struct Scanned {
    veg: BrickSound,
    water_ug: i64,
    solid_ug: i64,
    wet_at: [i32; 3],
    /// Any water lying on something (so arriving water patters, rather than
    /// soaking silently sideways).
    wet_surface: bool,
    surface: u8,
    flame_uj: i64,
    lit: u32,
    fuel: u8,
    boil_ug: i64,
    boil_cells: u32,
}

fn scan(cells: &[Cell], flames: Option<&[i64]>, subs: &[Substance], origin: [usize; 3], w: &World) -> Scanned {
    let mut s = Scanned { veg: BrickSound::default(), water_ug: 0, solid_ug: 0, wet_at: [0; 3], wet_surface: false, surface: 0, flame_uj: 0, lit: 0, fuel: 0, boil_ug: 0, boil_cells: 0 };
    if let Some(f) = flames { s.flame_uj = f.iter().sum() }
    let any_fire = s.flame_uj > 0 || cells.iter().any(|c| c.lit);
    let from = (origin[0], origin[1], origin[2]);
    let (mut wet, mut wet_sum) = (0i64, [0i64; 3]);
    for (l, c) in cells.iter().enumerate() {
        s.solid_ug += c.solid_mass().0;
        if c.lit { s.lit += 1; if s.fuel == 0 { s.fuel = c.substance } }
        if c.water.0 > 0 {
            s.water_ug += c.water.0;
            // (Its surface: damp deep in the ground isn't where it lands.)
            if open_above(cells, l) {
                wet += 1;
                let p = place(from, l);
                for a in 0..3 { wet_sum[a] += p[a] as i64 }
            }
            if !s.wet_surface {
                // On a solid of its own, or on the cell below's.
                if c.has_solid() && c.substance != substance::NONE { s.wet_surface = true; s.surface = c.substance }
                else {
                    let (x, y, z) = (origin[0] + l % B, origin[1] + l / B % B, origin[2] + l / (B * B));
                    if z == 0 { s.wet_surface = true; s.surface = substance::SOIL }
                    else if let Some(i) = w.try_idx(x, y, z - 1) { let u = &w.cells[i]; if u.has_solid() { s.wet_surface = true; s.surface = u.substance } }
                }
            }
            // Boiling is only looked for near fire: the division per cell is
            // not worth paying on every quiet puddle [cheap, plausible].
            if any_fire {
                let t = c.temperature(subs).0;
                if t >= BOIL_FROM_MK { s.boil_ug += c.water.0; s.boil_cells += 1 }
            }
        }
        match c.substance {
            GRASS => { s.veg.grass_ug += c.solid_mass().0; veg_cell(&mut s.veg, cells, from, l) }
            LEAVES => { s.veg.leaf_ug += c.solid_mass().0; veg_cell(&mut s.veg, cells, from, l) }
            MOSS => { s.veg.moss_ug += c.solid_mass().0; veg_cell(&mut s.veg, cells, from, l) }
            _ => {}
        }
    }
    if wet > 0 { s.wet_at = wet_sum.map(|v| (v / wet) as i32) }
    s
}

fn veg_cell(v: &mut BrickSound, cells: &[Cell], from: (usize, usize, usize), l: usize) {
    let p = place(from, l);
    for a in 0..3 { v.veg_at[a] += p[a] as i64 }
    v.veg_cells += 1;
    if open_above(cells, l) { v.exposed += 1 }
}

/// Nothing solid over cell `l` in its brick (the top layer counts as open).
fn open_above(cells: &[Cell], l: usize) -> bool { cells.get(l + B * B).is_none_or(|c| !c.has_solid()) }

fn key_hash(k: [i32; 3]) -> u64 {
    (k[0] as u32 as u64) | (k[1] as u32 as u64) << 21 | (k[2] as u32 as u64) << 42
}

/// The cell a piece's centre is in. The engine's own deterministic floats
/// (`enhanced-determinism`, the vendored maths) name the place; every
/// loudness stays in the piece's integer µJ books.
fn piece_cell(sim: &Sim, p: &fv_core::bodies::Piece) -> [i32; 3] {
    let b = &sim.bodies.physics.bodies[p.handle];
    let t = b.translation();
    let c = fv_core::bodies::Bodies::cell_of([t.x, t.y, t.z]);
    [c[0] as i32, c[1] as i32, c[2] as i32]
}

/// What a piece at `at` would strike: the first solid in the few cells
/// under it (soil, rock, wood...), else its own air.
fn ground_under(w: &World, _subs: &[Substance], at: [i32; 3]) -> u8 {
    for dz in 0..(600 / CELL_MM) as i32 {
        let z = at[2] - dz;
        if z < 0 { return substance::SOIL }
        if !w.inside(at[0] as i64, at[1] as i64, z as i64) { continue }
        if let Some(i) = w.try_idx(at[0] as usize, at[1] as usize, z as usize) {
            let c = &w.cells[i];
            if c.has_solid() && c.substance != substance::NONE { return c.substance }
        }
    }
    0
}
