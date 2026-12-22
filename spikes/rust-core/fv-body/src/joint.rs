//! Two-body acts: hugging and carrying (WO24; R2 §2 Q5.5, prior-art §9).
//!
//! Both bodies commit to one act with a shared start tick and an anchor
//! (a point in the world, µm) their hands are drawn to; pairs are resolved
//! in body-id order, so both sides stay in step with no messages.
//!
//! ## Hug
//!
//! Two standing bodies within [`HUG_REACH`] turn to face each other and
//! hold for [`HUG_TICKS`]. Each stays on its own feet; the squeeze forces
//! are equal and opposite and cancel, so nothing reaches the cells. The
//! only booking is each body's muscle cost, [`HUG_Q`] a tick, store → heat.
//!
//! ## Carry
//!
//! A standing body lifts another (standing or lying) onto its shoulders:
//! the carried body leaves the ground (no feet, `Mode::Joint` with role
//! `Carried`), its position follows the carrier's, raised by [`CARRY_RISE`].
//!
//! The booking scheme: **each body keeps its own books**, and what the
//! carrier does to the carried body crosses between them as a transfer,
//! booked `given` on one side and `taken` on the other, like a transfer
//! with the world:
//!
//! - the carried body moves with the carrier's velocity, so its own
//!   kinetic energy is real and in its own books; speeding it up is paid
//!   by the carrier's store (carrier `given`, carried `taken`); slowing it
//!   down turns that motion into the carried body's own heat (inside it);
//! - raising it (lift, or walking uphill) books gravity's work on the
//!   carried body (`gravity_work −= 2mGdz`) paid by the carrier's store
//!   through the same transfer; lowering returns it to the carrier's heat
//!   (the carrier's legs brake);
//! - the carrier's metabolic cost for walking loaded is the LCDA load
//!   factor on Minetti's net cost of walking (R9 §"Loads"), and lifting
//!   costs ΔPE ÷ 0.25 (muscle efficiency, R9's climbing rule ÷0.245),
//!   lowering costs |ΔPE| ÷ 1.2 more (R9, Minetti's descent).
//!
//! The pair's sum is exactly what the two would book as one body of mass
//! m_A + m_B, but neither body needs a field for the other's mass.
//! [`borne`] gives the carried weight for `Bodies::loads`: the carrier's
//! feet bear both.

use crate::body::*;
use crate::ground;
use crate::units::*;
use crate::walk;
use fv_core::world::World;

/// The furthest apart (between the soles' points) two bodies can hug, µm.
pub const HUG_REACH: i64 = 600_000;
/// The furthest a carrier reaches to pick a body up, µm.
pub const CARRY_REACH: i64 = 800_000;
/// The biggest height difference between two bodies' soles for a hug or a
/// pick-up, µm.
pub const LEVEL: i64 = 300_000;
/// A hug lasts 3 s (social hugs last about 3 s: Nagy 2011, from memory,
/// UNVERIFIED).
pub const HUG_TICKS: u32 = 60;
/// Hug muscle cost, q per tick: 20 W × 50 ms (DESIGN: an isometric
/// squeeze of 20–100 N, prior-art §9).
pub const HUG_Q: i128 = 1_000_000 * Q_PER_UJ;
/// How far a carried body is raised (its centre of mass from standing to
/// over the carrier's shoulder), µm (DESIGN).
pub const CARRY_RISE: i64 = 500_000;
/// Ticks to lift (and to set down): 1 s.
pub const LIFT_TICKS: i64 = 20;
/// The fastest a carrier walks with a body on its shoulders, µm/tick
/// (1 m/s, DESIGN; prior-art §9's worked example).
pub const CARRY_SPEED: i64 = mm_s(1_000);
/// The heaviest body a carrier lifts, as ‰ of its own mass (DESIGN).
pub const CARRY_MAX_PERMILLE: i64 = 1_200;
/// Extra head room needed while carrying, cells (the carried body's head
/// and shoulders above the carrier's).
pub const CARRY_HEADROOM: i64 = 3;

