//! Stand-in animation: poses for people and animals from a tiny state, so
//! the renderer and the browser sandbox can draw moving bodies before (and
//! beside) the real body simulation (WO24 bodies, WO26 wildlife).
//!
//! The core is [`pose_on`]: a body's joints from its plan, where it is,
//! which way it heads, its size, what it's doing ([`Hint`]) and how far
//! through its cycle it is (`phase`). The renderer uses it through [`pose`]
//! for figures sent without joints (far animals). The time-driven helpers
//! ([`walker`], [`quadruped`], [`bird_flying`], …) move a body along a path
//! at its gait's speed and advance its phase to match, so a sequence of
//! frames shows feet that plant and stay planted. [`along_on`] does the
//! same along a curving path ([`circle`], [`figure_eight`]), and
//! [`changing`] eases a body from one gait or stance into the next, given
//! what it did before and how long ago it changed.
//!
//! Everything is a pure function of its arguments: no state, no stepping.
//! Nothing here is simulation; it only has to look plausible.
//!
//! How the gaits are made (after Rosen, "An Indie Approach to Procedural
//! Animation", GDC 2014, and the usual gait-cycle tables):
//! - Each foot runs the same cycle with its own **phase offset**: a
//!   person's feet half a cycle apart; a walking deer's in the lateral
//!   sequence (hind, fore, other hind, other fore), a trotting one's in
//!   diagonal pairs, a fleeing one's bounding with both hinds then both
//!   fores.
//! - A cycle is a **stance** (foot planted) and a **swing**. A gait has a
//!   stride: the body moves one stride a cycle. In stance the foot sits at
//!   its footprint, `stride × (time to mid-stance)` ahead of the body, so as
//!   the body moves at the gait's speed the foot stays put in the world: no
//!   sliding, as long as the body moves at [`gait`]'s speed.
//! - In swing the foot travels from where it lifted to its next footprint
//!   on an eased arc that peaks early.
//! - Knees from **two-bone analytic IK** (law of cosines) toward a pole: a
//!   person's knees forward; a deer's elbows back and stifles forward, with
//!   the cannon bone set first (upright in stance, trailing in swing). A
//!   person's heel lifts late in stance, rolling over the toe, so the leg
//!   never over-reaches.
//! - The pelvis bobs twice a cycle, sways over the standing leg and turns
//!   with the swinging one; the shoulders turn against it and the arms
//!   swing against the legs.
//!
//! Units: world cells (10 cm), seconds, z up. A heading is an angle in the
//! xy plane, radians from +x toward +y. `at` is the ground under the body's
//! middle, except for a flying bird and a fish, where it is the body's
//! middle itself.

use crate::{biped, bird, fish, quadruped, Figure, Hint, Plan, Shape};
use std::f32::consts::{PI, TAU};

type V3 = [f32; 3];

fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn mul(a: V3, k: f32) -> V3 { [a[0] * k, a[1] * k, a[2] * k] }
fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn len(a: V3) -> f32 { dot(a, a).sqrt() }
fn norm(a: V3) -> V3 { mul(a, 1.0 / len(a).max(1e-6)) }
fn mix(a: V3, b: V3, t: f32) -> V3 { add(a, mul(sub(b, a), t)) }
fn ease(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

/// A heading as forward and left vectors.
#[derive(Copy, Clone)]
struct Frame { fwd: V3, side: V3 }
fn frame(heading: f32) -> Frame {
    let (s, c) = heading.sin_cos();
    Frame { fwd: [c, s, 0.0], side: [-s, c, 0.0] }
}
impl Frame {
    /// `p` + `f`·forward + `s`·left + `u`·up.
    fn at(&self, p: V3, f: f32, s: f32, u: f32) -> V3 { add(p, add(add(mul(self.fwd, f), mul(self.side, s)), [0.0, 0.0, u])) }
    fn heading(&self) -> f32 { self.fwd[1].atan2(self.fwd[0]) }
    fn turned(&self, yaw: f32) -> Frame { frame(self.heading() + yaw) }
}

/// Two-bone IK: the middle joint of a chain `root` → `end` with bones `l1`,
/// `l2`, bending toward `pole` (a direction). Returns (middle, end), the
/// end pulled in if it's out of reach.
fn two_bone(root: V3, end: V3, l1: f32, l2: f32, pole: V3) -> (V3, V3) {
    let to = sub(end, root);
    // min/max, not clamp: a NaN bound (an infinite bone) mustn't panic.
    let d = len(to).min((l1 + l2) * 0.999).max((l1 - l2).abs() + 1e-3);
    let dir = if len(to) < 1e-5 { [0.0, 0.0, -1.0] } else { norm(to) };
    let end = add(root, mul(dir, d));
    let cos_a = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)).clamp(-1.0, 1.0);
    let sin_a = (1.0 - cos_a * cos_a).sqrt();
    let mut p = sub(pole, mul(dir, dot(pole, dir)));
    if len(p) < 1e-4 { p = [0.0, 0.0, 1.0] }
    let p = norm(p);
    (add(root, add(mul(dir, l1 * cos_a), mul(p, l1 * sin_a))), end)
}

/// The ground's height (z of its top, cells) under a point.
pub type Ground<'a> = &'a dyn Fn(f32, f32) -> f32;

/// Colours for a [`Figure`], by [`crate::Part`]: skin, cloth, hair, fur,
/// feather, scale, horn (sRGB).
pub type Colours = [[u8; 3]; 7];

/// A person's colours, varied by `seed`: skin from a range of tones,
/// clothes in plain dyes, hair dark to fair or grey; horn (shoes) dark.
pub fn person_colours(seed: u64) -> Colours {
    let h = |k: u64| { let mut s = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(k.wrapping_mul(0xbf58_476d_1ce4_e5b9)); s ^= s >> 31; s = s.wrapping_mul(0x94d0_49bb_1331_11eb); (s ^ (s >> 29)) as usize };
    const SKIN: [[u8; 3]; 5] = [[0xf1, 0xc2, 0x9b], [0xd9, 0xa0, 0x76], [0xb0, 0x78, 0x52], [0x8a, 0x58, 0x3a], [0x5e, 0x3b, 0x26]];
    const CLOTH: [[u8; 3]; 7] = [[0x8a, 0x5e, 0x36], [0x3f, 0x5f, 0x8a], [0x9a, 0x34, 0x2c], [0x56, 0x78, 0x3c], [0xc8, 0xb8, 0x8e], [0x6a, 0x54, 0x80], [0xb0, 0x7a, 0x2a]];
    const HAIR: [[u8; 3]; 5] = [[0x1e, 0x16, 0x12], [0x3a, 0x26, 0x18], [0x6a, 0x44, 0x24], [0xc0, 0x98, 0x58], [0x9a, 0x94, 0x8e]];
    [SKIN[h(1) % 5], CLOTH[h(2) % 7], HAIR[h(3) % 5], [0; 3], [0; 3], [0; 3], [0x2a, 0x22, 0x1c]]
}

/// A red deer's colours (fur a greyish brown, warmer than winter grey but
/// well clear of a fox's orange; horn for the hooves).
pub const DEER: Colours = [[0; 3], [0; 3], [0; 3], [0x7c, 0x60, 0x48], [0; 3], [0; 3], [0x2a, 0x22, 0x1e]];
/// A red deer's markings: the pale buff rump patch and a dark muzzle.
pub const DEER_MARKS: [(crate::Mark, [u8; 3]); 2] = [(crate::Mark::Rump, [0xd8, 0xcc, 0xb0]), (crate::Mark::Face, [0x3a, 0x30, 0x2a])];
/// A red deer's proportions: a long neck, a short tail, large ears.
pub const DEER_SHAPE: Shape = Shape { legs: 100, neck: 110, tail: 35, ears: 110, antlers: 0, girth: 95, bushy_tail: false };

/// How much a body sits crouched like a hare or rabbit, 0 … 1, from its
/// [`Shape`]: long ears (over about twice the usual) go with long hind
/// legs folded under a hunched body and a short scut. Standing, grazing
/// or resting, such a body sits on its long hind feet rather than
/// standing square on four legs.
pub fn crouch(shape: &Shape) -> f32 {
    if shape.bushy_tail { return 0.0 }
    ((shape.ears as f32 - 180.0) / 40.0).clamp(0.0, 1.0)
}
/// A crow's (feather near black, horn for beak and feet).
pub const CROW: Colours = [[0; 3], [0; 3], [0; 3], [0; 3], [0x2a, 0x28, 0x32], [0; 3], [0x1a, 0x18, 0x16]];
/// A gull's (feather pale grey, beak and feet yellow).
pub const GULL: Colours = [[0; 3], [0; 3], [0; 3], [0; 3], [0xd8, 0xdc, 0xe0], [0; 3], [0xe0, 0xb0, 0x30]];
/// A trout's (scale olive-brown).
pub const TROUT: Colours = [[0; 3], [0; 3], [0; 3], [0; 3], [0; 3], [0x6a, 0x6a, 0x44], [0; 3]];

/// A gait's speed (cells/s) and cycle (seconds) for a body of this plan and
/// size doing `hint`. Moving at this speed while advancing the phase one
/// cycle per period keeps planted feet still. Hints that don't travel have
/// speed 0; their period paces idle motion (breathing, grazing, looking
/// about), or a wingbeat or tail beat.
pub fn gait(plan: Plan, size: f32, hint: Hint) -> (f32, f32) {
    gait_shaped(plan, size, hint, &Shape::default())
}

/// [`gait`] for a body of this [`Shape`]: longer legs take longer strides.
pub fn gait_shaped(plan: Plan, size: f32, hint: Hint, shape: &Shape) -> (f32, f32) {
    let g = gait_params(plan, size, hint, shape);
    (g.speed, g.period)
}

/// The gait phase (0 … 255) of a body drawn `t` (0 … 1) of the way from
/// `prev` to `next` (the same body at two ticks). A simulation's own phase
/// may be coarse (it can wrap several cycles between ticks), so the cycle
/// is counted from the distance moved: one cycle per stride, starting from
/// `prev`'s phase. A body that doesn't travel in its gait runs its idle
/// cycle forward from `prev`'s phase toward `next`'s.
pub fn gait_phase(prev: &Figure, next: &Figure, t: f32) -> u8 {
    let p0 = prev.phase as f32 / 256.0;
    let (speed, period) = gait_shaped(next.plan, next.size.max(0.1), next.hint, &next.shape);
    let stride = speed * period;
    let cycles = if stride > 0.0 {
        let d = ((next.at[0] - prev.at[0]).powi(2) + (next.at[1] - prev.at[1]).powi(2)).sqrt();
        d / stride
    } else {
        // Forward to next's phase (wrapping), never backward.
        (next.phase as f32 / 256.0 - p0).rem_euclid(1.0)
    };
    ((p0 + cycles * t.clamp(0.0, 1.0)).fract() * 256.0) as u8 
}

/// The same body `t` (0 … 1) of the way from `prev` to `next`: positions
/// blended ([`Figure::lerp`]) and the gait phase from the distance moved
/// ([`gait_phase`]), so a body sent without joints walks smoothly between
/// ticks.
pub fn between(prev: &Figure, next: &Figure, t: f32) -> Figure {
    let mut f = prev.lerp(next, t);
    if f.id == next.id && f.plan == next.plan {
        f.phase = gait_phase(prev, next, t);
        f.hint = if t < 0.5 { prev.hint } else { next.hint };
    }
    f
}

/// One foot of a gait.
struct Foot {
    /// Phase offset in cycles (0 … 1).
    off: f32,
    /// Where it hangs from, along the body from `at` (cells, forward +).
    along: f32,
    /// Sideways from the path (cells, left +).
    side: f32,
}

#[derive(Copy, Clone)]
struct Gait {
    speed: f32,
    period: f32,
    /// Share of the cycle a foot is planted.
    duty: f32,
    /// Foot lift at mid-swing (cells).
    lift: f32,
    /// How far ahead of its hanging point a foot is at mid-stance (cells).
    lead: f32,
}
impl Gait {
    fn stride(&self) -> f32 { self.speed * self.period }
    fn idle(period: f32) -> Gait { Gait { speed: 0.0, period, duty: 1.0, lift: 0.0, lead: 0.0 } }
}

fn gait_params(plan: Plan, s: f32, hint: Hint, shape: &Shape) -> Gait {
    // Longer legs: longer strides at the same rhythm, higher steps.
    let kl = shape.legs.max(20) as f32 / 100.0;
    let mut g = gait_base(plan, s, hint);
    g.speed *= kl;
    g.lift *= kl;
    g.lead *= kl;
    g
}

