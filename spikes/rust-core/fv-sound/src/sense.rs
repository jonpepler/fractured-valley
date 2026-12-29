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

use crate::event::{isqrt, Event, How, Kind};
use crate::fire;
use crate::wind;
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
/// Open water this deep, µg in a cell (3 mm), is a pond to a raindrop.
const POND_UG: i64 = 30_000_000;
/// Boiling: pW per µg of water at or past the boil in the brick. A litre
/// (10⁹ µg) at a rolling boil → 10⁹ pW ≈ 60 dB at 1 m [guess].
const BOIL_PW_PER_UG: i64 = 1;
/// Boiling starts to sound from here (simmer), mK.
const BOIL_FROM_MK: i64 = 368_150; // 95 °C
/// Wood gives off steam from here, mK (the engine boils its water there).
const HOT_MK: i64 = 373_150;
/// One bubble's acoustic energy, pJ [guess], and its chance per boiling
/// cell per tick in parts of 2³².
const BUBBLE_PJ: i64 = 2_000_000;
const BUBBLE_P_Q32: u64 = (0.02 * 4294967296.0) as u64;
/// Breaking loose: pJ of sound per 400 µg of what came loose [guess:
/// ~2.5·10⁷ pJ, a clear crack, when 10 kg lets go].
const BREAK_DIV: i64 = 400;
/// An awake brick's full 64 KB cell scan (vegetation, water, boiling, what
/// burns) runs every this many ticks, staggered by slot: fire's roar and
/// crackle still follow every tick through the cheap flames probe, while
/// the slow movers lag at most 0.6 s. Keeps a spreading fire's thousands of
/// awake bricks inside the event budget [cheap, plausible].
const FULL_EVERY: u64 = 12;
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
    /// One of the exposed ones, where the air is read, and its speed there
    /// without gusts, mm/s.
    air_cell: u16,
    air: i64,
    /// How much of the open wind blows there ([`wind::open_share`]).
    share: i64,
}

/// What the ears remember of one brick slot. Slots are cheap to index
/// (50 000 map lookups a tick blew the valley's budget); the key says when
/// a repool put another brick in the slot, so a stale summary is never used.
#[derive(Clone)]
struct SlotState {
    /// Hot closed wood here (cell in the brick, wood left, water left, µg),
    /// as of last tick: what has gone since is gas, looking for a way out.
    hot: Vec<(u16, i64, i64)>,
    /// Its flame last tick, µJ.
    flame_uj: i64,
    key: [i32; 3],
    valid: bool,
    veg: BrickSound,
    /// Water poured here since the last scan, µg.
    poured: i64,
    /// What burns here (substance id), and the boiling water, as last scanned.
    fuel: u8,
    boil_ug: i64,
    boil_cells: u32,
    /// Rain falling here, as the last scan found it: µg a tick (what was
    /// poured, averaged over the scan's window) and the surface struck.
    water_in: i64,
    surface: u8,
    /// Where the brick's water lies open, on average.
    wet_at: [i32; 3],
}

impl Default for SlotState {
    fn default() -> SlotState { SlotState { hot: Vec::new(), flame_uj: 0, key: [i32::MIN; 3], valid: false, veg: BrickSound::default(), poured: 0, fuel: 0, boil_ug: 0, boil_cells: 0, water_in: 0, surface: 0, wet_at: [0; 3] } }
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
    /// Air speeds (mm/s) summed over the exposed cells.
    air: i64,
}

fn tile_of(key: [i32; 3]) -> [i32; 3] { key.map(|v| v.div_euclid(TILE)) }

/// The sound sampler's own state. Create one per listener-independent
/// watcher (the events are the world's, not a listener's).
pub struct Ears {
    slots: Vec<SlotState>,
    tiles: std::collections::BTreeMap<[i32; 3], Tile>,
    /// Per piece id: how it moved last tick, and how it rings.
    pieces: FxHashMap<u64, crate::landing::Flight>,
    /// Piece ids seen last tick (sorted; to tell new pieces).
    seen: Vec<u64>,
    started: bool,
    gusts: wind::Gusts,
    /// Each tile's air as heard, mm/s × 32: eased over a second or so, as
    /// the flow takes a moment to follow a gust that jumped at its sides.
    airs: std::collections::BTreeMap<[i32; 3], i64>,
    /// Where the listener's ears are, for the wind in them.
    pub head: Option<[i32; 3]>,
}