/// LCDA backpack load factor (1 + 1.96·L^1.36), Q12, for L = load ÷ body
/// mass from 0 to 100 % in 10 % steps (R9 report, `LCDA_LOAD_Q12`, [37]).
pub const LCDA_LOAD_Q12: [i64; 11] = [4096, 4446, 4996, 5657, 6405, 7224, 8104, 9039, 10023, 11052, 12124];

/// The LCDA load factor, Q12, for a load of `l_permille` ‰ of body mass,
/// interpolated (and held at the end past 100 %).
pub fn load_factor_q12(l_permille: i64) -> i64 {
    let l = l_permille.clamp(0, 1000);
    let k = (l / 100) as usize;
    if k >= 10 { return LCDA_LOAD_Q12[10] }
    let f = l % 100;
    LCDA_LOAD_Q12[k] + (LCDA_LOAD_Q12[k + 1] - LCDA_LOAD_Q12[k]) * f / 100
}

/// Which side of a joint act a body is on.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Role { Hug, Carrier, Carried }

/// Where a carry is.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Stage { Lift, Hold, Lower }

/// A joint act with another body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Joint {
    pub partner: u64,
    /// The world tick both committed on.
    pub start: u64,
    pub role: Role,
    /// The shared anchor, µm: for a hug, the midpoint between the two at
    /// chest height (hands go on the partner's back either side of it);
    /// for a carry, the carrier's shoulder (the carried body lies over it).
    pub anchor: [i64; 3],
    /// Ticks into the act (a hug), or into the current stage (a carry).
    pub t: u32,
    pub stage: Stage,
    /// A carrier's walk goal and speed, µm and µm/tick.
    pub goal: Option<[i64; 2]>,
    pub speed: i64,
    /// How far the carried body is raised now, µm.
    pub rise: i64,
}

fn joint(partner: u64, start: u64, role: Role, anchor: [i64; 3], stage: Stage) -> Joint {
    Joint { partner, start, role, anchor, t: 0, stage, goal: None, speed: 0, rise: 0 }
}

/// Chest height above the soles, µm.
fn chest(b: &Body) -> i64 { b.build.height * CELL * 72 / 100 }
/// Shoulder height above the soles, µm.
fn shoulder(b: &Body) -> i64 { b.build.height * CELL * 82 / 100 }

fn index(list: &[Body], id: u64) -> Option<usize> { list.iter().position(|b| b.id == id) }

/// Two distinct bodies, mutably.
fn pair(list: &mut [Body], i: usize, j: usize) -> (&mut Body, &mut Body) {
    assert_ne!(i, j);
    if i < j { let (a, b) = list.split_at_mut(j); (&mut a[i], &mut b[0]) } else { let (a, b) = list.split_at_mut(i); (&mut b[0], &mut a[j]) }
}

fn apart(a: &Body, b: &Body) -> (i64, i64) {
    let (_, d) = walk::toward([a.pos[0], a.pos[1]], [b.pos[0], b.pos[1]], 1000);
    (d, (a.pos[2] - b.pos[2]).abs())
}

/// Start a hug between `id` and `partner` (both must be standing still,
/// near and level). Both get `Hugged` when it ends.
pub fn hug(list: &mut [Body], id: u64, partner: u64, tick: u64) -> Option<Outcome> {
    let (Some(i), Some(j)) = (index(list, id), index(list, partner)) else { return Some(Outcome::Refused) };
    if i == j { return Some(Outcome::Refused) }
    let (a, b) = pair(list, i, j);
    let still = |x: &Body| x.mode == Mode::Stand && x.vel == [0; 3];
    let (d, dz) = apart(a, b);
    if !still(a) || !still(b) || d > HUG_REACH || dz > LEVEL { return Some(Outcome::Refused) }
    if d > 0 {
        a.facing = walk::toward([a.pos[0], a.pos[1]], [b.pos[0], b.pos[1]], 1000).0;
        b.facing = walk::toward([b.pos[0], b.pos[1]], [a.pos[0], a.pos[1]], 1000).0;
    }
    let anchor = [(a.pos[0] + b.pos[0]) / 2, (a.pos[1] + b.pos[1]) / 2, (a.pos[2] + chest(a) + b.pos[2] + chest(b)) / 2];
    a.mode = Mode::Joint(joint(b.id, tick, Role::Hug, anchor, Stage::Hold));
    b.mode = Mode::Joint(joint(a.id, tick, Role::Hug, anchor, Stage::Hold));
    None
}

