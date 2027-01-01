//! The radiation phase on the GPU (round 6 of the GPU spike): leaves the
//! world and the [`Light`] exactly as [`fv_core::rad::radiate`] (the packet
//! method, `Radiation::Packets`) would.
//!
//! Every per-tick step runs in `rad.wgsl` in integers: each cell's emission
//! (counted, then an exclusive prefix sum over cells in cell order gives
//! each its packet slots, then written), this tick's part of the steady
//! sources (the sky, the surroundings through the box's sides, the sunward
//! sides; `rad::steady_part`), every packet and beam traced with its own
//! random stream, deposits as commutative 64-bit integer adds, and
//! `settle`. The steady sources' cache, all four parts, stays on the GPU.
//! With no cache yet, every part is traced: the three that aren't the
//! tick's own each in a pass of its own before the tick's. The host works out only what is
//! the same for the whole world this tick (the sky's temperature, which is
//! a float function of the air's, and the sunlight and skylight per column
//! face) and uploads it as integers.
//!
//! [`GpuRadiation::radiate`] uploads the world's state each call and reads
//! the results back. Made with [`GpuRadiation::on_pool`] it can instead run
//! on the state a [`crate::pool::PoolDiffusion`] left on the GPU (see
//! [`crate::whole`]): `rad_gather` copies the pool's cells into its own
//! layout and `rad_settle` writes the results back into the pool.

use crate::{constants, ms, Timings};
use fv_core::rad::{self, Light, Sky, Steady, SteadyPart, STEADY_PARTS};
use fv_core::substance::*;
use fv_core::tables::{k_index, tables};
use fv_core::units::*;
use fv_core::world::{World, TICK};
use std::time::Instant;

const ONE: i64 = 1 << 16;
const CW: usize = 33;
const PW: usize = 12;
const BW: usize = 18;
const EW: usize = 14;
const RW: usize = 16;
/// The most cells that stand in the grid's for radiation in a tick
/// (`World::radiate_as`: sleeping pieces' cells, bug 88).
const OCC_MAX: usize = 8192;
const SUB_WORDS: usize = 24;
/// Words per cell of the steady cache: 10 (to_solid, to_gas, light ×3) a part.
const STEADY_WORDS: usize = 10 * STEADY_PARTS;
/// Words of world constants at the start of the table buffer.
const WC_WORDS: usize = 256;

/// The kernels, in the order a tick runs them.
const KERNELS: [&str; 11] = ["rad_optics", "rad_count", "rad_scan_local", "rad_scan_bricks", "rad_emit", "rad_trace", "rad_trace_steady", "rad_trace_beams", "rad_settle", "rad_trace_scatter", "rad_clear_bricks"];
/// The beams' scatter pool, in packet slots per beam slot (the pool grows
/// if a tick's beams scatter more; see `scatter` in rad.wgsl).
pub const SCATTER_SLOTS: usize = 16;

/// Where a brick pool keeps its state (pool.rs's layout), for `rad_gather`
/// and `rad_settle` on the pool.
#[derive(Copy, Clone, Debug, Default)]
pub struct PoolLayout { pub copy_words: usize, pub heat_base: usize, pub compact: bool }

/// Where the tables are in the table buffer (word offsets), as WGSL constants.
struct Layout { subs: usize, sigma: usize, bands: usize, sootb: usize, sootpm: usize, kir: usize, kvis: usize, heat: usize, cos: usize, sin: usize, abs: usize, slots: usize }

fn table_words(subs: &[Substance], slot_of: &[usize]) -> (Vec<u32>, Layout) {
    let t = tables();
    let mut v = vec![0u32; WC_WORDS];
    let p64 = |v: &mut Vec<u32>, x: i64| { v.push(x as u32); v.push((x as u64 >> 32) as u32) };
    let subs_at = v.len();
    for s in subs {
        let start = v.len();
        p64(&mut v, s.full_mass.0); p64(&mut v, s.porosity.0 as i64); v.push(s.permeable as u32);
        p64(&mut v, s.surface_per_volume); p64(&mut v, s.specific_heat.0);
        for b in 0..4 { p64(&mut v, rad::band_albedo(s, b) as i64) }
        p64(&mut v, s.optics.ionising_cm2_per_g); p64(&mut v, s.decay_per_tick as i64); p64(&mut v, s.penetrating.0 as i64);
        v.resize(start + SUB_WORDS, 0);
    }
    let sigma = v.len();
    for &x in &t.sigma_t4 { p64(&mut v, x) }
    let bands = v.len();
    for row in &t.bands { for &x in row { p64(&mut v, x as i64) } }
    let sootb = v.len();
    for row in &t.soot_bands { for &x in row { p64(&mut v, x as i64) } }
    // soot_planck_mean: the soot emission row's sum.
    let sootpm = v.len();
    for row in &t.soot_emission { p64(&mut v, row.iter().sum::<u64>() as i64) }
    let kir = v.len();
    for &x in &t.soot_kappa_ir { p64(&mut v, x) }
    let kvis = v.len();
    for &x in &t.soot_kappa_vis { p64(&mut v, x) }
    let heat = v.len();
    v.extend(t.heating_permille.iter().map(|&x| u32::try_from(x).expect("heating per mille")));
    let (c, s) = rad::trig_q16();
    let cos = v.len();
    v.extend(c.iter().map(|&x| i32::try_from(x).expect("trig fits i32") as u32));
    let sin = v.len();
    v.extend(s.iter().map(|&x| i32::try_from(x).expect("trig fits i32") as u32));
    let abs = v.len();
    for &x in rad::absorb_table() { p64(&mut v, x as i64) }
    let slots = v.len();
    v.extend(slot_of.iter().map(|&s| s as u32));
    (v, Layout { subs: subs_at, sigma, bands, sootb, sootpm, kir, kvis, heat, cos, sin, abs, slots })
}