impl Default for Ears {
    fn default() -> Ears { Ears::new() }
}

impl Ears {
    pub fn new() -> Ears {
        Ears { slots: Vec::new(), tiles: Default::default(), pieces: FxHashMap::default(), seen: Vec::new(), started: false, gusts: Default::default(), airs: Default::default(), head: None }
    }

    /// Ask the sim to record each cell's flame heat release (`Sim::flames`,
    /// a probe the engine keeps outside its state: hashes and checkpoints
    /// are untouched, and nothing the tick computes reads it). Without it
    /// the fire's roar has nothing to follow — `cell.flame` is spent within
    /// the tick and reads 0 between ticks. The rain (`Sim::poured`) and the
    /// bonds that broke are asked for the same way. Call once before the first tick
    /// (and again after loading a checkpoint). Left off with a
    /// `tick_all_hook` (the whole-tick GPU path), which refuses the probe.
    pub fn listen(sim: &mut Sim) {
        if sim.tick_all_hook.is_none() && sim.flames.is_none() { sim.flames = Some(Vec::new()) }
        if sim.poured.is_none() { sim.poured = Some(Vec::new()) }
        if sim.bodies.broken.is_none() { sim.bodies.broken = Some(Vec::new()) }
    }

    /// Take the probes off again (their memory back).
    pub fn unlisten(sim: &mut Sim) {
        sim.flames = None;
        sim.poured = None;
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
        self.gusts.tick(&sim.flow);
        let blowing = sim.flow.wind_base() != [0, 0];
        if !first {
            // The rumble at the listener's own ears: the air where they are,
            // or (nobody named) the box's.
            let u = match self.head {
                Some(at) if w.inside(at[0] as i64, at[1] as i64, at[2] as i64) => wind::air_at(sim, at.map(|v| v as i64), wind::open_share(sim, at.map(|v| v as i64))) * self.gusts.here(&sim.flow, w, at) / 1000,
                _ => isqrt(sim.flow.wind[0] * sim.flow.wind[0] + sim.flow.wind[1] * sim.flow.wind[1]),
            };
            ev.extend(wind::rumble(u));
        }

        // ---- bricks ------------------------------------------------------
        // Two tiers, so a spreading fire's thousands of awake bricks stay
        // inside the budget: every awake brick's flames are read every tick
        // (8 KB, the roar and crackle must follow the fire tick for tick),
        // while the full 64 KB cell scan (vegetation, water, boiling, what
        // burns) is staggered over FULL_EVERY ticks by slot.
        let nb = w.bricks();
        let mut burning: Vec<Burning> = Vec::new();
        if self.slots.len() != nb {
            self.slots = vec![SlotState::default(); nb];
            self.tiles.clear();
            self.airs.clear();
        }
        // The rain, where it fell (see [`Ears::listen`]).
        for (at, ug) in sim.poured.iter().flatten() {
            if let Some(slot) = w.try_idx(at[0], at[1], at[2]).and_then(|i| self.slots.get_mut(i / BRICK_CELLS)) { slot.poured += ug }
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
                        // Its share of the whole fire's sound is worked out
                        // once every burning brick is known, below.
                        let mut seen_from_above = 0u64;
                        for (l, v) in f.iter().enumerate() { if *v > 0 { seen_from_above |= 1 << (l % 64) } }
                        burning.push(Burning { key, ev: ev.len(), uj: flame_uj, was_uj: if known { slot.flame_uj } else { flame_uj }, columns: seen_from_above });
                        let fuel = if known { slot.fuel } else { 0 };
                        ev.push(Event::new(Kind::FireRoar, fuel, centre, flame_uj * FIRE_ROAR_PW_PER_UJ, 0));
                    }
                    self.slots[b].flame_uj = flame_uj;
                }
                // Hot wood gives off gas and steam; what cannot seep out
                // bursts out.
                if known && !self.slots[b].hot.is_empty() {
                    let origin = w.brick_origin(b);
                    for (l, wood, water) in self.slots[b].hot.iter_mut() {
                        let c = &w.cells[b * BRICK_CELLS + *l as usize];
                        let l = *l as usize;
                        let at = place(origin, l);
                        // (More of either: another cell came to rest here.)
                        let (gas, steam) = ((*wood - c.solid[0].0).max(0), (*water - c.water.0).max(0));
                        if fire::closed_wood(c) && c.solid[0].0 <= *wood {
                            fire::pops(c, subs, gas, steam, w.seed, w.tick, key_hash(at), |p| {
                                let mut e = Event::new(Kind::FireCrackle, c.substance, at, p.energy(), fv_core::rng::hash(w.seed, w.tick, key_hash(at), p.um as u64));
                                e.how = How::Pop(p);
                                ev.push(e);
                            });
                        }
                        (*wood, *water) = (c.solid[0].0, c.water.0);
                    }
                }
                let slot = &self.slots[b];
                // Rain patters while it keeps falling: the rate is what fell
                // in the last scan's window, averaged over it.
                if known && slot.water_in > 0 {
                    ev.extend(crate::drops::patter(slot.surface, slot.water_in, slot.wet_at));
                }
                // Boiling water simmers, and sometimes a bubble sings (the
                // amount is the last full scan's, at most 0.6 s old).
                if known && slot.boil_ug > 0 {
                    ev.push(Event::new(Kind::Boil, 0, slot.wet_at, slot.boil_ug * BOIL_PW_PER_UG, 0));
                    let h = fv_core::rng::hash(w.seed, w.tick, key_hash(key), 0x42_55_42);
                    if (h >> 32) < (slot.boil_cells as u64).saturating_mul(BUBBLE_P_Q32).min(u32::MAX as u64) {
                        ev.push(Event::new(Kind::Bubble, 0, slot.wet_at, BUBBLE_PJ, h));
                    }
                }
            }

            // The air through what grows here, whether or not it sleeps.
            if known && !full && blowing && turn % FULL_EVERY == 0 && self.slots[b].veg.exposed > 0 {
                let mut veg = self.slots[b].veg;
                veg.air = wind::air_at(sim, cell_in(w, b, veg.air_cell), veg.share);
                tile_sub(&mut self.tiles, tile_of(key), &self.slots[b].veg);
                tile_add(&mut self.tiles, tile_of(key), &veg);
                self.slots[b].veg = veg;
            }

            if !full { continue }

            // Tier 2: the full scan, this slot's turn.
            let (o0, o1, o2) = w.brick_origin(b);
            let cells = &w.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS];
            let brick_flames = flames.get(b * BRICK_CELLS..(b + 1) * BRICK_CELLS);
            let mut scanned = scan(cells, brick_flames, subs, [o0, o1, o2], w);

            if blowing && scanned.veg.exposed > 0 {
                let at = cell_in(w, b, scanned.veg.air_cell);
                scanned.veg.share = wind::open_share(sim, at);
                scanned.veg.air = wind::air_at(sim, at, scanned.veg.share);
            }

            // Water poured since the last scan becomes the patter rate the
            // ticks until the next scan will voice, averaged over the window
            // it covered. Only what fell: water also comes by seeping, with
            // new solid matter (a wet log), or as steam that settles, and
            // none of those patters.
            let water_in = if known && scanned.wet_surface { self.slots[b].poured / FULL_EVERY as i64 } else { 0 };

            // The tile's vegetation follows the slot's.
            let old = &self.slots[b];
            if old.valid && old.veg.veg_cells > 0 { tile_sub(&mut self.tiles, tile_of(old.key), &old.veg) }
            if scanned.veg.veg_cells > 0 { tile_add(&mut self.tiles, tile_of(key), &scanned.veg) }
            self.slots[b] = SlotState { hot: scanned.hot, flame_uj: self.slots[b].flame_uj, key, valid: true, veg: scanned.veg, poured: 0, fuel: scanned.fuel, boil_ug: scanned.boil_ug, boil_cells: scanned.boil_cells, water_in, surface: scanned.surface, wet_at: scanned.wet_at };
        }

        roar(&mut ev, &burning);

        // ---- wind through the vegetation, per 3.2 m tile ------------------
        if !first && blowing {
            for (tk, t) in &self.tiles {
                if t.exposed <= 0 { continue }
                let centre = t.veg_at.map(|s| (s / t.veg_cells.max(1)) as i32);
                let now = t.air / t.exposed * 32;
                let air = self.airs.entry(*tk).or_insert(now);
                *air += (now - *air) / 32;
                let u = *air / 32 * self.gusts.here(&sim.flow, w, centre) / 1000;
                for (kind, ug) in wind::PLANTS.into_iter().zip([t.grass_ug, t.leaf_ug, t.moss_ug]) {
                    ev.extend(wind::rustle(kind, ug, u, centre));
                    ev.extend(wind::hum(kind, ug, u, centre));
                }
            }
        }

        // ---- falling pieces ---------------------------------------------
        let mut now: Vec<u64> = Vec::with_capacity(sim.bodies.pieces.len());
        let (mut room, mut rattles) = (crate::landing::CELLS_A_TICK, crate::landing::RATTLES_A_TICK);
        for p in &sim.bodies.pieces {
            now.push(p.id);
            let was = self.pieces.remove(&p.id);
            if was.is_none() && !first {
                // New this tick: it broke loose, if a bond broke beside
                // it (a block put in the air just starts to fall).
                let at = piece_cell(sim, p);
                if broke_loose(sim, p, at) {
                    let mass_ug: i64 = p.cells.iter().map(|(_, c)| c.solid_mass().0 + c.water.0).sum();
                    let m = p.cells.first().map_or(0, |(_, c)| c.substance);
                    if mass_ug >= BREAK_DIV { ev.push(Event::new(Kind::Break, m, at, mass_ug / BREAK_DIV, fv_core::rng::hash(w.seed, w.tick, p.id, 0x4252))) }
                }
            }
            let (heard, mem) = crate::landing::follow(sim, p, was, &mut room, &mut rattles);
            if let Some(e) = heard { if !first { ev.push(e) } }
            self.pieces.insert(p.id, mem);
        }
        // Forget pieces that are gone (settled into the grid).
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

