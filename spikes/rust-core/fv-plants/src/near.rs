//! Plant light in a generated valley, measured near the plants only.
//!
//! Plan A lights the whole box, and in a world that doesn't hold every brick
//! itself (a generated valley's levels) its replay can't run: a few trees in
//! a 10 m valley took about a second a day. But a leaf's light is settled
//! near it, by the crowns and ground a few metres around, and by whether
//! something farther off stands before the sun. So:
//!
//! - plants within reach of each other's boxes are lit together, in full
//!   boxes of their own a little wider than they are ([`BOXES`]), by the
//!   replay ([`crate::replay::replay_lit`]);
//! - a beam is counted on a cell only if no ground beyond the box blocks its
//!   way to the sun (looked up once for each 40 cm of ground).
//!
//! **Why three boxes.** Beams enter on a grid, one to a cell of the box's top
//! and sides, so which cells they fall on shifts with the box's size, and in
//! dense grass by a lot: plan A over a whole valley puts 90 % of grass cells
//! within only 19 % (March) and 13 % (June) of the mean of many whole valleys
//! with different clear air round them. Three boxes of different sizes even
//! that out: 7 % both times, about seven times faster (23 Dec 2026;
//! `tests/generated.rs::light_near_the_plants_beats_the_whole_valleys`).
//!
//! Left out: light scattered in from farther than the box, and the partial
//! shade of crowns beyond it.

use crate::calendar::{Beam, ONE};
use crate::replay::{replay_lit, Scatter};
use fv_core::cell::Cell;
use fv_core::sim::Sim;
use fv_core::world::{World, B, BRICK_CELLS};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The size of a lit box, in bricks (80 cm).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    /// How much of the valley round the plants it holds, on every side.
    pub margin: usize,
    /// Clear air over the highest thing in it.
    pub air: usize,
    /// Clear air beyond the valley it holds, on each side along x and y
    /// (it shifts where the beams enter).
    pub pad: [usize; 2],
}
/// The boxes whose mean is taken.
pub const BOXES: [Shape; 3] = [
    Shape { margin: 2, air: 1, pad: [0, 0] },
    Shape { margin: 2, air: 2, pad: [1, 3] },
    Shape { margin: 2, air: 3, pad: [2, 2] },
];
/// Bricks below the lowest plant cell asked for that are in its box.
const BELOW: usize = 2;
/// Cells across a patch of ground whose way to the sun is looked up once.
const PATCH: usize = 4;

/// The PAR (J over the day) each of `cells` absorbs from `beams`.
pub fn absorbed_near(sim: &Sim, cells: &[[usize; 3]], beams: &[Beam], ticks_per_beam: u32, scatter: Scatter) -> Vec<i64> {
    // Only the packet method has a replay.
    if sim.radiation != fv_core::rad::Radiation::Packets { return crate::light::engine_absorbed(sim, cells, beams, ticks_per_beam) }
    let mut out = vec![0; cells.len()];
    for s in BOXES { for (o, v) in out.iter_mut().zip(absorbed_in(sim, cells, beams, ticks_per_beam, scatter, s)) { *o += v } }
    for o in &mut out { *o /= BOXES.len() as i64 }
    out
}

/// [`absorbed_near`] in boxes of one shape.
pub fn absorbed_in(sim: &Sim, cells: &[[usize; 3]], beams: &[Beam], ticks_per_beam: u32, scatter: Scatter, shape: Shape) -> Vec<i64> {
    let mut out = vec![0; cells.len()];
    for group in groups(cells, shape.margin as i32) {
        let some: Vec<[usize; 3]> = group.iter().map(|&k| cells[k]).collect();
        for (&k, v) in group.iter().zip(lit_group(sim, &some, beams, ticks_per_beam, scatter, shape)) { out[k] = v }
    }
    out
}

/// The cells (by number) in groups whose boxes would overlap.
fn groups(cells: &[[usize; 3]], margin: i32) -> Vec<Vec<usize>> {
    let mut by: BTreeMap<[i32; 2], Vec<usize>> = BTreeMap::new();
    for (k, p) in cells.iter().enumerate() { by.entry([(p[1] / B) as i32, (p[0] / B) as i32]).or_default().push(k) }
    let mut left: BTreeSet<[i32; 2]> = by.keys().copied().collect();
    let mut out = Vec::new();
    while let Some(first) = left.pop_first() {
        let (mut todo, mut group) = (vec![first], Vec::new());
        while let Some(a) = todo.pop() {
            group.extend(&by[&a]);
            let r = 2 * margin;
            let near: Vec<[i32; 2]> = left.range([a[0] - r, i32::MIN]..=[a[0] + r, i32::MAX]).filter(|b| (b[1] - a[1]).abs() <= r).copied().collect();
            for b in near { left.remove(&b); todo.push(b) }
        }
        group.sort_unstable();
        out.push(group);
    }
    out
}

