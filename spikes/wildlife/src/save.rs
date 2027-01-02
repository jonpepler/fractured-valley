//! **Checkpoints (save and load).** A [`Sim`] written as integers and read back exactly, so a run
//! saved at a tick and resumed ends in the same state hash as the run that never stopped.
//!
//! ## Format (version 1)
//!
//! All integers are little-endian and fixed width (`u8`, `u16`, `u32`, `i32`, `u64`, `i64`; never
//! `usize`). Booleans are one byte, 0 or 1.
//!
//! ```text
//! magic     8 bytes   b"FVWILDK1"
//! version   u32       1
//! sections  u32       how many sections follow
//! section × n:
//!   tag     4 bytes   e.g. b"WRLD"
//!   length  u64       bytes of payload that follow
//!   payload
//! hash      u64       Sim::state_hash() of the saved state (checked again after loading)
//! check     u64       FNV-1a 64 over every byte before it
//! ```
//!
//! Version 1 writes four sections, in this order, and needs all four:
//!
//! - `WRLD`: seed `u64`, tick `u32`, switches `u32` (bit 0: open edge; bits 2 to 17: the winter, `climate::Winter::bits`; bits 18 and up: how foxes cover ground, `cover::Cover::bits`; bit 1 refused).
//! - `VALY`: valley seed `u64`, w `i32`, h `i32`; then `w × h` tiles in row order, each: habitat
//!   `u8`, z `i32`, veg `6 × i64` (fruit, version 5), reserve, voles, insects, worms, worms
//!   taken tonight (both version 5), voles taken today (version 3), rabbits, rabbits taken today
//!   (both version 7) `i64`, dung `4 × i64`, litter
//!   `4 × i64` (a `Mass` is its four substances in `Sub` order); carcass count `u32` and each
//!   carcass: id `u32`, x, y `i32`, species `u8`, died `u32`, body `4 × i64`, soft tissue at death
//!   `i64` (version 7), born `u32` and female `bool` (version 9), animal `u32` (version 10); next carcass id
//!   `u32`; (version 7) cache count `u32` and each cache: id `u32`, x, y `i32`, owner `u32`, food
//!   class `u8`, made `u32`, body `4 × i64`; next cache id `u32`; air `i64`; books: sun in, heat out `i64`, edge in, edge out `4 × i64` each, mass0,
//!   energy0 `i64`; (version 4) searched count `u32` (0, or one per tile) and each: shares
//!   `5 × u16` (version 6: `7 × u16`, ground mast and roe forbs added), as of tick `u32` (`world::Searched`).
//! - `ANIM`: count `u32`, then each animal in id order: id `u32`, species `u8`, female `bool`,
//!   born `u32`, x, y `i32`, gut `4 × i64`, fat, lean, lean peak, owed `i64`, pregnancy
//!   `4 × i64`, young `u8`, due `u32`, broods `u8`, brood year `u32`, mother (`bool` then `u32`,
//!   0 when none), intent (below), moved `i32`, phase `u16`, heading `i32`, wounds `u8`; then the
//!   next animal id `u32`.
//! - `STAT`: births `4 × u32`, deaths `4 × 4 × u32` (species-major; causes hunger, age, killed,
//!   and (version 8) other, agents not modelled), arrived, left, kills `4 × u32`.
//!
//! An intent is a tag `u8` and its fields: 0 rest; 1 sleep; 2 walk x, y `i32`; 3 forage x, y `i32`
//! and food; 4 flee from x, y `i32`; 5 chase target `u32`; 6 alert. A food is a tag `u8` and a
//! `u32`: 0 tissue (index), 1 voles (0), 2 insects (0), 3 carcass (id), 4 worms (0, version 5),
//! 5 rabbits (0), 6 cache (id) (both version 7).
//!
//! ## Adding sections (minds, M1)
//!
//! Per-animal minds live in the [`crate::sim::Brain`], not in `Sim`, so they are saved as extra
//! sections after the four above: [`save_with`] appends the caller's sections and [`load_with`]
//! hands back every section it does not know, in file order, for the brain layer to read. A run
//! with minds is saved by [`save_run`] and loaded by [`load_run`], with a `BRN1` section holding
//! the [`MindBrain`] (each animal's mind by id; its format is described above `save_run`). The state hash covers world truth
//! only; the check word covers every byte, extra sections included. Changing what a version-1
//! section holds needs a new version number, and a loader refuses any version it does not know.

use crate::body::{Animal, Food, Intent};
use crate::sim::{Sim, Stats, Switches};
use crate::units::{Mass, SUBS};
use crate::world::{Books, Cache, Carcass, Habitat, Searched, Tile, Valley, HABITATS, NT};

pub const MAGIC: &[u8; 8] = b"FVWILDK1";
pub const VERSION: u32 = 12;

/// A section beyond the world's own: a four-byte tag and its payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section { pub tag: [u8; 4], pub data: Vec<u8> }

const KNOWN: [&[u8; 4]; 4] = [b"WRLD", b"VALY", b"ANIM", b"STAT"];

/// FNV-1a over bytes, 64 bits: the file's check word.
pub fn check_word(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes { h ^= b as u64; h = h.wrapping_mul(0x0000_0100_0000_01b3); }
    h
}

/// Save a sim with no extra sections.
pub fn save(sim: &Sim) -> Vec<u8> { save_with(sim, &[]) }

