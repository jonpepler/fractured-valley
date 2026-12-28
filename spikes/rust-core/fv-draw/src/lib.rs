//! What living things look like this frame, for drawing (WO28).
//!
//! Plain data with no dependencies, so a producer (WO24 bodies, WO25
//! plants, WO26 wildlife, WO22 microbes, the WO19 sandbox's wire) can fill
//! it without pulling in the renderer, and the renderer (`fv-render`) can
//! draw it without knowing how it was made.
//!
//! Rules:
//! - **View only.** Nothing here flows back into the simulation. A producer
//!   copies out of its state; the renderer never writes to it.
//! - **Matter, not kinds (22.3).** A figure is described by its shape and
//!   what it's made of or wearing, not by who or what it is. `id` exists
//!   only so the renderer can blend a figure between two ticks.
//! - **Positions are in world cells** (10 cm), floats, in the same frame as
//!   `fv_core::view::View` (so `View::at` + the cell index), z up.
//! - Empty [`Living`] draws exactly what the renderer drew before WO28.

pub mod far_light;
pub mod standin;
pub mod standin_covers;

/// Everything living to draw this frame, besides the cells themselves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Living {
    /// The simulation tick this was copied at (for blending between ticks).
    pub tick: u64,
    pub figures: Vec<Figure>,
    /// Moss, lichen, mould, algae and a carcass's fur on cell faces (sparse).
    pub covers: Vec<Cover>,
    /// How grass and leaf cells look as plants (sparse): live or dead,
    /// autumn colour, drought, how full a crown is. Cells not listed draw
    /// from their substance as before.
    pub foliage: Vec<Leafy>,
    /// The branches and twigs of living trees (sparse): how thick each is
    /// and which neighbour it grows from. Changes only when a tree does.
    pub twigs: Vec<Twig>,
    /// The wind near the ground, for swaying foliage (view only).
    pub wind: Wind,
    /// Snow lying on the ground (view only: never put into the sim's cells).
    pub snow: Snow,
}

/// Snow lying, for drawing on top faces open to the sky (view only).
///
/// `depth_mm` is the depth lying in each column of the view drawn, x
/// fastest (`y * nx + x`, the view's own `nx`), or one entry for every
/// column. Empty (the default), or any other length, draws no snow, as
/// before. `crust`: the top has thawed and frozen again (smoother, a
/// little glint, a lower reflectance than fresh snow).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snow {
    pub depth_mm: Vec<u16>,
    pub crust: bool,
}

impl Snow {
    /// The same depth everywhere.
    pub fn even(depth_mm: u16, crust: bool) -> Snow { Snow { depth_mm: vec![depth_mm], crust } }

    /// The depth over column `col` of a view with `columns` columns, mm
    /// (0 when there's none, or the list fits neither).
    pub fn at(&self, col: usize, columns: usize) -> u16 {
        match self.depth_mm.len() {
            1 => self.depth_mm[0],
            n if n == columns => self.depth_mm[col],
            _ => 0,
        }
    }

    /// Is there any snow to draw?
    pub fn any(&self) -> bool { self.depth_mm.iter().any(|&d| d > 0) }
}

/// A body plan: which joints a [`Figure`]'s `joints` holds, in which order,
/// and which pairs are drawn as limbs. See [`Plan::joints`] and
/// [`Plan::bones`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Plan {
    /// A person (or any upright two-legged body).
    Biped,
    /// Four legs, a horizontal spine, neck, head and tail.
    Quadruped,
    /// Two legs, two wings, a short body, neck, head and tail.
    Bird,
    /// A spine with fins.
    Fish,
}

/// Biped joint order.
pub mod biped {
    pub const PELVIS: usize = 0;
    pub const CHEST: usize = 1;
    pub const NECK: usize = 2;
    pub const HEAD: usize = 3;
    pub const L_SHOULDER: usize = 4;
    pub const L_ELBOW: usize = 5;
    pub const L_HAND: usize = 6;
    pub const R_SHOULDER: usize = 7;
    pub const R_ELBOW: usize = 8;
    pub const R_HAND: usize = 9;
    pub const L_HIP: usize = 10;
    pub const L_KNEE: usize = 11;
    pub const L_FOOT: usize = 12;
    pub const R_HIP: usize = 13;
    pub const R_KNEE: usize = 14;
    pub const R_FOOT: usize = 15;
    pub const COUNT: usize = 16;
}