/// fv-core's radiation constants and the table layout, as WGSL.
fn rad_constants(l: &Layout, pl: PoolLayout, hz: usize) -> String {
    let i = |v: i64| i32::try_from(v).expect("constant fits in i32");
    let u = |v: u64| u32::try_from(v).expect("constant fits in u32");
    let kappa: Vec<String> = (0..4).map(|b| i(rad::water_kappa(b)).to_string()).collect();
    format!(
        "const R_SUBS: u32 = {}u;\nconst R_SIGMA: u32 = {}u;\nconst R_BANDS: u32 = {}u;\nconst R_SOOTB: u32 = {}u;\nconst R_SOOTPM: u32 = {}u;\nconst R_KIR: u32 = {}u;\nconst R_KVIS: u32 = {}u;\nconst R_HEAT: u32 = {}u;\nconst R_COS: u32 = {}u;\nconst R_SIN: u32 = {}u;\nconst R_ABS: u32 = {}u;\n\
         const R_QUANTUM: u32 = {}u;\nconst R_VQUANTUM: u32 = {}u;\nconst R_MAXPER: u32 = {}u;\nconst R_STEP_DIV: u32 = {}u;\nconst R_STEPS: u32 = {}u;\nconst R_BOUNCES: u32 = {}u;\n\
         const R_WATER_KAPPA = array<i32, 4>({});\nconst R_WATER_ALB_IR: u32 = {}u;\nconst R_DROP_ALB_IR: u32 = {}u;\nconst R_DROP_ALB_VIS: u32 = {}u;\nconst R_WATER_PER_CELL: i32 = {};\n\
         const R_SOOT_DIV: i32 = {};\nconst R_DROP_DIV: i32 = {};\nconst R_VOL: i32 = {};\nconst R_FACE_MM2: i32 = {};\nconst R_SKIN_PERMILLE: i32 = {};\nconst R_CHAR_SH: i32 = {};\nconst R_WATER_SH: i32 = {};\nconst R_MAX_SIGMA: u32 = {}u;\n\
         const R_FLAME_GLOW: i32 = {};\nconst R_FLAME_K: u32 = {}u;\nconst R_SUN_K: u32 = {}u;\nconst R_HZ: u32 = {}u;\nconst R_HZ_CLOSED: i32 = {};\n\
         const P_SLOTS: u32 = {}u;\nconst P_COPY_WORDS: u32 = {}u;\nconst P_HEAT_BASE: u32 = {}u;\nconst P_COMPACT: u32 = {}u;\n",
        l.subs, l.sigma, l.bands, l.sootb, l.sootpm, l.kir, l.kvis, l.heat, l.cos, l.sin, l.abs,
        u(rad::QUANTUM as u64), u(rad::VISIBLE_QUANTUM as u64), u(rad::MAX_PER_CELL as u64), 1_000_000 / rad::QUANTUM_STEP_MK, rad::MAX_STEPS, rad::MAX_BOUNCES,
        kappa.join(", "), u(rad::water_albedo(rad::IR)), u(rad::drop_albedo(rad::IR)), u(rad::drop_albedo(rad::RED)), i(WATER_PER_CELL.0),
        i(2_500 * FACE_MM2 / 10_000), i(16_667 * FACE_MM2 / 10_000), i(CELL_VOLUME_ML), i(FACE_MM2), i(fv_core::cell::SKIN_PERMILLE),
        i(CHAR_SPECIFIC_HEAT.0), i(WATER_SPECIFIC_HEAT.0), fv_core::tables::MAX_SIGMA,
        i(fv_core::chem::FLAME_GLOW.0), k_index(fv_core::chem::FLAME_GLOW.0), rad::SUN_K, u(hz as u64), rad::HORIZON_CLOSED,
        l.slots, pl.copy_words, pl.heat_base, pl.compact as u32,
    )
}

/// The radiation shader with fv-core's constants in front of it.
pub fn rad_shader_source() -> String {
    let (words, l) = table_words(&table(), &[]);
    constants() + &rad_constants(&l, PoolLayout::default(), words.len()) + include_str!("common.wgsl") + include_str!("rad.wgsl")
}

/// What is the same for every cell this tick (rad.wgsl's W_* indices).
fn world_constants(w: &World, sky: &Sky) -> Vec<u32> {
    let t = tables();
    let energy = |p: i64| (Power(p) * TICK).0;
    let e_face = energy(t.sigma_t4[k_index(w.ambient.0)] * FACE_MM2 / 1_000_000);
    let t_sky = rad::sky_temperature(sky, w.ambient);
    let e_sky = energy(t.sigma_t4[k_index(t_sky.0)] * FACE_MM2 / 1_000_000);
    let sun_bands = t.bands[rad::SUN_K as usize];
    let sun_split = |cos: i64| -> [i64; 4] {
        let e = energy(sky.sun_w_m2 * FACE_MM2 * cos / ONE);
        sun_bands.map(|share| Fraction(share).of(e).max(0))
    };
    // rad::moon_split's parts: whole µJ, and the thousandths a roll in 0..1000 must fall below.
    let moon_parts = |cos: i64| -> ([i64; 4], [i64; 4]) {
        let nj = sky.moon_uw_m2 as i128 * FACE_MM2 as i128 * cos.max(0) as i128 / ONE as i128 * TICK.0 as i128 / 1_000_000;
        let weight: [i128; 4] = core::array::from_fn(|b| Fraction(sun_bands[b]).of(1_000_000) as i128 * rad::MOON_REFLECTANCE[b] as i128);
        let sum: i128 = weight.iter().sum();
        let part: [i128; 4] = core::array::from_fn(|b| nj * weight[b] / sum.max(1));
        let parts = (part.map(|p| (p / 1_000) as i64), part.map(|p| (p % 1_000) as i64));
        // The same as fv-core's own split, for rolls at both ends.
        debug_assert_eq!(rad::moon_split(sky, cos, |_| 999), parts.0);
        debug_assert_eq!(rad::moon_split(sky, cos, |_| 0), core::array::from_fn(|b| parts.0[b] + i64::from(parts.1[b] > 0)));
        parts
    };
    let mut k = vec![0i64; WC_WORDS / 2];
    let mut put = |at: usize, v: &[i64]| k[at..at + v.len()].copy_from_slice(v);
    put(0, &[w.seed as i64, w.tick as i64, k_index(w.ambient.0) as i64, k_index(t_sky.0) as i64, sky.sun_w_m2]);
    put(5, &sky.sun_dir);
    put(8, &[sky.moon_uw_m2]);
    put(9, &sky.moon_dir);
    put(12, &sun_split((-sky.sun_dir[2]).max(0)));
    let sky_mj = energy(sky.sky_w_m2 * FACE_MM2);
    put(16, &[sky_mj]);
    put(17, &rad::split_steady(sky_mj));
    put(21, &[e_sky]);
    put(22, &rad::split_steady(e_sky));
    let top = moon_parts(-sky.moon_dir[2]);
    put(26, &top.0);
    put(30, &top.1);
    for axis in 0..2 {
        if sky.sun_w_m2 != 0 { put(34 + 4 * axis, &sun_split(sky.sun_dir[axis].abs())) }
        let m = moon_parts(sky.moon_dir[axis].abs());
        put(42 + 4 * axis, &m.0);
        put(50 + 4 * axis, &m.1);
    }
    put(58, &rad::split_steady(e_face));
    put(62, &rad::split_steady(e_sky));
    put(66, &[e_face]);
    k.iter().flat_map(|&x| [x as u32, (x as u64 >> 32) as u32]).collect()
}

