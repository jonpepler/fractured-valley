//! The harness: real faces from fv-core scenes, the reference fluxes from
//! fv-core's own `diffuse_face`, and the shared physics run three ways
//! (CPU, rust-gpu's WGSL, fv-gpu's hand-written WGSL) on the same buffers.

use fv_core::rad::Sky;
use fv_core::scene::{campfire, valley};
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::units::*;
use fv_core::world::World;
use phys::{CELL_WORDS, FLUX_WORDS, JOB_WORDS, SIDE_WORDS};
use std::time::Instant;

pub mod ops;

/// Every interior face of a world, ready for the kernels.
pub struct Data {
    pub name: String,
    pub ambient: i64,
    pub sides: Vec<u32>,
    pub cells: Vec<u32>,
    pub jobs: Vec<u32>,
    /// fv-core's `diffuse_face` for each job, packed as the kernels write it.
    pub expected: Vec<u32>,
    pub faces: usize,
}

impl Data {
    pub fn params(&self) -> Vec<u32> { vec![self.ambient as u32, (self.ambient as u64 >> 32) as u32, self.faces as u32, 0] }
}

fn push64(v: &mut Vec<u32>, x: i64) { v.push(x as u32); v.push((x as u64 >> 32) as u32) }

pub fn pack_flux(v: &mut Vec<u32>, f: &fv_core::transport::Flux) {
    push64(v, f.energy.0);
    push64(v, f.carried.0);
    for k in 0..7 { push64(v, f.gas[k].0) }
    push64(v, f.flame.0);
    v.push(if f.film { 2 } else { 0 });
}

/// A small deterministic stream (speeds at the faces).
fn lcg(s: &mut u64) -> u64 { *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); *s >> 33 }

/// The faces of `w` as it stands, with made-up air speeds (0–3 m/s, a
/// quarter of them still). Sides come from fv-core itself (flame reach included).
pub fn collect(name: &str, w: &World) -> Data {
    let sides = fv_core::transport::sides(w);
    let mut d = Data { name: name.into(), ambient: w.ambient.0, sides: vec![], cells: vec![], jobs: vec![], expected: vec![], faces: 0 };
    for s in &sides { fv_gpu::pack_side(&mut d.sides, s) }
    for c in &w.cells { fv_gpu::pack_cell(&mut d.cells, c) }
    let mut seed = 7u64;
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
        let lo = w.idx(x, y, z);
        for axis in 0..3 {
            let (mut q, n) = ([x, y, z], [w.nx, w.ny, w.nz]);
            q[axis] += 1;
            if q[axis] >= n[axis] { continue }
            let hi = w.idx(q[0], q[1], q[2]);
            let r = lcg(&mut seed);
            let speed = if r % 4 == 0 { 0 } else { (r % 6001) as i64 - 3000 };
            d.jobs.extend([lo as u32, hi as u32, axis as u32, speed as i32 as u32]);
            let f = fv_core::transport::diffuse_face(&w.cells[lo], &sides[lo], &w.cells[hi], &sides[hi], speed.abs(), axis);
            pack_flux(&mut d.expected, &f);
            d.faces += 1;
        }
    }}}
    d
}

/// A campfire 60 ticks after lighting: flames, pressure, film faces.
pub fn campfire_data() -> Data {
    let f = campfire(24, 16);
    let mut sim = Sim::new(f.world, Sky::afternoon());
    for t in 0..30 { for (i, &(x, y, z)) in f.torch.iter().enumerate() { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(2_000) } }) } }
    for _ in 0..60 { sim.step() }
    collect("campfire", &sim.world)
}

/// A 32×32×60 valley: ground, grass, a crib, open water.
pub fn valley_data() -> Data {
    let v = valley(7, 32, 32, 60);
    let mut sim = Sim::new(v.world, Sky::afternoon());
    for _ in 0..10 { sim.step() }
    collect("valley", &sim.world)
}

/// The shared physics on the CPU, every face.
pub fn run_cpu(d: &Data) -> Vec<u32> {
    let mut out = vec![0u32; d.faces * FLUX_WORDS];
    let amb = fvm::I::from_words(d.ambient as u32, (d.ambient as u64 >> 32) as u32);
    for t in 0..d.faces { phys::face_job(t, &d.sides, &d.cells, &d.jobs, amb, &mut out) }
    out
}

