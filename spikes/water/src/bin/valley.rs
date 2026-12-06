//! Spike 1: surface water over 1 km² of the generator's valley, at one
//! model and four resolutions, books exact.
//!
//! `cargo run --release --bin valley [-- --quick] [-- --frames DIR]`
//!
//! The ground is sampled every 40 cm. Each grid gets the same samples:
//! - `1.6m`  : 640² columns, 16-strip stage curves, 4-strip face sills (the reference);
//! - `6.4m`  : 160² columns, 16-strip curves and sills (sub-grid);
//! - `25.6m` : 40² columns, 16-strip curves and sills (sub-grid);
//! - `25.6m naive`: 40² columns, one height per column and face (no sub-grid).
//! All start with the generator's own river and lakes, exactly the same mass.
//! Phases: 10 min with no rain (does the generated water sit still?), a
//! 30 mm/h storm for 30 min, then 30 min of draining. All four edges are
//! free outfalls.

use std::io::Write;
use std::time::Instant;
use water::terrain::{generator, sample};
use water::{Grid, Open};

const SIDE_CELLS: i64 = 4; // 40 cm samples
const N: usize = 2_560; // 1 024 m

struct Run { name: &'static str, g: Grid, s: usize, wall: f64, steps: u64, hydro: Vec<i64>, m0: Vec<i64> }

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let quick = args.iter().any(|a| a == "--quick");
    let frames = args.iter().position(|a| a == "--frames").map(|i| args[i + 1].clone());
    let frames_only = frames.is_some();
    let (settle, storm, drain) = if quick { (2, 3, 2) } else { (10, 30, 30) };

    let t0 = Instant::now();
    let gen = generator(1);
    let lat = sample(&gen, 0, 0, N, SIDE_CELLS);
    eprintln!("sampled {}² points at 40 cm in {:.1} s", N, t0.elapsed().as_secs_f64());
    let sample_area = (SIDE_CELLS * 100) * (SIDE_CELLS * 100); // mm²

    let build = |name, s: usize, k, kf, dead: bool| {
        let n = N / s;
        let mut g = Grid::from_samples(n, n, s, &lat.ground, SIDE_CELLS * 100 * s as i64, k, kf);
        if dead { g = g.with_dead_storage(&lat.ground, s, sample_area) }
        g.open = Open { x0: true, x1: true, y0: true, y1: true };
        for j in 0..n { for i in 0..n {
            let mut m = 0;
            for yy in 0..s { for xx in 0..s { m += lat.water[(j * s + yy) * N + i * s + xx] * sample_area } }
            g.m[j * n + i] = m;
        }}
        let m0 = g.m.clone();
        Run { name, g, s, wall: 0.0, steps: 0, hydro: vec![], m0 }
    };
    if args.iter().any(|a| a == "--settle-walls") { settle_walls(build("6.4m, walls", 16, 16, 16, false)); return }
    let mut runs = vec![build("1.6m", 4, 16, 4, false), build("6.4m", 16, 16, 16, false), build("25.6m", 64, 16, 16, false), build("25.6m naive", 64, 1, 1, false)];
    if !frames_only { runs.push(build("6.4m + dead storage", 16, 16, 16, true)); runs.push(build("25.6m + dead storage", 64, 16, 16, true)) }
    // `--coarse-local-inertial`: the coarse grids without momentum advection
    // (the plain local-inertial law, valid where the Froude number is low).
    if args.iter().any(|a| a == "--coarse-local-inertial") { for r in runs.iter_mut().skip(1) { r.g.advect = false } }
    for r in &runs { eprintln!("{:12} {}² columns, {} B per column as stored, water {:.0} m³", r.name, r.g.nx, r.g.bytes_per_cell(), r.g.total() as f64 / 1e12) }

