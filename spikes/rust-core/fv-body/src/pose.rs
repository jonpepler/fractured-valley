//! The drawn pose of a body: all 16 biped joints of an `fv_draw::Figure`,
//! in world cells.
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
//!   [`GET_UP`] ticks of lying it gets up through a kneel (minimum-jerk
//!   keys), ending exactly on the standing pose.
//! - **Eat**: the food hand to the mouth on `eat::hand_at_mouth`'s
//!   minimum-jerk curve, the head dipping to meet it.
//! - **Joint**: a hug puts both hands on the partner's back; a carrier
//!   holds the carried body over its shoulder (walking if it walks); the
//!   carried body drapes over the shoulder, head down behind.
//! - **Climb**: facing the wall, hands and feet on their holds
//!   (`climb::points`), the pelvis out from the wall over the contacts.

use crate::body::*;
use crate::units::CELL;
use fv_core::world::World;
use fv_draw::biped::*;
use fv_draw::{Figure, Hint, Plan};

type V = [f32; 3];

fn add(a: V, b: V) -> V { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
fn sub(a: V, b: V) -> V { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn mul(a: V, s: f32) -> V { [a[0] * s, a[1] * s, a[2] * s] }
fn dot(a: V, b: V) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn len(a: V) -> f32 { dot(a, a).sqrt() }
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

/// Ticks a lying body takes to get up (the last of its `Lie` ticks).
pub const GET_UP: f32 = 10.0;
/// One breath, ticks (4 s).
const BREATH: f32 = 80.0;
/// The foot joint sits this far above the sole (ankle and shoe), cells.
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

/// The body's proportions in cells.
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
        let h = b.height as f32;
        let leg = b.leg as f32 / CELL as f32;
        let arm = b.arm as f32 / CELL as f32;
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

fn frame_of(facing: [i64; 2]) -> Frame { frame_dir([facing[0] as f32, facing[1] as f32, 0.0]) }

/// Rotate `v` about the vertical by `a` radians.
fn yaw(v: V, a: f32) -> V { let (s, c) = a.sin_cos(); [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]] }

fn cells(p: [i64; 3]) -> V { [p[0] as f32 / CELL as f32, p[1] as f32 / CELL as f32, p[2] as f32 / CELL as f32] }

/// Left is side +1 (foot and hand 0), right −1 (1).
fn side(k: usize) -> f32 { if k == 0 { 1.0 } else { -1.0 } }

/// The joints, filled in pieces.
#[derive(Clone)]
struct Pose([V; COUNT]);

impl Pose {
    fn new() -> Pose { Pose([[0.0; 3]; COUNT]) }

    /// Spine, head and shoulders from the pelvis along a torso direction
    /// `t` (unit), a twist of the shoulders (radians), a breath (cells the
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
}

/// Where the ground is under a point, for the swing foot's next plant:
/// from the world if given (as `walk::step` looks for it), else the
/// body's own sole height.
fn ground_z(w: Option<&World>, b: &Body, at: V) -> f32 {
    let fallback = b.pos[2] as f32 / CELL as f32;
    let Some(w) = w else { return fallback };
    let (x, y) = (at[0].floor() as i64, at[1].floor() as i64);
    match crate::ground::support(w, x, y, b.feet_cell()[2] - 1, b.build.step_up, b.build.step_down) {
        Some(z) => crate::ground::top_um(z) as f32 / CELL as f32,
        None => fallback,
    }
}

/// Foot `k`'s place: its plant, or beside the body (as `walk::stand_feet`).
fn foot_at(b: &Body, fr: Frame, k: usize) -> V {
    match b.feet[k] { Some(pl) => cells(pl.at), None => add(cells(b.pos), mul(fr.l, side(k))) }
}

/// A figure for the renderer, with no world to look at (the swing foot's
/// next plant is guessed at the body's own height) and no partner. `tick`
/// is the world's tick and `frac` (0 … 1) how far on toward the next.
pub fn figure(b: &Body, tick: u64, frac: f32) -> Figure { figure_in(b, None, None, tick, frac) }

/// A figure, looking at the world for where the swing foot will land and,
/// for two-body acts, at the partner.
pub fn figure_in(b: &Body, w: Option<&World>, partner: Option<&Body>, tick: u64, frac: f32) -> Figure {
    let r = Rig::of(&b.build);
    let fr = frame_of(b.facing);
    let t = tick as f32 + frac;
    let (pose, hint, phase) = match &b.mode {
        Mode::Stand => (stand(b, &r, fr, t), Hint::Stand, 0),
        Mode::Walk { speed, .. } => walk(b, w, &r, fr, *speed, frac),
        Mode::Fall { .. } => (fall(b, &r, fr, t, frac), Hint::Alert, 0),
        Mode::Lie { ticks } => {
            let up = 1.0 - (*ticks as f32 - frac) / GET_UP;
            let p = if up <= 0.0 { lie(b, &r, fr, t) } else { get_up(b, &r, fr, t, up) };
            (p, Hint::Rest, 0)
        }
        Mode::Climb(c) => (climb(b, &r, fr, t, c), Hint::Stand, 0),
        Mode::Eat(e) => (eat(b, &r, fr, t, e), Hint::Graze, 0),
        Mode::Joint(j) => joint(b, w, &r, fr, t, frac, j, partner.filter(|p| p.id == j.partner)),
    };
    let moving = matches!(b.mode, Mode::Walk { .. } | Mode::Fall { .. } | Mode::Joint(_));
    let at = if moving { add(cells(b.pos), mul(cells(b.vel), frac)) } else { cells(b.pos) };
    Figure {
        id: b.id,
        plan: Plan::Biped,
        at,
        joints: pose.0.to_vec(),
        hint,
        phase,
        size: r.height,
        colours: colours(b.id),
        facing: [fr.f[0], fr.f[1]],
        dead: if b.harm >= 1000 { 1 } else { 0 },
        ..Figure::default()
    }
}

/// Every body's figure; two-body acts see their partner.
pub fn figures(list: &[Body], w: Option<&World>, tick: u64, frac: f32) -> Vec<Figure> {
    list.iter().map(|b| {
        let partner = match &b.mode { Mode::Joint(j) => list.iter().find(|o| o.id == j.partner), _ => None };
        figure_in(b, w, partner, tick, frac)
    }).collect()
}

/// Clothes, skin and hair vary by body so people tell apart (view only).
fn colours(id: u64) -> [[u8; 3]; 7] {
    const CLOTH: [[u8; 3]; 5] = [[70, 95, 150], [160, 70, 55], [80, 125, 70], [175, 145, 70], [115, 80, 135]];
    const SKIN: [[u8; 3]; 4] = [[224, 182, 150], [190, 140, 105], [140, 95, 65], [100, 68, 48]];
    const HAIR: [[u8; 3]; 4] = [[55, 38, 26], [22, 20, 18], [160, 120, 65], [115, 52, 30]];
    let i = id as usize;
    [SKIN[i % 4], CLOTH[i % 5], HAIR[(i / 2 + i) % 4], [0; 3], [0; 3], [0; 3], [0; 3]]
}

/// Standing still, breathing.
fn stand(b: &Body, r: &Rig, fr: Frame, t: f32) -> Pose {
    let mut p = Pose::new();
    let feet = [foot_at(b, fr, 0), foot_at(b, fr, 1)];
    let mid = lerp(feet[0], feet[1], 0.5);
    let breath = 0.06 * (TAU * t / BREATH).sin();
    let pelvis = [mid[0], mid[1], mid[2] + r.leg - 0.12 + breath * 0.3];
    p.upper(r, pelvis, norm(add(UP, mul(fr.f, 0.02))), fr, 0.0, breath, UP);
    p.hips(r, fr, 0.0);
    for k in 0..2 { p.leg(r, k, add(feet[k], mul(UP, SOLE)), add(fr.f, mul(fr.l, side(k) * 0.15))) }
    p.arms_hang(r, fr, [0.03 + 0.1 * breath; 2], 0.97);
    p
}

/// Walking or running at `speed_um` (module docs), from the body's plants
/// and phase. Returns the pose, the hint, and the cycle phase for
/// `Figure::phase`.
fn walk(b: &Body, w: Option<&World>, r: &Rig, fr: Frame, speed_um: i64, frac: f32) -> (Pose, Hint, u8) {
    let run = speed_um >= crate::walk::run_speed(b.build.leg);
    let half = (crate::walk::stride(speed_um, b.build.leg) / 2).max(1) as f32;
    // How far through this step; a frame past the next plant holds there.
    let u = ((b.phase as f32 + speed_um as f32 * frac) / half).clamp(0.0, 1.0);
    let half_c = half / CELL as f32;
    let p = add(cells(b.pos), mul(cells(b.vel), frac));
    let sw = b.swing;
    let st = sw ^ 1;
    let stance = foot_at(b, fr, st);
    let old = foot_at(b, fr, sw);
    // The next plant: a quarter stride ahead of where the pelvis will be at
    // the end of this step (where `walk::step` plants it).
    let ahead = (1.0 - u) * half_c + half_c * 0.5;
    let mut target = comb(&[(p, 1.0), (fr.f, ahead), (fr.l, side(sw))]);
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
    let speed_c = speed_um as f32 / CELL as f32;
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
    let mut p = add(cells(b.pos), mul(cells(b.vel), frac));
    // Gravity over the part tick (the sim moves v − G/2 a tick).
    p[2] -= 0.5 * crate::units::G as f32 / CELL as f32 * frac * frac;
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

/// Flat on the ground along the facing, face down, head where it was
/// going, arms out; breathing hard.
fn lie(b: &Body, r: &Rig, fr: Frame, t: f32) -> Pose {
    let g = cells(b.pos);
    let breath = 0.1 * (TAU * t / (BREATH * 0.5)).sin();
    let mut pose = Pose::new();
    let pelvis = add(g, mul(UP, 1.3));
    let torso = norm(add(fr.f, mul(UP, 0.03)));
    pose.upper(r, pelvis, torso, fr, 0.0, 0.0, norm(add(torso, mul(UP, 0.2))));
    pose.0[CHEST][2] += breath;
    pose.0[HEAD][2] = g[2] + 1.1;
    pose.hips(r, fr, 0.0);
    // Legs straight back, a little apart, one knee drawn up a bit.
    for k in 0..2 {
        let s = side(k);
        let mut foot = comb(&[(pose.hip(k), 1.0), (fr.f, -r.leg_reach() * if k == 0 { 0.97 } else { 0.85 }), (fr.l, s * 0.8)]);
        foot[2] = g[2] + 0.6;
        pose.leg(r, k, foot, comb(&[(UP, -1.0), (fr.l, s * 0.6)]));
    }
    // Arms out on the ground, one ahead, one by the side.
    for k in 0..2 {
        let s = side(k);
        let mut hand = comb(&[(pose.shoulder(k), 1.0), (fr.f, if k == 0 { 2.5 } else { -0.5 }), (fr.l, s * 4.0)]);
        hand[2] = g[2] + 0.5;
        pose.arm(r, k, hand, comb(&[(UP, 1.0), (fr.f, -0.5)]));
    }
    pose
}

/// Kneeling on the left knee, right foot planted ahead, hands on the
/// right knee: the middle key of getting up.
fn kneel(b: &Body, r: &Rig, fr: Frame) -> Pose {
    let g = cells(b.pos);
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

/// Getting up: lie → kneel → stand as `up` goes 0 … 1, each half on a
/// minimum-jerk curve.
fn get_up(b: &Body, r: &Rig, fr: Frame, t: f32, up: f32) -> Pose {
    let up = up.clamp(0.0, 1.0);
    if up < 0.5 { lie(b, r, fr, t).blend(&kneel(b, r, fr), min_jerk(up * 2.0)) } else { kneel(b, r, fr).blend(&stand(b, r, fr, t), min_jerk(up * 2.0 - 1.0)) }
}

/// Climbing: facing the wall (`Climbing::into`), each hand and foot on its
/// hold (`climb::points`, which also moves the limb in the air), the pelvis
/// a little out from the wall over the middle of the contacts, at the
/// soles' height plus most of a leg; knees out to the sides, elbows down.
/// A limb with no hold reaches up (hands) or rests on the wall (feet).
fn climb(b: &Body, r: &Rig, fr: Frame, t: f32, c: &crate::climb::Climbing) -> Pose {
    let g = cells(b.pos);
    let fr = if c.into != [0, 0] { frame_dir([c.into[0] as f32, c.into[1] as f32, 0.0]) } else { fr };
    let pts: Vec<Option<V>> = crate::climb::points(c).iter().map(|p| p.map(cells)).collect();
    let on: Vec<V> = pts.iter().flatten().copied().collect();
    // Where the wall is along the facing (the furthest contact), and the
    // middle of the contacts across it.
    let (wall, across) = if on.is_empty() { (dot(g, fr.f) + 2.0, dot(g, fr.l)) } else {
        (on.iter().map(|p| dot(*p, fr.f)).fold(f32::MIN, f32::max), on.iter().map(|p| dot(*p, fr.l)).sum::<f32>() / on.len() as f32)
    };
    let mut pelvis = add(mul(fr.f, wall - 2.5), mul(fr.l, across));
    pelvis[2] = g[2] + 0.82 * r.leg;
    let mut pose = Pose::new();
    let breath = 0.05 * (TAU * t / (BREATH * 0.6)).sin();
    pose.upper(r, pelvis, norm(comb(&[(UP, 1.0), (fr.f, 0.18)])), fr, 0.0, breath, norm(comb(&[(UP, 1.0), (fr.f, -0.1)])));
    pose.hips(r, fr, 0.0);
    for k in 0..2 {
        let s = side(k);
        let hand = pts[k].unwrap_or_else(|| comb(&[(pose.shoulder(k), 1.0), (UP, 3.5), (fr.f, 2.0)]));
        pose.arm(r, k, hand, comb(&[(fr.f, -0.6), (UP, -1.0), (fr.l, s * 0.6)]));
        let foot = pts[k + 2].map(|p| add(p, mul(UP, SOLE))).unwrap_or_else(|| comb(&[(g, 1.0), (fr.l, s * 1.2), (UP, SOLE)]));
        pose.leg(r, k, foot, comb(&[(fr.f, -0.4), (fr.l, s), (UP, 0.3)]));
    }
    pose
}

/// Eating: the hand with the food to the mouth and back on
/// `eat::hand_at_mouth`'s minimum-jerk curve; the head dips to meet it.
fn eat(b: &Body, r: &Rig, fr: Frame, t: f32, e: &crate::eat::Eating) -> Pose {
    let mut pose = stand(b, r, fr, t);
    let k = e.hand.min(1);
    let s = side(k);
    let up = crate::eat::hand_at_mouth(e) as f32 / 1000.0;
    let mouth = comb(&[(pose.0[HEAD], 1.0), (fr.f, 0.9), (UP, -0.5), (fr.l, s * 0.15)]);
    let rest = comb(&[(pose.shoulder(k), 1.0), (UP, -r.arm_reach() * 0.6), (fr.f, 2.0)]);
    pose.arm(r, k, lerp(rest, mouth, up), comb(&[(UP, -1.0), (fr.l, s)]));
    pose.0[HEAD] = add(pose.0[HEAD], mul(fr.f, 0.25 * up));
    pose
}

/// Two-body acts (`joint`).
#[allow(clippy::too_many_arguments)]
fn joint(b: &Body, w: Option<&World>, r: &Rig, fr: Frame, t: f32, frac: f32, j: &crate::joint::Joint, partner: Option<&Body>) -> (Pose, Hint, u8) {
    use crate::joint::Role;
    let anchor = cells(j.anchor);
    match j.role {
        Role::Hug => {
            // Face the partner (or the anchor), hands on their back.
            let to = match partner { Some(o) => sub(cells(o.pos), cells(b.pos)), None => sub(anchor, cells(b.pos)) };
            let fr = if to[0].abs() + to[1].abs() > 0.1 { frame_dir(to) } else { fr };
            let mut pose = stand(b, r, fr, t);
            // Lean in a little.
            let lean = mul(fr.f, 0.4);
            for i in [CHEST, NECK, HEAD, L_SHOULDER, R_SHOULDER] { pose.0[i] = add(pose.0[i], lean) }
            let their_chest = match partner { Some(o) => comb(&[(cells(o.pos), 1.0), (UP, 0.7 * o.build.height as f32)]), None => add(anchor, mul(fr.f, 1.2)) };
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
            let walking = b.vel[0] != 0 || b.vel[1] != 0;
            let (mut pose, hint, ph) = if walking { walk(b, w, r, fr, j.speed.max(1), frac) } else { (stand(b, r, fr, t), Hint::Stand, 0) };
            // The carried body lies over the left shoulder: the left hand on
            // the back of its legs in front, the right on its back behind.
            let rise = (j.rise as f32 / crate::joint::CARRY_RISE as f32).clamp(0.0, 1.0);
            let sh = pose.shoulder(0);
            let hold = [comb(&[(sh, 1.0), (fr.f, 1.4), (UP, 0.3)]), comb(&[(sh, 1.0), (fr.f, -1.0), (UP, 0.6), (fr.l, -0.5)])];
            // While lifting, the hands start low in front (under the
            // partner) and come up.
            let low = comb(&[(pose.0[PELVIS], 1.0), (fr.f, 2.2)]);
            for k in 0..2 {
                let hand = lerp(add(low, mul(fr.l, side(k) * 0.8)), hold[k], min_jerk(rise));
                pose.arm(r, k, hand, comb(&[(fr.f, -0.5), (UP, -1.0), (fr.l, side(k))]));
            }
            (pose, hint, ph)
        }
        Role::Carried => {
            let rise = (j.rise as f32 / crate::joint::CARRY_RISE as f32).clamp(0.0, 1.0);
            let start = stand(b, r, fr, t);
            let Some(c) = partner else { return (start, Hint::Rest, 0) };
            // Over the carrier's shoulder: hips on it, head and arms down
            // its back, legs down its front.
            let cf = frame_of(c.facing);
            let cr = Rig::of(&c.build);
            let shoulder = add(comb(&[(cells(c.pos), 1.0), (cells(c.vel), frac), (UP, 0.82 * cr.height)]), mul(cf.l, cr.shoulders));
            let mut d = Pose::new();
            let pelvis = comb(&[(shoulder, 1.0), (UP, 1.2), (cf.f, 0.3)]);
            let torso = norm(comb(&[(cf.f, -0.55), (UP, -0.85)]));
            let back = Frame { f: mul(cf.f, -1.0), l: mul(cf.l, -1.0) };
            d.upper(r, pelvis, torso, back, 0.0, 0.0, torso);
            d.hips(r, back, 0.0);
            for k in 0..2 {
                let foot = comb(&[(d.hip(k), 1.0), (cf.f, 2.5), (UP, -r.leg_reach() * 0.75), (cf.l, -side(k) * 0.3)]);
                d.leg(r, k, foot, comb(&[(cf.f, 1.0), (UP, 0.5)]));
                let hand = comb(&[(d.shoulder(k), 1.0), (UP, -r.arm_reach() * 0.95), (cf.f, -0.5 + 0.3 * (t * 0.4 + k as f32).sin())]);
                d.arm(r, k, hand, cf.f);
            }
            (start.blend(&d, min_jerk(rise)), Hint::Rest, 0)
        }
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
struct Track { id: u64, kind: u8, last: Vec<V>, offset: Vec<V>, since: f32, over: f32 }

fn kind(m: &Mode) -> u8 {
    match m { Mode::Stand => 0, Mode::Walk { .. } => 1, Mode::Fall { .. } => 2, Mode::Lie { .. } => 3, Mode::Climb(_) => 4, Mode::Joint(_) => 5, Mode::Eat(_) => 6 }
}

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

impl Smoother {
    /// Smooth `fig`, the pose of `b` at `tick + frac`. Call once per drawn
    /// frame per body, in time order.
    pub fn apply(&mut self, b: &Body, tick: u64, frac: f32, mut fig: Figure) -> Figure {
        let t = tick as f32 + frac;
        let k = kind(&b.mode);
        let n = fig.joints.len();
        match self.bodies.iter_mut().find(|s| s.id == b.id) {
            None => self.bodies.push(Track { id: b.id, kind: k, last: fig.joints.clone(), offset: vec![[0.0; 3]; n], since: t, over: 1.0 }),
            Some(s) => {
                if s.kind != k && s.last.len() == n {
                    // Blend from what was last drawn (itself maybe mid-blend).
                    s.offset = s.last.iter().zip(&fig.joints).map(|(a, b)| sub(*a, *b)).collect();
                    s.over = blend_ticks(s.kind, k);
                    s.since = t;
                    s.kind = k;
                }
                let w = 1.0 - min_jerk((t - s.since) / s.over);
                if w > 0.0 { for (j, o) in fig.joints.iter_mut().zip(&s.offset) { *j = add(*j, mul(*o, w)) } }
                s.last = fig.joints.clone();
            }
        }
        fig
    }

    /// Forget bodies that are gone.
    pub fn retain(&mut self, ids: &[u64]) { self.bodies.retain(|s| ids.contains(&s.id)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::*;

    const KG: i64 = 1_000_000_000;

    fn person() -> Body { Body::new(1, Build::PERSON, 70 * KG, [10 * CELL, 10 * CELL, 4 * CELL], 1_000_000) }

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
        b.mode = Mode::Walk { goal: [40 * CELL, 10 * CELL], speed };
        b.vel = [speed, 0, 0];
        let half = crate::walk::stride(speed, b.build.leg) / 2;
        b.phase = (half as f32 * share) as i64;
        b.swing = 0;
        // As `walk::step` leaves them: the right foot planted a quarter
        // stride ahead of where the step began, the left a quarter behind.
        let x0 = b.pos[0] - b.phase;
        b.feet[1] = Some(Plant { cell: [0, 0, 3], at: [x0 + half / 2, b.pos[1] - 100_000, 4 * CELL] });
        b.feet[0] = Some(Plant { cell: [0, 0, 3], at: [x0 - half / 2, b.pos[1] + 100_000, 4 * CELL] });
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
            let st = cells(b.feet[1].unwrap().at);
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
        let step = b.vel[0] as f32 / CELL as f32;
        assert!((m.at[0] - a.at[0] - step * 0.5).abs() < 1e-3);
        for k in 0..COUNT { assert!(d(a.joints[k], m.joints[k]) < 1.5, "joint {k} jumps") }
    }

    #[test]
    fn a_running_body_has_a_flight_phase() {
        let mut b = walker(0.0);
        let speed = mm_s(3_500);
        b.mode = Mode::Walk { goal: [80 * CELL, 10 * CELL], speed };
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
    fn the_smoother_blends_a_mode_change_then_lets_go() {
        let mut b = walker(0.5);
        let mut s = Smoother::default();
        let a = s.apply(&b, 0, 0.0, figure(&b, 0, 0.0));
        b.mode = Mode::Fall { from_z: b.pos[2] };
        b.feet = [None, None];
        let first = s.apply(&b, 1, 0.0, figure(&b, 1, 0.0));
        // The first frame after the change is where the last one was.
        for k in 0..COUNT { assert!(d(first.joints[k], a.joints[k]) < 1e-4) }
        let later = s.apply(&b, 20, 0.0, figure(&b, 20, 0.0));
        assert_eq!(later, figure(&b, 20, 0.0));
    }

    #[test]
    fn every_mode_draws_whole_bones() {
        use crate::joint::{Joint, Role, Stage};
        let r = Rig::of(&Build::PERSON);
        let mut b = person();
        let mut other = person();
        other.id = 2;
        other.pos[0] += 4 * CELL;
        let j = |role| Joint { partner: 2, start: 0, role, anchor: [10 * CELL + 2 * CELL, 10 * CELL, 16 * CELL], t: 3, stage: Stage::Hold, goal: None, speed: 0, rise: crate::joint::CARRY_RISE };
        // A climb as `climb::start` begins one, at a wall 2 cells ahead.
        let climbing = {
            let t = fv_core::units::celsius(15);
            let mut w = World::new(20, 20, 30, 7, t);
            let subs = w.subs.clone();
            let stone = fv_core::cell::Cell::solid_of(fv_core::substance::STONE, 1000, 2, t, &subs);
            for x in 0..20 { for y in 0..20 { for z in 0..4 { w.set(x, y, z, stone) } for z in 4..if y >= 12 { 24 } else { 4 } { w.set(x, y, z, stone) } } }
            let mut c = person();
            c.pos = [10 * CELL + 50_000, 10 * CELL + 50_000, 4 * CELL];
            assert_eq!(crate::climb::start(&mut c, &w, [10 * CELL + 50_000, 13 * CELL, 24 * CELL]), None);
            let Mode::Climb(k) = c.mode else { panic!("not climbing") };
            k
        };
        for m in [Mode::Climb(climbing),
                  Mode::Eat(crate::eat::Eating { hand: 1, tick: 7, bites: 0, mass: 0, energy: 0 }),
                  Mode::Joint(j(Role::Hug)), Mode::Joint(j(Role::Carrier)), Mode::Joint(j(Role::Carried))] {
            b.mode = m;
            for t in 0..40 {
                let f = figure_in(&b, None, Some(&other), t, 0.3);
                bones_keep_length(&f, &r);
            }
        }
    }
}