/// Save a sim, then the caller's extra sections (tags must not be one of the four world tags).
pub fn save_with(sim: &Sim, extra: &[Section]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    put_u32(&mut out, VERSION);
    put_u32(&mut out, (KNOWN.len() + extra.len()) as u32);
    section(&mut out, b"WRLD", |w| world_part(w, sim));
    section(&mut out, b"VALY", |w| valley_part(w, &sim.valley));
    section(&mut out, b"ANIM", |w| {
        put_u32(w, sim.animals.len() as u32);
        for a in &sim.animals { animal(w, a); }
        put_u32(w, sim.next_id);
    });
    section(&mut out, b"STAT", |w| stats(w, &sim.stats));
    for s in extra {
        assert!(!KNOWN.contains(&&s.tag), "extra section uses a world tag");
        section(&mut out, &s.tag, |w| w.extend_from_slice(&s.data));
    }
    put_u64(&mut out, sim.state_hash());
    let c = check_word(&out);
    put_u64(&mut out, c);
    out
}

/// Load a sim saved by [`save`]. Extra sections are refused here; use [`load_with`] to get them.
pub fn load(bytes: &[u8]) -> Result<Sim, String> {
    let (sim, extra) = load_with(bytes)?;
    if let Some(s) = extra.first() { return Err(format!("unread section {:?}", String::from_utf8_lossy(&s.tag))); }
    Ok(sim)
}

/// Load a sim and hand back the sections it does not know, in file order.
pub fn load_with(bytes: &[u8]) -> Result<(Sim, Vec<Section>), String> {
    if bytes.len() < 8 + 4 + 4 + 16 { return Err("too short to be a checkpoint".into()); }
    if &bytes[..8] != MAGIC { return Err("not a wildlife checkpoint (wrong magic)".into()); }
    let (body, tail) = bytes.split_at(bytes.len() - 8);
    let want = u64::from_le_bytes(tail.try_into().unwrap());
    if check_word(body) != want { return Err("check word mismatch (damaged or truncated)".into()); }
    let mut r = Reader { b: body, at: 8 };
    let version = r.u32()?;
    if version != VERSION { return Err(format!("unknown version {version}")); }
    let n = r.u32()?;
    if (n as usize) < KNOWN.len() { return Err("missing sections".into()); }
    let mut parts: Vec<(&[u8; 4], &[u8])> = Vec::new();
    let mut extra = Vec::new();
    for k in 0..n as usize {
        let tag: [u8; 4] = r.take(4)?.try_into().unwrap();
        let len = r.u64()?;
        if len > (r.b.len() - r.at) as u64 { return Err("section runs past the end".into()); }
        let data = r.take(len as usize)?;
        if k < KNOWN.len() {
            if &tag != KNOWN[k] { return Err(format!("section {k} is {:?}, wanted {:?}", String::from_utf8_lossy(&tag), String::from_utf8_lossy(KNOWN[k]))); }
            parts.push((KNOWN[k], data));
        } else {
            if KNOWN.contains(&&tag) { return Err("world section repeated".into()); }
            extra.push(Section { tag, data: data.to_vec() });
        }
    }
    let hash = r.u64()?;
    if r.at != r.b.len() { return Err("trailing bytes".into()); }

    let mut w = Reader { b: parts[0].1, at: 0 };
    let seed = w.u64()?;
    let tick = w.u32()?;
    let bits = w.u32()?;
    if bits & 2 != 0 { return Err(format!("unknown switches {bits:#x}")); }
    let sw = Switches { open_edge: bits & 1 != 0, winter: crate::climate::Winter::from_bits(bits >> 2 & 0xffff).ok_or("unknown winter")?, cover: crate::cover::Cover::from_bits(bits >> 18).ok_or("unknown way of hunting")? };
    w.end("WRLD")?;

    let mut v = Reader { b: parts[1].1, at: 0 };
    let valley = read_valley(&mut v)?;
    v.end("VALY")?;

    let mut a = Reader { b: parts[2].1, at: 0 };
    let na = a.u32()?;
    // Each animal is at least 100 bytes: a count past that is a damaged file, not an allocation.
    if na as usize > a.left() / 100 { return Err("animal count runs past the section".into()); }
    let mut animals = Vec::with_capacity(na as usize);
    for _ in 0..na {
        let an = read_animal(&mut a)?;
        if let Some(p) = animals.last() { let p: &Animal = p; if p.id >= an.id { return Err("animals out of id order".into()); } }
        animals.push(an);
    }
    let next_id = a.u32()?;
    a.end("ANIM")?;
    if animals.last().is_some_and(|l| l.id >= next_id) { return Err("next id not past the last animal".into()); }

    let mut s = Reader { b: parts[3].1, at: 0 };
    let stats = read_stats(&mut s)?;
    s.end("STAT")?;

    let mut sim = Sim { broods: Default::default(), seed, tick, valley, animals, next_id, stats, sw, diag: Default::default() };
    // (The day's snow is set at midnight: a file saved on the stroke holds yesterday's until then.)
    sim.set_snow();
    if sim.state_hash() != hash { return Err("state hash mismatch after loading".into()); }
    Ok((sim, extra))
}

// ---- writing ----

fn put_u8(w: &mut Vec<u8>, v: u8) { w.push(v); }
fn put_u16(w: &mut Vec<u8>, v: u16) { w.extend_from_slice(&v.to_le_bytes()); }
fn put_u32(w: &mut Vec<u8>, v: u32) { w.extend_from_slice(&v.to_le_bytes()); }
fn put_i32(w: &mut Vec<u8>, v: i32) { w.extend_from_slice(&v.to_le_bytes()); }
fn put_u64(w: &mut Vec<u8>, v: u64) { w.extend_from_slice(&v.to_le_bytes()); }
fn put_i64(w: &mut Vec<u8>, v: i64) { w.extend_from_slice(&v.to_le_bytes()); }
fn put_mass(w: &mut Vec<u8>, m: &Mass) { for v in m.0 { put_i64(w, v); } }

