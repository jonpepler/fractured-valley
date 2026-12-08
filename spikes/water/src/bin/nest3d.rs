//! Work order 9: a 102.4 m patch nested two-way in the 409.6 m air levels.
//!
//! `cargo run --release --bin nest3d -- bench [--n 32] [--patch 16] [--steps 30]`
//!   A field of warm bubbles in wind (open sides, 3 K/km), the patch in the
//!   middle: solve iterations and ns per cell-step for the two-way (FAC)
//!   composite solve against the one-way patches, and the coarse level's
//!   cost at the fine dt against its own.
//! `cargo run --release --bin nest3d -- moist [--secs 1800] [--frames DIR]`
//!   Work order 10, item 2: a warm, moist bubble on the patch's west edge
//!   under Weisman & Klemp's (1982) sounding (closed sides): cloud and rain
//!   form on both levels and cross the interface. Books checked every step
//!   (air; water + landed; energy + buoyancy's work + landed); frames show
//!   cloud (white) and rain (blue) on the x–z cut through the bubble.
//! `cargo run --release --bin nest3d -- straddle [--secs 600] [--frames DIR]`
//!   A warm bubble centred on the patch's west edge (closed sides, neutral):
//!   w max, θ′ max and the jumps across the interface, two-way against
//!   one-way; with `--frames`, PPM frames of θ′ on the x–z cut through the
//!   bubble, one directory per coupling (0 two-way, 1 one-way from coarse ψ,
//!   2 one-way ψ = 0).

use std::time::Instant;
use water::air3d::{stretched_levels, Air};
use water::nest3d::{Coupling, Nest, R};
use water::press3d::Solver;

const DX: i64 = 409_600;

fn arg(args: &[String], k: &str) -> Option<String> { args.iter().position(|a| a == k).map(|i| args[i + 1].clone()) }

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("bench") => bench(&args),
        Some("straddle") => straddle(&args),
        Some("moist") => moist(&args),
        _ => eprintln!("usage: nest3d bench|straddle|moist [--frames DIR]"),
    }
}

/// convective_at's bubble field (409.6 m version: 4 km lattice), physical
/// coordinates, so both levels get the same bubbles.
fn bubbles(span: i64) -> Vec<(i64, i64, i64)> {
    let mut v = vec![];
    let mut k = 0u64;
    let sp = 4_000_000;
    let mut yc = sp / 2;
    while yc < span {
        let mut xc = sp / 2;
        while xc < span {
            let h = (k.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03).rotate_left(17);
            let amp = 1_000 + (h % 1_000) as i64;
            let ox = ((h >> 12) % 1_000_001) as i64 - 500_000;
            let oy = ((h >> 32) % 1_000_001) as i64 - 500_000;
            v.push((xc + ox, yc + oy, amp));
            k += 1;
            xc += sp;
        }
        yc += sp;
    }
    v
}

