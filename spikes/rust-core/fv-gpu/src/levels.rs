//! The two-level world's fine phases on the GPU: a [`GpuLevels`] put in
//! [`fv_core::sim::Sim::level_hook`] runs the levels' diffusion and
//! carrying ([`Levels::diffuse`], [`Levels::advect`]) on the pool's
//! kernels, bit for bit as the CPU's. The coarse level itself (its step,
//! the regrid, prolong and restrict) stays on the CPU: it is two orders of
//! magnitude fewer cells than the fine level, and its decisions change
//! which bricks exist, which the CPU owns. Whole boxes, and sparse worlds
//! (a generated valley), whose bricks the pool follows as they come and go
//! ([`PoolDiffusion::relay`]).
//!
//! What crosses per tick beyond the all-fine phases' own traffic: the
//! level edge's changes go up (the zeroed faces and tightened limiters of
//! diffusion, the raised outflow totals of each carrying sub-step; a few
//! words each), and each carrying sub-step's edge-face fluxes come back
//! (16 words a face) for the coarse cells' registers, which the next
//! sub-step's budgets depend on.

use crate::pool::PoolDiffusion;
use fv_core::levels::Levels;
use fv_core::sim::LevelPhases;
use fv_core::transport::{self, FaceVelocity};
use fv_core::world::{World, BRICK_CELLS};

/// The levels' diffusion and carrying on the pool (see the module docs).
pub struct GpuLevels {
    pub pool: PoolDiffusion,
}

impl GpuLevels {
    pub fn new(pool: PoolDiffusion) -> GpuLevels { GpuLevels { pool } }

    /// Whether this tick's phases run on the GPU. Not where the world holds
    /// no brick (a valley at rest), nor where it holds more than the device
    /// has room for (a big fire): the CPU then runs them, to the same bits.
    pub fn here(&self, w: &World) -> bool { (1..=self.pool.max_slots).contains(&w.bricks()) }
}

/// The world's own marks of which cells to work out ([`World::map_cells`]).
pub(crate) struct Marks { any_skip: bool, skip_needed: Vec<bool>, needed_cells: Vec<[u64; 8]> }

impl Marks {
    pub(crate) fn put_back(self, w: &mut World) { (w.any_skip, w.skip_needed, w.needed_cells) = (self.any_skip, self.skip_needed, self.needed_cells) }
}

/// Marks only the cells the level edge's own work reads (`diffuse_prep`,
/// `diffuse_book`, `carry_scale`, `carry_edges`): the fine cell and the
/// ghost of each edge face, whose limiters and outflow it needs, and the six
/// beside each, whose sides their faces need. Gives the marks as they were.
pub(crate) fn beside_edges(lv: &Levels, w: &mut World) -> Marks {
    let mut need = vec![[0u64; 8]; w.bricks()];
    {
        let wr: &World = w;
        let mut mark = |p: [i64; 3]| {
            if p.iter().zip([wr.nx, wr.ny, wr.nz]).any(|(&v, n)| v < 0 || v as usize >= n) { return }
            if let Some(i) = wr.try_idx(p[0] as usize, p[1] as usize, p[2] as usize) { need[i / BRICK_CELLS][i % BRICK_CELLS / 64] |= 1 << (i % 64) }
        };
        for e in lv.edge_faces() {
            let fine = [e.x as i64, e.y as i64, e.z as i64];
            let mut ghost = fine;
            ghost[e.axis as usize] += e.dir as i64;
            for c in [fine, ghost] {
                mark(c);
                for a in 0..3 { for d in [-1i64, 1] { let mut q = c; q[a] += d; mark(q) } }
            }
        }
    }
    let some = need.iter().map(|m| m.iter().any(|&v| v != 0)).collect();
    Marks {
        any_skip: std::mem::replace(&mut w.any_skip, true),
        skip_needed: std::mem::replace(&mut w.skip_needed, some),
        needed_cells: std::mem::replace(&mut w.needed_cells, need),
    }
}

impl LevelPhases for GpuLevels {
    fn diffuse(&mut self, lv: &mut Levels, w: &mut World, vel: &dyn FaceVelocity) {
        if !self.here(w) { return lv.diffuse(w, vel) }
        self.pool.relay(w);
        // The phase as the CPU prepares it: the edge's changes go to the
        // GPU with it, and the edge faces are booked from the same
        // preparation, so the registers see exactly the fluxes the GPU
        // applied.
        // (Beside the edge alone: the GPU works out the rest.)
        let was = beside_edges(lv, w);
        let mut p = transport::prepare(w, vel);
        let prep = lv.diffuse_prep(w, &mut p);
        was.put_back(w);
        let skip = lv.coarse_slots(w);
        self.pool.diffuse_levels(w, vel, &prep, &skip);
        lv.diffuse_book(w, &p);
    }

    fn advect(&mut self, lv: &mut Levels, w: &mut World, vel: &dyn FaceVelocity, steps: i64) {
        // (The held bricks are diffusion's: they change between ticks alone.)
        if !self.here(w) { return lv.advect(w, vel, steps) }
        assert!(!self.pool.relay(w), "the world's bricks changed within a tick");
        let skip = lv.coarse_slots(w);
        self.pool.advect_levels(lv, w, vel, steps, &skip);
    }
}
