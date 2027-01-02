//! Falling: an integer ballistic body (R2 §3 "Falling", §4 step 4).
//!
//! Each tick `v' = v − G` and the body moves `(v + v')/2 = v − G/2` µm
//! (G is even, so this is an integer). Then the kinetic energy gained,
//! m(v'² − v²) = −2·m·G·(v − G/2), is exactly gravity's work, 2·m·G·(drop):
//! the books close with no remainder, every tick.
//!
//! Landing: the body stops on the top of the first cell under its
//! path that holds it (`ground::holds`: through grass to the ground it grows on). Gravity's work over the part-tick is booked from the real drop,
//! and all the kinetic energy at impact becomes heat (in the body, and what the
//! ground gave by in the ground) and harm. How hard it comes down, from how far
//! its legs bend and the ground gives, is `land`'s sum. A sideways hit on a wall stops the sideways
//! motion the same way. Limb flail is drawn, not simulated (R2 Q3).

//!
//! In open water ([`slowed`]) a body is held back by its drag and borne up by what it
//! pushes aside, and what it loses by that is heat in the water.

use crate::body::*;
use crate::ground;
use crate::units::*;
use fv_core::world::World;

/// Impact speed below which a landing does no harm, µm/tick: 6 m/s (a drop
/// of ~1.8 m). Above it harm rises with the impact energy per kg; 1000 ‰
/// (fatal) at about 15 m/s (a drop of ~12 m). Falls from over 3–4 m are
/// where serious injury starts in adults; fatality rises steeply past
/// 10–15 m (trauma registries; see research/bodies-animation-2026-12-22).
pub const SAFE_SPEED: i64 = mm_s(6_000);
pub const FATAL_SPEED: i64 = mm_s(15_000);
/// How much of the body, from the soles up, a wall stops sideways in a
/// fall, µm.
pub const SIDE_HIT: i64 = 400_000;

/// Harm, ‰, from impact speed `v` µm/tick: by kinetic energy per kg above
/// the safe level, linear up to fatal.
pub fn harm(v: i64) -> u32 {
    let (s2, f2, v2) = (SAFE_SPEED as i128 * SAFE_SPEED as i128, FATAL_SPEED as i128 * FATAL_SPEED as i128, v as i128 * v as i128);
    if v2 <= s2 { return 0 }
    ((v2 - s2) * 1000 / (f2 - s2)).min(1000) as u32
}

/// The drag of a body that goes through water end on, ‰: a blunt cylinder more than twice as long as it is thick, 0.81
/// (Hoerner's Fluid-Dynamic Drag, by aerospaceweb.org's question 231). \[approx: an animal as a person\]
pub const DRAG: i64 = 810;
/// How much of its weight water doesn't bear of a body wholly under it, ‰: of 98 men breathed half out 7 % float in
/// fresh water and 69 % in the sea (Donoghue & Minnigerode 1977), so the middle one weighs 1.8 % more than fresh water, if they
/// are spread evenly about him and the sea is 2.5 % heavier. \[approx: an animal too\]
pub const SINKS: i64 = 18;

/// How much open water there is from a body's soles up, µm, no more than its height.
pub fn wet(b: &Body, w: &World) -> i64 {
    let c = b.feet_cell();
    if !ground::inside_xy(w, c[0], c[1]) { return 0 }
    let mut deep = 0;
    for z in c[2].max(0)..(c[2] + b.build.rows()).min(w.nz as i64) {
        let d = w.get(c[0] as usize, c[1] as usize, z as usize).water_depth_q16();
        deep += CELL * d >> 16;
        if d < 65_536 { break }
    }
    deep.min(b.build.height)
}

