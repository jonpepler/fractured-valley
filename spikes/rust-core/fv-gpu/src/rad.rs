//! The radiation phase on the GPU (round 6 of the GPU spike): leaves the
//! world and the [`Light`] exactly as [`fv_core::rad::radiate`] (the packet
//! method, `Radiation::Packets`) would.
//!
//! Every per-tick step runs in `rad.wgsl` in integers: each cell's emission
//! (counted, then an exclusive prefix sum over cells in cell order gives
//! each its packet slots, then written), the steady sources on their ticks
//! (the sky, the surroundings through the box's sides, the sunward sides),
//! every packet and beam traced with its own random stream, deposits as
//! commutative 64-bit integer adds, and `settle`. The steady sources' cache
//! stays on the GPU between their ticks. The host works out only what is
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
use fv_core::rad::{self, Light, Sky, Steady};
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
const SUB_WORDS: usize = 24;
/// Words of world constants at the start of the table buffer.
const WC_WORDS: usize = 256;

/// The kernels, in the order a tick runs them.
const KERNELS: [&str; 10] = ["rad_optics", "rad_count", "rad_scan_local", "rad_scan_bricks", "rad_emit", "rad_trace", "rad_trace_steady", "rad_trace_beams", "rad_settle", "rad_trace_scatter"];
/// Scatter slots per beam (a beam with more traces the rest itself).
const SCATTER_SLOTS: usize = 8;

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
fn rad_constants(l: &Layout, pl: PoolLayout) -> String {
    let i = |v: i64| i32::try_from(v).expect("constant fits in i32");
    let u = |v: u64| u32::try_from(v).expect("constant fits in u32");
    let kappa: Vec<String> = (0..4).map(|b| i(rad::water_kappa(b)).to_string()).collect();
    format!(
        "const R_SUBS: u32 = {}u;\nconst R_SIGMA: u32 = {}u;\nconst R_BANDS: u32 = {}u;\nconst R_SOOTB: u32 = {}u;\nconst R_SOOTPM: u32 = {}u;\nconst R_KIR: u32 = {}u;\nconst R_KVIS: u32 = {}u;\nconst R_HEAT: u32 = {}u;\nconst R_COS: u32 = {}u;\nconst R_SIN: u32 = {}u;\nconst R_ABS: u32 = {}u;\n\
         const R_QUANTUM: u32 = {}u;\nconst R_VQUANTUM: u32 = {}u;\nconst R_MAXPER: u32 = {}u;\nconst R_STEPS: u32 = {}u;\nconst R_BOUNCES: u32 = {}u;\n\
         const R_WATER_KAPPA = array<i32, 4>({});\nconst R_WATER_ALB_IR: u32 = {}u;\nconst R_DROP_ALB_IR: u32 = {}u;\nconst R_DROP_ALB_VIS: u32 = {}u;\nconst R_WATER_PER_CELL: i32 = {};\n\
         const R_SOOT_DIV: i32 = {};\nconst R_DROP_DIV: i32 = {};\nconst R_VOL: i32 = {};\nconst R_FACE_MM2: i32 = {};\nconst R_SKIN_PERMILLE: i32 = {};\nconst R_CHAR_SH: i32 = {};\nconst R_WATER_SH: i32 = {};\nconst R_MAX_SIGMA: u32 = {}u;\n\
         const R_FLAME_GLOW: i32 = {};\nconst R_FLAME_K: u32 = {}u;\nconst R_SUN_K: u32 = {}u;\n\
         const P_SLOTS: u32 = {}u;\nconst P_COPY_WORDS: u32 = {}u;\nconst P_HEAT_BASE: u32 = {}u;\nconst P_COMPACT: u32 = {}u;\n",
        l.subs, l.sigma, l.bands, l.sootb, l.sootpm, l.kir, l.kvis, l.heat, l.cos, l.sin, l.abs,
        u(rad::QUANTUM as u64), u(rad::VISIBLE_QUANTUM as u64), u(rad::MAX_PER_CELL as u64), rad::MAX_STEPS, rad::MAX_BOUNCES,
        kappa.join(", "), u(rad::water_albedo(rad::IR)), u(rad::drop_albedo(rad::IR)), u(rad::drop_albedo(rad::RED)), i(WATER_PER_CELL.0),
        i(2_500 * FACE_MM2 / 10_000), i(16_667 * FACE_MM2 / 10_000), i(CELL_VOLUME_ML), i(FACE_MM2), i(fv_core::cell::SKIN_PERMILLE),
        i(CHAR_SPECIFIC_HEAT.0), i(WATER_SPECIFIC_HEAT.0), fv_core::tables::MAX_SIGMA,
        i(fv_core::chem::FLAME_GLOW.0), k_index(fv_core::chem::FLAME_GLOW.0), rad::SUN_K,
        l.slots, pl.copy_words, pl.heat_base, pl.compact as u32,
    )
}

