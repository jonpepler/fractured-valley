//! The diffusion phase on a brick pool (brief 10, D3), the layout a sparse,
//! refined world needs: bricks in any slot order, a 26-neighbour slot
//! table per brick, field groups struct-of-arrays inside each brick, the
//! state double-buffered, and face fluxes only in workgroup memory.
//!
//! [`PoolDiffusion::from_world`] lays fv-core's dense box out as such a
//! pool, with the bricks in a shuffled slot order, so tests can check the
//! pool against fv-core bit for bit. A missing neighbour brick is the box's
//! edge, or (a sparse world, [`PoolDiffusion::sparse`]) a brick the world
//! doesn't hold. A sparse world's bricks come and go: each keeps its slot
//! while the world holds it ([`PoolDiffusion::relay`]).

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
const C_FRESH_TOTAL: i32 = {};\nconst C_MAX_EDDY_CM: u32 = {}u;\nconst C_AIR_COND: i32 = {};\nconst C_WATER_COND: i32 = {};\nconst C_FLAME_UJ_PER_ML: i32 = {};\nconst C_FLAME_ON_FACE: i32 = {};\nconst C_CO2_SHARE: i32 = {};\nconst C_FEEDBACK_MAX: u32 = {}u;\nconst C_FEEDBACK_HALF: i32 = {};\nconst C_FLAME_GLOW: i32 = {};\nconst C_RADIANT_PERMILLE: i32 = {};\nconst C_SOOT_FORMED_PERMILLE: i32 = {};\nconst C_SURFACE_H_PER_SIGMA: i32 = {};\nconst C_LATENT_BOIL: i32 = {};\nconst C_TURGID_PERMILLE: i32 = {};\nconst C_DROP_FALL_UM_S: i32 = {};\n",
        c(su::CHAR_SPECIFIC_HEAT.0), c(su::WATER_SPECIFIC_HEAT.0), c(su::CELL_VOLUME_ML), c(su::FACE_MM2), c(fv_core::cell::SKIN_PERMILLE),
        c(ch::IGNITION.0), c(su::FRESH_AIR[su::Gas::Oxygen as usize].0), c(ch::RESIDENCE_S_PER_SIGMA), c(ch::CHAR_UM_PER_MIN), c(ch::O2_PER_FUEL),
        c(su::GAS_CHEMICAL[su::Gas::Fuel as usize].0), c(su::GAS_CHEMICAL[su::Gas::Soot as usize].0), c(ch::CRITICAL_FLAME.0), c(ch::BOIL.0), c(ch::FINE_SIGMA),
        c(ch::O2_PER_CARBON_NUM), c(ch::O2_PER_CARBON_DEN), c(su::CHAR_CHEMICAL.0), c(ch::CHAR_TO_CO_HEAT.0), u(ch::MIXING.0),
        c(su::FRESH_AIR.iter().map(|m| m.0).sum()), MAX_EDDY_CM as u32, c(fv_core::transport::AIR_CONDUCTIVITY), c(fv_core::transport::WATER_CONDUCTIVITY),
        c(fv_core::transport::FLAME_UJ_PER_ML), c(fv_core::transport::FLAME_ON_FACE), c(ch::CO2_SHARE), u(ch::FEEDBACK_MAX.0), c(ch::FEEDBACK_HALF_MM2 as i64), c(ch::FLAME_GLOW.0), c(ch::RADIANT_PERMILLE), c(ch::SOOT_FORMED_PERMILLE), c(ch::SURFACE_H_PER_SIGMA), c(su::LATENT_HEAT_AT_BOILING.0), c(ch::TURGID_PERMILLE), c(ch::DROP_FALL_UM_S))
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
/// Neighbour entries that aren't slots: beyond the box, and a brick of the
/// box a sparse world doesn't hold (pool.wgsl's OUT and NONE).
const NONE_SLOT: u32 = u32::MAX;
const NOT_HELD: u32 = u32::MAX - 1;
/// Words of `air_words` before its per-slot and per-height parts.
const AIR_HEAD: usize = 10;
/// The outside cell's words in `table`, and its side's.
const OUTSIDE_WORDS: usize = 20 + SIDE_WORDS;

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
pub(crate) enum Buf { State, Tallies, Faces, Limits, Acc, Read, FlowIn, Bounce }

/// Jobs a submit can hold: each job's three parameter blocks sit 256 bytes
/// apart (the uniform offset alignment) in `jobs`, read at dynamic offsets.
const MAX_JOBS: usize = 2048;
const BLOCK_BYTES: usize = 256;
const JOB_BYTES: u64 = 3 * BLOCK_BYTES as u64;
/// Fixed-point rounds recorded per fill in a one-submit tick, by default
/// (rounds past the fill's standstill cost a gate check and a copy).
pub const TICK_ROUNDS: u32 = 32;
/// Rounds per submit when a fill is run on its own and checked between submits.
const ROUND_BATCH: u32 = 16;
/// Round flags in the control words (react.wgsl's CTL_FLAGS).
const CTL_FLAGS: usize = 1024;

/// The pool as the GPU holds it, built from the dense world.
/// Where the coarse correction's scratch starts in the face scratch, words per block.
const AGG_SCRATCH: usize = 45;

/// What the GPU holds between the levels' phases and ticks, as the CPU last
/// knew it, so only what differs is sent.
#[derive(Default)]
struct Seen {
    /// The copy the state is in.
    copy: u32,
    /// Per slot, whether `state` and `vel` are what it holds.
    known: Vec<bool>,
    /// Per slot, a brick's three runs of words (`brick_runs`), one after another.
    state: Vec<u32>,
    /// Per slot, its cells' three + faces, then its lower boundary faces.
    vel: Vec<u32>,
}

/// Words compared, and sent, at a time.
const CHUNK: usize = 64;

/// The runs of `new` that differ from `old`, in whole chunks, two with one
/// equal chunk between them joined.
fn changed_runs(old: &[u32], new: &[u32], mut f: impl FnMut(std::ops::Range<usize>)) {
    let n = new.len().div_ceil(CHUNK);
    let at = |c: usize| c * CHUNK..((c + 1) * CHUNK).min(new.len());
    let differs = |c: usize| old[at(c)] != new[at(c)];
    let mut c = 0;
    while c < n {
        if !differs(c) { c += 1; continue }
        let mut last = c;
        let mut k = c + 1;
        while k < n && k <= last + 2 { if differs(k) { last = k } k += 1 }
        f(c * CHUNK..at(last).end);
        c = last + 1;
    }
}