/// fv-core's own `diffuse_face` over the same faces (for timing; the result is `expected`).
pub fn run_fv_core(w: &World, d: &Data) -> usize {
    let sides = fv_core::transport::sides(w);
    let mut n = 0;
    for j in d.jobs.chunks(JOB_WORDS) {
        let f = fv_core::transport::diffuse_face(&w.cells[j[0] as usize], &sides[j[0] as usize], &w.cells[j[1] as usize], &sides[j[1] as usize], (j[3] as i32).abs() as i64, j[2] as usize);
        n += f.film as usize;
    }
    n
}

/// SPIR-V (rust-gpu's output) to WGSL, through naga, with each loop's
/// `break if` hoisted (`hoist_break_ifs`) unless FV_RAW_BREAK_IF is set.
pub fn spirv_to_wgsl(spv: &[u8]) -> Result<String, String> {
    spirv_to_wgsl_with(spv, std::env::var_os("FV_RAW_BREAK_IF").is_none())
}

/// `spirv_to_wgsl`, saying whether to hoist the `break if`s.
pub fn spirv_to_wgsl_with(spv: &[u8], hoist: bool) -> Result<String, String> {
    let opts = naga::front::spv::Options { adjust_coordinate_space: false, strict_capabilities: true, block_ctx_dump_prefix: None };
    let module = naga::front::spv::parse_u8_slice(spv, &opts).map_err(|e| format!("naga spv-in: {e:?}"))?;
    let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
        .validate(&module).map_err(|e| format!("naga validate: {e:?}"))?;
    let mut module = module;
    if hoist { hoist_break_ifs(&mut module) }
    let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
        .validate(&module).map_err(|e| format!("naga validate (after hoisting break-ifs): {e:?}"))?;
    naga::back::wgsl::write_string(&module, &info, naga::back::wgsl::WriterFlags::empty()).map_err(|e| format!("naga wgsl-out: {e:?}"))
}

/// Works around a naga MSL bug (seen on naga 30 with Metal). A loop's
/// `break if c` sits in its `continuing` block, but naga's MSL writer moves
/// the continuing block to the top of the next pass, after the loop's
/// variables are updated, and writes `c` out again from those variables.
/// So the test reads the next pass's values and the loop ends a pass early.
/// Here each condition is saved to its own variable in the body, right where
/// it is computed, and `break if` reads that variable instead.
pub fn hoist_break_ifs(module: &mut naga::Module) {
    use naga::{Expression, Scalar, Span, Type, TypeInner};
    let bool_ty = module.types.insert(Type { name: None, inner: TypeInner::Scalar(Scalar::BOOL) }, Span::UNDEFINED);
    let mut fix = |f: &mut naga::Function| {
        let mut body = std::mem::take(&mut f.body);
        walk(&mut body, f, bool_ty);
        f.body = body;
    };
    for (_, f) in module.functions.iter_mut() { fix(f) }
    for e in module.entry_points.iter_mut() { fix(&mut e.function) }

    fn walk(block: &mut naga::Block, f: &mut naga::Function, bool_ty: naga::Handle<naga::Type>) {
        use naga::Statement as S;
        for (st, _) in block.span_iter_mut() {
            match st {
                S::Block(b) => walk(b, f, bool_ty),
                S::If { accept, reject, .. } => { walk(accept, f, bool_ty); walk(reject, f, bool_ty) }
                S::Switch { cases, .. } => for c in cases.iter_mut() { walk(&mut c.body, f, bool_ty) },
                S::Loop { body, continuing, break_if } => {
                    walk(body, f, bool_ty);
                    walk(continuing, f, bool_ty);
                    let Some(cond) = *break_if else { continue };
                    // The condition, or the operand of its `!` (rust-gpu's usual
                    // `break if !(c)`), as computed at the top level of the body.
                    let emitted_at = |h: naga::Handle<Expression>| body.iter().position(|s| matches!(s, S::Emit(r) if r.index_range().contains(&(h.index() as u32))));
                    let (saved, negate) = match f.expressions[cond] {
                        Expression::Unary { op: naga::UnaryOperator::LogicalNot, expr } if emitted_at(cond).is_none() => (expr, true),
                        _ => (cond, false),
                    };
                    let Some(at) = emitted_at(saved) else { continue };
                    let var = f.local_variables.append(naga::LocalVariable { name: Some(format!("break_if_{}", saved.index())), ty: bool_ty, init: None }, naga::Span::UNDEFINED);
                    let ptr = f.expressions.append(Expression::LocalVariable(var), naga::Span::UNDEFINED);
                    body.splice(at + 1..at + 1, naga::Block::from_vec(vec![S::Store { pointer: ptr, value: saved }]));
                    let load = f.expressions.append(Expression::Load { pointer: ptr }, naga::Span::UNDEFINED);
                    let test = if negate { f.expressions.append(Expression::Unary { op: naga::UnaryOperator::LogicalNot, expr: load }, naga::Span::UNDEFINED) } else { load };
                    continuing.push(S::Emit(naga::Range::new_from_bounds(load, test)), naga::Span::UNDEFINED);
                    *break_if = Some(test);
                }
                _ => {}
            }
        }
    }
}