/// Body `b`, falling, is slowed by the water it is in, over one tick: to heat. Its drag is ½·ρ·[`DRAG`]·A·v², and as its
/// volume is its mass at water's density, over its height A, that is v²·[`DRAG`]/(2·height) a second each second: over
/// a way s its speed goes down to v / (1 + s·[`DRAG`]/(2·height)). And it is borne up by as much of its weight as of it is
/// under, but for [`SINKS`]. What water is pushed aside doesn't move here.
fn slowed(b: &mut Body, w: &World) {
    let deep = wet(b, w);
    if deep <= 0 { return }
    let (m, h, v) = (b.mass(), b.build.height.max(1) as i128, b.vel);
    let way = isqrt(v.iter().map(|&q| q as i128 * q as i128).sum()).min(deep as i128);
    let mut to = v.map(|q| (q as i128 * 2_000 * h / (2_000 * h + way * DRAG as i128)) as i64);
    if to[2] < 0 { to[2] = (to[2] + (G as i128 * deep as i128 * (1_000 - SINKS) as i128 / (1_000 * h)) as i64).min(0) }
    b.heat += kinetic(m, v) - kinetic(m, to);
    b.vel = to;
}

/// One tick of falling. Returns `Fell` on landing.
pub fn step(b: &mut Body, w: &World, from_z: i64) -> Option<Outcome> {
    let m = b.mass();
    slowed(b, w);
    // Sideways: through every column on the way (an integer grid walk);
    // a wall, or the box's side, stops the sideways motion at its face (to
    // heat).
    let here = [b.pos[0], b.pos[1]];
    let to = [here[0] + b.vel[0], here[1] + b.vel[1]];
    let fz = b.feet_cell()[2];
    let rows = b.build.rows().min(cells_ceil(b.build.sized(SIDE_HIT)));
    let cols = ground::columns(here, to);
    let mut stop = None;
    for k in 1..cols.len() {
        let c = cols[k];
        if !ground::inside_xy(w, c[0], c[1]) || (0..rows).any(|r| ground::blocks(b, w, [c[0], c[1], fz + r])) {
            stop = Some(ground::exit_point(here, to, cols[k - 1], c));
            break;
        }
    }
    match stop {
        Some(p) => {
            b.pos[0] = p[0];
            b.pos[1] = p[1];
            let before = kinetic(m, b.vel);
            b.vel[0] = 0;
            b.vel[1] = 0;
            b.heat += before - kinetic(m, b.vel);
        }
        None => { b.pos[0] = to[0]; b.pos[1] = to[1] }
    }
    let v = b.vel[2];
    let dz = v - G / 2;
    let new_z = b.pos[2] + dz;
    // The first support the soles reach on the way down: the top of a
    // solid cell in this column between the old and new heights.
    let col = b.feet_cell();
    let mut land: Option<i64> = None;
    if dz < 0 {
        let mut z = (b.pos[2] - 1).div_euclid(CELL);
        let lowest = new_z.div_euclid(CELL);
        while z >= lowest {
            if ground::holds(b, w, [col[0], col[1], z]) && ground::top_um(z) <= b.pos[2] { land = Some(ground::top_um(z)); break }
            z -= 1;
        }
    }
    match land {
        None => {
            // Free flight: exact (module docs).
            let v2 = v - G;
            let ke0 = kinetic(m, b.vel);
            b.vel[2] = v2;
            b.pos[2] = new_z;
            let gw = potential(m, -dz);
            b.gravity_work += gw;
            debug_assert_eq!(kinetic(m, b.vel) - ke0, gw);
            None
        }
        Some(top) => {
            let drop = b.pos[2] - top;
            let gw = potential(m, drop);
            b.gravity_work += gw;
            let ke = kinetic(m, b.vel);
            // Speed at impact: √(v² + 2·G·drop) (vertical), for harm.
            let vi = isqrt(v as i128 * v as i128 + 2 * G as i128 * drop as i128) as i64;
            b.heat += ke + gw;
            b.vel = [0; 3];
            b.pos[2] = top;
            crate::land::strike(b, w, [col[0], col[1], top.div_euclid(CELL) - 1], vi);
            let h = harm(vi);
            b.harm = (b.harm + h).min(1000);
            b.feet = [None, None];
            b.mode = Mode::Lie { ticks: 20 + h * 2 };
            if b.rise == Rise::Asked { b.rise = Rise::Chosen }
            Some(Outcome::Fell { drop: from_z - top, speed: vi, harm: h })
        }
    }
}
