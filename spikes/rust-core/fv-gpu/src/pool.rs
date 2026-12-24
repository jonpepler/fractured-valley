//! The diffusion phase on a brick pool (brief 10, D3), the layout a sparse,
//! refined world needs: bricks in any slot order, a 26-neighbour slot
//! table per brick, field groups struct-of-arrays inside each brick, the
//! state double-buffered, and face fluxes only in workgroup memory.
//!
//! [`PoolDiffusion::from_world`] lays fv-core's dense box out as such a
//! pool, with the bricks in a shuffled slot order, so tests can check the
//! pool against fv-core bit for bit. A missing neighbour brick is the box's
//! edge.

use crate::{constants, ms, pack_side, Timings, SIDE_WORDS};
use fv_core::substance::GASES;
use fv_core::transport::{side, sides, FaceVelocity};
use fv_core::world::{World, B, BRICK_CELLS};
use std::time::Instant;

pub fn pool_shader_source() -> String { constants() + &react_constants() + &flammable_constants() + include_str!("common.wgsl") + include_str!("pool.wgsl") + include_str!("react.wgsl") + include_str!("flow.wgsl") }

/// The reaction's constants (fv-core's chem, cell and substance), as WGSL.
/// `fv_core::chem::flammable` as one comparison: fuel µg × PER_UG ≥ gas mL × PER_ML.
fn flammable_constants() -> String {
    use fv_core::chem as ch;
    let c = |v: i64| i32::try_from(v).expect("constant fits in i32");
    format!("const C_FLAMMABLE_PER_UG: i32 = {};\nconst C_FLAMMABLE_PER_ML: i32 = {};\n", c(1_000 * fv_core::substance::CELL_MM), c(ch::LFL_UG_PER_L * ch::QUENCH_MM))
}

fn react_constants() -> String {
    use fv_core::chem as ch;
    use fv_core::substance as su;
    let c = |v: i64| i32::try_from(v).expect("constant fits in i32");
    let u = |v: u64| u32::try_from(v).expect("constant fits in u32");
    format!("const C_CHAR_SH: i32 = {};\nconst C_WATER_SH: i32 = {};\nconst C_CELL_VOLUME_ML: i32 = {};\nconst C_FACE_MM2: i32 = {};\nconst C_SKIN_PERMILLE: i32 = {};\n\
const C_IGNITION: i32 = {};\nconst C_FRESH_O2: i32 = {};\nconst C_RESIDENCE: i32 = {};\nconst C_CHAR_UM_PER_MIN: i32 = {};\nconst C_O2_PER_FUEL: i32 = {};\n\
const C_GAS_CHEM_FUEL: i32 = {};\nconst C_GAS_CHEM_SOOT: i32 = {};\nconst C_CRITICAL_FLAME: i32 = {};\nconst C_BOIL: i32 = {};\nconst C_FINE_SIGMA: i32 = {};\n\
const C_O2_PER_C_NUM: i32 = {};\nconst C_O2_PER_C_DEN: i32 = {};\nconst C_CHAR_CHEM: i32 = {};\nconst C_CHAR_TO_CO: i32 = {};\nconst C_MIXING: u32 = {}u;\n\
const C_FRESH_TOTAL: i32 = {};\nconst C_MAX_EDDY_CM: u32 = {}u;\nconst C_AIR_COND: i32 = {};\nconst C_WATER_COND: i32 = {};\nconst C_FLAME_UJ_PER_ML: i32 = {};\nconst C_FLAME_ON_FACE: i32 = {};\nconst C_CO2_SHARE: i32 = {};\nconst C_FEEDBACK_MAX: u32 = {}u;\nconst C_FEEDBACK_HALF: i32 = {};\nconst C_FLAME_GLOW: i32 = {};\nconst C_SOOT_LIGHT_PER_UG: i32 = {};\nconst C_SOOT_FORMED_PERMILLE: i32 = {};\nconst C_SURFACE_H_PER_SIGMA: i32 = {};\nconst C_LATENT_BOIL: i32 = {};\nconst C_TURGID_PERMILLE: i32 = {};\nconst C_DROP_FALL_UM_S: i32 = {};\n",
        c(su::CHAR_SPECIFIC_HEAT.0), c(su::WATER_SPECIFIC_HEAT.0), c(su::CELL_VOLUME_ML), c(su::FACE_MM2), c(fv_core::cell::SKIN_PERMILLE),
        c(ch::IGNITION.0), c(su::FRESH_AIR[su::Gas::Oxygen as usize].0), c(ch::RESIDENCE_S_PER_SIGMA), c(ch::CHAR_UM_PER_MIN), c(ch::O2_PER_FUEL),
        c(su::GAS_CHEMICAL[su::Gas::Fuel as usize].0), c(su::GAS_CHEMICAL[su::Gas::Soot as usize].0), c(ch::CRITICAL_FLAME.0), c(ch::BOIL.0), c(ch::FINE_SIGMA),
        c(ch::O2_PER_CARBON_NUM), c(ch::O2_PER_CARBON_DEN), c(su::CHAR_CHEMICAL.0), c(ch::CHAR_TO_CO_HEAT.0), u(ch::MIXING.0),
        c(su::FRESH_AIR.iter().map(|m| m.0).sum()), MAX_EDDY_CM as u32, c(fv_core::transport::AIR_CONDUCTIVITY), c(fv_core::transport::WATER_CONDUCTIVITY),
        c(fv_core::transport::FLAME_UJ_PER_ML), c(fv_core::transport::FLAME_ON_FACE), c(ch::CO2_SHARE), u(ch::FEEDBACK_MAX.0), c(ch::FEEDBACK_HALF_MM2 as i64), c(ch::FLAME_GLOW.0), c(fv_core::tables::tables().sigma_t4[fv_core::tables::k_index(ch::FLAME_GLOW.0)] * 4 / 1_000_000), c(ch::SOOT_FORMED_PERMILLE), c(ch::SURFACE_H_PER_SIGMA), c(su::LATENT_HEAT_AT_BOILING.0), c(ch::TURGID_PERMILLE), c(ch::DROP_FALL_UM_S))
}

/// Largest flame eddy the fire-size mixing tables cover, cm.
const MAX_EDDY_CM: usize = fv_core::tables::MAX_EDDY_CM;

/// Words per substance in the table buffer (see react.wgsl's `subst`).
const SUB_WORDS: usize = 18;
/// Solid-group words per cell (single-buffered; see react.wgsl).
pub const SOLID_WORDS: usize = 14;

/// Words of state per cell in one copy: 7 gases and 3 energies, i64 each
/// (the compact cell keeps each gas mass in one u32 word).
pub const STATE_WORDS: usize = 2 * (GASES + 3);
pub const COMPACT_STATE_WORDS: usize = GASES + 2 * 3;
/// Faces kept per brick slot with a global face scratch.
pub const FACES_PER_SLOT: usize = 3 * BRICK_CELLS + 3 * 64;

/// How the pool runs the phase.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Faces only in workgroup memory, worked out again in each of two passes.
    Workgroup,
    /// Faces worked out once into a global scratch, then the limiters, then apply.
    Scratch,
}
const NONE_SLOT: u32 = u32::MAX;

/// A permutation of `n` brick slots (deterministic), so that slot order is
/// shown not to matter.
pub fn shuffled(n: usize, seed: u64) -> Vec<usize> {
    let mut v: Vec<usize> = (0..n).collect();
    let mut s = fv_core::rng::Stream(seed);
    for i in (1..n).rev() { let j = s.below(i as u64 + 1) as usize; v.swap(i, j) }
    v
}

/// The step (dx, dy, dz) for each of the 26 neighbour slots, in the shader's order.
pub fn neighbour_steps() -> Vec<[i64; 3]> {
    let mut v = Vec::new();
    for dz in -1..=1 { for dy in -1..=1 { for dx in -1..=1 { if (dx, dy, dz) != (0, 0, 0) { v.push([dx, dy, dz]) } } } }
    v
}

/// One kernel's run: its pipeline, its three parameter blocks (the pool's,
/// the reaction's, the flow's) and its workgroups.
#[derive(Copy, Clone)]
pub(crate) struct Job { k: usize, p: [u32; 16], rp: [u32; 16], fp: [u32; 16], groups: (u32, u32) }

/// What goes into one command buffer, in order.
pub(crate) enum Item {
    Run(Job),
    /// Copy words: (from, its word offset, to, its word offset, words).
    Copy(Buf, usize, Buf, usize, usize),
    /// Zero words of a buffer: (buffer, word offset, words).
    Clear(Buf, usize, usize),
}
#[derive(Copy, Clone)]
pub(crate) enum Buf { State, Tallies, Faces, Limits, Acc, Read, FlowIn }

/// Jobs a submit can hold: each job's three parameter blocks sit 256 bytes
/// apart (the uniform offset alignment) in `jobs`, read at dynamic offsets.
const MAX_JOBS: usize = 2048;
const JOB_BYTES: u64 = 768;
/// Fixed-point rounds recorded per fill in a one-submit tick, by default
/// (rounds past the fill's standstill cost a gate check and a copy).
pub const TICK_ROUNDS: u32 = 32;
/// Rounds per submit when a fill is run on its own and checked between submits.
const ROUND_BATCH: u32 = 16;
/// Round flags in the control words (react.wgsl's CTL_FLAGS).
const CTL_FLAGS: usize = 1024;

/// The pool as the GPU holds it, built from the dense world.
/// Where the coarse correction's scratch starts in the face scratch, words per block.
const AGG_SCRATCH: usize = 43;