fn bench(args: &[String]) {
    let n: usize = arg(args, "--n").map(|v| v.parse().unwrap()).unwrap_or(32);
    let p: usize = arg(args, "--patch").map(|v| v.parse().unwrap()).unwrap_or(16);
    let steps: usize = arg(args, "--steps").map(|v| v.parse().unwrap()).unwrap_or(30);
    let x0 = (n - p) / 2;
    println!("## Nested patch: {n}² coarse columns at 409.6 m ({:.1} km square, 24 levels), patch {p}² coarse columns = {}² × 96 at 102.4 m ({:.1} km square); open sides, wind 5 m/s, 3 K/km, warm bubbles on a 4 km lattice; tolerance 0.1 % of a cell's air per step, cap 8; {steps} steps at the fine Courant dt (≤ 4 s); one thread.\n", n as f64 * 0.4096, p * R, p as f64 * 0.4096);
    println!("| coupling | iters/step (max) | fine V-cycles/step | coarse V-cycles/step | steps at cap | solve ns per fine cell-step | step ns per composite cell-step | books |");
    println!("|---|---|---|---|---|---|---|---|");
    let mut dts = vec![];
    let only: Option<usize> = arg(args, "--only").map(|v| v.parse().unwrap());
    let verbose = args.iter().any(|a| a == "--verbose");
    for (j, coupling) in [Coupling::TwoWay, Coupling::OneWayCoarse, Coupling::OneWayZero].into_iter().enumerate() {
        if only.is_some_and(|o| o != j) { continue }
        let mut nest = Nest::new(n, n, DX, stretched_levels(), true, 3_000, x0, x0, p, p, 1_000_000, coupling);
        if let Some(c) = arg(args, "--cap") { nest.cap = c.parse().unwrap() }
        for z in 0..nest.c.nz { nest.c.wind[z] = 5_000 }
        for (xc, yc, amp) in bubbles(n as i64 * DX) { nest.bubble(xc, yc, 1_000_000, 1_500_000, 1_000_000, amp) }
        let (m0, e0, w0) = nest.totals();
        let mut maxit = 0;
        let mut t = 0i64;
        for _ in 0..steps {
            let dt = nest.max_dt(4_000);
            let st = nest.step(dt);
            t += dt;
            maxit = maxit.max(st.iters);
            if verbose {
                let mc = (0..nest.c.m.len()).map(|i| nest.c.m[i] as f64 / nest.c.m0[i] as f64).fold(f64::MAX, f64::min);
                let mf = (0..nest.f.m.len()).map(|i| nest.f.m[i] as f64 / nest.f.m0[i] as f64).fold(f64::MAX, f64::min);
                let (wm, th) = nest.extremes();
                let pc = nest.c.psi.iter().map(|v| v.abs()).max().unwrap(); let pf = nest.f.psi.iter().map(|v| v.abs()).max().unwrap();
                eprintln!("t {t} dt {dt} psi_c {pc:e} psi_f {pf:e} {:?} min m/m0 coarse {mc:.4} fine {mf:.4} wmax {wm} thmax {th} surplus {:?}", st, nest.surplus_ppm());
            }
            let (m, e, w) = nest.totals();
            let b = nest.c.books;
            assert_eq!((m + b.m_out - b.m_in, e + b.e_out - b.e_in, w + b.q_out - b.q_in), (m0, e0, w0));
        }
        dts.push(t);
        let s = nest.steps as f64;
        let fine = nest.f.m.len() as f64;
        let comp = nest.composite_cells() as f64;
        println!("| {} | {:.2} ({maxit}) | {:.2} | {:.2} | {} | {:.0} | {:.0} | exact |", coupling.name(), nest.iters_total as f64 / s, nest.fine_cycles_total as f64 / s, nest.coarse_cycles_total as f64 / s, nest.unconverged, nest.ns_solve as f64 / s / fine, nest.ns_total as f64 / s / comp);
        eprintln!("done {}", coupling.name());
    }
    // The cost of one dt: the coarse level alone at the fine dt and at its own.
    println!("\nThe coarse level alone (same field, no patch), per coarse cell-step, over the same simulated time ({:.0} s):\n", dts[0] as f64 / 1000.0);
    println!("| dt | steps | ns per coarse cell-step | total ms |");
    println!("|---|---|---|---|");
    for (label, dtmax) in [("fine Courant (≤ 4 s)", 4_000i64), ("its own (≤ 15 s)", 15_000)] {
        let nz = stretched_levels().len();
        let mut a = Air::new(n, n, DX, stretched_levels(), vec![false; n * n * nz], true, 3_000, Solver::Mg { pre: 1, post: 1 }, 1_000_000);
        a.max_iters = 8;
        for z in 0..nz { a.wind[z] = 5_000 }
        for (xc, yc, amp) in bubbles(n as i64 * DX) { a.bubble(xc, yc, 1_000_000, 1_500_000, 1_000_000, amp) }
        let t0 = Instant::now();
        let mut t = 0;
        while t < dts[0] { let dt = a.max_dt(dtmax).min(dts[0] - t); a.step(dt); t += dt }
        let ns = t0.elapsed().as_nanos() as f64;
        println!("| {label} | {} | {:.0} | {:.1} |", a.steps, ns / a.steps as f64 / (n * n * nz) as f64, ns / 1e6);
    }
}