fn gait_base(plan: Plan, s: f32, hint: Hint) -> Gait {
    match (plan, hint) {
        // Creeping: a third of a body length a stride, most feet down (by eye).
        (Plan::Quadruped, Hint::Stalk) => Gait { speed: 0.28 * s, period: 1.25, duty: 0.78, lift: 0.05 * s, lead: 0.02 * s },
        (_, Hint::Stalk) => gait_base(plan, s, Hint::Walk),
        // A person: walking ~1.4 m/s at ~0.94 strides/s for 1.7 m.
        (Plan::Biped, Hint::Walk) => Gait { speed: 0.82 * s, period: 0.88 * s / (0.82 * s), duty: 0.62, lift: 0.03 * s, lead: -0.09 * s },
        // Running ~3.4 m/s, ~1.35 strides/s, with a flight phase.
        (Plan::Biped, Hint::Run | Hint::Flee | Hint::Hop) => Gait { speed: 2.0 * s, period: 1.5 * s / (2.0 * s), duty: 0.36, lift: 0.13 * s, lead: -0.06 * s },
        // Squaring up: a slow swell; a threat's menacing pump; a shove or
        // swing a little faster than once a second.
        (Plan::Biped, Hint::Display) => Gait::idle(3.0),
        (Plan::Biped, Hint::Threat) => Gait::idle(1.6),
        (Plan::Biped, Hint::Strike) => Gait::idle(0.9),
        (Plan::Biped, _) => Gait::idle(4.0),
        // A deer: walking ~1 m/s, a body length a stride.
        (Plan::Quadruped, Hint::Walk) => Gait { speed: 0.7 * s, period: 1.0, duty: 0.66, lift: 0.07 * s, lead: 0.02 * s },
        // Trotting ~3 m/s at ~1.8 strides/s.
        (Plan::Quadruped, Hint::Run) => Gait { speed: 2.0 * s, period: 0.56, duty: 0.42, lift: 0.1 * s, lead: 0.02 * s },
        // Bounding away ~4.5 m/s.
        (Plan::Quadruped, Hint::Flee) => Gait { speed: 3.0 * s, period: 0.55, duty: 0.24, lift: 0.14 * s, lead: 0.0 },
        // Hopping (a hare's half-bound): hinds together, then fores.
        (Plan::Quadruped, Hint::Hop) => Gait { speed: 1.6 * s, period: 0.5, duty: 0.3, lift: 0.12 * s, lead: 0.0 },
        // Paddling: legs cycle under the body, nothing planted.
        (Plan::Quadruped, Hint::Swim) => Gait { speed: 0.5 * s, period: 0.8, duty: 0.0, lift: 0.0, lead: 0.0 },
        (Plan::Quadruped, _) => Gait::idle(6.0),
        // A crow: ~4 wingbeats a second at ~4 m/s; gliding a little slower.
        (Plan::Bird, Hint::Fly | Hint::Flee) => Gait { speed: 10.0 * s, period: 0.25, duty: 1.0, lift: 0.0, lead: 0.0 },
        (Plan::Bird, Hint::Glide | Hint::Bound) => Gait { speed: 8.0 * s, period: 2.0, duty: 1.0, lift: 0.0, lead: 0.0 },
        // Walking on the ground, a short step each half second.
        (Plan::Bird, Hint::Walk | Hint::Run) => Gait { speed: 0.6 * s, period: 0.5, duty: 0.6, lift: 0.08 * s, lead: 0.0 },
        // Hopping, both feet together, a hop every ~0.35 s.
        (Plan::Bird, Hint::Hop) => Gait { speed: 1.2 * s, period: 0.35, duty: 0.45, lift: 0.25 * s, lead: 0.0 },
        (Plan::Bird, Hint::Swim) => Gait { speed: 0.5 * s, period: 0.6, duty: 0.0, lift: 0.0, lead: 0.0 },
        (Plan::Bird, _) => Gait::idle(3.0),
        // A fish: a tail beat every ~0.4 s at about a body length a second.
        (Plan::Fish, Hint::Swim | Hint::Fly | Hint::Walk | Hint::Run | Hint::Flee | Hint::Hop) => Gait { speed: if hint == Hint::Flee { 3.0 * s } else { 1.0 * s }, period: if hint == Hint::Flee { 0.2 } else { 0.4 }, duty: 1.0, lift: 0.0, lead: 0.0 },
        (Plan::Fish, _) => Gait::idle(1.2),
    }
}

/// A foot's position at gait phase `phase` (cycles), the body's `at` being
/// where it is at that phase: planted at its footprint in stance, on an
/// eased arc in swing. `stance(foot, phase)` adjusts a planted foot (a
/// heel roll) given the phase it's asked at. Returns (position, swing share
/// 0 … 1, or 0 in stance).
fn foot_at(phase: f32, g: &Gait, f: &Foot, at: V3, fr: &Frame, ground: Ground, height: f32, stance: &dyn Fn(V3, f32) -> V3) -> (V3, f32) {
    let u = phase + f.off;
    let k = u.floor();
    let p = u - k;
    let stride = g.stride();
    // Footprint k: where the foot hangs at its mid-stance, plus the lead.
    let print = |k: f32| {
        let mid = k - f.off + g.duty * 0.5;
        let q = fr.at(at, stride * (mid - phase) + f.along + g.lead, f.side, 0.0);
        [q[0], q[1], ground(q[0], q[1]) + height]
    };
    let here = print(k);
    if p < g.duty { return (stance(here, phase), 0.0) }
    let q = (p - g.duty) / (1.0 - g.duty);
    let from = stance(here, k - f.off + g.duty);
    let to = print(k + 1.0);
    let mut pos = mix(from, to, ease(q));
    pos[2] += g.lift * (PI * q).sin() * (1.0 - 0.35 * q);
    (pos, q)
}

/// The joints of a body of `plan` at `at`, heading `heading`, `size` cells,
/// doing `hint`, `phase` cycles into its gait or idle cycle (any real; only
/// its fraction matters), over `ground`.
pub fn pose_on(plan: Plan, at: V3, heading: f32, size: f32, hint: Hint, phase: f32, ground: Ground) -> Vec<V3> {
    pose_shaped(plan, at, heading, size, hint, phase, &Shape::default(), ground)
}

/// [`pose_on`] for a body of this [`Shape`] (legs, neck and tail lengths;
/// ears, antlers, girth and a bushy tail are the renderer's to draw).
pub fn pose_shaped(plan: Plan, at: V3, heading: f32, size: f32, hint: Hint, phase: f32, shape: &Shape, ground: Ground) -> Vec<V3> {
    pose_any(plan, at, heading, size, hint, phase, shape, None, ground)
}

/// A four-legged body's real measurements, in cells (10 cm), standing, for
/// [`pose_built`] (WO30). The species values belong to the producer (e.g.
/// WO26's wildlife), not here: this is matter, not kinds.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct QuadBuild {
    /// Height of the spine's joint over the ground at the shoulders (the
    /// withers stand a body radius higher).
    pub shoulder_z: f32,
    /// Height of the spine's joint over the ground at the hips.
    pub hip_z: f32,
    /// Half the distance between the hip and shoulder joints.
    pub half: f32,
    /// Fore leg bones, top to foot: upper arm, forearm, cannon.
    pub fore: [f32; 3],
    /// Hind leg bones, top to foot: thigh, shank, cannon.
    pub hind: [f32; 3],
    /// How far below the spine each leg hangs from.
    pub top_drop: f32,
    /// How far beside the spine each leg hangs from.
    pub top_side: f32,
    /// The neck's scale (the stand-in's length × neck share).
    pub neck: f32,
    /// The head's length to the nose.
    pub head: f32,
    /// How far the neck and head reach forward, as a share of the
    /// stand-in's carriage (1: the same).
    pub neck_fwd: f32,
    /// How far the neck and head reach up, as a share of the stand-in's
    /// carriage (1: the same).
    pub neck_up: f32,
    /// The tail's length (0: none to speak of).
    pub tail: f32,
    /// The spine's height lying down.
    pub lie_z: f32,
}

impl QuadBuild {
    /// The longest a measurement can be, cells (1 km): far past any body,
    /// and small enough that posing it can't overflow.
    pub const MOST: f32 = 1.0e4;

    /// Whether every measurement can be posed: none over [`QuadBuild::MOST`]
    /// (nor a NaN), the heights,
    /// body, leg bones, neck, head and carriage above 0, the leg offsets
    /// and tail 0 or more. [`pose_built`] poses a build that isn't as the
    /// stand-in does.
    pub fn is_valid(&self) -> bool {
        let pos = [self.shoulder_z, self.hip_z, self.half, self.neck, self.head, self.neck_fwd, self.neck_up, self.lie_z];
        let pos = pos.iter().chain(self.fore.iter()).chain(self.hind.iter());
        let any = [self.top_drop, self.top_side, self.tail];
        // (A NaN or an infinity is in neither range.)
        pos.into_iter().all(|v| *v > 0.0 && *v <= Self::MOST) && any.iter().all(|v| (0.0..=Self::MOST).contains(v))
    }

    /// Every length × `k` (a young animal).
    pub fn scaled(self, k: f32) -> QuadBuild {
        QuadBuild {
            shoulder_z: self.shoulder_z * k, hip_z: self.hip_z * k, half: self.half * k,
            fore: self.fore.map(|v| v * k), hind: self.hind.map(|v| v * k),
            top_drop: self.top_drop * k, top_side: self.top_side * k,
            neck: self.neck * k, head: self.head * k, tail: self.tail * k, lie_z: self.lie_z * k,
            ..self
        }
    }
}

/// [`pose_shaped`] with a four-legged body's real measurements (WO30): the
/// same gaits and stances, on the body `build` describes. Other plans pose
/// as [`pose_shaped`] does. A hare's or rabbit's sitting crouch is laid out
/// by the body's length, not the build (a hare's own shape: hunched).
///
/// The build's lengths are taken as measured: `shape.legs` does not stretch
/// them. `size` still sets the gait's stride, bob and hoof, so pass the
/// same body length the build was measured for (scale both together with
/// [`QuadBuild::scaled`] for a young animal). A build that isn't
/// [`QuadBuild::is_valid`] (a NaN, a zero or negative length) is ignored:
/// the body poses as [`pose_shaped`] does.
#[allow(clippy::too_many_arguments)]
pub fn pose_built(plan: Plan, at: V3, heading: f32, size: f32, hint: Hint, phase: f32, shape: &Shape, build: &QuadBuild, ground: Ground) -> Vec<V3> {
    pose_any(plan, at, heading, size, hint, phase, shape, Some(build).filter(|b| b.is_valid()), ground)
}

#[allow(clippy::too_many_arguments)]
fn pose_any(plan: Plan, at: V3, heading: f32, size: f32, hint: Hint, phase: f32, shape: &Shape, build: Option<&QuadBuild>, ground: Ground) -> Vec<V3> {
    match plan {
        Plan::Biped => biped_pose(at, heading, size, hint, phase, shape, ground),
        Plan::Quadruped => quad_pose(at, heading, size, hint, phase, shape, build, ground),
        Plan::Bird => bird_pose(at, heading, size, hint, phase, shape, ground),
        Plan::Fish => fish_pose(at, heading, size, hint, phase),
    }
}

/// A figure's joints from its `plan`, `at`, `facing`, `size`, `hint` and
/// `phase`, on flat ground at `at[2]`: what the renderer draws for a figure
/// sent without joints.
pub fn pose(f: &Figure) -> Vec<[f32; 3]> {
    let z = f.at[2];
    let heading = if f.facing == [0.0, 0.0] { 0.0 } else { f.facing[1].atan2(f.facing[0]) };
    pose_shaped(f.plan, f.at, heading, f.size.max(0.1), f.hint, f.phase as f32 / 256.0, &f.shape, &move |_, _| z)
}

// ---------------------------------------------------------------------------
// People.

fn biped_pose(at: V3, heading: f32, h: f32, hint: Hint, phase: f32, shape: &Shape, ground: Ground) -> Vec<V3> {
    // (No pose between: on its feet, then down.)
    let hint = if hint == Hint::Settle { if phase < 0.5 { Hint::Stand } else { Hint::Rest } } else { hint };
    let fr = frame(heading);
    let hint = match hint { Hint::Eat => Hint::Graze, Hint::Fly | Hint::Glide | Hint::Bound => Hint::Stand, Hint::Stalk => Hint::Walk, h => h };
    let g = gait_params(Plan::Biped, h, hint, &Shape { legs: 100, ..*shape });
    let (thigh, shin, ankle) = (0.245 * h, 0.245 * h, 0.035 * h);
    let leg = thigh + shin;
    let mut j = vec![[0.0f32; 3]; biped::COUNT];
    if g.speed == 0.0 {
        return match hint {
            Hint::Rest => biped_sit(at, &fr, h, phase, ground),
            Hint::Sleep => biped_lie(at, &fr, h, phase, ground),
            Hint::Swim => biped_swim(at, &fr, h, phase),
            Hint::Graze => biped_stoop(at, &fr, h, phase, ground),
            Hint::Display | Hint::Threat | Hint::Strike => biped_contest(at, &fr, h, hint, phase, ground),
            _ => biped_stand(at, &fr, h, hint, phase, ground),
        };
    }
    let run = hint != Hint::Walk;
    let foot_len = 0.11 * h;
    let stride = g.stride();
    let feet = [Foot { off: 0.0, along: 0.0, side: 0.055 * h }, Foot { off: 0.5, along: 0.0, side: -0.055 * h }];
    let (bob_amp, bob_at, base) = if run { (0.025 * h, g.duty * 0.5, 0.9) } else { (0.015 * h, 0.06, 0.93) };
    // The pelvis at gait phase `ph` (the body one stride further per cycle):
    // lowest just after each heel strike walking, mid-stance running.
    let pelvis_at = |ph: f32| {
        let root = fr.at(at, stride * (ph - phase), 0.0, 0.0);
        let bob = -bob_amp * (TAU * 2.0 * (ph - bob_at)).cos();
        let sway = 0.012 * h * (TAU * (ph - 0.25)).sin();
        let p = fr.at(root, 0.0, sway, 0.0);
        [p[0], p[1], ground(root[0], root[1]) + ankle + base * leg + bob]
    };
    let hips_at = |ph: f32| fr.turned(0.07 * (TAU * ph).cos());
    let hip = |side: f32, ph: f32| hips_at(ph).at(pelvis_at(ph), 0.0, side * 0.06 * h, 0.0);
    // A planted foot rolls over its toe once the leg can't reach the heel.
    let roll = |side: f32| move |ankle_at: V3, ph: f32| -> V3 {
        let hp = hip(side, ph);
        let reach = leg * 0.985;
        if len(sub(ankle_at, hp)) <= reach { return ankle_at }
        let toe = fr.at(ankle_at, foot_len * 0.75, 0.0, -ankle * 0.8);
        let r = len(sub(ankle_at, toe));
        let a0 = (ankle * 0.8).atan2(foot_len * 0.75);
        let mut best = ankle_at;
        for i in 1..=32 {
            let a = a0 + i as f32 / 32.0 * 1.3;
            best = fr.at(toe, -a.cos() * r, 0.0, a.sin() * r);
            if len(sub(best, hp)) <= reach { break }
        }
        best
    };
    let (lf, _) = foot_at(phase, &g, &feet[0], at, &fr, ground, ankle, &roll(1.0));
    let (rf, _) = foot_at(phase, &g, &feet[1], at, &fr, ground, ankle, &roll(-1.0));
    let pelvis = pelvis_at(phase);
    let (lh, rh) = (hip(1.0, phase), hip(-1.0, phase));
    let (lk, lf) = two_bone(lh, lf, thigh, shin, fr.fwd);
    let (rk, rf) = two_bone(rh, rf, thigh, shin, fr.fwd);
    j[biped::L_HIP] = lh; j[biped::L_KNEE] = lk; j[biped::L_FOOT] = lf;
    j[biped::R_HIP] = rh; j[biped::R_KNEE] = rk; j[biped::R_FOOT] = rf;
    j[biped::PELVIS] = pelvis;
    let hips = hips_at(phase);
    if run {
        upper_body(&mut j, pelvis, &fr, &hips, h, phase, 0.16, 0.55, 1.4);
    } else {
        upper_body(&mut j, pelvis, &fr, &hips, h, phase, 0.05, 0.32, 0.25);
    }
    j
}

