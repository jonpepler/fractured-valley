//! The two-level world's fine phases on the GPU: a [`GpuLevels`] put in
//! [`fv_core::sim::Sim::level_hook`] runs the levels' diffusion, the flow,
//! carrying ([`Levels::diffuse`], [`Flow::step_windows`], [`Levels::advect`])
//! and the reaction on the pool's kernels, bit for bit as the CPU's, in one
//! go with one wait at its end ([`GpuLevels::whole_later`]). The coarse level itself (its step,
//! the regrid, prolong and restrict) stays on the CPU: it is two orders of
//! magnitude fewer cells than the fine level, and its decisions change
//! which bricks exist, which the CPU owns. Whole boxes, and sparse worlds
//! (a generated valley), whose bricks the pool follows as they come and go
//! ([`PoolDiffusion::relay`]). A sparse world's light too, each window's in
//! its own box ([`GpuRadiation`]); where a box has no room there, the CPU
//! works that one out.
//!
//! What crosses per tick beyond the all-fine phases' own traffic: what the
//! level edge changes goes up (the zeroed faces and tightened limiters of
//! diffusion, and what carrying may draw from the coarse cells), as does
//! what the windows' flow needs of the coarse level (`crate::windows`), and
//! each carrying sub-step's edge-face fluxes come back (16 words a face) for
//! the coarse cells' registers.
//!
//! Now and then a tick goes phase by phase, with a wait after diffusion and
//! the flow and one at the end: when the CPU needs a new window's flow
//! between the two, or when one begun in one go is given up (it needs more
//! sub-steps, or rounds of the flames' reach, than were recorded for it).

use crate::pool::{Over, PoolDiffusion};
use crate::rad::{radiate_all, Beside, GpuRadiation, Lit};
#[cfg(feature = "phase-timing")]
use crate::wait::Instant;
use fv_core::flow::Flow;
use fv_core::levels::Levels;
use fv_core::rad::{self, Sky};
use fv_core::sim::{Sim, WindowLight};
#[cfg(not(target_arch = "wasm32"))]
use crate::wait::block;
#[cfg(not(target_arch = "wasm32"))]
use fv_core::sim::LevelPhases;
use fv_core::transport::{self, FaceVelocity};
use fv_core::world::{World, BRICK_CELLS};

/// The levels' fine phases and light on the GPU (see the module docs).
pub struct GpuLevels {
    pub pool: PoolDiffusion,
    /// Phases (diffusions, carryings) the GPU did so far.
    pub done: [u64; 2],
    /// Ticks whose flow the GPU worked out ([`Flow::step_windows`]).
    pub flows: u64,
    /// Those it gave back for a gas over the compact cell's range
    /// ([`Over`]), before it began and part-way: the CPU did them.
    pub given_back: [[u64; 2]; 2],
    /// Each window's light: the window, and what works it out.
    lights: Vec<([[i32; 3]; 2], GpuRadiation)>,
    /// The most bricks a window's box may hold to be lit here (lower it to
    /// try a smaller device).
    pub max_window: usize,
    /// Windows lit so far: on the GPU, and by the CPU for want of room.
    pub lit: [u64; 2],
}

impl GpuLevels {
    pub fn new(mut pool: PoolDiffusion) -> GpuLevels { pool.time_each = false; GpuLevels { pool, done: [0; 2], flows: 0, given_back: [[0; 2]; 2], lights: Vec::new(), max_window: usize::MAX, lit: [0; 2] } }

    /// Whether this tick's phases run on the GPU. Not where the world holds
    /// no brick (a valley at rest), nor where it holds more than the device
    /// has room for (a big fire): the CPU then runs them, to the same bits.
    /// (As it does a phase the pool gives back: see `given_back`.)
    pub fn here(&self, w: &World) -> bool { (1..=self.pool.max_slots).contains(&w.bricks()) }

