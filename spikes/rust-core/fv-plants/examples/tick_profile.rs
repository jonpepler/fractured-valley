//! Profile of one engine tick for the R1 gate's 8×8 grass patch (for WO27):
//!   cargo run --release -p fv-plants --example tick_profile --features fv-core/phase-timing -- [--ticks 2000] [--size 8] [--threads 1]
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let get = |k: &str, d: &str| -> String { a.iter().position(|x| x == k).map(|i| a[i + 1].clone()).unwrap_or(d.into()) };
    let ticks: u64 = get("--ticks", "2000").parse().unwrap();
    let n: usize = get("--size", "8").parse().unwrap();
    let threads: usize = get("--threads", "1").parse().unwrap();
    fv_core::world::THREADS.store(threads, core::sync::atomic::Ordering::Relaxed);
    let nz = 12;
    let mut w = World::new(n, n, nz, 11, celsius(18));
    let subs = w.subs.clone();
    let t = celsius(18);
    for y in 0..n { for x in 0..n {
        for z in 0..5 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 200, t, &subs)) }
        w.set(x, y, 5, Cell::solid_of(GRASS, 400, 1_200, t, &subs));
    }}
    println!("world {}×{}×{} cells = {} cells, {} bricks; sleep enabled {}", w.nx, w.ny, w.nz, w.cells.len(), w.bricks(), w.sleep.enabled);
    for (name, sky) in [("day", Sky::afternoon()), ("night", Sky::NIGHT)] {
        let mut sim = Sim::new(w.clone(), sky);
        let t0 = std::time::Instant::now();
        for _ in 0..ticks { sim.step() }
        let us = t0.elapsed().as_secs_f64() * 1e6 / ticks as f64;
        let walks = fv_core::rad::walks(&sim.world, &sim.sky, &sim.light, 1);
        println!("{name}: {us:.0} µs/tick over {ticks} ticks; radiation per tick: beams {}, steady walks {}, packets {}", walks.beams.len(), walks.steady.len(), walks.packets.len());
        drop(sim); // phase-timing prints its means here
    }
}