fn section(out: &mut Vec<u8>, tag: &[u8; 4], f: impl FnOnce(&mut Vec<u8>)) {
    let mut p = Vec::new();
    f(&mut p);
    out.extend_from_slice(tag);
    put_u64(out, p.len() as u64);
    out.extend_from_slice(&p);
}

fn world_part(w: &mut Vec<u8>, sim: &Sim) {
    let Switches { open_edge, winter, cover } = sim.sw;
    put_u64(w, sim.seed);
    put_u32(w, sim.tick);
    put_u32(w, open_edge as u32 | winter.bits() << 2 | crate::cover::Cover::bits(cover) << 18);
}

fn valley_part(w: &mut Vec<u8>, v: &Valley) {
    // Destructured so a new field fails to compile here until the format holds it.
    let Valley { seed, w: vw, h, tiles, carcasses, next_carcass, caches, next_cache, air, books, searched, rabbit_k: _, snow: _ } = v;
    put_u64(w, *seed); put_i32(w, *vw); put_i32(w, *h);
    for t in tiles {
        let Tile { hab, z, veg, reserve, voles, insects, worms, worms_taken, vole_taken, rabbits, rabbit_taken, dung, litter } = t;
        put_u8(w, *hab as u8); put_i32(w, *z);
        for k in veg { put_i64(w, *k); }
        put_i64(w, *reserve); put_i64(w, *voles); put_i64(w, *insects); put_i64(w, *worms); put_i64(w, *worms_taken); put_i64(w, *vole_taken);
        put_i64(w, *rabbits); put_i64(w, *rabbit_taken);
        put_mass(w, dung); put_mass(w, litter);
    }
    put_u32(w, carcasses.len() as u32);
    for c in carcasses {
        let Carcass { id, x, y, species, died, body, start, born, female, animal } = c;
        put_u32(w, *id); put_i32(w, *x); put_i32(w, *y); put_u8(w, *species); put_u32(w, *died); put_mass(w, body); put_i64(w, *start);
        put_u32(w, *born); put_u8(w, *female as u8); put_u32(w, *animal);
    }
    put_u32(w, *next_carcass);
    put_u32(w, caches.len() as u32);
    for c in caches {
        let Cache { id, x, y, owner, cls, made, body } = c;
        put_u32(w, *id); put_i32(w, *x); put_i32(w, *y); put_u32(w, *owner); put_u8(w, *cls); put_u32(w, *made); put_mass(w, body);
    }
    put_u32(w, *next_cache);
    put_i64(w, *air);
    let Books { sun_in, heat_out, edge_in, edge_out, mass0, energy0 } = books;
    put_i64(w, *sun_in); put_i64(w, *heat_out); put_mass(w, edge_in); put_mass(w, edge_out); put_i64(w, *mass0); put_i64(w, *energy0);
    put_u32(w, searched.len() as u32);
    for x in searched { for k in x.s { put_u16(w, k); } put_u32(w, x.at); }
}

fn food(w: &mut Vec<u8>, f: Food) {
    let (t, v) = match f { Food::Tissue(k) => (0, k as u32), Food::Voles => (1, 0), Food::Insects => (2, 0), Food::Carcass(id) => (3, id), Food::Worms => (4, 0), Food::Rabbits => (5, 0), Food::Cache(id) => (6, id) };
    put_u8(w, t); put_u32(w, v);
}

fn intent(w: &mut Vec<u8>, i: Intent) {
    match i {
        Intent::Rest => put_u8(w, 0),
        Intent::Sleep => put_u8(w, 1),
        Intent::Walk { x, y } => { put_u8(w, 2); put_i32(w, x); put_i32(w, y); }
        Intent::Forage { x, y, food: f } => { put_u8(w, 3); put_i32(w, x); put_i32(w, y); food(w, f); }
        Intent::Flee { from_x, from_y, far: i32::MAX } => { put_u8(w, 4); put_i32(w, from_x); put_i32(w, from_y); }
        // (7: only so far. Runs saved before 2 January 2027 have none.)
        Intent::Flee { from_x, from_y, far } => { put_u8(w, 7); put_i32(w, from_x); put_i32(w, from_y); put_i32(w, far); }
        Intent::Chase { target } => { put_u8(w, 5); put_u32(w, target); }
        Intent::Alert => put_u8(w, 6),
    }
}

fn animal(w: &mut Vec<u8>, a: &Animal) {
    let Animal { id, sp, female, born, x, y, gut, absorbed, fat, lean, lean_peak, owed_mj, protein_ug, load, preg, preg_n, preg_due, broods, brood_year, mother, intent: it, moved, phase, heading, wounds } = a;
    put_u32(w, *id); put_u8(w, *sp); put_u8(w, *female as u8); put_u32(w, *born); put_i32(w, *x); put_i32(w, *y);
    put_mass(w, gut); put_mass(w, absorbed); put_i64(w, *fat); put_i64(w, *lean); put_i64(w, *lean_peak); put_i64(w, *owed_mj); put_i64(w, *protein_ug); put_mass(w, load);
    put_mass(w, preg); put_u8(w, *preg_n); put_u32(w, *preg_due); put_u8(w, *broods); put_u32(w, *brood_year);
    put_u8(w, mother.is_some() as u8); put_u32(w, mother.unwrap_or(0));
    intent(w, *it);
    put_i32(w, *moved); put_u16(w, *phase); put_i32(w, *heading); put_u8(w, *wounds);
}