pub struct PoolDiffusion {
    /// The pressure solve's coarse correction: where its hierarchy sits in
    /// the table (`Aggregates::to_words`), its room, and the open-cell masks
    /// it was built from (also on the GPU, at `agg_base + agg_words`, for
    /// `agg_changed` to check against).
    agg_base: usize,
    agg_words: usize,
    agg_key: Vec<u32>,
    /// `agg_key` is the open cells of the state the next one-submit tick
    /// starts from, but for the bricks the CPU edits before it: checked on
    /// the GPU at the end of each such tick (see `agg_after_tick`).
    agg_known: bool,
    /// One-submit ticks after which the open cells had changed (the
    /// hierarchy rebuilt from them, read back), ticks before which the CPU's
    /// edits changed them (rebuilt without a read-back), and ticks run again
    /// because the hierarchy didn't match the cells they started from.
    pub agg_events: [u64; 3],
    /// The daylight (`World::daylight_w_m2`) the substances' stomatal
    /// conductances in `table` were worked out for.
    daylight: i64,
    /// The outside air `table` was last written with (a skipped day's
    /// weather changes it: `fv_core::weather`).
    outside: (fv_core::units::Temperature, fv_core::cell::Cell),
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter_info: wgpu::AdapterInfo,
    pipelines: [wgpu::ComputePipeline; 42],
    bind_group: wgpu::BindGroup,
    /// Every job's parameter blocks (bindings 0, 9 and 10, dynamic offsets).
    jobs: wgpu::Buffer,
    /// The flow's block velocities and pressure as uploaded (copied into
    /// the face scratch when the flow runs: 5 words a block).
    flow_in: wgpu::Buffer,
    pub(crate) state: wgpu::Buffer,
    sides: wgpu::Buffer,
    vel: wgpu::Buffer,
    table: wgpu::Buffer,
    tallies: wgpu::Buffer,
    limits: wgpu::Buffer,
    pub(crate) read: wgpu::Buffer,
    /// Brick b of the world is in slot `slot_of[b]`.
    pub slot_of: Vec<usize>,
    /// Held by the bind group; kept here so its size is visible.
    #[allow(dead_code)]
    faces: wgpu::Buffer,
    pub(crate) slots: usize,
    pub(crate) copy_words: usize,
    pub mode: Mode,
    /// Gas masses as u32 (the compact cell).
    pub compact: bool,
    pub last: Timings,
    /// The kernels' times, ms (two for Workgroup, three for Scratch).
    pub kernel_ms: Vec<f64>,
    /// The copy holding the world as it stands after the last diffusion
    /// phase, and the tick it was for: carrying the same tick starts from
    /// it without uploading the state again.
    resident: Option<(u64, u32)>,
    /// Carrying works out each face once (else each cell works out its own six).
    pub carry_once: bool,
    /// The flame patches' atomic scratch (held by the bind group).
    #[allow(dead_code)]
    aux: wgpu::Buffer,
    /// The flow's parameters for the next flow kernels.
    fp: [u32; 16],
    /// Work out each cell's side on the GPU (else the CPU's are uploaded).
    pub gpu_sides: bool,
    rp: [u32; 16],
    /// Rounds the last flame-reach fill took.
    pub reach_rounds: u32,
    /// Read back only the tallies after diffusion and carrying, and the
    /// whole state only after the reaction. The CPU's world is then stale
    /// between those phases, so set it only when all four (diffusion, the
    /// flow, carrying, reaction) run here, every tick.
    pub lazy: bool,
    /// The copy holding the state the last phase left.
    newest: Option<u32>,
    /// Carrying sub-steps the last `tick` worked out (transport::advect_steps).
    pub last_steps: u32,
    /// Rounds recorded per fill in `tick` (at most a quarter of the flags).
    pub tick_rounds: u32,
}

impl PoolDiffusion {
    pub fn from_world(w: &World, slot_of: Vec<usize>) -> Result<PoolDiffusion, String> { Self::with_mode(w, slot_of, Mode::Workgroup, false) }