/// Torso, head and arms over a pelvis: the torso leaning `lean` radians
/// forward, the shoulders turned against the hips, the arms swinging
/// `swing` radians against the legs at gait phase `phase`, elbows bent at
/// least `elbow` radians.
fn upper_body(j: &mut [V3], pelvis: V3, fr: &Frame, hips: &Frame, h: f32, phase: f32, lean: f32, swing: f32, elbow: f32) {
    let hip_yaw = hips.heading() - fr.heading();
    let sh = fr.turned(-hip_yaw * 1.2);
    let chest = fr.at(pelvis, 0.19 * h * lean.sin(), 0.0, 0.19 * h * lean.cos());
    let neck = fr.at(chest, 0.14 * h * lean.sin(), 0.0, 0.14 * h * lean.cos());
    // The head stays more upright than the torso.
    let head = fr.at(neck, 0.07 * h * (lean * 0.5).sin() + 0.012 * h, 0.0, 0.07 * h);
    j[biped::CHEST] = chest;
    j[biped::NECK] = neck;
    j[biped::HEAD] = head;
    let (upper, fore) = (0.17 * h, 0.17 * h);
    for (side, s, e, hd, sign) in [(1.0, biped::L_SHOULDER, biped::L_ELBOW, biped::L_HAND, -1.0), (-1.0, biped::R_SHOULDER, biped::R_ELBOW, biped::R_HAND, 1.0)] {
        let shoulder = sh.at(chest, 0.09 * h * lean.sin() * 0.0, side * 0.115 * h, 0.09 * h);
        // This arm's forward swing; the left arm is back as the left foot strikes.
        let a = sign * swing * (TAU * phase).cos() + lean * 0.5;
        let out = 0.1;
        let dir = norm(sh.at([0.0; 3], a.sin(), side * out, -a.cos()));
        let elbow_at = add(shoulder, mul(dir, upper));
        let bend = elbow + 0.45 * (a - lean * 0.5).max(0.0);
        let fa = a + bend;
        let dir2 = norm(sh.at([0.0; 3], fa.sin(), side * out * 0.4, -fa.cos()));
        j[s] = shoulder;
        j[e] = elbow_at;
        j[hd] = add(elbow_at, mul(dir2, fore));
    }
}

fn biped_stand(at: V3, fr: &Frame, h: f32, hint: Hint, phase: f32, ground: Ground) -> Vec<V3> {
    let (thigh, shin, ankle) = (0.245 * h, 0.245 * h, 0.035 * h);
    let leg = thigh + shin;
    // Breathing once a cycle (4 s); weight shifts over a slower one.
    let breath = (TAU * phase).sin();
    let shift = if hint == Hint::Alert { 0.0 } else { 0.018 * h * (TAU * phase / 2.3).sin() };
    let base = ground(at[0], at[1]);
    let p = fr.at(at, 0.0, shift, 0.0);
    let pelvis = [p[0], p[1], base + ankle + 0.965 * leg];
    let mut j = vec![[0.0f32; 3]; biped::COUNT];
    for (side, hi, k, f, fwd) in [(1.0, biped::L_HIP, biped::L_KNEE, biped::L_FOOT, 0.03), (-1.0, biped::R_HIP, biped::R_KNEE, biped::R_FOOT, -0.01)] {
        let hp = fr.at(pelvis, 0.0, side * 0.06 * h, 0.0);
        let q = fr.at(at, fwd * h, side * 0.07 * h, 0.0);
        let foot = [q[0], q[1], ground(q[0], q[1]) + ankle];
        let (kn, ft) = two_bone(hp, foot, thigh, shin, fr.fwd);
        j[hi] = hp; j[k] = kn; j[f] = ft;
    }
    j[biped::PELVIS] = pelvis;
    upper_body(&mut j, pelvis, fr, fr, h, 0.25, 0.01 + 0.006 * breath, 0.0, 0.15);
    for k in [biped::CHEST, biped::NECK, biped::HEAD, biped::L_SHOULDER, biped::R_SHOULDER, biped::L_ELBOW, biped::R_ELBOW, biped::L_HAND, biped::R_HAND] {
        j[k][2] += 0.004 * h * breath;
    }
    j
}

/// Squaring up to a rival ahead (the way `fr` faces): [`Hint::Display`]
/// standing tall, chest out and arms held out from the body;
/// [`Hint::Threat`] leaning in on wide-planted feet, the right arm raised
/// to strike and the left out in front; [`Hint::Strike`] a two-handed
/// shove with a step in, arms full out at mid-cycle.
fn biped_contest(at: V3, fr: &Frame, h: f32, hint: Hint, phase: f32, ground: Ground) -> Vec<V3> {
    let (thigh, shin, ankle) = (0.245 * h, 0.245 * h, 0.035 * h);
    let (upper, fore) = (0.17 * h, 0.17 * h);
    let leg = thigh + shin;
    let base = ground(at[0], at[1]);
    let p = TAU * phase;
    // The shove: 0 drawn back … 1 arms out at mid-cycle, quick out, slower back.
    let push = if hint == Hint::Strike { let c = 0.5 - 0.5 * p.cos(); c * c * (3.0 - 2.0 * c) } else { 0.0 };
    // Pelvis forward and height (share of the leg), torso lean (radians,
    // forward +), feet (forward, side) left and right.
    let (pf, ph, lean, feet) = match hint {
        Hint::Display => (0.04, 0.99 + 0.006 * p.sin(), -0.24 - 0.03 * p.sin(), [(0.02, 0.09), (-0.02, -0.09)]),
        Hint::Threat => (0.03, 0.9 + 0.01 * p.sin(), 0.42 + 0.04 * p.sin(), [(0.16, 0.12), (-0.12, -0.12)]),
        _ => (0.02 + 0.1 * push, 0.93 - 0.03 * push, 0.12 + 0.36 * push, [(0.06 + 0.16 * push, 0.08), (-0.12, -0.08)]),
    };
    let pp = fr.at(at, pf * h, 0.0, 0.0);
    let pelvis = [pp[0], pp[1], base + ankle + ph * leg];
    let mut j = vec![[0.0f32; 3]; biped::COUNT];
    for ((side, hi, k, f), (ff, fs)) in [(1.0, biped::L_HIP, biped::L_KNEE, biped::L_FOOT), (-1.0, biped::R_HIP, biped::R_KNEE, biped::R_FOOT)].into_iter().zip(feet) {
        let hp = fr.at(pelvis, 0.0, side * 0.06 * h, 0.0);
        let q = fr.at(at, ff * h, fs * h, 0.0);
        let foot = [q[0], q[1], ground(q[0], q[1]) + ankle];
        // Knees forward and a little out over wide feet.
        let (kn, ft) = two_bone(hp, foot, thigh, shin, add(fr.fwd, mul(fr.side, side * 0.4)));
        j[hi] = hp; j[k] = kn; j[f] = ft;
    }
    j[biped::PELVIS] = pelvis;
    let (ls, lc) = lean.sin_cos();
    let chest = fr.at(pelvis, 0.19 * h * ls, 0.0, 0.19 * h * lc);
    let neck = fr.at(chest, 0.14 * h * ls, 0.0, 0.14 * h * lc);
    // Display: the head held high and back; otherwise up off the lean,
    // eyes on the rival.
    let head = match hint {
        Hint::Display => fr.at(neck, -0.012 * h, 0.0, 0.075 * h),
        _ => fr.at(neck, 0.07 * h * (lean * 0.4).sin() + 0.015 * h, 0.0, 0.068 * h),
    };
    j[biped::CHEST] = chest;
    j[biped::NECK] = neck;
    j[biped::HEAD] = head;
    // Shoulders: wider and back when displaying.
    let wide = if hint == Hint::Display { 0.13 } else { 0.115 };
    let up = fr.at([0.0; 3], 0.0, 0.0, 1.0);
    for (side, s, e, hd) in [(1.0, biped::L_SHOULDER, biped::L_ELBOW, biped::L_HAND), (-1.0, biped::R_SHOULDER, biped::R_ELBOW, biped::R_HAND)] {
        let shoulder = fr.at(chest, 0.09 * h * ls, side * wide * h, 0.09 * h * lc);
        let out = mul(fr.side, side);
        // Where the hand goes (from the shoulder: forward, out, up) and
        // which way the elbow points.
        let (hand, pole) = match hint {
            // Arms held out from the sides, elbows out and back, fists in
            // front of the hips.
            Hint::Display => ((0.13, 0.19 + 0.015 * p.sin(), -0.2), add(out, mul(fr.fwd, -0.7))),
            // Right arm cocked above the head, elbow out and back; left
            // forward, fending.
            Hint::Threat if side < 0.0 => ((-0.05 + 0.02 * p.sin(), 0.06, 0.24 + 0.02 * p.sin()), add(add(out, mul(fr.fwd, 0.4)), mul(up, -0.6))),
            Hint::Threat => ((0.24, -0.01, -0.02), add(out, mul(up, -1.0))),
            // Both hands from the chest out to arm's length ahead.
            _ => ((0.04 + 0.28 * push, -0.03, -0.06 + 0.04 * push), add(add(out, mul(up, -0.8)), mul(fr.fwd, -0.3))),
        };
        let target = fr.at(shoulder, hand.0 * h, side * hand.1 * h, hand.2 * h);
        let (el, hand_at) = two_bone(shoulder, target, upper, fore, pole);
        j[s] = shoulder;
        j[e] = el;
        j[hd] = hand_at;
    }
    j
}

/// Bent over, reaching to the ground (gathering, drinking from a hand).
fn biped_stoop(at: V3, fr: &Frame, h: f32, phase: f32, ground: Ground) -> Vec<V3> {
    let (thigh, shin, ankle) = (0.245 * h, 0.245 * h, 0.035 * h);
    let leg = thigh + shin;
    let base = ground(at[0], at[1]);
    let reach = 0.5 + 0.5 * (TAU * phase).sin();
    let p = fr.at(at, -0.05 * h, 0.0, 0.0);
    let pelvis = [p[0], p[1], base + ankle + 0.8 * leg];
    let mut j = vec![[0.0f32; 3]; biped::COUNT];
    for (side, hi, k, f) in [(1.0, biped::L_HIP, biped::L_KNEE, biped::L_FOOT), (-1.0, biped::R_HIP, biped::R_KNEE, biped::R_FOOT)] {
        let hp = fr.at(pelvis, 0.0, side * 0.06 * h, 0.0);
        let q = fr.at(at, 0.03 * h, side * 0.08 * h, 0.0);
        let foot = [q[0], q[1], ground(q[0], q[1]) + ankle];
        let (kn, ft) = two_bone(hp, foot, thigh, shin, fr.fwd);
        j[hi] = hp; j[k] = kn; j[f] = ft;
    }
    j[biped::PELVIS] = pelvis;
    upper_body(&mut j, pelvis, fr, fr, h, 0.0, 1.05, 0.0, 0.1);
    // Arms reach down toward the ground in front.
    for (side, s, e, hd) in [(1.0, biped::L_SHOULDER, biped::L_ELBOW, biped::L_HAND), (-1.0, biped::R_SHOULDER, biped::R_ELBOW, biped::R_HAND)] {
        let target = fr.at(at, 0.25 * h, side * 0.05 * h, 0.0);
        let target = [target[0], target[1], ground(target[0], target[1]) + 0.03 * h + 0.08 * h * (1.0 - reach) * (side * 0.5 + 0.5)];
        let (el, hand) = two_bone(j[s], target, 0.17 * h, 0.17 * h, [0.0, 0.0, 1.0]);
        j[e] = el;
        j[hd] = hand;
    }
    j
}

/// Sitting on the ground, knees up, hands on the knees.
fn biped_sit(at: V3, fr: &Frame, h: f32, phase: f32, ground: Ground) -> Vec<V3> {
    let (thigh, shin, ankle) = (0.245 * h, 0.245 * h, 0.035 * h);
    let base = ground(at[0], at[1]);
    let breath = (TAU * phase).sin();
    let pelvis = { let p = fr.at(at, -0.1 * h, 0.0, 0.0); [p[0], p[1], base + 0.07 * h] };
    let mut j = vec![[0.0f32; 3]; biped::COUNT];
    for (side, hi, k, f) in [(1.0, biped::L_HIP, biped::L_KNEE, biped::L_FOOT), (-1.0, biped::R_HIP, biped::R_KNEE, biped::R_FOOT)] {
        let hp = fr.at(pelvis, 0.0, side * 0.06 * h, 0.0);
        let q = fr.at(at, 0.28 * h, side * 0.08 * h, 0.0);
        let foot = [q[0], q[1], ground(q[0], q[1]) + ankle];
        let (kn, ft) = two_bone(hp, foot, thigh, shin, [0.0, 0.0, 1.0]);
        j[hi] = hp; j[k] = kn; j[f] = ft;
    }
    j[biped::PELVIS] = pelvis;
    upper_body(&mut j, pelvis, fr, fr, h, 0.0, -0.08 + 0.01 * breath, 0.0, 0.3);
    for (s, e, hd, kn) in [(biped::L_SHOULDER, biped::L_ELBOW, biped::L_HAND, biped::L_KNEE), (biped::R_SHOULDER, biped::R_ELBOW, biped::R_HAND, biped::R_KNEE)] {
        let (el, hand) = two_bone(j[s], add(j[kn], [0.0, 0.0, 0.03 * h]), 0.17 * h, 0.17 * h, mul(fr.fwd, -1.0));
        j[e] = el;
        j[hd] = hand;
    }
    j
}

/// Asleep on the ground, on the back, knees a little up, arms by the side.
fn biped_lie(at: V3, fr: &Frame, h: f32, phase: f32, ground: Ground) -> Vec<V3> {
    let gz = |p: V3| [p[0], p[1], ground(p[0], p[1])];
    let breath = 0.004 * h * (TAU * phase).sin();
    let r = 0.09 * h;
    let mut j = vec![[0.0f32; 3]; biped::COUNT];
    let on = |f: f32, s: f32, u: f32| { let p = gz(fr.at(at, f, s, 0.0)); [p[0], p[1], p[2] + u] };
    // Lying along the heading: head forward, feet back.
    j[biped::PELVIS] = on(-0.05 * h, 0.0, r);
    j[biped::CHEST] = on(0.14 * h, 0.0, r + breath);
    j[biped::NECK] = on(0.27 * h, 0.0, 0.06 * h);
    j[biped::HEAD] = on(0.34 * h, 0.0, 0.07 * h);
    for (side, sh, el, hd, hp, kn, ft) in [(1.0, biped::L_SHOULDER, biped::L_ELBOW, biped::L_HAND, biped::L_HIP, biped::L_KNEE, biped::L_FOOT), (-1.0, biped::R_SHOULDER, biped::R_ELBOW, biped::R_HAND, biped::R_HIP, biped::R_KNEE, biped::R_FOOT)] {
        j[sh] = on(0.2 * h, side * 0.11 * h, 0.06 * h);
        j[el] = on(0.04 * h, side * 0.14 * h, 0.04 * h);
        j[hd] = on(-0.1 * h, side * 0.12 * h, 0.04 * h);
        j[hp] = on(-0.05 * h, side * 0.06 * h, 0.06 * h);
        j[kn] = on(-0.28 * h, side * 0.08 * h, 0.08 * h + if side > 0.0 { 0.06 * h } else { 0.0 });
        j[ft] = on(-0.5 * h, side * 0.08 * h, 0.04 * h);
    }
    j
}

