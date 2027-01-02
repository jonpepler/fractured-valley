//! What of the world's sounds reaches one listener. Integers only, like the
//! events: a creature's hearing must be the same on every machine.
//!
//! The model is cheap and plausible, not exact:
//! - spherical spreading, I = P / 4πr² (r clamped to half a metre);
//! - loss in air by frequency (ISO 9613-1 shaped: ~0.1 dB/km at 63 Hz up
//!   to ~117 dB/km at 8 kHz, 20 °C and 50 % humidity);
//! - muffling by what stands in the way: a ray is walked cell by cell and
//!   each opaque solid cell takes 3 dB (63 Hz) to 14 dB (8 kHz), at most 8
//!   cells deep — real shadows cap near 24 dB anyway [Maekawa 1968];
//! - delay at ~2.92 ms per metre (speed of sound, 343 m/s).
//!
//! What stands round a source answers it, again and again ([`Rooms`]): in a room it
//! rings, in the open it doesn't. Someone's voice also loses each octave by itself on the
//! way, and the ground answers it a moment later ([`Way`]).
//!
//! Voices are capped: the loudest `max_voices` events keep their place and
//! direction; everything else of a kind folds into one diffuse voice, as a
//! far field would.

use crate::event::{band_of, isqrt, Event, How, Kind, AMBIENT, BANDS, KINDS};
use crate::strike::{Crunch, Pulse, Strike};
use fv_core::substance::{self, CELL_MM};
use fv_core::world::World;
use rustc_hash::FxHashMap;

/// A source nearer than half a metre sounds as if half a metre away, cells².
const NEAREST2: i64 = (500 / CELL_MM) * (500 / CELL_MM);
/// 1/4π per square cell, in parts of 1000 (7 958 for 10 cm cells).
const SPREAD: i64 = 7_958 * 10_000 / (CELL_MM * CELL_MM);
/// Farther from the world than this (cells) a listener is held here: where
/// it stands comes from the page, and nothing below may overflow.
const FAR: i32 = 1 << 14;

/// Per-metre power factors, Q16, per band (10^(−a/10) with a in dB/m from
/// ISO 9613-1 at 20 °C, 50 % RH: 0.0001, 0.0004, 0.001, 0.0019, 0.0037,
/// 0.0097, 0.0328, 0.117 dB/m).
const AIR_Q16: [i64; BANDS] = [65534, 65530, 65521, 65507, 65480, 65390, 65043, 63794];
/// Per opaque solid cell crossed, Q16 power factors (3, 4, 5, 6, 8, 10, 12,
/// 14 dB per 10 cm cell [guess]; capped at [`WALL_CAP`] cells ≈ 24–112 dB,
/// the low bands mimicking diffraction around, after Maekawa's barrier cap).
const WALL_Q16: [i64; BANDS] = [32846, 26090, 20724, 16462, 10387, 6554, 4135, 2609];
const WALL_CAP: u32 = 8;
/// Hearing threshold: 1 pW/m² ≈ 0 dB SPL. Bands below it are dropped.
const FLOOR_PW_M2: i64 = 1;

/// One voice at the listener.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    pub kind: Kind,
    pub material: u8,
    pub material2: u8,
    /// From the listener to the source, cells. [0, 0, 0]: no direction (an
    /// ambient or diffuse voice).
    pub towards: [i32; 3],
    /// How long the sound took to get here, µs (~2.92 ms per metre).
    pub delay_us: u32,
    /// Per band: pW/m² at the listener (continuous kinds), or pJ/m²
    /// arriving (transients).
    pub bands: [i64; BANDS],
    /// From the event (a pop's character); 0 for merged voices.
    pub seed: u64,
    /// A far-field voice folded from everything past the cap.
    pub diffuse: bool,
    /// A knock's ringing as it arrives (energies in pJ/m²).
    pub strike: Option<Box<Strike>>,
    /// What the source was doing.
    pub how: How,
    /// Whose sound it is and what they did (merged voices have no one cause).
    pub cause: Option<crate::event::Cause>,
    /// What stands round it, if anything does.
    pub around: Option<Around>,
    /// A voice as its body made it, and how it gets here.
    pub sung: Option<(Box<crate::voice::Sung>, Way)>,
}

