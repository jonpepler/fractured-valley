//! Dam breaks against their exact solutions.
//!
//! `cargo run --release --bin dambreak`
//!
//! Dry bed: Ritter (1892). A 10 cm deep reservoir released onto a dry,
//! frictionless, flat bed. Depth h = (2c₀ − x/t)²/(9g), front at 2c₀·t.
//! Wet bed: Stoker (1957). The same reservoir onto 1 cm of still water: a
//! bore runs downstream at a speed fixed by the jump conditions.

use water::Grid;

fn ritter(x: f64, t: f64, h0: f64) -> f64 {
    let c0 = (9.81 * h0).sqrt();
    let s = x / t;
    if s <= -c0 { h0 } else if s >= 2.0 * c0 { 0.0 } else { (2.0 * c0 - s).powi(2) / (9.0 * 9.81) }
}

/// Stoker's bore: solve for the middle state between a rarefaction from h0
/// and a shock into h1 (both at rest). Returns (h_mid, bore speed).
fn stoker(h0: f64, h1: f64) -> (f64, f64) {
    let g = 9.81;
    let c0 = (g * h0).sqrt();
    // u_m from the rarefaction: u = 2(c0 − c); from the shock: u = (h−h1)·√(g(h+h1)/(2 h h1)).
    let (mut lo, mut hi) = (h1, h0);
    for _ in 0..200 {
        let h = 0.5 * (lo + hi);
        let ur = 2.0 * (c0 - (g * h).sqrt());
        let us = (h - h1) * (g * (h + h1) / (2.0 * h * h1)).sqrt();
        if ur > us { lo = h } else { hi = h }
    }
    let h = 0.5 * (lo + hi);
    let u = 2.0 * (c0 - (g * h).sqrt());
    (h, h * u / (h - h1))
}

fn run(dx: i64, advect: bool, h1_um: i64) -> (Grid, usize) {
    let len_mm = 20_000;
    let n = (len_mm / dx) as usize;
    let z = vec![0i64; n * 3];
    let mut g = Grid::from_samples(n, 3, 1, &z, dx, 1, 1);
    g.n_milli = 0;
    g.advect = advect;
    let dam = n / 4;
    for j in 0..3 { for i in 0..n {
        let c = j * n + i;
        g.m[c] = g.mass_at(c, if i < dam { 100_000 } else { h1_um });
    }}
    let l0 = g.ledger();
    let mut t = 0;
    while t < 2_000 { let dt = g.cfl_ms().min(2_000 - t).min(dx / 5); g.step(dt); t += dt }
    assert_eq!(g.ledger(), l0);
    assert_eq!(g.stats.negative, 0);
    (g, dam)
}

fn main() {
    if std::env::args().any(|a| a == "--profile") { profile(); return }
    let (h0, t) = (0.1, 2.0);
    println!("## Dry bed (Ritter), 10 cm reservoir, 2 s\n");
    println!("Ritter: front tip {:.2} m; where the depth is 1 mm, {:.2} m; depth at the dam {:.1} mm\n", 2.0 * (9.81f64 * h0).sqrt() * t, (2.0 * (9.81f64 * h0).sqrt() - 3.0 * (9.81f64 * 0.001).sqrt()) * t, ritter(0.0, t, h0) * 1e3);
    println!("| cells | momentum advection | front (1 mm) | vs Ritter's 1 mm point | depth at the dam | L1 depth error over the wave |");
    println!("|---|---|---|---|---|---|");
    for dx in [50, 25, 12] {
        for advect in [false, true] {
            let (g, dam) = run(dx, advect, 0);
            let n = g.nx;
            let depth = |i: usize| (g.stage(n + i) - g.cells[n + i].z[0]) as f64 / 1e6;
            let front = (0..n).filter(|&i| depth(i) > 0.001).max().unwrap();
            let x = |i: usize| (i as f64 + 0.5 - dam as f64) * dx as f64 / 1000.0;
            let r1 = (2.0 * (9.81f64 * h0).sqrt() - 3.0 * (9.81f64 * 0.001).sqrt()) * t;
            let (mut e, mut tot) = (0.0, 0.0);
            for i in 0..n { let xr = x(i); if xr > -2.0 && xr < 4.5 { e += (depth(i) - ritter(xr, t, h0)).abs(); tot += ritter(xr, t, h0) } }
            println!("| {} mm | {} | {:.2} m | {:.0} % | {:.1} mm | {:.1} % |", dx, if advect { "on" } else { "off" }, x(front), 100.0 * x(front) / r1, depth(dam) * 1e3, 100.0 * e / tot);
        }
    }
    let (hm, s) = stoker(0.1, 0.01);
    println!("\n## Wet bed (Stoker), 10 cm onto 1 cm, 2 s\n");
    println!("Stoker: middle depth {:.1} mm, bore speed {:.2} m/s, bore at {:.2} m\n", hm * 1e3, s, s * t);
    println!("| cells | momentum advection | bore (depth crosses the midpoint of 1 cm and the middle depth) | vs Stoker | middle depth |");
    println!("|---|---|---|---|---|");
    for dx in [50, 25, 12] {
        for advect in [false, true] {
            let (g, dam) = run(dx, advect, 10_000);
            let n = g.nx;
            let depth = |i: usize| (g.stage(n + i) - g.cells[n + i].z[0]) as f64 / 1e6;
            let mid = 0.5 * (hm + 0.01);
            let bore = (dam..n).filter(|&i| depth(i) > mid).max().unwrap();
            let x = |i: usize| (i as f64 + 0.5 - dam as f64) * dx as f64 / 1000.0;
            let probe = dam + ((s * t * 0.5) * 1000.0 / dx as f64) as usize;
            println!("| {} mm | {} | {:.2} m | {:.0} % | {:.1} mm |", dx, if advect { "on" } else { "off" }, x(bore), 100.0 * x(bore) / (s * t), depth(probe) * 1e3);
        }
    }
}

#[allow(dead_code)]
pub fn profile() {
    let (g, dam) = run(25, true, 0);
    let n = g.nx;
    for i in (dam..n).step_by(4) {
        let x = (i as f64 + 0.5 - dam as f64) * 0.025;
        let d = (g.stage(n + i) - g.cells[n + i].z[0]) as f64 / 1e3;
        let q = g.ux[(n + 1) + i] as f64 / 1e6 * (g.stage(n + i) - g.cells[n + i].z[0]) as f64 / 1e6;
        if x > 4.5 { break }
        println!("x {x:.2} depth {d:.2} mm  ritter {:.2} mm  q {q:.4} m2/s  ritter q {:.4}", ritter(x, 2.0, 0.1) * 1e3, { let h = ritter(x, 2.0, 0.1); let u = 2.0 / 3.0 * (x / 2.0 + (9.81f64 * 0.1).sqrt()); h * u });
    }
}
