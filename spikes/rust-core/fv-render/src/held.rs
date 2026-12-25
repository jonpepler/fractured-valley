//! What a figure under a dozen art pixels long is drawn as (WO30). The looks
//! themselves are data, in [`crate::small_looks`].
//!
//! A small animal on the move is drawn as it came, every frame, in its own
//! look (ears, marks). One that is still (resting, asleep, sitting up, dead)
//! has a drawn picture or pose. Lying down, getting up and a fox's pounce
//! have drawn poses, and it goes smoothly from each to the next.
//!
//! **Stepped** (`Renderer::hold_poses`, off by default), one on the move is
//! held too, in one pose at a time: the rest of this is about that. Each beat of a stride has one pose, set on the art pixels' grid. So a
//! stride has a set number of outlines, the same wherever it is. Drawing only:
//! the simulation, and the figures a caller hands over, are untouched.
//!
//! **Nothing is remembered between frames.** A beat's pose and place are worked
//! out from the figure as it is now: its phase says how far into the beat it
//! is, and its gait how far it has come since the beat began. So a moment
//! looks the same played to or jumped to. It relies on a caller advancing the
//! phase by the distance gone ([`fv_draw::standin::gait_phase`]); one that
//! doesn't sees the held body slide a little within a beat.
//!
//! A hare and a fox run, sit up and pounce in drawn key poses, and otherwise
//! move on their measured bodies ([`HARE_BUILD`], [`FOX_BUILD`]), posed here at
//! the beat, as a fawn always does from the side; toward and away from us they are pictures, as songbirds are in
//! the air and hopping. All but flight and the pounce are for the ground: a
//! hare falling off a ledge is drawn as its body falls. At rest a body is as
//! it came. Other small animals that come with joints are only set on the grid:
//! their pose at the beat can't be known here.

use crate::figures::{ground_below, FigureDot, FigureLook, AIRBORNE_CELLS, FAR_BELOW, K, PX_PER_CELL};
use crate::small_looks::*;
use fv_core::view::{View, AIR, POROUS};
use fv_draw::{quadruped as Q, standin, Figure, Hint, Mark, Part, Plan};
use std::borrow::Cow;

/// A figure as drawn: held, or as it came; its art pixels, where it is a
/// picture and not a body; whether it is dressed in a small animal's look.
pub(crate) struct Drawn<'a> { pub figure: Cow<'a, Figure>, pub dots: Option<Vec<FigureDot>>, pub small: bool }
impl<'a> Drawn<'a> {
    pub fn as_is(f: &'a Figure) -> Drawn<'a> { Drawn { figure: Cow::Borrowed(f), dots: None, small: false } }
}

/// How long the shadow of an animal lying toward us or away is, of one seen from the side.
const END_ON_SHADOW: f32 = 0.65;

/// Which way the camera sees it.
#[derive(Copy, Clone, PartialEq, Debug)]
enum Seen { Side, Toward, Away }

/// What is drawn.
#[derive(Copy, Clone, PartialEq, Debug)]
enum Shows {
    /// The body, some art pixels up.
    Body(i32),
    SitUp,
    Run(usize),
    Crouch,
    Pounce(usize),
    /// An end-on picture: a hare's, a fox's or a fawn's.
    Stride(usize),
    /// A songbird's wings (up, down, folded), some art pixels up.
    Flight(usize, i32),
    /// A songbird's hop, side-on: crouched or not, some art pixels up.
    Hop(bool, i32),
    /// Lying down, asleep or not.
    Lie(bool),
    /// A step of getting down to lie.
    Settle(usize),
    Dead,
}

#[derive(Copy, Clone, PartialEq)]
enum Kin { Hare, Fox, Roe, Songbird, Other }
impl Kin {
    /// Its measured body, and the length that is for.
    fn build(self) -> Option<(standin::QuadBuild, f32)> {
        match self { Kin::Hare => Some((HARE_BUILD, HARE)), Kin::Fox => Some((FOX_BUILD, FOX)), Kin::Roe => Some((ROE_BUILD, ROE)), _ => None }
    }
}

/// Moved over the ground onto the art pixels' grid, so a body's own pixels
/// don't change with where it stands.
fn snapped(p: [f32; 3], art: f32) -> [f32; 3] {
    let (u, v) = (2.0 * (p[0] - p[1]), p[0] + p[1] - 2.0 * p[2]);
    let (du, dv) = ((u / art).round() * art - u, (v / art).round() * art - v);
    [p[0] + du * 0.25 + dv * 0.5, p[1] - du * 0.25 + dv * 0.5, p[2]]
}

fn add(p: [f32; 3], d: [f32; 3]) -> [f32; 3] { std::array::from_fn(|k| p[k] + d[k]) }
fn sub(p: [f32; 3], d: [f32; 3]) -> [f32; 3] { std::array::from_fn(|k| p[k] - d[k]) }

/// Slow out of one pose and slow into the next.
fn eased(k: f32) -> f32 { let k = k.clamp(0.0, 1.0); k * k * (3.0 - 2.0 * k) }

/// A fox's pounce that far through it: between the poses, each reached at the
/// middle of its beat; and its size, times life.
fn pouncing(phase: f32) -> (Key, f32) {
    let middle = |i: usize| (FOX_POUNCE[i].0 + if i == 0 { 0.0 } else { FOX_POUNCE[i - 1].0 }) / 2.0;
    let next = (0..FOX_POUNCE.len()).find(|&i| phase < middle(i)).unwrap_or(FOX_POUNCE.len() - 1);
    let last = next.saturating_sub(1);
    let k = if next == last { 1.0 } else { eased((phase - middle(last)) / (middle(next) - middle(last))) };
    let ((_, a, s), (_, b, t)) = (FOX_POUNCE[last], FOX_POUNCE[next]);
    (a.toward(b, k), s + (t - s) * k)
}

impl Key {
    /// This pose, `k` of the way to another.
    fn toward(&self, to: &Key, k: f32) -> Key {
        fn mix<const N: usize>(a: [[f32; 2]; N], b: [[f32; 2]; N], k: f32) -> [[f32; 2]; N] { std::array::from_fn(|i| std::array::from_fn(|n| a[i][n] + (b[i][n] - a[i][n]) * k)) }
        Key { spine: mix(self.spine, to.spine, k), tail: mix(self.tail, to.tail, k), fore: mix(self.fore, to.fore, k), hind: mix(self.hind, to.hind, k), gap: self.gap + (to.gap - self.gap) * k, wide: self.wide + (to.wide - self.wide) * k }
    }

    /// Its joints, `k` times the size, stood at `at` and heading along `dir`.
    fn joints(&self, k: f32, at: [f32; 3], dir: [f32; 2]) -> Vec<[f32; 3]> {
        let put = |p: [f32; 2], side: f32| [at[0] + (dir[0] * p[0] - dir[1] * side) * k, at[1] + (dir[1] * p[0] + dir[0] * side) * k, at[2] + p[1] * k];
        let mut j = vec![[0.0; 3]; Q::COUNT];
        for (i, p) in [Q::HIPS, Q::MID, Q::SHOULDERS, Q::NECK, Q::HEAD, Q::SNOUT].into_iter().zip(self.spine) { j[i] = put(p, 0.0) }
        for (i, p) in [Q::TAIL_ROOT, Q::TAIL_MID, Q::TAIL_TIP].into_iter().zip(self.tail) { j[i] = put(p, 0.0) }
        for (leg, side, top) in [(Q::FL, 1.0, self.fore), (Q::FR, -1.0, self.fore), (Q::BL, 1.0, self.hind), (Q::BR, -1.0, self.hind)] {
            for (n, (i, p)) in leg.into_iter().zip(top).enumerate() { j[i] = put([p[0] + side * 0.5 * self.gap * n as f32 / 3.0, p[1]], side * self.wide) }
        }
        j
    }
}

/// `p` brought toward the camera, on the same pixel, until it is clear of the
/// ground there: some way up a bank between us and a body at `base`.
pub(crate) fn clear_of_ground(view: &View, base: [f32; 3], p: [f32; 3]) -> [f32; 3] {
    let ground = Ground::new(view, base);
    // The first clear point: no further, or it would come in front of what
    // stands on the bank. The ground's own steps, not the slope they make.
    // (In a wall too tall to be ground, the height it lies at will do: what is
    // in a wall stays in it, and doesn't come out in front. Over a drop, or
    // off the view, there is nothing to be clear of.)
    let clear = |q: &[f32; 3]| {
        let (x, y) = (q[0].floor() as i32, q[1].floor() as i32);
        match ground.top(x, y) { Some(top) => q[2] >= top, None => q[2] >= base[2] || !ground.solid(x, y, base[2].floor() as i32) }
    };
    (0..100).map(|n| p.map(|v| v + 0.1 * K * n as f32)).find(clear).unwrap_or(p)
}

/// The ground round a figure standing at `base`, which is taken to be on it.
struct Ground<'a> { view: &'a View, base: [f32; 3], /** The view's own height there. */ under: Option<f32> }
impl<'a> Ground<'a> {
    fn new(view: &'a View, base: [f32; 3]) -> Ground<'a> {
        let mut g = Ground { view, base, under: None };
        g.under = g.smooth(base[0], base[1]);
        g
    }

    /// Whether a cell holds something to stand on, or to stand in the way.
    fn solid(&self, x: i32, y: i32, z: i32) -> bool {
        let v = self.view;
        let (x, y, z) = (x - v.at[0], y - v.at[1], z - v.at[2]);
        if x < 0 || y < 0 || z < 0 || x >= v.nx as i32 || y >= v.ny as i32 || z >= v.nz as i32 { return false }
        let c = &v.cells[((z * v.ny as i32 + y) * v.nx as i32 + x) as usize];
        !matches!(c.kind, AIR | POROUS) || c.water_mm >= WADE_MM
    }

    /// The top of a column, going up from the figure's own height while it is
    /// solid (a step, a log lying there), else down to it: what hangs clear
    /// overhead is not ground. Standing water is, grass and leaves aren't.
    /// None out of [`REACH`]: a wall, or a drop.
    fn top(&self, x: i32, y: i32) -> Option<f32> {
        let v = self.view;
        if x < v.at[0] || y < v.at[1] || x - v.at[0] >= v.nx as i32 || y - v.at[1] >= v.ny as i32 { return None }
        let solid = |z: i32| self.solid(x, y, z + v.at[2]);
        let z = self.base[2].floor() as i32 - v.at[2];
        let top = if solid(z) { (z + 1..z + REACH).find(|&z| !solid(z)) } else { (z - REACH..z).rev().find(|&z| solid(z)).map(|z| z + 1) };
        top.map(|z| (z + v.at[2]) as f32)
    }

    /// The mean of three by three columns' tops, weighted by nearness, so a
    /// slope of single steps is a slope.
    fn smooth(&self, px: f32, py: f32) -> Option<f32> {
        let (x, y) = (px.floor() as i32, py.floor() as i32);
        self.top(x, y)?;
        let (mut sum, mut all) = (0.0, 0.0);
        for (cx, cy) in (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (x + dx, y + dy))) {
            let Some(z) = self.top(cx, cy) else { continue };
            let w = |c: i32, q: f32| (1.5 - (c as f32 + 0.5 - q).abs()).max(0.0);
            let w = w(cx, px) * w(cy, py);
            sum += w * z;
            all += w;
        }
        Some(sum / all)
    }

