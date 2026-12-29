//! Falling pieces, watched for the moment they land.
//!
//! A landing is read off the motion itself: a corner of the piece that was
//! moving down into the ground no longer is. (Its energy books won't do:
//! the engine rounds a little away every tick of a fall, which sounded as
//! two early knocks, and a block let go in mid-air was taken for one
//! breaking off.) One landing is one event, which holds every blow of the
//! piece's rattling to rest ([`crate::strike`]): the engine's piece comes down
//! and stays, so that is worked out here. What the engine then does with the
//! piece sounds again only if it is more than the rattle already told of.

use crate::event::{Event, Kind};
use crate::material::{self, Material};
use crate::modes::{Lump, Ring};
use crate::strike::{strike, Fall, SETTLED};
use fv_core::bodies::{Bodies, Piece, Pose, Vector};
use fv_core::sim::Sim;
use fv_core::substance::{self, Substance};
use std::rc::Rc;

/// A corner this near the ground, m, may have just struck it (a tick's
/// rebound at a tenth of 6 m/s).
const NEAR: f64 = 0.03;

/// What is remembered of a piece from one tick to the next.
pub struct Flight { pose: Pose, vel: [f64; 3], spin: [f64; 3], com: [f64; 3], ring: Voice, told: Told }

/// A rattle already sounded: until which tick, and its fastest later blow, m/s.
#[derive(Clone, Copy, Default)]
struct Told { until: u64, speed: f64 }

/// A piece's ringing: still to be worked out, or none, or known.
#[derive(Clone)]
enum Voice { Wait, Mute, Rings(Rc<Known>) }

/// How a piece rings, in what, that substance's id, and its cells' own corners
/// if it is too big for `Ring` to have kept them all.
struct Known { ring: Ring, own: Material, sub: u8, corners: Option<Vec<[f64; 3]>> }

/// Cells' worth of ringing worked out in one tick at most (but always one
/// piece's): a tree coming down in a hundred pieces is spread over ticks.
/// In the order of the pieces, so the same everywhere.
pub const CELLS_A_TICK: usize = 48;

/// Rattles followed to the end in one tick at most, at up to a few ms each:
/// when more pieces than this land at once each hides the others' rattle, and
/// the rest are heard by their first blow.
pub const RATTLES_A_TICK: usize = 2;

fn v3(v: Vector) -> [f64; 3] { [v.x as f64, v.y as f64, v.z as f64] }

/// How a piece rings: its cells' modes, in the material most of it is.
fn ring_of(p: &Piece, subs: &[Substance]) -> Option<Rc<Known>> {
    let mut by: [i64; 256] = [0; 256];
    let (mut dry, mut wet) = (0i64, 0i64);
    for (_, c) in &p.cells { by[c.substance as usize] += c.solid_mass().0; dry += c.solid_mass().0; wet += c.water.0 }
    let own = (1..256).max_by_key(|&s| (by[s], 256 - s))? as u8;
    // (A clump of leaves or grass has nothing in it to ring.)
    if by[own as usize] <= 0 || matches!(own, substance::GRASS | substance::LEAVES | substance::MOSS) { return None }
    let m = material::of(own, subs, (wet as i128 * 1000 / dry.max(1) as i128) as i64);
    let lumps: Vec<Lump> = p.cells.iter().filter(|(_, c)| c.solid_mass().0 > 0).map(|(at, c)| Lump { at: *at, fill: material::fill(c, own, subs) }).collect();
    Ring::of(&lumps, &m).map(|ring| Rc::new(Known { ring, own: m, sub: own, corners: (lumps.len() > crate::modes::MAX_CELLS).then(|| crate::modes::corners(&lumps)) }))
}

/// The first solid's top under a point, m, and what it is.
fn ground_under(sim: &Sim, at: [f64; 3]) -> Option<(f64, u8)> {
    let w = &sim.world;
    let c = Bodies::cell_of([at[0] as f32, at[1] as f32, (at[2] + 0.05) as f32]);
    for z in (c[2].saturating_sub(1)..=c[2]).rev() {
        if !w.inside(c[0] as i64, c[1] as i64, z as i64) { continue }
        let q = &w.cells[w.try_idx(c[0], c[1], z)?];
        if q.substance != substance::NONE && q.solid_mass().0 > 0 && !q.permeable(&w.subs) { return Some(((z + 1) as f64 * crate::modes::H, q.substance)) }
    }
    // The floor under the box.
    (c[2] == 0).then_some((0.0, substance::SOIL))
}