impl Heard {
    pub fn total(&self) -> i64 { self.bands.iter().sum() }
}

/// Everything of `events` that reaches a listener at `at` (cells), loudest
/// first: at most `max_voices` placed voices, the rest folded into diffuse
/// ones (one per kind). `w` is only read, for what stands in the way.
pub fn hear_all(w: &World, at: [i32; 3], events: &[Event], max_voices: usize) -> Vec<Heard> { hear_in(w, &mut Rooms::default(), at, events, max_voices) }

/// The same, by someone who remembers from tick to tick what stands where.
pub fn hear_in(w: &World, rooms: &mut Rooms, at: [i32; 3], events: &[Event], max_voices: usize) -> Vec<Heard> {
    rooms.begin(w.tick);
    let at = [at[0].clamp(-FAR, w.nx as i32 + FAR), at[1].clamp(-FAR, w.ny as i32 + FAR), at[2].clamp(-FAR, w.nz as i32 + FAR)];
    // First pass: each event's unobstructed loudness, to rank by.
    let mut ranked: Vec<(i64, usize)> = Vec::with_capacity(events.len());
    for (i, e) in events.iter().enumerate() {
        let quick = if e.at == AMBIENT { e.strength } else {
            let r2 = dist2(e.at, at).max(NEAREST2);
            e.loud().saturating_mul(SPREAD) / (1000 * r2)
        };
        if quick > 0 { ranked.push((quick, i)) }
    }
    // Deterministic order: loudest first, ties by index.
    ranked.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));

    let mut out: Vec<Heard> = Vec::new();
    // One diffuse accumulator per kind (transient energy and continuous
    // power never mix: kinds are one or the other).
    let mut diffuse: [[i64; BANDS]; KINDS] = [[0; BANDS]; KINDS];
    let mut diffuse_mat: [u8; KINDS] = [0; KINDS];
    let mut patter: Option<crate::drops::Drops> = None;
    let mut far = [crate::wind::Stir { air_mm_s: 0, leaves: 0, touches: 0 }; 2];
    for (n, &(_, i)) in ranked.iter().enumerate() {
        let e = &events[i];
        if e.at == AMBIENT {
            // At the ears already: the strength is the intensity.
            out.push(Heard { kind: e.kind, material: e.material, material2: e.material2, towards: [0; 3], delay_us: 0, bands: shares(e.strength, &e.bands()), seed: e.seed, diffuse: false, strike: None, how: e.how, cause: e.cause, around: None, sung: None });
            continue;
        }
        let r2 = dist2(e.at, at).max(NEAREST2);
        let r_cells = isqrt(r2).max(1);
        let base = e.loud().saturating_mul(SPREAD) / (1000 * r2);
        let shaped = shares(base, &e.bands());
        // Air absorption over r metres (r in cells).
        let metres = (r_cells * CELL_MM / 1000) as u32;
        let near = n < max_voices;
        let walls = if near { walls_between(w, e.at, at) } else { 0 };
        let mut bands = [0i64; BANDS];
        let mut any = false;
        for b in 0..BANDS {
            let mut v = shaped[b];
            v = q16_pow(v, AIR_Q16[b], metres);
            if near { v = q16_pow(v, WALL_Q16[b], walls) }
            if v >= FLOOR_PW_M2 { bands[b] = v; any = true }
        }
        if !any { continue }
        if near {
            let towards = [e.at[0] - at[0], e.at[1] - at[1], e.at[2] - at[2]];
            // 2915 µs a metre (1/343 s).
            let delay_us = (r_cells * CELL_MM * 2915 / 1000) as u32 + if let How::Pop(p) = &e.how { p.at_us } else { 0 } + e.strike.as_ref().map_or(0, |s| s.wait_us);
            // Each pitch loses what its octave does on the way.
            let arrive = |hz: u32, pj: i64| { let b = band_of(hz); q16_pow(q16_pow(pj.saturating_mul(SPREAD) / (1000 * r2), AIR_Q16[b], metres), WALL_Q16[b], walls) };
            let strike = e.strike.as_ref().map(|s| {
                let mut s = s.clone();
                let push = |c: &mut Pulse, t: &mut Pulse, k: &mut Crunch| { c.pj = arrive(1_000_000 / c.us.max(1), c.pj); t.pj = arrive(500_000 / t.us.max(1), t.pj); k.pj = arrive(k.hz, k.pj) };
                for p in s.partials.iter_mut() { p.pj = arrive(p.dhz / 10, p.pj) }
                push(&mut s.click, &mut s.thump, &mut s.crunch);
                for h in s.later.iter_mut() {
                    for (pj, p) in h.ring.iter_mut().zip(&s.partials) { *pj = arrive(p.dhz / 10, *pj) }
                    push(&mut h.click, &mut h.thump, &mut h.crunch);
                }
                s.later.retain(|h| h.energy() > 0);
                s
            });
            let sung = e.sung.as_ref().map(|s| {
                let left: [i64; BANDS] = core::array::from_fn(|b| arrive(crate::event::BAND_HZ[b], 1_000_000_000_000));
                let near = isqrt(left[MIDDLE].min(1 << 58) / 1000 * 12_566) as u32;
                let octaves = core::array::from_fn(|b| if left[MIDDLE] > 0 { isqrt((left[b] as i128 * 1_000_000 / left[MIDDLE] as i128) as i64) as u32 } else { 0 });
                // (A breath is too faint for the ground's answer to matter.)
                let bounce = if s.said.is_some() { ground_under(w, e.at).and_then(|g| bounce(e.at, at, g)) } else { None };
                (s.clone(), Way { near, octaves, bounce })
            });
            out.push(Heard { kind: e.kind, material: e.material, material2: e.material2, towards, delay_us, bands, seed: e.seed, diffuse: false, strike, how: e.how, cause: e.cause, around: if matches!(e.kind, Kind::WindVeg | Kind::WindHum) { None } else { rooms.around(w, e.at, r_cells) }, sung });
        } else if e.strike.is_none() && e.sung.is_none() && !matches!(e.how, How::Pop(_)) { // (a knock, a pop or a voice past the cap is masked)
            let k = e.kind as usize;
            for b in 0..BANDS { diffuse[k][b] = diffuse[k][b].saturating_add(bands[b]) }
            if diffuse_mat[k] == 0 { diffuse_mat[k] = e.material }
            if let How::Drops(d) = &e.how { match &mut patter { Some(p) => p.touches += d.touches, None => patter = Some(*d) } }
            // Far leaves are still leaves: how many touch adds up.
            if let How::Stir(s) = &e.how { let far = &mut far[(e.kind == Kind::Brush) as usize]; far.leaves += s.leaves; far.touches += s.touches; far.air_mm_s = far.air_mm_s.max(s.air_mm_s) }
        }
    }
    for k in 0..KINDS {
        if diffuse[k].iter().all(|&v| v == 0) { continue }
        out.push(Heard { kind: Kind::from_u8(k as u8).expect("kind"), material: diffuse_mat[k], material2: 0, towards: [0; 3], delay_us: 0, bands: diffuse[k], seed: 0, diffuse: true, strike: None, cause: None, around: None, sung: None, how: if k == Kind::WindVeg as usize { How::Stir(far[0]) } else if k == Kind::Brush as usize { How::Stir(far[1]) } else if let (true, Some(d)) = (k == Kind::Water as usize, patter) { How::Drops(d) } else { How::Plain } });
    }
    out
}

