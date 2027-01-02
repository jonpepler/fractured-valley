//! What a body can find in the cells around it. The world labels nothing
//! walkable (22.4): a body reads matter and decides.

use crate::body::Body;
use crate::units::{cells_ceil, CELL};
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

/// Soft: matter that is neither stiff nor holds together, so that it bends or is pressed flat
/// under a body's weight. At most 1 MPa stiff, and 20 kPa to pull apart \[U: chosen, between what
/// must give and what mustn't\]: grass, moss, leaves; not sticks (4,000 kPa), flesh (40 and more),
/// soil (20 MPa stiff), wood or stone.
pub fn soft(s: &fv_core::substance::Substance) -> bool { s.full_mass.0 > 0 && s.strength.stiffness_mpa <= 1 && s.strength.tensile_kpa <= 20 }

/// Whether what is in cell `c` gives way under somebody who lies, sits or kneels down on it:
/// it is [`soft`], alight or not. (It isn't flattened for whoever comes next: a cell of grass has
/// no such state.)
pub fn gives(w: &World, c: [i64; 3]) -> bool {
    inside_xy(w, c[0], c[1]) && c[2] >= 0 && c[2] < w.nz as i64 && soft(&w.subs[w.get(c[0] as usize, c[1] as usize, c[2] as usize).substance as usize])
}

/// Whether a body at rest can take up cell `c`: open, or what is in it [`gives`].
pub fn yields(w: &World, c: [i64; 3]) -> bool { open(w, c) || gives(w, c) }

/// Whether what is in cell `c` is soft plants that grow or lie on firm ground no more than [`PRESS`] below its top: a
/// foot goes down through them to that, and legs wade through them. (Grass on soil, leaves on the
/// floor or over a branch; not a crown's leaves with only air under them, nor a hedge higher than that.)
pub fn rooted(w: &World, c: [i64; 3]) -> bool {
    if !gives(w, c) { return false }
    let mut z = c[2] - 1;
    while (c[2] - z) * CELL <= PRESS && gives(w, [c[0], c[1], z]) { z -= 1 }
    (c[2] - z) * CELL <= PRESS && !yields(w, [c[0], c[1], z])
}

/// Whether cell `c` holds something that stops a foot or a leg: [`solid`], and not soft plants on firm ground
/// ([`rooted`]).
pub fn firm(w: &World, c: [i64; 3]) -> bool { solid(w, c) && !rooted(w, c) }

/// Whether cell `c` is in the way of body `b`: what is [`firm`]; for a bird, light as it is, all that is [`solid`].
pub fn blocks(b: &Body, w: &World, c: [i64; 3]) -> bool { if b.build.wing().is_some() { solid(w, c) } else { firm(w, c) } }

/// Whether there is any wood in cell `c`, however thin.
pub fn wood(w: &World, c: [i64; 3]) -> bool {
    if !inside_xy(w, c[0], c[1]) || c[2] < 0 || c[2] >= w.nz as i64 { return false }
    let cell = w.get(c[0] as usize, c[1] as usize, c[2] as usize);
    matches!(cell.substance, fv_core::substance::WOOD | fv_core::substance::KINDLING) && cell.solid_mass().0 > 0
}

/// Whether body `b` can stand on cell `c`: on a living twig if that bears it, however thin it is or thick
/// ([`crate::Bodies::feel_twigs`]), or if a foot of its is on it already (when it plants its feet afresh, between ticks); else on what
/// [`blocks`] it.
pub fn holds(b: &Body, w: &World, c: [i64; 3]) -> bool {
    if let Some(t) = b.twigs.iter().find(|t| t.0 == c) { return t.1 }
    blocks(b, w, c) || b.plants().any(|p| p.cell == c) && wood(w, c)
}

/// The room a standable support needs open over it, µm (a foot and an
/// ankle, 20 cm), and in cells.
pub const FOOT_ROOM: i64 = 200_000;
pub const FOOT_ROWS: i64 = cells_ceil(FOOT_ROOM);