/// Watch one piece for one tick: what it sounds, and what to remember.
pub fn follow(sim: &Sim, p: &Piece, was: Option<Flight>, room: &mut usize, rattles: &mut usize) -> (Option<Event>, Flight) {
    let w = &sim.world;
    let body = &sim.bodies.physics.bodies[p.handle];
    let ring = match &was {
        Some(Flight { ring: Voice::Wait, .. }) | None if *room > 0 => {
            *room = room.saturating_sub(p.cells.len());
            ring_of(p, &w.subs).map_or(Voice::Mute, Voice::Rings)
        }
        Some(f) => f.ring.clone(),
        None => Voice::Wait,
    };
    let told = was.as_ref().map_or(Told::default(), |f| f.told);
    let mut now = Flight { pose: *body.position(), vel: v3(body.linvel()), spin: v3(body.angvel()), com: v3(body.center_of_mass()), ring, told };
    let (Some(f), Voice::Rings(r)) = (was, now.ring.clone()) else { return (None, now) };
    if p.asleep.is_some() { return (None, now) }
    let (ring, own, sub) = (&r.ring, &r.own, r.sub);
    // Nothing on it was moving down fast enough to sound: at rest.
    let g = 9.806_65;
    let fell = |vz: f64, dz: f64| if vz > 0.0 { (vz * vz + 2.0 * g * dz.max(0.0)).sqrt() } else { (2.0 * g * dz.max(0.0)).sqrt() };
    let (mut speed, mut hit, mut z_low) = (0.0, 0u8, f64::INFINITY);
    let mut place = [0.0; 3];
    for n in r.corners.as_ref().unwrap_or(&ring.nodes) {
        let local = Vector::new(n[0] as f32, n[1] as f32, n[2] as f32);
        let (a, b) = (v3(f.pose * local), v3(now.pose * local));
        let sink = |fl: &Flight, at: [f64; 3]| -(fl.vel[2] + fl.spin[0] * (at[1] - fl.com[1]) - fl.spin[1] * (at[0] - fl.com[0]));
        // How fast this corner came down (as last seen, and what falling
        // the rest of the way added), and whether it has stopped.
        let v = fell(sink(&f, a), a[2] - b[2]);
        if v < SETTLED || sink(&now, b) > 0.5 * v { continue }
        let Some((top, what)) = ground_under(sim, b) else { continue };
        if b[2] - top > NEAR { continue }
        if v > speed { speed = v }
        if b[2] - top < z_low { z_low = b[2] - top; hit = what; place = b }
    }
    if hit == 0 || (w.tick <= told.until && speed <= told.speed) { return (None, now) }
    // The vertical in the piece's own frame: how its axes point up.
    let o = now.pose * Vector::ZERO;
    let up: [f64; 3] = core::array::from_fn(|a| { let mut e = [0.0f32; 3]; e[a] = 1.0; ((now.pose * Vector::new(e[0], e[1], e[2])).z - o.z) as f64 });
    let spin: [f64; 3] = { let e: [[f64; 3]; 3] = core::array::from_fn(|a| { let mut e = [0.0f32; 3]; e[a] = 1.0; let p = now.pose * Vector::new(e[0], e[1], e[2]); [p.x as f64 - o.x as f64, p.y as f64 - o.y as f64, p.z as f64 - o.z as f64] }); core::array::from_fn(|a| (0..3).map(|k| e[a][k] * f.spin[k]).sum()) };
    let above = Bodies::cell_of([place[0] as f32, place[1] as f32, (place[2] - z_low + 0.05) as f32]);
    let grass = w.inside(above[0] as i64, above[1] as i64, above[2] as i64) && w.try_idx(above[0], above[1], above[2]).is_some_and(|i| w.cells[i].substance == substance::GRASS);
    let fall = Fall { up, speed: fell(-f.vel[2], f.com[2] - now.com[2]), spin, grass, rattle: *rattles > 0 };
    *rattles = rattles.saturating_sub(1);
    let ground = material::of(hit, &w.subs, 0);
    let at = Bodies::cell_of([place[0] as f32, place[1] as f32, place[2] as f32]).map(|v| v as i32);
    // The ground's bumps belong to the place, whenever it is struck, and a
    // piece's crookedness to the piece.
    let seed = fv_core::rng::hash(w.seed, at[0] as u64, at[1] as u64, at[2] as u64);
    let own_seed = fv_core::rng::hash(w.seed, p.id, 0x7069_6563, 0);
    let Some(s) = strike(ring, own, &ground, fall, own_seed, seed) else { return (None, now) };
    if let Some(h) = s.later.last() {
        now.told = Told { until: w.tick + 1 + h.after_us as u64 / 50_000, speed: s.later.iter().map(|h| h.speed_mm_s).max().unwrap_or(0) as f64 / 1000.0 };
    }
    (Some(Event { kind: Kind::Impact, material: hit, material2: sub, at, strength: s.energy(), seed, strike: Some(Box::new(s)), how: crate::event::How::Plain }), now)
}
