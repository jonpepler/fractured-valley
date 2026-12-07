//! Work order 7: the pressure solve for brief 17's coarse air levels.
//!
//! `cargo run --release --bin press3d -- bubble [--dx 409600|102400] [--solver mg|sor|line|pcg] [--tol PPM] [--cold]`
//!   Bryan & Fritsch (2002)'s dry warm bubble, 20 km × 10 km slice, 1000 s.
//! `cargo run --release --bin press3d -- bench`
//!   Solver × tolerance × domain size on the same saved systems.
//! `cargo run --release --bin press3d -- tolsweep [--dx 102400]`
//!   The bubble at each tolerance and fixed work per step, against the tight solve.
//! `cargo run --release --bin press3d -- frames DIR`
//!   The bubble at 1 ppm | 1 % | 50 % (PPM frames, one directory each).
//! `cargo run --release --bin press3d -- ridge [--hours H] [--relax N] [--mom1] [--frames DIR]`
//!   Wind over a bell-shaped hill (stepped terrain), open sides.
//! `cargo run --release --bin press3d -- edge [--hours H] [--relax N,M…] [--frames DIR]`
//!   The hill without and with the relaxation zone against a far-edge
//!   reference: w at the inflow edge and inside (frames: DIR/0 without,
//!   DIR/1 with the first zone).
//!
//! `--mom1` (bubble, ridge): WO7's first-order momentum advection; `--mc`
//! (bubble): the MC limiter on momentum instead of superbee.

use std::time::Instant;
use water::air3d::{stretched_levels, Air};
use water::press3d::{solve, Solver};

fn arg(args: &[String], k: &str) -> Option<String> { args.iter().position(|a| a == k).map(|i| args[i + 1].clone()) }

fn parse_solver(s: &str) -> Solver {
    match s {
        "sor" => Solver::Sor { omega_q16: 124_518 }, // 1.90
        "line" => Solver::LineSor { omega_q16: 111_411 }, // 1.70
        "pcg" => Solver::Pcg,
        "mg22" => Solver::Mg { pre: 2, post: 2 },
        _ => Solver::Mg { pre: 1, post: 1 },
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("bubble") => { let r = bubble(&args, None); print!("{}", r.report) }
        Some("bench") => bench(&args),
        Some("frames") => frames(&args),
        Some("ridge") => ridge(&args),
        Some("edge") => edge(&args),
        Some("tolsweep") => tolsweep(&args),
        _ => eprintln!("usage: press3d bubble|bench|tolsweep|frames DIR|ridge"),
    }
}

/// Levels for the bubble at a given column width: brief 17's stretched
/// 24 levels at 409.6 m; uniform 102.4 m levels at 102.4 m.
fn levels_for(dx: i64) -> Vec<i64> {
    if dx >= 409_600 { stretched_levels() } else { vec![dx; (10_000_000 / dx) as usize] }
}

pub struct BubbleRun {
    pub report: String,
    pub wmax: f64,
    pub wmin: f64,
    pub thmax: f64,
    pub top_km: f64,
    pub half_km: f64,
    pub iters_per_step: f64,
    pub ns_solve_cell: f64,
    pub ns_other_cell: f64,
    pub worst_ppm: f64,
    pub theta: Vec<i64>,
    pub nx: usize,
    pub nz: usize,
    pub zc: Vec<i64>,
    pub dz: Vec<i64>,
}

/// Measures of the bubble at the end: max/min w, max θ′, the top of the
/// 0.2 K contour on the centreline (interpolated), and the cap's half-width
/// (outermost column with θ′ ≥ 0.2 K anywhere).
fn measure(a: &Air) -> (f64, f64, f64, f64, f64) {
    let (nx, nz) = (a.nx, a.nz);
    let wmax = a.w.iter().cloned().max().unwrap() as f64 / 1000.0;
    let wmin = a.w.iter().cloned().min().unwrap() as f64 / 1000.0;
    let th: Vec<i64> = (0..a.m.len()).map(|i| a.theta_mk(i)).collect();
    let thmax = *th.iter().max().unwrap() as f64 / 1000.0;
    // Centreline: average the two middle columns (even nx) for a symmetric read.
    let col = |z: usize| -> f64 { (th[a.ci(nx / 2 - 1, 0, z)] + th[a.ci(nx / 2, 0, z)]) as f64 / 2000.0 };
    let mut top = 0.0;
    for z in (0..nz).rev() {
        if col(z) >= 0.2 {
            top = if z + 1 < nz { let (c0, c1) = (col(z), col(z + 1)); let f = (c0 - 0.2) / (c0 - c1); (a.zc[z] as f64 + f * (a.zc[z + 1] - a.zc[z]) as f64) / 1e6 } else { a.zc[z] as f64 / 1e6 };
            break;
        }
    }
    let mut half = 0.0;
    for x in nx / 2..nx { if (0..nz).any(|z| th[a.ci(x, 0, z)] >= 200) { half = ((x as f64 + 1.0) * a.dx as f64 - nx as f64 * a.dx as f64 / 2.0) / 1e6 } }
    (wmax, wmin, thmax, top, half)
}

