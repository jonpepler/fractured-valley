//! What a person sees of the ground it walks on, when [`crate::Bodies::eyes`] is
//! on (WO24): walking in the dark costs more, with shorter steps, and a step up
//! that isn't seen trips it. No dice: what trips is a real step in real dark.
//!
//! - **The light** ([`Body::light`], µlux): what arrives on the ground within 40 cm of
//!   its feet ([`around`]), over the last 8 to 16 seconds \[U\] ([`SPELL`]): dim
//!   light, a fire's or the moon's, comes to a cell a packet at a time, each a flash of
//!   lux, so it takes several to tell. Light like day's it sees by at once, and coming
//!   in from it, by what there is from then on. (So at first, by few flashes: it can miss a
//!   step that it would see a few seconds later.) Where the ground has no light of its
//!   own (held coarse, or not loaded), the open sky's; under a roof or a tree a
//!   hundredth of it \[U\].
//! - **Stars.** The engine has none: a moonless night is exactly dark. So open sky
//!   over it gives at least [`STARS`]; under a roof or a tree it doesn't.
//! - **Effort and steps** ([`dark`]). In full dark a walker spends 15 % more to the
//!   metre, its rest counted (they measured all the oxygen breathed), with steps 9 %
//!   shorter: nine cadets blindfolded on a hilly forest trail, against by a headlamp,
//!   at 4 km/h (Norrbrand et al. 2023, Mil. Med. 188:e3118, PMC10464875; lit steps 10 %
//!   longer. On a gravel road 11 % and 7). (On a treadmill going 2.3° up, against a
//!   lit room, 20 % and 9: the same authors, 188:e2010.) None from 2 lux up, where
//!   seeing obstacles stops getting better (Uttley et al. 2017); in between by the
//!   logarithm of the light \[U\].
//! - **What it notices** ([`sees`]). Young adults noticed half the time an obstacle
//!   6.26 mm high at 0.2 lux, and one 3.08 mm high at 0.6, 2.6 m ahead (Uttley,
//!   Fotios & Cheal 2017, Lighting Res. Technol. 49:211, table 3, the middle
//!   spectrum; read in full). \[approx\] The same line on below 0.2 lux, where
//!   nobody measured: 10 cm down to 2.7 mlux, 5 cm down to 8. (Fotios & Cheal 2013,
//!   with a scale model, had 11 to 16 mm at 0.2 lux and a flatter line, which comes
//!   to 0.9 and 5.8.) Either way moonlight (250) shows a step, and starlight doesn't.
//! - **Trips.** An unseen obstacle 20 mm high or more almost certainly meets the
//!   foot (Fotios & Uttley 2018, Lighting Res. Technol. 50:390, figure 3); a step
//!   here is at least 50. The ground is whole cells, so a gentle slope is a flight
//!   of them: up to 10 cm ([`SLOPE`]) up onto the same stuff is taken for that and
//!   trips nobody; onto other stuff (a log, a hearthstone), or higher, is a step;
//!   but on steeper ground, felt over the last half metre, 10 cm more than it has been
//!   rising is slope too. (Under the grass: that gives.) Going no faster than [`FEELS`] \[U\] it feels its way and
//!   doesn't trip.
//! - **Stumble or fall.** It has one step to catch itself in. Its weight runs on for
//!   v / √(g / leg); past a leg's length \[U\] it can't, and goes down (`collapse`):
//!   above √(g·leg), 3 m/s for a man. So walkers stumble and runners fall.
//!   [`crate::Outcome::Tripped`]. Stumbling, it slows as hard as it can to where it
//!   feels its way, whatever it is told, for [`CATCHES`] or until it is down to that,
//!   and then goes on as it was going: whether to stop is its mind's to choose.
//!
//! Gap (25 Dec 2026, owner engine): faint light goes through grass without a mark, so
//! grass by moonlight has none. Since 31 Dec 2026 he stands on the ground under it, and
//! that is marked: a moonlit meadow is as light to him as bare soil (`tests/dark.rs`),
//! which `eyes` had waited for. Whether to switch it on is still to be decided.
//! Gaps (25 Dec 2026, owner WO24): a real ledge 10 cm high or less, of the same stuff
//! as the ground, trips nobody (above); people only, not animals, and none carrying somebody; no harm
//! from the fall (`land` is for coming down on one's feet); an unseen step down does nothing;
//! eyes used to the light see at once in the dark (they take up to 40 minutes, so one
//! who leaves a fire sees little at first); an overcast night, darker, is as a clear one;
//! the old see worse at 0.2 lux (8.35 mm).

