//! What the shaders' 64-bit emulation costs on this adapter: each emulated
//! operation (fv-gpu's `common.wgsl`, an i64 as two u32 words) timed against
//! its 32-bit stand-in, in four independent chains per thread so the time is
//! throughput, not latency. Measurement only: nothing in the engine uses it.
//!
//! `cargo run --release -p fv-gpu --example emu_cost`
use std::time::Instant;
fn main() {
    let instance = fv_gpu::instance();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    println!("{} ({:?})", adapter.get_info().name, adapter.get_info().backend);
    // (name, 32-bit stand-in, emulated): each body advances four chains a..d.
    let cases: [(&str, &str, &str); 8] = [
        ("add", "a = a + b; b = b + c; c = c + d; d = d + a;", "A = add(A, B); B = add(B, C); C = add(C, D); D = add(D, A);"),
        ("compare/min", "a = min(a, b ^ 5u); b = max(b, c ^ 3u); c = min(c, d ^ 9u); d = max(d, a ^ 1u);", "A = mn(A, I(B.x ^ 5u, B.y)); B = mx(B, I(C.x ^ 3u, C.y)); C = mn(C, I(D.x ^ 9u, D.y)); D = mx(D, I(A.x ^ 1u, A.y));"),
        ("mul (low 64)", "a = a * b; b = b * c; c = c * d; d = d * a;", "A = mul(A, B); B = mul(B, C); C = mul(C, D); D = mul(D, A);"),
        ("mul to 128", "a = a * b; b = b * c; c = c * d; d = d * a;", "A = narrow(mulw(A, B)); B = narrow(mulw(B, C)); C = narrow(mulw(C, D)); D = narrow(mulw(D, A));"),
        ("div by i32", "a = a / (b | 1u); b = b / (c | 1u); c = c / (d | 1u); d = d / (a | 1u);", "A = divi(A, i32(B.x | 1u) & 0xffff); B = divi(B, i32(C.x | 1u) & 0xffff); C = divi(C, i32(D.x | 1u) & 0xffff); D = divi(D, i32(A.x | 1u) & 0xffff);"),
        ("div 64/64", "a = a / (b | 1u); b = b / (c | 1u); c = c / (d | 1u); d = d / (a | 1u);", "A = div(A, I(B.x | 1u, B.y & 0xffu)); B = div(B, I(C.x | 1u, C.y & 0xffu)); C = div(C, I(D.x | 1u, D.y & 0xffu)); D = div(D, I(A.x | 1u, A.y & 0xffu));"),
        ("mul_div", "a = a * 3u / (b | 1u); b = b * 5u / (c | 1u); c = c * 7u / (d | 1u); d = d * 9u / (a | 1u);", "A = mul_div(A, i_(3), I(B.x | 1u, 0u)); B = mul_div(B, i_(5), I(C.x | 1u, 0u)); C = mul_div(C, i_(7), I(D.x | 1u, 0u)); D = mul_div(D, i_(9), I(A.x | 1u, 0u));"),
        ("div 128/128", "a = a / (b | 1u); b = b / (c | 1u); c = c / (d | 1u); d = d / (a | 1u);", "A = narrow(wdiv(widen(A), widen(I(B.x | 1u, 0u)))); B = narrow(wdiv(widen(B), widen(I(C.x | 1u, 0u)))); C = narrow(wdiv(widen(C), widen(I(D.x | 1u, 0u)))); D = narrow(wdiv(widen(D), widen(I(A.x | 1u, 0u))));"),
    ];
    // The arithmetic only (what follows it reads the diffusion's bindings).
    let common = include_str!("../src/common.wgsl");
    let prelude = fv_gpu::constants() + &common[..common.find("fn gas_mass").expect("the arithmetic ends before gas_mass")];
    let threads = 1u32 << 16;
    let buf = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: threads as u64 * 8, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
    let time = |src: String| -> f64 {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let m = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(src.into()) });
        for msg in pollster::block_on(m.get_compilation_info()).messages { eprintln!("{:?}: {}", msg.location, msg.message) }
        if let Some(e) = pollster::block_on(scope.pop()) { panic!("{e}") }
        let p = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &m, entry_point: Some("main"), compilation_options: Default::default(), cache: None });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &p.get_bind_group_layout(0), entries: &[wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() }] });
        let mut best = f64::MAX;
        for _ in 0..5 {
            let t0 = Instant::now();
            let mut e = device.create_command_encoder(&Default::default());
            { let mut pass = e.begin_compute_pass(&Default::default()); pass.set_pipeline(&p); pass.set_bind_group(0, &bg, &[]); pass.dispatch_workgroups(threads / 64, 1, 1); }
            queue.submit([e.finish()]);
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            best = best.min(t0.elapsed().as_secs_f64());
        }
        best
    };
    let iters = 1024u32;
    println!("{:<14} {:>12} {:>12} {:>8}", "op", "u32 G ops/s", "i64 G ops/s", "ratio");
    for (name, narrow32, wide) in cases {
        let s32 = format!("{prelude}
@group(0) @binding(0) var<storage, read_write> o: array<u32>;
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) id: vec3<u32>) {{
  var a = id.x | 1u; var b = (id.x ^ 0x9e37u) | 1u; var c = id.x + 7u; var d = id.x * 3u + 1u;
  for (var i = 0u; i < {iters}u; i++) {{ {narrow32} }}
  o[id.x] = a ^ b ^ c ^ d; }}");
        let s64 = format!("{prelude}
@group(0) @binding(0) var<storage, read_write> o: array<u32>;
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) id: vec3<u32>) {{
  var A = I(id.x | 1u, 0u); var B = I((id.x ^ 0x9e37u) | 1u, 1u); var C = I(id.x + 7u, 2u); var D = I(id.x * 3u + 1u, 0u);
  for (var i = 0u; i < {iters}u; i++) {{ {wide} }}
  let r = A.x ^ B.x ^ C.x ^ D.x ^ A.y ^ B.y ^ C.y ^ D.y; o[id.x] = r; }}");
        let ops = threads as f64 * iters as f64 * 4.0;
        let (t32, t64) = (time(s32), time(s64));
        println!("{name:<14} {:>12.2} {:>12.2} {:>8.1}", ops / t32 / 1e9, ops / t64 / 1e9, t64 / t32);
    }
    println!("(operations a second over {threads} threads, best of 5 runs; ratio: the emulated one's time over its 32-bit stand-in's)");
}