fn bubble(args: &[String], hook: Option<&mut dyn FnMut(&Air, i64)>) -> BubbleRun {
    let dx: i64 = arg(args, "--dx").map(|v| v.parse().unwrap()).unwrap_or(409_600);
    let solver = parse_solver(&arg(args, "--solver").unwrap_or("mg".into()));
    let tol_ppm: f64 = arg(args, "--tol").map(|v| v.parse().unwrap()).unwrap_or(1.0);
    let tol = (tol_ppm * 1000.0).round() as i64;
    let fixed: Option<u32> = arg(args, "--iters").map(|v| v.parse().unwrap());
    let cold = args.iter().any(|a| a == "--cold");
    let dz = levels_for(dx);
    let nx = (20_000_000 / dx) as usize / 2 * 2;
    let solid = vec![false; nx * dz.len()];
    let mut a = Air::new(nx, 1, dx, dz, solid, false, 0, solver, tol);
    a.warm = !cold;
    if let Some(k) = fixed { a.set_tol_ppb(0); a.max_iters = k }
    if let Some(c) = arg(args, "--cap") { a.max_iters = c.parse().unwrap() }
    let xc = nx as i64 * dx / 2;
    a.bubble(xc, 0, 2_000_000, 2_000_000, 2_000_000, 2_000);
    let (m0, e0, q0) = a.total();
    let mut t = 0i64;
    let mut worst = 0f64;
    if args.iter().any(|a| a == "--upwind") { a.second_order = false }
    if args.iter().any(|a| a == "--mom1") { a.mom2 = false }
    if args.iter().any(|a| a == "--mc") { a.mom_limiter = water::air3d::Limiter::Mc }
    let mut hook = hook;
    if let Some(h) = hook.as_mut() { h(&a, 0) }
    while t < 1_000_000 {
        let dt = a.max_dt(if dx >= 409_600 { 15_000 } else { 4_000 }).min(1_000_000 - t);
        a.step(dt);
        t += dt;
        let (m, e, q) = a.total();
        assert_eq!((m, e + a.books.work, q), (m0, e0, q0), "books at t = {t} ms");
        assert!(a.m.iter().all(|&v| v > 0), "a cell emptied of air (or went negative) at t = {t} ms: the solve left too much divergence");
        worst = worst.max(a.worst_ppm);
        if let Some(h) = hook.as_mut() { h(&a, t) }
    }
    let (wmax, wmin, thmax, top, half) = measure(&a);
    let cells = (a.nx * a.ny * a.nz) as f64;
    let ns_solve_cell = a.ns_solve as f64 / a.steps as f64 / cells;
    let ns_other_cell = (a.ns_total - a.ns_solve) as f64 / a.steps as f64 / cells;
    let ips = a.iters_total as f64 / a.steps as f64;
    let report = format!(
        "bubble dx={} m {} tol={} {}: {} steps, w {:.2}..{:.2} m/s, θ′max {:.3} K, top(0.2 K) {:.2} km, half-width {:.2} km; {:.1} iters/step, solve {:.0} ns/cell-step, rest {:.0} ns/cell-step; worst air surplus {:.0} ppm; books exact\n",
        dx as f64 / 1000.0, solver.name(), match fixed { Some(k) => format!("fixed {k}/step"), None => format!("{tol_ppm} ppm") }, if cold { "cold" } else { "warm" }, a.steps, wmin, wmax, thmax, top, half, ips, ns_solve_cell, ns_other_cell, worst);
    let theta = (0..a.m.len()).map(|i| a.theta_mk(i)).collect();
    BubbleRun { report, wmax, wmin, thmax, top_km: top, half_km: half, iters_per_step: ips, ns_solve_cell, ns_other_cell, worst_ppm: worst, theta, nx: a.nx, nz: a.nz, zc: a.zc.clone(), dz: a.dz.clone() }
}


/// A field of warm bubbles on a 4 km lattice (amplitudes and offsets from a
/// hash), the convection a warm afternoon starts from, at `dx` (409.6 m: the
/// 24 stretched levels). At 102.4 m: each of the 24 levels split in four (96 levels, 30 m at the
/// ground), bubbles a quarter the size on a 1 km lattice.
fn convective_at(n: usize, open: bool, dx: i64) -> Air {
    let f = 409_600 / dx;
    let dz: Vec<i64> = stretched_levels().iter().flat_map(|&d| std::iter::repeat(d / f).take(f as usize)).collect();
    let nz = dz.len();
    let mut a = Air::new(n, n, dx, dz, vec![false; n * n * nz], open, 3_000, Solver::Mg { pre: 1, post: 1 }, 1);
    if open { for z in 0..nz { a.wind[z] = 5_000 } }
    let span = n as i64 * dx;
    let mut k = 0u64;
    let sp = 4_000_000 / f;
    let mut yc = sp / 2;
    while yc < span {
        let mut xc = sp / 2;
        while xc < span {
            let h = (k.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03).rotate_left(17);
            let amp = 1_000 + (h % 1_000) as i64;
            let ox = (((h >> 12) % 1_000_001) as i64 - 500_000) / f;
            let oy = (((h >> 32) % 1_000_001) as i64 - 500_000) / f;
            a.bubble(xc + ox, yc + oy, 1_000_000 / f, 1_500_000 / f, 1_000_000 / f, amp);
            k += 1;
            xc += sp;
        }
        yc += sp;
    }
    a
}