use crate::body::{Body, Mode, Plan};
use crate::ground;
use crate::units::*;
use fv_core::sim::Sim;
use fv_core::substance::{GRASS, LEAVES};
use fv_core::world::World;

/// Light enough to see all there is to see by, µlux.
pub const BRIGHT: i64 = 2_000_000;
/// The sky on a night with no moon, on open ground, µlux (the US National Park
/// Service's natural reference condition).
pub const STARS: i64 = 800;
/// No faster than this it feels its way, µm/tick \[U\].
pub const FEELS: i64 = mm_s(500);
/// How long it takes in what it sees, ticks (8 s \[U\]): what it goes by is the mean
/// of the last such spell, giving way to this one's.
pub const SPELL: i64 = 160;
/// How often it looks when it isn't walking, ticks.
const LAZY: i64 = 4;
/// How far round its feet it looks, µm.
const ROUND: i64 = 400_000;
/// Light like day's, µlux, which it sees by at once.
const DAY: i64 = 100_000_000;
/// How far back it feels the slope it is on, µm.
const FELT: i64 = 500_000;
/// How long it takes to catch itself, ticks: half a second, a step \[U\].
pub const CATCHES: u32 = 10;
/// The highest rise onto the same stuff that is a slope, not a step, µm: the
/// coarsest cell's height, so that a hillside is the same at any cell size.
pub const SLOPE: i64 = 100_000;
/// Light, µlux, that a µJ a tick of each band on a cell is: lumens a watt [red,
/// green, blue] as `examples/fire_budget.rs`, over a cell's face in a tick.
const ULUX: [i64; 3] = { let c = CELL / 1000; [70 * 20_000_000 / (c * c), 580 * 20_000_000 / (c * c), 120 * 20_000_000 / (c * c)] };
/// µlux for a µW/m² of the open sky's: the full moon's 0.25 lux for 2 400 (`rad`).
const SKY_ULUX: i64 = 104;

/// The light the lowest step up of `h` µm needs to be noticed, µlux.
pub fn needs(h: i64) -> i64 {
    // 0.2 lux × (6.26 mm / h)^1.549, for 50, 100, … 600 mm.
    const E: [i64; 12] = [8_003, 2_735, 1_459, 935, 662, 499, 393, 319, 266, 226, 195, 170];
    // (Lower than that, no step is.)
    E[(h / 50_000 - 1).clamp(0, 11) as usize]
}

/// Whether a step of `h` µm is seen by `light` µlux.
pub fn sees(light: i64, h: i64) -> bool { light >= needs(h) }

/// How dark it is to walk in, ‰: 0 from [`BRIGHT`] up, 1000 from [`STARS`] down.
pub fn dark(light: i64) -> i64 {
    if light >= BRIGHT { return 0 }
    // Log₂ ×1024, straight between its powers.
    let log = |v: i64| { let k = 63 - v.leading_zeros() as i64; k * 1024 + (((v - (1 << k)) << 10) >> k) };
    (log(BRIGHT) - log(light.max(STARS))) * 1000 / (log(BRIGHT) - log(STARS))
}

/// The light on the ground round body `b`'s feet now, µlux.
pub fn around(sim: &Sim, b: &Body) -> i64 {
    let w = &sim.world;
    let c = b.feet_cell();
    let r = cells_floor(ROUND);
    let (mut sum, mut n) = (0i128, 0i128);
    for y in c[1] - r..=c[1] + r { for x in c[0] - r..=c[0] + r {
        if !ground::inside_xy(w, x, y) { continue }
        let Some(z) = ground::support(w, x, y, c[2] - 1, r, r) else { continue };
        let Some(crate::Route::Cell(i)) = crate::heat_route(sim, [x, y, z]) else { continue };
        let Some(l) = sim.light.incident.get(i) else { continue };
        sum += (0..3).map(|k| l[k] as i128 * ULUX[k] as i128).sum::<i128>();
        n += 1;
    } }
    let lit = if n > 0 { (sum / n) as i64 } else { 0 };
    if lit >= needs(CELL) { return lit }
    // Under the open sky?
    let roofed = (c[2] + b.build.rows()..w.nz as i64).any(|z| ground::solid(w, [c[0], c[1], z]));
    if roofed && n > 0 { return lit }
    let sky = &sim.sky;
    let moon = sky.moon_uw_m2.max(0) as i128 * (-sky.moon_dir[2]).max(0) as i128 >> 16;
    let sky = if n > 0 { 0 } else { ((fv_core::rad::daylight_w_m2(sky) as i128 * 1_000_000 + moon) * SKY_ULUX as i128) as i64 };
    if roofed { sky / 100 } else { lit.max(sky).max(STARS) }
}