    /// How high the ground is at an xy; as high as `base` where that can't
    /// be told, or where it would be a wall or a drop from there.
    fn at(&self, x: f32, y: f32) -> f32 {
        let most = STEP + STEEP * (x - self.base[0]).hypot(y - self.base[1]);
        match (self.under, self.smooth(x, y)) { (Some(a), Some(b)) if (b - a).abs() <= most => self.base[2] + b - a, _ => self.base[2] }
    }
}

/// Less than half an art pixel off is not worth a change of outline.
fn kept(d: f32) -> f32 { if d.abs() < SLACK { 0.0 } else { d } }

/// A key pose stood at `at` set on the ground (its height at an xy): the body
/// tilted by the line between the ground a little ahead and behind (not one
/// `upright`), each foot as far off the ground under it as off the level, and
/// the leg between them shared out, its head clear of the ground.
fn settle(j: &mut [[f32; 3]], ground: &dyn Fn(f32, f32) -> f32, at: [f32; 3], dir: [f32; 2], upright: bool) {
    let along = |p: [f32; 3]| (p[0] - at[0]) * dir[0] + (p[1] - at[1]) * dir[1];
    let ahead = |x: f32| ground(at[0] + dir[0] * x, at[1] + dir[1] * x) - at[2];
    let (back, front) = (ahead(-FEEL), ahead(FEEL));
    let tilt = if upright { 0.0 } else { ((front - back) / (2.0 * FEEL)).clamp(-TILT, TILT) };
    for p in j.iter_mut() { p[2] += tilt * along(*p) }
    for leg in [Q::FL, Q::FR, Q::BL, Q::BR] {
        let foot = j[leg[3]];
        let own = kept(ground(foot[0], foot[1]) - at[2] - tilt * along(foot));
        for (n, i) in leg.into_iter().enumerate() { j[i][2] += own * n as f32 / 3.0 }
    }
    // A nose to the ground is on it, not in it (felt a little ahead, where a
    // slope is higher).
    for i in [Q::HEAD, Q::SNOUT] { j[i][2] = j[i][2].max(ground(j[i][0] + dir[0], j[i][1] + dir[1]) + NOSE) }
}

fn kin(f: &Figure, across: f32) -> Kin {
    let own = |m: Mark| f.marks.iter().find(|x| x.0 == m).map(|x| x.1);
    let sum = |c: [u8; 3]| c.iter().map(|&v| v as u32).sum::<u32>();
    match f.plan {
        Plan::Quadruped if fv_draw::standin::crouch(&f.shape) >= 0.5 => Kin::Hare,
        // A brush and dark stockings.
        Plan::Quadruped if f.shape.bushy_tail && own(Mark::Legs).is_some_and(|c| 2 * sum(c) < sum(f.colours[Part::Fur as usize])) => Kin::Fox,
        // A pale rump, no brush.
        Plan::Quadruped if !f.shape.bushy_tail && own(Mark::Rump).is_some() => Kin::Roe,
        Plan::Bird if (3.5..=4.5).contains(&across) => Kin::Songbird,
        _ => Kin::Other,
    }
}

/// (Its `size` in 10 cm.) An animal's pictures lying down: resting from the side, toward us and away;
/// and asleep. None for one they don't fit.
fn lies(kin: Kin, size: f32) -> Option<[[Pic; 3]; 2]> {
    let of = [(Kin::Hare, HARE_LIES, HARE_REST, HARE_SLEEP), (Kin::Fox, FOX_LIES, FOX_REST, FOX_SLEEP), (Kin::Roe, FAWN_LIES, FAWN_REST, FAWN_SLEEP), (Kin::Roe, ROE_LIES, ROE_REST, ROE_SLEEP), (Kin::Hare, LEVERET_LIES, [LEVERET; 3], [LEVERET; 3]), (Kin::Fox, CUB_LIES, [CUB; 3], [CUB; 3])];
    of.into_iter().find(|x| x.0 == kin && x.1.contains(&size)).map(|x| [x.2, x.3])
}

/// An animal so long (10 cm) lying dead, and its bones.
fn dead(kin: Kin, size: f32) -> Option<Dead> {
    match kin {
        Kin::Roe if ROE_LIES.contains(&size) => Some(ROE_DEAD),
        Kin::Roe if FAWN_LIES.contains(&size) => Some(FAWN_DEAD),
        Kin::Fox if FOX_LIES.contains(&size) => Some(FOX_DEAD),
        Kin::Hare if HARE_LIES.contains(&size) => Some(HARE_DEAD),
        Kin::Fox | Kin::Hare if size < 4.3 => Some(YOUNG_DEAD),
        Kin::Songbird => Some(BIRD_DEAD),
        _ => None,
    }
}

/// What is left of a dead animal's picture: its coat drawn in to its bones,
/// the furthest from them first (roughly: in an order of its own), then the
/// bones themselves where the last of it went.
fn remains((middle, coat, bones): ([i32; 2], Pic, Pic), left: bool, f: &Figure) -> Vec<FigureDot> {
    let own = |d: &FigureDot| { let h = (f.id ^ ((d.col as u64) << 40) ^ ((d.row as u64) << 52)).wrapping_mul(0x9e37_79b9_7f4a_7c15); ((h ^ h >> 31).wrapping_mul(0xbf58_476d_1ce4_e5b9) >> 56) as i32 };
    let mut out = dots(coat, 0, left, f);
    let bones = dots(bones, 0, left, f);
    let off = |d: &FigureDot| bones.iter().map(|b| (b.col - d.col).pow(2) + (b.row - d.row).pow(2)).min().unwrap_or(0) as f32;
    let far = out.iter().map(off).fold(1.0, f32::max).sqrt();
    // When it goes, of 256: what lies over a bone in the last fifth.
    let when = |d: &FigureDot| { let o = off(d); if o == 0.0 { 200 + own(d) * 55 / 255 } else { (150.0 * (1.0 - o.sqrt() / far)) as i32 + own(d) * 49 / 255 } };
    // (The first day's 1 takes none.)
    let gone = (f.dead as i32 - 1) * 256 / (COAT_GONE as i32 - 1);
    out.retain(|d| when(d) >= gone);
    let bare: Vec<_> = bones.iter().filter(|d| when(d) < gone).copied().collect();
    out.extend(bare);
    // Its trunk over where it lies.
    let over = middle[0] - coat[0].len() as i32 / 2;
    for d in &mut out { d.col -= if left { -over } else { over }; d.row -= middle[1] }
    out
}

/// The same over the body's own cells: it sinks into them. Its ends go first
/// (roughly: in an order of its own), what stands up settles, and its colours
/// come to its coat's in the shade, as its cells wear it.
fn sinking((middle, coat, _): ([i32; 2], Pic, Pic), left: bool, f: &Figure) -> Vec<FigureDot> {
    let gone = (f.dead - 1) as f32 / 254.0;
    let (wide, high) = (coat[0].len() as f32 / 2.0, coat.len() as f32 / 2.0);
    let over = middle[0] - coat[0].len() as i32 / 2;
    let shade = f.colours[if f.plan == Plan::Bird { Part::Feather } else { Part::Fur } as usize].map(|v| v as f32 * 0.72);
    let mut out = Vec::new();
    for mut d in dots(coat, 0, left, f) {
        d.col -= if left { -over } else { over };
        d.row -= middle[1];
        let own = (f.id ^ ((d.col as u64) << 40) ^ ((d.row as u64) << 52)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let own = ((own ^ own >> 31).wrapping_mul(0xbf58_476d_1ce4_e5b9) >> 56) as f32 / 255.0;
        let out_by = ((d.col as f32 / wide).powi(2) + (d.row as f32 / high).powi(2)).sqrt().min(1.0);
        if gone > 0.0 && 0.75 * (1.0 - out_by) + 0.24 * own < gone { continue }
        d.row = if d.row > 0 { (d.row as f32 * (1.0 - 0.4 * gone)).round() as i32 } else { d.row };
        d.rgb = std::array::from_fn(|k| (d.rgb[k] as f32 + (shade[k] - d.rgb[k] as f32) * (1.5 * gone).min(1.0)) as u8);
        out.retain(|o: &FigureDot| (o.col, o.row) != (d.col, d.row));
        out.push(d);
    }
    out
}

/// The steps by which it lies down.
fn settles(kin: Kin) -> &'static [(f32, Key)] {
    match kin { Kin::Roe => &ROE_SETTLES, Kin::Fox => &FOX_SETTLES, Kin::Hare => &HARE_SETTLES, _ => &[] }
}

fn seen(facing: [f32; 2]) -> Seen {
    let to = (facing[0] + facing[1]) * std::f32::consts::FRAC_1_SQRT_2;
    if to > END_ON { Seen::Toward } else if -to > END_ON { Seen::Away } else { Seen::Side }
}

/// Whether a flying bird's own wings are folded to its body; None for one
/// sent without joints.
fn folded(f: &Figure) -> Option<bool> {
    use fv_draw::bird as B;
    let j = (f.joints.len() == B::COUNT).then_some(&f.joints)?;
    let along = |p: [f32; 3]| p[0] * f.facing[0] + p[1] * f.facing[1];
    let out = |tip: usize| { let d = sub(j[tip], j[B::BODY]); let a = along(d); (d[0] * d[0] + d[1] * d[1] + d[2] * d[2] - a * a).max(0.0).sqrt() };
    Some(out(B::L_WING[2]).max(out(B::R_WING[2])) < 0.2 * f.size)
}