fn solvers() -> Vec<Solver> {
    vec![Solver::Sor { omega_q16: 0 }, Solver::LineSor { omega_q16: 0 }, Solver::Mg { pre: 1, post: 1 }, Solver::Mg { pre: 2, post: 2 }, Solver::Pcg]
}

fn bench(args: &[String]) {
    let sizes: Vec<usize> = arg(args, "--sizes").map(|v| v.split(',').map(|x| x.parse().unwrap()).collect()).unwrap_or(vec![5, 10, 20, 40, 80]);
    let tols: Vec<i64> = vec![100_000_000, 10_000_000, 1_000_000, 100_000, 1_000]; // ppb
    let cap = 20_000u32;
    let dx: i64 = arg(args, "--dx").map(|v| v.parse().unwrap()).unwrap_or(409_600);
    let sides: Vec<bool> = if dx < 409_600 { vec![true] } else { vec![false, true] };
    println!("## Pressure solve: solver × tolerance × domain size (one thread), {} m columns\n", dx as f64 / 1000.0);
    if dx >= 409_600 { println!("409.6 m columns, 24 stretched levels (120 m → 800 m, top 10.07 km).") } else { println!("{} m columns, each of the 24 stretched levels split in {} ({} levels).", dx as f64 / 1000.0, 409_600 / dx, 24 * 409_600 / dx) }
    println!("A field of warm bubbles (1–2 K, one per 4 km × 4 km), stable 3 K/km; 30 steps with MG to 0.1 ppm, systems saved at steps 10, 20 and 30, then every solver solves the same three systems. Tolerance: max |residual| per cell as a share of the cell's air per step. Warm: from the previous step's ψ. ns are per cell per step, the best of 3 timings; iterations are sweeps (SOR), V-cycles (MG) or iterations (PCG). `cap` = 20 000 sweeps reached.\n");
    println!("| columns | km² | sides | |b| max (share of air) | solver | tol | warm iters | warm ns/cell | cold iters | cold ns/cell | ns per iter per cell |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|");
    for &n in &sizes {
        for &open in &sides {
            let mut a = convective_at(n, open, dx);
            a.set_tol_ppb(100);
            a.max_iters = 200;
            a.keep = true;
            for _ in 0..30 { let dt = a.max_dt(15_000); a.step(dt) }
            let sys: Vec<_> = [9usize, 19, 29].iter().map(|&k| a.systems[k].clone()).collect();
            let cells = (n * n * a.nz) as f64;
            let bmax = sys.iter().map(|s| s.0.iter().enumerate().map(|(i, &v)| v.unsigned_abs() as f64 / a.m0[i] as f64).fold(0.0, f64::max)).fold(0.0, f64::max);
            let km2 = (n as f64 * dx as f64 / 1e6).powi(2);
            // ω for the SOR variants: best of a scan on the first system, cold, at 0.01 %.
            let scan = |line: bool| -> i64 {
                let cands: &[f64] = if line { &[1.3, 1.5, 1.6, 1.7, 1.8, 1.9] } else { &[1.5, 1.7, 1.8, 1.9, 1.95, 1.98] };
                let mut best = (u32::MAX, 0i64);
                for &w in cands {
                    let wq = (w * 65536.0) as i64;
                    let s = if line { Solver::LineSor { omega_q16: wq } } else { Solver::Sor { omega_q16: wq } };
                    let mut a2 = a.tol.clone();
                    for t in a2.iter_mut() { *t = (*t as i128 * 1_000).max(1) as i64 } // 100 ppb → 0.01 %
                    let mut psi = vec![0; sys[0].1.len()];
                    let st = solve(&a.op, None, s, &mut psi, &sys[0].0, &a2, cap);
                    if st.iters < best.0 { best = (st.iters, wq) }
                }
                best.1
            };
            let (w_sor, w_line) = (scan(false), scan(true));
            for s in solvers() {
                let s = match s { Solver::Sor { .. } => Solver::Sor { omega_q16: w_sor }, Solver::LineSor { .. } => Solver::LineSor { omega_q16: w_line }, x => x };
                for &t in &tols {
                    let tol: Vec<i64> = a.tol.iter().map(|&v| (v as i128 * t as i128 / 100).max(1) as i64).collect(); // a.tol is 100 ppb
                    let mut row = vec![];
                    let mut per_iter = vec![];
                    for warm in [true, false] {
                        let (mut it, mut ns, mut conv) = (0u64, 0f64, true);
                        for sy in &sys {
                            let mut best = f64::MAX;
                            let reps = if n >= 40 { 1 } else { 3 };
                            let mut st = Default::default();
                            for _ in 0..reps {
                                let mut psi = if warm { sy.1.clone() } else { vec![0; sy.1.len()] };
                                let t0 = Instant::now();
                                st = solve(&a.op, Some(&mut a.mg), s, &mut psi, &sy.0, &tol, cap);
                                best = best.min(t0.elapsed().as_nanos() as f64);
                            }
                            let st: water::press3d::SolveStats = st;
                            it += st.iters as u64;
                            ns += best / cells;
                            conv &= st.converged;
                            if st.iters > 0 { per_iter.push(best / cells / st.iters as f64) }
                        }
                        row.push(format!("{}{}", fmt_it(it as f64 / 3.0), if conv { "" } else { " cap" }));
                        row.push(format!("{:.0}", ns / 3.0));
                        if !conv && matches!(s, Solver::Sor { .. } | Solver::LineSor { .. }) { break }
                    }
                    while row.len() < 4 { row.push("–".into()) }
                    let pi = if per_iter.is_empty() { "–".into() } else { format!("{:.0}", per_iter.iter().sum::<f64>() / per_iter.len() as f64) };
                    println!("| {n}×{n} | {km2:.1} | {} | {:.3} | {} | {} | {} | {} | {} | {} | {} |", if open { "open" } else { "closed" }, bmax, s.name(), fmt_tol(t), row[0], row[1], row[2], row[3], pi);
                }
            }
            eprintln!("done {n} {}", if open { "open" } else { "closed" });
        }
    }
}