    /// Notes how phase `k` went, and says whether the GPU did it.
    fn count(&mut self, k: usize, r: Result<(), Over>) -> bool {
        match r {
            Ok(()) => self.done[k] += 1,
            Err(Over::Before) => self.given_back[k][0] += 1,
            Err(Over::During) => self.given_back[k][1] += 1,
        }
        r.is_ok()
    }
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

impl GpuLevels {
    /// One tick of `sim`, which runs on levels, its fine phases and light
    /// here: exactly `Sim::step` with this in its `level_hook`, to await on
    /// a page. (To its end: dropped part-way it leaves `sim` half a tick on
    /// and without its levels, good only to be loaded again from a save.)
    pub async fn step(&mut self, sim: &mut Sim) {
        let windows_changed = sim.levels_before_diffuse();
        let mut lv = sim.levels.take().expect("levels");
        #[cfg(feature = "phase-timing")]
        let t0 = Instant::now();
        let reacted = if self.whole_later(&mut lv, &mut sim.world, &mut sim.flow, windows_changed, sim.advect_steps).await {
            #[cfg(feature = "phase-timing")]
            { sim.clock.ns[0] += t0.elapsed().as_nanos() }
            sim.levels = Some(lv);
            true
        } else {
            let flowed = self.diffuse_and_flow_later(&mut lv, &mut sim.world, &mut sim.flow).await;
            #[cfg(feature = "phase-timing")]
            { sim.clock.ns[0] += t0.elapsed().as_nanos() }
            sim.levels = Some(lv);
            sim.levels_after_diffuse(windows_changed, flowed);
            let mut lv = sim.levels.take().expect("levels");
            #[cfg(feature = "phase-timing")]
            let t0 = Instant::now();
            let steps = transport::advect_steps(&sim.world, &sim.flow, sim.advect_steps);
            let reacted = self.advect_later(&mut lv, &mut sim.world, &sim.flow, steps, true).await;
            #[cfg(feature = "phase-timing")]
            { sim.clock.ns[2] += t0.elapsed().as_nanos() }
            sim.levels = Some(lv);
            reacted
        };
        sim.levels_after_advect(reacted);
        #[cfg(feature = "phase-timing")]
        let t0 = Instant::now();
        let lit = { let (lv, w, sky, mut windows) = sim.window_lights(); !windows.is_empty() && self.light_later(lv, w, sky, &mut windows).await };
        #[cfg(feature = "phase-timing")]
        { sim.clock.ns[4] += t0.elapsed().as_nanos() }
        sim.levels_after_light(lit);
    }

    /// [`Levels::diffuse`] here, to await on a page.
    pub async fn diffuse_later(&mut self, lv: &mut Levels, w: &mut World, vel: &dyn FaceVelocity) {
        if !self.here(w) { return lv.diffuse(w, vel) }
        // (No memory for so many: the CPU's from now on, `here` says so.)
        if self.pool.relay(w).await.is_none() { return lv.diffuse(w, vel) }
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
        let r = self.pool.diffuse_levels(w, vel, &prep, &skip).await;
        if self.count(0, r) { lv.diffuse_book(w, &p) } else { lv.diffuse(w, vel) }
    }

    /// Diffusion, the flow, carrying (in at most `most` sub-steps) and the
    /// reaction here, with one wait, to await on a page. Whether they were
    /// done: if not, everything is as it was.
    pub async fn whole_later(&mut self, lv: &mut Levels, w: &mut World, flow: &mut Flow, windows_changed: bool, most: i64) -> bool {
        // (A new window's flow is needed here before carrying:
        // `Levels::window_fluxes_again`.)
        if windows_changed && lv.sub == 0 || !self.here(w) || self.pool.relay(w).await.is_none() { return false }
        let was = beside_edges(lv, w);
        let mut p = transport::prepare(w, flow);
        let prep = lv.diffuse_prep(w, &mut p);
        was.put_back(w);
        let skip = lv.coarse_slots(w);
        let done = self.pool.whole_levels(lv, w, flow, &p, &prep, &skip, most).await;
        if done { self.done = self.done.map(|n| n + 1); self.flows += 1 }
        done
    }

    /// [`Levels::diffuse`] here and then the flow, if it can, to await on a
    /// page. Whether the flow was done.
    pub async fn diffuse_and_flow_later(&mut self, lv: &mut Levels, w: &mut World, flow: &mut Flow) -> bool {
        if !self.here(w) || self.pool.relay(w).await.is_none() { lv.diffuse(w, flow); return false }
        let was = beside_edges(lv, w);
        let mut p = transport::prepare(w, flow);
        let prep = lv.diffuse_prep(w, &mut p);
        was.put_back(w);
        let skip = lv.coarse_slots(w);
        let r = self.pool.diffuse_and_flow_levels(lv, w, flow, &prep, &skip).await;
        let flowed = r == Ok(true);
        self.flows += flowed as u64;
        if self.count(0, r.map(|_| ())) { lv.diffuse_book(w, &p) } else { lv.diffuse(w, flow) }
        flowed
    }

    /// [`Levels::advect`] here, to await on a page; with `react` the
    /// reaction too, if it can. Whether it did.
    pub async fn advect_later(&mut self, lv: &mut Levels, w: &mut World, vel: &dyn FaceVelocity, steps: i64, react: bool) -> bool {
        // (The held bricks are diffusion's: they change between ticks alone.)
        if !self.here(w) { lv.advect(w, vel, steps); return false }
        let moved = self.pool.relay(w).await;
        assert_eq!(moved, Some(false), "the world's bricks changed within a tick");
        let skip = lv.coarse_slots(w);
        let r = self.pool.advect_levels(lv, w, vel, steps, &skip, react).await;
        let done = self.count(1, r);
        if !done { lv.advect(w, vel, steps) }
        done && react
    }

