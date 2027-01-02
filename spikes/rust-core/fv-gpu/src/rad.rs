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
//!
//! The levels' windows run here too ([`radiate_all`]), each a small box of
//! its own that may hold only some of its bricks, move and change size. What
//! the pool holds of a box is gathered from there, of the rest only what
//! changed is sent, and only what changed comes back (`rad_pack`), with what
//! left the box by its sides and floor and what stopped in bricks it doesn't
//! hold (`push_exit`).

use crate::pool::{changed_runs, PoolDiffusion, Traffic};
use crate::wait::block;
use crate::{constants, get64, ms, Timings};
use fv_core::cell::Cell;
use fv_core::levels::Levels;
use fv_core::rad::{self, HandBack, Light, Sky, Steady, SteadyPart, STEADY_PARTS};
use fv_core::substance::*;
use fv_core::tables::{k_index, tables};
use fv_core::units::*;
use fv_core::world::{World, BRICK_CELLS, TICK};
use crate::wait::Instant;

const ONE: i64 = 1 << 16;
const CW: usize = 35;
const PW: usize = 12;
const BW: usize = 18;
const EW: usize = 14;
const RW: usize = 16;
const SUB_WORDS: usize = 24;
/// Words per cell of a part of the steady cache: to_solid, to_gas, light ×3.
const PART_WORDS: usize = 10;
/// Those in the steady buffer: the last part lies behind the deposits, or
/// this would be the largest binding by a fifth, and set how many bricks fit.
const STEADY_WORDS: usize = PART_WORDS * (STEADY_PARTS - 1);
/// Words of world constants at the start of the table buffer.
const WC_WORDS: usize = 256;
/// Words of a pass's parameters (`RadParams`, padded to a multiple of 16 bytes).
const PARAM_WORDS: usize = 32;
/// In the tables of a sparse box: no brick, or no slot (rad.wgsl's NOT_HELD).
const NOT_HELD: u32 = u32::MAX;
/// In the table of a window's bricks in the pool: radiation's results for
/// this one don't go into the pool (rad.wgsl).
const TAKE_ONLY: u32 = 1 << 31;

/// The kernels, in the order a tick runs them.
const KERNELS: [&str; 12] = ["rad_optics", "rad_count", "rad_scan_local", "rad_scan_bricks", "rad_emit", "rad_trace", "rad_trace_steady", "rad_trace_beams", "rad_settle", "rad_trace_scatter", "rad_clear_bricks", "rad_pack"];
/// The beams' scatter pool, in packet slots per beam slot (the pool grows
/// if a tick's beams scatter more; see `scatter` in rad.wgsl).
pub const SCATTER_SLOTS: usize = 16;

/// Where a brick pool keeps its state (pool.rs's layout), for `rad_gather`
/// and `rad_settle` on the pool.
#[derive(Copy, Clone, Debug, Default)]
pub struct PoolLayout { pub copy_words: usize, pub heat_base: usize, pub compact: bool }

/// Where the tables are in the table buffer (word offsets), as WGSL
/// constants: the same whatever the world, so one compiled shader serves
/// boxes of any size and worlds that gain substances (there is room for as
/// many as a cell's `u8` can name).
struct Layout { subs: usize, sigma: usize, bands: usize, sootb: usize, sootpm: usize, kir: usize, kvis: usize, heat: usize, cos: usize, sin: usize, abs: usize }

/// The substances' rows of the table (rad.wgsl's `subst`).
fn sub_words(subs: &[Substance]) -> Vec<u32> {
    let mut v = Vec::new();
    let p64 = |v: &mut Vec<u32>, x: i64| { v.push(x as u32); v.push((x as u64 >> 32) as u32) };
    for s in subs {
        let start = v.len();
        p64(&mut v, s.full_mass.0); p64(&mut v, s.porosity.0 as i64); v.push(s.permeable as u32);
        p64(&mut v, s.surface_per_volume); p64(&mut v, s.specific_heat.0);
        for b in 0..4 { p64(&mut v, rad::band_albedo(s, b) as i64) }
        p64(&mut v, s.optics.ionising_cm2_per_g); p64(&mut v, s.decay_per_tick as i64); p64(&mut v, s.penetrating.0 as i64);
        v.resize(start + SUB_WORDS, 0);
    }
    v
}

fn table_words() -> (Vec<u32>, Layout) {
    let t = tables();
    let mut v = vec![0u32; WC_WORDS];
    let p64 = |v: &mut Vec<u32>, x: i64| { v.push(x as u32); v.push((x as u64 >> 32) as u32) };
    let subs_at = v.len();
    v.resize(subs_at + (u8::MAX as usize + 1) * SUB_WORDS, 0);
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
    (v, Layout { subs: subs_at, sigma, bands, sootb, sootpm, kir, kvis, heat, cos, sin, abs })
}

/// fv-core's radiation constants and the table layout, as WGSL.
fn rad_constants(l: &Layout) -> String {
    let i = |v: i64| i32::try_from(v).expect("constant fits in i32");
    let u = |v: u64| u32::try_from(v).expect("constant fits in u32");
    let kappa: Vec<String> = (0..4).map(|b| i(rad::water_kappa(b)).to_string()).collect();
    format!(
        "const R_SUBS: u32 = {}u;\nconst R_SIGMA: u32 = {}u;\nconst R_BANDS: u32 = {}u;\nconst R_SOOTB: u32 = {}u;\nconst R_SOOTPM: u32 = {}u;\nconst R_KIR: u32 = {}u;\nconst R_KVIS: u32 = {}u;\nconst R_HEAT: u32 = {}u;\nconst R_COS: u32 = {}u;\nconst R_SIN: u32 = {}u;\nconst R_ABS: u32 = {}u;\n\
         const R_QUANTUM: u32 = {}u;\nconst R_VQUANTUM: u32 = {}u;\nconst R_MAXPER: u32 = {}u;\nconst R_STEP_DIV: u32 = {}u;\nconst R_STEPS: u32 = {}u;\nconst R_BOUNCES: u32 = {}u;\n\
         const R_WATER_KAPPA = array<i32, 4>({});\nconst R_WATER_ALB_IR: u32 = {}u;\nconst R_DROP_ALB_IR: u32 = {}u;\nconst R_DROP_ALB_VIS: u32 = {}u;\nconst R_WATER_PER_CELL: i32 = {};\n\
         const R_SOOT_DIV: i32 = {};\nconst R_DROP_DIV: i32 = {};\nconst R_VOL: i32 = {};\nconst R_FACE_MM2: i32 = {};\nconst R_SKIN_PERMILLE: i32 = {};\nconst R_CHAR_SH: i32 = {};\nconst R_WATER_SH: i32 = {};\nconst R_ICE_SH: i32 = {};\nconst R_MAX_SIGMA: u32 = {}u;\n\
         const R_FLAME_GLOW: i32 = {};\nconst R_FLAME_K: u32 = {}u;\nconst R_SUN_K: u32 = {}u;\nconst R_HZ_CLOSED: i32 = {};\nconst P_SOLID_WORDS: u32 = {}u;\n",
        l.subs, l.sigma, l.bands, l.sootb, l.sootpm, l.kir, l.kvis, l.heat, l.cos, l.sin, l.abs,
        u(rad::QUANTUM as u64), u(rad::VISIBLE_QUANTUM as u64), u(rad::MAX_PER_CELL as u64), 1_000_000 / rad::QUANTUM_STEP_MK, rad::MAX_STEPS, rad::MAX_BOUNCES,
        kappa.join(", "), u(rad::water_albedo(rad::IR)), u(rad::drop_albedo(rad::IR)), u(rad::drop_albedo(rad::RED)), i(WATER_PER_CELL.0),
        i(2_500 * FACE_MM2 / 10_000), i(16_667 * FACE_MM2 / 10_000), i(CELL_VOLUME_ML), i(FACE_MM2), i(fv_core::cell::SKIN_PERMILLE),
        i(CHAR_SPECIFIC_HEAT.0), i(WATER_SPECIFIC_HEAT.0), i(ICE_SPECIFIC_HEAT.0), fv_core::tables::MAX_SIGMA,
        i(fv_core::chem::FLAME_GLOW.0), k_index(fv_core::chem::FLAME_GLOW.0), rad::SUN_K, rad::HORIZON_CLOSED,
         crate::pool::SOLID_WORDS,
    )
}

