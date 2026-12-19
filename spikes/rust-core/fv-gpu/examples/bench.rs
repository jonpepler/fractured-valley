//! One command for a machine with a real GPU: how fast a fire runs on its
//! CPU (1 thread, 4 threads, every thread) and on its GPU, and whether every
//! way gives the same world, tick by tick. Prints a block to paste back.
//!
//!     cargo run --release -p fv-gpu --features phase-timing --example bench
//!
//! Two scenes:
//! - **box**: the dead tree (`scene::crib_and_tree`: a dry log crib lit by a
//!   held flame under a drought-killed tree), a whole box of 10 cm cells,
//!   48³ and 96×96×48. The GPU runs its whole tick (`GpuTick`, the state
//!   kept on the GPU); structure and falling bodies stay on the CPU.
//! - **valley**: the generated 50 m valley with the crib by its lone tree
//!   (`fv_wasm::bench`, as the browser's speed page times it). It runs on
//!   two levels, which stay on the CPU (there is no GPU path for them yet),
//!   so CPU only.
//!
//! - **valley sweep**: the same valley from one saved moment, the same
//!   ticks timed at each thread count in `SWEEP` (one fixed window, so
//!   the counts compare), every tick's hash checked against the first.
//! Env: SIZES=48,96; BOX_WARM=30; BOX_TICKS=20; VALLEY_WARM=300;
//! VALLEY_TICKS=10; VALLEY=0 to skip it; GPU=0 to skip the GPU;
//! SWEEP=1,4,10,14 (thread counts; those over this machine's are left out,
//! and all of its threads added); SWEEP_TICKS=20; SWEEP=0 to skip it.
use fv_core::rad::Sky;
use fv_core::scene::crib_and_tree;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::units::*;
use fv_core::world::THREADS;
use fv_gpu::pool::{shuffled, Mode, PoolDiffusion};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

const PHASES: [&str; 7] = ["diffuse", "flow", "advect", "react", "radiate", "structure+bodies", "other"];

fn env(k: &str, d: u64) -> u64 { std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d) }

/// The box scene, the flame held on every third kindling cell for 200 ticks.
fn box_scene(n: usize) -> Sim {
    let (w, torch) = crib_and_tree(4, n, 48, true);
    let mut sim = Sim::new(w, Sky::afternoon());
    for t in 0..200 { for (i, p) in torch.iter().enumerate().filter(|(i, _)| i % 3 == 0) { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: p[0] as u16, y: p[1] as u16, z: p[2] as u16, energy: joules(500) } }) } }
    sim
}

/// A way to run the CPU: 1 thread (the serial code), or a pool of `n`.
struct Cpu { name: String, pool: Option<rayon::ThreadPool> }

fn cpus() -> Vec<Cpu> {
    let all = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut v = vec![Cpu { name: "CPU 1 thread".into(), pool: None }];
    for n in [4, all] {
        if n > 1 && !v.iter().any(|c| c.pool.as_ref().is_some_and(|p| p.current_num_threads() == n)) {
            v.push(Cpu { name: format!("CPU {n} threads"), pool: Some(rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap()) });
        }
    }
    v
}

impl Cpu {
    fn run<R: Send>(&self, f: impl FnOnce() -> R + Send) -> R {
        match &self.pool {
            None => { THREADS.store(1, Relaxed); let r = f(); THREADS.store(0, Relaxed); r }
            Some(p) => { THREADS.store(0, Relaxed); p.install(f) }
        }
    }
}

/// ms per tick by phase over the ticks since `before` (zeros without `phase-timing`).
#[cfg(feature = "phase-timing")]
fn phases(sim: &Sim, before: [u128; 7], ticks: u64) -> [f64; 7] { std::array::from_fn(|k| (sim.clock.ns[k] - before[k]) as f64 / 1e6 / ticks as f64) }
#[cfg(feature = "phase-timing")]
fn clock(sim: &Sim) -> [u128; 7] { sim.clock.ns }
#[cfg(not(feature = "phase-timing"))]
fn phases(_: &Sim, _: [u128; 7], _: u64) -> [f64; 7] { [0.0; 7] }
#[cfg(not(feature = "phase-timing"))]
fn clock(_: &Sim) -> [u128; 7] { [0; 7] }