/// fv-gpu's hand-written `diffuse_face` (its common.wgsl, verbatim) with a
/// small entry point over the same buffers.
pub fn handwritten_wgsl() -> String {
    fv_gpu::constants() + include_str!("../../../rust-core/fv-gpu/src/common.wgsl") + HAND_ENTRY
}
const HAND_ENTRY: &str = r#"
@group(0) @binding(0) var<storage, read> params: array<u32>;
@group(0) @binding(1) var<storage, read> sides: array<u32>;
@group(0) @binding(2) var<storage, read> cells: array<u32>;
@group(0) @binding(3) var<storage, read> jobs: array<u32>;
@group(0) @binding(4) var<storage, read_write> out: array<u32>;
fn lds(o: u32) -> I { return I(sides[o], sides[o + 1u]); }
fn side(i: u32) -> Side {
    let o = i * 29u;
    var s: Side;
    s.t = lds(o); s.t_cond = lds(o + 2u); s.t_skin = lds(o + 4u); s.gas_ml = lds(o + 6u);
    s.half = lds(o + 8u); s.excess = lds(o + 10u); s.flame_t = lds(o + 12u); s.flame_heat = lds(o + 14u);
    s.flame_fill = lds(o + 16u); s.fuel_g = lds(o + 18u); s.reached = lds(o + 20u); s.water_g = lds(o + 22u);
    s.cap_cond = lds(o + 24u); s.cap_skin = lds(o + 26u);
    let f = sides[o + 28u];
    s.permeable = (f & 1u) != 0u; s.wet = (f & 2u) != 0u;
    return s;
}
fn gas(c: u32, k: u32) -> I { let o = c * 20u + 2u * k; return I(cells[o], cells[o + 1u]); }
fn ambient() -> I { return I(params[0], params[1]); }
@compute @workgroup_size(64)
fn faces_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let t = id.x + id.y * 65535u * 64u;
    if (t >= params[2]) { return; }
    let j = t * 4u;
    let lo = jobs[j]; let hi = jobs[j + 1u]; let axis = jobs[j + 2u];
    let f = diffuse_face(lo, side(lo), hi, side(hi), abs_(i_(bitcast<i32>(jobs[j + 3u]))), axis);
    let o = t * 21u;
    out[o] = f.energy.x; out[o + 1u] = f.energy.y; out[o + 2u] = f.carried.x; out[o + 3u] = f.carried.y;
    for (var k = 0u; k < 7u; k++) { out[o + 4u + 2u * k] = f.gas[k].x; out[o + 5u + 2u * k] = f.gas[k].y; }
    out[o + 18u] = f.flame.x; out[o + 19u] = f.flame.y;
    out[o + 20u] = select(0u, 2u, f.film);
}
"#;

pub struct Gpu { pub device: wgpu::Device, pub queue: wgpu::Queue, pub name: String }

pub fn gpu() -> Result<Gpu, String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() }))
        .map_err(|e| format!("no GPU adapter: {e}"))?;
    let name = format!("{} ({:?})", adapter.get_info().name, adapter.get_info().backend);
    let mut limits = wgpu::Limits::default();
    limits.max_storage_buffer_binding_size = adapter.limits().max_storage_buffer_binding_size;
    limits.max_buffer_size = adapter.limits().max_buffer_size;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { label: Some("single-model"), required_limits: limits, ..Default::default() }))
        .map_err(|e| format!("no GPU device: {e}"))?;
    Ok(Gpu { device, queue, name })
}

/// What one kernel gave and how long it took.
pub struct Run { pub out: Vec<u32>, pub compile_ms: f64, pub best_ms: f64, pub median_ms: f64 }

