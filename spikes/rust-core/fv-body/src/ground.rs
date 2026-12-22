//! What a body can find in the cells around it. The world labels nothing
//! walkable (22.4): a body reads matter and decides.

use crate::units::CELL;
use fv_core::substance::NONE;
use fv_core::world::World;

/// Whether cell `c` holds matter a foot or hand can push on: any solid
/// matter at least a fifth of a full cell (a cell of charred wood that is
/// mostly gone, or a wisp of leaves, gives no footing). Out of the box:
/// below it is solid (the world's floor), beside or above it is not.
pub fn solid(w: &World, c: [i64; 3]) -> bool {
    if c[2] < 0 { return true }
    if c[0] < 0 || c[1] < 0 || c[0] >= w.nx as i64 || c[1] >= w.ny as i64 || c[2] >= w.nz as i64 { return false }
    let cell = w.get(c[0] as usize, c[1] as usize, c[2] as usize);
    if cell.substance == NONE { return false }
    let full = w.subs[cell.substance as usize].full_mass.0;
    full > 0 && cell.solid_mass().0 * 5 >= full
}

/// Whether a body can occupy cell `c` (no solid in it; water is fine).
pub fn open(w: &World, c: [i64; 3]) -> bool { !solid(w, c) }

/// The highest standable support under or near a foot at column (x, y):
/// the top face of a solid cell with open cells above it, searched from
/// `from_z` (a cell row) up `up` rows and down `down` rows, nearest first
/// (ties go up). Returns the support cell's z.
pub fn support(w: &World, x: i64, y: i64, from_z: i64, up: i64, down: i64) -> Option<i64> {
    let stands = |z: i64| solid(w, [x, y, z]) && open(w, [x, y, z + 1]) && open(w, [x, y, z + 2]);
    for d in 0..=up.max(down) {
        if d <= up && stands(from_z + d) { return Some(from_z + d) }
        if d > 0 && d <= down && stands(from_z - d) { return Some(from_z - d) }
    }
    None
}

/// Whether a body `height` cells tall can stand with its feet on top of
/// cell row `z` (the support) at column (x, y): its whole column open.
pub fn clear(w: &World, x: i64, y: i64, z: i64, height: i64) -> bool {
    (1..=height).all(|k| open(w, [x, y, z + k]))
}

/// The top of a support cell, µm.
pub fn top_um(z: i64) -> i64 { (z + 1) * CELL }