/// Where one cell of a brick is in the world.
fn cell_in(w: &World, b: usize, l: u16) -> [i64; 3] { place(w.brick_origin(b), l as usize).map(|v| v as i64) }

fn tile_add(tiles: &mut std::collections::BTreeMap<[i32; 3], Tile>, tk: [i32; 3], v: &BrickSound) {
    let t = tiles.entry(tk).or_default();
    t.grass_ug += v.grass_ug;
    t.leaf_ug += v.leaf_ug;
    t.moss_ug += v.moss_ug;
    t.exposed += v.exposed as i64;
    t.veg_cells += v.veg_cells as i64;
    for a in 0..3 { t.veg_at[a] += v.veg_at[a] }
    t.air += v.air * v.exposed as i64;
}

fn tile_sub(tiles: &mut std::collections::BTreeMap<[i32; 3], Tile>, tk: [i32; 3], v: &BrickSound) {
    if let Some(t) = tiles.get_mut(&tk) {
        t.grass_ug -= v.grass_ug;
        t.leaf_ug -= v.leaf_ug;
        t.moss_ug -= v.moss_ug;
        t.exposed -= v.exposed as i64;
        t.veg_cells -= v.veg_cells as i64;
        for a in 0..3 { t.veg_at[a] -= v.veg_at[a] }
        t.air -= v.air * v.exposed as i64;
        if t.veg_cells <= 0 { tiles.remove(&tk); }
    }
}