/// The highest standable support under or near a foot at column (x, y):
/// the top face of a solid cell with [`FOOT_ROOM`] open above it, searched from
/// `from_z` (a cell row) up `up` rows and down `down` rows, nearest first
/// (ties go up). Soft plants on firm ground are neither support nor in the way ([`firm`]). Returns the support cell's z.
pub fn support(w: &World, x: i64, y: i64, from_z: i64, up: i64, down: i64) -> Option<i64> {
    nearest(from_z, up, down, |z| firm(w, [x, y, z]) && (1..=FOOT_ROWS).all(|k| !firm(w, [x, y, z + k])))
}

/// [`support`] for body `b`, by what [`holds`] it and what [`blocks`] it.
pub fn support_of(b: &Body, w: &World, x: i64, y: i64, from_z: i64, up: i64, down: i64) -> Option<i64> {
    nearest(from_z, up, down, |z| holds(b, w, [x, y, z]) && (1..=FOOT_ROWS).all(|k| !blocks(b, w, [x, y, z + k])))
}

fn nearest(from_z: i64, up: i64, down: i64, stands: impl Fn(i64) -> bool) -> Option<i64> {
    for d in 0..=up.max(down) {
        if d <= up && stands(from_z + d) { return Some(from_z + d) }
        if d > 0 && d <= down && stands(from_z - d) { return Some(from_z - d) }
    }
    None
}

/// How deep in soft plants a body goes down to firm ground, µm (50 cm) \[U\]. Deeper, it lies on
/// them where they are footing.
pub const PRESS: i64 = 500_000;

/// The firm ground under a body at rest at column (x, y), its soles' row just above row `under`:
/// down through what [`gives`] and at most `down` rows of air, with [`FOOT_ROOM`] over it, and all
/// the way up to the soles' row, that yields. Returns its z.
pub fn bed(w: &World, x: i64, y: i64, under: i64, down: i64) -> Option<i64> {
    let mut air = 0;
    for z in (under - down - cells_ceil(PRESS)..=under).rev() {
        if !yields(w, [x, y, z]) { return (z + 1..=(z + FOOT_ROWS).max(under + 1)).all(|k| yields(w, [x, y, k])).then_some(z) }
        if !gives(w, [x, y, z]) { air += 1; if air > down { return None } }
    }
    None
}

/// Whether a body `height` cells tall ([`crate::body::Build::rows`]) can stand with its feet on top of
/// cell row `z` (the support) at column (x, y): nothing [`firm`] in its whole column.
pub fn clear(w: &World, x: i64, y: i64, z: i64, height: i64) -> bool {
    (1..=height).all(|k| !firm(w, [x, y, z + k]))
}

/// The top of a support cell, µm.
pub fn top_um(z: i64) -> i64 { (z + 1) * CELL }

/// Whether column (x, y) is inside the box. The box's side edges are walls
/// to a body: nothing walks, falls or is set down out of it.
pub fn inside_xy(w: &World, x: i64, y: i64) -> bool { x >= 0 && y >= 0 && x < w.nx as i64 && y < w.ny as i64 }