/// Quadruped joint order (front = head end). Each leg runs from its top
/// (the hip or shoulder joint, beside the spine) through the knee (elbow on
/// the forelegs) and the hock (wrist on the forelegs) to the foot.
pub mod quadruped {
    pub const HIPS: usize = 0;
    pub const MID: usize = 1;
    pub const SHOULDERS: usize = 2;
    pub const NECK: usize = 3;
    pub const HEAD: usize = 4;
    pub const SNOUT: usize = 5;
    pub const TAIL_ROOT: usize = 6;
    pub const TAIL_MID: usize = 7;
    pub const TAIL_TIP: usize = 8;
    /// Front left leg: top, knee (elbow), hock (wrist), foot.
    pub const FL: [usize; 4] = [9, 10, 11, 12];
    pub const FR: [usize; 4] = [13, 14, 15, 16];
    /// Back left leg: top (hip joint), knee (stifle), hock, foot.
    pub const BL: [usize; 4] = [17, 18, 19, 20];
    pub const BR: [usize; 4] = [21, 22, 23, 24];
    pub const COUNT: usize = 25;
}

/// Bird joint order. Each wing runs shoulder, wrist, tip (the primaries);
/// each leg knee to foot.
pub mod bird {
    pub const BODY: usize = 0;
    pub const NECK: usize = 1;
    pub const HEAD: usize = 2;
    pub const BEAK: usize = 3;
    pub const TAIL: usize = 4;
    pub const L_WING: [usize; 3] = [5, 6, 7];
    pub const R_WING: [usize; 3] = [8, 9, 10];
    pub const L_LEG: [usize; 2] = [11, 12];
    pub const R_LEG: [usize; 2] = [13, 14];
    pub const COUNT: usize = 15;
}

/// Fish joint order: a spine chain from the snout back.
pub mod fish {
    pub const HEAD: usize = 0;
    pub const SPINE: [usize; 3] = [1, 2, 3];
    pub const TAIL_ROOT: usize = 4;
    pub const TAIL_TIP: usize = 5;
    pub const COUNT: usize = 6;
}

/// What a bone is drawn as.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Part { Skin, Cloth, Hair, Fur, Feather, Scale, Horn }

impl Plan {
    /// How many joints a figure of this plan has.
    pub fn joints(self) -> usize {
        match self { Plan::Biped => biped::COUNT, Plan::Quadruped => quadruped::COUNT, Plan::Bird => bird::COUNT, Plan::Fish => fish::COUNT }
    }