    let minutes = settle + storm + drain;
    let mut frame = 0;
    if let Some(d) = &frames { std::fs::create_dir_all(d).unwrap() }
    for minute in 0..minutes {
        let rain = if minute >= settle && minute < settle + storm { 30_000 } else { 0 };
        for r in runs.iter_mut() {
            let out0 = r.g.books.outflow;
            let t = Instant::now();
            r.steps += r.g.advance(60_000, rain);
            r.wall += t.elapsed().as_secs_f64();
            r.hydro.push((r.g.books.outflow - out0) as i64);
            if r.g.first_negative().is_some() { panic!("{} negative", r.name) }
            assert_eq!(r.g.ledger(), r.m0.iter().map(|&m| m as i128).sum::<i128>(), "{} books", r.name);
            assert_eq!(r.g.stats.negative, 0, "{} went negative in a step", r.name);
        }
        if minute + 1 == settle { report_settle(&runs) }
        if let Some(d) = &frames { write_frame(d, frame, &runs, &lat.ground, minute + 1, rain > 0); frame += 1 }
        eprint!("\rminute {}/{}", minute + 1, minutes);
    }
    eprintln!();

    println!("\n## Cost (this machine, {} threads)", rayon::current_num_threads());
    println!("| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |");
    println!("|---|---|---|---|---|---|---|");
    for r in &runs {
        let sim_ms = minutes as f64 * 60_000.0;
        let cs = r.g.stats.cell_steps as f64;
        println!("| {} | {} | {} | {:.0} | {:.1} | {:.3} | {} |", r.name, r.g.nx * r.g.ny, r.steps, sim_ms / r.steps as f64,
            r.wall * 1e9 / cs * rayon::current_num_threads() as f64, r.wall * 1e3 / (sim_ms / 50.0), r.g.bytes_per_cell());
    }
    println!("(ns per column-step is wall × threads: CPU time per column.)");

    println!("\n## Outflow per minute, m³ (all edges)");
    print!("| minute |"); for r in &runs { print!(" {} |", r.name) } println!();
    print!("|---|"); for _ in &runs { print!("---|") } println!();
    for m in 0..minutes { if m % 5 == 4 || m < 2 {
        print!("| {} |", m + 1); for r in &runs { print!(" {:.0} |", r.hydro[m] as f64 / 1e12) } println!();
    }}
    let rf = &runs[0];
    let sum = |r: &Run, a: usize, b: usize| r.hydro[a..b].iter().sum::<i64>() as f64 / 1e12;
    let (st, dr) = (settle + storm, minutes);
    let late = settle + storm / 2; // the storm's second half, near equilibrium with the rain
    println!("\n## Against the 1.6 m reference (outflow in m³; error against the reference)");
    println!("| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |");
    println!("|---|---|---|---|---|---|---|---|");
    for r in &runs {
        let (a, b) = (sum(r, late, st), sum(r, st, dr));
        let (ra, rb) = (sum(rf, late, st), sum(rf, st, dr));
        let (e, re) = (r.g.total() as f64 / 1e12, rf.g.total() as f64 / 1e12);
        println!("| {} | {:.0} | {:+.1} % | {:.0} | {:+.1} % | {:.0} | {:+.1} % | exact (ledger 0 every minute) |", r.name, a, 100.0 * (a / ra - 1.0), b, 100.0 * (b / rb - 1.0), e, 100.0 * (e / re - 1.0));
    }
    // Where the water is at the end, compared on the 25.6 m blocks.
    println!("\n## Storage per 25.6 m block at the end, against the reference");
    let block = |r: &Run| -> Vec<i64> {
        let f = 64 / r.s; let n = 40;
        let mut b = vec![0; n * n];
        for j in 0..r.g.ny { for i in 0..r.g.nx { b[(j / f) * n + i / f] += r.g.m[j * r.g.nx + i] } }
        b
    };
    let rb = block(rf);
    let tot: i64 = rb.iter().sum();
    for r in &runs {
        let b = block(r);
        let l1: i64 = b.iter().zip(&rb).map(|(a, c)| (a - c).abs()).sum();
        println!("- {}: L1 difference {:.1} % of the reference's storage", r.name, 100.0 * l1 as f64 / tot as f64);
    }
}

