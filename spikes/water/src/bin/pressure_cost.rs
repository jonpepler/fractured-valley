//! Cost of the pressure solve in the layered columns (`src/pressure.rs`).
//!
//! `cargo run --release --bin pressure_cost`
//!
//! One thread throughout. ns per span-step with the solve on and off from
//! the same state (house in a flood, U-tube, siphon); ns per unknown per
//! sweep; and sweeps per step against the size of a pressurised region
//! (a full pipe 1 × n and a full slab n × n between two open tanks).

use std::time::Instant;
use water::layers::Layered;

const CELL: i64 = 100_000;

fn house(x: usize, y: usize, k: usize) -> bool {
    if k == 0 { return true }
    let inside_box = (20..36).contains(&x) && (4..16).contains(&y);
    if !inside_box { return false }
    let wall = x == 20 || x == 35 || y == 4 || y == 15;
    let door = x == 20 && (9..12).contains(&y) && k <= 19;
    (wall && k <= 22 && !door) || k == 23
}

fn slice(nx: usize, nz: usize, open: impl Fn(usize, usize) -> bool) -> Layered {
    Layered::from_solid(nx, 1, nz, 100, CELL, 0, move |x, _, k| !open(x, k))
}
fn fill(w: &mut Layered, x: usize, y: usize, z: i64, level: Option<i64>) {
    let s = w.span_at(x, y, z).unwrap();
    w.m[s] = match level { Some(l) => (l - w.spans[s].floor) * w.area(), None => w.cap(s) };
}

fn u_tube() -> Layered {
    let np = 30;
    let mut w = slice(np + 2, 12, |x, k| k >= 1 && (x == 0 || x == np + 1 || k == 1));
    for x in 1..=np { fill(&mut w, x, 0, 150_000, None) }
    fill(&mut w, 0, 0, 150_000, Some(700_000));
    fill(&mut w, np + 1, 0, 150_000, Some(300_000));
    w
}

fn siphon() -> Layered {
    let open = |x: usize, k: usize| match x {
        0 => false, 1..=40 => k >= 5, 41 => k == 5, 42 => (5..=15).contains(&k),
        43 | 44 => k == 15, 45 => (7..=15).contains(&k), 46 => k == 7, _ => k >= 1,
    };
    let mut w = slice(100, 22, open);
    for (x, z) in [(41, 550_000), (42, 550_000), (43, 1_550_000), (44, 1_550_000), (45, 750_000), (46, 750_000)] { fill(&mut w, x, 0, z, None) }
    for x in 1..=40 { fill(&mut w, x, 0, 550_000, Some(1_300_000)) }
    w
}

/// A full layer (10 cm high) n columns long and m wide, between two open
/// tanks one column wide at 0.6 and 0.4 m.
fn slab(n: usize, m: usize) -> Layered {
    let mut w = Layered::from_solid(n + 2, m, 12, 100, CELL, 0, move |x, _, k| !(k >= 1 && (x == 0 || x == n + 1 || k == 1)));
    for y in 0..m {
        for x in 1..=n { fill(&mut w, x, y, 150_000, None) }
        fill(&mut w, 0, y, 150_000, Some(600_000));
        fill(&mut w, n + 1, y, 150_000, Some(400_000));
    }
    w
}

/// ns per span-step over `steps` steps of `dt` ms, with the solve on and then off, from one state.
fn time(w: &mut Layered, steps: usize, dt: i64) -> (f64, f64, f64, f64) {
    let ns = w.spans.len() as f64;
    let p0 = w.pstats;
    w.pressure = true;
    let t = Instant::now();
    for _ in 0..steps { w.step(dt) }
    let on = t.elapsed().as_secs_f64() * 1e9 / (steps as f64 * ns);
    let p1 = w.pstats;
    let per_update = (p1.sweep_ns - p0.sweep_ns) as f64 / (p1.node_sweeps - p0.node_sweeps).max(1) as f64;
    let sweeps = (p1.sweeps - p0.sweeps) as f64 / (p1.regions - p0.regions).max(1) as f64;
    w.pressure = false;
    let t = Instant::now();
    for _ in 0..steps { w.step(dt) }
    let off = t.elapsed().as_secs_f64() * 1e9 / (steps as f64 * ns);
    w.pressure = true;
    (on, off, per_update, sweeps)
}

fn main() {
    println!("All one thread; the machine is shared with another long job, so timings are noisy (±20 % or worse).\n");
    // House in a flood (as tests/layers.rs).
    let mut w = Layered::from_solid(40, 20, 30, 100, CELL, 0, house);
    let a = w.area();
    for c in 0..40 * 20 {
        let (x, y) = (c % 40, c / 40);
        if (20..36).contains(&x) && (4..16).contains(&y) { continue }
        let s = w.span_at(x, y, CELL + 1).unwrap();
        w.m[s] = 600_000 * a;
    }
    w.advance(120_000);
    let (on, off, _, _) = time(&mut w, 400, 20);
    println!("house: {} spans, {} links, {} pressurised: {on:.0} ns per span-step with the solve, {off:.0} without", w.spans.len(), w.links.len(), (0..w.spans.len()).filter(|&s| w.pressurised(s)).count());

    let mut w = u_tube();
    w.advance(1_000);
    let (on, off, upd, sw) = time(&mut w, 400, 20);
    println!("U-tube: {} spans, 30 pressurised (one chain): {on:.0} ns per span-step with the solve, {off:.0} without; {sw:.1} sweeps per step, {upd:.1} ns per unknown per sweep", w.spans.len());

    let mut w = siphon();
    w.advance(2_000);
    let (on, off, upd, sw) = time(&mut w, 200, 20);
    println!("siphon (running): {} spans, 6 pressurised: {on:.0} ns per span-step with the solve, {off:.0} without; {sw:.1} sweeps per step, {upd:.1} ns per unknown per sweep", w.spans.len());

    println!("\nSweeps against region size (full layer between two open tanks; cold = first step, heads started from the tanks; warm = mean over the next 100 steps of 20 ms):");
    println!("{:>10} {:>9} {:>11} {:>11} {:>16}", "region", "unknowns", "cold sweeps", "warm sweeps", "ns/unknown/sweep");
    for &(n, m) in &[(8, 1), (16, 1), (32, 1), (64, 1), (128, 1), (8, 8), (16, 16), (32, 32), (64, 64)] {
        let mut w = slab(n, m);
        w.step(20);
        let cold = w.pstats.sweeps;
        let p0 = w.pstats;
        for _ in 0..100 { w.step(20) }
        let p1 = w.pstats;
        let warm = (p1.sweeps - p0.sweeps) as f64 / (p1.regions - p0.regions).max(1) as f64;
        let upd = p1.sweep_ns as f64 / p1.node_sweeps.max(1) as f64;
        println!("{:>10} {:>9} {:>11} {:>11.1} {:>16.1}", format!("{n} × {m}"), n * m, cold, warm, upd);
    }
}