    pub fn with_mode(w: &World, slot_of: Vec<usize>, mode: Mode, compact: bool) -> Result<PoolDiffusion, String> {
        let slots = w.bricks();
        assert_eq!(slot_of.len(), slots);
        let instance = crate::instance();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance, force_fallback_adapter: false, compatible_surface: None, ..Default::default()
        })).map_err(|e| format!("no GPU adapter: {e}"))?;
        let info = adapter.get_info();
        let mut limits = wgpu::Limits::default();
        let al = adapter.limits();
        limits.max_storage_buffer_binding_size = al.max_storage_buffer_binding_size;
        limits.max_buffer_size = al.max_buffer_size;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { label: Some("fv-gpu pool"), required_limits: limits, ..Default::default() }))
            .map_err(|e| format!("no GPU device: {e}"))?;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("pool"), source: wgpu::ShaderSource::Wgsl(pool_shader_source().into()) });

        let cells = slots * BRICK_CELLS;
        let copy_words = cells * if compact { COMPACT_STATE_WORDS } else { STATE_WORDS };
        use wgpu::BufferUsages as U;
        let buf = |label: &str, words: usize, usage: wgpu::BufferUsages| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: (words * 4) as u64, usage, mapped_at_creation: false });
        let jobs = device.create_buffer(&wgpu::BufferDescriptor { label: Some("jobs"), size: MAX_JOBS as u64 * JOB_BYTES, usage: U::UNIFORM | U::COPY_DST, mapped_at_creation: false });
        // Two copies of the gas and heat groups, then the solid group.
        let state = buf("state", 2 * copy_words + cells * SOLID_WORDS, U::STORAGE | U::COPY_DST | U::COPY_SRC);
        let sides_b = buf("sides", cells * SIDE_WORDS, U::STORAGE | U::COPY_DST);
        let vel = buf("vel", slots * 3 * (BRICK_CELLS + 64), U::STORAGE | U::COPY_DST);
        // The table, then the coarse correction's hierarchy (`Aggregates::to_words`).
        let table_len = Self::table_words(w, slots, &slot_of).0.len();
        let agg_words = 96 * (cells / 8) + 64;
        let table = buf("table", table_len + agg_words + cells / 8, U::STORAGE | U::COPY_DST);
        // Atomic scratch for the flame patches: 6 words a cell.
        // Then the control words: round flags, the carrying sub-steps, and
        // the blocks whose open cells changed (at the tick's start and end),
        // whether any fat is hot, and per slot whether fat may burn there.
        let aux = buf("acc", cells * 6 + CTL_FLAGS + 4 + slots, U::STORAGE | U::COPY_DST | U::COPY_SRC);
        let lim = buf("limits", cells * 2, U::STORAGE | U::COPY_SRC);
        // The face scratch also holds the flow's block arrays (41 words per
        // block), each block's residual (2) and the coarse correction's
        // levels (x, b, r: at most 18 words per block over three levels).
        let flow_words = w.cells.len() / 8 * (AGG_SCRATCH + 18);
        // The tallies, then one word flagging a gas mass out of the compact range.
        let tallies = buf("tallies", slots * 8 * 16 + 1, U::STORAGE | U::COPY_SRC | U::COPY_DST);
        let faces = buf("faces", (if mode == Mode::Scratch { slots * FACES_PER_SLOT * crate::FLUX_WORDS } else { crate::FLUX_WORDS }).max(flow_words), U::STORAGE | U::COPY_DST | U::COPY_SRC);
        // The read-back: a state copy, the solid group, the tallies, then the
        // flow's block velocities and pressure (5 words a block).
        let flow_in = buf("flow in", 5 * (cells / 8), U::COPY_SRC | U::COPY_DST);
        let read = buf("read", copy_words + cells * SOLID_WORDS + slots * 8 * 16 + 1 + 5 * (cells / 8) + 8, U::MAP_READ | U::COPY_DST);
        let all = [&jobs, &state, &sides_b, &vel, &table, &lim, &tallies, &faces, &aux, &jobs, &jobs];
        // One layout for every kernel: binding 0 uniform, the rest storage
        // (read-only: sides, velocities, table).
        let uni = |b: u32| b == 0 || b >= 9;
        let entries: Vec<wgpu::BindGroupLayoutEntry> = (0..11u32).map(|b| wgpu::BindGroupLayoutEntry {
            binding: b, visibility: wgpu::ShaderStages::COMPUTE, count: None,
            ty: wgpu::BindingType::Buffer {
                ty: if uni(b) { wgpu::BufferBindingType::Uniform } else { wgpu::BufferBindingType::Storage { read_only: b == 4 } },
                has_dynamic_offset: uni(b), min_binding_size: if uni(b) { std::num::NonZeroU64::new(64) } else { None },
            },
        }).collect();
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("pool"), entries: &entries });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("pool"), bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
        let names = ["limits_pass", "apply_pass", "faces_scratch", "limits_scratch", "apply_scratch", "carry_prepare", "carry_apply", "carry_prepare2", "carry_faces", "carry_apply2", "react_main",
            "flow_gather", "flow_carried", "flow_forced", "flow_div", "flow_pressure", "flow_project", "sides_main", "reach_init", "reach_round", "brick_hash_main",
            "label_init", "label_round", "release_sum", "dstar_root", "eddy_scale", "flow_vel", "cfl_steps", "fill_settle", "flow_mask", "flow_area", "flow_balance", "flow_expose_init", "flow_expose_round",
            "agg_r0", "agg_restrict", "agg_sor", "agg_resid", "agg_prolong", "agg_apply", "agg_changed", "beside_main"];
        let pipelines = names.map(|e| device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(e), layout: Some(&layout), module: &module, entry_point: Some(e), compilation_options: Default::default(), cache: None }));
        let bge: Vec<wgpu::BindGroupEntry> = (0..11).map(|b| wgpu::BindGroupEntry { binding: b as u32, resource: if uni(b as u32) {
            wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: all[b], offset: 0, size: std::num::NonZeroU64::new(64) })
        } else { all[b].as_entire_binding() } }).collect();
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("pool"), layout: &bgl, entries: &bge });
        let mut p = PoolDiffusion { device, queue, adapter_info: info, pipelines, bind_group, jobs, flow_in, state, sides: sides_b, vel, table, tallies, limits: lim.clone(), faces, read, slot_of, slots, copy_words, mode, compact, last: Timings::default(), kernel_ms: Vec::new(), resident: None, carry_once: true, aux, fp: [0; 16], gpu_sides: true, rp: [0; 16], reach_rounds: 0, lazy: false, newest: None, last_steps: 0, tick_rounds: TICK_ROUNDS, agg_base: table_len, agg_words, agg_key: Vec::new(), agg_known: false, agg_events: [0; 3], daylight: 0, outside: (fv_core::units::Temperature(0), Default::default()) };
        p.write_table(w);
        Ok(p)
    }

    /// The 26-neighbour slot table, the outside cell, then the substances
    /// and the reaction's tables. (In a sparse world the slot table is
    /// rebuilt at each regrid, in brick-key order.)
    fn write_table(&mut self, w: &World) {
        let (words, mut rp) = Self::table_words(w, self.slots, &self.slot_of);
        rp[9] = (2 * self.copy_words) as u32;
        self.queue.write_buffer(&self.table, 0, bytemuck::cast_slice(&words));
        self.rp = rp;
        self.daylight = w.daylight_w_m2;
        self.outside = (w.ambient, w.outside_air);
    }

    /// What `table` holds that the world can change between ticks: the
    /// daylight's conductances and the air outside.
    pub(crate) fn sync_outside(&mut self, w: &World) {
        self.sync_daylight(w);
        let now = (w.ambient, w.outside_air);
        if now == self.outside { return }
        self.queue.write_buffer(&self.table, (self.slots * 26 * 4) as u64, bytemuck::cast_slice(&Self::outside_words(w)));
        self.outside = now;
    }

    /// The outside cell as every kernel reads it: the cell, then its side.
    fn outside_words(w: &World) -> Vec<u32> {
        let mut words = Vec::new();
        crate::pack_cell(&mut words, &w.outside_air);
        pack_side(&mut words, &side(&w.outside_air, &w.subs, w.ambient));
        words
    }

    /// Each substance's stomatal conductance in `table` (its word 15) for
    /// the world's daylight now, rewritten when the daylight has changed
    /// (`chem::stomatal_um_s`, worked out here once per substance).
    pub(crate) fn sync_daylight(&mut self, w: &World) {
        if w.daylight_w_m2 == self.daylight { return }
        // Only the rows the table was built with: substances added to the
        // world since (fv-rot adds some) have none, and the words after the
        // last row are the next table's.
        let rows = (self.rp[1] - self.rp[0]) as usize / SUB_WORDS;
        for (i, s) in w.subs.iter().take(rows).enumerate() {
            let at = (self.rp[0] as usize + i * SUB_WORDS + 16) * 4;
            self.queue.write_buffer(&self.table, at as u64, bytemuck::cast_slice(&[Self::stomatal_word(s, w.daylight_w_m2)]));
        }
        self.daylight = w.daylight_w_m2;
    }

    fn stomatal_word(s: &fv_core::substance::Substance, daylight: i64) -> u32 {
        u32::try_from(fv_core::chem::stomatal_um_s(s.stomata, daylight)).expect("a stomatal conductance fits a word")
    }

    fn table_words(w: &World, slots: usize, slot_of: &[usize]) -> (Vec<u32>, [u32; 16]) {
        let mut t = vec![NONE_SLOT; slots * 26];
        let steps = neighbour_steps();
        for b in 0..slots {
            let (bx, by, bz) = (b % w.bx, b / w.bx % w.by, b / (w.bx * w.by));
            for (k, d) in steps.iter().enumerate() {
                let (x, y, z) = (bx as i64 + d[0], by as i64 + d[1], bz as i64 + d[2]);
                if x >= 0 && y >= 0 && z >= 0 && (x as usize) < w.bx && (y as usize) < w.by && (z as usize) < w.bz {
                    let nb = (z as usize * w.by + y as usize) * w.bx + x as usize;
                    t[slot_of[b] * 26 + k] = slot_of[nb] as u32;
                }
            }
        }
        let mut words = t;
        words.extend(Self::outside_words(w));
        let p64 = |v: &mut Vec<u32>, x: i64| { v.push(x as u32); v.push((x as u64 >> 32) as u32) };
        let mut rp = [0u32; 16];
        rp[0] = words.len() as u32;
        for s in &w.subs {
            let start = words.len();
            p64(&mut words, s.full_mass.0); p64(&mut words, s.porosity.0 as i64); words.push(s.permeable as u32 | (s.hide.present() as u32) << 1);
            p64(&mut words, s.surface_per_volume); p64(&mut words, s.composition[0]); p64(&mut words, s.specific_heat.0);
            p64(&mut words, s.conductivity); p64(&mut words, s.volatile_chemical.0);
            // Fat's oxygen and CO₂ as it turns to gas, ‰ (16 bits each).
            let [take, give] = s.vapour_burn;
            assert!((0..1 << 16).contains(&take) && (0..1 << 16).contains(&give), "vapour_burn fits 16 bits");
            words.push(take as u32 | (give as u32) << 16);
            // (Word 16.) Living leaves' stomata: the conductance now, µm/s (rewritten
            // as the daylight changes: `sync_daylight`), and the tissue
            // water they hold back, ‰ of dry mass (zero: no stomata).
            words.push(Self::stomatal_word(s, w.daylight_w_m2));
            words.push(if s.stomata.present() { u32::try_from(s.typical_moisture).unwrap() } else { 0 });
            words.resize(start + SUB_WORDS, 0);
        }
        let t = fv_core::tables::tables();
        rp[1] = words.len() as u32;
        words.extend(t.heating_permille.iter().map(|&v| u32::try_from(v).unwrap()));
        for (k, table) in [&t.pyrolysis, &t.char_burn, &t.gas_burn, &t.soot_burn].into_iter().enumerate() {
            rp[2 + k] = words.len() as u32;
            for f in table { p64(&mut words, f.0 as i64) }
        }
        rp[6] = words.len() as u32;
        for &v in &t.saturated_ug_per_l { p64(&mut words, v) }
        rp[7] = words.len() as u32;
        for (sigma, row) in &t.surface_g { p64(&mut words, *sigma); words.extend(row.iter().copied()) }
        rp[8] = t.surface_g.len() as u32;
        // The brick → slot map (the flow's blocks and the brick hashes), and
        // the flame patches' mixing and D* tables.
        rp[12] = words.len() as u32;
        words.extend(slot_of.iter().map(|&s| s as u32));
        rp[13] = words.len() as u32;
        for f in &t.mixing_by_cm { p64(&mut words, f.0 as i64) }
        rp[14] = words.len() as u32;
        for &q in &t.dstar_q_uw { p64(&mut words, q) }
        // Right after it (react.wgsl's `eddy_us`): an eddy's turnover time, µs, per cm.
        for &us in &t.eddy_us_by_cm { p64(&mut words, us) }
        (words, rp)
    }

    pub(crate) fn gas_words(&self) -> usize { if self.compact { 1 } else { 2 } }
    pub(crate) fn heat_base(&self) -> usize { self.slots * BRICK_CELLS * GASES * self.gas_words() }

    /// The state as one copy's words: field groups struct-of-arrays per slot.
    fn pack_state(&self, w: &World) -> Vec<u32> {
        let mut state = vec![0u32; self.copy_words];
        let (gw, heat_base) = (self.gas_words(), self.heat_base());
        let put = |v: &mut [u32], o: usize, x: i64| { v[o] = x as u32; v[o + 1] = (x as u64 >> 32) as u32 };
        for b in 0..self.slots {
            let s = self.slot_of[b];
            for l in 0..BRICK_CELLS {
                let c = &w.cells[b * BRICK_CELLS + l];
                for k in 0..GASES {
                    let o = gw * ((s * GASES + k) * BRICK_CELLS + l);
                    if self.compact { state[o] = u32::try_from(c.gas[k].0).expect("a gas mass outside the compact cell's u32 range") } else { put(&mut state, o, c.gas[k].0) }
                }
                for (f, e) in [c.energy, c.solid_energy, c.skin].into_iter().enumerate() { put(&mut state, heat_base + 2 * ((s * 3 + f) * BRICK_CELLS + l), e.0) }
            }
        }
        state
    }

    /// The solid group (single copy): per slot, 14 fields × 512 cells.
    fn pack_solid(&self, w: &World) -> Vec<u32> {
        let mut v = vec![0u32; self.slots * BRICK_CELLS * SOLID_WORDS];
        for b in 0..self.slots {
            let s = self.slot_of[b];
            for l in 0..BRICK_CELLS {
                let c = &w.cells[b * BRICK_CELLS + l];
                let mut put = |f: usize, x: u32| v[(s * SOLID_WORDS + f) * BRICK_CELLS + l] = x;
                put(0, c.substance as u32 | (c.bonds as u32) << 8 | (c.front as u32) << 16);
                put(1, c.marks() as u32);
                for (j, x) in [c.solid[0].0, c.solid[1].0, c.solid[2].0, c.water.0, c.nuclear.0, c.flame.0].into_iter().enumerate() {
                    put(2 + 2 * j, x as u32);
                    put(3 + 2 * j, (x as u64 >> 32) as u32);
                }
            }
        }
        v
    }

    fn pack_sides(&self, w: &World) -> Vec<u32> {
        let ss = sides(w);
        let mut sv = vec![0u32; self.slots * BRICK_CELLS * SIDE_WORDS];
        let mut one = Vec::with_capacity(SIDE_WORDS);
        for b in 0..self.slots {
            for l in 0..BRICK_CELLS {
                one.clear();
                pack_side(&mut one, &ss[b * BRICK_CELLS + l]);
                sv[(self.slot_of[b] * BRICK_CELLS + l) * SIDE_WORDS..][..SIDE_WORDS].copy_from_slice(&one);
            }
        }
        sv
    }

    /// Face velocities: each cell's three + faces, then each slot's lower
    /// boundary faces (read only where no brick lies below).
    fn pack_vel(&self, w: &World, vel: &dyn FaceVelocity) -> Vec<i32> {
        // (A flow's faces as carrying reads them: balanced inside partly open blocks.)
        let cv = fv_core::transport::CellVelocity::new(w, vel);
        let vel: &dyn FaceVelocity = &cv;
        let mut vv = vec![0i32; self.slots * 3 * (BRICK_CELLS + 64)];
        let vlow = self.slots * 3 * BRICK_CELLS;
        let c32 = |v: i64| i32::try_from(v).expect("face velocity fits in i32");
        for b in 0..self.slots {
            let s = self.slot_of[b];
            let (ox, oy, oz) = w.brick_origin(b);
            for l in 0..BRICK_CELLS {
                let (lx, ly, lz) = World::local_xyz(l);
                let (x, y, z) = ((ox + lx) as i64, (oy + ly) as i64, (oz + lz) as i64);
                for a in 0..3 { vv[(s * 3 + a) * BRICK_CELLS + l] = c32(vel.face(x, y, z, a)) }
                for a in 0..3 {
                    if [lx, ly, lz][a] != 0 { continue }
                    let j = match a { 0 => ly + B * lz, 1 => lx + B * lz, _ => lx + B * ly };
                    let mut q = [x, y, z];
                    q[a] -= 1;
                    vv[vlow + (s * 3 + a) * 64 + j] = c32(vel.face(q[0], q[1], q[2], a));
                }
            }
        }
        vv
    }

    fn params(&self, w: &World, in_copy: u32, steps: i64, accumulate: bool) -> [u32; 16] {
        let tiles = (self.slots * 8) as u32;
        let ot = w.outside_air.gas_temperature().0;
        [self.slots as u32, in_copy, 1 - in_copy, self.copy_words as u32, self.heat_base() as u32, (self.slots * 3 * BRICK_CELLS) as u32, (self.slots * 26) as u32,
            w.ambient.0 as u32, (w.ambient.0 as u64 >> 32) as u32, tiles.min(65_535), self.compact as u32, (self.slots * 8 * 16) as u32,
            steps as u32, ot as u32, (ot as u64 >> 32) as u32, accumulate as u32]
    }

    fn pool_groups(&self) -> (u32, u32) {
        let tiles = (self.slots * 8) as u32;
        let tiles_x = tiles.min(65_535);
        (tiles_x, tiles.div_ceil(tiles_x))
    }

    /// A pool kernel with this pool's workgroups and the current reaction and flow parameters.
    fn job(&self, k: usize, p: [u32; 16]) -> Job { Job { k, p, rp: self.rp, fp: self.fp, groups: self.pool_groups() } }

    fn buf(&self, b: Buf) -> &wgpu::Buffer {
        match b { Buf::State => &self.state, Buf::Tallies => &self.tallies, Buf::Faces => &self.faces, Buf::Limits => &self.limits, Buf::Acc => &self.aux, Buf::Read => &self.read, Buf::FlowIn => &self.flow_in }
    }

    /// Records the items into one command buffer and submits it (not waited for).
    fn submit(&mut self, items: &[Item]) {
        let mut enc = self.device.create_command_encoder(&Default::default());
        self.encode(&mut enc, items);
        self.queue.submit([enc.finish()]);
    }

    /// Records the items into `enc` (their parameter blocks are written
    /// now: one `encode` per submit).
    pub(crate) fn encode(&mut self, enc: &mut wgpu::CommandEncoder, items: &[Item]) {
        let n = items.iter().filter(|i| matches!(i, Item::Run(_))).count();
        assert!(n <= MAX_JOBS, "{n} jobs in one submit (at most {MAX_JOBS})");
        let mut blocks = vec![0u32; n * JOB_BYTES as usize / 4];
        let mut at = 0;
        for it in items { if let Item::Run(j) = it {
            let o = at * JOB_BYTES as usize / 4;
            blocks[o..o + 16].copy_from_slice(&j.p);
            blocks[o + 64..o + 80].copy_from_slice(&j.rp);
            blocks[o + 128..o + 144].copy_from_slice(&j.fp);
            at += 1;
        }}
        if n > 0 { self.queue.write_buffer(&self.jobs, 0, bytemuck::cast_slice(&blocks)); }
        let mut k = 0usize;
        let mut i = 0;
        while i < items.len() {
            match &items[i] {
                Item::Run(_) => {
                    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("pool"), timestamp_writes: None });
                    pass.set_bind_group(0, &self.bind_group, &[0, 256, 512]);
                    while let Some(Item::Run(j)) = items.get(i) {
                        let o = (k as u64 * JOB_BYTES) as u32;
                        pass.set_pipeline(&self.pipelines[j.k]);
                        pass.set_bind_group(0, &self.bind_group, &[o, o + 256, o + 512]);
                        pass.dispatch_workgroups(j.groups.0, j.groups.1, 1);
                        k += 1;
                        i += 1;
                    }
                    continue;
                }
                Item::Copy(a, ao, b, bo, words) => enc.copy_buffer_to_buffer(self.buf(*a), (*ao * 4) as u64, self.buf(*b), (*bo * 4) as u64, (*words * 4) as u64),
                Item::Clear(b, o, words) => enc.clear_buffer(self.buf(*b), (*o * 4) as u64, Some((*words * 4) as u64)),
            }
            i += 1;
        }
    }

    /// Runs kernels in order, each with its own parameters, in one submit,
    /// waited for (its time is one entry of `kernel_ms`).
    fn run(&mut self, jobs: &[(usize, [u32; 16])]) {
        let items: Vec<Item> = jobs.iter().map(|&(k, p)| Item::Run(self.job(k, p))).collect();
        self.run_items(&items)
    }

    /// [`PoolDiffusion::run`] for items already made.
    fn run_items(&mut self, items: &[Item]) {
        let t0 = Instant::now();
        self.submit(items);
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU poll");
        self.kernel_ms.push(ms(t0));
    }

    /// Maps the first `words` of the read-back buffer and copies them out.
    pub(crate) fn read_words(&self, words: usize) -> Vec<u32> {
        let slice = self.read.slice(..(words * 4) as u64);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map readback"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU poll");
        let data: Vec<u32> = bytemuck::cast_slice(&slice.get_mapped_range().expect("mapped")).to_vec();
        self.read.unmap();
        data
    }

    fn ctl(&self) -> usize { self.slots * BRICK_CELLS * 6 }

    pub(crate) fn wait(&self) {
        self.queue.submit([]);
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU poll");
    }

    /// Reads back copy `copy` and the tallies, and writes them into the world
    /// as `World::run_phase` would (the tallies are added).
    /// After diffusion or carrying: the state (unless lazy) and the tallies.
    fn read_into(&mut self, w: &mut World, copy: u32, t: &mut Timings) {
        if self.lazy { self.read_tallies(w, t) } else { self.read_back(w, copy, t, true, false) }
    }

    /// Only the tallies (added to the world's) and the compact-range flag.
    fn read_tallies(&mut self, w: &mut World, t: &mut Timings) {
        let t0 = Instant::now();
        let words = self.slots * 8 * 16 + 1;
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&self.tallies, 0, &self.read, 0, (words * 4) as u64);
        self.queue.submit([enc.finish()]);
        let slice = self.read.slice(..(words * 4) as u64);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map readback"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU poll");
        let data: Vec<u32> = bytemuck::cast_slice(&slice.get_mapped_range().expect("mapped")).to_vec();
        self.read.unmap();
        t.readback += ms(t0);
        assert_eq!(data[self.slots * 8 * 16], 0, "a gas mass left the compact cell's u32 range");
        let get = |o: usize| (data[o] as u64 | (data[o + 1] as u64) << 32) as i64;
        for b in 0..self.slots {
            let s = self.slot_of[b];
            let mut tally = fv_core::world::Tally::default();
            for tile in 0..8 {
                let o = (s * 8 + tile) * 16;
                tally.energy_in += get(o);
                for k in 0..GASES { tally.gas_in[k] += get(o + 2 + 2 * k) }
            }
            w.tallies[b].add(&tally);
        }
    }

    /// Reads back copy `copy`, the tallies (added to the world's when
    /// `tallies`), and when `solid` the solid group too.
    fn read_back(&mut self, w: &mut World, copy: u32, t: &mut Timings, tallies: bool, solid: bool) {
        let t0 = Instant::now();
        let solid_words = self.slots * BRICK_CELLS * SOLID_WORDS;
        let tb = self.copy_words + solid_words;
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&self.state, (copy as usize * self.copy_words * 4) as u64, &self.read, 0, (self.copy_words * 4) as u64);
        if solid { enc.copy_buffer_to_buffer(&self.state, (2 * self.copy_words * 4) as u64, &self.read, (self.copy_words * 4) as u64, (solid_words * 4) as u64); }
        enc.copy_buffer_to_buffer(&self.tallies, 0, &self.read, (tb * 4) as u64, ((self.slots * 8 * 16 + 1) * 4) as u64);
        self.queue.submit([enc.finish()]);
        let slice = self.read.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map readback"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU poll");
        let data: Vec<u32> = bytemuck::cast_slice(&slice.get_mapped_range().expect("mapped")).to_vec();
        self.read.unmap();
        t.readback += ms(t0);
        self.unpack_state(w, &data, t, tallies, solid);
    }

    /// The state as read back (a copy, the solid group, the tallies, laid
    /// out as `read_back` copies them) into the world.
    pub(crate) fn unpack_state(&mut self, w: &mut World, data: &[u32], t: &mut Timings, tallies: bool, solid: bool) {
        let tb = self.copy_words + self.slots * BRICK_CELLS * SOLID_WORDS;
        let t0 = Instant::now();
        let (gw, heat_base) = (self.gas_words(), self.heat_base());
        let get = |o: usize| (data[o] as u64 | (data[o + 1] as u64) << 32) as i64;
        assert_eq!(data[tb + self.slots * 8 * 16], 0, "a gas mass left the compact cell's u32 range");
        let mut next = core::mem::take(&mut w.next);
        for b in 0..self.slots {
            let s = self.slot_of[b];
            for l in 0..BRICK_CELLS {
                let mut c = w.cells[b * BRICK_CELLS + l];
                for k in 0..GASES {
                    let o = gw * ((s * GASES + k) * BRICK_CELLS + l);
                    c.gas[k].0 = if self.compact { data[o] as i64 } else { get(o) };
                }
                c.energy.0 = get(heat_base + 2 * (s * 3 * BRICK_CELLS + l));
                c.solid_energy.0 = get(heat_base + 2 * ((s * 3 + 1) * BRICK_CELLS + l));
                c.skin.0 = get(heat_base + 2 * ((s * 3 + 2) * BRICK_CELLS + l));
                if solid {
                    let f = |k: usize| data[self.copy_words + (s * SOLID_WORDS + k) * BRICK_CELLS + l];
                    let f64_ = |k: usize| (f(k) as u64 | (f(k + 1) as u64) << 32) as i64;
                    let meta = f(0);
                    c.substance = meta as u8; c.bonds = (meta >> 8) as u8; c.front = (meta >> 16) as u16;
                    c.set_marks(f(1) as u8);
                    for j in 0..3 { c.solid[j].0 = f64_(2 + 2 * j) }
                    c.water.0 = f64_(8); c.nuclear.0 = f64_(10); c.flame.0 = f64_(12);
                }
                next[b * BRICK_CELLS + l] = c;
            }
            if !tallies { continue }
            let mut tally = fv_core::world::Tally::default();
            for tile in 0..8 {
                let o = tb + ((s * 8 + tile) * 16);
                tally.energy_in += get(o);
                for k in 0..GASES { tally.gas_in[k] += get(o + 2 + 2 * k) }
            }
            w.tallies[b].add(&tally);
        }
        core::mem::swap(&mut w.cells, &mut next);
        w.next = next;
        t.unpack += ms(t0);
    }

    /// Uploads the state (into copy 0) and the sides.
    pub(crate) fn upload(&mut self, w: &World, t: &mut Timings) {
        self.sync_outside(w);
        let t0 = Instant::now();
        let state = self.pack_state(w);
        let solid = self.pack_solid(w);
        let sv = if self.gpu_sides && self.mode == Mode::Scratch { Vec::new() } else { self.pack_sides(w) };
        t.prepare += ms(t0);
        let t0 = Instant::now();
        self.queue.write_buffer(&self.state, 0, bytemuck::cast_slice(&state));
        self.queue.write_buffer(&self.state, (2 * self.copy_words * 4) as u64, bytemuck::cast_slice(&solid));
        if !sv.is_empty() { self.queue.write_buffer(&self.sides, 0, bytemuck::cast_slice(&sv)) }
        self.wait();
        t.upload += ms(t0);
    }

    fn upload_vel(&mut self, w: &World, vel: &dyn FaceVelocity, t: &mut Timings) {
        let t0 = Instant::now();
        let vv = self.pack_vel(w, vel);
        t.prepare += ms(t0);
        let t0 = Instant::now();
        self.queue.write_buffer(&self.vel, 0, bytemuck::cast_slice(&vv));
        self.queue.write_buffer(&self.tallies, (self.slots * 8 * 16 * 4) as u64, bytemuck::cast_slice(&[0u32]));
        self.wait();
        t.upload += ms(t0);
    }

    /// The reaction, and before it, where fat may be anywhere
    /// (`World::fat_bricks`), what each cell shows its neighbours for it.
    fn react_items(&self, w: &World, p: [u32; 16]) -> Vec<Item> {
        let near = fv_core::chem::bricks_near_fat(w);
        let fat = !near.is_empty();
        if fat {
            let mut flags = vec![0u32; self.slots];
            for (b, &n) in near.iter().enumerate() { flags[self.slot_of[b]] = n as u32 }
            self.queue.write_buffer(&self.aux, ((self.ctl() + CTL_FLAGS + 4) * 4) as u64, bytemuck::cast_slice(&flags));
        }
        let mut react = self.job(10, p);
        react.rp[10] = fat as u32;
        let mut items = if fat { vec![Item::Clear(Buf::Acc, self.ctl() + CTL_FLAGS + 3, 1), Item::Run(self.job(41, p))] } else { Vec::new() };
        items.push(Item::Run(react));
        items
    }

    /// `chem::flame_reach` on the GPU, from copy `copy`: seeds, then rounds of
    /// propagation (each tile to a standstill) until no tile changes, then
    /// each flame patch's eddy size. Leaves each cell's eddy size where
    /// sides_main and react_main read it. Rounds go in batches, the flag
    /// checked once a batch.
    fn reach(&mut self, w: &World, copy: u32, t: &mut Timings) {
        let t0 = Instant::now();
        let p = self.params(w, copy, 1, false);
        self.run(&[(18, p)]);
        let rounds = self.rounds_until_still(w, copy, 19, p, false);
        // The last round wrote word 1 − its input.
        self.rp[11] = 1 - (rounds - 1) % 2;
        self.reach_rounds = rounds;
        // Each flame patch's eddy size: labels, the release forecast at a
        // cell's mixing and at its first D*, then each cell's scale.
        let p1 = self.params(w, copy, 1, true);
        self.run(&[(21, p)]);
        let lr = self.rounds_until_still(w, copy, 22, p, true);
        self.rp[15] = 1 - (lr - 1) % 2;
        self.run(&[(23, p), (24, p), (23, p1), (24, p1), (25, p)]);
        // The scale went into the other word.
        self.rp[11] = 1 - self.rp[11];
        t.compute += ms(t0);
    }

    /// Round `round` of a fill (kernel `k`), its flag in slot `slot`.
    fn round_job(&self, k: usize, p: [u32; 16], round: u32, slot: usize) -> Item {
        let mut p = p;
        p[12] = slot as u32;
        let mut j = self.job(k, p);
        j.rp[10] = round;
        Item::Run(j)
    }

    /// The settle after a fill of `rounds` rounds with flags from `slot` (see react.wgsl's fill_settle).
    fn settle_job(&self, w: &World, copy: u32, rounds: u32, slot: usize, labels: bool) -> Item {
        let mut p = self.params(w, copy, 1, labels);
        p[12] = slot as u32;
        let mut j = self.job(28, p);
        j.rp[10] = rounds;
        Item::Run(j)
    }

    /// Runs a fill's rounds in batches until a round changes nothing; the
    /// rounds recorded (the settle leaves the result where that count's
    /// parity says).
    fn rounds_until_still(&mut self, w: &World, copy: u32, k: usize, p: [u32; 16], labels: bool) -> u32 {
        let ctl = self.ctl();
        let mut round = 0u32;
        loop {
            let mut items = Vec::new();
            if round == 0 { items.push(Item::Clear(Buf::Acc, ctl, CTL_FLAGS)) }
            for _ in 0..ROUND_BATCH {
                assert!((round as usize) < CTL_FLAGS, "a fill took more than {CTL_FLAGS} rounds");
                items.push(self.round_job(k, p, round, round as usize));
                round += 1;
            }
            items.push(self.settle_job(w, copy, round, 0, labels));
            items.push(Item::Copy(Buf::Acc, ctl + round as usize - 1, Buf::Read, 0, 1));
            self.submit(&items);
            if self.read_words(1)[0] == 0 { return round }
        }
    }

    /// The whole flame reach for one submit: `TICK_ROUNDS` rounds for each of
    /// its two fills, flags from `slot` on (the two fills' last flags, which
    /// must be clear, are slots `slot + TICK_ROUNDS − 1` and `slot + 2·TICK_ROUNDS − 1`).
    /// Sets rp as `reach` leaves it.
    fn reach_items(&mut self, w: &World, copy: u32, slot: usize, items: &mut Vec<Item>) {
        let p = self.params(w, copy, 1, false);
        let p1 = self.params(w, copy, 1, true);
        let r = self.tick_rounds;
        items.push(Item::Run(self.job(18, p)));
        for i in 0..r { items.push(self.round_job(19, p, i, slot + i as usize)) }
        items.push(self.settle_job(w, copy, r, slot, false));
        self.rp[11] = 1 - (r - 1) % 2;
        items.push(Item::Run(self.job(21, p)));
        for i in 0..r { items.push(self.round_job(22, p, i, slot + (r + i) as usize)) }
        items.push(self.settle_job(w, copy, r, slot + r as usize, true));
        self.rp[15] = 1 - (r - 1) % 2;
        for (k, q) in [(23, p), (24, p), (23, p1), (24, p1), (25, p)] { items.push(Item::Run(self.job(k, q))) }
        self.rp[11] = 1 - self.rp[11];
    }

    /// `chem::flame_reach` worked out on the GPU from `w` (uploaded), as one
    /// flag per cell in world order: for checking against the CPU's.
    pub fn flame_reach(&mut self, w: &World) -> Vec<u32> {
        let mut t = Timings::default();
        self.upload(w, &mut t);
        self.resident = None;
        self.reach(w, 0, &mut t);
        let words = self.slots * BRICK_CELLS * 2;
        self.submit(&[Item::Copy(Buf::Limits, 0, Buf::Read, 0, words)]);
        let data = self.read_words(words);
        let word = self.rp[11] as usize;
        (0..w.cells.len()).map(|i| {
            let c = self.slot_of[i / BRICK_CELLS] * BRICK_CELLS + i % BRICK_CELLS;
            data[2 * c + word]
        }).collect()
    }

    /// Each brick's hash (`World::brick_hash`) worked out on the GPU from the
    /// state the last phase left there: only 8 bytes a brick come back.
    pub fn brick_hashes(&mut self, w: &World) -> Vec<u64> {
        let copy = self.newest.expect("a phase has run");
        let p = self.params(w, copy, 1, false);
        let mut job = self.job(20, p);
        job.groups = ((self.slots as u32).div_ceil(64), 1);
        self.submit(&[Item::Run(job), Item::Copy(Buf::Tallies, 0, Buf::Read, 0, self.slots * 2)]);
        let words = self.read_words(self.slots * 2);
        let data: Vec<u64> = bytemuck::cast_slice(&words).to_vec();
        data
    }

    /// One diffusion phase: leaves `w` exactly as `transport::diffuse` would.
    /// The result stays on the GPU for carrying in the same tick.
    pub fn diffuse(&mut self, w: &mut World, vel: &dyn FaceVelocity) {
        let mut t = Timings::default();
        self.kernel_ms.clear();
        self.upload(w, &mut t);
        self.upload_vel(w, vel, &mut t);
        let p = self.params(w, 0, 1, false);
        let mut jobs: Vec<(usize, [u32; 16])> = if self.mode == Mode::Scratch { vec![(2, p), (3, p), (4, p)] } else { vec![(0, p), (1, p)] };
        if self.gpu_sides && self.mode == Mode::Scratch {
            self.reach(w, 0, &mut t);
            jobs.insert(0, (17, p));
        }
        self.run(&jobs);
        t.compute = self.kernel_ms.iter().sum();
        self.read_into(w, 1, &mut t);
        self.resident = Some((w.tick, 1));
        self.last = t;
    }

    /// Carrying (`transport::advect`) in `steps` sub-steps: leaves `w`
    /// exactly as `advect` would. If this tick's diffusion ran here, it
    /// starts from the state already on the GPU: only the new face
    /// velocities go up. (Needs the face-scratch mode: its scratch holds
    /// the outflow totals.)
    pub fn advect(&mut self, w: &mut World, vel: &dyn FaceVelocity, steps: i64) {
        assert_eq!(self.mode, Mode::Scratch, "carrying runs on the face-scratch pool");
        let mut t = Timings::default();
        self.kernel_ms.clear();
        let mut cur = match self.resident.take() {
            Some((tick, copy)) if tick == w.tick => copy,
            _ => { self.upload(w, &mut t); 0 }
        };
        self.upload_vel(w, vel, &mut t);
        let mut jobs = Vec::new();
        for i in 0..steps {
            let p = self.params(w, cur, steps, i > 0);
            if self.carry_once { jobs.push((7, p)); jobs.push((8, p)); jobs.push((9, p)) } else { jobs.push((5, p)); jobs.push((6, p)) }
            cur = 1 - cur;
        }
        self.run(&jobs);
        t.compute = self.kernel_ms.iter().sum();
        self.read_into(w, cur, &mut t);
        self.resident = Some((w.tick, cur));
        self.last = t;
    }

    /// One tick of the flow (`Flow::step`): leaves `flow` exactly as it
    /// would. Reads the cells this tick's diffusion left on the GPU (or
    /// uploads them); the flow's block velocities go up and come back
    /// (12 B a block), so `Flow` stays the copy the CPU phases read.
    pub fn flow_step(&mut self, w: &World, flow: &mut fv_core::flow::Flow) {
        assert_eq!(self.mode, Mode::Scratch, "the flow runs on the face-scratch pool");
        let mut t = Timings::default();
        self.kernel_ms.clear();
        let cur = match self.resident {
            Some((tick, copy)) if tick == w.tick => copy,
            _ => { self.upload(w, &mut t); self.resident = Some((w.tick, 0)); 0 }
        };
        self.prepare_agg(w, flow, cur);
        let t0 = Instant::now();
        let mut items = Vec::new();
        self.flow_items(w, flow, cur, &mut items);
        let nb = flow.vel.len();
        items.push(Item::Copy(Buf::Faces, 3 * nb, Buf::Read, 0, 3 * nb));
        items.push(Item::Copy(Buf::Faces, 21 * nb, Buf::Read, 3 * nb, 2 * nb));
        t.upload = ms(t0);
        let t0 = Instant::now();
        self.submit(&items);
        self.wait();
        t.compute = ms(t0);
        self.kernel_ms.push(t.compute);
        let t0 = Instant::now();
        let raw = self.read_words(5 * nb);
        Self::unpack_flow(&raw, flow);
        t.readback = ms(t0);
        self.last = t;
    }

    /// The flow parameters for this tick (`p_in`: the pressure word read).
    fn flow_params(w: &World, flow: &fv_core::flow::Flow, p_in: u32) -> [u32; 16] {
        let tick3 = w.tick / 3;
        [flow.cx as u32, flow.cy as u32, flow.cz as u32, flow.vel.len() as u32, flow.wind[0] as i32 as u32, flow.wind[1] as i32 as u32, w.bx as u32, w.by as u32,
         w.seed as u32, (w.seed >> 32) as u32, tick3 as u32, (tick3 >> 32) as u32, 0, p_in, 0, 0]
    }

    /// `flow`'s block velocities and last pressure, into `flow_in` (written
    /// at the next submit's start; copied into the face scratch by the items).
    fn upload_flow(&mut self, flow: &mut fv_core::flow::Flow) {
        let nb = flow.vel.len();
        if flow.pressure.len() != nb { flow.pressure = vec![0; nb] }
        let vel: Vec<i32> = flow.vel.iter().flat_map(|v| v.iter().copied()).collect();
        self.queue.write_buffer(&self.flow_in, 0, bytemuck::cast_slice(&vel));
        self.queue.write_buffer(&self.flow_in, (3 * nb * 4) as u64, bytemuck::cast_slice(&flow.pressure));
    }

    /// The coarse correction's hierarchy for this tick: the blocks' open
    /// cells from state copy `cur` (read back, waited for), and, if they
    /// changed, the hierarchy rebuilt from them as `Flow::step` builds it
    /// and uploaded. (For the phase-by-phase paths; a one-submit tick
    /// checks on the GPU instead, `prepare_agg_tick`.)
    pub(crate) fn prepare_agg(&mut self, w: &World, flow: &fv_core::flow::Flow, cur: u32) {
        let nb = flow.vel.len();
        let p = self.params(w, cur, 1, false);
        let items = [Item::Run(Job { k: 29, p, rp: self.rp, fp: Self::flow_params(w, flow, 0), groups: ((nb as u32).div_ceil(64), 1) }), Item::Copy(Buf::Faces, 14 * nb, Buf::Read, 0, nb)];
        self.submit(&items);
        self.wait();
        let masks = self.read_words(nb);
        self.agg_known = false;
        if masks != self.agg_key { self.set_agg(masks, flow) }
    }

    /// The hierarchy built from the blocks' open cells `masks`, and `masks`
    /// as its key, uploaded (written at the next submit's start).
    fn set_agg(&mut self, masks: Vec<u32>, flow: &fv_core::flow::Flow) {
        let nb = flow.vel.len();
        let m64: Vec<u64> = masks.iter().map(|&m| m as u64).collect();
        let agg = fv_core::flow::aggregates_of(&m64, [flow.cx, flow.cy, flow.cz]);
        assert!(AGG_SCRATCH * nb + agg.scratch_words() <= nb * (AGG_SCRATCH + 18), "the coarse correction's scratch fits");
        let words = agg.to_words((AGG_SCRATCH * nb) as u32);
        assert!(words.len() <= self.agg_words, "the coarse correction's hierarchy fits");
        self.queue.write_buffer(&self.table, (self.agg_base * 4) as u64, bytemuck::cast_slice(&words));
        self.queue.write_buffer(&self.table, ((self.agg_base + self.agg_words) * 4) as u64, bytemuck::cast_slice(&masks));
        self.agg_key = masks;
    }

    /// The hierarchy for a one-submit tick, without waiting for the GPU:
    /// the last tick's end left `agg_key` matching the state (checked on
    /// the GPU, `agg_after_tick`), so only the bricks the CPU has edited
    /// since (`edited`, whose cells in `w` are current) are looked at here,
    /// and the hierarchy is rebuilt if their blocks' open cells changed.
    /// Otherwise (the first tick, or after one run phase by phase), the
    /// open cells are read back as `prepare_agg` does. The tick checks the
    /// key again against the cells it starts from (`agg_stale`).
    pub(crate) fn prepare_agg_tick(&mut self, w: &World, flow: &fv_core::flow::Flow, start: u32, edited: &[usize]) {
        let nb = flow.vel.len();
        if !self.agg_known || self.agg_key.len() != nb { return self.prepare_agg(w, flow, start) }
        let fr = fv_core::flow::FR;
        let b = fv_core::world::B;
        let mut key = self.agg_key.clone();
        let mut changed = false;
        for &br in edited {
            let (ox, oy, oz) = w.brick_origin(br);
            for z in (oz..oz + b).step_by(fr) { for y in (oy..oy + b).step_by(fr) { for x in (ox..ox + b).step_by(fr) {
                let mut m = 0u32;
                for d in 0..8 { if fv_core::transport::carries(w.get(x + (d & 1), y + (d >> 1 & 1), z + (d >> 2)), &w.subs) { m |= 1 << d } }
                let i = ((z / fr) * flow.cy + y / fr) * flow.cx + x / fr;
                if key[i] != m { key[i] = m; changed = true }
            }}}
        }
        if changed { self.agg_events[1] += 1; self.set_agg(key, flow) }
    }

    /// The checks of a one-submit tick's open cells against the key, at its
    /// start (state copy `start`; added to `items` after the start's
    /// `flow_mask`) or its end (`end`: the copy the tick leaves; runs
    /// `flow_mask` on it first).
    fn agg_check_items(&self, w: &World, flow: &fv_core::flow::Flow, copy: u32, end: bool, items: &mut Vec<Item>) {
        let groups = ((flow.vel.len() as u32).div_ceil(64), 1);
        let p = self.params(w, copy, 1, false);
        if end { items.push(Item::Run(Job { k: 29, p, rp: self.rp, fp: self.fp, groups })) }
        let mut fp = Self::flow_params(w, flow, end as u32);
        fp[14] = (self.agg_base + self.agg_words) as u32;
        items.push(Item::Run(Job { k: 40, p, rp: self.rp, fp, groups }));
    }

    /// Whether a one-submit tick ran with a hierarchy that didn't match the
    /// cells it started from (`flags`: the two words `flag_items` copies
    /// after the five): it has to be run again, phase by phase. (Only when
    /// the CPU changed cells without noting them in `World::sleep`.)
    pub(crate) fn agg_stale(&mut self, flags: &[u32]) -> bool {
        if flags[0] == 0 { return false }
        self.agg_events[2] += 1;
        self.agg_known = false;
        true
    }

    /// After a one-submit tick that held: if the open cells it left differ
    /// from the key (`flags[1]`), they are read back (from the face
    /// scratch, where the end's `flow_mask` left them) and the hierarchy is
    /// rebuilt for the next tick. Either way the key now matches them.
    pub(crate) fn agg_after_tick(&mut self, flow: &fv_core::flow::Flow, flags: &[u32]) {
        let nb = flow.vel.len();
        if flags[1] != 0 {
            self.agg_events[0] += 1;
            let mut enc = self.device.create_command_encoder(&Default::default());
            enc.copy_buffer_to_buffer(&self.faces, (14 * nb * 4) as u64, &self.read, 0, (nb * 4) as u64);
            self.queue.submit([enc.finish()]);
            let masks = self.read_words(nb);
            self.set_agg(masks, flow);
        }
        self.agg_known = true;
    }

    /// One tick of the flow as items, reading state copy `cur`: the wind and
    /// its gusts (set in `flow`, as Flow::step does), the block arrays into
    /// the face scratch, then gather, carried, forced, div, the pressure
    /// rounds and project. The result is velocities B (3 words a block from
    /// 3·nb) and the pressure (2 words a block from 21·nb).
    fn flow_items(&mut self, w: &World, flow: &mut fv_core::flow::Flow, cur: u32, items: &mut Vec<Item>) {
        flow.tick_wind(w);
        self.upload_flow(flow);
        let nb = flow.vel.len();
        items.push(Item::Copy(Buf::FlowIn, 0, Buf::Faces, 0, 3 * nb));
        items.push(Item::Copy(Buf::FlowIn, 3 * nb, Buf::Faces, 21 * nb, 2 * nb));
        let p = self.params(w, cur, 1, false);
        // Gather, the open areas, carried, forced, div, the red-black
        // pressure rounds (each half a colour, in place), project, and the
        // balanced inner faces.
        let rounds = fv_core::flow::PRESSURE_ROUNDS as u32;
        // (Exposure: its sources, then the search in an even number of
        // rounds, ending in o_dist(0); recomputed each tick here, the same
        // as the CPU's cached copy, which depends only on the open cells.)
        let mut jobs: Vec<(usize, u32, u32)> = vec![(11, 0, 0), (30, 0, 0), (32, 0, 0)];
        let er = (fv_core::flow::EXPOSE_REACH as u32).next_multiple_of(2);
        for r in 0..er { jobs.push((33, r % 2, 0)) }
        jobs.extend([(12, 0, 0), (13, 0, 0), (14, 0, 0)]);
        for r in 0..2 * rounds { jobs.push((15, r % 2, 0)) }
        // The coarse correction (`Aggregates::correct`): the blocks'
        // residuals, a V-cycle down and up the levels, the correction added,
        // then a round of smoothing.
        let levels = fv_core::flow::AGG_LEVELS as u32;
        let sor = |jobs: &mut Vec<(usize, u32, u32)>, l: u32, n: u32| for r in 0..2 * n { jobs.push((36, r % 2, l)) };
        jobs.push((34, 0, 0));
        for l in 0..levels {
            jobs.push((35, 0, l));
            if l + 1 == levels { sor(&mut jobs, l, fv_core::flow::AGG_COARSEST_ROUNDS as u32); break }
            sor(&mut jobs, l, 1);
            jobs.push((37, 0, l));
        }
        for l in (1..levels).rev() { jobs.push((38, 0, l)); sor(&mut jobs, l - 1, 1) }
        jobs.push((39, 0, 0));
        jobs.extend([(15, 0, 0), (15, 1, 0)]);
        jobs.push((16, 0, 0));
        jobs.push((31, 0, 0));
        let groups = ((nb as u32).div_ceil(64), 1);
        for (k, p_in, l) in jobs { let mut fp = Self::flow_params(w, flow, p_in); fp[14] = l; fp[15] = self.agg_base as u32; items.push(Item::Run(Job { k, p, rp: self.rp, fp, groups })) }
        self.fp = Self::flow_params(w, flow, 0);
    }

    /// Velocities B then the pressure (as `flow_items` leaves them, read back) into `flow`.
    pub(crate) fn unpack_flow(raw: &[u32], flow: &mut fv_core::flow::Flow) {
        let nb = flow.vel.len();
        for (i, v) in flow.vel.iter_mut().enumerate() { *v = [raw[3 * i] as i32, raw[3 * i + 1] as i32, raw[3 * i + 2] as i32] }
        flow.pressure = (0..nb).map(|i| (raw[3 * nb + 2 * i] as u64 | (raw[3 * nb + 2 * i + 1] as u64) << 32) as i64).collect();
    }

    /// The reaction phase (`chem::react_in`): leaves `w` exactly as it
    /// would. Starts from the state carrying left on the GPU this tick when
    /// there is one. The flame reach and each flame's eddy size are worked
    /// out here too.
    pub fn react(&mut self, w: &mut World, vel: &dyn FaceVelocity) {
        assert_eq!(self.mode, Mode::Scratch, "reaction runs on the face-scratch pool");
        let mut t = Timings::default();
        self.kernel_ms.clear();
        let resident = self.resident.take();
        let cur = match resident {
            Some((tick, copy)) if tick == w.tick => copy,
            _ => { self.upload(w, &mut t); self.upload_vel(w, vel, &mut t); 0 }
        };
        self.reach(w, cur, &mut t);
        self.sync_outside(w);
        let p = self.params(w, cur, 1, false);
        let items = self.react_items(w, p);
        self.run_items(&items);
        t.compute = self.kernel_ms.iter().sum();
        self.read_back(w, 1 - cur, &mut t, false, true);
        self.newest = Some(1 - cur);
        self.last = t;
    }

    /// Diffusion, the flow, carrying (as many CFL sub-steps as the flow
    /// allows, up to `max_steps`) and the reaction for one tick, recorded
    /// into one command buffer: one submit and one read-back a tick. Leaves
    /// `w` and `flow` exactly as those four phases on the CPU would. The
    /// state goes up from `w` (radiation, commands and bodies still change
    /// it on the CPU between ticks).
    ///
    /// Each flame-reach fill runs `tick_rounds` rounds; if one hadn't stood
    /// still by then (a flag says so), the tick is run again phase by phase
    /// from `w`, which the GPU's tick hasn't touched. Returns whether the one
    /// submit held.
    /// The four phases of a tick as items, from state copy `start` (the
    /// other copy and the solid group are worked on in place): the flow's
    /// result is copied to word `fl` of the read-back (5 words a block).
    /// Returns the items and the copy the reaction leaves the state in.
    pub(crate) fn tick_items(&mut self, w: &World, flow: &mut fv_core::flow::Flow, max_steps: i64, start: u32, fl: usize) -> (Vec<Item>, u32) {
        assert_eq!(self.mode, Mode::Scratch, "the tick runs on the face-scratch pool");
        assert!(self.carry_once && self.gpu_sides, "the tick carries each face once and works out the sides here");
        assert!(max_steps >= 1 && max_steps < 0x8000, "carrying sub-steps");
        // (Written to the table ahead of the submit these items go into.)
        self.sync_outside(w);
        let (ctl, nb) = (self.ctl(), flow.vel.len());
        let r = self.tick_rounds as usize;
        assert!(4 * r <= CTL_FLAGS, "tick_rounds");
        let mut items = vec![
            Item::Clear(Buf::Acc, ctl, CTL_FLAGS + 3),
            Item::Clear(Buf::Tallies, self.slots * 8 * 16, 1),
        ];
        // The face velocities diffusion reads: last tick's flow, as it stands.
        self.upload_flow(flow);
        self.fp = Self::flow_params(w, flow, 0);
        items.push(Item::Copy(Buf::FlowIn, 0, Buf::Faces, 3 * nb, 3 * nb));
        items.push(Item::Copy(Buf::FlowIn, 3 * nb, Buf::Faces, 21 * nb, 2 * nb));
        // (Its inner faces against the cells as they are now.)
        let groups = ((nb as u32).div_ceil(64), 1);
        items.push(Item::Run(Job { k: 29, p: self.params(w, start, 1, false), rp: self.rp, fp: self.fp, groups }));
        // (The key the coarse correction's hierarchy was built from, checked
        // against them: `agg_stale`.)
        self.agg_check_items(w, flow, start, false, &mut items);
        items.push(Item::Run(Job { k: 31, p: self.params(w, start, 1, false), rp: self.rp, fp: self.fp, groups }));
        items.push(Item::Run(self.job(26, self.params(w, start, 1, false))));
        // Diffusion: the flame reach, each cell's side, then faces, limiters, apply (start → the other copy).
        self.reach_items(w, start, 0, &mut items);
        let p = self.params(w, start, 1, false);
        for k in [17, 2, 3, 4] { items.push(Item::Run(self.job(k, p))) }
        // The flow, from the state diffusion left; its result goes to the read-back.
        let mut cur = 1 - start;
        self.flow_items(w, flow, cur, &mut items);
        items.push(Item::Copy(Buf::Faces, 3 * nb, Buf::Read, fl, 3 * nb));
        items.push(Item::Copy(Buf::Faces, 21 * nb, Buf::Read, fl + 3 * nb, 2 * nb));
        // This tick's face velocities, then the CFL sub-steps.
        items.push(Item::Run(self.job(26, self.params(w, cur, 1, false))));
        let mut p = self.params(w, cur, 1, false);
        p[15] = max_steps as u32;
        items.push(Item::Run(self.job(27, p)));
        // Carrying, each sub-step adding to diffusion's tallies; sub-steps
        // past the tick's count copy the state through.
        for i in 0..max_steps {
            let p = self.params(w, cur, 0x8000_0000 | i, true);
            for k in [7, 8, 9] { items.push(Item::Run(self.job(k, p))) }
            cur = 1 - cur;
        }
        // The reaction: the flame reach again, then react (cur → 1 − cur).
        self.reach_items(w, cur, 2 * r, &mut items);
        items.extend(self.react_items(w, self.params(w, cur, 1, false)));
        // The open cells the tick leaves, checked against the key (`agg_after_tick`).
        self.agg_check_items(w, flow, 1 - cur, true, &mut items);
        (items, 1 - cur)
    }

    /// Copies each fill's last flag (must be clear), the carrying sub-steps,
    /// then the blocks whose open cells differ from the coarse correction's
    /// key at the tick's start and end, to word `at` of the read-back (7 words).
    pub(crate) fn flag_items(&self, at: usize, items: &mut Vec<Item>) {
        let (ctl, r) = (self.ctl(), self.tick_rounds as usize);
        for (f, slot) in [r - 1, 2 * r - 1, 3 * r - 1, 4 * r - 1].into_iter().enumerate() { items.push(Item::Copy(Buf::Acc, ctl + slot, Buf::Read, at + f, 1)) }
        items.push(Item::Copy(Buf::Acc, ctl + CTL_FLAGS, Buf::Read, at + 4, 3));
    }

    pub fn tick(&mut self, w: &mut World, flow: &mut fv_core::flow::Flow, max_steps: i64) -> bool {
        assert_eq!(self.mode, Mode::Scratch, "the tick runs on the face-scratch pool");
        assert!(self.carry_once && self.gpu_sides, "the tick carries each face once and works out the sides here");
        assert!(max_steps >= 1 && max_steps < 0x8000, "carrying sub-steps");
        let mut t = Timings::default();
        self.kernel_ms.clear();
        self.resident = None;
        self.upload(w, &mut t);
        let t0 = Instant::now();
        let nb = flow.vel.len();
        let tb = self.copy_words + self.slots * BRICK_CELLS * SOLID_WORDS;
        let fl = tb + self.slots * 8 * 16 + 1;
        let edited = w.sleep.take_edited();
        self.prepare_agg_tick(w, flow, 0, &edited);
        // The wind as it was: `tick_items` moves it on a tick (the ramp, the
        // gust), and a tick run again diffuses in last tick's wind and
        // moves it from here, once, as the CPU does.
        let wind = (flow.wind, flow.wind_now);
        let (mut items, out) = self.tick_items(w, flow, max_steps, 0, fl);
        // Read back: the state, the solid group, the tallies, the flow, then each fill's last flag.
        items.push(Item::Copy(Buf::State, out as usize * self.copy_words, Buf::Read, 0, self.copy_words));
        items.push(Item::Copy(Buf::State, 2 * self.copy_words, Buf::Read, self.copy_words, tb - self.copy_words));
        items.push(Item::Copy(Buf::Tallies, 0, Buf::Read, tb, self.slots * 8 * 16 + 1));
        let fg = fl + 5 * nb;
        self.flag_items(fg, &mut items);
        t.prepare += ms(t0);
        let t0 = Instant::now();
        self.submit(&items);
        let data = self.read_words(fg + 7);
        t.compute = ms(t0);
        self.kernel_ms.push(t.compute);
        self.reach_rounds = self.tick_rounds;
        if data[fg..fg + 4].iter().any(|&f| f != 0) || self.agg_stale(&data[fg + 5..fg + 7]) {
            // A fill hadn't stood still, or the coarse correction was built
            // for other open cells: the tick again, phase by phase.
            (flow.wind, flow.wind_now) = wind;
            self.diffuse(w, flow);
            self.flow_step(w, flow);
            let steps = fv_core::transport::advect_steps(w, flow, max_steps);
            self.advect(w, flow, steps);
            self.react(w, flow);
            return false;
        }
        self.last_steps = data[fg + 4].max(1);
        self.agg_after_tick(flow, &data[fg + 5..fg + 7]);
        Self::unpack_flow(&data[fl..fg], flow);
        self.unpack_state(w, &data, &mut t, true, true);
        self.newest = Some(out);
        self.last = t;
        true
    }
}