/// How much farther up than the ground it looks at a view `width` native pixels across is
/// heard from, cells: the more zoomed in, the nearer, so the louder and clearer.
///
/// An eye takes in about 90 degrees without turning, so a view is seen from half as far
/// off as it is wide. That is 1.6 m at the closest zoom of a common screen, 20 m
/// where a pixel is a pixel, and 100 m all the way out. Straight up, so that what is in the
/// middle of the view is always nearest.
pub fn ears_up(width: u32) -> i32 {
    // (Two pixels are one cell along x less one along y: 0.707 cells of ground.)
    ((width.min(1 << 16) as i64) * 707 * 100 / (4_000 * CELL_MM)) as i32
}

fn dist2(a: [i32; 3], b: [i32; 3]) -> i64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    d.iter().map(|&v| (v as i64) * (v as i64)).sum()
}

/// `total` split by `shares` (parts of 4096).
fn shares(total: i64, sh: &[u16; BANDS]) -> [i64; BANDS] {
    core::array::from_fn(|b| total.saturating_mul(sh[b] as i64) / 4096)
}

/// v × f^n, with f a Q16 power factor. n ≤ a few hundred: plain repeated
/// multiplication is cheap, and wholly deterministic. (The factors first, with room to
/// spare, and then once by `v`: rounding each step down took a unit a metre, which
/// left nothing of a voice 100 m off.)
fn q16_pow(v: i64, f: i64, n: u32) -> i64 {
    let mut p = 1i64 << 46;
    for _ in 0..n {
        if p == 0 || v == 0 { return 0 }
        p = ((p as i128 * f as i128) >> 16) as i64;
    }
    ((v as i128 * p as i128) >> 46) as i64
}

