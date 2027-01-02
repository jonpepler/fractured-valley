//! Saving a game, opening it again, and the one number that says two are alike.

use crate::{valley, Game};
#[cfg(feature = "plants")]
use crate::snow;
use fv_core::world::World;

/// Whose save it is: a peer's is trusted with less.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum From {
    Peer,
    /// A file the player chose themselves.
    Own,
    /// The same, from before 27 December 2026 (`fv_core::checkpoint::Limits::before_27_dec`).
    OwnBefore27Dec,
}

/// The game's own part of a save, in the checkpoint's extension slot.
const SBX_TAG: u32 = u32::from_le_bytes(*b"SBX1");

/// How wide a generated valley may be, metres: the page offers 25 to 256 m
/// (`index.html`'s widths, and `&metres=` for any), and 8 m is the least
/// that holds a valley (`valley::make`). A save is read only within
/// it too.
pub const VALLEY_METRES: std::ops::RangeInclusive<u32> = 8..=256;

/// Whether a peer's generated world could be a valley the page makes
/// (`valley::make`), from its generator's parameters, corner and size,
/// before anything is generated: the default parameters but for the season
/// (`dryness`: −1 for none, or 0 to 1 000 per mille, as `generated_in`
/// takes it), a square box at most [`VALLEY_METRES`]' widest across (in
/// whole bricks, at least 4), centred on the river at row 160 as
/// `build_in` centres it. (Its exact width, seed and season are checked
/// against the save's own state once that is read.)
fn page_valley(p: &fv_core::gen::Params, _seed: u64, corner: [i32; 3], bricks: [u64; 3]) -> Result<(), String> {
    let page = fv_core::gen::Params { dryness: p.dryness, ..fv_core::gen::Params::default() };
    if *p != page || !(p.dryness == -1 || (0..=1_000).contains(&p.dryness)) { return Err("a peer's generated world with parameters the page doesn't make".into()) }
    let brick_mm = fv_core::substance::CELL_MM * fv_core::world::B as i64;
    let most = (*VALLEY_METRES.end() as i64 * 1_000 + brick_mm - 1) / brick_mm;
    let n = bricks[0] as i64;
    if bricks[0] != bricks[1] || !(4..=most).contains(&n) { return Err(format!("a peer's generated world of {} × {} bricks, not a valley the page makes (square, 4 to {most})", bricks[0], bricks[1])) }
    let (cx, cy) = ((page.valley_x / fv_core::world::B as i64) as i32, 160 / fv_core::world::B as i32);
    if corner[0] as i64 != cx as i64 - n / 2 || corner[1] as i64 != cy as i64 - n / 2 { return Err(format!("a peer's generated world at {corner:?}, not where the page's valley lies")) }
    Ok(())
}

/// The version of the game's own state in a save: 3 since rot is saved.
const SBX_VERSION: u8 = 3;

/// A hash as the page shows it.
fn hex(h: u64) -> String { format!("{h:016x}") }

