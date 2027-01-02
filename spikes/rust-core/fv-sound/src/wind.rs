//! What moving air sounds like where it meets something. Air by itself is
//! silent; three things are heard:
//!
//! - **touches**: leaves and blades swing in the wind, and when they swing
//!   far enough they brush their neighbours, for as long as they take to slide
//!   past. Many together are a rustle;
//! - **hum**: each stem sheds eddies, now one side, now the other, at
//!   0.2 × speed / width (Strouhal), and is a tiny loudspeaker at that pitch;
//! - **rumble**: the wind's own eddies pressing on the listener's ears.
//!
//! All go by the engine's own air speed at that spot. Integers only.

use crate::event::{band_of, isqrt, Event, How, Kind, AMBIENT, BANDS, BAND_HZ};
use fv_core::flow::{Flow, FR};
use fv_core::levels::R;
use fv_core::sim::Sim;
use fv_core::substance::{CELL_MM, GRASS, LEAVES, MOSS};
use fv_core::transport::FaceVelocity;
use fv_core::world::{World, B};

// ---- gusts ----------------------------------------------------------------

/// The engine's gusts (`Flow::tick_wind`) hold for two seconds, then jump,
/// everywhere at once. Real ones swell, and ride downwind with the air. So
/// the sound hears them eased over these ticks, twice (straight ramps, then
/// round ones), and later further downwind.
const EASE: usize = 40;
/// How far back a gust can still be crossing, ticks: 50 m at 1 m/s.
const PAST: usize = 1024;

/// How strongly the wind has been gusting, ‰ of its average: eased, by tick.
#[derive(Default)]
pub struct Gusts { raw: Vec<i64>, once: Vec<i64>, eased: Vec<i64>, sums: [i64; 2], at: usize }

impl Gusts {
    /// Take this tick's gust off the flow.
    pub fn tick(&mut self, flow: &Flow) {
        let now = strength(flow);
        if self.raw.is_empty() {
            // It has always blown like this.
            (self.raw, self.once, self.eased) = (vec![now; EASE], vec![now; EASE], vec![now; PAST]);
            self.sums = [now * EASE as i64; 2];
        }
        let i = self.at % EASE;
        self.sums[0] += now - self.raw[i];
        self.raw[i] = now;
        let once = self.sums[0] / EASE as i64;
        self.sums[1] += once - self.once[i];
        self.once[i] = once;
        self.at += 1;
        self.eased[self.at % PAST] = self.sums[1] / EASE as i64;
    }

    /// The gust passing a place now, ‰: what came in at the windward side as
    /// long ago as the average wind takes to carry it here (eddies ride the
    /// mean wind, Taylor's frozen turbulence).
    pub fn here(&self, flow: &Flow, w: &World, at: [i32; 3]) -> i64 {
        if self.eased.is_empty() { return 1000 }
        let v = flow.wind_base();
        let u = isqrt(v[0] * v[0] + v[1] * v[1]).max(1);
        let from = |k: usize, n: usize| if v[k] >= 0 { at[k] as i64 } else { n as i64 - at[k] as i64 };
        // Cells along the wind, over mm/s, in ticks of 50 ms.
        let along = (v[0].abs() * from(0, w.nx) + v[1].abs() * from(1, w.ny)) / u;
        let late = (along.max(0) * 20 * CELL_MM / u).min(PAST as i64 - 1) as usize;
        self.eased[(self.at + PAST - late) % PAST]
    }
}

/// This tick's wind at the box's sides over its average, ‰.
fn strength(flow: &Flow) -> i64 {
    let mean = flow.wind_base();
    let m = isqrt(mean[0] * mean[0] + mean[1] * mean[1]);
    if m == 0 { 1000 } else { isqrt(flow.wind[0] * flow.wind[0] + flow.wind[1] * flow.wind[1]) * 1000 / m }
}

/// How the wind falls off toward the ground, ‰ of its speed at 10 m, at
/// (height mm): ln(1 + h/z₀)/ln(1 + 10 m/z₀), the log law over grass that
/// drags as bumps of z₀ = 3 cm do (the usual figure for open grassland).
const PROFILE: [(i64, i64); 10] = [(0, 0), (50, 169), (100, 252), (200, 350), (400, 458), (800, 571), (1_600, 687), (3_200, 805), (6_400, 923), (10_000, 1_000)];

