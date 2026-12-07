//! `cargo run --release -p host [-- DUMP_DIR]`: runs the shared phase every
//! way on both scenes, checks every face's bits, prints the timings, and
//! (with a directory) writes the buffers and both WGSL files for the browser.
use host::*;
use std::time::Instant;

fn main() {
    let dir = std::env::args().nth(1).map(std::path::PathBuf::from);
    let spv = std::fs::read(spv_path()).expect("kernels.spv: build it with cargo gpu build (see README)");
    let t = Instant::now();
    let generated = spirv_to_wgsl(&spv).expect("SPIR-V to WGSL");
    println!("naga: {} B SPIR-V -> {} B WGSL in {:.1} ms", spv.len(), generated.len(), t.elapsed().as_secs_f64() * 1e3);
    let hand = handwritten_wgsl();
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
