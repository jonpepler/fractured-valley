//! The tick on the GPU (wgpu natively, WebGPU in the browser): the four
//! passes of lib.rs as integer compute shaders (planet.wgsl), bit for bit.
//! The whole state stays on the GPU between ticks; [`Gpu::read`] brings it
//! back for comparison.

use crate::*;

pub fn shader_source(f: &Fixed) -> String { constants(f) + include_str!("int64.wgsl") + include_str!("planet.wgsl") }

pub struct Offsets { pub land: usize, pub next: usize, pub zs: usize, pub fu: usize, pub fv: usize, pub tauv: usize, pub qs: usize, pub insol: usize, pub words: usize }

pub fn offsets(n: usize) -> Offsets {
    let nn = n * n;
    let land = 0;
    let next = land + nn;
    let zs = next + nn;
    let fu = zs + 2 * nn;
    let fv = fu + 2 * n;
    let tauv = fv + 2 * n;
    let qs = tauv + 4 * n;
    let insol = qs + 2 * fixed::QS_LEN;
    let words = insol + 2 * 365 * n;
    Offsets { land, next, zs, fu, fv, tauv, qs, insol, words }
}

fn constants(f: &Fixed) -> String {
    let n = f.n;
    let o = offsets(n);
    let dt = f.dt;
    let i32c = |v: i64| -> i32 { i32::try_from(v).expect("constant fits in i32") };
    let big = |name: &str, v: i64| format!("const {name} = I({}u, {}u);\n", v as u64 as u32, (v as u64 >> 32) as u32);
    let mut s = format!("const N: u32 = {n}u;\nconst NN: u32 = {}u;\n", n * n);
    for (k, v) in [("OFF_LAND", o.land), ("OFF_NEXT", o.next), ("OFF_ZS", o.zs), ("OFF_FU", o.fu), ("OFF_FV", o.fv), ("OFF_TAUV", o.tauv), ("OFF_QS", o.qs), ("OFF_INSOL", o.insol)] {
        s += &format!("const {k}: u32 = {v}u;\n");
    }
    for (k, v) in [("G_MM", G_MM), ("CP", CP), ("C_SEA", C_SEA), ("C_LAND", C_LAND), ("GZ1", GZ1), ("GZ2", GZ2), ("DT", dt),
        ("DX_MM", f.dx_mm), ("VISC", f.visc), ("TAU_SEA", TAU_SEA), ("TAU_LAND", TAU_LAND), ("TAU_UP", TAU_UP), ("LAT", LAT), ("OCEAN_K", f.ocean_k),
        ("EPS1", EPS1), ("EPS2", EPS2), ("Q0", Q0), ("EPS_A1", EPS_A1), ("EPS_A2", EPS_A2), ("KSH", KSH), ("SOIL_CAP", SOIL_CAP), ("D_SCALE", D_SCALE), ("TAU_C", TAU_C), ("CLOUD_MAX", f.cloud_max), ("CLOUD_SIGMA", CLOUD_SIGMA),
        ("KDIV", KDIV), ("T_FREEZE", T_FREEZE), ("C_ICE", C_ICE), ("U_GUST", U_GUST), ("SHEAR_PM", SHEAR_PM), ("EVAP_GUST", f.evap_gust), ("ALB_LAND", ALB_LAND), ("ALB_SNOW", ALB_SNOW), ("ALB_ICE", ALB_ICE), ("ALB_SEA", ALB_SEA),
        ("QS_T0_DK", fixed::QS_T0_DK), ("QS_LEN", fixed::QS_LEN as i64)] {
        s += &format!("const {k}: i32 = {};\n", i32c(v));
    }
    s += &big("K_GDT", G_MM * dt * 1_000_000);
    s += &big("K_LN43", f.k_ln43);
    s += &big("K_LN2", f.k_ln2);
    s += &big("K_DXUM", f.dx_um);
    s += &big("K_KE", 19_620_000_000);
    s += &big("K_1E6", 1_000_000);
    s += &big("HS_FREEZE", HS_FREEZE);
    s += &big("L_ICE", L_ICE);
    s += &big("K_1E14", 100_000_000_000_000);
    s
}