/// `id` picks `partner` up (both on the ground and still; the partner may
/// be lying). The carrier gets `Took { mass }` when the lift is done.
pub fn carry(list: &mut [Body], id: u64, partner: u64, tick: u64) -> Option<Outcome> {
    let (Some(i), Some(j)) = (index(list, id), index(list, partner)) else { return Some(Outcome::Refused) };
    if i == j { return Some(Outcome::Refused) }
    let (a, b) = pair(list, i, j);
    let (d, dz) = apart(a, b);
    let ok_b = matches!(b.mode, Mode::Stand | Mode::Lie { .. }) && b.vel == [0; 3];
    if a.mode != Mode::Stand || a.vel != [0; 3] || !ok_b || d > CARRY_REACH || dz > LEVEL
        || b.mass() as i128 * 1000 > a.mass() as i128 * CARRY_MAX_PERMILLE as i128 { return Some(Outcome::Refused) }
    // The carried body comes over to the carrier's shoulder (horizontal
    // moves of a still body cost nothing in these books) and to its level.
    b.pos[0] = a.pos[0];
    b.pos[1] = a.pos[1];
    let dz = a.pos[2] - b.pos[2];
    if dz != 0 { raise(a, b, dz) }
    b.feet = [None, None];
    b.facing = a.facing;
    let anchor = [a.pos[0], a.pos[1], a.pos[2] + shoulder(a)];
    a.mode = Mode::Joint(joint(b.id, tick, Role::Carrier, anchor, Stage::Lift));
    b.mode = Mode::Joint(joint(a.id, tick, Role::Carried, anchor, Stage::Lift));
    None
}

/// An act asked of a body already in a joint act. A carrier holding its
/// load can walk (`WalkTo`, at most [`CARRY_SPEED`]) or set it down
/// (`Stand`); everything else is refused until the act ends.
pub fn act(list: &mut [Body], id: u64, act: &crate::Act) -> Option<Outcome> {
    let Some(i) = index(list, id) else { return Some(Outcome::Refused) };
    let Mode::Joint(mut j) = list[i].mode.clone() else { return Some(Outcome::Refused) };
    if j.role != Role::Carrier || j.stage != Stage::Hold { return Some(Outcome::Refused) }
    match *act {
        crate::Act::WalkTo { goal, speed } => { j.goal = Some(goal); j.speed = speed.clamp(1, CARRY_SPEED); list[i].mode = Mode::Joint(j); None }
        crate::Act::Stand => {
            let Some(k) = index(list, j.partner) else { return Some(Outcome::Refused) };
            let (a, b) = pair(list, i, k);
            move_both(a, b, [0; 3]);
            j.goal = None;
            j.stage = Stage::Lower;
            j.t = 0;
            a.mode = Mode::Joint(j);
            None
        }
        _ => Some(Outcome::Refused),
    }
}

/// Carrier `a` raises carried `b` by `dz` µm (or lowers it, dz < 0). The
/// work against gravity is booked on `b` and paid by `a` (module docs);
/// nothing else.
fn raise(a: &mut Body, b: &mut Body, dz: i64) {
    let w = potential(b.mass(), dz);
    b.gravity_work -= w;
    b.pos[2] += dz;
    if w > 0 { a.store -= w; a.given += w; b.taken += w } else { b.given -= w; a.taken -= w; a.heat -= w }
}

/// Set both bodies' velocity to `v`: the carrier's own change through its
/// muscles; the carried body's gain paid by the carrier, its loss to its
/// own heat.
fn move_both(a: &mut Body, b: &mut Body, v: [i64; 3]) {
    a.set_velocity_muscle(v);
    let d = kinetic(b.mass(), v) - kinetic(b.mass(), b.vel);
    if d > 0 { a.store -= d; a.given += d; b.taken += d } else { b.heat -= d }
    b.vel = v;
}