fn stats(w: &mut Vec<u8>, s: &Stats) {
    let Stats { births, deaths, arrived, left, kills } = s;
    for v in births { put_u32(w, *v); }
    for row in deaths { for v in row { put_u32(w, *v); } }
    for v in arrived.iter().chain(left).chain(kills) { put_u32(w, *v); }
}

// ---- reading ----

struct Reader<'a> { b: &'a [u8], at: usize }
impl<'a> Reader<'a> {
    fn left(&self) -> usize { self.b.len() - self.at }
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if n > self.left() { return Err("truncated".into()); }
        let s = &self.b[self.at..self.at + n]; self.at += n; Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> { Ok(self.take(1)?[0]) }
    fn u16(&mut self) -> Result<u16, String> { Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap())) }
    fn u32(&mut self) -> Result<u32, String> { Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
    fn i32(&mut self) -> Result<i32, String> { Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
    fn u64(&mut self) -> Result<u64, String> { Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap())) }
    fn i64(&mut self) -> Result<i64, String> { Ok(i64::from_le_bytes(self.take(8)?.try_into().unwrap())) }
    fn bool(&mut self) -> Result<bool, String> { match self.u8()? { 0 => Ok(false), 1 => Ok(true), v => Err(format!("bad bool {v}")) } }
    fn mass(&mut self) -> Result<Mass, String> { let mut m = Mass::ZERO; for k in 0..SUBS { m.0[k] = self.i64()?; } Ok(m) }
    fn species(&mut self) -> Result<u8, String> { let s = self.u8()?; if s as usize >= crate::species::ALL.len() { return Err(format!("bad species {s}")); } Ok(s) }
    fn end(&self, what: &str) -> Result<(), String> { if self.at != self.b.len() { return Err(format!("{what}: bytes left over")); } Ok(()) }
}

fn read_valley(r: &mut Reader) -> Result<Valley, String> {
    let seed = r.u64()?;
    let (w, h) = (r.i32()?, r.i32()?);
    if w <= 0 || h <= 0 { return Err("bad valley size".into()); }
    const TILE_BYTES: usize = 1 + 4 + 8 * NT + 8 * 8 + 8 * SUBS * 2;
    let n = (w as u64) * (h as u64);
    if n > (r.left() / TILE_BYTES) as u64 { return Err("tiles run past the section".into()); }
    let mut tiles = Vec::with_capacity(n as usize);
    for _ in 0..n {
        let hab: Habitat = *HABITATS.get(r.u8()? as usize).ok_or("bad habitat")?;
        let z = r.i32()?;
        let mut veg = [0i64; NT];
        for k in veg.iter_mut() { *k = r.i64()?; }
        let (reserve, voles, insects, worms, worms_taken, vole_taken) = (r.i64()?, r.i64()?, r.i64()?, r.i64()?, r.i64()?, r.i64()?);
        let (rabbits, rabbit_taken) = (r.i64()?, r.i64()?);
        let (dung, litter) = (r.mass()?, r.mass()?);
        tiles.push(Tile { hab, z, veg, reserve, voles, insects, worms, worms_taken, vole_taken, rabbits, rabbit_taken, dung, litter });
    }
    let nc = r.u32()?;
    if nc as usize > r.left() / 66 { return Err("carcasses run past the section".into()); }
    let mut carcasses = Vec::with_capacity(nc as usize);
    for _ in 0..nc {
        let (id, x, y) = (r.u32()?, r.i32()?, r.i32()?);
        // (A rabbit's is `world::RABBIT_BODY`, past the species with minds.)
        let species = r.u8()?;
        if species as usize > crate::species::ALL.len() { return Err(format!("bad species {species}")); }
        let died = r.u32()?;
        let body = r.mass()?;
        let start = r.i64()?;
        let born = r.u32()?;
        let female = r.bool()?;
        let animal = r.u32()?;
        carcasses.push(Carcass { id, x, y, species, died, body, start, born, female, animal });
    }
    let next_carcass = r.u32()?;
    let ncache = r.u32()?;
    if ncache as usize > r.left() / 53 { return Err("caches run past the section".into()); }
    let mut caches = Vec::with_capacity(ncache as usize);
    for _ in 0..ncache {
        let (id, x, y, owner) = (r.u32()?, r.i32()?, r.i32()?, r.u32()?);
        let cls = r.u8()?;
        if cls as usize >= crate::sim::NDIAG { return Err(format!("bad cache food {cls}")); }
        let made = r.u32()?;
        let body = r.mass()?;
        caches.push(Cache { id, x, y, owner, cls, made, body });
    }
    let next_cache = r.u32()?;
    let air = r.i64()?;
    let books = Books { sun_in: r.i64()?, heat_out: r.i64()?, edge_in: r.mass()?, edge_out: r.mass()?, mass0: r.i64()?, energy0: r.i64()? };
    let ns = r.u32()? as usize;
    if ns != 0 && ns != tiles.len() { return Err("searched shares don't fit the valley".into()); }
    let mut searched = Vec::with_capacity(ns);
    for _ in 0..ns {
        let mut s = [0u16; crate::world::NS];
        for k in s.iter_mut() { *k = r.u16()?; if *k > 1000 { return Err("searched share past 1000".into()); } }
        searched.push(Searched { s, at: r.u32()? });
    }
    let rabbit_k = crate::world::rabbit_k(&tiles, w, h);
    Ok(Valley { seed, w, h, tiles, carcasses, next_carcass, caches, next_cache, air, books, searched, rabbit_k, snow: Default::default() })
}

