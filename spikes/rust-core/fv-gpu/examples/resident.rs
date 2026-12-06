//! The dead tree's whole ticks on the GPU: diffusion, the flow, carrying,
//! the reaction and radiation in one submit a tick (`GpuTick`; RESIDENT=1:
//! the state kept on the GPU between ticks), hashes against the CPU every
//! tick, and where the time goes. FOUR=1: the four phases in one submit
//! and radiation in its own (`PoolDiffusion::tick` + `GpuRadiation`), as
//! before `GpuTick`; PHASES=1: phase by phase, the state staying on the GPU
//! from one phase to the next.
//!
//!     cargo run --release -p fv-gpu --example resident
//! (no GPU: VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json; STATS=1: tracing statistics)
use fv_core::rad::Sky;
use fv_core::scene::crib_and_tree;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::units::*;
use fv_gpu::pool::{shuffled, Mode, PoolDiffusion};
use std::sync::{Arc, Mutex};
use std::time::Instant;

fn scene() -> Sim {
    let (w, torch) = crib_and_tree(4, 48, 48, true);
    let mut sim = Sim::new(w, Sky::afternoon());
    for t in 0..200 { for (i, p) in torch.iter().enumerate().filter(|(i, _)| i % 3 == 0) { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: p[0] as u16, y: p[1] as u16, z: p[2] as u16, energy: joules(500) } }) } }
    sim
}

