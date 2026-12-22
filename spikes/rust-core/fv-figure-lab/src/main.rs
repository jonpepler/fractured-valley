//! WO30 "figure looks": animation reels of one creature doing the same
//! moves in four looks side by side (A current, B pixel sprite, C voxel,
//! D flat cel), on the valley's iso camera, light and scale, with real
//! proportions in every look.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release -- reel roe --out DIR
//!
//! Creatures: human, child, roe, hare, fox, tit. Options:
//!   --out DIR       output directory (default .)
//!   --fps N         frames a second (default 20)
//!   --scale N       screen pixels per sprite pixel (default 4, as the body clips)
//!   --old           fv-draw's and WO26's current proportions instead
//!   --only A|B|C|D  a single look
//! Writes DIR/figure_lab-reel-<creature>.mp4 and
//! DIR/figure_lab-reel-<creature>-sheet.png (one frame from each move).
//!
//! Nothing here touches the simulation: the world is a still field, stepped
//! only to settle its light.

mod measure;
mod pose;
mod scene;

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::view::Viewer;
use fv_draw::{Figure, Held, HeldShape, Hint, Mark, Plan, Shape};
use fv_render_lab::{Camera, Look, Renderer};
use pose::{Colours, QuadBuild};
use std::f32::consts::PI;
use std::io::Write;
use std::process::{Command, Stdio};

const N: usize = 256;
const NZ: usize = 14;
/// The soil's top: feet stand here.
pub(crate) const GROUND: f32 = 4.0;
/// The wall for climbing: 2.6 m high, 0.7 m thick, 3 m wide, its face
/// toward the camera and the afternoon light (+y) this many cells ahead
/// (−y) of where the climb move starts, so the climber's back is seen.
const WALL_AHEAD: f32 = 14.0;
const WALL_TOP: usize = 4 + 26;

fn hash(x: usize, y: usize, k: u64) -> u64 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ k.wrapping_mul(0x1656_67B1_9E37_79F9);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^ (h >> 29)
}

