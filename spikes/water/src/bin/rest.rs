//! Generated water at rest.
//!
//! `cargo run --release --bin rest`
//!
//! The generator paints its river with a surface that steps up and down
//! along its course, and its lakes at one global level, so they move as
//! soon as they're simulated (brief 14: 4 % in 10 calm minutes). Here the
//! settled state is made instead: every closed hollow of the ground filled
//! to its spill height (`terrain::fill_to_spill`), with each coarse column's
//! own hollows as dead storage. Then a river's discharge is added at the
//! upstream edge and carried to steady flow.
//!
//! 512 × 512 m of the valley (seed 1), sampled every 40 cm, at 1.6 m and
//! 6.4 m with sub-grid curves.

use std::time::Instant;
use water::terrain::{fill_to_spill, generator, sample};
use water::{Grid, Open};

const SIDE: i64 = 4; // 40 cm samples
const N: usize = 1_280; // 512 m

fn moved(g: &Grid, m0: &[i64]) -> f64 {
    let d: i64 = g.m.iter().zip(m0).map(|(a, b)| (a - b).abs()).sum::<i64>() / 2;
    d as f64 / m0.iter().sum::<i64>() as f64
}

fn main() {
    let gen = generator(1);
    let x0 = 5_000 - (N as i64 * SIDE) / 2;
    let lat = sample(&gen, x0, 0, N, SIDE);
    let fill = fill_to_spill(&lat.ground, N);
    let area = (SIDE * 100) * (SIDE * 100);
    let painted: i64 = lat.water.iter().sum::<i64>() * area;
    let rest: i64 = fill.iter().zip(&lat.ground).map(|(f, z)| f - z).sum::<i64>() * area;
    println!("## Generated water at rest (512 × 512 m of the valley)\n");
    println!("Water as painted by the generator: {:.0} m³. Every hollow filled to its spill height: {:.0} m³.\n", painted as f64 / 1e12, rest as f64 / 1e12);
    println!("| grid | water | edges | moved between columns in 10 min | largest velocity after 10 min |");
    println!("|---|---|---|---|---|");
    let grids: Vec<(&str, usize, usize, usize)> = if std::env::args().any(|a| a == "--plain") { vec![("40 cm, one height per column", 1, 1, 1)] } else { vec![("1.6 m", 4, 16, 4), ("6.4 m", 16, 16, 16)] };
    for &(name, s, k, kf) in &grids {
        // 0: as painted; 1: filled, column-local dead storage; 2: filled, curves from the filled ground.
        for &(wname, how) in &[("as painted", 0), ("filled; column's own hollows dead", 1), ("filled; water below spill height dead", 2)] {
            if s == 1 && how > 0 && how != 1 { continue }
            for &(ename, open) in &[("walls", false), ("open", true)] {
                let n = N / s;
                let mut g = Grid::from_samples(n, n, s, &lat.ground, SIDE * 100 * s as i64, k, kf);
                if how == 1 && s > 1 { g = g.with_dead_storage(&lat.ground, s, area) }
                if how == 2 { g = g.with_dead_below_spill(&fill, &lat.ground, s, area) }
                if open { g.open = Open { x0: true, x1: true, y0: true, y1: true } }
                for j in 0..n { for i in 0..n {
                    let mut m = 0;
                    for yy in 0..s { for xx in 0..s {
                        let p = (j * s + yy) * N + i * s + xx;
                        m += if how > 0 { fill[p] - lat.ground[p] } else { lat.water[p] } * area;
                    }}
                    g.m[j * n + i] = m;
                }}
                let m0 = g.m.clone();
                let l0 = g.ledger();
                g.advance(600_000, 0);
                assert_eq!(g.ledger(), l0);
                assert_eq!(g.stats.negative, 0);
                let umax = g.ux.iter().chain(&g.uy).map(|u| u.abs()).max().unwrap();
                println!("| {} | {} | {} | {:.4} % | {:.3} m/s |", name, wname, ename, 100.0 * moved(&g, &m0), umax as f64 / 1e6);
            }
        }
    }
    if std::env::args().any(|a| a == "--plain") { return }
    if !std::env::args().any(|a| a == "--river-only") {}
    // A river's discharge on top of the settled state: Q enters across the
    // channel at y = 0 and leaves at y = 512 m; the valley's sides are walls.
    let q_m3s = 2;
    println!("\n## The river's discharge ({q_m3s} m³/s) carried to steady flow over the filled valley, 6.4 m (walls at the sides and upstream, outfall downstream)\n");
    let (s, n) = (16usize, N / 16);
    // The generator's valley floor is level along the river, so a river has
    // nothing to carry it downstream. With `--fall UM_PER_M` the ground
    // falls along the river (+y), as the generator should make it.
    let args: Vec<String> = std::env::args().collect();
    let fall: i64 = args.iter().position(|a| a == "--fall").map(|i| args[i + 1].parse().unwrap()).unwrap_or(0);
    let ground: Vec<i64> = lat.ground.iter().enumerate().map(|(p, z)| z - fall * (p / N) as i64 * SIDE / 10).collect();
    println!("Ground falling {} mm per km along the river.\n", fall);
    // Hollows fill to where they spill towards the river's downstream end.
    let fill_r = water::terrain::fill_to_spill_from(&ground, N, |_, y| y == N - 1);
    let mut g = Grid::from_samples(n, n, s, &ground, SIDE * 100 * s as i64, 16, 16).with_dead_below_spill(&fill_r, &ground, s, area);
    g.open = Open { y1: true, ..Open::default() };
    for c in 0..n * n { g.m[c] = g.dead[c] }
    // Inflow columns: the row y = 0 within the river's channel.
    let rx = gen.river_x(0);
    let half = fv_core::gen::Params::default().river_half_width;
    let cols: Vec<usize> = (0..n).filter(|&i| { let x = x0 + (i as i64 * s as i64 + s as i64 / 2) * SIDE; (x - rx).abs() < half + SIDE * s as i64 / 2 }).collect();
    let per_ms = q_m3s * 1_000_000_000_000 / 1_000 / cols.len() as i64; // µg per ms per column
    let t = Instant::now();
    let spin: i64 = args.iter().position(|a| a == "--spin").map(|i| args[i + 1].parse().unwrap()).unwrap_or(30);
    let mut log = vec![];
    for minute in 1..=spin {
        let (out0, st0) = (g.books.outflow, g.total());
        let mut left = 60_000;
        while left > 0 {
            let dt = g.cfl_ms().min(left);
            for &i in &cols { g.inject(i, per_ms * dt) }
            g.step(dt);
            left -= dt;
        }
        log.push((minute, (g.books.outflow - out0) as f64 / 6e13, (g.total() - st0) as f64 / 1e12));
    }
    let wall = t.elapsed().as_secs_f64();
    assert_eq!(g.stats.negative, 0);
    println!("| minute | outflow, m³/s | storage change in the minute, m³ |");
    println!("|---|---|---|");
    for (m, o, d) in &log { if m % 15 == 0 || *m == 1 { println!("| {m} | {o:.3} | {d:+.1} |") } }
    // Then: is that steady state at rest? Ten more minutes, measuring motion.
    let m0 = g.m.clone();
    let mut left = 600_000;
    while left > 0 { let dt = g.cfl_ms().min(left); for &i in &cols { g.inject(i, per_ms * dt) } g.step(dt); left -= dt }
    println!("\nAfter {} minutes of spin-up ({:.1} s of CPU at 6.4 m for 0.26 km²), the next 10 minutes move {:.4} % of the water between columns.", spin, wall, 100.0 * moved(&g, &m0));
}