/// What to draw, and the phase at which its beat began (cycles).
fn shows(f: &Figure, kin: Kin, seen: Seen, grounded: bool, clock: f32) -> (Shows, f32) {
    use Hint::*;
    let phase = f.phase as f32 / 256.0;
    let (speed, period) = standin::gait_shaped(f.plan, f.size, f.hint, &f.shape);
    // The beat of `n` equal ones it is in.
    let beat = |n: usize| { let n = n.max(1); let i = ((phase * n as f32) as usize).min(n - 1); (i, i as f32 / n as f32) };
    if f.dead > 0 { return (Shows::Dead, phase) }
    match (kin, f.hint) {
        (Kin::Songbird, Fly | Flee | Bound | Glide) => {
            // Each bird keeps its own time.
            let b = ((clock * BEAT + 1e-3).floor() as i64 as u64).wrapping_add(f.id.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 40);
            let (pic, up) = match folded(f) {
                _ if f.hint == Glide => (1, 0),
                // A body's own wings and its own rise and fall. (From the side,
                // wings down hang a row below the body: the body stays where it is.)
                Some(true) => (2, 0),
                Some(false) => ((b % 2) as usize, if seen == Seen::Side { -((b % 2) as i32) } else { 0 }),
                None => BIRD_BURST[(b % BIRD_BURST.len() as u64) as usize],
            };
            (Shows::Flight(pic, up), phase)
        }
        (Kin::Songbird, Hop) if grounded => {
            let i = BIRD_HOP.iter().position(|h| phase < h.0).unwrap_or(BIRD_HOP.len() - 1);
            let (_, crouched, up) = BIRD_HOP[i];
            (if seen == Seen::Side { Shows::Hop(crouched, up) } else { Shows::Body(up) }, if phase < BIRD_PUSH { 0.0 } else { BIRD_PUSH })
        }
        (Kin::Fox, Strike) => (Shows::Pounce(FOX_POUNCE.iter().position(|p| phase < p.0).unwrap_or(FOX_POUNCE.len() - 1)), phase),
        _ if !grounded => (Shows::Body(0), phase),
        (Kin::Songbird, Sleep) => (Shows::Lie(true), phase),
        (_, Settle) if !settles(kin).is_empty() => (Shows::Settle(settles(kin).iter().position(|s| phase < s.0).unwrap_or(settles(kin).len() - 1)), phase),
        (_, Rest | Sleep) if lies(kin, f.size / K).is_some() => (Shows::Lie(f.hint == Sleep), phase),
        (Kin::Hare | Kin::Fox | Kin::Roe, Walk | Hop | Run | Flee | Stalk) if seen != Seen::Side && match kin { Kin::Hare => HARE_END_ON, Kin::Fox => FOX_END_ON, _ => FAWN_END_ON }.contains(&(f.size / K)) => { let (i, p) = beat(2); (Shows::Stride(i), p) }
        (Kin::Hare, Alert) => (Shows::SitUp, phase),
        (Kin::Hare, Run | Flee) => {
            let i = HARE_RUN.iter().position(|h| phase < h.0).unwrap_or(HARE_RUN.len() - 1);
            (Shows::Run(i), if i == 0 { 0.0 } else { HARE_RUN[i - 1].0 })
        }
        (Kin::Fox, Threat) => (Shows::Crouch, phase),
        // Its pose at the beat is known for a measured body, or one posed by
        // the renderer. A whole number of them to a stride, near enough BEAT
        // a second.
        _ if speed > 0.0 && (f.joints.is_empty() || kin.build().is_some()) => (Shows::Body(0), beat((period * BEAT).round().clamp(4.0, BEAT) as usize).1),
        _ if f.joints.is_empty() => (Shows::Body(0), beat((period * BEAT).round().max(1.0) as usize).1),
        _ => (Shows::Body(0), phase),
    }
}

fn dots(pic: Pic, up: i32, left: bool, f: &Figure) -> Vec<FigureDot> {
    let own = |m: Mark| f.marks.iter().find(|x| x.0 == m).map(|x| x.1);
    let bird = f.plan == Plan::Bird;
    let fur = f.colours[if bird { Part::Feather } else { Part::Fur } as usize];
    let shade = |k: f32| fur.map(|v| (v as f32 * k) as u8);
    let (cap, back) = (own(Mark::Head).unwrap_or(fur), own(Mark::Back).unwrap_or(fur));
    let wide = pic.iter().map(|r| r.len()).max().unwrap_or(0) as i32;
    let mut out = Vec::new();
    for (r, row) in pic.iter().enumerate() { for (c, letter) in row.bytes().enumerate() {
        let rgb = match letter {
            b'K' if bird => cap,
            b'W' if bird => own(Mark::Face).unwrap_or(cap),
            b'Y' => own(Mark::Breast).or(own(Mark::Belly)).unwrap_or(fur),
            b'G' => back,
            b'b' => own(Mark::Wings).unwrap_or(back),
            b'K' => own(if f.shape.bushy_tail { Mark::Legs } else { Mark::EarTips }).unwrap_or(BLACK),
            b'O' => BONE,
            b'W' => own(Mark::Breast).or(own(Mark::Belly)).unwrap_or(WHITE),
            b'L' => fur,
            b'R' => own(Mark::Rump).unwrap_or(WHITE),
            b'S' => own(Mark::Spots).unwrap_or(fur),
            b'A' if f.shape.antlers >= 40 => f.colours[Part::Horn as usize],
            b'A' => continue,
            b'H' => shade(1.3),
            b'B' => shade(0.7),
            b'D' => shade(0.45),
            b'e' => own(Mark::Legs).unwrap_or(fur),
            _ => continue,
        };
        let col = c as i32 - wide / 2;
        out.push(FigureDot { col: if left { -col } else { col }, row: up + (pic.len() - 1 - r) as i32, rgb });
    } }
    out
}

/// The figures as they are drawn: small animals held, the rest as they came.
/// `clock` (s) paces wingbeats; `min_px` as in [`crate::figures::bones`].
/// `stepped`: those on the move held too, a pose a beat; if not they are
/// drawn as they came, and what has only drawn poses (lying down, getting
/// up, a pounce) goes smoothly from each to the next.
pub(crate) fn frame<'a>(view: &View, figures: &'a [Figure], look: FigureLook, min_px: f32, clock: f32, stepped: bool) -> Vec<Drawn<'a>> {
    figures.iter().map(|f| hold(view, f, look, min_px, clock, stepped).unwrap_or_else(|| Drawn::as_is(f))).collect()
}