/// A meadow: soil, short grass in drifts with bare earth between, a few
/// stones, and (for people) a stone wall to climb.
fn world(wall: Option<[usize; 2]>) -> fv_core::world::World {
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(N, N, if wall.is_some() { WALL_TOP + 6 } else { NZ }, 7, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 400, t, &subs);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    for y in 0..N {
        for x in 0..N {
            for z in 0..4 { w.set(x, y, z, soil) }
            let n = (hash(x / 6, y / 6, 1) % 100) as i32 + (hash(x / 3, y / 3, 2) % 40) as i32 - 20;
            if n > 45 && hash(x, y, 3) % 5 != 0 { w.set(x, y, 4, grass) }
            if hash(x, y, 4) % 211 == 0 { w.set(x, y, 4, stone) }
        }
    }
    if let Some([face, cy]) = wall {
        for x in cy - 15..cy + 15 { for y in face - 7..face { for z in 4..WALL_TOP { w.set(x, y, z, stone) } } }
    }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

/// A creature: how it's built and coloured.
#[derive(Clone)]
struct Kind {
    name: &'static str,
    plan: Plan,
    /// fv-draw's size: a person's height, a quadruped's nose-to-rump length, a bird's length (cells).
    size: f32,
    shape: Shape,
    colours: Colours,
    marks: Vec<(Mark, [u8; 3])>,
    /// Real measurements (four-legged bodies).
    build: Option<QuadBuild>,
    /// Bone radii (cells), in the plan's bone order; None: fv-draw's shares.
    radii: Option<Vec<(f32, f32)>>,
    /// Camera height (cells over the ground) and panel size (native pixels).
    cam_z: i32,
    panel: (u32, u32),
}

fn rgb(v: u32) -> [u8; 3] { [(v >> 16) as u8, (v >> 8) as u8, v as u8] }

fn dress(skin: u32, cloth: u32, hair: u32) -> Colours {
    [rgb(skin), rgb(cloth), rgb(hair), [0; 3], [0; 3], [0; 3], [0x2a, 0x22, 0x1c]]
}

/// Four-legged radii: body (hips→mid, mid→shoulders), neck (base, upper),
/// head→snout, tail (root, tip), fore leg (upper, lower, cannon), hind leg
/// (thigh, shank, cannon), each (top, bottom).
fn quad_radii(body: [(f32, f32); 2], neck: [(f32, f32); 2], head: (f32, f32), tail: [(f32, f32); 2], fore: [(f32, f32); 3], hind: [(f32, f32); 3]) -> Vec<(f32, f32)> {
    let mut v = vec![body[0], body[1], neck[0], neck[1], head, tail[0], tail[1]];
    for _ in 0..2 { v.extend(fore) }
    for _ in 0..2 { v.extend(hind) }
    v
}

/// Person radii from fv-draw's shares, with a different head and limb build.
fn person_radii(h: f32, head: f32, limb: f32, trunk: f32) -> Vec<(f32, f32)> {
    Plan::Biped.bones().iter().enumerate().map(|(i, &(_, _, a, b, _))| {
        let k = match i { 0 | 1 => trunk, 2 => head, _ => limb };
        (a * h * k, b * h * k)
    }).collect()
}

/// The creatures, with measurements from
/// fractured-valley-store/research/figure-looks-2026-12-22/proportions.md
/// (typical adults; cm ÷ 10 = cells). `old`: as fv-draw and WO26 draw them now.
pub(crate) fn kind(name: &str, old: bool) -> Kind {
    let mut k = match name {
        // Roe: 70 cm at the withers, 74 at the hip, chest 29 deep, trunk
        // 65, neck 25, head 20 × 10, legs below the chest 41 (59 %), thin
        // cannons, tail hidden, ears 13.
        "roe" => Kind {
            name: "Roe deer", plan: Plan::Quadruped, size: 11.5,
            shape: Shape { legs: 100, neck: 100, tail: 8, ears: 160, antlers: 0, girth: 100, bushy_tail: false },
            colours: [[0; 3], [0; 3], [0; 3], [0x80, 0x5e, 0x44], [0; 3], [0; 3], [0x2a, 0x24, 0x20]],
            marks: vec![(Mark::Rump, rgb(0xe0cca4)), (Mark::Face, rgb(0x181616))],
            build: Some(QuadBuild { shoulder_z: 5.55, hip_z: 5.75, half: 2.05, fore: [1.45, 1.85, 1.7], hind: [1.9, 2.2, 1.9], top_drop: 0.5, top_side: 0.5, neck: 11.0, neck_fwd: 2.3, neck_up: 0.95, head: 1.9, tail: 0.25, lie_z: 1.45 }),
            radii: Some(quad_radii([(1.2, 1.4), (1.4, 1.35)], [(0.75, 0.45), (0.42, 0.48)], (0.5, 0.26), [(0.18, 0.12), (0.12, 0.08)],
                [(0.5, 0.28), (0.24, 0.15), (0.13, 0.12)], [(0.72, 0.36), (0.3, 0.16), (0.14, 0.12)])),
            cam_z: 6, panel: (120, 76),
        },
        // Hare: 26 cm at the shoulder standing, 32 at the hip, 58 long,
        // chest 12, ears 10 from the notch, hind foot 15, no neck to see.
        "hare" => Kind {
            name: "Brown hare", plan: Plan::Quadruped, size: 5.8,
            shape: Shape { legs: 100, neck: 70, tail: 50, ears: 230, antlers: 0, girth: 100, bushy_tail: false },
            colours: [[0; 3], [0; 3], [0; 3], [0x8c, 0x6a, 0x46], [0; 3], [0; 3], [0x3a, 0x30, 0x2a]],
            marks: vec![(Mark::Belly, rgb(0xeee8dc)), (Mark::TailTip, rgb(0xf4f4f0))],
            build: Some(QuadBuild { shoulder_z: 1.95, hip_z: 2.35, half: 1.35, fore: [0.6, 0.75, 0.45], hind: [0.95, 1.15, 1.2], top_drop: 0.3, top_side: 0.32, neck: 2.2, neck_fwd: 2.4, neck_up: 0.9, head: 1.0, tail: 0.55, lie_z: 0.65 }),
            radii: Some(quad_radii([(0.78, 0.72), (0.72, 0.62)], [(0.48, 0.38), (0.36, 0.4)], (0.4, 0.24), [(0.32, 0.32), (0.32, 0.26)],
                [(0.17, 0.12), (0.1, 0.08), (0.08, 0.07)], [(0.4, 0.2), (0.16, 0.1), (0.1, 0.08)])),
            cam_z: 4, panel: (92, 60),
        },
        // Fox: 37 cm at the shoulder, chest 18 (with fur), trunk 43, legs
        // thin and dark, ~48 % of the shoulder below the chest, head 16.5,
        // ears 9, brush 40 long and 11 thick.
        "fox" => Kind {
            name: "Red fox", plan: Plan::Quadruped, size: 6.8,
            shape: Shape { legs: 100, neck: 100, tail: 190, ears: 190, antlers: 0, girth: 100, bushy_tail: true },
            colours: [[0; 3], [0; 3], [0; 3], [0xc8, 0x62, 0x1e], [0; 3], [0; 3], [0x22, 0x1c, 0x1a]],
            marks: vec![(Mark::TailTip, rgb(0xf2f0ea)), (Mark::Throat, rgb(0xf2f0ea)), (Mark::Belly, rgb(0xece6dc)), (Mark::Legs, rgb(0x261e1a))],
            build: Some(QuadBuild { shoulder_z: 2.8, hip_z: 2.8, half: 1.3, fore: [0.95, 1.0, 0.72], hind: [1.05, 1.1, 0.78], top_drop: 0.35, top_side: 0.34, neck: 5.5, neck_fwd: 2.8, neck_up: 0.85, head: 1.3, tail: 3.9, lie_z: 0.8 }),
            radii: Some(quad_radii([(0.8, 0.9), (0.9, 0.88)], [(0.55, 0.38), (0.36, 0.42)], (0.42, 0.16), [(0.38, 0.56), (0.56, 0.26)],
                [(0.3, 0.17), (0.13, 0.1), (0.1, 0.09)], [(0.45, 0.22), (0.16, 0.11), (0.1, 0.09)])),
            cam_z: 4, panel: (100, 64),
        },
        // Great tit: 14 cm, body 3.2 deep, tail 6.2.
        "tit" => Kind {
            name: "Great tit", plan: Plan::Bird, size: 1.4,
            shape: Shape { legs: 80, neck: 60, tail: 100, ears: 0, antlers: 0, girth: 115, bushy_tail: false },
            colours: [[0; 3], [0; 3], [0; 3], [0; 3], [0x7a, 0x8c, 0x3c], [0; 3], [0x5c, 0x66, 0x74]],
            marks: vec![(Mark::Head, rgb(0x141418)), (Mark::Throat, rgb(0x141418)), (Mark::Face, rgb(0xf4f4f0)), (Mark::Breast, rgb(0xe4d03c)), (Mark::Belly, rgb(0xe8d850)), (Mark::Back, rgb(0x7a8c3c)), (Mark::Wings, rgb(0x6c7c92))],
            build: None, radii: None, cam_z: 4, panel: (60, 40),
        },
        // An adult: 1.75 m; Drillis & Contini segments (fv-draw's are close);
        // limbs a little leaner than fv-draw's.
        "human" => Kind {
            name: "Person (adult)", plan: Plan::Biped, size: 17.5, shape: Shape::default(),
            colours: dress(0xd9a076, 0x6a5a3c, 0x3a2618), marks: vec![], build: None,
            radii: Some(person_radii(17.5, 0.95, 0.9, 1.0)),
            cam_z: 12, panel: (120, 92),
        },
        // A 7-year-old: 1.22 m, the head a sixth of it (20.5 cm), slim limbs.
        "child" => Kind {
            name: "Child (7)", plan: Plan::Biped, size: 12.2, shape: Shape::default(),
            colours: dress(0xf1c29b, 0x8a4a3a, 0x9a6a30), marks: vec![], build: None,
            radii: Some(person_radii(12.2, 1.27, 0.85, 0.95)),
            cam_z: 10, panel: (112, 84),
        },
        n => panic!("unknown creature {n}: human, child, roe, hare, fox or tit"),
    };
    if old {
        // As WO26 and fv-draw draw them now (spikes/wildlife/src/draw.rs).
        k.build = None;
        k.radii = None;
        match name {
            "roe" => { k.size = 11.0; k.shape = Shape { legs: 116, neck: 120, tail: 8, ears: 150, antlers: 0, girth: 90, bushy_tail: false } }
            "hare" => { k.size = 6.0; k.shape = Shape { legs: 100, neck: 70, tail: 50, ears: 230, antlers: 0, girth: 95, bushy_tail: false } }
            "fox" => { k.size = 7.0; k.shape = Shape { legs: 90, neck: 90, tail: 190, ears: 160, antlers: 0, girth: 85, bushy_tail: true } }
            "human" => k.size = 17.0,
            _ => {}
        }
    }
    k
}

/// One move of a reel.
#[derive(Copy, Clone, Debug, PartialEq)]
enum Move {
    /// Travel along the path in this gait.
    Go(Hint),
    /// Still, doing this.
    Still(Hint),
    /// Eat from the hand (people).
    EatHand,
    Fall,
    Lie,
    GetUp,
    /// Walk to the wall and climb it (people).
    Climb,
}

struct Seg { label: &'static str, mv: Move, dur: f32 }

fn moves(name: &str) -> Vec<Seg> {
    use Move::*;
    let s = |label, mv, dur| Seg { label, mv, dur };
    match name {
        "human" | "child" => vec![
            s("walk", Go(Hint::Walk), 3.5), s("turn", Go(Hint::Walk), 3.0), s("run", Go(Hint::Run), 2.5), s("walk", Go(Hint::Walk), 1.0),
            s("idle", Still(Hint::Stand), 2.5), s("eat", EatHand, 3.0), s("fall", Fall, 1.0), s("lie", Lie, 1.0), s("get up", GetUp, 2.0),
            s("climb", Climb, 6.0),
        ],
        "hare" => vec![
            s("walk (lope)", Go(Hint::Hop), 3.5), s("turn", Go(Hint::Hop), 2.5), s("run", Go(Hint::Flee), 2.5), s("stumble & fall", Fall, 1.1), s("lie", Lie, 1.0),
            s("get up", GetUp, 1.8), s("idle", Still(Hint::Alert), 2.5), s("graze", Still(Hint::Graze), 3.5), s("rest", Still(Hint::Rest), 2.0),
        ],
        "tit" => vec![
            s("hop", Go(Hint::Hop), 3.0), s("turn", Go(Hint::Hop), 2.5), s("peck", Still(Hint::Graze), 3.0), s("idle", Still(Hint::Alert), 2.5),
            s("fly", Go(Hint::Fly), 3.0), s("glide", Go(Hint::Glide), 1.5), s("hop", Go(Hint::Hop), 2.0),
        ],
        _ => vec![
            s("walk", Go(Hint::Walk), 4.0), s("turn", Go(Hint::Walk), 3.5), s("run (trot)", Go(Hint::Run), 2.5), s("gallop", Go(Hint::Flee), 1.5),
            s("stumble & fall", Fall, 1.2), s("lie", Lie, 1.2), s("get up", GetUp, 2.0), s("walk", Go(Hint::Walk), 1.0),
            s("idle", Still(Hint::Alert), 2.5), s("graze", Still(Hint::Graze), 3.5),
        ],
    }
}

/// Speed (cells/s) of a move.
fn speed(k: &Kind, mv: Move) -> f32 {
    match mv { Move::Go(h) => pose::gait_shaped(k.plan, k.size, h, &k.shape).0, _ => 0.0 }
}

/// Heading at the start: screen right.
const HEAD0: f32 = -PI / 4.0;

/// The path: straight along `HEAD0` to `turn_at`, a half circle of radius
/// `r` toward the viewer, then straight back.
fn path(turn_at: f32, r: f32, start: [f32; 2], s: f32) -> ([f32; 2], f32) {
    let (c, sn) = (HEAD0.cos(), HEAD0.sin());
    if s <= turn_at {
        return ([start[0] + c * s, start[1] + sn * s], HEAD0);
    }
    // To the right of the heading: toward the camera.
    let right = [sn, -c];
    let p0 = [start[0] + c * turn_at, start[1] + sn * turn_at];
    let centre = [p0[0] + right[0] * r, p0[1] + right[1] * r];
    let a = (s - turn_at) / r;
    if a <= PI {
        let ang0 = (-right[1]).atan2(-right[0]);
        let ang = ang0 - a;
        return ([centre[0] + r * ang.cos(), centre[1] + r * ang.sin()], HEAD0 - a);
    }
    let rest = s - turn_at - PI * r;
    let p1 = [p0[0] + 2.0 * right[0] * r, p0[1] + 2.0 * right[1] * r];
    ([p1[0] - c * rest, p1[1] - sn * rest], HEAD0 - PI)
}

/// The timeline of a reel, and the creature posed at any time.
struct Reel {
    kind: Kind,
    segs: Vec<Seg>,
    /// Distance travelled, and time, at each segment's start.
    dist: Vec<f32>,
    starts: Vec<f32>,
    turn_at: f32,
    r: f32,
    start: [f32; 2],
}

/// How far a stumbling animal slides on, as a share of its length.
const SLIDE: f32 = 0.22;

fn ease(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

impl Reel {
    fn new(name: &str, old: bool) -> Reel {
        let kind = kind(name, old);
        let segs = moves(name);
        let (mut dist, mut starts) = (vec![], vec![]);
        let (mut d, mut t) = (0.0, 0.0);
        let mut turn_at = f32::INFINITY;
        for s in &segs {
            if s.label == "turn" && turn_at.is_infinite() { turn_at = d }
            dist.push(d);
            starts.push(t);
            d += speed(&kind, s.mv) * s.dur + if s.mv == Move::Fall && kind.plan == Plan::Quadruped { SLIDE * kind.size } else { 0.0 };
            t += s.dur;
        }
        let r = (kind.size * if kind.plan == Plan::Biped { 0.25 } else { 0.5 }).max(2.5);
        let start = if kind.plan == Plan::Biped { [130.0, 80.0] } else { [150.0, 90.0] };
        Reel { kind, segs, dist, starts, turn_at, r, start }
    }

    /// Where the wall's face is (y) and its middle (x), if the reel climbs.
    fn wall_at(&self) -> [usize; 2] {
        let i = self.segs.iter().position(|s| s.mv == Move::Climb).unwrap_or(0);
        let p = self.path(self.dist[i]).0;
        [(p[1] - WALL_AHEAD).round() as usize, p[0].round() as usize]
    }

    fn duration(&self) -> f32 { self.starts.last().unwrap() + self.segs.last().unwrap().dur }

    fn path(&self, s: f32) -> ([f32; 2], f32) { path(self.turn_at, self.r, self.start, s) }

    /// The body doing `h` with `d` cells travelled at time `t`.
    fn posed(&self, h: Hint, d: f32, t: f32) -> Figure {
        let k = &self.kind;
        let sp = pose::gait_shaped(k.plan, k.size, h, &k.shape).0;
        let shift = d - sp * t;
        let flat = |_: f32, _: f32| GROUND;
        let mut f = pose::along_on(1, k.plan, &|s: f32| self.path(s + shift), t, k.size, h, k.shape, k.colours, &flat);
        if k.plan == Plan::Bird && matches!(h, Hint::Fly | Hint::Glide) {
            let lift = 6.0;
            for j in &mut f.joints { j[2] += lift }
            f.at[2] += lift;
        }
        f.marks = k.marks.clone();
        f
    }

    /// The creature at time `t`, and the label of what it's doing.
    fn at(&self, t: f32) -> (Figure, &'static str) {
        pose::set_build(self.kind.build);
        let i = self.starts.iter().rposition(|&s| s <= t).unwrap_or(0);
        let seg = &self.segs[i];
        let (t0, d0) = (self.starts[i], self.dist[i]);
        let u = ((t - t0) / seg.dur).clamp(0.0, 1.0);
        let d = d0 + speed(&self.kind, seg.mv) * (t - t0).max(0.0);
        let now = match seg.mv {
            Move::Go(h) | Move::Still(h) => self.posed(h, d, t),
            Move::EatHand => {
                let ((xy, heading), k) = (self.path(d0), &self.kind);
                let at = [xy[0], xy[1], GROUND];
                let lump = Held { size: 0.07 * k.size, colour: [0xb0, 0x30, 0x28], shape: HeldShape::Lump };
                Figure { id: 1, plan: k.plan, at, joints: pose::biped_eat(at, heading, k.size, (t - t0) / 1.5), hint: Hint::Stand, size: k.size, colours: k.colours, facing: [heading.cos(), heading.sin()], held: [None, Some(lump)], ..Figure::default() }
            }
            Move::Fall | Move::Lie | Move::GetUp => self.fallen(seg.mv, d0, u, t),
            Move::Climb => self.climb(d0, t - t0),
        };
        // Ease from the gait or stance before (falls and climbs blend
        // inside themselves).
        let f = match (i.checked_sub(1).map(|p| self.segs[p].mv), seg.mv) {
            (Some(Move::Go(p) | Move::Still(p)), Move::Go(_) | Move::Still(_) | Move::EatHand) => pose::changing(&self.posed(p, d, t), &now, t - t0),
            (Some(Move::EatHand), Move::Fall) => now,
            _ => now,
        };
        pose::set_build(None);
        (f, seg.label)
    }

    /// A fall, lying, and getting up. Four-legged: the legs go and it
    /// rolls onto its side, lies, rolls back onto its chest and stands.
    /// People: a slip backwards onto the seat, then flat, then up through
    /// sitting and a crouch.
    fn fallen(&self, mv: Move, d0: f32, u: f32, t: f32) -> Figure {
        let k = &self.kind;
        let stand = self.posed(Hint::Stand, d0, t);
        let rest = self.posed(Hint::Rest, d0, t);
        if k.plan == Plan::Biped {
            let lie = self.posed(Hint::Sleep, d0, t);
            let crouch = self.posed(Hint::Graze, d0, t);
            let (a, b, w) = match mv {
                Move::Fall => if u < 0.6 { (&stand, &rest, (u / 0.6).powi(2)) } else { (&rest, &lie, ease((u - 0.6) / 0.4)) },
                Move::Lie => (&lie, &lie, 0.0),
                _ => if u < 0.35 { (&lie, &rest, ease(u / 0.35)) } else if u < 0.65 { (&rest, &crouch, ease((u - 0.35) / 0.3)) } else { (&crouch, &stand, ease((u - 0.65) / 0.35)) },
            };
            return a.lerp(b, w);
        }
        // Roll about the line of its left feet.
        let heading = stand.facing[1].atan2(stand.facing[0]);
        let fwd = [heading.cos(), heading.sin()];
        let left = [-heading.sin(), heading.cos()];
        let wide = k.build.map_or(0.07 * k.size, |b| b.top_side) + 0.1;
        let pivot = [stand.at[0] + left[0] * wide, stand.at[1] + left[1] * wide, GROUND];
        let full = 1.5;
        // Joints of the front and the back half (the middle goes with both).
        use fv_draw::quadruped as qj;
        let front: Vec<usize> = [qj::SHOULDERS, qj::NECK, qj::HEAD, qj::SNOUT].into_iter().chain(qj::FL).chain(qj::FR).collect();
        // Blend joint sets between two poses: `kf` for the front, `kb` for the back.
        let mix2 = |a: &Figure, b: &Figure, kf: f32, kb: f32| {
            let mut f = a.clone();
            for i in 0..f.joints.len() {
                let k = if i == qj::MID { 0.5 * (kf + kb) } else if front.contains(&i) { kf } else { kb };
                f.joints[i] = [0, 1, 2].map(|c| a.joints[i][c] + (b.joints[i][c] - a.joints[i][c]) * k);
            }
            f
        };
        let (base, angle) = match mv {
            // Stumble: the forelegs give and the front drops; then it goes
            // over onto its side, legs still half straight, accelerating.
            Move::Fall => if u < 0.35 {
                let k = ease(u / 0.35);
                (mix2(&stand, &rest, 0.6 * k, 0.15 * k), 0.12 * k)
            } else {
                let v = (u - 0.35) / 0.65;
                (mix2(&stand, &rest, 0.6, 0.15 + 0.25 * v), 0.12 + (full - 0.12) * v * v)
            },
            // On its side, legs paddling a little, then folding.
            Move::Lie => { let kick = 0.15 * (u * PI * 4.0).sin(); (mix2(&stand, &rest, 0.6 + kick, 0.4 - kick + 0.3 * u), full) }
            // Rolls up onto its chest, legs folded under; then the hind end
            // rises first, then the front.
            _ => if u < 0.4 {
                let k = ease(u / 0.4);
                (mix2(&stand, &rest, 0.6 + 0.4 * k, 0.7 + 0.3 * k), full * (1.0 - k))
            } else {
                (mix2(&rest, &stand, ease((u - 0.6) / 0.4), ease((u - 0.4) / 0.35)), 0.0)
            },
        };
        // A stumble at speed: the body pitches nose-down over the forefeet
        // and slides on a little, then settles level as it rolls.
        let (pitch, slide) = match mv {
            Move::Fall => (0.4 * (u / 0.4).min(1.0).powi(2) * (1.0 - ease((u - 0.4) / 0.6)), SLIDE * k.size * ease(u / 0.7)),
            _ => (0.0, 0.0),
        };
        let nose = [stand.at[0] + fwd[0] * k.build.map_or(0.25 * k.size, |b| b.half), stand.at[1] + fwd[1] * k.build.map_or(0.25 * k.size, |b| b.half), GROUND];
        let (pc, ps) = (pitch.cos(), pitch.sin());
        let tip = |p: [f32; 3]| {
            let q = [p[0] - nose[0], p[1] - nose[1], p[2] - nose[2]];
            let along = q[0] * fwd[0] + q[1] * fwd[1];
            let side = q[0] * left[0] + q[1] * left[1];
            // Nose down: forward points go down, rump up.
            let (al2, up2) = (along * pc + q[2] * ps, -along * ps + q[2] * pc);
            [nose[0] + fwd[0] * (al2 + slide) + left[0] * side, nose[1] + fwd[1] * (al2 + slide) + left[1] * side, nose[2] + up2]
        };
        let (c, s) = (angle.cos(), angle.sin());
        let rot = |p: [f32; 3]| {
            let q = [p[0] - pivot[0], p[1] - pivot[1], p[2] - pivot[2]];
            let along = q[0] * fwd[0] + q[1] * fwd[1];
            let side = q[0] * left[0] + q[1] * left[1];
            let (side2, up2) = (side * c + q[2] * s, -side * s + q[2] * c);
            [pivot[0] + fwd[0] * along + left[0] * side2, pivot[1] + fwd[1] * along + left[1] * side2, pivot[2] + up2]
        };
        let mut f = base;
        f.joints = f.joints.iter().map(|&p| tip(rot(p))).collect();
        f.at = [f.at[0] + fwd[0] * slide, f.at[1] + fwd[1] * slide, f.at[2]];
        // Nothing sinks into the ground: lift so the lowest surface rests on it.
        let radii = k.radii.clone().unwrap_or_default();
        let low = Plan::Quadruped.bones().iter().enumerate().map(|(i, &(a, b, ..))| {
            let (ra, rb) = radii.get(i).copied().unwrap_or((0.0, 0.0));
            (f.joints[a][2] - ra).min(f.joints[b][2] - rb)
        }).fold(f32::INFINITY, f32::min);
        let lift = (GROUND - low).max(0.0);
        for j in &mut f.joints { j[2] += lift }
        if std::env::var("FIGDBG").is_ok() { eprintln!("{mv:?} u {u:.2} angle {angle:.2} lift {lift:.2} hips {:?} stand hips {:?} foot {:?}", f.joints[0], stand.joints[0], f.joints[12]); }
        f
    }

    /// Walk up to the wall, then climb it: up 0.3 h a cycle of 1.2 s.
    fn climb(&self, d0: f32, dt: f32) -> Figure {
        let k = &self.kind;
        let (xy, _) = self.path(d0);
        let face_y = self.wall_at()[0] as f32;
        let wall = [xy[0], face_y, GROUND];
        let approach = (xy[1] - face_y - 0.16 * k.size).max(0.0);
        let walk_speed = speed(k, Move::Go(Hint::Walk));
        let t_walk = approach / walk_speed;
        if dt < t_walk {
            let flat = |_: f32, _: f32| GROUND;
            let mut f = pose::moving_shaped_on(1, k.plan, [xy[0], xy[1], GROUND], -PI / 2.0, dt, k.size, Hint::Walk, k.shape, k.colours, &flat);
            f.marks = k.marks.clone();
            return f;
        }
        let ct = dt - t_walk;
        let rise = 0.3 * k.size * (ct / 1.2);
        let joints = pose::biped_climb(wall, -PI / 2.0, k.size, rise, ct / 1.2);
        let at = [joints[0][0], joints[0][1], GROUND + rise];
        Figure { id: 1, plan: k.plan, at, joints, hint: Hint::Stand, size: k.size, colours: k.colours, facing: [0.0, -1.0], ..Figure::default() }
    }
}

// ---------------------------------------------------------------------------
// Drawing the reel.

/// Round 3 (the owner picked B): B as in round 2, then three variants.
/// Round 2 was A current, B chunky sprite, C 10 cm voxels, D silhouette.
pub(crate) const LOOKS: [(Look, &str); 4] = [(Look::Pixel, "B  chunky sprite (round 2)"), (Look::PixelSoft, "B1 soft outline"), (Look::PixelBare, "B2 no outline, lit rim"), (Look::PixelMin, "B3 minimal")];

/// Text into an RGBA image (8×8 font, scaled by `k`).
pub(crate) fn text(img: &mut [u8], w: u32, x: u32, y: u32, s: &str, k: u32, c: [u8; 3]) {
    let h = img.len() as u32 / 4 / w;
    for (n, ch) in s.chars().enumerate() {
        let Some(&g) = font8x8::legacy::BASIC_LEGACY.get(ch as usize) else { continue };
        for (row, bits) in g.iter().enumerate() {
            for col in 0..8u32 {
                if bits >> col & 1 == 0 { continue }
                for dy in 0..k { for dx in 0..k {
                    let (px, py) = (x + (n as u32 * 8 + col) * k + dx, y + row as u32 * k + dy);
                    if px < w && py < h { let i = ((py * w + px) * 4) as usize; img[i..i + 3].copy_from_slice(&c); img[i + 3] = 255 }
                } }
            }
        }
    }
}

pub(crate) fn blit(dst: &mut [u8], dw: u32, src: &[u8], sw: u32, sh: u32, x: u32, y: u32) {
    for r in 0..sh {
        let d = (((y + r) * dw + x) * 4) as usize;
        let s = (r * sw * 4) as usize;
        dst[d..d + (sw * 4) as usize].copy_from_slice(&src[s..s + (sw * 4) as usize]);
    }
}

/// The light: `clear` (sun ~40° up behind the camera, lighting the faces it
/// sees), `afternoon` (the valley clips' sun, from the far side) or `dusk`
/// (the sun ~8° up, from the left, dim and long-shadowed).
pub(crate) fn sky_of(name: &str) -> Sky {
    let unit = |d: [f64; 3]| { let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(); d.map(|v| (v / n * 65536.0) as i64) };
    match name {
        "clear" => Sky { sun_w_m2: 750, sun_dir: unit([-0.5, -0.45, -0.74]), sky_w_m2: 100, ..Sky::NIGHT },
        "afternoon" => Sky::afternoon(),
        "dusk" => Sky { sun_w_m2: 220, sun_dir: unit([0.35, -0.95, -0.15]), sky_w_m2: 25, ..Sky::NIGHT },
        // Overcast under trees: no direct sun, dim sky light.
        "shade" => Sky { sun_w_m2: 0, sky_w_m2: 60, clear: false, ..Sky::NIGHT },
        s => panic!("--sky is clear, afternoon, dusk or shade, not {s}"),
    }
}

fn looks_idx(l: Look) -> usize { LOOKS.iter().position(|x| x.0 == l).unwrap() }

pub(crate) fn write_png(path: &str, w: u32, h: u32, px: &[u8]) {
    let f = std::fs::File::create(path).expect("create png");
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 2 && args[1] == "scene" {
        let get = |k: &str, d: &str| args.iter().position(|a| a == k).map_or(d.to_string(), |i| args[i + 1].clone());
        return scene::run(&get("--out", "."), &get("--sky", "clear"), get("--scale", "4").parse().unwrap());
    }
    if args.len() >= 3 && args[1] == "dbg" {
        let r = Reel::new(&args[2], false);
        for i in 0..80 { r.at(i as f32 * 0.3); }
        return;
    }
    if args.len() >= 3 && args[1] == "measure" {
        let out = args.iter().position(|a| a == "--out").map_or(".".to_string(), |i| args[i + 1].clone());
        return measure::run(&args[2], &out);
    }
    assert!(args.len() >= 3 && args[1] == "reel", "usage: fv-figure-lab reel <human|child|roe|hare|fox|tit> [--out DIR] [--fps N] [--scale N] [--old] [--only A|B|C|D]");
    let name = args[2].clone();
    let (mut out, mut fps, mut scale, mut old, mut only) = (".".to_string(), 20u32, 4u32, false, None::<usize>);
    let mut voxel = 1.0f32;
    let mut sky_name = "clear".to_string();
    let mut i = 3;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => { out = args[i + 1].clone(); i += 1 }
            "--fps" => { fps = args[i + 1].parse().unwrap(); i += 1 }
            "--scale" => { scale = args[i + 1].parse().unwrap(); i += 1 }
            "--old" => old = true,
            "--voxel" => { voxel = args[i + 1].parse().unwrap(); i += 1 }
            "--sky" => { sky_name = args[i + 1].clone(); i += 1 }
            "--only" => { only = Some("ABCD".find(args[i + 1].as_str()).expect("--only A, B, C or D")); i += 1 }
            a => panic!("unknown option {a}"),
        }
        i += 1;
    }
    std::fs::create_dir_all(&out).unwrap();
    let reel = Reel::new(&name, old);
    let k = reel.kind.clone();
    let climbs = reel.segs.iter().any(|s| s.mv == Move::Climb);
    let sky = sky_of(&sky_name);
    let mut sim = Sim::new(world(climbs.then(|| reel.wall_at())), sky);
    let mut viewer = Viewer::new();
    for _ in 0..10 { sim.step() }
    let view = viewer.view_sim(&sim);

    // Panels: native size × scale, a label strip over each; a title bar.
    let (pw, ph) = (k.panel.0 * scale, k.panel.1 * scale);
    // A bird is drawn at the valley's scale, then each pixel doubled (labelled).
    let zoom = if k.plan == Plan::Bird { 2 } else { 1 };
    let looks: Vec<(Look, &str)> = match only { Some(n) => vec![LOOKS[n]], None => LOOKS.to_vec() };
    let cols = if looks.len() == 1 { 1 } else { 2 };
    let rows = looks.len().div_ceil(cols) as u32;
    let (lw, lh) = (pw * zoom, ph * zoom);
    let (strip, title) = (20, 30);
    let w = (lw * cols as u32).max(480).next_multiple_of(2);
    let h = (title + rows * (lh + strip)).next_multiple_of(2);
    let mut renderer = Renderer::new_headless(pw, ph).expect("GPU");
    renderer.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
    renderer.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
    renderer.min_figure_px = 0.0;
    renderer.voxel = voxel;
    if let Some(r) = &k.radii { renderer.radii.insert(1, r.clone()); }
    let tag = format!("figure_lab-reel-{name}{}{}{}", if old { "-old" } else { "" }, if sky_name == "clear" { String::new() } else { format!("-{sky_name}") }, match only { Some(n) => format!("-{}", &"ABCD"[n..n + 1]), None => String::new() });
    let path = format!("{out}/{tag}.mp4");
    let mut ff = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &fps.to_string(), "-i", "-",
               "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16", "-preset", "veryfast", "-movflags", "+faststart", &path])
        .stdin(Stdio::piped()).spawn().expect("ffmpeg");
    let total = reel.duration();
    let frames = (total * fps as f32).ceil() as u32;
    // Contact sheet: a row per move (its middle frame), a column per look,
    // each a close crop round the creature.
    let (cw, ch) = ((lw / 2).next_multiple_of(2), (lh * 3 / 5).next_multiple_of(2));
    let sw = cw * looks.len() as u32;
    let mut sheet: Vec<u8> = Vec::new();
    let mut sheet_rows = 0u32;
    // The frame for each move's row: its middle (a fall's late, mid-tumble).
    let mids: Vec<u32> = reel.starts.iter().zip(&reel.segs).map(|(s, g)| ((s + g.dur * if g.mv == Move::Fall { 0.8 } else { 0.5 }) * fps as f32).round() as u32).collect();
    let mut cam_at = reel.at(0.0).0.at;
    for n in 0..frames {
        let t = n as f32 / fps as f32;
        let (fig, label) = reel.at(t);
        let row_here = mids.contains(&n);
        // B: a few key poses a second, held (6).
        let (held_fig, _) = reel.at((t * 6.0).floor() / 6.0);
        // The camera follows in whole cells, with some slack.
        for a in 0..2 { let d = fig.at[a] - cam_at[a]; if d.abs() > 3.0 { cam_at[a] += d - 3.0 * d.signum() } }
        let lift = if k.plan == Plan::Bird { 0 } else { (fig.at[2] - GROUND).round() as i32 };
        let cam = Camera { centre: [cam_at[0].round() as i32, cam_at[1].round() as i32, GROUND as i32 + k.cam_z / 2 + lift], scale };
        let mut img = vec![0u8; (w * h * 4) as usize];
        for p in img.chunks_mut(4) { p.copy_from_slice(&[0x16, 0x14, 0x1a, 255]) }
        text(&mut img, w, 8, 7, &format!("{}{}", k.name, if old { " (now)" } else { "" }), 2, [0xf0, 0xe8, 0xd8]);
        let tl = format!("{label} {t:4.1}s");
        text(&mut img, w, w.saturating_sub(8 + tl.len() as u32 * 16), 7, &tl, 2, [0xf0, 0xc8, 0x70]);
        for (q, &(look, lname)) in looks.iter().enumerate() {
            renderer.look = look;
            let f = if matches!(look, Look::Pixel | Look::PixelSoft | Look::PixelBare | Look::PixelMin) { held_fig.clone() } else { fig.clone() };
            renderer.set_living(fv_draw::Living { tick: n as u64, figures: vec![f], ..Default::default() });
            let px = renderer.render(&view, &cam);
            let px = if zoom == 1 { px } else {
                let mut z = vec![0u8; (lw * lh * 4) as usize];
                for y in 0..lh { for x in 0..lw { let s = (((y / zoom) * pw + x / zoom) * 4) as usize; let d = ((y * lw + x) * 4) as usize; z[d..d + 4].copy_from_slice(&px[s..s + 4]) } }
                z
            };
            let (x0, y0) = ((q % cols) as u32 * lw, title + (q / cols) as u32 * (lh + strip));
            text(&mut img, w, x0 + 6, y0 + 6, lname, 1, [0xe0, 0xe0, 0xe0]);
            if zoom > 1 { text(&mut img, w, x0 + lw - 8 * 11, y0 + 6, &format!("pixels x{zoom}"), 1, [0x90, 0x90, 0x90]); }
            blit(&mut img, w, &px, lw, lh, x0, y0 + strip);
            if row_here {
                if q == 0 { sheet.resize(sheet.len() + (sw * ch * 4) as usize, 0) }
                // Where the creature's middle shows in the panel.
                let mid_z = fig.at[2] + 0.4 * if k.plan == Plan::Biped { k.size } else { k.build.map_or(0.5 * k.size, |b| b.shoulder_z) };
                let (dx, dy, dz) = (fig.at[0] - cam.centre[0] as f32, fig.at[1] - cam.centre[1] as f32, mid_z - cam.centre[2] as f32);
                let sx = (lw as f32 / 2.0 + 2.0 * (dx - dy) * (scale * zoom) as f32) as i32 - cw as i32 / 2;
                let sy = (lh as f32 / 2.0 + (dx + dy - 2.0 * dz) * (scale * zoom) as f32) as i32 - ch as i32 / 2;
                let (sx, sy) = (sx.clamp(0, (lw - cw) as i32) as u32, sy.clamp(0, (lh - ch) as i32) as u32);
                let base = (sheet_rows * ch * sw * 4) as usize;
                for r in 0..ch {
                    let s0 = (((sy + r) * lw + sx) * 4) as usize;
                    let d0 = base + ((r * sw + q as u32 * cw) * 4) as usize;
                    sheet[d0..d0 + (cw * 4) as usize].copy_from_slice(&px[s0..s0 + (cw * 4) as usize]);
                }
                let tag = format!("{} {}", LOOKS[looks_idx(look)].1.split_whitespace().next().unwrap_or(""), label);
                let rows_img = &mut sheet[base..base + (sw * ch * 4) as usize];
                text(rows_img, sw, q as u32 * cw + 4, 4, &tag, 1, [0xff, 0xff, 0xff]);
                if q + 1 == looks.len() { sheet_rows += 1 }
            }
        }
        ff.stdin.as_mut().unwrap().write_all(&img).expect("ffmpeg write");
    }
    drop(ff.stdin.take());
    assert!(ff.wait().unwrap().success(), "ffmpeg failed");
    let sheet_path = format!("{out}/{tag}-sheet.png");
    write_png(&sheet_path, sw, sheet_rows * ch, &sheet);
    println!("{path} ({frames} frames, {total:.1} s, {w}x{h})");
    println!("{sheet_path}");
}