/// One brick's three runs of words in the pool's state: its gas group,
/// its heat group (both within a copy) and its solid group (from the
/// state's start), as (word offset, words).
impl PoolDiffusion {
    pub(crate) fn brick_runs(&self, slot: usize) -> [(usize, usize); 3] {
        let gw = self.gas_words();
        [(gw * slot * GASES * BRICK_CELLS, gw * GASES * BRICK_CELLS), (self.heat_base() + 2 * slot * 3 * BRICK_CELLS, 6 * BRICK_CELLS), (2 * self.copy_words + slot * SOLID_WORDS * BRICK_CELLS, SOLID_WORDS * BRICK_CELLS)]
    }

    /// A brick's cells as its three runs (see `brick_runs`).
    pub(crate) fn pack_brick(&self, cells: &[fv_core::cell::Cell]) -> [Vec<u32>; 3] {
        let gw = self.gas_words();
        let mut g = vec![0u32; gw * GASES * BRICK_CELLS];
        let mut h = vec![0u32; 6 * BRICK_CELLS];
        let mut so = vec![0u32; SOLID_WORDS * BRICK_CELLS];
        let put = |v: &mut [u32], o: usize, x: i64| { v[o] = x as u32; v[o + 1] = (x as u64 >> 32) as u32 };
        for (l, c) in cells.iter().enumerate() {
            for k in 0..GASES {
                let o = gw * (k * BRICK_CELLS + l);
                if self.compact { g[o] = u32::try_from(c.gas[k].0).expect("a gas mass outside the compact cell's u32 range") } else { put(&mut g, o, c.gas[k].0) }
            }
            for (f, e) in [c.energy, c.solid_energy, c.skin].into_iter().enumerate() { put(&mut h, 2 * (f * BRICK_CELLS + l), e.0) }
            so[l] = c.substance as u32 | (c.bonds as u32) << 8 | (c.front as u32) << 16;
            so[BRICK_CELLS + l] = c.marks() as u32;
            for (j, x) in [c.solid[0].0, c.solid[1].0, c.solid[2].0, c.water.0, c.nuclear.0, c.flame.0].into_iter().enumerate() {
                so[(2 + 2 * j) * BRICK_CELLS + l] = x as u32;
                so[(3 + 2 * j) * BRICK_CELLS + l] = (x as u64 >> 32) as u32;
            }
        }
        [g, h, so]
    }