fn fmt_it(v: f64) -> String { if v >= 100.0 { format!("{v:.0}") } else { format!("{v:.1}") } }
fn fmt_tol(ppb: i64) -> String { format!("{}", match ppb { 100_000_000 => "10 %", 10_000_000 => "1 %", 1_000_000 => "0.1 %", 100_000 => "0.01 %", 1_000 => "1 ppm", _ => "?" }) }

/// Frames of the bubble's θ′ (x–z) for each setting in `--set` (default:
/// MG to 1 ppm, 1 % and 50 %), one directory per setting, one frame per
/// 20 s of simulated time. Join them with ffmpeg (see the README).
fn frames(args: &[String]) {
    let dir = args[2].clone();
    let dx = arg(args, "--dx").unwrap_or("409600".into());
    let sets = arg(args, "--set").unwrap_or("1,10000,500000".into());
    for (j, tol) in sets.split(',').enumerate() {
        let d = format!("{dir}/{j}");
        std::fs::create_dir_all(&d).unwrap();
        let a: Vec<String> = ["press3d", "bubble", "--dx", &dx, "--tol", tol].iter().map(|s| s.to_string()).collect();
        let mut next = 0i64;
        let mut hook = |air: &Air, t: i64| {
            while t >= next * 20_000 { theta_frame(&d, air, next as usize); next += 1 }
        };
        let r = bubble(&a, Some(&mut hook));
        eprint!("{}", r.report);
    }
}

/// θ′ on the x–z slice: white (0) to red (2 K), blue below 0; 1 px per
/// 25 m of height, columns `px` wide.
fn theta_frame(dir: &str, a: &Air, k: usize) {
    let px = (10 * 409_600 / a.dx as usize).max(1) / if a.dx < 409_600 { 4 } else { 1 };
    let px = px.max(2);
    let (pw, ph) = (a.nx * px, 400usize);
    let mut img = vec![0u8; pw * ph * 3];
    for py in 0..ph { for x0 in 0..pw {
        let x = x0 / px;
        let zmm = ((ph - 1 - py) as i64) * 25_000 + 12_500;
        let mut z = 0; while z + 1 < a.nz && a.zc[z] + a.dz[z] / 2 < zmm { z += 1 }
        let th = a.theta_mk(a.ci(x, 0, z));
        let c = if th >= 0 { let v = (th * 255 / 2_000).min(255) as u8; [255, 255 - v, 255 - v] } else { let v = (-th * 255 / 300).min(255) as u8; [255 - v, 255 - v, 255] };
        let o = (py * pw + x0) * 3;
        img[o..o + 3].copy_from_slice(&c);
    }}
    let mut out = format!("P6 {pw} {ph} 255\n").into_bytes();
    out.extend(img);
    std::fs::write(format!("{dir}/f{k:04}.ppm"), out).unwrap();
}