/// How many threads the packet-tracing kernels run on this adapter. A GPU:
/// one a packet (it has more lanes than there are packets, and each
/// thread's walk is then as short as it can be). A CPU adapter (lavapipe,
/// SwiftShader): 256, each taking the next packet when its own is spent,
/// so its few SIMD lanes aren't left idle by long packets. `FV_TRACE_THREADS`
/// overrides it (for profiling; at least 64).
pub fn trace_threads_for(info: &wgpu::AdapterInfo) -> u32 {
    if let Some(v) = std::env::var("FV_TRACE_THREADS").ok().and_then(|v| v.parse::<u32>().ok()) { return v.max(64) }
    if info.device_type == wgpu::DeviceType::Cpu { 256 } else { u32::MAX }
}

/// A device for the radiation alone (a real GPU if there is one, else a software one).
pub(crate) fn device() -> Result<(wgpu::Device, wgpu::Queue, wgpu::AdapterInfo), String> {
    let instance = crate::instance();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance, force_fallback_adapter: false, compatible_surface: None, ..Default::default()
    })).map_err(|e| format!("no GPU adapter: {e}"))?;
    let info = adapter.get_info();
    let mut limits = wgpu::Limits::default();
    let al = adapter.limits();
    limits.max_storage_buffer_binding_size = al.max_storage_buffer_binding_size;
    limits.max_buffer_size = al.max_buffer_size;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { label: Some("fv-gpu radiation"), required_limits: limits, ..Default::default() }))
        .map_err(|e| format!("no GPU device: {e}"))?;
    Ok((device, queue, info))
}

/// The radiation phase on the GPU, for worlds of one size.
pub struct GpuRadiation {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pipelines: Vec<wgpu::ComputePipeline>,
    bgl: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    /// rad_gather and its bind group (on a pool only).
    gather: Option<(wgpu::ComputePipeline, wgpu::BindGroup)>,
    /// The pool's state (binding 8; a stand-in when not on a pool).
    pool_state: wgpu::Buffer,
    /// Words in one copy of the pool's state.
    pool_copy_words: usize,
    params: wgpu::Buffer,
    /// Each pass's parameters (`PARAM_SLOTS` slots of 16 words), copied
    /// into `params` before the pass.
    params_all: wgpu::Buffer,
    cells: wgpu::Buffer,
    table: wgpu::Buffer,
    scratch: wgpu::Buffer,
    packets: wgpu::Buffer,
    out: wgpu::Buffer,
    acc: wgpu::Buffer,
    steady: wgpu::Buffer,
    indirect: wgpu::Buffer,
    read: wgpu::Buffer,
    n: usize,
    bricks: usize,
    /// Packet slots: the emitted, the steady sources', the beams.
    pub capacity: [usize; 3],
    /// Packet slots in the beams' scatter pool.
    pub scatter_capacity: usize,
    /// The ticks the steady cache's parts on the GPU were traced on.
    ///
    /// `prepare` re-uploads the CPU's cache only when these differ from its
    /// `traced`. That is enough because a cache with the same four ticks is
    /// the same cache: within one `Sim` the parts are traced in tick order
    /// and each tick's part is traced once, and a checkpoint import builds a
    /// fresh `Sim` (and so a fresh `GpuRadiation`, starting at `None`). Code
    /// that swaps `light.steady` under a live `GpuRadiation` must call
    /// [`GpuRadiation::forget_steady`] first, or it keeps depositing the old
    /// cache.
    steady_on_gpu: Option<[u64; STEADY_PARTS]>,
    /// Where rad::Horizon starts in `table` (words), and the one it holds.
    horizon_at: usize,
    /// Where in the table the cells standing in the grid's start, the cells
    /// the GPU has numbered there, and how many this tick's read-back holds.
    occ_at: usize,
    occ_on_gpu: Vec<usize>,
    occ_n: usize,
    horizon_on_gpu: Option<rad::Horizon>,
    /// Packets and beams of the last tick: emitted, steady, beams (the
    /// most in any of its passes).
    pub counts: [usize; 3],
    /// The beams' scatters in the last tick (the most in any of its passes).
    pub scatters: usize,
    /// The most threads a packet-tracing kernel runs; each takes the next
    /// packet when its own is spent (`walk_list` in rad.wgsl). Results are
    /// the same whatever it is. See [`trace_threads_for`].
    pub trace_threads: u32,
    pub last: Timings,
    /// When set, each kernel is its own submit, timed (`kernel_ms`).
    pub profile: bool,
    /// The kernels' times in the last tick, ms, by name (with `profile`).
    pub kernel_ms: Vec<(&'static str, f64)>,
}

fn dispatch_2d(groups: usize) -> (u32, u32) {
    let g = groups as u32;
    if g <= 65_535 { (g, 1) } else { (65_535, g.div_ceil(65_535)) }
}

impl GpuRadiation {
    /// On a device of its own.
    pub fn new(w: &World) -> Result<GpuRadiation, String> {
        let (device, queue, info) = device()?;
        let mut g = Self::with_device(device, queue, w);
        g.trace_threads = trace_threads_for(&info);
        Ok(g)
    }

    /// On a device shared with the other phases (e.g. [`crate::pool::PoolDiffusion`]'s).
    pub fn with_device(device: wgpu::Device, queue: wgpu::Queue, w: &World) -> GpuRadiation {
        let ident: Vec<usize> = (0..w.bricks()).collect();
        Self::build(device, queue, w, None, &ident, PoolLayout::default())
    }

    /// On a pool's device, able to run on the state it keeps (its buffer
    /// `state`, laid out as `layout`, brick b in slot `slot_of[b]`).
    pub fn on_pool(device: wgpu::Device, queue: wgpu::Queue, w: &World, state: &wgpu::Buffer, slot_of: &[usize], layout: PoolLayout) -> GpuRadiation {
        Self::build(device, queue, w, Some(state), slot_of, layout)
    }