/// The radiation shader with fv-core's constants in front of it.
pub fn rad_shader_source() -> String {
    constants() + &rad_constants(&table_words().1) + include_str!("common.wgsl") + include_str!("rad.wgsl")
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
pub(crate) fn device() -> Result<(wgpu::Device, wgpu::Queue, wgpu::AdapterInfo), String> { crate::wait::block(crate::wait::device("fv-gpu radiation")) }

/// How many bricks a box's buffers are made for: held, at its edge but not
/// held (`rad::implicit_edge_bricks`), and in the full box; and the cells of
/// its four sides (`rad::Horizon`).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
struct Room { held: usize, edge: usize, dense: usize, sides: usize }

impl Room {
    fn of(w: &World) -> Room { Room { held: w.bricks(), edge: rad::implicit_edge_bricks(w).len(), dense: w.dense_bricks(), sides: 2 * (w.nx + w.ny) * w.nz } }
    fn holds(self, o: Room) -> bool { o.held <= self.held && o.edge <= self.edge && o.dense <= self.dense && o.sides <= self.sides }
    /// Cells held, and bricks numbered (held, then edge ones).
    fn n(self) -> usize { self.held * BRICK_CELLS }
    fn nb(self) -> usize { self.held + self.edge }
    /// Where the deposits' cells and tallies end, and the counters begin.
    fn tail_at(self) -> usize { 22 * self.n() + 6 * self.nb() }
    /// Where the tables after the cells start (rad.wgsl's U.at_*): each
    /// number's place, each place's slot, each slot's in the pool, the land
    /// seen from each side cell.
    fn tables(self) -> [usize; 4] { let a = self.n() * CW; [a, a + self.nb(), a + self.nb() + self.dense, a + self.nb() + self.dense + self.held] }
    /// Words of the cells, scratch, out, deposits and steady buffers.
    fn words(self) -> [usize; 5] {
        let (n, nb) = (self.n(), self.nb());
        [n * CW + nb + self.dense + self.held + self.sides, 4 * nb * BRICK_CELLS + 3 * nb + 19 + self.held, n * (EW + RW), 22 * n + 6 * nb + ACC_TAIL + PART_WORDS * n, STEADY_WORDS * n + 4 * STEADY_PARTS * nb]
    }
}

/// Words after the tallies in the deposits: four counters of a pass
/// (rad.wgsl's `sc_count`, `walk_ctr`), then what the whole tick adds up:
/// the host's list's count, the infrared out by the sides (`x_count`) and
/// the words rad_pack packed (`REC_COUNT`).
const ACC_TAIL: usize = 8;
const PASS_TAIL: usize = 4;
const REC_COUNT: usize = 7;
/// Bits of a record's first word that say its cell (rad.wgsl's REC_BITS).
const REC_BITS: usize = 21;

/// What every box on a device shares: the kernels, compiled once, and the
/// table (this tick's constants, the substances, fv-core's tables).
#[derive(Clone)]
struct Kernels { device: wgpu::Device, module: wgpu::ShaderModule, layout: wgpu::PipelineLayout,
    /// Each made when it is first run.
    pipelines: std::sync::Arc<[std::sync::OnceLock<wgpu::ComputePipeline>; KERNELS.len()]>,
    bgl: wgpu::BindGroupLayout, gather: Option<(wgpu::ComputePipeline, wgpu::BindGroupLayout)>, table: wgpu::Buffer }

impl Kernels {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, on_pool: bool) -> Kernels {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("rad"), source: wgpu::ShaderSource::Wgsl(rad_shader_source().into()) });
        let words = table_words().0;
        let table = buffer(device, "rad table", words.len(), wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST);
        queue.write_buffer(&table, 0, bytemuck::cast_slice(&words));
        let entry = |b: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry { binding: b, visibility: wgpu::ShaderStages::COMPUTE, count: None, ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None } };
        let storage = |ro| wgpu::BufferBindingType::Storage { read_only: ro };
        let make = |entries: &[wgpu::BindGroupLayoutEntry]| {
            let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("rad"), entries });
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("rad"), bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
            (layout, bgl)
        };
        let all: Vec<wgpu::BindGroupLayoutEntry> = (0..9u32).map(|b| entry(b, if b == 0 { wgpu::BufferBindingType::Uniform } else { storage(b <= 2) })).collect();
        let (layout, bgl) = make(&all);
        // rad_gather's own layout: the parameters, the pool, the cells (written).
        let gather = on_pool.then(|| {
            let (layout, bgl) = make(&[entry(0, wgpu::BufferBindingType::Uniform), entry(8, storage(false)), entry(9, storage(false))]);
            (Self::pipeline(device, &module, &layout, "rad_gather"), bgl)
        });
        Kernels { device: device.clone(), module, layout, pipelines: Default::default(), bgl, gather, table }
    }

    fn pipeline(device: &wgpu::Device, module: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout, name: &str) -> wgpu::ComputePipeline {
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(name), layout: Some(layout), module, entry_point: Some(name), compilation_options: Default::default(), cache: None })
    }

    /// Builds the kernels not built yet one at a time, each awaited before the
    /// next is asked for. Asked for all at once they hold the browser's
    /// graphics process for as long as they all take (five are big), and a
    /// phone's ends one that says nothing for some 20 s.
    async fn build_apart(&self) {
        for (k, built) in self.pipelines.iter().enumerate() {
            if built.get().is_some() { continue }
            let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
            self.get(k);
            if let Some(e) = scope.pop().await { panic!("{}: {e}", KERNELS[k]) }
        }
    }

    /// Kernel `k`, by its number in [`KERNELS`].
    fn get(&self, k: usize) -> &wgpu::ComputePipeline { self.pipelines[k].get_or_init(|| Self::pipeline(&self.device, &self.module, &self.layout, KERNELS[k])) }
}

fn buffer(device: &wgpu::Device, label: &str, words: usize, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: (words.max(4) * 4) as u64, usage, mapped_at_creation: false })
}

/// Makes buffers with `f`; none if the device has not the memory for them.
async fn if_memory<T>(device: &wgpu::Device, f: impl FnOnce() -> T) -> Option<T> {
    let scopes = [wgpu::ErrorFilter::Validation, wgpu::ErrorFilter::OutOfMemory].map(|f| device.push_error_scope(f));
    let v = f();
    let mut failed = false;
    for s in scopes.into_iter().rev() { failed |= s.pop().await.is_some() }
    (!failed).then_some(v)
}

/// The buffers made for a [`Room`].
struct Buffers { cells: wgpu::Buffer, scratch: wgpu::Buffer, out: wgpu::Buffer, acc: wgpu::Buffer, steady: wgpu::Buffer }

impl Buffers {
    fn new(device: &wgpu::Device, room: Room) -> Buffers {
        use wgpu::BufferUsages as U;
        let [cells, scratch, out, acc, steady] = room.words();
        Buffers {
            cells: buffer(device, "rad cells", cells, U::STORAGE | U::COPY_DST),
            scratch: buffer(device, "rad scratch", scratch, U::STORAGE | U::COPY_SRC | U::COPY_DST),
            out: buffer(device, "rad out", out, U::STORAGE | U::COPY_SRC),
            acc: buffer(device, "rad deposits", acc, U::STORAGE | U::COPY_SRC | U::COPY_DST),
            steady: buffer(device, "rad steady", steady, U::STORAGE | U::COPY_SRC | U::COPY_DST),
        }
    }
}