fn push64(v: &mut Vec<u32>, x: i64) { v.push(x as u32); v.push((x as u64 >> 32) as u32) }

pub fn pack_fixed(f: &Fixed) -> Vec<u32> {
    let mut v = Vec::with_capacity(offsets(f.n).words);
    v.extend(f.land.iter().map(|&l| l as u32));
    v.extend(f.next.iter().copied());
    for &x in &f.zs { push64(&mut v, x) }
    for &x in &f.fu { push64(&mut v, x) }
    for &x in &f.fv { push64(&mut v, x) }
    for &x in &f.tau_v { push64(&mut v, x) }
    for &x in &f.qs { push64(&mut v, x) }
    for &x in &f.insol { push64(&mut v, x) }
    assert_eq!(v.len(), offsets(f.n).words);
    v
}

fn pack(fields: &[&Vec<i64>]) -> Vec<u32> {
    let mut v = Vec::new();
    for f in fields { for &x in f.iter() { push64(&mut v, x) } }
    v
}
fn unpack(words: &[u32], field: usize, nn: usize) -> Vec<i64> {
    (0..nn).map(|c| { let k = (field * nn + c) * 2; (words[k] as u64 | (words[k + 1] as u64) << 32) as i64 }).collect()
}

pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pub adapter: String,
    pipelines: [wgpu::ComputePipeline; 4],
    /// [parity][pass]: parity 0 reads A and writes B.
    groups: [[wgpu::BindGroup; 4]; 2],
    params: wgpu::Buffer,
    cs: [wgpu::Buffer; 2],
    fs: [wgpu::Buffer; 2],
    out: wgpu::Buffer,
    read: wgpu::Buffer,
    n: usize,
    tpd: i64,
    pub tick: i64,
}