    fn build(device: wgpu::Device, queue: wgpu::Queue, w: &World, pool: Option<&wgpu::Buffer>, slot_of: &[usize], pl: PoolLayout) -> GpuRadiation {
        assert!(w.nx.max(w.ny).max(w.nz) < 1 << 14, "positions are kept in i32 (Q16 cells)");
        let n = w.cells.len();
        let bricks = w.bricks();
        let (words, layout) = table_words(&w.subs, slot_of);
        let src = constants() + &rad_constants(&layout, pl, words.len()) + include_str!("common.wgsl") + include_str!("rad.wgsl");
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("rad"), source: wgpu::ShaderSource::Wgsl(src.into()) });
        use wgpu::BufferUsages as U;
        let buf = |label: &str, words: usize, usage: wgpu::BufferUsages| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: (words.max(4) * 4) as u64, usage, mapped_at_creation: false });
        let params = buf("rad params", 16, U::UNIFORM | U::COPY_DST);
        let params_all = buf("rad params by pass", 16 * STEADY_PARTS, U::COPY_SRC | U::COPY_DST);
        let cells = buf("rad cells", n * CW, U::STORAGE | U::COPY_DST);
        let pool_state = match pool { Some(b) => b.clone(), None => buf("rad no pool", 4, U::STORAGE) };
        // The tables, then rad::Horizon's four sides (uploaded when it
        // changes), then the cells standing in the grid's (see `stand_ins`).
        let occ_at = words.len() + 2 * (w.nx + w.ny) * w.nz;
        let table = buf("rad table", occ_at + n + OCC_MAX * CW, U::STORAGE | U::COPY_DST);
        queue.write_buffer(&table, 0, bytemuck::cast_slice(&words));
        queue.write_buffer(&table, (4 * occ_at) as u64, bytemuck::cast_slice(&vec![u32::MAX; n]));
        let scratch = buf("rad scratch", 4 * n + 3 * bricks + 19 + bricks, U::STORAGE | U::COPY_SRC | U::COPY_DST);
        let out = buf("rad out", n * (EW + RW) + 8 * OCC_MAX, U::STORAGE | U::COPY_SRC);
        let acc = buf("rad deposits", 22 * n + 6 * bricks + 4, U::STORAGE | U::COPY_SRC | U::COPY_DST);
        let steady = buf("rad steady", STEADY_WORDS * n + 4 * STEADY_PARTS * bricks, U::STORAGE | U::COPY_SRC | U::COPY_DST);
        let indirect = buf("rad indirect", 12, U::INDIRECT | U::COPY_DST);
        let read = buf("rad read", n * (EW + RW) + STEADY_WORDS * n + 4 * STEADY_PARTS * bricks + 6 * bricks + 8 * OCC_MAX + 4, U::MAP_READ | U::COPY_DST);
        // One part of the steady sources a pass: about a quarter of them
        // (more slots are made if they don't fit).
        let capacity = [4 * n, n / 2, 64 + n / 32];
        let scatter_capacity = SCATTER_SLOTS * capacity[2];
        let packets = Self::packet_buffer(&device, capacity, scatter_capacity);
        let entries: Vec<wgpu::BindGroupLayoutEntry> = (0..9u32).map(|b| wgpu::BindGroupLayoutEntry {
            binding: b, visibility: wgpu::ShaderStages::COMPUTE, count: None,
            ty: wgpu::BindingType::Buffer {
                ty: if b == 0 { wgpu::BufferBindingType::Uniform } else { wgpu::BufferBindingType::Storage { read_only: b <= 2 } },
                has_dynamic_offset: false, min_binding_size: None,
            },
        }).collect();
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("rad"), entries: &entries });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("rad"), bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
        let pipelines = KERNELS.iter().map(|e| device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(e), layout: Some(&layout), module: &module, entry_point: Some(e), compilation_options: Default::default(), cache: None,
        })).collect();
        let bind_group = Self::bind(&device, &bgl, [&params, &cells, &table, &scratch, &packets, &out, &acc, &steady, &pool_state]);
        // rad_gather's own layout: the parameters, the table, the pool, the cells (written).
        let gather = pool.map(|_| {
            let e = |b: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry { binding: b, visibility: wgpu::ShaderStages::COMPUTE, count: None, ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None } };
            let st = |ro| wgpu::BufferBindingType::Storage { read_only: ro };
            let gl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("rad gather"), entries: &[e(0, wgpu::BufferBindingType::Uniform), e(2, st(true)), e(8, st(false)), e(9, st(false))] });
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("rad gather"), bind_group_layouts: &[Some(&gl)], immediate_size: 0 });
            let pipe = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("rad_gather"), layout: Some(&pl), module: &module, entry_point: Some("rad_gather"), compilation_options: Default::default(), cache: None });
            let ent = [(0, &params), (2, &table), (8, &pool_state), (9, &cells)].map(|(b, x)| wgpu::BindGroupEntry { binding: b, resource: x.as_entire_binding() });
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("rad gather"), layout: &gl, entries: &ent });
            (pipe, bg)
        });
        GpuRadiation { device, queue, pipelines, bgl, bind_group, gather, pool_state, pool_copy_words: pl.copy_words, params, params_all, cells, table, scratch, packets, out, acc, steady, indirect, read, n, bricks, capacity,
            scatter_capacity, steady_on_gpu: None, horizon_at: words.len(), horizon_on_gpu: None, occ_at, occ_on_gpu: Vec::new(), occ_n: 0, counts: [0; 3], scatters: 0, trace_threads: u32::MAX, last: Timings::default(), profile: false, kernel_ms: Vec::new() }
    }

    fn packet_buffer(device: &wgpu::Device, cap: [usize; 3], scatters: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor { label: Some("rad packets"), size: (((cap[0] + cap[1] + scatters) * PW + cap[2] * BW).max(4) * 4) as u64, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false })
    }

    fn bind(device: &wgpu::Device, bgl: &wgpu::BindGroupLayout, bufs: [&wgpu::Buffer; 9]) -> wgpu::BindGroup {
        let entries: Vec<wgpu::BindGroupEntry> = (0..9).map(|b| wgpu::BindGroupEntry { binding: b as u32, resource: bufs[b].as_entire_binding() }).collect();
        device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("rad"), layout: bgl, entries: &entries })
    }

    /// The beams' scatter pool's size in packets (it grows when a tick
    /// needs more, and the tick runs again). The results are the same
    /// whatever the size.
    pub fn set_scatter_capacity(&mut self, k: usize) {
        self.scatter_capacity = k;
        self.grow([0; 4]);
    }
    /// Forget the steady cache held on the GPU, so the next tick uploads the
    /// CPU's (call it after replacing `light.steady` under this object).
    pub fn forget_steady(&mut self) { self.steady_on_gpu = None }

    fn grow(&mut self, need: [usize; 4]) {
        for k in 0..3 { if need[k] > self.capacity[k] { self.capacity[k] = need[k] + need[k] / 4 + 1024 } }
        if need[3] > self.scatter_capacity { self.scatter_capacity = need[3] + need[3] / 4 + 1024 }
        self.packets = Self::packet_buffer(&self.device, self.capacity, self.scatter_capacity);
        self.bind_group = Self::bind(&self.device, &self.bgl, [&self.params, &self.cells, &self.table, &self.scratch, &self.packets, &self.out, &self.acc, &self.steady, &self.pool_state]);
    }

    fn pack_cells(w: &World) -> Vec<u32> {
        let mut v = Vec::with_capacity(w.cells.len() * CW);
        for c in &w.cells { Self::pack_cell(&mut v, c) }
        v
    }

    fn pack_cell(v: &mut Vec<u32>, c: &fv_core::cell::Cell) {
        let p64 = |v: &mut Vec<u32>, x: i64| { v.push(x as u32); v.push((x as u64 >> 32) as u32) };
        v.push(c.substance as u32);
        for m in c.solid { p64(v, m.0) }
        p64(v, c.water.0);
        for m in c.gas { p64(v, m.0) }
        for e in [c.energy, c.solid_energy, c.skin, c.nuclear, c.flame] { p64(v, e.0) }
    }

    /// Uploads `World::radiate_as` for a tick on a pool: `rad_gather` puts
    /// each cell in its place and `rad_settle` sends it back settled (read
    /// back into `radiate_as` by `unpack`), leaving the pool's own.
    pub(crate) fn stand_ins(&mut self, w: &World) {
        let n = self.n;
        assert!(w.radiate_as.len() <= OCC_MAX, "{} cells stand in the grid's for radiation, room for {OCC_MAX}", w.radiate_as.len());
        let idx: Vec<usize> = w.radiate_as.iter().map(|&(i, _)| i).collect();
        if idx != self.occ_on_gpu {
            let word = |q: &wgpu::Queue, i: usize, v: u32| q.write_buffer(&self.table, (4 * (self.occ_at + i)) as u64, bytemuck::cast_slice(&[v]));
            for &i in &self.occ_on_gpu { if !idx.contains(&i) { word(&self.queue, i, u32::MAX) } }
            for (k, &i) in idx.iter().enumerate() { word(&self.queue, i, k as u32) }
            self.occ_on_gpu = idx;
        }
        if !w.radiate_as.is_empty() {
            let mut v = Vec::with_capacity(w.radiate_as.len() * CW);
            for (_, c) in &w.radiate_as { Self::pack_cell(&mut v, c) }
            self.queue.write_buffer(&self.table, (4 * (self.occ_at + n)) as u64, bytemuck::cast_slice(&v));
        }
        self.occ_n = w.radiate_as.len();
    }

    /// One tick of radiation: leaves `w` and `light` exactly as
    /// `fv_core::rad::radiate` (the packet method) would.
    pub fn radiate(&mut self, w: &mut World, sky: &Sky, light: &mut Light) {
        let n = self.n;
        assert_eq!(w.cells.len(), n, "GpuRadiation was made for another world size");
        // On the world's own cells (a caller puts any stand-ins in them: `rad::with_stand_ins`).
        self.occ_n = 0;
        let mut t = Timings::default();
        let t0 = Instant::now();
        let cells = Self::pack_cells(w);
        t.prepare = ms(t0);
        let t0 = Instant::now();
        self.queue.write_buffer(&self.cells, 0, bytemuck::cast_slice(&cells));
        t.upload = ms(t0);
        let mask = self.prepare(w, sky, light, &mut t);
        self.kernel_ms.clear();
        let data = loop {
            self.write_params(w, mask, None);
            let t0 = Instant::now();
            self.run(mask);
            t.compute += ms(t0);
            let t0 = Instant::now();
            let mut enc = self.device.create_command_encoder(&Default::default());
            let words = self.encode_read(&mut enc, mask, Back::Full, true);
            self.queue.submit([enc.finish()]);
            let data = map_words(&self.device, &self.read, words);
            t.readback += ms(t0);
            if self.fits(&data, words) { break data }
            self.kernel_ms.clear();
        };
        let t0 = Instant::now();
        self.unpack(w, light, &data, mask, Back::Full, true);
        t.unpack = ms(t0);
        self.last = t;
    }

    /// The parts of the steady sources traced this tick (`rad::steady_parts`:
    /// a bit each); uploads the steady cache in `light` if the GPU doesn't
    /// hold it, and this tick's world constants.
    pub(crate) fn prepare(&mut self, w: &World, sky: &Sky, light: &mut Light, t: &mut Timings) -> u8 {
        rad::refresh_horizon(w, light);
        let n = self.n;
        assert!(!light.record_bands, "the GPU radiation doesn't keep the per-band view (Light::record_bands)");
        let t0 = Instant::now();
        let mask = rad::steady_parts(w, light);
        // The parts the GPU deposits again must be the ones in `light`.
        let upload_steady = if mask.count_ones() != 1 { None } else {
            let st = light.steady.as_deref().expect("checked by steady_parts");
            (self.steady_on_gpu != Some(st.traced)).then(|| {
                let mut v = vec![0u32; STEADY_WORDS * n];
                for (k, p) in st.parts.iter().enumerate() {
                    for (i, d) in p.iter() {
                        let o = 10 * n * k + 10 * i;
                        for (j, x) in d.into_iter().enumerate() { v[o + 2 * j] = x as u32; v[o + 2 * j + 1] = (x as u64 >> 32) as u32 }
                    }
                }
                v
            })
        };
        let mut consts = world_constants(w, sky);
        (consts[2 * 67], consts[2 * 68]) = (self.occ_at as u32, (self.occ_at + n) as u32);
        t.prepare += ms(t0);
        let t0 = Instant::now();
        self.queue.write_buffer(&self.table, 0, bytemuck::cast_slice(&consts));
        if let Some(v) = &upload_steady { self.queue.write_buffer(&self.steady, 0, bytemuck::cast_slice(v)) }
        if self.horizon_on_gpu.as_ref() != Some(&light.horizon) {
            let v = light.horizon.flat();
            if !v.is_empty() { self.queue.write_buffer(&self.table, (4 * self.horizon_at) as u64, bytemuck::cast_slice(&v)) }
            self.horizon_on_gpu = Some(light.horizon.clone());
        }
        if mask.count_ones() == 1 { self.steady_on_gpu = light.steady.as_ref().map(|s| s.traced) }
        t.upload += ms(t0);
        mask
    }

    /// This tick's parameters, a slot a pass (see [`Self::passes`]);
    /// `pool`: the pool's state copy to run on.
    pub(crate) fn write_params(&mut self, w: &World, mask: u8, pool: Option<u32>) {
        let n = self.n;
        let pc = pool.map_or(0, |c| c as usize * self.pool_copy_words);
        let mut all = Vec::with_capacity(16 * STEADY_PARTS);
        for (part, emit) in Self::passes(w.tick, mask) {
            all.extend_from_slice(&[n as u32, w.nx as u32, w.ny as u32, w.nz as u32, w.bx as u32, w.by as u32, self.bricks as u32, part as u32,
                self.capacity[0] as u32, self.capacity[1] as u32, self.capacity[2] as u32, pool.is_some() as u32, pc as u32, self.scatter_capacity as u32, emit as u32, self.trace_threads]);
        }
        self.queue.write_buffer(&self.params_all, 0, bytemuck::cast_slice(&all));
    }

    /// A tick's passes, in order: (the part of the steady sources traced,
    /// whether it is the tick's own pass). The tick's own part is traced in
    /// its pass; the other parts in `mask` each in a store-only pass first.
    fn passes(tick: u64, mask: u8) -> Vec<(usize, bool)> {
        let own = (tick % rad::STEADY_EVERY) as usize;
        let mut v: Vec<(usize, bool)> = (0..STEADY_PARTS).filter(|&p| p != own && mask & 1 << p != 0).map(|p| (p, false)).collect();
        v.push((own, true));
        v
    }

    /// Whether the last run's packets fitted their slots (`data`: a
    /// read-back of `words` words, the totals last); if not, more slots.
    pub(crate) fn fits(&mut self, data: &[u32], words: usize) -> bool {
        // The most each list needed in any of the tick's passes, and the beams' scatters.
        let tot = words - 4;
        let need: [usize; 4] = core::array::from_fn(|k| data[tot + k] as usize);
        self.counts = [need[0], need[1], need[2]];
        self.scatters = need[3];
        if (0..3).all(|k| need[k] <= self.capacity[k]) && need[3] <= self.scatter_capacity { return true }
        // Too many packets for the slots: more slots, and the tick again.
        self.grow(need);
        false
    }

    fn run(&mut self, mask: u8) {
        let steps = self.steps(mask, false);
        if !self.profile {
            let mut enc = self.device.create_command_encoder(&Default::default());
            self.encode_steps(&mut enc, &steps);
            self.queue.submit([enc.finish()]);
            self.device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU poll");
            return;
        }
        // Each kernel on its own, timed (a pass's other steps with its first kernel).
        let mut at = 0;
        while at < steps.len() {
            let mut end = at;
            while !matches!(steps[end], Step::Job(..)) { end += 1 }
            let Step::Job(k, _) = steps[end] else { unreachable!() };
            // The indirect sizes are copied right after rad_emit.
            if matches!(steps.get(end + 1), Some(Step::Indirect)) { end += 1 }
            let t0 = Instant::now();
            let mut enc = self.device.create_command_encoder(&Default::default());
            self.encode_steps(&mut enc, &steps[at..=end]);
            self.queue.submit([enc.finish()]);
            self.device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU poll");
            self.kernel_ms.push((KERNELS[k], ms(t0)));
            at = end + 1;
        }
    }

    fn indirect_at(&self) -> u64 { ((4 * self.n + 3 * self.bricks + 3) * 4) as u64 }
    /// Where the totals' highest over the tick's passes are in `scratch`
    /// (words; then the beams' scatters' highest).
    fn most_at(&self) -> usize { 4 * self.n + 3 * self.bricks + 15 }

    /// A tick's steps, in order (after `rad_gather` when `gather`): for each
    /// pass (see [`Self::passes`]) its parameters, cleared deposits, and its
    /// kernels with their dispatches.
    fn steps(&self, mask: u8, gather: bool) -> Vec<Step> {
        let n = self.n;
        let cell_groups = dispatch_2d(n.div_ceil(64));
        let brick_groups = dispatch_2d(self.bricks);
        let mut v = vec![Step::ClearMost];
        // rad_gather reads the parameters too (the pool's copy, the cells):
        // the first pass's, put in place before it.
        if gather { v.extend([Step::Params(0), Step::Gather]) }
        for (slot, own) in self.pass_kinds(mask).into_iter().enumerate() {
            v.extend([Step::Params(slot), Step::ClearAcc]);
            if slot == 0 { v.extend([Step::Job(0, D::Direct(cell_groups)), Step::Job(10, D::Direct(brick_groups))]) }
            v.extend([Step::Job(1, D::Direct(cell_groups)), Step::Job(2, D::Direct(brick_groups)), Step::Job(3, D::Direct((1, 1))), Step::Job(4, D::Direct(cell_groups)), Step::Indirect]);
            if own { v.push(Step::Job(5, D::Indirect(0))) }
            v.extend([Step::Job(6, D::Indirect(12)), Step::Job(7, D::Indirect(24)), Step::Job(9, D::Indirect(36)), Step::Job(8, D::Direct(cell_groups))]);
        }
        v
    }

    /// Whether each of the tick's passes is its own (the rest store a part only).
    fn pass_kinds(&self, mask: u8) -> Vec<bool> {
        let k = mask.count_ones() as usize;
        (0..k).map(|j| j + 1 == k).collect()
    }

    fn encode_steps(&self, enc: &mut wgpu::CommandEncoder, steps: &[Step]) {
        let mut at = 0;
        while at < steps.len() {
            match steps[at] {
                Step::ClearMost => enc.clear_buffer(&self.scratch, (self.most_at() * 4) as u64, Some(16)),
                Step::ClearAcc => enc.clear_buffer(&self.acc, 0, None),
                Step::Params(slot) => enc.copy_buffer_to_buffer(&self.params_all, (slot * 64) as u64, &self.params, 0, 64),
                Step::Indirect => enc.copy_buffer_to_buffer(&self.scratch, self.indirect_at(), &self.indirect, 0, 48),
                Step::Gather => {
                    let (pipe, bg) = self.gather.as_ref().expect("made on a pool");
                    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("rad gather"), timestamp_writes: None });
                    pass.set_bind_group(0, bg, &[]);
                    pass.set_pipeline(pipe);
                    let (x, y) = dispatch_2d(self.n.div_ceil(64));
                    pass.dispatch_workgroups(x, y, 1);
                }
                Step::Job(..) => {
                    // A run of kernels in one compute pass.
                    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("rad"), timestamp_writes: None });
                    pass.set_bind_group(0, &self.bind_group, &[]);
                    while let Some(Step::Job(k, d)) = steps.get(at) {
                        pass.set_pipeline(&self.pipelines[*k]);
                        match d { D::Direct((x, y)) => pass.dispatch_workgroups(*x, *y, 1), D::Indirect(o) => pass.dispatch_workgroups_indirect(&self.indirect, *o) }
                        at += 1;
                    }
                    continue;
                }
            }
            at += 1;
        }
    }

    /// Records a tick's kernels (after `rad_gather` when `gather`: the
    /// cells from the pool's state).
    pub(crate) fn encode(&self, enc: &mut wgpu::CommandEncoder, mask: u8, gather: bool) {
        let steps = self.steps(mask, gather);
        self.encode_steps(enc, &steps);
    }

    /// Records the read-back into `read`: per cell the emission and results
    /// (`full`; else only the RW words, which on a pool hold the light),
    /// the parts of the steady cache traced this tick (per cell, when
    /// `steady`; their per-brick edges always), the per-brick tallies, then
    /// the three packet totals and the beams' scatters (the most of the
    /// tick's passes). Returns the
    /// words.
    pub(crate) fn encode_read(&self, enc: &mut wgpu::CommandEncoder, mask: u8, what: Back, steady: bool) -> usize {
        let n = self.n;
        let (from, out_w) = what.out(n);
        let mut at = 0;
        let mut copy = |enc: &mut wgpu::CommandEncoder, b: &wgpu::Buffer, o: usize, words: usize| {
            enc.copy_buffer_to_buffer(b, (o * 4) as u64, &self.read, (at * 4) as u64, (words * 4) as u64);
            at += words;
        };
        if out_w > 0 { copy(enc, &self.out, from, out_w) }
        let traced = (0..STEADY_PARTS).filter(|&p| mask & 1 << p != 0);
        if steady { for p in traced.clone() { copy(enc, &self.steady, 10 * n * p, 10 * n) } }
        for p in traced { copy(enc, &self.steady, STEADY_WORDS * n + 4 * self.bricks * p, 4 * self.bricks) }
        copy(enc, &self.acc, 22 * n, 6 * self.bricks);
        if self.occ_n > 0 { copy(enc, &self.out, n * (EW + RW), 8 * self.occ_n) }
        copy(enc, &self.scratch, self.most_at(), 4);
        at
    }

    pub(crate) fn read_buffer(&self) -> &wgpu::Buffer { &self.read }

    /// Parts of the steady cache on the GPU (a bit each in `parts`; per
    /// cell to_solid, to_gas, light ×3), read back one after another.
    pub(crate) fn read_steady(&self, parts: u8) -> Vec<u32> {
        let n = self.n;
        let mut enc = self.device.create_command_encoder(&Default::default());
        let mut at = 0;
        for p in (0..STEADY_PARTS).filter(|&p| parts & 1 << p != 0) {
            enc.copy_buffer_to_buffer(&self.steady, (10 * n * p * 4) as u64, &self.read, (at * 4) as u64, (10 * n * 4) as u64);
            at += 10 * n;
        }
        self.queue.submit([enc.finish()]);
        map_words(&self.device, &self.read, at)
    }

    /// The light of the last tick on a pool (glow, incident, dose), read back.
    pub(crate) fn read_light(&self, light: &mut Light) {
        let n = self.n;
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&self.out, (n * EW * 4) as u64, &self.read, 0, (n * RW * 4) as u64);
        self.queue.submit([enc.finish()]);
        let data = map_words(&self.device, &self.read, n * RW);
        Self::unpack_light(light, &data, n);
    }

    fn unpack_light(light: &mut Light, data: &[u32], n: usize) {
        let get = |o: usize| (data[o] as u64 | (data[o + 1] as u64) << 32) as i64;
        for i in 0..n {
            let r = i * RW;
            light.glow[i] = [get(r), get(r + 2), get(r + 4)];
            light.incident[i] = [get(r + 8), get(r + 10), get(r + 12)];
            light.dose[i] = get(r + 14);
        }
    }

    /// One part's per-cell arrays from `data` (10 words a cell from `at`).
    fn part_cells(data: &[u32], at: usize, n: usize, part: &mut SteadyPart) {
        let get = |o: usize| (data[o] as u64 | (data[o + 1] as u64) << 32) as i64;
        let edge = core::mem::take(&mut part.edge);
        *part = SteadyPart::gather(n, |i| core::array::from_fn(|j| get(at + 10 * i + 2 * j)), edge);
    }

    /// Writes a read-back (laid out as `encode_read` with `what`, `mask`,
    /// `steady`) into the world and light: the cells' energies (unless on a
    /// pool, where they went into its state), the light (when `light`;
    /// always for a full read-back), the parts of the steady cache traced
    /// this tick, and the edge tallies.
    pub(crate) fn unpack(&mut self, w: &mut World, light: &mut Light, data: &[u32], mask: u8, what: Back, steady: bool) {
        let n = self.n;
        let get = |o: usize| (data[o] as u64 | (data[o + 1] as u64) << 32) as i64;
        let out_w = what.out(n).1;
        if what == Back::Light {
            Self::unpack_light(light, &data[..out_w], n);
        } else if what == Back::Full {
            let res = n * EW;
            let mut next = core::mem::take(&mut w.next);
            for i in 0..n {
                let mut c = w.cells[i];
                let r = res + i * RW;
                c.energy.0 = get(r);
                c.solid_energy.0 = get(r + 2);
                c.skin.0 = get(r + 4);
                c.nuclear.0 = get(r + 6);
                c.flame = Energy::ZERO;
                next[i] = c;
                light.incident[i] = [get(r + 8), get(r + 10), get(r + 12)];
                light.dose[i] = get(r + 14);
                let e = i * EW;
                light.glow[i] = [get(e + 6), get(e + 8), get(e + 10)];
            }
            core::mem::swap(&mut w.cells, &mut next);
            w.next = next;
        }
        // The parts traced this tick replace theirs (with no cache yet, all
        // four: a new cache). Their per-cell arrays stay on the GPU unless
        // read (`steady`; else `fill_steady`): zeros or as last read till then.
        let traced: Vec<usize> = (0..STEADY_PARTS).filter(|&p| mask & 1 << p != 0).collect();
        let bricks = self.bricks;
        let mut st = match light.steady.take() {
            Some(s) if traced.len() == 1 => s,
            _ => Box::new(Steady::empty(n, bricks, w.tick)),
        };
        let mut at = out_w;
        for &p in &traced {
            st.traced[p] = w.tick;
            if steady { Self::part_cells(data, at, n, &mut st.parts[p]); at += 10 * n }
        }
        for &p in &traced {
            st.parts[p].edge = (0..bricks).map(|b| (get(at + 4 * b), get(at + 4 * b + 2))).collect();
            at += 4 * bricks;
        }
        self.steady_on_gpu = Some(st.traced);
        light.absorbed.clear();
        for b in 0..bricks {
            let (came, went) = st.edge(b);
            w.tallies[b].radiation_out += get(at + 6 * b) + went;
            w.tallies[b].radiation_in += came;
        }
        at += 6 * bricks;
        // The cells that stood in the grid's, settled.
        for k in 0..self.occ_n {
            let c = &mut w.radiate_as[k].1;
            let o = at + 8 * k;
            (c.energy.0, c.solid_energy.0, c.skin.0, c.nuclear.0) = (get(o), get(o + 2), get(o + 4), get(o + 6));
            c.flame = Energy::ZERO;
        }
        light.steady = Some(st);
    }

    /// Fills in the per-cell arrays of the parts (a bit each in `parts`)
    /// of a steady cache left on the GPU.
    pub(crate) fn fill_steady(&self, light: &mut Light, parts: u8) {
        let n = self.n;
        let Some(st) = light.steady.as_deref_mut() else { return };
        assert_eq!(self.steady_on_gpu, Some(st.traced), "the GPU holds this steady cache");
        let data = self.read_steady(parts);
        for (k, p) in (0..STEADY_PARTS).filter(|&p| parts & 1 << p != 0).enumerate() { Self::part_cells(&data, 10 * n * k, n, &mut st.parts[p]) }
    }
}