impl Gpu {
    /// The shader module for `wgsl`, with wgpu's runtime checks as FV_CHECKS says:
    /// "none" turns them all off; "bounds", "loops" or "div" turns off just that one.
    /// For diagnosing GPU-only differences.
    pub fn module(&self, wgsl: &str) -> wgpu::ShaderModule {
        let dev = &self.device;
        let desc = wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(wgsl.into()) };
        match std::env::var("FV_CHECKS").ok().as_deref() {
            None => dev.create_shader_module(desc),
            Some(which) => {
                let mut c = wgpu::ShaderRuntimeChecks::checked();
                match which {
                    "none" => c = wgpu::ShaderRuntimeChecks::unchecked(),
                    "bounds" => c.bounds_checks = false,
                    "loops" => c.force_loop_bounding = false,
                    "div" => c.int_div_checks = false,
                    other => panic!("FV_CHECKS: unknown {other}"),
                }
                // SAFETY: a diagnostic run over fixed buffers the host sized itself.
                unsafe { dev.create_shader_module_trusted(desc, c) }
            }
        }
    }

    /// Runs `entry` of `module` once, one thread per item (64 per group), over the
    /// read-only buffers `inputs` (bindings 0..) and an output of `out_words`
    /// (the last binding), and reads the output back.
    pub fn dispatch(&self, module: &wgpu::ShaderModule, entry: &str, inputs: &[&[u32]], items: usize, out_words: usize) -> Vec<u32> {
        use wgpu::BufferUsages as U;
        let dev = &self.device;
        let pipe = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module, entry_point: Some(entry), compilation_options: Default::default(), cache: None });
        let init = |data: &[u32]| {
            let b = dev.create_buffer(&wgpu::BufferDescriptor { label: None, size: (data.len().max(1) * 4) as u64, usage: U::STORAGE | U::COPY_DST, mapped_at_creation: false });
            self.queue.write_buffer(&b, 0, &data.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>());
            b
        };
        let mut bufs: Vec<wgpu::Buffer> = inputs.iter().map(|d| init(d)).collect();
        let size = (out_words.max(1) * 4) as u64;
        bufs.push(dev.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: U::STORAGE | U::COPY_SRC, mapped_at_creation: false }));
        let read = dev.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: U::MAP_READ | U::COPY_DST, mapped_at_creation: false });
        let entries: Vec<_> = bufs.iter().enumerate().map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() }).collect();
        let group = dev.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipe.get_bind_group_layout(0), entries: &entries });
        let groups = (items as u32).div_ceil(64);
        let (x, y) = if groups <= 65_535 { (groups, 1) } else { (65_535, groups.div_ceil(65_535)) };
        let mut enc = dev.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipe);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(x, y, 1);
        }
        enc.copy_buffer_to_buffer(bufs.last().unwrap(), 0, &read, 0, size);
        self.queue.submit([enc.finish()]);
        let slice = read.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        dev.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let bytes = slice.get_mapped_range().expect("mapped range");
        bytes.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
    }

    /// Runs `faces_main` of `wgsl` over `d`, `reps` times, and reads the output back.
    pub fn run(&self, wgsl: &str, d: &Data, reps: usize) -> Run {
        use wgpu::BufferUsages as U;
        let dev = &self.device;
        let t0 = Instant::now();
        let module = self.module(wgsl);
        let pipe = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &module, entry_point: Some("faces_main"), compilation_options: Default::default(), cache: None });
        let compile_ms = t0.elapsed().as_secs_f64() * 1e3;
        let init = |data: &[u32], usage| {
            let b = dev.create_buffer(&wgpu::BufferDescriptor { label: None, size: (data.len().max(1) * 4) as u64, usage: usage | U::COPY_DST, mapped_at_creation: false });
            self.queue.write_buffer(&b, 0, &data.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>());
            b
        };
        let params = init(&d.params(), U::STORAGE);
        let sides = init(&d.sides, U::STORAGE);
        let cells = init(&d.cells, U::STORAGE);
        let jobs = init(&d.jobs, U::STORAGE);
        let size = (d.faces * FLUX_WORDS * 4) as u64;
        let out = dev.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: U::STORAGE | U::COPY_SRC, mapped_at_creation: false });
        let read = dev.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: U::MAP_READ | U::COPY_DST, mapped_at_creation: false });
        let layout = pipe.get_bind_group_layout(0);
        let bufs = [&params, &sides, &cells, &jobs, &out];
        let entries: Vec<_> = bufs.iter().enumerate().map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() }).collect();
        let group = dev.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &layout, entries: &entries });
        let groups = (d.faces as u32).div_ceil(64);
        let (x, y) = if groups <= 65_535 { (groups, 1) } else { (65_535, groups.div_ceil(65_535)) };
        let mut times = vec![];
        for _ in 0..reps.max(1) {
            let mut enc = dev.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_compute_pass(&Default::default());
                pass.set_pipeline(&pipe);
                pass.set_bind_group(0, &group, &[]);
                pass.dispatch_workgroups(x, y, 1);
            }
            let t = Instant::now();
            self.queue.submit([enc.finish()]);
            dev.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
            times.push(t.elapsed().as_secs_f64() * 1e3);
        }
        let mut enc = dev.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&out, 0, &read, 0, size);
        self.queue.submit([enc.finish()]);
        let slice = read.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        dev.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let bytes = slice.get_mapped_range().expect("mapped range");
        let out = bytes.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        times.sort_by(|a, b| a.partial_cmp(b).unwrap());
        Run { out, compile_ms, best_ms: times[0], median_ms: times[times.len() / 2] }
    }
}

