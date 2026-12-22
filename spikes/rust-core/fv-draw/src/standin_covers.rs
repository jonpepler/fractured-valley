//! Stand-in covers (WO28): moss, lichen, mould and algae laid on a scene
//! by simple rules, to show and test the renderer before WO22 (microbes,
//! rot and soil) and WO25 (plants) produce real ones. View only: none of
//! this is simulated, and nothing here reads or changes a simulation.
//!
//! The rules take the scene as a closure, `solid(at)` (is the world cell
//! at `at` solid?), over a box `lo..hi` (world cells, `hi` exclusive), so
//! this crate stays free of `fv-core`.

use crate::{Cover, Face, Growth};

/// Every face of the solid cells in `lo..hi` that opens onto a non-solid
/// cell (air, water, grass), with that face's outward normal.
pub fn open_faces(lo: [i32; 3], hi: [i32; 3], solid: impl Fn([i32; 3]) -> bool) -> Vec<([i32; 3], Face)> {
    const SIDES: [(Face, [i32; 3]); 6] = [
        (Face::Top, [0, 0, 1]), (Face::Bottom, [0, 0, -1]),
        (Face::PlusX, [1, 0, 0]), (Face::MinusX, [-1, 0, 0]),
        (Face::PlusY, [0, 1, 0]), (Face::MinusY, [0, -1, 0]),
    ];
    let mut out = Vec::new();
    for z in lo[2]..hi[2] { for y in lo[1]..hi[1] { for x in lo[0]..hi[0] {
        if !solid([x, y, z]) { continue }
        for (face, n) in SIDES {
            if !solid([x + n[0], y + n[1], z + n[2]]) { out.push(([x, y, z], face)) }
        }
    }}}
    out
}

/// A face's outward normal.
pub fn normal(face: Face) -> [i32; 3] {
    match face {
        Face::Top => [0, 0, 1], Face::Bottom => [0, 0, -1],
        Face::PlusX => [1, 0, 0], Face::MinusX => [-1, 0, 0],
        Face::PlusY => [0, 1, 0], Face::MinusY => [0, -1, 0],
    }
}

/// A repeatable 0 … 1 per cell and face, smooth over a few cells (so
/// neighbouring faces carry similar amounts and colonies read as patches).
fn patchy(at: [i32; 3], seed: u32) -> f32 {
    let h = |x: i32, y: i32, z: i32| {
        let mut s = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ (z as u32).wrapping_mul(0xC2B2_AE3D) ^ seed.wrapping_mul(0x27D4_EB2F);
        s ^= s >> 15; s = s.wrapping_mul(0x2C1B_3C6D); s ^= s >> 12;
        (s & 0xffff) as f32 / 65535.0
    };
    // Average over a 3-cell block grid, blended: cheap smooth noise.
    let (bx, by, bz) = (at[0].div_euclid(3), at[1].div_euclid(3), at[2].div_euclid(3));
    0.6 * h(bx, by, bz) + 0.4 * h(at[0], at[1], at[2])
}

/// Make one cover per face, its amount scaled by a patchy share (0.5 … 1.0
/// of `amount`).
pub fn cover_faces(faces: &[([i32; 3], Face)], growth: Growth, amount: u8, depth: u8, wet: u8, seed: u32) -> Vec<Cover> {
    faces.iter().map(|&(at, face)| {
        let share = 0.5 + 0.5 * patchy(at, seed ^ face as u32);
        Cover { at, face, growth, amount: (amount as f32 * share).round() as u8, depth, wet }
    }).collect()
}