fn read_food(r: &mut Reader) -> Result<Food, String> {
    let t = r.u8()?; let v = r.u32()?;
    Ok(match t {
        0 if (v as usize) < NT => Food::Tissue(v as u8),
        1 if v == 0 => Food::Voles,
        2 if v == 0 => Food::Insects,
        3 => Food::Carcass(v),
        4 if v == 0 => Food::Worms,
        5 if v == 0 => Food::Rabbits,
        6 => Food::Cache(v),
        _ => return Err(format!("bad food {t}/{v}")),
    })
}

fn read_intent(r: &mut Reader) -> Result<Intent, String> {
    Ok(match r.u8()? {
        0 => Intent::Rest,
        1 => Intent::Sleep,
        2 => Intent::Walk { x: r.i32()?, y: r.i32()? },
        3 => Intent::Forage { x: r.i32()?, y: r.i32()?, food: read_food(r)? },
        4 => Intent::Flee { from_x: r.i32()?, from_y: r.i32()?, far: i32::MAX },
        7 => { let (from_x, from_y, far) = (r.i32()?, r.i32()?, r.i32()?); if !(0..i32::MAX).contains(&far) { return Err(format!("a flight of {far} cm")); } Intent::Flee { from_x, from_y, far } }
        5 => Intent::Chase { target: r.u32()? },
        6 => Intent::Alert,
        t => return Err(format!("bad intent {t}")),
    })
}

fn read_animal(r: &mut Reader) -> Result<Animal, String> {
    let id = r.u32()?; let sp = r.species()?; let female = r.bool()?; let born = r.u32()?;
    let (x, y) = (r.i32()?, r.i32()?);
    let gut = r.mass()?; let absorbed = r.mass()?;
    let (fat, lean, lean_peak, owed_mj, protein_ug) = (r.i64()?, r.i64()?, r.i64()?, r.i64()?, r.i64()?);
    let load = r.mass()?; let preg = r.mass()?; let preg_n = r.u8()?; let preg_due = r.u32()?; let broods = r.u8()?; let brood_year = r.u32()?;
    let has_mother = r.bool()?; let m = r.u32()?;
    if !has_mother && m != 0 { return Err("mother id without a mother".into()); }
    let mother = has_mother.then_some(m);
    let intent = read_intent(r)?;
    let moved = r.i32()?; let phase = r.u16()?; let heading = r.i32()?; let wounds = r.u8()?;
    Ok(Animal { id, sp, female, born, x, y, gut, absorbed, fat, lean, lean_peak, owed_mj, protein_ug, load, preg, preg_n, preg_due, broods, brood_year, mother, intent, moved, phase, heading, wounds })
}

fn read_stats(r: &mut Reader) -> Result<Stats, String> {
    let mut s = Stats::default();
    for v in s.births.iter_mut() { *v = r.u32()?; }
    for row in s.deaths.iter_mut() { for v in row.iter_mut() { *v = r.u32()?; } }
    for v in s.arrived.iter_mut().chain(s.left.iter_mut()).chain(s.kills.iter_mut()) { *v = r.u32()?; }
    Ok(s)
}

// ---- runs with minds: the `BRN1` section ----
//
// A run with [`MindBrain`] is saved as the sim's four sections and one `BRN1` section holding the
// brain: everything in it that affects a future tick, written with the mind lab's own checkpoint
// code (`fv_mind_lab::long::ck`, zig-zag varints, the same `Ck` description that saves and loads
// the mind lab's village minds). The payload, in order:
//
// - format `BRAIN_FORMAT` (20: what each has just run, and which kinds it is used to and how near, with what it fears, `fright_ck`, so that 19 with `fright` on isn't read; 19: the switch `fright`, and with it what each roe and hare fears, `fright_ck`, `memo_ck` and `looks_ck`; 18: the switch `keepseen`; 17: which law of sleep, `SleepLaw`; 16: the switch `coverground`, and with it each fox's legs, `legs_ck`; 15: the switches `thinfood` and `newground`, and with the second each mind's grounds, `ground_ck`; 14: a fourth foraging switch, `starveawake`; 14 and 13 are still read, without them; 13: the mind's own `night_at` and `night_part` in its part, in place of 11; 12: the foraging switches, and when each empty place was noted with how long such a note is held; 11: when it last filed its day; 10: the rate it expects is the mind's, `forage_ck`; 9: the tick each feeding ground was last fed at, `lately`, the mind's `nap_last`, and in its own part its sleep debt, `eat_nogain` and `nogain_last`, the average rate, and no `searched`; there was no 8; 7: `searched`; 6: `awake` and `roosting`; 5: nine food kinds in the patch cache, remembered caches, and this
//   length), then the length in bytes of everything after it;
// - the patch cache (`Patches`: a derived cache, but a stale one, refreshed a slice per tick, so
//   what it holds now changes what minds see): present `0/1`, then pw, ph, per patch the best tile
//   and amount of each of 9 food kinds (format 5; 8 in format 4, 5 before), cover, water, far cover, and the round-robin cursor `next`;
// - the measures thinks, idles, nights, and the obituaries (id, cause, last reason);
// - the minds, in id order, each: id, species, temperament (reactivity, aggression), `who`; the
//   `Mind` read into place (`Ck for Mind`: overlay, fast weights, state, places, expectations,
//   episodes, plan, buffered senses, `every`/`phase`/`cont`/`last_think` and the rest); then the
//   fields that `Ck` skips because the mind lab's village runs rebuild them from their spec: the
//   12 `Config` switches the wild layer turns on, `found_empty`, `life_h`, `seeing`, `fast`; then
//   the wild layer's own: `last_seen`, `eating`, `sated`, `slept_from`, `awake`, `roosting`, `fed`,
//   `quest`, and (format 5) `caches`.
//
// Not saved: the spatial index, its tick and the scratch buffers (rebuilt on the first decide of
// the next tick: a save is always between ticks, so the index is always stale then), the species'
// founding graphs (rebuilt, shared), and each mind's compiled link cache (the mind lab drops it on
// loading too: derived from the overlay, rebuilt on the next think).

