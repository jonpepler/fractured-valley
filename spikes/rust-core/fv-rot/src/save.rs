//! Save and load rot exactly, as bytes, in the engine's shared checkpoint
//! slot (`Sim::ext`, tag `MICROBES`).
//!
//! A checkpoint holds the cells; what rot knows about them (how far each has
//! gone, its maggots, the time it is owed, the weather to come) is only here.
//! Without it a loaded body would start dying again from the first day.
//!
//! - **To save:** [`put`], then `fv_core::checkpoint::export`.
//! - **To load:** `fv_core::checkpoint::import_with(bytes, &subs::local())`,
//!   which gives the world flesh and the rest of rot's substances back (a
//!   checkpoint holds only their numbers), then [`take`].
//!
//! Loaded, a run goes on to the bit as the saved one would have.
//! (By the same build: a cell taken on after loading starts with whatever
//! nitrogen the build that loads it gives poor soil, less than those before
//! 24 December 2026 did. Cells saved keep what they had.)
//!
//! ## Layout (version 7, the byte 'G')
//!
//! ```text
//! "FVMG"                           magic: "FVM" + the version byte
//! u8                               1 if rot's figures match the cells
//! u32 n, then n × (u8 id, u8 length, name)  rot's substances in the world's table
//! the parameters                   in declaration order
//! u32 n, then n × ([u32;3] cell, patch)     in cell order
//! the rest of `Rot`                in declaration order
//! u64                              a checksum of all before it
//! ```
//!
//! Integers, little-endian, at their own width; `bool`s and tags one byte. A `Vec` or a
//! map is a u32 length, then its items in order. Everything written is taken
//! apart exhaustively, so a new field anywhere fails to compile here until it is
//! saved (then raise the version). Five earlier versions still load: 'B' (until 25
//! December 2026, before plant cover), 'C' (that day, before char that rots) and 'D'
//! (that day, when maggots kept a greenbottle's clock) and 'E' (until 29 December 2026,
//! before urea that takes hours: none is whole in them) and 'F' (that day, before
//! the days to come had their sunlight: they have none in them).
//! What they lack is worked out as for a cell newly taken on. Loading refuses, and never panics on, a
//! version it doesn't know, a bad tag, short input or bytes left over.

use crate::book::Clock;
use crate::kin::{per_year_milli, PerYear};
use crate::maggots::clock_from_before;
use crate::{char_of, subs, Ahead, Kind, Params, Patch, Rot, KINDS, LIT_M, LIT_S, NPOOLS, POOLS};
use fv_core::cell::CHAR;
use fv_core::ext_tags::MICROBES;
use fv_core::sim::Sim;
use fv_core::substance::Substance;
use fv_core::units::Temperature;

/// The format's magic: "FVM" and the version.
pub const MAGIC: &[u8; 4] = b"FVMG";

/// Puts rot's state in the world's extension slot, for its next checkpoint.
/// (It is part of `Sim::hash` while it lies there: [`take`] clears it.)
pub fn put(sim: &mut Sim, rot: &Rot) { let b = encode(rot, sim); sim.ext.insert(MICROBES, b); }

/// Rot as a loaded world's extension slot holds it, taken out of there; None
/// if it was saved without any. It is out of there even if it can't be read,
/// so that what one player refused isn't hashed or saved again.
pub fn take(sim: &mut Sim) -> Result<Option<Rot>, String> {
    let Some(b) = sim.ext.remove(&MICROBES) else { return Ok(None) };
    decode(&b, sim).map(Some)
}

/// Whether the rot in a loaded world's extension slot was saved by an earlier
/// version, and so lacks what only the caller can give it (which ground plants
/// cover: `Rot::set_covered`). To ask before [`take`].
pub fn is_from_before(sim: &Sim) -> bool { sim.ext.get(&MICROBES).is_some_and(|b| b.len() > 3 && b[3] < MAGIC[3]) }

fn checksum(bytes: &[u8]) -> u64 { bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3)) }