/// The part of the open country's wind, ‰, that blows at `at` in a generated
/// world, by its height over the ground; 0 in a box, where the engine works
/// all the air out itself.
///
/// A generated world works out the air only where something has disturbed it:
/// the rest, however the wind blows, it holds still and doesn't store.
pub fn open_share(sim: &Sim, at: [i64; 3]) -> i64 {
    let w = &sim.world;
    if w.gen.is_none() || !w.inside(at[0], at[1], at[2]) { return 0 }
    // Down to the ground, held in the pool or (a quiet brick) as generated.
    let (x, y, l) = ((at[0] / B as i64) as i32, (at[1] / B as i64) as i32, (at[1] % B as i64) as usize * B + (at[0] % B as i64) as usize);
    let most = 10_000 / CELL_MM;
    let from = at[2] - 1;
    let mut up = most;
    for bz in ((from - most).max(-1).div_euclid(B as i64)..=from.div_euclid(B as i64)).rev() {
        if bz < 0 { up = at[2] + 1; break }
        let hit = crate::country::brick(w, [x, y, bz as i32], |cells| (0..B as i64).rev().find(|z| {
            let c = &cells[*z as usize * B * B + l];
            bz * B as i64 + z <= from && crate::country::is_ground(c, w)
        }));
        if let Some(Some(z)) = hit { up = at[2] - (bz * B as i64 + z); break }
    }
    share_up(up.clamp(1, most))
}

/// The same `up` cells over the ground.
pub fn share_up(up: i64) -> i64 {
    let mm = (up * CELL_MM - CELL_MM / 2).max(0);
    let k = PROFILE.iter().position(|p| p.0 >= mm).unwrap_or(PROFILE.len() - 1).max(1);
    let ((h0, f0), (h1, f1)) = (PROFILE[k - 1], PROFILE[k]);
    f0 + (f1 - f0) * (mm.min(h1) - h0) / (h1 - h0)
}

/// The air's speed in a cell, mm/s, as it would be with no gust on: the
/// engine's, or `share` ([`open_share`]) of the wind where that is faster.
pub fn air_at(sim: &Sim, at: [i64; 3], share: i64) -> i64 {
    let v = sim.flow.wind_base();
    flow_at(sim, at).max(isqrt(v[0] * v[0] + v[1] * v[1]) * share / 1000)
}

/// The engine's own air there.
fn flow_at(sim: &Sim, at: [i64; 3]) -> i64 {
    let v: [i64; 3] = core::array::from_fn(|k| { let mut q = at; q[k] -= 1; (face(sim, at, k) + face(sim, q, k)) / 2 });
    isqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]) * 1000 / strength(&sim.flow).max(100)
}

/// The air's speed through a cell's upper face along an axis, mm/s. A world on
/// two levels works its air out finely only in windows; outside them it is
/// the coarse level's, straight between a coarse cell's two faces, as the
/// engine itself reads it (`FlowEdge::cell_face`).
fn face(sim: &Sim, at: [i64; 3], axis: usize) -> i64 {
    let f = &sim.flow;
    let (Some(e), Some(lv)) = (&f.edge, &sim.levels) else { return f.face(at[0], at[1], at[2], axis) };
    let inside = |w: &Flow, o: [i64; 3]| {
        let n = [w.cx, w.cy, w.cz].map(|v| (v * FR) as i64);
        (0..3).all(|k| at[k] >= o[k] && at[k] < o[k] + n[k])
    };
    if inside(f, e.origin) || e.others.iter().any(|w| w.edge.as_ref().is_some_and(|e| inside(w, e.origin))) { return f.face(at[0], at[1], at[2], axis) }
    let r = R as i64;
    let c = at.map(|v| v.div_euclid(r));
    let k = (at[axis] + 1).rem_euclid(r);
    if k == 0 { return lv.flow.cell_face(c[0], c[1], c[2], axis) }
    let mut lo = c;
    lo[axis] -= 1;
    (lv.flow.cell_face(c[0], c[1], c[2], axis) * k + lv.flow.cell_face(lo[0], lo[1], lo[2], axis) * (r - k)) / r
}

// ---- things that move -------------------------------------------------------

/// A leaf or a blade: dry mass µg, mass alive µg, length mm, width µm.
struct Leaf { dry_ug: i64, ug: i64, mm: i64, um: i64 }

