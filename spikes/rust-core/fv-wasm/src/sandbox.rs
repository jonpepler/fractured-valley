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
use fv_game::save::{From, VALLEY_METRES};
use fv_game::Game;
use wasm_bindgen::prelude::*;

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
    /// The world and everything living in it. The rest here is the page's: what it shows and hears.
    pub(crate) game: Game,
    viewer: Viewer,
    /// The phase clock when the last `step` began, and the last step's means.
    phase_ms: [f64; PHASES],
    /// How the generated valley is drawn, if it is one.
    valley: Option<Box<crate::valley::Valley>>,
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
    /// Blends each body's picture from act to act, so none jumps (an animal
    /// gets up rump first, slack arms trail). View only: not saved.
    #[cfg(feature = "bodies")]
    smoother: fv_body::pose::Smoother,
    /// The plants' looks for drawing (`fv_plants::foliage::looks`), made
    /// again only when the plants grow or one is planted: a valley's list
    /// is 100 k cells and 25 ms to make.
    #[cfg(feature = "plants")]
    leafy: Vec<fv_draw::Leafy>,
    /// The living trees' branches and twigs, made with it.
    #[cfg(feature = "plants")]
    twigs: Vec<fv_draw::Twig>,
    /// `Game::looks` when those were made.
    #[cfg(feature = "plants")]
    looked: u64,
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
    pub fn from_sim(sim: Sim) -> Sandbox { Sandbox::of(Game::new(sim)) }

    /// The page round a game: how it is drawn is worked out from it.
    fn of(game: Game) -> Sandbox {
        #[cfg(all(target_arch = "wasm32", feature = "phase-timing"))]
        { let _ = fv_core::sim::CLOCK.set(browser_clock); }
        let valley = game.place().map(|p| Box::new(crate::valley::Valley::of(game.sim(), p)));
        #[allow(unused_mut)]
        let mut s = Sandbox { game, viewer: Viewer::new(), phase_ms: [0.0; PHASES], valley, build: None, saved_build: None, covers_sent: None, foliage_sent: None, books_cache: None, #[cfg(feature = "bodies")] smoother: Default::default(), #[cfg(feature = "plants")] leafy: Vec::new(), #[cfg(feature = "plants")] twigs: Vec::new(), #[cfg(feature = "plants")] looked: 0, #[cfg(feature = "bodies")] talk: Default::default(), #[cfg(feature = "bodies")] panting: Default::default(), #[cfg(feature = "sound")] sound: None };
        s.look_again();
        s
    }

    /// The plants' looks, made again if they have changed.
    fn look_again(&mut self) {
        #[cfg(feature = "plants")]
        if let Some(f) = self.game.flora().filter(|_| self.looked != self.game.looks()) {
            (self.leafy, self.twigs) = fv_plants::foliage::looks(f, self.game.sim());
            self.looked = self.game.looks();
        }
    }

    /// What the page follows tick by tick, told of the tick just done.
    #[allow(unused_variables)]
    fn told(&mut self) -> (&mut Game, impl FnMut(&Game) + '_) {
        let Sandbox { game, #[cfg(feature = "bodies")] talk, #[cfg(feature = "bodies")] panting, #[cfg(feature = "sound")] sound, .. } = self;
        (game, move |game: &Game| {
            // Who is gone, or out of their senses, says no more.
            #[cfg(feature = "bodies")]
            if let Some(b) = game.bodies() {
                let tick = game.sim().world.tick;
                for b in &b.list {
                    let p = panting.entry(b.id).or_insert((Default::default(), b.store, b.stomach));
                    // (What has left its fat, and its food: 2·10⁻¹⁹ J each, as `fv_body` counts.)
                    let burnt = ((p.1 - b.store) + (p.2 - b.stomach).max(0)).max(0) as f64 * 2e-19;
                    p.0.tick(burnt, b.basal_q() as f64 * 2e-19);
                    (p.1, p.2) = (b.store, b.stomach);
                }
                if panting.len() > b.list.len() { panting.retain(|id, _| b.list.iter().any(|b| b.id == *id)) }
                let gone: Vec<u64> = talk.now(tick).map(|(u, _)| u.who).filter(|w| b.list.iter().find(|b| b.id == *w).is_none_or(|b| b.faint != fv_body::wounds::Faint::No)).collect();
                for who in gone { talk.stop(who, tick) }
            }
            // Sound: read the tick's events and what reached the listener.
            // Only reads; its state is its own (world hashes equal on or off).
            #[cfg(feature = "sound")]
            if let Some(s) = sound.as_mut() { s.after_tick(game.sim(), #[cfg(feature = "bodies")] game.bodies()) }
        })
    }

    /// One tick, and the page told of it.
    fn tick_once(&mut self) {
        let (game, mut told) = self.told();
        game.tick();
        told(game);
        drop(told);
        self.look_again();
    }
    pub fn sim(&self) -> &Sim { self.game.sim() }
    /// The generated valley's drawing state, if this is one (probes).
    #[doc(hidden)]
    pub fn valley_state(&self) -> Option<&crate::valley::Valley> { self.valley.as_deref() }

    /// [`Sandbox::save`] with its reason as text (tests, examples).
    pub fn save_bytes(&mut self) -> Result<Vec<u8>, String> { Ok(frame(&self.game.save()?, self.build.as_ref())) }

    /// See [`Sandbox::state_digest`].
    pub fn digest(&self) -> u64 { self.game.digest() }

    /// [`Sandbox::set_build`] with its reason as text (tests, examples).
    pub fn set_build_text(&mut self, hex: &str) -> Result<(), String> {
        self.build = if hex.is_empty() { None } else { Some(build_of_hex(hex)?) };
        Ok(())
    }

    /// [`Sandbox::load`] with its reason as text (tests, examples).
    pub fn load_bytes(bytes: &[u8]) -> Result<Sandbox, String> { Sandbox::open(bytes, From::Peer) }

    /// [`Sandbox::load_local`] with its reason as text (tests, examples).
    pub fn load_bytes_local(bytes: &[u8]) -> Result<Sandbox, String> { Sandbox::open(bytes, From::Own) }

    /// [`Sandbox::load_local_before_27_dec`] with its reason as text.
    pub fn load_bytes_local_before_27_dec(bytes: &[u8]) -> Result<Sandbox, String> { Sandbox::open(bytes, From::OwnBefore27Dec) }

    /// The game in a sandbox save, and the page round it.
    fn open(bytes: &[u8], from: From) -> Result<Sandbox, String> {
        let (saved_build, bytes) = unframe(bytes)?;
        Ok(Sandbox { saved_build, ..Sandbox::of(Game::load(bytes, from)?) })
    }

    /// [`Sandbox::living_now`] as the screen shows it: each body blended from
    /// how it was last drawn. Once a drawn frame, in time order.
    pub fn living_drawn(&mut self) -> fv_draw::Living {
        #[allow(unused_mut)]
        let mut l = self.living_now();
        #[cfg(feature = "bodies")]
        if let Some(b) = self.game.bodies() {
            l.figures = self.smoother.smooth(std::mem::take(&mut l.figures), &b.list, Some(&self.game.sim().world), self.game.sim().world.tick, 0.0);
        }
        l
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
        let Some(b) = self.game.bodies().and_then(|b| b.list.iter().find(|b| b.id == u.who)) else { return false };
        if b.faint != fv_body::wounds::Faint::No { return false }
        u.began = self.game.sim().world.tick;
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
    pub fn bodies(&self) -> Option<&fv_body::Bodies> { self.game.bodies() }
    /// The minds living in bodies, while there are any.
    #[cfg(feature = "lives")]
    pub fn lives(&self) -> Option<&fv_lives::Lives> { self.game.lives() }
    /// The people, to set up a run or a test outside the browser.
    #[cfg(feature = "bodies")]
    pub fn bodies_mut(&mut self) -> Option<&mut fv_body::Bodies> { self.game.for_tests().bodies.as_mut() }

    /// The game itself, to read.
    pub fn game(&self) -> &Game { &self.game }
    #[cfg(feature = "plants")]
    pub fn lying_snow(&self) -> Option<&fv_core::snow::Snow> { self.game.lying_snow() }
    /// [`Game::lie_through`] (tests).
    #[cfg(feature = "plants")]
    pub fn lie_through(&mut self, day: u64) { self.game.lie_through(day) }
    /// [`Game::snow_water_waiting`] (tests, probes).
    #[cfg(feature = "plants")]
    pub fn snow_water_waiting(&self) -> (usize, i64, u64) { self.game.snow_water_waiting() }
    /// [`Game::snow_clock_bytes`] (tests).
    #[cfg(feature = "plants")]
    pub fn snow_clock_bytes(&self) -> Vec<u8> { self.game.snow_clock_bytes() }

    /// Rot and mould, once started (see [`Sandbox::advance_rot`]).
    #[cfg(feature = "rot")]
    pub fn rot(&self) -> Option<&fv_rot::Rot> { self.game.rot() }
    /// The day of the plants' calendar rot's weather has reached.
    #[cfg(all(feature = "plants", feature = "rot"))]
    pub fn rain_day(&self) -> u64 { self.game.rain_day() }
    /// The plants, once started (see [`Sandbox::grow_days`]).
    #[cfg(feature = "plants")]
    pub fn flora(&self) -> Option<&fv_plants::flora::Flora> { self.game.flora() }
    /// The plants, to change their settings (tests and examples).
    #[cfg(feature = "plants")]
    pub fn flora_mut(&mut self) -> Option<&mut fv_plants::flora::Flora> { self.game.for_tests().flora.as_mut() }
    /// The living things to draw now (see [`Sandbox::living`]). Nothing makes
    /// figures or covers yet (bodies, animals and colonies land with WO24,
    /// WO26 and WO22/25); the wind is the sim's mean wind.
    pub fn living_now(&self) -> fv_draw::Living {
        let w = self.game.sim().flow.wind_mean;
        #[allow(unused_mut)]
        let mut figures = Vec::new();
        #[cfg(feature = "bodies")]
        if let Some(b) = self.game.bodies() { figures = b.figures(Some(&self.game.sim().world), self.game.sim().world.tick, 0.0) }
        #[allow(unused_mut)]
        let mut covers = Vec::new();
        #[cfg(feature = "rot")]
        if let Some(r) = self.game.rot() { covers = r.covers(self.game.sim()) }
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
        fv_draw::Living { tick: self.game.sim().world.tick, figures, covers, foliage, twigs, wind: fv_draw::Wind { xy: [w[0] as f32 / 1000.0, w[1] as f32 / 1000.0], gust: 0.0 }, ..Default::default() }
    }

    /// Forget which covers the screen has (a new screen).
    pub fn resend_covers(&mut self) { self.covers_sent = None; self.foliage_sent = None }
    /// The simulation, to set up a run outside the browser (examples).
    pub fn sim_mut(&mut self) -> &mut Sim { self.game.for_tests().sim }

    /// The valley's drawing (if a valley) and the simulation it draws, at
    /// once (for tests driving the drawing view by view; view only).
    pub fn valley_with_sim(&mut self) -> (Option<&mut crate::valley::Valley>, &Sim) { (self.valley.as_deref_mut(), self.game.sim()) }
    /// Mean ms per phase over the last `step` (zeros without `phase-timing`).
    pub fn phase_ms(&self) -> [f64; PHASES] { self.phase_ms }
    /// The valley's bricks, and bricks drawn so far (see [`crate::valley::Valley::fill_counts`]).
    pub fn fill_counts(&self) -> (usize, u64) { self.valley.as_ref().map_or((0, 0), |v| v.fill_counts()) }
    /// The valley's view as the renderer gets it (examples and tests).
    pub fn valley_view(&mut self) -> Option<fv_core::view::View> {
        self.game.sync();
        let v = self.valley.as_mut()?;
        Some(v.view(self.game.sim()).0)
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
        Ok(Sandbox::of(Game::valley(metres, seed as u64, if dryness < 0 { -1 } else { dryness.min(1_000) as i64 })))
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
        let w = &self.game.sim().world;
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
        if let Some(v) = self.valley.as_mut() { v.fill(self.game.sim(), ms) }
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

    pub fn size(&self) -> Vec<u32> { let w = &self.game.sim().world; vec![w.nx as u32, w.ny as u32, w.nz as u32] }
    pub fn tick(&self) -> f64 { self.game.sim().world.tick as f64 }
    pub fn hash(&self) -> String { crate::hex(self.game.sim().hash()) }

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
            if !self.game.inside(x, y, z) { continue }
            let bonds = if bonded { Self::block_bonds(i, j, k, d) } else { 0 };
            let fill = fill_of(kind, substance, bonds, um).map_err(err)?;
            let command = Command::Put { x: x as u16, y: y as u16, z: z as u16, fill, t };
            // (A temperature a cell may have: `Command::check`, which every
            // peer also applies when the tick comes.)
            command.check(self.game.sim().world.subs.len()).map_err(|e| err(&e))?;
            self.game.edit(command);
            n += 1;
        }}}
        Ok(n)
    }

    /// Hold a flame to a cell: `joules` this coming tick.
    pub fn heat(&mut self, x: i32, y: i32, z: i32, joules_: i32) -> bool {
        if !self.game.inside(x, y, z) { return false }
        // (A flame's heat, never taken out: `Command::check`, which every
        // peer also applies when the tick comes.)
        let command = Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(joules_ as i64) };
        if command.check(self.game.sim().world.subs.len()).is_err() { return false }
        self.game.schedule(command);
        true
    }

    /// The mean wind the box sits in, mm/s along x and y (gusts and the
    /// ramp to it as `fv_core::flow::Flow`'s; 500, 120 by default).
    pub fn set_wind(&mut self, x: i32, y: i32) { self.game.set_wind(x as i64, y as i64) }

    /// Turn sound on or off (an early test: fv-sound). On: after each tick the events are read
    /// off the world and what reaches the listener is buffered for
    /// [`Sandbox::sound_take`]. Off (the default): nothing is kept and the
    /// page runs exactly as it always did. Never changes the world: hashes
    /// are identical either way.
    #[cfg(feature = "sound")]
    pub fn sound_on(&mut self, on: bool) {
        if on && self.sound.is_none() {
            let w = &self.game.sim().world;
            let at = [w.nx as i32 / 2, w.ny as i32 / 2, w.nz as i32 / 2];
            #[allow(unused_mut)]
            let mut sound = crate::sound::Sound::new(at);
            self.game.listen(true);
            // Whoever is in the middle of saying something is heard from there on.
            #[cfg(feature = "bodies")]
            if let Some(b) = self.game.bodies() {
                let tick = self.game.sim().world.tick;
                for (u, _) in self.talk.now(tick) { if let Some(b) = b.list.iter().find(|b| b.id == u.who) { sound.creatures.say(b, u, tick); } }
            }
            self.sound = Some(sound);
        } else if !on {
            self.sound = None;
            self.game.listen(false);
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
        let list = self.game.bodies().map_or(&[][..], |b| &b.list);
        let each: Vec<String> = self.talk.now(self.game.sim().world.tick).filter_map(|(u, p)| {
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
        crate::living::encode_with_sky(&l, covers, foliage, Some(&self.game.sim().sky))
    }

    /// Skip `seconds` ahead for rot and mould (WO22's slow clock): dead
    /// matter decays, soil takes up what it leaves. Starts rot on the first
    /// call, and from then on every tick rots too (in the valley, the
    /// ground's top layer: see `take_dead`). False for nothing to skip. Between ticks, from a button.
    /// How many cells rot tracks (0 before it starts): the page sizes its
    /// skip steps by it (WO22: past ~50 000, each call's own cost
    /// dominates, so fewer, longer calls). View only.
    #[cfg(feature = "rot")]
    pub fn rot_cells(&self) -> u32 { self.game.rot().map_or(0, |r| r.patches.len() as u32) }

    /// [`Game::plant`]: a seedling's id + 1, 0 where it can't grow, `u32::MAX` if it comes on a tick soon after.
    #[cfg(feature = "plants")]
    pub fn plant(&mut self, x: i32, y: i32, z: i32, kind: &str) -> u32 { let k = self.game.plant(x, y, z, kind); self.look_again(); k }

    /// [`Game::grow_days`]: the plants' skip ahead.
    #[cfg(feature = "plants")]
    pub fn grow_days(&mut self, days: u32) -> bool {
        let (game, mut told) = self.told();
        let went = game.grow_days(days, &mut told);
        drop(told);
        self.look_again();
        went
    }

    /// [`Game::advance_rot`]: rot and mould's skip ahead.
    #[cfg(feature = "rot")]
    pub fn advance_rot(&mut self, seconds: f64) -> bool {
        let (game, mut told) = self.told();
        let went = game.advance_rot(seconds, &mut told);
        drop(told);
        self.look_again();
        went
    }

    /// [`Game::place_body`]: a person on the ground under cell (x, y, z). Their id.
    #[cfg(feature = "bodies")]
    pub fn place_body(&mut self, x: i32, y: i32, z: i32, plan: &str) -> u32 { self.game.place_body(x, y, z, plan) }

    /// [`Game::place_roe`]: a roe deer living by her own mind, and the date if she is the first. Her id.
    #[cfg(feature = "lives")]
    pub fn place_roe(&mut self, x: i32, y: i32, z: i32, seed: u32, day_of_year: u32, second_of_day: u32) -> u32 { self.game.place_roe(x, y, z, seed, day_of_year, second_of_day) }

    /// [`Game::place_animal`]: the page's "animal" tool. Its id, or 0 if it can't be.
    #[cfg(feature = "lives")]
    pub fn place_animal(&mut self, x: i32, y: i32, z: i32, kind: &str) -> u32 { self.game.place_animal(x, y, z, kind) }

    /// [`Game::why_no_animal`]: why an animal can't be put at column (x, y), or nothing.
    #[cfg(feature = "lives")]
    pub fn why_no_animal(&self, x: i32, y: i32) -> String { self.game.why_no_animal(x, y) }

    /// [`Game::walk_to`]: send the person placed last to cell (x, y).
    #[cfg(feature = "bodies")]
    pub fn walk_to(&mut self, x: i32, y: i32, run: bool) -> bool { self.game.walk_to(x, y, run) }

    /// [`Game::body_dies`]: the person placed last dies.
    #[cfg(all(feature = "bodies", feature = "rot"))]
    pub fn body_dies(&mut self) -> bool { self.game.body_dies() }

    /// [`Game::lie_snow`]: lets the snow lie, or stops it.
    #[cfg(feature = "plants")]
    pub fn lie_snow(&mut self, on: bool) -> bool { self.game.lie_snow(on) }

    /// [`Game::snow_lying_mm`]: how deep it lies, mm.
    #[cfg(feature = "plants")]
    pub fn snow_lying_mm(&self) -> f64 { self.game.snow_lying_mm() }

    /// Run `n` ticks. Returns the mean ms per tick.
    pub fn step(&mut self, n: u32) -> f64 {
        #[cfg(feature = "phase-timing")]
        let before = self.game.sim().clock.ns;
        let t0 = now_ms();
        for _ in 0..n { self.tick_once() }
        let ms = (now_ms() - t0) / n.max(1) as f64;
        #[cfg(feature = "phase-timing")]
        for k in 0..PHASES { self.phase_ms[k] = (self.game.sim().clock.ns[k] - before[k]) as f64 / 1e6 / n.max(1) as f64 }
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

    /// The costly part of the stats, as JSON fields (with the cells alight).
    fn books_json(&self) -> String {
        let t = self.game.sim().totals();
        let imp = self.game.sim().first_impossible().map(|i| { let s = format!("{i:?}"); s.chars().take(160).collect::<String>() });
        format!(
            "\"books_tick\":{},\"lit\":{},\"hash\":\"{}\",\"digest\":\"{}\",\"digest_parts\":\"{}\",\"energy_gap\":\"{}\",\"mass_gap\":\"{}\",\"first_impossible\":{}",
            self.game.sim().world.tick, self.game.sim().world.cells.iter().filter(|c| c.lit).count(), crate::hex(self.game.sim().hash()), crate::hex(self.digest()), self.game.digest_parts(), self.game.sim().books.energy_gap(&t), self.game.sim().books.mass_gap(&t),
            match imp { Some(s) => format!("{:?}", s), None => "null".into() },
        )
    }

    fn stats_with(&self, books: &str) -> String {
        let w = &self.game.sim().world;
        let (awake, levels) = match self.valley.as_deref() {
            Some(v) => {
                let (f, c, n) = v.counts(self.game.sim());
                // The running limits (fv-core `levels::Limits`): "held" while
                // the fire waits at its edge, "coarser" from 75 % of a count.
                let limit = self.game.sim().levels.as_deref().map_or("", |l| if l.held_by_limit() { "held" } else if l.limit_now >= fv_core::levels::LimitNow::Coarser { "coarser" } else { "" });
                (f * BRICK_CELLS, format!("{{\"fine\":{f},\"coarse\":{c},\"absent\":{n},\"pending\":{},\"unsummarised\":{},\"limit\":\"{limit}\"}}", self.game.waiting().len(), v.unsummarised()))
            }
            None => ((0..w.bricks()).filter(|b| !w.sleep.enabled || w.sleep.is_awake(*b)).count() * BRICK_CELLS, "null".into()),
        };
        let names = PHASE_NAMES;
        let phases: Vec<String> = names.iter().zip(self.phase_ms).map(|(k, v)| format!("\"{k}\":{v:.3}")).collect();
        format!(
            "{{\"tick\":{},{},\"active_cells\":{},\"cells\":{},\"pieces\":{},\"in_flight\":{},\"edits\":{},\"levels\":{},\"phases\":{{{}}}}}",
            w.tick, books,
            awake, w.cells.len(), self.game.sim().bodies.pieces.len(), self.game.sim().bodies.in_flight(), self.game.edits(), levels, phases.join(","),
        )
    }

    /// This tick's view in the compact form ([`view_wire`]).
    pub fn view(&mut self) -> Vec<u8> {
        self.game.sync();
        if let Some(valley) = self.valley.as_mut() {
            let (v, patch) = valley.view(self.game.sim());
            return crate::valley::encode(&self.game.sim().world, valley.nb, &v, patch.as_ref(), valley.far_blend());
        }
        let v = self.viewer.view_sim(self.game.sim());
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

#[cfg(test)]
mod review_tests {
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

#[cfg(feature = "bodies")]
impl Sandbox {
    /// [`Game::place_build`] (fv-soak's nightly speed check, not the page).
    pub fn place_build(&mut self, x: i64, y: i64, z: i64, build: fv_body::body::Build, posture: Option<fv_body::wild::Posture>) -> u64 { self.game.place_build(x, y, z, build, posture) }
}
