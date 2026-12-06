//! The radiation phase on the GPU against fv-core's, for ticks of the dead
//! tree (the scene `examples/resident` runs): the same world and light each
//! tick, and where the time goes, by the part of the steady sources each
//! tick traces (`rad::steady_part`; every part on a tick with no cache yet).
//!
//!     cargo run --release -p fv-gpu --example radiate
//! (no GPU: VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json; AT, TICKS;
//! STATS=1: each tick's beam and packet walks; ALL=1: every part traced every tick)
use fv_core::rad::{self, Light, Sky, STEADY_PARTS};
use fv_core::scene::crib_and_tree;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::units::*;
use fv_gpu::rad::GpuRadiation;
use std::sync::{Arc, Mutex};
use std::time::Instant;

fn scene() -> Sim {
    let (w, torch) = crib_and_tree(4, 48, 48, true);
    let mut sim = Sim::new(w, Sky::afternoon());
    for t in 0..200 { for (i, p) in torch.iter().enumerate().filter(|(i, _)| i % 3 == 0) { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: p[0] as u16, y: p[1] as u16, z: p[2] as u16, energy: joules(500) } }) } }
    sim
}

#[derive(Default, Clone)]
struct Row { mask: u8, cpu: f64, gpu: f64, t: fv_gpu::Timings, kernels: Vec<(&'static str, f64)>, packets: [usize; 3], scatters: usize, same: bool }

fn main() {
    let env = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let (at, ticks) = (env("AT", 30), env("TICKS", 12));
    let mut sim = scene();
    for _ in 0..at { sim.step() }
    let g = GpuRadiation::new(&sim.world).expect("GPU");
    println!("{} cells", sim.world.cells.len());
    let g = Arc::new(Mutex::new(g));
    let rows: Arc<Mutex<Vec<Row>>> = Arc::new(Mutex::new(Vec::new()));
    let (g1, r1) = (g.clone(), rows.clone());
    sim.radiate_hook = Some(Box::new(move |w, sky, light| {
        let mut gr = g1.lock().unwrap();
        // ALL=1: no steady cache, so every tick traces every part.
        if std::env::var("ALL").is_ok() { light.steady = None }
        if std::env::var("STATS").is_ok() { println!("tick {}: {}", w.tick, fv_gpu::rad::walk_stats(w, sky, light)) }
        let mut row = Row { mask: rad::steady_parts(w, light), ..Default::default() };
        // fv-core's radiation on a copy (its light: only the steady cache is read).
        let mut wc = w.clone();
        let mut lc = Light::new(w.cells.len());
        lc.steady = light.steady.clone();
        let t0 = Instant::now();
        rad::radiate(&mut wc, sky, &mut lc);
        row.cpu = t0.elapsed().as_secs_f64() * 1e3;
        // The GPU's kernels one by one, on another copy.
        let mut wp = w.clone();
        let mut lp = Light::new(w.cells.len());
        lp.steady = light.steady.clone();
        gr.profile = true;
        gr.radiate(&mut wp, sky, &mut lp);
        row.kernels = gr.kernel_ms.clone();
        gr.profile = false;
        // And for real: one submit, one read-back.
        let t0 = Instant::now();
        gr.radiate(w, sky, light);
        row.gpu = t0.elapsed().as_secs_f64() * 1e3;
        row.t = gr.last;
        row.packets = gr.counts;
        row.scatters = gr.scatters;
        row.same = wc.cells == w.cells && wc.tallies == w.tallies && lc.incident == light.incident && lc.glow == light.glow && lc.dose == light.dose && lc.steady == light.steady;
        r1.lock().unwrap().push(row);
    }));
    for _ in 0..ticks { sim.step() }
    let rows = rows.lock().unwrap();
    let same = rows.iter().filter(|r| r.same).count();
    println!("{ticks} ticks from tick {at}: {same} equal to fv-core's radiation; gaps {} {}", sim.energy_gap(), sim.mass_gap());
    let kinds: Vec<u8> = std::iter::once((1u8 << STEADY_PARTS) - 1).chain((0..STEADY_PARTS).map(|p| 1u8 << p)).collect();
    for mask in kinds {
        let rs: Vec<&Row> = rows.iter().filter(|r| r.mask == mask).collect();
        if rs.is_empty() { continue }
        let best = |f: &dyn Fn(&Row) -> f64| rs.iter().map(|r| f(r)).fold(f64::MAX, f64::min);
        let k = rs.iter().min_by(|a, b| a.kernels.iter().map(|k| k.1).sum::<f64>().partial_cmp(&b.kernels.iter().map(|k| k.1).sum::<f64>()).unwrap()).unwrap();
        let what = if mask.count_ones() > 1 { "every part of the steady sources traced (no cache yet)".to_string() } else { format!("part {} of the steady sources traced", mask.trailing_zeros()) };
        println!("{what} ({} ticks, ~{} packets, {} steady, {} beams, ~{} beam scatters):", rs.len(), k.packets[0], k.packets[1], k.packets[2], k.scatters);
        println!("  CPU radiate {:.1} ms | GPU radiate {:.1} ms: packing {:.1}, upload {:.1}, kernels {:.1}, read-back {:.1}, unpacking {:.1}",
            best(&|r| r.cpu), best(&|r| r.gpu), best(&|r| r.t.prepare), best(&|r| r.t.upload), best(&|r| r.t.compute), best(&|r| r.t.readback), best(&|r| r.t.unpack));
        println!("  kernels one by one (ms): {} = {:.1}", k.kernels.iter().map(|(n, t)| format!("{} {t:.1}", n.trim_start_matches("rad_"))).collect::<Vec<_>>().join(", "), k.kernels.iter().map(|k| k.1).sum::<f64>());
    }
}