    /// The stores of a brick's cells from its three runs (as `pack_brick`).
    pub(crate) fn unpack_brick(&self, cells: &mut [fv_core::cell::Cell], g: &[u32], h: &[u32], so: &[u32]) {
        let gw = self.gas_words();
        let get = |v: &[u32], o: usize| (v[o] as u64 | (v[o + 1] as u64) << 32) as i64;
        for (l, c) in cells.iter_mut().enumerate() {
            for k in 0..GASES {
                let o = gw * (k * BRICK_CELLS + l);
                c.gas[k].0 = if self.compact { g[o] as i64 } else { get(g, o) };
            }
            c.energy.0 = get(h, 2 * l);
            c.solid_energy.0 = get(h, 2 * (BRICK_CELLS + l));
            c.skin.0 = get(h, 2 * (2 * BRICK_CELLS + l));
            let f = |k: usize| so[k * BRICK_CELLS + l];
            let f64_ = |k: usize| (f(k) as u64 | (f(k + 1) as u64) << 32) as i64;
            let meta = f(0);
            c.substance = meta as u8; c.bonds = (meta >> 8) as u8; c.front = (meta >> 16) as u16;
            c.set_marks(f(1) as u8);
            for j in 0..3 { c.solid[j].0 = f64_(2 + 2 * j) }
            c.water.0 = f64_(8); c.nuclear.0 = f64_(10); c.flame.0 = f64_(12);
        }
    }

    /// The tallies read back (`slots·8·16` words, then the compact-range
    /// flag) added to the world's.
    pub(crate) fn add_tallies(&self, w: &mut World, data: &[u32]) {
        assert_eq!(data[self.slots * 8 * 16], 0, "a gas mass left the compact cell's u32 range");
        let get = |o: usize| (data[o] as u64 | (data[o + 1] as u64) << 32) as i64;
        for b in 0..self.slots {
            let s = self.slot_of[b];
            let mut tally = fv_core::world::Tally::default();
            for tile in 0..8 {
                let o = (s * 8 + tile) * 16;
                tally.energy_in += get(o);
                for k in 0..GASES { tally.gas_in[k] += get(o + 2 + 2 * k) }
            }
            w.tallies[b].add(&tally);
        }
    }

    pub(crate) fn tally_words(&self) -> usize { self.slots * 8 * 16 + 1 }
    pub(crate) fn solid_words(&self) -> usize { self.slots * BRICK_CELLS * SOLID_WORDS }
    pub(crate) fn set_newest(&mut self, copy: Option<u32>) { self.newest = copy; self.resident = None }
}