/// The bubble at each tolerance (and fixed work per step), against the
/// tightest run: how much a looser solve changes what you see.
fn tolsweep(args: &[String]) {
    let dx = arg(args, "--dx").unwrap_or("409600".into());
    let configs: Vec<(&str, Vec<&str>)> = vec![
        ("MG to 1 ppm (reference)", vec!["--solver", "mg", "--tol", "1"]),
        ("MG to 0.01 %", vec!["--solver", "mg", "--tol", "100"]),
        ("MG to 0.1 %", vec!["--solver", "mg", "--tol", "1000"]),
        ("MG to 1 %", vec!["--solver", "mg", "--tol", "10000"]),
        ("MG to 10 %", vec!["--solver", "mg", "--tol", "100000"]),
        ("MG to 50 %", vec!["--solver", "mg", "--tol", "500000"]),
        ("**MG to 0.1 %, at most 8 cycles (recommended)**", vec!["--solver", "mg", "--tol", "1000", "--cap", "8"]),
        ("MG, 1 V-cycle a step, warm", vec!["--solver", "mg", "--iters", "1"]),
        ("MG, 1 V-cycle a step, cold", vec!["--solver", "mg", "--iters", "1", "--cold"]),
        ("MG to 0.1 %, cold", vec!["--solver", "mg", "--tol", "1000", "--cold"]),
        ("SOR to 0.1 %", vec!["--solver", "sor", "--tol", "1000"]),
        ("SOR to 1 ppm", vec!["--solver", "sor", "--tol", "1"]),
        ("SOR, 10 sweeps a step", vec!["--solver", "sor", "--iters", "10"]),
        ("SOR, 30 sweeps a step", vec!["--solver", "sor", "--iters", "30"]),
        ("SOR, 100 sweeps a step", vec!["--solver", "sor", "--iters", "100"]),
        ("line SOR to 0.1 %", vec!["--solver", "line", "--tol", "1000"]),
        ("PCG to 0.1 %", vec!["--solver", "pcg", "--tol", "1000"]),
        ("PCG to 1 ppm", vec!["--solver", "pcg", "--tol", "1"]),
    ];
    println!("## Bryan & Fritsch (2002) dry bubble at 1000 s, dx = {} m: tolerance against the tight solve\n", dx.parse::<f64>().unwrap() / 1000.0);
    println!("Reference (BF02, 100 m, compressible, 5th/6th-order advection): w −8.58…14.54 m/s, θ′max 2.07 K, top of the 0.2 K contour ≈ 8.0 km, cap half-width ≈ 3.2 km (read from the figure).\n");
    println!("| setting | iters/step | solve ns/cell-step | w min…max (m/s) | θ′max (K) | top 0.2 K (km) | half-width (km) | worst air surplus (ppm) | θ′ vs tight: RMS / max (mK) |");
    println!("|---|---|---|---|---|---|---|---|---|");
    let mut reference: Option<Vec<i64>> = None;
    std::panic::set_hook(Box::new(|_| {}));
    for (name, extra) in configs {
        let mut a: Vec<String> = vec!["press3d".into(), "bubble".into(), "--dx".into(), dx.clone()];
        a.extend(extra.iter().map(|s| s.to_string()));
        match std::panic::catch_unwind(|| bubble(&a, None)) {
            Ok(r) => {
                let diff = match &reference {
                    None => "–".to_string(),
                    Some(t) => {
                        let n = t.len() as f64;
                        let rms = (t.iter().zip(&r.theta).map(|(a, b)| ((a - b) as f64).powi(2)).sum::<f64>() / n).sqrt();
                        let mx = t.iter().zip(&r.theta).map(|(a, b)| (a - b).abs()).max().unwrap();
                        format!("{rms:.1} / {mx}")
                    }
                };
                println!("| {name} | {} | {:.0} | {:.2}…{:.2} | {:.3} | {:.2} | {:.2} | {:.0} | {diff} |", fmt_it(r.iters_per_step), r.ns_solve_cell, r.wmin, r.wmax, r.thmax, r.top_km, r.half_km, r.worst_ppm);
                if reference.is_none() { reference = Some(r.theta) }
            }
            Err(e) => {
                let msg = e.downcast_ref::<String>().cloned().unwrap_or_default();
                let at = msg.split("t = ").nth(1).map(|s| s.split(' ').next().unwrap_or("").to_string()).unwrap_or_default();
                println!("| {name} | – | – | fails: a cell emptied of air at t = {} s | | | | | |", at.parse::<f64>().map(|v| format!("{:.0}", v / 1000.0)).unwrap_or(at));
            }
        }
    }
}
/// Wind over a hill: a 3-D bell (h₀ = 1 km, half-width 3 km), stable air
/// (3 K/km, N ≈ 0.01 s⁻¹), 10 m/s through open sides, 3 hours. Terrain is
/// solid cells below the ground (stepped). Run at each setting against the
/// tight solve.
pub struct RidgeRun {
    pub w: Vec<i64>,
    pub line: String,
    /// Max |w| (mm/s) over the run's last hour and at the end: in the first
    /// four columns from the inflow side, the last four (outflow), and the
    /// interior (columns and rows at least four from every side).
    pub edge: [[i64; 2]; 3],
    /// w at cell centres (mm/s), every column, indexed ((y·nx + x)·nz + z); 0 in solid cells.
    pub wc: Vec<i64>,
}

fn ridge_run(solver: Solver, tol_ppb: i64, fixed: Option<u32>, warm: bool, hours: i64, frames: Option<&str>, cap: u32, relax: usize, mom2: bool) -> RidgeRun {
    ridge_ext(solver, tol_ppb, fixed, warm, hours, frames, cap, relax, mom2, 0)
}