    /// The bones drawn: (from joint, to joint, radius at `from` and at `to`
    /// as a share of the figure's `size`, what covers it). A bone from a
    /// joint to itself is a ball (a head, a body).
    pub fn bones(self) -> &'static [(usize, usize, f32, f32, Part)] {
        use Part::*;
        match self {
            Plan::Biped => {
                use biped::*;
                &[
                    (PELVIS, CHEST, 0.085, 0.095, Cloth),
                    (CHEST, NECK, 0.06, 0.04, Cloth),
                    (HEAD, HEAD, 0.065, 0.065, Skin),
                    (L_SHOULDER, L_ELBOW, 0.035, 0.03, Cloth),
                    (L_ELBOW, L_HAND, 0.03, 0.025, Skin),
                    (R_SHOULDER, R_ELBOW, 0.035, 0.03, Cloth),
                    (R_ELBOW, R_HAND, 0.03, 0.025, Skin),
                    (L_HIP, L_KNEE, 0.05, 0.04, Cloth),
                    (L_KNEE, L_FOOT, 0.04, 0.03, Cloth),
                    (R_HIP, R_KNEE, 0.05, 0.04, Cloth),
                    (R_KNEE, R_FOOT, 0.04, 0.03, Cloth),
                ]
            }
            Plan::Quadruped => {
                use quadruped::*;
                const B: &[(usize, usize, f32, f32, Part)] = &[
                    (HIPS, MID, 0.15, 0.16, Fur),
                    (MID, SHOULDERS, 0.16, 0.16, Fur),
                    (SHOULDERS, NECK, 0.11, 0.08, Fur),
                    (NECK, HEAD, 0.07, 0.08, Fur),
                    (HEAD, SNOUT, 0.07, 0.04, Fur),
                    (TAIL_ROOT, TAIL_MID, 0.035, 0.025, Fur),
                    (TAIL_MID, TAIL_TIP, 0.025, 0.015, Fur),
                    (FL[0], FL[1], 0.05, 0.035, Fur), (FL[1], FL[2], 0.03, 0.022, Fur), (FL[2], FL[3], 0.02, 0.018, Horn),
                    (FR[0], FR[1], 0.05, 0.035, Fur), (FR[1], FR[2], 0.03, 0.022, Fur), (FR[2], FR[3], 0.02, 0.018, Horn),
                    (BL[0], BL[1], 0.07, 0.045, Fur), (BL[1], BL[2], 0.035, 0.025, Fur), (BL[2], BL[3], 0.02, 0.018, Horn),
                    (BR[0], BR[1], 0.07, 0.045, Fur), (BR[1], BR[2], 0.035, 0.025, Fur), (BR[2], BR[3], 0.02, 0.018, Horn),
                ];
                B
            }
            Plan::Bird => {
                use bird::*;
                const B: &[(usize, usize, f32, f32, Part)] = &[
                    (BODY, BODY, 0.22, 0.22, Feather),
                    (BODY, NECK, 0.15, 0.09, Feather),
                    (NECK, HEAD, 0.09, 0.11, Feather),
                    (HEAD, BEAK, 0.05, 0.015, Horn),
                    (BODY, TAIL, 0.12, 0.05, Feather),
                    (L_WING[0], L_WING[1], 0.08, 0.07, Feather), (L_WING[1], L_WING[2], 0.07, 0.03, Feather),
                    (R_WING[0], R_WING[1], 0.08, 0.07, Feather), (R_WING[1], R_WING[2], 0.07, 0.03, Feather),
                    (BODY, L_LEG[0], 0.04, 0.025, Feather), (L_LEG[0], L_LEG[1], 0.02, 0.015, Horn),
                    (BODY, R_LEG[0], 0.04, 0.025, Feather), (R_LEG[0], R_LEG[1], 0.02, 0.015, Horn),
                ];
                B
            }
            Plan::Fish => {
                use fish::*;
                const B: &[(usize, usize, f32, f32, Part)] = &[
                    (HEAD, SPINE[0], 0.10, 0.14, Scale),
                    (SPINE[0], SPINE[1], 0.14, 0.15, Scale),
                    (SPINE[1], SPINE[2], 0.15, 0.11, Scale),
                    (SPINE[2], TAIL_ROOT, 0.11, 0.05, Scale),
                    (TAIL_ROOT, TAIL_TIP, 0.03, 0.10, Scale),
                ];
                B
            }
        }
    }
}

/// One body: a person or an animal, as a pose.
#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    /// Stable while the body exists, for blending between ticks only.
    pub id: u64,
    pub plan: Plan,
    /// Where the body is (world cells): under its middle. On the ground
    /// for walkers; above it for a bird in flight or a fish in water (z is
    /// then its height, the body's own).
    pub at: [f32; 3],
    /// Joint positions, world cells, in [`Plan::joints`] order. Empty: the
    /// renderer poses the body itself from `hint` at `at` (far animals, or
    /// a producer with no rig yet).
    pub joints: Vec<[f32; 3]>,
    /// What the body is doing, for drawing it without joints, and as a hint
    /// with them (e.g. ears back when fleeing).
    pub hint: Hint,
    /// How far through its gait or wingbeat cycle, 0 … 255 (with `hint`).
    pub phase: u8,
    /// The body's length scale in cells (a person: height, ~17 for 1.7 m;
    /// a quadruped: nose-to-rump length; a bird or fish: length). Bone
    /// radii are shares of it.
    pub size: f32,
    /// Colours (sRGB) for each [`Part`]: skin, cloth, hair, fur, feather,
    /// scale, horn. Parts a plan doesn't use are ignored.
    pub colours: [[u8; 3]; 7],
    /// The way the face looks (unit vector, xy), so heads and eyes turn.
    pub facing: [f32; 2],
    /// 0 alive … 255 long dead (pallor, then the body's cells take over).
    pub dead: u8,
    /// A dead animal's picture over the body's own cells: as `dead` rises it
    /// sinks into them, ends first, down to nothing at 255, and shows no
    /// bones (the cells have theirs).
    pub over_its_body: bool,
    /// Proportions beyond size, so species of one plan differ in shape.
    pub shape: Shape,
    /// Patches of another colour (a fox's white tail tip, a roe's rump).
    pub marks: Vec<(Mark, [u8; 3])>,
    /// What the hands carry: left, right (drawn for [`Plan::Biped`] only,
    /// at [`biped::L_HAND`] and [`biped::R_HAND`]).
    pub held: [Option<Held>; 2],
}