/// Its eyes, every tick as it walks; else every [`LAZY`].
pub(crate) fn look(b: &mut Body, sim: &Sim) {
    if b.build.plan != Plan::Biped { return }
    let ticks = if matches!(b.mode, Mode::Walk { .. }) { 1 } else if sim.world.tick % LAZY as u64 == 0 { LAZY } else { return };
    let now = around(sim, b);
    let s = &mut b.seen;
    let light = if now >= DAY { *s = Seen { last: now, ..Seen::default() }; now } else {
        // (In from the day: what it saw by there tells it nothing here.)
        if s.last >= DAY { *s = Seen::default() }
        (s.sum, s.ticks) = (s.sum + now * ticks, s.ticks + ticks);
        let light = if s.last < 0 { s.sum / s.ticks } else { (s.last * SPELL + s.sum) / (SPELL + s.ticks) };
        if s.ticks >= SPELL { *s = Seen { last: s.sum / s.ticks, ..Seen::default() } }
        light
    };
    sees_by(b, light);
}

/// It sees by `light` from now on: its stride changes with it, and it keeps its place in it.
pub(crate) fn sees_by(b: &mut Body, light: i64) {
    let of = |light| (1_000_000 - 91 * dark(light)) as i128;
    b.phase = crate::walk::div(b.phase as i128 * of(light), of(b.light)) as i64;
    b.light = light;
}

/// How many more ticks it stumbles for, from the next: [`CATCHES`] ending no sooner than
/// it is down to the speed it feels its way at.
pub(crate) fn stumbling(b: &Body) -> u32 {
    if b.stumbles == 1 && matches!(b.mode, Mode::Walk { .. }) && crate::walk::over_ground(b) > FEELS { 1 } else { b.stumbles.saturating_sub(1) }
}

/// What a body's eyes have taken in ([`look`]): this spell's light so far, µlux summed
/// over `ticks`, and the last one's mean (−1: none yet).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Seen { pub sum: i64, pub ticks: i64, pub last: i64 }
impl Default for Seen { fn default() -> Seen { Seen { sum: 0, ticks: 0, last: -1 } } }

/// Whether body `b`, going at `v` µm/tick from `here`, over support row `z0`, to `to`,
/// trips on a step up it doesn't see.
pub(crate) fn trips(b: &Body, w: &World, v: i64, here: [i64; 2], to: [i64; 2], z0: i64) -> bool {
    if b.build.plan != Plan::Biped || v <= FEELS || b.light >= needs(CELL) { return false }
    let cols = ground::columns(here, to);
    if cols.len() < 2 { return false }
    // (The world's edge is no step.)
    if cols.iter().any(|c| !ground::inside_xy(w, c[0], c[1])) { return false }
    // (Under the lowest cell is the world's floor, ground of its own kind.)
    let of = |c: [i64; 2], z: i64| if z < 0 || z >= w.nz as i64 { u8::MAX } else { w.get(c[0] as usize, c[1] as usize, z as usize).substance };
    // The ground of a column whose support is row `z`: below the grass and leaves that
    // give underfoot; and what it is.
    let ground = |c: [i64; 2], mut z: i64| { while z > 0 && matches!(of(c, z), GRASS | LEAVES) { z -= 1 } (z, of(c, z)) };
    let (up, down) = (b.build.up_rows(), b.build.down_rows());
    let mut z = z0;
    let mut was = ground(cols[0], z);
    // How the ground has risen under it over the last half metre, µm a column: back the
    // way it faces, as far as it could have walked.
    let back = ground::columns(here, [0, 1].map(|k| here[k] - b.facing[k] * FELT / 1000));
    let (mut n, mut first, mut from) = (0, was.0, z0);
    for &c in &back[1..] {
        if !ground::inside_xy(w, c[0], c[1]) { break }
        let Some(s) = ground::support(w, c[0], c[1], from, down, up) else { break };
        (n, first, from) = (n + 1, ground(c, s).0, s);
    }
    let rose = (was.0 - first).max(0) * CELL / n.max(1);
    for &c in &cols[1..] {
        let Some(s) = ground::support(w, c[0], c[1], z, up, down) else { return false };
        z = s;
        let now = ground(c, z);
        let rise = (now.0 - was.0) * CELL;
        // Onto the same stuff, a slope in whole cells (module docs), going on as it was.
        let slope = if now.1 == was.1 { rose + SLOPE } else { 0 };
        if rise > slope && !sees(b.light, rise) { return true }
        was = now;
    }
    false
}

/// Whether it is going too fast to catch itself (module docs).
pub(crate) fn falls(b: &Body, v: i64) -> bool { v as i128 * v as i128 > G as i128 * b.build.leg as i128 }