/// Swimming breaststroke at the surface `at[2]`: the body nearly level,
/// head above the water, arms sweeping and legs kicking once a cycle.
fn biped_swim(at: V3, fr: &Frame, h: f32, phase: f32) -> Vec<V3> {
    let p = TAU * phase;
    let mut j = vec![[0.0f32; 3]; biped::COUNT];
    let w = at[2];
    let on = |f: f32, s: f32, u: f32| fr.at([at[0], at[1], w], f, s, u);
    j[biped::PELVIS] = on(-0.15 * h, 0.0, -0.12 * h);
    j[biped::CHEST] = on(0.05 * h, 0.0, -0.05 * h);
    j[biped::NECK] = on(0.16 * h, 0.0, 0.0);
    j[biped::HEAD] = on(0.22 * h, 0.0, 0.05 * h);
    let sweep = 0.5 + 0.5 * p.sin();
    let kick = 0.5 + 0.5 * (p + 1.5).sin();
    for (side, sh, el, hd, hp, kn, ft) in [(1.0, biped::L_SHOULDER, biped::L_ELBOW, biped::L_HAND, biped::L_HIP, biped::L_KNEE, biped::L_FOOT), (-1.0, biped::R_SHOULDER, biped::R_ELBOW, biped::R_HAND, biped::R_HIP, biped::R_KNEE, biped::R_FOOT)] {
        j[sh] = on(0.12 * h, side * 0.11 * h, -0.03 * h);
        j[el] = on(0.2 * h + 0.06 * h * (1.0 - sweep), side * (0.16 + 0.08 * sweep) * h, -0.04 * h);
        j[hd] = on(0.32 * h * (1.0 - 0.5 * sweep), side * (0.08 + 0.14 * sweep) * h, -0.02 * h);
        j[hp] = on(-0.15 * h, side * 0.06 * h, -0.12 * h);
        j[kn] = on(-0.33 * h + 0.1 * h * kick, side * (0.08 + 0.06 * kick) * h, -0.16 * h);
        j[ft] = on(-0.52 * h + 0.12 * h * kick, side * (0.06 + 0.1 * kick) * h, -0.15 * h);
    }
    j
}

// ---------------------------------------------------------------------------
// Four-legged animals.

/// Leg proportions (shares of nose-to-rump length): top to knee, knee to
/// hock, hock to hoof (the cannon).
const FORE: [f32; 3] = [0.17, 0.2, 0.19];
const HIND: [f32; 3] = [0.21, 0.24, 0.21];

/// A leg from `top` to a hoof at `foot`: the cannon set first (upright in
/// stance, trailing by `trail` radians in swing), then the upper two bones
/// by IK, elbows back on the forelegs and stifles forward on the hind.
fn quad_leg(top: V3, foot: V3, fore: bool, l: f32, kl: f32, fr: &Frame, trail: f32, qb: Option<&QuadBuild>) -> [V3; 4] {
    let b = if fore { FORE } else { HIND };
    let (l1, l2, l3) = match qb {
        Some(qb) => { let b = if fore { qb.fore } else { qb.hind }; (b[0] * kl, b[1] * kl, b[2] * kl) }
        None => (b[0] * l * kl, b[1] * l * kl, b[2] * l * kl),
    };
    let lean = if fore { 0.06 } else { -0.12 };
    // The cannon leans partway toward the top joint, as the fetlock gives
    // when the hoof is far ahead or behind.
    let to_top = sub(top, foot);
    let toward = dot(to_top, fr.fwd).atan2(to_top[2].max(1e-3));
    let a = lean + 0.6 * toward + trail;
    let hock = fr.at(foot, l3 * a.sin(), 0.0, l3 * a.cos());
    let pole = if fore { add(mul(fr.fwd, -1.0), [0.0, 0.0, -0.2]) } else { fr.fwd };
    let (knee, hock2) = two_bone(top, hock, l1, l2, pole);
    // If the hock was out of reach, the hoof comes up with it.
    let foot = add(foot, sub(hock2, hock));
    [top, knee, hock2, foot]
}

fn quad_pose(at: V3, heading: f32, l: f32, hint: Hint, phase: f32, shape: &Shape, qb: Option<&QuadBuild>, ground: Ground) -> Vec<V3> {
    // (No pose between: on its feet, then down.)
    let hint = if hint == Hint::Settle { if phase < 0.5 { Hint::Stand } else { Hint::Rest } } else { hint };
    let fr = frame(heading);
    let hint = match hint { Hint::Fly | Hint::Glide | Hint::Bound => Hint::Stand, Hint::Display | Hint::Threat | Hint::Strike => Hint::Alert, h => h };
    let g = gait_params(Plan::Quadruped, l, hint, shape);
    let stalk = hint == Hint::Stalk;
    let hint = if stalk { Hint::Walk } else { hint };
    // A build's legs are measured, so `shape.legs` does not stretch them
    // again (it would lift the hips off the measured height).
    let kl = if qb.is_some() { 1.0 } else { shape.legs.max(20) as f32 / 100.0 };
    let (kn, kt) = (shape.neck.max(20) as f32 / 100.0, shape.tail as f32 / 100.0);
    let crouch = crouch(shape);
    if crouch >= 0.5 && matches!(hint, Hint::Stand | Hint::Graze | Hint::Rest | Hint::Alert | Hint::Eat) {
        return crouched_pose(at, heading, l, hint, phase, shape, qb.is_some(), ground);
    }
    // A croucher's hind legs are long and its forelegs short.
    let (kf, kh) = (kl * (1.0 - 0.12 * crouch), kl * (1.0 + 0.3 * crouch));
    let hoof = 0.02 * l;
    let half = 0.25 * l;
    let swim = hint == Hint::Swim;
    // Swimming: the body floats just under the surface `at[2]`, only the
    // line of the back breaking it, the neck and head held up clear of the
    // water; nothing touches ground.
    let gz = |p: V3| if swim { at[2] - 0.22 * l } else { ground(p[0], p[1]) };
    let mut j = vec![[0.0f32; 3]; quadruped::COUNT];
    let lying = matches!(hint, Hint::Rest | Hint::Sleep);
    let bounding = matches!(hint, Hint::Flee | Hint::Hop);
    // Body height, its bob and pitch with the gait.
    let (bob, pitch) = match hint {
        Hint::Walk => (-0.008 * l * (TAU * 2.0 * phase).cos(), 0.0),
        Hint::Run => (-0.02 * l * (TAU * 2.0 * (phase - 0.21)).cos(), 0.0),
        // Bounding: the body rocks, rump up as the hinds push off.
        Hint::Flee | Hint::Hop => (-0.04 * l * kl + 0.015 * l * (TAU * (phase - 0.1)).sin(), 0.03 * l * (TAU * (phase + 0.1)).sin()),
        // Eating: the forequarters lowered toward the food.
        Hint::Eat => (-0.02 * l, 0.03 * l),
        _ => (0.0, 0.0),
    };
    let half = qb.map_or(half, |q| q.half);
    // A measured hare on the move: gathered (the back arched, the hind
    // quarters high) and stretched by turns, a little gathered always.
    let gather = if qb.is_some() && crouch >= 0.5 {
        match hint { Hint::Walk | Hint::Hop => 0.8 + 0.2 * (TAU * phase).cos(), Hint::Run | Hint::Flee => 0.55 + 0.45 * (TAU * phase).cos(), _ => 0.0 }
    } else { 0.0 };
    let half = half * (1.0 - 0.35 * gather);
    let stand_z = qb.map_or((0.16 + 0.40 * kl) * l, |q| q.hip_z * kl);
    // The shoulders' height over the hips'.
    let rise = qb.map_or(0.03 * l, |q| q.shoulder_z - q.hip_z);
    let body_z = if lying { qb.map_or(0.2 * l, |q| q.lie_z) } else if swim { 0.05 * l } else { stand_z } + bob - if stalk { 0.06 * l } else { 0.0 };
    let back = fr.at(at, -half, 0.0, 0.0);
    let front = fr.at(at, half, 0.0, 0.0);
    let hips = [back[0], back[1], gz(back) + body_z + pitch + 0.045 * l * gather];
    let shoulders = [front[0], front[1], gz(front) + body_z + if lying { 0.03 * l } else { rise } - pitch];
    // The neck's and head's scale.
    let (nl, hl) = qb.map_or((l * kn, 0.13 * l), |q| (q.neck, q.head));
    let breath = if g.speed == 0.0 { 0.004 * l * (TAU * phase * 1.5).sin() } else { 0.0 };
    let mid = add(mix(hips, shoulders, 0.5), [0.0, 0.0, -0.01 * l + breath + if bounding { 0.02 * l * (TAU * phase).cos() } else { 0.0 }]);
    let mid = add(mid, [0.0, 0.0, 0.09 * l * gather]);
    j[quadruped::HIPS] = hips;
    j[quadruped::MID] = mid;
    j[quadruped::SHOULDERS] = shoulders;
    let body = norm(sub(shoulders, hips));
    let bfr = Frame { fwd: body, side: fr.side };
    if hint == Hint::Sleep {
        // Curled: the neck bends round to the side, the head rests on the
        // flank pointing back, the tail wraps the other way.
        let neck = bfr.at(shoulders, 0.06 * l, 0.12 * l, 0.02 * l);
        let head = fr.at(neck, -0.1 * l, 0.12 * l, -0.03 * l);
        let head = [head[0], head[1], head[2].max(gz(head) + 0.07 * l)];
        j[quadruped::NECK] = neck;
        j[quadruped::HEAD] = head;
        j[quadruped::SNOUT] = fr.at(head, -0.13 * l, 0.02 * l, -0.02 * l);
        let tr = bfr.at(hips, -0.15 * l, 0.0, 0.0);
        j[quadruped::TAIL_ROOT] = tr;
        j[quadruped::TAIL_MID] = fr.at(tr, -0.03 * l * kt, -0.07 * l * kt, -0.04 * l);
        j[quadruped::TAIL_TIP] = fr.at(j[quadruped::TAIL_MID], 0.06 * l * kt, -0.06 * l * kt, -0.02 * l);
    } else {
        // Head: grazing or eating low, alert high, nodding as it walks.
        let (raise, lower) = match hint {
            Hint::Graze => (0.0, 1.0 - 0.15 * (0.5 + 0.5 * (TAU * phase * 3.0).sin())),
            Hint::Eat => (0.0, 1.0 - 0.1 * (0.5 + 0.5 * (TAU * phase * 5.0).sin())),
            Hint::Alert => (1.0, 0.0),
            Hint::Flee | Hint::Hop => (0.4, 0.0),
            Hint::Rest => (0.2, 0.0),
            Hint::Swim => (0.5, 0.0),
            _ => (0.3, 0.0),
        };
        // Eating reaches further ahead (at the food), grazing crops near the forefeet.
        let reach = if hint == Hint::Eat { 0.08 * l } else { 0.0 };
        // Down as a forefoot passes under the shoulder, up between: reported for
        // walking horses (Loscher et al. 2016, by way of WO24: its summary, not
        // read in full), and as fv-body's goes.
        let nod = match hint { Hint::Walk => -0.03 * l * (TAU * 2.0 * phase).sin(), Hint::Run => -0.012 * l * (TAU * 2.0 * phase).sin(), _ => 0.0 };
        let (neck, head) = match qb {
            None => {
                let neck = bfr.at(shoulders, (0.1 * l + 0.07 * l * lower - 0.03 * l * raise) * kn + reach * 0.5, 0.0, ((0.2 + 0.06 * raise) * l * (1.0 - lower) - 0.06 * l * lower) * kn);
                (neck, fr.at(neck, (0.05 * l + 0.05 * l * lower) * kn + reach, 0.0, ((0.12 + 0.04 * raise) * l * (1.0 - lower) - 0.3 * l * lower) * kn + nod))
            }
            Some(q) => {
                // Bedded down, the neck is drawn in and the head held low
                // over the shoulders (from behind, a tall neck reads as a
                // sliver); grazing reaches the ground whatever the carriage.
                let (kf, ku) = if lying { (q.neck_fwd * 0.55, q.neck_up * 0.55) } else { (q.neck_fwd, q.neck_up) };
                let (kf, ku) = (kf + (1.0 - kf) * lower, ku + (1.0 - ku) * lower);
                let neck = bfr.at(shoulders, (0.1 + 0.07 * lower - 0.03 * raise) * nl * kf + reach * 0.5, 0.0, ((0.2 + 0.06 * raise) * (1.0 - lower) * ku - 0.06 * lower) * nl);
                (neck, fr.at(neck, (0.05 + 0.05 * lower) * nl * kf + reach, 0.0, ((0.12 + 0.04 * raise) * (1.0 - lower) * ku - 0.3 * lower) * nl + nod))
            }
        };
        // Stalking, the head goes level with the back, the nose a little down.
        let (neck, head) = if stalk { (fr.at(shoulders, 0.1 * l, 0.0, 0.02 * l), fr.at(shoulders, 0.155 * l, 0.0, 0.035 * l)) } else { (neck, head) };
        let head = if lower > 0.0 { [head[0], head[1], head[2].max(gz(head) + 0.1 * l)] } else { head };
        let snout_dir = norm([fr.fwd[0], fr.fwd[1], if stalk { -0.25 } else { -0.75 - 2.0 * lower + 0.25 * raise }]);
        j[quadruped::NECK] = neck;
        j[quadruped::HEAD] = head;
        j[quadruped::SNOUT] = add(head, mul(snout_dir, hl));
        // The tail, flicking now and then (up when fleeing), streaming
        // behind when running.
        let flick = if bounding { 0.6 } else { 0.15 * ((TAU * phase * 2.0).sin()).max(0.0) };
        let droop = if matches!(hint, Hint::Run | Hint::Flee) { 0.3 } else { 1.0 } * if qb.is_some() { 0.5 } else { 1.0 };
        let tr = bfr.at(hips, -0.15 * l, 0.0, 0.03 * l);
        let (tr, kt) = match qb { Some(q) => (bfr.at(hips, -0.6 * q.half, 0.0, 0.1 * q.half), if l > 0.0 { q.tail / (0.12 * l) } else { 0.0 }), None => (tr, kt) };
        j[quadruped::TAIL_ROOT] = tr;
        j[quadruped::TAIL_MID] = bfr.at(tr, -0.05 * l * kt, 0.0, (-0.04 * droop + 0.08 * flick) * l * kt);
        j[quadruped::TAIL_TIP] = bfr.at(j[quadruped::TAIL_MID], -0.04 * l * kt, 0.0, (-0.04 * droop + 0.07 * flick) * l * kt);
    }
    let offs = match hint {
        // Lateral sequence: LH, LF, RH, RF a quarter apart.
        Hint::Walk => [0.25, 0.75, 0.0, 0.5],
        // Diagonal pairs.
        Hint::Run => [0.0, 0.5, 0.5, 0.0],
        // Bound: both hinds, then both fores.
        Hint::Flee => [0.5, 0.57, 0.0, 0.06],
        // Hop: hinds together, fores together, close behind.
        Hint::Hop => [0.4, 0.45, 0.0, 0.02],
        // Paddle: diagonal pairs.
        Hint::Swim => [0.0, 0.5, 0.5, 0.0],
        _ => [0.0; 4],
    };
    let legs = [(quadruped::FL, true, 1.0), (quadruped::FR, true, -1.0), (quadruped::BL, false, 1.0), (quadruped::BR, false, -1.0)];
    for (k, &(ids, fore, side)) in legs.iter().enumerate() {
        let hang = if fore { shoulders } else { hips };
        let (drop, wide) = qb.map_or((0.07 * l, 0.07 * l), |q| (q.top_drop, q.top_side));
        let top = fr.at(hang, 0.0, side * wide, -drop);
        let f = Foot { off: offs[k], along: if fore { half } else { -half }, side: side * qb.map_or(0.075 * l, |q| q.top_side + 0.005 * l) };
        let leg = if lying {
            // Folded: knees beside the body, hooves tucked under it.
            let knee = fr.at(top, if fore { 0.12 * l } else { 0.1 * l } * kl, side * 0.05 * l, 0.0);
            let knee = [knee[0], knee[1], gz(knee) + 0.05 * l];
            let foot = fr.at(knee, if fore { -0.12 * l } else { -0.17 * l } * kl, side * 0.02 * l, 0.0);
            let foot = [foot[0], foot[1], gz(foot) + hoof];
            let hock = mix(knee, foot, 0.6);
            [top, knee, add(hock, [0.0, 0.0, 0.02 * l]), foot]
        } else if swim {
            // Paddling under the body: each foot circles in the water.
            let a = TAU * (phase + offs[k]);
            let foot = fr.at(top, 0.14 * l * kl * a.sin(), 0.0, -0.32 * l * kl + 0.08 * l * kl * a.cos());
            quad_leg(top, foot, fore, l, if fore { kf } else { kh }, &fr, 0.6 * (0.5 + 0.5 * a.cos()), qb)
        } else if g.speed == 0.0 {
            let q = fr.at(at, f.along + if fore { 0.01 * l } else { -0.02 * l }, f.side, 0.0);
            quad_leg(top, [q[0], q[1], gz(q) + hoof], fore, l, if fore { kf } else { kh }, &fr, 0.0, qb)
        } else {
            let (foot, q) = foot_at(phase, &g, &f, at, &fr, ground, hoof, &|p, _| p);
            let fold = (PI * q).sin();
            quad_leg(top, foot, fore, l, if fore { kf } else { kh }, &fr, fold * if fore { 1.4 } else { 0.7 }, qb)
        };
        for (i, &id) in ids.iter().enumerate() { j[id] = leg[i] }
    }
    j
}