/// `ridge_run` with `ext` more columns on the inflow side (the hill as far
/// from the outflow side; the inflow edge `ext` columns further away).
fn ridge_ext(solver: Solver, tol_ppb: i64, fixed: Option<u32>, warm: bool, hours: i64, frames: Option<&str>, cap: u32, relax: usize, mom2: bool, ext: usize) -> RidgeRun {
    let (nx, ny) = (64usize + ext, 16usize);
    let dx = 409_600i64;
    let dz = stretched_levels();
    let nz = dz.len();
    let mut zc = vec![0i64; nz];
    let mut top = 0;
    for k in 0..nz { zc[k] = top + dz[k] / 2; top += dz[k] }
    let (xc, yc) = ((20 + ext) as i128 * dx as i128, ny as i128 * dx as i128 / 2);
    let mut solid = vec![false; nx * ny * nz];
    for y in 0..ny { for x in 0..nx {
        let (px, py) = ((x as i128 * dx as i128 + dx as i128 / 2 - xc) as f64, (y as i128 * dx as i128 + dx as i128 / 2 - yc) as f64);
        let r2 = (px * px + py * py) / (3.0e6f64).powi(2);
        let h = 1.0e6 / (1.0 + r2).powf(1.5);
        for z in 0..nz { if (zc[z] as f64) < h { solid[(y * nx + x) * nz + z] = true } }
    }}
    let mut a = Air::new(nx, ny, dx, dz, solid, true, 3_000, solver, tol_ppb);
    a.warm = warm;
    a.relax_cols = relax;
    a.mom2 = mom2;
    if let Some(k) = fixed { a.set_tol_ppb(0); a.max_iters = k } else { a.max_iters = cap }
    for z in 0..nz { a.wind[z] = 10_000; a.qbase[z] = 5_000_000 }
    let region_max = |a: &Air| -> [i64; 3] {
        let mut r = [0i64; 3];
        for y in 0..ny { for x in 0..nx { for z in 1..nz {
            let w = a.w[a.wi(x, y, z)].abs();
            if a.zc[z] < 1_000_000 { continue } // above the terrain steps at the edges
            let k = if x < 4 { 0 } else if x + 4 >= nx { 1 } else if y >= 4 && y + 4 < ny { 2 } else { continue };
            r[k] = r[k].max(w);
        }}}
        r
    };
    let mut edge = [[0i64; 2]; 3];
    for y in 0..ny { for x in 0..=nx { for z in 0..nz {
        let f = a.ui(x, y, z);
        let blocked = (x > 0 && a.solid[a.ci(x - 1, y, z)]) || (x < nx && a.solid[a.ci(x, y, z)]);
        a.u[f] = if blocked { 0 } else { 10_000 };
    }}}
    let (m0, e0, q0) = a.total();
    let mut t = 0i64;
    let end = hours * 3_600_000;
    let mut frame = 0;
    while t < end {
        let dt = a.max_dt(15_000).min(end - t);
        a.step(dt);
        t += dt;
        let (m, e, q) = a.total();
        let b = a.books;
        assert_eq!(m + b.m_out - b.m_in, m0, "air books at t = {t}");
        assert_eq!(e + b.work + b.e_out - b.e_in, e0, "energy books at t = {t}");
        assert_eq!(q + b.q_out - b.q_in, q0, "water books at t = {t}");
        assert!(a.m.iter().zip(&a.solid).all(|(&v, &s)| s || v > 0), "a cell emptied of air at t = {t} ms");
        if let Some(d) = frames { if t >= frame * 60_000 { ridge_frame(d, &a, frame as usize); frame += 1 } }
        if t + 3_600_000 >= end { let r = region_max(&a); for k in 0..3 { edge[k][0] = edge[k][0].max(r[k]) } }
    }
    let r = region_max(&a);
    for k in 0..3 { edge[k][1] = r[k] }
    // Vertical velocity on the hill's centre plane, x–z.
    let yc = ny / 2;
    let w: Vec<i64> = (0..nx).flat_map(|x| (0..nz).map(move |z| (x, z))).map(|(x, z)| (a.w[a.wi(x, yc, z)] + a.w[a.wi(x, yc, z + 1)]) / 2).collect();
    let wmax = w.iter().cloned().max().unwrap() as f64 / 1000.0;
    let wmin = w.iter().cloned().min().unwrap() as f64 / 1000.0;
    // Lee wave: w at 3 km height, columns 30–39 (centres 4.3–8.0 km past the crest).
    let k3 = (0..nz).find(|&k| a.zc[k] > 3_000_000).unwrap();
    let lee: Vec<f64> = (30 + ext..40 + ext).map(|x| w[x * nz + k3] as f64 / 1000.0).collect();
    let cells = (nx * ny * nz) as f64;
    let line = format!("{:.1} | {:.0} | {:.0} | {:.2}…{:.2} | {} | {:.0}",
        a.iters_total as f64 / a.steps as f64, a.ns_solve as f64 / a.steps as f64 / cells, (a.ns_total - a.ns_solve) as f64 / a.steps as f64 / cells,
        wmin, wmax, lee.iter().map(|v| format!("{v:+.2}")).collect::<Vec<_>>().join(" "), a.worst_ppm);
    let wc: Vec<i64> = (0..nx * ny * nz).map(|i| if a.solid[i] { 0 } else { let (c, z) = (i / nz, i % nz); (a.w[c * (nz + 1) + z] + a.w[c * (nz + 1) + z + 1]) / 2 }).collect();
    RidgeRun { w, line, edge, wc }
}