/// Something carried in a hand; or, `held[0]` of a four-legged animal, a
/// [`HeldShape::Lump`] in its mouth.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Held {
    /// Its longest extent, cells.
    pub size: f32,
    /// sRGB.
    pub colour: [u8; 3],
    pub shape: HeldShape,
}

/// How a [`Held`] thing is drawn.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum HeldShape {
    /// A ball in the hand (food, a stone).
    Lump,
    /// A rod along the forearm, past the hand (a stick, a club, a spear).
    Stick,
    /// A large bundle slung under the arm (a carcass, a child, a sack).
    Body,
}

impl Figure {
    /// The same figure at `k` times the scale: where it is, its joints, its
    /// size and what it holds. A figure is handed over in cells. A caller
    /// that works in tens of centimetres, as this crate's own numbers mostly
    /// are, gives it `100 / CELL_MM` here, once, at the hand-over; and its
    /// bones' own radii, where it has them, the same.
    pub fn scaled(mut self, k: f32) -> Figure {
        self.at = self.at.map(|v| v * k);
        for j in &mut self.joints { *j = j.map(|v| v * k) }
        self.size *= k;
        for h in self.held.iter_mut().flatten() { h.size *= k }
        self
    }
}

impl Default for Figure {
    fn default() -> Self {
        Figure {
            id: 0,
            plan: Plan::Biped,
            at: [0.0; 3],
            joints: Vec::new(),
            hint: Hint::Stand,
            phase: 0,
            size: 17.0,
            colours: [[200, 160, 130], [90, 110, 150], [60, 40, 30], [120, 90, 60], [150, 140, 120], [120, 130, 110], [60, 50, 40]],
            facing: [1.0, 0.0],
            dead: 0,
            over_its_body: false,
            shape: Shape::default(),
            marks: Vec::new(),
            held: [None, None],
        }
    }
}

/// A body's proportions as shares of the plan's usual ones: 100 = usual
/// (so 150 = half as long again). Fill with `..Shape::default()`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Shape {
    pub legs: u8,
    pub neck: u8,
    pub tail: u8,
    /// Ear length (0 = none drawn): a hare's long ears are ~250.
    pub ears: u8,
    /// Antler or horn spread (0 = none).
    pub antlers: u8,
    /// Girth of the body.
    pub girth: u8,
    /// A bushy tail (a fox's brush): drawn thicker and fluffier.
    pub bushy_tail: bool,
}

impl Default for Shape {
    fn default() -> Self { Shape { legs: 100, neck: 100, tail: 100, ears: 100, antlers: 0, girth: 100, bushy_tail: false } }
}

/// Where a patch of another colour sits. [`Mark::Spots`] (four-legged
/// bodies): spots over the back and flanks, as a fawn has.
/// [`Mark::EarTips`]: the ends of the ears (a hare's black ones).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Mark { Head, Face, Throat, Breast, Belly, Back, Rump, TailTip, Legs, Wings, Spots, EarTips }

