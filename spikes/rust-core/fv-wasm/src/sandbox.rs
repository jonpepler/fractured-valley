//! The browser sandbox's engine side: a world of a chosen size, player
//! tools that enter as engine commands (so they are deterministic and
//! booked), and what the page shows (stats, a compact view per tick).
//!
//! Everything a tool does is a [`Command`] scheduled for the next tick to
//! run, in the order the tools were used. Replaying the same tools on the
//! same ticks gives the same hashes.

use fv_core::cell::{Cell, BOND_X, BOND_Y, BOND_Z};
use fv_core::rad::Sky;
use fv_core::sim::{Command, Fill, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::view::{View, Viewer, AIR, SOLID};
use fv_core::world::{World, BRICK_CELLS};
use wasm_bindgen::prelude::*;

/// The sandbox's own part of a save, in the checkpoint's extension slot.
const SBX_TAG: u32 = u32::from_le_bytes(*b"SBX1");
/// How wide a generated valley may be, metres: the page offers 25 to 256 m
/// (`index.html`'s widths, and `&metres=` for any), and 8 m is the least
/// that holds a valley (`Sandbox::generated_in`). A save is read only within
/// it too.
const VALLEY_METRES: std::ops::RangeInclusive<u32> = 8..=256;

/// Whether a peer's generated world could be a valley the page makes
/// (`valley::build_in`), from its generator's parameters, corner and size,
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

/// The version of the sandbox's own state in a save: 3 since rot is saved.
const SBX_VERSION: u8 = 3;

/// A sandbox save around the engine's checkpoint: `FVSB`, version 1 (u8),
/// the checkpoint's length (u64) and its FNV-1a digest (u64), then the
/// checkpoint. Read back only whole and unchanged: any byte changed or cut
/// is refused before the checkpoint is read (each step of FNV-1a is a
/// bijection of its state, so a change in any one byte always shows).
///
/// Version 2, written when the page has said which build it is
/// ([`Sandbox::set_build`]), is the same with the build's id (32 bytes: the
/// SHA-256 of the WebAssembly module the page loaded) before the
/// checkpoint; the length and digest then cover the id and the checkpoint.
/// The id is information only: a save loads whatever id it holds, and
/// version 1 (no id) still loads.
fn frame(c: &[u8], build: Option<&[u8; 32]>) -> Vec<u8> {
    let mut body = Vec::with_capacity(c.len() + 32);
    if let Some(id) = build { body.extend_from_slice(id) }
    body.extend_from_slice(c);
    let mut o = Vec::with_capacity(body.len() + 21);
    o.extend_from_slice(b"FVSB");
    o.push(if build.is_some() { 2 } else { 1 });
    o.extend_from_slice(&(body.len() as u64).to_le_bytes());
    o.extend_from_slice(&fnv(&body).to_le_bytes());
    o.extend_from_slice(&body);
    o
}

/// A sandbox save's checkpoint, and the build id it was saved with (version
/// 2), whole and unchanged (see [`frame`]).
fn unframe(b: &[u8]) -> Result<(Option<[u8; 32]>, &[u8]), String> {
    let word = |at: usize| b.get(at..at + 8).and_then(|w| <[u8; 8]>::try_from(w).ok()).map(u64::from_le_bytes);
    let (Some(magic), Some(&version), Some(n), Some(digest), Some(body)) = (b.get(..4), b.get(4), word(5), word(13), b.get(21..)) else { return Err("not a sandbox save".into()) };
    if magic != b"FVSB" { return Err("not a sandbox save".into()) }
    if version != 1 && version != 2 { return Err("a sandbox save of another version".into()) }
    if n != body.len() as u64 { return Err(format!("a sandbox save of {} bytes where {n} were saved", body.len())) }
    if fnv(body) != digest { return Err("a sandbox save changed since it was saved".into()) }
    if version == 1 { return Ok((None, body)) }
    let (Some(id), Some(c)) = (body.get(..32).and_then(|w| <[u8; 32]>::try_from(w).ok()), body.get(32..)) else { return Err("a sandbox save cut short in its build id".into()) };
    Ok((Some(id), c))
}

/// A build id as the page gives it: 64 lowercase hex digits.
fn build_of_hex(hex: &str) -> Result<[u8; 32], String> {
    let b = hex.as_bytes();
    if b.len() != 64 { return Err("a build id is 64 hex digits".into()) }
    let digit = |c: u8| match c { b'0'..=b'9' => Some(c - b'0'), b'a'..=b'f' => Some(c - b'a' + 10), _ => None };
    let mut id = [0u8; 32];
    for (i, pair) in b.chunks_exact(2).enumerate() {
        let (Some(hi), Some(lo)) = (digit(pair[0]), digit(pair[1])) else { return Err("a build id is lowercase hex digits".into()) };
        id[i] = hi << 4 | lo;
    }
    Ok(id)
}

fn hex_of_build(id: &[u8; 32]) -> String { id.iter().map(|x| format!("{x:02x}")).collect() }

fn fnv(b: &[u8]) -> u64 { b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x0100_0000_01b3)) }

/// A flat patch: stone, soil, then grass on top (the ground at z = 5), any
/// size, under the afternoon sun.
pub fn flat(nx: usize, ny: usize, nz: usize, seed: u64) -> World {
    let mut w = World::new(nx, ny, nz, seed, celsius(15));
    let subs = w.subs.clone();
    let t = celsius(15);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 900, t, &subs);
    let top = 4.min(w.nz.saturating_sub(4));
    for y in 0..w.ny { for x in 0..w.nx {
        for z in 0..top { w.set(x, y, z, if z + 2 < top { stone } else { soil }) }
        w.set(x, y, top, grass);
    }}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

/// The scenes a sandbox can start from. `n`×`n`×`nz` for the square ones.
pub fn scene(name: &str, nx: usize, ny: usize, nz: usize, seed: u64) -> Result<Sim, String> {
    match name {
        "ground" => Ok(Sim::new(flat(nx, ny, nz, seed), Sky::afternoon())),
        "campfire" => {
            if nx != ny || nx < 16 || nz < 16 { return Err("campfire needs x = y ≥ 16 and z ≥ 16".into()) }
            let f = fv_core::scene::campfire(nx, nz);
            let mut sim = Sim::new(f.world, Sky::afternoon());
            for t in 0..200 {
                for (i, p) in f.torch.iter().enumerate() {
                    sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: p.0 as u16, y: p.1 as u16, z: p.2 as u16, energy: joules(250) } });
                }
            }
            Ok(sim)
        }
        "valley" => {
            if nx != ny || nx < 32 || nz < 32 { return Err("valley needs x = y ≥ 32 and z ≥ 32".into()) }
            Ok(crate::scenario(seed, nx, nz, 200))
        }
        s => Err(format!("unknown scene {s}")),
    }
}

/// What a tool puts in a cell, as the page names it.
pub fn fill_of(kind: &str, substance: u8, bonds: u8, um: u32) -> Result<Fill, String> {
    Ok(match kind {
        "air" => Fill::Air,
        "solid" => {
            if substance == NONE || substance as usize >= table().len() { return Err(format!("no substance {substance}")) }
            // Moisture as the scenes use it: dry enough to burn, damp soil.
            let moisture = match substance { SOIL => 150, GRASS => 900, LEAVES => 1400, WOOD => 120, KINDLING => 80, MOSS => 8_000, BRICK => 10, MORTAR => 20, STONE => 2, _ => 0 };
            Fill::Solid { substance, moisture, bonds }
        }
        "water" => Fill::Water { um },
        k => return Err(format!("unknown fill {k}")),
    })
}

/// The compact view a worker sends the page each tick (little-endian):
///
/// ```text
/// "FVV4", nx, ny, nz (u32), tick (u64)
/// colours: count (u32), then rgb bytes
/// every cell, x fastest, in runs: count of runs (u32), then per run kind
///   (u8), substance (u8), length (LEB128)
/// seen cells: count (u32), then per cell the gap from the last one's index
///   (LEB128; the first counts from −1), char, left, sparse (u8), and the
///   numbers below
/// pieces: count (u32), then position[3] (f32), kind, substance, char,
///   left, sparse (u8), and the numbers
/// the numbers: light[3], glow[3] (W/m², u16 on a log scale, see
///   `quant::light_q`), soot, mist, temp_c, water_mm (IEEE half floats),
///   and the sky's share of the light (u8, 0 … 255 for 0 … 1)
/// ```
///
/// A cell is "seen" if a camera turned any way could see it: it isn't air
/// and one of its sides (not the bottom) is open, or it's air or a tuft
/// with smoke or light of its own. Other cells keep only kind and substance.
pub mod view_wire {
    use super::*;

    pub const MAGIC: &[u8; 4] = b"FVV4";

    fn floats(o: &mut Vec<u8>, c: &fv_core::view::ViewCell) {
        for &v in c.light.iter().chain(&c.glow) { o.extend_from_slice(&crate::quant::light_q(v).to_le_bytes()) }
        for v in [c.soot, c.mist, c.temp_c, c.water_mm] { o.extend_from_slice(&crate::quant::half(v).to_le_bytes()) }
        o.push((c.sky.clamp(0.0, 1.0) * 255.0).round() as u8);
    }

    fn leb(o: &mut Vec<u8>, mut v: u32) {
        loop { let b = (v & 0x7f) as u8; v >>= 7; if v == 0 { o.push(b); break } o.push(b | 0x80) }
    }

    pub fn seen(v: &View, x: usize, y: usize, z: usize) -> bool {
        let i = (z * v.ny + y) * v.nx + x;
        let c = &v.cells[i];
        let solid = |x: i64, y: i64, z: i64| x >= 0 && y >= 0 && z >= 0 && (x as usize) < v.nx && (y as usize) < v.ny && (z as usize) < v.nz && v.cells[((z as usize) * v.ny + y as usize) * v.nx + x as usize].kind == SOLID;
        let (xi, yi, zi) = (x as i64, y as i64, z as i64);
        if c.kind != AIR && (!solid(xi + 1, yi, zi) || !solid(xi - 1, yi, zi) || !solid(xi, yi + 1, zi) || !solid(xi, yi - 1, zi) || !solid(xi, yi, zi + 1)) { return true }
        c.kind != SOLID && (c.soot > 0.02 || c.mist > 0.5 || c.glow.iter().sum::<f32>() > 0.0)
    }

    pub fn encode(v: &View) -> Vec<u8> {
        let n = v.nx * v.ny * v.nz;
        // A power of two: see `valley::Valley::view`.
        let mut o = Vec::with_capacity((64 + n / 8 + n / 4 * 25).next_power_of_two());
        o.extend_from_slice(MAGIC);
        for d in [v.nx, v.ny, v.nz] { o.extend_from_slice(&(d as u32).to_le_bytes()) }
        o.extend_from_slice(&v.tick.to_le_bytes());
        o.extend_from_slice(&(v.colours.len() as u32).to_le_bytes());
        for c in &v.colours { o.extend_from_slice(c) }
        // Kind and substance in runs (most of a box is air or buried).
        let runs_at = o.len();
        o.extend_from_slice(&0u32.to_le_bytes());
        let mut runs = 0u32;
        let mut k = 0;
        while k < v.cells.len() {
            let (kind, sub) = (v.cells[k].kind, v.cells[k].substance);
            let mut e = k + 1;
            while e < v.cells.len() && v.cells[e].kind == kind && v.cells[e].substance == sub { e += 1 }
            o.extend_from_slice(&[kind, sub]);
            leb(&mut o, (e - k) as u32);
            runs += 1;
            k = e;
        }
        o[runs_at..runs_at + 4].copy_from_slice(&runs.to_le_bytes());
        let at = o.len();
        o.extend_from_slice(&0u32.to_le_bytes());
        let mut count = 0u32;
        let mut last: i64 = -1;
        for z in 0..v.nz { for y in 0..v.ny { for x in 0..v.nx {
            if !seen(v, x, y, z) { continue }
            let i = (z * v.ny + y) * v.nx + x;
            let c = &v.cells[i];
            leb(&mut o, (i as i64 - last - 1) as u32);
            last = i as i64;
            o.extend_from_slice(&[c.char, c.left, c.sparse]);
            floats(&mut o, c);
            count += 1;
        }}}
        o[at..at + 4].copy_from_slice(&count.to_le_bytes());
        o.extend_from_slice(&(v.bodies.len() as u32).to_le_bytes());
        for (p, c) in &v.bodies {
            for f in p { o.extend_from_slice(&f.to_le_bytes()) }
            o.extend_from_slice(&[c.kind, c.substance, c.char, c.left, c.sparse]);
            floats(&mut o, c);
        }
        o
    }
}