impl Game {
    /// The game's own state that shapes the future (not the drawing's
    /// caches), as `SBX1` bytes. Version 1.
    fn own_state(&self) -> Vec<u8> {
        let mut o = vec![SBX_VERSION, Self::parts()];
        match self.place.as_ref().map(|p| (p.metres, p.seed, p.dryness)) {
            None => o.push(0),
            Some((m, seed, dry)) => { o.push(1); o.extend_from_slice(&m.to_le_bytes()); o.extend_from_slice(&seed.to_le_bytes()); o.extend_from_slice(&dry.to_le_bytes()); }
        }
        o.extend_from_slice(&self.seq.to_le_bytes());
        o.extend_from_slice(&self.seq_tick.to_le_bytes());
        o.extend_from_slice(&self.edits.to_le_bytes());
        #[cfg(feature = "bodies")]
        { o.push(self.last_body.is_some() as u8); o.extend_from_slice(&self.last_body.unwrap_or(0).to_le_bytes()); }
        #[cfg(all(feature = "bodies", feature = "rot"))]
        {
            o.extend_from_slice(&(self.dying.len() as u32).to_le_bytes());
            for &(id, w) in &self.dying { o.extend_from_slice(&id.to_le_bytes()); o.extend_from_slice(&w.to_le_bytes()); }
        }
        #[cfg(feature = "plants")]
        {
            o.extend_from_slice(&self.flora_edits.to_le_bytes());
            o.extend_from_slice(&(self.planting.len() as u32).to_le_bytes());
            for &(x, y, sp, w) in &self.planting { o.extend_from_slice(&(x as u32).to_le_bytes()); o.extend_from_slice(&(y as u32).to_le_bytes()); o.push(sp); o.extend_from_slice(&w.to_le_bytes()); }
        }
        #[cfg(all(feature = "plants", feature = "rot"))]
        o.extend_from_slice(&self.rain_day.to_le_bytes());
        // Rot's side of the sandbox (rot itself is fv-rot's, in its own
        // slot): how many substances the world has (rot's are added the
        // first time someone dies), whether rot has started, what it has
        // seen and the cells edited since, and the plants' living cells it
        // was last told of.
        #[cfg(feature = "rot")]
        {
            o.extend_from_slice(&(self.sim.world.subs.len() as u16).to_le_bytes());
            o.push(self.rot.is_some() as u8);
            o.extend_from_slice(&self.rot.as_ref().map_or(0, |r| r.1).to_le_bytes());
            o.extend_from_slice(&(self.rot_edits.len() as u32).to_le_bytes());
            for at in &self.rot_edits { for v in at { o.extend_from_slice(&(*v as u64).to_le_bytes()) } }
        }
        #[cfg(all(feature = "plants", feature = "rot"))]
        {
            o.extend_from_slice(&(self.live_last.len() as u32).to_le_bytes());
            for (at, v) in &self.live_last { for c in at { o.extend_from_slice(&(*c as u64).to_le_bytes()) } o.extend_from_slice(&v.to_le_bytes()) }
        }
        o
    }

    /// Which optional parts this build has (bits: people, rot, plants): a
    /// save holds the demo's state for exactly these, so only a build with
    /// the same reads it.
    fn parts() -> u8 { (cfg!(feature = "bodies") as u8) | (cfg!(feature = "rot") as u8) << 1 | (cfg!(feature = "plants") as u8) << 2 }

    /// The whole world as bytes, for a save or a peer joining late ([`Game::load`]): the engine's
    /// checkpoint, with the game's own state in its extension slot (`SBX1`). Refused, with nothing
    /// changed, while an edit waits for its ground (try again after a tick).
    pub fn save(&mut self) -> Result<Vec<u8>, String> {
        self.sim.sync();
        if !self.waiting.is_empty() { return Err("an edit is waiting for its ground: save after the next tick".into()) }
        #[cfg(feature = "plants")]
        if let Some(f) = self.flora.as_ref() { fv_plants::save::put(&mut self.sim, f)? }
        #[cfg(feature = "bodies")]
        if let Some(b) = self.bodies.as_ref() { fv_body::save::put(&mut self.sim, b) }
        // (Only while somebody lives: a save with nobody is the same bytes
        // as a build without `lives` writes.)
        #[cfg(feature = "lives")]
        {
            self.bury();
            if let Some(l) = self.lives.as_ref() { self.sim.ext.insert(fv_core::ext_tags::LIVES, fv_lives::save::encode(l)); }
        }
        #[cfg(feature = "rot")]
        if let Some((r, _)) = self.rot.as_ref() { fv_rot::save::put(&mut self.sim, r) }
        self.sim.ext.insert(SBX_TAG, self.own_state());
        #[cfg(feature = "plants")]
        if let Some(c) = &self.snow { self.sim.ext.insert(snow::TAG, c.bytes()); }
        let out = fv_core::checkpoint::try_export(&self.sim).map_err(|e| format!("can't save now: {e:?}"));
        // Out of the slot again: while there, they're part of the world's hash.
        #[cfg(feature = "plants")]
        self.sim.ext.remove(&snow::TAG);
        for t in [SBX_TAG, fv_core::ext_tags::BODIES, fv_core::ext_tags::PLANTS, fv_core::ext_tags::MICROBES, fv_core::ext_tags::LIVES] { self.sim.ext.remove(&t); }
        out
    }

