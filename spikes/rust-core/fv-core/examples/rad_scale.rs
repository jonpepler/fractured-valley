//! How each phase scales with threads: the valley with its crib burning
//! (as the sandbox's benchmark), `ticks` ticks after `warm`, on one thread
//! and on the pool. Needs `--features phase-timing`.
//!
//!   cargo run --release -p fv-core --features phase-timing --example rad_scale -- 32 32 [warm] [ticks]
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::units::joules;

fn main() {
    let a: Vec<usize> = std::env::args().skip(1).map(|s| s.parse().unwrap()).collect();
    let (n, nz, warm, ticks) = (a.first().copied().unwrap_or(32), a.get(1).copied().unwrap_or(32), a.get(2).copied().unwrap_or(60), a.get(3).copied().unwrap_or(40));
    for threads in [1usize, 0] {
        fv_core::world::THREADS.store(threads, core::sync::atomic::Ordering::Relaxed);
        let v = fv_core::scene::valley(5, n, nz, 60);
        let (cx, cy) = (v.crib.0.min(n - 4), v.crib.1.min(n - 4));
        let gz = v.ground_at(cx, cy) as u16 + 1;
        let mut sim = Sim::new(v.world, Sky::afternoon());
        for t in 0..200 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: cx as u16, y: cy as u16, z: gz, energy: joules(250) } }) }
        for _ in 0..warm { sim.step() }
        sim.clock = Default::default();
        for _ in 0..ticks { sim.step() }
        println!("threads {} ({}): {}", if threads == 1 { "1".into() } else { format!("pool of {}", rayon::current_num_threads()) }, n, sim.clock.report());
        println!("  hash {:016x}", sim.hash());
        sim.clock = Default::default();
    }
}