/// Mean ms per phase over a span of ticks, from fv-core's phase clock.
pub(crate) const PHASES: usize = 7;
/// The phases' names, as `stats` reports them.
pub(crate) const PHASE_NAMES: [&str; PHASES] = ["diffuse", "flow", "advect", "react", "radiate", "structure+bodies", "other"];

#[wasm_bindgen]
pub struct Sandbox {
    pub(crate) sim: Sim,
    viewer: Viewer,
    /// The next sequence number for a command on tick `seq_tick`.
    seq: u32,
    seq_tick: u64,
    /// The phase clock when the last `step` began, and the last step's means.
    phase_ms: [f64; PHASES],
    pub(crate) edits: u64,
    /// The generated valley's state, for that scene.
    valley: Option<Box<crate::valley::Valley>>,
    /// What the valley was made from (metres, seed, dryness), to make it
    /// again for a saved world (its drawing is rebuilt from the world).
    valley_args: Option<(u32, u64, i64)>,
    /// This page's build id ([`Sandbox::set_build`]), written into saves.
    build: Option<[u8; 32]>,
    /// The build id the save this world was loaded from holds, if any.
    /// Information only: never a reason to refuse a save.
    saved_build: Option<[u8; 32]>,
    /// The covers last sent to the screen (they go again only when changed).
    covers_sent: Option<Vec<fv_draw::Cover>>,
    /// The foliage looks last sent (likewise).
    foliage_sent: Option<(Vec<fv_draw::Leafy>, Vec<fv_draw::Twig>)>,
    /// The last costly part of [`Sandbox::stats_every`] (JSON fields).
    books_cache: Option<String>,
    /// People (WO24), once one is placed; stepped after every tick.
    #[cfg(feature = "bodies")]
    bodies: Option<fv_body::Bodies>,
    /// Minds living in some of those bodies (WO35), while there are any;
    /// stepped at the end of every tick.
    #[cfg(feature = "lives")]
    lives: Option<fv_lives::Lives>,
    /// Blends each body's picture from act to act, so none jumps (an animal
    /// gets up rump first, slack arms trail). View only: not saved.
    #[cfg(feature = "bodies")]
    smoother: fv_body::pose::Smoother,
    /// The person placed last: the one "walk here" sends.
    #[cfg(feature = "bodies")]
    last_body: Option<u64>,
    /// In the valley, people whose deaths wait for the ground under them
    /// to be refined to 10 cm (`body_dies`), and the ticks each has waited.
    #[cfg(all(feature = "bodies", feature = "rot"))]
    dying: Vec<(u64, u32)>,
    /// Rot and mould (WO22), from the first skip ahead; stepped after every
    /// tick. With the edit count it last took in new dead matter at.
    #[cfg(feature = "rot")]
    pub(crate) rot: Option<(fv_rot::Rot, u64)>,
    /// In the valley, cells a tool's edit wrote (and the cell under each),
    /// for rot to take once their brick is at 10 cm and the edit has landed
    /// (a scan of the whole valley per edit would cost a quarter second).
    #[cfg(feature = "rot")]
    rot_edits: Vec<[usize; 3]>,
    /// Plants (WO25), from the first tree planted or day grown.
    #[cfg(feature = "plants")]
    pub(crate) flora: Option<fv_plants::flora::Flora>,
    /// The edit count the flora's columns were last fitted to.
    #[cfg(feature = "plants")]
    flora_edits: u64,
    /// In the valley, plantings waiting for their ground to be refined
    /// (cell x, y, species, ticks waited): tried again after each tick.
    #[cfg(feature = "plants")]
    planting: Vec<(usize, usize, u8, u32)>,
    /// The plants' looks for drawing (`fv_plants::foliage::looks`), made
    /// again only when the plants grow or one is planted: a valley's list
    /// is 100 k cells and 25 ms to make.
    #[cfg(feature = "plants")]
    leafy: Vec<fv_draw::Leafy>,
    /// The living trees' branches and twigs, made with it.
    #[cfg(feature = "plants")]
    twigs: Vec<fv_draw::Twig>,
    /// The live soil matter last handed to rot (roots, reserves, seeds),
    /// by cell: rot leaves it alone.
    #[cfg(all(feature = "plants", feature = "rot"))]
    live_last: std::collections::BTreeMap<[usize; 3], i64>,
    /// The next day of the plants' calendar whose weather rot hasn't had yet.
    #[cfg(all(feature = "plants", feature = "rot"))]
    rain_day: u64,
    /// How far lying snow has got, while it is on ([`Sandbox::lie_snow`]).
    #[cfg(feature = "plants")]
    pub(crate) snow: Option<crate::snow::Clock>,
    /// Who is saying what (fv-speech), for whatever shows it: sound, or a line over
    /// their heads. Derived, like sound: a loaded world starts with nobody speaking.
    #[cfg(feature = "bodies")]
    talk: fv_speech::Talk,
    /// How hard each body breathes, with its fat and its stomach's food a tick ago. Derived
    /// too, and kept whether or not anyone listens: what is said goes by it.
    #[cfg(feature = "bodies")]
    panting: std::collections::BTreeMap<u64, (fv_speech::Panting, i128, i128)>,
    /// Sound (fv-sound), while the page has it on: the ears, the listener and the
    /// encoded packets the page hasn't drained. Derived, never saved: a
    /// loaded world starts silent until the page turns sound on again.
    #[cfg(feature = "sound")]
    sound: Option<crate::sound::Sound>,
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = performance, js_name = now)]
    fn perf_now() -> f64;
}

#[cfg(target_arch = "wasm32")]
fn browser_clock() -> u128 { (perf_now() * 1e6) as u128 }

/// With `phase-timing`, every `Sim::step` reads the wall clock, and
/// `std::time::Instant` panics on wasm32-unknown-unknown: give fv-core the
/// browser's clock as soon as the module starts (every page, not only the
/// sandbox's).
#[cfg(all(target_arch = "wasm32", feature = "phase-timing"))]
#[wasm_bindgen(start)]
fn start() { let _ = fv_core::sim::CLOCK.set(browser_clock); }

fn err(e: impl Into<String>) -> JsError { JsError::new(&e.into()) }