impl Gpu {
    pub fn new(p: &Planet) -> Result<Gpu, String> {
        let n = p.f.n;
        let nn = n * n;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance, force_fallback_adapter: false, compatible_surface: None, ..Default::default()
        })).map_err(|e| format!("no GPU adapter: {e}"))?;
        let info = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { label: Some("planet"), ..Default::default() }))
            .map_err(|e| format!("no GPU device: {e}"))?;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("planet"), source: wgpu::ShaderSource::Wgsl(shader_source(&p.f).into()) });
        use wgpu::BufferUsages as U;
        let buf = |label: &str, words: usize, usage: wgpu::BufferUsages| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: (words * 4) as u64, usage, mapped_at_creation: false });
        let params = buf("params", 4, U::UNIFORM | U::COPY_DST);
        let fxb = buf("fixed", offsets(n).words, U::STORAGE | U::COPY_DST);
        let cs = [buf("cells A", 9 * nn * 2, U::STORAGE | U::COPY_DST | U::COPY_SRC), buf("cells B", 9 * nn * 2, U::STORAGE | U::COPY_DST | U::COPY_SRC)];
        let fs = [buf("faces A", 4 * nn * 2, U::STORAGE | U::COPY_DST | U::COPY_SRC), buf("faces B", 4 * nn * 2, U::STORAGE | U::COPY_DST | U::COPY_SRC)];
        let dg = buf("diag", 3 * nn * 2, U::STORAGE);
        let out = buf("out", 4 * nn * 2, U::STORAGE | U::COPY_SRC);
        let read = buf("read", (9 + 4 + 4) * nn * 2, U::MAP_READ | U::COPY_DST);
        queue.write_buffer(&fxb, 0, bytemuck::cast_slice(&pack_fixed(&p.f)));

        let names = ["diag", "upass", "vpass", "cell"];
        let uses: [&[u32]; 4] = [&[1, 2, 4], &[1, 2, 3, 4, 5], &[1, 2, 3, 4, 5], &[0, 1, 2, 3, 4, 5, 6, 7]];
        let pipelines = names.map(|e| device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(e), layout: None, module: &module, entry_point: Some(e), compilation_options: Default::default(), cache: None,
        }));
        let groups = std::array::from_fn(|par| std::array::from_fn(|k| {
            let res = |b: u32| -> &wgpu::Buffer {
                match b { 0 => &params, 1 => &fxb, 2 => &cs[par], 3 => &fs[par], 4 => &dg, 5 => &fs[1 - par], 6 => &cs[1 - par], _ => &out }
            };
            let entries: Vec<wgpu::BindGroupEntry> = uses[k].iter().map(|&b| wgpu::BindGroupEntry { binding: b, resource: res(b).as_entire_binding() }).collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(names[k]), layout: &pipelines[k].get_bind_group_layout(0), entries: &entries })
        }));
        let mut g = Gpu { device, queue, adapter: format!("{} ({:?})", info.name, info.backend), pipelines, groups, params, cs, fs, out, read, n, tpd: p.f.tpd, tick: 0 };
        g.upload(&p.s);
        Ok(g)
    }

    /// Replace the GPU's state with `s`.
    pub fn upload(&mut self, s: &State) {
        // the buffers tick `s.tick` reads (run() picks them by tick parity)
        let par = (s.tick % 2) as usize;
        self.queue.write_buffer(&self.cs[par], 0, bytemuck::cast_slice(&pack(&[&s.m1, &s.m2, &s.h1, &s.h2, &s.q, &s.hs, &s.soil, &s.sea, &s.river])));
        self.queue.write_buffer(&self.fs[par], 0, bytemuck::cast_slice(&pack(&[&s.u1, &s.v1, &s.u2, &s.v2])));
        self.tick = s.tick;
    }

    /// Run `ticks` ticks, one submission per day-of-year.
    pub fn run(&mut self, ticks: i64) {
        let nn = self.n * self.n;
        let groups = nn.div_ceil(64) as u32;
        let mut left = ticks;
        while left > 0 {
            let day = ((self.tick / self.tpd) % YEAR) as u32;
            let chunk = left.min(self.tpd - self.tick % self.tpd);
            self.queue.write_buffer(&self.params, 0, bytemuck::cast_slice(&[day, 0u32, 0, 0]));
            let mut enc = self.device.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("ticks"), timestamp_writes: None });
                for t in 0..chunk {
                    let par = ((self.tick + t) % 2) as usize;
                    for k in 0..4 {
                        pass.set_pipeline(&self.pipelines[k]);
                        pass.set_bind_group(0, &self.groups[par][k], &[]);
                        pass.dispatch_workgroups(groups, 1, 1);
                    }
                }
            }
            self.queue.submit([enc.finish()]);
            self.device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU poll");
            self.tick += chunk;
            left -= chunk;
        }
    }

    /// The state and the last tick's per-cell results.
    pub fn read(&self) -> (State, Out) {
        let nn = self.n * self.n;
        let par = (self.tick % 2) as usize; // the buffers the next tick would read
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&self.cs[par], 0, &self.read, 0, (9 * nn * 8) as u64);
        enc.copy_buffer_to_buffer(&self.fs[par], 0, &self.read, (9 * nn * 8) as u64, (4 * nn * 8) as u64);
        enc.copy_buffer_to_buffer(&self.out, 0, &self.read, (13 * nn * 8) as u64, (4 * nn * 8) as u64);
        self.queue.submit([enc.finish()]);
        let slice = self.read.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map readback"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU poll");
        let w: Vec<u32> = bytemuck::cast_slice(&slice.get_mapped_range().expect("mapped")).to_vec();
        self.read.unmap();
        let (cw, rest) = w.split_at(9 * nn * 2);
        let (fw, ow) = rest.split_at(4 * nn * 2);
        let f = |k| unpack(cw, k, nn);
        let g = |k| unpack(fw, k, nn);
        let o = |k| unpack(ow, k, nn);
        (State { tick: self.tick, m1: f(0), m2: f(1), h1: f(2), h2: f(3), q: f(4), hs: f(5), soil: f(6), sea: f(7), river: f(8), u1: g(0), v1: g(1), u2: g(2), v2: g(3) },
         Out { sun: o(0), olr: o(1), rain: o(2), ke: o(3) })
    }
}