fn straddle(args: &[String]) {
    let secs: i64 = arg(args, "--secs").map(|v| v.parse().unwrap()).unwrap_or(600);
    let frames = arg(args, "--frames");
    let (nx, ny, x0, y0, pw, ph) = (24usize, 16usize, 8usize, 4usize, 8usize, 8usize);
    println!("## A warm bubble across the interface: {nx}×{ny} coarse columns (409.6 m), patch {pw}×{ph} columns at ({x0}, {y0}) = {}×{}×96 at 102.4 m; closed sides, neutral; bubble 2 K, radius 1 km, centre 1.5 km up on the patch's west edge; {secs} s.\n", pw * R, ph * R);
    println!("Jumps: max over coarse–fine faces of |coarse cell − mean of the 16 fine cells across the face| (θ′), and of |coarse w − mean fine w| at the same height along the edge; for scale, the largest jump between two uncovered coarse neighbours. `run max` = the largest over all steps.\n");
    println!("| coupling | w max m/s (run) | θ′ max K (end) | θ′ jump at interface K (run max) | coarse–coarse θ′ jump K | w jump at interface m/s (run max) | coarse–coarse w jump m/s | iters/step | steps at cap | solve ns per fine cell-step | air surplus next to the patch ppm (run max) | in the patch ppm (run max) |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|");
    for (j, coupling) in [Coupling::TwoWay, Coupling::OneWayCoarse, Coupling::OneWayZero].into_iter().enumerate() {
        let mut n = Nest::new(nx, ny, DX, stretched_levels(), false, 0, x0, y0, pw, ph, 1_000_000, coupling);
        n.bubble(x0 as i64 * DX, (y0 + ph / 2) as i64 * DX, 1_500_000, 1_000_000, 1_000_000, 2_000);
        let (m0, e0, w0) = n.totals();
        let dir = frames.as_ref().map(|d| { let p = format!("{d}/{j}"); std::fs::create_dir_all(&p).unwrap(); p });
        let mut next = 0i64;
        let (mut wmax, mut thmax, mut jt_max, mut jw_max) = (0i64, 0i64, 0i64, 0i64);
        let (mut sc_max, mut sf_max) = (0f64, 0f64);
        let mut t = 0i64;
        let yrow = (ph / 2) * R; // fine row on the bubble's centre
        if let Some(d) = &dir { frame(d, &n, yrow, 0); next = 1 }
        while t < secs * 1000 {
            let dt = n.max_dt(4_000).min(secs * 1000 - t);
            n.step(dt);
            t += dt;
            assert_eq!(n.totals(), (m0, e0, w0), "books at t = {t} ms");
            let (w, th) = n.extremes();
            wmax = wmax.max(w);
            thmax = th;
            let (jt, jw, _, _) = n.interface_jumps();
            jt_max = jt_max.max(jt);
            jw_max = jw_max.max(jw);
            let (sc, sf) = n.surplus_ppm();
            sc_max = sc_max.max(sc);
            sf_max = sf_max.max(sf);
            if let Some(d) = &dir { while t >= next * 10_000 { frame(d, &n, yrow, next as usize); next += 1 } }
        }
        let (jt, jw, rt, rw) = n.interface_jumps();
        let s = n.steps as f64;
        println!("| {} | {:.2} | {:.3} | {:.3} ({:.3}) | {:.3} | {:.2} ({:.2}) | {:.2} | {:.2} | {} | {:.0} | {:.0} | {:.0} |", coupling.name(), wmax as f64 / 1e3, thmax as f64 / 1e3, jt as f64 / 1e3, jt_max as f64 / 1e3, rt as f64 / 1e3, jw as f64 / 1e3, jw_max as f64 / 1e3, rw as f64 / 1e3, n.iters_total as f64 / s, n.unconverged, n.ns_solve as f64 / s / n.f.m.len() as f64, sc_max, sf_max);
    }
    println!("\nBooks exact at every step in every run.");
}