use crate::brain::{wild_species_v, MindBrain, Patches, Wild};
use crate::sim::Cause;
use fv_mind_lab::long::ck::{Ck, Cx};
use fv_mind_lab::mind::{Mind, Temperament};
use fv_mind_lab::store::Runtime;

/// The tag of the brain's section.
pub const BRAIN_TAG: [u8; 4] = *b"BRN1";
/// The `BRN1` payload's own format number.
pub const BRAIN_FORMAT: i64 = 20;
/// The oldest format this version reads.
pub const BRAIN_FORMAT_OLDEST: i64 = 13;

const CAUSES: [Cause; 5] = [Cause::Hunger, Cause::Age, Cause::Killed, Cause::Left, Cause::Other];

/// Save a run: the sim and its brain (every animal's mind).
pub fn save_run(sim: &Sim, brain: &MindBrain) -> Vec<u8> {
    save_with(sim, &[Section { tag: BRAIN_TAG, data: brain_bytes(brain) }])
}

/// Load a run saved by [`save_run`]: the sim and its brain, ready to step on exactly as the run
/// that never stopped.
pub fn load_run(bytes: &[u8]) -> Result<(Sim, MindBrain), String> {
    let (sim, extra) = load_with(bytes)?;
    let [s] = &extra[..] else { return Err(format!("wanted one brain section, found {}", extra.len())) };
    if s.tag != BRAIN_TAG { return Err(format!("unknown section {:?}", String::from_utf8_lossy(&s.tag))); }
    let brain = read_brain(&sim, &s.data)?;
    Ok((sim, brain))
}

/// A hash over every mind (`Mind::state_hash` of each, with its id, in id order) and the wild
/// layer's own per-animal state.
pub fn minds_hash(brain: &MindBrain) -> u64 {
    let mut h = fv_mind_lab::rng::StateHasher::new(0xb4a1_0001);
    use std::hash::Hasher;
    for w in &brain.minds {
        h.write_u32(w.id);
        h.write_u64(w.mind.state_hash());
        let mut c = Cx::writer();
        if w.mind.cfg.fright.is_some() { fv_mind_lab::fright::looks_ck(&mut w.looks.clone(), &mut c, u32::MAX); }
        let (mut ls, mut e, mut sa, mut sf, mut aw, mut ro, mut fd, mut la, mut q, mut ca) = (w.last_seen.clone(), w.eating, w.sated, w.slept_from, w.awake, w.roosting, w.fed.clone(), w.lately.clone(), w.quest, w.caches.clone());
        ls.ck(&mut c); e.ck(&mut c); sa.ck(&mut c); sf.ck(&mut c); aw.ck(&mut c); ro.ck(&mut c); fd.ck(&mut c); la.ck(&mut c); q.ck(&mut c); ca.ck(&mut c);
        h.write(&c.buf);
    }
    h.finish()
}

/// The `BRN1` payload of a brain.
pub fn brain_bytes(brain: &MindBrain) -> Vec<u8> {
    let mut c = Cx::writer();
    let mut bounded = brain.bounded; bounded.ck(&mut c);
    let mut forage = brain.forage; switches_ck(&mut forage, BRAIN_FORMAT, &mut c);
    let mut p = brain.patches.clone();
    p.is_some().ck(&mut c);
    if let Some(p) = p.as_mut() { patches_ck(p, &mut c); }
    let (mut t, mut i, mut n) = (brain.thinks, brain.idles, brain.nights);
    t.ck(&mut c); i.ck(&mut c); n.ck(&mut c);
    c.len(brain.obits.len());
    for (id, cause, why) in &brain.obits {
        let mut id = *id; id.ck(&mut c);
        c.v(CAUSES.iter().position(|x| x == cause).unwrap() as i64);
        let mut why = why.clone(); why.ck(&mut c);
    }
    c.len(brain.minds.len());
    for w in &brain.minds {
        let mut id = w.id; id.ck(&mut c);
        // The species is not a field of the mind: it is the species whose founding graph it has.
        let mut sp = (0..8u8).find(|&k| std::sync::Arc::ptr_eq(&wild_species_v(k).species.base, &w.mind.store.base)).expect("a wild species' mind");
        sp.ck(&mut c);
        let mut t = w.mind.temperament; t.ck(&mut c);
        let mut who = w.mind.who; who.ck(&mut c);
        let mut m = w.mind.map_store(w.mind.store.clone());
        mind_ck(&mut m, &mut c);
        fright_ck(&mut m, &mut w.looks.clone(), u32::MAX, &mut c);
        let (mut ls, mut e, mut sa, mut sf, mut aw, mut ro, mut fd, mut la, mut q, mut ca) = (w.last_seen.clone(), w.eating, w.sated, w.slept_from, w.awake, w.roosting, w.fed.clone(), w.lately.clone(), w.quest, w.caches.clone());
        ls.ck(&mut c); e.ck(&mut c); sa.ck(&mut c); sf.ck(&mut c); aw.ck(&mut c); ro.ck(&mut c); fd.ck(&mut c); la.ck(&mut c); q.ck(&mut c); ca.ck(&mut c);
    }
    // (Format 5: the format, then the length of what follows, so a cut or lengthened section is
    // refused before any mind is read: the mind lab's reader can panic on a mind cut short.)
    let mut h = Cx::writer();
    h.v(BRAIN_FORMAT);
    h.v(c.buf.len() as i64);
    h.buf.extend_from_slice(&c.buf);
    h.buf
}