/// Opaque solid cells on the straight line between two cells (both ends
/// left out), capped at [`WALL_CAP`]. A 3-D integer line walk (error terms,
/// no floats): cells not resident at 10 cm count as open, so coarse, far
/// terrain does not muffle — cheap, and wrong only far from the action.
fn walls_between(w: &World, from: [i32; 3], to: [i32; 3]) -> u32 {
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let steps = d.iter().map(|v| v.abs()).max().unwrap_or(0);
    if steps <= 1 { return 0 }
    let (d, steps) = (d.map(i64::from), steps as i64);
    let cap = WALL_CAP * 100 / CELL_MM as u32; // cells for the cap's 80 cm
    let mut walls = 0u32;
    // p + k·d/steps, rounded, for k = 1..steps−1.
    for k in 1..steps {
        let [x, y, z]: [i64; 3] = core::array::from_fn(|a| from[a] as i64 + (2 * d[a] * k + steps).div_euclid(2 * steps));
        if !w.inside(x, y, z) { continue }
        if let Some(i) = w.try_idx(x as usize, y as usize, z as usize) {
            let c = &w.cells[i];
            if c.substance != substance::NONE && c.has_solid() && !c.permeable(&w.subs) {
                walls += 1;
                if walls >= cap { return WALL_CAP }
            }
        }
    }
    walls * CELL_MM as u32 / 100
}

// ---- where a sound is ---------------------------------------------------------

/// 1 kHz among the octaves.
const MIDDLE: usize = 4;

/// How a voice gets from a mouth to here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Way {
    /// How much of its pressure at 1 m is left at 1 kHz, millionths.
    pub near: u32,
    /// How much of each octave is left beside that, thousandths: highs go first.
    pub octaves: [u32; BANDS],
    /// The ground's answer, if there is ground under it.
    pub bounce: Option<Bounce>,
}

/// One bounce off the ground between.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounce { /** How much later it gets here, µs. */ pub after_us: u32, /** Its pressure beside the straight way's, ‰. */ pub left: u32, /** How much of its highs the ground gives back, ‰. */ pub highs: u32 }

/// Sound that goes to and fro between what stands round its source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Around { /** All of it beside the straight way's pressure, ‰. */ pub left: u32, /** How long it takes from one thing to the next, µs. */ pub between_us: u32, /** How much of its energy is left each time, of what is low, middling and high (an octave round 125 Hz, 1 kHz and 8 kHz), ‰. */ pub kept: [u32; 3] }

/// How much of a sound's energy a surface gives back, of what is low, middling and high
/// (as in [`Around`]), ‰ [rounded from the usual tables for rooms, from memory: brick and
/// stone, laid by hand and with a chink here and there, swallow some hundredths, and more of the highs; boards a tenth or two, and more
/// of the lows, which shake them; turf and soil a good half].
fn gives_back(substance: u8) -> [u32; 3] {
    use fv_core::substance as s;
    match substance { s::STONE | s::ORE | s::BRICK | s::MORTAR | s::IRON => [955, 935, 905], s::WOOD | s::KINDLING => [780, 890, 875], _ => LOOSE }
}

/// The same of what lies loose.
const LOOSE: [u32; 3] = [600, 400, 350];