/// Every column a straight move from `a` to `b` (µm, x y) passes through,
/// in order, starting with `a`'s (an integer grid walk, Amanatides & Woo).
/// Through a corner exactly, the x neighbour is visited before the
/// diagonal, so a move never slips between two blocked columns.
pub fn columns(a: [i64; 2], b: [i64; 2]) -> Vec<[i64; 2]> {
    let mut c = [a[0].div_euclid(CELL), a[1].div_euclid(CELL)];
    let end = [b[0].div_euclid(CELL), b[1].div_euclid(CELL)];
    let d = [b[0] - a[0], b[1] - a[1]];
    let s = [d[0].signum(), d[1].signum()];
    let mut out = vec![c];
    let n = (end[0] - c[0]).abs() + (end[1] - c[1]).abs();
    for _ in 0..n {
        // Distance along each axis to the next column boundary, µm (the
        // move enters the next column there), as a fraction of the move:
        // num / |d|. Compared by cross-multiplication, exactly.
        let num = |k: usize| -> i128 {
            if s[k] > 0 { ((c[k] + 1) * CELL - a[k]) as i128 } else { (a[k] - c[k] * CELL + 1) as i128 }
        };
        let step_x = if c[0] == end[0] { false } else if c[1] == end[1] { true } else {
            num(0) * d[1].unsigned_abs() as i128 <= num(1) * d[0].unsigned_abs() as i128
        };
        if step_x { c[0] += s[0] } else { c[1] += s[1] }
        out.push(c);
    }
    out
}

/// The point where a straight move from `a` to `b` leaves column `col`
/// for its neighbour `next` (consecutive in [`columns`]), pulled back
/// inside `col`: where a body stopped at `next`'s edge stands.
pub fn exit_point(a: [i64; 2], b: [i64; 2], col: [i64; 2], next: [i64; 2]) -> [i64; 2] {
    let d = [b[0] - a[0], b[1] - a[1]];
    let k = if next[0] != col[0] { 0 } else { 1 };
    let s = next[k] - col[k];
    let den: i128 = 1 << 24;
    let at = |t: i128, i: usize| a[i] + (d[i] as i128 * t / den) as i64;
    // Not yet past `col` along the axis it leaves by: monotone in t.
    let before = |t: i128| s * at(t, k).div_euclid(CELL) <= s * col[k];
    let (mut lo, mut hi) = (0i128, den);
    if before(hi) { lo = hi } else {
        while hi - lo > 1 { let m = (lo + hi) / 2; if before(m) { lo = m } else { hi = m } }
    }
    let p = [at(lo, 0), at(lo, 1)];
    [p[0].clamp(col[0] * CELL, col[0] * CELL + CELL - 1), p[1].clamp(col[1] * CELL, col[1] * CELL + CELL - 1)]
}

/// How far a body can go along a straight move: what [`trace`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trace {
    /// Where the body ends up (x, y µm): `b`, or the edge of the last
    /// column it can stand in.
    pub to: [i64; 2],
    /// The support cell row under it there.
    pub z: i64,
    /// Why it stopped short, if it did.
    pub stop: Option<Stop>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// A wall (or the box's side), a step too high, or too little head room.
    Wall,
    /// A drop deeper than a step down: the body would step off.
    Edge,
}

/// Trace body `who` standing on support row `z0` moving from `a` to `b`
/// through every column on the way: each must have standing room
/// (`support` within `up` / `down` rows of the last, and `height` rows
/// clear above it), else the move stops at the edge of the last good one.
pub fn trace(who: &Body, w: &World, a: [i64; 2], b: [i64; 2], z0: i64, up: i64, down: i64, height: i64) -> Trace {
    let cols = columns(a, b);
    let mut z = z0;
    for k in 1..cols.len() {
        let c = cols[k];
        let stop = if !inside_xy(w, c[0], c[1]) { Some(Stop::Wall) } else {
            match support_of(who, w, c[0], c[1], z, up, down) {
                Some(s) if (1..=height).all(|k| !blocks(who, w, [c[0], c[1], s + k])) => { z = s; None }
                Some(_) => Some(Stop::Wall),
                None => {
                    // Matter at the feet (within a foot's room): a wall.
                    if (1..=FOOT_ROWS).any(|k| blocks(who, w, [c[0], c[1], z + k])) { Some(Stop::Wall) } else { Some(Stop::Edge) }
                }
            }
        };
        if let Some(s) = stop { return Trace { to: exit_point(a, b, cols[k - 1], c), z, stop: Some(s) } }
    }
    Trace { to: b, z, stop: None }
}