/// One brick's flame this tick.
struct Burning { key: [i32; 3], ev: usize, uj: i64, was_uj: i64, columns: u64 }

/// Give every burning brick its sound: bricks that touch burn as one fire,
/// and how it puffs goes by the size and heat of the whole.
fn roar(ev: &mut [Event], burning: &[Burning]) {
    if burning.is_empty() { return }
    let at: FxHashMap<[i32; 3], usize> = burning.iter().enumerate().map(|(i, b)| (b.key, i)).collect();
    let mut fire = vec![usize::MAX; burning.len()];
    let mut todo = Vec::new();
    for i in 0..burning.len() {
        if fire[i] != usize::MAX { continue }
        fire[i] = i;
        todo.push(i);
        let mut members = Vec::new();
        while let Some(j) = todo.pop() {
            members.push(j);
            let k = burning[j].key;
            for (dx, dy, dz) in [(-1, 0, 0), (1, 0, 0), (0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1)] {
                if let Some(&n) = at.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) { if fire[n] == usize::MAX { fire[n] = i; todo.push(n) } }
            }
        }
        // Seen from above: the columns of cells with flame anywhere in them.
        let mut above: Vec<([i32; 2], u64)> = members.iter().map(|&j| ([burning[j].key[0], burning[j].key[1]], burning[j].columns)).collect();
        above.sort_unstable();
        let mut mm2 = 0i64;
        let mut n = 0;
        while n < above.len() {
            let (k, mut c) = above[n];
            while n < above.len() && above[n].0 == k { c |= above[n].1; n += 1 }
            mm2 += c.count_ones() as i64 * CELL_MM * CELL_MM;
        }
        let watts = |uj: i64| uj / 50_000; // µJ in 50 ms
        let whole: i64 = members.iter().map(|&j| watts(burning[j].uj)).sum();
        for &j in &members {
            let b = &burning[j];
            ev[b.ev].how = How::Flame(fire::flame(watts(b.uj), watts(b.uj - b.was_uj), whole, mm2));
        }
    }
}