/// Bytes between the CPU and the GPU: `up` written to its buffers (each
/// job's parameter blocks too), `back` read from them.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Traffic { pub up: u64, pub back: u64 }

/// Whether binding `b` is a parameter block (uniform, at a dynamic offset).
fn is_uniform(b: u32) -> bool { b == 0 || b >= 9 }

/// What `PoolDiffusion` holds that is made for a number of slots.
struct Buffers {
    state: wgpu::Buffer, sides: wgpu::Buffer, vel: wgpu::Buffer, table: wgpu::Buffer, aux: wgpu::Buffer, limits: wgpu::Buffer,
    tallies: wgpu::Buffer, faces: wgpu::Buffer, flow_in: wgpu::Buffer, bounce: wgpu::Buffer, read: wgpu::Buffer,
    bind_group: wgpu::BindGroup, copy_words: usize, agg_base: usize, agg_words: usize,
}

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
    /// A copy bounce (WebGPU forbids copies within one buffer): the levels'
    /// skipped bricks are copied through state copies via it.
    bounce: wgpu::Buffer,
    pub(crate) state: wgpu::Buffer,
    sides: wgpu::Buffer,
    vel: wgpu::Buffer,
    table: wgpu::Buffer,
    tallies: wgpu::Buffer,
    limits: wgpu::Buffer,
    pub(crate) read: wgpu::Buffer,
    /// Brick b of the world is in slot `slot_of[b]`.
    pub slot_of: Vec<usize>,
    /// The world's bricks as `slot_of` was made for (their keys).
    keys: Vec<[i32; 3]>,
    /// Held by the bind group; kept here so its size is visible.
    #[allow(dead_code)]
    faces: wgpu::Buffer,
    /// Slots there is room for; the world's bricks fill the first `live` of
    /// them (but for holes, which nothing reads).
    pub(crate) slots: usize,
    live: usize,
    /// The most slots this device's buffers can hold (its limits on one
    /// buffer and one binding; lower it to try a smaller device).
    pub max_slots: usize,
    bgl: wgpu::BindGroupLayout,
    /// The air each cell is measured against, as `table` holds it (`air_words`).
    air: Vec<u32>,
    /// How many substances `table` was last written with.
    subs: usize,
    /// The words of `table` as last written, from its start.
    table_was: Vec<u32>,
    /// What the GPU's buffers hold, for the levels' phases (`Seen`).
    seen: Seen,
    pub(crate) copy_words: usize,
    pub mode: Mode,
    /// Gas masses as u32 (the compact cell).
    pub compact: bool,
    pub last: Timings,
    /// Bytes written to the GPU's buffers and read back from them so far.
    pub traffic: Traffic,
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
        Self::with_room(w, w.index.keys.clone(), slot_of, slots, mode, compact)
    }

    /// A pool for a sparse world (a generated one), with the level edge's
    /// face scratch and the compact cell. It holds none of the world's
    /// bricks yet: [`PoolDiffusion::relay`] takes them in and follows them.
    pub fn sparse(w: &World) -> Result<PoolDiffusion, String> { Self::with_room(w, Vec::new(), Vec::new(), Self::room_for(0), Mode::Scratch, true) }

    /// Slots to make for `n` bricks: a quarter more, at least 64.
    fn room_for(n: usize) -> usize { (n + n / 4).max(64) }

    fn with_room(w: &World, keys: Vec<[i32; 3]>, slot_of: Vec<usize>, slots: usize, mode: Mode, compact: bool) -> Result<PoolDiffusion, String> {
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

        // One layout for every kernel: binding 0 uniform, the rest storage
        // (read-only: sides, velocities, table).
        let uni = is_uniform;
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
        let jobs = device.create_buffer(&wgpu::BufferDescriptor { label: Some("jobs"), size: MAX_JOBS as u64 * JOB_BYTES, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        // The faces take the most of any buffer, per slot; then the state.
        let slot_bytes = (if mode == Mode::Scratch { FACES_PER_SLOT * crate::FLUX_WORDS } else { 0 }).max((2 * if compact { COMPACT_STATE_WORDS } else { STATE_WORDS } + SOLID_WORDS) * BRICK_CELLS) as u64 * 4;
        let limits = device.limits();
        let max_slots = (limits.max_buffer_size.min(limits.max_storage_buffer_binding_size as u64) / slot_bytes) as usize;
        let b = Self::buffers(&device, &bgl, &jobs, w, slots, mode, compact);
        let mut p = PoolDiffusion { device, queue, adapter_info: info, pipelines, bind_group: b.bind_group, jobs, flow_in: b.flow_in, bounce: b.bounce, state: b.state, sides: b.sides, vel: b.vel, table: b.table, tallies: b.tallies, limits: b.limits, faces: b.faces, read: b.read, live: slot_of.iter().max().map_or(0, |&m| m + 1), keys, slot_of, slots, max_slots, bgl, air: Vec::new(), subs: 0, table_was: Vec::new(), seen: Seen::default(), copy_words: b.copy_words, mode, compact, last: Timings::default(), traffic: Traffic::default(), kernel_ms: Vec::new(), resident: None, carry_once: true, aux: b.aux, fp: [0; 16], gpu_sides: true, rp: [0; 16], reach_rounds: 0, lazy: false, newest: None, last_steps: 0, tick_rounds: TICK_ROUNDS, agg_base: b.agg_base, agg_words: b.agg_words, agg_key: Vec::new(), agg_known: false, agg_events: [0; 3], daylight: 0, outside: (fv_core::units::Temperature(0), Default::default()) };
        p.write_table(w);
        Ok(p)
    }

    /// The buffers for `slots` slots, and their bind group.
    fn buffers(device: &wgpu::Device, bgl: &wgpu::BindGroupLayout, jobs: &wgpu::Buffer, w: &World, slots: usize, mode: Mode, compact: bool) -> Buffers {
        let cells = slots * BRICK_CELLS;
        let copy_words = cells * if compact { COMPACT_STATE_WORDS } else { STATE_WORDS };
        use wgpu::BufferUsages as U;
        let buf = |label: &str, words: usize, usage: wgpu::BufferUsages| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: (words * 4) as u64, usage, mapped_at_creation: false });
        // Two copies of the gas and heat groups, then the solid group.
        let state = buf("state", 2 * copy_words + cells * SOLID_WORDS, U::STORAGE | U::COPY_DST | U::COPY_SRC);
        let sides_b = buf("sides", cells * SIDE_WORDS, U::STORAGE | U::COPY_DST);
        let vel = buf("vel", slots * 3 * (BRICK_CELLS + 64), U::STORAGE | U::COPY_DST);
        // The table, then the coarse correction's hierarchy (`Aggregates::to_words`).
        let agg_base = Self::table_words(w, slots, &[]).0.len();
        let agg_words = 96 * (cells / 8) + 64;
        let table = buf("table", agg_base + agg_words + cells / 8, U::STORAGE | U::COPY_DST);
        // Atomic scratch for the flame patches: 6 words a cell.
        // Then the control words: round flags, the carrying sub-steps, and
        // the blocks whose open cells changed (at the tick's start and end),
        // whether any fat is hot, and per slot whether fat may burn there.
        let aux = buf("acc", cells * 6 + CTL_FLAGS + 4 + slots, U::STORAGE | U::COPY_DST | U::COPY_SRC);
        // (COPY_DST: the levels write tightened ghost limiters over it.)
        let lim = buf("limits", cells * 2, U::STORAGE | U::COPY_SRC | U::COPY_DST);
        // The face scratch also holds the flow's block arrays (41 words per
        // block), each block's residual (2) and the coarse correction's
        // levels (x, b, r: at most 18 words per block over three levels).
        let flow_words = cells / 8 * (AGG_SCRATCH + 18);
        // The tallies, then one word flagging a gas mass out of the compact range.
        let tallies = buf("tallies", slots * 8 * 16 + 1, U::STORAGE | U::COPY_SRC | U::COPY_DST);
        let faces = buf("faces", (if mode == Mode::Scratch { slots * FACES_PER_SLOT * crate::FLUX_WORDS } else { crate::FLUX_WORDS }).max(flow_words), U::STORAGE | U::COPY_DST | U::COPY_SRC);
        // The read-back: a state copy, the solid group, the tallies, then the
        // flow's block velocities and pressure (5 words a block).
        let flow_in = buf("flow in", 5 * (cells / 8), U::COPY_SRC | U::COPY_DST);
        // One brick's gas and heat runs.
        let bounce = buf("bounce", (if compact { GASES } else { 2 * GASES }) * BRICK_CELLS + 6 * BRICK_CELLS, U::COPY_SRC | U::COPY_DST);
        let read = buf("read", copy_words + cells * SOLID_WORDS + slots * 8 * 16 + 1 + 5 * (cells / 8) + 8, U::MAP_READ | U::COPY_DST);
        let all = [jobs, &state, &sides_b, &vel, &table, &lim, &tallies, &faces, &aux, jobs, jobs];
        let bge: Vec<wgpu::BindGroupEntry> = (0..11).map(|b| wgpu::BindGroupEntry { binding: b as u32, resource: if is_uniform(b as u32) {
            wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: all[b], offset: 0, size: std::num::NonZeroU64::new(64) })
        } else { all[b].as_entire_binding() } }).collect();
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("pool"), layout: bgl, entries: &bge });
        Buffers { state, sides: sides_b, vel, table, aux, limits: lim, tallies, faces, flow_in, bounce, read, bind_group, copy_words, agg_base, agg_words }
    }

    /// Follows a sparse world's bricks after the held set changed: a brick
    /// still held keeps its slot, one let go frees its own, and a new one
    /// takes the lowest free one. Then the neighbour table is written again
    /// from the world's index. With more bricks than slots, larger buffers
    /// are made (and nothing is resident any more); the world may hold no
    /// more than `max_slots`. Whether the bricks changed. (Substances added
    /// to the world since the table was written, as rot adds some, go into
    /// it too.)
    pub fn relay(&mut self, w: &World) -> bool {
        if self.keys == w.index.keys {
            if self.subs != w.subs.len() { self.write_table(w) }
            return false;
        }
        let n = w.bricks();
        if n > self.slots {
            assert!(n <= self.max_slots, "{n} bricks: this device holds {}", self.max_slots);
            self.slots = Self::room_for(n).min(self.max_slots);
            let b = Self::buffers(&self.device, &self.bgl, &self.jobs, w, self.slots, self.mode, self.compact);
            (self.state, self.sides, self.vel, self.table, self.aux, self.limits, self.tallies, self.faces) = (b.state, b.sides, b.vel, b.table, b.aux, b.limits, b.tallies, b.faces);
            (self.flow_in, self.bounce, self.read, self.bind_group) = (b.flow_in, b.bounce, b.read, b.bind_group);
            (self.copy_words, self.agg_base, self.agg_words) = (b.copy_words, b.agg_base, b.agg_words);
            self.seen = Seen::default();
            self.table_was = Vec::new();
        }
        self.resident = None;
        self.newest = None;
        let was: std::collections::HashMap<[i32; 3], usize> = self.keys.iter().copied().zip(self.slot_of.iter().copied()).collect();
        let mut taken = vec![false; self.slots];
        let kept: Vec<Option<usize>> = w.index.keys.iter().map(|k| was.get(k).copied()).collect();
        for &s in kept.iter().flatten() { taken[s] = true }
        // (Only a brick that kept its slot is what the GPU holds there.)
        for (k, &t) in self.seen.known.iter_mut().zip(&taken) { *k &= t }
        let mut free = (0..self.slots).filter(|&s| !taken[s]);
        self.slot_of = kept.into_iter().map(|s| s.unwrap_or_else(|| free.next().expect("as many slots as bricks"))).collect();
        self.live = self.slot_of.iter().max().map_or(0, |&m| m + 1);
        self.keys.clone_from(&w.index.keys);
        self.write_table(w);
        true
    }

    /// The 26-neighbour slot table, the outside cell, then the substances
    /// and the reaction's tables. (A sparse world's is written again
    /// whenever it holds other bricks: `relay`.)
    fn write_table(&mut self, w: &World) {
        let (words, mut rp) = Self::table_words(w, self.slots, &self.slot_of);
        rp[9] = (2 * self.copy_words) as u32;
        // (Written again after the held bricks changed, most of it stands.)
        let old = std::mem::take(&mut self.table_was);
        if old.len() == words.len() { changed_runs(&old, &words, |q| self.write_words(q.start, &words[q])) } else { self.write_words(0, &words) }
        self.table_was = words;
        self.rp = rp;
        self.subs = w.subs.len();
        self.daylight = w.daylight_w_m2;
        self.outside = (w.ambient, w.outside_air);
        self.air = Self::air_words(w, self.slots, &self.slot_of);
    }

    /// Writes words of `table` from word `at` on, and notes them in `table_was`.
    fn write_words(&mut self, at: usize, words: &[u32]) {
        self.queue.write_buffer(&self.table, (at * 4) as u64, bytemuck::cast_slice(words));
        self.traffic.up += words.len() as u64 * 4;
        if let Some(was) = self.table_was.get_mut(at..at + words.len()) { was.copy_from_slice(words) }
    }

    /// What `table` holds that the world can change between ticks: the
    /// daylight's conductances and the air outside.
    pub(crate) fn sync_outside(&mut self, w: &World) {
        self.sync_daylight(w);
        let air = Self::air_words(w, self.slots, &self.slot_of);
        if air != self.air {
            self.write_words(self.slots * 26 + OUTSIDE_WORDS, &air);
            self.air = air;
        }
        let now = (w.ambient, w.outside_air);
        if now == self.outside { return }
        self.write_words(self.slots * 26, &Self::outside_words(w));
        self.outside = now;
    }

    /// The outside cell as every kernel reads it: the cell, then its side.
    fn outside_words(w: &World) -> Vec<u32> {
        let mut words = Vec::new();
        crate::pack_cell(&mut words, &w.outside_air);
        pack_side(&mut words, &side(&w.outside_air, &w.subs, w.ambient));
        words
    }

    /// The air each cell is measured against (`World::reference_cell`), as
    /// react.wgsl's `air_ref` reads it, right after the outside words: for a
    /// generated world 1, a cell's volume of the background's air (µg), the
    /// ground's temperature (mK), the same of dry and of moist ground's air,
    /// where the next two are in `table`, then the height of each slot's
    /// lowest cells and the background's temperature at each height (mK).
    /// Else zeros.
    fn air_words(w: &World, slots: usize, slot_of: &[usize]) -> Vec<u32> {
        let mut v = vec![0u32; AIR_HEAD];
        let Some(g) = &w.gen else { return v };
        let mk = |t: fv_core::units::Temperature| u32::try_from(t.0).ok().filter(|&t| t < 1 << 30).expect("the background's air below 10⁶ K");
        let mut put = |at: usize, m: i64| { v[at] = m as u32; v[at + 1] = (m as u64 >> 32) as u32 };
        // `reference_cell` itself, of a dry, a moist and an airy cell.
        let solid = (1..w.subs.len()).find(|&k| !w.subs[k].permeable && w.subs[k].full_mass.0 > 0).expect("an opaque substance") as u8;
        let dry = fv_core::cell::Cell::solid_of(solid, 1_000, 0, w.ambient, &w.subs);
        debug_assert!(!dry.permeable(&w.subs));
        let mut moist = dry;
        moist.water.0 = 1;
        put(1, w.reference(0).1);
        put(4, w.reference_cell(&dry, 0).1);
        put(6, w.reference_cell(&moist, 0).1);
        v[0] = 1;
        v[3] = mk(g.gen.params().climate.ground);
        let at = slots * 26 + OUTSIDE_WORDS + AIR_HEAD;
        v[8] = at as u32;
        v[9] = (at + slots) as u32;
        let mut base = vec![0u32; slots];
        for (b, &s) in slot_of.iter().enumerate() { base[s] = w.brick_origin(b).2 as u32 }
        v.extend(base);
        v.extend((0..w.nz).map(|z| mk(w.reference(z).0)));
        v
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
            let at = self.rp[0] as usize + i * SUB_WORDS + 16;
            self.write_words(at, &[Self::stomatal_word(s, w.daylight_w_m2)]);
        }
        self.daylight = w.daylight_w_m2;
    }

    fn stomatal_word(s: &fv_core::substance::Substance, daylight: i64) -> u32 {
        u32::try_from(fv_core::chem::stomatal_um_s(s.stomata, daylight)).expect("a stomatal conductance fits a word")
    }

    fn table_words(w: &World, slots: usize, slot_of: &[usize]) -> (Vec<u32>, [u32; 16]) {
        let mut t = vec![NONE_SLOT; slots * 26];
        // (`neighbour_steps`' order is the world's own table's.)
        let n = [w.bx as i32, w.by as i32, w.bz as i32];
        for (b, &s) in slot_of.iter().enumerate() {
            for (k, d) in fv_core::world::NEIGHBOUR_STEPS.iter().enumerate() {
                let q: [i32; 3] = core::array::from_fn(|a| w.index.keys[b][a] + d[a]);
                t[s * 26 + k] = match w.index.neighbours[b][k] {
                    fv_core::world::NO_SLOT => if (0..3).all(|a| q[a] >= 0 && q[a] < n[a]) { NOT_HELD } else { NONE_SLOT },
                    nb => slot_of[nb as usize] as u32,
                };
            }
        }
        let mut words = t;
        words.extend(Self::outside_words(w));
        debug_assert_eq!(words.len(), slots * 26 + OUTSIDE_WORDS);
        words.extend(Self::air_words(w, slots, slot_of));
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
        words.extend((0..slots).map(|b| slot_of.get(b).map_or(NONE_SLOT, |&s| s as u32)));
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
        for b in 0..self.slot_of.len() {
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
        for b in 0..self.slot_of.len() {
            let s = self.slot_of[b];
            for l in 0..BRICK_CELLS {
                let c = &w.cells[b * BRICK_CELLS + l];
                let mut put = |f: usize, x: u32| v[(s * SOLID_WORDS + f) * BRICK_CELLS + l] = x;
                put(0, c.substance as u32 | (c.bonds as u32) << 8 | (c.front as u32) << 16);
                put(1, c.marks() as u32 | (c.caught as u32) << 16);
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
        for b in 0..self.slot_of.len() {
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
        for b in 0..self.slot_of.len() {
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
        let tiles = (self.live * 8) as u32;
        let ot = w.outside_air.gas_temperature().0;
        [self.slots as u32, in_copy, 1 - in_copy, self.copy_words as u32, self.heat_base() as u32, (self.slots * 3 * BRICK_CELLS) as u32, (self.slots * 26) as u32,
            w.ambient.0 as u32, (w.ambient.0 as u64 >> 32) as u32, tiles.min(65_535), self.compact as u32, (self.slots * 8 * 16) as u32,
            steps as u32, ot as u32, (ot as u64 >> 32) as u32, accumulate as u32]
    }

    fn pool_groups(&self) -> (u32, u32) {
        let tiles = (self.live * 8) as u32;
        let tiles_x = tiles.min(65_535);
        (tiles_x, tiles.div_ceil(tiles_x))
    }

    /// A pool kernel with this pool's workgroups and the current reaction and flow parameters.
    fn job(&self, k: usize, p: [u32; 16]) -> Job { Job { k, p, rp: self.rp, fp: self.fp, groups: self.pool_groups() } }

    fn buf(&self, b: Buf) -> &wgpu::Buffer {
        match b { Buf::State => &self.state, Buf::Tallies => &self.tallies, Buf::Faces => &self.faces, Buf::Limits => &self.limits, Buf::Acc => &self.aux, Buf::Read => &self.read, Buf::FlowIn => &self.flow_in, Buf::Bounce => &self.bounce }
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
        // (A block several jobs share is written once.)
        let mut blocks: Vec<u32> = Vec::new();
        let mut places: std::collections::HashMap<[u32; 16], u32> = Default::default();
        let mut offsets: Vec<[u32; 3]> = Vec::with_capacity(n);
        for it in items { if let Item::Run(j) = it {
            offsets.push([j.p, j.rp, j.fp].map(|b| *places.entry(b).or_insert_with(|| {
                blocks.resize(blocks.len().next_multiple_of(BLOCK_BYTES / 4), 0);
                let at = blocks.len() * 4;
                blocks.extend(b);
                at as u32
            })));
        }}
        if n > 0 { self.queue.write_buffer(&self.jobs, 0, bytemuck::cast_slice(&blocks)); }
        self.traffic.up += blocks.len() as u64 * 4;
        let mut k = 0usize;
        let mut i = 0;
        while i < items.len() {
            match &items[i] {
                Item::Run(_) => {
                    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("pool"), timestamp_writes: None });
                    pass.set_bind_group(0, &self.bind_group, &[0, 256, 512]);
                    while let Some(Item::Run(j)) = items.get(i) {
                        pass.set_pipeline(&self.pipelines[j.k]);
                        pass.set_bind_group(0, &self.bind_group, &offsets[k]);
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
    pub(crate) fn read_words(&mut self, words: usize) -> Vec<u32> {
        self.traffic.back += words as u64 * 4;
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
        for b in 0..self.slot_of.len() {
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
        self.traffic.back += (self.copy_words + if solid { solid_words } else { 0 } + self.slots * 8 * 16 + 1) as u64 * 4;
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
        for b in 0..self.slot_of.len() {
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
                    c.set_marks(f(1) as u8); c.caught = (f(1) >> 16) as u16;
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
        self.seen = Seen::default();
        let t0 = Instant::now();
        let state = self.pack_state(w);
        let solid = self.pack_solid(w);
        let sv = if self.gpu_sides && self.mode == Mode::Scratch { Vec::new() } else { self.pack_sides(w) };
        t.prepare += ms(t0);
        let t0 = Instant::now();
        self.queue.write_buffer(&self.state, 0, bytemuck::cast_slice(&state));
        self.queue.write_buffer(&self.state, (2 * self.copy_words * 4) as u64, bytemuck::cast_slice(&solid));
        if !sv.is_empty() { self.queue.write_buffer(&self.sides, 0, bytemuck::cast_slice(&sv)) }
        self.traffic.up += (state.len() + solid.len() + sv.len()) as u64 * 4;
        self.wait();
        t.upload += ms(t0);
    }

    fn upload_vel(&mut self, w: &World, vel: &dyn FaceVelocity, t: &mut Timings) {
        let t0 = Instant::now();
        let vv = self.pack_vel(w, vel);
        t.prepare += ms(t0);
        let t0 = Instant::now();
        self.queue.write_buffer(&self.vel, 0, bytemuck::cast_slice(&vv));
        self.traffic.up += vv.len() as u64 * 4 + 4;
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
            data[2 * c + word] & 0x7fff_ffff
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

/// The two-level world's diffusion and carrying ([`fv_core::levels`],
/// driven by [`crate::levels::GpuLevels`]): the same kernels as the all-fine
/// phases, with the level edge written over their buffers between them and
/// read back from them. No kernel changes: coarse bricks are "skipped" as
/// `World::run_phase` skips them, by copying their state through unchanged
/// after each apply. Their edge tallies aren't read back.
impl PoolDiffusion {
    /// Pool cell of world cell `i`.
    fn pool_cell(&self, i: usize) -> usize { self.slot_of[i / BRICK_CELLS] * BRICK_CELLS + i % BRICK_CELLS }

    /// The diffusion face scratch slot of the + face of pool cell `c` along
    /// `axis` (pool.wgsl's `plus_slot`).
    fn plus_slot(&self, c: usize, axis: usize) -> usize { c / BRICK_CELLS * FACES_PER_SLOT + axis * BRICK_CELLS + c % BRICK_CELLS }

    /// After a phase from copy `from` to copy `to`: each skipped brick's gas
    /// and heat groups copied through unchanged (`World::run_phase` leaves
    /// skipped bricks alone, their `next` holding their cells).
    fn skip_state_items(&self, skip: &[bool], from: u32, to: u32, items: &mut Vec<Item>) {
        for (b, &s) in skip.iter().enumerate() {
            if !s { continue }
            let runs = self.brick_runs(self.slot_of[b]);
            for &(o, n) in &runs[..2] {
                // Via the bounce: WebGPU forbids copies within one buffer.
                items.push(Item::Copy(Buf::State, from as usize * self.copy_words + o, Buf::Bounce, 0, n));
                items.push(Item::Copy(Buf::Bounce, 0, Buf::State, to as usize * self.copy_words + o, n));
            }
        }
    }

    /// One diffusion phase with the level edge: leaves `w` exactly as
    /// [`fv_core::levels::Levels::diffuse`]'s bulk (`World::run_phase` over
    /// `transport::diffuse_brick`) would, given the edge's changes `prep`
    /// (from [`fv_core::levels::Levels::diffuse_prep`]) and the coarse
    /// bricks `skip`. The caller books the edge faces afterwards
    /// (`Levels::diffuse_book`), from the same prepared phase the changes
    /// came from, so the registers see exactly the fluxes applied here.
    pub fn diffuse_levels(&mut self, w: &mut World, vel: &dyn FaceVelocity, prep: &fv_core::levels::EdgePrep, skip: &[bool]) {
        assert_eq!(self.mode, Mode::Scratch, "the levels run on the face-scratch pool");
        assert!(self.gpu_sides, "the levels work out the sides here");
        let mut t = Timings::default();
        self.kernel_ms.clear();
        self.send_changed(w, vel, &mut t);
        let from = self.seen.copy;
        let p = self.params(w, from, 1, false);
        // The flames' reach: nowhere, without a cell that lights its gas.
        if w.cells.iter().any(|c| fv_core::chem::flame_seed(c, &w.subs)) { self.reach(w, from, &mut t) } else {
            self.submit(&[Item::Clear(Buf::Limits, 0, self.live * BRICK_CELLS * 2)]);
            self.rp[11] = 0;
        }
        // Each cell's side and every face.
        self.run(&[(17, p), (2, p)]);
        // The edge faces a wall keeps gas from crossing: their gas and
        // carried heat zeroed (conduction stays), before the limiters read
        // them. 16 words: carried (2) then the seven gases (14).
        let t0 = Instant::now();
        let zero16 = [0u32; 16];
        for &(lower, axis) in &prep.zeroed {
            let s = self.plus_slot(self.pool_cell(lower), axis as usize);
            self.queue.write_buffer(&self.faces, ((s * crate::FLUX_WORDS + 2) * 4) as u64, bytemuck::cast_slice(&zero16));
            self.traffic.up += 64;
        }
        t.upload += ms(t0);
        // The limiters, then the tightened ghosts' values in place of theirs
        // (the CPU worked them out from the same faces and budget).
        self.run(&[(3, p)]);
        let t0 = Instant::now();
        for &(ghost, ppm) in &prep.tightened {
            let c = self.pool_cell(ghost);
            let v = [ppm as u32, (ppm as u64 >> 32) as u32];
            self.queue.write_buffer(&self.limits, (2 * c * 4) as u64, bytemuck::cast_slice(&v));
            self.traffic.up += 8;
        }
        t.upload += ms(t0);
        // Apply, then the skipped bricks' state through unchanged. (Their
        // tallies are left: `read_stepped` reads the stepped bricks' alone.)
        let mut items = vec![Item::Run(self.job(4, p))];
        self.skip_state_items(skip, from, 1 - from, &mut items);
        self.run_items(&items);
        t.compute = self.kernel_ms.iter().sum();
        self.seen.copy = 1 - from;
        self.read_stepped(w, skip, true, &mut t);
        self.last = t;
    }

    /// Carrying with the level edge, in `steps` sub-steps: leaves `w` and
    /// `lv` exactly as [`fv_core::levels::Levels::advect_cv`] would. Each
    /// sub-step runs in lockstep with the CPU's books: the edge ghosts'
    /// outflow totals are raised to their budgets before the faces are
    /// worked out, and the edge faces' carried fluxes come back for the
    /// registers, which the next sub-step's budgets depend on.
    pub fn advect_levels(&mut self, lv: &mut fv_core::levels::Levels, w: &mut World, vel: &dyn FaceVelocity, steps: i64, skip: &[bool]) {
        assert_eq!(self.mode, Mode::Scratch, "carrying runs on the face-scratch pool");
        assert!(self.carry_once, "the levels carry each face once");
        const CF: usize = 16;
        let mut t = Timings::default();
        self.kernel_ms.clear();
        self.send_changed(w, vel, &mut t);
        // (On the CPU, the cells' outflow and air beside the edge alone.)
        let was = crate::levels::beside_edges(lv, w);
        let src = vel;
        let vel = fv_core::transport::CellVelocity::new(w, src);
        let mut total = fv_core::transport::advect_totals_cv(w, &vel, steps);
        // Carrying changes no cell's room or permeability, and no coarse
        // brick's cells at all, so one look serves every sub-step (the
        // CPU's per-sub-step `advect_air` sees the same values).
        let mut air = fv_core::transport::advect_air(w);
        was.put_back(w);
        let cv = vel;
        #[cfg_attr(not(debug_assertions), allow(unused_variables))]
        let outside_t = w.outside_air.gas_temperature();
        let edges = lv.edge_faces().to_vec();
        let at: std::collections::BTreeMap<(u32, u8, i8), usize> = edges.iter().enumerate().map(|(j, e)| ((e.fine, e.axis, e.dir), j)).collect();
        // Ghost totals the CPU has raised so far: theirs persist across
        // sub-steps, while carry_prepare2 works the totals out afresh.
        let mut raised_all: std::collections::BTreeSet<usize> = Default::default();
        // The ghosts as they really are, where they show less.
        let mut shown: std::collections::BTreeMap<usize, fv_core::cell::Cell> = Default::default();
        let mut cur = self.seen.copy;
        for i in 0..steps {
            // (What the last sub-step's ghosts showed is put back first.)
            let mut ghosts: std::collections::BTreeSet<usize> = shown.keys().copied().collect();
            for (g, _) in lv.carry_scale(w, &cv, steps, &mut air, &mut total, &mut shown) { raised_all.insert(g); }
            ghosts.extend(shown.keys());
            for g in ghosts { self.send_gas(cur, g, &w.cells[g]) }
            let wr: &World = w;
            let p = self.params(wr, cur, steps, i > 0);
            // The sub-step's totals and gas temperatures, then the raised
            // ghosts' totals in place of theirs.
            self.run(&[(7, p)]);
            let t0 = Instant::now();
            for &g in &raised_all {
                let c = self.pool_cell(g);
                let o = self.slots * FACES_PER_SLOT * CF + 2 * c;
                let v = [total[g] as u32, (total[g] >> 32) as u32];
                self.queue.write_buffer(&self.faces, (o * 4) as u64, bytemuck::cast_slice(&v));
                self.traffic.up += 8;
            }
            t.upload += ms(t0);
            // Every face's carried flux; the edge faces' to the read-back.
            let mut items = vec![Item::Run(self.job(8, p))];
            for (j, e) in edges.iter().enumerate() {
                let lower = if e.dir > 0 { e.fine } else { e.ghost } as usize;
                let s = self.pool_cell(lower) / BRICK_CELLS * FACES_PER_SLOT + e.axis as usize * BRICK_CELLS + self.pool_cell(lower) % BRICK_CELLS;
                items.push(Item::Copy(Buf::Faces, s * CF, Buf::Read, j * CF, CF));
            }
            self.run_items(&items);
            let data = if edges.is_empty() { Vec::new() } else { let t0 = Instant::now(); let d = self.read_words(edges.len() * CF); t.readback += ms(t0); d };
            // The registers' bookings, from the fluxes as this sub-step
            // moves them (booked after it, as the CPU does).
            let booked = lv.carry_edges(wr, &cv, steps, &air, &total, |e| {
                // The same gates as `transport::advect_face` between two
                // inside cells (the GPU wrote a zero flux where they fail,
                // which would book nothing, but `None` also keeps the
                // generated world's background exchange out, as the CPU's
                // sub-step does).
                let u = fv_core::transport::signed_face_velocity(wr, &cv, e.x as usize, e.y as usize, e.z as usize, e.axis as usize, e.dir as i64);
                let gate = u != 0 && air[e.ghost as usize].permeable;
                // Debug builds: a gate added to `advect_face` must be
                // mirrored here, or the registers would book fluxes the
                // CPU's sub-step would not. Only whether the face crosses
                // can be compared: it depends on the velocities and the
                // air alone, which hold for every sub-step, while the
                // cells' values on the CPU are stale during the GPU's
                // sub-steps.
                debug_assert_eq!(
                    fv_core::transport::advect_face(wr, &cv, &total, &air, steps, outside_t, e.fine as usize, e.x as usize, e.y as usize, e.z as usize, e.axis as usize, e.dir as i64).is_some(),
                    gate, "the GPU edge gate must mirror transport::advect_face's");
                if !gate { return None }
                let o = at[&(e.fine, e.axis, e.dir)] * CF;
                let get = |o: usize| (data[o] as u64 | (data[o + 1] as u64) << 32) as i64;
                let mut f = fv_core::transport::Flux::default();
                for k in 0..GASES { f.gas[k] = fv_core::units::Mass(get(o + 2 * k)) }
                f.carried = fv_core::units::Energy(get(o + 2 * GASES));
                Some(f)
            });
            // Apply, then the skipped bricks' state through unchanged.
            let mut items = vec![Item::Run(self.job(9, p))];
            self.skip_state_items(skip, cur, 1 - cur, &mut items);
            self.run_items(&items);
            for (c, d) in booked { lv.book_edge(c, &d) }
            cur = 1 - cur;
        }
        for (&g, c) in &shown { self.send_gas(cur, g, c) }
        fv_core::levels::Levels::carry_put_back(w, &mut shown);
        t.compute = self.kernel_ms.iter().sum();
        self.seen.copy = cur;
        self.read_stepped(w, skip, false, &mut t);
        self.last = t;
    }

    /// Writes cell `i`'s gas and its energy into the state's copy `copy`, as `c` has them.
    fn send_gas(&mut self, copy: u32, i: usize, c: &fv_core::cell::Cell) {
        let (s, l, gw) = (self.slot_of[i / BRICK_CELLS], i % BRICK_CELLS, self.gas_words());
        let ([(g, _), (h, _), _], base) = (self.brick_runs(s), copy as usize * self.copy_words);
        for k in 0..GASES {
            let v = [c.gas[k].0 as u32, (c.gas[k].0 as u64 >> 32) as u32];
            self.queue.write_buffer(&self.state, ((base + g + gw * (k * BRICK_CELLS + l)) * 4) as u64, bytemuck::cast_slice(&v[..gw]));
        }
        let v = [c.energy.0 as u32, (c.energy.0 as u64 >> 32) as u32];
        self.queue.write_buffer(&self.state, ((base + h + 2 * l) * 4) as u64, bytemuck::cast_slice(&v));
        self.traffic.up += ((GASES * gw + 2) * 4) as u64;
    }

    /// Words of a brick's three runs.
    fn brick_words(&self) -> usize { (self.gas_words() * GASES + 6 + SOLID_WORDS) * BRICK_CELLS }

    /// Brings the GPU's state and face velocities up to the world's and
    /// `vel`'s: what differs from what it holds since the last of the
    /// levels' phases here (what the CPU's own phases, commands and regrids
    /// changed), and bricks new to their slots whole.
    fn send_changed(&mut self, w: &World, vel: &dyn FaceVelocity, t: &mut Timings) {
        self.sync_outside(w);
        self.resident = None;
        self.newest = None;
        let (bw, vw) = (self.brick_words(), 3 * (BRICK_CELLS + B * B));
        let mut seen = std::mem::take(&mut self.seen);
        if seen.known.len() != self.slots {
            seen = Seen { copy: 0, known: vec![false; self.slots], state: vec![0; self.slots * bw], vel: vec![0; self.slots * vw] };
        }
        let mut up = 0u64;
        let vlow = self.slots * 3 * BRICK_CELLS;
        let t0 = Instant::now();
        let vv = self.pack_vel(w, vel);
        for (b, &s) in self.slot_of.iter().enumerate() {
            let known = seen.known[s];
            let runs = self.brick_runs(s);
            let new = self.pack_brick(&w.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS]);
            let mut at = s * bw;
            for (r, ((o, n), new)) in runs.into_iter().zip(&new).enumerate() {
                let old = &mut seen.state[at..at + n];
                let base = if r < 2 { seen.copy as usize * self.copy_words + o } else { o };
                let mut send = |q: std::ops::Range<usize>| {
                    self.queue.write_buffer(&self.state, ((base + q.start) * 4) as u64, bytemuck::cast_slice(&new[q.clone()]));
                    up += q.len() as u64 * 4;
                };
                if known { changed_runs(old, new, &mut send) } else { send(0..n) }
                old.copy_from_slice(new);
                at += n;
            }
            // The velocities: the cells' + faces, then the lower boundary's.
            let (cells, low) = (3 * BRICK_CELLS, 3 * B * B);
            let mut at = s * vw;
            for (o, n) in [(s * cells, cells), (vlow + s * low, low)] {
                let new: &[u32] = bytemuck::cast_slice(&vv[o..o + n]);
                let old = &mut seen.vel[at..at + n];
                let mut send = |q: std::ops::Range<usize>| {
                    self.queue.write_buffer(&self.vel, ((o + q.start) * 4) as u64, bytemuck::cast_slice(&new[q.clone()]));
                    up += q.len() as u64 * 4;
                };
                if known { changed_runs(old, new, &mut send) } else { send(0..n) }
                old.copy_from_slice(new);
                at += n;
            }
            seen.known[s] = true;
        }
        self.queue.write_buffer(&self.tallies, (self.slots * 8 * 16 * 4) as u64, bytemuck::cast_slice(&[0u32]));
        self.traffic.up += up + 4;
        self.seen = seen;
        t.upload += ms(t0);
    }

    /// The refined bricks as a phase left them, into the world as
    /// `World::run_phase` would (coarse bricks' cells and next cells are
    /// the same already): their gas and heat, or, after carrying (`heat`
    /// false: it moves no solid's heat), their gas and its energy. And the
    /// tallies of those on the box's edge (no other's can be other than zero).
    fn read_stepped(&mut self, w: &mut World, skip: &[bool], heat: bool, t: &mut Timings) {
        let t0 = Instant::now();
        let (gw, copy) = (self.gas_words(), self.seen.copy as usize * self.copy_words);
        let gas_n = gw * GASES * BRICK_CELLS;
        let heat_n = if heat { 6 } else { 2 } * BRICK_CELLS;
        let stepped: Vec<usize> = (0..w.bricks()).filter(|&b| !skip[b]).collect();
        let at_edge = |b: usize| fv_core::world::FACE_STEPS.iter().any(|&k| {
            let d = fv_core::world::NEIGHBOUR_STEPS[k];
            let q: [i32; 3] = core::array::from_fn(|a| w.index.keys[b][a] + d[a]);
            q.iter().zip([w.bx, w.by, w.bz]).any(|(&v, n)| v < 0 || v as usize >= n)
        });
        let edge: Vec<usize> = stepped.iter().copied().filter(|&b| at_edge(b)).collect();
        let mut items = vec![Item::Copy(Buf::Tallies, self.slots * 8 * 16, Buf::Read, 0, 1)];
        let mut n = 1;
        for &b in &stepped {
            let [(g, _), (h, _), _] = self.brick_runs(self.slot_of[b]);
            for (o, words) in [(copy + g, gas_n), (copy + h, heat_n)] { items.push(Item::Copy(Buf::State, o, Buf::Read, n, words)); n += words }
        }
        for &b in &edge { items.push(Item::Copy(Buf::Tallies, self.slot_of[b] * 8 * 16, Buf::Read, n, 8 * 16)); n += 8 * 16 }
        self.submit(&items);
        let data = self.read_words(n);
        t.readback += ms(t0);
        assert_eq!(data[0], 0, "a gas mass left the compact cell's u32 range");
        let t0 = Instant::now();
        let get = |o: usize| (data[o] as u64 | (data[o + 1] as u64) << 32) as i64;
        let mut o = 1;
        let mut next = core::mem::take(&mut w.next);
        let bw = self.brick_words();
        for &b in &stepped {
            let s = self.slot_of[b];
            let seen = &mut self.seen.state[s * bw..(s + 1) * bw];
            seen[..gas_n].copy_from_slice(&data[o..o + gas_n]);
            let h = o + gas_n;
            seen[gas_n..gas_n + heat_n].copy_from_slice(&data[h..h + heat_n]);
            for l in 0..BRICK_CELLS {
                let mut c = w.cells[b * BRICK_CELLS + l];
                for k in 0..GASES { let q = o + gw * (k * BRICK_CELLS + l); c.gas[k].0 = if gw == 1 { data[q] as i64 } else { get(q) } }
                c.energy.0 = get(h + 2 * l);
                if heat { c.solid_energy.0 = get(h + 2 * (BRICK_CELLS + l)); c.skin.0 = get(h + 2 * (2 * BRICK_CELLS + l)) }
                next[b * BRICK_CELLS + l] = c;
            }
            o = h + heat_n;
        }
        for &b in &edge {
            let mut tally = fv_core::world::Tally::default();
            for tile in 0..8 {
                let q = o + tile * 16;
                tally.energy_in += get(q);
                for k in 0..GASES { tally.gas_in[k] += get(q + 2 + 2 * k) }
            }
            w.tallies[b].add(&tally);
            o += 8 * 16;
        }
        core::mem::swap(&mut w.cells, &mut next);
        w.next = next;
        t.unpack += ms(t0);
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
            so[BRICK_CELLS + l] = c.marks() as u32 | (c.caught as u32) << 16;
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
            c.set_marks(f(1) as u8); c.caught = (f(1) >> 16) as u16;
            for j in 0..3 { c.solid[j].0 = f64_(2 + 2 * j) }
            c.water.0 = f64_(8); c.nuclear.0 = f64_(10); c.flame.0 = f64_(12);
        }
    }

    /// The tallies read back (`slots·8·16` words, then the compact-range
    /// flag) added to the world's.
    pub(crate) fn add_tallies(&self, w: &mut World, data: &[u32]) {
        assert_eq!(data[self.slots * 8 * 16], 0, "a gas mass left the compact cell's u32 range");
        let get = |o: usize| (data[o] as u64 | (data[o + 1] as u64) << 32) as i64;
        for b in 0..self.slot_of.len() {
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