/// A hare's or rabbit's ([`crouch`]) still poses: sitting hunched on the
/// long hind feet, which lie flat along the ground, the forelegs straight
/// down in front, the back arched, the short scut up. Grazing, the head
/// drops to the grass; alert, it sits up taller; resting, it presses down
/// into its form with the forefeet tucked.
///
/// `measured` (a body with a [`QuadBuild`]): a brown hare's own sitting
/// shape, a hunched oval with the rump as its highest part (~24 cm on a
/// 58 cm hare, the shoulders ~20 and the head ~30: WO30's proportions.md,
/// the store's research/figure-looks-2026-12-22), and pressed down into its
/// form at rest. How far back each part sits is by eye [U].
#[allow(clippy::too_many_arguments)]
fn crouched_pose(at: V3, heading: f32, l: f32, hint: Hint, phase: f32, shape: &Shape, measured: bool, ground: Ground) -> Vec<V3> {
    let fr = frame(heading);
    let (kn, kt) = (shape.neck.max(20) as f32 / 100.0, shape.tail as f32 / 100.0);
    let gz = |p: V3| ground(p[0], p[1]);
    let on = |p: V3, h: f32| [p[0], p[1], gz(p) + h];
    let mut j = vec![[0.0f32; 3]; quadruped::COUNT];
    let breath = 0.006 * l * (TAU * phase * 1.5).sin();
    let rest = hint == Hint::Rest;
    let alert = hint == Hint::Alert;
    let low = matches!(hint, Hint::Graze | Hint::Eat);
    // Hips low over the folded hind legs; the shoulders higher (sitting up
    // when alert), and closer together than standing square: hunched.
    let (hip_z, sh_z, sh_at) = if rest { (0.17, 0.2, 0.11) } else if alert { (0.22, 0.5, 0.07) } else if low { (0.22, 0.26, 0.16) } else { (0.22, 0.36, 0.13) };
    let hips = on(fr.at(at, -0.14 * l, 0.0, 0.0), hip_z * l);
    let shoulders = on(fr.at(at, sh_at * l, 0.0, 0.0), sh_z * l + breath);
    let arch = if rest { 0.05 } else { 0.08 };
    let mid = add(mix(hips, shoulders, 0.45), [0.0, 0.0, arch * l + breath]);
    let (hips, mid, shoulders) = if measured {
        // (Along the body, height), shares of its length.
        let [h, m, s] = if rest { [(-0.13, 0.17), (-0.05, 0.235), (0.12, 0.12)] } else if alert { [(-0.14, 0.215), (-0.05, 0.285), (0.09, 0.27)] } else if low { [(-0.14, 0.24), (-0.04, 0.265), (0.13, 0.16)] } else { [(-0.14, 0.24), (-0.05, 0.28), (0.11, 0.19)] };
        let p = |(x, z): (f32, f32)| on(fr.at(at, x * l, 0.0, 0.0), z * l + breath);
        (p(h), p(m), p(s))
    } else { (hips, mid, shoulders) };
    j[quadruped::HIPS] = hips;
    j[quadruped::MID] = mid;
    j[quadruped::SHOULDERS] = shoulders;
    // Head: forward and up on a short neck; down at the grass grazing.
    let nibble = if low { 0.02 * l * (TAU * phase * 4.0).sin().max(0.0) } else { 0.0 };
    let (neck, head) = if low {
        let neck = fr.at(shoulders, 0.08 * l * kn, 0.0, -0.02 * l * kn);
        let head = fr.at(neck, 0.08 * l, 0.0, 0.0);
        (neck, [head[0], head[1], gz(head) + 0.08 * l + nibble])
    } else {
        let up = if alert { 0.1 } else if rest { 0.03 } else { 0.07 };
        let neck = fr.at(shoulders, 0.06 * l * kn, 0.0, up * l * kn);
        if measured {
            let (nz, hz) = if rest { (0.02, 0.04) } else if alert { (0.1, 0.21) } else { (0.08, 0.19) };
            (fr.at(shoulders, 0.07 * l, 0.0, nz * l), fr.at(shoulders, 0.15 * l, 0.0, hz * l))
        } else { (neck, fr.at(neck, 0.06 * l, 0.0, 0.04 * l)) }
    };
    j[quadruped::NECK] = neck;
    j[quadruped::HEAD] = head;
    let snout_dir = norm([fr.fwd[0], fr.fwd[1], if low { -1.4 } else { -0.45 }]);
    j[quadruped::SNOUT] = add(head, mul(snout_dir, 0.1 * l));
    // The scut: short, cocked up from the rump.
    let tr = fr.at(hips, -0.1 * l, 0.0, 0.03 * l);
    j[quadruped::TAIL_ROOT] = tr;
    j[quadruped::TAIL_MID] = fr.at(tr, -0.04 * l * kt, 0.0, 0.05 * l * kt);
    j[quadruped::TAIL_TIP] = fr.at(j[quadruped::TAIL_MID], -0.02 * l * kt, 0.0, 0.05 * l * kt);
    for side in [1.0f32, -1.0] {
        // Hind: the hip joint beside the rump, the stifle forward and up by
        // the flank, the hock on the ground behind, the long foot flat
        // forward under the belly.
        let top = fr.at(hips, 0.0, side * 0.07 * l, -0.04 * l);
        let knee = on(fr.at(hips, 0.12 * l, side * 0.1 * l, 0.0), if rest { 0.09 * l } else { 0.12 * l });
        let hock = on(fr.at(hips, -0.06 * l, side * 0.08 * l, 0.0), 0.03 * l);
        let foot = on(fr.at(hips, 0.2 * l, side * 0.075 * l, 0.0), 0.015 * l);
        let ids = if side > 0.0 { quadruped::BL } else { quadruped::BR };
        for (id, p) in ids.iter().zip([top, knee, hock, foot]) { j[*id] = p }
        // Fore: straight down in front of the chest; tucked when resting.
        let top = fr.at(shoulders, 0.0, side * 0.05 * l, -0.05 * l);
        let reach = if rest { 0.12 } else if low { 0.08 } else { 0.04 };
        let foot = on(fr.at(shoulders, reach * l, side * 0.05 * l, 0.0), 0.015 * l);
        let (knee, hock) = if rest {
            (on(fr.at(shoulders, 0.04 * l, side * 0.05 * l, 0.0), 0.05 * l), on(fr.at(shoulders, 0.09 * l, side * 0.05 * l, 0.0), 0.03 * l))
        } else { (mix(top, foot, 0.45), mix(top, foot, 0.8)) };
        let ids = if side > 0.0 { quadruped::FL } else { quadruped::FR };
        for (id, p) in ids.iter().zip([top, knee, hock, foot]) { j[*id] = p }
    }
    j
}

// ---------------------------------------------------------------------------
// Birds.