fn opaque(w: &World, c: &fv_core::cell::Cell) -> bool { c.substance != substance::NONE && c.has_solid() && !c.permeable(&w.subs) }

/// The ground under a place, no more than 4 m down: its height, and what it gives back.
fn ground_under(w: &World, at: [i32; 3]) -> Option<(i32, [u32; 3])> {
    if !w.inside(at[0] as i64, at[1] as i64, 0) { return None }
    let cells = (4_000 / CELL_MM) as i32;
    // (What lies loose on it softens it.)
    let mut loose = false;
    for z in (at[2] - cells..at[2]).rev() {
        if z < 0 || !w.inside(at[0] as i64, at[1] as i64, z as i64) { continue }
        let c = w.get(at[0] as usize, at[1] as usize, z as usize);
        if opaque(w, c) { return Some((z + 1, if loose { LOOSE } else { gives_back(c.substance) })) }
        loose |= c.has_solid();
    }
    None
}

/// The way down to flat ground at `g` and up again, beside the straight way.
fn bounce(from: [i32; 3], to: [i32; 3], g: (i32, [u32; 3])) -> Option<Bounce> {
    let (up, over) = ((from[2] - g.0) as i64, (to[2] - g.0) as i64);
    if up <= 0 || over <= 0 { return None }
    let flat = (to[0] - from[0]) as i64 * (to[0] - from[0]) as i64 + (to[1] - from[1]) as i64 * (to[1] - from[1]) as i64;
    // (In millimetres of the way.)
    let mm = |dz: i64| isqrt((flat + dz * dz) * CELL_MM * CELL_MM).max(500);
    let (straight, by_ground) = (mm(over - up), mm(over + up));
    // (Pressure goes by the root of the energy.)
    let left = isqrt(g.1[1] as i64 * 1000) * straight / by_ground;
    Some(Bounce { after_us: ((by_ground - straight) * 2_915 / 1_000).min(50_000) as u32, left: left as u32, highs: g.1[2] })
}

/// The ways looked for what stands round a place: level and half-way up, all round,
/// and straight up. (What is below is the ground's.)
const WAYS: [[i32; 3]; 17] = [[1, 0, 0], [1, 1, 0], [0, 1, 0], [-1, 1, 0], [-1, 0, 0], [-1, -1, 0], [0, -1, 0], [1, -1, 0], [1, 0, 1], [1, 1, 1], [0, 1, 1], [-1, 1, 1], [-1, 0, 1], [-1, -1, 1], [0, -1, 1], [1, -1, 1], [0, 0, 1]];
/// How far, m.
const ROUND_M: i64 = 16;
/// How high over the ground they start, cells: as high as a mouth, over what lies about.
const STANDS: i64 = 1_500 / CELL_MM;
/// Places looked round from in one tick, after how many ticks one is looked at again (a
/// wall may have gone up), and how many are remembered.
const LOOKS_A_TICK: u32 = 3;
const LOOK_AGAIN: u64 = 40;
const REMEMBERED: usize = 512;

/// What stands round one place: how far off in each of the [`WAYS`], cells (0: nothing),
/// and how much of a sound's energy that gives back, ‰. What the floor does; and how
/// much the people who stand about there swallow, thousandths of a square metre of
/// open window.
#[derive(Clone, Copy, Default)]
struct Sight { far: [u16; 17], back: [[u32; 3]; 17], floor: [u32; 3], folk: i64, at: u64 }

/// What stands round the places where something has sounded lately.
///
/// Looking round takes some thousands of cells, so it is done for a place 40 cm wide
/// at a time, so many a tick by count, and remembered for two seconds.
#[derive(Default)]
pub struct Rooms {
    seen: FxHashMap<[i32; 3], Sight>,
    tick: u64,
    looks: u32,
    /// Who stands where, and how much each swallows ([`swallows`]): a crowded room is
    /// duller and dies away sooner than an empty one.
    pub folk: Vec<([i32; 3], i64)>,
}

/// How much sound a body of `kg` swallows, thousandths of a square metre of open window:
/// 0.45 for a grown person, standing and clothed [from the usual tables, from memory],
/// and for others by their weight [guess].
pub fn swallows(kg: i64) -> i64 { kg.clamp(0, 150) * 450 / 70 }