fn report_settle(runs: &[Run]) {
    println!("\n## The generator's water, left alone for the settle phase");
    println!("| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |");
    println!("|---|---|---|---|---|");
    for r in runs {
        let moved: i64 = r.g.m.iter().zip(&r.m0).map(|(a, b)| (a - b).abs()).sum::<i64>() / 2;
        println!("| {} | {:.0} | {:.0} | {:.0} | {:.2} |", r.name, r.m0.iter().sum::<i64>() as f64 / 1e12, r.g.books.outflow as f64 / 1e12, moved as f64 / 1e12, r.g.max_depth() as f64 / 1e6);
    }
}

/// A 2×2 panel, 640 px each: depth over hillshaded ground. Coarse grids draw
/// their water level over the 1.6 m ground, which is how a sub-grid column
/// says where its water is.
fn write_frame(dir: &str, k: usize, runs: &[Run], ground: &[i64], minute: usize, raining: bool) {
    let px = 640;
    let w = 2 * px + 4;
    let mut img = vec![[16u8, 16, 16]; w * w];
    // Ground at 1.6 m.
    let mut zg = vec![0i64; px * px];
    for j in 0..px { for i in 0..px {
        let mut s = 0; for yy in 0..4 { for xx in 0..4 { s += ground[(j * 4 + yy) * N + i * 4 + xx] } }
        zg[j * px + i] = s / 16;
    }}
    for (p, r) in runs.iter().enumerate() {
        let (ox, oy) = ((p % 2) * (px + 4), (p / 2) * (px + 4));
        let f = r.s / 4; // 1.6 m pixels per column
        let eta: Vec<i64> = (0..r.g.m.len()).map(|c| if r.g.m[c] == 0 { i64::MIN } else { r.g.stage(c) }).collect();
        for j in 0..px { for i in 0..px {
            let z = zg[j * px + i];
            let zx = zg[j * px + (i + 1).min(px - 1)];
            let zy = zg[((j + 1).min(px - 1)) * px + i];
            let shade = (128 + ((zx - z) - (zy - z)) / 2_000).clamp(40, 230) as u8;
            let c = (j / f) * r.g.nx + i / f;
            let d = eta[c].saturating_sub(z);
            let px_c = if d > 2_000 {
                let t = (d as f64 / 2e6).min(1.0);
                [(30.0 * (1.0 - t)) as u8, (120.0 - 80.0 * t) as u8, (220.0 - 90.0 * t) as u8]
            } else if d > 200 { [90, 160, 230] } else { [shade, shade, (shade as u16 * 9 / 10) as u8] };
            img[(oy + j) * w + ox + i] = px_c;
        }}
    }
    let _ = (minute, raining);
    let mut f = std::fs::File::create(format!("{dir}/f{k:04}.ppm")).unwrap();
    write!(f, "P6\n{w} {w}\n255\n").unwrap();
    let bytes: Vec<u8> = img.iter().flat_map(|p| p.iter().copied()).collect();
    f.write_all(&bytes).unwrap();
}

/// The generator's water with every map edge a wall: does it come to rest,
/// and how much moves? Separates the river's own slope from water leaving
/// through the window's edges.
fn settle_walls(mut r: Run) {
    r.g.open = Open::default();
    println!("## The generator's water with walls at the map's edges ({}, 10 minutes)", r.name);
    println!("| minute | moved between columns since the start (½Σ|Δm|), m³ | largest discharge on any face |");
    println!("|---|---|---|");
    for minute in 1..=10 {
        r.g.advance(60_000, 0);
        let moved: i64 = r.g.m.iter().zip(&r.m0).map(|(a, b)| (a - b).abs()).sum::<i64>() / 2;
        let qmax = r.g.ux.iter().chain(&r.g.uy).map(|q| q.abs()).max().unwrap();
        println!("| {} | {:.0} | max u {:.2} m/s |", minute, moved as f64 / 1e12, qmax as f64 / 1e6);
    }
    assert_eq!(r.g.ledger(), r.m0.iter().map(|&m| m as i128).sum::<i128>());
}