fn bird_pose(at: V3, heading: f32, s: f32, hint: Hint, phase: f32, shape: &Shape, ground: Ground) -> Vec<V3> {
    // (No pose between: on its feet, then down.)
    let hint = if hint == Hint::Settle { if phase < 0.5 { Hint::Stand } else { Hint::Rest } } else { hint };
    let hint = match hint { Hint::Display | Hint::Threat | Hint::Strike => Hint::Alert, Hint::Stalk => Hint::Walk, h => h };
    let fr = frame(heading);
    let kl = shape.legs.max(20) as f32 / 100.0;
    let kn = shape.neck.max(20) as f32 / 100.0;
    let kt = shape.tail as f32 / 100.0;
    let mut j = vec![[0.0f32; 3]; bird::COUNT];
    let flying = matches!(hint, Hint::Fly | Hint::Glide | Hint::Bound | Hint::Flee);
    if flying {
        // `at` is the body. Wings: shoulder, wrist, tip. Down-stroke with
        // the wing spread, up-stroke with the wrist folded in.
        let p = TAU * phase;
        let (flap, fold) = if hint == Hint::Glide { (0.12 + 0.04 * p.sin(), 0.0) } else { (0.2 + 0.85 * p.sin(), p.cos().max(0.0)) };
        let body = add(at, [0.0, 0.0, if matches!(hint, Hint::Glide | Hint::Bound) { 0.0 } else { -0.05 * s * p.sin() }]);
        j[bird::BODY] = body;
        j[bird::NECK] = fr.at(body, 0.26 * s * kn, 0.0, 0.03 * s);
        j[bird::HEAD] = fr.at(body, 0.4 * s * kn, 0.0, 0.05 * s);
        j[bird::BEAK] = fr.at(body, 0.4 * s * kn + 0.16 * s, 0.0, 0.03 * s);
        j[bird::TAIL] = fr.at(body, -0.5 * s * kt, 0.0, 0.0);
        // Small songbirds are short in the wing: a great tit 14 cm long spans
        // 22.5 to 25.5 cm, where a crow or a gull spans over twice its length.
        // (Anatomy, so in every look, the old one too.)
        let big = ((s - 1.6) / 1.9).clamp(0.0, 1.0);
        let wide = 0.7 + 0.3 * big * big * (3.0 - 2.0 * big);
        for (side, ids) in [(1.0, bird::L_WING), (-1.0, bird::R_WING)] {
            let sh = fr.at(body, 0.06 * s, side * 0.12 * s, 0.05 * s);
            let arm = 0.42 * s * wide * (1.0 - 0.35 * fold);
            let (sa, ca) = flap.sin_cos();
            let wrist = fr.at(sh, -0.05 * s, side * arm * ca, arm * sa);
            let a2 = flap * 1.25 - 0.5 * fold;
            let hand = 0.62 * s * wide * (1.0 - 0.3 * fold);
            let tip = fr.at(wrist, -0.15 * s - 0.3 * s * fold, side * hand * a2.cos(), hand * a2.sin());
            j[ids[0]] = sh;
            j[ids[1]] = wrist;
            j[ids[2]] = tip;
            if hint == Hint::Bound {
                // Folded along the body, the tips over the tail.
                j[ids[0]] = fr.at(body, 0.08 * s, side * 0.12 * s, 0.06 * s);
                j[ids[1]] = fr.at(body, 0.0, side * 0.14 * s, 0.0);
                j[ids[2]] = fr.at(body, -0.42 * s, side * 0.08 * s, 0.0);
            }
        }
        for (side, ids) in [(1.0, bird::L_LEG), (-1.0, bird::R_LEG)] {
            j[ids[0]] = fr.at(body, -0.12 * s, side * 0.05 * s, -0.12 * s);
            j[ids[1]] = fr.at(body, -0.12 * s - 0.18 * s * kl, side * 0.04 * s, -0.12 * s);
        }
        return j;
    }
    let swim = hint == Hint::Swim;
    // On the ground (or a branch): feet at `at`; swimming, the body floats
    // at the surface `at[2]`.
    let gz = |p: V3| if swim { at[2] } else { ground(p[0], p[1]) };
    let g = gait_params(Plan::Bird, s, hint, shape);
    let (mut lf, mut rf) = (fr.at(at, 0.0, 0.07 * s, 0.0), fr.at(at, 0.0, -0.07 * s, 0.0));
    lf[2] = gz(lf);
    rf[2] = gz(rf);
    let (mut bob, mut lift) = (0.0, 0.0);
    if swim {
        // Paddling under the body.
        let a = TAU * phase;
        lf = fr.at(at, -0.1 * s + 0.08 * s * a.sin(), 0.06 * s, -0.12 * s);
        rf = fr.at(at, -0.1 * s - 0.08 * s * a.sin(), -0.06 * s, -0.12 * s);
    } else if g.speed > 0.0 {
        let hop = hint == Hint::Hop;
        let off = if hop { 0.0 } else { 0.5 };
        let feet = [Foot { off: 0.0, along: 0.0, side: 0.07 * s }, Foot { off, along: 0.0, side: -0.07 * s }];
        let (a, q) = foot_at(phase, &g, &feet[0], at, &fr, ground, 0.0, &|p, _| p);
        lf = a;
        rf = foot_at(phase, &g, &feet[1], at, &fr, ground, 0.0, &|p, _| p).0;
        if hop { lift = g.lift * (PI * q).sin() } else { bob = (TAU * 2.0 * phase).sin() }
    }
    // Pecking (grazing, eating) every cycle; head high when alert; settled
    // low with the head pulled in at rest; tucked under a wing asleep.
    let peck = if matches!(hint, Hint::Graze | Hint::Eat) { let c = (phase * if hint == Hint::Eat { 2.0 } else { 1.0 }).fract(); if c < 0.15 { (c / 0.15 * PI).sin() } else { 0.0 } } else { 0.0 };
    let (low, tall) = match hint { Hint::Rest | Hint::Sleep => (1.0, 0.0), Hint::Alert => (0.0, 1.0), Hint::Swim => (0.6, 0.0), _ => (0.0, 0.0) };
    let look = if hint == Hint::Alert || hint == Hint::Stand { ((phase * 2.0).floor() * 2.39996).sin() * 0.8 } else { 0.0 };
    let face = fr.turned(look);
    let ground_mid = gz(at);
    let body = fr.at([at[0], at[1], ground_mid], -0.02 * s, 0.0, (0.32 * kl.sqrt() - 0.16 * low + 0.04 * tall) * s - 0.06 * s * peck + lift);
    let body = if swim { fr.at([at[0], at[1], at[2]], 0.0, 0.0, 0.05 * s) } else { body };
    j[bird::BODY] = body;
    if hint == Hint::Sleep {
        // The head turned back and tucked into the shoulder feathers.
        j[bird::NECK] = fr.at(body, 0.1 * s, 0.03 * s, 0.12 * s);
        j[bird::HEAD] = fr.at(body, 0.02 * s, 0.07 * s, 0.17 * s);
        j[bird::BEAK] = fr.at(body, -0.1 * s, 0.1 * s, 0.14 * s);
    } else {
        let neck = fr.at(body, ((0.16 - 0.06 * low) * s + 0.1 * s * peck + 0.02 * s * bob) * kn, 0.0, ((0.16 - 0.08 * low + 0.06 * tall) * s - 0.25 * s * peck) * kn);
        j[bird::NECK] = neck;
        j[bird::HEAD] = face.at(neck, (0.08 * s + 0.06 * s * peck) * kn, 0.0, ((0.08 + 0.03 * tall) * s - 0.18 * s * peck) * kn);
        let beak_dir = norm([face.fwd[0], face.fwd[1], -0.15 - 2.5 * peck]);
        j[bird::BEAK] = add(j[bird::HEAD], mul(beak_dir, 0.16 * s));
    }
    j[bird::TAIL] = fr.at(body, -0.45 * s * kt, 0.0, (-0.06 + 0.12 * peck + if swim { 0.08 } else { 0.0 }) * s);
    for (side, ids) in [(1.0, bird::L_WING), (-1.0, bird::R_WING)] {
        // Folded along the body: shoulder, wrist forward-low, tips over the tail.
        j[ids[0]] = fr.at(body, 0.08 * s, side * 0.12 * s, 0.06 * s);
        j[ids[1]] = fr.at(body, 0.0, side * 0.14 * s, 0.0);
        j[ids[2]] = fr.at(body, -0.42 * s, side * 0.08 * s, 0.0);
    }
    let leg = 0.13 * s * kl;
    for (side, ids, foot) in [(1.0, bird::L_LEG, lf), (-1.0, bird::R_LEG, rf)] {
        let hip = fr.at(body, 0.0, side * 0.06 * s, -0.12 * s);
        let (knee, foot) = two_bone(hip, foot, leg, leg, mul(fr.fwd, -1.0));
        j[ids[0]] = knee;
        j[ids[1]] = foot;
    }
    j
}

// ---------------------------------------------------------------------------
// Fish.

fn fish_pose(at: V3, heading: f32, s: f32, hint: Hint, phase: f32) -> Vec<V3> {
    let fr = frame(heading);
    // A wave down the body, growing toward the tail; slow fin-sculling when
    // holding still.
    let amp = match hint { Hint::Flee => 0.16, Hint::Fly | Hint::Walk | Hint::Run => 0.12, _ => 0.04 };
    let wave = |x: f32| amp * s * (x * x + 0.04) * (TAU * (phase - x * 0.8)).sin();
    let mut j = vec![[0.0f32; 3]; fish::COUNT];
    let ids = [fish::HEAD, fish::SPINE[0], fish::SPINE[1], fish::SPINE[2], fish::TAIL_ROOT, fish::TAIL_TIP];
    let xs = [0.0, 0.18, 0.38, 0.58, 0.78, 1.0];
    for (k, x) in ids.iter().zip(xs) {
        j[*k] = fr.at(at, (0.45 - x) * s, wave(x), 0.0);
    }
    j
}

// ---------------------------------------------------------------------------
// Moving bodies over time.

/// A figure of `plan` doing `hint`, heading `heading` from `start` at its
/// gait's speed (along a straight line), `t` seconds in, over `ground`.
pub fn moving_on(id: u64, plan: Plan, start: V3, heading: f32, t: f32, size: f32, hint: Hint, colours: Colours, ground: Ground) -> Figure {
    moving_shaped_on(id, plan, start, heading, t, size, hint, Shape::default(), colours, ground)
}

/// [`moving_on`] for a body of this [`Shape`].
pub fn moving_shaped_on(id: u64, plan: Plan, start: V3, heading: f32, t: f32, size: f32, hint: Hint, shape: Shape, colours: Colours, ground: Ground) -> Figure {
    let (speed, period) = gait_shaped(plan, size, hint, &shape);
    let fr = frame(heading);
    let mut at = fr.at(start, speed * t, 0.0, 0.0);
    // Flying and swimming bodies keep their own height; the rest stand on the ground.
    let afloat = (plan == Plan::Bird && matches!(hint, Hint::Fly | Hint::Glide | Hint::Bound | Hint::Flee)) || plan == Plan::Fish || hint == Hint::Swim;
    if !afloat { at[2] = ground(at[0], at[1]) }
    let phase = t / period;
    let joints = pose_shaped(plan, at, heading, size, hint, phase, &shape, ground);
    Figure { id, plan, at, joints, hint, phase: (phase.fract() * 256.0) as u8, size, colours, facing: [fr.fwd[0], fr.fwd[1]], shape, ..Figure::default() }
}

/// A person 1.7 m tall walking at 1.4 m/s from `start` (the ground under
/// the pelvis at t = 0) along `heading`, `t` seconds in, on flat ground at
/// `start[2]`.
pub fn walker(id: u64, start: V3, heading: f32, t: f32, colours: Colours) -> Figure {
    let z = start[2];
    moving_on(id, Plan::Biped, start, heading, t, 17.0, Hint::Walk, colours, &move |_, _| z)
}

/// A person standing at `at` facing `heading`, `t` seconds in: breathing,
/// shifting weight, looking about now and then.
pub fn stand(id: u64, at: V3, heading: f32, t: f32, colours: Colours) -> Figure {
    let z = at[2];
    let mut f = moving_on(id, Plan::Biped, at, heading, t, 17.0, Hint::Stand, colours, &move |_, _| z);
    // The eyes look about: hold, turn, hold.
    let look = 0.7 * ((t / 3.1).sin() * 1.8).clamp(-1.0, 1.0) * (((t / 5.3).sin() > -0.3) as i32 as f32);
    let face = frame(heading + look);
    f.facing = [face.fwd[0], face.fwd[1]];
    f
}

/// A deer-sized quadruped (1.5 m) doing `hint` from `start` along `heading`
/// at its gait's speed, `t` seconds in, on flat ground at `start[2]`.
pub fn quadruped(id: u64, start: V3, heading: f32, t: f32, hint: Hint, colours: Colours) -> Figure {
    let z = start[2];
    let mut f = moving_shaped_on(id, Plan::Quadruped, start, heading, t, 15.0, hint, DEER_SHAPE, colours, &move |_, _| z);
    f.marks = DEER_MARKS.to_vec();
    f
}

/// A small songbird's flight at `t` seconds, for a caller that only knows
/// it is flying: bursts of flapping with the wings folded between
/// ([`Hint::Fly`] and its wingbeat phase, or [`Hint::Bound`]). 0.2 s
/// flapping and 0.1 s folded, 22 beats a second, as fv-body's simulated
/// great tit: zebra finches flap for 67 % of their flight (Tobalske et al.
/// 1999, J Exp Biol 202: 1725); no figures were found for tits, and the
/// beat is an estimate. Each bird (`id`) keeps its own time.
pub fn flap_bound(id: u64, t: f32) -> (Hint, u8) {
    const FLAP_S: f32 = 0.2;
    const CYCLE_S: f32 = 0.3;
    const BEATS_S: f32 = 22.0;
    let own = (id.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 40) as f32 / (1u64 << 24) as f32;
    let u = (t + own * CYCLE_S).rem_euclid(CYCLE_S);
    if u < FLAP_S { (Hint::Fly, ((u * BEATS_S).fract() * 256.0) as u8) } else { (Hint::Bound, 0) }
}

/// A bird `size` cells long (4 for a crow) flying anticlockwise round a
/// circle of `radius` cells about `centre` (its height included) at
/// `speed` cells/s, `t` seconds in: bursts of flapping between glides.
pub fn bird_flying(id: u64, centre: V3, radius: f32, speed: f32, t: f32, size: f32, colours: Colours) -> Figure {
    let a = speed * t / radius.max(1e-3);
    let at = [centre[0] + radius * a.cos(), centre[1] + radius * a.sin(), centre[2] + 0.4 * size * (a * 2.0).sin()];
    let heading = a + PI / 2.0;
    // Flap for 1.5 s (4 beats a second), glide for 1 s.
    let glide = t % 2.5 >= 1.5;
    let (hint, phase) = if glide { (Hint::Glide, t / 2.0) } else { (Hint::Fly, t * 4.0) };
    let joints = pose_on(Plan::Bird, at, heading, size, hint, phase, &|_, _| 0.0);
    let fr = frame(heading);
    Figure { id, plan: Plan::Bird, at, joints, hint, phase: (phase.fract() * 256.0) as u8, size, colours, facing: [fr.fwd[0], fr.fwd[1]], ..Figure::default() }
}

/// A bird `size` cells long on the ground at `at`, facing `heading`, `t`
/// seconds in, doing `hint` (Stand, Alert, Graze to peck, Rest).
pub fn bird_perched(id: u64, at: V3, heading: f32, t: f32, size: f32, hint: Hint, colours: Colours) -> Figure {
    let z = at[2];
    moving_on(id, Plan::Bird, at, heading, t, size, hint, colours, &move |_, _| z)
}

/// A fish `size` cells long swimming from `start` (its middle) along
/// `heading`, `t` seconds in.
pub fn fish_swimming(id: u64, start: V3, heading: f32, t: f32, size: f32, colours: Colours) -> Figure {
    moving_on(id, Plan::Fish, start, heading, t, size, Hint::Swim, colours, &|_, _| 0.0)
}

/// How long a body takes to change from one gait or stance to the next
/// (seconds), in [`changing`].
pub const CHANGE_S: f32 = 0.3;

/// A body changing what it does without snapping: `old` and `new` are the
/// same body at the same moment, posed with the hint before the change and
/// the one after (figures without joints are posed here), and `since` is
/// how long ago the change was (seconds). For [`CHANGE_S`] after it, the
/// joints ease from the old pose to the new; from then on this is `new`.
/// Stateless: the producer says what the body did before and when it
/// stopped, and nothing is kept between frames. The result keeps `new`'s
/// hint, phase and everything else.
pub fn changing(old: &Figure, new: &Figure, since: f32) -> Figure {
    let w = ease(since / CHANGE_S);
    if w >= 1.0 || !since.is_finite() || old.id != new.id || old.plan != new.plan { return new.clone() }
    let posed = |f: &Figure| if f.joints.is_empty() { Figure { joints: pose(f), ..f.clone() } } else { f.clone() };
    posed(new).lerp(&posed(old), 1.0 - w)
}

/// A path over the ground for [`along_on`]: where a body is (xy) and which
/// way it heads after travelling `s` cells along it.
pub type Path<'a> = &'a dyn Fn(f32) -> ([f32; 2], f32);

/// A circle of `radius` cells about `centre`, starting at angle `start`
/// (radians, from +x toward +y) and going anticlockwise, or clockwise when
/// `clockwise`: as a [`Path`], heading along the tangent.
pub fn circle(centre: [f32; 2], radius: f32, start: f32, clockwise: bool) -> impl Fn(f32) -> ([f32; 2], f32) {
    let r = radius.max(1e-3);
    let sign = if clockwise { -1.0 } else { 1.0 };
    move |s: f32| {
        let a = start + sign * s / r;
        ([centre[0] + r * a.cos(), centre[1] + r * a.sin()], a + sign * PI / 2.0)
    }
}