/// Faces whose output differs from `expected`.
pub fn differing(d: &Data, out: &[u32]) -> usize {
    (0..d.faces).filter(|&t| out[t * FLUX_WORDS..(t + 1) * FLUX_WORDS] != d.expected[t * FLUX_WORDS..(t + 1) * FLUX_WORDS]).count()
}

/// Which output words differ, as counts per word (0–20: energy lo/hi, carried lo/hi,
/// seven gases lo/hi, flame lo/hi, word 20), and the first few faces in full.
pub fn diff_report(d: &Data, out: &[u32]) -> String {
    let mut per_word = [0usize; FLUX_WORDS];
    let mut shown = String::new();
    let mut n = 0;
    for t in 0..d.faces {
        let (a, b) = (&out[t * FLUX_WORDS..(t + 1) * FLUX_WORDS], &d.expected[t * FLUX_WORDS..(t + 1) * FLUX_WORDS]);
        if a == b { continue }
        for w in 0..FLUX_WORDS { if a[w] != b[w] { per_word[w] += 1 } }
        if n < 4 {
            let words = (0..FLUX_WORDS).filter(|&w| a[w] != b[w]).map(|w| format!("w{w}: got {:#x} want {:#x}", a[w], b[w])).collect::<Vec<_>>().join(", ");
            shown += &format!("\n      face {t}: {words}");
        }
        n += 1;
    }
    format!("    differing per word: {per_word:?}{shown}")
}

/// The per-operation fuzz kernel's SPIR-V (ops/, built like kernels/), unless FV_OPS_SPV says otherwise.
pub fn ops_spv_path() -> std::path::PathBuf {
    std::env::var_os("FV_OPS_SPV").map(Into::into).unwrap_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/../ops.spv").into())
}

/// Where rust-gpu's SPIR-V lands (cargo-gpu's output), unless FV_SPV says otherwise.
pub fn spv_path() -> std::path::PathBuf {
    std::env::var_os("FV_SPV").map(Into::into).unwrap_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/../kernels.spv").into())
}

/// Every `break if` in the WGSL whose condition is anything but a
/// `break_if_*` variable (or its `!`, or a `let` naga loads it into just
/// before): what Metal gets wrong (see
/// `hoist_break_ifs`). Also returns how many `break if`s there are.
pub fn unhoisted_break_ifs(wgsl: &str) -> (usize, Vec<String>) {
    let mut bad = vec![];
    let mut n = 0;
    for (at, _) in wgsl.match_indices("break if") {
        n += 1;
        let rest = &wgsl[at + "break if".len()..];
        let cond = rest[..rest.find(';').unwrap_or(rest.len())].trim();
        let mut v = cond;
        loop {
            let t = v.trim();
            let t = t.strip_prefix('!').unwrap_or(t).trim();
            let t = t.strip_prefix('(').and_then(|t| t.strip_suffix(')')).unwrap_or(t);
            if t == v { break }
            v = t;
        }
        // naga loads the variable into a `let` just before: follow it.
        let def = format!("let {v} = ");
        let v = match wgsl[..at].rfind(&def) {
            Some(d) => { let e = &wgsl[d + def.len()..]; e[..e.find(';').unwrap_or(e.len())].trim() }
            None => v,
        };
        // (naga's namer may add a trailing `_`.)
        let ok = v.strip_prefix("break_if_").map(|d| d.trim_end_matches('_')).is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()));
        if !ok { bad.push(cond.to_string()) }
    }
    (n, bad)
}

/// Writes a scene's buffers for the browser check.
pub fn dump(d: &Data, dir: &std::path::Path) {
    std::fs::create_dir_all(dir).unwrap();
    let w = |n: &str, v: &[u32]| std::fs::write(dir.join(format!("{}-{n}.bin", d.name)), v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    w("params", &d.params()); w("sides", &d.sides); w("cells", &d.cells); w("jobs", &d.jobs); w("expected", &d.expected);
    let _ = (SIDE_WORDS, CELL_WORDS);
}
