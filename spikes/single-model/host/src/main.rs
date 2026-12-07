//! `cargo run --release -p host [-- DUMP_DIR]`: runs the shared phase every
//! way on both scenes, checks every face's bits, prints the timings, and
//! (with a directory) writes the buffers and both WGSL files for the browser.
//!
//! `cargo run --release -p host -- ops [N]`: the per-operation fuzz (ops.spv's
//! `ops_main`): N operand sets (default 2²⁰, fixed seed), every fvm word
//! routine on the GPU, against the CPU's word routines and native i64/i128;
//! mismatches per operation with the first three examples.
//!
//! Env: FV_DUMP_WGSL=<path> writes the generated WGSL (faces_main, or
//! ops_main in ops mode); FV_DIFF prints a per-word diff; FV_CHECKS toggles
//! wgpu's runtime checks (see `Gpu::module`); FV_SPV / FV_OPS_SPV pick the SPIR-V.
use host::*;
use std::time::Instant;

fn main() {
    if std::env::args().nth(1).as_deref() == Some("ops") { return ops_mode() }
    let dir = std::env::args().nth(1).map(std::path::PathBuf::from);
    let spv = std::fs::read(spv_path()).expect("kernels.spv: build it with cargo gpu build (see README)");
    let t = Instant::now();
    let generated = spirv_to_wgsl(&spv).expect("SPIR-V to WGSL");
    println!("naga: {} B SPIR-V -> {} B WGSL in {:.1} ms", spv.len(), generated.len(), t.elapsed().as_secs_f64() * 1e3);
    let hand = handwritten_wgsl();
    if let Some(p) = std::env::var_os("FV_DUMP_WGSL") { std::fs::write(&p, &generated).unwrap(); println!("wrote {}", p.to_string_lossy()) }
    if let Some(dir) = &dir {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("generated.wgsl"), &generated).unwrap();
        std::fs::write(dir.join("handwritten.wgsl"), &hand).unwrap();
    }
    let gpu = gpu();
    println!("arithmetic on the CPU: {}", if fvm::SOFT { "u32 words (soft)" } else { "native i64/i128" });
    for (d, world) in [scene_and_world("campfire"), scene_and_world("valley")] {
        let reps = 20;
        let t = Instant::now();
        for _ in 0..reps { std::hint::black_box(run_fv_core(&world, &d)); }
        let core_ms = t.elapsed().as_secs_f64() * 1e3 / reps as f64;
        let t = Instant::now();
        let mut cpu = vec![];
        for _ in 0..reps { cpu = std::hint::black_box(run_cpu(&d)); }
        let cpu_ms = t.elapsed().as_secs_f64() * 1e3 / reps as f64;
        println!("\n{}: {} faces", d.name, d.faces);
        println!("  fv-core diffuse_face (CPU, 1 thread, incl. sides): {core_ms:.2} ms");
        println!("  shared phase on the CPU (1 thread):  {cpu_ms:.2} ms, faces differing {}", differing(&d, &cpu));
        if let Ok(g) = &gpu {
            for (name, src) in [("rust-gpu -> naga WGSL", &generated), ("fv-gpu hand-written WGSL", &hand)] {
                let r = g.run(src, &d, reps);
                println!("  {name} on {}: compile {:.0} ms, best {:.2} ms, median {:.2} ms, faces differing {}", g.name, r.compile_ms, r.best_ms, r.median_ms, differing(&d, &r.out));
                if std::env::var_os("FV_DIFF").is_some() && differing(&d, &r.out) > 0 { println!("{}", diff_report(&d, &r.out)) }
            }
        }
        if let Some(dir) = &dir { dump(&d, dir) }
    }
    if let Err(e) = gpu { println!("\nno GPU: {e}") }
}

fn scene_and_world(name: &str) -> (Data, fv_core::world::World) {
    use fv_core::{rad::Sky, scene::*, sim::*, units::*};
    let sim = if name == "campfire" {
        let f = campfire(24, 16);
        let mut sim = Sim::new(f.world, Sky::afternoon());
        for t in 0..30 { for (i, &(x, y, z)) in f.torch.iter().enumerate() { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(2_000) } }) } }
        for _ in 0..60 { sim.step() }
        sim
    } else {
        let v = valley(7, 32, 32, 60);
        let mut sim = Sim::new(v.world, Sky::afternoon());
        for _ in 0..10 { sim.step() }
        sim
    };
    (collect(name, &sim.world), sim.world)
}

fn ops_mode() {
    use fvm::soft::probe::{IN_WORDS, OUT_WORDS};
    let n: usize = std::env::args().nth(2).map(|v| v.parse().expect("ops N")).unwrap_or(1 << 20);
    let spv = std::fs::read(ops_spv_path()).expect("ops.spv: build it with cargo gpu build (see README)");
    let wgsl = spirv_to_wgsl(&spv).expect("SPIR-V to WGSL");
    println!("ops: {} B SPIR-V -> {} B WGSL, {n} operand sets", spv.len(), wgsl.len());
    if let Some(p) = std::env::var_os("FV_DUMP_WGSL") { std::fs::write(&p, &wgsl).unwrap(); println!("wrote {}", p.to_string_lossy()) }
    let inp = ops::operands(n, 0x9E37_79B9_7F4A_7C15);
    let t = Instant::now();
    let soft = ops::soft(&inp, n);
    println!("CPU word routines: {:.0} ms", t.elapsed().as_secs_f64() * 1e3);
    println!("{}", ops::soft_vs_native(&inp, &soft, n).report("CPU words vs native"));
    match gpu() {
        Err(e) => println!("no GPU: {e}"),
        Ok(g) => {
            let module = g.module(&wgsl);
            let mut tally = ops::Tally::new();
            let batch = 1 << 16;
            let t = Instant::now();
            for start in (0..n).step_by(batch) {
                let sets = batch.min(n - start);
                let chunk = &inp[start * IN_WORDS..(start + sets) * IN_WORDS];
                let out = g.dispatch(&module, "ops_main", &[&[sets as u32, 0, 0, 0], chunk], sets, sets * OUT_WORDS);
                ops::compare(&mut tally, chunk, &out, &soft[start * OUT_WORDS..(start + sets) * OUT_WORDS], sets);
            }
            println!("GPU {}: {:.0} ms", g.name, t.elapsed().as_secs_f64() * 1e3);
            println!("{}", tally.report(&format!("GPU ({}) vs CPU words", g.name)));
        }
    }
}