/// Rough sizes of the real things; the engine gives only their mass and
/// thickness. [guesses within what grows]
fn leaf(kind: u8) -> Leaf {
    match kind {
        // A birch or beech leaf, on a 1.5 mm stalk's worth of twig.
        LEAVES => Leaf { dry_ug: 100_000, ug: 240_000, mm: 60, um: 1_500 },
        // A 10 cm length of blade, 3 mm wide: at the engine's 0.17 mm
        // (2/σ) and 1100 kg/m³ dry matter, 57 mg.
        GRASS => Leaf { dry_ug: 57_000, ug: 125_000, mm: 100, um: 3_000 },
        // Moss shoots: a centimetre long and all but still.
        _ => Leaf { dry_ug: 2_000, ug: 5_000, mm: 10, um: 500 },
    }
}

/// Wind speed at which leaves swing far enough to reach the next one every
/// time, mm/s [guess: "leaves and small twigs in constant motion", Beaufort
/// 3, is 3.4 to 5.4 m/s]. Below it the swing grows as the push, speed².
const REACH_MM_S: i64 = 4_000;
/// A leaf's own speed as it swings, ‰ of the wind's [guess].
const SWING_PERMILLE: i64 = 300;
/// The part of a touch that is heard, 10⁻⁶ of the energy it stops [guess: a
/// soft, light, well-damped thing; hard impacts manage 10⁻⁴].
const HEARD_PPM: i64 = 10;

/// What is moving in one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stir {
    /// The air's speed there, mm/s.
    pub air_mm_s: i64,
    /// Leaves or blades there.
    pub leaves: i64,
    /// How many touches a second.
    pub touches: i64,
}

/// The rustle of `ug` (dry) of a plant in air at `u` mm/s.
pub fn rustle(kind: u8, ug: i64, u: i64, at: [i32; 3]) -> Option<Event> {
    let l = leaf(kind);
    let leaves = ug / l.dry_ug;
    // It flutters like a flag, 0.15 × speed / length [guess: flags of this
    // lightness measure 0.1 to 0.2].
    let beats_mhz = 150 * u / l.mm;
    let reach = (u * u / 1000 * 1000 / (REACH_MM_S * REACH_MM_S / 1000)).min(1000); // ‰
    let touches = (leaves as i128 * beats_mhz as i128 * reach as i128 / 1_000_000) as i64;
    if touches <= 0 { return None }
    let v = u * SWING_PERMILLE / 1000;
    // ½mv²: µg × (mm/s)² × 5·10⁻⁴ pJ.
    let pj_each_e6 = l.ug as i128 * (v * v) as i128 * HEARD_PPM as i128 / 2_000;
    let mut e = Event::new(Kind::WindVeg, kind, at, (touches as i128 * pj_each_e6 / 1_000_000).min(1 << 50) as i64, 0);
    e.how = How::Stir(Stir { air_mm_s: u, leaves, touches });
    (e.strength > 0).then_some(e)
}

/// The same plants brushed by a leg going through them at `v` mm/s: `ug` (dry) of
/// them met in a second. What is struck gives way as fast as the leg goes, and
/// is heard as leaves that touch are ([`rustle`]).
pub fn brushed(kind: u8, ug_a_second: i64, v: i64, at: [i32; 3]) -> Option<Event> {
    let l = leaf(kind);
    let touches = ug_a_second / l.dry_ug;
    if touches <= 0 || v <= 0 { return None }
    let pj_each_e6 = l.ug as i128 * (v * v) as i128 * HEARD_PPM as i128 / 2_000;
    let mut e = Event::new(Kind::Brush, kind, at, (touches as i128 * pj_each_e6 / 1_000_000).min(1 << 50) as i64, 0);
    // (Leaves in the wind slide at a share of its speed; here the leg does.)
    e.how = How::Stir(Stir { air_mm_s: v * 1000 / SWING_PERMILLE, leaves: touches / 20, touches });
    (e.strength > 0).then_some(e)
}

/// The same plants, or their litter, rubbing past each other as a foot packs
/// them: `pj` heard in a tick, at the third of a metre a second or so that
/// things give way under a step [guess].
pub fn rubbed(kind: u8, pj: i64, at: [i32; 3]) -> Option<Event> {
    let mut e = Event::new(Kind::Brush, kind, at, pj * 20, 0);
    e.how = How::Stir(Stir { air_mm_s: 1_000, leaves: 100, touches: 2_000 });
    (e.strength > 0).then_some(e)
}