/// The radiation shader with fv-core's constants in front of it.
pub fn rad_shader_source() -> String {
    let (_, l) = table_words(&table(), &[]);
    constants() + &rad_constants(&l, PoolLayout::default()) + include_str!("common.wgsl") + include_str!("rad.wgsl")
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

/// A device for the radiation alone (a real GPU if there is one, else a software one).
pub(crate) fn device() -> Result<(wgpu::Device, wgpu::Queue, wgpu::AdapterInfo), String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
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
    /// Scatter slots per beam (`set_scatter_slots`).
    scatter_slots: usize,
    /// The tick the steady cache on the GPU was traced on.
    steady_on_gpu: Option<u64>,
    /// Packets and beams of the last tick: emitted, steady, beams.
    pub counts: [usize; 3],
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
        let (device, queue, _) = device()?;
        Ok(Self::with_device(device, queue, w))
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
        let src = constants() + &rad_constants(&layout, pl) + include_str!("common.wgsl") + include_str!("rad.wgsl");
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("rad"), source: wgpu::ShaderSource::Wgsl(src.into()) });
        use wgpu::BufferUsages as U;
        let buf = |label: &str, words: usize, usage: wgpu::BufferUsages| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: (words.max(4) * 4) as u64, usage, mapped_at_creation: false });
        let params = buf("rad params", 16, U::UNIFORM | U::COPY_DST);
        let cells = buf("rad cells", n * CW, U::STORAGE | U::COPY_DST);
        let pool_state = match pool { Some(b) => b.clone(), None => buf("rad no pool", 4, U::STORAGE) };
        let table = buf("rad table", words.len(), U::STORAGE | U::COPY_DST);
        queue.write_buffer(&table, 0, bytemuck::cast_slice(&words));
        let scratch = buf("rad scratch", 4 * n + 3 * bricks + 15, U::STORAGE | U::COPY_SRC);
        let out = buf("rad out", n * (EW + RW), U::STORAGE | U::COPY_SRC);
        let acc = buf("rad deposits", 22 * n + 6 * bricks, U::STORAGE | U::COPY_SRC | U::COPY_DST);
        let steady = buf("rad steady", 10 * n, U::STORAGE | U::COPY_SRC | U::COPY_DST);
        let indirect = buf("rad indirect", 12, U::INDIRECT | U::COPY_DST);
        let read = buf("rad read", n * (EW + RW) + 10 * n + 6 * bricks + 3, U::MAP_READ | U::COPY_DST);
        let capacity = [4 * n, 2 * n, 64 + n / 16];
        let packets = Self::packet_buffer(&device, capacity, SCATTER_SLOTS);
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
        GpuRadiation { device, queue, pipelines, bgl, bind_group, gather, pool_state, pool_copy_words: pl.copy_words, params, cells, table, scratch, packets, out, acc, steady, indirect, read, n, bricks, capacity,
            scatter_slots: SCATTER_SLOTS, steady_on_gpu: None, counts: [0; 3], last: Timings::default(), profile: false, kernel_ms: Vec::new() }
    }

    fn packet_buffer(device: &wgpu::Device, cap: [usize; 3], k: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor { label: Some("rad packets"), size: (((cap[0] + cap[1]) * PW + cap[2] * BW + cap[2] * k * PW + cap[2]) * 4) as u64, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false })
    }

    fn bind(device: &wgpu::Device, bgl: &wgpu::BindGroupLayout, bufs: [&wgpu::Buffer; 9]) -> wgpu::BindGroup {
        let entries: Vec<wgpu::BindGroupEntry> = (0..9).map(|b| wgpu::BindGroupEntry { binding: b as u32, resource: bufs[b].as_entire_binding() }).collect();
        device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("rad"), layout: bgl, entries: &entries })
    }

    /// Scatter slots per beam: those a beam doesn't have, it traces
    /// itself (none: every beam traces all its scatters itself). The
    /// results are the same whatever the number.
    pub fn set_scatter_slots(&mut self, k: usize) {
        self.scatter_slots = k;
        self.grow([0; 3]);
    }
    pub fn scatter_slots(&self) -> usize { self.scatter_slots }

    fn grow(&mut self, need: [usize; 3]) {
        for k in 0..3 { if need[k] > self.capacity[k] { self.capacity[k] = need[k] + need[k] / 4 + 1024 } }
        self.packets = Self::packet_buffer(&self.device, self.capacity, self.scatter_slots);
        self.bind_group = Self::bind(&self.device, &self.bgl, [&self.params, &self.cells, &self.table, &self.scratch, &self.packets, &self.out, &self.acc, &self.steady, &self.pool_state]);
    }

    fn pack_cells(w: &World) -> Vec<u32> {
        let mut v = Vec::with_capacity(w.cells.len() * CW);
        let p64 = |v: &mut Vec<u32>, x: i64| { v.push(x as u32); v.push((x as u64 >> 32) as u32) };
        for c in &w.cells {
            v.push(c.substance as u32);
            for m in c.solid { p64(&mut v, m.0) }
            p64(&mut v, c.water.0);
            for m in c.gas { p64(&mut v, m.0) }
            for e in [c.energy, c.solid_energy, c.skin, c.nuclear, c.flame] { p64(&mut v, e.0) }
        }
        v
    }

    /// One tick of radiation: leaves `w` and `light` exactly as
    /// `fv_core::rad::radiate` (the packet method) would.
    pub fn radiate(&mut self, w: &mut World, sky: &Sky, light: &mut Light) {
        let n = self.n;
        assert_eq!(w.cells.len(), n, "GpuRadiation was made for another world size");
        let mut t = Timings::default();
        let t0 = Instant::now();
        let cells = Self::pack_cells(w);
        t.prepare = ms(t0);
        let t0 = Instant::now();
        self.queue.write_buffer(&self.cells, 0, bytemuck::cast_slice(&cells));
        t.upload = ms(t0);
        let refresh = self.prepare(w, sky, light, &mut t);
        self.kernel_ms.clear();
        let data = loop {
            self.write_params(w, refresh, None);
            let t0 = Instant::now();
            self.run(refresh);
            t.compute += ms(t0);
            let t0 = Instant::now();
            let mut enc = self.device.create_command_encoder(&Default::default());
            let words = self.encode_read(&mut enc, refresh, Back::Full, true);
            self.queue.submit([enc.finish()]);
            let data = map_words(&self.device, &self.read, words);
            t.readback += ms(t0);
            if self.fits(&data, words) { break data }
            self.kernel_ms.clear();
        };
        let t0 = Instant::now();
        self.unpack(w, light, &data, refresh, Back::Full, true);
        t.unpack = ms(t0);
        self.last = t;
    }

    /// Whether the steady sources are traced afresh this tick; uploads the
    /// steady cache in `light` if the GPU doesn't hold it, and this tick's
    /// world constants.
    pub(crate) fn prepare(&mut self, w: &World, sky: &Sky, light: &Light, t: &mut Timings) -> bool {
        let n = self.n;
        assert!(!light.record_bands, "the GPU radiation doesn't keep the per-band view (Light::record_bands)");
        let t0 = Instant::now();
        let refresh = w.tick % rad::STEADY_EVERY == 0 || light.steady.as_ref().map_or(true, |s| s.to_solid.len() != n);
        // The steady cache the GPU deposits again must be the one in `light`.
        let upload_steady = if refresh { None } else {
            let st = light.steady.as_deref().expect("checked above");
            (self.steady_on_gpu != Some(st.traced)).then(|| {
                let mut v = Vec::with_capacity(10 * n);
                for i in 0..n {
                    for x in [st.to_solid[i], st.to_gas[i], st.light[i][0], st.light[i][1], st.light[i][2]] { v.push(x as u32); v.push((x as u64 >> 32) as u32) }
                }
                v
            })
        };
        let consts = world_constants(w, sky);
        t.prepare += ms(t0);
        let t0 = Instant::now();
        self.queue.write_buffer(&self.table, 0, bytemuck::cast_slice(&consts));
        if let Some(v) = &upload_steady { self.queue.write_buffer(&self.steady, 0, bytemuck::cast_slice(v)) }
        if !refresh { self.steady_on_gpu = light.steady.as_ref().map(|s| s.traced) }
        t.upload += ms(t0);
        refresh
    }

    /// This tick's parameters; `pool`: the pool's state copy to run on.
    pub(crate) fn write_params(&mut self, w: &World, refresh: bool, pool: Option<u32>) {
        let n = self.n;
        let pc = pool.map_or(0, |c| c as usize * self.pool_copy_words);
        let params: [u32; 16] = [n as u32, w.nx as u32, w.ny as u32, w.nz as u32, w.bx as u32, w.by as u32, self.bricks as u32, refresh as u32,
            self.capacity[0] as u32, self.capacity[1] as u32, self.capacity[2] as u32, pool.is_some() as u32, pc as u32, self.scatter_slots as u32, 0, 0];
        self.queue.write_buffer(&self.params, 0, bytemuck::cast_slice(&params));
    }

    /// Whether the last run's packets fitted their slots (`data`: a
    /// read-back of `words` words, the totals last); if not, more slots.
    pub(crate) fn fits(&mut self, data: &[u32], words: usize) -> bool {
        let tot = words - 3;
        let need = [data[tot] as usize, data[tot + 1] as usize, data[tot + 2] as usize];
        self.counts = need;
        if (0..3).all(|k| need[k] <= self.capacity[k]) { return true }
        // Too many packets for the slots: more slots, and the tick again.
        self.grow(need);
        false
    }

    fn run(&mut self, refresh: bool) {
        if !self.profile {
            let mut enc = self.device.create_command_encoder(&Default::default());
            self.encode(&mut enc, refresh, false);
            self.queue.submit([enc.finish()]);
            self.device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU poll");
            return;
        }
        // Each kernel on its own, timed.
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.clear_buffer(&self.acc, 0, None);
        self.queue.submit([enc.finish()]);
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU poll");
        let ind_at = self.indirect_at();
        for (k, d) in self.jobs(refresh) {
            let t0 = Instant::now();
            let mut enc = self.device.create_command_encoder(&Default::default());
            self.record(&mut enc, &[(k, d)]);
            if k == 4 { enc.copy_buffer_to_buffer(&self.scratch, ind_at, &self.indirect, 0, 48) }
            self.queue.submit([enc.finish()]);
            self.device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU poll");
            self.kernel_ms.push((KERNELS[k], ms(t0)));
        }
    }

    fn indirect_at(&self) -> u64 { ((4 * self.n + 3 * self.bricks + 3) * 4) as u64 }

    /// The kernels of a tick, in order: (kernel, its dispatch).
    fn jobs(&self, refresh: bool) -> Vec<(usize, D)> {
        let n = self.n;
        let cell_groups = dispatch_2d(n.div_ceil(64));
        let brick_groups = dispatch_2d(self.bricks);
        let mut v: Vec<(usize, D)> = vec![(0, D::Direct(cell_groups)), (1, D::Direct(cell_groups)), (2, D::Direct(brick_groups)), (3, D::Direct((1, 1))), (4, D::Direct(cell_groups)), (5, D::Indirect(0))];
        if refresh { v.push((6, D::Indirect(12))); v.push((7, D::Indirect(24))); v.push((9, D::Indirect(36))) }
        v.push((8, D::Direct(cell_groups)));
        v
    }

    fn record(&self, enc: &mut wgpu::CommandEncoder, jobs: &[(usize, D)]) {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("rad"), timestamp_writes: None });
        pass.set_bind_group(0, &self.bind_group, &[]);
        for (k, d) in jobs {
            pass.set_pipeline(&self.pipelines[*k]);
            match d { D::Direct((x, y)) => pass.dispatch_workgroups(*x, *y, 1), D::Indirect(o) => pass.dispatch_workgroups_indirect(&self.indirect, *o) }
        }
    }

    /// Records a tick's kernels (after `rad_gather` when `gather`: the
    /// cells from the pool's state).
    pub(crate) fn encode(&self, enc: &mut wgpu::CommandEncoder, refresh: bool, gather: bool) {
        enc.clear_buffer(&self.acc, 0, None);
        if gather {
            let (pipe, bg) = self.gather.as_ref().expect("made on a pool");
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("rad gather"), timestamp_writes: None });
            pass.set_bind_group(0, bg, &[]);
            pass.set_pipeline(pipe);
            let (x, y) = dispatch_2d(self.n.div_ceil(64));
            pass.dispatch_workgroups(x, y, 1);
        }
        let jobs = self.jobs(refresh);
        // Up to rad_emit, then the tracing kernels' sizes, then the rest.
        self.record(enc, &jobs[..5]);
        enc.copy_buffer_to_buffer(&self.scratch, self.indirect_at(), &self.indirect, 0, 48);
        self.record(enc, &jobs[5..]);
    }

    /// Records the read-back into `read`: per cell the emission and results
    /// (`full`; else only the RW words, which on a pool hold the light),
    /// the steady cache (on its ticks, when `steady`), the per-brick
    /// tallies, then the three packet totals. Returns the words.
    pub(crate) fn encode_read(&self, enc: &mut wgpu::CommandEncoder, refresh: bool, what: Back, steady: bool) -> usize {
        let n = self.n;
        let (from, out_w) = what.out(n);
        let mut at = 0;
        let mut copy = |enc: &mut wgpu::CommandEncoder, b: &wgpu::Buffer, o: usize, words: usize| {
            enc.copy_buffer_to_buffer(b, (o * 4) as u64, &self.read, (at * 4) as u64, (words * 4) as u64);
            at += words;
        };
        if out_w > 0 { copy(enc, &self.out, from, out_w) }
        if refresh && steady { copy(enc, &self.steady, 0, 10 * n) }
        copy(enc, &self.acc, 22 * n, 6 * self.bricks);
        copy(enc, &self.scratch, 4 * n + 3 * self.bricks, 3);
        at
    }

    pub(crate) fn read_buffer(&self) -> &wgpu::Buffer { &self.read }

    /// The steady cache on the GPU (per cell to_solid, to_gas, light ×3),
    /// read back.
    pub(crate) fn read_steady(&self) -> Vec<u32> {
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&self.steady, 0, &self.read, 0, (10 * self.n * 4) as u64);
        self.queue.submit([enc.finish()]);
        map_words(&self.device, &self.read, 10 * self.n)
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

    /// Writes a read-back (laid out as `encode_read` with `light_only`,
    /// `steady`) into the world and light: the cells' energies (unless on a
    /// pool, where they went into its state), the light (when `light`;
    /// always for a full read-back), the steady cache on its ticks, and the
    /// edge tallies.
    pub(crate) fn unpack(&mut self, w: &mut World, light: &mut Light, data: &[u32], refresh: bool, what: Back, steady: bool) {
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
        let sw = if refresh && steady { 10 * n } else { 0 };
        let tw = out_w + sw;
        let tally = |b: usize, f: usize| get(tw + 6 * b + f);
        if refresh {
            let edge = (0..self.bricks).map(|b| (tally(b, 4), tally(b, 2))).collect();
            light.steady = Some(Box::new(if steady {
                let s = out_w;
                Steady {
                    traced: w.tick,
                    to_solid: (0..n).map(|i| get(s + 10 * i)).collect(),
                    to_gas: (0..n).map(|i| get(s + 10 * i + 2)).collect(),
                    light: (0..n).map(|i| [get(s + 10 * i + 4), get(s + 10 * i + 6), get(s + 10 * i + 8)]).collect(),
                    edge,
                }
            } else {
                // The cache itself stays on the GPU until it is read
                // (`fill_steady`): zeros here till then.
                Steady { traced: w.tick, to_solid: vec![0; n], to_gas: vec![0; n], light: vec![[0; 3]; n], edge }
            }));
            self.steady_on_gpu = Some(w.tick);
        }
        light.absorbed.clear();
        let st = light.steady.as_deref().expect("traced above");
        for b in 0..self.bricks {
            w.tallies[b].radiation_out += tally(b, 0) + st.edge[b].1;
            w.tallies[b].radiation_in += st.edge[b].0;
        }
    }

    /// Fills in the per-cell arrays of a steady cache left on the GPU.
    pub(crate) fn fill_steady(&self, light: &mut Light) {
        let n = self.n;
        let Some(st) = light.steady.as_deref_mut() else { return };
        assert_eq!(self.steady_on_gpu, Some(st.traced), "the GPU holds this steady cache");
        let data = self.read_steady();
        let get = |o: usize| (data[o] as u64 | (data[o + 1] as u64) << 32) as i64;
        st.to_solid = (0..n).map(|i| get(10 * i)).collect();
        st.to_gas = (0..n).map(|i| get(10 * i + 2)).collect();
        st.light = (0..n).map(|i| [get(10 * i + 4), get(10 * i + 6), get(10 * i + 8)]).collect();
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
enum D { Direct((u32, u32)), Indirect(u64) }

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
    pub fn radiation(&self, w: &World) -> GpuRadiation { GpuRadiation::with_device(self.device.clone(), self.queue.clone(), w) }
}