/// The radiation phase on the GPU, for one box at a time: a whole world, or
/// a window of the levels, which may be sparse, move and change size
/// ([`GpuRadiation::follow`]).
pub struct GpuRadiation {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    kernels: Kernels,
    bind_group: wgpu::BindGroup,
    /// rad_gather's bind group (on a pool only).
    gather: Option<wgpu::BindGroup>,
    /// The pool's state (binding 8; a stand-in when not on a pool), and how
    /// it is laid out.
    pool_state: wgpu::Buffer,
    pool_layout: PoolLayout,
    params: wgpu::Buffer,
    /// Each pass's parameters (`PARAM_SLOTS` slots of `PARAM_WORDS`),
    /// copied into `params` before the pass.
    params_all: wgpu::Buffer,
    b: Buffers,
    packets: wgpu::Buffer,
    indirect: wgpu::Buffer,
    read: wgpu::Buffer,
    /// Words `read` has room for.
    read_room: usize,
    room: Room,
    /// The most bricks a box may hold here: what the device was once found
    /// to have no memory for is not asked for again (lower it to try a
    /// smaller device).
    pub max_bricks: usize,
    /// The box as last followed: its size in cells, whether it holds every
    /// brick, the bricks it holds, and those at its edge it doesn't (their
    /// places in the full box).
    dims: [usize; 3],
    full: bool,
    keys: Vec<[i32; 3]>,
    edge: Vec<usize>,
    /// Held brick b is in slot `slot_of[b]`; the slots in use are the first `live`.
    slot_of: Vec<usize>,
    live: usize,
    /// Each place's slot (a sparse box's; `NOT_HELD`).
    held_at: Vec<u32>,
    /// Slots whose part of the steady cache isn't the box's: a brick new to them.
    new_slots: Vec<usize>,
    /// The words of the cells the GPU holds, slot by slot, and which slots
    /// they are known of, so only what changed is sent.
    seen: Vec<u32>,
    known: Vec<bool>,
    /// Each slot's in the pool, as the GPU has it (`NOT_HELD`: not there;
    /// with `TAKE_ONLY`: gathered from it only).
    pooled: Vec<u32>,
    /// Substances the table was written with.
    subs: usize,
    /// Packet slots: the emitted, the steady sources', the beams.
    pub capacity: [usize; 3],
    /// Packet slots in the beams' scatter pool.
    pub scatter_capacity: usize,
    /// Slots in the list of what the host must place (rad.wgsl's
    /// `push_exit`), and how many of them are read back at first.
    pub exit_capacity: usize,
    exit_guess: usize,
    /// Words of rad_pack's read back at first.
    pub rec_guess: usize,
    /// How often a tick ran again for want of slots, and how often more had
    /// to be read of one.
    pub again: [u64; 2],
    /// The ticks the steady cache's parts on the GPU were traced on.
    ///
    /// `prepare` re-uploads the CPU's cache only when these differ from its
    /// `traced`. That is enough because a cache with the same four ticks is
    /// the same cache: within one `Sim` the parts are traced in tick order
    /// and each tick's part is traced once, and a checkpoint import builds a
    /// fresh `Sim` (and so a fresh `GpuRadiation`, starting at `None`). Code
    /// that swaps `light.steady` under a live `GpuRadiation` (another
    /// window's, say) must call [`GpuRadiation::forget_steady`] first, or it
    /// keeps depositing the old cache.
    steady_on_gpu: Option<[u64; STEADY_PARTS]>,
    /// The land beyond the sides the GPU holds.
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
    /// Bytes to and from the GPU so far (`waits`: only those of [`radiate_all`]).
    pub traffic: Traffic,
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
        let kernels = Kernels::new(&device, &queue, false);
        Self::build(device, queue, kernels, Some(w), None, PoolLayout::default())
    }

    /// On a pool's device, able to run on the state it keeps (its buffer
    /// `state`, laid out as `layout`, brick b in slot `slot_of[b]`).
    pub fn on_pool(device: wgpu::Device, queue: wgpu::Queue, w: &World, state: &wgpu::Buffer, slot_of: &[usize], layout: PoolLayout) -> GpuRadiation {
        let kernels = Kernels::new(&device, &queue, true);
        let g = Self::build(device, queue, kernels, Some(w), Some(state), layout);
        let slots: Vec<u32> = slot_of.iter().map(|&s| s as u32).collect();
        g.queue.write_buffer(&g.b.cells, (g.room.tables()[2] * 4) as u64, bytemuck::cast_slice(&slots));
        g
    }

    /// See `Kernels::build_apart`.
    pub(crate) async fn build_kernels(&self) { self.kernels.build_apart().await }

    /// For the levels' windows beside the pool they run on, whose bricks it
    /// takes from there ([`radiate_all`]). It has room for none yet.
    pub(crate) fn beside_pool(pool: &PoolDiffusion) -> GpuRadiation {
        let kernels = Kernels::new(&pool.device, &pool.queue, true);
        let mut g = Self::build(pool.device.clone(), pool.queue.clone(), kernels, None, Some(&pool.state), pool.levels_state().0);
        g.trace_threads = trace_threads_for(&pool.adapter_info);
        g
    }

    /// For another window, with the same kernels on the same device.
    pub(crate) fn another(&self) -> GpuRadiation {
        let mut g = Self::build(self.device.clone(), self.queue.clone(), self.kernels.clone(), None, Some(&self.pool_state), self.pool_layout);
        (g.trace_threads, g.max_bricks) = (self.trace_threads, self.max_bricks);
        g
    }

    fn build(device: wgpu::Device, queue: wgpu::Queue, kernels: Kernels, w: Option<&World>, pool: Option<&wgpu::Buffer>, pool_layout: PoolLayout) -> GpuRadiation {
        use wgpu::BufferUsages as U;
        let params = buffer(&device, "rad params", PARAM_WORDS, U::UNIFORM | U::COPY_DST);
        let params_all = buffer(&device, "rad params by pass", PARAM_WORDS * STEADY_PARTS, U::COPY_SRC | U::COPY_DST);
        let pool_state = match pool { Some(b) => b.clone(), None => buffer(&device, "rad no pool", 4, U::STORAGE) };
        let indirect = buffer(&device, "rad indirect", 12, U::INDIRECT | U::COPY_DST);
        let read = buffer(&device, "rad read", 4, U::MAP_READ | U::COPY_DST);
        // (No more than the box needs, or next to nothing: `follow` makes more.)
        let room = w.map_or(Room { held: 1, edge: 1, dense: 1, sides: 0 }, Room::of);
        let b = Buffers::new(&device, room);
        // One part of the steady sources a pass: about a quarter of them
        // (more slots are made if they don't fit).
        let n = room.n();
        let capacity = match w { Some(w) if w.index.full => [4 * n, n / 2, 64 + n / 32], Some(w) => Self::slots_for(w, 0), None => [1; 3] };
        let scatter_capacity = SCATTER_SLOTS * capacity[2];
        let packets = Self::packet_buffer(&device, capacity, scatter_capacity, 0);
        let bind_group = Self::bind(&device, &kernels.bgl, [&params, &b.cells, &kernels.table, &b.scratch, &packets, &b.out, &b.acc, &b.steady, &pool_state]);
        let gather = kernels.gather.as_ref().map(|(_, bgl)| Self::bind_some(&device, bgl, &[(0, &params), (8, &pool_state), (9, &b.cells)]));
        let mut g = GpuRadiation { device, queue, kernels, bind_group, gather, pool_state, pool_layout, params, params_all, b, packets, indirect, read, read_room: 4, room, max_bricks: usize::MAX,
            dims: [0; 3], full: false, keys: Vec::new(), edge: Vec::new(), slot_of: Vec::new(), live: 0, held_at: Vec::new(), new_slots: Vec::new(), seen: Vec::new(), known: Vec::new(), pooled: Vec::new(), subs: 0,
            capacity, scatter_capacity, exit_capacity: 0, exit_guess: 0, rec_guess: 1 << 14, again: [0; 2], steady_on_gpu: None, horizon_on_gpu: None, counts: [0; 3], scatters: 0, trace_threads: u32::MAX, last: Timings::default(), traffic: Traffic::default(), profile: false, kernel_ms: Vec::new() };
        if let Some(w) = w { g.place(w) }
        g
    }

    fn packet_buffer(device: &wgpu::Device, cap: [usize; 3], scatters: usize, exits: usize) -> wgpu::Buffer {
        buffer(device, "rad packets", Self::packet_words(cap, scatters, exits), wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC)
    }
    fn packet_words(cap: [usize; 3], scatters: usize, exits: usize) -> usize { (cap[0] + cap[1] + scatters + exits) * PW + cap[2] * BW }

    fn bind(device: &wgpu::Device, bgl: &wgpu::BindGroupLayout, bufs: [&wgpu::Buffer; 9]) -> wgpu::BindGroup {
        let all: Vec<(u32, &wgpu::Buffer)> = (0..).zip(bufs).collect();
        Self::bind_some(device, bgl, &all)
    }
    fn bind_some(device: &wgpu::Device, bgl: &wgpu::BindGroupLayout, bufs: &[(u32, &wgpu::Buffer)]) -> wgpu::BindGroup {
        let entries: Vec<wgpu::BindGroupEntry> = bufs.iter().map(|(b, x)| wgpu::BindGroupEntry { binding: *b, resource: x.as_entire_binding() }).collect();
        device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("rad"), layout: bgl, entries: &entries })
    }
    fn rebind(&mut self) {
        self.bind_group = Self::bind(&self.device, &self.kernels.bgl, [&self.params, &self.b.cells, &self.kernels.table, &self.b.scratch, &self.packets, &self.b.out, &self.b.acc, &self.b.steady, &self.pool_state]);
        self.gather = self.kernels.gather.as_ref().map(|(_, bgl)| Self::bind_some(&self.device, bgl, &[(0, &self.params), (8, &self.pool_state), (9, &self.b.cells)]));
    }

    /// Whether one buffer, and one binding, of the device may have `words`.
    fn allowed(&self, words: usize) -> bool {
        let l = self.device.limits();
        words as u64 * 4 <= l.max_buffer_size.min(l.max_storage_buffer_binding_size as u64)
    }

    /// Packet slots for a window: the emitted, a first guess (`had` or
    /// more; the tick finds out if it needs others); the steady sources'
    /// and the beams, as many as a part of them can be (`rad::surroundings`,
    /// `sky_packets`, `side_sun`, `side_moon`: a quarter of the cells of each
    /// side and of the top).
    fn slots_for(w: &World, had: usize) -> [usize; 3] {
        let (sides, top) = (2 * (w.nx + w.ny) * w.nz, w.nx * w.ny);
        [(w.cells.len() / 4).max(1024).max(had), 2 * sides + 2 * top, sides / 2 + top / 2]
    }

    /// Takes in the box `w`, if it isn't the one of last time: another size,
    /// or other bricks held. A brick of the same box keeps its slot, and
    /// with it what the GPU holds of it. The buffers grow when they must and
    /// are otherwise used again, and so are the kernels. Whether the device
    /// has room for it.
    pub(crate) async fn follow(&mut self, w: &World) -> bool {
        if self.dims == [w.nx, w.ny, w.nz] && self.full == w.index.full && self.keys == w.index.keys { return true }
        let need = Room::of(w);
        // (A record of rad_pack's can name so many bricks' cells.)
        let most = self.max_bricks.min(1 << REC_BITS >> BRICK_CELLS.ilog2());
        if need.held > most { return false }
        if !self.room.holds(need) {
            // A quarter more than now, if the device allows it.
            let more = |a: usize| a + a / 4;
            let roomy = Room { held: more(need.held).min(most).max(self.room.held), edge: more(need.edge).max(self.room.edge), dense: more(need.dense).max(self.room.dense), sides: need.sides.max(self.room.sides) };
            let Some(room) = [roomy, need].into_iter().find(|r| r.words().into_iter().all(|v| self.allowed(v))) else { return false };
            let device = self.device.clone();
            let Some(b) = if_memory(&device, || Buffers::new(&device, room)).await else { self.max_bricks = need.held - 1; return false };
            (self.b, self.room) = (b, room);
            self.dims = [0; 3]; // (nothing is where it was)
            self.horizon_on_gpu = None;
            self.known.clear();
            self.pooled.clear();
            self.rebind();
        }
        let [p, s, b] = Self::slots_for(w, self.capacity[0]);
        if !self.grow([p, s, b, SCATTER_SLOTS * b, 0]).await { return false }
        self.place(w);
        true
    }

    /// Gives the box's bricks their slots and writes the tables that say so.
    fn place(&mut self, w: &World) {
        let dims = [w.nx, w.ny, w.nz];
        let (n, full) = (w.bricks(), w.index.full);
        if full || self.full || self.dims != dims {
            self.slot_of = (0..n).collect();
            self.steady_on_gpu = None;
        } else {
            let was: std::collections::HashMap<[i32; 3], usize> = self.keys.iter().copied().zip(self.slot_of.iter().copied()).collect();
            let kept: Vec<Option<usize>> = w.index.keys.iter().map(|k| was.get(k).copied()).collect();
            let mut taken = vec![false; self.room.held];
            for &s in kept.iter().flatten() { taken[s] = true }
            let mut free = (0..self.room.held).filter(|&s| !taken[s]);
            let new = &mut self.new_slots;
            // (One let go may be new to its slot still: only those held count.)
            new.retain(|&s| taken[s]);
            self.slot_of = kept.into_iter().map(|s| s.unwrap_or_else(|| { let s = free.next().expect("as many slots as bricks"); new.push(s); s })).collect();
        }
        self.live = self.slot_of.iter().max().map_or(0, |&m| m + 1);
        self.edge = rad::implicit_edge_bricks(w);
        (self.dims, self.full) = (dims, full);
        self.keys.clone_from(&w.index.keys);
        self.held_at.clear();
        if full { return }
        let mut places = vec![NOT_HELD; self.live];
        self.held_at.resize(w.dense_bricks(), NOT_HELD);
        for (b, &s) in self.slot_of.iter().enumerate() {
            let d = w.dense_brick_of(b);
            places[s] = d as u32;
            self.held_at[d] = s as u32;
        }
        places.extend(self.edge.iter().map(|&d| d as u32));
        let [at_brick, at_held, ..] = self.room.tables();
        for (at, words) in [(at_brick, &places), (at_held, &self.held_at)] { send(&self.queue, &mut self.traffic, &self.b.cells, at, words) }
    }

    /// The beams' scatter pool's size in packets (it grows when a tick
    /// needs more, and the tick runs again). The results are the same
    /// whatever the size.
    pub fn set_scatter_capacity(&mut self, k: usize) { self.set_lists(k, self.exit_capacity) }
    /// The same with the list of what the host must place (`exit_capacity`).
    pub fn set_lists(&mut self, scatters: usize, exits: usize) {
        (self.scatter_capacity, self.exit_capacity) = (scatters, exits);
        self.packets = Self::packet_buffer(&self.device, self.capacity, self.scatter_capacity, self.exit_capacity);
        self.rebind();
    }
    /// Forget the steady cache held on the GPU, so the next tick uploads the
    /// CPU's (call it after replacing `light.steady` under this object).
    pub fn forget_steady(&mut self) { self.steady_on_gpu = None }

    /// Slots for at least `need` packets: the emitted, the steady, the
    /// beams, their scatters, the host's list. Whether the device has room.
    async fn grow(&mut self, need: [usize; 5]) -> bool {
        let [a, b, c] = self.capacity;
        let have = [a, b, c, self.scatter_capacity, self.exit_capacity];
        if (0..5).all(|k| need[k] <= have[k]) { return true }
        let words = |v: [usize; 5]| Self::packet_words([v[0], v[1], v[2]], v[3], v[4]);
        let roomy: [usize; 5] = core::array::from_fn(|k| if need[k] > have[k] { need[k] + need[k] / 4 + 1024 } else { have[k] });
        let tight = core::array::from_fn(|k| need[k].max(have[k]));
        // (All that fits, though one list had more room before.)
        let Some(v) = [roomy, tight, need].into_iter().find(|&v| self.allowed(words(v))) else { return false };
        let device = self.device.clone();
        let Some(packets) = if_memory(&device, || Self::packet_buffer(&device, [v[0], v[1], v[2]], v[3], v[4])).await else { return false };
        self.packets = packets;
        self.capacity = [v[0], v[1], v[2]];
        (self.scatter_capacity, self.exit_capacity) = (v[3], v[4]);
        self.rebind();
        true
    }

    /// The cells of the box's bricks to the GPU, what changed of them since
    /// last time. A brick that `pool` holds as it stands (`from`: its slot
    /// there, and whether radiation's results go back into it) is gathered
    /// from there instead. Whether any is.
    fn send_changed(&mut self, w: &World, pool: Option<&PoolDiffusion>, from: &dyn Fn([i32; 3]) -> Option<(usize, bool)>) -> bool {
        const BRICK: usize = BRICK_CELLS * CW;
        if self.known.len() != self.room.held {
            self.seen = vec![0; self.room.held * BRICK];
            self.known = vec![false; self.room.held];
        }
        if let Some(pool) = pool {
            self.pool_layout = pool.levels_state().0;
            if self.pool_state != pool.state { self.pool_state = pool.state.clone(); self.rebind() }
        }
        let mut pooled = vec![NOT_HELD; self.room.held];
        let mut new = vec![0u32; BRICK];
        for (b, &s) in self.slot_of.iter().enumerate() {
            pack_brick(&w.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS], &mut new);
            let old = &mut self.seen[s * BRICK..(s + 1) * BRICK];
            let mut up = |q: std::ops::Range<usize>| send(&self.queue, &mut self.traffic, &self.b.cells, s * BRICK + q.start, &new[q]);
            match from(self.keys[b]) {
                Some((there, back)) => pooled[s] = there as u32 | if back { 0 } else { TAKE_ONLY },
                None if self.known[s] => changed_runs(old, &new, up),
                None => up(0..BRICK),
            }
            old.copy_from_slice(&new);
            self.known[s] = true;
        }
        if self.pooled != pooled { send(&self.queue, &mut self.traffic, &self.b.cells, self.room.tables()[2], &pooled) }
        self.pooled = pooled;
        self.pooled.iter().any(|&p| p != NOT_HELD)
    }

    /// The cells of the box's bricks, slot by slot, field by field.
    fn pack_cells(&self, w: &World) -> Vec<u32> {
        let mut v = vec![0u32; self.live * BRICK_CELLS * CW];
        for (b, &s) in self.slot_of.iter().enumerate() {
            pack_brick(&w.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS], &mut v[s * BRICK_CELLS * CW..(s + 1) * BRICK_CELLS * CW]);
        }
        v
    }

    /// One tick of radiation: leaves `w` and `light` exactly as
    /// `fv_core::rad::radiate` (the packet method) would.
    pub fn radiate(&mut self, w: &mut World, sky: &Sky, light: &mut Light) {
        if !w.index.full || light.hand_back.is_some() {
            // A window.
            assert!(block(radiate_all(&mut [Lit { rad: self, lo: [0; 3], world: w, light }], sky, None)).0[0], "this device has no room for this window");
            return;
        }
        assert!(block(self.follow(w)), "this device has no room for a box of {} bricks", w.bricks());
        self.known.clear();
        let mut t = Timings::default();
        let t0 = Instant::now();
        let cells = self.pack_cells(w);
        t.prepare = ms(t0);
        let t0 = Instant::now();
        send(&self.queue, &mut self.traffic, &self.b.cells, 0, &cells);
        t.upload = ms(t0);
        let mask = self.prepare(w, sky, light, &mut t);
        self.kernel_ms.clear();
        let mut run = true;
        let (data, plan) = loop {
            self.write_params(w, light, mask, Pool::No);
            let t0 = Instant::now();
            if run { self.run(mask) }
            t.compute += ms(t0);
            let t0 = Instant::now();
            let mut enc = self.device.create_command_encoder(&Default::default());
            let plan = self.encode_read(&mut enc, mask, Back::Full, true);
            self.queue.submit([enc.finish()]);
            let data = map_words(&self.device, &self.read, plan.words);
            t.readback += ms(t0);
            match block(self.fits(&data, &plan)) {
                Fit::Yes => break (data, plan),
                Fit::ReadMore => run = false,
                Fit::Again => run = true,
                Fit::NoRoom => panic!("this device has no room for this tick's packets"),
            }
            self.kernel_ms.clear();
        };
        let t0 = Instant::now();
        self.unpack(w, light, &data, &plan);
        t.unpack = ms(t0);
        self.last = t;
    }

    /// The parts of the steady sources traced this tick (`rad::steady_parts`:
    /// a bit each); uploads the steady cache in `light` if the GPU doesn't
    /// hold it, and this tick's world constants.
    pub(crate) fn prepare(&mut self, w: &World, sky: &Sky, light: &mut Light, t: &mut Timings) -> u8 {
        rad::refresh_horizon(w, light);
        assert!(!light.record_bands, "the GPU radiation doesn't keep the per-band view (Light::record_bands)");
        let mask = rad::steady_parts(w, light);
        // The parts the GPU deposits again must be the ones in `light`.
        if mask.count_ones() == 1 {
            let t0 = Instant::now();
            let st = light.steady.as_deref().expect("checked by steady_parts");
            let new = core::mem::take(&mut self.new_slots);
            if self.steady_on_gpu != Some(st.traced) { self.send_steady(st, None) } else if !new.is_empty() { self.send_steady(st, Some(&new)) }
            self.steady_on_gpu = Some(st.traced);
            t.upload += ms(t0);
        }
        // (Else every part is traced and stored afresh.)
        self.new_slots.clear();
        let t0 = Instant::now();
        let consts = world_constants(w, sky);
        t.prepare += ms(t0);
        let t0 = Instant::now();
        send(&self.queue, &mut self.traffic, &self.kernels.table, 0, &consts);
        if self.subs != w.subs.len() {
            send(&self.queue, &mut self.traffic, &self.kernels.table, WC_WORDS, &sub_words(&w.subs));
            self.subs = w.subs.len();
        }
        if self.horizon_on_gpu.as_ref() != Some(&light.horizon) {
            send(&self.queue, &mut self.traffic, &self.b.cells, self.room.tables()[3], bytemuck::cast_slice(&light.horizon.flat()));
            self.horizon_on_gpu = Some(light.horizon.clone());
        }
        t.upload += ms(t0);
        mask
    }

    /// The steady cache `st` to the GPU, all of it or the given slots'.
    fn send_steady(&mut self, st: &Steady, slots: Option<&[usize]>) {
        const BW: usize = PART_WORDS * BRICK_CELLS;
        let n = self.room.n();
        let mut enc = self.device.create_command_encoder(&Default::default());
        match slots {
            None => for k in 0..STEADY_PARTS { let (b, at) = self.part(k); enc.clear_buffer(b, at as u64 * 4, Some((PART_WORDS * n * 4) as u64)) },
            Some(slots) => for &s in slots { for k in 0..STEADY_PARTS { let (b, at) = self.part(k); enc.clear_buffer(b, ((at + BW * s) * 4) as u64, Some((BW * 4) as u64)) } },
        }
        // (Before the writes: those go with the next submit.)
        self.queue.submit([enc.finish()]);
        let asked = |s: usize| slots.is_none_or(|v| v.contains(&s));
        for (k, p) in st.parts.iter().enumerate() {
            let mut at = 0;
            while at < p.cells.len() {
                // One brick's: what lies between its first and last cell.
                let d = p.cells[at] as usize / BRICK_CELLS;
                let end = at + p.cells[at..].partition_point(|&c| c as usize / BRICK_CELLS == d);
                let s = if self.full { Some(d) } else { Some(self.held_at[d]).filter(|&s| s != NOT_HELD).map(|s| s as usize) };
                if let Some(s) = s.filter(|&s| asked(s)) {
                    let l = |j: usize| p.cells[j] as usize % BRICK_CELLS;
                    let first = l(at);
                    let mut v = vec![0u32; 10 * (l(end - 1) - first + 1)];
                    for j in at..end {
                        let o = 10 * (l(j) - first);
                        for (f, x) in p.deposits[j].into_iter().enumerate() { v[o + 2 * f] = x as u32; v[o + 2 * f + 1] = (x as u64 >> 32) as u32 }
                    }
                    let (b, from) = Self::part_of(&self.b, self.room, k);
                    send(&self.queue, &mut self.traffic, b, from + BW * s + PART_WORDS * first, &v);
                }
                at = end;
            }
        }
    }

    /// This tick's parameters, a slot a pass (see [`Self::passes`]);
    /// `pool`: whether any of it is in the pool's state, and in which copy.
    pub(crate) fn write_params(&mut self, w: &World, light: &Light, mask: u8, pool: Pool) {
        let pl = self.pool_layout;
        let (pool, pc) = match pool { Pool::No => (0, 0), Pool::Whole(c) => (1, c as usize * pl.copy_words), Pool::Some(c) => (2, c as usize * pl.copy_words) };
        let [at_brick, at_held, at_pool, at_sides] = self.room.tables();
        let mut all = Vec::with_capacity(PARAM_WORDS * STEADY_PARTS);
        for (part, emit) in Self::passes(w.tick, mask) {
            let p = [self.room.n(), w.nx, w.ny, w.nz, w.bx, w.by, part,
                self.capacity[0], self.capacity[1], self.capacity[2], pool, pc, self.scatter_capacity, emit as usize, self.trace_threads as usize,
                !self.full as usize, self.live, self.live + self.edge.len(), self.room.nb(), at_brick, at_held, at_pool, self.exit_capacity, light.hand_back.is_some() as usize,
                pl.copy_words, pl.heat_base, pl.compact as usize, mask as usize, at_sides];
            let from = all.len();
            all.extend(p.map(|v| v as u32));
            all.resize(from + PARAM_WORDS, 0);
        }
        send(&self.queue, &mut self.traffic, &self.params_all, 0, &all);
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

    /// Whether the last run's packets fitted their slots (`data`: its
    /// read-back, as `plan` says); if not, more slots.
    pub(crate) async fn fits(&mut self, data: &[u32], plan: &Plan) -> Fit {
        // The most each list needed in any of the tick's passes, and the beams' scatters.
        let need: [usize; 4] = core::array::from_fn(|k| data[plan.most_at + k] as usize);
        let exits = data[plan.tail_at + PASS_TAIL] as usize;
        self.counts = [need[0], need[1], need[2]];
        self.scatters = need[3];
        // (Its records lie in the packets' room.)
        let (recs, room) = (data[plan.tail_at + REC_COUNT] as usize, Self::packet_words(self.capacity, self.scatter_capacity, 0));
        let emitted = need[0].max(if recs > room { self.capacity[0] + (recs - room).div_ceil(PW) } else { 0 });
        let few = emitted > self.capacity[0] || (1..3).any(|k| need[k] > self.capacity[k]) || need[3] > self.scatter_capacity || exits > self.exit_capacity;
        (self.exit_guess, self.rec_guess) = (exits + exits / 4 + 16, recs + recs / 4 + 256);
        // Too many packets for the slots: more slots, and the tick again.
        if few { self.again[0] += 1; return if self.grow([emitted, need[1], need[2], need[3], exits]).await { Fit::Again } else { Fit::NoRoom } }
        if exits * PW > plan.recs_at - plan.exits_at || recs > plan.words - plan.recs_at { self.again[1] += 1; Fit::ReadMore } else { Fit::Yes }
    }

    fn run(&mut self, mask: u8) {
        let steps = self.steps(mask, false, false);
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

    /// Where the totals start in `scratch` (words; rad.wgsl's `tot`).
    fn tot_at(&self) -> usize { (4 * BRICK_CELLS + 3) * self.room.nb() }
    fn indirect_at(&self) -> u64 { ((self.tot_at() + 3) * 4) as u64 }
    /// Where the totals' highest over the tick's passes are in `scratch`
    /// (words; then the beams' scatters' highest).
    fn most_at(&self) -> usize { self.tot_at() + 15 }
    /// Where the counters after the tallies are in the deposits (words).
    fn tail_at(&self) -> usize { self.room.tail_at() }
    /// Where part `k` of the steady cache lies: its buffer, and the word.
    fn part(&self, k: usize) -> (&wgpu::Buffer, usize) { Self::part_of(&self.b, self.room, k) }
    fn part_of(b: &Buffers, room: Room, k: usize) -> (&wgpu::Buffer, usize) {
        if k + 1 < STEADY_PARTS { (&b.steady, PART_WORDS * room.n() * k) } else { (&b.acc, room.tail_at() + ACC_TAIL) }
    }

    /// A tick's steps, in order (after `rad_gather` when `gather`): for each
    /// pass (see [`Self::passes`]) its parameters, cleared deposits, and its
    /// kernels with their dispatches; then, with `pack`, what changed packed.
    fn steps(&self, mask: u8, gather: bool, pack: bool) -> Vec<Step> {
        // (The edge bricks not held have sources to count and an edge to book.)
        let [held, all] = [self.live, self.live + self.edge.len()].map(|b| (dispatch_2d((b * BRICK_CELLS).div_ceil(64)), dispatch_2d(b)));
        let mut v = vec![Step::ClearMost];
        // rad_gather reads the parameters too (the pool's copy, the cells):
        // the first pass's, put in place before it.
        if gather { v.extend([Step::Params(0), Step::Gather]) }
        for (slot, own) in self.pass_kinds(mask).into_iter().enumerate() {
            v.extend([Step::Params(slot), Step::ClearAcc]);
            if slot == 0 { v.extend([Step::Job(0, D::Direct(held.0)), Step::Job(10, D::Direct(held.1))]) }
            v.extend([Step::Job(1, D::Direct(all.0)), Step::Job(2, D::Direct(all.1)), Step::Job(3, D::Direct((1, 1))), Step::Job(4, D::Direct(all.0)), Step::Indirect]);
            if own { v.push(Step::Job(5, D::Indirect(0))) }
            v.extend([Step::Job(6, D::Indirect(12)), Step::Job(7, D::Indirect(24)), Step::Job(9, D::Indirect(36)), Step::Job(8, D::Direct(all.0))]);
        }
        if pack { v.push(Step::Job(11, D::Direct(held.0))) }
        v
    }

    /// Whether each of the tick's passes is its own (the rest store a part only).
    fn pass_kinds(&self, mask: u8) -> Vec<bool> {
        let k = mask.count_ones() as usize;
        (0..k).map(|j| j + 1 == k).collect()
    }

    fn encode_steps(&self, enc: &mut wgpu::CommandEncoder, steps: &[Step]) {
        let params = (PARAM_WORDS * 4) as u64;
        let mut at = 0;
        while at < steps.len() {
            match steps[at] {
                Step::ClearMost => {
                    enc.clear_buffer(&self.b.scratch, (self.most_at() * 4) as u64, Some(16));
                    enc.clear_buffer(&self.b.acc, ((self.tail_at() + PASS_TAIL) * 4) as u64, Some(((ACC_TAIL - PASS_TAIL) * 4) as u64));
                }
                Step::ClearAcc => enc.clear_buffer(&self.b.acc, 0, Some(((self.tail_at() + PASS_TAIL) * 4) as u64)),
                Step::Params(slot) => enc.copy_buffer_to_buffer(&self.params_all, slot as u64 * params, &self.params, 0, params),
                Step::Indirect => enc.copy_buffer_to_buffer(&self.b.scratch, self.indirect_at(), &self.indirect, 0, 48),
                Step::Gather => {
                    let (pipe, _) = self.kernels.gather.as_ref().expect("made on a pool");
                    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("rad gather"), timestamp_writes: None });
                    pass.set_bind_group(0, self.gather.as_ref().expect("made on a pool"), &[]);
                    pass.set_pipeline(pipe);
                    let (x, y) = dispatch_2d((self.live * BRICK_CELLS).div_ceil(64));
                    pass.dispatch_workgroups(x, y, 1);
                }
                Step::Job(..) => {
                    // A run of kernels in one compute pass.
                    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("rad"), timestamp_writes: None });
                    pass.set_bind_group(0, &self.bind_group, &[]);
                    while let Some(Step::Job(k, d)) = steps.get(at) {
                        pass.set_pipeline(self.kernels.get(*k));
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
    /// cells from the pool's state; with `pack` for `Back::Changed`).
    pub(crate) fn encode(&self, enc: &mut wgpu::CommandEncoder, mask: u8, gather: bool, pack: bool) {
        let steps = self.steps(mask, gather, pack);
        self.encode_steps(enc, &steps);
    }

    /// Records the read-back into `read`: per cell the emission and results
    /// (`full`; else only the RW words, which on a pool hold the light),
    /// the parts of the steady cache traced this tick (per cell, when
    /// `steady`; their per-brick edges always), the per-brick tallies with
    /// the counters after them, the three packet totals and the beams'
    /// scatters (the most of the tick's passes), then as much of the host's
    /// list, and (`Changed`) of rad_pack's records, as is likely to be there.
    /// Where each is.
    pub(crate) fn encode_read(&mut self, enc: &mut wgpu::CommandEncoder, mask: u8, what: Back, steady: bool) -> Plan {
        let (n, nb, held, all) = (self.room.n(), self.room.nb(), self.live * BRICK_CELLS, self.live + self.edge.len());
        let traced = || (0..STEADY_PARTS).filter(|&p| mask & 1 << p != 0);
        let (tail, most, exits) = (self.tail_at(), self.most_at(), self.exit_guess.min(self.exit_capacity));
        let mut runs: Vec<(&wgpu::Buffer, usize, usize)> = Vec::new();
        // (The emission's words, and the results' after the room for them.)
        if what == Back::Full { runs.push((&self.b.out, 0, held * EW)) }
        if matches!(what, Back::Full | Back::Light) { runs.push((&self.b.out, n * EW, held * RW)) }
        if steady && what != Back::Changed { runs.extend(traced().map(|p| { let (b, at) = Self::part_of(&self.b, self.room, p); (b, at, PART_WORDS * held) })) }
        runs.extend(traced().map(|p| (&self.b.steady, STEADY_WORDS * n + 4 * nb * p, 4 * all)));
        runs.extend([(&self.b.acc, 22 * n, 6 * all), (&self.b.acc, tail, ACC_TAIL), (&self.b.scratch, most, 4)]);
        let room = Self::packet_words(self.capacity, self.scatter_capacity, 0);
        let recs = if what == Back::Changed { self.rec_guess.min(room) } else { 0 };
        if exits > 0 { runs.push((&self.packets, room, exits * PW)) }
        if recs > 0 { runs.push((&self.packets, 0, recs)) }
        let words: usize = runs.iter().map(|r| r.2).sum();
        if words > self.read_room {
            self.read_room = words + words / 4;
            self.read = buffer(&self.device, "rad read", self.read_room, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        }
        let mut at = 0;
        for (b, o, words) in runs {
            enc.copy_buffer_to_buffer(b, (o * 4) as u64, &self.read, (at * 4) as u64, (words * 4) as u64);
            at += words;
        }
        let recs_at = words - recs;
        let exits_at = recs_at - exits * PW;
        let most_at = exits_at - 4;
        let tail_at = most_at - ACC_TAIL;
        self.traffic.back += words as u64 * 4;
        Plan { mask, what, steady, words, tail_at, most_at, exits_at, recs_at }
    }

    pub(crate) fn read_buffer(&self) -> &wgpu::Buffer { &self.read }

    /// Parts of the steady cache on the GPU (a bit each in `parts`; per
    /// cell to_solid, to_gas, light ×3), read back one after another.
    pub(crate) fn read_steady(&self, parts: u8) -> Vec<u32> {
        let n = self.room.n();
        let mut enc = self.device.create_command_encoder(&Default::default());
        let mut at = 0;
        let words = parts.count_ones() as usize * 10 * n;
        let read = buffer(&self.device, "rad read steady", words, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        for p in (0..STEADY_PARTS).filter(|&p| parts & 1 << p != 0) {
            let (b, from) = self.part(p);
            enc.copy_buffer_to_buffer(b, from as u64 * 4, &read, (at * 4) as u64, (PART_WORDS * n * 4) as u64);
            at += PART_WORDS * n;
        }
        self.queue.submit([enc.finish()]);
        map_words(&self.device, &read, at)
    }

    /// The light of the last tick on a pool (glow, incident, dose), read back.
    pub(crate) fn read_light(&self, light: &mut Light) {
        let n = self.room.n();
        let read = buffer(&self.device, "rad read light", n * RW, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&self.b.out, (n * EW * 4) as u64, &read, 0, (n * RW * 4) as u64);
        self.queue.submit([enc.finish()]);
        let data = map_words(&self.device, &read, n * RW);
        Self::unpack_light(light, &data, n);
    }

    fn unpack_light(light: &mut Light, data: &[u32], n: usize) {
        for i in 0..n {
            let r = i * RW;
            light.glow[i] = [get64(data, r), get64(data, r + 2), get64(data, r + 4)];
            light.incident[i] = [get64(data, r + 8), get64(data, r + 10), get64(data, r + 12)];
            light.dose[i] = get64(data, r + 14);
        }
    }

    /// One part's per-cell arrays from `data` (10 words a cell from `at`).
    fn part_cells(data: &[u32], at: usize, n: usize, part: &mut SteadyPart) {
        let edge = core::mem::take(&mut part.edge);
        *part = SteadyPart::gather(n, |i| core::array::from_fn(|j| get64(data, at + 10 * i + 2 * j)), edge);
    }

    /// Writes a read-back (laid out as `plan` says) into the world and
    /// light: a window's changes, or the cells' energies (unless on a pool, where they went into
    /// its state), the light (when it came back; always for a full
    /// read-back), the parts of the steady cache traced this tick, the edge
    /// tallies, and what left a window or stopped in a brick it doesn't hold.
    pub(crate) fn unpack(&mut self, w: &mut World, light: &mut Light, data: &[u32], plan: &Plan) {
        let n = w.cells.len();
        if plan.what != Back::Tallies {
            // (As `rad::radiate`: the light's arrays are the held cells'.)
            light.glow.resize(n, [0; 3]);
            light.incident.resize(n, [0; 3]);
            light.dose.resize(n, 0);
        }
        // What each part traced in a window leaves in its cells, by the full box's.
        let mut parts: [Vec<(u32, [i64; 5])>; STEADY_PARTS] = Default::default();
        let mut at = 0;
        if plan.what == Back::Light {
            Self::unpack_light(light, data, n);
            at = n * RW;
        } else if plan.what == Back::Full {
            let res = n * EW;
            let mut next = core::mem::take(&mut w.next);
            for i in 0..n {
                let mut c = w.cells[i];
                let r = res + i * RW;
                c.energy.0 = get64(data, r);
                c.solid_energy.0 = get64(data, r + 2);
                c.skin.0 = get64(data, r + 4);
                c.nuclear.0 = get64(data, r + 6);
                c.flame = Energy::ZERO;
                next[i] = c;
                light.incident[i] = [get64(data, r + 8), get64(data, r + 10), get64(data, r + 12)];
                light.dose[i] = get64(data, r + 14);
                let e = i * EW;
                light.glow[i] = [get64(data, e + 6), get64(data, e + 8), get64(data, e + 10)];
            }
            core::mem::swap(&mut w.cells, &mut next);
            w.next = next;
            at = n * (EW + RW);
        } else if plan.what == Back::Changed {
            self.unpack_changed(w, light, &data[plan.recs_at..][..data[plan.tail_at + REC_COUNT] as usize], &mut parts);
        }
        // The host's list: what left by a side or the floor, and what
        // stopped in bricks not held, this tick's own and each traced part's.
        let mut hand_backs = Vec::new();
        let mut implicit: Vec<(u32, i64)> = Vec::new();
        for k in 0..data[plan.tail_at + PASS_TAIL] as usize {
            let v = &data[plan.exits_at + k * PW..][..PW];
            let at = |o: usize| [v[o] as i32 as i64, v[o + 1] as i32 as i64, v[o + 2] as i32 as i64];
            let e = get64(v, 6);
            if v[11] == 0 {
                hand_backs.push(HandBack { pos: at(0), dir: at(3), energy: e, band: v[8] as u8, bounces: (v[8] >> 8) as u8, kelvin: (v[8] >> 16) as u16, stream: get64(v, 9) as u64 });
            } else if e != 0 {
                let d = w.dense_index(v[0] as usize, v[1] as usize, v[2] as usize) as u32;
                if v[11] == 1 { implicit.push((d, e)) } else { parts[v[11] as usize - 2].push((d, [0, e, 0, 0, 0])) }
            }
        }
        if light.hand_back.is_some() {
            // In packet order, as `rad::radiate` sorts them.
            hand_backs.sort_unstable_by_key(|h| (h.stream, h.pos, h.dir, h.energy, h.band, h.bounces, h.kelvin));
            light.hand_back = Some(hand_backs);
            light.ir_out_sides = get64(data, plan.tail_at + PASS_TAIL + 1);
        }
        // The parts traced this tick replace theirs (with no cache yet, all
        // four: a new cache). Their per-cell arrays stay on the GPU unless
        // read (`steady`; else `fill_steady`): zeros or as last read till then.
        let traced: Vec<usize> = (0..STEADY_PARTS).filter(|&p| plan.mask & 1 << p != 0).collect();
        let mut st = match light.steady.take() {
            Some(s) if traced.len() == 1 => s,
            _ => Box::new(Steady::empty(w.dense_cells(), w.dense_bricks(), w.tick)),
        };
        for &p in &traced {
            st.traced[p] = w.tick;
            // (With what stopped in bricks a window doesn't hold, to their gas.)
            if plan.what == Back::Changed { Self::part_pairs(core::mem::take(&mut parts[p]), &mut st.parts[p]) }
            else if plan.steady { Self::part_cells(data, at, n, &mut st.parts[p]); at += 10 * n }
        }
        let all = self.live + self.edge.len();
        // Each brick's place in the full box and its number on the GPU.
        let held = self.slot_of.iter().enumerate().map(|(b, &s)| (w.dense_brick_of(b), s));
        let numbers: Vec<(usize, usize)> = held.chain(self.edge.iter().enumerate().map(|(k, &d)| (d, self.live + k))).collect();
        for &p in &traced {
            let mut edge = vec![(0, 0); w.dense_bricks()];
            for &(d, j) in &numbers { edge[d] = (get64(data, at + 4 * j), get64(data, at + 4 * j + 2)) }
            st.parts[p].edge = edge;
            at += 4 * all;
        }
        self.steady_on_gpu = Some(st.traced);
        light.absorbed.clear();
        // What crossed at bricks not held is booked with the first held one.
        for (b, &(d, j)) in numbers.iter().enumerate() {
            let own = if b < self.slot_of.len() { get64(data, at + 6 * j) } else { 0 };
            let Some(t) = w.tallies.get_mut(if b < self.slot_of.len() { b } else { 0 }) else { continue };
            let (came, went) = st.edge(d);
            t.radiation_out += own + went;
            t.radiation_in += came;
        }
        // A window's light so far is this tick's own: with it what the cache
        // holds (for cells the box doesn't, that goes to their gas).
        if plan.what == Back::Changed {
            for p in &st.parts { for (d, v) in p.iter() {
                match w.held_of(d) {
                    Some(i) => for b in 0..3 { light.incident[i][b] += v[2 + b] },
                    None => implicit.push((d as u32, v[0] + v[1])),
                }
            } }
        }
        light.implicit = implicit;
        light.steady = Some(st);
    }

    /// The cells and the light of a window from rad_pack's records, and into
    /// `parts` what the parts traced this tick leave in them.
    fn unpack_changed(&self, w: &mut World, light: &mut Light, mut recs: &[u32], parts: &mut [Vec<(u32, [i64; 5])>; STEADY_PARTS]) {
        light.glow.fill([0; 3]);
        light.incident.fill([0; 3]);
        light.dose.fill(0);
        for c in w.cells.iter_mut() { c.flame = Energy::ZERO }
        let mut bricks = vec![0; self.live];
        for (b, &s) in self.slot_of.iter().enumerate() { bricks[s] = b }
        while let [head, rest @ ..] = recs {
            recs = rest;
            let (g, marks) = ((head & ((1 << REC_BITS) - 1)) as usize, head >> REC_BITS);
            let i = bricks[g / BRICK_CELLS] * BRICK_CELLS + g % BRICK_CELLS;
            let mut next = || { let v = get64(recs, 0); recs = &recs[2..]; v };
            let c = &mut w.cells[i];
            for (f, e) in [&mut c.energy, &mut c.solid_energy, &mut c.skin, &mut c.nuclear].into_iter().enumerate() { if marks & 1 << f != 0 { e.0 = next() } }
            if marks & 16 != 0 { light.glow[i] = core::array::from_fn(|_| next()) }
            if marks & 32 != 0 { light.incident[i] = core::array::from_fn(|_| next()) }
            if marks & 64 != 0 { light.dose[i] = next() }
            for (k, p) in parts.iter_mut().enumerate() { if marks & 128 << k != 0 { p.push((w.dense_of(i) as u32, core::array::from_fn(|_| next()))) } }
        }
    }

    /// A part's per-cell arrays from its cells' deposits, in any order.
    fn part_pairs(mut pairs: Vec<(u32, [i64; 5])>, part: &mut SteadyPart) {
        pairs.sort_unstable_by_key(|p| p.0);
        pairs.dedup_by(|b, a| { let same = a.0 == b.0; if same { a.1[1] += b.1[1] } same });
        (part.cells, part.deposits) = pairs.into_iter().unzip();
    }

    /// Fills in the per-cell arrays of the parts (a bit each in `parts`)
    /// of a steady cache left on the GPU.
    pub(crate) fn fill_steady(&self, light: &mut Light, parts: u8) {
        let n = self.room.n();
        let Some(st) = light.steady.as_deref_mut() else { return };
        assert_eq!(self.steady_on_gpu, Some(st.traced), "the GPU holds this steady cache");
        let data = self.read_steady(parts);
        for (k, p) in (0..STEADY_PARTS).filter(|&p| parts & 1 << p != 0).enumerate() { Self::part_cells(&data, 10 * n * k, n, &mut st.parts[p]) }
    }
}

/// A brick's cells as rad.wgsl's `load` reads them: field by field.
fn pack_brick(cells: &[Cell], v: &mut [u32]) {
    for (l, c) in cells.iter().enumerate() {
        v[l] = c.substance as u32;
        let stores = c.solid.iter().map(|m| m.0).chain([c.water.0]).chain(c.gas.iter().map(|m| m.0)).chain([c.energy, c.solid_energy, c.skin, c.nuclear, c.flame].map(|e| e.0)).chain([c.ice.0]);
        for (k, x) in stores.enumerate() {
            v[(1 + 2 * k) * BRICK_CELLS + l] = x as u32;
            v[(2 + 2 * k) * BRICK_CELLS + l] = (x as u64 >> 32) as u32;
        }
    }
}

/// Writes words into a buffer, from word `at` on, and counts them.
fn send(queue: &wgpu::Queue, traffic: &mut Traffic, b: &wgpu::Buffer, at: usize, words: &[u32]) {
    if words.is_empty() { return }
    queue.write_buffer(b, (at * 4) as u64, bytemuck::cast_slice(words));
    traffic.up += words.len() as u64 * 4;
}

/// Whether radiation runs on a pool's state: no; all of it, the pool's cells
/// in the given copy and the results into it; or those bricks the pool
/// holds, and the results come back too.
#[derive(Copy, Clone)]
pub(crate) enum Pool { No, Whole(u32), Some(u32) }

/// One box's light to work out ([`radiate_all`]), and the box's first brick
/// in the world.
pub(crate) struct Lit<'a> { pub rad: &'a mut GpuRadiation, pub lo: [i32; 3], pub world: &'a mut World, pub light: &'a mut Light }

/// The levels a window's box was made from, and the pool that holds the
/// refined bricks after the reaction.
pub(crate) struct Beside<'a> { pub pool: &'a mut PoolDiffusion, pub levels: &'a Levels, pub world: &'a World }

impl Beside<'_> {
    /// The pool's slot that holds a box's brick, by its key in the world, and
    /// whether the brick takes radiation's results as they are
    /// (`Levels::window_back`: a coarse one's go elsewhere).
    fn slot(&self, k: [i32; 3]) -> Option<(usize, bool)> {
        self.pool.holds(self.world, self.world.index.slot(k)?).map(|s| (s, !self.levels.is_coarse_key(k)))
    }
}

/// One tick of radiation in each of several boxes of one device, together:
/// one submit and one wait for all of them (more on a tick one runs out of
/// packet slots). Each box, and its light, exactly as `rad::radiate` leaves
/// them; or untouched, where the device had no room for it. Which were done,
/// and how often it waited. The bricks `beside` holds as they stand are
/// taken from it, not sent, and its refined ones are left there as they come
/// back. (No brick is in two windows: `Levels::clusters`.)
pub(crate) async fn radiate_all(lit: &mut [Lit<'_>], sky: &Sky, mut beside: Option<Beside<'_>>) -> (Vec<bool>, u64) {
    let mut done = vec![false; lit.len()];
    let mut waits = 0;
    let copy = beside.as_ref().map_or(0, |b| b.pool.levels_state().1 as u32);
    // The boxes to go: their parts traced, whether the kernels must run
    // (again), and whether cells are to be gathered first.
    let mut todo: Vec<(usize, u8, bool, bool)> = Vec::new();
    let mut some = vec![Pool::No; lit.len()];
    for (i, x) in lit.iter_mut().enumerate() {
        // (Room for the host's list, where there can be one.)
        let list = if x.rad.exit_capacity > 0 || x.world.index.full && x.light.hand_back.is_none() { 0 } else { 256 };
        if !x.rad.follow(x.world).await || !x.rad.grow([0, 0, 0, 0, list]).await { continue }
        let lo = x.lo;
        let from = |k: [i32; 3]| beside.as_ref().and_then(|b| b.slot([k[0] + lo[0], k[1] + lo[1], k[2] + lo[2]]));
        let gather = x.rad.send_changed(x.world, beside.as_ref().map(|b| &*b.pool), &from);
        if gather { some[i] = Pool::Some(copy) }
        let mask = x.rad.prepare(x.world, sky, x.light, &mut Timings::default());
        todo.push((i, mask, true, gather));
    }
    while let Some(&(first, ..)) = todo.first() {
        let (device, queue) = (lit[first].rad.device.clone(), lit[first].rad.queue.clone());
        let mut enc = device.create_command_encoder(&Default::default());
        let mut plans = Vec::new();
        for &(i, mask, run, gather) in &todo {
            let x = &mut lit[i];
            if run {
                x.rad.write_params(x.world, x.light, mask, some[i]);
                x.rad.encode(&mut enc, mask, gather, true);
            }
            plans.push(x.rad.encode_read(&mut enc, mask, Back::Changed, true));
        }
        queue.submit([enc.finish()]);
        waits += 1;
        let reads: Vec<_> = todo.iter().zip(&plans).map(|(t, p)| Some((lit[t.0].rad.read_buffer(), p.words))).collect();
        let data = crate::wait::read_all(&device, &reads).await;
        let mut again = Vec::new();
        for ((&(i, mask, ..), plan), data) in todo.iter().zip(&plans).zip(&data) {
            let x = &mut lit[i];
            // The pool's refined bricks as this box's light left them.
            let mut settled = |x: &Lit, there: bool| if let Some(p) = beside.as_mut() {
                for (b, &s) in x.rad.slot_of.iter().enumerate() {
                    let at = x.rad.pooled[s];
                    if at < TAKE_ONLY { p.pool.settled(at as usize, there.then(|| &x.world.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS])) }
                }
            };
            match x.rad.fits(data, plan).await {
                Fit::Yes => { x.rad.unpack(x.world, x.light, data, plan); settled(x, true); done[i] = true }
                Fit::ReadMore => again.push((i, mask, false, false)),
                // (From the cells it gathered: the pool's have been written over.)
                Fit::Again => again.push((i, mask, true, false)),
                // (The part it traced is not the CPU's, nor what the pool has.)
                Fit::NoRoom => { x.rad.forget_steady(); settled(x, false) }
            }
        }
        todo = again;
    }
    (done, waits)
}

/// Whether a run's packets fitted (`GpuRadiation::fits`): they did; they
/// did, but more of the host's list is to be read; the tick must run again
/// with the slots made for it; or the device has no room for them.
pub(crate) enum Fit { Yes, ReadMore, Again, NoRoom }

/// A read-back: the parts traced (a bit each), what was asked for, its
/// words, and where the counters, the most packets, the host's list and the
/// records of what changed are.
pub(crate) struct Plan { mask: u8, what: Back, steady: bool, pub words: usize, tail_at: usize, most_at: usize, exits_at: usize, recs_at: usize }

/// What a read-back holds per cell: the emission and results (`Full`),
/// the light only (`Light`, on a pool), nothing (`Tallies`), or what changed
/// (`Changed`, a window's: rad_pack's records, the parts traced among them).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Back { Full, Light, Tallies, Changed }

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
    crate::wait::block(crate::wait::read(device, read, words))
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
