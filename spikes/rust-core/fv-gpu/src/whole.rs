//! A whole tick's physics on the GPU in one submit: diffusion, the flow,
//! carrying, the reaction ([`PoolDiffusion::tick_items`]) and then
//! radiation on the state the reaction left there (`rad_gather`, the
//! radiation kernels, `rad_settle` writing back into the pool), then one
//! read-back. Leaves the world, the flow and the light exactly as fv-core's
//! five phases would (structure and falling bodies stay on the CPU).
//!
//! Two ways to keep the state:
//! - not resident (the default): the world goes up whole each tick and
//!   comes back whole with the light (`Sim::tick_all_hook` alone);
//! - resident ([`GpuTick::resident`]): the GPU's state is the truth
//!   between ticks. Only the bricks the CPU changed go up (found with
//!   `World::sleep.take_edited`), and only the tallies, the flow and the
//!   flags come back each tick; cells come back when the CPU is about to
//!   read them (`Sim::cells_hook`: this tick's commands' bricks, every
//!   cell for structure or falling bodies) and everything, the light and
//!   the steady cache included, on [`fv_core::sim::Sim::sync`].
//!
//! A flame-reach fill that hadn't stood still in `tick_rounds` rounds
//! (flagged) makes the tick run again phase by phase from the state it
//! started from (kept on the GPU when resident); too few packet slots make
//! radiation run again with more, from the cells it gathered.

use crate::pool::{Buf, Item, PoolDiffusion};
use crate::rad::{map_words, Back, Fit, GpuRadiation, Pool, PoolLayout};
use crate::{ms, Timings};
use fv_core::flow::Flow;
use fv_core::rad::{Light, Sky};
use fv_core::sim::Need;
#[cfg(not(target_arch = "wasm32"))]
use fv_core::sim::Sim;
use fv_core::world::{World, BRICK_CELLS};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, Mutex};
use crate::wait::Instant;

pub struct GpuTick {
    pub pool: PoolDiffusion,
    pub rad: GpuRadiation,
    /// Keep the state on the GPU between ticks (see the module docs).
    pub resident: bool,
    /// The pool's copy holding the state as it stands (resident).
    on_gpu: Option<u32>,
    /// Bricks whose cells on the CPU are up to date (resident).
    fresh: Vec<bool>,
    /// The CPU's light (glow, incident, dose) is up to date.
    light_fresh: bool,
    /// The parts of the CPU's steady cache whose per-cell arrays are not
    /// up to date (a bit each).
    steady_stale: u8,
    /// The state a tick started from (one copy and the solid group), for
    /// running it again (resident).
    backup: Option<wgpu::Buffer>,
    pub last: Timings,
    /// Ticks run again phase by phase (a fill overran), and radiation runs
    /// again (too few packet slots).
    pub reruns: [u64; 2],
    /// Words read back in the last tick (both read-backs).
    pub last_words: usize,
    /// Time spent bringing the CPU's copy up to date (`sync`), ms, summed
    /// until reset.
    pub sync_ms: f64,
    /// Run the four phases, radiation and the read-back as three submits,
    /// each waited for and timed (`stage_ms`), instead of one.
    pub profile: bool,
    pub stage_ms: [f64; 3],
}

impl GpuTick {
    /// The pool and radiation on its device and state.
    pub fn new(w: &World, pool: PoolDiffusion) -> GpuTick {
        let layout = PoolLayout { copy_words: pool.copy_words, heat_base: pool.heat_base(), compact: pool.compact };
        let mut rad = GpuRadiation::on_pool(pool.device.clone(), pool.queue.clone(), w, &pool.state, &pool.slot_of, layout);
        rad.trace_threads = crate::rad::trace_threads_for(&pool.adapter_info);
        GpuTick { rad, on_gpu: None, fresh: vec![true; w.bricks()], light_fresh: true, steady_stale: 0, backup: None, resident: false, last: Timings::default(), reruns: [0; 2], last_words: 0, sync_ms: 0.0, profile: false, stage_ms: [0.0; 3], pool }
    }

