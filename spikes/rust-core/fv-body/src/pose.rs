//! The drawn pose of a body: all 16 biped joints of an `fv_draw::Figure`,
//! in world cells.
//!
//! Units: a pose is built in its own length unit, [`UNIT`] (10 cm: the
//! cell it was written for), so every length here (the rig, [`SOLE`], the
//! bob, the sway) is a physical size whatever a cell is; where it looks at
//! the world it converts to cells ([`cell_at`]), and [`figure_in`] hands
//! the renderer a figure in cells ([`K`] cells to the unit).
//!
//! Render side only. The sim never reads a pose, so this is f32, and
//! [`figure`] is a pure function of the body's state and the time (a tick
//! and a fraction of the way to the next, for frames between ticks). The
//! one piece of state on this side, [`Smoother`], is optional: it
//! inertializes joint offsets when a body's mode changes (Bollo 2016), so a
//! walk that ends in a fall, or a fall that ends on the ground, blends
//! instead of jumping.
//!
//! How each mode is drawn (research/bodies-animation-2026-12-22):
//! - **Walk / run** (Rosen 2014): the gait phase is the distance walked
//!   along the current step (`Body::phase` over half of `walk::stride`), so
//!   the legs match the ground covered. The stance foot stays on its
//!   [`Plant`]; the swing foot travels on a raised arc from its old plant to
//!   where the next plant will be. The pelvis rides over both feet, lowered
//!   by a little knee bend, bobbing ~5 cm peak to peak twice a stride
//!   (highest at mid-stance), swaying over the stance foot. Arms swing
//!   against the legs, hips and shoulders twist against each other, and the
//!   torso leans with speed and slope. Above `walk::run_speed`: a run, with
//!   a flight phase (both feet up), more lean and bent arms.
//! - **Knees and elbows**: analytic two-bone IK ([`two_bone`], law of
//!   cosines), pole from the facing (knees forward, elbows back); a target
//!   out of reach is clamped to the reach.
//! - **Stand**: feet on their plants, a slow breath in the chest.
//! - **Fall**: arms flung up and flailing, legs bent and kicking.
//! - **Lie**: flat on the ground along the facing; over the last
//!   [`GET_UP`] ticks of lying it pushes up onto the hands and knees,
//!   brings the feet in under the hips, hands still down, and stands (minimum-jerk keys,
//!   blended keeping the limbs' lengths), ending exactly on the standing
//!   pose.
//! - **Eat**: the food hand rests in front of the chest; each bite it
//!   rises to the mouth on `eat::hand_at_mouth`'s minimum-jerk curve,
//!   elbow up and forward, the head dipping to meet it; the head nods with
//!   every chew (`eat::jaw`).
//! - **Take**: the body turns to the cell, stoops as far as the target
//!   needs (hips back, knees bent) while the hand goes out to the cell's
//!   near face on a minimum-jerk path, closes, and comes back carrying.
//! - **Held**: `Figure::held` from the hands' matter ([`held`]); a
//!   standing body carries what it holds in front of the belly.
//! - **Joint**: a hug puts both hands on the partner's back; a carrier
//!   holds the carried body over its shoulder (walking if it walks); the
//!   carried body drapes over the shoulder, head down behind.
//! - **Rest** (`rest`, a person's postures): stoop (`posture` at 0.7, the
//!   head tipped; `Hint::Graze`), kneel on both knees, shins flat behind,
//!   trunk upright, hands on the thighs (`Hint::Rest`), sit on the ground,
//!   legs out forward, hands on the ground behind the hips (`Hint::Rest`),
//!   lie on the back along the heading, legs forward, head behind
//!   (`Hint::Sleep` once down). Getting down blends from standing (or the posture
//!   it came from) on a minimum-jerk curve over the sim's ticks; getting
//!   up from a kneel goes through a one-knee kneel; from lying on the
//!   back it sits up onto the hands with the knees drawn up (`propped`),
//!   rocks forward into a squat with the hands on the ground in front
//!   (`squat`) and stands, and from a sit it goes the same way from the
//!   hands; every stretch a length-keeping blend (`Pose::blend_rigid`)
//!   on its own minimum-jerk curve. A take
//!   from the kneel reaches out from the kneeling shoulder as `take` does.
//! - **Climb**: facing the wall, hands and feet on their holds
//!   (`climb::points`), the pelvis out from the wall over the contacts.
//! - **Quadrupeds** (`Plan::Quadruped`, [`quad_figure`]): the 25 joints of
//!   `fv_draw::quadruped`. Hips and shoulders over the hind and fore feet's
//!   ground (the spine follows the slope), bobbing twice a stride walking,
//!   more trotting and galloping, the spine flexing in a gallop. Each foot
//!   on its plant through its stance (`walk::foot_phase`), and through its
//!   swing on a raised arc from where it lifted to where it will land
//!   (under its hip or shoulder at mid-stance, as `walk` plants it). Legs:
//!   a near-vertical cannon from foot to hock (wrist on the forelegs), then
//!   two-bone IK to the leg's top, hind stifles bending forward (so the
//!   hock points back), fore elbows back. The head nods with the stride and
//!   drops to graze while eating; the tail hangs and sways.
//! - **Postures** (`wild`): each blends in over its settle time. Graze:
//!   the snout down to the ground in front, nibbling (`Hint::Graze`).
//!   Alert: neck up, head level (`Hint::Alert`). Bedded: down front end
//!   first, the nose low, onto its knees, then the hindquarters; legs
//!   folded under, neck up (`Hint::Rest` once down); up again rump first ([`Smoother`]). Crouch: pressed lower still,
//!   head low and forward (`Hint::Rest`). Curled: the spine round a ring
//!   on the ground, head to the hind legs, tail over the nose
//!   (`Hint::Sleep` once down).
//! - **Pounce**: the crouch lowers the body, head high, eyes on the spot
//!   (`Hint::Alert`); in the air the body lies along its path (pitched at
//!   most 50°), forelegs reaching forward and down, hind legs trailing,
//!   tail streaming (`Hint::Strike`, phase 0 → 128 at landing); landing,
//!   the front dips and the snout goes to the target, then up.
//! - **Hares** ([`is_hare`]): long hind legs from Williams et al.'s bone
//!   lengths, the long hind foot nearly flat, short neck, long ears
//!   (`Shape::ears` 250), the tail up; tawny with a white belly.

use crate::body::*;
use crate::body::{LF, LH, RF, RH};
use crate::units::{cells_ceil, CELL};
use fv_core::world::World;
use fv_draw::biped::*;
use fv_draw::{Figure, Hint, Plan};

type V = [f32; 3];

/// A pose's length unit, µm (module docs): 10 cm.
pub const UNIT: i64 = 100_000;
/// Cells to the unit (1 at 10 cm cells, 2 at 5 cm).
pub const K: f32 = UNIT as f32 / CELL as f32;
/// The cell a point (in units) is in.
fn cell_at(p: V) -> [i64; 3] { [(p[0] * K).floor() as i64, (p[1] * K).floor() as i64, (p[2] * K).floor() as i64] }
/// Cells to cover `n` units (a search's reach in cells).
fn span(n: i64) -> i64 { cells_ceil(n * UNIT) }