/// What a read-back holds per cell: the emission and results (`Full`),
/// the light only (`Light`, on a pool), or nothing (`Tallies`).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Back { Full, Light, Tallies }
impl Back {
    /// (first word in `out`, words).
    fn out(self, n: usize) -> (usize, usize) {
        match self { Back::Full => (0, n * (EW + RW)), Back::Light => (n * EW, n * RW), Back::Tallies => (0, 0) }
    }
}

/// A kernel's dispatch: direct (groups) or indirect (offset).
#[derive(Copy, Clone)]
enum D { Direct((u32, u32)), Indirect(u64) }

/// One step of a tick's radiation on the GPU.
#[derive(Copy, Clone)]
enum Step {
    /// Zero the totals' highest over the tick's passes.
    ClearMost,
    /// `rad_gather`: the cells from the pool's state.
    Gather,
    /// This pass's parameters (slot) into the uniform.
    Params(usize),
    /// Zero the deposits.
    ClearAcc,
    /// A kernel and its dispatch.
    Job(usize, D),
    /// The tracing kernels' sizes from the prefix sum into the indirect buffer.
    Indirect,
}

/// Maps the first `words` of a read-back buffer and copies them out.
pub(crate) fn map_words(device: &wgpu::Device, read: &wgpu::Buffer, words: usize) -> Vec<u32> {
    let slice = read.slice(..(words * 4) as u64);
    slice.map_async(wgpu::MapMode::Read, |r| r.expect("map readback"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU poll");
    let data: Vec<u32> = bytemuck::cast_slice(&slice.get_mapped_range().expect("mapped")).to_vec();
    read.unmap();
    data
}

impl crate::pool::PoolDiffusion {
    /// The radiation phase on this pool's device.
    pub fn radiation(&self, w: &World) -> GpuRadiation {
        let mut g = GpuRadiation::with_device(self.device.clone(), self.queue.clone(), w);
        g.trace_threads = trace_threads_for(&self.adapter_info);
        g
    }
}

/// Tracing statistics for tick `w.tick` (`rad::walks`, on the CPU;
/// fv-gpu's walks are the same, bit for bit), in cell steps: the beams
/// (their steps, those in cells that aren't clear, their scatters and the
/// scatters' steps), the packets, and the longest serial chain a GPU
/// thread runs in each tracing kernel, now and as before the scatter pool
/// (when a beam traced its scatters past 8 slots itself). Also, for a SIMD
/// unit of 8 lanes (lavapipe's 256 bits) with one packet a thread, the
/// steps it runs (each group of 8 costs its longest), against the total
/// over 8 (with `walk_list`'s refill, about what it costs now).
pub fn walk_stats(w: &World, sky: &Sky, light: &Light) -> String {
    let wk = rad::walks(w, sky, light, 8);
    let st = |v: &mut Vec<u64>| -> String {
        if v.is_empty() { return "-".into() }
        v.sort_unstable();
        let sum: u64 = v.iter().sum();
        let q = |f: usize| v[(v.len() - 1) * f / 100];
        format!("mean {:.1} p50 {} p90 {} p99 {} max {} (sum {sum})", sum as f64 / v.len() as f64, q(50), q(90), q(99), v[v.len() - 1])
    };
    let b = &wk.beams;
    let col = |f: &dyn Fn(&rad::Walk) -> u32| -> Vec<u64> { b.iter().map(|x| f(x) as u64).collect() };
    let max = |v: Vec<u64>| v.into_iter().max().unwrap_or(0);
    let lock = |v: &[u64]| -> u64 { v.chunks(8).map(|g| *g.iter().max().unwrap()).sum() };
    let (pk, sp): (Vec<u64>, Vec<u64>) = (wk.packets.iter().map(|&k| k as u64).collect(), wk.steady.iter().map(|&k| k as u64).collect());
    let total = |v: &[u64]| v.iter().sum::<u64>();
    format!("beams {}: steps {} | not clear {} | scatters {} | their steps {}\n  packets {}: steps {} | steady packets {}: steps {}\n  longest thread (steps): beams {} (before: {}), scatters {}, steady {}, packets {}\n  8-lane lockstep, one packet a thread / total over 8 (steps): beams {} / {} (before, with their scatters: {} / {}), steady {} / {}, packets {} / {}",
        b.len(), st(&mut col(&|x| x.steps)), st(&mut col(&|x| x.busy)), st(&mut col(&|x| x.scatters)), st(&mut col(&|x| x.scatter_steps)),
        pk.len(), st(&mut pk.clone()), sp.len(), st(&mut sp.clone()),
        max(col(&|x| x.steps)), max(col(&|x| x.steps + x.overflow_steps)), max(col(&|x| x.longest_scatter)), sp.iter().max().unwrap_or(&0), pk.iter().max().unwrap_or(&0),
        lock(&col(&|x| x.steps)), total(&col(&|x| x.steps)) / 8,
        lock(&col(&|x| x.steps + x.overflow_steps)) + b.iter().map(|x| x.slots_longest as u64).sum::<u64>(), (total(&col(&|x| x.steps)) + total(&col(&|x| x.scatter_steps))) / 8,
        lock(&sp), total(&sp) / 8, lock(&pk), total(&pk) / 8)
}