/// What a body is doing, for drawing it from a tiny state.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Hint {
    #[default]
    Stand,
    Walk,
    Run,
    /// Head down, eating or drinking.
    Graze,
    /// Head up, still, watching.
    Alert,
    /// Lying or sitting down.
    Rest,
    /// Running away (a quadruped's bounding gait, a bird taking off).
    Flee,
    /// Wings beating (birds), or swimming (fish).
    Fly,
    /// Wings held out (birds).
    Glide,
    /// Hopping on the ground (birds, hares).
    Hop,
    /// Eating something on the ground in front of it (a carcass, a cache).
    Eat,
    /// Asleep, curled up.
    Sleep,
    /// Swimming (fish always; others in water).
    Swim,
    /// Standing tall at a rival: chest out, head up, arms a little out
    /// from the body. Still. (Animals other than people: as [`Hint::Alert`].)
    Display,
    /// A menacing lean toward the rival (the way it faces): torso forward,
    /// one arm raised as if to strike, feet planted wide. Still.
    /// (A four-legged animal: gathered to spring.)
    Threat,
    /// A shove or swing toward the way it faces, once per `phase` cycle,
    /// with a short step in place: contact at mid-cycle (phase 128).
    /// (A four-legged animal's pounce, once: in the air until phase 128, then
    /// landed, nose down.)
    Strike,
    /// In the air with the wings folded to the body, between bursts of
    /// flapping (small birds' bounding flight, [`standin::flap_bound`]).
    /// (Animals other than birds: as [`Hint::Fly`].)
    Bound,
    /// Creeping up on something: walking slowly and low, head level with the
    /// back (a four-legged hunter's). (Others: as [`Hint::Walk`].)
    Stalk,
    /// Lying down or getting up: `phase` is how far down, 0 on its feet to 255
    /// lying (falling as it gets up).
    Settle,
}

/// How a grass or leaf cell looks as a plant.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Leafy {
    /// World cell.
    pub at: [i32; 3],
    /// 0 fresh green … 128 autumn … 255 dead brown. Of grass, only what
    /// stands.
    pub hue: u8,
    /// Drought stress, 0 … 255 (dull, greyer, curled).
    pub stress: u8,
    /// How full the cell is with leaves or blades, 0 … 255 (a sparse crown
    /// shows through). Of grass, only what stands.
    pub fill: u8,
    /// How much dead grass lies flat on the ground in the cell, 0 (bare
    /// ground) … 255 (fully matted, 450 g/m² or more); 0 for leaves.
    pub litter: u8,
}

/// One cell of a living tree, as part of a stick: far thinner than the cell
/// in a twig, wider than it in a trunk. In a leaf cell, the shoot that
/// carries its leaves: a stand-in for drawing, as trees don't grow those one
/// by one.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Twig {
    /// World cell.
    pub at: [i32; 3],
    /// Which neighbour it grows from: an index into [`Twig::NEIGHBOURS`]
    /// (that neighbour is `at` plus the offset, and the stick runs from its
    /// middle to this one's), or [`Twig::FOOT`] or [`Twig::BESIDE`].
    pub parent: u8,
    /// How thick the stick is here, µm.
    pub thick_um: u32,
}
impl Twig {
    /// The foot of the tree: it grows from no other cell.
    pub const FOOT: u8 = 255;
    /// Wood of the same stick, but off its middle line: the outside of a
    /// thick stem, or the corner cell between two that touch only by an
    /// edge. The stick drawn through its neighbours covers it.
    pub const BESIDE: u8 = 254;
    /// The 26 neighbours' offsets, by z, then y, then x.
    pub const NEIGHBOURS: [[i8; 3]; 26] = {
        let mut out = [[0i8; 3]; 26];
        let (mut i, mut n) = (0, 0);
        while i < 27 {
            if i != 13 { out[n] = [(i % 3) as i8 - 1, (i / 3 % 3) as i8 - 1, (i / 9) as i8 - 1]; n += 1 }
            i += 1;
        }
        out
    };
}

/// Which face of a cell a [`Cover`] grows on.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Face { Top, Bottom, PlusX, MinusX, PlusY, MinusY }

/// What grows on a face.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Growth {
    /// Cushions and mats on damp shaded faces.
    Moss,
    /// Flat crusts in rings, on dry rock and bark.
    Lichen,
    /// Fuzzy spots, white to grey-green, on food and rotting wood.
    Mould,
    /// A green film on wet stone and in still water.
    Algae,
    /// A fresh carcass's coat, `coat` its colour (sRGB). On a fur cover
    /// `amount` is how much coat is left (255 fresh, about 40 a few
    /// tufts), `depth` the pile (40 a short deer coat, about 120 a winter
    /// fox) and `wet` how matted it is (255 soaked, 0 dry).
    Fur { coat: [u8; 3] },
}