fn main() {
    let env = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let (at, ticks) = (env("AT", 30), env("TICKS", 10));
    let (mut a, mut b) = (scene(), scene());
    for _ in 0..at { a.step(); b.step() }
    let n = b.world.bricks();
    let mut pool = PoolDiffusion::with_mode(&b.world, shuffled(n, 3), Mode::Scratch, true).expect("GPU");
    if std::env::var("FOUR").is_ok() { return one_submit(a, b, pool, ticks) }
    if std::env::var("PHASES").is_err() { return whole(a, b, pool, ticks) }
    pool.carry_once = std::env::var("CARRY_TWICE").is_err();
    // The state comes back once a tick, after the reaction (EAGER=1: after every phase).
    pool.lazy = std::env::var("EAGER").is_err();
    println!("adapter: {} ({:?})", pool.adapter_info.name, pool.adapter_info.device_type);
    let g = Arc::new(Mutex::new(pool));
    let (g1, g2, g3, g4) = (g.clone(), g.clone(), g.clone(), g.clone());
    let log: Arc<Mutex<Vec<(String, f64, Vec<f64>, fv_gpu::Timings)>>> = Arc::new(Mutex::new(Vec::new()));
    let (l1, l2, l3, l4) = (log.clone(), log.clone(), log.clone(), log.clone());
    b.flow_hook = Some(Box::new(move |w, flow| { let mut p = g4.lock().unwrap(); let t0 = Instant::now(); p.flow_step(w, flow); l4.lock().unwrap().push(("flow".into(), t0.elapsed().as_secs_f64() * 1e3, p.kernel_ms.clone(), p.last)) }));
    b.diffuse_hook = Some(Box::new(move |w, flow| { let mut p = g1.lock().unwrap(); let t0 = Instant::now(); p.diffuse(w, flow); l1.lock().unwrap().push(("diffuse".into(), t0.elapsed().as_secs_f64() * 1e3, p.kernel_ms.clone(), p.last)) }));
    b.advect_hook = Some(Box::new(move |w, flow, steps| { let mut p = g2.lock().unwrap(); let t0 = Instant::now(); p.advect(w, flow, steps); l2.lock().unwrap().push(("advect".into(), t0.elapsed().as_secs_f64() * 1e3, p.kernel_ms.clone(), p.last)) }));
    b.react_hook = Some(Box::new(move |w, flow| { let mut p = g3.lock().unwrap(); let t0 = Instant::now(); p.react(w, flow); l3.lock().unwrap().push(("react".into(), t0.elapsed().as_secs_f64() * 1e3, p.kernel_ms.clone(), p.last)) }));
    let mut same = 0;
    let (mut gpu_tick, mut cpu_tick) = (Vec::new(), Vec::new());
    let (mut cpu_adv, mut cpu_react, mut cpu_flow) = (f64::MAX, f64::MAX, f64::MAX);
    for _ in 0..ticks {
        // The CPU's carrying alone, timed on a copy of the state it starts from.
        let t0 = Instant::now();
        a.step();
        cpu_tick.push(t0.elapsed().as_secs_f64() * 1e3);
        let t0 = Instant::now();
        b.step();
        gpu_tick.push(t0.elapsed().as_secs_f64() * 1e3);
        if a.hash() == b.hash() && a.flow == b.flow { same += 1 }
    }
    for _ in 0..5 {
        let mut w = a.world.clone();
        let t0 = Instant::now();
        fv_core::transport::advect(&mut w, &a.flow, a.advect_steps);
        cpu_adv = cpu_adv.min(t0.elapsed().as_secs_f64() * 1e3);
        let mut w = a.world.clone();
        let t0 = Instant::now();
        fv_core::chem::react_in(&mut w, &a.flow);
        cpu_react = cpu_react.min(t0.elapsed().as_secs_f64() * 1e3);
        let mut f = a.flow.clone();
        let t0 = Instant::now();
        f.step(&a.world);
        cpu_flow = cpu_flow.min(t0.elapsed().as_secs_f64() * 1e3);
    }
    println!("{ticks} ticks from tick {at}: {same} hashes and flows equal; gaps {} {}", b.energy_gap(), b.mass_gap());
    let log = log.lock().unwrap();
    for name in ["diffuse", "flow", "advect", "react"] {
        let rows: Vec<_> = log.iter().filter(|r| r.0 == name).collect();
        let best = |f: &dyn Fn(&(String, f64, Vec<f64>, fv_gpu::Timings)) -> f64| rows.iter().map(|r| f(r)).fold(f64::MAX, f64::min);
        let kernels = rows.iter().map(|r| r.2.clone()).min_by(|x, y| x.iter().sum::<f64>().partial_cmp(&y.iter().sum::<f64>()).unwrap()).unwrap();
        println!("{name:8} best (ms): total {:.1} | kernels {:.1} ({}) | upload {:.1} | readback {:.1} | CPU packing {:.1} + unpacking {:.1}",
            best(&|r| r.1), kernels.iter().sum::<f64>(), kernels.iter().map(|x| format!("{x:.1}")).collect::<Vec<_>>().join(" + "),
            best(&|r| r.3.upload), best(&|r| r.3.readback), best(&|r| r.3.prepare), best(&|r| r.3.unpack));
    }
    // The one number: the four phases per tick on the GPU (every call's whole
    // time, transfers included) against the same four on the CPU.
    let phase_ms = |name: &str| { let v: Vec<f64> = log.iter().filter(|r| r.0 == name).map(|r| r.1).collect(); v.iter().copied().fold(f64::MAX, f64::min) };
    let gpu4 = phase_ms("diffuse") + phase_ms("flow") + phase_ms("advect") + phase_ms("react");
    let mut cpu_diff = f64::MAX;
    for _ in 0..5 { let mut w = a.world.clone(); let t0 = Instant::now(); fv_core::transport::diffuse(&mut w, &a.flow); cpu_diff = cpu_diff.min(t0.elapsed().as_secs_f64() * 1e3) }
    let cpu4 = cpu_diff + cpu_flow + cpu_adv + cpu_react;
    let best = |v: &[f64]| v.iter().copied().fold(f64::MAX, f64::min);
    println!("TICK: the four phases {gpu4:.1} ms on the GPU against {cpu4:.1} ms on the CPU ({:.1}x); whole tick {:.1} ms against {:.1} ms (best of {ticks}); exact: {}",
        cpu4 / gpu4, best(&gpu_tick), best(&cpu_tick), same == ticks);
    println!("CPU, 4 threads (copying the world included): flow {cpu_flow:.1} ms, advect {cpu_adv:.1} ms, react {cpu_react:.1} ms");
}