/// Moss where it's damp and shaded: on side faces turned away from the sun
/// (`sun_xy`: the horizontal direction *toward* the sun) and on top faces
/// with something solid within `overhang` cells above them.
pub fn moss_on_shaded_faces(lo: [i32; 3], hi: [i32; 3], solid: impl Fn([i32; 3]) -> bool, sun_xy: [f32; 2], amount: u8, depth: u8, wet: u8) -> Vec<Cover> {
    let faces: Vec<_> = open_faces(lo, hi, &solid).into_iter().filter(|&(at, face)| {
        let n = normal(face);
        match face {
            Face::Top => (2..=1 + OVERHANG).any(|k| solid([at[0], at[1], at[2] + k])),
            Face::Bottom => false,
            _ => n[0] as f32 * sun_xy[0] + n[1] as f32 * sun_xy[1] < 0.0,
        }
    }).collect();
    // Densest at a wall's foot (splash, run-off, shade), thinning upward:
    // a side face's amount falls with its height above the ground in front.
    cover_faces(&faces, Growth::Moss, amount, depth, wet, 1).into_iter().map(|mut c| {
        if c.face != Face::Top {
            let n = normal(c.face);
            let up = (1..=16).take_while(|k| !solid([c.at[0] + n[0], c.at[1] + n[1], c.at[2] - k])).count() as f32;
            c.amount = (c.amount as f32 * (1.1 - 0.13 * up).clamp(0.15, 1.0)).round() as u8;
        }
        c
    }).collect()
}
const OVERHANG: i32 = 6;

/// Lichen on dry tops in the open (nothing solid above for `OVERHANG`
/// cells): sunlit rock and bark.
pub fn lichen_on_open_tops(lo: [i32; 3], hi: [i32; 3], solid: impl Fn([i32; 3]) -> bool, amount: u8) -> Vec<Cover> {
    let faces: Vec<_> = open_faces(lo, hi, &solid).into_iter()
        .filter(|&(at, face)| face == Face::Top && !(2..=1 + OVERHANG).any(|k| solid([at[0], at[1], at[2] + k])))
        .collect();
    cover_faces(&faces, Growth::Lichen, amount, 20, 20, 2)
}

/// Covers on every open face of the cells `on` picks (mould on a rotting
/// log, algae round a puddle): `on(at)` true for the cells to cover.
pub fn on_cells(lo: [i32; 3], hi: [i32; 3], solid: impl Fn([i32; 3]) -> bool, on: impl Fn([i32; 3]) -> bool, growth: Growth, amount: u8, depth: u8, wet: u8) -> Vec<Cover> {
    let faces: Vec<_> = open_faces(lo, hi, &solid).into_iter().filter(|&(at, face)| face != Face::Bottom && on(at)).collect();
    cover_faces(&faces, growth, amount, depth, wet, 3 + crate::Code::code(growth) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lone_cube_has_six_open_faces_and_moss_on_its_shaded_sides() {
        let solid = |p: [i32; 3]| p == [1, 1, 1];
        assert_eq!(open_faces([0; 3], [3; 3], solid).len(), 6);
        // Sun toward −x, −y: the +x and +y sides are in shade.
        let moss = moss_on_shaded_faces([0; 3], [3; 3], solid, [-0.6, -0.8], 200, 100, 200);
        let mut faces: Vec<_> = moss.iter().map(|c| c.face).collect();
        faces.sort_by_key(|f| *f as u8);
        assert_eq!(faces, vec![Face::PlusX, Face::PlusY]);
        assert!(moss.iter().all(|c| c.amount > 0 && c.amount <= 200));
        assert_eq!(lichen_on_open_tops([0; 3], [3; 3], solid, 100).len(), 1);
    }

    #[test]
    fn moss_is_thickest_at_a_walls_foot() {
        // Ground at z 0, a wall at y 0 from z 1 to 8; its +y face is shaded.
        let solid = |p: [i32; 3]| p[2] == 0 || (p[1] == 0 && p[2] <= 8);
        let moss = moss_on_shaded_faces([0, 0, 1], [8, 4, 9], solid, [0.0, -1.0], 255, 100, 200);
        let at = |z: i32| moss.iter().filter(|c| c.face == Face::PlusY && c.at[2] == z).map(|c| c.amount as u32).sum::<u32>();
        assert!(at(1) > 2 * at(8), "foot {} against top {}", at(1), at(8));
    }
}