fn ridge_frame(dir: &str, a: &Air, k: usize) {
    // x–z section of w through the hill's centre, 4 px per column, 1 px per 50 m.
    let (nx, nz) = (a.nx, a.nz);
    let (pw, ph) = (nx * 6, 200usize);
    let mut img = vec![0u8; pw * ph * 3];
    let yc = a.ny / 2;
    for py in 0..ph { for px in 0..pw {
        let x = px / 6;
        let zmm = ((ph - 1 - py) as i64) * 50_000 + 25_000;
        let mut z = 0; while z + 1 < nz && a.zc[z] + a.dz[z] / 2 < zmm { z += 1 }
        let i = a.ci(x, yc, z);
        let c = if a.solid[i] { [90, 70, 50] } else {
            let w = (a.w[a.wi(x, yc, z)] + a.w[a.wi(x, yc, z + 1)]) / 2;
            let v = (w.abs() * 255 / 3_000).min(255) as u8;
            if w > 0 { [255, 255 - v, 255 - v] } else { [255 - v, 255 - v, 255] }
        };
        let o = (py * pw + px) * 3;
        img[o..o + 3].copy_from_slice(&c);
    }}
    let mut out = format!("P6 {pw} {ph} 255\n").into_bytes();
    out.extend(img);
    std::fs::write(format!("{dir}/f{k:04}.ppm"), out).unwrap();
}

fn ridge(args: &[String]) {
    let hours: i64 = arg(args, "--hours").map(|v| v.parse().unwrap()).unwrap_or(3);
    let relax: usize = arg(args, "--relax").map(|v| v.parse().unwrap()).unwrap_or(4);
    let mom2 = !args.iter().any(|a| a == "--mom1");
    let frames = arg(args, "--frames");
    if let Some(d) = &frames { std::fs::create_dir_all(d).unwrap() }
    println!("## Wind over a hill (open sides), {hours} h\n");
    println!("26.2 km × 6.6 km at 409.6 m columns, 24 stretched levels; a bell-shaped hill 1 km high, half-width 3 km, at x = 8.2 km, in stepped solid cells; stable air (3 K/km); wind 10 m/s at every level entering through the open sides. Books (air, energy, water: in − out − change) exact every step.\n");
    println!("| setting | iters/step | solve ns/cell-step | rest ns/cell-step | w on the centre plane (m/s) | w at 3 km, 4.3–8.0 km past the crest (m/s) | worst air surplus (ppm) | w vs tight: RMS / max (mm/s) |");
    println!("|---|---|---|---|---|---|---|---|");
    let configs: Vec<(&str, Solver, i64, Option<u32>, bool)> = vec![
        ("MG to 1 ppm (reference)", Solver::Mg { pre: 1, post: 1 }, 1_000, None, true),
        ("MG to 0.1 %", Solver::Mg { pre: 1, post: 1 }, 1_000_000, None, true),
        ("**MG to 0.1 %, at most 8 cycles (recommended)**", Solver::Mg { pre: 1, post: 1 }, 1_000_000, Some(u32::MAX), true),
        ("MG to 1 %", Solver::Mg { pre: 1, post: 1 }, 10_000_000, None, true),
        ("MG, 1 V-cycle a step", Solver::Mg { pre: 1, post: 1 }, 0, Some(1), true),
        ("SOR to 0.1 %", Solver::Sor { omega_q16: 124_518 }, 1_000_000, None, true),
        ("SOR to 1 ppm", Solver::Sor { omega_q16: 124_518 }, 1_000, None, true),
        ("PCG to 0.1 %", Solver::Pcg, 1_000_000, None, true),
    ];
    let mut reference: Option<Vec<i64>> = None;
    std::panic::set_hook(Box::new(|_| {}));
    for (k, (name, s, tol, fixed, warm)) in configs.into_iter().enumerate() {
        let fr = if k == 0 { frames.clone() } else { None };
        let (fixed, cap) = if fixed == Some(u32::MAX) { (None, 8) } else { (fixed, 2_000) };
        match std::panic::catch_unwind(|| ridge_run(s, tol, fixed, warm, hours, fr.as_deref(), cap, relax, mom2)) {
            Ok(r) => {
                let diff = match &reference { None => "–".into(), Some(t) => {
                    let rms = (t.iter().zip(&r.w).map(|(a, b)| ((a - b) as f64).powi(2)).sum::<f64>() / t.len() as f64).sqrt();
                    format!("{rms:.0} / {}", t.iter().zip(&r.w).map(|(a, b)| (a - b).abs()).max().unwrap())
                }};
                println!("| {name} | {} | {diff} |", r.line);
                if reference.is_none() { reference = Some(r.w) }
            }
            Err(e) => println!("| {name} | fails: {} | | | | | | |", e.downcast_ref::<String>().cloned().unwrap_or_default()),
        }
    }
}