/// The four phases in one submit a tick (`PoolDiffusion::tick`), then
/// radiation (`GpuRadiation`, on the same device), against the CPU: one line
/// for the whole tick. (Structure and falling bodies stay on the CPU.)
fn one_submit(mut a: Sim, mut b: Sim, pool: PoolDiffusion, ticks: u64) {
    println!("adapter: {} ({:?})", pool.adapter_info.name, pool.adapter_info.device_type);
    let mut rad = pool.radiation(&b.world);
    let rlog: Arc<Mutex<Vec<f64>>> = Arc::new(Mutex::new(Vec::new()));
    let r1 = rlog.clone();
    b.radiate_hook = Some(Box::new(move |w, sky, light| { let t0 = Instant::now(); rad.radiate(w, sky, light); r1.lock().unwrap().push(t0.elapsed().as_secs_f64() * 1e3) }));
    let g = Arc::new(Mutex::new(pool));
    let g1 = g.clone();
    let log: Arc<Mutex<Vec<(f64, bool, u32, fv_gpu::Timings)>>> = Arc::new(Mutex::new(Vec::new()));
    let l1 = log.clone();
    b.tick_hook = Some(Box::new(move |w, flow, max| {
        let mut p = g1.lock().unwrap();
        let t0 = Instant::now();
        let held = p.tick(w, flow, max);
        l1.lock().unwrap().push((t0.elapsed().as_secs_f64() * 1e3, held, p.last_steps, p.last));
    }));
    let (mut same, mut gpu_tick, mut cpu_tick) = (0, Vec::new(), Vec::new());
    let mut cpu4 = Vec::new();
    let mut flow_gpu = Vec::new();
    // The CPU's radiation, timed where it runs (the same call Sim makes).
    let clog: Arc<Mutex<Vec<f64>>> = Arc::new(Mutex::new(Vec::new()));
    let (c1, mode) = (clog.clone(), a.radiation);
    a.radiate_hook = Some(Box::new(move |w, sky, light| { let t0 = Instant::now(); fv_core::rad::radiate_by(mode, w, sky, light); c1.lock().unwrap().push(t0.elapsed().as_secs_f64() * 1e3) }));
    for _ in 0..ticks {
        // The CPU's four phases alone, on a copy of the state it starts from.
        let (mut w, mut f) = (a.world.clone(), a.flow.clone());
        let t0 = Instant::now();
        fv_core::transport::diffuse(&mut w, &f);
        f.step(&w);
        let steps = fv_core::transport::advect_steps(&w, &f, a.advect_steps);
        fv_core::transport::advect(&mut w, &f, steps);
        fv_core::chem::react_in(&mut w, &f);
        cpu4.push(t0.elapsed().as_secs_f64() * 1e3);
        let t0 = Instant::now();
        a.step();
        cpu_tick.push(t0.elapsed().as_secs_f64() * 1e3);
        let t0 = Instant::now();
        b.step();
        gpu_tick.push(t0.elapsed().as_secs_f64() * 1e3);
        if a.hash() == b.hash() && a.flow == b.flow { same += 1 }
        // The flow's kernels alone, in their own submit, from the state just
        // reached (a copy of the flow; the next tick uploads afresh), for its
        // share of the GPU tick (decision 10.7: wind A, B or C).
        let mut f = b.flow.clone();
        let mut p = g.lock().unwrap();
        p.flow_step(&b.world, &mut f);
        flow_gpu.push(p.last.compute);
    }
    let log = log.lock().unwrap();
    let best = |v: &[f64]| v.iter().copied().fold(f64::MAX, f64::min);
    let gpu4: Vec<f64> = log.iter().map(|r| r.0).collect();
    let held = log.iter().filter(|r| r.1).count();
    let gpu_rad = rlog.lock().unwrap().clone();
    let cpu_rad = clog.lock().unwrap().clone();
    let tl = log.iter().min_by(|x, y| x.0.partial_cmp(&y.0).unwrap()).unwrap().3;
    println!("{ticks} ticks: {same} hashes and flows equal; {held} in one submit; gaps {} {}; most carrying sub-steps {}", b.energy_gap(), b.mass_gap(), log.iter().map(|r| r.2).max().unwrap_or(0));
    println!("GPU tick breakdown (best): upload/pack {:.1} ms | submit + kernels + read-back {:.1} ms | unpack {:.1} ms", tl.prepare + tl.upload, tl.compute, tl.unpack);
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
    let tick_gpu: Vec<f64> = log.iter().map(|r| r.0).collect();
    println!("flow (wind): its kernels in their own submit {:.1} ms, {:.0} % of the four phases' one-submit tick ({:.1} ms; best of {ticks})",
        best(&flow_gpu), 100.0 * best(&flow_gpu) / best(&tick_gpu), best(&tick_gpu));
    println!("radiation (mean over the ticks): GPU {:.1} ms, CPU {:.1} ms", mean(&gpu_rad), mean(&cpu_rad));
    println!("TICK: the four phases {:.1} ms on the GPU (one submit; flow {:.0} %) against {:.1} ms on the CPU ({:.1}x); whole tick, radiation on the GPU too, {:.1} ms against {:.1} ms (mean of {ticks}; {:.1}x); exact: {}",
        best(&gpu4), 100.0 * best(&flow_gpu) / best(&gpu4), best(&cpu4), best(&cpu4) / best(&gpu4), mean(&gpu_tick), mean(&cpu_tick), mean(&cpu_tick) / mean(&gpu_tick), same == ticks as usize && held == ticks as usize);
}

