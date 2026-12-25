//! What a person sees of the ground it walks on, when [`crate::Bodies::eyes`] is
//! on (WO24): walking in the dark costs more, with shorter steps, and a step up
//! that isn't seen trips it. No dice: what trips is a real step in real dark.
//!
//! - **The light** ([`Body::light`], µlux): what arrives on the ground cells round
//!   its feet ([`around`]), smoothed over about five seconds \[U\]: moonlight comes
//!   to a cell a packet at a time, so one tick of one cell is mostly nothing. Where
//!   the ground has no light of its own (held coarse, or not loaded), the open sky's.
//! - **Stars.** The engine has none: a moonless night is exactly dark. So open sky
//!   over it gives at least [`STARS`]; under a roof or a tree it doesn't.
//! - **Effort and steps** ([`dark`]). In full dark a walker spends 11 % more, its
//!   rest counted (they measured all the oxygen breathed), with steps 6.5 % shorter:
//!   blindfolded against by a headlamp, at 4 km/h on a road (Norrbrand et al. 2023,
//!   Mil. Med. 188:e3118; 6–7 %). (On a treadmill going 2.3° up, against a lit
//!   room, 20 % and 9 %: the same authors, 188:e2010.) None from 2 lux up, where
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
//!   trips nobody; onto other stuff (a log, a hearthstone), or higher, is a step. (Under the grass:
//!   that gives.) Going no faster than [`FEELS`] \[U\] it feels its way and
//!   doesn't trip.
//! - **Stumble or fall.** It has one step to catch itself in. Its weight runs on for
//!   v / √(g / leg); past a leg's length \[U\] it can't, and goes down (`collapse`):
//!   above √(g·leg), 3 m/s for a man. So walkers stumble, braking with all their
//!   grip ([`crate::walk::stops_at`]), and runners fall. [`crate::Outcome::Tripped`].
//!
//! Gaps (25 Dec 2026, owner WO24): a real ledge 10 cm high or less, of the same stuff
//! as the ground, trips nobody (above); people only, not animals, and none carrying somebody; no harm
//! from the fall (landings have no force yet); an unseen step down does nothing;
//! eyes used to the light see at once in the dark (they take up to 40 minutes, so one
//! who leaves a fire sees little at first); an overcast night, darker, is as a clear one;
//! the old see worse at 0.2 lux (8.35 mm).

use crate::body::{Body, Plan};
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
/// How often it looks, ticks, and the share of what it sees anew that it takes in.
pub const LOOKS_EVERY: u64 = 4;
const TAKES_IN: i64 = 25;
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
    let r = cells_floor(200_000);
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
    if (c[2] + b.build.rows()..w.nz as i64).any(|z| ground::solid(w, [c[0], c[1], z])) { return lit }
    let sky = &sim.sky;
    let moon = sky.moon_uw_m2.max(0) as i128 * (-sky.moon_dir[2]).max(0) as i128 >> 16;
    let sky = if n > 0 { 0 } else { ((fv_core::rad::daylight_w_m2(sky) as i128 * 1_000_000 + moon) * SKY_ULUX as i128) as i64 };
    lit.max(sky).max(STARS)
}

/// Its eyes, once every [`LOOKS_EVERY`] ticks.
pub(crate) fn look(b: &mut Body, sim: &Sim) {
    if b.build.plan != Plan::Biped { return }
    let now = around(sim, b);
    // (Down from bright light a quarter at a time: that has no noise.)
    b.light = if now >= BRIGHT { now } else if b.light > 1_000_000 && now < b.light / 4 { b.light / 4 }
        else { let by = now - b.light; b.light + if by.abs() < TAKES_IN { by } else { by / TAKES_IN } };
}

/// Whether body `b`, going at `v` µm/tick from `ways[0]` on support row `rows[0]` to
/// `ways[1]` on `rows[1]`, trips on a step up it doesn't see.
pub(crate) fn trips(b: &Body, w: &World, v: i64, ways: [[i64; 2]; 2], rows: [i64; 2]) -> bool {
    if b.build.plan != Plan::Biped || rows[1] <= rows[0] || v <= FEELS || b.light >= needs(CELL) { return false }
    // What is under each, below the grass and leaves that give underfoot.
    let [from, to] = [0, 1].map(|k| {
        let of = |z: i64| w.get(ways[k][0].div_euclid(CELL) as usize, ways[k][1].div_euclid(CELL) as usize, z as usize).substance;
        let mut z = rows[k];
        while z > 0 && matches!(of(z), GRASS | LEAVES) { z -= 1 }
        (z, of(z))
    });
    let up = to.0 - from.0;
    // Onto the same stuff, a slope in whole cells (module docs).
    up > 0 && (up * CELL > SLOPE || from.1 != to.1) && !sees(b.light, up * CELL)
}

/// Whether it is going too fast to catch itself (module docs).
pub(crate) fn falls(b: &Body, v: i64) -> bool { v as i128 * v as i128 > G as i128 * b.build.leg as i128 }