/// A figure of eight through `centre`, its two loops each of `radius`
/// cells, side by side along `axis` (radians): first round one loop
/// anticlockwise, then the other clockwise, crossing at `centre`. As a
/// [`Path`], heading along the tangent.
pub fn figure_eight(centre: [f32; 2], radius: f32, axis: f32) -> impl Fn(f32) -> ([f32; 2], f32) {
    let r = radius.max(1e-3);
    let (ca, sa) = (axis.cos(), axis.sin());
    move |s: f32| {
        let s = s.rem_euclid(2.0 * TAU * r);
        // In the eight's own frame: loops centred at -r and +r on x.
        let (p, h) = if s < TAU * r {
            let a = s / r;
            ([-r + r * a.cos(), r * a.sin()], a + PI / 2.0)
        } else {
            let a = PI - (s - TAU * r) / r;
            ([r + r * a.cos(), r * a.sin()], a - PI / 2.0)
        };
        ([centre[0] + ca * p[0] - sa * p[1], centre[1] + sa * p[0] + ca * p[1]], h + axis)
    }
}

/// [`moving_shaped_on`] along a curving `path` instead of a straight line:
/// the body travels it at its gait's speed, heading along it. The body is
/// posed as if on a straight line along its heading, then bent onto the
/// path (each joint carried to the point as far along the path, as far to
/// the side), so its spine follows the curve and planted feet stay put.
/// Keep the curve gentle next to the body's length. The body stands on
/// `ground`; a flier or swimmer is at `ground`'s height.
pub fn along_on(id: u64, plan: Plan, path: Path, t: f32, size: f32, hint: Hint, shape: Shape, colours: Colours, ground: Ground) -> Figure {
    let (speed, period) = gait_shaped(plan, size, hint, &shape);
    let s = speed * t;
    let (xy, heading) = path(s);
    let fr = frame(heading);
    let at = [xy[0], xy[1], ground(xy[0], xy[1])];
    let phase = t / period;
    // Straight along the heading, the ground as on the path ahead.
    let straight = |x: f32, y: f32| {
        let u = (x - at[0]) * fr.fwd[0] + (y - at[1]) * fr.fwd[1];
        let v = (x - at[0]) * fr.side[0] + (y - at[1]) * fr.side[1];
        let (q, h) = path(s + u);
        ground(q[0] - h.sin() * v, q[1] + h.cos() * v)
    };
    let joints = pose_shaped(plan, at, heading, size, hint, phase, &shape, &straight)
        .into_iter()
        .map(|p| {
            let d = sub(p, at);
            let (u, v) = (dot(d, fr.fwd), dot(d, fr.side));
            let (q, h) = path(s + u);
            [q[0] - h.sin() * v, q[1] + h.cos() * v, p[2]]
        })
        .collect();
    Figure { id, plan, at, joints, hint, phase: (phase.fract() * 256.0) as u8, size, colours, facing: [fr.fwd[0], fr.fwd[1]], shape, ..Figure::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_infinite_size_does_not_panic() {
        for plan in [Plan::Biped, Plan::Quadruped, Plan::Bird, Plan::Fish] {
            for hint in [Hint::Stand, Hint::Walk, Hint::Run, Hint::Fly, Hint::Hop, Hint::Swim] {
                let f = Figure { plan, hint, size: f32::INFINITY, ..Figure::default() };
                let _ = pose(&f);
            }
        }
    }

    const HINTS: &[Hint] = <Hint as crate::Code>::ALL;
    const PLANS: [(Plan, f32); 4] = [(Plan::Biped, 17.0), (Plan::Quadruped, 15.0), (Plan::Bird, 4.0), (Plan::Fish, 3.0)];

    fn dist(a: V3, b: V3) -> f32 { len(sub(a, b)) }

    #[test]
    fn every_plan_and_hint_poses_all_joints() {
        for (plan, size) in PLANS {
            for &hint in HINTS {
                for ph in [0u8, 40, 128, 200, 255] {
                    let shapes = [Shape::default(), Shape { legs: 160, neck: 60, tail: 160, ears: 250, antlers: 120, girth: 130, bushy_tail: true }];
                    for shape in shapes {
                    let f = Figure { id: 1, plan, at: [10.0, 10.0, 5.0], joints: vec![], hint, phase: ph, size, facing: [0.6, 0.8], shape, ..Figure::default() };
                    let j = pose(&f);
                    assert_eq!(j.len(), plan.joints(), "{plan:?} {hint:?}");
                    assert!(j.iter().all(|p| p.iter().all(|v| v.is_finite())), "{plan:?} {hint:?}");
                    // Near where it is.
                    assert!(j.iter().all(|p| dist(*p, [10.0, 10.0, 5.0]) < 2.0 * size), "{plan:?} {hint:?} {j:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn contest_poses_read_apart() {
        let at = [10.0, 10.0, 5.0];
        let pose_of = |hint: Hint, ph: u8| pose(&Figure { at, hint, phase: ph, ..Figure::default() });
        let fwd = |p: V3| p[0] - at[0];
        // Display: stands taller than standing, hands out wider than the hips.
        let (d, s) = (pose_of(Hint::Display, 0), pose_of(Hint::Stand, 0));
        assert!(d[biped::HEAD][2] > s[biped::HEAD][2]);
        assert!((d[biped::L_HAND][1] - d[biped::R_HAND][1]).abs() > (s[biped::L_HAND][1] - s[biped::R_HAND][1]).abs() + 0.5);
        // Threat: the right hand above the head, the chest forward of the pelvis.
        let t = pose_of(Hint::Threat, 0);
        assert!(t[biped::R_HAND][2] > t[biped::HEAD][2]);
        assert!(fwd(t[biped::CHEST]) - fwd(t[biped::PELVIS]) > 0.05 * 17.0);
        // Strike: both hands well ahead at contact (mid-cycle), drawn in at the start.
        let (c, w) = (pose_of(Hint::Strike, 128), pose_of(Hint::Strike, 0));
        for hd in [biped::L_HAND, biped::R_HAND] {
            assert!(fwd(c[hd]) > 0.4 * 17.0, "{}", fwd(c[hd]));
            assert!(fwd(c[hd]) > fwd(w[hd]) + 0.15 * 17.0);
        }
        // None of them travels.
        for hint in [Hint::Display, Hint::Threat, Hint::Strike] {
            assert_eq!(gait(Plan::Biped, 17.0, hint).0, 0.0);
        }
    }

    #[test]
    fn the_same_moment_gives_the_same_pose() {
        let c = person_colours(1);
        assert_eq!(walker(1, [3.0, 4.0, 5.0], 0.7, 2.25, c), walker(1, [3.0, 4.0, 5.0], 0.7, 2.25, c));
    }

    #[test]
    fn a_walker_keeps_its_size_and_speed() {
        let c = person_colours(1);
        let a = walker(1, [0.0, 0.0, 5.0], 0.0, 0.0, c);
        let b = walker(1, [0.0, 0.0, 5.0], 0.0, 10.0, c);
        let moved = b.at[0] - a.at[0];
        assert!((moved - 139.4).abs() < 1.0, "moved {moved} cells in 10 s");
        for t in 0..40 {
            let f = walker(1, [0.0, 0.0, 5.0], 0.0, t as f32 * 0.037, c);
            let top = f.joints[biped::HEAD][2] + 0.065 * 17.0;
            assert!((top - 5.0 - 17.0).abs() < 1.2, "head top {top}");
            // Bones keep their lengths.
            let thigh = dist(f.joints[biped::L_HIP], f.joints[biped::L_KNEE]);
            let shin = dist(f.joints[biped::L_KNEE], f.joints[biped::L_FOOT]);
            assert!((thigh - 0.245 * 17.0).abs() < 1e-3 && (shin - 0.245 * 17.0).abs() < 1e-3);
            assert!(f.joints[biped::L_FOOT][2] >= 5.0 + 0.5 && f.joints[biped::R_FOOT][2] >= 5.0 + 0.5);
        }
    }

    /// Feet don't slide: while a foot is down, it stays put in the world.
    fn check_no_slide(foot: impl Fn(f32) -> V3, ground: f32, seconds: f32) -> usize {
        let dt = 0.005;
        let (mut planted, mut t) = (0, 0.0);
        while t < seconds {
            let (a, b) = (foot(t), foot(t + dt));
            if a[2] < ground + 1e-4 && b[2] < ground + 1e-4 {
                let slip = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
                assert!(slip < 2e-3, "foot slid {slip} cells at t {t}");
                planted += 1;
            }
            t += dt;
        }
        planted
    }

    #[test]
    fn walking_and_running_feet_do_not_slide() {
        let c = person_colours(1);
        for hint in [Hint::Walk, Hint::Run] {
            for k in [biped::L_FOOT, biped::R_FOOT] {
                let f = |t: f32| moving_on(1, Plan::Biped, [0.0, 0.0, 5.0], 0.4, t, 17.0, hint, c, &|_, _| 5.0).joints[k];
                let n = check_no_slide(f, 5.0 + 0.035 * 17.0, 3.0);
                // Flat on the ground for most of the stance (the rest is the heel roll).
                let duty = gait_params(Plan::Biped, 17.0, hint, &Shape::default()).duty;
                assert!(n as f32 > 0.5 * duty * 600.0, "{hint:?}: a foot was flat for {n} of {} samples", (duty * 600.0) as i32);
            }
        }
    }

    #[test]
    fn hooves_do_not_slide() {
        for hint in [Hint::Walk, Hint::Run, Hint::Flee, Hint::Stalk] {
            for k in [quadruped::FL[3], quadruped::BR[3]] {
                let n = check_no_slide(|t| quadruped(1, [0.0, 0.0, 5.0], 1.0, t, hint, DEER).joints[k], 5.0 + 0.02 * 15.0, 3.0);
                let duty = gait_params(Plan::Quadruped, 15.0, hint, &Shape::default()).duty;
                assert!(n as f32 > 0.9 * duty * 600.0, "{hint:?}: a hoof was down for {n} of {} samples", (duty * 600.0) as i32);
            }
        }
    }

    #[test]
    fn a_stalking_animal_goes_low_and_slow() {
        let at = |hint| quadruped(1, [0.0, 0.0, 5.0], 0.0, 0.4, hint, DEER).joints;
        let (walk, stalk) = (at(Hint::Walk), at(Hint::Stalk));
        for k in [quadruped::HIPS, quadruped::SHOULDERS] { assert!(stalk[k][2] < walk[k][2] - 0.4) }
        assert!((stalk[quadruped::HEAD][2] - stalk[quadruped::SHOULDERS][2]).abs() < 0.06 * 15.0);
        assert!(gait(Plan::Quadruped, 15.0, Hint::Stalk).0 < 0.5 * gait(Plan::Quadruped, 15.0, Hint::Walk).0);
        // A person has no stalk: it walks.
        assert_eq!(pose_on(Plan::Biped, [0.0; 3], 0.0, 17.0, Hint::Stalk, 0.3, &|_, _| 0.0), pose_on(Plan::Biped, [0.0; 3], 0.0, 17.0, Hint::Walk, 0.3, &|_, _| 0.0));
    }

    #[test]
    fn walking_on_a_slope_keeps_feet_on_it() {
        let c = person_colours(2);
        let slope = |x: f32, _y: f32| 5.0 + 0.2 * x;
        for i in 0..50 {
            let f = moving_on(1, Plan::Biped, [0.0, 0.0, 5.0], 0.0, i as f32 * 0.05, 17.0, Hint::Walk, c, &slope);
            for k in [biped::L_FOOT, biped::R_FOOT] {
                let p = f.joints[k];
                assert!(p[2] >= slope(p[0], p[1]) - 0.2, "foot below a slope at {p:?}");
            }
        }
    }

    #[test]
    fn gait_phase_counts_strides_moved() {
        let (speed, period) = gait(Plan::Quadruped, 15.0, Hint::Walk);
        let stride = speed * period;
        let a = Figure { plan: Plan::Quadruped, size: 15.0, hint: Hint::Walk, at: [0.0; 3], phase: 0, ..Figure::default() };
        // Two and a half strides on; the sim's own phase says something else.
        let b = Figure { at: [2.5 * stride, 0.0, 0.0], phase: 77, ..a.clone() };
        assert_eq!(gait_phase(&a, &b, 0.0), 0);
        assert_eq!(gait_phase(&a, &b, 0.2), 128);
        assert_eq!(between(&a, &b, 0.2).at[0], 0.5 * stride);
        // Standing still: the idle cycle runs forward to the next phase.
        let c = Figure { hint: Hint::Stand, ..a.clone() };
        let d = Figure { hint: Hint::Stand, phase: 64, ..a.clone() };
        assert_eq!(gait_phase(&c, &d, 0.5), 32);
    }

    #[test]
    fn a_change_of_gait_eases_from_the_old_pose_to_the_new() {
        let c = person_colours(2);
        let walk = walker(1, [0.0, 0.0, 5.0], 0.0, 1.3, c);
        let stood = stand(1, walk.at, 0.0, 1.3, c);
        assert_eq!(changing(&walk, &stood, 0.0).joints, walk.joints);
        assert_eq!(changing(&walk, &stood, CHANGE_S), stood);
        let mid = changing(&walk, &stood, CHANGE_S * 0.5);
        assert_eq!(mid.hint, Hint::Stand);
        let k = biped::L_FOOT;
        let between = |a: f32, b: f32, x: f32| x >= a.min(b) - 1e-4 && x <= a.max(b) + 1e-4;
        assert!((0..3).all(|i| between(walk.joints[k][i], stood.joints[k][i], mid.joints[k][i])));
        // A body posed by the renderer (no joints) is posed here to blend.
        let far = Figure { joints: vec![], ..walk.clone() };
        assert_eq!(changing(&far, &stood, 0.0).joints.len(), biped::COUNT);
        // Another body: no blending.
        let other = Figure { id: 2, ..walk.clone() };
        assert_eq!(changing(&other, &stood, 0.0), stood);
    }

    #[test]
    fn curving_paths_are_continuous_and_head_along_themselves() {
        for path in [&figure_eight([30.0, 30.0], 12.0, 0.4) as Path, &circle([5.0, 6.0], 9.0, 1.0, true) as Path] {
            let mut last = path(0.0);
            for i in 1..2000 {
                let s = i as f32 * 0.1;
                let now = path(s);
                let d = [now.0[0] - last.0[0], now.0[1] - last.0[1]];
                assert!((d[0].hypot(d[1]) - 0.1).abs() < 0.01, "a jump at {s}");
                // The heading points the way it moves.
                let h = (last.1.cos() * d[0] + last.1.sin() * d[1]) / 0.1;
                assert!(h > 0.98, "heading off the path at {s}: {h}");
                last = now;
            }
        }
        let z = |_: f32, _: f32| 4.0;
        let eight = figure_eight([30.0, 30.0], 12.0, 0.0);
        let f = along_on(1, Plan::Biped, &eight, 1.0, 17.0, Hint::Walk, Shape::default(), person_colours(3), &z);
        assert_eq!(f.joints.len(), biped::COUNT);
        assert_eq!(f.at[2], 4.0);
    }

    #[test]
    fn planted_feet_stay_put_on_a_curve() {
        // How far a planted hoof moves during its stance, walking.
        let slip = |path: Path| {
            let z = |_: f32, _: f32| 0.0;
            let (mut worst, mut planted): (f32, Option<V3>) = (0.0, None);
            for i in 0..800 {
                let f = along_on(1, Plan::Quadruped, path, i as f32 * 0.005, 15.0, Hint::Walk, DEER_SHAPE, DEER, &z);
                let p = f.joints[quadruped::FL[3]];
                if p[2] < 0.35 { if let Some(q) = planted { worst = worst.max(dist([p[0], p[1], 0.0], [q[0], q[1], 0.0])) } else { planted = Some(p) } } else { planted = None }
            }
            worst
        };
        let line = |s: f32| ([s, 0.0], 0.0);
        let straight = slip(&line);
        let ring = circle([0.0, 13.0], 13.0, -PI / 2.0, false);
        let curved = slip(&ring);
        assert!(curved < straight + 0.05, "a hoof slips {curved} cells on a curve, {straight} on a line");
    }
}

#[cfg(test)]
mod built_tests {
    use super::*;

    /// A songbird flaps for two thirds of its flight, wings out, and folds
    /// them for the rest; two birds aren't in step.
    #[test]
    fn a_songbird_flaps_and_folds_its_wings() {
        let flat = |_: f32, _: f32| 0.0;
        let span = |id: u64, t: f32| {
            let (hint, phase) = flap_bound(id, t);
            let j = pose_shaped(Plan::Bird, [0.0, 0.0, 20.0], 0.4, 1.4, hint, phase as f32 / 256.0, &Shape::default(), &flat);
            let (l, r) = (j[bird::L_WING[2]], j[bird::R_WING[2]]);
            (hint, ((l[0] - r[0]).powi(2) + (l[1] - r[1]).powi(2)).sqrt() / 1.4)
        };
        let at: Vec<_> = (0..3000).map(|k| span(7, k as f32 * 1e-3)).collect();
        let flapping = at.iter().filter(|a| a.0 == Hint::Fly).count();
        assert!((1980..2020).contains(&flapping), "{flapping}");
        assert!(at.iter().all(|a| a.0 == Hint::Fly || a.0 == Hint::Bound && a.1 < 0.2));
        assert!(at.iter().any(|a| a.1 > 1.55));
        assert!((0..300).any(|k| flap_bound(7, k as f32 * 1e-3).0 != flap_bound(8, k as f32 * 1e-3).0));
    }

    /// A number for each hint: every quadruped joint at a few phases and
    /// shapes, added up with weights of its own. Not their bits: the
    /// system's sine rounds its last digit otherwise from one Linux to the
    /// next (found on ubuntu-26.04), and poses are only ever drawn.
    fn joints_sums(f: &dyn Fn(Hint, f32, &Shape) -> Vec<V3>) -> Vec<f64> {
        let shapes = [Shape::default(), DEER_SHAPE, Shape { legs: 116, neck: 120, tail: 8, ears: 150, girth: 90, ..Shape::default() }, Shape { ears: 230, tail: 50, neck: 70, ..Shape::default() }, Shape { legs: 90, tail: 190, ears: 160, bushy_tail: true, ..Shape::default() }];
        // (The hints there were when the numbers were taken.)
        <Hint as crate::Code>::ALL.iter().filter(|h| crate::Code::code(**h) < 16).map(|&hint| {
            let (mut n, mut sum) = (0u64, 0.0);
            for shape in &shapes { for k in 0..7 { for p in f(hint, k as f32 / 7.0, shape) { for v in p {
                n += 1;
                let w = n.wrapping_mul(0x9e37_79b9_7f4a_7c15);
                let w = (w ^ w >> 29).wrapping_mul(0xbf58_476d_1ce4_e5b9) >> 40;
                sum += v as f64 * (if w & 1 == 0 { 1.0 } else { -1.0 }) * (0.5 + (w >> 1) as f64 / (1u64 << 23) as f64);
            } } } }
            sum
        }).collect()
    }

    #[test]
    fn pose_shaped_is_unchanged() {
        let flat = |_: f32, _: f32| 2.0;
        let sums = |by: f32| joints_sums(&|hint, ph, shape| pose_shaped(Plan::Quadruped, [10.0, 12.0, 2.0], 0.7 + by, 11.0, hint, ph, shape, &flat));
        let were: [f64; 16] = [400.8435, 395.2270, 403.2214, 414.4870, 401.8380, 391.7682, 423.5260, 400.8435, 400.8435, 392.9955, 408.2610, 371.8729, 335.8405, 401.8380, 401.8380, 401.8380];
        let now = sums(0.0);
        let same = |a: &[f64]| a.len() == were.len() && a.iter().zip(&were).all(|(a, b)| (a - b).abs() < 0.005);
        assert!(same(&now), "{now:.4?}");
        // A hundredth of a degree is noticed.
        assert!(!same(&sums(2e-4)));
    }

    /// A walking animal's head is lowest as a forefoot, on the ground, passes
    /// under its shoulder, and highest between.
    #[test]
    fn a_walkers_head_goes_down_over_each_forefoot() {
        let pose = |k: usize| pose_built(Plan::Quadruped, [0.0; 3], 0.0, 11.5, Hint::Walk, k as f32 / 64.0, &Shape::default(), &ROE, &|_, _| 0.0);
        let over = |k: usize| { let j = pose(k); j[quadruped::HEAD][2] - j[quadruped::SHOULDERS][2] };
        for leg in [quadruped::FL, quadruped::FR] {
            // The moment it stands most nearly upright.
            let down = (0..64).filter(|&k| pose(k)[leg[3]][2] < 0.3).min_by(|&a, &b| { let off = |k: usize| { let j = pose(k); (j[leg[3]][0] - j[leg[0]][0]).abs() }; off(a).total_cmp(&off(b)) }).unwrap();
            // (Two nods to a stride: half way to the other forefoot's is a quarter on.)
            assert!(over(down) < over((down + 16) % 64) - 0.03 * 11.5, "upright at {down}/64: {} against {}", over(down), over((down + 16) % 64));
        }
    }

    /// A roe's measurements (WO30, from research/figure-looks-2026-12-22).
    const ROE: QuadBuild = QuadBuild { shoulder_z: 5.55, hip_z: 5.75, half: 2.05, fore: [1.45, 1.85, 1.7], hind: [1.9, 2.2, 1.9], top_drop: 0.5, top_side: 0.5, neck: 11.0, neck_fwd: 2.3, neck_up: 0.95, head: 1.9, tail: 0.25, lie_z: 1.45 };

    #[test]
    fn a_built_body_stands_at_its_measured_height_and_follows_the_ground() {
        let flat = |_: f32, _: f32| 2.0;
        let j = pose_built(Plan::Quadruped, [10.0, 12.0, 2.0], 0.0, 11.5, Hint::Stand, 0.0, &Shape::default(), &ROE, &flat);
        assert!((j[quadruped::SHOULDERS][2] - 2.0 - ROE.shoulder_z).abs() < 0.01, "{:?}", j[quadruped::SHOULDERS]);
        assert!((j[quadruped::HIPS][2] - 2.0 - ROE.hip_z).abs() < 0.01);
        // Feet on the ground, legs bent no further than they reach.
        for leg in [quadruped::FL, quadruped::FR, quadruped::BL, quadruped::BR] { assert!((j[leg[3]][2] - 2.0).abs() < 0.3, "{:?}", j[leg[3]]) }
        // Shorter than the stand-in of the same length with WO26's leggy shape.
        let old = pose_shaped(Plan::Quadruped, [10.0, 12.0, 2.0], 0.0, 11.0, Hint::Stand, 0.0, &Shape { legs: 116, neck: 120, ..Shape::default() }, &flat);
        assert!(old[quadruped::SHOULDERS][2] > j[quadruped::SHOULDERS][2] + 1.0);
        // On a slope the feet follow it; every gait gives finite joints.
        let slope = |x: f32, _: f32| x * 0.2;
        let s = pose_built(Plan::Quadruped, [10.0, 12.0, 2.0], 0.0, 11.5, Hint::Stand, 0.0, &Shape::default(), &ROE, &slope);
        let f = s[quadruped::FL[3]];
        assert!((f[2] - f[0] * 0.2).abs() < 0.3, "{f:?}");
        for &hint in <Hint as crate::Code>::ALL {
            for k in 0..8 { assert!(pose_built(Plan::Quadruped, [0.0; 3], 1.0, 11.5, hint, k as f32 / 8.0, &Shape::default(), &ROE, &flat).iter().all(|p| p.iter().all(|v| v.is_finite())), "{hint:?}") }
        }
        // Half grown: every length halved.
        let y = pose_built(Plan::Quadruped, [10.0, 12.0, 2.0], 0.0, 5.75, Hint::Stand, 0.0, &Shape::default(), &ROE.scaled(0.5), &flat);
        assert!((y[quadruped::SHOULDERS][2] - 2.0 - ROE.shoulder_z * 0.5).abs() < 0.01);
    }

    /// A measured hare (WO30's figure lab, 58 cm) sits hunched, its rump
    /// its highest part but the head, at its measured heights; at rest it
    /// is lower. With no build the crouch is as it was (the hash above).
    #[test]
    fn small_birds_have_short_wings() {
        // The widest tip to tip over a wing beat, cells.
        let span = |s: f32| (0..100).map(|i| {
            let j = pose_shaped(Plan::Bird, [0.0, 0.0, 50.0], 0.0, s, Hint::Fly, i as f32 / 100.0, &Shape::default(), &|_, _| 0.0);
            (j[bird::L_WING[2]][1] - j[bird::R_WING[2]][1]).abs()
        }).fold(0.0f32, f32::max);
        let tit = span(1.4);
        assert!((2.2..2.5).contains(&tit), "a tit spans {tit} cells");
        assert!((span(4.7) / 4.7 - span(9.0) / 9.0).abs() < 1e-3, "large birds keep one shape");
        // No jump between them.
        for i in 0..80 {
            let s = 1.0 + 0.05 * i as f32;
            let d = span(s + 0.05) - span(s);
            assert!(d > 0.0 && d < 0.25, "from {s}: {d}");
        }
    }

    #[test]
    fn a_measured_hare_sits_hunched() {
        const HARE: QuadBuild = QuadBuild { shoulder_z: 1.95, hip_z: 2.35, half: 1.35, fore: [0.6, 0.75, 0.45], hind: [0.95, 1.15, 1.2], top_drop: 0.3, top_side: 0.32, neck: 2.2, neck_fwd: 2.4, neck_up: 0.9, head: 1.0, tail: 0.55, lie_z: 0.65 };
        let shape = Shape { neck: 70, tail: 50, ears: 230, ..Shape::default() };
        let flat = |_: f32, _: f32| 0.0;
        let sit = |hint| pose_built(Plan::Quadruped, [0.0; 3], 0.0, 5.8, hint, 0.0, &shape, &HARE, &flat);
        let j = sit(Hint::Stand);
        // Tops, cm: each joint and the thickness fv-render draws there.
        let (rump, withers, head) = ((j[quadruped::MID][2] + 0.72 * 1.3) * 10.0, (j[quadruped::SHOULDERS][2] + 0.62 * 1.3) * 10.0, (j[quadruped::HEAD][2] + 0.4) * 10.0);
        assert!((22.0..28.0).contains(&rump) && (17.0..22.0).contains(&withers) && (26.0..33.0).contains(&head), "rump {rump}, withers {withers}, head {head}");
        let r = sit(Hint::Rest);
        assert!(r[quadruped::HEAD][2] < j[quadruped::HEAD][2] - 1.0 && r[quadruped::MID][2] < j[quadruped::MID][2]);
        // On the move its back is arched and its hindquarters high, more
        // when gathered than stretched, and it is shorter then.
        for hint in [Hint::Walk, Hint::Flee] {
            let at = |ph| pose_built(Plan::Quadruped, [0.0; 3], 0.0, 5.8, hint, ph, &shape, &HARE, &flat);
            let arch = |j: &[V3]| j[quadruped::MID][2] - 0.5 * (j[quadruped::HIPS][2] + j[quadruped::SHOULDERS][2]);
            let long = |j: &[V3]| j[quadruped::SHOULDERS][0] - j[quadruped::HIPS][0];
            let (g, s) = (at(0.0), at(0.5));
            assert!(arch(&g) > 0.4 && arch(&g) > arch(&s) + 0.1 && g[quadruped::HIPS][2] > g[quadruped::SHOULDERS][2] + 0.4, "{hint:?}");
            assert!(long(&g) < long(&s) - 0.3, "{hint:?}");
        }
    }

    #[test]
    fn a_build_that_cannot_be_posed_falls_back_to_the_stand_in() {
        let flat = |_: f32, _: f32| 2.0;
        assert!(ROE.is_valid() && ROE.scaled(0.4).is_valid());
        assert!(QuadBuild { tail: 0.0, top_drop: 0.0, ..ROE }.is_valid());
        let bad = [QuadBuild { hip_z: f32::NAN, ..ROE }, QuadBuild { half: 0.0, ..ROE }, QuadBuild { fore: [1.45, -1.0, 1.7], ..ROE }, QuadBuild { tail: -0.1, ..ROE }, QuadBuild { neck_up: f32::INFINITY, ..ROE }, ROE.scaled(0.0), ROE.scaled(1e30), QuadBuild { neck: 1.1e4, ..ROE }];
        for b in &bad {
            assert!(!b.is_valid(), "{b:?}");
            for &hint in <Hint as crate::Code>::ALL {
                let got = pose_built(Plan::Quadruped, [10.0, 12.0, 2.0], 0.7, 11.0, hint, 0.3, &DEER_SHAPE, b, &flat);
                let want = pose_shaped(Plan::Quadruped, [10.0, 12.0, 2.0], 0.7, 11.0, hint, 0.3, &DEER_SHAPE, &flat);
                assert_eq!(got, want, "{hint:?} {b:?}");
            }
        }
    }
}