/// Wings beating: how often, mHz, and how fast they go through the air, mm/s, a
/// wing's width, mm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Beat { pub mhz: i64, pub mm_s: i64, pub chord_mm: i64 }

/// The hiss of the air leaving a wing's trailing edge: power as speed to the
/// fifth, by its length and the thickness of the layer of air it drags along.
/// The fifth power is what is used for gliding birds (Sarradj and others 2010,
/// kestrel, hawk and owl at 4 to 7 m/s, falling 10 dB a decade above a peak
/// under 500 Hz). How much is from the formula for wing models (Brooks, Pope and
/// Marcolini 1989, from memory): 16 dB in its loudest third of an octave a metre
/// from a great tit's wings at 11 m/s, some 25 dB in all, 4,000 pW. Not in it:
/// feathers rubbing on each other, and the push of the beat itself, which is at 22 Hz and far
/// under what an ear hears.
pub fn wing(b: Beat, length_mm: i64, at: [i32; 3]) -> Option<Event> {
    let u = (b.mm_s as i128 * 1000 / 11_000).min(20_000); // ‰ of 11 m/s
    let fifth = u * u / 1000 * u / 1000 * u / 1000 * u / 1000;
    let pw = 4_000 * fifth / 1000 * length_mm as i128 / 240 * isqrt(b.chord_mm * 20_000) as i128 / 1000;
    let mut e = Event::new(Kind::Wing, 0, at, pw.min(1 << 50) as i64, 0);
    e.how = How::Beat(b);
    (e.strength > 0).then_some(e)
}

/// How that is shared between octaves: up to a peak that goes with speed over
/// width (400 Hz [guess: "under 500"] for a kestrel's 13 cm at 5.3 m/s), then
/// 10 dB down for each ten times higher; 12 dB an octave below.
pub fn wing_bands(b: &Beat) -> [u16; BANDS] {
    let peak = (400 * b.mm_s / 5_300 * 130 / b.chord_mm.max(1)).clamp(63, 8_000);
    let w: [i64; BANDS] = core::array::from_fn(|k| { let f = BAND_HZ[k] as i64; if f > peak { 4096 * peak / f } else { 4096 * f / peak * f / peak * f / peak * f / peak } });
    let all = w.iter().sum::<i64>().max(1);
    w.map(|v| (v * 4096 / all) as u16)
}

/// The same where only the kind is known.
pub const WHOOSH: [u16; BANDS] = [100, 300, 900, 1100, 800, 500, 270, 126];

/// The hum of the same plants' stems. A cylinder in a cross-wind is a
/// dipole of power πρu⁶·St²·C²·L·ℓ/(12c³) (Curle 1955, Phillips 1956), with
/// St 0.2, its side force C 0.2 of the dynamic pressure and its eddies in
/// step over ℓ = 5 widths [the last two: usual figures at a stem's Reynolds
/// number, from memory]: 6.2·10⁻¹¹ W for each metre of length and of width
/// at 1 m/s.
pub fn hum(kind: u8, ug: i64, u: i64, at: [i32; 3]) -> Option<Event> {
    let l = leaf(kind);
    let hz = 200 * u / l.um;
    if hz < 30 { return None } // below hearing
    let length_mm = ug / l.dry_ug * l.mm;
    let u2 = (u * u) as i128;
    // m × m × (m/s)⁶ × 62 pW: mm, µm and (mm/s)⁶.
    let pw = length_mm as i128 * l.um as i128 * 62 * (u2 * u2 / 1_000_000_000) / 1_000_000 * u2 / 1_000_000_000 / 1_000;
    let mut e = Event::new(Kind::WindHum, kind, at, pw.min(1 << 50) as i64, 0);
    e.how = How::Hum(hz);
    (e.strength > 0).then_some(e)
}

/// The quietest sound an ear can make out in each octave, pW/m²: 37.5, 22, 11,
/// 4.5, 2.5, −1, −5 and 12.5 dB (ISO 389-7, free field; from memory).
const HEARING_PW_M2: [i64; BANDS] = [5_600, 158, 13, 3, 2, 1, 0, 18];