fn add(a: V, b: V) -> V { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
fn sub(a: V, b: V) -> V { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn mul(a: V, s: f32) -> V { [a[0] * s, a[1] * s, a[2] * s] }
fn dot(a: V, b: V) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn len(a: V) -> f32 { dot(a, a).sqrt() }
fn cross(a: V, b: V) -> V { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn norm(a: V) -> V { let l = len(a); if l < 1e-6 { [0.0, 0.0, 1.0] } else { mul(a, 1.0 / l) } }
fn lerp(a: V, b: V, t: f32) -> V { add(a, mul(sub(b, a), t)) }
/// A sum of scaled vectors.
fn comb(terms: &[(V, f32)]) -> V { terms.iter().fold([0.0; 3], |s, &(v, k)| add(s, mul(v, k))) }
fn smooth(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
/// Flash & Hogan's minimum-jerk profile, 0 → 1.
pub fn min_jerk(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * t * (10.0 - 15.0 * t + 6.0 * t * t) }

const UP: V = [0.0, 0.0, 1.0];
const TAU: f32 = std::f32::consts::TAU;
const PI: f32 = std::f32::consts::PI;

/// Ticks a lying body takes to get up (the last of its `Lie` ticks; a
/// fall lies at least 20, `fall`): 1 s.
pub const GET_UP: f32 = 20.0;
/// One breath, ticks (4 s).
const BREATH: f32 = 80.0;
/// The foot joint sits this far above the sole (ankle and shoe), units.
pub const SOLE: f32 = 0.4;

/// Analytic two-bone IK. From `root`, bones of length `a` then `b`, toward
/// `target`, bending toward `pole` (a direction). Returns (middle joint,
/// end). A target out of reach (too far or too near) is clamped to the
/// nearest reachable point on the line to it.
pub fn two_bone(root: V, target: V, a: f32, b: f32, pole: V) -> (V, V) {
    let d = sub(target, root);
    let dist = len(d);
    let dir = if dist < 1e-6 { mul(UP, -1.0) } else { mul(d, 1.0 / dist) };
    let r = dist.clamp((a - b).abs() + 1e-3, (a + b) * 0.9999);
    let end = add(root, mul(dir, r));
    // Law of cosines: the angle at the root.
    let cos = ((a * a + r * r - b * b) / (2.0 * a * r)).clamp(-1.0, 1.0);
    let sin = (1.0 - cos * cos).max(0.0).sqrt();
    // The pole, made perpendicular to the limb.
    let mut p = sub(pole, mul(dir, dot(pole, dir)));
    if len(p) < 1e-5 {
        p = if dir[2].abs() < 0.9 { sub(UP, mul(dir, dir[2])) } else { [1.0, 0.0, 0.0] };
    }
    let p = norm(p);
    (add(root, add(mul(dir, a * cos), mul(p, a * sin))), end)
}

/// The body's proportions in units ([`UNIT`]).
#[derive(Copy, Clone, Debug)]
pub struct Rig {
    pub height: f32,
    /// Hip height.
    pub leg: f32,
    pub thigh: f32,
    pub shin: f32,
    pub upper_arm: f32,
    pub forearm: f32,
    /// Pelvis to chest, chest to neck, neck to head centre.
    pub spine: f32,
    pub neck: f32,
    pub head: f32,
    /// Half the width across the shoulders, and across the hips.
    pub shoulders: f32,
    pub hips: f32,
}

impl Rig {
    pub fn of(b: &Build) -> Rig {
        let h = b.height as f32 / UNIT as f32;
        let leg = b.leg as f32 / UNIT as f32;
        let arm = b.arm as f32 / UNIT as f32;
        // Straight legs reach just past the hip height (the foot joint
        // sits a sole above the ground), so standing knees are near
        // straight and never locked.
        let l = (leg - SOLE) * 1.02;
        Rig {
            height: h, leg, thigh: 0.51 * l, shin: 0.49 * l,
            upper_arm: 0.46 * arm, forearm: 0.54 * arm,
            spine: 0.19 * h, neck: 0.10 * h, head: 0.09 * h,
            shoulders: 0.11 * h, hips: 0.055 * h,
        }
    }
    pub fn leg_reach(&self) -> f32 { self.thigh + self.shin }
    pub fn arm_reach(&self) -> f32 { self.upper_arm + self.forearm }
}

/// The body's frame: forward and left (unit, horizontal).
#[derive(Copy, Clone, Debug)]
struct Frame { f: V, l: V }

fn frame_dir(d: V) -> Frame {
    let f = if d[0].abs() + d[1].abs() < 1e-6 { [1.0, 0.0, 0.0] } else { norm([d[0], d[1], 0.0]) };
    Frame { f, l: [-f[1], f[0], 0.0] }
}

/// The way a walking body faces `frac` of a tick on: part of the way round to where
/// it will face at the next (`walk::steer`), so it never swings past.
fn frame_turning(b: &Body, frac: f32) -> Frame {
    let turn = crate::walk::next_way(b).map_or(0, |n| crate::walk::turned(b.facing, n.1));
    let on = (turn as f32 / 1e6).clamp(-1.0, 1.0).asin() * frac;
    // (Told to go another way, it was drawn on the way it went: `Drawn`.)
    let was = b.drawn.0.map_or(0.0, |d| {
        let ([ax, ay], [bx, by]) = (b.facing.map(|q| q as f32), d.facing.map(|q| q as f32));
        (ax * by - ay * bx).atan2(ax * bx + ay * by) * fade(frac)
    });
    if on + was == 0.0 { return frame_of(b.facing) }
    let (s, c) = (on + was).sin_cos();
    let f = b.facing.map(|q| q as f32);
    frame_dir([f[0] * c - f[1] * s, f[0] * s + f[1] * c, 0.0])
}

/// What is left, `frac` of the way through a tick, of what was drawn before it.
fn fade(frac: f32) -> f32 { let f = frac.clamp(0.0, 1.0); 1.0 - f * f * (3.0 - 2.0 * f) }

/// How far a moving body is drawn beyond where it is, `frac` of a tick on, units: on
/// at the speed it will go at (`walk::steer`), so the next tick finds it there, and,
/// told to go another way, back from where it was drawn before ([`Drawn`]).
fn beyond(b: &Body, frac: f32) -> V {
    let on = mul(units(crate::walk::next_way(b).map_or(b.vel, |(v, _)| [v[0], v[1], b.vel[2]])), frac);
    if let Mode::Walk { .. } = b.mode { add(on, eased(b, frac)) } else { on }
}

/// The last of that, units: what is left of the way from where it is back to where it
/// was drawn before it was told to go another way, or to stop.
fn eased(b: &Body, frac: f32) -> V {
    b.drawn.0.map_or([0.0; 3], |d| mul(units([d.at[0] - b.pos[0], d.at[1] - b.pos[1], 0]), fade(frac)))
}

fn frame_of(facing: [i64; 2]) -> Frame { frame_dir([facing[0] as f32, facing[1] as f32, 0.0]) }

/// Rotate `v` about the vertical by `a` radians.
fn yaw(v: V, a: f32) -> V { let (s, c) = a.sin_cos(); [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]] }

/// µm → units.
fn units(p: [i64; 3]) -> V { [p[0] as f32 / UNIT as f32, p[1] as f32 / UNIT as f32, p[2] as f32 / UNIT as f32] }

/// Left is side +1 (foot and hand 0), right −1 (1).
fn side(k: usize) -> f32 { if k == 0 { 1.0 } else { -1.0 } }

/// The joints, filled in pieces.
#[derive(Clone)]
struct Pose([V; COUNT]);

impl Pose {
    fn new() -> Pose { Pose([[0.0; 3]; COUNT]) }

    /// Spine, head and shoulders from the pelvis along a torso direction
    /// `t` (unit), a twist of the shoulders (radians), a breath (units the
    /// chest rises) and the way the head sits on the neck.
    #[allow(clippy::too_many_arguments)]
    fn upper(&mut self, r: &Rig, pelvis: V, t: V, fr: Frame, twist: f32, breath: f32, head_dir: V) {
        let chest = add(add(pelvis, mul(t, r.spine)), mul(UP, breath));
        let neck = add(chest, mul(t, r.neck));
        let head = add(neck, mul(norm(head_dir), r.head));
        let l = yaw(fr.l, twist);
        let sh = sub(neck, mul(t, r.neck * 0.3));
        self.0[PELVIS] = pelvis;
        self.0[CHEST] = chest;
        self.0[NECK] = neck;
        self.0[HEAD] = head;
        self.0[L_SHOULDER] = add(sh, mul(l, r.shoulders));
        self.0[R_SHOULDER] = sub(sh, mul(l, r.shoulders));
    }

    /// Hips from the pelvis, with a twist.
    fn hips(&mut self, r: &Rig, fr: Frame, twist: f32) {
        let l = yaw(fr.l, twist);
        let p = self.0[PELVIS];
        self.0[L_HIP] = add(p, mul(l, r.hips));
        self.0[R_HIP] = sub(p, mul(l, r.hips));
    }

    /// A leg to a foot target, knee toward `pole`.
    fn leg(&mut self, r: &Rig, k: usize, foot: V, pole: V) {
        let (hip, knee, f) = if k == 0 { (L_HIP, L_KNEE, L_FOOT) } else { (R_HIP, R_KNEE, R_FOOT) };
        let (m, e) = two_bone(self.0[hip], foot, r.thigh, r.shin, pole);
        self.0[knee] = m;
        self.0[f] = e;
    }

    /// An arm to a hand target, elbow toward `pole`.
    fn arm(&mut self, r: &Rig, k: usize, hand: V, pole: V) {
        let (sh, el, h) = if k == 0 { (L_SHOULDER, L_ELBOW, L_HAND) } else { (R_SHOULDER, R_ELBOW, R_HAND) };
        let (m, e) = two_bone(self.0[sh], hand, r.upper_arm, r.forearm, pole);
        self.0[el] = m;
        self.0[h] = e;
    }

    /// [`Pose::arm`], the elbow turned about the line from shoulder to hand to
    /// where both bones are out of what is solid in `w` (or as `pole` has it,
    /// if nowhere is): a slack elbow drops, so where it is lowest, unless that
    /// is a long way round.
    fn arm_clear(&mut self, r: &Rig, k: usize, hand: V, pole: V, w: Option<&World>) {
        self.arm(r, k, hand, pole);
        let Some(w) = w else { return };
        let mut best: Option<(f32, V)> = None;
        let (sh, el, h) = if k == 0 { (L_SHOULDER, L_ELBOW, L_HAND) } else { (R_SHOULDER, R_ELBOW, R_HAND) };
        let axis = norm(sub(hand, self.0[sh]));
        for turn in [0.0f32, 0.5, -0.5, 1.0, -1.0, 1.5, -1.5, 2.0, -2.0, 2.5, -2.5, 3.1] {
            // (Rodrigues.)
            let (si, co) = turn.sin_cos();
            let along = axis[0] * pole[0] + axis[1] * pole[1] + axis[2] * pole[2];
            self.arm(r, k, hand, comb(&[(pole, co), (cross(axis, pole), si), (axis, along * (1.0 - co))]));
            if buried(w, self.0[sh], self.0[el], self.0[h]) { continue }
            if turn == 0.0 { return }
            let score = self.0[el][2] + 0.3 * turn.abs();
            if best.is_none_or(|b| score < b.0) { best = Some((score, self.0[el])) }
        }
        self.arm(r, k, hand, pole);
        if let Some((_, e)) = best { self.0[el] = e }
    }

    fn shoulder(&self, k: usize) -> V { self.0[if k == 0 { L_SHOULDER } else { R_SHOULDER }] }
    fn hip(&self, k: usize) -> V { self.0[if k == 0 { L_HIP } else { R_HIP }] }

    /// Arms hanging, each swung forward by `swing[k]` radians, reaching
    /// `bend` of their length (less: a bent elbow).
    fn arms_hang(&mut self, r: &Rig, fr: Frame, swing: [f32; 2], bend: f32) {
        for k in 0..2 {
            let s = side(k);
            let a = swing[k];
            let dir = norm(comb(&[(fr.f, a.sin()), (UP, -a.cos()), (fr.l, s * 0.12)]));
            let hand = add(self.shoulder(k), mul(dir, r.arm_reach() * bend));
            self.arm(r, k, hand, comb(&[(fr.f, -1.0), (fr.l, s * 0.4)]));
        }
    }

    fn blend(&self, o: &Pose, t: f32) -> Pose {
        let mut p = Pose::new();
        for i in 0..COUNT { p.0[i] = lerp(self.0[i], o.0[i], t) }
        p
    }

    /// Each arm and leg solved again from its root to its hand or foot, the
    /// elbow or knee toward where it is now: the limbs back to their
    /// lengths after the joints were moved one by one ([`out_of_solids`]).
    fn fix_limbs(&mut self, r: &Rig) {
        for k in 0..2 {
            let (sh, el, h) = if k == 0 { (L_SHOULDER, L_ELBOW, L_HAND) } else { (R_SHOULDER, R_ELBOW, R_HAND) };
            let pole = sub(self.0[el], self.0[sh]);
            self.arm(r, k, self.0[h], pole);
            let (hp, kn, f) = if k == 0 { (L_HIP, L_KNEE, L_FOOT) } else { (R_HIP, R_KNEE, R_FOOT) };
            let pole = sub(self.0[kn], self.0[hp]);
            self.leg(r, k, self.0[f], pole);
        }
    }

    /// A blend that keeps the body's lengths: the joints blended as in
    /// [`Pose::blend`], then each bone set back to its length (the spine,
    /// neck, head, shoulders and hips to the blend of the two poses'
    /// lengths, each from the joint before it along its blended
    /// direction), and each arm and leg solved again from its new root to
    /// its blended hand or foot, elbow or knee toward where the blend put
    /// it. At `t` 0 and 1 it is the pose itself.
    fn blend_rigid(&self, o: &Pose, t: f32, r: &Rig) -> Pose {
        let q = self.blend(o, t);
        let mut p = q.clone();
        let l = |a: &Pose, i: usize, j: usize| len(sub(a.0[j], a.0[i]));
        // Bone (i → j): from p's i along q's direction, at the blended length.
        let bone = |p: &mut Pose, i: usize, j: usize| {
            let d = sub(q.0[j], q.0[i]);
            let n = l(self, i, j) + (l(o, i, j) - l(self, i, j)) * t;
            p.0[j] = if len(d) < 1e-6 { add(p.0[i], sub(q.0[j], q.0[i])) } else { add(p.0[i], mul(norm(d), n)) };
        };
        for (i, j) in [(PELVIS, CHEST), (CHEST, NECK), (NECK, HEAD), (NECK, L_SHOULDER), (NECK, R_SHOULDER), (PELVIS, L_HIP), (PELVIS, R_HIP)] { bone(&mut p, i, j) }
        // The way each elbow or knee points (out from the middle of its
        // limb's line), blended between the two poses: a pole that turns
        // smoothly, so the joint never flips across the limb.
        let bend = |x: &Pose, i: usize, m: usize, e: usize| norm(sub(x.0[m], lerp(x.0[i], x.0[e], 0.5)));
        let pole = |i: usize, m: usize, e: usize| lerp(bend(self, i, m, e), bend(o, i, m, e), t);
        for k in 0..2 {
            let (sh, el, h) = if k == 0 { (L_SHOULDER, L_ELBOW, L_HAND) } else { (R_SHOULDER, R_ELBOW, R_HAND) };
            p.arm(r, k, q.0[h], pole(sh, el, h));
            let (hp, kn, f) = if k == 0 { (L_HIP, L_KNEE, L_FOOT) } else { (R_HIP, R_KNEE, R_FOOT) };
            p.leg(r, k, q.0[f], pole(hp, kn, f));
        }
        p
    }
}

/// Where the ground is under a point, for the swing foot's next plant:
/// from the world if given (as `walk::step` looks for it), else the
/// body's own sole height.
fn ground_z(w: Option<&World>, b: &Body, at: V) -> f32 {
    let fallback = b.pos[2] as f32 / UNIT as f32;
    let Some(w) = w else { return fallback };
    let [x, y, _] = cell_at(at);
    match crate::ground::support_of(b, w, x, y, b.feet_cell()[2] - 1, b.build.up_rows(), b.build.down_rows()) {
        Some(z) => crate::ground::top_um(z) as f32 / UNIT as f32,
        None => fallback,
    }
}

/// Foot `k`'s place: its plant, or beside the body (as `walk::stand_feet`).
fn foot_at(b: &Body, fr: Frame, k: usize) -> V {
    match b.feet[k] { Some(pl) => units(pl.at), None => add(units(b.pos), mul(fr.l, side(k))) }
}

/// A figure for the renderer, with no world to look at (the swing foot's
/// next plant is guessed at the body's own height) and no partner. `tick`
/// is the world's tick and `frac` (0 … 1) how far on toward the next.
pub fn figure(b: &Body, tick: u64, frac: f32) -> Figure { figure_in(b, None, None, tick, frac) }

/// A figure, looking at the world for where the swing foot will land and,
/// for two-body acts, at the partner. In world cells.
pub fn figure_in(b: &Body, w: Option<&World>, partner: Option<&Body>, tick: u64, frac: f32) -> Figure {
    to_cells(match b.build.plan {
        crate::body::Plan::Quadruped(q) => quad_figure(b, w, &q, tick, frac),
        crate::body::Plan::Bird(g) => bird_figure(b, w, &g, tick, frac),
        crate::body::Plan::Biped => biped_figure(b, w, partner, tick, frac),
    })
}

/// A figure in units ([`UNIT`]) to one in cells: where it is, its joints
/// and its size (a held piece's size is in cells already, [`held`]).
fn to_cells(mut f: Figure) -> Figure {
    if K != 1.0 {
        f.at = mul(f.at, K);
        for j in f.joints.iter_mut() { *j = mul(*j, K) }
        f.size *= K;
    }
    f
}

/// A person's figure, in units.
fn biped_figure(b: &Body, w: Option<&World>, partner: Option<&Body>, tick: u64, frac: f32) -> Figure {
    let r = Rig::of(&b.build);
    let fr = frame_turning(b, frac);
    let t = tick as f32 + frac;
    let (pose, hint, phase) = match &b.mode {
        // (Only a four-footed body grazes: `quad_figure`.)
        Mode::Stand | Mode::Graze(_) => (stand(b, &r, fr, t), Hint::Stand, 0),
        Mode::Walk { speed, .. } => walk(b, w, &r, fr, crate::walk::pace(b, *speed), frac),
        Mode::Fall { .. } => (fall(b, &r, fr, t, frac), Hint::Alert, 0),
        Mode::Lie { ticks } => {
            let up = 1.0 - (*ticks as f32 - frac) / GET_UP;
            // With a world: lie along a clear line, and out of the stone.
            let (lf, sh) = w.map_or((fr, [0.0; 2]), |w| lie_frame(b, w, fr));
            let mut bl = b.clone();
            for k in 0..2 { bl.pos[k] += ((lf.f[k] * sh[0] + lf.l[k] * sh[1]) * UNIT as f32) as i64 }
            let mut p = if up <= 0.0 { lie(&bl, &r, lf, t) } else { get_up(&bl, b, &r, lf, fr, t, up) };
            if let Some(w) = w { out_of_solids(&mut p, w, r.height); p.fix_limbs(&r) }
            (p, Hint::Rest, 0)
        }
        Mode::Collapse(c) => {
            let mut p = collapse(b, w, &r, fr, frac, c);
            if let Some(w) = w { out_of_solids(&mut p, w, r.height); p.fix_limbs(&r) }
            (p, Hint::Rest, 0)
        }
        Mode::Climb(c) => (climb(b, w, &r, fr, t, c), Hint::Stand, 0),
        Mode::Eat(e) => (eat(b, &r, fr, t, frac, e), Hint::Graze, 0),
        Mode::Drink(d) => (drink(b, &r, fr, t, frac, d), Hint::Graze, 0),
        Mode::Take(k) => (take(b, &r, t, frac, k), Hint::Stand, 0),
        Mode::Rest(rs) => {
            // (Down through the grass it stood on: `rest::sink`.)
            let mut low = b.clone();
            low.pos[2] -= rest_sunk(b, w, rs, frac) as i64;
            (rest(&low, &r, fr, t, frac, rs), rest_hint(rs), 0)
        }
        // Quadrupeds only (`Bodies::act` refuses them for people).
        Mode::Posture(_) | Mode::Pounce(_) | Mode::Fly(_) => (stand(b, &r, fr, t), Hint::Stand, 0),
        Mode::Joint(j) => joint(b, w, &r, fr, t, frac, j, partner.filter(|p| p.id == j.partner)),
    };
    let moving = matches!(b.mode, Mode::Walk { .. } | Mode::Fall { .. } | Mode::Joint(_));
    let mut at = add(units(b.pos), if moving { beyond(b, frac) } else { eased(b, frac) });
    // (The ground it is on, for its shadow: down through the grass with it.)
    if let Mode::Rest(rs) = &b.mode { at[2] -= rest_sunk(b, w, rs, frac) / UNIT as f32 }
    Figure {
        id: b.id,
        plan: Plan::Biped,
        at,
        joints: { let mut j = pose.0.to_vec(); if let Some(w) = w { clear_resting(&mut j, b, w, &r, fr, t, frac) } j },
        hint,
        phase,
        size: r.height,
        colours: colours(b.id),
        facing: [fr.f[0], fr.f[1]],
        dead: if b.harm >= 1000 { 1 } else { 0 },
        held: [0, 1].map(|k| b.hands[k].map(|h| held(&h, w))),
        ..Figure::default()
    }
}

/// What a hand holds, as drawn (matter only, no kinds): a lump the size of
/// its solid's volume at its substance's bulk density (the cube root, in
/// cells; at least [`HELD_MIN`] so it reads), in the substance's colour.
/// A piece's shape isn't in the matter (a cell is a cube and a hand takes a
/// share of it), so everything is a lump.
pub fn held(h: &Held, w: Option<&World>) -> fv_draw::Held {
    static TABLE: std::sync::OnceLock<Vec<fv_core::substance::Substance>> = std::sync::OnceLock::new();
    let subs = w.map_or_else(|| TABLE.get_or_init(fv_core::substance::table).as_slice(), |w| w.subs.as_slice());
    let s = subs.get(h.substance as usize);
    let full = s.map_or(0, |s| s.full_mass.0);
    let solid: i64 = h.solid.iter().sum();
    let size = if full > 0 { (solid.max(0) as f64 / full as f64).cbrt() as f32 } else { 0.0 };
    fv_draw::Held { size: size.max(HELD_MIN * K), colour: s.map_or([150, 150, 150], |s| s.colour), shape: fv_draw::HeldShape::Lump }
}

/// The least size a held piece is drawn, units (6 cm).
pub const HELD_MIN: f32 = 0.6;

/// Every body's figure; two-body acts see their partner.
pub fn figures(list: &[Body], w: Option<&World>, tick: u64, frac: f32) -> Vec<Figure> {
    list.iter().map(|b| {
        let partner = match &b.mode { Mode::Joint(j) => list.iter().find(|o| o.id == j.partner), _ => None };
        figure_in(b, w, partner, tick, frac)
    }).collect()
}

/// Coat colours (sRGB) the figures are drawn in: a brown hare, a red fox
/// (any small quadruped), a roe deer (any other), a great tit's feathers.
pub const HARE_FUR: [u8; 3] = [160, 122, 80];
pub const FOX_FUR: [u8; 3] = [176, 92, 42];
pub const ROE_FUR: [u8; 3] = [138, 98, 62];
pub const TIT_FEATHER: [u8; 3] = [0xe4, 0xd0, 0x3c];

/// An animal's size (units: times [`K`] for cells), colours, marks and shape, as its figures have
/// them; `None` for a person.
pub fn animal_look(b: &Build) -> Option<(f32, [[u8; 3]; 7], Vec<(fv_draw::Mark, [u8; 3])>, fv_draw::Shape)> {
    let q = match &b.plan {
        crate::body::Plan::Biped => return None,
        // A great tit: yellow below, black cap, olive back, blue-grey wings
        // (fv-render's living example's TIT).
        crate::body::Plan::Bird(w) => return Some((w.length as f32 / UNIT as f32, [[0; 3], [0; 3], [0; 3], [0; 3], TIT_FEATHER, [0; 3], [0x5c, 0x66, 0x74]],
            vec![(fv_draw::Mark::Head, [0x14, 0x14, 0x18]), (fv_draw::Mark::Back, [0x7a, 0x8c, 0x3c]), (fv_draw::Mark::Wings, [0x5a, 0x6a, 0x78]),
                    // (The throat after the breast: its stripe runs down it.)
                    (fv_draw::Mark::Breast, TIT_FEATHER), (fv_draw::Mark::Face, [0xf4, 0xf4, 0xf0]), (fv_draw::Mark::Throat, [0x14, 0x14, 0x18])], fv_draw::Shape::default())),
        crate::body::Plan::Quadruped(q) => q,
    };
    let r = QRig::of(b, q);
    let small = b.leg < 400_000;
    let mut colours = Figure::default().colours;
    colours[6] = [40, 34, 30];
    let (fur, marks, shape) = if r.hare {
        // A brown hare: tawny, white belly, the tail black above.
        (HARE_FUR, vec![(fv_draw::Mark::Belly, [226, 220, 204]), (fv_draw::Mark::TailTip, [32, 28, 26])],
         fv_draw::Shape { ears: 250, tail: 30, legs: 140, ..fv_draw::Shape::default() })
    } else if small {
        (FOX_FUR, vec![(fv_draw::Mark::TailTip, [235, 232, 225]), (fv_draw::Mark::Legs, [45, 35, 30])], fv_draw::Shape { bushy_tail: true, ..fv_draw::Shape::default() })
    } else {
        (ROE_FUR, vec![(fv_draw::Mark::Rump, [235, 230, 220])], fv_draw::Shape::default())
    };
    colours[3] = fur;
    Some((r.body * 1.9, colours, marks, shape))
}

/// The colour a body's outside is drawn in, for its carcass's coat
/// (`die`; fv-rot's `Rot::set_coat`): a person's clothes, a quadruped's
/// fur, a bird's feathers; as its figure has them.
pub fn coat(b: &Body) -> [u8; 3] {
    match &b.build.plan {
        crate::body::Plan::Biped => colours(b.id)[1],
        crate::body::Plan::Quadruped(q) => if is_hare(q) { HARE_FUR } else if b.build.leg < 400_000 { FOX_FUR } else { ROE_FUR },
        crate::body::Plan::Bird(_) => TIT_FEATHER,
    }
}

/// A person's skin and hair, as their figure has them, for the bare parts of
/// their carcass (`die`).
pub fn skin_and_hair(b: &Body) -> [[u8; 3]; 2] { let c = colours(b.id); [c[0], c[2]] }

/// Clothes, skin and hair vary by body so people tell apart (view only).
fn colours(id: u64) -> [[u8; 3]; 7] {
    const CLOTH: [[u8; 3]; 5] = [[70, 95, 150], [160, 70, 55], [80, 125, 70], [175, 145, 70], [115, 80, 135]];
    const SKIN: [[u8; 3]; 4] = [[224, 182, 150], [190, 140, 105], [140, 95, 65], [100, 68, 48]];
    const HAIR: [[u8; 3]; 4] = [[55, 38, 26], [22, 20, 18], [160, 120, 65], [115, 52, 30]];
    let i = id as usize;
    [SKIN[i % 4], CLOTH[i % 5], HAIR[(i / 2 + i) % 4], [0; 3], [0; 3], [0; 3], [0; 3]]
}

/// Standing still, breathing; a hand that holds something carries it in
/// front of the belly ([`carry_hand`]).
fn stand(b: &Body, r: &Rig, fr: Frame, t: f32) -> Pose {
    let mut p = posture(b, r, fr, t, 0.0, 0.0);
    for k in 0..2 { if b.hands[k].is_some() { p.arm(r, k, carry_hand(&p, r, fr, k), carry_pole(fr, k)) } }
    p
}

/// Standing, stooped by `stoop` (0 upright … 1 bent well over a low
/// target: the trunk forward ~70°, the hips back and down, the knees
/// bent), the head tipped forward by `nod`, arms hanging. At 0, 0 the
/// standing pose.
fn posture(b: &Body, r: &Rig, fr: Frame, t: f32, stoop: f32, nod: f32) -> Pose {
    let mut p = Pose::new();
    let feet = [foot_at(b, fr, 0), foot_at(b, fr, 1)];
    let mid = lerp(feet[0], feet[1], 0.5);
    let breath = 0.06 * (TAU * t / BREATH).sin();
    let k = stoop.clamp(0.0, 1.0);
    let pelvis = comb(&[([mid[0], mid[1], mid[2] + r.leg - 0.12 + breath * 0.3], 1.0), (UP, -0.30 * r.leg * k), (fr.f, -0.22 * r.leg * k)]);
    let th = 1.25 * k;
    let torso = norm(comb(&[(UP, th.cos()), (fr.f, th.sin() + 0.02)]));
    // The head looks a little further down than the trunk leans, and nods.
    let hd = 0.6 * th + nod;
    let head = norm(comb(&[(UP, hd.cos()), (fr.f, hd.sin())]));
    p.upper(r, pelvis, torso, fr, 0.0, breath, if k == 0.0 && nod == 0.0 { UP } else { head });
    p.hips(r, fr, 0.0);
    for j in 0..2 { p.leg(r, j, add(feet[j], mul(UP, SOLE)), add(fr.f, mul(fr.l, side(j) * 0.15))) }
    p.arms_hang(r, fr, [0.03 + 0.1 * breath + 0.9 * k; 2], 0.97);
    p
}

/// Where a hand carries a held piece standing: in front of the belly, the
/// forearm forward.
fn carry_hand(p: &Pose, r: &Rig, fr: Frame, k: usize) -> V {
    comb(&[(p.shoulder(k), 1.0), (UP, -0.62 * r.arm_reach()), (fr.f, 0.42 * r.arm_reach()), (fr.l, -side(k) * 0.4 * r.shoulders)])
}
fn carry_pole(fr: Frame, k: usize) -> V { comb(&[(UP, -1.0), (fr.f, -0.6), (fr.l, side(k) * 0.5)]) }

/// Walking or running at `speed_um` (module docs), from the body's plants
/// and phase. Returns the pose, the hint, and the cycle phase for
/// `Figure::phase`.
fn walk(b: &Body, w: Option<&World>, r: &Rig, fr: Frame, speed_um: i64, frac: f32) -> (Pose, Hint, u8) {
    let run = speed_um >= crate::walk::run_speed(b.build.leg);
    let half = (crate::walk::stride_of(b, speed_um) / 2).max(1) as f32;
    // How far through this step; a frame past the next plant holds there.
    let u = ((b.phase as f32 + speed_um as f32 * frac) / half).clamp(0.0, 1.0);
    let half_c = half / UNIT as f32;
    let p = add(units(b.pos), beyond(b, frac));
    let sw = b.swing;
    let st = sw ^ 1;
    let stance = foot_at(b, fr, st);
    let old = foot_at(b, fr, sw);
    // The next plant: a quarter stride ahead of where the pelvis will be at
    // the end of this step (where `walk::step` plants it).
    let ahead = (1.0 - u) * half_c + half_c * 0.5;
    let mut target = comb(&[(p, 1.0), (fr.f, ahead * crate::walk::reach(b, 0, 0)[0] as f32 / 1000.0), (fr.l, side(sw))]);
    target[2] = ground_z(w, b, target);
    let s = smooth(u);
    let rise = (target[2] - old[2]).max(0.0);
    // Forward through the swing: eased at the ends, but under way early.
    let mut swing = lerp(old, target, 0.5 * (u + s));
    // Up a step the foot rises early (to clear the edge), down one late.
    swing[2] = old[2] + (target[2] - old[2]) * if target[2] > old[2] { smooth(u * 1.6) } else { smooth(u * 1.6 - 0.6) };
    if run {
        // Leaves the ground high behind (kicked up at the end of its
        // stance), comes through and lands.
        swing[2] += 1.6 * (1.0 - u) * (1.0 - u) + (1.4 + rise) * (PI * u).sin();
    } else {
        swing[2] += (0.7 + 0.5 * rise) * (PI * u).sin();
    }
    // Never through the ground under it (a step's edge on the way up).
    if w.is_some() { swing[2] = swing[2].max(ground_z(w, b, swing)) }
    let mut stance_foot = stance;
    let stance_lift = if run { 1.6 * ((u - 0.55) / 0.45).max(0.0).powi(2) } else { 0.0 };
    stance_foot[2] += stance_lift;
    // Pelvis: over both feet, knees a little bent, bobbing (walking: highest
    // at mid-stance; running: lowest at mid-stance, highest in flight).
    let z_ref = 0.5 * (stance[2] + lerp(old, target, s)[2]);
    let (bob, comp) = if run { (-0.35 * (TAU * (u - 0.3)).cos(), 0.8) } else { (-0.25 * (TAU * u).cos(), 0.2) };
    let sway = side(st) * if run { 0.12 } else { 0.3 } * (PI * u).sin();
    let mut pelvis = comb(&[(p, 1.0), (fr.l, sway)]);
    pelvis[2] = z_ref + r.leg - comp + bob;
    let feet = if sw == 0 { [swing, stance_foot] } else { [stance_foot, swing] };
    // Fore–aft place of each foot from the pelvis, about −1 … 1.
    let fore = |k: usize, pelvis: V| (dot(sub(feet[k], pelvis), fr.f) / (half_c * 0.5)).clamp(-1.5, 1.5);
    // Hips twist with the legs; shoulders against them.
    let twist = 0.06 * (fore(0, pelvis) - fore(1, pelvis));
    // A stance leg can't stretch past its length: lower the pelvis if so.
    if stance_lift == 0.0 {
        let hip = add(pelvis, mul(yaw(fr.l, twist), side(st) * r.hips));
        let foot = add(stance_foot, mul(UP, SOLE));
        let dh = { let d = sub(hip, foot); (d[0] * d[0] + d[1] * d[1]).sqrt() };
        let reach = r.leg_reach() * 0.985;
        pelvis[2] = pelvis[2].min(foot[2] + (reach * reach - dh * dh).max(0.0).sqrt());
    }
    // Lean: with speed, and into a slope.
    let speed_c = speed_um as f32 / UNIT as f32;
    let grade = ((target[2] - old[2]) / len(sub(target, old)).max(1.0)).clamp(-1.0, 1.0);
    let lean = if run { 0.2 + 0.05 * speed_c } else { 0.03 + 0.06 * speed_c } + 0.3 * grade;
    let torso = norm(comb(&[(UP, lean.cos()), (fr.f, lean.sin())]));
    let mut pose = Pose::new();
    let head_dir = norm(comb(&[(UP, 1.0), (fr.f, 0.1 - lean * 0.6)]));
    pose.upper(r, pelvis, torso, fr, -twist * 1.2, 0.0, head_dir);
    pose.hips(r, fr, twist);
    for k in 0..2 { pose.leg(r, k, add(feet[k], mul(UP, SOLE)), add(fr.f, mul(fr.l, side(k) * 0.1))) }
    // Arms swing against their own side's leg.
    let gain = if run { 0.75 } else { 0.32 };
    let a = [-gain * fore(0, pelvis), -gain * fore(1, pelvis)];
    if run {
        for k in 0..2 {
            // Bent near a right angle; the forearm comes up as the arm
            // swings forward.
            let sh = pose.shoulder(k);
            let upper = norm(comb(&[(fr.f, a[k].sin()), (UP, -a[k].cos()), (fr.l, side(k) * 0.15)]));
            let fore_dir = norm(comb(&[(fr.f, 1.0), (UP, 0.3 + a[k]), (fr.l, -side(k) * 0.2)]));
            let hand = add(add(sh, mul(upper, r.upper_arm)), mul(fore_dir, r.forearm * 0.9));
            pose.arm(r, k, hand, comb(&[(fr.f, -1.0), (UP, -0.3)]));
        }
    } else {
        pose.arms_hang(r, fr, a, 0.95);
    }
    // Cycle phase over two steps.
    let cyc = ((u + if sw == 0 { 0.0 } else { 1.0 }) * 0.5 * 255.0) as u8;
    (pose, if run { Hint::Run } else { Hint::Walk }, cyc)
}

/// Falling: arms thrown up and flailing, legs bent and kicking.
fn fall(b: &Body, r: &Rig, fr: Frame, t: f32, frac: f32) -> Pose {
    let mut p = add(units(b.pos), mul(units(b.vel), frac));
    // Gravity over the part tick (the sim moves v − G/2 a tick).
    p[2] -= 0.5 * crate::units::G as f32 / UNIT as f32 * frac * frac;
    let mut pose = Pose::new();
    let pelvis = add(p, mul(UP, r.leg * 0.85));
    let wob = (t * 0.9).sin();
    let lean = -0.25 + 0.1 * wob;
    let torso = norm(comb(&[(UP, lean.cos()), (fr.f, lean.sin()), (fr.l, 0.08 * (t * 0.7).cos())]));
    pose.upper(r, pelvis, torso, fr, 0.1 * wob, 0.0, norm(comb(&[(UP, 1.0), (fr.f, 0.25)])));
    pose.hips(r, fr, -0.1 * wob);
    for k in 0..2 {
        let s = side(k);
        let ph = t * 1.3 + if k == 0 { 0.0 } else { 2.3 };
        let dir = norm(comb(&[(UP, 0.7 + 0.25 * ph.sin()), (fr.l, s * (0.65 + 0.2 * (ph * 0.8).cos())), (fr.f, 0.35 * (ph * 1.1).cos())]));
        let hand = add(pose.shoulder(k), mul(dir, r.arm_reach() * 0.85));
        pose.arm(r, k, hand, comb(&[(fr.f, -1.0), (UP, -0.5)]));
        let kick = (t * 1.1 + if k == 0 { 0.0 } else { PI }).sin();
        let foot = comb(&[(pose.hip(k), 1.0), (UP, -r.leg_reach() * 0.75), (fr.f, 1.4 * kick + 0.6), (fr.l, s * 0.4)]);
        pose.leg(r, k, foot, add(fr.f, mul(fr.l, s * 0.2)));
    }
    pose
}

/// Coming down as it dies (`collapse`): through its joints, between where
/// they were a tick ago and now, the two legs and shoulders side by side. The
/// arms hang, and trail on the ground when it gets there.
fn collapse(b: &Body, w: Option<&World>, r: &Rig, fr: Frame, frac: f32, c: &crate::collapse::Collapse) -> Pose {
    use crate::collapse::{ANKLE, CHEST as TOP, HEAD as CROWN, HIP, KNEE};
    let at = |k: usize| lerp(units(c.from[k]), units(c.at[k]), frac.clamp(0.0, 1.0));
    let mut pose = Pose::new();
    let trunk = norm(sub(at(TOP), at(HIP)));
    // It turns as it goes: its front is the way the trunk leans.
    let fr = frame_dir(add([trunk[0], trunk[1], 0.0], mul(fr.f, 0.15)));
    pose.upper(r, at(HIP), trunk, fr, 0.0, 0.0, norm(sub(at(CROWN), at(TOP))));
    pose.hips(r, fr, 0.0);
    let ground = b.pos[2] as f32 / UNIT as f32 + 0.4;
    for k in 0..2 {
        let s = side(k);
        let out = mul(fr.l, s * r.hips * 1.3);
        // The knee where the chain has it, a little out.
        let mid = mul(add(at(HIP), at(ANKLE)), 0.5);
        let pole = add(add(sub(at(KNEE), mid), mul(fr.f, 0.05)), mul(fr.l, s * 0.3));
        pose.leg(r, k, add(at(ANKLE), out), pole);
        // Slack arms: they hang from the shoulders as far as there is
        // ground to hang to, and what is left of them lies on it, close by
        // the body: the left bent up beside the head, the right back along
        // the side.
        // (A shoulder that would be in the corner of a block it lies over comes
        // out of it first, as [`out_of_solids`] would have it after: over it
        // or beside it, whichever is nearer.)
        let mut sh = pose.shoulder(k);
        if let Some(w) = w { sh = out_by_the_nearest(w, sh) }
        pose.0[if k == 0 { L_SHOULDER } else { R_SHOULDER }] = sh;
        let reach = r.arm_reach() * 0.97;
        let (most, ahead, aside) = if k == 0 { (0.93, 0.96, 0.27) } else { (0.98, -0.99, 0.1) };
        let dir = norm(comb(&[(fr.f, ahead), (fr.l, s * aside)]));
        let hand = slack_hand(sh, dir, reach, most * reach, ground, w);
        // Elbows out and back, low; turned about the arm if that is in a wall.
        pose.arm_clear(r, k, hand, comb(&[(fr.l, s), (fr.f, if k == 0 { -0.9 } else { -0.2 }), (UP, -0.3)]), w);
    }
    pose
}

/// Whether an arm from `sh` by `el` to `hand` passes through anything solid,
/// or lies within half a centimetre of it from above (a hand is thicker).
fn buried(w: &World, sh: V, el: V, hand: V) -> bool { depth(w, sh, el, hand) > 0 }

/// How much of an arm is: its elbow and hand count for more than all the
/// points along its bones.
fn depth(w: &World, sh: V, el: V, hand: V) -> usize {
    let solid = |p: V| crate::ground::firm(w, cell_at(p)) || crate::ground::firm(w, cell_at([p[0], p[1], p[2] - 0.05]));
    100 * [el, hand].into_iter().filter(|&p| solid(p)).count() + (0..8).flat_map(|i| { let t = i as f32 / 8.0; [lerp(sh, el, t), lerp(el, hand, t)] }).filter(|&p| solid(p)).count()
}

/// Where the hand of a slack arm comes to rest: as far out along `dir`
/// (level) as what is left of the arm (`reach`) lets it once it has hung to
/// what is under it there, at most `most`. With a world, what is under it is
/// that world's: by a ledge it lies on the ledge, not over it, and against a
/// wall it swings round to where there is room (the less it turns for the
/// length it gains the better), and is bent only where there is none. Without,
/// `ground` everywhere.
fn slack_hand(sh: V, dir: V, reach: f32, most: f32, ground: f32, w: Option<&World>) -> V {
    let Some(w) = w else { return slack_along(sh, dir, reach, most, ground, None).1 };
    let mut best: Option<(f32, V)> = None;
    for turn in [0.0f32, 0.35, -0.35, 0.7, -0.7, 1.05, -1.05, 1.4, -1.4, 1.75, -1.75, 2.1, -2.1, 2.45, -2.45, 2.8, -2.8] {
        let (si, co) = turn.sin_cos();
        let (d, hand) = slack_along(sh, [dir[0] * co - dir[1] * si, dir[0] * si + dir[1] * co, 0.0], reach, most, ground, Some(w));
        let score = d / most - 0.25 * turn.abs();
        if best.is_none_or(|b| score > b.0 + 1e-3) { best = Some((score, hand)) }
    }
    best.unwrap().1
}

/// [`slack_hand`] along one way: how far out it gets, and where that is.
fn slack_along(sh: V, dir: V, reach: f32, most: f32, ground: f32, w: Option<&World>) -> (f32, V) {
    /// How far a hand's middle is over what it lies on, and how finely the
    /// ways out are tried, units.
    const OVER: f32 = 0.4;
    const STEP: f32 = 0.25;
    let solid = |p: V| w.is_some_and(|w| crate::ground::firm(w, cell_at(p)));
    let mut d = most;
    loop {
        let at = [sh[0] + dir[0] * d, sh[1] + dir[1] * d, sh[2]];
        // What is under it, from the shoulder's height down.
        let low = match w {
            None => ground,
            Some(w) => {
                let c = cell_at(at);
                (0..=span((reach + OVER).ceil() as i64)).find(|&k| crate::ground::firm(w, [c[0], c[1], c[2] - k])).map_or(f32::MIN, |k| (c[2] - k + 1) as f32 / K + OVER)
            }
        };
        let fall = (sh[2] - low).min(reach);
        let hand = [at[0], at[1], sh[2] - fall.max(0.0)];
        // It has that much arm left, and nothing solid is between.
        let clear = || (1..=8).all(|i| !solid(lerp(sh, hand, i as f32 / 8.0)));
        if d <= 0.0 || (fall > -OVER && d * d + fall.max(0.0).powi(2) <= reach * reach * 1.001 && clear()) { return (d, hand) }
        d = (d - STEP).max(0.0);
    }
}

/// Flat on the ground along the facing, face down, head where it was
/// going, one arm bent by the head, the other along the side; breathing
/// hard.
fn lie(b: &Body, r: &Rig, fr: Frame, t: f32) -> Pose {
    let g = units(b.pos);
    let breath = 0.1 * (TAU * t / (BREATH * 0.5)).sin();
    let mut pose = Pose::new();
    let pelvis = add(g, mul(UP, 1.3));
    let torso = norm(add(fr.f, mul(UP, 0.03)));
    pose.upper(r, pelvis, torso, fr, 0.0, 0.0, norm(add(torso, mul(UP, 0.2))));
    pose.0[CHEST][2] += breath;
    pose.0[HEAD][2] = g[2] + 1.1;
    pose.hips(r, fr, 0.0);
    // Legs back along the ground, a little apart.
    ground_legs(&mut pose, r, fr, g, 0.5);
    // Arms on the ground: the left bent up by the head, the elbow out to
    // the side; the right hand flat by the chest (where it pushes up from
    // when getting up). Elbows stay low.
    for k in 0..2 {
        let s = side(k);
        let (ahead, out) = if k == 0 { (1.6, 1.4) } else { (0.2, 1.2) };
        let mut hand = comb(&[(pose.shoulder(k), 1.0), (fr.f, ahead), (fr.l, s * out)]);
        hand[2] = g[2] + 0.5;
        pose.arm(r, k, hand, comb(&[(fr.l, s), (fr.f, -0.2), (UP, 0.1)]));
    }
    pose
}

/// Both legs kneeling on the ground behind the hips (lying face down, and
/// pushing up onto the hands and knees): each knee on the ground (its
/// joint half a unit up) behind its hip and `spread` units out to its
/// side, as far behind as the thigh's length allows, the shin flat on the
/// ground behind it. Lengths exact whatever the hips' height (up to a
/// thigh over the ground).
fn ground_legs(p: &mut Pose, r: &Rig, fr: Frame, g: V, spread: f32) {
    for k in 0..2 {
        let s = side(k);
        let hip = p.hip(k);
        let kz = g[2] + 0.5;
        let dz = (hip[2] - kz).clamp(0.0, r.thigh);
        let back = (r.thigh * r.thigh - dz * dz - spread * spread).max(0.0).sqrt();
        let knee = comb(&[([hip[0], hip[1], kz], 1.0), (fr.f, -back), (fr.l, s * spread), (UP, hip[2] - kz - dz)]);
        let foot = comb(&[(knee, 1.0), (fr.f, -r.shin)]);
        let (kn, f) = if k == 0 { (L_KNEE, L_FOOT) } else { (R_KNEE, R_FOOT) };
        p.0[kn] = knee;
        p.0[f] = foot;
    }
}

/// Kneeling on the left knee, right foot planted ahead, hands on the
/// right knee: the middle key of getting up.
fn kneel(b: &Body, r: &Rig, fr: Frame) -> Pose {
    let g = units(b.pos);
    let mut pose = Pose::new();
    let pelvis = add(g, mul(UP, r.shin + 0.7));
    let lean = 0.45f32;
    let torso = norm(comb(&[(UP, lean.cos()), (fr.f, lean.sin())]));
    pose.upper(r, pelvis, torso, fr, 0.0, 0.0, norm(add(UP, mul(fr.f, 0.3))));
    pose.hips(r, fr, 0.0);
    let lfoot = comb(&[(g, 1.0), (fr.l, 1.0), (fr.f, -r.shin * 0.95), (UP, SOLE)]);
    pose.leg(r, 0, lfoot, add(fr.f, mul(UP, -0.5)));
    let rfoot = comb(&[(g, 1.0), (fr.l, -1.0), (fr.f, r.thigh * 0.9), (UP, SOLE)]);
    pose.leg(r, 1, rfoot, add(fr.f, UP));
    let knee = pose.0[R_KNEE];
    for k in 0..2 {
        let hand = comb(&[(knee, 1.0), (fr.l, side(k) * 0.6 + 0.3), (UP, 0.6)]);
        pose.arm(r, k, hand, comb(&[(fr.f, -0.5), (fr.l, side(k))]));
    }
    pose
}

/// Sitting up off the back onto the hands (getting up from lying on the
/// back): the pelvis where it lay, the trunk leaning back, the hands on
/// the ground behind the hips (a hand that holds something carries it),
/// the knees drawn up, the feet flat on the ground in front.
fn propped(b: &Body, r: &Rig, fr: Frame) -> Pose {
    let g = units(b.pos);
    let mut p = Pose::new();
    let pelvis = comb(&[(g, 1.0), (fr.f, -1.5), (UP, 0.95)]);
    let lean = 0.7f32;
    let torso = norm(comb(&[(UP, lean.cos()), (fr.f, -lean.sin())]));
    p.upper(r, pelvis, torso, fr, 0.0, 0.0, norm(add(UP, mul(fr.f, 0.4))));
    p.hips(r, fr, 0.0);
    for k in 0..2 {
        let s = side(k);
        let foot = comb(&[(g, 1.0), (fr.f, 1.3), (fr.l, s * 0.8), (UP, SOLE)]);
        p.leg(r, k, foot, comb(&[(UP, 1.0), (fr.f, 0.5), (fr.l, s * 0.2)]));
    }
    for k in 0..2 {
        let s = side(k);
        if b.hands[k].is_some() { p.arm(r, k, carry_hand(&p, r, fr, k), carry_pole(fr, k)); continue }
        let mut h = comb(&[(p.hip(k), 1.0), (fr.f, -1.4), (fr.l, s * 1.2)]);
        h[2] = g[2] + 0.4;
        p.arm(r, k, h, comb(&[(fr.f, -1.0), (fr.l, s * 0.5), (UP, 0.3)]));
    }
    p
}

/// A deep squat over the feet (beside the soles' point), the trunk
/// leaning forward, the hands on the ground in front of the feet (a hand
/// that holds something carries it): the middle of getting up off the
/// back.
fn squat(b: &Body, r: &Rig, fr: Frame) -> Pose {
    let g = units(b.pos);
    let mut p = Pose::new();
    let pelvis = comb(&[(g, 1.0), (fr.f, -0.9), (UP, 2.4)]);
    let lean = 0.85f32;
    let torso = norm(comb(&[(UP, lean.cos()), (fr.f, lean.sin())]));
    p.upper(r, pelvis, torso, fr, 0.0, 0.0, norm(add(fr.f, mul(UP, 0.6))));
    p.hips(r, fr, 0.0);
    for k in 0..2 {
        let s = side(k);
        let foot = comb(&[(g, 1.0), (fr.l, s * 0.9), (UP, SOLE)]);
        p.leg(r, k, foot, comb(&[(fr.f, 1.0), (UP, 0.6), (fr.l, s * 0.4)]));
    }
    for k in 0..2 {
        let s = side(k);
        if b.hands[k].is_some() { p.arm(r, k, carry_hand(&p, r, fr, k), carry_pole(fr, k)); continue }
        let mut h = comb(&[(g, 1.0), (fr.f, 1.6), (fr.l, s * 0.8)]);
        h[2] = g[2] + 0.4;
        p.arm(r, k, h, comb(&[(fr.f, -0.6), (fr.l, s * 1.0)]));
    }
    p
}

/// Getting up: lie → hands and knees → feet in under the hips → stand as `up` goes
/// 0 … 1, each stretch a length-keeping blend on a minimum-jerk curve.
/// It lies and kneels as `bl` along `lf` (see [`lie_frame`]) and ends
/// standing as `b` along its facing `fr`.
fn get_up(bl: &Body, b: &Body, r: &Rig, lf: Frame, fr: Frame, t: f32, up: f32) -> Pose {
    let up = up.clamp(0.0, 1.0);
    let (a, k, u) = if up < 0.35 { (lie(bl, r, lf, t), all_fours(bl, r, lf), up / 0.35) }
        else if up < 0.6 { (all_fours(bl, r, lf), tuck(bl, r, lf), (up - 0.35) / 0.25) }
        else { (tuck(bl, r, lf), stand(b, r, fr, t), (up - 0.6) / 0.4) };
    let mut p = a.blend_rigid(&k, min_jerk(u), r);
    // Pushing up, the knees stay on the ground and slide in under the hips.
    if up < 0.35 { ground_legs(&mut p, r, lf, units(bl.pos), 0.5 * (1.0 - min_jerk(u))) }
    p
}

/// On the hands and feet, the feet drawn in under the hips (kept high),
/// the knees bent forward off the ground: from the hands and knees to
/// standing.
fn tuck(b: &Body, r: &Rig, fr: Frame) -> Pose {
    let g = units(b.pos);
    let mut p = Pose::new();
    let pelvis = comb(&[(g, 1.0), (fr.f, -0.6), (UP, r.thigh * 0.97 + 0.5)]);
    let lean = 1.25f32;
    let torso = norm(comb(&[(UP, lean.cos()), (fr.f, lean.sin())]));
    p.upper(r, pelvis, torso, fr, 0.0, 0.0, norm(add(fr.f, mul(UP, -0.3))));
    p.hips(r, fr, 0.0);
    for k in 0..2 {
        let s = side(k);
        p.leg(r, k, comb(&[(g, 1.0), (fr.l, s * 0.9), (UP, SOLE)]), comb(&[(fr.f, 1.0), (fr.l, s * 0.3)]));
    }
    for k in 0..2 {
        let s = side(k);
        let mut h = add(p.shoulder(k), mul(fr.l, s * 0.2));
        h[2] = g[2] + 0.4;
        p.arm(r, k, h, comb(&[(fr.f, -1.0), (fr.l, s * 0.3)]));
    }
    p
}

/// Pushed up off the front onto the hands and knees (the first key of
/// getting up from lying face down): the knees under the hips, the shins
/// flat behind, the hands under the shoulders, the back level.
fn all_fours(b: &Body, r: &Rig, fr: Frame) -> Pose {
    let g = units(b.pos);
    let mut p = Pose::new();
    // The knee on the ground under the hip, the shin flat behind it.
    let pelvis = comb(&[(g, 1.0), (fr.f, -0.5), (UP, r.thigh * 0.97 + 0.5)]);
    let lean = 1.3f32;
    let torso = norm(comb(&[(UP, lean.cos()), (fr.f, lean.sin())]));
    p.upper(r, pelvis, torso, fr, 0.0, 0.0, norm(add(fr.f, mul(UP, -0.3))));
    p.hips(r, fr, 0.0);
    ground_legs(&mut p, r, fr, g, 0.0);
    for k in 0..2 {
        let s = side(k);
        let mut h = add(p.shoulder(k), mul(fr.l, s * 0.2));
        h[2] = g[2] + 0.4;
        p.arm(r, k, h, comb(&[(fr.f, -1.0), (fr.l, s * 0.3)]));
    }
    p
}

/// The drawn hint for a person's posture (`fv_draw`'s stand-ins: graze is
/// the biped's stoop, rest its sit, sleep lying).
fn rest_hint(rs: &crate::rest::Resting) -> Hint {
    use crate::wild::Posture as P;
    let p = if rs.stage == crate::rest::Stage::Rise { None } else { Some(rs.posture) };
    match p { Some(P::Stoop) => Hint::Graze, Some(P::Kneel | P::Sit) => Hint::Rest, Some(P::Lie) => Hint::Sleep, _ => Hint::Stand }
}

/// A person's posture at full (`None`: standing).
fn rest_full(b: &Body, r: &Rig, fr: Frame, t: f32, p: Option<crate::wild::Posture>) -> Pose {
    use crate::wild::Posture as P;
    match p {
        Some(P::Stoop) => posture(b, r, fr, t, 0.7, 0.3),
        Some(P::Kneel) => kneel_both(b, r, fr, t, 0.0),
        Some(P::Sit) => sit(b, r, fr, t),
        Some(P::Lie) => lie_back(b, r, fr, t),
        _ => stand(b, r, fr, t),
    }
}

/// How far below its soles a person's body is drawn at rest, or getting there or up, µm: down
/// through grass, so nothing on bare ground.
fn rest_sunk(b: &Body, w: Option<&World>, rs: &crate::rest::Resting, frac: f32) -> f32 {
    use crate::rest::{had, sink, sunk, Stage};
    let Some(w) = w else { return sunk(b) as f32 };
    let u = min_jerk(((rs.t as f32 + frac) / rs.n.max(1) as f32).clamp(0.0, 1.0));
    match rs.stage {
        Stage::Hold => sunk(b) as f32,
        Stage::Settle => { let (a, z) = (rs.from.map_or(0, |p| had(b, w, p, rs.low0)) as f32, sink(b, w, rs.posture) as f32); a + (z - a) * u }
        Stage::Rise => had(b, w, rs.posture, rs.low0) as f32 * (1.0 - u),
    }
}

/// A person in a posture or getting into or out of one (module docs).
fn rest(b: &Body, r: &Rig, fr: Frame, t: f32, frac: f32, rs: &crate::rest::Resting) -> Pose {
    use crate::rest::Stage;
    use crate::wild::Posture as P;
    let u = ((rs.t as f32 + frac) / rs.n.max(1) as f32).clamp(0.0, 1.0);
    match rs.stage {
        Stage::Settle => rest_full(b, r, fr, t, rs.from).blend_rigid(&rest_full(b, r, fr, t, Some(rs.posture)), min_jerk(u), r),
        Stage::Hold => {
            match rs.take.as_ref().filter(|tk| tk.tick < tk.total()) {
                // Leaning down from the kneel as the hand goes out.
                Some(tk) => { let u = take_u(tk, frac); let mut p = kneel_both(b, r, fr, t, u); reach_from(&mut p, b, r, fr, u, frac, tk); p }
                None => rest_full(b, r, fr, t, Some(rs.posture)),
            }
        }
        Stage::Rise => {
            let from = rest_full(b, r, fr, t, Some(rs.posture));
            // The keys after the posture itself, and where each is reached
            // (`u`); each stretch on its own minimum-jerk curve.
            let keys: Vec<(f32, Pose)> = match rs.posture {
                P::Stoop => vec![(1.0, stand(b, r, fr, t))],
                // Off the back: sit up onto the hands, the feet drawn in;
                // rock forward into a squat over the feet, the hands on the
                // ground in front; stand up.
                P::Lie => vec![(0.35, propped(b, r, fr)), (0.65, squat(b, r, fr)), (1.0, stand(b, r, fr, t))],
                // From sitting (already on the hands behind): the feet
                // drawn in, then the squat, then up.
                P::Sit => vec![(0.25, propped(b, r, fr)), (0.6, squat(b, r, fr)), (1.0, stand(b, r, fr, t))],
                _ => vec![(0.5, kneel(b, r, fr)), (1.0, stand(b, r, fr, t))],
            };
            let mut a = (0.0, from);
            for (at, k) in keys {
                if u <= at { return a.1.blend_rigid(&k, min_jerk((u - a.0) / (at - a.0)), r) }
                a = (at, k);
            }
            a.1
        }
    }
}

/// Kneeling on both knees a little ahead of the soles' point, the shins
/// and feet flat on the ground behind, the trunk upright and a little
/// forward, the hands on the thighs (a hand that holds something carries
/// it at the belly). `down` (0 … 1) leans the trunk forward toward the
/// ground in front (a take from the kneel), the hips back a little.
fn kneel_both(b: &Body, r: &Rig, fr: Frame, t: f32, down: f32) -> Pose {
    let g = units(b.pos);
    let breath = 0.04 * (TAU * t / BREATH).sin();
    let mut p = Pose::new();
    let knee_mid = comb(&[(g, 1.0), (fr.f, 1.5), (UP, 0.5)]);
    let d = down.clamp(0.0, 1.0);
    let pelvis = comb(&[(knee_mid, 1.0), (UP, r.thigh * (0.97 - 0.12 * d)), (fr.f, -0.4 - 0.8 * d)]);
    let lean = 0.12 + 0.95 * d;
    let torso = norm(comb(&[(UP, lean.cos()), (fr.f, lean.sin())]));
    p.upper(r, pelvis, torso, fr, 0.0, breath, norm(add(UP, mul(fr.f, 0.25))));
    p.hips(r, fr, 0.0);
    for k in 0..2 {
        let s = side(k);
        let knee = add(knee_mid, mul(fr.l, s * r.hips));
        let foot = comb(&[(knee, 1.0), (fr.f, -r.shin * 0.98), (UP, -0.1)]);
        p.leg(r, k, foot, comb(&[(fr.f, 1.0), (UP, -1.0)]));
    }
    for k in 0..2 {
        let s = side(k);
        // On the thigh; leaning down, to the ground beside the knees.
        let thigh = comb(&[(lerp(p.hip(k), p.0[if k == 0 { L_KNEE } else { R_KNEE }], 0.6), 1.0), (UP, 0.9), (fr.l, s * 0.3)]);
        let floor = comb(&[(knee_mid, 1.0), (fr.f, 1.2), (fr.l, s * 1.4), (UP, -0.1)]);
        let hand = if b.hands[k].is_some() { carry_hand(&p, r, fr, k) } else { lerp(thigh, floor, d) };
        p.arm(r, k, hand, norm(lerp(comb(&[(fr.f, -1.0), (fr.l, s * 0.6)]), comb(&[(fr.l, s), (UP, 0.3), (fr.f, -0.2)]), d)));
    }
    p
}

/// Sitting on the ground behind the soles' point, legs out forward along
/// the ground, the trunk upright, leaning back a little onto the hands,
/// which are on the ground behind the hips.
fn sit(b: &Body, r: &Rig, fr: Frame, t: f32) -> Pose {
    let g = units(b.pos);
    let breath = 0.04 * (TAU * t / BREATH).sin();
    let mut p = Pose::new();
    let pelvis = comb(&[(g, 1.0), (fr.f, -1.5), (UP, 1.0)]);
    let lean = -0.2f32;
    let torso = norm(comb(&[(UP, lean.cos()), (fr.f, lean.sin())]));
    p.upper(r, pelvis, torso, fr, 0.0, breath, norm(add(UP, mul(fr.f, 0.35))));
    p.hips(r, fr, 0.0);
    for k in 0..2 {
        let s = side(k);
        let mut foot = comb(&[(p.hip(k), 1.0), (fr.f, r.leg_reach() * 0.96), (fr.l, s * 0.3)]);
        foot[2] = g[2] + 0.45;
        p.leg(r, k, foot, comb(&[(UP, 1.0), (fr.l, s * 0.2)]));
    }
    for k in 0..2 {
        let s = side(k);
        let hand = if b.hands[k].is_some() {
            comb(&[(p.hip(k), 1.0), (fr.f, 2.5), (UP, 1.5)])
        } else {
            let mut h = comb(&[(p.hip(k), 1.0), (fr.f, -1.6), (fr.l, s * 1.4)]);
            h[2] = g[2] + 0.4;
            h
        };
        p.arm(r, k, hand, comb(&[(fr.f, -1.0), (fr.l, s * 0.5)]));
    }
    p
}

/// Lying on the back along the heading where it sat: the pelvis behind
/// the soles' point, the head further behind, legs forward on the ground,
/// arms along the sides; breathing slowly.
fn lie_back(b: &Body, r: &Rig, fr: Frame, t: f32) -> Pose {
    let g = units(b.pos);
    let breath = 0.05 * (TAU * t / (BREATH * 1.3)).sin();
    let mut p = Pose::new();
    let pelvis = comb(&[(g, 1.0), (fr.f, -1.5), (UP, 0.9)]);
    let back = Frame { f: mul(fr.f, -1.0), l: mul(fr.l, -1.0) };
    let torso = norm(add(back.f, mul(UP, 0.04)));
    p.upper(r, pelvis, torso, back, 0.0, 0.0, norm(add(back.f, mul(UP, 0.25))));
    p.0[CHEST][2] += breath;
    // `upper` put the left shoulder on the back frame's left: swap so the
    // left arm is on the body's left (lying face up, left is still `fr.l`).
    p.0.swap(L_SHOULDER, R_SHOULDER);
    p.hips(r, fr, 0.0);
    for k in 0..2 {
        let s = side(k);
        let mut foot = comb(&[(p.hip(k), 1.0), (fr.f, r.leg_reach() * 0.97), (fr.l, s * 0.4)]);
        foot[2] = g[2] + 0.45;
        p.leg(r, k, foot, comb(&[(UP, 1.0), (fr.l, s * 0.3)]));
    }
    for k in 0..2 {
        let s = side(k);
        let mut hand = comb(&[(p.shoulder(k), 1.0), (fr.f, r.arm_reach() * 0.85), (fr.l, s * 0.5)]);
        hand[2] = g[2] + 0.4;
        p.arm(r, k, hand, comb(&[(fr.l, s), (UP, 0.2)]));
    }
    p
}

/// How far out a take's hand is, 0 … 1 (as [`take`] draws it).
fn take_u(tk: &crate::eat::Taking, frac: f32) -> f32 {
    let tt = tk.tick as f32 + frac;
    let (n, g, back) = (tk.reach as f32, crate::eat::GRASP as f32, tk.back.max(1) as f32);
    if tt <= n { min_jerk(tt / n) } else if tt <= n + g { 1.0 } else { 1.0 - min_jerk((tt - n - g) / back) }
}

/// A take from the kneel: the hand out from the kneeling shoulder to the
/// cell's near face, `u` of the way (as [`take`]), and back.
fn reach_from(p: &mut Pose, b: &Body, r: &Rig, fr: Frame, u: f32, frac: f32, tk: &crate::eat::Taking) {
    let n = tk.reach as f32;
    let tt = tk.tick as f32 + frac;
    let k = tk.hand.min(1);
    let s = side(k);
    let sh = p.shoulder(k);
    let lo = units([tk.cell[0] * CELL, tk.cell[1] * CELL, tk.cell[2] * CELL]);
    let near = [0, 1, 2].map(|i| sh[i].clamp(lo[i], lo[i] + 1.0 / K));
    let target = add(near, mul(norm(sub(sh, near)), 0.3));
    let carrying = tt > n && b.hands[k].is_some();
    let home = if carrying { carry_hand(p, r, fr, k) } else { p.0[if k == 0 { L_HAND } else { R_HAND }] };
    let pole = norm(lerp(comb(&[(fr.f, -1.0), (fr.l, s * 0.4)]), comb(&[(UP, -0.4), (fr.l, s * 0.9), (fr.f, -0.3)]), u));
    p.arm(r, k, lerp(home, target, u), pole);
}

/// The way a lying body lies, given the world: of its facing and the eight
/// compass headings (the facing first, then the others nearest it), the
/// first where the body fits — its line from 9 units behind its soles'
/// point to 8.5 ahead, and the same lines 2 units to either side (hips,
/// shoulders), all open in the row it lies in — slid by the least it needs
/// (up to 9 units along, 3 across; drawn only: a body that fell against a
/// wall lies along it). Returns the frame and the slide (along, across),
/// units; nowhere fits: the facing, unslid.
fn lie_frame(b: &Body, w: &World, fr: Frame) -> (Frame, [f32; 2]) {
    let g = units(b.pos);
    let row = b.feet_cell()[2];
    let open_at = |p: V| {
        let c = { let c = cell_at(p); [c[0], c[1], row] };
        crate::ground::inside_xy(w, c[0], c[1]) && !crate::ground::firm(w, c)
    };
    let fits = |f: &Frame, sh: [f32; 2]| [-2.0f32, 0.0, 2.0].iter().all(|&side| {
        (-18..=17).all(|i| open_at(comb(&[(g, 1.0), (f.f, sh[0] + i as f32 * 0.5), (f.l, sh[1] + side)])))
    });
    let mut slides: Vec<[f32; 2]> = (-9..=9).flat_map(|a| (-3..=3).map(move |l| [a as f32, l as f32])).collect();
    slides.sort_by(|x, y| (x[0] * x[0] + x[1] * x[1]).total_cmp(&(y[0] * y[0] + y[1] * y[1])));
    let a0 = fr.f[1].atan2(fr.f[0]);
    let mut dirs: Vec<(f32, Frame)> = (0..8).map(|k| {
        let a = k as f32 * PI / 4.0;
        let d = (a - a0).rem_euclid(TAU);
        (d.min(TAU - d), frame_dir([a.cos(), a.sin(), 0.0]))
    }).collect();
    dirs.sort_by(|x, y| x.0.total_cmp(&y.0));
    std::iter::once(fr).chain(dirs.into_iter().map(|d| d.1))
        .find_map(|f| slides.iter().find(|&&sh| fits(&f, sh)).map(|&sh| (f, sh)))
        .unwrap_or((fr, [0.0, 0.0]))
}

/// Each biped joint's drawn radius, units: the largest bone end at it
/// (`fv_draw::Plan::bones`, shares of the figure's `size`).
fn joint_radii(size: f32) -> [f32; COUNT] {
    let mut r = [0.0f32; COUNT];
    for &(a, b, ra, rb, _) in Plan::Biped.bones() {
        r[a] = r[a].max(ra * size);
        r[b] = r[b].max(rb * size);
    }
    r
}

/// `p`, or the nearest place out of what is solid there: beside it, or on top
/// of it with 6 cm over it, up to 4 units off.
fn out_by_the_nearest(w: &World, p: V) -> V {
    let c = cell_at(p);
    if !crate::ground::firm(w, c) { return p }
    let mut best: Option<(f32, V)> = None;
    for (ax, dir) in [(2, 1i64), (0, -1), (0, 1), (1, -1), (1, 1)] {
        let Some(k) = (1..=span(4)).find(|&k| { let mut n = c; n[ax] += dir * k; !crate::ground::firm(w, n) }) else { continue };
        let face = (c[ax] + if dir > 0 { k } else { 1 - k }) as f32 / K;
        let mut q = p;
        q[ax] = face + dir as f32 * if ax == 2 { 0.6 } else { 0.02 };
        let far = (q[ax] - p[ax]).abs();
        if best.is_none_or(|b| far < b.0) { best = Some((far, q)) }
    }
    best.map_or(p, |b| b.1)
}

/// Keeps a lying body's joints out of the cells (render side): each joint
/// at least its radius above the support top under it (a joint up to two
/// units into the ground comes up through it), and, as a last resort, a
/// joint still inside a solid cell is moved out of it along the shortest
/// axis way to an open cell (up to 4 units).
fn out_of_solids(p: &mut Pose, w: &World, size: f32) {
    // (Grass is no obstacle.)
    let solid = crate::ground::firm;
    let open = |w: &World, c: [i64; 3]| !solid(w, c);
    let rad = joint_radii(size);
    for (j, v) in p.0.iter_mut().enumerate() {
        let c = cell_at(*v);
        // The support top: the first solid at or below the joint (climbing
        // up through at most two units of solid), its top face.
        let mut top = None;
        if solid(w, c) {
            if let Some(k) = (1..=span(2)).find(|&k| open(w, [c[0], c[1], c[2] + k])) { top = Some(c[2] + k) }
        } else if let Some(k) = (1..=span(3)).find(|&k| solid(w, [c[0], c[1], c[2] - k])) { top = Some(c[2] - k + 1) }
        if let Some(t) = top { v[2] = v[2].max(t as f32 / K + rad[j]) }
        // Last resort.
        let c = cell_at(*v);
        if solid(w, c) {
            // Where in its cell, in cells (0 … 1 along each axis).
            let f = [v[0] * K - c[0] as f32, v[1] * K - c[1] as f32, v[2] * K - c[2] as f32];
            let mut best: Option<(f32, usize, f32)> = None;
            for ax in 0..3 {
                for (dir, dist) in [(-1i64, f[ax]), (1, 1.0 - f[ax])] {
                    // The nearest open cell this way, up to 4 units on.
                    let Some(k) = (1..=span(4)).find(|&k| { let mut n = c; n[ax] += dir * k; open(w, n) }) else { continue };
                    let dist = dist + (k - 1) as f32;
                    if best.is_none_or(|b| dist < b.0) { best = Some((dist, ax, dir as f32)) }
                }
            }
            if let Some((dist, ax, dir)) = best { v[ax] += dir * (dist / K + 0.02) }
        }
    }
}

/// Climbing: facing the wall (`Climbing::into`), each hand and foot on its
/// hold (`climb::points`, which also moves the limb in the air and pats a
/// hold under test), the pelvis a little out from the wall over the middle
/// of the contacts, at the soles' height plus most of a leg; knees out to
/// the sides, elbows down. A hand with no hold reaches up; a foot with no
/// hold (one that slipped) hangs down the wall, the body sagging onto the
/// hands as far as the arms let it.
///
/// While a move looks (`Phase::Move`'s look), the head turns from one hold
/// the planner ranks (`climb::considering`, with a world) to the next,
/// ending on the one taken; while the limb travels and tests, at that
/// hold. A mantle has its own pose ([`mantle`]).
fn climb(b: &Body, w: Option<&World>, r: &Rig, fr: Frame, t: f32, c: &crate::climb::Climbing) -> Pose {
    use crate::climb::Phase;
    let g = units(b.pos);
    let fr = if c.into != [0, 0] { frame_dir([c.into[0] as f32, c.into[1] as f32, 0.0]) } else { fr };
    if let Phase::Mantle { t: mt, start, end } = c.phase { return mantle(b, w, r, fr, t, c, mt, start, end) }
    let mut pts: Vec<Option<V>> = crate::climb::points(c).iter().map(|p| p.map(units)).collect();
    // A foot coming from no hold (after a slip) swings up from where it hung.
    let hang = |k: usize, g: V| comb(&[(g, 1.0), (fr.l, side(k) * 1.0), (UP, -1.5), (fr.f, 0.3)]);
    if let Phase::Move { limb, from: None, t: mt, dur: [look, shift, reach], .. } = c.phase {
        let travel = reach - crate::climb::move_test(&c.phase);
        if limb >= 2 && mt > look + shift && mt - look - shift < travel {
            let k = min_jerk((mt - look - shift) as f32 / travel.max(1) as f32);
            let to = units(match c.phase { Phase::Move { to, .. } => to.at, _ => unreachable!() });
            pts[limb] = Some(lerp(hang(limb - 2, g), to, k));
        }
    }
    let on: Vec<V> = pts.iter().flatten().copied().collect();
    // Where the wall face is along the facing: the furthest foot contact
    // (feet are on the face), else the nearest contact (hands near the
    // top can be on the flat top, well back from the face); and the middle
    // of the contacts across it.
    let feet: Vec<f32> = pts[2..].iter().flatten().map(|p| dot(*p, fr.f)).collect();
    let (wall, across) = if on.is_empty() { (dot(g, fr.f) + 2.0, dot(g, fr.l)) } else {
        let wall = if feet.is_empty() { on.iter().map(|p| dot(*p, fr.f)).fold(f32::MAX, f32::min) } else { feet.iter().copied().fold(f32::MIN, f32::max) };
        (wall, on.iter().map(|p| dot(*p, fr.l)).sum::<f32>() / on.len() as f32)
    };
    let mut pelvis = add(mul(fr.f, wall - 2.5), mul(fr.l, across));
    pelvis[2] = g[2] + 0.82 * r.leg;
    // The head: at the hold being weighed, or the one going to.
    let head_at: Option<V> = match c.phase {
        Phase::Move { to, t: mt, dur: [look, ..], .. } if look > 0 => {
            let frac = t.fract();
            if mt < look {
                let mut list: Vec<V> = w.map_or(Vec::new(), |w| crate::climb::considering(b, c, w)).iter().filter(|h| **h != to).map(|h| units(h.at)).collect();
                list.truncate(3);
                list.push(units(to.at));
                let x = (mt as f32 + frac) * list.len() as f32 / look as f32;
                let i = (x.floor() as usize).min(list.len() - 1);
                let j = (i + 1).min(list.len() - 1);
                Some(lerp(list[i], list[j], smooth((x - i as f32 - 0.6) / 0.4)))
            } else { Some(units(to.at)) }
        }
        Phase::Move { to, .. } => Some(units(to.at)),
        _ => None,
    };
    let foot_off = pts[2..].iter().any(|p| p.is_none());
    let mut pose = Pose::new();
    let breath = 0.05 * (TAU * t / (BREATH * 0.6)).sin();
    let torso = norm(comb(&[(UP, 1.0), (fr.f, 0.18)]));
    let build = |pelvis: V, pose: &mut Pose| {
        let neck = add(add(pelvis, mul(torso, r.spine + r.neck)), mul(UP, breath));
        let head_dir = match head_at {
            Some(h) => norm(comb(&[(UP, 0.8), (norm(sub(h, neck)), 1.0)])),
            None => norm(comb(&[(UP, 1.0), (fr.f, -0.1)])),
        };
        pose.upper(r, pelvis, torso, fr, 0.0, breath, head_dir);
        pose.hips(r, fr, 0.0);
    };
    // The trunk out of the stone: a knob or ledge the hands are on can
    // stand out under the chest; lean the body out from the wall past it.
    if let Some(w) = w {
        let trunk = [PELVIS, CHEST, NECK, HEAD, L_SHOULDER, R_SHOULDER, L_HIP, R_HIP];
        for _ in 0..12 {
            let mut p = Pose::new();
            build(pelvis, &mut p);
            let hit = trunk.iter().any(|&j| crate::ground::firm(w, cell_at(p.0[j])))
                || (0..=4).any(|i| crate::ground::firm(w, cell_at(lerp(p.0[PELVIS], p.0[NECK], i as f32 / 4.0))));
            if !hit { break }
            pelvis = add(pelvis, mul(fr.f, -0.5 / K));
        }
    }
    build(pelvis, &mut pose);
    // Sagging onto the hands with a foot off, as far as both arms reach.
    if foot_off {
        for sag in [1.2f32, 0.9, 0.6, 0.3] {
            let low = add(pelvis, mul(UP, -sag));
            let mut p2 = Pose::new();
            build(low, &mut p2);
            if (0..2).all(|k| pts[k].is_none_or(|h| len(sub(h, p2.shoulder(k))) <= r.arm_reach() * 0.99)) { pose = p2; break }
        }
    }
    let g = [g[0], g[1], pose.0[PELVIS][2] - 0.82 * r.leg];
    for k in 0..2 {
        let s = side(k);
        let hand = pts[k].unwrap_or_else(|| comb(&[(pose.shoulder(k), 1.0), (UP, 3.5), (fr.f, 2.0)]));
        let arm_pole = comb(&[(fr.f, -0.6), (UP, -1.0), (fr.l, s * 0.6)]);
        let foot = pts[k + 2].map(|p| add(p, mul(UP, SOLE))).unwrap_or_else(|| if foot_off { hang(k, g) } else { comb(&[(g, 1.0), (fr.l, s * 1.2), (UP, SOLE)]) });
        let leg_pole = comb(&[(fr.f, -0.4), (fr.l, s), (UP, 0.3)]);
        // A hand or foot in a pocket (a hold on a recessed face) is drawn
        // at the pocket's mouth if the limb can't reach in clear of its lip.
        let (sh, el, hd) = if k == 0 { (L_SHOULDER, L_ELBOW, L_HAND) } else { (R_SHOULDER, R_ELBOW, R_HAND) };
        let (hp, kn, ft) = if k == 0 { (L_HIP, L_KNEE, L_FOOT) } else { (R_HIP, R_KNEE, R_FOOT) };
        let clear = |pose: &Pose, a: usize, m: usize, e: usize| w.is_none_or(|w| [(a, m), (m, e)].iter().all(|&(x, y)| {
            let (p, q) = (pose.0[x], pose.0[y]);
            let n = (len(sub(q, p)) / 0.25).ceil().max(1.0) as usize;
            (1..n).all(|i| !crate::ground::firm(w, cell_at(lerp(p, q, i as f32 / n as f32))))
        }));
        let (mut hand, mut foot) = (hand, foot);
        for _ in 0..8 {
            pose.arm(r, k, hand, arm_pole);
            if clear(&pose, sh, el, hd) { break }
            hand = add(hand, mul(fr.f, -0.25 / K));
        }
        // Each foot spot with the knee as usual, then out from the wall, then up.
        let poles = [leg_pole, comb(&[(fr.f, -1.0), (UP, 0.4), (fr.l, s * 0.4)]), comb(&[(UP, 1.0), (fr.f, -0.6), (fr.l, s * 0.6)])];
        for i in 0..24 {
            pose.leg(r, k, foot, poles[i % 3]);
            if clear(&pose, hp, kn, ft) { break }
            if i % 3 == 2 { foot = add(foot, mul(fr.f, -0.25 / K)) }
        }
    }
    pose
}

/// A mantle (`Phase::Mantle`, `t` of `climb::MANTLE_TICKS`, the soles
/// going from `start` to `end` on the top): the hands stay on the top's
/// lip and press while the body rises to it, the feet walking up the
/// face (0 … 0.45); then the left foot comes up over the lip onto the top,
/// the knee high, the hips over the lip (… 0.7); then the right foot comes
/// up beside it and the body stands up on the top, the hands letting go
/// (… 1). Both soles end on the top face, at `end`'s height, either side
/// of `end`: the standing pose the climb ends in.
#[allow(clippy::too_many_arguments)]
fn mantle(b: &Body, w: Option<&World>, r: &Rig, fr: Frame, t: f32, c: &crate::climb::Climbing, mt: u32, start: [i64; 3], end: [i64; 3]) -> Pose {
    let k = ((mt as f32 + t.fract()) / crate::climb::MANTLE_TICKS as f32).clamp(0.0, 1.0);
    let (s0, e) = (units(start), units(end));
    let top = e[2];
    let hands: Vec<V> = c.limbs[..2].iter().map(|h| h.map_or(e, |h| units(h.at))).collect();
    // The lip: the hands' line along the facing.
    let lip = hands.iter().map(|h| dot(*h, fr.f)).sum::<f32>() / 2.0;
    let across = |v: V| dot(v, fr.l);
    let mid_l = (across(hands[0]) + across(hands[1])) / 2.0;
    let at = |f: f32, l: f32, z: f32| add(add(mul(fr.f, f), mul(fr.l, l)), [0.0, 0.0, z]);
    let face = lip - 0.3;
    // Pelvis: from hanging off the hands, up to the lip, over it low, then up.
    let p0 = at(face - 2.5, mid_l, s0[2] + 0.82 * r.leg);
    let p1 = at(face - 1.4, mid_l, top + 0.15 * r.leg);
    let p2 = at(lip + 1.0, mid_l, top + 0.55 * r.leg);
    let p3 = at(dot(e, fr.f), across(e), top + r.leg - 0.12);
    let (pelvis, lean) = if k < 0.45 { (lerp(p0, p1, min_jerk(k / 0.45)), 0.18 + 0.5 * min_jerk(k / 0.45)) }
        else if k < 0.7 { (lerp(p1, p2, min_jerk((k - 0.45) / 0.25)), 0.68 - 0.2 * min_jerk((k - 0.45) / 0.25)) }
        else { (lerp(p2, p3, min_jerk((k - 0.7) / 0.3)), 0.48 - 0.46 * min_jerk((k - 0.7) / 0.3)) };
    let torso = norm(comb(&[(UP, 1.0), (fr.f, lean)]));
    let mut pose = Pose::new();
    pose.upper(r, pelvis, torso, fr, 0.0, 0.0, norm(comb(&[(UP, 1.0), (fr.f, 0.5)])));
    pose.hips(r, fr, 0.0);
    // Feet: on the face below the hips, then up onto the top.
    let stand = |j: usize| at(dot(e, fr.f), across(e) + side(j), top + SOLE);
    // A foot on the face: on its hold while the leg reaches it, then
    // walking up the face below the hips, out of any ledge in the way.
    let hips = [pose.hip(0), pose.hip(1)];
    let on_face = |j: usize| {
        let hold = c.limbs[2 + j].map_or(add(s0, mul(fr.l, side(j))), |h| units(h.at));
        let hip = hips[j];
        let clear = |q: V| w.is_none_or(|w| !crate::ground::firm(w, cell_at(q)));
        // The leg's line from the hip clear of the stone (a ledge between).
        let line = |q: V| { let n = (len(sub(q, hip)) / 0.25).ceil().max(1.0) as usize; (1..n).all(|i| clear(lerp(hip, q, i as f32 / n as f32))) };
        let on_hold = add(hold, mul(UP, SOLE));
        if len(sub(on_hold, hip)) <= r.leg_reach() && line(on_hold) { return on_hold }
        let z = hold[2].max(pelvis[2] - 0.9 * r.leg_reach()).min(top - 0.6);
        let mut p = at(dot(hold, fr.f).min(face - 0.1), across(pelvis) + side(j) * 1.1, z + SOLE);
        // Out from the wall until the foot, a sole under it and the leg are clear.
        for _ in 0..span(6) {
            if clear(p) && clear(add(p, mul(UP, -SOLE))) && clear(add(p, mul(UP, 0.5))) && line(p) { break }
            p = add(p, mul(fr.f, -0.5 / K));
        }
        p
    };
    let knee_up = |j: usize, u: f32| {
        // Up the face, over the lip (clear of it), down onto the top.
        let a = on_face(j);
        let b = stand(j);
        let over = at(lip + 0.4, across(b), top + 1.2);
        if u < 0.5 { lerp(a, over, min_jerk(u / 0.5)) } else { lerp(over, b, min_jerk((u - 0.5) / 0.5)) }
    };
    let foot = |j: usize| -> V {
        let (a, z) = if j == 0 { (0.45, 0.7) } else { (0.7, 0.92) };
        if k < a { on_face(j) } else if k < z { knee_up(j, (k - a) / (z - a)) } else { stand(j) }
    };
    for j in 0..2 {
        let s = side(j);
        // Knees out from the wall while the feet are on its face, forward over the top after.
        let on_wall = k < if j == 0 { 0.45 } else { 0.7 };
        let pole = comb(&[(fr.f, if on_wall { -1.0 } else { 1.0 }), (fr.l, s * 0.3), (UP, 0.3)]);
        // Over the lip clear of its corner: a leg that would cut it lifts higher.
        let (hp, kn, ft) = if j == 0 { (L_HIP, L_KNEE, L_FOOT) } else { (R_HIP, R_KNEE, R_FOOT) };
        let mut f = foot(j);
        let up_pole = comb(&[(UP, 1.0), (fr.f, -0.5), (fr.l, s * 0.3)]);
        for i in 0..20 {
            // Each foot spot tried with the knee forward, then the knee up and out.
            pose.leg(r, j, f, if i % 2 == 0 { pole } else { up_pole });
            let cut = w.is_some_and(|w| [(hp, kn), (kn, ft)].iter().any(|&(x, y)| {
                let (p, q) = (pose.0[x], pose.0[y]);
                let n = (len(sub(q, p)) / 0.25).ceil().max(1.0) as usize;
                (0..=n).any(|i| crate::ground::firm(w, cell_at(lerp(p, q, i as f32 / n as f32))))
            }));
            if !cut { break }
            if i % 2 == 1 { f = add(f, if on_wall { mul(fr.f, -0.25 / K) } else { mul(UP, 0.25 / K) }) }
        }
        // Hands press on the lip until the second foot is up, then hang.
        let hand = if k < 0.85 { hands[j] } else {
            let hang = comb(&[(pose.shoulder(j), 1.0), (UP, -0.95 * r.arm_reach()), (fr.l, s * 0.1)]);
            lerp(hands[j], hang, min_jerk((k - 0.85) / 0.15))
        };
        pose.arm(r, j, hand, comb(&[(fr.f, -1.0), (UP, 0.6), (fr.l, s * 0.5)]));
    }
    let _ = b;
    pose
}

/// Eating (`eat`): the food hand rests in front of the chest holding the
/// food; for each bite it rises to the mouth on `eat::hand_at_mouth`'s
/// minimum-jerk curve (here at the frame's fraction of a tick), the elbow
/// swinging up, out and forward, and the head dips forward to meet it.
/// While a bite is chewed the head nods with every chew (`eat::jaw`).
fn eat(b: &Body, r: &Rig, fr: Frame, t: f32, frac: f32, e: &crate::eat::Eating) -> Pose {
    use crate::eat::{AT_MOUTH, REACH};
    let tt = e.tick as f32 + frac;
    let (n, m) = (REACH as f32, AT_MOUTH as f32);
    let up = if tt <= n { min_jerk(tt / n) } else if tt <= n + m { 1.0 } else { 1.0 - min_jerk((tt - n - m) / n) };
    let jaw = crate::eat::jaw(e) as f32 / 1000.0;
    let mut pose = posture(b, r, fr, t, 0.0, 0.45 * up);
    let k = e.hand.min(1);
    let s = side(k);
    // The chin works: the head drops and comes forward a little each chew.
    pose.0[HEAD] = comb(&[(pose.0[HEAD], 1.0), (UP, -0.45 * jaw), (fr.f, 0.2 * jaw)]);
    let mouth = comb(&[(pose.0[HEAD], 1.0), (fr.f, 1.0), (UP, -0.45), (fr.l, s * 0.1)]);
    // The hand comes up just in front of and below the mouth, the elbow
    // raised forward, so the forearm points up and back at the mouth and
    // what it holds (drawn past the hand along the forearm) is at the lips.
    let at_mouth = comb(&[(mouth, 1.0), (fr.f, 0.9), (UP, -0.6), (fr.l, s * 0.3)]);
    let rest = comb(&[(pose.0[CHEST], 1.0), (fr.f, 2.4), (UP, -0.7), (fr.l, s * 0.7)]);
    let pole = norm(lerp(comb(&[(UP, -1.0), (fr.f, -0.5), (fr.l, s * 0.6)]), comb(&[(fr.f, 1.0), (UP, 0.5), (fr.l, s * 0.6)]), up));
    pose.arm(r, k, lerp(rest, at_mouth, up), pole);
    let o = 1 - k;
    if b.hands[o].is_some() { pose.arm(r, o, carry_hand(&pose, r, fr, o), carry_pole(fr, o)) }
    pose
}

/// How far behind the water's edge a drinker's soles are to be for its knees to
/// come down on the bank, µm: its feet go back that far as it kneels.
const KNEES_BACK: i64 = 200_000;

/// Drinking (`drink`): kneeling at the water, both hands cupped, down into it
/// and up to the mouth every other mouthful.
fn drink(b: &Body, r: &Rig, fr: Frame, t: f32, frac: f32, d: &crate::drink::Drinking) -> Pose {
    use crate::drink::Stage;
    let eased = min_jerk(((d.t as f32 + frac) / 8.0).min(1.0));
    // How far up the hands are, and how much they are at it (not at rest).
    let (up, at) = match d.stage {
        Stage::Down => (0.0, 0.0),
        Stage::Drink => (0.5 - 0.5 * (TAU * (d.t as f32 + frac) / (2 * crate::drink::GULP) as f32).cos(), eased),
        // From the last mouthful: at the mouth after an odd one.
        Stage::Up => { let full = crate::drink::mouthful(b); (((d.mass + full - 1) / full % 2) as f32, 1.0 - eased) }
    };
    // Leaning down to scoop, back a little to drink. (Its feet go back as it
    // kneels, so its knees come down where they stood, on the ground that
    // bears it, not out over the water: `kneel_both` has them ahead.)
    let mut back = b.clone();
    // How far off the water is already.
    let gap = [0, 1].map(|k| { let lo = d.cell[k] * CELL; (b.pos[k] - b.pos[k].clamp(lo, lo + CELL)) as f32 });
    let go = (KNEES_BACK - gap[0].hypot(gap[1]) as i64).max(0);
    for k in 0..2 { back.pos[k] -= b.facing[k] * go / 1000 }
    let mut p = stand(b, r, fr, t).blend_rigid(&kneel_both(&back, r, fr, t, 0.85 - 0.55 * up), min_jerk(d.low(frac)), r);
    if at == 0.0 { return p }
    let mouth = comb(&[(p.0[HEAD], 1.0), (fr.f, 1.0), (UP, -1.0)]);
    // Into the water 6 cm from its near edge and 4 cm under the cell's top,
    // whatever the size of a cell.
    let near = [0, 1].map(|k| b.pos[k].clamp(d.cell[k] * CELL, d.cell[k] * CELL + CELL) + b.facing[k] * 60);
    let c = units([near[0], near[1], (d.cell[2] + 1) * CELL - 40_000]);
    for k in 0..2 {
        let s = side(k);
        let rest = p.0[if k == 0 { L_HAND } else { R_HAND }];
        let hand = lerp(rest, add(lerp(c, mouth, up), mul(fr.l, s * 0.4)), at);
        p.arm(r, k, hand, comb(&[(UP, -1.0), (fr.l, s * 0.5), (fr.f, -0.2)]));
    }
    p
}

/// Taking (`eat::Taking`): the body turns to the cell over `eat::TURN`
/// ticks; the hand goes out to the cell's near face on a minimum-jerk path
/// (the body stooping, hips back and knees bent, as far as the target
/// needs: a target below the reach of the standing shoulder), closes on it,
/// and comes back to hang, or to carry what it took.
fn take(b: &Body, r: &Rig, t: f32, frac: f32, tk: &crate::eat::Taking) -> Pose {
    use crate::eat::{GRASP, TURN};
    let tt = tk.tick as f32 + frac;
    // The turn, the short way round.
    let (a0, a1) = ((tk.from[1] as f32).atan2(tk.from[0] as f32), (b.facing[1] as f32).atan2(b.facing[0] as f32));
    let mut da = a1 - a0;
    while da > PI { da -= TAU }
    while da < -PI { da += TAU }
    let a = a0 + da * min_jerk(tt / TURN as f32);
    let fr = frame_dir([a.cos(), a.sin(), 0.0]);
    let (n, g, back) = (tk.reach as f32, GRASP as f32, tk.back.max(1) as f32);
    let u = if tt <= n { min_jerk(tt / n) } else if tt <= n + g { 1.0 } else { 1.0 - min_jerk((tt - n - g) / back) };
    let k = tk.hand.min(1);
    let s = side(k);
    // The cell's near face, from the standing shoulder; the hand just
    // outside it, so what it closes on is at the face.
    let lo = units([tk.cell[0] * CELL, tk.cell[1] * CELL, tk.cell[2] * CELL]);
    let sh0 = posture(b, r, fr, t, 0.0, 0.0).shoulder(k);
    let near = [0, 1, 2].map(|i| sh0[i].clamp(lo[i], lo[i] + 1.0 / K));
    let target = add(near, mul(norm(sub(sh0, near)), 0.3));
    // How far it must stoop for the shoulder to bring the hand there.
    let need = (0..=20).map(|i| i as f32 / 20.0)
        .find(|&q| len(sub(posture(b, r, fr, t, q, 0.0).shoulder(k), target)) <= 0.93 * r.arm_reach())
        .unwrap_or(1.0);
    let mut pose = posture(b, r, fr, t, need * u, 0.25 * u);
    let carrying = tt > n && b.hands[k].is_some();
    let home = if carrying { carry_hand(&pose, r, fr, k) } else { pose.0[if k == 0 { L_HAND } else { R_HAND }] };
    let pole = norm(lerp(if carrying { carry_pole(fr, k) } else { comb(&[(fr.f, -1.0), (fr.l, s * 0.4)]) }, comb(&[(UP, -0.4), (fr.l, s * 0.9), (fr.f, -0.3)]), u));
    pose.arm(r, k, lerp(home, target, u), pole);
    let o = 1 - k;
    if b.hands[o].is_some() { pose.arm(r, o, carry_hand(&pose, r, fr, o), carry_pole(fr, o)) }
    pose
}

/// Two-body acts (`joint`).
#[allow(clippy::too_many_arguments)]
fn joint(b: &Body, w: Option<&World>, r: &Rig, fr: Frame, t: f32, frac: f32, j: &crate::joint::Joint, partner: Option<&Body>) -> (Pose, Hint, u8) {
    use crate::joint::Role;
    let anchor = units(j.anchor);
    match j.role {
        Role::Hug => {
            // Face the partner (or the anchor), hands on their back.
            let to = match partner { Some(o) => sub(units(o.pos), units(b.pos)), None => sub(anchor, units(b.pos)) };
            let fr = if to[0].abs() + to[1].abs() > 0.1 { frame_dir(to) } else { fr };
            let mut pose = stand(b, r, fr, t);
            // Lean in a little.
            let lean = mul(fr.f, 0.4);
            for i in [CHEST, NECK, HEAD, L_SHOULDER, R_SHOULDER] { pose.0[i] = add(pose.0[i], lean) }
            let their_chest = match partner { Some(o) => comb(&[(units(o.pos), 1.0), (UP, 0.7 * o.build.height as f32 / UNIT as f32)]), None => add(anchor, mul(fr.f, 1.2)) };
            // One arm high, one low, the hands either side of their spine.
            let high = (b.id % 2) as usize;
            for k in 0..2 {
                let s = side(k);
                let hand = comb(&[(their_chest, 1.0), (fr.f, 1.1), (fr.l, s * 0.7), (UP, if k == high { 1.0 } else { -1.2 })]);
                pose.arm(r, k, hand, comb(&[(fr.l, s), (UP, -0.4), (fr.f, -0.3)]));
            }
            (pose, Hint::Stand, 0)
        }
        Role::Carrier => {
            let (mut pose, hint, ph) = carrier_base(b, w, r, fr, t, frac, j);
            let rise = min_jerk((j.rise as f32 / crate::joint::CARRY_RISE as f32).clamp(0.0, 1.0));
            // While lifting, the hands start low in front (under the
            // partner) and come up: the near (left) arm across the back of
            // the carried legs, the other back to swinging free.
            let low = comb(&[(pose.0[PELVIS], 1.0), (fr.f, 2.2)]);
            let hold = match partner {
                Some(c) => thigh_hold(&draped(&pose, &Rig::of(&c.build), fr, t), fr),
                None => comb(&[(pose.shoulder(0), 1.0), (fr.f, 1.6), (UP, -0.8)]),
            };
            pose.arm(r, 0, lerp(add(low, mul(fr.l, 0.8)), hold, rise), comb(&[(UP, -1.0), (fr.l, 1.0)]));
            let free = pose.0[R_HAND];
            pose.arm(r, 1, lerp(sub(low, mul(fr.l, 0.8)), free, rise), comb(&[(fr.f, -1.0), (fr.l, -0.4)]));
            (pose, hint, ph)
        }
        Role::Carried => {
            let rise = min_jerk((j.rise as f32 / crate::joint::CARRY_RISE as f32).clamp(0.0, 1.0));
            // Where it stands before the lift (and after the set-down): where
            // it stood (`Joint::from`), or, lowering, just in front of the
            // carrier, where `joint` sets it down.
            let mut on_ground = b.clone();
            on_ground.feet = [None, None];
            let Some(c) = partner else { return (stand(b, r, fr, t), Hint::Rest, 0) };
            let cf = frame_of(c.facing);
            on_ground.pos = if j.stage == crate::joint::Stage::Lower {
                [c.pos[0] + c.facing[0] * 400, c.pos[1] + c.facing[1] * 400, c.pos[2]]
            } else { j.from };
            let start = stand(&on_ground, r, fr, t);
            let Mode::Joint(cj) = &c.mode else { return (start, Hint::Rest, 0) };
            let cr = Rig::of(&c.build);
            let (carrier, _, _) = carrier_base(c, w, &cr, cf, t, frac, cj);
            (start.blend(&draped(&carrier, r, cf, t), rise), Hint::Rest, 0)
        }
    }
}

/// A carrier's pose before its arms are placed: walking or standing,
/// leaning a little forward under the load (rotated rigidly about the
/// pelvis, so every bone keeps its length).
#[allow(clippy::too_many_arguments)]
fn carrier_base(b: &Body, w: Option<&World>, r: &Rig, fr: Frame, t: f32, frac: f32, j: &crate::joint::Joint) -> (Pose, Hint, u8) {
    let walking = b.vel[0] != 0 || b.vel[1] != 0;
    let (mut pose, hint, ph) = if walking { walk(b, w, r, fr, j.speed.max(1), frac) } else { (stand(b, r, fr, t), Hint::Stand, 0) };
    let lean = 0.14 * (j.rise as f32 / crate::joint::CARRY_RISE as f32).clamp(0.0, 1.0);
    let (s, c) = lean.sin_cos();
    let p = pose.0[PELVIS];
    for i in [CHEST, NECK, HEAD, L_SHOULDER, L_ELBOW, L_HAND, R_SHOULDER, R_ELBOW, R_HAND] {
        let v = sub(pose.0[i], p);
        let (a, z) = (dot(v, fr.f), v[2]);
        let rest = sub(v, add(mul(fr.f, a), mul(UP, z)));
        pose.0[i] = comb(&[(p, 1.0), (rest, 1.0), (fr.f, a * c + z * s), (UP, z * c - a * s)]);
    }
    (pose, hint, ph)
}

/// A fireman's carry: the carried body (rig `r`) draped at the hips over
/// the carrier's left shoulder, its belly on it: chest, head and arms
/// hanging down the carrier's back, thighs and shins down its front. `cf` is the
/// carrier's frame.
fn draped(carrier: &Pose, r: &Rig, cf: Frame, t: f32) -> Pose {
    let sh = carrier.shoulder(0);
    let mut d = Pose::new();
    // The pelvis on top of the shoulder, a little behind the neck line
    // (the belly's and the shoulder's thickness above the joint).
    let pelvis = comb(&[(sh, 1.0), (UP, 1.1), (cf.f, -0.35), (cf.l, -0.15)]);
    // Chest, neck and head hang down the carrier's back, nearly straight
    // down (clear of the back), the head about the carrier's buttocks.
    let sway = 0.04 * (t * 0.4).sin();
    let torso = norm(comb(&[(cf.f, -0.4), (UP, -1.0), (cf.l, 0.05 + sway)]));
    // Face down: its left is the carrier's right.
    let back = Frame { f: mul(cf.f, -1.0), l: mul(cf.l, -1.0) };
    d.upper(r, pelvis, torso, back, 0.0, 0.0, norm(comb(&[(torso, 1.0), (cf.f, 0.15)])));
    d.hips(r, back, 0.0);
    for k in 0..2 {
        // Thighs down the carrier's front from the shoulder, forward and
        // down over the chest; knees bent about its belly; shins hanging.
        let knee = comb(&[(d.hip(k), 1.0), (cf.f, r.thigh * 0.5), (UP, -r.thigh * 0.87)]);
        let foot = comb(&[(knee, 1.0), (cf.f, r.shin * 0.12), (UP, -r.shin * 0.99)]);
        d.leg(r, k, foot, comb(&[(cf.f, 1.0), (UP, 0.3)]));
        // Arms hanging down the carrier's back toward the ground, a little
        // bent, swaying.
        let hand = comb(&[(d.shoulder(k), 1.0), (UP, -r.arm_reach() * 0.9), (cf.f, -0.5 + 0.15 * (t * 0.4 + k as f32).sin())]);
        d.arm(r, k, hand, mul(cf.f, -1.0));
    }
    d
}

/// Where the carrier's near hand holds the carried legs: on the back of
/// the thighs (their front-facing side, since it lies face down), near
/// the knees, the arm round the outside of the legs.
fn thigh_hold(d: &Pose, cf: Frame) -> V {
    let hips = mul(add(d.0[L_HIP], d.0[R_HIP]), 0.5);
    let knees = mul(add(d.0[L_KNEE], d.0[R_KNEE]), 0.5);
    comb(&[(lerp(hips, knees, 0.8), 1.0), (cf.f, 0.8)])
}

// ── Quadrupeds ───────────────────────────────────────────────────────────

/// A quadruped's proportions in units.
#[derive(Copy, Clone, Debug)]
pub struct QRig {
    /// Hip height.
    pub leg: f32,
    /// Hip joint to shoulder joint.
    pub body: f32,
    /// Leg bones: top to knee (stifle or elbow), knee to hock (or wrist),
    /// hock to foot (the cannon). For deer and foxes the same fore and hind
    /// (`hind`, `fore` hold them per pair).
    pub upper: f32,
    pub lower: f32,
    pub cannon: f32,
    pub neck: f32,
    pub head: f32,
    pub snout: f32,
    pub tail: f32,
    /// Each foot out from the midline.
    pub half_width: f32,
    /// Each pair's bones, top to bottom.
    pub hind: [f32; 3],
    pub fore: [f32; 3],
    /// A hare ([`is_hare`]): long hind legs, long flat hind feet.
    pub hare: bool,
}

/// Whether a quadruped is drawn as a hare: its gait ladder starts with a
/// hop (`Build::HARE`).
pub fn is_hare(q: &crate::body::Quad) -> bool { q.ladder.rungs()[0].kind == GaitKind::Hop }

impl QRig {
    pub fn of(b: &Build, q: &crate::body::Quad) -> QRig {
        let leg = b.leg as f32 / UNIT as f32;
        let body = q.body as f32 / UNIT as f32;
        let (upper, lower, cannon) = (0.40 * leg, 0.36 * leg, 0.30 * leg);
        let hw = q.half_width as f32 / UNIT as f32;
        if is_hare(q) {
            // Femur 115 mm, tibia 137 mm (Williams et al. 2007), hind foot
            // ~130 mm of its ~150 mm to the hock; forelegs ~0.25 m [U].
            return QRig {
                leg, body, upper, lower, cannon, neck: 0.32 * body, head: 0.30 * body, snout: 0.16 * body, tail: 0.18 * body,
                half_width: hw, hind: [1.15, 1.37, 1.30], fore: [0.36 * leg, 0.42 * leg, 0.26 * leg], hare: true,
            };
        }
        QRig {
            leg, body, upper, lower, cannon,
            neck: 0.55 * body, head: 0.22 * body, snout: 0.20 * body, tail: 0.45 * body,
            half_width: hw, hind: [upper, lower, cannon], fore: [upper, lower, cannon], hare: false,
        }
    }
}

const QSOLE: f32 = 0.1;

/// How a quadruped's skeleton is shaped over its feet (for
/// [`quad_assemble`]): a bob (units), a spine flex (radians, gallop; or
/// pitch with `falling`), a nod (units the head drops), how far down lying
/// (0 standing … 1 on the ground), and whole parts placed outright.
#[derive(Copy, Clone, Debug, Default)]
struct Look {
    bob: f32,
    flex: f32,
    nod: f32,
    lie: f32,
    /// How far down the hindquarters are, if not as far as the front.
    haunch: Option<f32>,
    /// Hips and shoulders.
    spine: Option<(V, V)>,
    /// Neck, head, snout.
    head: Option<[V; 3]>,
    /// Tail root, middle, tip.
    tail: Option<[V; 3]>,
}

/// Settling progress of a posture, 0 … 1 (minimum-jerk).
fn settle(t: u32, of: u32, frac: f32) -> f32 {
    if t >= of { 1.0 } else { min_jerk((t as f32 + frac) / of.max(1) as f32) }
}

fn lerp3(a: [V; 3], b: [V; 3], k: f32) -> [V; 3] { [lerp(a[0], b[0], k), lerp(a[1], b[1], k), lerp(a[2], b[2], k)] }

/// A head down to the ground in front: neck, head, snout, the snout just
/// over `ground_z` (or at `to`, if given).
fn head_down(r: &QRig, fr: Frame, shoulders: V, ground_z: f32, to: Option<V>) -> [V; 3] {
    let n = add(shoulders, mul(norm(comb(&[(fr.f, 0.75), (UP, -0.66)])), r.neck));
    let h = add(n, mul(norm(comb(&[(fr.f, 0.3), (UP, -1.0)])), r.head));
    let s = add(h, mul(norm(comb(&[(fr.f, 0.25), (UP, -1.0)])), r.snout));
    let want = to.unwrap_or([s[0], s[1], ground_z + 0.05]);
    // Move the head so the snout meets the ground point, the neck taking
    // half of it.
    let d = sub(want, s);
    [add(n, mul(d, 0.5)), add(h, d), want]
}

/// A quadruped's figure: `fv_draw::Plan::Quadruped`, 25 joints (module docs).
fn quad_figure(b: &Body, w: Option<&World>, q: &crate::body::Quad, tick: u64, frac: f32) -> Figure {
    let r = QRig::of(&b.build, q);
    let fr = frame_turning(b, frac);
    let t = tick as f32 + frac;
    let flying = crate::wild::flying(b);
    let moving = matches!(b.mode, Mode::Walk { .. } | Mode::Fall { .. }) || flying;
    let g0 = add(units(b.pos), if moving { beyond(b, frac) } else { eased(b, frac) });
    // The tops of the legs, at ground level for now: LH, LF, RH, RF.
    let top_xy = |k: usize| {
        let along = if k == LF || k == RF { r.body * 0.5 } else { -r.body * 0.5 };
        let across = if k == LH || k == LF { r.half_width } else { -r.half_width };
        comb(&[(g0, 1.0), (fr.f, along), (fr.l, across)])
    };
    let planted = |k: usize| b.foot(k).map(|p| units(p.at)).unwrap_or_else(|| top_xy(k));
    let mut feet = [[0.0f32; 3]; 4];
    let mut look = Look::default();
    let mut hint = Hint::Stand;
    let mut phase = 0u8;
    match &b.mode {
        Mode::Walk { speed, .. } => {
            let g = &b.gait;
            let pf = crate::walk::GAIT_P as f32;
            let cyc = (g.cycle as f32 + g.step as f32 * frac) / pf;
            let duty = (g.duty as f32 / pf).clamp(0.05, 0.95);
            let stride = crate::walk::stride_for(q, crate::walk::pace(b, *speed), b.build.leg) as f32 / UNIT as f32;
            let run = !g.kind.walking();
            for k in 0..4 {
                let u = (cyc - g.offsets[k] as f32 / pf).rem_euclid(1.0);
                let top = top_xy(k);
                // The way it steps: on, and round as the body turns.
                let on = { let (a, c) = crate::walk::hip(q, k); crate::walk::reach(b, a, c).map(|q| q as f32 / 1000.0) };
                let on = comb(&[(fr.f, on[0]), (fr.l, on[1])]);
                let ground = |p: V| { let mut p = p; p[2] = ground_z(w, b, p); p };
                // Where it stands, or lifted from: not where it stands once it
                // has come down since the tick (it is planted at the next).
                let landed = u < duty && !crate::walk::foot_phase(g, k).1;
                let planted = b.foot(k).filter(|_| !landed).map(|p| units(p.at));
                feet[k] = if u < duty {
                    planted.unwrap_or_else(|| ground(comb(&[(top, 1.0), (on, (duty * 0.5 - u) * stride)])))
                } else {
                    // Swing: from where it lifted to where it will land.
                    let sw = (u - duty) / (1.0 - duty);
                    // (At a gallop a foot can come down and lift again between
                    // two ticks, and is planted nowhere: then it lifted from
                    // where it would have, not from a stride before.)
                    let lifted = comb(&[(top, 1.0), (on, -(duty * 0.5 + u - duty) * stride)]);
                    let from = planted.filter(|p| dot(sub(*p, lifted), on) > -0.5 * stride).unwrap_or_else(|| ground(lifted));
                    let to = ground(comb(&[(top, 1.0), (on, ((1.0 - sw) * (1.0 - duty) + duty * 0.5) * stride)]));
                    let mut p = lerp(from, to, smooth(sw));
                    p[2] = from[2] + (to[2] - from[2]) * smooth(sw * 1.4 - 0.2) + (if run { 0.3 } else { 0.2 }) * r.leg * (PI * sw).sin();
                    // Never through the ground under it.
                    if w.is_some() { p[2] = p[2].max(ground(p)[2]) }
                    p
                };
            }
            let a = TAU * 2.0 * cyc;
            look.bob = if run { 0.05 } else { 0.02 } * r.leg * a.cos();
            look.nod = if run { 0.04 } else { 0.08 } * r.neck * a.sin();
            hint = match g.kind { GaitKind::Walk => Hint::Walk, GaitKind::Hop => Hint::Hop, _ => Hint::Run };
            if !matches!(g.kind, GaitKind::Walk | GaitKind::Trot | GaitKind::Pace) { look.flex = 0.12 * (TAU * cyc).sin() }
            phase = (cyc.rem_euclid(1.0) * 255.0) as u8;
        }
        Mode::Fall { .. } => {
            let mut p = g0;
            p[2] -= 0.5 * crate::units::G as f32 / UNIT as f32 * frac * frac;
            for k in 0..4 {
                let kick = (t * 1.2 + k as f32 * 1.7).sin();
                feet[k] = comb(&[(top_xy(k), 1.0), (UP, p[2] - g0[2] + 0.15 * r.leg), (fr.f, 0.3 * r.leg * kick)]);
            }
            return quad_assemble(b, &r, fr, p, feet, &look, Hint::Alert, 0, t);
        }
        Mode::Lie { ticks } => {
            hint = Hint::Rest;
            let up = 1.0 - (*ticks as f32 - frac) / GET_UP;
            look.lie = 1.0 - min_jerk(up.clamp(0.0, 1.0));
            for k in 0..4 { feet[k] = planted(k) }
        }
        Mode::Drink(_) | Mode::Graze(_) => {
            // Head down to the water (or to the leaf), the snout working a little in it.
            let (z, low) = match &b.mode { Mode::Drink(d) => (d.cell[2], d.low(frac)), Mode::Graze(g) => (g.cell[2], g.low(frac)), _ => unreachable!() };
            hint = Hint::Graze;
            for k in 0..4 { feet[k] = planted(k) }
            let sp = quad_spine(b, &r, fr, g0, &feet, &look);
            let mut hd = head_down(&r, fr, sp.1, z as f32 / K, None);
            match &b.mode {
                Mode::Graze(g) => {
                    // Each mouthful at its own spot along the grass, and a tug as it comes
                    // away; the jaw works in between.
                    let (fore, side, up) = g.mouth(crate::graze::mouthful(b), frac);
                    let go = mul(comb(&[(fr.f, fore), (fr.l, side), (UP, up)]), r.head);
                    hd[1] = add(hd[1], mul(go, 0.7));
                    hd[2] = add(hd[2], go);
                }
                _ => hd[2][2] += 0.03 * (t * 1.9).sin(),
            }
            look.head = Some(lerp3(quad_head(&r, fr, sp.1, &sp, &look), hd, min_jerk(low)));
        }
        Mode::Eat(_) => {
            hint = Hint::Graze;
            for k in 0..4 { feet[k] = planted(k) }
            look.nod = -0.9 * r.neck + 0.05 * r.neck * (t * 0.7).sin();
        }
        Mode::Posture(p) => {
            use crate::wild::Posture as P;
            for k in 0..4 { feet[k] = planted(k) }
            let k = settle(p.t, p.posture.settle_ticks(), frac);
            let ground = feet[LF][2].min(feet[RF][2]);
            match p.posture {
                P::Graze => {
                    hint = Hint::Graze;
                    let (_, sh) = quad_spine(b, &r, fr, g0, &feet, &look);
                    let mut hd = head_down(&r, fr, sh, ground, None);
                    // Nibbling: the snout works a little over the grass.
                    hd[2] = add(hd[2], comb(&[(fr.f, 0.03 * (t * 0.9).sin()), (fr.l, 0.04 * (t * 0.37).sin())]));
                    look.head = Some(lerp3(quad_head(&r, fr, sh, &quad_spine(b, &r, fr, g0, &feet, &look), &look), hd, k));
                }
                P::Alert => {
                    hint = Hint::Alert;
                    let sp = quad_spine(b, &r, fr, g0, &feet, &look);
                    let spine = norm(sub(sp.1, sp.0));
                    let n = add(sp.1, mul(norm(comb(&[(spine, 0.2), (UP, 1.0)])), r.neck * 1.05));
                    let h = add(n, mul(norm(comb(&[(fr.f, 1.0), (UP, 0.1)])), r.head));
                    let s = add(h, mul(norm(comb(&[(fr.f, 1.0), (UP, -0.3)])), r.snout));
                    look.head = Some(lerp3(quad_head(&r, fr, sp.1, &sp, &look), [n, h, s], k));
                }
                P::Bedded | P::Crouch => {
                    // (Resting once it is down: a picture of a resting animal
                    // is its look lying still.)
                    if p.posture == P::Crouch || p.settled() { hint = Hint::Rest }
                    look.lie = if p.posture == P::Crouch { 0.85 } else { 1.0 } * k;
                    // A roe goes down front end first: the nose to the
                    // ground, onto its knees, then the hindquarters.
                    let (mut k, mut nose) = (k, 0.0);
                    if p.posture == P::Bedded {
                        let at = ((p.t as f32 + frac) / p.posture.settle_ticks() as f32).min(1.0);
                        let from = |a: f32, z: f32| min_jerk(((at - a) / (z - a)).clamp(0.0, 1.0));
                        look.lie = from(0.12, 0.6);
                        look.haunch = Some(from(0.45, 1.0));
                        nose = from(0.0, 0.35) * (1.0 - from(0.5, 1.0));
                        k = from(0.5, 1.0);
                    }
                    let sp = quad_spine(b, &r, fr, g0, &feet, &look);
                    let tuck = if p.posture == P::Crouch {
                        // Pressed flat, head low and forward along the ground.
                        let n = add(sp.1, mul(norm(comb(&[(fr.f, 0.9), (UP, 0.15)])), r.neck * 0.8));
                        let h = add(n, mul(norm(comb(&[(fr.f, 1.0), (UP, -0.25)])), r.head));
                        [n, h, add(h, mul(norm(comb(&[(fr.f, 1.0), (UP, -0.45)])), r.snout))]
                    } else {
                        // A roe bedded: neck up, head level.
                        let n = add(sp.1, mul(norm(comb(&[(fr.f, 0.35), (UP, 0.9)])), r.neck));
                        let h = add(n, mul(norm(comb(&[(fr.f, 1.0), (UP, 0.05)])), r.head));
                        [n, h, add(h, mul(norm(comb(&[(fr.f, 1.0), (UP, -0.35)])), r.snout))]
                    };
                    let stand = Look { lie: 0.0, haunch: None, ..look };
                    let sp0 = quad_spine(b, &r, fr, g0, &feet, &stand);
                    let head = lerp3(quad_head(&r, fr, sp0.1, &sp0, &stand), tuck, k);
                    // (Low, not down to graze: two thirds of the way.)
                    look.head = Some(lerp3(head, head_down(&r, fr, sp.1, ground, None), nose * 0.65));
                }
                P::Curled => {
                    if p.settled() { hint = Hint::Sleep }
                    look.lie = k;
                    let stand = Look::default();
                    let sp0 = quad_spine(b, &r, fr, g0, &feet, &stand);
                    let h0 = quad_head(&r, fr, sp0.1, &sp0, &stand);
                    let t0 = quad_tail(&r, fr, sp0.0, &sp0, t);
                    // Round a ring on the ground, nose to tail (module docs).
                    let rad = r.body / 1.88;
                    let o = comb(&[(g0, 1.0), (UP, 0.3 * r.leg), (fr.l, 0.2 * rad)]);
                    let ring = |deg: f32, k: f32, up: f32| {
                        let a = deg.to_radians();
                        comb(&[(o, 1.0), (fr.f, rad * k * a.cos()), (fr.l, rad * k * a.sin()), (UP, up)])
                    };
                    let (hips, sh) = (ring(200.0, 1.0, 0.0), ring(340.0, 1.0, 0.0));
                    look.spine = Some((lerp(sp0.0, hips, k), lerp(sp0.1, sh, k)));
                    look.head = Some(lerp3(h0, [ring(40.0, 0.95, 0.0), ring(85.0, 0.8, -0.05), ring(120.0, 0.75, -0.1)], k));
                    look.tail = Some(lerp3(t0, [ring(195.0, 1.1, 0.05), ring(150.0, 1.25, 0.12), ring(105.0, 1.2, 0.15)], k));
                }
                // A person's postures (`rest`): never a quadruped's (`Bodies::act` refuses them).
                P::Stoop | P::Kneel | P::Sit | P::Lie => {}
            }
        }
        Mode::Pounce(p) => {
            use crate::wild::{Stage, CROUCH_TICKS, LAND_TICKS};
            let target = units(p.target);
            match p.stage {
                Stage::Crouch => {
                    hint = Hint::Alert;
                    for k in 0..4 { feet[k] = planted(k) }
                    let k = settle(p.t, CROUCH_TICKS, frac);
                    look.lie = 0.35 * k;
                    let sp = quad_spine(b, &r, fr, g0, &feet, &look);
                    // Ears up, head high and over, eyes on the spot.
                    let n = add(sp.1, mul(norm(comb(&[(fr.f, 0.5), (UP, 0.85)])), r.neck));
                    let to = norm(sub(target, n));
                    let h = add(n, mul(norm(comb(&[(to, 1.0), (fr.f, 0.3)])), r.head));
                    look.head = Some(lerp3(quad_head(&r, fr, sp.1, &sp, &look), [n, h, add(h, mul(to, r.snout))], k));
                }
                Stage::Flight => {
                    hint = Hint::Strike;
                    phase = (128.0 * ((p.t as f32 + frac) / p.n.max(1) as f32).min(1.0)) as u8;
                    let mut g = g0;
                    g[2] -= 0.5 * crate::units::G as f32 / UNIT as f32 * frac * frac;
                    let vz = (b.vel[2] as f32 - crate::units::G as f32 * frac) / UNIT as f32;
                    let vh = (units(b.vel)[0].powi(2) + units(b.vel)[1].powi(2)).sqrt();
                    // The body along its path (pitched at most 50°),
                    // stretched, held clear of the ground under it.
                    let pitch = vz.atan2(vh.max(0.05)).clamp(-0.87, 0.87);
                    let spine = norm(comb(&[(fr.f, pitch.cos()), (UP, pitch.sin())]));
                    let c = add(g, mul(UP, 0.45 * r.leg + 0.52 * r.body * pitch.sin().abs()));
                    let (hips, sh) = (add(c, mul(spine, -0.52 * r.body)), add(c, mul(spine, 0.52 * r.body)));
                    look.spine = Some((hips, sh));
                    let reach = norm(comb(&[(spine, 1.0), (UP, -0.7)]));
                    let trail = norm(comb(&[(spine, -1.0), (UP, -0.35)]));
                    for k in 0..4 {
                        let s = if k == LH || k == LF { 1.0 } else { -1.0 };
                        feet[k] = if k == LF || k == RF {
                            comb(&[(sh, 1.0), (reach, 0.9 * r.leg), (fr.l, s * r.half_width), (UP, -QSOLE)])
                        } else {
                            comb(&[(hips, 1.0), (trail, 0.95 * r.leg), (fr.l, s * r.half_width), (UP, -QSOLE)])
                        };
                    }
                    let n = add(sh, mul(norm(comb(&[(spine, 1.0), (UP, 0.3)])), r.neck));
                    let hd = norm(comb(&[(spine, 1.0), (UP, -0.35)]));
                    let h = add(n, mul(hd, r.head));
                    look.head = Some([n, h, add(h, mul(norm(comb(&[(hd, 1.0), (UP, -0.3)])), r.snout))]);
                    let root = add(hips, mul(spine, -0.1 * r.body));
                    let mid = comb(&[(root, 1.0), (spine, -0.5 * r.tail), (UP, 0.05 * r.tail)]);
                    look.tail = Some([root, mid, comb(&[(mid, 1.0), (spine, -0.5 * r.tail), (UP, -0.05 * r.tail)])]);
                    let mut f = quad_assemble(b, &r, fr, g, feet, &look, hint, phase, t);
                    if let Some(w) = w { clear_of_cells(&mut f.joints, Plan::Quadruped, w) }
                    return f;
                }
                Stage::Land => {
                    hint = Hint::Strike;
                    phase = 128 + (127.0 * ((p.t as f32 + frac) / LAND_TICKS as f32).min(1.0)) as u8;
                    for k in 0..4 { feet[k] = planted(k) }
                    // Front down, nose on the spot, then up again.
                    let k = 1.0 - smooth((p.t as f32 + frac) / LAND_TICKS as f32);
                    look.lie = 0.3 * k;
                    look.flex = -0.25 * k;
                    let sp = quad_spine(b, &r, fr, g0, &feet, &look);
                    let gz = feet[LF][2].min(feet[RF][2]);
                    let pin = [target[0], target[1], target[2].max(gz) + 0.05];
                    look.head = Some(lerp3(quad_head(&r, fr, sp.1, &sp, &look), head_down(&r, fr, sp.1, gz, Some(pin)), k));
                }
            }
        }
        _ => {
            for k in 0..4 { feet[k] = planted(k) }
            look.bob = 0.01 * r.leg * (TAU * t / BREATH).sin();
        }
    }
    let mut f = quad_assemble(b, &r, fr, g0, feet, &look, hint, phase, t);
    if let Some(w) = w {
        match &b.mode {
            // Lying, down through the grass (`wild::sink`), by as much as it has lain down.
            Mode::Posture(p) if p.posture.lying() => {
                let k = settle(p.t, p.posture.settle_ticks(), frac);
                let low = units([0, 0, crate::wild::sink(b, w, p.posture)])[2] * k;
                let mut up = f.joints.clone();
                for v in f.joints.iter_mut() { v[2] -= low }
                f.at[2] -= low;
                clear_of(&mut f.joints, Plan::Quadruped, w, true);
                if k < 1.0 { clear_of_cells(&mut up, Plan::Quadruped, w); for (a, b) in f.joints.iter_mut().zip(&up) { *a = lerp(*b, *a, k) } }
            }
            _ => clear_of_cells(&mut f.joints, Plan::Quadruped, w),
        }
    }
    f
}

/// How far a bone may be drawn out to keep a limb clear of the rock, times
/// its length ([`clear_of_cells`]).
const STRETCH: f32 = 1.15;

/// Keeps every bone's centre line out of solid cells (render side, with a
/// world): bone by bone from the body out (`fv_draw::Plan::bones` order),
/// the deepest buried point along a bone is found (every ≤ ¼ unit) and the
/// bone's far joint moved so that point comes out of its cell the shortest
/// way, to an open cell within two units, plus 0.12 unit (a foot cutting a step's
/// edge comes up onto it, a hand inside a ledge onto its top). Bones may
/// stretch a little; a few passes.
pub fn clear_of_cells(j: &mut [V], plan: Plan, w: &World) { clear_of(j, plan, w, false) }

/// A person's joints clear of the cells: kneeling, sitting or lying, grass (or moss, or leaves) is no obstacle
/// (`rest::room`). Standing and stooping it is, so what that moved the joints by where it got
/// down from fades out as it goes down, and what it will where it gets up to fades in: a foot kept
/// out of a tuft doesn't jump into it.
fn clear_resting(j: &mut [V], b: &Body, w: &World, r: &Rig, fr: Frame, t: f32, frac: f32) {
    use crate::{rest::Stage, wild::Posture};
    let up = |p: Option<Posture>| matches!(p, None | Some(Posture::Stoop));
    let Mode::Rest(rs) = &b.mode else { return clear_of(j, Plan::Biped, w, false) };
    let u = min_jerk(((rs.t as f32 + frac) / rs.n.max(1) as f32).clamp(0.0, 1.0));
    // The upright posture it comes from or goes to, and how much of that one there is.
    let (from, much) = match rs.stage {
        Stage::Settle if up(rs.from) && !up(Some(rs.posture)) => (rs.from, 1.0 - u),
        Stage::Settle if !up(rs.from) && up(Some(rs.posture)) => (Some(rs.posture), u),
        Stage::Rise if !up(Some(rs.posture)) => (None, u),
        _ => return clear_of(j, Plan::Biped, w, !up(Some(rs.posture))),
    };
    clear_of(j, Plan::Biped, w, true);
    // What only the grass moved it by: stone does in both.
    let base = rest_full(b, r, fr, t, from).0;
    let (mut kept, mut through) = (base.to_vec(), base.to_vec());
    clear_of(&mut kept, Plan::Biped, w, false);
    clear_of(&mut through, Plan::Biped, w, true);
    for ((a, k), g) in j.iter_mut().zip(&kept).zip(&through) { *a = add(*a, mul(sub(*k, *g), much)) }
}

/// [`clear_of_cells`]; with `rests`, soft plants are no obstacle (`ground::gives`).
fn clear_of(j: &mut [V], plan: Plan, w: &World, rests: bool) {
    let open = |w: &World, c: [i64; 3]| if rests { crate::ground::yields(w, c) } else if plan == Plan::Bird { crate::ground::open(w, c) } else { !crate::ground::firm(w, c) };
    let solid = |w: &World, c: [i64; 3]| !open(w, c);
    let cell = cell_at;
    // The shortest way out of a solid cell to an open one (≤ 2 units on).
    let exit = |p: V| -> Option<(f32, V)> {
        let c = cell(p);
        let mut best: Option<(f32, V)> = None;
        for ax in 0..3 {
            for dir in [-1i64, 1] {
                let Some(k) = (1..=span(2)).find(|&k| { let mut n = c; n[ax] += dir * k; open(w, n) }) else { continue };
                let f = p[ax] * K - c[ax] as f32;
                // Cells to the open one, as units, and a little more.
                let d = if dir < 0 { f + (k - 1) as f32 } else { 1.0 - f + (k - 1) as f32 } / K + 0.12;
                if best.is_none_or(|b| d < b.0) { let mut v = [0.0; 3]; v[ax] = dir as f32 * d; best = Some((d, v)) }
            }
        }
        best
    };
    let was: Vec<f32> = plan.bones().iter().map(|&(a, c, ..)| len(sub(j[c], j[a]))).collect();
    for _ in 0..3 {
        let mut moved = false;
        for (bone, &(a, c, _, _, _)) in plan.bones().iter().enumerate() {
            if a == c {
                if solid(w, cell(j[a])) { if let Some((_, v)) = exit(j[a]) { j[a] = add(j[a], v); moved = true } }
                continue;
            }
            let (pa, pc) = (j[a], j[c]);
            let n = (len(sub(pc, pa)) / 0.25).ceil().max(1.0) as usize;
            // The deepest buried point (largest way out), weighted to the
            // far joint by 1/t.
            let mut worst: Option<(f32, V)> = None;
            for i in 1..=n {
                let t = i as f32 / n as f32;
                let p = lerp(pa, pc, t);
                if !solid(w, cell(p)) { continue }
                if let Some((d, v)) = exit(p) {
                    // (Near the bone's root the far joint would have to go
                    // many times as far: it swings by twice at most.)
                    let t = t.max(0.5);
                    let v = mul(v, 1.0 / t);
                    if worst.is_none_or(|x| d / t > x.0) { worst = Some((d / t, v)) }
                }
            }
            if let Some((_, v)) = worst {
                // The bone swings; it hardly stretches.
                let to = sub(add(j[c], v), pa);
                let most = was[bone] * STRETCH;
                j[c] = add(pa, if len(to) > most { mul(to, most / len(to)) } else { to });
                moved = true;
            }
        }
        // A bone whose near end was moved on: its far end follows.
        for (bone, &(a, c, ..)) in plan.bones().iter().enumerate() {
            let to = sub(j[c], j[a]);
            if a != c && moved && len(to) > was[bone] * STRETCH { j[c] = add(j[a], mul(to, was[bone] * STRETCH / len(to))) }
        }
        if !moved { break }
    }
}

/// The hips and shoulders over the ground (the lower foot of each pair: a
/// swinging foot is off the ground), or `look.spine`.
fn quad_spine(b: &Body, r: &QRig, fr: Frame, g0: V, feet: &[V; 4], look: &Look) -> (V, V) {
    if let Some(s) = look.spine { return s }
    let falling = matches!(b.mode, Mode::Fall { .. });
    let gz = |a: usize, c: usize| if falling { g0[2] } else { feet[a][2].min(feet[c][2]) };
    let (flex, bob) = (look.flex, look.bob);
    let height = |lie: f32| r.leg * (1.0 - 0.62 * lie);
    let hips = comb(&[(g0, 1.0), (fr.f, -0.5 * r.body * flex.cos())]);
    let hips = [hips[0], hips[1], gz(LH, RH) + height(look.haunch.unwrap_or(look.lie)) * 0.98 + bob - r.body * 0.5 * flex.sin()];
    let shoulders = comb(&[(g0, 1.0), (fr.f, 0.5 * r.body * flex.cos())]);
    let shoulders = [shoulders[0], shoulders[1], gz(LF, RF) + height(look.lie) * 0.97 + bob + r.body * 0.5 * flex.sin()];
    (hips, shoulders)
}

/// Neck, head and snout as walking and standing carry them (nodding;
/// down to the ground grazing), or `look.head`.
fn quad_head(r: &QRig, fr: Frame, shoulders: V, sp: &(V, V), look: &Look) -> [V; 3] {
    if let Some(h) = look.head { return h }
    let spine = norm(sub(sp.1, sp.0));
    let (nod, lie) = (look.nod, look.lie);
    let neck_dir = norm(comb(&[(spine, 0.55), (UP, 0.8)]));
    let mut neck = add(shoulders, mul(neck_dir, r.neck));
    neck[2] -= nod;
    let neck = if lie > 0.0 { lerp(neck, comb(&[(shoulders, 1.0), (fr.f, r.neck * 0.8), (UP, r.neck * 0.3)]), lie) } else { neck };
    let head_dir = norm(comb(&[(fr.f, 1.0), (UP, if nod < -0.3 * r.neck { -1.2 } else { -0.15 })]));
    let head = add(neck, mul(head_dir, r.head));
    [neck, head, add(head, mul(norm(comb(&[(head_dir, 1.0), (UP, -0.35)])), r.snout))]
}

/// The tail from the rump, hanging back and down, swaying.
fn quad_tail(r: &QRig, fr: Frame, hips: V, sp: &(V, V), t: f32) -> [V; 3] {
    let spine = norm(sub(sp.1, sp.0));
    let sway = 0.25 * (t * 0.35).sin();
    let root = comb(&[(hips, 1.0), (spine, -0.12 * r.body), (UP, 0.04 * r.leg)]);
    let mid = comb(&[(root, 1.0), (spine, -0.45 * r.tail), (UP, -0.25 * r.tail), (fr.l, 0.2 * sway * r.tail)]);
    let (up, back) = if r.hare { (0.3, -0.3) } else { (-0.4, -0.35) };
    [root, mid, comb(&[(mid, 1.0), (spine, back * r.tail), (UP, up * r.tail), (fr.l, 0.5 * sway * r.tail)])]
}

/// The skeleton over its four feet (`J` order), from the body's ground
/// point `g0` and its [`Look`].
#[allow(clippy::too_many_arguments)]
fn quad_assemble(b: &Body, r: &QRig, fr: Frame, g0: V, feet: [V; 4], look: &Look, hint: Hint, phase: u8, t: f32) -> Figure {
    use fv_draw::quadruped as J;
    let sp = quad_spine(b, r, fr, g0, &feet, look);
    let (hips, shoulders) = sp;
    let flying = look.spine.is_some() && crate::wild::flying(b);
    let mut j = vec![[0.0f32; 3]; J::COUNT];
    j[J::HIPS] = hips;
    j[J::SHOULDERS] = shoulders;
    j[J::MID] = add(lerp(hips, shoulders, 0.5), mul(UP, 0.04 * r.leg));
    let [neck, head, snout] = quad_head(r, fr, shoulders, &sp, look);
    j[J::NECK] = neck;
    j[J::HEAD] = head;
    j[J::SNOUT] = snout;
    let [root, mid, tip] = look.tail.unwrap_or_else(|| quad_tail(r, fr, hips, &sp, t));
    j[J::TAIL_ROOT] = root;
    j[J::TAIL_MID] = mid;
    j[J::TAIL_TIP] = tip;
    // Legs.
    let tops = |k: usize| {
        let (base, s) = match k { LH => (hips, 1.0), RH => (hips, -1.0), LF => (shoulders, 1.0), _ => (shoulders, -1.0) };
        add(base, mul(fr.l, s * r.half_width))
    };
    for (k, idx) in [(LH, J::BL), (RH, J::BR), (LF, J::FL), (RF, J::FR)] {
        let fore = k == LF || k == RF;
        let [upper, lower, cannon] = if fore { r.fore } else { r.hind };
        let top = tops(k);
        let mut foot = add(feet[k], mul(UP, QSOLE));
        let lie = if fore { look.lie } else { look.haunch.unwrap_or(look.lie) };
        let height = r.leg * (1.0 - 0.62 * lie);
        if lie > 0.0 {
            // Folded under the body.
            let tuck = comb(&[(top, 1.0), (UP, -height * 0.9), (fr.f, if fore { 0.2 } else { -0.1 } * r.body)]);
            foot = lerp(foot, tuck, lie);
        }
        // The cannon stands near-vertical from the foot; the hock (hind) sits
        // back over it, the wrist (fore) just behind. A hare's long hind
        // foot lies nearly flat, its hock well back (not in the air).
        let hock_t = if r.hare && !fore && !flying {
            comb(&[(foot, 1.0), (UP, cannon * 0.45), (fr.f, -0.85 * cannon)])
        } else if flying {
            // Stretched out: the cannon along the leg.
            let d = norm(sub(top, foot));
            add(foot, mul(d, cannon))
        } else {
            comb(&[(foot, 1.0), (UP, cannon * 0.95), (fr.f, if fore { -0.1 } else { -0.3 } * cannon)])
        };
        let pole = if fore { mul(fr.f, -1.0) } else { fr.f };
        let (knee, hock) = two_bone(top, hock_t, upper, lower, pole);
        // Out of reach: the foot comes with the hock.
        let foot = add(foot, sub(hock, hock_t));
        j[idx[0]] = top;
        j[idx[1]] = knee;
        j[idx[2]] = hock;
        j[idx[3]] = foot;
    }
    let (size, colours, marks, shape) = animal_look(&b.build).unwrap();
    Figure {
        id: b.id,
        plan: Plan::Quadruped,
        at: g0,
        joints: j,
        hint,
        phase,
        size,
        colours,
        facing: [fr.f[0], fr.f[1]],
        dead: if b.harm >= 1000 { 1 } else { 0 }, over_its_body: false,
        shape,
        marks,
        held: [None, None],
    }
}

/// Inertialization of joint offsets on mode changes (render-side state).
/// When a body's mode changes kind, the difference between its last drawn
/// joints and the new pose is kept as an offset that decays to nothing over
/// a few ticks on a minimum-jerk curve, so poses blend instead of jumping.
#[derive(Default, Debug, Clone)]
pub struct Smoother {
    bodies: Vec<Track>,
}

#[derive(Debug, Clone)]
struct Track {
    id: u64, kind: u8, last: Vec<V>, offset: Vec<V>, since: f32, over: f32,
    /// A four-footed animal getting up: rump first.
    rising: bool,
    /// When it was last drawn, ticks.
    drawn: f32,
}

/// When a joint of an animal getting up rises, in the blend, 0 … 1: the
/// hindquarters first, then the front, the head last of all. [U] for a roe:
/// cattle get up so, and no measurement of deer was found.
fn rise(joint: usize) -> (f32, f32) {
    use fv_draw::quadruped as J;
    let of = |leg: [usize; 4]| leg.contains(&joint);
    if [J::HIPS, J::TAIL_ROOT, J::TAIL_MID, J::TAIL_TIP].contains(&joint) || of(J::BL) || of(J::BR) { (0.0, 0.6) }
    else if joint == J::MID { (0.2, 0.8) }
    else { (0.4, 1.0) }
}

fn kind(m: &Mode) -> u8 {
    match m { Mode::Stand => 0, Mode::Walk { .. } => 1, Mode::Fall { .. } => 2, Mode::Lie { .. } => 3, Mode::Climb(_) => 4, Mode::Joint(_) => 5, Mode::Eat(_) => 6, Mode::Take(_) => 7, Mode::Posture(_) => 8, Mode::Pounce(_) => 9, Mode::Fly(_) => 10, Mode::Rest(_) => 11, Mode::Collapse(_) => 12, Mode::Drink(_) => 13, Mode::Graze(_) => 14 }
}

/// An animal getting up to stand, ticks (1.1 s) [U].
const GET_UP_QUAD: f32 = 22.0;

/// How long a blend from one mode kind to another takes, ticks.
fn blend_ticks(from: u8, to: u8) -> f32 {
    match (from, to) {
        (1, 2) => 5.0, // walk → fall: the arms go up
        (2, 3) => 4.0, // fall → lie: the body goes down
        (3, 0) => 2.0, // up (the get-up already ends standing)
        (1, 0) | (0, 1) => 6.0,
        _ => 8.0,
    }
}

/// The most a slack arm's elbow or hand moves in a tick beside its shoulder,
/// units: 25 cm (5 m/s, a loose arm swinging down) [U].
const ARM_MOST: f32 = 2.5;

/// A slack arm follows where it would lie or hang ([`collapse`]) as fast as a
/// loose weight would, not at once: about a third of the way a tick [U]. From
/// how it was last drawn, `dt` ticks ago; its bones keep their lengths. It
/// doesn't go into anything solid (of `w`) on the way, and neither elbow nor
/// hand moves more than [`ARM_MOST`] a tick beside its shoulder: where the way
/// is shut (a hand on a block whose shoulder drops past the edge) it slides
/// round to where it's going, by the nearest clear way.
fn trail(j: &mut [V], last: &[V], dt: f32, w: Option<&World>) {
    // (A finished figure is in cells.)
    let units_of = |p: V| mul(p, 1.0 / K);
    let ease = 1.0 - (-dt.max(0.0) / 2.5).exp();
    for [sh, el, hand] in [[L_SHOULDER, L_ELBOW, L_HAND], [R_SHOULDER, R_ELBOW, R_HAND]] {
        let (upper, fore) = (len(sub(j[el], j[sh])), len(sub(j[hand], j[el])));
        let was = [norm(sub(j[el], j[sh])), norm(sub(j[hand], j[el]))];
        let dir = |v: V, or: V| if len(v) > 1e-3 { norm(v) } else { or };
        let at = |t: f32| {
            let toward = |k: usize| lerp(sub(last[k], last[sh]), sub(j[k], j[sh]), t);
            let (e, h) = (toward(el), toward(hand));
            let e = mul(dir(e, was[0]), upper);
            let e1 = add(j[sh], e);
            (e1, add(e1, mul(dir(sub(h, e), was[1]), fore)))
        };
        // As far as is clear about there; else round about.
        let (e0, h0) = (sub(last[el], last[sh]), sub(last[hand], last[sh]));
        let most = ARM_MOST * K * dt.max(0.0);
        // (Or in the room: one lying still while its shoulder drops isn't quick.)
        let step = |p: V, k: usize| len(sub(sub(p, j[sh]), sub(last[k], last[sh]))).min(len(sub(p, last[k])));
        let near = |(e, h): (V, V)| step(e, el).max(step(h, hand)) <= most;
        let inside = |(e, h): (V, V)| w.map_or(0, |w| depth(w, units_of(j[sh]), units_of(e), units_of(h)));
        let tries = [1.0f32, 1.3, 1.6, 0.75, 0.5].map(|k| (ease * k).min(1.0));
        let to = tries.into_iter().map(at).find(|&p| near(p) && inside(p) == 0).unwrap_or_else(|| {
            // Round where each bone pointed, and round where it points if its
            // far end stays where it was in the room.
            let ways = |v: V, l: f32| {
                let p = norm(cross(v, if v[2].abs() < 0.9 { UP } else { [1.0, 0.0, 0.0] }));
                let q = cross(v, p);
                let mut out = vec![v];
                for turn in [0.25, 0.5, 0.75, 1.0].map(|k| k * most / l) { for i in 0..8 {
                    let (s, c) = (i as f32 * TAU / 8.0).sin_cos();
                    out.push(comb(&[(v, turn.cos()), (p, turn.sin() * c), (q, turn.sin() * s)]));
                } }
                out
            };
            let (ge, gh) = (sub(j[el], j[sh]), sub(j[hand], j[sh]));
            let here = dir(sub(last[el], j[sh]), was[0]);
            let uppers = [ways(dir(e0, was[0]), upper), ways(here, upper)].concat();
            let fores = [ways(dir(sub(h0, e0), was[1]), fore), ways(dir(sub(last[hand], add(j[sh], mul(here, upper))), was[1]), fore)].concat();
            let mut best: Option<((usize, f32), (V, V))> = None;
            for u in uppers { for f in &fores {
                let (e, h) = (mul(u, upper), add(mul(u, upper), mul(*f, fore)));
                let p = (add(j[sh], e), add(j[sh], h));
                if !near(p) { continue }
                let off = len(sub(h, gh)) + 0.5 * len(sub(e, ge));
                if best.as_ref().is_some_and(|b| b.0.0 == 0 && off >= b.0.1) { continue }
                let score = (inside(p), off);
                if best.as_ref().is_none_or(|b| score < b.0) { best = Some((score, p)) }
            } }
            best.map_or_else(|| at(0.0), |b| b.1)
        });
        (j[el], j[hand]) = to;
    }
}

impl Smoother {
    /// Smooth `fig`, the pose of `b` at `tick + frac` (in `w`, if given: its
    /// solids are kept clear of). Call once per drawn
    /// frame per body, in time order.
    pub fn apply(&mut self, b: &Body, w: Option<&World>, tick: u64, frac: f32, mut fig: Figure) -> Figure {
        let t = tick as f32 + frac;
        let k = kind(&b.mode);
        let n = fig.joints.len();
        match self.bodies.iter_mut().find(|s| s.id == b.id) {
            None => self.bodies.push(Track { id: b.id, kind: k, last: fig.joints.clone(), offset: vec![[0.0; 3]; n], since: t, over: 1.0, rising: false, drawn: t }),
            Some(s) => {
                if s.kind != k && s.last.len() == n {
                    // Blend from what was last drawn (itself maybe mid-blend).
                    s.offset = s.last.iter().zip(&fig.joints).map(|(a, b)| sub(*a, *b)).collect();
                    s.over = blend_ticks(s.kind, k);
                    // From lying, not from grazing: its hips have a way to
                    // go. Slower to stand than to be off.
                    let hips = fv_draw::quadruped::HIPS;
                    s.rising = s.kind == 8 && k <= 1 && matches!(b.build.plan, crate::body::Plan::Quadruped(_)) && -s.offset[hips][2] > 0.3 * b.build.leg as f32 / CELL as f32;
                    if s.rising { s.over = if k == 0 { GET_UP_QUAD } else { 12.0 } }
                    s.since = t;
                    s.kind = k;
                }
                let at = (t - s.since) / s.over;
                if at < 1.0 {
                    for (n, (j, o)) in fig.joints.iter_mut().zip(&s.offset).enumerate() {
                        let (a, z) = if s.rising { rise(n) } else { (0.0, 1.0) };
                        *j = add(*j, mul(*o, 1.0 - min_jerk(((at - a) / (z - a)).clamp(0.0, 1.0))))
                    }
                }
                if k == 12 && fig.plan == Plan::Biped && n == COUNT { trail(&mut fig.joints, &s.last, t - s.drawn, w) }
                s.drawn = t;
                s.last = fig.joints.clone();
            }
        }
        fig
    }

    /// Every body as the screen shows it, `frac` of the way to the next tick:
    /// [`figures`], each blended from how it was last drawn. What draws bodies
    /// in motion calls this, once a drawn frame, in time order.
    pub fn figures(&mut self, list: &[Body], w: Option<&World>, tick: u64, frac: f32) -> Vec<Figure> {
        self.smooth(figures(list, w, tick, frac), list, w, tick, frac)
    }

    /// The same for the poses of `list` already worked out ([`figures`]).
    pub fn smooth(&mut self, figs: Vec<Figure>, list: &[Body], w: Option<&World>, tick: u64, frac: f32) -> Vec<Figure> {
        let out = figs.into_iter().zip(list).map(|(f, b)| self.apply(b, w, tick, frac, f)).collect();
        self.retain(&list.iter().map(|b| b.id).collect::<Vec<_>>());
        out
    }

    /// Forget bodies that are gone.
    pub fn retain(&mut self, ids: &[u64]) { self.bodies.retain(|s| ids.contains(&s.id)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::*;

    const KG: i64 = 1_000_000_000;

    // These tests lay scenes out in units (10 cm) and read figures in units,
    // whatever a cell is: the figure in cells divided by `K`, a world of
    // `S`³ cells to the unit.
    const S: usize = (UNIT / CELL) as usize;
    fn in_units(mut f: Figure) -> Figure {
        f.at = mul(f.at, 1.0 / K);
        for j in f.joints.iter_mut() { *j = mul(*j, 1.0 / K) }
        f.size /= K;
        f
    }
    fn figure(b: &Body, tick: u64, frac: f32) -> Figure { in_units(super::figure(b, tick, frac)) }
    fn figure_in(b: &Body, w: Option<&World>, partner: Option<&Body>, tick: u64, frac: f32) -> Figure { in_units(super::figure_in(b, w, partner, tick, frac)) }
    /// A world `n` units on a side, and a unit of it set.
    fn world(nx: usize, ny: usize, nz: usize, t: fv_core::units::Temperature) -> World { World::new(nx * S, ny * S, nz * S, 7, t) }
    fn set(w: &mut World, x: usize, y: usize, z: usize, c: fv_core::cell::Cell) {
        for k in 0..S { for j in 0..S { for i in 0..S { w.set(x * S + i, y * S + j, z * S + k, c) } } }
    }

    fn person() -> Body { Body::new(1, Build::PERSON, 70 * KG, [10 * UNIT, 10 * UNIT, 4 * UNIT], 1_000_000) }

    fn d(a: V, b: V) -> f32 { len(sub(a, b)) }

    /// Every bone keeps its length (IK and rig agree), every joint finite.
    fn bones_keep_length(f: &Figure, r: &Rig) {
        let j = &f.joints;
        for (a, b, l) in [(L_HIP, L_KNEE, r.thigh), (R_HIP, R_KNEE, r.thigh), (L_KNEE, L_FOOT, r.shin), (R_KNEE, R_FOOT, r.shin),
                          (L_SHOULDER, L_ELBOW, r.upper_arm), (R_SHOULDER, R_ELBOW, r.upper_arm), (L_ELBOW, L_HAND, r.forearm), (R_ELBOW, R_HAND, r.forearm)] {
            assert!((d(j[a], j[b]) - l).abs() < 2e-3, "bone {a}-{b}: {} vs {l}", d(j[a], j[b]));
        }
        assert!(j.iter().flatten().all(|c| c.is_finite()));
    }

    #[test]
    fn two_bone_reaches_reachable_targets_and_clamps_others() {
        let root = [0.0, 0.0, 10.0];
        let (m, e) = two_bone(root, [1.0, 0.0, 3.0], 4.0, 4.0, [1.0, 0.0, 0.0]);
        assert!(d(e, [1.0, 0.0, 3.0]) < 1e-4);
        assert!((d(root, m) - 4.0).abs() < 1e-4 && (d(m, e) - 4.0).abs() < 1e-4);
        assert!(m[0] > 0.5, "the knee bends toward the pole: {m:?}");
        // Out of reach: the end stops at the reach, on the line to it.
        let (m, e) = two_bone(root, [0.0, 0.0, -20.0], 4.0, 4.0, [1.0, 0.0, 0.0]);
        assert!((d(root, e) - 8.0).abs() < 1e-2 && e[0].abs() < 1e-4);
        assert!((d(root, m) - 4.0).abs() < 1e-3);
        // Too near: clamped out to |a − b|.
        let (_, e) = two_bone(root, root, 4.0, 3.0, [1.0, 0.0, 0.0]);
        assert!((d(root, e) - 1.0).abs() < 1e-2);
    }

    #[test]
    fn a_standing_figure_is_upright_with_its_feet_on_the_ground() {
        let b = person();
        let f = figure(&b, 0, 0.0);
        let r = Rig::of(&b.build);
        assert_eq!(f.joints.len(), COUNT);
        assert_eq!(f.at, [10.0, 10.0, 4.0]);
        bones_keep_length(&f, &r);
        let j = &f.joints;
        for k in [L_FOOT, R_FOOT] { assert!((j[k][2] - (4.0 + SOLE)).abs() < 0.2, "{:?}", j[k]) }
        assert!(j[HEAD][2] > 4.0 + 0.85 * 17.0 && j[HEAD][2] < 4.0 + 17.0, "head at {}", j[HEAD][2]);
        assert!(j[PELVIS][2] > 4.0 + 8.0);
        // Breathing moves the chest a little.
        let g = figure(&b, 20, 0.0);
        assert!((g.joints[CHEST][2] - j[CHEST][2]).abs() > 0.01);
    }

    fn walker(share: f32) -> Body {
        let mut b = person();
        let speed = mm_s(1_300);
        b.mode = Mode::Walk { goal: [40 * UNIT, 10 * UNIT], speed };
        b.vel = [speed, 0, 0];
        let half = crate::walk::stride(speed, b.build.leg) / 2;
        b.phase = (half as f32 * share) as i64;
        b.swing = 0;
        // As `walk::step` leaves them: the right foot planted a quarter
        // stride ahead of where the step began, the left a quarter behind.
        let x0 = b.pos[0] - b.phase;
        b.feet[1] = Some(Plant { cell: [0, 0, 3], at: [x0 + half / 2, b.pos[1] - 100_000, 4 * UNIT] });
        b.feet[0] = Some(Plant { cell: [0, 0, 3], at: [x0 - half / 2, b.pos[1] + 100_000, 4 * UNIT] });
        b
    }

    #[test]
    fn walking_keeps_the_stance_foot_planted_and_lifts_the_swing_foot() {
        let r = Rig::of(&Build::PERSON);
        let mut zs = Vec::new();
        for i in 0..=10 {
            let b = walker(i as f32 / 10.0 * 0.999);
            let f = figure(&b, 0, 0.0);
            bones_keep_length(&f, &r);
            let st = units(b.feet[1].unwrap().at);
            // The stance foot is on its plant (no sliding).
            assert!(d(f.joints[R_FOOT], add(st, mul(UP, SOLE))) < 0.05, "stance foot slid at {i}: {:?} vs {st:?}", f.joints[R_FOOT]);
            zs.push((f.joints[L_FOOT][2], f.joints[PELVIS][2]));
        }
        // The swing foot starts and ends on the ground and is up mid-swing.
        assert!(zs[5].0 > 4.0 + SOLE + 0.5, "{zs:?}");
        assert!((zs[0].0 - (4.0 + SOLE)).abs() < 0.1 && (zs[10].0 - (4.0 + SOLE)).abs() < 0.1, "{zs:?}");
        // The pelvis bobs about 5 cm (0.5 cells) peak to peak.
        let (lo, hi) = zs.iter().fold((f32::MAX, f32::MIN), |(lo, hi), z| (lo.min(z.1), hi.max(z.1)));
        assert!(hi - lo > 0.2 && hi - lo < 0.8, "bob {}", hi - lo);
    }

    #[test]
    fn frames_between_ticks_move_a_fraction_of_a_tick() {
        let b = walker(0.3);
        let a = figure(&b, 0, 0.0);
        let m = figure(&b, 0, 0.5);
        let step = b.vel[0] as f32 / UNIT as f32;
        assert!((m.at[0] - a.at[0] - step * 0.5).abs() < 1e-3);
        for k in 0..COUNT { assert!(d(a.joints[k], m.joints[k]) < 1.5, "joint {k} jumps") }
    }

    #[test]
    fn a_running_body_has_a_flight_phase() {
        let mut b = walker(0.0);
        let speed = mm_s(3_500);
        b.mode = Mode::Walk { goal: [80 * UNIT, 10 * UNIT], speed };
        b.vel = [speed, 0, 0];
        let half = crate::walk::stride(speed, b.build.leg) / 2;
        b.phase = half * 85 / 100;
        let f = figure(&b, 0, 0.0);
        assert_eq!(f.hint, Hint::Run);
        assert!(f.joints[L_FOOT][2] > 4.0 + SOLE + 0.3 && f.joints[R_FOOT][2] > 4.0 + SOLE + 0.3, "both feet up: {:?} {:?}", f.joints[L_FOOT], f.joints[R_FOOT]);
    }

    #[test]
    fn falling_raises_the_arms_and_lying_is_flat_then_it_gets_up() {
        let r = Rig::of(&Build::PERSON);
        let mut b = person();
        b.mode = Mode::Fall { from_z: b.pos[2] };
        let f = figure(&b, 3, 0.0);
        bones_keep_length(&f, &r);
        assert!(f.joints[L_HAND][2] > f.joints[L_SHOULDER][2] && f.joints[R_HAND][2] > f.joints[R_SHOULDER][2]);
        b.mode = Mode::Lie { ticks: 30 };
        let f = figure(&b, 3, 0.0);
        bones_keep_length(&f, &r);
        for k in [PELVIS, CHEST, HEAD] { assert!(f.joints[k][2] < 4.0 + 2.5, "joint {k} at {:?}", f.joints[k]) }
        // Halfway up: kneeling; at the end: standing as `stand` draws it.
        b.mode = Mode::Lie { ticks: 5 };
        let k = figure(&b, 3, 0.0);
        assert!(k.joints[HEAD][2] > 4.0 + 5.0 && k.joints[HEAD][2] < 4.0 + 14.0, "{:?}", k.joints[HEAD]);
        b.mode = Mode::Lie { ticks: 0 };
        let up = figure(&b, 3, 0.999);
        b.mode = Mode::Stand;
        let st = figure(&b, 3, 0.999);
        for i in 0..COUNT { assert!(d(up.joints[i], st.joints[i]) < 0.05, "joint {i}") }
    }

    #[test]
    fn a_body_lying_against_a_wall_has_no_joint_in_the_stone() {
        // Stone floor to z 4; a wall from x 28 up to z 20; a ledge (two
        // cells high) from y 28 beside where it lies: it has to lie along
        // the wall, slid clear of the corner.
        let t = fv_core::units::celsius(15);
        let mut w = world(40, 40, 24, t);
        let subs = w.subs.clone();
        let stone = fv_core::cell::Cell::solid_of(fv_core::substance::STONE, 1000, 2, t, &subs);
        for x in 0..40 { for y in 0..40 {
            for z in 0..4 { set(&mut w, x, y, z, stone) }
            if x >= 28 { for z in 4..20 { set(&mut w, x, y, z, stone) } }
            if y >= 28 && x < 28 { for z in 4..6 { set(&mut w, x, y, z, stone) } }
        } }
        for (facing, ticks) in [([1000, 0], 30), ([0, 1000], 30), ([1000, 0], 4), ([707, 707], 30)] {
            let mut b = person();
            b.pos = [27 * UNIT + 50_000, 27 * UNIT + 50_000, 4 * UNIT];
            b.facing = facing;
            b.mode = Mode::Lie { ticks };
            for tick in 0..20 {
                let f = figure_in(&b, Some(&w), None, tick, 0.5);
                for (j, v) in f.joints.iter().enumerate() {
                    let c = cell_at(*v);
                    assert!(!crate::ground::solid(&w, c), "joint {j} at {v:?} in stone (facing {facing:?}, lie {ticks})");
                    assert!(v[2] >= 4.0, "joint {j} below the floor top: {v:?}");
                }
            }
        }
    }

    #[test]
    fn the_smoother_blends_a_mode_change_then_lets_go() {
        let mut b = walker(0.5);
        let mut s = Smoother::default();
        let a = s.apply(&b, None, 0, 0.0, figure(&b, 0, 0.0));
        b.mode = Mode::Fall { from_z: b.pos[2] };
        b.feet = [None, None];
        let first = s.apply(&b, None, 1, 0.0, figure(&b, 1, 0.0));
        // The first frame after the change is where the last one was.
        for k in 0..COUNT { assert!(d(first.joints[k], a.joints[k]) < 1e-4) }
        let later = s.apply(&b, None, 20, 0.0, figure(&b, 20, 0.0));
        assert_eq!(later, figure(&b, 20, 0.0));
    }

    /// A deer standing on four plants under its hips and shoulders.
    fn deer() -> Body {
        let mut b = Body::new(1, Build::DEER, 25 * KG, [10 * UNIT, 10 * UNIT, 4 * UNIT], 1_000_000);
        let q = *b.build.quad().unwrap();
        for k in 0..4 {
            let along = if k == LF || k == RF { q.body / 2 } else { -q.body / 2 };
            let across = if k == LH || k == LF { q.half_width } else { -q.half_width };
            b.set_foot(k, Some(Plant { cell: [0, 0, 3], at: [b.pos[0] + along, b.pos[1] + across, 4 * UNIT] }));
        }
        b
    }

    fn quad_bones(f: &Figure, r: &QRig) {
        use fv_draw::quadruped as J;
        for leg in [J::FL, J::FR, J::BL, J::BR] {
            assert!((d(f.joints[leg[0]], f.joints[leg[1]]) - r.upper).abs() < 2e-3, "{leg:?}");
            assert!((d(f.joints[leg[1]], f.joints[leg[2]]) - r.lower).abs() < 2e-3, "{leg:?}");
        }
        assert!(f.joints.iter().flatten().all(|c| c.is_finite()));
    }

    #[test]
    fn a_quadruped_stands_on_four_feet_and_walks_with_its_stance_feet_planted() {
        use fv_draw::quadruped as J;
        let mut b = deer();
        let r = QRig::of(&b.build, b.build.quad().unwrap());
        let f = figure(&b, 0, 0.0);
        assert_eq!((f.plan, f.joints.len()), (Plan::Quadruped, J::COUNT));
        quad_bones(&f, &r);
        for leg in [J::FL, J::FR, J::BL, J::BR] {
            assert!((f.joints[leg[3]][2] - (4.0 + QSOLE)).abs() < 0.05, "foot on the ground: {:?}", f.joints[leg[3]]);
            assert!(f.joints[leg[0]][2] > 4.0 + 0.9 * r.leg, "leg top at hip height");
        }
        // The head is up and ahead of the shoulders, the tail behind the hips.
        assert!(f.joints[J::HEAD][2] > f.joints[J::SHOULDERS][2] && f.joints[J::SNOUT][0] > f.joints[J::SHOULDERS][0]);
        assert!(f.joints[J::TAIL_TIP][0] < f.joints[J::HIPS][0]);
        // Hind knees (stifles) forward of the hip–hock line, fore elbows behind.
        let fwd = |leg: [usize; 4]| f.joints[leg[1]][0] - 0.5 * (f.joints[leg[0]][0] + f.joints[leg[2]][0]);
        assert!(fwd(J::BL) > 0.0 && fwd(J::FL) < 0.0, "{} {}", fwd(J::BL), fwd(J::FL));
        // Walking, 0.9 into the stride: LH (offset 0, β 0.8) swinging,
        // LF (0.25) and RH (0.5) in stance on their plants.
        let speed = mm_s(1_000);
        b.mode = Mode::Walk { goal: [40 * UNIT, 10 * UNIT], speed };
        b.vel = [speed, 0, 0];
        b.gait.cycle = 900_000;
        let f = figure(&b, 0, 0.0);
        quad_bones(&f, &r);
        assert_eq!(f.hint, Hint::Walk);
        assert!(f.joints[J::BL[3]][2] > 4.0 + QSOLE + 0.3, "LH swinging: {:?}", f.joints[J::BL[3]]);
        for (k, leg) in [(LF, J::FL), (RH, J::BR)] {
            assert!(d(f.joints[leg[3]], add(units(b.foot(k).unwrap().at), mul(UP, QSOLE))) < 0.05, "foot {k} on its plant");
        }
        // Lying and falling draw whole legs too.
        for m in [Mode::Lie { ticks: 30 }, Mode::Lie { ticks: 4 }, Mode::Fall { from_z: 0 }, Mode::Stand] {
            b.mode = m;
            quad_bones(&figure(&b, 7, 0.4), &r);
        }
    }

    #[test]
    fn every_mode_draws_whole_bones() {
        use crate::joint::{Joint, Role, Stage};
        let r = Rig::of(&Build::PERSON);
        let mut b = person();
        let mut other = person();
        other.id = 2;
        other.pos[0] += 4 * UNIT;
        let j = |role| Joint { partner: 2, start: 0, role, anchor: [10 * UNIT + 2 * UNIT, 10 * UNIT, 16 * UNIT], t: 3, stage: Stage::Hold, goal: None, speed: 0, rise: crate::joint::CARRY_RISE, from: [10 * UNIT, 12 * UNIT, 4 * UNIT] };
        // A climb as `climb::start` begins one, at a wall 2 cells ahead.
        let climbing = {
            let t = fv_core::units::celsius(15);
            let mut w = world(20, 20, 30, t);
            let subs = w.subs.clone();
            let stone = fv_core::cell::Cell::solid_of(fv_core::substance::STONE, 1000, 2, t, &subs);
            for x in 0..20 { for y in 0..20 { for z in 0..4 { set(&mut w, x, y, z, stone) } for z in 4..if y >= 12 { 24 } else { 4 } { set(&mut w, x, y, z, stone) } } }
            let mut c = person();
            c.pos = [10 * UNIT + 50_000, 10 * UNIT + 50_000, 4 * UNIT];
            assert_eq!(crate::climb::start(&mut c, &w, [10 * UNIT + 50_000, 13 * UNIT, 24 * UNIT]), None);
            let Mode::Climb(k) = c.mode else { panic!("not climbing") };
            k
        };
        for m in [Mode::Climb(climbing),
                  Mode::Eat(crate::eat::Eating { tick: 7, ..crate::eat::Eating::new(1) }),
                  Mode::Take(crate::eat::Taking { cell: [11, 10, 4], hand: 0, tick: 0, reach: 16, back: 12, from: [0, 1000], took: 0 }),
                  Mode::Joint(j(Role::Hug)), Mode::Joint(j(Role::Carrier)), Mode::Joint(j(Role::Carried))] {
            b.mode = m;
            for t in 0..40 {
                let f = figure_in(&b, None, Some(&other), t, 0.3);
                bones_keep_length(&f, &r);
            }
        }
    }
}

// ── Birds ─────────────────────────────────────────────────────────────────

/// A bird's figure: `fv_draw::Plan::Bird`, 15 joints (`fly` for the sim).
/// Proportions as fv-draw's stand-in bird, `size` its length (a tit 1.4
/// cells).
/// - **Standing, perched**: the feet on their plants, the body over them,
///   head up and turning now and then (`Hint::Stand`).
/// - **Hopping** (`Hint::Hop`): through each hop's stance the feet stay on
///   their plants; in its flight phase the body rises on an arc and the
///   feet are tucked, moving on to the next touch-down.
/// - **Postures**: Alert (head high), Graze (pecking at the ground),
///   Bedded and Crouch (sitting low on the feet, `Hint::Rest`), Curled
///   (head tucked back, `Hint::Sleep`).
/// - **Take-off**: crouched low with the wings lifting, then legs straight
///   on the push (`Hint::Flee`, as through the first climbing wingbeats).
/// - **Flapping** (`Hint::Fly`): the wings beat at `Wing::flap_mhz`, spread
///   on the down-stroke, the wrist folded on the up; legs tucked, the body
///   pitched along the climb or descent. **Bounding**: wings folded tight
///   to the body.
/// - **Landing**: the wings held up and spread, then folding, over
///   `fly::LAND_TICKS`.
/// - Falling: wings flailing; lying (after a fall): low on its side.
fn bird_figure(b: &Body, w: Option<&World>, g: &crate::body::Wing, tick: u64, frac: f32) -> Figure {
    use crate::fly::Stage as FS;
    use fv_draw::bird as J;
    let s = g.length as f32 / UNIT as f32;
    let fr = frame_turning(b, frac);
    let t = tick as f32 + frac;
    let airborne = crate::fly::airborne(b);
    let falling = matches!(b.mode, Mode::Fall { .. });
    let moving = matches!(b.mode, Mode::Walk { .. }) || airborne || falling;
    let bounding = matches!(&b.mode, Mode::Fly(f) if f.stage == FS::Air && f.bound);
    // Between ticks: on along its velocity (and its arc, ballistic), but
    // never past a solid the next tick would meet.
    let mut ahead = if moving { beyond(b, frac) } else { eased(b, frac) }.map(|v| (v * UNIT as f32) as i64);
    if falling || bounding { ahead[2] -= (0.5 * crate::units::G as f32 * frac * frac) as i64 }
    let mut to = [b.pos[0] + ahead[0], b.pos[1] + ahead[1], b.pos[2] + ahead[2]];
    if let (Some(w), true) = (w, moving) { if let Some(h) = crate::fly::first_solid(w, b.pos, to) { to = h.at } }
    let g0 = units(to);
    let mut j = vec![[0.0f32; 3]; J::COUNT];
    // The wings for a flap at phase `p` (radians), spread `open` (0 folded
    // … 1 beating), from fv-draw's stand-in.
    // Wing lengths scaled so the spread wings span `Wing::span` (the
    // stand-in's reach out from the midline is 1.16 lengths).
    let ws = g.span as f32 / (2.32 * g.length as f32);
    let wings = |j: &mut Vec<V>, body: V, p: f32, open: f32, up: f32| {
        let (flap, fold) = (0.2 + 0.85 * p.sin() + up, p.cos().max(0.0));
        for (side, ids) in [(1.0f32, J::L_WING), (-1.0, J::R_WING)] {
            let sh = comb(&[(body, 1.0), (fr.f, 0.06 * s), (fr.l, side * 0.12 * s * ws), (UP, 0.05 * s)]);
            let arm = 0.42 * s * ws * (1.0 - 0.35 * fold);
            let (sa, ca) = flap.sin_cos();
            let wrist = comb(&[(sh, 1.0), (fr.f, -0.05 * s), (fr.l, side * arm * ca), (UP, arm * sa)]);
            let a2 = flap * 1.25 - 0.5 * fold;
            let hand = 0.62 * s * ws * (1.0 - 0.3 * fold);
            let tip = comb(&[(wrist, 1.0), (fr.f, -0.15 * s - 0.3 * s * fold), (fr.l, side * hand * a2.cos()), (UP, hand * a2.sin())]);
            // Folded: along the body, tips over the tail.
            let f_sh = comb(&[(body, 1.0), (fr.f, 0.08 * s), (fr.l, side * 0.12 * s), (UP, 0.06 * s)]);
            let f_wr = comb(&[(body, 1.0), (fr.l, side * 0.14 * s)]);
            let f_tip = comb(&[(body, 1.0), (fr.f, -0.42 * s), (fr.l, side * 0.08 * s)]);
            j[ids[0]] = lerp(f_sh, sh, open);
            j[ids[1]] = lerp(f_wr, wrist, open);
            j[ids[2]] = lerp(f_tip, tip, open);
        }
    };
    let beat = |t: f32| TAU * t * 0.05 * g.flap_mhz as f32 / 1000.0;
    let mut hint = Hint::Stand;
    let mut phase = 0u8;
    // In the air (flying, falling, the push): the body over the feet' point.
    let air = match &b.mode {
        Mode::Fly(f) if f.stage == FS::Air => Some((if f.bound { 0.0 } else { 1.0 }, f.t < crate::fly::CLIMB_TICKS + 2)),
        Mode::Fall { .. } => Some((0.7, false)),
        _ => None,
    };
    if let Some((open, leaving)) = air {
        let v = b.vel;
        let hs = ((v[0] as f32).powi(2) + (v[1] as f32).powi(2)).sqrt();
        let pitch = (v[2] as f32).atan2(hs.max(1.0)).clamp(-0.5, 0.6) * 0.5;
        let body = add(g0, mul(UP, 0.12 * s));
        let along = add(mul(fr.f, pitch.cos()), mul(UP, pitch.sin()));
        let p = if falling { t * 1.7 } else { beat(t) };
        let bob = if open > 0.5 && !falling { -0.04 * s * p.sin() } else { 0.0 };
        let body = add(body, mul(UP, bob));
        j[J::BODY] = body;
        j[J::NECK] = comb(&[(body, 1.0), (along, 0.24 * s), (UP, 0.04 * s)]);
        j[J::HEAD] = comb(&[(body, 1.0), (along, 0.38 * s), (UP, 0.06 * s)]);
        j[J::BEAK] = comb(&[(body, 1.0), (along, 0.53 * s), (UP, 0.04 * s)]);
        j[J::TAIL] = comb(&[(body, 1.0), (along, -0.5 * s)]);
        wings(&mut j, body, p, open, 0.0);
        for (side, ids) in [(1.0f32, J::L_LEG), (-1.0, J::R_LEG)] {
            j[ids[0]] = comb(&[(body, 1.0), (along, -0.1 * s), (fr.l, side * 0.05 * s), (UP, -0.1 * s)]);
            j[ids[1]] = comb(&[(body, 1.0), (along, -0.26 * s), (fr.l, side * 0.04 * s), (UP, -0.12 * s)]);
        }
        hint = if falling { Hint::Alert } else if leaving { Hint::Flee } else { Hint::Fly };
        phase = ((p / TAU).rem_euclid(1.0) * 255.0) as u8;
    } else {
        // On its feet (or crouching to leave, or landing).
        let planted = |k: usize| b.feet[k].map(|p| units(p.at)).unwrap_or_else(|| comb(&[(g0, 1.0), (fr.l, side(k) * 0.07 * s)]));
        let mut feet = [planted(0), planted(1)];
        let (mut lift, mut peck, mut low, mut tall, mut sleep, mut open, mut up) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, false, 0.0f32, 0.0f32);
        let mut p = 0.0f32;
        match &b.mode {
            Mode::Walk { .. } => {
                hint = Hint::Hop;
                let gt = &b.gait;
                let pf = crate::walk::GAIT_P as f32;
                let cyc = (gt.cycle as f32 + gt.step as f32 * frac) / pf;
                let duty = (gt.duty as f32 / pf).clamp(0.05, 0.95);
                let u = cyc.rem_euclid(1.0);
                if u >= duty {
                    let q = (u - duty) / (1.0 - duty);
                    let hop = crate::fly::hop_of(b, g) as f32 / UNIT as f32;
                    lift = 0.25 * s * (PI * q).sin();
                    for (k, f) in feet.iter_mut().enumerate() {
                        let mut next = comb(&[(g0, 1.0), (fr.f, (duty * 0.5 + (1.0 - q) * (1.0 - duty)) * hop), (fr.l, side(k) * 0.07 * s)]);
                        next[2] = ground_z(w, b, next);
                        *f = add(lerp(*f, next, smooth(q)), mul(UP, lift * 0.8));
                    }
                }
                phase = (u * 255.0) as u8;
            }
            Mode::Posture(ps) => {
                use crate::wild::Posture as P;
                let k = settle(ps.t, ps.posture.settle_ticks(), frac);
                match ps.posture {
                    P::Alert => { hint = Hint::Alert; tall = k }
                    P::Graze => { hint = Hint::Graze; let c = (t / 12.0).fract(); peck = k * if c < 0.3 { (c / 0.3 * PI).sin() } else { 0.0 } }
                    P::Bedded | P::Crouch => { hint = Hint::Rest; low = k }
                    P::Curled => { hint = Hint::Sleep; low = k; sleep = k > 0.5 }
                    P::Stoop | P::Kneel | P::Sit | P::Lie => {}
                }
            }
            Mode::Lie { .. } => { hint = Hint::Rest; low = 1.2 }
            Mode::Fly(f) => match f.stage {
                FS::Crouch => { hint = Hint::Flee; low = 0.5 * settle(f.t, crate::fly::CROUCH_TICKS, frac); open = 0.3; up = 0.6 }
                FS::Push => { hint = Hint::Flee; lift = 0.06 * s * frac; tall = 1.0; open = 0.8; up = 0.5; p = beat(t) }
                _ => {
                    // Landing: wings up and spread, folding.
                    let k = settle(f.t, crate::fly::LAND_TICKS, frac);
                    open = 1.0 - k;
                    up = 0.6 * (1.0 - k);
                    p = PI * 0.5;
                }
            },
            _ => {}
        }
        let mid = lerp(feet[0], feet[1], 0.5);
        let body = comb(&[(mid, 1.0), (fr.f, -0.02 * s), (UP, (0.32 - 0.14 * low + 0.04 * tall) * s - 0.06 * s * peck + lift)]);
        j[J::BODY] = body;
        let look = if hint == Hint::Alert || hint == Hint::Stand { ((t / 30.0).floor() * 2.39996).sin() * 0.8 } else { 0.0 };
        let face = yaw(fr.f, look);
        if sleep {
            j[J::NECK] = comb(&[(body, 1.0), (fr.f, 0.1 * s), (fr.l, 0.03 * s), (UP, 0.12 * s)]);
            j[J::HEAD] = comb(&[(body, 1.0), (fr.f, 0.02 * s), (fr.l, 0.07 * s), (UP, 0.17 * s)]);
            j[J::BEAK] = comb(&[(body, 1.0), (fr.f, -0.1 * s), (fr.l, 0.1 * s), (UP, 0.14 * s)]);
        } else {
            let neck = comb(&[(body, 1.0), (fr.f, (0.16 - 0.06 * low) * s + 0.1 * s * peck), (UP, (0.16 - 0.08 * low + 0.06 * tall) * s - 0.25 * s * peck)]);
            j[J::NECK] = neck;
            j[J::HEAD] = comb(&[(neck, 1.0), (face, 0.08 * s + 0.06 * s * peck), (UP, (0.08 + 0.03 * tall) * s - 0.18 * s * peck)]);
            let bd = norm(add(face, mul(UP, -0.15 - 2.5 * peck)));
            j[J::BEAK] = add(j[J::HEAD], mul(bd, 0.16 * s));
        }
        j[J::TAIL] = comb(&[(body, 1.0), (fr.f, -0.45 * s), (UP, (-0.06 + 0.12 * peck) * s)]);
        wings(&mut j, body, p, open, up);
        let leg = 0.13 * s;
        for (k, ids) in [(0usize, J::L_LEG), (1, J::R_LEG)] {
            let hip = comb(&[(body, 1.0), (fr.l, side(k) * 0.06 * s), (UP, -0.12 * s)]);
            let (knee, foot) = two_bone(hip, feet[k], leg, leg, mul(fr.f, -1.0));
            j[ids[0]] = knee;
            j[ids[1]] = foot;
        }
    }
    if let Some(w) = w { clear_of_cells(&mut j, Plan::Bird, w); bird_clear(&mut j, g0, w) }
    let (_, colours, marks, shape) = animal_look(&b.build).unwrap();
    Figure {
        id: b.id,
        plan: Plan::Bird,
        at: g0,
        joints: j,
        hint,
        phase,
        size: s,
        colours,
        facing: [fr.f[0], fr.f[1]],
        dead: if b.harm >= 1000 { 1 } else { 0 }, over_its_body: false,
        shape,
        marks,
        held: [None, None],
    }
}

/// The last word on a bird's figure (render side): every bone, from the
/// body out, sampled at 41 points (each 1/40 of it); one that passes
/// through a solid cell is shortened toward its root until none of its
/// points does. The body itself, if in a solid, is pulled toward the
/// feet's point `g0` (open: the sim keeps it so); the wing roots, which
/// hang off the body without a bone, likewise toward the body.
fn bird_clear(j: &mut [V], g0: V, w: &World) {
    use fv_draw::bird as J;
    let solid = |p: V| crate::ground::solid(w, cell_at(p));
    let clear = |a: V, c: V| (0..=40).all(|i| !solid(lerp(a, c, i as f32 / 40.0)));
    // Shorten a → c until clear (the root `a` is clear).
    let fix = |a: V, c: V| -> V {
        let mut c = c;
        for _ in 0..40 {
            if clear(a, c) { return c }
            let k = (0..=40).find(|&i| solid(lerp(a, c, i as f32 / 40.0))).unwrap_or(40);
            c = lerp(a, c, ((k as f32 - 1.0) / 40.0).max(0.0) * 0.95);
        }
        a
    };
    if solid(j[J::BODY]) { j[J::BODY] = fix(g0, j[J::BODY]) }
    for root in [J::L_WING[0], J::R_WING[0]] { j[root] = fix(j[J::BODY], j[root]) }
    for &(a, c, _, _, _) in Plan::Bird.bones() {
        if a != c { j[c] = fix(j[a], j[c]) }
    }
}