fn patches_ck(p: &mut Patches, c: &mut Cx) {
    let Patches { pw, ph, best, cover, water, far_cover, next } = p;
    pw.ck(c); ph.ck(c); best.ck(c); cover.ck(c); water.ck(c); far_cover.ck(c); next.ck(c);
}

fn switches_ck(f: &mut crate::brain::Forage, format: i64, c: &mut Cx) {
    let crate::brain::Forage { food_by_edible, empty_fade, harm_walk, starve_awake, thin_food, new_ground, quarter, sleep, keep_seen, fright } = f;
    food_by_edible.ck(c); empty_fade.ck(c); harm_walk.ck(c);
    if format >= 14 { starve_awake.ck(c); }
    if format >= 15 { thin_food.ck(c); new_ground.ck(c); }
    if format >= 16 { quarter.ck(c); }
    if format >= 17 {
        use crate::brain::SleepLaw::*;
        *sleep = match c.v(*sleep as i64) { 0 => Off, 1 => Mice, 2 => People, k => { c.fail(&format!("unknown law of sleep {k}")); Off } };
    }
    if format >= 18 { keep_seen.ck(c); }
    if format >= 19 { fright.ck(c); }
}

/// A mind: what the mind lab's `Ck` writes, then what it skips that changes in a wild run or
/// that the wild layer sets.
fn mind_ck(m: &mut Mind<Runtime>, c: &mut Cx) {
    m.ck(c);
    let f = &mut m.cfg;
    for x in [&mut f.desperate, &mut f.desperate_rest, &mut f.empty_memory, &mut f.judge_by_sight, &mut f.dark_no_evidence, &mut f.exhausted_sleeps,
        &mut f.lethal_wakes, &mut f.absence_by_sight, &mut f.search_near, &mut f.search_wanted, &mut f.harm1, &mut f.harm2] { x.ck(c); }
    m.found_empty.ck(c);
    // (When each was noted, and how long such a note is held, `mind::Config::empty_fade`: format 13. Its season stays unset in animals.)
    m.empty_at.ck(c); m.fade_h.ck(c); m.fade_kind.ck(c); m.fade_now.ck(c);
    m.life_h.ck(c);
    // (What it felt at its last think, which wakes a paced sleeper: format 8.)
    m.nap_last.ck(c);
    // (What it expects of its ground, `mind::Config::forage`: format 10.)
    fv_mind_lab::long::ck::forage_ck(m, c);
    // (The grounds it knows, only with `mind::Config::new_ground`: format 15.)
    if m.cfg.new_ground.is_some() { fv_mind_lab::long::ck::ground_ck(m, c); }
    // (The legs it hunts by, only with `mind::Config::quarter`: format 16.)
    if m.cfg.quarter.is_some() { fv_mind_lab::long::ck::legs_ck(m, c); }
    m.seeing.sight.ck(c); m.seeing.unclear.ck(c);
    let fv_mind_lab::mind::Fast { on, season, disgust, outcome, v3, time, day, time_act, time_sal, v4, both } = &mut m.fast;
    on.ck(c); season.ck(c); disgust.ck(c); outcome.ck(c); v3.ck(c); time.ck(c); day.ck(c); time_act.ck(c); time_sal.ck(c); v4.ck(c); both.ck(c);
    if c.reading && !c.bad() { if let Err(why) = fv_mind_lab::long::sound::beside(m, c.now) { c.fail(why); } }
}

/// What it fears, only with `mind::Config::fright` (format 19): what it holds ready, what it learnt of each kind, and its last looks. `now`: the time
/// of the save in seconds, which nothing it remembers may be later than.
fn fright_ck(m: &mut Mind<Runtime>, looks: &mut fv_mind_lab::fright::Looks, now: u32, c: &mut Cx) {
    if m.cfg.fright.is_none() { return; }
    fv_mind_lab::fright::fright_ck(m, c, now);
    fv_mind_lab::memo::memo_ck(m, c, now);
    fv_mind_lab::fright::looks_ck(looks, c, now);
}