/// This figure held, if it is one that is.
fn hold(view: &View, f: &Figure, look: FigureLook, min_px: f32, clock: f32, stepped: bool) -> Option<Drawn<'static>> {
    if look == FigureLook::Current || !matches!(f.plan, Plan::Quadruped | Plan::Bird) { return None }
    let art = look.art();
    // (As `bones` draws the smallest up to four art pixels.)
    let least = if min_px > 0.0 { 4.0 } else { 0.0 };
    let true_across = f.size * PX_PER_CELL / art;
    let across = true_across.max(least);
    let fine = |p: &[f32; 3]| p.iter().all(|v| v.is_finite() && v.abs() < crate::figures::FAR);
    if f.dead > 0 && dead(kin(f, across), f.size / K).is_none() { return None }
    let lying = (f.dead > 0 || matches!(f.hint, Hint::Rest | Hint::Sleep | Hint::Settle)) && kin(f, across) == Kin::Roe;
    if !(f.size > 0.0 && (across < SMALL || lying)) || !fine(&f.at) || !f.joints.iter().all(fine) || !(f.joints.is_empty() || f.joints.len() == f.plan.joints()) { return None }
    let l = f.facing[0].hypot(f.facing[1]);
    let way = if l > 1e-6 { [f.facing[0] / l, f.facing[1] / l] } else { [1.0, 0.0] };
    // Turning, in steps.
    let turn = std::f32::consts::TAU / TURNS;
    let a = (way[1].atan2(way[0]) / turn).round() * turn;
    let facing = [a.cos(), a.sin()];

    let kin = kin(f, across);
    let below = ground_below(view, f.at, FAR_BELOW);
    let grounded = below.is_none_or(|g| f.at[2] - g <= AIRBORNE_CELLS);
    // Lying or dead in the air (carried, falling) it isn't lying on anything.
    if !grounded && (lying || f.dead > 0) { return None }
    let seen = seen(facing);
    let (shows, began) = shows(f, kin, seen, grounded, clock);
    let (speed, period) = standin::gait_shaped(f.plan, f.size, f.hint, &f.shape);
    let phase = f.phase as f32 / 256.0;
    let moves = matches!(shows, Shows::Flight(..)) || speed > 0.0 && matches!(shows, Shows::Body(_) | Shows::Run(_) | Shows::Stride(_) | Shows::Hop(..));
    if !stepped && moves {
        let mut g = f.clone();
        dress(&mut g, kin, Shows::Body(0));
        return Some(Drawn { figure: Cow::Owned(g), dots: None, small: true });
    }
    // (Between drawn poses it goes on as it goes, not from where a beat began.)
    let blend = !stepped && matches!(shows, Shows::Settle(_) | Shows::Pounce(_));
    let began = if blend { phase } else { began };

    // Where it was when the beat began, and there on the grid. The ground is
    // as high under it as `at` says, and from there as the view's is.
    let since = speed * period * (f.phase as f32 / 256.0 - began);
    let base = [f.at[0], f.at[1], if let Shows::Pounce(_) = shows { below.unwrap_or(f.at[2]) } else { f.at[2] }];
    let flat = matches!(shows, Shows::Flight(..)) || !grounded && !matches!(shows, Shows::Pounce(_));
    let under = (!flat).then(|| Ground::new(view, base));
    let ground = |x: f32, y: f32| under.as_ref().map_or(base[2], |g| g.at(x, y));
    let on = |p: [f32; 3]| [p[0], p[1], base[2] + kept(ground(p[0], p[1]) - base[2])];
    let at = on([base[0] - way[0] * since, base[1] - way[1] * since, base[2]]);
    // (Again, as the grid may have moved it up or down the slope.)
    let at = if blend { at } else { snapped(on(snapped(at, art)), art) };

    let grown = f.size / kin.build().map_or(f.size, |b| b.1);
    let key = |k: &Key, times: f32, up: f32, settled: Option<bool>| {
        let mut j = k.joints(grown * times, add(at, [0.0, 0.0, up * grown]), facing);
        if let Some(upright) = settled { settle(&mut j, &ground, at, facing, upright) }
        j
    };
    let mut g = f.clone();
    (g.at, g.facing) = (at, facing);
    g.phase = (began * 256.0).round() as u8;
    g.joints = match shows {
        Shows::SitUp => key(&HARE_SIT_UP, 1.0, 0.0, Some(true)),
        Shows::Run(i) => key(&HARE_RUN[i].1, HARE_RUN_SIZE, 0.0, Some(false)),
        Shows::Crouch => key(&FOX_CROUCH, 1.0, 0.0, Some(false)),
        // Standing, then each pose reached as its step ends.
        Shows::Settle(i) if blend => {
            let steps = settles(kin);
            let from = if i == 0 { 0.0 } else { steps[i - 1].0 };
            let to = key(&steps[i].1, 1.0, 0.0, Some(false));
            let before = if i > 0 { key(&steps[i - 1].1, 1.0, 0.0, Some(false)) } else {
                let build = kin.build().map(|b| b.0.scaled(grown)).unwrap();
                let mut j = standin::pose_built(f.plan, at, a, f.size, Hint::Stand, 0.0, &f.shape, &build, &|_, _| at[2]);
                settle(&mut j, &ground, at, facing, false);
                j
            };
            let k = eased((phase - from) / (steps[i].0 - from));
            before.iter().zip(&to).map(|(b, t)| std::array::from_fn(|n| b[n] + (t[n] - b[n]) * k)).collect()
        }
        Shows::Settle(i) => key(&settles(kin)[i].1, 1.0, 0.0, Some(false)),
        Shows::Pounce(i) => {
            let (end, k, times) = FOX_POUNCE[i];
            let (k, times) = if blend { pouncing(phase) } else { (*k, times) };
            let k = &k;
            // Its middle goes up and over in an arc, whatever its pose; the
            // first pose is still pushing off.
            let middle = |k: &Key| k.spine[1][1] * LEAP;
            let u = (began * 2.0).min(1.0);
            let arc = middle(&FOX_LEAP) * (1.0 - u) + middle(&FOX_DIVE) * u + 4.0 * LEAP_HIGH * u * (1.0 - u);
            key(k, times, if i == 0 && !blend || end > 0.5 { 0.0 } else { (arc - middle(k)).max(0.0) }, (end > 0.5).then_some(false))
        }
        Shows::Body(_) if f.joints.is_empty() => Vec::new(),
        Shows::Body(_) if grounded && speed > 0.0 && kin.build().is_some() => {
            let build = kin.build().map(|b| b.0.scaled(grown));
            // On the level, then set on the ground as a key pose is: posed on
            // each step of it, a trot uphill shimmers.
            let mut j = standin::pose_built(f.plan, at, a, f.size, f.hint, began, &f.shape, &build.unwrap(), &|_, _| at[2]);
            settle(&mut j, &ground, at, facing, false);
            j
        }
        Shows::Body(_) => { g.facing = way; f.joints.iter().map(|j| add(*j, sub(at, f.at))).collect() }
        _ => Vec::new(),
    };
    // A picture from the side has its shadow lie that way too; so has one
    // lying toward us or away, but shorter: a streak down the screen isn't on
    // the ground it lies on.
    if matches!(shows, Shows::Dead if seen == Seen::Side) || matches!(shows, Shows::Lie(_)) { let k = std::f32::consts::FRAC_1_SQRT_2; g.facing = if facing[0] >= facing[1] { [k, -k] } else { [-k, k] } }
    if matches!(shows, Shows::Lie(_)) && seen != Seen::Side && kin != Kin::Songbird { g.size *= END_ON_SHADOW }
    dress(&mut g, kin, shows);
    let left = facing[0] < facing[1];
    let dots = match shows {
        Shows::Stride(i) => {
            let pics = match (kin, seen) { (Kin::Hare, Seen::Toward) => HARE_TOWARD, (Kin::Hare, _) => HARE_AWAY, (Kin::Fox, Seen::Toward) => FOX_TOWARD, (Kin::Fox, _) => FOX_AWAY, (_, Seen::Toward) => FAWN_TOWARD, _ => FAWN_AWAY };
            let mut out = dots(pics[i], if kin == Kin::Hare { HARE_BOB[i] } else { 0 }, false, &g);
            // What a fox has in its mouth, under its muzzle (from behind it hides it).
            // (On the same side whichever way it faces: the picture is the same both ways round.)
            if let (Kin::Fox, Seen::Toward, Some(food @ fv_draw::Held { shape: fv_draw::HeldShape::Lump, .. })) = (kin, seen, &f.held[0].as_ref().filter(|h| h.size.is_finite() && h.size > 0.0)) {
                for &(col, down) in &IN_MOUTH[..in_mouth(food.size, art)] {
                    let (col, row) = (-col, pics[i].len() as i32 - 1 - FOX_MUZZLE - down);
                    out.retain(|d| (d.col, d.row) != (col, row));
                    out.push(FigureDot { col, row, rgb: mouthful(food.colour, down) });
                }
            }
            Some(out)
        }
        Shows::Lie(asleep) if kin != Kin::Songbird => lies(kin, f.size / K).map(|of| dots(of[asleep as usize][seen as usize], 0, left && seen == Seen::Side, &g)),
        // One that died curled up or bedded lies as it slept.
        Shows::Dead if f.hint == Hint::Sleep => lies(kin, f.size / K).map(|[_, sleep]| {
            let (sleep, left) = (sleep[seen as usize], left && seen == Seen::Side);
            let pic: ([i32; 2], Pic, Pic) = ([sleep[0].len() as i32 / 2, 1], sleep, &[]);
            if f.over_its_body { return sinking(pic, left, &g) }
            let mut out = remains(pic, left, &g);
            out.retain(|d| d.rgb != BONE);
            out
        }),
        Shows::Dead => dead(kin, f.size / K).map(|turned| {
            // Its legs on its left if that is away from us, or its right
            // (by its own heading, not the step nearest: on the line between, right).
            let left = way[0] < way[1] - 1e-6;
            let how = if f.over_its_body { sinking } else { remains };
            let mut out = how(turned[seen as usize], left == (seen == Seen::Side), &g);
            // From the side it leans the way it lies: down the screen or up
            // it, and with the ground.
            if seen == Seen::Side {
                let across = 2.0 * (way[0] - way[1]);
                let down = |col: i32| {
                    let s = (col as f32 * art / across).clamp(-0.7 * f.size, 0.7 * f.size);
                    let rise = ground(base[0] + way[0] * s, base[1] + way[1] * s) - ground(base[0], base[1]);
                    ((s * (way[0] + way[1]) - 2.0 * rise) / art).round() as i32
                };
                // From the middle out, a row a column at most, or it comes
                // apart on steep and broken ground.
                let far = out.iter().map(|d| d.col.abs()).max().unwrap_or(0);
                let side = |sign: i32| (1..=far).scan(0, |at, n| { *at += (down(sign * n) - *at).clamp(-1, 1); Some(*at) }).collect::<Vec<i32>>();
                let (behind, ahead) = (side(-1), side(1));
                for d in &mut out { if d.col != 0 { d.row -= if d.col < 0 { behind[-d.col as usize - 1] } else { ahead[d.col as usize - 1] } } }
            }
            out
        }),
        Shows::Lie(_) => Some(dots(BIRD_SLEEP[seen as usize], 0, left && seen == Seen::Side, &g)),
        Shows::Flight(i, up) => Some(dots(BIRD_FLIGHT[seen as usize][i], up, left && seen == Seen::Side, &g)),
        Shows::Hop(crouched, up) => Some(dots(if crouched { BIRD_CROUCH } else { BIRD_STAND }, up, left, &g)),
        Shows::Body(up) if up != 0 => {
            // Its joints, not its `at`: its shadow stays under it. (`bones`
            // scales them up about `at`.)
            if g.joints.is_empty() { g.joints = standin::pose(&g) }
            let z = up as f32 * art * 0.5 * (true_across / across);
            for j in &mut g.joints { j[2] += z }
            None
        }
        _ => None,
    };
    Some(Drawn { figure: Cow::Owned(g), dots, small: true })
}

