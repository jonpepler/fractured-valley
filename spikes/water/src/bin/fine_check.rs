//! Work order 12, item 4: where a derived 6.4 m grid's storage departs from
//! the 1.6 m engine's, at steady rain.
//!
//! A patch of the generated valley, its 40 cm ground filled to spill (no
//! hollows: lakes and small hollows are handled apart from the conveyance).
//! In steady rain (the ladder's rung K, so the derivation's prediction is read
//! off its ladder), each grid runs from dry until its outflow matches the
//! rain, then its storage is time-averaged over 10 minutes:
//! - the 1.6 m engine (the reference's grid), against the derivation's fine
//!   steady storage (`Fine::v`, plus each cell's water below its first-pass
//!   level);
//! - the 6.4 m grid with floor sills and derived tables, against the 1.6 m engine.
//! Per 6.4 m block, interior blocks only (map-edge columns have no table).
//!
//! `fine_check [--seed S] [--steep] [--x0 CELLS] [--y0 CELLS] [--side SAMPLES] [--rate K] [--minutes M] [--cap MS] [--raw]`

use water::subgrid::{steady_level, Fine};
use water::terrain::{fill_to_spill, generator, generator_with, sample, steep_params};
use water::{Grid, Open};

/// Runs `g` in rain from its state, and a no-rain twin from the same state;
/// returns the rain's own storage per column (wet − dry), averaged over the last 10 minutes.
fn run(g: &mut Grid, rain: i64, minutes: i64, cap: i64, name: &str) -> Vec<i64> {
    let mut dry = g.clone();
    let step = |g: &mut Grid, ms: i64| { let mut left = ms; while left > 0 { let dt = g.cfl_ms().min(cap).min(left); g.rain(rain, dt); g.step(dt); left -= dt } };
    let step_dry = |g: &mut Grid, ms: i64| { let mut left = ms; while left > 0 { let dt = g.cfl_ms().min(cap).min(left); g.step(dt); left -= dt } };
    for t in 0..minutes - 10 {
        let o = g.books.outflow;
        step(g, 60_000);
        step_dry(&mut dry, 60_000);
        if t % 10 == 9 { eprintln!("{name} minute {}: outflow {:.3} of the rain", t + 1, (g.books.outflow - o) as f64 * (t + 1) as f64 / g.books.rain as f64) }
    }
    let mut mean = vec![0i128; g.m.len()];
    for _ in 0..600 { step(g, 1_000); step_dry(&mut dry, 1_000); for (c, a) in mean.iter_mut().enumerate() { *a += g.m[c] as i128 - dry.m[c] as i128 } }
    mean.iter().map(|a| (a / 600) as i64).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |k: &str| args.iter().position(|a| a == k).map(|i| args[i + 1].parse::<i64>().unwrap());
    let seed = arg("--seed").unwrap_or(3) as u64;
    let steep = args.iter().any(|a| a == "--steep");
    let n = arg("--side").unwrap_or(640) as usize;
    let (x0, y0) = (arg("--x0").unwrap_or(0), arg("--y0").unwrap_or(0));
    let k = arg("--rate").unwrap_or(9) as usize;
    let minutes = arg("--minutes").unwrap_or(60);
    let cap = arg("--cap").unwrap_or(140);
    let raw = args.iter().any(|a| a == "--raw");
    let gen = if steep { generator_with(seed, steep_params()) } else { generator(seed) };
    let lat = sample(&gen, x0, y0, n, 4);
    // `--raw`: the real ground, its hollows filled with water to their spill at
    // the start (both runs), so the rain's own storage is water in transit.
    // `--fine-on-filled`: the derivation's fine storage from the filled ground.
    let filled = fill_to_spill(&lat.ground, n);
    let ground = if raw { lat.ground.clone() } else { filled.clone() };
    let fine = Fine::new(if args.iter().any(|a| a == "--fine-on-filled") { &filled } else { &ground }, n, 400, 4, 4, 35);
    let hollow = |s: usize| -> Vec<i64> { let cn = n / s; (0..cn * cn).map(|c| { let (i, j) = (c % cn, c / cn); let mut v = 0; for yy in 0..s { for xx in 0..s { let p = (j * s + yy) * n + i * s + xx; v += (filled[p] - lat.ground[p]) * 160_000 } } v }).collect() };
    let rain = fine.rates[k];
    let m = n / 4;
    let open = Open { x0: true, x1: true, y0: true, y1: true };

    // `--coarse-s S`: coarse columns of S×S samples (16: 6.4 m, 64: 25.6 m); `--graded`: graded stage curves.
    let s = arg("--coarse-s").unwrap_or(16) as usize;
    let graded = args.iter().any(|a| a == "--graded");
    let cn = n / s;
    if let Some(st) = arg("--storm") {
        // A storm of `st` minutes at the rung's rate from the start state, then 30
        // minutes' draining: each grid's outflow less its no-rain twin's.
        let hydro = |g: &mut Grid, cap: i64| -> Vec<f64> {
            let mut dry = g.clone();
            let mut h = vec![];
            for t in 0..st + 30 {
                let (o, od) = (g.books.outflow, dry.books.outflow);
                let r = if t < st { rain } else { 0 };
                let mut left = 60_000;
                while left > 0 { let dt = g.cfl_ms().min(cap).min(left); if r > 0 { g.rain(r, dt) } g.step(dt); left -= dt }
                let mut left = 60_000;
                while left > 0 { let dt = dry.cfl_ms().min(cap).min(left); dry.step(dt); left -= dt }
                h.push(((g.books.outflow - o) - (dry.books.outflow - od)) as f64 / 1e12);
            }
            h
        };
        let mut g = Grid::from_samples(m, m, 4, &ground, 1_600, 16, 4);
        g.open = open;
        if raw { g.m.copy_from_slice(&hollow(4)) }
        let mut c = (if graded { Grid::from_samples_graded(cn, cn, s, &ground, 400 * s as i64, 16, 16) } else { Grid::from_samples(cn, cn, s, &ground, 400 * s as i64, 16, 16) }).with_floor_sills();
        let tab = fine.tables(&c, &ground, n, s, 4);
        if !args.iter().any(|a| a == "--no-tables") { c = c.with_subgrid(tab) }
        c.open = open;
        if raw { c.m.copy_from_slice(&hollow(s)) }
        let (hf, hc) = (hydro(&mut g, cap), hydro(&mut c, i64::MAX));
        let st = st as usize;
        let sum = |h: &[f64], a: usize, b: usize| h[a..b].iter().sum::<f64>();
        println!("storm {st} min: 6.4 m against 1.6 m: storm 2nd half {:+.1} %, draining {:+.1} %", 100.0 * (sum(&hc, st / 2, st) / sum(&hf, st / 2, st) - 1.0), 100.0 * (sum(&hc, st, st + 30) / sum(&hf, st, st + 30) - 1.0));
        println!("1.6 m: {}", hf.iter().map(|v| format!("{v:.1}")).collect::<Vec<_>>().join(" "));
        println!("6.4 m: {}", hc.iter().map(|v| format!("{v:.1}")).collect::<Vec<_>>().join(" "));
        return;
    }
    // The 1.6 m engine.
    let mut g = Grid::from_samples(m, m, 4, &ground, 1_600, 16, 4);
    g.open = open;
    if raw { g.m.copy_from_slice(&hollow(4)) }
    let fm = run(&mut g, rain, minutes, cap, "1.6 m");
    // The derivation's fine prediction: each cell's water below its first-pass level, plus its live storage.
    let area_s = g.strip_area();
    // The rain's own storage also fills each cell up to its first-pass level
    // where the start (hollows at their spill) doesn't already.
    let pre = if raw { hollow(4) } else { vec![0; m * m] };
    let pred: Vec<i64> = (0..m * m).map(|c| { let (l0, _) = steady_level(&fine.g, c, &fine.r.outs[c], 1, 35); (fine.g.cells[c].wet(l0).1 * area_s - pre[c]).max(0) + fine.v[c][k] }).collect();

    // The derived 6.4 m grid.
    let mut c = (if graded { Grid::from_samples_graded(cn, cn, s, &ground, 400 * s as i64, 16, 16) } else { Grid::from_samples(cn, cn, s, &ground, 400 * s as i64, 16, 16) }).with_floor_sills();
    let tab = fine.tables(&c, &ground, n, s, 4);
    c = c.with_subgrid(tab);
    c.open = open;
    if raw { c.m.copy_from_slice(&hollow(s)) }
    let cm = run(&mut c, rain, minutes, i64::MAX, "coarse");

    let b = s / 4;
    let (mut se, mut sp, mut sc) = (0f64, 0f64, 0f64);
    let (mut ef, mut ec) = (vec![], vec![]);
    for bj in 1..cn - 1 { for bi in 1..cn - 1 {
        let (mut e, mut p) = (0f64, 0f64);
        for yy in 0..b { for xx in 0..b { let f = (bj * b + yy) * m + bi * b + xx; e += fm[f] as f64; p += pred[f] as f64 } }
        let cc = cm[bj * cn + bi] as f64;
        se += e; sp += p; sc += cc;
        ef.push(e / p - 1.0); ec.push(cc / e - 1.0);
    }}
    // By the flow through each block (its fine cells' contributing area leaving
    // the block, as the derivation routes it), in five classes of equal count.
    {
        let (acc, _) = fine.r.accumulate();
        let mut blocks: Vec<(i64, f64, f64, f64)> = vec![];
        for bj in 1..cn - 1 { for bi in 1..cn - 1 {
            let (mut e, mut p, mut a) = (0f64, 0f64, 0i64);
            for yy in 0..b { for xx in 0..b { let f = (bj * b + yy) * m + bi * b + xx; e += fm[f] as f64; p += pred[f] as f64; a = a.max(acc[f]) } }
            blocks.push((a, e, p, cm[bj * cn + bi] as f64));
        }}
        blocks.sort_by_key(|x| x.0);
        let k5 = blocks.len() / 5;
        println!("| blocks by their largest fine cell's contributing area | cells (median) | 1.6 m engine, m³ | fine derivation, m³ | 6.4 m derived, m³ | 6.4 m against 1.6 m |");
        println!("|---|---|---|---|---|---|");
        for q5 in 0..5 {
            let sl = &blocks[q5 * k5..if q5 == 4 { blocks.len() } else { (q5 + 1) * k5 }];
            let (e, p, c): (f64, f64, f64) = sl.iter().fold((0.0, 0.0, 0.0), |s, x| (s.0 + x.1, s.1 + x.2, s.2 + x.3));
            println!("| class {} | {:.0} | {:.2} | {:.2} | {:.2} | {:+.1} % |", q5 + 1, sl[sl.len() / 2].0 as f64 / (1u64 << 20) as f64, e / 1e12, p / 1e12, c / 1e12, 100.0 * (c / e - 1.0));
        }
    }
    let q = |v: &mut Vec<f64>| { v.sort_by(|a, b| a.partial_cmp(b).unwrap()); let f = |p: f64| 100.0 * v[((v.len() - 1) as f64 * p) as usize]; format!("p10 {:+.0} %, median {:+.0} %, p90 {:+.0} %", f(0.1), f(0.5), f(0.9)) };
    println!("seed {seed}{}, patch at ({x0}, {y0}) cells, {:.0} m square{}, rain {:.1} mm/h, 1.6 m step ≤ {cap} ms", if steep { " steep" } else { "" }, n as f64 * 0.4, if raw { "" } else { ", ground filled to spill" }, rain as f64 / 1e3);
    println!("interior 6.4 m blocks, storage at steady rain: 1.6 m engine {:.2} m³, fine derivation {:.2} m³ ({:+.1} %); 6.4 m derived {:.2} m³ ({:+.1} % against the 1.6 m engine)", se / 1e12, sp / 1e12, 100.0 * (se / sp - 1.0), sc / 1e12, 100.0 * (sc / se - 1.0));
    println!("per block, 1.6 m engine against the fine derivation: {}", q(&mut ef));
    println!("per block, 6.4 m derived against the 1.6 m engine: {}", q(&mut ec));
}