/// The hill (MG to 1 ppm) without and with the relaxation zone at the open
/// sides, each against a reference whose inflow edge is 32 columns
/// (13.1 km) further upstream: w near the inflow edge and inside.
fn edge(args: &[String]) {
    let hours: i64 = arg(args, "--hours").map(|v| v.parse().unwrap()).unwrap_or(3);
    let zones: Vec<usize> = arg(args, "--relax").unwrap_or("4".into()).split(',').map(|v| v.parse().unwrap()).collect();
    // Frames: DIR/0 without a zone, DIR/1 with the first zone listed.
    let frames = arg(args, "--frames");
    let fdir = |k: usize| frames.as_ref().map(|d| { let p = format!("{d}/{k}"); std::fs::create_dir_all(&p).unwrap(); p });
    let mg = Solver::Mg { pre: 1, post: 1 };
    let ext = 32usize;
    let far = ridge_ext(mg, 1_000, None, true, hours, None, 2_000, 0, true, ext);
    let mut runs: Vec<(String, RidgeRun)> = vec![
        ("no zone, first-order momentum (WO7)".into(), ridge_run(mg, 1_000, None, true, hours, None, 2_000, 0, false)),
        ("no zone".into(), ridge_run(mg, 1_000, None, true, hours, fdir(0).as_deref(), 2_000, 0, true)),
    ];
    for (j, &z) in zones.iter().enumerate() {
        runs.push((format!("{z}-column zone"), ridge_run(mg, 1_000, None, true, hours, if j == 0 { fdir(1) } else { None }.as_deref(), 2_000, z, true)));
    }
    let (nx, ny, nz) = (64usize, 16usize, 24usize);
    let fx = nx + ext;
    // RMS and max of (run − reference) over columns xs (all rows, all levels), mm/s.
    let cmp = |r: &RidgeRun, xs: std::ops::Range<usize>| -> (f64, i64, i64, i64) {
        let (mut s2, mut n, mut mx, mut wr, mut wf) = (0f64, 0f64, 0i64, 0i64, 0i64);
        for y in 0..ny { for x in xs.clone() { for z in 0..nz {
            let (a, b) = (r.wc[(y * nx + x) * nz + z], far.wc[(y * fx + x + ext) * nz + z]);
            s2 += ((a - b) as f64).powi(2); n += 1.0; mx = mx.max((a - b).abs()); wr = wr.max(a.abs()); wf = wf.max(b.abs());
        }}}
        ((s2 / n).sqrt(), mx, wr, wf)
    };
    println!("## The hill's open edges, {hours} h (MG to 1 ppm)\n");
    println!("The hill as in `ridge`, its inflow edge 8.2 km upstream of the crest. Reference: the same hill with the inflow edge 32 columns (13.1 km) further upstream, no zone (its own edge stays calm: max |w| {:.2} m/s in its first 4 columns). Compared over the same ground: w at cell centres, every row and level, at the end. Inflow: the first 4 columns; interior: columns 4–59. max |w| ≥ 1 km: over the last hour, above the terrain steps.\n", (0..ny).flat_map(|y| (0..4).flat_map(move |x| (0..nz).map(move |z| (y * fx + x) * nz + z))).map(|i| far.wc[i].abs()).max().unwrap() as f64 / 1000.0);
    println!("| setting | inflow: max |w| (m/s) | inflow: reference there | inflow vs reference: RMS / max (mm/s) | inflow max |w| ≥ 1 km (m/s) | interior vs reference: RMS / max (mm/s) | interior w, centre plane (m/s) | w at 3 km, 4.3–8.0 km past the crest (m/s) |");
    println!("|---|---|---|---|---|---|---|---|");
    let wf: Vec<i64> = (4 + ext..nx - 4 + ext).flat_map(|x| (0..nz).map(move |z| x * nz + z)).map(|i| far.w[i]).collect();
    println!("| reference (edge 13.1 km further) | | | | | | {:.2}…{:.2} | {} |", *wf.iter().min().unwrap() as f64 / 1000.0, *wf.iter().max().unwrap() as f64 / 1000.0, far.line.split(" | ").nth(4).unwrap_or(""));
    for (name, r) in &runs {
        let (ri, mi, wi, wfi) = cmp(r, 0..4);
        let (rn, mn, _, _) = cmp(r, 4..nx - 4);
        let w: Vec<i64> = (4..nx - 4).flat_map(|x| (0..nz).map(move |z| x * nz + z)).map(|i| r.w[i]).collect();
        let lee = r.line.split(" | ").nth(4).unwrap_or("");
        println!("| {name} | {:.2} | {:.2} | {ri:.0} / {mi} | {:.2} | {rn:.0} / {mn} | {:.2}…{:.2} | {lee} |", wi as f64 / 1000.0, wfi as f64 / 1000.0, r.edge[0][0] as f64 / 1000.0, *w.iter().min().unwrap() as f64 / 1000.0, *w.iter().max().unwrap() as f64 / 1000.0);
    }
}