/// Let a sim go without its `phase-timing` summary on stderr (this
/// prints its own).
fn quiet(sim: Sim) { std::mem::forget(sim) }

fn row(name: &str, ms: f64, p: &[f64; 7], note: &str) -> String {
    let parts: Vec<String> = p.iter().map(|v| format!("{v:8.1}")).collect();
    format!("  {name:<22}{ms:9.1}{} {note}", parts.join(""))
}

fn header() -> String {
    format!("  {:<22}{:>9}{}", "", "ms/tick", PHASES.iter().map(|k| format!("{:>8}", &k[..k.len().min(7)])).collect::<String>())
}

fn main() {
    let all = std::thread::available_parallelism().map_or(1, |n| n.get());
    println!("```");
    println!("fv bench: {} {}, {all} threads available, commit {}", std::env::consts::OS, std::env::consts::ARCH, option_env!("FV_COMMIT").unwrap_or("(local build)"));
    if !cfg!(feature = "phase-timing") { println!("(built without --features phase-timing: no per-phase times)") }
    let cpus = cpus();
    let sizes: Vec<usize> = std::env::var("SIZES").unwrap_or("48,96".into()).split(',').filter_map(|s| s.parse().ok()).collect();
    let (warm, ticks) = (env("BOX_WARM", 30), env("BOX_TICKS", 20));
    for &n in &sizes {
        println!("\nbox {n}×{n}×48 cells (dead tree, crib burning), ticks {warm}..{}:", warm + ticks);
        println!("{}", header());
        let mut reference: Option<Vec<u64>> = None;
        let mut check = |hashes: &Vec<u64>| -> String {
            match &reference {
                None => { reference = Some(hashes.clone()); "(reference)".into() }
                Some(r) => { let same = r.iter().zip(hashes).filter(|(a, b)| a == b).count(); format!("{same}/{} ticks same as CPU 1 thread", r.len()) }
            }
        };
        for c in &cpus {
            let mut sim = box_scene(n);
            cpus.last().unwrap().run(|| for _ in 0..warm { sim.step() });
            let before = clock(&sim);
            let (mut ms, mut hashes) = (0.0, Vec::new());
            for _ in 0..ticks {
                let t0 = Instant::now();
                c.run(|| sim.step());
                ms += t0.elapsed().as_secs_f64() * 1e3;
                hashes.push(sim.hash());
            }
            let note = check(&hashes);
            println!("{}", row(&c.name, ms / ticks as f64, &phases(&sim, before, ticks), &note));
            quiet(sim);
        }
        if env("GPU", 1) == 0 { continue }
        let mut sim = box_scene(n);
        cpus.last().unwrap().run(|| for _ in 0..warm { sim.step() });
        let bricks = sim.world.bricks();
        let pool = match PoolDiffusion::with_mode(&sim.world, shuffled(bricks, 3), Mode::Scratch, true) {
            Ok(p) => p,
            Err(e) => { println!("  GPU: none ({e})"); continue }
        };
        let adapter = format!("{} ({:?}, {:?})", pool.adapter_info.name, pool.adapter_info.device_type, pool.adapter_info.backend);
        let mut g = fv_gpu::whole::GpuTick::new(&sim.world, pool);
        g.resident = true;
        let _g = g.install(&mut sim);
        // One tick first, not timed: pipelines and buffers warm up.
        cpus.last().unwrap().run(|| { sim.step(); sim.sync() });
        let mut sim_ref = box_scene(n);
        cpus.last().unwrap().run(|| for _ in 0..warm + 1 { sim_ref.step() });
        let before = clock(&sim);
        let (mut ms, mut sync_ms, mut same) = (0.0, 0.0, 0);
        for _ in 1..ticks {
            let t0 = Instant::now();
            cpus.last().unwrap().run(|| sim.step());
            ms += t0.elapsed().as_secs_f64() * 1e3;
            let t0 = Instant::now();
            sim.sync();
            sync_ms += t0.elapsed().as_secs_f64() * 1e3;
            cpus.last().unwrap().run(|| sim_ref.step());
            if sim.hash() == sim_ref.hash() && sim.flow == sim_ref.flow && sim.light.incident == sim_ref.light.incident && sim.light.glow == sim_ref.light.glow { same += 1 }
        }
        let k = (ticks - 1).max(1);
        let mut p = phases(&sim, before, k);
        // The GPU's five phases are timed together, in the diffusion slot.
        let gpu5 = p[0];
        p[0] = 0.0;
        println!("{}", row("GPU, state on the GPU", ms / k as f64, &p, &format!("{same}/{k} ticks same as the CPU (world, flow, light)")));
        println!("    the five phases in one submit {gpu5:.1} ms; read the whole state back (not needed each tick; for the check) {:.1} ms", sync_ms / k as f64);
        println!("    adapter: {adapter}");
        quiet(sim);
        quiet(sim_ref);
    }
    if env("VALLEY", 1) != 0 {
        let (warm, ticks) = (env("VALLEY_WARM", 300) as u32, env("VALLEY_TICKS", 10) as u32);
        println!("\nvalley 50 m, crib by the lone tree (two levels; CPU only), ticks {warm}..{}:", warm + ticks * cpus.len() as u32);
        let t0 = Instant::now();
        let mut s = cpus.last().unwrap().run(|| fv_wasm::bench::crib_scene(50, warm)).unwrap_or_else(|_| panic!("valley scene"));
        println!("  ({warm} ticks to get there: {:.0} s on {all} threads)", t0.elapsed().as_secs_f64());
        println!("{}", header());
        let at = fv_wasm::bench::crib_at(50).unwrap();
        let mut k = warm;
        for c in cpus.iter().rev() {
            let (mut ms, before) = (0.0, clock(s.sim()));
            for _ in 0..ticks {
                ms += c.run(|| fv_wasm::bench::tick(&mut s, k, at));
                k += 1;
            }
            println!("{}", row(&c.name, ms / ticks as f64, &phases(s.sim(), before, ticks as u64), &format!("ticks {}..{k}", k - ticks)));
        }
        let st = s.stats();
        let gaps = st.split("\"energy_gap\"").nth(1).map(|r| r.split(",\"first").next().unwrap_or("")).unwrap_or("").to_string();
        println!("  books after: energy_gap{gaps}");
        // The sweep: from this moment, saved, the same ticks at each count.
        if std::env::var("SWEEP").map_or(true, |v| v != "0") {
            let mut counts: Vec<usize> = std::env::var("SWEEP").unwrap_or("1,4,10,14".into()).split(',').filter_map(|v| v.trim().parse().ok()).filter(|&n| n >= 1 && n <= all).collect();
            if !counts.contains(&all) { counts.push(all) }
            let ticks = env("SWEEP_TICKS", 20) as u32;
            let saved = fv_core::checkpoint::export(s.sim());
            println!("\nvalley sweep: the same {ticks} ticks from tick {k}, at each thread count (one window, so the counts compare):");
            println!("{}", header());
            let mut first: Option<Vec<u64>> = None;
            for &n in &counts {
                let c = if n == 1 { Cpu { name: "CPU 1 thread".into(), pool: None } } else { Cpu { name: format!("CPU {n} threads"), pool: Some(rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap()) } };
                let mut sim = fv_core::checkpoint::import(&saved);
                let before = clock(&sim);
                let (mut ms, mut hashes) = (0.0, Vec::new());
                for _ in 0..ticks {
                    let t = Instant::now();
                    c.run(|| sim.step());
                    ms += t.elapsed().as_secs_f64() * 1e3;
                    hashes.push(sim.hash());
                }
                let same = first.as_ref().map_or("first".to_string(), |f| { let k = f.iter().zip(&hashes).filter(|(a, b)| a == b).count(); format!("same as the first: {k}/{ticks}") });
                println!("{}", row(&c.name, ms / ticks as f64, &phases(&sim, before, ticks as u64), &same));
                if first.is_none() { first = Some(hashes) }
                quiet(sim);
            }
        }
        std::mem::forget(s);
    }
    println!("```");
}