    /// The windows' light here, to await on a page (`LevelPhases::light`).
    /// All in one go; a window the device has no room for is the CPU's.
    pub async fn light_later(&mut self, lv: &Levels, w: &World, sky: &Sky, windows: &mut [WindowLight<'_>]) -> bool {
        // (The view of what each band warms is the CPU's alone.)
        if windows.iter().any(|x| x.light.record_bands) { return false }
        let traffic = |l: &[([[i32; 3]; 2], GpuRadiation)]| l.iter().fold([0, 0], |t, l| [t[0] + l.1.traffic.up, t[1] + l.1.traffic.back]);
        let before = traffic(&self.lights);
        // Each window has its own of the lights here while it stands, with
        // what the GPU holds for it. A new one takes over one no window has.
        let mut had: Vec<Option<([[i32; 3]; 2], GpuRadiation)>> = core::mem::take(&mut self.lights).into_iter().map(Some).collect();
        let mut lights: Vec<Option<([[i32; 3]; 2], GpuRadiation)>> = windows.iter().map(|x| had.iter_mut().find(|h| h.as_ref().is_some_and(|h| h.0 == x.window)).and_then(|h| h.take())).collect();
        let mut free = had.into_iter().flatten();
        for (k, x) in windows.iter().enumerate() {
            if lights[k].is_some() { continue }
            let g = match (free.next(), lights.iter().flatten().next()) {
                (Some((_, mut g)), _) => { g.forget_steady(); g }
                (None, Some((_, g))) => g.another(),
                (None, None) => GpuRadiation::beside_pool(&self.pool),
            };
            lights[k] = Some((x.window, g));
        }
        // (Any over go, their buffers with them; the kernels stay with the rest.)
        let gone = free.fold([0, 0], |t, l| [t[0] + l.1.traffic.up, t[1] + l.1.traffic.back]);
        let mut lights: Vec<_> = lights.into_iter().flatten().collect();
        for l in &mut lights { l.1.max_bricks = l.1.max_bricks.min(self.max_window) }
        // (They share their kernels.)
        if let Some(l) = lights.first() { l.1.build_kernels().await }
        let mut lit: Vec<Lit> = lights.iter_mut().zip(windows.iter_mut()).map(|(l, x)| Lit { rad: &mut l.1, lo: x.window[0], world: x.world, light: x.light }).collect();
        let (done, waits) = radiate_all(&mut lit, sky, Some(Beside { pool: &mut self.pool, levels: lv, world: w })).await;
        for (x, _) in windows.iter_mut().zip(&done).filter(|(_, d)| !**d) { rad::radiate(x.world, sky, x.light) }
        let after = traffic(&lights);
        self.pool.traffic.up += after[0] + gone[0] - before[0];
        self.pool.traffic.back += after[1] + gone[1] - before[1];
        self.pool.traffic.waits += waits;
        let n = done.iter().filter(|d| **d).count() as u64;
        self.lit = [self.lit[0] + n, self.lit[1] + done.len() as u64 - n];
        self.lights = lights;
        true
    }
}

/// (Not on a page: the hook would have to wait there, and its GPU handles
/// stay on one thread. A page steps with [`GpuLevels::step`].)
#[cfg(not(target_arch = "wasm32"))]
impl LevelPhases for GpuLevels {
    fn diffuse(&mut self, lv: &mut Levels, w: &mut World, vel: &dyn FaceVelocity) { block(self.diffuse_later(lv, w, vel)) }
    fn whole(&mut self, lv: &mut Levels, w: &mut World, flow: &mut Flow, windows_changed: bool, most: i64) -> bool { block(self.whole_later(lv, w, flow, windows_changed, most)) }
    fn diffuse_and_flow(&mut self, lv: &mut Levels, w: &mut World, flow: &mut Flow) -> bool { block(self.diffuse_and_flow_later(lv, w, flow)) }
    fn advect(&mut self, lv: &mut Levels, w: &mut World, vel: &dyn FaceVelocity, steps: i64) { block(self.advect_later(lv, w, vel, steps, false)); }
    fn advect_and_react(&mut self, lv: &mut Levels, w: &mut World, vel: &dyn FaceVelocity, steps: i64) -> bool { block(self.advect_later(lv, w, vel, steps, true)) }
    fn light(&mut self, lv: &Levels, w: &World, sky: &Sky, windows: &mut [WindowLight]) -> bool { block(self.light_later(lv, w, sky, windows)) }
}