fn moist(args: &[String]) {
    let secs: i64 = arg(args, "--secs").map(|v| v.parse().unwrap()).unwrap_or(1_800);
    let frames = arg(args, "--frames");
    let (nx, ny, x0, y0, pw, ph) = (16usize, 12usize, 6usize, 4usize, 4usize, 4usize);
    let th = |z: f64| { let z = z / 1e6; 300.0 + 43.0 * (z / 12.0).min(1.0).powf(1.25) };
    let rh = |z: f64| { let z = z / 1e6; (1.0 - 0.75 * (z / 12.0).min(1.0).powf(1.25)).max(0.25) };
    let mut n = Nest::new_sounding(nx, ny, DX, stretched_levels(), false, &th, x0, y0, pw, ph, 1_000_000, Coupling::TwoWay);
    n.add_moisture(&rh, 14_000_000);
    n.bubble(x0 as i64 * DX, (y0 + ph / 2) as i64 * DX, 1_000_000, 1_500_000, 1_000_000, 3_000);
    println!("## A moist bubble across the interface (WO10 item 2): {nx}×{ny} coarse columns (409.6 m), patch {pw}×{ph} columns at ({x0}, {y0}) = {}×{}×96 at 102.4 m; closed sides; Weisman & Klemp (1982) sounding, q_v ≤ 14 g/kg; bubble 3 K, radius 1.5 km, 1 km up, centred on the patch's west edge; {secs} s.
", pw * R, ph * R);
    let (m0, e0, w0) = n.totals();
    let dir = frames.as_ref().map(|d| { std::fs::create_dir_all(d).unwrap(); d.clone() });
    let yrow = (ph / 2) * R;
    let mut t = 0i64;
    let mut next = 0i64;
    let mut fnext = 0i64;
    let (mut cf, mut cc) = (0i128, 0i128);
    let wall = Instant::now();
    while t < secs * 1000 {
        let dt = n.max_dt(4_000).min(secs * 1000 - t);
        n.step(dt);
        t += dt;
        let (m, e, w) = n.totals();
        let (lm, le) = n.landed();
        assert_eq!(m, m0, "air at t = {t} ms");
        assert_eq!(w + lm, w0, "water at t = {t} ms");
        assert_eq!(e + le, e0, "energy at t = {t} ms");
        for a in [&n.c, &n.f] { assert!(a.m.iter().all(|&v| v > 0) && a.q.iter().chain(&a.qc).chain(&a.qr).all(|&v| v >= 0), "negative at t = {t} ms") }
        cf = cf.max(n.f.qc.iter().map(|&v| v as i128).sum());
        cc = cc.max((0..n.c.m.len()).filter(|&i| !n.is_covered(i)).map(|i| n.c.qc[i] as i128).sum());
        if t >= next * 60_000 {
            let (wm, _) = n.extremes();
            println!("t {:>4} s  w max {:5.1} m/s  cloud: patch {:7.1} t, coarse {:7.1} t  rain aloft {:7.1} t  landed {:7.1} t  water across the interface (net into the patch) {:8.1} t",
                t / 1000, wm as f64 / 1e3, n.f.qc.iter().sum::<i64>() as f64 / 1e12, (0..n.c.m.len()).filter(|&i| !n.is_covered(i)).map(|i| n.c.qc[i]).sum::<i64>() as f64 / 1e12,
                (n.f.qr.iter().sum::<i64>() + (0..n.c.m.len()).filter(|&i| !n.is_covered(i)).map(|i| n.c.qr[i]).sum::<i64>()) as f64 / 1e12, lm as f64 / 1e12, n.cross_c[2] as f64 / 1e12);
            next += 1;
        }
        if let Some(d) = &dir { while t >= fnext * 20_000 { moist_frame(d, &n, yrow, fnext as usize); fnext += 1 } }
    }
    let s = n.steps as f64;
    println!("
done: {} steps, {:.0} ns per composite cell-step ({:.0} solve), {:.2} FAC iterations per step; peak cloud: patch {:.1} t, coarse {:.1} t; books exact at every step (air; water + landed; energy + work + landed).",
        n.steps, n.ns_total as f64 / s / n.composite_cells() as f64, n.ns_solve as f64 / s / n.composite_cells() as f64, n.iters_total as f64 / s, cf as f64 / 1e12, cc as f64 / 1e12);
    let _ = wall;
}

/// Cloud (white) and precipitation (blue) on the x–z cut through fine row
/// `yf_patch` of the patch (coarse columns outside it), sky blue behind;
/// 3 px per 102.4 m column, 1 px per 25 m up to 10 km; patch edges dotted.
fn moist_frame(dir: &str, n: &Nest, yf_patch: usize, k: usize) {
    let px = 3usize;
    let cols = n.c.nx * R;
    let (pw, ph) = (cols * px, 400usize);
    let mut img = vec![0u8; pw * ph * 3];
    let yf = n.y0 * R + yf_patch;
    let (e0, e1) = (n.x0 * R * px, (n.x0 + n.pw) * R * px);
    let cell = |xf: usize, zmm: i64| -> (f64, f64) {
        let (xc, yc) = (xf / R, yf / R);
        let pick = |a: &Air, i: usize| (a.qc[i] as f64 / a.m[i].max(1) as f64 * 1e3, a.qr[i] as f64 / a.m[i].max(1) as f64 * 1e3);
        if n.covered[yc * n.c.nx + xc] {
            let mut z = 0; while z + 1 < n.f.nz && n.f.zc[z] + n.f.dz[z] / 2 < zmm { z += 1 }
            pick(&n.f, n.f.ci(xf - n.x0 * R, yf - n.y0 * R, z))
        } else {
            let mut z = 0; while z + 1 < n.c.nz && n.c.zc[z] + n.c.dz[z] / 2 < zmm { z += 1 }
            pick(&n.c, n.c.ci(xc, yc, z))
        }
    };
    for py in 0..ph { for x in 0..pw {
        let zmm = ((ph - 1 - py) as i64) * 25_000 + 12_500;
        let (qc, qr) = cell(x / px, zmm);
        let cl = (qc / 0.5).min(1.0).sqrt();
        let pr = (qr / 1.0).min(1.0).sqrt();
        let mut c = [0.0f64; 3];
        for i in 0..3 { c[i] = [105.0, 150.0, 215.0][i] * (1.0 - cl) + 250.0 * cl }
        for i in 0..3 { c[i] = c[i] * (1.0 - 0.75 * pr) + [40.0, 70.0, 170.0][i] * 0.75 * pr }
        let mut c = [c[0] as u8, c[1] as u8, c[2] as u8];
        if (x == e0 || x == e1) && py % 4 < 2 { c = [110, 110, 110] }
        let o = (py * pw + x) * 3;
        img[o..o + 3].copy_from_slice(&c);
    }}
    let mut out = format!("P6 {pw} {ph} 255\n").into_bytes();
    out.extend(img);
    std::fs::write(format!("{dir}/f{k:04}.ppm"), out).unwrap();
}

/// θ′ on the x–z cut through fine row `yf` of the patch (coarse columns
/// outside it): white (0) to red (2 K), blue below 0; 3 px per 102.4 m
/// column, 1 px per 25 m up to 7.5 km; the patch edges dotted grey.
fn frame(dir: &str, n: &Nest, yf_patch: usize, k: usize) {
    let px = 3usize;
    let cols = n.c.nx * R;
    let (pw, ph) = (cols * px, 300usize);
    let mut img = vec![0u8; pw * ph * 3];
    let yf = n.y0 * R + yf_patch;
    let (e0, e1) = (n.x0 * R * px, (n.x0 + n.pw) * R * px);
    for py in 0..ph { for x0 in 0..pw {
        let zmm = ((ph - 1 - py) as i64) * 25_000 + 12_500;
        let th = n.theta_at(x0 / px, yf, zmm);
        let mut c = if th >= 0 { let v = (th * 255 / 2_000).min(255) as u8; [255, 255 - v, 255 - v] } else { let v = (-th * 255 / 300).min(255) as u8; [255 - v, 255 - v, 255] };
        if (x0 == e0 || x0 == e1) && py % 4 < 2 { c = [110, 110, 110] }
        let o = (py * pw + x0) * 3;
        img[o..o + 3].copy_from_slice(&c);
    }}
    let mut out = format!("P6 {pw} {ph} 255\n").into_bytes();
    out.extend(img);
    std::fs::write(format!("{dir}/f{k:04}.ppm"), out).unwrap();
}