fn read_brain(sim: &Sim, data: &[u8]) -> Result<MindBrain, String> {
    let mut c = Cx::reader(data.to_vec());
    c.now = sim.tick;
    let bad = |c: &Cx| -> Result<(), String> { match c.error() { Some(e) => Err(format!("brain section: {e}")), None => Ok(()) } };
    let format = c.v(0);
    if !(BRAIN_FORMAT_OLDEST..=BRAIN_FORMAT).contains(&format) { bad(&c)?; return Err(format!("brain section: format {format}, but this version reads only formats {BRAIN_FORMAT_OLDEST} to {BRAIN_FORMAT}")); }
    let n = c.v(0);
    bad(&c)?;
    if n < 0 || n as usize != data.len() - c.pos { return Err("brain section: length doesn't match".into()); }
    let mut b = MindBrain::new();
    b.bounded.ck(&mut c);
    switches_ck(&mut b.forage, format, &mut c);
    if format == 19 && b.forage.fright { return Err("brain section: a run of the trial `fright` from 1 January 2027, before what an animal has run was kept".into()); }
    let mut has = false; has.ck(&mut c);
    if has {
        let mut p = Patches::default();
        patches_ck(&mut p, &mut c);
        bad(&c)?;
        let (pw, ph) = ((sim.valley.w + crate::brain::PATCH - 1) / crate::brain::PATCH, (sim.valley.h + crate::brain::PATCH - 1) / crate::brain::PATCH);
        let n = (pw * ph) as usize;
        if p.pw != pw || p.ph != ph || p.best.len() != n || p.cover.len() != n || p.water.len() != n || p.far_cover.len() != n || p.next >= n {
            return Err("brain section: patch cache doesn't fit the valley".into());
        }
        let tiles = sim.valley.tiles.len() as u32;
        if p.best.iter().any(|b| b.iter().any(|&(t, _)| t >= tiles)) || p.far_cover.iter().any(|f| f.is_some_and(|q| q as usize >= n)) {
            return Err("brain section: patch cache out of range".into());
        }
        b.patches = Some(p);
    }
    b.thinks.ck(&mut c); b.idles.ck(&mut c); b.nights.ck(&mut c);
    let n = c.len(0);
    for _ in 0..n {
        let mut id = 0u32; id.ck(&mut c);
        let k = c.v(0);
        let mut why = String::new(); why.ck(&mut c);
        bad(&c)?;
        let cause = *CAUSES.get(k as usize).filter(|_| k >= 0).ok_or("brain section: unknown cause")?;
        b.obits.push((id, cause, why));
    }
    let n = c.len(0);
    bad(&c)?;
    for _ in 0..n {
        let mut id = 0u32; id.ck(&mut c);
        let mut sp = 0u8; sp.ck(&mut c);
        let mut t = Temperament { reactivity: 0, aggression: 0 }; t.ck(&mut c);
        let mut who = 0u64; who.ck(&mut c);
        bad(&c)?;
        if sp >= 8 { return Err("brain section: unknown species variant".into()); }
        if b.minds.last().is_some_and(|w: &Wild| w.id >= id) { return Err("brain section: minds out of id order".into()); }
        match sim.index_of(id) {
            Some(i) if sim.animals[i].sp == sp % 4 && (sp >= 4) == b.bounded => {}
            Some(_) => return Err(format!("brain section: mind {id} is of another species than its animal")),
            None => return Err(format!("brain section: mind {id} has no living animal")),
        }
        let ws = wild_species_v(sp);
        let mut m = Mind::new(&ws.species, t, who);
        // (Before it is read: some of them say what is in its own part.)
        crate::brain::settings(&mut m.cfg, b.bounded, b.forage, sp % 4);
        crate::brain::born_wary(&mut m, sp % 4);
        mind_ck(&mut m, &mut c);
        let mut looks = Default::default();
        fright_ck(&mut m, &mut looks, crate::brain::clock_s(sim.tick), &mut c);
        let mut w = Wild { id, mind: m, looks, last_seen: vec![], eating: None, sated: false, slept_from: None, awake: 0, roosting: false, fed: vec![], lately: vec![], quest: None, caches: vec![] };
        w.last_seen.ck(&mut c); w.eating.ck(&mut c); w.sated.ck(&mut c); w.slept_from.ck(&mut c); w.awake.ck(&mut c); w.roosting.ck(&mut c); w.fed.ck(&mut c); w.lately.ck(&mut c); w.quest.ck(&mut c); w.caches.ck(&mut c);
        bad(&c)?;
        let (gw, gh) = ((sim.valley.w + crate::brain::PATCH - 1) / crate::brain::PATCH, (sim.valley.h + crate::brain::PATCH - 1) / crate::brain::PATCH);
        let g = &w.mind.ground;
        if g.known.iter().chain(&g.looked).map(|e| (e.0, e.1)).chain(g.trip).any(|(x, y)| x >= gw || y >= gh) { return Err(format!("brain section: mind {id} remembers ground outside the valley")); }
        if b.forage.sleep_times(sp % 4).is_some() && w.awake > 1_000_000 { return Err(format!("brain section: mind {id} needs more sleep than there is")); }
        // (What its layer keeps beside the mind: nothing from after the save, outside the valley or past what it could hold.)
        let fits = w.fed.iter().chain(&w.lately).all(|e| e.0 < (gw * gh) as u32 && e.1 >= 0 && e.2 <= sim.tick)
            && w.fed.len() <= crate::brain::FED_MAX && w.lately.len() <= crate::brain::LATELY_MAX && w.slept_from.is_none_or(|t| t <= sim.tick);
        if !fits { return Err(format!("brain section: mind {id} remembers feeding or sleep that can't have been")); }
        let inside = |x: i32, y: i32| (0..=sim.valley.width_cm()).contains(&x) && (0..=sim.valley.height_cm()).contains(&y);
        if !w.caches.iter().map(|c| (c.1, c.2)).chain(w.quest).all(|(x, y)| inside(x, y)) { return Err(format!("brain section: mind {id} remembers a spot outside the valley")); }
        if w.eating.is_some_and(|e| e.kind as usize >= w.mind.kinds.len()) { return Err(format!("brain section: mind {id} is eating an unknown kind of thing")); }
        if w.mind.temperament != t || w.mind.who != who { return Err(format!("brain section: mind {id} disagrees with its header")); }
        b.minds.push(w);
    }
    bad(&c)?;
    if !c.at_end() { return Err("brain section: bytes left over".into()); }
    Ok(b)
}