struct Scanned {
    hot: Vec<(u16, i64, i64)>,
    veg: BrickSound,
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

/// No wet thing in a column.
const DRY: u8 = u8::MAX;

fn scan(cells: &[Cell], flames: Option<&[i64]>, subs: &[Substance], origin: [usize; 3], w: &World) -> Scanned {
    let mut s = Scanned { hot: Vec::new(), veg: BrickSound::default(), wet_at: [0; 3], wet_surface: false, surface: 0, flame_uj: 0, lit: 0, fuel: 0, boil_ug: 0, boil_cells: 0 };
    if let Some(f) = flames { s.flame_uj = f.iter().sum() }
    let mut top = [DRY; B * B];
    let any_fire = s.flame_uj > 0 || cells.iter().any(|c| c.lit);
    let from = (origin[0], origin[1], origin[2]);
    let (mut wet, mut wet_sum) = (0i64, [0i64; 3]);
    for (l, c) in cells.iter().enumerate() {
        // Wood with gas or steam to give: alight, or past the boil.
        if any_fire && crate::fire::closed_wood(c) && (c.lit || c.surface_temperature(subs).0 >= HOT_MK) { s.hot.push((l as u16, c.solid[0].0, c.water.0)) }
        if c.lit { s.lit += 1; if s.fuel == 0 { s.fuel = c.substance } }
        if c.water.0 > 0 {
            // (Its surface: damp deep in the ground isn't where it lands.)
            if open_above(cells, l) {
                wet += 1;
                let p = place(from, l);
                for a in 0..3 { wet_sum[a] += p[a] as i64 }
            }
            // What rain lands on here: each column's topmost wet thing (cells
            // run upwards), not the damp rock beneath it. Deep water is its
            // own surface; a film lies on whatever is below it.
            top[l % (B * B)] = if c.has_solid() && c.substance != substance::NONE { c.substance }
                else if c.water.0 >= POND_UG { substance::NONE }
                else {
                    let (x, y, z) = (origin[0] + l % B, origin[1] + l / B % B, origin[2] + l / (B * B));
                    if z == 0 { substance::SOIL }
                    else { w.try_idx(x, y, z - 1).map(|i| &w.cells[i]).filter(|u| u.has_solid()).map_or(top[l % (B * B)], |u| u.substance) }
                };
            // Boiling is only looked for near fire: the division per cell is
            // not worth paying on every quiet puddle [cheap, plausible].
            // Water inside wood does not simmer: its steam is `fire::pops`'s.
            if any_fire && c.open_water() {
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
    // The surface most of the brick shows from above.
    let mut by = [0u8; 256];
    for t in top { if t != DRY { by[t as usize] += 1; s.wet_surface = true } }
    if s.wet_surface { s.surface = (0..256).max_by_key(|&k| (by[k], 256 - k)).unwrap_or(0) as u8 }
    s
}

fn veg_cell(v: &mut BrickSound, cells: &[Cell], from: (usize, usize, usize), l: usize) {
    let p = place(from, l);
    for a in 0..3 { v.veg_at[a] += p[a] as i64 }
    v.veg_cells += 1;
    if open_above(cells, l) { v.exposed += 1; v.air_cell = l as u16 }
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