    /// Puts it in `sim`: the whole-tick hook, and (resident) the cells hook.
    /// (Not on a page, whose GPU handles stay on its thread and can't be waited for.)
    #[cfg(not(target_arch = "wasm32"))]
    pub fn install(self, sim: &mut Sim) -> Arc<Mutex<GpuTick>> {
        let resident = self.resident;
        let g = Arc::new(Mutex::new(self));
        let g1 = g.clone();
        sim.tick_all_hook = Some(Box::new(move |w, flow, max, sky, light| g1.lock().unwrap().tick(w, flow, max, sky, light)));
        if resident {
            let g2 = g.clone();
            sim.cells_hook = Some(Box::new(move |w, light, need| g2.lock().unwrap().sync(w, light, need)));
        }
        g
    }

    fn backup_words(&self) -> usize { self.pool.copy_words + self.pool.solid_words() }

    /// One tick of the five phases (see the module docs).
    pub fn tick(&mut self, w: &mut World, flow: &mut Flow, max_steps: i64, sky: &Sky, light: &mut Light) {
        let mut t = Timings::default();
        self.pool.kernel_ms.clear();
        // The state onto the GPU: whole, or only what the CPU changed.
        let edited = w.sleep.take_edited();
        let start = match self.on_gpu.filter(|_| self.resident) {
            Some(c) => {
                let t0 = Instant::now();
                for &b in &edited {
                    assert!(self.fresh[b], "brick {b} was changed on the CPU without being brought up to date first (Sim::sync)");
                    let runs = self.pool.brick_runs(self.pool.slot_of[b]);
                    let words = self.pool.pack_brick(&w.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS]).expect("a gas mass outside the compact cell's u32 range");
                    for (k, ((o, _), v)) in runs.iter().zip(&words).enumerate() {
                        let at = if k < 2 { c as usize * self.pool.copy_words + o } else { *o };
                        self.pool.queue.write_buffer(&self.pool.state, (at * 4) as u64, bytemuck::cast_slice(v));
                    }
                }
                t.upload += ms(t0);
                c
            }
            None => { self.pool.upload(w, &mut t); 0 }
        };
        let mask = self.rad.prepare(w, sky, light, &mut t);
        let t0 = Instant::now();
        let nb = flow.vel.len();
        let (tw, sw) = (self.pool.tally_words(), self.pool.copy_words + self.pool.solid_words());
        // The read-back: [state copy, solid group] (not resident), the
        // tallies, the flow (5 words a block), the flags (5 words).
        let tb = if self.resident { 0 } else { sw };
        let fl = tb + tw;
        let fg = fl + 5 * nb;
        self.pool.prepare_agg_tick(w, flow, start, &edited);
        // The wind as it was (see `PoolDiffusion::tick`).
        let wind = (flow.wind, flow.wind_now);
        let (items, out) = self.pool.tick_items(w, flow, max_steps, start, fl);
        self.rad.write_params(w, light, mask, Pool::Whole(out));
        let mut back = Vec::new();
        if !self.resident {
            back.push(Item::Copy(Buf::State, out as usize * self.pool.copy_words, Buf::Read, 0, self.pool.copy_words));
            back.push(Item::Copy(Buf::State, 2 * self.pool.copy_words, Buf::Read, self.pool.copy_words, self.pool.solid_words()));
        }
        back.push(Item::Copy(Buf::Tallies, 0, Buf::Read, tb, tw));
        self.pool.flag_items(fg, &mut back);
        let what = if self.resident { Back::Tallies } else { Back::Light };
        if self.resident && self.backup.is_none() {
            self.backup = Some(self.pool.device.create_buffer(&wgpu::BufferDescriptor { label: Some("backup"), size: (self.backup_words() * 4) as u64, usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }));
        }
        let mut enc = self.pool.device.create_command_encoder(&Default::default());
        if let Some(bk) = self.backup.as_ref().filter(|_| self.resident) {
            let cw = (self.pool.copy_words * 4) as u64;
            enc.copy_buffer_to_buffer(&self.pool.state, start as u64 * cw, bk, 0, cw);
            enc.copy_buffer_to_buffer(&self.pool.state, 2 * cw, bk, cw, (self.pool.solid_words() * 4) as u64);
        }
        self.pool.encode(&mut enc, &items);
        // With `profile`, the time waited for each stage's submit goes to
        // `compute` (and `stage_ms`), not to `prepare`, which is the CPU's
        // own work: packing the uploads and recording the commands.
        let mut waited = 0.0;
        let t1 = Instant::now();
        if self.profile {
            // Each part in its own submit, waited for.
            self.pool.queue.submit([enc.finish()]);
            self.pool.wait();
            self.stage_ms[0] = ms(t1);
            waited += self.stage_ms[0];
            enc = self.pool.device.create_command_encoder(&Default::default());
        }
        let t1 = Instant::now();
        self.rad.encode(&mut enc, mask, true, false);
        if self.profile {
            self.pool.queue.submit([enc.finish()]);
            self.pool.wait();
            self.stage_ms[1] = ms(t1);
            waited += self.stage_ms[1];
            enc = self.pool.device.create_command_encoder(&Default::default());
        }
        let t1 = Instant::now();
        self.pool.encode(&mut enc, &back);
        let mut plan = self.rad.encode_read(&mut enc, mask, what, !self.resident);
        t.prepare += ms(t0) - waited;
        t.compute += waited;
        let t0 = Instant::now();
        self.pool.queue.submit([enc.finish()]);
        let mut data = self.pool.read_words(fg + 7);
        let mut rdata = map_words(&self.pool.device, self.rad.read_buffer(), plan.words);
        t.compute += ms(t0);
        if self.profile { self.stage_ms[2] = ms(t1) }
        self.last_words = fg + 7 + plan.words;
        // (Where sleeping pieces' cells stand in the grid for the light, `World::radiate_as`,
        // the tick goes phase by phase too: the card's own state has the grid's cells.)
        if !w.radiate_as.is_empty() || data[fg..fg + 4].iter().any(|&f| f != 0) || self.pool.agg_stale(&data[fg + 5..fg + 7]) {
            // A fill hadn't stood still, or the coarse correction was built
            // for other open cells: the tick again, phase by phase, from the
            // state it started from.
            self.reruns[0] += 1;
            if self.resident {
                let mut enc = self.pool.device.create_command_encoder(&Default::default());
                enc.copy_buffer_to_buffer(self.backup.as_ref().expect("made above"), 0, &self.pool.read, 0, (self.backup_words() * 4) as u64);
                self.pool.queue.submit([enc.finish()]);
                let raw = self.pool.read_words(self.backup_words());
                self.unpack_cells(w, &raw, 0);
            }
            (flow.wind, flow.wind_now) = wind;
            self.pool.diffuse(w, flow);
            self.pool.flow_step(w, flow);
            let steps = fv_core::transport::advect_steps(w, flow, max_steps);
            self.pool.advect(w, flow, steps);
            self.pool.react(w, flow);
            let rad = &mut self.rad;
            if !w.radiate_as.is_empty() { fv_core::rad::fix_horizon(w, light) }
            fv_core::rad::with_stand_ins(w, |w| rad.radiate(w, sky, light));
            // Everything is on the CPU now; it all goes up next tick.
            self.on_gpu = None;
            self.pool.set_newest(None);
            self.fresh.fill(true);
            self.light_fresh = true;
            // (The parts traced this tick were read back.)
            self.steady_stale &= !mask;
            self.last = t;
            return;
        }
        while !matches!(crate::wait::block(self.rad.fits(&rdata, &plan)), Fit::Yes) {
            // Too few packet slots: radiation again (from the cells it
            // gathered, which the pool's state no longer is), with more.
            self.reruns[1] += 1;
            let t0 = Instant::now();
            self.rad.write_params(w, light, mask, Pool::Whole(out));
            let mut enc = self.pool.device.create_command_encoder(&Default::default());
            self.rad.encode(&mut enc, mask, false, false);
            self.pool.encode(&mut enc, &back);
            plan = self.rad.encode_read(&mut enc, mask, what, !self.resident);
            self.pool.queue.submit([enc.finish()]);
            data = self.pool.read_words(fg + 7);
            rdata = map_words(&self.pool.device, self.rad.read_buffer(), plan.words);
            t.compute += ms(t0);
        }
        let t0 = Instant::now();
        self.pool.last_steps = data[fg + 4].max(1);
        self.pool.agg_after_tick(flow, &data[fg + 5..fg + 7]);
        PoolDiffusion::unpack_flow(&data[fl..fg], flow);
        self.pool.add_tallies(w, &data[tb..tb + tw]);
        if !self.resident { self.unpack_cells(w, &data, 0) }
        self.rad.unpack(w, light, &rdata, &plan);
        self.pool.set_newest(Some(out));
        if self.resident {
            self.on_gpu = Some(out);
            self.fresh.fill(false);
            self.light_fresh = false;
            // The parts traced this tick are on the GPU only.
            self.steady_stale |= mask;
        }
        t.unpack += ms(t0);
        self.last = t;
    }

    /// Every cell's stores from a read-back holding a state copy at word
    /// `at` and the solid group right after it.
    fn unpack_cells(&mut self, w: &mut World, data: &[u32], at: usize) {
        let cw = self.pool.copy_words;
        for b in 0..w.bricks() {
            let runs = self.pool.brick_runs(self.pool.slot_of[b]);
            let r = |k: usize| { let (o, n) = runs[k]; let o = if k < 2 { at + o } else { at + cw + o - 2 * cw }; &data[o..o + n] };
            let (g, h, so) = (r(0), r(1), r(2));
            self.pool.unpack_brick(&mut w.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS], g, h, so);
            self.fresh[b] = true;
        }
    }

    /// How many bricks the CPU's copy of is out of date.
    pub fn stale_bricks(&self) -> usize { if self.on_gpu.is_none() { 0 } else { self.fresh.iter().filter(|f| !**f).count() } }

    /// Brings the CPU's copy up to date (`Sim::cells_hook`).
    pub fn sync(&mut self, w: &mut World, light: &mut Light, need: Need) {
        if !self.resident { return }
        let t0 = Instant::now();
        // (No copy on the GPU: every cell is on the CPU already.)
        let c = self.on_gpu.unwrap_or(0);
        let stale: Vec<usize> = if self.on_gpu.is_none() { Vec::new() } else { match need {
            Need::Bricks(bs) => bs.iter().copied().filter(|&b| !self.fresh[b]).collect(),
            Need::Cells | Need::All => (0..w.bricks()).filter(|&b| !self.fresh[b]).collect(),
        } };
        if stale.len() * 4 > w.bricks() {
            // Most of it: one copy and the solid group, whole.
            let cw = self.pool.copy_words;
            let mut enc = self.pool.device.create_command_encoder(&Default::default());
            enc.copy_buffer_to_buffer(&self.pool.state, (c as usize * cw * 4) as u64, &self.pool.read, 0, (cw * 4) as u64);
            enc.copy_buffer_to_buffer(&self.pool.state, (2 * cw * 4) as u64, &self.pool.read, (cw * 4) as u64, (self.pool.solid_words() * 4) as u64);
            self.pool.queue.submit([enc.finish()]);
            let raw = self.pool.read_words(self.backup_words());
            self.unpack_cells(w, &raw, 0);
        } else if !stale.is_empty() {
            let mut enc = self.pool.device.create_command_encoder(&Default::default());
            let mut at = 0;
            let mut where_ = Vec::new();
            for &b in &stale {
                let runs = self.pool.brick_runs(self.pool.slot_of[b]);
                let mut r3 = [0usize; 3];
                for (k, (o, n)) in runs.into_iter().enumerate() {
                    let from = if k < 2 { c as usize * self.pool.copy_words + o } else { o };
                    enc.copy_buffer_to_buffer(&self.pool.state, (from * 4) as u64, &self.pool.read, (at * 4) as u64, (n * 4) as u64);
                    r3[k] = at;
                    at += n;
                }
                where_.push((b, runs, r3));
            }
            self.pool.queue.submit([enc.finish()]);
            let raw = self.pool.read_words(at);
            for (b, runs, r3) in where_ {
                let s = |k: usize| &raw[r3[k]..r3[k] + runs[k].1];
                self.pool.unpack_brick(&mut w.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS], s(0), s(1), s(2));
                self.fresh[b] = true;
            }
        }
        if need == Need::All {
            if !self.light_fresh { self.rad.read_light(light); self.light_fresh = true }
            if self.steady_stale != 0 { self.rad.fill_steady(light, self.steady_stale); self.steady_stale = 0 }
        }
        self.sync_ms += ms(t0);
    }
}