/// What is exaggerated or added on a hare and a fox this small.
fn dress(g: &mut Figure, kin: Kin, shows: Shows) {
    match kin {
        Kin::Hare => {
            g.shape.ears = (g.shape.ears as f32 * HARE_EARS).min(255.0) as u8;
            // (Its ears up, and no hunch.)
            if matches!(shows, Shows::SitUp | Shows::Settle(_)) { g.hint = Hint::Display }
        }
        Kin::Fox => {
            g.shape.ears = g.shape.ears.max(FOX_EARS);
            let mut lack = |m: Mark, c: [u8; 3]| if !g.marks.iter().any(|x| x.0 == m) { g.marks.push((m, c)) };
            // Black backs to the ears, not seen from in front; a white bib.
            if g.facing[0] + g.facing[1] < 0.7 { lack(Mark::EarTips, FOX_EAR_BACKS) }
            lack(Mark::Breast, FOX_BIB);
            for m in &mut g.marks { if m.0 == Mark::TailTip && m.1[1] > 200 { m.1 = FOX_TAIL_TIP } }
            // Ears pricked till the dive.
            g.hint = match shows { Shows::Crouch => Hint::Alert, Shows::Pounce(i) if i < 4 => Hint::Display, Shows::Pounce(4 | 5) => Hint::Flee, Shows::Pounce(_) => Hint::Graze, _ => g.hint };
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fv_draw::{standin, Shape};
    use std::collections::HashSet;

    /// Cells to ten centimetres. Figures and places here are in tens of
    /// centimetres, whatever a cell is: [`frame`] and the like make cells of
    /// them, and tens of centimetres of what comes back.
    const N: usize = K as usize;
    fn times(mut f: Figure, k: f32) -> Figure {
        f.at = f.at.map(|v| v * k);
        for j in &mut f.joints { *j = j.map(|v| v * k) }
        f.size *= k;
        for h in f.held.iter_mut().flatten() { h.size *= k }
        f
    }
    fn drawn(v: &View, f: &Figure, look: FigureLook, clock: f32, stepped: bool) -> (Figure, Option<Vec<FigureDot>>) {
        let f = times(f.clone(), K);
        let d = super::frame(v, std::slice::from_ref(&f), look, 3.0, clock, stepped).pop().unwrap();
        (times(d.figure.into_owned(), 1.0 / K), d.dots)
    }
    fn clear_of_ground(v: &View, base: [f32; 3], p: [f32; 3]) -> [f32; 3] { super::clear_of_ground(v, base.map(|v| v * K), p.map(|v| v * K)).map(|v| v / K) }
    fn ground_at(v: &View, base: [f32; 3], x: f32, y: f32) -> f32 { Ground::new(v, base.map(|v| v * K)).at(x * K, y * K) / K }
    /// The top of the column at `x`, of ground this high.
    fn top_at(h: &impl Fn(f32) -> f32, x: f32) -> f32 { (h(((x * K).floor() + 0.5) / K) * K).round() / K }

    /// Bare ground, its top at height 5.
    fn field() -> View {
        use fv_core::{cell::Cell, rad::Sky, sim::Sim, substance::SOIL, view::Viewer, world::World};
        let t = fv_core::units::celsius(15);
        let mut w = World::new(48 * N, 48 * N, 24 * N, 3, t);
        let soil = Cell::solid_of(SOIL, 1000, 150, t, &w.subs.clone());
        for y in 0..48 * N { for x in 0..48 * N { for z in 0..5 * N { w.set(x, y, z, soil) } } }
        Viewer::new().view_sim(&Sim::new(w, Sky::afternoon()))
    }
    /// The same rising one in three along +x, 8 high in the middle.
    fn hill() -> (View, impl Fn(f32) -> f32) { slope(1.0 / 3.0) }
    /// The same rising that much a cell, and no lower than one cell or higher than 20.
    fn slope(rise: f32) -> (View, impl Fn(f32) -> f32) {
        use fv_core::{cell::Cell, rad::Sky, sim::Sim, substance::SOIL, view::Viewer, world::World};
        let t = fv_core::units::celsius(15);
        let mut w = World::new(48 * N, 48 * N, 24 * N, 3, t);
        let soil = Cell::solid_of(SOIL, 1000, 150, t, &w.subs.clone());
        let h = move |x: f32| (8.0 + (x - 24.0) * rise).clamp(1.0, 20.0);
        for y in 0..48 * N { for x in 0..48 * N { for z in 0..((top_at(&h, (x as f32 + 0.5) / K) * K) as usize).max(1) { w.set(x, y, z, soil) } } }
        (Viewer::new().view_sim(&Sim::new(w, Sky::afternoon())), h)
    }
    #[test]
    fn ground_is_what_can_be_stood_on() {
        let mut v = field();
        let base = [20.5, 20.5, 5.0];
        let put = |v: &mut View, xs: std::ops::Range<usize>, z: usize, c: fn(&mut fv_core::view::ViewCell)| for z in z * N..(z + 1) * N { for y in 0..v.ny { for x in xs.start * N..xs.end * N { let i = (z * v.ny + y) * v.nx + x; c(&mut v.cells[i]) } } };
        let wood = |c: &mut fv_core::view::ViewCell| c.kind = fv_core::view::SOLID;
        // West a branch clear overhead, then a step up; east a wall; far off a pond, then a dry hole.
        put(&mut v, 15..18, 7, wood);
        put(&mut v, 8..12, 5, wood);
        for z in 5..8 { put(&mut v, 23..27, z, wood) }
        put(&mut v, 36..40, 4, |c| { c.kind = AIR; c.water_mm = 90.0 });
        put(&mut v, 40..44, 4, |c| c.kind = AIR);
        assert_eq!([16.5, 9.9, 24.5, 38.5, 42.5].map(|x| ground_at(&v, base, x, 20.5)), [5.0, 6.0, 5.0, 5.0, 4.0]);
    }

    fn hare(at: [f32; 3], hint: Hint, phase: f32) -> Figure {
        let marks = vec![(Mark::Belly, [224, 223, 219]), (Mark::Legs, [156, 123, 95]), (Mark::EarTips, [20, 20, 20])];
        posed(Figure { id: 7, plan: Plan::Quadruped, at, hint, size: HARE, colours: [[140, 103, 74]; 7], facing: [0.7071, -0.7071], shape: Shape { ears: 230, tail: 50, neck: 70, ..Shape::default() }, marks, ..Figure::default() }, phase)
    }
    fn fox(at: [f32; 3], hint: Hint, phase: f32) -> Figure {
        let marks = vec![(Mark::Legs, [30, 26, 26]), (Mark::TailTip, [240, 238, 230])];
        posed(Figure { id: 8, plan: Plan::Quadruped, at, hint, size: FOX, colours: [[190, 100, 40]; 7], facing: [0.7071, -0.7071], shape: Shape { ears: 190, tail: 190, bushy_tail: true, ..Shape::default() }, marks, ..Figure::default() }, phase)
    }
    fn fawn(at: [f32; 3], hint: Hint, phase: f32) -> Figure {
        let marks = vec![(Mark::Rump, [235, 230, 220])];
        posed(Figure { id: 6, plan: Plan::Quadruped, at, hint, size: 6.0, colours: [[150, 96, 50]; 7], facing: [0.7071, -0.7071], shape: Shape { ears: 160, tail: 8, ..Shape::default() }, marks, ..Figure::default() }, phase)
    }
    fn tit(at: [f32; 3], hint: Hint, phase: f32) -> Figure {
        let marks = vec![(Mark::Head, [20, 20, 24]), (Mark::Face, [240, 240, 236]), (Mark::Breast, [228, 208, 60])];
        Figure { id: 9, plan: Plan::Bird, at, hint, phase: (phase.fract() * 256.0) as u8, size: 1.4, colours: [[122, 140, 60]; 7], facing: [0.7071, -0.7071], marks, ..Figure::default() }
    }
    /// With joints, as the wildlife sim hands them over.
    fn posed(mut f: Figure, phase: f32) -> Figure {
        f.phase = (phase.fract() * 256.0) as u8;
        f.joints = standin::pose_shaped(f.plan, f.at, f.facing[1].atan2(f.facing[0]), f.size, f.hint, phase.fract(), &f.shape, &|_, _| f.at[2]);
        f
    }
    fn frame(v: &View, f: &Figure, clock: f32) -> (Figure, Option<Vec<FigureDot>>) {
        drawn(v, f, FigureLook::PixelBare, clock, true)
    }
    /// Its joints from where it stands (hundredths of a cell), which with the
    /// place on the grid are its outline.
    fn pose_of(f: &Figure) -> Vec<[i32; 3]> { f.joints.iter().map(|j| std::array::from_fn(|k| ((j[k] - f.at[k]) * 100.0).round() as i32)).collect() }
    fn on_grid(f: &Figure) -> bool { [2.0 * (f.at[0] - f.at[1]), f.at[0] + f.at[1] - 2.0 * f.at[2]].iter().all(|v| (v / 2.0 - (v / 2.0).round()).abs() < 1e-3) }

    #[test]
    fn a_stride_has_a_set_number_of_poses_held_in_place() {
        let v = field();
        for (make, hint, most) in [(hare as fn([f32; 3], Hint, f32) -> Figure, Hint::Flee, 6), (hare, Hint::Walk, 12), (fox, Hint::Run, 7), (fox, Hint::Stalk, 12), (fawn, Hint::Walk, 12), (fawn, Hint::Flee, 7)] {
            let base = make([8.0, 40.0, 5.0], hint, 0.0);
            let (speed, period) = standin::gait_shaped(base.plan, base.size, hint, &base.shape);
            let (mut poses, mut places, mut lag) = (HashSet::new(), HashSet::new(), 0.0f32);
            // (Not a whole number of frames to a stride.)
            let (strides, frames) = (2.0, 143);
            for n in 0..frames {
                let k = strides * n as f32 / frames as f32;
                let d = speed * period * k * 0.7071;
                let f = make([8.0 + d, 40.0 - d, 5.0], hint, k);
                let (g, _) = frame(&v, &f, 0.0);
                assert!(on_grid(&g), "{:?}", g.at);
                lag = lag.max((sub(f.at, g.at)[0] * 1.414).abs());
                poses.insert(pose_of(&g));
                places.insert(((g.at[0] - g.at[1]) * 10.0).round() as i32);
            }
            assert!(poses.len() <= most && poses.len() >= 4, "{hint:?}: {} poses", poses.len());
            // A place or two a beat (the phase is in 256ths), not one a frame.
            assert!(places.len() <= 2 * 2 * most, "{hint:?}: {} places", places.len());
            assert!(lag < speed * period / poses.len() as f32 + 0.8, "{hint:?}: {lag} cells behind");
        }
    }

    #[test]
    fn a_changed_hint_or_a_turn_shows_at_once() {
        let v = field();
        let still = pose_of(&frame(&v, &hare([20.0, 20.0, 5.0], Hint::Graze, 0.0), 0.0).0);
        let up = frame(&v, &hare([20.0, 20.0, 5.0], Hint::Alert, 0.0), 1.4).0;
        assert_ne!(pose_of(&up), still);
        let ran = frame(&v, &hare([20.0, 20.0, 5.0], Hint::Flee, 0.0), 1.41).0;
        assert_ne!(pose_of(&ran), pose_of(&up));
        // Turned round, it is drawn turned.
        let mut f = hare([20.0, 20.0, 5.0], Hint::Flee, 0.0);
        f.facing = [-0.7071, 0.7071];
        assert!(frame(&v, &f, 1.42).0.facing[0] < 0.0);
    }

    #[test]
    fn a_falling_or_grazing_body_is_drawn_as_it_is() {
        let v = field();
        // Falling (fv-body calls it alert), it doesn't sit up in the air.
        let f = hare([20.0, 20.0, 12.0], Hint::Alert, 0.0);
        assert_eq!(pose_of(&frame(&v, &f, 0.0).0), pose_of(&f));
        let f = hare([20.0, 20.0, 5.0], Hint::Graze, 0.0);
        assert_eq!(pose_of(&frame(&v, &f, 0.0).0), pose_of(&f));
        // Nor does it lie down in the air.
        assert!(frame(&v, &hare([20.0, 20.0, 12.0], Hint::Rest, 0.0), 0.0).1.is_none());
    }

    #[test]
    fn feet_follow_the_ground_and_the_body_tilts_with_it() {
        let (v, h) = hill();
        let flat = field();
        // A key pose (a hare's run), and the body's own gaits: a walk and a trot.
        for (who, hint) in [("hare", Hint::Flee), ("fawn", Hint::Walk), ("fawn", Hint::Run), ("fox", Hint::Run)] { for turn in 0..8 { for i in 0..6 {
            let a = turn as f32 * std::f32::consts::FRAC_PI_4 + 0.2;
            let (x, dir) = (20.0 + 1.37 * i as f32, [a.cos(), a.sin()]);
            let make = |z: f32| { let (at, p) = ([x, 24.0, z], (i as f32 + 0.5) / 6.0); let mut f = match who { "hare" => hare(at, hint, p), "fawn" => fawn(at, hint, p), _ => fox(at, hint, p) }; f.facing = dir; if who != "hare" { f.joints = standin::pose(&f) } f };
            let (level, sloped) = (frame(&flat, &make(5.0), 0.0), frame(&v, &make(h(x)), 0.0));
            // (End on it is a picture.)
            if level.1.is_some() { continue }
            let (level, sloped) = (level.0, sloped.0);
            for foot in [Q::FL[3], Q::FR[3], Q::BL[3], Q::BR[3]] {
                let (over, off) = (level.joints[foot][2] - 5.0, sloped.joints[foot][2] - h(sloped.joints[foot][0]));
                assert!((over - off).abs() < SLACK / K + 0.3, "{who} {hint:?} turn {turn} pose {i}: a foot {off} over the slope, {over} over the level");
            }
            let pitch = |g: &Figure| { let (p, q) = (g.joints[Q::HIPS], g.joints[Q::SHOULDERS]); (q[2] - p[2]) / (q[0] - p[0]).hypot(q[1] - p[1]) };
            let tilt = pitch(&sloped) - pitch(&level);
            assert!((tilt - dir[0] / 3.0).abs() < 0.1, "{who} {hint:?} turn {turn} pose {i}: tilted {tilt} on a slope of {}", dir[0] / 3.0);
        } } }
        // Nosing in the grass uphill, its nose isn't buried.
        for x in [16.0, 17.1, 18.3, 19.4, 20.2] {
            let mut f = fox([x, 24.0, h(x)], Hint::Strike, 0.6);
            f.facing = [0.95, 0.312];
            let nose = frame(&v, &f, 0.0).0.joints[Q::SNOUT];
            assert!(nose[2] > h(nose[0]) - 0.35, "at {x}: {} on ground {}", nose[2], h(nose[0]));
        }
        // Beside a wall or a drop, level.
        let level = frame(&flat, &hare([20.0, 24.0, 5.0], Hint::Flee, 0.0), 0.0).0;
        assert_eq!(ground_at(&flat, level.at, 60.0, 24.0), 5.0);
    }

    #[test]
    fn end_on_pictures_are_for_nearly_straight_toward_and_away() {
        let v = field();
        let picture = |deg: f32| {
            let a = std::f32::consts::FRAC_PI_4 + deg.to_radians();
            let mut f = hare([20.0, 20.0, 5.0], Hint::Walk, 0.1);
            f.facing = [a.cos(), a.sin()];
            frame(&v, &f, 0.0).1.is_some()
        };
        assert_eq!([0.0, 20.0, -20.0, 40.0, 90.0, 165.0, 180.0].map(picture), [true, true, true, false, false, true, true]);
    }

    #[test]
    fn a_fox_pounces_from_the_ground_and_ends_nose_down() {
        let v = field();
        let top = |g: &Figure| g.joints[Q::SHOULDERS][2];
        let tops: Vec<f32> = [0.02, 0.15, 0.3, 0.45, 0.6].iter().enumerate().map(|(n, &k)| {
            // (fv-body's leap lifts `at` along its path: not twice over.)
            let g = frame(&v, &fox([20.0, 20.0, 5.0 + 3.0 * (n % 3) as f32], Hint::Strike, k), n as f32 * 0.1).0;
            assert_eq!(g.at[2], 5.0);
            top(&g)
        }).collect();
        assert!(tops[2] > tops[0] && tops[3] < tops[2] && tops[4] < tops[3], "{tops:?}");
        // Up and over: feet well off the ground at the top, one rise, one fall.
        let middle: Vec<f32> = (0..=50).map(|n| frame(&v, &fox([20.0, 20.0, 5.0], Hint::Strike, n as f32 / 101.0), 0.0).0.joints[Q::MID][2]).collect();
        let top = middle.iter().cloned().fold(0.0, f32::max);
        let at = middle.iter().position(|&m| m == top).unwrap();
        assert!((12..38).contains(&at) && middle[..at].windows(2).all(|p| p[1] >= p[0] - 0.01) && middle[at..].windows(2).all(|p| p[1] <= p[0] + 0.01), "{middle:?}");
        let g = frame(&v, &fox([20.0, 20.0, 5.0], Hint::Strike, 0.25), 0.0).0;
        assert!([Q::FL[3], Q::FR[3], Q::BL[3], Q::BR[3]].iter().all(|&f| g.joints[f][2] > 5.0 + 4.5));
        // Lands nose and forefeet first.
        let g = frame(&v, &fox([20.0, 20.0, 5.0], Hint::Strike, 0.49), 0.0).0;
        assert!(g.joints[Q::SNOUT][2] < g.joints[Q::HIPS][2] - 3.0);
    }

    #[test]
    fn every_animal_has_a_picture_asleep_from_birth_to_full_size() {
        let v = field();
        let at = [20.0, 20.0, 5.0];
        // (Newborn to grown, as the wildlife sim sizes them.)
        for (f, from, to) in [(hare(at, Hint::Sleep, 0.0), 1.8, 5.8), (fox(at, Hint::Sleep, 0.0), 1.7, 6.8), (fawn(at, Hint::Sleep, 0.0), 4.5, 11.5), (tit(at, Hint::Sleep, 0.0), 1.4, 1.4)] {
            for n in 0..=10 { for hint in [Hint::Rest, Hint::Sleep] {
                if f.plan == Plan::Bird && hint == Hint::Rest { continue }
                let size = from + (to - from) * n as f32 / 10.0;
                let (g, dots) = frame(&v, &Figure { size, hint, ..f.clone() }, 0.0);
                let dots = dots.unwrap_or_else(|| panic!("{:?} {size} cells long, {hint:?}: no picture", f.plan));
                // About as wide as the body is long, and never a speck.
                let wide = dots.iter().map(|d| d.col).max().unwrap() - dots.iter().map(|d| d.col).min().unwrap() + 1;
                assert!(wide >= 4 && wide as f32 <= size * PX_PER_CELL / 2.0 * 1.15 + 3.0, "{size} cells long, {hint:?}: {wide} wide");
                assert_eq!(g.at[2], 5.0);
            } }
        }
    }

    #[test]
    fn a_sleeper_is_drawn_the_way_it_lies() {
        let v = field();
        let k = 0.7071;
        let at = [20.0, 20.0, 5.0];
        for f in [hare(at, Hint::Sleep, 0.0), fox(at, Hint::Sleep, 0.0), fawn(at, Hint::Sleep, 0.0), Figure { size: 11.5, ..fawn(at, Hint::Sleep, 0.0) }, tit(at, Hint::Sleep, 0.0)] {
            let asleep = |facing| frame(&v, &Figure { facing, joints: vec![], ..f.clone() }, 0.0).1.expect("a picture");
            let turned = [asleep([k, -k]), asleep([k, k]), asleep([-k, -k])];
            assert!(turned[0] != turned[1] && turned[1] != turned[2] && turned[2] != turned[0], "size {}: drawn the same two ways round", f.size);
        }
    }

    #[test]
    fn a_roe_kneels_before_its_hindquarters_go_down() {
        let v = field();
        let steps: Vec<(f32, f32)> = [0.0, 0.5, 0.9].iter().map(|&down| {
            let g = frame(&v, &Figure { size: 11.5, joints: vec![], phase: (down * 255.0) as u8, ..fawn([20.0, 20.0, 5.0], Hint::Settle, 0.0) }, 0.0).0;
            (g.joints[Q::SHOULDERS][2], g.joints[Q::HIPS][2])
        }).collect();
        assert!(steps[1].0 < steps[0].0 - 1.0 && steps[1].1 > steps[0].1 - 0.6 && steps[2].1 < steps[1].1 - 1.5, "{steps:?}");
    }

    #[test]
    fn a_dead_animal_loses_its_coat_and_then_shows_its_bones() {
        let v = field();
        let at = [20.0, 20.0, 5.0];
        for f in [hare(at, Hint::Rest, 0.0), fox(at, Hint::Rest, 0.0), fawn(at, Hint::Rest, 0.0), Figure { size: 11.5, ..fawn(at, Hint::Rest, 0.0) }, tit(at, Hint::Rest, 0.0)] {
            let look = |dead: u8| frame(&v, &Figure { dead, ..f.clone() }, 0.0).1.expect("a picture");
            let coat = |d: &[FigureDot]| d.iter().filter(|d| d.rgb != BONE).count();
            let left: Vec<usize> = (1..=255).map(|d| coat(&look(d))).collect();
            // Whole on the first day; never comes back; all gone by the end.
            assert!(left[0] >= 10 && left.windows(2).all(|p| p[1] <= p[0]), "{left:?}");
            assert_eq!(left[COAT_GONE as usize - 1], 0);
            assert_eq!(look(BONES_FROM - 1).len(), coat(&look(BONES_FROM - 1)));
            assert!(look(255).len() >= 2 && coat(&look(255)) == 0);
        }
    }

    #[test]
    fn a_dead_animals_legs_lie_away_from_us() {
        let v = field();
        // Its hooves: black, and out from the trunk (its nose isn't).
        let hooves = |a: f32| {
            let f = Figure { dead: 1, facing: [a.cos(), a.sin()], size: 11.5, ..fawn([20.0, 20.0, 5.0], Hint::Rest, 0.0) };
            frame(&v, &f, 0.0).1.unwrap().into_iter().filter(|d| d.rgb == BLACK).map(|d| (d.col, d.row)).collect::<Vec<_>>()
        };
        let turn = std::f32::consts::FRAC_PI_4;
        // Across the view, either way: up the screen.
        for a in [-turn, 3.0 * turn] { assert_eq!(hooves(a).iter().filter(|h| h.1 > 3).count(), 2, "{:?}", hooves(a)); }
        // Toward us, a hair to each side.
        let (right, left) = (hooves(turn - 0.02), hooves(turn + 0.02));
        assert!(right.iter().filter(|h| h.0 > 3).count() == 2 && left.iter().filter(|h| h.0 < -3).count() == 2, "{right:?} {left:?}");
        assert_eq!(hooves(turn), right);
    }

    #[test]
    fn one_that_died_asleep_lies_curled_and_shows_no_bones() {
        let v = field();
        let at = [20.0, 20.0, 5.0];
        for f in [Figure { size: 11.5, ..fawn(at, Hint::Sleep, 0.0) }, fox(at, Hint::Sleep, 0.0), hare(at, Hint::Sleep, 0.0)] {
            let look = |dead: u8, hint: Hint| frame(&v, &Figure { dead, hint, ..f.clone() }, 0.0).1.expect("a picture");
            // Whole on the first day, as many art pixels as asleep, and not stretched out.
            assert_eq!(look(1, Hint::Sleep).len(), look(0, Hint::Sleep).len());
            assert_ne!(look(1, Hint::Sleep), look(1, Hint::Rest));
            let left: Vec<usize> = (1..=255).map(|d| look(d, Hint::Sleep).len()).collect();
            assert!(left.windows(2).all(|p| p[1] <= p[0]) && left[254] == 0, "{left:?}");
            assert!((1..=255).all(|d| look(d, Hint::Sleep).iter().all(|p| p.rgb != BONE)));
        }
    }

    #[test]
    fn one_lying_or_dead_in_the_air_is_drawn_as_it_came() {
        let v = field();
        for (hint, dead) in [(Hint::Rest, 0), (Hint::Sleep, 0), (Hint::Rest, 1)] {
            let at = |z: f32| Figure { size: 11.5, dead, ..fawn([20.0, 20.0, z], hint, 0.0) };
            assert!(frame(&v, &at(5.0), 0.0).1.is_some());
            let (g, dots) = frame(&v, &at(9.0), 0.0);
            assert!(dots.is_none() && g == at(9.0), "{hint:?} {dead}");
        }
    }

    #[test]
    fn a_buck_keeps_its_antlers_lying_down() {
        let v = field();
        let horn = [90, 70, 50];
        let count = |antlers: u8, hint| {
            let mut f = Figure { size: 11.5, ..fawn([20.0, 20.0, 5.0], hint, 0.0) };
            f.colours[Part::Horn as usize] = horn;
            f.shape.antlers = antlers;
            frame(&v, &f, 0.0).1.unwrap().iter().filter(|d| d.rgb == horn).count()
        };
        for hint in [Hint::Rest, Hint::Sleep] { assert_eq!((count(0, hint), count(100, hint)), (0, 2)) }
    }

    #[test]
    fn a_dead_animal_shows_on_ground_that_rises_toward_us() {
        let (v, h) = hill();
        for a in 0..8 {
            let a = a as f32 * std::f32::consts::FRAC_PI_4;
            let f = Figure { dead: 1, facing: [a.cos(), a.sin()], size: 11.5, ..fawn([24.0, 24.0, h(24.0)], Hint::Rest, 0.0) };
            let (g, dots) = frame(&v, &f, 0.0);
            for (p, _) in crate::figures::dots_at(g.at.map(|v| v * K), 2.0 * K, &dots.unwrap()) {
                let p = p.map(|v| v / K);
                let q = clear_of_ground(&v, g.at, p);
                let top = top_at(&h, q[0]);
                assert!(q[2] >= top - 1e-3, "heading {a}: {q:?} under {top}");
                // And no further than it must.
                assert!(q == p || q[2] < top + 0.2 || top_at(&h, q[0] - 1.0 / K) < top, "heading {a}: {q:?} well over {top}");
                // On the same pixel.
                assert!((q[0] - q[1] - p[0] + p[1]).abs() < 1e-3 && (q[0] + q[1] - 2.0 * q[2] - p[0] - p[1] + 2.0 * p[2]).abs() < 1e-3);
            }
        }
    }

    /// It leans the way it lies: head down the screen or up it, by as much as
    /// its trunk does, and on a slope with the ground.
    #[test]
    fn a_dead_animal_leans_as_it_lies() {
        let lean = |v: &View, at: [f32; 3], a: f32| {
            let d = frame(v, &Figure { dead: 1, size: 11.5, facing: [a.cos(), a.sin()], ..fawn(at, Hint::Rest, 0.0) }, 0.0).1.unwrap();
            // Down the screen per art pixel to the right, over its trunk's middle rows.
            let row = |to: std::ops::RangeInclusive<i32>| { let r: Vec<i32> = d.iter().filter(|p| to.contains(&p.col)).map(|p| p.row).collect(); r.iter().min().map(|&m| m as f32).unwrap() };
            (row(-4..=-3) - row(3..=4)) / 7.0
        };
        let (flat, at) = (field(), [24.0, 24.0, 5.0]);
        let quarter = std::f32::consts::FRAC_PI_4;
        assert!(lean(&flat, at, -quarter).abs() < 0.15);
        // Along +x: right and down, a cell across for half a cell down; along
        // -y: right and up; and the other way round the same lines.
        for (a, want) in [(0.0, 0.5), (-2.0 * quarter, -0.5), (4.0 * quarter, 0.5), (2.0 * quarter, -0.5)] {
            assert!((lean(&flat, at, a) - want).abs() < 0.25, "heading {a}: {}", lean(&flat, at, a));
        }
        // Up a slope of one in three to the right: a third of 1.41 cells up
        // for each 2.83 native pixels across.
        let (v, h) = hill();
        let up = lean(&flat, at, -quarter) - lean(&v, [24.0, 24.0, h(24.0)], -quarter);
        assert!((0.1..0.35).contains(&up), "{up}");
    }

    /// However steep the ground, and at the edge of what the view holds, it
    /// stays in one piece and no higher or lower than the ground takes it.
    #[test]
    fn a_dead_animal_stays_in_one_piece_on_steep_ground_and_at_the_edge() {
        let quarter = std::f32::consts::FRAC_PI_4;
        let look = |v: &View, at: [f32; 3], a: f32| frame(v, &Figure { dead: 1, size: 11.5, facing: [a.cos(), a.sin()], ..fawn(at, Hint::Rest, 0.0) }, 0.0).1.unwrap();
        let pieces = |d: &[FigureDot]| {
            let mut left: Vec<(i32, i32)> = d.iter().map(|p| (p.col, p.row)).collect();
            let mut n = 0;
            while let Some(p) = left.pop() {
                n += 1;
                let mut edge = vec![p];
                while let Some(p) = edge.pop() { left.retain(|q| { let near = (q.0 - p.0).abs() <= 1 && (q.1 - p.1).abs() <= 2; if near { edge.push(*q) } !near }) }
            }
            n
        };
        let tall = |d: &[FigureDot]| d.iter().map(|p| p.row).max().unwrap() - d.iter().map(|p| p.row).min().unwrap();
        let flat = field();
        for n in 0..8 {
            let a = n as f32 * quarter + 0.05;
            let level = look(&flat, [24.0, 24.0, 5.0], a);
            for rise in [0.5, 1.0, 2.0, -2.0] {
                let (v, h) = slope(rise);
                let d = look(&v, [24.0, 24.0, h(24.0).floor()], a);
                assert_eq!(pieces(&d), pieces(&level), "rising {rise}, heading {a}");
                assert_eq!(d.len(), level.len());
                // (At most a row a column, either way from the middle.)
                assert!(tall(&d) <= tall(&level) + 18, "rising {rise}, heading {a}: {} rows, {} on the level", tall(&d), tall(&level));
            }
            for at in [[1.0, 24.0, 5.0], [47.0, 24.0, 5.0], [24.0, 1.0, 5.0], [47.0, 47.0, 5.0], [0.1, 0.1, 5.0]] { assert_eq!(pieces(&look(&flat, at, a)), pieces(&level), "at the edge, {at:?}, heading {a}") }
        }
    }

    /// Only food, and some of it, is in a fox's mouth coming toward us: not a stick.
    #[test]
    fn a_fox_coming_toward_us_has_only_food_in_its_mouth() {
        use fv_draw::{Held, HeldShape::*};
        let v = field();
        let look = |held| frame(&v, &Figure { held: [held, None], facing: [0.7071, 0.7071], ..fox([20.0, 20.0, 5.0], Hint::Walk, 0.1) }, 0.0).1.expect("a picture");
        let with = |shape, size| look(Some(Held { size, colour: [30, 60, 240], shape }));
        let none = look(None);
        for (shape, size) in [(Stick, 5.0), (Body, 5.0), (Lump, 0.0), (Lump, f32::NAN)] { assert_eq!(with(shape, size), none) }
        assert_ne!(with(Lump, 1.5), none);
    }

    /// A leg in a wall too tall to be ground stays there, hidden; one in a low
    /// step comes up on it.
    #[test]
    fn a_dead_animals_legs_do_not_come_out_through_a_wall() {
        let base = [20.5, 20.5, 5.0];
        let with = |high: usize| {
            let mut v = field();
            for y in 0..v.ny { for x in 23 * N..25 * N { for z in 5 * N..(5 + high) * N { let i = (z * v.ny + y) * v.nx + x; v.cells[i].kind = fv_core::view::SOLID } } }
            v
        };
        let tall = with(REACH as usize / N + 3);
        let p = [23.4, 20.6, 5.2];
        assert_eq!(clear_of_ground(&with(0), base, p), p);
        assert_eq!(clear_of_ground(&tall, base, p), p);
        let q = clear_of_ground(&with(1), base, p);
        assert!((6.0..6.11).contains(&q[2]) && (q[0] - q[1] - p[0] + p[1]).abs() < 1e-3, "{q:?}");
        // In the wall and lower than the body lies: up to its height, still in it.
        let q = clear_of_ground(&tall, base, [23.4, 20.6, 4.5]);
        assert!((5.0..5.11).contains(&q[2]) && q[0] < 25.0, "{q:?}");
        // Hanging over a drop: left where it is.
        let mut v = field();
        for y in 0..v.ny { for x in 23 * N..30 * N { for z in 0..5 * N { let i = (z * v.ny + y) * v.nx + x; v.cells[i].kind = AIR } } }
        for z in [5.2, 4.5] { assert_eq!(clear_of_ground(&v, base, [23.4, 20.6, z]), [23.4, 20.6, z]) }
        // Off the edge of the view.
        let out = [-3.0, 20.6, 5.2];
        assert_eq!(clear_of_ground(&field(), base, out), out);
    }

    /// Every row of a picture as long as the rest, in letters that are drawn.
    #[test]
    fn pictures_are_well_formed() {
        let all: Vec<Pic> = [ROE_REST, FAWN_REST, FOX_REST, HARE_REST, ROE_SLEEP, FAWN_SLEEP, FOX_SLEEP, HARE_SLEEP, BIRD_SLEEP].concat().into_iter()
            .chain([LEVERET, CUB, BIRD_STAND, BIRD_CROUCH]).chain(BIRD_FLIGHT.concat())
            .chain([ROE_DEAD, FAWN_DEAD, FOX_DEAD, HARE_DEAD, YOUNG_DEAD, BIRD_DEAD].into_iter().flatten().map(|(_, coat, _)| coat))
            .chain([HARE_TOWARD, HARE_AWAY, FOX_TOWARD, FOX_AWAY, FAWN_TOWARD, FAWN_AWAY].concat()).collect();
        for pic in all {
            assert!(pic.iter().all(|r| r.len() == pic[0].len()), "{pic:?}");
            assert!(pic.iter().all(|r| r.bytes().all(|c| b".LHBDeKWRSAYGbO".contains(&c))), "{pic:?}");
            assert!(pic.last().unwrap().bytes().any(|c| c != b'.'), "stands on its lowest row: {pic:?}");
        }
        // Bones on the same grid as the coat over them, and under it (but for a few at its edges).
        for (_, coat, bones) in [ROE_DEAD, FAWN_DEAD, FOX_DEAD, HARE_DEAD, YOUNG_DEAD, BIRD_DEAD].concat() {
            assert!(bones.len() == coat.len() && bones.iter().all(|r| r.len() == coat[0].len() && r.bytes().all(|c| b".O".contains(&c))), "{bones:?}");
            let bare = coat.iter().zip(bones).map(|(c, b)| c.bytes().zip(b.bytes()).filter(|&(c, b)| b == b'O' && c == b'.').count()).sum::<usize>();
            assert!(bare <= 4, "{bare} of its bones have no coat over them: {coat:?}");
        }
    }

    #[test]
    fn a_tit_beats_folds_and_hops_in_its_own_colours() {
        let v = field();
        let mut pics = HashSet::new();
        for n in 0..60 {
            let t = n as f32 / 30.0;
            let (_, dots) = frame(&v, &tit([20.0 + t, 20.0 - t, 12.0], Hint::Fly, t * 22.0), t);
            let dots = dots.expect("a picture");
            assert!(dots.iter().any(|d| d.rgb == [20, 20, 24]) && dots.iter().any(|d| d.rgb == [240, 240, 236]));
            let low = dots.iter().map(|d| d.row).min().unwrap();
            let mut on: Vec<_> = dots.iter().map(|d| (d.col, d.row - low)).collect();
            on.sort();
            pics.insert(on);
        }
        assert_eq!(pics.len(), 3);
        let lift = |k: f32| frame(&v, &tit([20.0, 20.0, 5.0], Hint::Hop, k), 3.0).1.unwrap().iter().map(|d| d.row).min().unwrap();
        // Its feet are down for the first half, as fv-draw's are.
        assert_eq!([0.1, 0.4, 0.6, 0.9].map(|k| lift(k)), [0, 0, 1, 1]);
        // Hopping toward us it is a body: up in the air, its `at` on the ground for its shadow.
        let mut f = tit([20.0, 20.0, 5.0], Hint::Hop, 0.7);
        f.facing = [0.7071, 0.7071];
        let g = frame(&v, &f, 3.0).0;
        assert!(g.at[2] == 5.0 && g.joints.iter().all(|j| j[2] > 5.4), "{:?}", g.joints);
        // Perched, the renderer's own way with it.
        assert!(frame(&v, &tit([20.0, 20.0, 5.0], Hint::Stand, 0.0), 4.0).1.is_none());
    }

    /// A body flies its own way: its picture folds its wings when it does, and
    /// adds no rise of its own.
    #[test]
    fn a_flying_body_folds_its_wings_when_it_does() {
        use fv_draw::bird as B;
        let v = field();
        for facing in [[0.7071, -0.7071], [0.7071, 0.7071], [-0.7071, -0.7071]] {
            let look = |tip: [f32; 2], clock: f32| {
                let mut f = tit([20.0, 20.0, 12.0], Hint::Fly, 0.0);
                (f.facing, f.joints) = (facing, vec![f.at; B::COUNT]);
                for (side, w) in [(1.0, B::L_WING), (-1.0, B::R_WING)] { f.joints[w[2]] = [20.0 - side * facing[1] * tip[0], 20.0 + side * facing[0] * tip[0], 12.0 + tip[1]] }
                drawn(&v, &f, FigureLook::default(), clock, true).1.expect("a picture")
            };
            let beats = |tip| (0..12).map(|b| look(tip, (b as f32 + 0.5) / BEAT)).collect::<Vec<_>>();
            let (folded, up, down) = (beats([0.1, 0.0]), beats([0.2, 0.9]), beats([0.9, -0.3]));
            assert!(folded.iter().all(|p| *p == folded[0]));
            // Beating, whichever way the wings are just then: two pictures, never the folded one.
            assert_eq!(up, down);
            assert!(up[0] != up[1] && (0..12).all(|b| up[b] == up[b % 2] && up[b] != folded[0]));
            let cap = |p: &[FigureDot]| p.iter().filter(|d| d.rgb == [20, 20, 24]).map(|d| d.row).max();
            if facing[1] == -facing[0] { assert!([&up[0], &up[1]].iter().all(|p| cap(p) == cap(&folded[0])), "its head bobs") }
        }
    }

    /// Its hind feet are down while fv-body's are (0 to about 0.3 of the
    /// stride), then its forefeet (about 0.6 to 0.85), and none between.
    #[test]
    fn a_running_hares_feet_land_in_turn() {
        let v = field();
        let up = |phase: f32| {
            let j = frame(&v, &hare([20.0, 20.0, 5.0], Hint::Run, phase), 0.0).0.joints;
            let low = |l: [[usize; 4]; 2]| j[l[0][3]][2].min(j[l[1][3]][2]) - 5.0;
            [low([Q::BL, Q::BR]), low([Q::FL, Q::FR])]
        };
        assert!(up(0.1)[0] < 0.3 && up(0.1)[1] > 1.0, "{:?}", up(0.1));
        assert!(up(0.35).iter().all(|&z| z > 1.0), "{:?}", up(0.35));
        assert!(up(0.65)[1] < 0.3 && up(0.65)[0] > 1.0, "{:?}", up(0.65));
    }

    fn smooth(v: &View, f: &Figure) -> (Figure, Option<Vec<FigureDot>>) {
        drawn(v, f, FigureLook::PixelBare, 0.3, false)
    }

    /// On the move it is where it is and as it is, each frame; still, it has
    /// the same picture as when stepped.
    #[test]
    fn a_small_animal_moves_smoothly_and_keeps_its_pictures_when_still() {
        let v = field();
        let at = [20.3, 20.1, 5.0];
        for f in [hare(at, Hint::Walk, 0.37), hare(at, Hint::Run, 0.37), fox(at, Hint::Walk, 0.37), fawn(at, Hint::Run, 0.37), tit(at, Hint::Hop, 0.7), tit([20.3, 20.1, 12.0], Hint::Fly, 0.3)] {
            for facing in [[0.7071, -0.7071], [0.7071, 0.7071], [0.6, -0.8]] {
                let f = Figure { facing, ..f.clone() };
                let (g, dots) = smooth(&v, &f);
                assert!(dots.is_none() && (g.at, &g.joints, g.facing, g.phase) == (f.at, &f.joints, f.facing, f.phase), "{:?}", f.hint);
            }
        }
        for f in [hare(at, Hint::Rest, 0.0), hare(at, Hint::Alert, 0.0), fox(at, Hint::Sleep, 0.0), Figure { dead: 1, ..fawn(at, Hint::Rest, 0.0) }, tit(at, Hint::Sleep, 0.0)] {
            assert_eq!(smooth(&v, &f), frame(&v, &f, 0.3), "{:?}", f.hint);
        }
    }

    /// Lying down and pouncing it goes from pose to pose without a jump.
    #[test]
    fn between_drawn_poses_it_does_not_jump() {
        let v = field();
        let at = [20.3, 20.1, 5.0];
        for (f, most) in [(hare(at, Hint::Settle, 0.0), 0.2), (fox(at, Hint::Settle, 0.0), 0.2), (Figure { size: 11.5, ..fawn(at, Hint::Settle, 0.0) }, 0.2), (fox(at, Hint::Strike, 0.0), 1.0)] {
            let poses: Vec<Figure> = (0..=255).map(|phase| smooth(&v, &Figure { phase, joints: vec![], ..f.clone() }).0).collect();
            let far = poses.windows(2).map(|p| p[0].joints.iter().zip(&p[1].joints).map(|(a, b)| { let d = sub(*a, *b); (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() }).fold(0.0, f32::max)).fold(0.0, f32::max);
            assert!(!poses[0].joints.is_empty() && far < most, "{:?}: {far} cells in a 256th", f.hint);
            // And it does go somewhere.
            assert!(poses[0].joints != poses[128].joints);
        }
    }

    #[test]
    fn people_grown_deer_and_the_smooth_look_are_left_alone() {
        let v = field();
        let deer = Figure { size: 11.5, ..fawn([20.3, 20.1, 5.0], Hint::Walk, 0.3) };
        let person = Figure { plan: Plan::Biped, joints: vec![], ..hare([20.3, 20.1, 5.0], Hint::Walk, 0.3) };
        for f in [deer, person] { assert_eq!(frame(&v, &f, 0.0).0, f) }
        let f = hare([20.3, 20.1, 5.0], Hint::Flee, 0.3);
        let f = times(f, K);
        let d = super::frame(&v, std::slice::from_ref(&f), FigureLook::Current, 3.0, 0.0, false);
        assert!(*d[0].figure == f && !d[0].small);
    }
}