fn lit_group(sim: &Sim, cells: &[[usize; 3]], beams: &[Beam], ticks: u32, scatter: Scatter, shape: Shape) -> Vec<i64> {
    let w0 = &sim.world;
    let nb = [w0.bx, w0.by, w0.bz];
    let (near, pad) = (shape.margin, shape.pad);
    let span = |a: usize| (cells.iter().map(|p| p[a] / B).min().unwrap(), cells.iter().map(|p| p[a] / B).max().unwrap());
    let ((x0, x1), (y0, y1), (z0, _)) = (span(0), span(1), span(2));
    let lo = [x0.saturating_sub(near), y0.saturating_sub(near), z0.saturating_sub(BELOW)];
    let hi = [(x1 + near).min(nb[0] - 1), (y1 + near).min(nb[1] - 1)];
    // Up to the last brick that isn't clear air, and its air over that.
    let clear = |x: usize, y: usize, z: usize| { let b = w0.brick_ref(x, y, z); (0..BRICK_CELLS).all(|l| solidless(b.cell(l))) };
    let top = (lo[2]..nb[2]).rev().find(|&z| (lo[1]..=hi[1]).any(|y| (lo[0]..=hi[0]).any(|x| !clear(x, y, z)))).unwrap_or(lo[2]);
    let mut w = World::new((hi[0] - lo[0] + 1 + 2 * pad[0]) * B, (hi[1] - lo[1] + 1 + 2 * pad[1]) * B, (top + shape.air - lo[2] + 1) * B, w0.seed, w0.ambient);
    w.subs = w0.subs.clone();
    w.tick = w0.tick;
    let mut buf = vec![w0.outside_air; BRICK_CELLS];
    for s in 0..w.bricks() {
        let k = w.index.keys[s];
        let k0 = [k[0] + lo[0] as i32 - pad[0] as i32, k[1] + lo[1] as i32 - pad[1] as i32, k[2] + lo[2] as i32];
        if (0..3).any(|a| k0[a] < 0 || k0[a] as usize >= nb[a]) { buf.fill(w0.outside_air) } else { match (w0.index.slot(k0), sim.levels.as_deref()) {
            (Some(j), _) => buf.copy_from_slice(&w0.cells[j * BRICK_CELLS..(j + 1) * BRICK_CELLS]),
            (None, Some(lv)) => lv.ghost_brick(w0, k0, &mut buf),
            (None, None) => { let b = w0.brick_ref(k0[0] as usize, k0[1] as usize, k0[2] as usize); for (l, o) in buf.iter_mut().enumerate() { *o = *b.cell(l) } }
        } }
        w.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS].copy_from_slice(&buf);
    }
    let at: Vec<[usize; 3]> = cells.iter().map(|p| [p[0] + pad[0] * B - lo[0] * B, p[1] + pad[1] * B - lo[1] * B, p[2] - lo[2] * B]).collect();
    // Each patch's way to each beam, beyond the box.
    let inside = [[lo[0] * B, (hi[0] + 1) * B], [lo[1] * B, (hi[1] + 1) * B]];
    let patch = |p: &[usize; 3]| [p[0] / PATCH, p[1] / PATCH, p[2] / PATCH];
    let mut blocked: HashMap<([usize; 3], [i64; 3]), bool> = HashMap::new();
    for p in cells { for b in beams {
        blocked.entry((patch(p), b.dir)).or_insert_with(|| hidden(w0, patch(p).map(|v| v * PATCH + PATCH / 2), b.dir, inside));
    }}
    replay_lit(&w, &at, beams, ticks, scatter, &|b, k| !blocked[&(patch(&cells[k]), b.dir)])
}

/// Air as far as the top of a box goes: no solid and no water.
fn solidless(c: &Cell) -> bool { c.substance == fv_core::substance::NONE && c.solid_mass().0 == 0 && c.water.0 == 0 && c.ice.0 == 0 }

/// Whether opaque ground outside the box `inside` (x and y, cells) stands
/// between cell `p` and the sun along `dir` (towards it).
fn hidden(w: &World, p: [usize; 3], dir: [i64; 3], inside: [[usize; 2]; 2]) -> bool {
    let m = dir.iter().map(|v| v.abs()).max().unwrap_or(0);
    if m == 0 { return false }
    // Steps of one cell along the longest axis.
    let step = dir.map(|v| v * ONE / m);
    let mut q = p.map(|v| v as i64 * ONE + ONE / 2);
    loop {
        for a in 0..3 { q[a] += step[a] }
        let c = q.map(|v| v.div_euclid(ONE));
        if !w.inside(c[0], c[1], c[2]) { return false }
        let c = c.map(|v| v as usize);
        if (0..2).all(|a| (inside[a][0]..inside[a][1]).contains(&c[a])) { continue }
        if w.get(c[0], c[1], c[2]).opaque(&w.subs) { return true }
    }
}
