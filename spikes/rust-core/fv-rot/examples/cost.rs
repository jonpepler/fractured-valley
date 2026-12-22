//! What rot costs: time per active cell per step on both clocks, and memory
//! per active cell (design note §8, milestone 6).
//!
//!   cargo run --release -p fv-rot --example cost -- [size]
use fv_core::cell::Cell; use fv_core::rad::Sky; use fv_core::sim::Sim; use fv_core::substance::*; use fv_core::units::*; use fv_core::world::World;
use fv_rot::book::Clock; use fv_rot::kin::DAY_MS; use fv_rot::*;
use std::time::Instant;

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(64);
    let t = celsius(15);
    let mut w = World::new(n, n, 8, 1, t);
    let soil = Cell::solid_of(SOIL, 1000, 250, t, &w.subs);
    let leaves = Cell::solid_of(LEAVES, 1000, 1500, t, &w.subs);
    for y in 0..n { for x in 0..n { for z in 0..3 { w.set(x, y, z, soil) } w.set(x, y, 3, leaves) } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    let cells = rot.adopt_all(&sim);
    let steps = 64;
    let t0 = Instant::now();
    for _ in 0..steps { rot.step(&mut sim, 60_000, Clock::Local) }
    let fast = t0.elapsed().as_nanos() as f64 / (steps * cells) as f64;
    let t0 = Instant::now();
    rot.advance(&mut sim, 20 * DAY_MS);
    let days = 20.0;
    let slow = t0.elapsed().as_nanos() as f64 / (days * cells as f64);
    assert_eq!(sim.energy_gap(), 0);
    assert_eq!(sim.mass_gap(), 0);
    let patch = std::mem::size_of::<Patch>();
    // A BTreeMap entry holds the key and value plus ~1/6 of a node's overhead.
    let entry = patch + std::mem::size_of::<[usize; 3]>();
    println!("{cells} active cells: fast step {fast:.0} ns/cell, slow clock {slow:.0} ns/cell/day (sub-steps included)");
    println!("memory: Patch {patch} B, map entry ≈ {entry} B + tree overhead; total ≈ {:.1} MB", (entry * cells) as f64 / 1e6);
}