fn local(table: &[Substance]) -> impl Iterator<Item = (usize, &'static str)> + '_ {
    let names = subs::local().map(|s| s.name);
    table.iter().enumerate().filter_map(move |(i, s)| names.iter().find(|n| **n == s.name).map(|n| (i, *n)))
}

/// Rot as bytes, with the world it is in.
pub fn encode(rot: &Rot, sim: &Sim) -> Vec<u8> { encode_as(rot, sim, MAGIC[3]) }

/// [`encode`] as an earlier version wrote it, to test that those still load.
#[doc(hidden)]
pub fn encode_as(rot: &Rot, sim: &Sim, version: u8) -> Vec<u8> {
    let Rot {
        params, patches, refused, humified, steps, solid_changed, settled, surface, always_bare, seeped, wetted, watered, days, day_ms,
        tops: _, // Worked out again.
        respired, fermented, dried, volatilised, eaten, carried, ends, last_clock, last_dt, coats, covered,
    } = rot;
    let mut w = W(Vec::with_capacity(4_096 + patches.len() * 80));
    w.0.extend_from_slice(&MAGIC[..3]);
    w.u8(version);
    // Whether its figures match the cells now. They needn't: between two of
    // its steps anyone may edit a cell, and rot takes that in at its next.
    w.bool(rot.check(sim).is_ok());
    let names: Vec<_> = local(&sim.world.subs).collect();
    w.len(names.len());
    for (i, name) in names { w.u8(i as u8); w.u8(name.len() as u8); w.0.extend_from_slice(name.as_bytes()) }
    put_params(&mut w, params);
    w.len(patches.len());
    for (at, p) in patches { w.cell(at); put_patch(&mut w, p, version) }
    for v in [refused, humified, steps, settled] { w.u64(*v) }
    w.bool(*solid_changed);
    w.bool(*surface);
    w.len(always_bare.len());
    for at in always_bare { w.cell(at) }
    for v in [seeped, wetted, watered] { w.i64(*v) }
    w.len(days.len());
    for Ahead { rain_um, air } in days {
        w.i64(*rain_um);
        w.bool(air.is_some());
        if let Some((t, rh, sun)) = air { w.i64(t.0); w.i64(*rh); if version >= b'G' { w.i64(*sun) } }
    }
    w.i64(*day_ms);
    for v in respired.iter().chain(fermented) { w.i64(*v) }
    for v in [dried, volatilised, eaten, carried] { w.i64(*v) }
    w.len(ends.len());
    for v in ends { w.i64(*v) }
    w.u8(match last_clock { None => 0, Some(Clock::Local) => 1, Some(Clock::Climate) => 2 });
    w.i64(*last_dt);
    w.len(coats.len());
    for (at, c) in coats { w.cell(at); w.0.extend_from_slice(c) }
    if version >= b'C' { w.bool(covered.is_some()) }
    if let Some(c) = covered.as_ref().filter(|_| version >= b'C') {
        w.len(c.len());
        for &[x, y] in c { w.cell(&[x, y, 0]) }
    }
    let sum = checksum(&w.0);
    w.u64(sum);
    w.0
}

/// Rot saved by [`encode`], for the world it was saved with. Refuses any
/// input it didn't write.
pub fn decode(bytes: &[u8], sim: &Sim) -> Result<Rot, String> {
    if bytes.len() < 4 || &bytes[..3] != b"FVM" { return Err("fv-rot save: not a rot save (no FVM magic)".into()) }
    let version = bytes[3];
    if !(b'B'..=MAGIC[3]).contains(&version) { return Err(format!("this world was saved by another version of the game, so it can't be opened here (its rot is version {:?}, not {:?})", bytes[3] as char, MAGIC[3] as char)) }
    if bytes.len() < 12 { return Err("fv-rot save: ends early".into()) }
    let (bytes, sum) = bytes.split_at(bytes.len() - 8);
    if checksum(bytes) != u64::from_le_bytes(sum.try_into().unwrap()) { return Err("fv-rot save: damaged (its checksum doesn't match)".into()) }
    let world = &sim.world;
    let mut r = R { b: bytes, at: 4 };
    let matched = r.bool()?;
    for _ in 0..r.len()? {
        let (id, n) = (r.u8()? as usize, r.u8()? as usize);
        let name = r.bytes(n)?;
        if world.subs.get(id).map(|s| s.name.as_bytes()) != Some(name) {
            return Err(format!("fv-rot save: substance {id} should be {:?}: load the checkpoint with `import_with(bytes, &subs::local())`", String::from_utf8_lossy(name)));
        }
    }
    let size = [world.nx, world.ny, world.nz];
    let mut rot = Rot { params: get_params(&mut r)?, ..Rot::default() };
    bring_up_to_date(&mut rot.params, version);
    // More dead than died would leave the microbes less than none.
    let (humus, breathed) = (rot.params.death_to_som, rot.params.death_breathed);
    if humus < 0 || breathed < 0 || humus.saturating_add(breathed) > 1_000 {
        return Err(format!("fv-rot save: of the microbes that die, {humus} ‰ humus and {breathed} ‰ breathed out are more than all of them, or less than none"));
    }
    for _ in 0..r.len()? {
        let at = r.cell(size)?;
        let mut p = get_patch(&mut r, version)?;
        if (0..NPOOLS).any(|k| p.n[k] > p.pool[k]) { return Err(format!("fv-rot save: at {at:?} a pool holds more nitrogen than matter")) }
        // (Urea becomes ammonium and that nitrate, each kept in 32 bits.)
        if p.nh4 as u64 + p.no3 as u64 + p.urea as u64 > u32::MAX as u64 || p.alkali > p.nh4 { return Err(format!("fv-rot save: at {at:?} more nitrogen or alkali than a cell can hold")) }
        if p.kind != Kind::Soil && (p.urea, p.alkali) != (0, 0) { return Err(format!("fv-rot save: urine at {at:?}, which isn't soil")) }
        if version < b'E' && p.kind == Kind::Flesh { let mut q = p.work(); q.larvae = clock_from_before(q.larvae); p = Patch::store(&q) }
        if version < b'F' && p.kind == Kind::Flesh {
            // Nor was the fat mixed into a small body's flesh: as far as the cell shows it.
            let c = world.get(at[0], at[1], at[2]);
            let mut q = p.work();
            let fat = if q.pool[LIT_S] == 0 { fv_core::hide::fat_in(c, &world.subs).min(q.pool[LIT_M] - q.n[LIT_M]).max(0) } else { 0 };
            q.pool[LIT_M] -= fat;
            q.pool[LIT_S] += fat;
            p = Patch::store(&q);
        }
        if version < b'D' {
            // Its char wasn't told apart then: what a cell newly taken on has.
            let mut q = p.work();
            q.rots_char = char_of(&q, rot.params.cn_mic).min(world.get(at[0], at[1], at[2]).solid[CHAR].0.max(0));
            p = Patch::store(&q);
        }
        rot.patches.insert(at, p);
    }
    (rot.refused, rot.humified, rot.steps, rot.settled) = (r.u64()?, r.u64()?, r.u64()?, r.u64()?);
    (rot.solid_changed, rot.surface) = (r.bool()?, r.bool()?);
    for _ in 0..r.len()? { let at = r.cell(size)?; rot.always_bare.insert(at); }
    (rot.seeped, rot.wetted, rot.watered) = (r.i64()?, r.i64()?, r.i64()?);
    for _ in 0..r.len()? {
        let rain_um = r.i64()?;
        let air = if r.bool()? { Some((Temperature(r.i64()?), r.i64()?, if version >= b'G' { r.i64()? } else { 0 })) } else { None };
        if air.is_some_and(|a| !(0..=crate::MOST_SUN).contains(&a.2)) { return Err("fv-rot save: a day with more sunlight than the sun gives".into()) }
        rot.days.push_back(Ahead { rain_um, air });
    }
    rot.day_ms = r.i64()?;
    // (`advance` turns a day over at DAY_MS: a saved one is below it.)
    if !(0..crate::kin::DAY_MS).contains(&rot.day_ms) { return Err(format!("fv-rot save: {} ms into a day", rot.day_ms)) }
    for k in 0..KINDS { rot.respired[k] = r.i64()? }
    for k in 0..KINDS { rot.fermented[k] = r.i64()? }
    (rot.dried, rot.volatilised, rot.eaten, rot.carried) = (r.i64()?, r.i64()?, r.i64()?, r.i64()?);
    let n = r.len()?;
    // None before the first step, then one for each of the last 256.
    if n != 0 && n != 256 { return Err(format!("fv-rot save: {n} step times, not 256")) }
    for _ in 0..n { rot.ends.push(r.i64()?) }
    rot.last_clock = match r.tag("clock", 2)? { 0 => None, 1 => Some(Clock::Local), _ => Some(Clock::Climate) };
    rot.last_dt = r.i64()?;
    for _ in 0..r.len()? {
        let at = r.cell(size)?;
        rot.coats.insert(at, r.take()?);
    }
    if version >= b'C' && r.bool()? {
        let c = rot.covered.insert(Default::default());
        for _ in 0..r.len()? {
            let [x, y, _] = r.cell(size)?;
            c.insert([x, y]);
        }
    }
    if r.at != bytes.len() { return Err(format!("fv-rot save: {} bytes left over", bytes.len() - r.at)) }
    // It matched its cells when saved, so it must now.
    if matched { rot.check(sim).map_err(|e| format!("fv-rot save: not this world's: {e}"))? }
    Ok(rot)
}

impl Rot {
    /// A digest of all of rot's state, from the state itself and not from
    /// what [`encode`] writes: if a save missed something, a loaded run's
    /// digest would differ from the unbroken one's. (Only [`Rot`]'s cache
    /// of topmost cells is left out: it is worked out again.) The same on
    /// every machine; it may change from one version to the next.
    pub fn digest(&self) -> u64 {
        use std::fmt::Write;
        struct Fnv(u64);
        impl Write for Fnv {
            fn write_str(&mut self, s: &str) -> std::fmt::Result {
                for b in s.bytes() { self.0 = (self.0 ^ b as u64).wrapping_mul(0x100_0000_01b3) }
                Ok(())
            }
        }
        let Rot {
            params, patches, refused, humified, steps, solid_changed, settled, surface, always_bare, seeped, wetted, watered, days, day_ms, tops: _,
            respired, fermented, dried, volatilised, eaten, carried, ends, last_clock, last_dt, coats, covered,
        } = self;
        let mut h = Fnv(0xcbf2_9ce4_8422_2325);
        let all: [&dyn std::fmt::Debug; 25] = [
            params, patches, refused, humified, steps, solid_changed, settled, surface, always_bare, seeped, wetted, watered, days, day_ms,
            respired, fermented, dried, volatilised, eaten, carried, ends, last_clock, last_dt, coats, covered,
        ];
        for v in all { write!(h, "{v:?};").expect("hashing never fails") }
        h.0
    }
}

const KIND: [Kind; KINDS] = [Kind::Litter, Kind::Wood, Kind::Soil, Kind::Flesh, Kind::Food];

fn put_patch(w: &mut W, p: &Patch, version: u8) {
    let Patch { kind, pool, n, nh4, no3, start, n_short, live_target, load, mould, last, flags, larvae, rots_char, urea, alkali } = p;
    w.u8(*kind as u8);
    for v in pool.iter().chain(n).chain([nh4, no3, start, n_short, live_target]) { w.u32(*v) }
    for v in [load, mould] { w.0.extend_from_slice(&v.to_le_bytes()) }
    for v in [last, flags, larvae] { w.u8(*v) }
    if version >= b'D' { w.u32(*rots_char) }
    if version >= b'F' { w.u32(*urea); w.u32(*alkali) }
}

/// The rates that were ours then become ours now, in a save from before they
/// changed; rates that someone set stay as they are.
fn bring_up_to_date(p: &mut Params, version: u8) {
    let now = Params::default();
    let was = |v: &mut PerYear, then: i64, now: PerYear| if *v == per_year_milli(then) { *v = now };
    if version < b'C' {
        was(&mut p.k_som, 55, now.k_som);
        was(&mut p.k_death, 1_800, now.k_death);
    }
    if version < b'D' {
        was(&mut p.k_lit_m, 4_000, now.k_lit_m);
        was(&mut p.k_lit_s, 2_200, now.k_lit_s);
    }
    if version < b'E' && p.larvae_rate == 125 { p.larvae_rate = now.larvae_rate }
}

fn get_patch(r: &mut R, version: u8) -> Result<Patch, String> {
    let kind = KIND[r.tag("kind", KINDS as u8 - 1)? as usize];
    let (mut pool, mut n) = ([0u32; POOLS], [0u32; NPOOLS]);
    for v in pool.iter_mut().chain(n.iter_mut()) { *v = r.u32()? }
    Ok(Patch {
        kind, pool, n, nh4: r.u32()?, no3: r.u32()?, start: r.u32()?, n_short: r.u32()?, live_target: r.u32()?,
        load: i16::from_le_bytes(r.take()?), mould: i16::from_le_bytes(r.take()?), last: r.u8()?, flags: r.u8()?, larvae: r.u8()?, rots_char: if version >= b'D' { r.u32()? } else { 0 },
        urea: if version >= b'F' { r.u32()? } else { 0 }, alkali: if version >= b'F' { r.u32()? } else { 0 },
    })
}

fn put_params(w: &mut W, p: &Params) {
    let Params {
        k_lit_m, k_lit_s, k_wood, k_flesh, k_fat, k_food, cn_flesh, cn_fat, cn_food, k_som, k_death, k_death_bloom, k_nitrify, cue, cn_mic,
        cn_som, mic_half, mic_seed, death_to_som, death_breathed, by_depth, humified_below, anaerobic, k_leach, k_purge, k_nh3_flesh, k_nh3_soil, slump_below,
        lazy_max, lazy_on_slow_clock, insects, larvae_rate, later_brood, beetle_rate, flesh_step, food_drying, draw_up,
        every, max_share,
    } = p;
    w.i64(k_lit_m.0);
    w.i64(k_lit_s.0);
    w.i64(k_wood.0);
    w.i64(k_flesh.0);
    w.i64(k_fat.0);
    w.i64(k_food.0);
    w.i64(*cn_flesh);
    w.i64(*cn_fat);
    w.i64(*cn_food);
    w.i64(k_som.0);
    w.i64(k_death.0);
    w.i64(k_death_bloom.0);
    w.i64(k_nitrify.0);
    for v in cue { w.i64(*v) }
    w.i64(*cn_mic);
    w.i64(*cn_som);
    w.i64(*mic_half);
    w.i64(*mic_seed);
    w.i64(*death_to_som);
    w.i64(*death_breathed);
    w.bool(*by_depth);
    w.i64(*humified_below);
    w.i64(*anaerobic);
    w.i64(k_leach.0);
    w.i64(k_purge.0);
    w.i64(k_nh3_flesh.0);
    w.i64(k_nh3_soil.0);
    w.i64(*slump_below);
    w.u64(*lazy_max);
    w.bool(*lazy_on_slow_clock);
    w.bool(*insects);
    w.i64(*larvae_rate);
    w.i64(*later_brood);
    w.i64(*beetle_rate);
    w.i64(*flesh_step);
    w.bool(*food_drying);
    w.i64(*draw_up);
    w.u64(*every);
    w.i64(*max_share);
}

fn get_params(r: &mut R) -> Result<Params, String> {
    let p = Params {
        k_lit_m: PerYear(r.i64()?),
        k_lit_s: PerYear(r.i64()?),
        k_wood: PerYear(r.i64()?),
        k_flesh: PerYear(r.i64()?),
        k_fat: PerYear(r.i64()?),
        k_food: PerYear(r.i64()?),
        cn_flesh: r.i64()?,
        cn_fat: r.i64()?,
        cn_food: r.i64()?,
        k_som: PerYear(r.i64()?),
        k_death: PerYear(r.i64()?),
        k_death_bloom: PerYear(r.i64()?),
        k_nitrify: PerYear(r.i64()?),
        cue: [r.i64()?, r.i64()?, r.i64()?],
        cn_mic: r.i64()?,
        cn_som: r.i64()?,
        mic_half: r.i64()?,
        mic_seed: r.i64()?,
        death_to_som: r.i64()?,
        death_breathed: r.i64()?,
        by_depth: r.bool()?,
        humified_below: r.i64()?,
        anaerobic: r.i64()?,
        k_leach: PerYear(r.i64()?),
        k_purge: PerYear(r.i64()?),
        k_nh3_flesh: PerYear(r.i64()?),
        k_nh3_soil: PerYear(r.i64()?),
        slump_below: r.i64()?,
        lazy_max: r.u64()?,
        lazy_on_slow_clock: r.bool()?,
        insects: r.bool()?,
        larvae_rate: r.i64()?,
        later_brood: r.i64()?,
        beetle_rate: r.i64()?,
        flesh_step: r.i64()?,
        food_drying: r.bool()?,
        draw_up: r.i64()?,
        every: r.u64()?,
        max_share: r.i64()?,
    };
    // Within what the engine sets (WO22: nothing sets these away from their
    // defaults): microbes' and humus's C:N 1 to 100 (a C:N of 0 divides by
    // zero), the most a step may take of a pool ONE/1000 to ONE, and flesh's
    // step a minute to a day (shorter steps make a day's skip take far longer).
    let within = |name: &str, v: i64, lo: i64, hi: i64| if (lo..=hi).contains(&v) { Ok(()) } else { Err(format!("fv-rot save: {name} = {v}, outside {lo}..={hi}")) };
    within("cn_mic", p.cn_mic, 1, 100)?;
    within("cn_som", p.cn_som, 1, 100)?;
    within("max_share", p.max_share, crate::kin::ONE / 1_000, crate::kin::ONE)?;
    within("flesh_step", p.flesh_step, 60_000, crate::kin::DAY_MS)?;
    // WO22's ranges (27 Dec): every rate at most 100 a year (the fastest the
    // engine sets is 36.5), so a season's skip ends and nothing it multiplies
    // overflows; the per-mille settings 0 to 1 000 (`mic_seed` × a cell's
    // volume, bug 100); the C:N of flesh, fat and food 1 to 1 000; how often
    // rot steps, at most 20 days of ticks.
    let rate = |name: &str, k: PerYear| within(name, k.0, 0, 100 * crate::kin::ONE);
    for (name, k) in [("k_lit_m", p.k_lit_m), ("k_lit_s", p.k_lit_s), ("k_wood", p.k_wood), ("k_flesh", p.k_flesh), ("k_fat", p.k_fat), ("k_food", p.k_food), ("k_som", p.k_som),
        ("k_death", p.k_death), ("k_death_bloom", p.k_death_bloom), ("k_nitrify", p.k_nitrify), ("k_leach", p.k_leach), ("k_purge", p.k_purge), ("k_nh3_flesh", p.k_nh3_flesh), ("k_nh3_soil", p.k_nh3_soil)] { rate(name, k)? }
    for (name, v) in [("mic_seed", p.mic_seed), ("mic_half", p.mic_half), ("draw_up", p.draw_up), ("later_brood", p.later_brood), ("cue[0]", p.cue[0]), ("cue[1]", p.cue[1]), ("cue[2]", p.cue[2]),
        ("slump_below", p.slump_below), ("humified_below", p.humified_below), ("larvae_rate", p.larvae_rate), ("beetle_rate", p.beetle_rate)] { within(name, v, 0, 1_000)? }
    within("anaerobic", p.anaerobic, 0, crate::kin::ONE)?;
    for (name, v) in [("cn_flesh", p.cn_flesh), ("cn_fat", p.cn_fat), ("cn_food", p.cn_food)] { within(name, v, 1, 1_000)? }
    if p.every > 1_728_000 { return Err(format!("fv-rot save: every = {}, outside 0..=1728000", p.every)) }
    Ok(p)
}

// ── Bytes ─────────────────────────────────────────────────────────────────

struct W(Vec<u8>);
impl W {
    fn u8(&mut self, v: u8) { self.0.push(v) }
    fn u32(&mut self, v: u32) { self.0.extend_from_slice(&v.to_le_bytes()) }
    fn u64(&mut self, v: u64) { self.0.extend_from_slice(&v.to_le_bytes()) }
    fn i64(&mut self, v: i64) { self.0.extend_from_slice(&v.to_le_bytes()) }
    fn bool(&mut self, v: bool) { self.u8(v as u8) }
    fn len(&mut self, n: usize) { self.u32(u32::try_from(n).expect("fewer than 2³² items")) }
    fn cell(&mut self, at: &[usize; 3]) { for v in at { self.u32(u32::try_from(*v).expect("a cell's place fits 32 bits")) } }
}

struct R<'a> { b: &'a [u8], at: usize }
impl<'a> R<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.b.len()).ok_or_else(|| format!("fv-rot save: ends early (need {n} bytes at {})", self.at))?;
        let v = &self.b[self.at..end];
        self.at = end;
        Ok(v)
    }
    fn take<const N: usize>(&mut self) -> Result<[u8; N], String> { Ok(self.bytes(N)?.try_into().unwrap()) }
    fn u8(&mut self) -> Result<u8, String> { Ok(self.take::<1>()?[0]) }
    fn u32(&mut self) -> Result<u32, String> { Ok(u32::from_le_bytes(self.take()?)) }
    fn u64(&mut self) -> Result<u64, String> { Ok(u64::from_le_bytes(self.take()?)) }
    fn i64(&mut self) -> Result<i64, String> { Ok(i64::from_le_bytes(self.take()?)) }
    fn len(&mut self) -> Result<usize, String> { Ok(self.u32()? as usize) }
    fn tag(&mut self, what: &str, max: u8) -> Result<u8, String> {
        let t = self.u8()?;
        if t > max { return Err(format!("fv-rot save: bad {what} tag {t} at {}", self.at - 1)) }
        Ok(t)
    }
    fn bool(&mut self) -> Result<bool, String> { Ok(self.tag("bool", 1)? == 1) }
    fn cell(&mut self, size: [usize; 3]) -> Result<[usize; 3], String> {
        let at = [self.u32()? as usize, self.u32()? as usize, self.u32()? as usize];
        if (0..3).any(|k| at[k] >= size[k]) { return Err(format!("fv-rot save: cell {at:?} is outside the world {size:?}")) }
        Ok(at)
    }
}