/// The extra weight a body bears for others, µN (the bodies it carries).
pub fn borne(list: &[Body], b: &Body) -> i64 {
    match &b.mode {
        Mode::Joint(j) if j.role == Role::Carrier => list.iter().find(|o| o.id == j.partner).map_or(0, |o| o.weight_un()),
        _ => 0,
    }
}

/// Whether a body is being carried (its weight is on its carrier's feet).
pub fn carried(b: &Body) -> bool { matches!(&b.mode, Mode::Joint(j) if j.role == Role::Carried) }

/// One tick of every joint act, in body-id order (each pair is driven by
/// its hugger or carrier). Returns outcomes as (body id, outcome).
pub fn step_all(list: &mut [Body], w: &World) -> Vec<(u64, Outcome)> {
    let mut out = Vec::new();
    for i in 0..list.len() {
        let Mode::Joint(j) = list[i].mode.clone() else { continue };
        match j.role {
            Role::Hug => {
                let b = &mut list[i];
                if b.store >= HUG_Q { b.burn(HUG_Q) }
                let mut j = j;
                j.t += 1;
                if j.t >= HUG_TICKS { b.mode = Mode::Stand; out.push((b.id, Outcome::Hugged)) } else { b.mode = Mode::Joint(j) }
            }
            Role::Carrier => {
                let Some(k) = index(list, j.partner) else { list[i].mode = Mode::Stand; continue };
                let (a, b) = pair(list, i, k);
                carrier_step(a, b, j, w, &mut out);
            }
            Role::Carried => {
                // Driven by its carrier; if that carrier has let go (gone,
                // or no longer carrying it), it stands where it is.
                let held = index(list, j.partner).is_some_and(|k| matches!(&list[k].mode, Mode::Joint(c) if c.role == Role::Carrier && c.partner == list[i].id));
                if !held { let b = &mut list[i]; b.mode = Mode::Stand; walk::stand_feet(b, w) }
            }
        }
    }
    out
}

fn carrier_step(a: &mut Body, b: &mut Body, mut j: Joint, w: &World, out: &mut Vec<(u64, Outcome)>) {
    let step = CARRY_RISE / LIFT_TICKS;
    match j.stage {
        Stage::Lift => {
            raise(a, b, step);
            // Muscles at 25 %: three times the lift's work again as heat.
            a.burn(3 * potential(b.mass(), step));
            j.rise += step;
            j.t += 1;
            if j.rise >= CARRY_RISE { j.stage = Stage::Hold; j.t = 0; out.push((a.id, Outcome::Lifted { mass: b.mass() })) }
        }
        Stage::Lower => {
            let dz = step.min(j.rise);
            raise(a, b, -dz);
            // Lowering under control costs |ΔPE| ÷ 1.2 (R9, Minetti).
            a.burn(potential(b.mass(), dz) * 5 / 6);
            j.rise -= dz;
            j.t += 1;
            if j.rise == 0 {
                set_down(a, b, w);
                a.mode = Mode::Stand;
                out.push((b.id, Outcome::Up));
                return;
            }
        }
        Stage::Hold => {
            if let Some(goal) = j.goal {
                if let Some(o) = carry_walk(a, b, &mut j, w, goal) { out.push((a.id, o)) }
            }
        }
    }
    j.anchor = [a.pos[0], a.pos[1], a.pos[2] + shoulder(a)];
    if let Mode::Joint(c) = &mut b.mode { c.anchor = j.anchor; c.stage = j.stage; c.rise = j.rise; c.t = j.t }
    a.mode = Mode::Joint(j);
}

/// Put the carried body on its feet just in front of the carrier if there
/// is level standing room there, else where the carrier stands.
fn set_down(a: &Body, b: &mut Body, w: &World) {
    let ahead = [a.pos[0] + a.facing[0] * 400, a.pos[1] + a.facing[1] * 400];
    let col = [ahead[0].div_euclid(CELL), ahead[1].div_euclid(CELL)];
    let z = a.feet_cell()[2] - 1;
    if ground::support(w, col[0], col[1], z, 0, 0) == Some(z) && ground::clear(w, col[0], col[1], z, b.build.height) {
        b.pos[0] = ahead[0];
        b.pos[1] = ahead[1];
    } else {
        b.pos[0] = a.pos[0];
        b.pos[1] = a.pos[1];
    }
    b.facing = [-a.facing[0], -a.facing[1]];
    b.mode = Mode::Stand;
    walk::stand_feet(b, w);
}