/// The whole tick's physics in one submit (`GpuTick`), against the CPU:
/// one line for the whole tick. (Structure and falling bodies stay on the
/// CPU.) With RESIDENT=1 the state stays on the GPU between ticks; the
/// check against the CPU (a full read-back, `Sim::sync`) is outside the
/// timed tick.
fn whole(mut a: Sim, mut b: Sim, pool: PoolDiffusion, ticks: u64) {
    println!("adapter: {} ({:?})", pool.adapter_info.name, pool.adapter_info.device_type);
    let resident = std::env::var("RESIDENT").is_ok();
    let mut g = fv_gpu::whole::GpuTick::new(&b.world, pool);
    g.resident = resident;
    g.profile = std::env::var("PROFILE").is_ok();
    let g = g.install(&mut b);
    // STATS=1: each tick's tracing statistics (beams, packets, the longest
    // thread), worked out in the CPU's reference tick (so its time includes them).
    if std::env::var("STATS").is_ok() {
        a.radiate_hook = Some(Box::new(|w, sky, light| { println!("  tick {}: {}", w.tick, fv_gpu::rad::walk_stats(w, sky, light)); fv_core::rad::radiate(w, sky, light) }));
    }
    let (mut same, mut gpu_tick, mut cpu_tick, mut rows) = (0, Vec::new(), Vec::new(), Vec::new());
    // When the GPU last finished work (the read-backs of the last `sync`):
    // with PROFILE, each tick's line says how long it then sat idle (the
    // CPU's reference tick and the checks run in between). A GPU that
    // lowers its clock when idle runs the next submit (the four phases)
    // slower after a long gap, which is not the kernels' own cost.
    let mut gpu_done = Instant::now();
    // WARMUP ticks (default 1) run first, checked but left out of the
    // timings: the first GPU tick carries pipeline and buffer warm-up (on
    // the M4 it was always "steady part 2", which made that part look slow).
    let warm = std::env::var("WARMUP").ok().and_then(|v| v.parse().ok()).unwrap_or(1u64);
    if warm > 0 { println!("{warm} warm-up tick(s) first, not timed") }
    for i in 0..warm + ticks {
        let part = a.world.tick % fv_core::rad::STEADY_EVERY;
        let t0 = Instant::now();
        a.step();
        let cpu_ms = t0.elapsed().as_secs_f64() * 1e3;
        let t0 = Instant::now();
        let idle = (t0 - gpu_done).as_secs_f64() * 1e3;
        b.step();
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        let timed = i >= warm;
        if timed { cpu_tick.push(cpu_ms); gpu_tick.push(ms) }
        { let mut p = g.lock().unwrap(); let mut t = p.last; t.readback = p.sync_ms; p.sync_ms = 0.0; if timed { rows.push((part, ms, t, p.last_words, p.stage_ms)) }
          if p.profile { println!("  tick {}{} (steady part {part}): four phases {:.1} ms, radiation {:.1} ms, read-back {:.1} ms; GPU idle {idle:.1} ms before; packets {:?} in slots {:?}, beam scatters {} in {}", b.world.tick - 1, if timed { "" } else { " [warm-up]" }, p.stage_ms[0], p.stage_ms[1], p.stage_ms[2], p.rad.counts, p.rad.capacity, p.rad.scatters, p.rad.scatter_capacity) } }
        b.sync();
        gpu_done = Instant::now();
        g.lock().unwrap().sync_ms = 0.0;
        if a.hash() == b.hash() && a.flow == b.flow && a.light.incident == b.light.incident && a.light.glow == b.light.glow { same += 1 }
    }
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
    let reruns = g.lock().unwrap().reruns;
    println!("{ticks} timed ticks after {warm} warm-up ({}): {same} of {} hashes, flows and light equal; reruns {reruns:?}; gaps {} {}", if resident { "state resident on the GPU" } else { "state up and back each tick" }, warm + ticks, b.energy_gap(), b.mass_gap());
    // By the part of the steady sources each tick traced. The columns: the
    // CPU packing uploads and recording commands; writing uploads; the
    // GPU's work waited for (with PROFILE, each stage's submit waited for in
    // turn) and the read-back; unpacking; bringing the CPU's copy up to date.
    for part in 0..fv_core::rad::STEADY_EVERY {
        let rs: Vec<_> = rows.iter().filter(|r| r.0 == part).collect();
        if rs.is_empty() { continue }
        let m = |f: &dyn Fn(&fv_gpu::Timings) -> f64| rs.iter().map(|r| f(&r.2)).sum::<f64>() / rs.len() as f64;
        let stages = if g.lock().unwrap().profile { let s = |k: usize| rs.iter().map(|r| r.4[k]).sum::<f64>() / rs.len() as f64; format!(" (four phases {:.1}, radiation {:.1}, read-back {:.1})", s(0), s(1), s(2)) } else { String::new() };
        println!("  steady part {part} traced ({} ticks): GPU tick {:.1} ms (mean) | CPU prep {:.1}, upload {:.1}, GPU wait + read-back {:.1}{stages}, unpack {:.1}, sync for the CPU {:.1} | {:.1} MB read back",
            rs.len(), rs.iter().map(|r| r.1).sum::<f64>() / rs.len() as f64,
            m(&|t| t.prepare), m(&|t| t.upload), m(&|t| t.compute), m(&|t| t.unpack), m(&|t| t.readback), rs.iter().map(|r| r.3 as f64 * 4e-6).sum::<f64>() / rs.len() as f64);
    }
    println!("TICK: whole tick, the five phases in one submit on the GPU, {:.1} ms against {:.1} ms on the CPU (mean of {ticks}; {:.1}x); exact: {}",
        mean(&gpu_tick), mean(&cpu_tick), mean(&cpu_tick) / mean(&gpu_tick), same == warm + ticks && reruns[0] == 0);
}