impl Rooms {
    fn begin(&mut self, tick: u64) {
        (self.tick, self.looks) = (tick, LOOKS_A_TICK);
        if self.seen.len() > REMEMBERED { self.seen.retain(|_, s| tick.wrapping_sub(s.at) < LOOK_AGAIN) }
    }
    /// What stands round `at`, heard from `r` cells off.
    fn around(&mut self, w: &World, at: [i32; 3], r: i64) -> Option<Around> {
        let k = [at[0] >> 2, at[1] >> 2, at[2] >> 3];
        let old = self.seen.get(&k).is_none_or(|s| self.tick.wrapping_sub(s.at) >= LOOK_AGAIN);
        if old && self.looks > 0 { self.looks -= 1; let mut s = look_round(w, at, self.tick); s.folk = self.company(w, at, &s); self.seen.insert(k, s); }
        self.seen.get(&k).and_then(|s| s.from(r))
    }
}

impl Rooms {
    /// What those swallow who stand in the same room: no wall between, and not much
    /// farther off than the walls are.
    fn company(&self, w: &World, at: [i32; 3], s: &Sight) -> i64 {
        let far = s.far.iter().copied().max().unwrap_or(0) as i64;
        let at = [at[0], at[1], at[2] + 1];
        self.folk.iter().filter(|(p, _)| dist2(*p, at) <= far * far && walls_between(w, at, *p) == 0).map(|f| f.1).sum()
    }
}

/// The land as it stands, looked at cell by cell: held at 10 cm, or kept as somebody
/// changed it. Ground nobody has touched and the world doesn't hold counts as open, as in
/// [`walls_between`]: making it afresh would cost more than all else here.
struct Land<'a> { w: &'a World, /** The last brick found open, which the next cell is mostly in too. */ open: [usize; 3] }

impl<'a> Land<'a> {
    /// What stands there, if sound doesn't go through it.
    fn wall(&mut self, c: [i64; 3]) -> Option<u8> { self.cell(c).filter(|q| opaque(self.w, q)).map(|q| q.substance) }
    fn cell(&mut self, c: [i64; 3]) -> Option<&'a fv_core::cell::Cell> {
        const B: usize = fv_core::world::B;
        let w = self.w;
        if !w.inside(c[0], c[1], c[2]) { return None }
        let [x, y, z] = c.map(|v| v as usize);
        let brick = [x / B, y / B, z / B];
        if brick == self.open { return None }
        if let Some(i) = w.try_idx(x, y, z) { return Some(&w.cells[i]) }
        if w.gen.as_ref().is_some_and(|g| g.edited(brick.map(|v| v as i32))) { return Some(w.get(x, y, z)) }
        self.open = brick;
        None
    }
    /// How many steps along `d` from there can't meet anything: out of an open brick, or one.
    fn clear(&self, c: [i64; 3], d: &[i32; 3]) -> i64 {
        const B: i64 = fv_core::world::B as i64;
        if c.map(|v| v as usize / fv_core::world::B) != self.open { return 1 }
        (0..3).filter(|&a| d[a] != 0).map(|a| if d[a] > 0 { B - c[a] % B } else { c[a] % B + 1 }).min().unwrap_or(1)
    }
    /// The floor no more than 4 m under there: its height, and how much it gives back.
    fn floor(&mut self, c: [i64; 3]) -> Option<(i64, [u32; 3])> {
        let mut loose = false;
        for z in (c[2] - 4_000 / CELL_MM..c[2]).rev() {
            if let Some(of) = self.wall([c[0], c[1], z]) { return Some((z + 1, if loose { LOOSE } else { gives_back(of) })) }
            loose |= self.cell([c[0], c[1], z]).is_some_and(|q| q.has_solid());
        }
        None
    }
}

