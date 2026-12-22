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

/// Everything living to draw this frame, besides the cells themselves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Living {
    /// The simulation tick this was copied at (for blending between ticks).
    pub tick: u64,
    pub figures: Vec<Figure>,
    /// Moss, lichen, mould, algae on cell faces (sparse).
    pub covers: Vec<Cover>,
    /// The wind near the ground, for swaying foliage (view only).
    pub wind: Wind,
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

/// Quadruped joint order (front = head end).
pub mod quadruped {
    pub const HIPS: usize = 0;
    pub const SHOULDERS: usize = 1;
    pub const NECK: usize = 2;
    pub const HEAD: usize = 3;
    pub const SNOUT: usize = 4;
    pub const TAIL: usize = 5;
    pub const FL_KNEE: usize = 6;
    pub const FL_FOOT: usize = 7;
    pub const FR_KNEE: usize = 8;
    pub const FR_FOOT: usize = 9;
    pub const BL_KNEE: usize = 10;
    pub const BL_FOOT: usize = 11;
    pub const BR_KNEE: usize = 12;
    pub const BR_FOOT: usize = 13;
    pub const COUNT: usize = 14;
}

/// Bird joint order.
pub mod bird {
    pub const BODY: usize = 0;
    pub const NECK: usize = 1;
    pub const HEAD: usize = 2;
    pub const BEAK: usize = 3;
    pub const TAIL: usize = 4;
    pub const L_WING_ROOT: usize = 5;
    pub const L_WING_TIP: usize = 6;
    pub const R_WING_ROOT: usize = 7;
    pub const R_WING_TIP: usize = 8;
    pub const L_FOOT: usize = 9;
    pub const R_FOOT: usize = 10;
    pub const COUNT: usize = 11;
}

/// Fish joint order.
pub mod fish {
    pub const HEAD: usize = 0;
    pub const BODY: usize = 1;
    pub const TAIL_ROOT: usize = 2;
    pub const TAIL_TIP: usize = 3;
    pub const COUNT: usize = 4;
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
                &[
                    (HIPS, SHOULDERS, 0.16, 0.17, Fur),
                    (SHOULDERS, NECK, 0.11, 0.08, Fur),
                    (NECK, HEAD, 0.07, 0.08, Fur),
                    (HEAD, SNOUT, 0.07, 0.04, Fur),
                    (HIPS, TAIL, 0.04, 0.015, Fur),
                    (SHOULDERS, FL_KNEE, 0.05, 0.035, Fur),
                    (FL_KNEE, FL_FOOT, 0.03, 0.022, Fur),
                    (SHOULDERS, FR_KNEE, 0.05, 0.035, Fur),
                    (FR_KNEE, FR_FOOT, 0.03, 0.022, Fur),
                    (HIPS, BL_KNEE, 0.06, 0.04, Fur),
                    (BL_KNEE, BL_FOOT, 0.03, 0.022, Fur),
                    (HIPS, BR_KNEE, 0.06, 0.04, Fur),
                    (BR_KNEE, BR_FOOT, 0.03, 0.022, Fur),
                ]
            }
            Plan::Bird => {
                use bird::*;
                &[
                    (BODY, BODY, 0.22, 0.22, Feather),
                    (BODY, NECK, 0.15, 0.09, Feather),
                    (NECK, HEAD, 0.09, 0.11, Feather),
                    (HEAD, BEAK, 0.05, 0.015, Horn),
                    (BODY, TAIL, 0.12, 0.05, Feather),
                    (L_WING_ROOT, L_WING_TIP, 0.08, 0.03, Feather),
                    (R_WING_ROOT, R_WING_TIP, 0.08, 0.03, Feather),
                    (BODY, L_FOOT, 0.03, 0.02, Horn),
                    (BODY, R_FOOT, 0.03, 0.02, Horn),
                ]
            }
            Plan::Fish => {
                use fish::*;
                &[
                    (HEAD, BODY, 0.12, 0.16, Scale),
                    (BODY, TAIL_ROOT, 0.16, 0.06, Scale),
                    (TAIL_ROOT, TAIL_TIP, 0.03, 0.10, Scale),
                ]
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
    /// Joint positions, world cells, in [`Plan::joints`] order.
    pub joints: Vec<[f32; 3]>,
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
        let joints = self.joints.iter().zip(&next.joints).map(|(a, b)| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)).collect();
        let f = [0, 1].map(|k| self.facing[k] + (next.facing[k] - self.facing[k]) * t);
        let n = (f[0] * f[0] + f[1] * f[1]).sqrt().max(1e-6);
        Figure { joints, facing: [f[0] / n, f[1] / n], size: self.size + (next.size - self.size) * t, ..self.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let a = Figure { id: 1, plan: Plan::Fish, joints: vec![[0.0; 3]; 4], size: 4.0, colours: [[0; 3]; 7], facing: [1.0, 0.0], dead: 0 };
        let b = Figure { joints: vec![[2.0, 4.0, 6.0]; 4], facing: [0.0, 1.0], ..a.clone() };
        let m = a.lerp(&b, 0.5);
        assert_eq!(m.joints[3], [1.0, 2.0, 3.0]);
        assert!((m.facing[0] - m.facing[1]).abs() < 1e-6);
    }
}