/// One tick of walking with a body on the shoulders: walk.rs's step, for
/// two. Never walks off an edge (a carrier stops: `Blocked`).
fn carry_walk(a: &mut Body, b: &mut Body, j: &mut Joint, w: &World, goal: [i64; 2]) -> Option<Outcome> {
    let here = [a.pos[0], a.pos[1]];
    let (dir, dist) = walk::toward(here, goal, 1000);
    let speed = j.speed;
    let stop = |a: &mut Body, b: &mut Body, j: &mut Joint| { move_both(a, b, [0; 3]); walk::stand_feet(a, w); j.goal = None };
    if dist <= speed.max(1) {
        let support = ground::support(w, goal[0].div_euclid(CELL), goal[1].div_euclid(CELL), a.feet_cell()[2] - 1, a.build.step_up, a.build.step_down);
        if let Some(z) = support {
            let dz = ground::top_um(z) - a.pos[2];
            a.pos[0] = goal[0];
            a.pos[1] = goal[1];
            b.pos[0] = goal[0];
            b.pos[1] = goal[1];
            if dz != 0 { a.lift(dz); raise(a, b, dz) }
        }
        stop(a, b, j);
        return Some(Outcome::Arrived);
    }
    if dir != [0, 0] { a.facing = dir; b.facing = dir }
    let v = [dir[0] * speed / 1000, dir[1] * speed / 1000];
    let next = [here[0] + v[0], here[1] + v[1]];
    let col = [next[0].div_euclid(CELL), next[1].div_euclid(CELL)];
    let feet_z = a.feet_cell()[2];
    match ground::support(w, col[0], col[1], feet_z - 1, a.build.step_up, a.build.step_down) {
        Some(z) if ground::clear(w, col[0], col[1], z, a.build.height + CARRY_HEADROOM) => {
            move_both(a, b, [v[0], v[1], 0]);
            let dz = ground::top_um(z) - a.pos[2];
            let d = isqrt(v[0] as i128 * v[0] as i128 + v[1] as i128 * v[1] as i128) as i64;
            let grade = if d > 0 { (dz as i128 * 1000 / d as i128) as i64 } else { 0 };
            // Net cost of walking (Minetti) for the carrier's own mass,
            // times the LCDA load factor for the load ÷ body mass.
            let (wa, wb) = (a.mass(), b.mass());
            let lf = load_factor_q12((wb as i128 * 1000 / wa as i128) as i64);
            let met = (walk::minetti_walk(grade).max(0) as i128) * wa as i128 * d as i128 * 5 * lf as i128 / 4096;
            let up = potential(wa + wb, dz);
            let met = met.max(up);
            a.pos[0] = next[0];
            a.pos[1] = next[1];
            b.pos[0] = next[0];
            b.pos[1] = next[1];
            a.lift(dz);
            raise(a, b, dz);
            a.burn((met - up.max(0)).max(0));
            // Gait: as walk.rs, a stride a tenth shorter under load
            // (prior-art §9).
            let half = walk::stride(speed, a.build.leg) * 9 / 20;
            a.phase += d;
            if a.phase >= half || a.feet.iter().any(|f| f.is_none()) {
                a.phase %= half.max(1);
                let side = [-a.facing[1], a.facing[0]];
                let s = if a.swing == 0 { 1 } else { -1 };
                let at = [next[0] + dir[0] * half / 2000 + side[0] * s * 100, next[1] + dir[1] * half / 2000 + side[1] * s * 100];
                let c = [at[0].div_euclid(CELL), at[1].div_euclid(CELL)];
                let fz = ground::support(w, c[0], c[1], z, 2, 2).unwrap_or(z);
                a.feet[a.swing] = Some(Plant { cell: [c[0], c[1], fz], at: [at[0], at[1], ground::top_um(fz)] });
                a.swing ^= 1;
            }
            None
        }
        _ => { stop(a, b, j); Some(Outcome::Blocked) }
    }
}