/// Looked at from as high over the ground as a mouth is (or under the ceiling, if that is
/// lower), so that a stone or a hearth is not taken for a wall.
fn look_round(w: &World, at: [i32; 3], tick: u64) -> Sight {
    let mut s = Sight { at: tick, ..Sight::default() };
    let mut land = Land { w, open: [usize::MAX; 3] };
    let at = at.map(i64::from);
    // (What sounds is often the ground itself, or what lies on it.)
    let Some(mut z) = (at[2]..=at[2] + STANDS).find(|&z| land.wall([at[0], at[1], z]).is_none()) else { return s };
    let most = land.floor([at[0], at[1], z]).map_or(z, |f| f.0) + STANDS;
    while z < most && land.wall([at[0], at[1], z + 1]).is_none() { z += 1 }
    let from = [at[0], at[1], z];
    for (i, d) in WAYS.iter().enumerate() {
        let step = long(d);
        let mut k = 1;
        while k <= ROUND_M * 1_000_000 / (CELL_MM * step) {
            let c: [i64; 3] = core::array::from_fn(|a| from[a] + d[a] as i64 * k);
            if !w.inside(c[0], c[1], c[2]) { break }
            if let Some(of) = land.wall(c) { (s.far[i], s.back[i]) = ((k * step / 1_000).max(1) as u16, gives_back(of)); break }
            k += land.clear(c, d);
        }
    }
    if s.far == [0; 17] { return s }
    // (The floor about it, half-way to the walls or a metre off, and not the hearth or the
    // heap of leaves that the sound comes from. Where it isn't known, it is soil.)
    let mut back = [0; 3];
    for i in [0, 2, 4, 6] {
        let off = match s.far[i] { 0 => 10, f => (f as i64 / 2).min(10) };
        let f = land.floor([from[0] + WAYS[i][0] as i64 * off, from[1] + WAYS[i][1] as i64 * off, z]).map_or(LOOSE, |f| f.1);
        for (b, f) in back.iter_mut().zip(f) { *b += f }
    }
    s.floor = back.map(|b| b / 4);
    s
}
/// How long a step is that goes along one, two or three axes, thousandths.
fn long(d: &[i32; 3]) -> i64 { [1_000, 1_414, 1_732][d.iter().map(|v| v.abs()).sum::<i32>() as usize - 1] }

impl Sight {
    /// What of it is heard `r` cells off.
    ///
    /// Each thing met is a mirror at that distance: its picture of the source is twice as
    /// far behind. In a closed room all seventeen ways meet something, where a box has
    /// five sides beside its floor, so each counts for 5/17 of a mirror. What is then
    /// thrown on goes round in the same way, a little less each time by what the
    /// surfaces swallow and what gets out between them. Nearer the source than
    /// those pictures are, the straight way drowns them: close is clear.
    fn from(&self, r: i64) -> Option<Around> {
        let (mut sum, mut back, mut far, mut wide, mut met) = (0i64, [0i64; 3], 0i64, 0i64, 0i64);
        for (&away, b) in self.far.iter().zip(&self.back).filter(|(f, _)| **f > 0) {
            let away = away as i64;
            // Parts of a million of the straight way's energy.
            sum += b[1] as i64 * 1_000 * 5 / 17 * r * r / (r * r + 4 * away * away);
            for (k, b) in back.iter_mut().zip(b) { *k += *b as i64 }
            far += away;
            wide += away * away;
            met += 1;
        }
        if met == 0 { return None }
        // What stands round is about as large as a ball that far off, and who stands in it
        // swallows that much more (thousandths of a square metre, each).
        let size = (wide * 12_566 * CELL_MM * CELL_MM / (met * 1_000_000)).max(1_000);
        let kept: [i64; 3] = core::array::from_fn(|k| (((back[k] * 5 / 17 + self.floor[k] as i64) / 6).min(970) - self.folk * if k == 0 { 500 } else { 1_000 } / size).max(50));
        // (And 2 dB less than all that: what two ears tell apart in a real room, and two
        // loudspeakers don't [set by ear].)
        let all = sum * 1_000 / (1_000 - kept[1]) * 3 / 5;
        // (Under a thirtieth of the pressure nobody hears it.)
        if all < 1_000 { return None }
        Some(Around { left: isqrt(all).min(3_000) as u32, between_us: (far * 4 / (3 * met) * CELL_MM * 2_915 / 1_000).clamp(1_000, 60_000) as u32, kept: kept.map(|k| k as u32) })
    }

}