impl Growth {
    /// The coat a fur cover gets when nothing says otherwise (and a fur
    /// cover read from a one-byte code).
    pub const COAT: [u8; 3] = [152, 118, 80];
}

/// A colony on one face of one cell.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Cover {
    /// World cell.
    pub at: [i32; 3],
    pub face: Face,
    pub growth: Growth,
    /// How much of the face it covers, 0 … 255.
    pub amount: u8,
    /// How thick or tall (moss cushions, mould fuzz), 0 … 255.
    pub depth: u8,
    /// 0 dry … 255 soaked (moss darkens and greens when wet).
    pub wet: u8,
}

/// Wind near the ground, m/s, for swaying foliage, with how gusty it is.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Wind {
    pub xy: [f32; 2],
    /// 0 steady … 1 very gusty.
    pub gust: f32,
}

impl Figure {
    /// Blend two poses of the same body (`t` 0 = `self`, 1 = `next`), for
    /// frames between ticks. Different bodies or plans give `self`.
    pub fn lerp(&self, next: &Figure, t: f32) -> Figure {
        if self.id != next.id || self.plan != next.plan || self.joints.len() != next.joints.len() { return self.clone() }
        // The phase isn't blended: a cycle wraps, so a caller with a sub-tick
        // phase sets it itself.
        let joints = self.joints.iter().zip(&next.joints).map(|(a, b)| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)).collect();
        let f = [0, 1].map(|k| self.facing[k] + (next.facing[k] - self.facing[k]) * t);
        let n = (f[0] * f[0] + f[1] * f[1]).sqrt().max(1e-6);
        let at = [0, 1, 2].map(|k| self.at[k] + (next.at[k] - self.at[k]) * t);
        // What's in the hands doesn't blend: the nearer tick's.
        let held = if t < 0.5 { self.held } else { next.held };
        Figure { at, joints, facing: [f[0] / n, f[1] / n], size: self.size + (next.size - self.size) * t, held, ..self.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Twice the scale is twice every length, and nothing else; and back again.
    #[test]
    fn a_figure_at_another_scale_is_the_same_figure() {
        let f = Figure { at: [1.0, 2.0, 3.0], joints: vec![[4.0, 5.0, 6.0]], size: 7.0, held: [Some(Held { size: 0.5, colour: [1, 2, 3], shape: HeldShape::Lump }), None], phase: 9, facing: [0.6, 0.8], ..Figure::default() };
        let g = f.clone().scaled(2.0);
        assert_eq!((g.at, &g.joints[0], g.size, g.held[0].map(|h| h.size)), ([2.0, 4.0, 6.0], &[8.0, 10.0, 12.0], 14.0, Some(1.0)));
        assert_eq!((g.phase, g.facing), (f.phase, f.facing));
        assert_eq!(g.scaled(0.5), f);
    }

    #[test]
    fn every_bone_names_a_joint_of_its_plan() {
        for p in [Plan::Biped, Plan::Quadruped, Plan::Bird, Plan::Fish] {
            for &(a, b, ra, rb, _) in p.bones() {
                assert!(a < p.joints() && b < p.joints(), "{p:?}");
                assert!(ra > 0.0 && rb > 0.0);
            }
        }
    }

    #[test]
    fn lerp_halfway() {
        let a = Figure { id: 1, plan: Plan::Fish, joints: vec![[0.0; 3]; 6], hint: Hint::Swim, size: 4.0, ..Figure::default() };
        let b = Figure { joints: vec![[2.0, 4.0, 6.0]; 6], facing: [0.0, 1.0], ..a.clone() };
        let m = a.lerp(&b, 0.5);
        assert_eq!(m.joints[3], [1.0, 2.0, 3.0]);
        assert!((m.facing[0] - m.facing[1]).abs() < 1e-6);
    }

    #[test]
    fn nothing_is_held_by_default_and_lerp_takes_the_nearer() {
        assert_eq!(Figure::default().held, [None, None]);
        let stick = Held { size: 8.0, colour: [120, 90, 50], shape: HeldShape::Stick };
        let a = Figure { id: 1, joints: vec![[0.0; 3]; biped::COUNT], ..Figure::default() };
        let b = Figure { held: [None, Some(stick)], ..a.clone() };
        assert_eq!(a.lerp(&b, 0.3).held, [None, None]);
        assert_eq!(a.lerp(&b, 0.7).held, [None, Some(stick)]);
    }
}

/// One-byte codes for the enums, for wires and files (the WO19 sandbox's
/// frames). Fixed: a code, once given, keeps its meaning; new variants take
/// new codes. `from_code` is `None` for a code this build doesn't know.
pub trait Code: Sized + Copy + 'static {
    const ALL: &'static [Self];
    fn code(self) -> u8;
    fn from_code(c: u8) -> Option<Self> { Self::ALL.iter().copied().find(|v| v.code() == c) }
}

