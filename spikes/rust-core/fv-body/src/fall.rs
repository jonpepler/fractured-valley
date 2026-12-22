//! Falling: an integer ballistic body (R2 §3 "Falling", §4 step 4).
//!
//! Each tick `v' = v − G` and the body moves `(v + v')/2 = v − G/2` µm
//! (G is even, so this is an integer). Then the kinetic energy gained,
//! m(v'² − v²) = −2·m·G·(v − G/2), is exactly gravity's work, 2·m·G·(drop):
//! the books close with no remainder, every tick.
//!
//! Landing: the body stops on the top of the first solid cell under its
//! path. Gravity's work over the part-tick is booked from the real drop,
//! and all the kinetic energy at impact becomes heat (in the body, and from
//! there the air) and harm. A sideways hit on a wall stops the sideways
//! motion the same way. Limb flail is drawn, not simulated (R2 Q3).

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

/// Harm, ‰, from impact speed `v` µm/tick: by kinetic energy per kg above
/// the safe level, linear up to fatal.
pub fn harm(v: i64) -> u32 {
    let (s2, f2, v2) = (SAFE_SPEED as i128 * SAFE_SPEED as i128, FATAL_SPEED as i128 * FATAL_SPEED as i128, v as i128 * v as i128);
    if v2 <= s2 { return 0 }
    ((v2 - s2) * 1000 / (f2 - s2)).min(1000) as u32
}

/// One tick of falling. Returns `Fell` on landing.
pub fn step(b: &mut Body, w: &World, from_z: i64) -> Option<Outcome> {
    let m = b.mass();
    // Sideways: into a wall stops the sideways motion (to heat).
    let nx = [b.pos[0] + b.vel[0], b.pos[1] + b.vel[1]];
    let c = [nx[0].div_euclid(CELL), nx[1].div_euclid(CELL)];
    let fz = b.feet_cell()[2];
    let blocked = (0..b.build.height.min(4)).any(|k| ground::solid(w, [c[0], c[1], fz + k]));
    if blocked {
        let before = kinetic(m, b.vel);
        b.vel[0] = 0;
        b.vel[1] = 0;
        b.heat += before - kinetic(m, b.vel);
    } else {
        b.pos[0] = nx[0];
        b.pos[1] = nx[1];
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
            if ground::solid(w, [col[0], col[1], z]) && ground::top_um(z) <= b.pos[2] { land = Some(ground::top_um(z)); break }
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
            let h = harm(vi);
            b.harm = (b.harm + h).min(1000);
            b.feet = [None, None];
            b.mode = Mode::Lie { ticks: 20 + h * 2 };
            Some(Outcome::Fell { drop: from_z - top, speed: vi, harm: h })
        }
    }
}
