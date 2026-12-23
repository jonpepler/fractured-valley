//! Plants on a generated valley, where most ground is held at 40 cm.
//!
//! The engine keeps a generated world's quiet bricks on its coarse level
//! (fv-core `levels`): their solids are kept, but they hold no 10 cm cells
//! to grow in. A tree needs 10 cm cells under its roots' reach, through its
//! crown and a little beyond, where its next shoots go. This module says
//! which bricks those are and asks the engine to refine them
//! ([`fv_core::levels::Levels::refine_at_boundary`]), which it can do only
//! between two of its coarse steps. In a box without levels every brick is
//! held at 10 cm and nothing here does anything.

use crate::book::editable;
use fv_core::sim::Sim;
use fv_core::world::{World, B};
use std::collections::BTreeSet;

/// Cells beyond a tree's own that its next shoots, leaves and rings may
/// take before its ground is looked at again (a day): one segment
/// ([`crate::tree::seg_len`] ≤ 5) and a leaf clump at its end.
pub const GROW_ROOM: i64 = 8;

/// A number for every cell of a world, held at 10 cm or not.
pub trait Key {
    /// The cell's place in `World::cells`, or, where its brick isn't held,
    /// a number no other cell has (never a place in `cells`).
    /// (`World::idx` gives cells of different bricks that aren't held the
    /// same number.)
    fn key(&self, x: usize, y: usize, z: usize) -> usize;
}
impl Key for World {
    #[inline]
    fn key(&self, x: usize, y: usize, z: usize) -> usize {
        match self.try_idx(x, y, z) { Some(i) => i, None => usize::MAX - ((z * self.ny + y) * self.nx + x) }
    }
}

/// What asking for ground came to.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Ground {
    /// Every brick asked for is held at 10 cm (now, or already).
    Held,
    /// The engine is inside a coarse step: ask again after the next tick.
    Later,
}

/// The bricks of the box of cells `lo..=hi` that are inside the world.
pub fn bricks(w: &World, lo: [i64; 3], hi: [i64; 3], out: &mut BTreeSet<[i32; 3]>) {
    let n = [w.nx as i64, w.ny as i64, w.nz as i64];
    let b = B as i64;
    let r: [(i64, i64); 3] = core::array::from_fn(|a| (lo[a].max(0) / b, hi[a].min(n[a] - 1).div_euclid(b)));
    for z in r[2].0..=r[2].1 { for y in r[1].0..=r[1].1 { for x in r[0].0..=r[0].1 { out.insert([x as i32, y as i32, z as i32]); } } }
}

/// Those of `keys` the world doesn't hold at 10 cm.
pub fn coarse(sim: &Sim, keys: &BTreeSet<[i32; 3]>) -> Vec<[i32; 3]> {
    if sim.levels.is_none() { return Vec::new() }
    keys.iter().filter(|k| !editable(sim, k.map(|v| v as usize * B))).copied().collect()
}

/// Has the engine hold `keys` at 10 cm (moves no matter: the books stay as
/// they are).
pub fn hold(sim: &mut Sim, keys: &BTreeSet<[i32; 3]>) -> Ground {
    let want = coarse(sim, keys);
    if want.is_empty() { return Ground::Held }
    let Sim { levels, world, books, .. } = sim;
    let lv = levels.as_mut().expect("only levels hold coarse bricks");
    if lv.refine_at_boundary(world, books, &want) { Ground::Held } else { Ground::Later }
}