/// The rumble at the ears in air at `u` mm/s, as far as it rises above what
/// they can hear: a breeze's is all but under it. (Left in, it was the
/// loudest thing in a breeze as soon as the volume was turned up.)
///
/// Eddies carry pressure of about 5 % of ρu² [guess], slow ones most: they
/// are as wide as the head (18 cm) at a tenth of its passing rate, and from
/// there on what is felt falls as f^(−5/2) an octave (the turbulent pressure
/// spectrum's −4/3, and as much again for eddies smaller than the head
/// evening out; after Strasberg 1988).
pub fn rumble(u: i64) -> Option<Event> {
    // (0.05 × 1.2 u²)² / 413 W/m²: 8.7·10⁻⁶ u⁴, in pW/m² with u in mm/s.
    let u2 = (u * u) as i128;
    let slow = (u2 * u2 * 87 / 10_000_000).min(1 << 60) as i64;
    let corner_mhz = u * 1000 / 1800; // u / (10 × 0.18 m)
    let bands: [i64; BANDS] = core::array::from_fn(|b| {
        let r = (corner_mhz * 1_048 / BAND_HZ[b] as i64).min(1 << 20); // Q20 (÷1000 Hz)
        // r^(5/2)
        (((slow as i128 * (r * r) as i128 >> 40) * isqrt(r << 20) as i128 >> 20) as i64 - HEARING_PW_M2[b]).max(0)
    });
    let total: i64 = bands.iter().sum();
    if total <= 0 { return None }
    let mut e = Event::new(Kind::WindOpen, 0, AMBIENT, total, 0);
    e.how = How::Rumble(bands);
    Some(e)
}

/// How far a touch slides, mm, before the leaves part [guess: a tenth or two
/// of a leaf].
const SLIDE_MM: i64 = 10;
/// How far apart what they slide over is, µm: the finest veins and hairs of a
/// leaf [guess, set so a tree is as bright as one recorded].
const TEETH_UM: i64 = 100;

impl Stir {
    /// How fast the leaves brush past each other, mm/s.
    fn slide(&self) -> i64 { (self.air_mm_s * SWING_PERMILLE / 1000).max(1) }
    /// How long one touch lasts, µs: leaves don't knock, they brush, for as
    /// long as they take to slide by.
    pub fn touch_us(&self) -> i64 { (SLIDE_MM * 1_000_000 / self.slide()).clamp(4_000, 60_000) }
}

/// How a rustle is shared between octaves, of 4096. Sliding over teeth
/// excites a leaf up to speed / spacing, so it brightens as it blows; above,
/// it falls off by 6 dB an octave, and a leaf is too small to shake much air
/// below 500 Hz (12 dB an octave). In between it falls gently, 1.5 dB an
/// octave from 1 kHz: the coarser veins are the taller [guess, as recorded].
pub fn rustle_bands(s: &Stir) -> [u16; BANDS] {
    let top = s.slide() * 1000 / TEETH_UM; // Hz
    let w: [i64; BANDS] = core::array::from_fn(|b| {
        let f = BAND_HZ[b] as i64;
        let low = if f < 500 { 1024 * f * f / 250_000 * f / 500 * f / 500 } else if f > 1_000 { 1024 * 1_000 / isqrt(f * 1_000) } else { 1024 };
        if f > top { low * top / f * top / f } else { low }
    });
    let all = w.iter().sum::<i64>().max(1);
    w.map(|v| (v * 4096 / all) as u16)
}

/// The same for a leaf struck by a drop: it flaps in patches of 10 down to
/// 2 mm, at 3.5·t·√(E/ρ)/(2π√12·a²) for a third of a millimetre and 700 m/s
/// [guess, a live leaf]: 370 Hz to 9 kHz.
pub const FLAP: [u16; BANDS] = [0, 0, 40, 420, 1100, 1200, 900, 436];

/// A hum's share by octave: stems are not all one width, so half of it is
/// at its own pitch and the rest an octave either way.
pub fn hum_bands(hz: i64) -> [u16; BANDS] {
    let b = band_of(hz.clamp(0, 20_000) as u32);
    let mut s = [0; BANDS];
    s[b] += 2048;
    s[b.saturating_sub(1)] += 1024;
    s[(b + 1).min(BANDS - 1)] += 1024;
    s
}

/// The plants the wind plays on.
pub const PLANTS: [u8; 3] = [GRASS, LEAVES, MOSS];