    /// A saved world again ([`Game::save`]). A player's own file may be from before checkpoints held
    /// their length (`fv_core::checkpoint::upgrade_old`). (Whoever keeps it wraps it so that it is read
    /// only whole and unchanged: an old checkpoint cut between its sections would read as whole.)
    pub fn load(bytes: &[u8], from: From) -> Result<Game, String> {
        let (local, before_27_dec) = (from != From::Peer, from == From::OwnBefore27Dec);
        let upgraded = if local { fv_core::checkpoint::upgrade_old(bytes)? } else { std::borrow::Cow::Borrowed(bytes) };
        let bytes = &upgraded[..];
        // (FVRD and FVSA, or FVRI and FVSI with ice in them, FVRC and FVS9
        // before them, and the versions before those, which fv-core refuses
        // saying why: `local` has made them FVRC or FVS9.)
        const READS: [&[u8; 4]; 10] = [b"FVRD", b"FVSA", b"FVRI", b"FVSI", b"FVRC", b"FVS9", b"FVRB", b"FVRA", b"FVS8", b"FVS7"];
        if bytes.len() < 4 || !READS.iter().any(|m| bytes[..4] == m[..]) { return Err("not a sandbox save".into()) }
        // With rot's substances (a world with flesh can't be read without),
        // in a build that has rot; dropped again below if the world had none.
        // A generated world only as the page makes one (its parameters,
        // corner and size, before anything is generated): a peer's, and a
        // player's own file too, which this page made. A peer's, exactly its
        // valley once the save's own state is read (below), and the lake
        // tiles of the widest valley a peer can send at most.
        let limits = fv_core::checkpoint::Limits { gen_check: Some(page_valley), before_27_dec, ..if local { fv_core::checkpoint::Limits::OWN } else { fv_core::checkpoint::Limits::PEER } };
        #[cfg(feature = "rot")]
        let mut sim = fv_core::checkpoint::try_import_limited(bytes, &fv_rot::subs::local(), limits)?;
        #[cfg(not(feature = "rot"))]
        let mut sim = fv_core::checkpoint::try_import_limited(bytes, &[], limits)?;
        let own = sim.ext.remove(&SBX_TAG).ok_or("not a sandbox save (no sandbox state in it)")?;
        let mut r = own.as_slice();
        let mut take = |n: usize| -> Result<&[u8], String> { if r.len() < n { return Err("a sandbox save cut short".into()) } let (a, b) = r.split_at(n); r = b; Ok(a) };
        if take(1)?[0] != SBX_VERSION { return Err("a sandbox save of another version".into()) }
        if take(1)?[0] != Self::parts() { return Err("a sandbox save from a build with other parts (people, rot, plants)".into()) }
        let u32_ = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap());
        let u64_ = |b: &[u8]| u64::from_le_bytes(b.try_into().unwrap());
        let valley_args = match take(1)?[0] {
            0 => None,
            1 => {
                let m = u32_(take(4)?); let seed = u64_(take(8)?); let dry = u64_(take(8)?) as i64;
                // (As `Game::valley` makes them: the valley's width
                // in metres, and its season, per mille dry, or −1 for none.)
                if !VALLEY_METRES.contains(&m) { return Err(format!("a sandbox save of a valley {m} m across (this build makes {} to {} m)", VALLEY_METRES.start(), VALLEY_METRES.end())) }
                if !(-1..=1_000).contains(&dry) { return Err(format!("a sandbox save of a valley {dry} per mille dry")) }
                Some((m, seed, dry))
            }
            _ => return Err("a sandbox save with a bad valley flag".into()),
        };
        let (seq, seq_tick, edits) = (u32_(take(4)?), u64_(take(8)?), u64_(take(8)?));
        #[cfg(feature = "bodies")]
        let last_body = { let has = take(1)?[0]; let id = u64_(take(8)?); match has { 0 => None, 1 => Some(id), _ => return Err("a sandbox save with a bad person flag".into()) } };
        #[cfg(all(feature = "bodies", feature = "rot"))]
        let dying = {
            let n = u32_(take(4)?) as usize;
            if n > own.len() / 12 { return Err("a sandbox save with too many deaths waiting".into()) }
            (0..n).map(|_| Ok((u64_(take(8)?), u32_(take(4)?)))).collect::<Result<Vec<_>, String>>()?
        };
        #[cfg(feature = "plants")]
        let (flora_edits, planting) = {
            let fe = u64_(take(8)?);
            let n = u32_(take(4)?) as usize;
            if n > own.len() / 13 { return Err("a sandbox save with too many plantings waiting".into()) }
            let p = (0..n).map(|_| Ok((u32_(take(4)?) as usize, u32_(take(4)?) as usize, take(1)?[0], u32_(take(4)?)))).collect::<Result<Vec<_>, String>>()?;
            (fe, p)
        };
        #[cfg(all(feature = "plants", feature = "rot"))]
        let rain_day = u64_(take(8)?);
        #[cfg(feature = "rot")]
        let (subs_had, seen, rot_edits) = {
            let had = u16::from_le_bytes(take(2)?.try_into().unwrap()) as usize;
            let started = match take(1)?[0] { 0 => false, 1 => true, _ => return Err("a sandbox save with a bad rot flag".into()) };
            let seen = u64_(take(8)?);
            let n = u32_(take(4)?) as usize;
            if n > own.len() / 24 { return Err("a sandbox save with too many edits for rot".into()) }
            let edits = (0..n).map(|_| Ok([u64_(take(8)?) as usize, u64_(take(8)?) as usize, u64_(take(8)?) as usize])).collect::<Result<Vec<_>, String>>()?;
            (had, started.then_some(seen), edits)
        };
        #[cfg(all(feature = "plants", feature = "rot"))]
        let live_last = {
            let n = u32_(take(4)?) as usize;
            if n > own.len() / 32 { return Err("a sandbox save with too many living cells for rot".into()) }
            (0..n).map(|_| Ok(([u64_(take(8)?) as usize, u64_(take(8)?) as usize, u64_(take(8)?) as usize], u64_(take(8)?) as i64))).collect::<Result<std::collections::BTreeMap<_, _>, String>>()?
        };
        if !r.is_empty() { return Err("trailing bytes in a sandbox save".into()) }
        // Cells the game's own state names (edits for rot, living cells
        // handed to it, plantings waiting): each in the world, as the tools
        // that made them were (`Game::inside`).
        #[allow(unused_variables)]
        let inside = |at: [usize; 3]| at[0] < sim.world.nx && at[1] < sim.world.ny && at[2] < sim.world.nz;
        #[cfg(feature = "rot")]
        if rot_edits.iter().any(|&at| !inside(at)) { return Err("a sandbox save with an edit for rot outside the world".into()) }
        #[cfg(all(feature = "plants", feature = "rot"))]
        if live_last.keys().any(|&at| !inside(at)) { return Err("a sandbox save with living cells for rot outside the world".into()) }
        #[cfg(feature = "plants")]
        if planting.iter().any(|&(x, y, _, _)| !inside([x, y, 0])) { return Err("a sandbox save with a planting outside the world".into()) }
        #[cfg(feature = "bodies")]
        #[allow(unused_mut)]
        let mut bodies = fv_body::save::take(&mut sim)?;
        // A peer's lives are refused: a mind is read by the mind lab's own
        // reader. Since c64ea54c (WO34) that checks every number it reads;
        // whoever keeps the saves (WO19) lifts this once a peer's lives have
        // been fuzzed through here too.
        #[cfg(feature = "lives")]
        let lives = match sim.ext.remove(&fv_core::ext_tags::LIVES) {
            None => None,
            Some(_) if !local => return Err("lives from a peer are not read yet".into()),
            Some(b) => {
                let bodies = bodies.as_mut().ok_or("a sandbox save with lives and no bodies")?;
                let l = fv_lives::save::decode(&b, &sim.world, bodies)?;
                if l.list.is_empty() { return Err("a sandbox save of lives with nobody living".into()) }
                l.tell(sim.world.tick, bodies);
                Some(l)
            }
        };
        // (Nobody takes up air here: a cell said to be part filled by somebody would stay so for good.)
        #[cfg(feature = "bodies")]
        let fills = bodies.as_ref().is_some_and(|b| b.airs);
        #[cfg(not(feature = "bodies"))]
        let fills = false;
        if !fills { for (at, _) in sim.world.filled() { sim.world.fill(at, 0) } }
        #[cfg(feature = "plants")]
        if !local { fv_plants::save::from_a_peer(&sim)? }
        #[cfg(feature = "plants")]
        let flora = fv_plants::save::take(&mut sim)?;
        #[cfg(all(feature = "plants", feature = "rot"))]
        let old_rot = fv_rot::save::is_from_before(&sim);
        #[cfg(feature = "rot")]
        let rot = {
            // A world rot never started in has none of its substances: the
            // table as it was (a whole box only; a valley has them from the
            // start), and no cell may be of one.
            let all = sim.world.subs.len();
            if subs_had + fv_rot::subs::local().len() == all && sim.world.gen.is_none() && !sim.world.cells.is_empty() {
                if sim.world.cells.iter().any(|c| c.substance as usize >= subs_had) { return Err("a sandbox save with flesh in a world without it".into()) }
                sim.world.subs.truncate(subs_had);
            } else if subs_had != all { return Err(format!("a sandbox save of a world with {subs_had} substances, read as {all}")) }
            let r = fv_rot::save::take(&mut sim)?;
            match (r, seen) {
                (Some(r), Some(seen)) => Some((r, seen)),
                (None, None) => None,
                _ => return Err("a sandbox save whose rot and its record disagree".into()),
            }
        };
        #[cfg(feature = "plants")]
        let snow = sim.ext.remove(&snow::TAG).map(|b| snow::Clock::read(&b)).transpose()?;
        // Lying snow and its clock, both or neither, and on the plants' calendar.
        #[cfg(feature = "plants")]
        if snow.is_some() != sim.snow.is_some() || snow.is_some() && flora.is_none() { return Err("a sandbox save whose lying snow and its clock disagree".into()) }
        #[cfg(not(feature = "plants"))]
        if sim.snow.is_some() { return Err("a sandbox save with lying snow, which this build has no weather for".into()) }
        if !sim.ext.is_empty() { return Err(format!("this build can't read the save's parts {:?}", sim.ext.keys().map(|k| String::from_utf8_lossy(&k.to_le_bytes()).into_owned()).collect::<Vec<_>>())) }
        // The valley flag on a generated world only, and its valley the one
        // the page makes for its width, seed and season: the same generator
        // and box (its drawing is made again from them, and a world of
        // another box draws out of it). A player's own file from this page
        // is so too.
        if valley_args.is_some() != sim.world.gen.is_some() { return Err(format!("a sandbox save {} a valley whose world {} generated", if valley_args.is_some() { "of" } else { "not of" }, if sim.world.gen.is_some() { "is" } else { "isn't" })) }
        // The page's valleys are always on levels (its tools need them): a
        // generated world saved before its levels, which fv-core reads, is
        // none of them.
        if sim.world.gen.is_some() && sim.levels.is_none() { return Err("a sandbox save of a valley without its levels".into()) }
        let place = match valley_args {
            Some((m, seed, dry)) => {
                let (made, place) = valley::make(m, seed, dry);
                let (a, b) = (made.world.gen.as_ref().expect("a valley is generated"), sim.world.gen.as_ref().expect("checked"));
                let dims = |w: &World| [w.bx, w.by, w.bz];
                if a.corner != b.corner || dims(&made.world) != dims(&sim.world) { return Err(format!("a sandbox save of a {m} m valley whose box isn't that valley's ({:?} {:?}, not {:?} {:?})", b.corner, dims(&sim.world), a.corner, dims(&made.world))) }
                if !local && (a.gen.params() != b.gen.params() || a.gen.seed() != b.gen.seed()) { return Err(format!("a sandbox save of a {m} m valley whose generator isn't the page's for it")) }
                // A valley of a generator a peer may not send only from the
                // player's own file (`fv_core::gen::GenTag::from_a_peer`:
                // every tag this build reads may be, FVGR too).
                let tag = b.gen.tag();
                if !local && !tag.from_a_peer { return Err(format!("a peer's valley made by an older generator ({}): it opens from the player's own file only", String::from_utf8_lossy(&tag.tag))) }
                Some(place)
            }
            None => None,
        };
        let mut s = Game::new(sim);
        s.place = place;
        (s.seq, s.seq_tick, s.edits) = (seq, seq_tick, edits);
        #[cfg(feature = "bodies")]
        { s.bodies = bodies; s.last_body = last_body; }
        #[cfg(feature = "lives")]
        { s.lives = lives; }
        #[cfg(all(feature = "bodies", feature = "rot"))]
        { s.dying = dying; }
        #[cfg(feature = "plants")]
        {
            s.looks = flora.is_some() as u64;
            (s.flora, s.flora_edits, s.planting, s.snow) = (flora, flora_edits, planting, snow);
        }
        #[cfg(all(feature = "plants", feature = "rot"))]
        { s.rain_day = rain_day; s.live_last = live_last; }
        #[cfg(feature = "rot")]
        { s.rot = rot; s.rot_edits = rot_edits; }
        #[cfg(feature = "plants")]
        if !s.snow_reached(s.flora.as_ref().map_or(0, |f| f.day)) { return Err("a sandbox save whose lying snow is behind its plants".into()) }
        #[cfg(all(feature = "plants", feature = "rot"))]
        if s.rot.is_some() && !s.snow_reached(s.rain_day) { return Err("a sandbox save whose lying snow is behind its rot".into()) }
        // An older save's rot is told which ground the plants cover before it takes
        // a step. (Not one of this version: whoever joins a game late by loading it
        // must be left exactly as the host is.)
        #[cfg(all(feature = "plants", feature = "rot"))]
        if old_rot {
            if let (Some((r, _)), Some(f)) = (s.rot.as_mut(), s.flora.as_ref()) { r.set_covered(f.covered_columns(&s.sim)) }
        }
        Ok(s)
    }

    /// One number for everything that shapes the future, the same on every machine. Every field is
    /// named here (no `..`): a new one doesn't compile until it is either in the digest (and so in
    /// the save) or marked as the drawing's alone.
    pub fn digest(&self) -> u64 {
        let Game {
            looks: _, // the drawing's: whether to look again
            sim, place, waiting, seq: _, seq_tick: _, edits: _, // in own_state
            #[cfg(feature = "bodies")] bodies,
            #[cfg(feature = "lives")] lives,
            #[cfg(feature = "bodies")] last_body: _, // in own_state
            #[cfg(all(feature = "bodies", feature = "rot"))] dying: _, // in own_state
            #[cfg(feature = "rot")] rot,
            #[cfg(feature = "rot")] rot_edits: _, // in own_state
            #[cfg(feature = "plants")] flora,
            #[cfg(feature = "plants")] flora_edits: _, // in own_state
            #[cfg(feature = "plants")] planting: _, // in own_state
            #[cfg(all(feature = "plants", feature = "rot"))] live_last: _, // in own_state
            #[cfg(all(feature = "plants", feature = "rot"))] rain_day: _, // in own_state
            #[cfg(feature = "plants")] snow,
        } = self;
        // FNV-1a over the engine's hash, the game's own state and each
        // part's digest of its live state (so state a save misses shows).
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut eat = |b: &[u8]| for x in b { h = (h ^ *x as u64).wrapping_mul(0x0100_0000_01b3) };
        eat(&sim.hash().to_le_bytes());
        eat(&self.own_state());
        // Edits held for their ground (a save waits until there are none).
        eat(format!("{:?}", place.as_ref().map(|_| waiting)).as_bytes());
        #[cfg(feature = "bodies")]
        eat(&bodies.as_ref().map_or(0, |b| b.digest()).to_le_bytes());
        // (Nothing at all with nobody living: as a build without `lives`.)
        #[cfg(feature = "lives")]
        if let Some(l) = lives { eat(&fv_lives::save::encode(l)) }
        #[cfg(feature = "plants")]
        eat(&flora.as_ref().map_or(0, |f| f.digest()).to_le_bytes());
        // (Lying snow's clock, while it is on; the layer is in the engine's hash.)
        #[cfg(feature = "plants")]
        if let Some(c) = snow { eat(&c.bytes()) }
        // Rot, all of it (its side in the sandbox is in `own_state`).
        #[cfg(feature = "rot")]
        eat(&rot.as_ref().map_or(0, |(r, _)| r.digest()).to_le_bytes());
        h
    }

    /// What goes into [`Game::digest`], part by part, so two peers whose
    /// digests differ can see where: "world … own … bodies … plants … rot".
    pub fn digest_parts(&self) -> String {
        let fnv = |b: &[u8]| b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, x| (h ^ *x as u64).wrapping_mul(0x0100_0000_01b3));
        #[allow(unused_mut)]
        let mut s = format!("world {} own {}", hex(self.sim.hash()), hex(fnv(&self.own_state())));
        #[cfg(feature = "bodies")]
        s.push_str(&format!(" bodies {}", hex(self.bodies.as_ref().map_or(0, |b| b.digest()))));
        #[cfg(feature = "plants")]
        s.push_str(&format!(" plants {}", hex(self.flora.as_ref().map_or(0, |f| f.digest()))));
        #[cfg(feature = "rot")]
        s.push_str(&format!(" rot {}", hex(self.rot.as_ref().map_or(0, |(r, _)| r.digest()))));
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fv_core::sim::Sim;

    /// The v4 review's finding 9, and the peer design (lead, 25 Dec): a
    /// sandbox save's valley flag only on a generated world, and its world
    /// the very valley the page makes for its width, seed and season.
    /// Before, a whole box saved with a valley flag panicked drawing
    /// (`valley.rs`, "a generated pool"). Refused on the peer path and the
    /// local one, saying why; the page's own reads on both.
    #[test]
    fn a_valley_flag_on_a_world_that_isnt_that_valley_is_refused() {
        let s = |mut s: Game, args: Option<(u32, u64, i64)>| { s.place = args.map(|(m, seed, dry)| valley::make(m, seed, dry).1); s.save().unwrap() };
        let whole = s(Game::new(Sim::new(World::new(16, 16, 16, 1, fv_core::units::celsius(15)), fv_core::rad::Sky::afternoon())), Some((8, 7, 1_000)));
        let bigger = s(Game::valley(32, 7, 1_000), Some((8, 7, 1_000)));
        let smaller = s(Game::valley(8, 7, 1_000), Some((24, 7, 1_000)));
        let flagless = s(Game::valley(8, 7, 1_000), None);
        let reseeded = s(Game::valley(8, 7, 1_000), Some((8, 9, 1_000)));
        let resized = s(Game::valley(8, 7, 1_000), Some((8, 7, 0)));
        let own = s(Game::valley(8, 7, 1_000), Some((8, 7, 1_000)));
        for (name, b, peer, local) in [
            ("a whole box flagged a valley", &whole, Some("isn't generated"), Some("isn't generated")),
            ("a 32 m valley saved as 8 m", &bigger, Some("isn't that valley's"), Some("isn't that valley's")),
            ("an 8 m valley saved as 24 m", &smaller, Some("isn't that valley's"), Some("isn't that valley's")),
            ("a valley saved without its flag", &flagless, Some("not of a valley whose world is generated"), Some("not of a valley whose world is generated")),
            ("a valley saved with another seed", &reseeded, Some("generator isn't the page's"), None),
            ("a valley saved with another season", &resized, Some("generator isn't the page's"), None),
            ("the page's own", &own, None, None),
        ] {
            for (path, r, says) in [("peer", Game::load(b, From::Peer), peer), ("local", Game::load(b, From::Own), local)] {
                match (r, says) {
                    (Err(e), Some(says)) => assert!(e.contains(says), "{name}, {path}: {e}"),
                    (Err(e), None) => panic!("{name}, {path}: refused: {e}"),
                    (Ok(_), Some(_)) => panic!("{name}, {path}: read"),
                    (Ok(mut s), None) => { s.tick(); s.tick(); }
                }
            }
        }
    }

    /// The peer design: what the page's valleys are, before anything is
    /// generated (`page_valley`): the default generator but for the season,
    /// a square box of 4 to 320 bricks (256 m), centred on the river.
    #[test]
    fn a_peers_generated_world_must_be_one_the_page_makes() {
        let d = fv_core::gen::Params::default();
        let (cx, cy) = ((d.valley_x / fv_core::world::B as i64) as i32, 20);
        let at = |n: i32| [cx - n / 2, cy - n / 2, 3];
        assert!(page_valley(&d, 7, at(320), [320, 320, 27]).is_ok());
        assert!(page_valley(&fv_core::gen::Params { dryness: -1, ..d }, 7, at(4), [4, 4, 9]).is_ok());
        for (p, corner, bricks, says) in [
            (fv_core::gen::Params { dryness: 1_001, ..d }, at(40), [40, 40, 9], "parameters the page doesn't make"),
            (fv_core::gen::Params { lake_tile: 16_384, ..d }, at(40), [40, 40, 9], "parameters the page doesn't make"),
            (fv_core::gen::Params { fall: 21, ..d }, at(40), [40, 40, 9], "parameters the page doesn't make"),
            (d, at(321), [321, 321, 9], "not a valley the page makes"),
            (d, at(3), [3, 3, 9], "not a valley the page makes"),
            (d, at(40), [40, 41, 9], "not a valley the page makes"),
            (d, [cx, cy, 3], [40, 40, 9], "not where the page's valley lies"),
        ] {
            let e = page_valley(&p, 7, corner, bricks).err().unwrap_or_else(|| panic!("{bricks:?} at {corner:?} passed"));
            assert!(e.contains(says), "{e}");
        }
    }
}