macro_rules! codes {
    ($t:ty { $($v:ident = $c:literal),* $(,)? }) => {
        impl Code for $t {
            const ALL: &'static [Self] = &[$(<$t>::$v),*];
            fn code(self) -> u8 { match self { $(<$t>::$v => $c),* } }
        }
    };
}

codes!(Plan { Biped = 0, Quadruped = 1, Bird = 2, Fish = 3 });
codes!(Hint { Stand = 0, Walk = 1, Run = 2, Graze = 3, Alert = 4, Rest = 5, Flee = 6, Fly = 7, Glide = 8, Hop = 9, Eat = 10, Sleep = 11, Swim = 12, Display = 13, Threat = 14, Strike = 15, Bound = 16, Stalk = 17, Settle = 18 });
codes!(Part { Skin = 0, Cloth = 1, Hair = 2, Fur = 3, Feather = 4, Scale = 5, Horn = 6 });
codes!(Face { Top = 0, Bottom = 1, PlusX = 2, MinusX = 3, PlusY = 4, MinusY = 5 });
// Growth by hand: `Fur` carries its coat, which the code leaves out
// (`from_code(4)` gives the default coat; wires send the coat after it).
impl Code for Growth {
    const ALL: &'static [Self] = &[Growth::Moss, Growth::Lichen, Growth::Mould, Growth::Algae, Growth::Fur { coat: Growth::COAT }];
    fn code(self) -> u8 { match self { Growth::Moss => 0, Growth::Lichen => 1, Growth::Mould => 2, Growth::Algae => 3, Growth::Fur { .. } => 4 } }
}
codes!(Mark { Head = 0, Face = 1, Throat = 2, Breast = 3, Belly = 4, Back = 5, Rump = 6, TailTip = 7, Legs = 8, Wings = 9, Spots = 10, EarTips = 11 });
codes!(HeldShape { Lump = 0, Stick = 1, Body = 2 });

#[cfg(test)]
mod code_tests {
    use super::*;

    fn round<T: Code + PartialEq + std::fmt::Debug>() {
        let mut seen = std::collections::BTreeSet::new();
        for &v in T::ALL {
            assert!(seen.insert(v.code()), "{v:?}: code used twice");
            assert_eq!(T::from_code(v.code()), Some(v));
        }
        assert_eq!(T::from_code(255), None);
    }

    #[test]
    fn every_code_round_trips_and_is_unique() {
        round::<Plan>(); round::<Hint>(); round::<Part>(); round::<Face>(); round::<Growth>(); round::<Mark>(); round::<HeldShape>();
    }

    #[test]
    fn codes_already_given_keep_their_meaning() {
        let hints: Vec<u8> = Hint::ALL.iter().map(|h| h.code()).collect();
        assert_eq!(hints, (0..19).collect::<Vec<u8>>());
        assert_eq!(&Hint::ALL[..13], &[Hint::Stand, Hint::Walk, Hint::Run, Hint::Graze, Hint::Alert, Hint::Rest, Hint::Flee, Hint::Fly, Hint::Glide, Hint::Hop, Hint::Eat, Hint::Sleep, Hint::Swim]);
        assert_eq!([Hint::Display.code(), Hint::Threat.code(), Hint::Strike.code()], [13, 14, 15]);
        assert_eq!((Hint::Bound.code(), Hint::Stalk.code(), Hint::Settle.code(), Mark::Wings.code(), Mark::Spots.code(), Mark::EarTips.code()), (16, 17, 18, 9, 10, 11));
        assert_eq!([HeldShape::Lump.code(), HeldShape::Stick.code(), HeldShape::Body.code()], [0, 1, 2]);
    }
}