impl Sandbox {
    pub fn from_sim(sim: Sim) -> Sandbox {
        #[cfg(all(target_arch = "wasm32", feature = "phase-timing"))]
        { let _ = fv_core::sim::CLOCK.set(browser_clock); }
        let seq_tick = sim.world.tick;
        Sandbox { sim, viewer: Viewer::new(), seq: 0, seq_tick, phase_ms: [0.0; PHASES], edits: 0, valley: None, valley_args: None, build: None, saved_build: None, covers_sent: None, foliage_sent: None, books_cache: None, #[cfg(feature = "bodies")] bodies: None, #[cfg(feature = "lives")] lives: None, #[cfg(feature = "bodies")] smoother: Default::default(), #[cfg(feature = "bodies")] last_body: None, #[cfg(all(feature = "bodies", feature = "rot"))] dying: Vec::new(), #[cfg(feature = "rot")] rot: None, #[cfg(feature = "rot")] rot_edits: Vec::new(), #[cfg(feature = "plants")] flora: None, #[cfg(feature = "plants")] flora_edits: 0, #[cfg(feature = "plants")] planting: Vec::new(), #[cfg(feature = "plants")] leafy: Vec::new(), #[cfg(feature = "plants")] twigs: Vec::new(), #[cfg(all(feature = "plants", feature = "rot"))] live_last: Default::default(), #[cfg(all(feature = "plants", feature = "rot"))] rain_day: 0, #[cfg(feature = "plants")] snow: None, #[cfg(feature = "bodies")] talk: Default::default(), #[cfg(feature = "bodies")] panting: Default::default(), #[cfg(feature = "sound")] sound: None }
    }
    pub fn sim(&self) -> &Sim { &self.sim }
    /// The generated valley's drawing state, if this is one (probes).
    #[doc(hidden)]
    pub fn valley_state(&self) -> Option<&crate::valley::Valley> { self.valley.as_deref() }

    /// The sandbox's own state that shapes the future (not the drawing's
    /// caches), as `SBX1` bytes. Version 1.
    fn own_state(&self) -> Vec<u8> {
        let mut o = vec![SBX_VERSION, Self::parts()];
        match self.valley_args {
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

    /// [`Sandbox::save`] with its reason as text (tests, examples).
    pub fn save_bytes(&mut self) -> Result<Vec<u8>, String> {
        self.sim.sync();
        if self.valley.as_ref().is_some_and(|v| !v.pending.is_empty()) { return Err("an edit is waiting for its ground: save after the next tick".into()) }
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
        if let Some(c) = &self.snow { self.sim.ext.insert(crate::snow::TAG, c.bytes()); }
        let out = fv_core::checkpoint::try_export(&self.sim).map_err(|e| format!("can't save now: {e:?}"));
        // Out of the slot again: while there, they're part of the world's hash.
        #[cfg(feature = "plants")]
        self.sim.ext.remove(&crate::snow::TAG);
        for t in [SBX_TAG, fv_core::ext_tags::BODIES, fv_core::ext_tags::PLANTS, fv_core::ext_tags::MICROBES, fv_core::ext_tags::LIVES] { self.sim.ext.remove(&t); }
        out.map(|c| frame(&c, self.build.as_ref()))
    }

    /// [`Sandbox::set_build`] with its reason as text (tests, examples).
    pub fn set_build_text(&mut self, hex: &str) -> Result<(), String> {
        self.build = if hex.is_empty() { None } else { Some(build_of_hex(hex)?) };
        Ok(())
    }

    /// [`Sandbox::load`] with its reason as text (tests, examples).
    pub fn load_bytes(bytes: &[u8]) -> Result<Sandbox, String> { Sandbox::load_framed(bytes, false, false) }

    /// [`Sandbox::load_local`] with its reason as text (tests, examples).
    pub fn load_bytes_local(bytes: &[u8]) -> Result<Sandbox, String> { Sandbox::load_framed(bytes, true, false) }

    /// [`Sandbox::load_local_before_27_dec`] with its reason as text.
    pub fn load_bytes_local_before_27_dec(bytes: &[u8]) -> Result<Sandbox, String> { Sandbox::load_framed(bytes, true, true) }

    /// A sandbox save's world; `local`, a file the player chose themselves,
    /// whose checkpoint may be from before checkpoints held their length
    /// (`fv_core::checkpoint::upgrade_old`). (Cut short anywhere, a sandbox
    /// save is refused by its frame, its length and digest, before the
    /// checkpoint is read: an old checkpoint cut between its sections, which
    /// would read as whole, can't come here.)
    fn load_framed(bytes: &[u8], local: bool, before_27_dec: bool) -> Result<Sandbox, String> {
        let (saved_build, bytes) = unframe(bytes)?;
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
                // (As `Sandbox::generated_in` makes them: the valley's width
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
        // Cells the sandbox's own state names (edits for rot, living cells
        // handed to it, plantings waiting): each in the world, as the tools
        // that made them were (`Sandbox::inside`).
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
        let snow = sim.ext.remove(&crate::snow::TAG).map(|b| crate::snow::Clock::read(&b)).transpose()?;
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
        let drawing = match valley_args {
            Some((m, seed, dry)) => {
                let (made, v) = crate::valley::build_in(m, seed, dry);
                let (a, b) = (made.world.gen.as_ref().expect("a valley is generated"), sim.world.gen.as_ref().expect("checked"));
                let dims = |w: &World| [w.bx, w.by, w.bz];
                if a.corner != b.corner || dims(&made.world) != dims(&sim.world) { return Err(format!("a sandbox save of a {m} m valley whose box isn't that valley's ({:?} {:?}, not {:?} {:?})", b.corner, dims(&sim.world), a.corner, dims(&made.world))) }
                if !local && (a.gen.params() != b.gen.params() || a.gen.seed() != b.gen.seed()) { return Err(format!("a sandbox save of a {m} m valley whose generator isn't the page's for it")) }
                // A valley of a generator a peer may not send only from the
                // player's own file (`fv_core::gen::GenTag::from_a_peer`:
                // every tag this build reads may be, FVGR too).
                let tag = b.gen.tag();
                if !local && !tag.from_a_peer { return Err(format!("a peer's valley made by an older generator ({}): it opens from the player's own file only", String::from_utf8_lossy(&tag.tag))) }
                Some(v)
            }
            None => None,
        };
        let mut s = Sandbox::from_sim(sim);
        if let Some(v) = drawing {
            // The valley's drawing, made again (its state is the world's).
            s.valley = Some(Box::new(v));
            s.valley_args = valley_args;
        }
        (s.seq, s.seq_tick, s.edits) = (seq, seq_tick, edits);
        s.saved_build = saved_build;
        #[cfg(feature = "bodies")]
        { s.bodies = bodies; s.last_body = last_body; }
        #[cfg(feature = "lives")]
        { s.lives = lives; }
        #[cfg(all(feature = "bodies", feature = "rot"))]
        { s.dying = dying; }
        #[cfg(feature = "plants")]
        {
            if let Some(f) = flora.as_ref() { (s.leafy, s.twigs) = fv_plants::foliage::looks(f, &s.sim) }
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

    /// [`Sandbox::living_now`] as the screen shows it: each body blended from
    /// how it was last drawn. Once a drawn frame, in time order.
    pub fn living_drawn(&mut self) -> fv_draw::Living {
        #[allow(unused_mut)]
        let mut l = self.living_now();
        #[cfg(feature = "bodies")]
        if let Some(b) = self.bodies.as_ref() {
            l.figures = self.smoother.smooth(std::mem::take(&mut l.figures), &b.list, Some(&self.sim.world), self.sim.world.tick, 0.0);
        }
        l
    }

    /// See [`Sandbox::state_digest`]. Every field of the sandbox is named
    /// here (no `..`): a new one doesn't compile until it is either in the
    /// digest (and so in the save) or marked as the drawing's alone.
    pub fn digest(&self) -> u64 {
        let Sandbox {
            #[cfg(feature = "bodies")] smoother: _, // the screen's
            sim, seq: _, seq_tick: _, edits: _, valley_args: _, // in own_state
            build: _, saved_build: _, // in the save's frame: information only, no part of the world
            valley,
            // The drawing's alone, worked out again after a load.
            viewer: _, phase_ms: _, covers_sent: _, foliage_sent: _, books_cache: _,
            #[cfg(feature = "bodies")] bodies,
            #[cfg(feature = "lives")] lives,
            #[cfg(feature = "bodies")] last_body: _, // in own_state
            #[cfg(all(feature = "bodies", feature = "rot"))] dying: _, // in own_state
            #[cfg(feature = "rot")] rot,
            #[cfg(feature = "rot")] rot_edits,
            #[cfg(feature = "plants")] flora,
            #[cfg(feature = "plants")] flora_edits: _, // in own_state
            #[cfg(feature = "plants")] planting: _, // in own_state
            #[cfg(feature = "plants")] twigs: _, #[cfg(feature = "plants")] leafy: _, // the drawing's, from the flora
            #[cfg(all(feature = "plants", feature = "rot"))] live_last,
            #[cfg(all(feature = "plants", feature = "rot"))] rain_day: _, // in own_state
            #[cfg(feature = "plants")] snow,
            #[cfg(feature = "bodies")] talk: _, // what is said, told from outside: nothing in the world acts on it
            #[cfg(feature = "bodies")] panting: _, // derived: only reads the bodies
            #[cfg(feature = "sound")] sound: _, // derived: only reads the world, never saved
        } = self;
        // FNV-1a over the engine's hash, the sandbox's own state and each
        // part's digest of its live state (so state a save misses shows).
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut eat = |b: &[u8]| for x in b { h = (h ^ *x as u64).wrapping_mul(0x0100_0000_01b3) };
        eat(&sim.hash().to_le_bytes());
        eat(&self.own_state());
        // Edits held for their ground (a save waits until there are none).
        eat(format!("{:?}", valley.as_ref().map(|v| &v.pending)).as_bytes());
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
        // (`rot_edits` and `live_last` are in `own_state`.)
        #[cfg(feature = "rot")]
        let _ = rot_edits;
        #[cfg(all(feature = "plants", feature = "rot"))]
        let _ = live_last;
        h
    }
    /// The creatures' side of the ears, to tell it what a mind has someone say
    /// (tests and films: the sandbox's own people have no minds).
    #[cfg(all(feature = "sound", feature = "bodies"))]
    pub fn sound_creatures(&mut self) -> Option<&mut fv_sound::creatures::Creatures> { self.sound.as_mut().map(|s| &mut s.creatures) }

    /// Somebody here says this, from now on: it is heard if sound is on, and can be read
    /// from [`Sandbox::talk`] either way, and is the same either way. False if nobody by that
    /// id is here and in their senses. (The sandbox's own people have no minds yet: whoever
    /// gives them one calls this with what it chose.)
    #[cfg(feature = "bodies")]
    pub fn say(&mut self, mut u: fv_speech::Utterance) -> bool {
        let Some(b) = self.bodies.as_ref().and_then(|b| b.list.iter().find(|b| b.id == u.who)) else { return false };
        if b.faint != fv_body::wounds::Faint::No { return false }
        u.began = self.sim.world.tick;
        // (How out of breath they are is the body's to say, if nobody has.)
        u.how.breathless = u.how.breathless.max(self.panting.get(&u.who).map_or(0, |p| p.0.breathless()));
        u.how = u.how.held();
        #[cfg(feature = "sound")]
        if let Some(s) = self.sound.as_mut() { s.creatures.say(b, &u, u.began); }
        self.talk.say(u);
        true
    }

    /// Who is saying what, how far they have got, and what was said lately.
    #[cfg(feature = "bodies")]
    pub fn talk(&self) -> &fv_speech::Talk { &self.talk }

    /// What sounded in the last tick, with its cause (tests and films).
    #[cfg(feature = "sound")]
    pub fn sound_events(&self) -> &[fv_sound::Event] { self.sound.as_ref().map_or(&[], |s| &s.events) }

    /// The living bodies and their books (the soak reads these).
    #[cfg(feature = "bodies")]
    pub fn bodies(&self) -> Option<&fv_body::Bodies> { self.bodies.as_ref() }
    /// The minds living in bodies, while there are any.
    #[cfg(feature = "lives")]
    pub fn lives(&self) -> Option<&fv_lives::Lives> { self.lives.as_ref() }
    /// Minds whose bodies have gone go too; with the last of them the
    /// sandbox is as if there had been none.
    #[cfg(feature = "lives")]
    fn bury(&mut self) {
        let (Some(l), Some(b)) = (self.lives.as_mut(), self.bodies.as_mut()) else { return };
        l.bury(b);
        if l.list.is_empty() { self.lives = None; b.month = Default::default() }
    }
    /// The people, to set up a run or a test outside the browser.
    #[cfg(feature = "bodies")]
    pub fn bodies_mut(&mut self) -> Option<&mut fv_body::Bodies> { self.bodies.as_mut() }

    /// Rot and mould, once started (see [`Sandbox::advance_rot`]).
    #[cfg(feature = "rot")]
    pub fn rot(&self) -> Option<&fv_rot::Rot> { self.rot.as_ref().map(|r| &r.0) }
    /// The day of the plants' calendar rot's weather has reached.
    #[cfg(all(feature = "plants", feature = "rot"))]
    pub fn rain_day(&self) -> u64 { self.rain_day }
    /// The plants, once started (see [`Sandbox::grow_days`]).
    #[cfg(feature = "plants")]
    pub fn flora(&self) -> Option<&fv_plants::flora::Flora> { self.flora.as_ref() }
    /// The plants, to change their settings (tests and examples).
    #[cfg(feature = "plants")]
    pub fn flora_mut(&mut self) -> Option<&mut fv_plants::flora::Flora> { self.flora.as_mut() }
    /// Start the flora if need be, and fit its columns again to the
    /// ground if the world was edited since (a mound, a dug hole).
    #[cfg(feature = "plants")]
    pub(crate) fn ready_flora(&mut self) {
        let edits = self.edits;
        if self.flora.is_none() {
            let mut f = new_flora(&self.sim);
            // The valley's refined ground has many grass cells, and light is
            // what costs (a season after a fire: 5.1 s native at 7 days, 0.5 s
            // at 30, 16 m): measured monthly there, as WO25 advises.
            if self.valley.is_some() { f.light_every = 30 }
            self.flora = Some(f);
            self.flora_edits = edits
        }
        if self.flora_edits != edits { self.flora.as_mut().unwrap().refresh_columns(&self.sim); self.flora_edits = edits }
    }
    /// The living things to draw now (see [`Sandbox::living`]). Nothing makes
    /// figures or covers yet (bodies, animals and colonies land with WO24,
    /// WO26 and WO22/25); the wind is the sim's mean wind.
    pub fn living_now(&self) -> fv_draw::Living {
        let w = self.sim.flow.wind_mean;
        #[allow(unused_mut)]
        let mut figures = Vec::new();
        #[cfg(feature = "bodies")]
        if let Some(b) = self.bodies.as_ref() { figures = b.figures(Some(&self.sim.world), self.sim.world.tick, 0.0) }
        #[allow(unused_mut)]
        let mut covers = Vec::new();
        #[cfg(feature = "rot")]
        if let Some((r, _)) = self.rot.as_ref() { covers = r.covers(&self.sim) }
        // The grass and leaves as the plants see them (WO25): live share,
        // wilting, autumn colour, litter. Sent only when they change.
        #[cfg(feature = "plants")]
        let foliage = self.leafy.clone();
        #[cfg(not(feature = "plants"))]
        let foliage = Vec::new();
        #[cfg(feature = "plants")]
        let twigs = self.twigs.clone();
        #[cfg(not(feature = "plants"))]
        let twigs = Vec::new();
        fv_draw::Living { tick: self.sim.world.tick, figures, covers, foliage, twigs, wind: fv_draw::Wind { xy: [w[0] as f32 / 1000.0, w[1] as f32 / 1000.0], gust: 0.0 }, ..Default::default() }
    }

    /// One tick of the world, and of the people in it (their loads on the
    /// ground before it, their own step after it).
    fn tick_once(&mut self) {
        // The people and rot stand in for physics: their writes between
        // ticks don't count as edits, so the steady light keeps its cadence
        // (a user's edit since the last tick still does).
        #[cfg(feature = "bodies")]
        if let Some(b) = self.bodies.as_mut() {
            let edited = self.sim.steady_stale();
            // Branches too thin for whoever is on them give way.
            #[cfg(feature = "plants")]
            if let Some(f) = self.flora.as_ref() {
                if b.snap_branches(&mut self.sim, |w, on| f.breaks(w, on)) > 0 { (self.leafy, self.twigs) = fv_plants::foliage::looks(f, &self.sim) }
            }
            b.write_loads(&mut self.sim.world);
            if !edited { self.sim.writes_are_physics() }
        }
        self.sim.step();
        #[cfg(feature = "lives")]
        let mut done = Vec::new();
        #[cfg(feature = "bodies")]
        if let Some(b) = self.bodies.as_mut() {
            // What living twigs bear, for whoever is about to tread or perch on one.
            #[cfg(feature = "plants")]
            if let Some(f) = self.flora.as_ref() {
                let edited = self.sim.steady_stale();
                b.feel_twigs(&mut self.sim, |w, cells| f.bears(w, cells).into_iter().map(|b| b.map(|b| b.load_mn)).collect());
                if !edited { self.sim.writes_are_physics() }
            }
            let _came = b.step(&mut self.sim);
            #[cfg(feature = "lives")]
            if self.lives.is_some() { done.extend_from_slice(&_came) }
            // Whoever has come down, dying, lies as flesh next (below).
            #[cfg(feature = "rot")]
            self.dying.extend(_came.into_iter().filter(|o| o.1 == fv_body::body::Outcome::Collapsed).map(|o| (o.0, 0)));
        }
        #[cfg(feature = "rot")]
        if let Some((r, seen)) = self.rot.as_mut() {
            // (Blood first: ground taken on after it would count it as its own.)
            #[cfg(feature = "bodies")]
            if let Some(b) = self.bodies.as_mut() { take_blood(b, r, &self.sim) }
            // Dead matter placed since (an edit lands on the tick after it's
            // made): start rotting it too.
            // (Not in the valley: a scan of every cell there costs a
            // quarter of a second; its ground was taken when rot started.)
            if *seen != self.edits { if self.valley.is_none() { adopt_new(r, &self.sim) } *seen = self.edits }
            if self.valley.is_some() && !self.rot_edits.is_empty() {
                let sim = &self.sim;
                let before = r.patches.len();
                self.rot_edits.retain(|&at| {
                    if !crate::valley::fine(sim, crate::valley::key_of(at[0] as u16, at[1] as u16, at[2] as u16)) { return true }
                    if !r.patches.contains_key(&at) && fv_rot::Rot::dead_for_sure(sim, at) { r.adopt(sim, at); }
                    false
                });
                // Adopting takes the ground round what was put, which may
                // hold live roots: label them before rot steps.
                #[cfg(feature = "plants")]
                if r.patches.len() > before { if let Some(f) = self.flora.as_ref() { hand_over_live(f, r, sim, &mut self.live_last) } }
            }
            #[cfg(feature = "bodies")]
            if let Some(b) = self.bodies.as_mut() { take_urine(b, r, &mut self.sim) }
            r.after_tick(&mut self.sim);
        }
        #[cfg(all(feature = "bodies", feature = "rot"))]
        let laid = !self.dying.is_empty() && self.finish_dying();
        #[cfg(not(all(feature = "bodies", feature = "rot")))]
        let laid = false;
        #[cfg(feature = "plants")]
        if !self.planting.is_empty() { self.finish_planting() }
        // Last, when whoever died this tick has gone: the minds see the
        // tick's end and tell their bodies what to do in the next.
        #[cfg(feature = "lives")]
        if self.lives.is_some() {
            self.bury();
            if let (Some(l), Some(b)) = (self.lives.as_mut(), self.bodies.as_mut()) { l.step(&mut self.sim, b, &done) }
        }
        // (But a body laid down counts as an edit, as a stone put there does:
        // the steady light is traced afresh for it, or it would come up out
        // of the dark a quarter at a time over four ticks.)
        if !laid { self.sim.writes_are_physics() }
        #[cfg(feature = "plants")]
        self.snow_tick();
        // Who is gone, or out of their senses, says no more.
        #[cfg(feature = "bodies")]
        if let Some(b) = self.bodies.as_ref() {
            let tick = self.sim.world.tick;
            for b in &b.list {
                let p = self.panting.entry(b.id).or_insert((Default::default(), b.store, b.stomach));
                // (What has left its fat, and its food: 2·10⁻¹⁹ J each, as `fv_body` counts.)
                let burnt = ((p.1 - b.store) + (p.2 - b.stomach).max(0)).max(0) as f64 * 2e-19;
                p.0.tick(burnt, b.basal_q() as f64 * 2e-19);
                (p.1, p.2) = (b.store, b.stomach);
            }
            if self.panting.len() > b.list.len() { self.panting.retain(|id, _| b.list.iter().any(|b| b.id == *id)) }
            let gone: Vec<u64> = self.talk.now(tick).map(|(u, _)| u.who).filter(|w| b.list.iter().find(|b| b.id == *w).is_none_or(|b| b.faint != fv_body::wounds::Faint::No)).collect();
            for who in gone { self.talk.stop(who, tick) }
        }
        // Sound: read the tick's events and what reached the listener.
        // Only reads; its state is its own (world hashes equal on or off).
        #[cfg(feature = "sound")]
        if let Some(s) = self.sound.as_mut() { s.after_tick(&self.sim, #[cfg(feature = "bodies")] self.bodies.as_ref()) }
    }
    /// Forget which covers the screen has (a new screen).
    pub fn resend_covers(&mut self) { self.covers_sent = None; self.foliage_sent = None }
    /// The simulation, to set up a run outside the browser (examples).
    pub fn sim_mut(&mut self) -> &mut Sim { &mut self.sim }

    /// The valley's drawing (if a valley) and the simulation it draws, at
    /// once (for tests driving the drawing view by view; view only).
    pub fn valley_with_sim(&mut self) -> (Option<&mut crate::valley::Valley>, &Sim) { (self.valley.as_deref_mut(), &self.sim) }
    /// Mean ms per phase over the last `step` (zeros without `phase-timing`).
    pub fn phase_ms(&self) -> [f64; PHASES] { self.phase_ms }
    /// The valley's bricks, and bricks drawn so far (see [`crate::valley::Valley::fill_counts`]).
    pub fn fill_counts(&self) -> (usize, u64) { self.valley.as_ref().map_or((0, 0), |v| v.fill_counts()) }
    /// The valley's view as the renderer gets it (examples and tests).
    pub fn valley_view(&mut self) -> Option<fv_core::view::View> {
        self.sim.sync();
        let v = self.valley.as_mut()?;
        Some(v.view(&self.sim).0)
    }

    /// A tool's edit: on the valley, a `Put` aimed at a brick that isn't at
    /// 10 cm is sent now (fv-core refuses it and refines the brick) and
    /// held, to be sent again once the brick is refined.
    fn edit(&mut self, command: Command) {
        if let (Some(v), Command::Put { x, y, z, .. }) = (self.valley.as_mut(), command) {
            if !crate::valley::fine(&self.sim, crate::valley::key_of(x, y, z)) { v.pending.push(command) }
        }
        self.schedule(command)
    }

    /// Held edits whose bricks are refined now go in this tick.
    fn release(&mut self) {
        let Some(v) = self.valley.as_mut() else { return };
        let (ready, wait): (Vec<Command>, Vec<Command>) = v.pending.drain(..).partition(|c| { let (x, y, z) = c.at(); crate::valley::fine(&self.sim, crate::valley::key_of(x, y, z)) });
        v.pending = wait;
        for c in ready { self.schedule(c) }
    }

    fn schedule(&mut self, command: Command) {
        #[cfg(feature = "rot")]
        // (Before rot starts, its first scan takes what's there.)
        if let (Some(_), Some(_), Command::Put { x, y, z, .. }) = (self.valley.as_ref(), self.rot.as_ref(), command) {
            let at = [x as usize, y as usize, z as usize];
            self.rot_edits.push(at);
            if at[2] > 0 { self.rot_edits.push([at[0], at[1], at[2] - 1]) }
        }
        let tick = self.sim.world.tick;
        if tick != self.seq_tick { self.seq_tick = tick; self.seq = 0 }
        self.sim.schedule(Scheduled { tick, peer: 0, seq: self.seq, command });
        self.seq += 1;
        self.edits += 1;
    }

    fn inside(&self, x: i32, y: i32, z: i32) -> bool {
        let w = &self.sim.world;
        x >= 0 && y >= 0 && z >= 0 && (x as usize) < w.nx && (y as usize) < w.ny && (z as usize) < w.nz
    }

    /// The bonds a cell of a `dx`×`dy`×`dz` block gets at offset (i, j, k):
    /// to its +x, +y, +z neighbours inside the block.
    fn block_bonds(i: i32, j: i32, k: i32, d: [i32; 3]) -> u8 {
        (if i + 1 < d[0] { BOND_X } else { 0 }) | (if j + 1 < d[1] { BOND_Y } else { 0 }) | (if k + 1 < d[2] { BOND_Z } else { 0 })
    }
}

#[wasm_bindgen]
impl Sandbox {
    /// A new sandbox: `scene` is "ground", "campfire" or "valley"; sizes in
    /// cells (rounded up to whole 8-cell bricks).
    #[wasm_bindgen(constructor)]
    pub fn new(scene_name: &str, nx: u32, ny: u32, nz: u32, seed: u32) -> Result<Sandbox, JsError> {
        if nx < 8 || ny < 8 || nz < 8 || nx > 512 || ny > 512 || nz > 256 { return Err(err("sizes must be 8–512 (x, y) and 8–256 (z) cells")) }
        Ok(Sandbox::from_sim(scene(scene_name, nx as usize, ny as usize, nz as usize, seed as u64).map_err(err)?))
    }

    /// The generated valley (see [`crate::valley`]): about `metres`
    /// across, two levels, the generator's terrain, river and forest.
    pub fn generated(metres: u32, seed: u32) -> Result<Sandbox, JsError> { Sandbox::generated_in(metres, seed, 1_000) }

    /// [`Sandbox::generated`] in a season `dryness` per mille dry: 1 000
    /// the height of a dry season (dead grass, litter and twigs at 8 %
    /// moisture), 0 a wet one (40 %: they don't carry a fire); negative,
    /// no dead fuel at all (the valley before seasons).
    pub fn generated_in(metres: u32, seed: u32, dryness: i32) -> Result<Sandbox, JsError> {
        if !VALLEY_METRES.contains(&metres) { return Err(err("the valley is 8–256 m across")) }
        let (sim, v) = crate::valley::build_in(metres, seed as u64, if dryness < 0 { -1 } else { dryness.min(1_000) as i64 });
        let mut s = Sandbox::from_sim(sim);
        s.valley = Some(Box::new(v));
        s.valley_args = Some((metres, seed as u64, if dryness < 0 { -1 } else { dryness.min(1_000) as i64 }));
        Ok(s)
    }

    /// The whole world as bytes, for a save or a peer joining late (see
    /// [`Sandbox::load`]): the engine's checkpoint, with the sandbox's own
    /// state in its extension slot (`SBX1`). Refused, with nothing changed,
    /// while an edit, death or planting waits for its ground (try again
    /// after a tick), and for now while people, rot or plants are in the
    /// world (their own saves come from WO22, WO24 and WO25).
    pub fn save(&mut self) -> Result<Vec<u8>, JsError> { self.save_bytes().map_err(|e| err(&e)) }

    /// A world from [`Sandbox::save`]'s bytes: the same world, run on from
    /// here tick for tick as the one it came from. Refuses bytes that aren't
    /// a sandbox save, or of another version, saying why. For a peer's save
    /// (joining late): a save from before checkpoints held their length is
    /// refused (see [`Sandbox::load_local`]).
    pub fn load(bytes: &[u8]) -> Result<Sandbox, JsError> { Sandbox::load_bytes(bytes).map_err(|e| err(&e)) }

    /// [`Sandbox::load`] for a file the player chose themselves: a save from
    /// before checkpoints held their length (an FVRA, FVRB, FVS7 or FVS8
    /// checkpoint in it) opens too, the same world it always was, read
    /// through every check of the new reader. Never for a peer's bytes.
    pub fn load_local(bytes: &[u8]) -> Result<Sandbox, JsError> { Sandbox::load_bytes_local(bytes).map_err(|e| err(&e)) }

    /// [`Sandbox::load_local`] for a valley the player says was saved
    /// before 27 December 2026: its ground made, and its grass and leaves
    /// run, as the build of then did (`fv_core::gen::FVGR`; its file can't
    /// say so itself). Saved again, it says so.
    pub fn load_local_before_27_dec(bytes: &[u8]) -> Result<Sandbox, JsError> { Sandbox::load_bytes_local_before_27_dec(bytes).map_err(|e| err(&e)) }

    /// Which build of the game this page is (64 lowercase hex digits: the
    /// SHA-256 of the WebAssembly module it loaded; `fv.ts` `buildId`), to
    /// write into its saves; "" for none. Information only: a save from any
    /// build loads.
    pub fn set_build(&mut self, hex: &str) -> Result<(), JsError> { self.set_build_text(hex).map_err(|e| err(&e)) }

    /// The build id the save this world came from holds (64 hex digits), or
    /// "" for a save without one, or a world not loaded from a save.
    pub fn saved_build(&self) -> String { self.saved_build.as_ref().map_or(String::new(), hex_of_build) }

    /// A digest of everything that shapes the world's future: the engine's
    /// hash and the sandbox's own state (see [`Sandbox::save`]). Equal for a
    /// loaded world and the one it was saved from, then and after any ticks.
    pub fn state_digest(&self) -> String { format!("{:016x}", self.digest()) }

    /// The top solid cell of column (x, y) (resident or still the
    /// generator's), or −1 for none.
    pub fn ground(&self, x: i32, y: i32) -> i32 {
        let w = &self.sim.world;
        if x < 0 || y < 0 || x as usize >= w.nx || y as usize >= w.ny { return -1 }
        let (x, y) = (x as usize, y as usize);
        (0..w.nz).rev().find(|&z| {
            let c = match w.try_idx(x, y, z) {
                Some(i) => w.cells[i],
                None => match w.gen.as_ref() {
                    Some(g) => *g.cells([(x / 8) as i32, (y / 8) as i32, (z / 8) as i32]).cell(((z % 8) * 8 + y % 8) * 8 + x % 8),
                    None => return false,
                },
            };
            c.substance != NONE && c.solid_mass().0 > 0
        }).map_or(-1, |z| z as i32)
    }

    /// Where the camera centres (cells): the valley summarises the
    /// columns nearest it first.
    pub fn set_focus(&mut self, x: i32, y: i32) {
        if let Some(v) = self.valley.as_mut() { v.focus = [x.div_euclid(8), y.div_euclid(8)] }
    }

    /// How fine the valley's view draws, cells on a side (1: 10 cm, 4:
    /// 40 cm; set from the zoom, view only). A change draws it afresh.
    pub fn set_detail(&mut self, cells: u32) {
        if let Some(v) = self.valley.as_mut() { v.set_detail(cells.min(255) as u8) }
    }

    /// What the screen shows (view only): the camera's centre (world
    /// cells), quarter turns, and the native image's size (sprite pixels).
    /// Zoomed in, only that is drawn at 10 cm.
    pub fn set_screen(&mut self, cx: i32, cy: i32, cz: i32, turns: u8, width: u32, height: u32) {
        if let Some(v) = self.valley.as_mut() { v.set_screen(crate::valley::Screen { centre: [cx, cy, cz], turns, half: [(width / 2) as i32, (height / 2) as i32] }) }
    }

    /// Spend about `ms` filling in the valley's view (view only); the next
    /// `view` carries what it drew.
    pub fn fill(&mut self, ms: f64) {
        if let Some(v) = self.valley.as_mut() { v.fill(&self.sim, ms) }
    }

    /// Films only: each view finishes the valley's drawing and every sweep
    /// of its shadows first, drawn at once (`Valley::set_film`).
    pub fn set_film(&mut self, on: bool) {
        if let Some(v) = self.valley.as_mut() { v.set_film(on) }
    }

    /// The valley's last view's ms: updating the drawing, the refined
    /// cells, the haze.
    pub fn view_parts_ms(&self) -> Vec<f64> { self.valley.as_ref().map_or(vec![0.0; 3], |v| v.took_ms.to_vec()) }

    /// Valley columns not yet summarised for the view (0 when whole).
    pub fn unsummarised(&self) -> u32 { self.valley.as_ref().map_or(0, |v| v.unsummarised() as u32) }

    /// Drawn valley bricks whose shadows are still to be traced toward
    /// where the sun and moon are now (a sweep: 0 when none is under way).
    pub fn shadows_left(&self) -> u32 { self.valley.as_ref().map_or(0, |v| v.shadows_left() as u32) }
    /// How far the far land's shadows trail the sun, degrees (view only;
    /// WO28).
    pub fn shadow_lag(&self) -> f32 { self.valley.as_ref().map_or(0.0, |v| v.shadow_lag().0) }

    pub fn size(&self) -> Vec<u32> { let w = &self.sim.world; vec![w.nx as u32, w.ny as u32, w.nz as u32] }
    pub fn tick(&self) -> f64 { self.sim.world.tick as f64 }
    pub fn hash(&self) -> String { crate::hex(self.sim.hash()) }

    /// The substances a tool can place: "id:name" joined by commas.
    pub fn substances() -> String {
        table().iter().enumerate().skip(1).map(|(i, s)| format!("{i}:{}", s.name)).collect::<Vec<_>>().join(",")
    }

    /// Fill a box of cells (inclusive corners) with `fill` at `temp_c`:
    /// "air" (erase), "solid" (`substance`), or "water" (`um` µm poured on
    /// each cell). Solid is bonded inside the box when `bonded`. Cells
    /// outside the world are skipped. Returns how many commands were queued.
    #[allow(clippy::too_many_arguments)]
    pub fn put_box(&mut self, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, kind: &str, substance: u8, bonded: bool, um: u32, temp_c: f64) -> Result<u32, JsError> {
        let (lo, hi) = ([x0.min(x1), y0.min(y1), z0.min(z1)], [x0.max(x1), y0.max(y1), z0.max(z1)]);
        let d = [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1, hi[2] - lo[2] + 1];
        if d.iter().product::<i32>() > 4096 { return Err(err("at most 4096 cells per edit")) }
        let t = Temperature((temp_c * 1000.0).round() as i64 + 273_150);
        let mut n = 0;
        for k in 0..d[2] { for j in 0..d[1] { for i in 0..d[0] {
            let (x, y, z) = (lo[0] + i, lo[1] + j, lo[2] + k);
            if !self.inside(x, y, z) { continue }
            let bonds = if bonded { Self::block_bonds(i, j, k, d) } else { 0 };
            let fill = fill_of(kind, substance, bonds, um).map_err(err)?;
            let command = Command::Put { x: x as u16, y: y as u16, z: z as u16, fill, t };
            // (A temperature a cell may have: `Command::check`, which every
            // peer also applies when the tick comes.)
            command.check(self.sim.world.subs.len()).map_err(|e| err(&e))?;
            self.edit(command);
            n += 1;
        }}}
        Ok(n)
    }

    /// Hold a flame to a cell: `joules` this coming tick.
    pub fn heat(&mut self, x: i32, y: i32, z: i32, joules_: i32) -> bool {
        if !self.inside(x, y, z) { return false }
        // (A flame's heat, never taken out: `Command::check`, which every
        // peer also applies when the tick comes.)
        let command = Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(joules_ as i64) };
        if command.check(self.sim.world.subs.len()).is_err() { return false }
        self.schedule(command);
        true
    }

    /// The mean wind the box sits in, mm/s along x and y (gusts and the
    /// ramp to it as `fv_core::flow::Flow`'s; 500, 120 by default).
    pub fn set_wind(&mut self, x: i32, y: i32) { self.sim.flow.wind_mean = [x as i64, y as i64] }

    /// Turn sound on or off (an early test: fv-sound). On: after each tick the events are read
    /// off the world and what reaches the listener is buffered for
    /// [`Sandbox::sound_take`]. Off (the default): nothing is kept and the
    /// page runs exactly as it always did. Never changes the world: hashes
    /// are identical either way.
    #[cfg(feature = "sound")]
    pub fn sound_on(&mut self, on: bool) {
        if on && self.sound.is_none() {
            let w = &self.sim.world;
            let at = [w.nx as i32 / 2, w.ny as i32 / 2, w.nz as i32 / 2];
            #[allow(unused_mut)]
            let mut sound = crate::sound::Sound::new(&mut self.sim, at);
            // Whoever is in the middle of saying something is heard from there on.
            #[cfg(feature = "bodies")]
            if let Some(b) = self.bodies.as_ref() {
                let tick = self.sim.world.tick;
                for (u, _) in self.talk.now(tick) { if let Some(b) = b.list.iter().find(|b| b.id == u.who) { sound.creatures.say(b, u, tick); } }
            }
            self.sound = Some(sound);
        } else if !on {
            self.sound = None;
            fv_sound::Ears::unlisten(&mut self.sim);
        }
    }

    /// Where the listener stands, in cells (the page sends the camera).
    #[cfg(feature = "sound")]
    pub fn sound_listener(&mut self, x: i32, y: i32, z: i32) {
        if let Some(s) = self.sound.as_mut() { (s.listener, s.lift) = ([x, y, z], 0) }
    }

    /// The same for a view that shows `width` native pixels across: the more zoomed in,
    /// the nearer the ears, so the louder and clearer what is in the middle
    /// ([`fv_sound::ears_up`]). The wind is still heard at the ground.
    #[cfg(feature = "sound")]
    pub fn sound_view(&mut self, x: i32, y: i32, z: i32, width: u32) {
        if let Some(s) = self.sound.as_mut() { (s.listener, s.lift) = ([x, y, z], fv_sound::ears_up(width)) }
    }

    /// Who is saying what just now, as JSON, for the page to show as it likes:
    /// `[{"who":7,"to":9,"at":[x,y,z],"intent":"Ask","about":"Water","plain":"asks about
    /// water","db":60,"breathless":0,"warmth":0,"mood":0,"stirred":0,"through":420,"beat":3,
    /// "beats":7}]`. `at` is the speaker's feet in cells, `through` ‰ of it said.
    /// [`fv_speech`] says what each means.
    #[cfg(feature = "bodies")]
    pub fn talk_json(&self) -> String {
        let list = self.bodies.as_ref().map_or(&[][..], |b| &b.list);
        let each: Vec<String> = self.talk.now(self.sim.world.tick).filter_map(|(u, p)| {
            let at = list.iter().find(|b| b.id == u.who)?.pos.map(|v| v / fv_body::units::CELL);
            let (h, to) = (u.how, u.to.map_or("null".into(), |t| t.to_string()));
            // (No text in it comes from outside, so nothing needs quoting.)
            Some(format!(r#"{{"who":{},"to":{to},"at":[{},{},{}],"intent":"{:?}","about":"{:?}","plain":"{}","db":{},"breathless":{},"warmth":{},"mood":{},"stirred":{},"through":{},"beat":{},"beats":{}}}"#, u.who, at[0], at[1], at[2], u.what.intent, u.what.about, u.what.plain(), h.db, h.breathless, h.warmth, h.mood, h.stirred, p.through, p.beat, u.beats().len()))
        }).collect();
        format!("[{}]", each.join(","))
    }

    /// Drain the buffered sound packets (see `crate::sound::encode_tick`
    /// for the format). Empty while sound is off.
    #[cfg(feature = "sound")]
    pub fn sound_take(&mut self) -> Vec<u8> {
        self.sound.as_mut().map_or_else(Vec::new, |s| s.take())
    }

    /// Mean event work (sense + hear) per tick since sound went on, ms —
    /// a wall-clock measure for benches.
    #[cfg(feature = "sound")]
    pub fn sound_ms_per_tick(&self) -> f64 {
        self.sound.as_ref().map_or(0.0, |s| s.spent_ms / s.ticks.max(1) as f64)
    }

    /// What can be placed, by kind (JSON lists): `{"bodies": [...],
    /// "animals": [...], "plants": [...]}`, as this build has them.
    pub fn living_kinds(&self) -> String {
        #[allow(unused_mut)]
        let mut parts: Vec<String> = Vec::new();
        #[cfg(feature = "bodies")]
        parts.push("\"bodies\":[\"person\"]".into());
        #[cfg(feature = "lives")]
        parts.push("\"animals\":[\"roe deer\"]".into());
        #[cfg(feature = "plants")]
        parts.push(format!("\"plants\":[{}]", fv_plants::species::SPECIES.iter().map(|s| format!("\"{}\"", s.name)).collect::<Vec<_>>().join(",")));
        format!("{{{}}}", parts.join(","))
    }

    /// A seedling of `kind` (a species' name) on the ground column under
    /// cell (x, y). Its id + 1, or 0 when it can't grow there (no soil, or
    /// something in the way). In the valley, where its ground is still at
    /// 40 cm and the engine is mid-step, the planting waits for the next
    /// boundary (WO25's `plant_tree_why`, `NoPlant::Later`) and comes on a
    /// tick soon after: then this says `u32::MAX`. Between ticks, from a
    /// click.
    #[cfg(feature = "plants")]
    pub fn plant(&mut self, x: i32, y: i32, _z: i32, kind: &str) -> u32 {
        if x < 0 || y < 0 { return 0 }
        let Some(species) = fv_plants::species::SPECIES.iter().position(|s| s.name == kind) else { return 0 };
        match self.plant_now(x as usize, y as usize, species as u8) {
            Ok(k) => k as u32 + 1,
            Err(fv_plants::flora::NoPlant::Later) => { self.planting.push((x as usize, y as usize, species as u8, 0)); u32::MAX }
            Err(_) => 0,
        }
    }

    #[cfg(feature = "plants")]
    fn plant_now(&mut self, x: usize, y: usize, species: u8) -> Result<usize, fv_plants::flora::NoPlant> {
        self.ready_flora();
        let flora = self.flora.as_mut().unwrap();
        let k = flora.plant_tree_why(&mut self.sim, x, y, species)?;
        (self.leafy, self.twigs) = fv_plants::foliage::looks(flora, &self.sim);
        self.edits += 1;
        Ok(k)
    }

    /// Valley plantings waiting for their ground: tried after each tick;
    /// dropped once planted or refused for good, or after 64 ticks.
    #[cfg(feature = "plants")]
    fn finish_planting(&mut self) {
        for (x, y, sp, waited) in core::mem::take(&mut self.planting) {
            if let Err(fv_plants::flora::NoPlant::Later) = self.plant_now(x, y, sp) {
                if waited < 64 { self.planting.push((x, y, sp, waited + 1)) }
            }
        }
    }

    /// Grow the plants `days` days on the slow clock (the fine physics held):
    /// grass and trees take up light, water and air, all booked. Starts
    /// the flora on the first call. With rot on, rot owns decay, and dead
    /// wood the plants let go of starts rotting. In the valley the trees'
    /// ground is first brought back to 10 cm (WO25's `hold_ground`), which
    /// the engine does only between coarse steps: the world runs a tick or
    /// two for that if need be. Grass on 40 cm ground waits (not yet).
    #[cfg(feature = "plants")]
    pub fn grow_days(&mut self, days: u32) -> bool {
        if days == 0 { return false }
        #[cfg(all(feature = "bodies", feature = "rot"))]
        self.land();
        self.sim.sync();
        self.ready_flora();
        if self.valley.is_some() {
            let mut ticks = 0;
            while self.flora.as_ref().unwrap().hold_ground(&mut self.sim) == fv_plants::ground::Ground::Later {
                if ticks == 64 { return false }
                self.release();
                self.tick_once();
                ticks += 1;
            }
            // Edits held for those bricks may have landed in the ticks.
            self.ready_flora();
        }
        // Lying snow keeps each day's rain and snow till it melts.
        let from = self.flora.as_ref().unwrap().day;
        let water: Vec<Option<i64>> = if self.snow.is_some() { (from..from + days as u64).map(|d| self.snow_day(d)).collect() } else { Vec::new() };
        let flora = self.flora.as_mut().unwrap();
        #[cfg(feature = "rot")]
        match self.rot.as_mut() {
            Some((r, _)) => flora.grow_days_watered_with(&mut self.sim, days, &water, r),
            None => { flora.rot_on = false; flora.grow_days_watered(&mut self.sim, days, &water) }
        }
        #[cfg(not(feature = "rot"))]
        flora.grow_days_watered(&mut self.sim, days, &water);
        // Straight after the plants move matter (before rot's next step):
        // tell rot which soil matter is alive, and hand it the dead wood.
        #[cfg(feature = "rot")]
        if let Some((r, _)) = self.rot.as_mut() {
            // Dead wood first: adopting it takes the ground round it, which
            // may hold live roots, and the labelling then covers those too.
            for at in flora.dead_wood_cells(&self.sim) { if !r.patches.contains_key(&at) { r.adopt(&self.sim, at); } }
            hand_over_live(flora, r, &self.sim, &mut self.live_last);
            r.set_covered(flora.covered_columns(&self.sim));
        }
        (self.leafy, self.twigs) = fv_plants::foliage::looks(flora, &self.sim);
        self.edits += 1;
        true
    }


    /// A person (WO24's fv-body) standing on the ground under cell
    /// (x, y, z). Returns its id. Between ticks, from a click: deterministic
    /// for one player (a queued command for peers later).
    #[cfg(feature = "bodies")]
    pub fn place_body(&mut self, x: i32, y: i32, z: i32, _plan: &str) -> u32 {
        self.sim.sync();
        let b = self.bodies.get_or_insert_with(fv_body::Bodies::default);
        // The valley's adults, a woman and a man by turns.
        let who = fv_body::body::Build::villager(b.list.len() % 2 == 0, 30);
        let id = b.place(x as i64, y as i64, z as i64, who, &self.sim.world);
        self.last_body = Some(id);
        self.edits += 1;
        id as u32
    }

    /// A grown roe deer (a doe) standing on the ground under cell
    /// (x, y, z), living by her own mind (WO35's fv-lives), founded from
    /// `seed`. The world has no calendar: the first one placed says what day
    /// of the year it is (0 to 364) and what second of the day; for the
    /// rest those are not used. Returns her id. Between ticks, as
    /// [`Sandbox::place_body`].
    #[cfg(feature = "lives")]
    pub fn place_roe(&mut self, x: i32, y: i32, z: i32, seed: u32, day_of_year: u32, second_of_day: u32) -> u32 {
        self.sim.sync();
        let t = self.sim.world.tick;
        let b = self.bodies.get_or_insert_with(fv_body::Bodies::default);
        let id = b.place(x as i64, y as i64, z as i64, fv_body::body::Build::DEER, &self.sim.world);
        let l = self.lives.get_or_insert_with(|| fv_lives::Lives::new(&self.sim.world, fv_lives::Date::told(t, day_of_year, second_of_day)));
        let roe = fv_lives::roe::Roe::new(id, seed as u64, &l.grass);
        l.list.push(roe);
        l.tell(t, b);
        self.edits += 1;
        id as u32
    }

    /// The page's "animal" tool: an animal of `kind` (from
    /// `living_kinds`) living by its own mind, in a world where the first
    /// one comes at four in the afternoon on the 20th of June. 0 if this
    /// build has no such animal, or it can't be put there
    /// ([`Sandbox::why_no_animal`]).
    #[cfg(feature = "lives")]
    pub fn place_animal(&mut self, x: i32, y: i32, z: i32, kind: &str) -> u32 {
        if !self.why_no_animal(x, y).is_empty() { return 0 }
        // (Each its own temper and its own luck, the same for the same clicks.)
        let seed = self.bodies.as_ref().map_or(1, |b| b.next_id.max(1)) as u32;
        if kind == "roe deer" { self.place_roe(x, y, z, seed, 170, 16 * 3_600) } else { 0 }
    }

    /// Why an animal can't be put at column (x, y), in words for the
    /// player, or nothing if it can. (In water that is over
    /// its legs there or within 3 m: none of them swims yet, and under a
    /// river's banks it would stand until it starved.)
    #[cfg(feature = "lives")]
    pub fn why_no_animal(&self, x: i32, y: i32) -> String {
        let w = &self.sim.world;
        if x < 0 || y < 0 || x as usize >= w.nx || y as usize >= w.ny { return "That is outside the world.".into() }
        let near = |d: i64| (x as i64 + d * 500_000 / fv_body::units::CELL, y as i64 + d * 500_000 / fv_body::units::CELL);
        let water = |x: i64, y: i64| if x < 0 || y < 0 || x >= w.nx as i64 || y >= w.ny as i64 { 0 } else { fv_lives::grass::water(w, x, y) };
        let deep = water(x as i64, y as i64) > 0 && (-6..=6).any(|dy| (-6..=6).any(|dx| water(near(dx).0, near(dy).1) > fv_body::body::Build::DEER.leg));
        if deep { "The water is too deep there: animals can't swim yet.".into() } else { String::new() }
    }

    /// Send the person placed last walking (`run`: at a run) to cell (x, y).
    /// False if there's no one, or they can't now (lying, falling).
    #[cfg(feature = "bodies")]
    pub fn walk_to(&mut self, x: i32, y: i32, run: bool) -> bool {
        let (Some(id), Some(b)) = (self.last_body, self.bodies.as_mut()) else { return false };
        let c = fv_body::units::CELL;
        let goal = [x as i64 * c + c / 2, y as i64 * c + c / 2];
        let speed = fv_body::units::mm_s(if run { 3_000 } else { 1_400 });
        !matches!(b.act(id, fv_body::Act::WalkTo { goal, speed }, &mut self.sim), Some(fv_body::body::Outcome::Refused))
    }

    /// The person placed last dies: their muscles let go and they come down
    /// (WO24's `Bodies::collapse`, a second or two of ticks), and then their
    /// body lies as flesh where it came to rest (`Bodies::die`), its coat
    /// their clothes, and rot (WO22) takes it from there, on the ticks and
    /// on the skip-ahead button. Rot's local substances (`flesh`, `food`)
    /// join the end of the world's substance table on the first death;
    /// nothing else moves. In the valley the body lies only on ground held
    /// at 10 cm: where that is still at 40 cm, the bricks round them are
    /// refined first (the engine's `Levels::refine_at_boundary`), which
    /// takes a tick or two more. Several can die at once. False if there's
    /// no one left to. If there is no room for the flesh even at 10 cm they
    /// lie there undecayed, still drawn. Between ticks, from a button.
    #[cfg(all(feature = "bodies", feature = "rot"))]
    pub fn body_dies(&mut self) -> bool {
        let (Some(id), Some(b)) = (self.last_body, self.bodies.as_mut()) else { return false };
        self.sim.sync();
        let begun = b.collapse(id, &self.sim);
        // The next one asked is the one placed before.
        self.last_body = b.list.iter().rev().find(|b| b.id != id && !matches!(b.mode, fv_body::body::Mode::Collapse(_))).map(|b| b.id);
        begun
    }

    /// Asks the engine to refine the coarse bricks round body `id` (its
    /// soles' brick, the one under and the one above, two bricks either
    /// side; `Levels::refine_at_boundary`). `Some(true)`: refined now;
    /// `Some(false)`: nothing there to refine (or no such body); `None`: not
    /// at a coarse step's boundary, ask again after a tick.
    #[cfg(all(feature = "bodies", feature = "rot"))]
    fn refine_for(&mut self, id: u64) -> Option<bool> {
        let Some(pos) = self.bodies.as_ref().and_then(|b| b.list.iter().find(|b| b.id == id)).map(|b| b.pos) else { return Some(false) };
        let bb = fv_body::units::CELL * fv_core::world::B as i64;
        let k = pos.map(|c| c.div_euclid(bb) as i32);
        let w = &self.sim.world;
        let nb = [w.nx / fv_core::world::B, w.ny / fv_core::world::B, w.nz / fv_core::world::B].map(|n| n as i32);
        let fv_core::sim::Sim { levels, world, books, .. } = &mut self.sim;
        let lv = levels.as_mut()?;
        let mut keys = Vec::new();
        for dz in -1..=1 { for dy in -2..=2 { for dx in -2..=2 {
            let key = [k[0] + dx, k[1] + dy, k[2] + dz];
            if (0..3).all(|i| (0..nb[i]).contains(&key[i])) && lv.is_coarse_key(key) { keys.push(key) }
        }}}
        if keys.is_empty() { return Some(false) }
        if lv.refine_at_boundary(world, books, &keys) { Some(true) } else { None }
    }

    /// Before a skip ahead: whoever is dying comes down first and lies as
    /// flesh, so no one hangs in the air for a month: up to 370 ticks of the
    /// world first (18.5 s of its time), usually 20 to 40.
    #[cfg(all(feature = "bodies", feature = "rot"))]
    fn land(&mut self) {
        // (The longest fall, and the longest wait for the valley's ground.)
        for _ in 0..fv_body::collapse::LONGEST + 70 {
            let falling = self.bodies.as_ref().is_some_and(|b| b.list.iter().any(|b| matches!(b.mode, fv_body::body::Mode::Collapse(_)) && !fv_body::collapse::down(b)));
            if !falling && self.dying.is_empty() { return }
            self.release();
            self.tick_once();
        }
    }

    /// Whoever has come down lies as flesh now. In the valley the ground may
    /// have to be refined for that first: asked again after each tick until
    /// a coarse step's boundary; given up after 64 ticks with none, or if
    /// there is no room even at 10 cm. Whether any was laid down.
    #[cfg(all(feature = "bodies", feature = "rot"))]
    fn finish_dying(&mut self) -> bool {
        let mut laid = false;
        for (id, waited) in core::mem::take(&mut self.dying) {
            let died = self.die_now(id);
            laid |= died.is_ok();
            if died != Err(fv_body::die::Refused::NoRoom) || self.valley.is_none() { continue }
            match self.refine_for(id) {
                Some(true) => laid |= self.die_now(id).is_ok(),
                None if waited < 64 => self.dying.push((id, waited + 1)),
                _ => {}
            }
        }
        laid
    }

    /// Body `id` dies now (see `body_dies`), or the reason it can't.
    #[cfg(all(feature = "bodies", feature = "rot"))]
    fn die_now(&mut self, id: u64) -> Result<(), fv_body::die::Refused> {
        let Some(b) = self.bodies.as_mut() else { return Err(fv_body::die::Refused::NoBody) };
        // (The valley has them from the start: see `valley::build_in`.)
        fv_rot::subs::add_to_world(&mut self.sim.world);
        let d = b.die(id, &mut self.sim)?;
        let edits = self.edits;
        let valley = self.valley.is_some();
        let (r, seen) = self.rot.get_or_insert_with(|| (fv_rot::Rot::new(), u64::MAX));
        // Blood lost before this has waited for rot, as in `advance_rot`. (Before it
        // takes on the ground, blood and all.)
        take_blood(b, r, &self.sim);
        take_dead(r, seen, edits, valley, &self.sim);
        let cell = |a: &[i64; 3]| [a[0] as usize, a[1] as usize, a[2] as usize];
        for (a, coat) in d.flesh.iter().zip(&d.coats) {
            let at = cell(a);
            r.adopt(&self.sim, at);
            r.set_coat(at, *coat);
        }
        // What their hands held, if it rots (adopt refuses what doesn't).
        for a in &d.dropped {
            let at = cell(a);
            if !r.patches.contains_key(&at) { r.adopt(&self.sim, at); }
        }
        // The plants' live soil matter is never rotted (as in advance_rot):
        // labelled after every adoption, which takes the ground round a body
        // too (roots in it).
        #[cfg(feature = "plants")]
        if let Some(f) = self.flora.as_ref() { hand_over_live(f, r, &self.sim, &mut self.live_last) }
        self.edits += 1;
        // The count from before this edit, as advance_rot keeps it, so the
        // next tick looks once more for dead matter commands left there.
        *seen = edits;
        Ok(())
    }

    /// The living things to draw now, as bytes for the screen
    /// (`crate::living`): bodies and animals as poses, colonies on faces,
    /// the wind near the ground. Covers go only when they changed since
    /// the last call. View only.
    pub fn living(&mut self) -> Vec<u8> {
        let l = self.living_drawn();
        let covers = self.covers_sent.as_ref() != Some(&l.covers);
        if covers { self.covers_sent = Some(l.covers.clone()) }
        let foliage = self.foliage_sent.as_ref().is_none_or(|s| s.0 != l.foliage || s.1 != l.twigs);
        if foliage { self.foliage_sent = Some((l.foliage.clone(), l.twigs.clone())) }
        crate::living::encode_with_sky(&l, covers, foliage, Some(&self.sim.sky))
    }

    /// Skip `seconds` ahead for rot and mould (WO22's slow clock): dead
    /// matter decays, soil takes up what it leaves. Starts rot on the first
    /// call, and from then on every tick rots too (in the valley, the
    /// ground's top layer: see `take_dead`). False for nothing to skip. Between ticks, from a button.
    /// How many cells rot tracks (0 before it starts): the page sizes its
    /// skip steps by it (WO22: past ~50 000, each call's own cost
    /// dominates, so fewer, longer calls). View only.
    #[cfg(feature = "rot")]
    pub fn rot_cells(&self) -> u32 { self.rot.as_ref().map_or(0, |r| r.0.patches.len() as u32) }

    #[cfg(feature = "rot")]
    pub fn advance_rot(&mut self, seconds: f64) -> bool {
        if !(seconds > 0.0) { return false }
        #[cfg(feature = "bodies")]
        self.land();
        self.sim.sync();
        // The plants' calendar gives the rain, so it starts with rot, and
        // the two count their days from the same one.
        #[cfg(feature = "plants")]
        self.ready_flora();
        let edits = self.edits;
        let valley = self.valley.is_some();
        let (r, seen) = self.rot.get_or_insert_with(|| (fv_rot::Rot::new(), u64::MAX));
        // Blood from before rot started has waited for it. (Before it takes on the
        // ground, blood and all.)
        #[cfg(feature = "bodies")]
        if let Some(b) = self.bodies.as_mut() { take_blood(b, r, &self.sim) }
        take_dead(r, seen, edits, valley, &self.sim);
        *seen = edits;
        // Urine from before rot started has waited for it.
        #[cfg(feature = "bodies")]
        if let Some(b) = self.bodies.as_mut() { take_urine(b, r, &mut self.sim) }
        // In the valley `advance` first takes ground laid bare (burnt, dug);
        // take it here instead, so the labelling below covers it too.
        if valley { r.adopt_laid_bare(&self.sim); }
        // The plants' live soil matter is never rotted.
        #[cfg(feature = "plants")]
        if let Some(f) = self.flora.as_ref() { hand_over_live(f, r, &self.sim, &mut self.live_last) }
        let ms = (seconds * 1000.0) as i64;
        // The plants' weather, day by day: the ground comes to each day's
        // temperature (not in the valley yet), and its rain falls on what
        // lies there (WO25's
        // columns leave it to rot there; the rest of the ground gets the same
        // days' rain when the plants grow through them). The page skips rot,
        // then plants, so rot reads on from its own last day, and never lags
        // behind the plants'.
        #[cfg(feature = "plants")]
        if let Some(f) = self.flora.as_ref() {
            self.rain_day = self.rain_day.max(f.day);
            while self.rot.as_ref().is_some_and(|r| r.0.days_last() < ms) {
                // (Lying snow keeps the day's rain and snow till it melts.)
                let water = self.snow_day(self.rain_day);
                let (Some(f), Some((r, _))) = (self.flora.as_ref(), self.rot.as_mut()) else { break };
                let mut d = f.weather_on_day(self.rain_day);
                if let Some(um) = water { (d.rain_um, d.snow_um) = (um, 0) }
                r.weather_ahead([d]);
                self.rain_day += 1;
            }
        }
        if let Some((r, _)) = self.rot.as_mut() { r.advance(&mut self.sim, ms) }
        self.edits += 1;
        true
    }

    /// Run `n` ticks. Returns the mean ms per tick.
    pub fn step(&mut self, n: u32) -> f64 {
        #[cfg(feature = "phase-timing")]
        let before = self.sim.clock.ns;
        let t0 = now_ms();
        for _ in 0..n { self.release(); self.tick_once() }
        let ms = (now_ms() - t0) / n.max(1) as f64;
        #[cfg(feature = "phase-timing")]
        for k in 0..PHASES { self.phase_ms[k] = (self.sim.clock.ns[k] - before[k]) as f64 / 1e6 / n.max(1) as f64 }
        ms
    }

    /// The overlay's numbers, as JSON: tick, hash, the books' gaps (µJ and
    /// mg, as strings), the first impossible store (or null), awake cells,
    /// all cells, pieces, ms per phase over the last `step`, edits so far.
    pub fn stats(&self) -> String { self.stats_with(&self.books_json()) }

    /// [`Sandbox::stats`], with the costly part (the world's hash, the
    /// books' gaps and the first impossible store: about 100 ms a call on
    /// a burning 50 m valley) worked out only when `full`, or when it was
    /// never worked out; otherwise the last one again, with `books_tick`
    /// saying which tick it is for. Read only: nothing changes the sim.
    pub fn stats_every(&mut self, full: bool) -> String {
        if full || self.books_cache.is_none() { self.books_cache = Some(self.books_json()) }
        self.stats_with(self.books_cache.as_deref().unwrap_or(""))
    }

    /// What goes into [`Sandbox::digest`], part by part, so two peers whose
    /// digests differ can see where: "world … own … bodies … plants … rot".
    fn digest_parts(&self) -> String {
        let fnv = |b: &[u8]| b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, x| (h ^ *x as u64).wrapping_mul(0x0100_0000_01b3));
        #[allow(unused_mut)]
        let mut s = format!("world {} own {}", crate::hex(self.sim.hash()), crate::hex(fnv(&self.own_state())));
        #[cfg(feature = "bodies")]
        s.push_str(&format!(" bodies {}", crate::hex(self.bodies.as_ref().map_or(0, |b| b.digest()))));
        #[cfg(feature = "plants")]
        s.push_str(&format!(" plants {}", crate::hex(self.flora.as_ref().map_or(0, |f| f.digest()))));
        #[cfg(feature = "rot")]
        s.push_str(&format!(" rot {}", crate::hex(self.rot.as_ref().map_or(0, |(r, _)| r.digest()))));
        s
    }

    /// The costly part of the stats, as JSON fields (with the cells alight).
    fn books_json(&self) -> String {
        let t = self.sim.totals();
        let imp = self.sim.first_impossible().map(|i| { let s = format!("{i:?}"); s.chars().take(160).collect::<String>() });
        format!(
            "\"books_tick\":{},\"lit\":{},\"hash\":\"{}\",\"digest\":\"{}\",\"digest_parts\":\"{}\",\"energy_gap\":\"{}\",\"mass_gap\":\"{}\",\"first_impossible\":{}",
            self.sim.world.tick, self.sim.world.cells.iter().filter(|c| c.lit).count(), crate::hex(self.sim.hash()), crate::hex(self.digest()), self.digest_parts(), self.sim.books.energy_gap(&t), self.sim.books.mass_gap(&t),
            match imp { Some(s) => format!("{:?}", s), None => "null".into() },
        )
    }

    fn stats_with(&self, books: &str) -> String {
        let w = &self.sim.world;
        let (awake, levels) = match self.valley.as_deref() {
            Some(v) => {
                let (f, c, n) = v.counts(&self.sim);
                // The running limits (fv-core `levels::Limits`): "held" while
                // the fire waits at its edge, "coarser" from 75 % of a count.
                let limit = self.sim.levels.as_deref().map_or("", |l| if l.held_by_limit() { "held" } else if l.limit_now >= fv_core::levels::LimitNow::Coarser { "coarser" } else { "" });
                (f * BRICK_CELLS, format!("{{\"fine\":{f},\"coarse\":{c},\"absent\":{n},\"pending\":{},\"unsummarised\":{},\"limit\":\"{limit}\"}}", v.pending.len(), v.unsummarised()))
            }
            None => ((0..w.bricks()).filter(|b| !w.sleep.enabled || w.sleep.is_awake(*b)).count() * BRICK_CELLS, "null".into()),
        };
        let names = PHASE_NAMES;
        let phases: Vec<String> = names.iter().zip(self.phase_ms).map(|(k, v)| format!("\"{k}\":{v:.3}")).collect();
        format!(
            "{{\"tick\":{},{},\"active_cells\":{},\"cells\":{},\"pieces\":{},\"in_flight\":{},\"edits\":{},\"levels\":{},\"phases\":{{{}}}}}",
            w.tick, books,
            awake, w.cells.len(), self.sim.bodies.pieces.len(), self.sim.bodies.in_flight(), self.edits, levels, phases.join(","),
        )
    }

    /// This tick's view in the compact form ([`view_wire`]).
    pub fn view(&mut self) -> Vec<u8> {
        self.sim.sync();
        if let Some(valley) = self.valley.as_mut() {
            let (v, patch) = valley.view(&self.sim);
            return crate::valley::encode(&self.sim.world, valley.nb, &v, patch.as_ref(), valley.far_blend());
        }
        let v = self.viewer.view_sim(&self.sim);
        view_wire::encode(&v)
    }
}

/// The WebAssembly memory's size in bytes (0 natively).
#[wasm_bindgen]
pub fn memory_bytes() -> f64 {
    #[cfg(target_arch = "wasm32")]
    { (core::arch::wasm32::memory_size(0) * 65536) as f64 }
    #[cfg(not(target_arch = "wasm32"))]
    { 0.0 }
}

pub(crate) fn now_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    { perf_now() }
    #[cfg(not(target_arch = "wasm32"))]
    {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1e3
    }
}

/// Rot takes the dead matter it doesn't have yet. In a box, every cell
/// that is surely dead, once per edit. In the valley, only when rot starts,
/// and only the ground's top layer (WO22's `adopt_surface`): the soil deeper
/// down is taken as steady, and a scan of the whole valley costs a quarter
/// of a second; later dead matter there is adopted where it's made: a
/// body's flesh at its death, a tool's edit on the tick after it lands
/// (`rot_edits`).
#[cfg(feature = "rot")]
fn take_dead(r: &mut fv_rot::Rot, seen: &u64, edits: u64, valley: bool, sim: &Sim) {
    if valley { if *seen == u64::MAX { r.adopt_surface(sim); } }
    else if *seen != edits { adopt_new(r, sim) }
}

/// Tells rot of the blood that has gone into the ground since the last time, so it
/// rots as blood and not as old grass. (Where nothing rots, on stone, there is
/// nothing to tell.)
#[cfg(all(feature = "bodies", feature = "rot"))]
fn take_blood(bodies: &mut fv_body::Bodies, r: &mut fv_rot::Rot, sim: &Sim) {
    for b in std::mem::take(&mut bodies.bloodied) { if b.volatile > 0 { r.add_soft(sim, b.at.map(|v| v as usize), b.volatile); } }
}

/// Hands rot the urine people and animals have let go since the last time:
/// its urea feeds the soil it went into. What rot can't take now (soil too
/// dry) stays in the list, which is saved, and is offered
/// again next time.
#[cfg(all(feature = "bodies", feature = "rot"))]
fn take_urine(bodies: &mut fv_body::Bodies, r: &mut fv_rot::Rot, sim: &mut Sim) {
    bodies.wetted.retain(|u| u.urea > 0 && r.add_urea(sim, u.at.map(|v| v as usize), u.urea).is_none());
}

/// Start rotting the dead matter rot doesn't track yet (as
/// `Rot::adopt_all`, without restarting what's already rotting).
#[cfg(feature = "rot")]
fn adopt_new(r: &mut fv_rot::Rot, sim: &Sim) {
    let w = &sim.world;
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
        let at = [x, y, z];
        if !r.patches.contains_key(&at) && fv_rot::Rot::dead_for_sure(sim, at) { r.adopt(sim, at); }
    }}}
}

/// The sandbox's flora: seeded from the world, starting in spring (day 100).
/// On real weather: it begins on 11 April 1962, and that first winter is the
/// hard one of 1962-63. Set for play-testing (WO25's advice): light is
/// measured for fewer ticks, so a skipped season takes seconds.
#[cfg(feature = "plants")]
fn new_flora(sim: &Sim) -> fv_plants::flora::Flora {
    let mut f = fv_plants::flora::Flora::new(sim, sim.world.seed, 100);
    f.climate = fv_plants::calendar::Climate::lyneham();
    f.light_ticks = 4;
    f
}

/// Tells rot the plants' live matter (`Rot::set_live`): roots, reserves
/// and seed in the soil, and the live share of each grass cell; 0 for cells
/// live last time and not now (dead roots and grass become litter). As
/// fv-rot's own plants test hands it over.
#[cfg(all(feature = "plants", feature = "rot"))]
fn hand_over_live(flora: &fv_plants::flora::Flora, rot: &mut fv_rot::Rot, sim: &Sim, last: &mut std::collections::BTreeMap<[usize; 3], i64>) {
    // The live tissue's volatile part, exact for each tissue (WO25's
    // figures, b356f5c), which is what rot holds as live.
    let mut now: std::collections::BTreeMap<_, _> = flora.live_soil_volatile(sim).into_iter().collect();
    // Standing grass too (WO22, e73e637): rot keeps its live share and
    // rots the dead rest; a grass cell no longer live gets 0 (all dead).
    for (at, _) in flora.grass_cells(sim) { if let Some(v) = flora.grass_volatile_at(sim, at) { now.insert(at, v); } }
    // On two levels only the cells rot already tracks are labelled: a label
    // adopts a cell, and the whole meadow's living soil adopted is slow and
    // wrong (WO22: rot tracks dead things and the ground round them there).
    // So every path that adopts calls this after its adoptions: advance_rot
    // (after taking ground laid bare), a death, grow_days (after dead wood)
    // and a tick that adopted a tool's edit.
    if sim.levels.is_some() { now.retain(|at, _| rot.patches.contains_key(at)) }
    for c in last.keys() { if !now.contains_key(c) { rot.set_live_volatile(*c, 0, sim) } }
    for (&c, &v) in &now { rot.set_live_volatile(c, v, sim) }
    // Humus rots slower under living plants. Looked at afresh only as they grow
    // (`grow_days`): it takes 27 ms in the 50 m valley.
    if !rot.knows_cover() { rot.set_covered(flora.covered_columns(sim)) }
    *last = now;
}

#[cfg(test)]
mod review_tests {
    use super::*;

    /// The v4 review's finding 9, and the peer design (lead, 25 Dec): a
    /// sandbox save's valley flag only on a generated world, and its world
    /// the very valley the page makes for its width, seed and season.
    /// Before, a whole box saved with a valley flag panicked drawing
    /// (`valley.rs`, "a generated pool"). Refused on the peer path and the
    /// local one, saying why; the page's own reads on both.
    #[test]
    fn a_valley_flag_on_a_world_that_isnt_that_valley_is_refused() {
        let s = |mut s: Sandbox, args: Option<(u32, u64, i64)>| { s.valley_args = args; s.save_bytes().unwrap() };
        let whole = s(Sandbox::from_sim(Sim::new(flat(16, 16, 16, 1), Sky::afternoon())), Some((8, 7, 1_000)));
        let bigger = s(Sandbox::generated_in(32, 7, 1_000).ok().unwrap(), Some((8, 7, 1_000)));
        let smaller = s(Sandbox::generated_in(8, 7, 1_000).ok().unwrap(), Some((24, 7, 1_000)));
        let flagless = s(Sandbox::generated_in(8, 7, 1_000).ok().unwrap(), None);
        let reseeded = s(Sandbox::generated_in(8, 7, 1_000).ok().unwrap(), Some((8, 9, 1_000)));
        let resized = s(Sandbox::generated_in(8, 7, 1_000).ok().unwrap(), Some((8, 7, 0)));
        let own = s(Sandbox::generated_in(8, 7, 1_000).ok().unwrap(), Some((8, 7, 1_000)));
        for (name, b, peer, local) in [
            ("a whole box flagged a valley", &whole, Some("isn't generated"), Some("isn't generated")),
            ("a 32 m valley saved as 8 m", &bigger, Some("isn't that valley's"), Some("isn't that valley's")),
            ("an 8 m valley saved as 24 m", &smaller, Some("isn't that valley's"), Some("isn't that valley's")),
            ("a valley saved without its flag", &flagless, Some("not of a valley whose world is generated"), Some("not of a valley whose world is generated")),
            ("a valley saved with another seed", &reseeded, Some("generator isn't the page's"), None),
            ("a valley saved with another season", &resized, Some("generator isn't the page's"), None),
            ("the page's own", &own, None, None),
        ] {
            for (path, r, says) in [("peer", Sandbox::load_bytes(b), peer), ("local", Sandbox::load_bytes_local(b), local)] {
                match (r, says) {
                    (Err(e), Some(says)) => assert!(e.contains(says), "{name}, {path}: {e}"),
                    (Err(e), None) => panic!("{name}, {path}: refused: {e}"),
                    (Ok(_), Some(_)) => panic!("{name}, {path}: read"),
                    (Ok(mut s), None) => { let _ = s.view(); s.step(2); }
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

    /// The v4 review's finding 10: a held flame for a tick that isn't one to
    /// come (NaN, past, not whole, past u64) panicked at `Sim::schedule`'s
    /// assert: refused, saying why. One to come is queued.
    #[test]
    fn a_flame_for_a_tick_that_isnt_to_come_is_refused() {
        let mut e = crate::Engine::new(5, 32, 32, 40);
        let _ = e.step();
        let now = e.sim().world.tick as f64;
        for t in [f64::NAN, f64::INFINITY, -1.0, now - 1.0, now + 0.5, 1e30] { assert!(e.schedule_heat_bytes(t, 0, 0, 1, 1, 1, 10).unwrap_err().contains("not a tick to come"), "{t}") }
        assert!(e.schedule_heat_bytes(now + 2.0, 0, 0, 1, 1, 1, -5).unwrap_err().contains("command refused"));
        e.schedule_heat_bytes(now, 0, 0, 1, 1, 1, 10).unwrap();
        e.schedule_heat_bytes(now + 2.0, 0, 1, 1, 1, 1, 10).unwrap();
    }
}

#[cfg(test)]
mod engine_peer_tests {
    /// The peer design for `Engine::import` (peers.ts): its scenes are whole
    /// boxes, so a peer's generated world or one on levels is refused, and
    /// its own scene reads.
    #[test]
    fn an_engine_peer_sends_only_its_whole_box_scenes() {
        let mut e = crate::Engine::new(5, 32, 32, 40);
        let own = loop { let _ = e.step(); if let Ok(b) = fv_core::checkpoint::try_export(e.sim()) { break b } };
        assert_eq!(crate::Engine::import_bytes(&own).map(|b| b.sim().hash()).ok(), Some(e.sim().hash()));
        let (sim, _) = crate::valley::build_in(16, 7, 1_000);
        let why = crate::Engine::import_bytes(&fv_core::checkpoint::export(&sim)).err().expect("refused");
        assert!(why.contains("not a checkpoint") || why.contains("never generated"), "{why}");
    }
}

/// For native tools (fv-soak's nightly speed check), not the page.
#[cfg(feature = "bodies")]
impl Sandbox {
    /// A body of `build` on the ground under cell (x, y, z), put in
    /// `posture` if given (a deer bedded, a person sitting). Its id.
    pub fn place_build(&mut self, x: i64, y: i64, z: i64, build: fv_body::body::Build, posture: Option<fv_body::wild::Posture>) -> u64 {
        self.sim.sync();
        let b = self.bodies.get_or_insert_with(fv_body::Bodies::default);
        let id = b.place(x, y, z, build, &self.sim.world);
        if let Some(p) = posture { b.act(id, fv_body::Act::Posture(p), &mut self.sim); }
        self.last_body = Some(id);
        self.edits += 1;
        id
    }
}
