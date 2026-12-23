//! The creatures the lab draws: real measurements, colours and markings,
//! and the API other crates use to draw them with those proportions
//! ([`repose`], [`radii`]).

use crate::pose::{self, Colours, QuadBuild};
use fv_draw::{Figure, Mark, Plan, Shape};

/// A creature: how it's built and coloured.
#[derive(Clone)]
pub struct Kind {
    pub name: &'static str,
    pub plan: Plan,
    /// fv-draw's size: a person's height, a quadruped's nose-to-rump length, a bird's length (cells).
    pub size: f32,
    pub shape: Shape,
    pub colours: Colours,
    pub marks: Vec<(Mark, [u8; 3])>,
    /// Real measurements (four-legged bodies).
    pub build: Option<QuadBuild>,
    /// Bone radii (cells), in the plan's bone order; None: fv-draw's shares.
    pub radii: Option<Vec<(f32, f32)>>,
    /// Camera height (cells over the ground) and panel size (native pixels).
    pub cam_z: i32,
    pub panel: (u32, u32),
}

pub fn rgb(v: u32) -> [u8; 3] { [(v >> 16) as u8, (v >> 8) as u8, v as u8] }

pub fn dress(skin: u32, cloth: u32, hair: u32) -> Colours {
    [rgb(skin), rgb(cloth), rgb(hair), [0; 3], [0; 3], [0; 3], [0x2a, 0x22, 0x1c]]
}

/// Four-legged radii: body (hips→mid, mid→shoulders), neck (base, upper),
/// head→snout, tail (root, tip), fore leg (upper, lower, cannon), hind leg
/// (thigh, shank, cannon), each (top, bottom).
pub fn quad_radii(body: [(f32, f32); 2], neck: [(f32, f32); 2], head: (f32, f32), tail: [(f32, f32); 2], fore: [(f32, f32); 3], hind: [(f32, f32); 3]) -> Vec<(f32, f32)> {
    let mut v = vec![body[0], body[1], neck[0], neck[1], head, tail[0], tail[1]];
    for _ in 0..2 { v.extend(fore) }
    for _ in 0..2 { v.extend(hind) }
    v
}

/// Person radii from fv-draw's shares, with a different head and limb build.
pub fn person_radii(h: f32, head: f32, limb: f32, trunk: f32) -> Vec<(f32, f32)> {
    Plan::Biped.bones().iter().enumerate().map(|(i, &(_, _, a, b, _))| {
        let k = match i { 0 | 1 => trunk, 2 => head, _ => limb };
        (a * h * k, b * h * k)
    }).collect()
}

/// The creatures, with measurements from
/// fractured-valley-store/research/figure-looks-2026-12-22/proportions.md
/// (typical adults; cm ÷ 10 = cells). `old`: as fv-draw and WO26 draw them now.
pub fn kind(name: &str, old: bool) -> Kind {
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
            colours: [[0; 3], [0; 3], [0; 3], [0x7e, 0x6b, 0x61], [0; 3], [0; 3], [0x3a, 0x30, 0x2a]],
            marks: vec![(Mark::Belly, rgb(0xe0dfdb)), (Mark::Rump, rgb(0x8f8277)), (Mark::TailTip, rgb(0x181616)), (Mark::EarTips, rgb(0x181616))],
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


/// WO26's species index (spikes/wildlife `species::{ROE_I, HARE_I, FOX_I,
/// TIT_I}`) as this lab's creature name.
pub fn wo26_name(sp: u8) -> Option<&'static str> {
    match sp { 0 => Some("roe"), 1 => Some("hare"), 2 => Some("fox"), 3 => Some("tit"), _ => None }
}

impl QuadBuild {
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

/// How big `f` is against the adult of `name` (1 = adult): from its `size`
/// against the size WO26 gives an adult (`spikes/wildlife` LENGTH_CM).
fn growth(name: &str, f: &Figure) -> f32 {
    let adult = match name { "roe" => 11.0, "hare" => 6.0, "fox" => 7.0, "tit" => 1.4, _ => return 1.0 };
    (f.size / adult).clamp(0.2, 1.5)
}

/// A figure (e.g. one of WO26's `draw::figures`) posed again with the real
/// proportions of creature `name` ("roe", "hare", "fox", "tit"): the same
/// place, facing, hint, phase, colours, marks and antlers, with joints on
/// the ground `ground(x, y)` (cells). A young animal (smaller `size` than
/// WO26's adult) is scaled down whole. Give the result's `radii(name, f)`
/// to the renderer under its `id`. Unknown names and birds come back as
/// they were (birds are fine as fv-draw poses them).
pub fn repose(f: &Figure, name: &str, ground: &dyn Fn(f32, f32) -> f32) -> Figure {
    if f.plan != Plan::Quadruped { return f.clone() }
    let Some(k) = ["roe", "hare", "fox"].contains(&name).then(|| kind(name, false)) else { return f.clone() };
    let g = growth(name, f);
    let shape = Shape { antlers: f.shape.antlers, ..k.shape };
    let heading = if f.facing == [0.0, 0.0] { 0.0 } else { f.facing[1].atan2(f.facing[0]) };
    pose::set_build(k.build.map(|b| b.scaled(g)));
    let joints = pose::pose_shaped(Plan::Quadruped, f.at, heading, k.size * g, f.hint, f.phase as f32 / 256.0, &shape, ground);
    pose::set_build(None);
    Figure { joints, size: k.size * g, shape, ..f.clone() }
}

/// The bone radii (cells) for a figure [`repose`]d as `name`, for
/// `Renderer::radii` under the figure's id. None: use fv-draw's.
pub fn radii(name: &str, f: &Figure) -> Option<Vec<(f32, f32)>> {
    if f.plan != Plan::Quadruped { return None }
    let g = growth(name, f);
    kind(name, false).radii.map(|r| r.into_iter().map(|(a, b)| (a * g, b * g)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use fv_draw::{quadruped as q, Hint};

    #[test]
    fn repose_gives_a_wo26_roe_its_real_height_and_follows_the_ground() {
        // As WO26 sends an adult roe: size 11, no joints, its own shape.
        let f = Figure { id: 7, plan: Plan::Quadruped, at: [10.0, 10.0, 3.0], size: 11.0, hint: Hint::Stand, facing: [1.0, 0.0], shape: Shape { legs: 116, neck: 120, antlers: 80, ..Shape::default() }, ..Figure::default() };
        let r = repose(&f, "roe", &|_, _| 3.0);
        let rad = radii("roe", &f).unwrap();
        let withers = (r.joints[q::SHOULDERS][2] + rad[1].1 - 3.0) * 10.0;
        assert!((66.0..74.0).contains(&withers), "withers {withers} cm");
        assert_eq!(r.shape.antlers, 80);
        // On a slope the feet follow it.
        let s = repose(&f, "roe", &|x, _| x * 0.2);
        let foot = s.joints[q::FL[3]];
        assert!((foot[2] - foot[0] * 0.2).abs() < 0.3, "{foot:?}");
        // A half-grown one is scaled down whole.
        let young = repose(&Figure { size: 5.5, ..f.clone() }, "roe", &|_, _| 3.0);
        assert!(young.joints[q::SHOULDERS][2] - 3.0 < 0.6 * (r.joints[q::SHOULDERS][2] - 3.0));
        // Birds and unknown names pass through.
        let tit = Figure { plan: Plan::Bird, ..Figure::default() };
        assert_eq!(repose(&tit, "tit", &|_, _| 0.0), tit);
    }
}
