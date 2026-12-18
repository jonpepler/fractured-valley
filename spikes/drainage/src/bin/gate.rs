//! The WO16 gate on several seeds: tests 2, 3, 7 and 8, dry hollows, lake
//! sizes, plan equality, costs. Writes a markdown table to stdout.
//!   gate [SEEDS...]          (default 1..=6)
//!   gate wrap [SEEDS...]     the 8 × 8-partition wrapping world
//!   gate costs [SEEDS...]    the costs only (run on a quiet machine)
use drainage::{fill::*, gate::*, ground::*, plan::*, probe::*};
use rayon::prelude::*;
use std::sync::Arc;
use std::time::Instant;

fn hist(areas_m2: &[f64]) -> String {
    let bins = [(0.0, 1e3, "<0.001"), (1e3, 1e4, "0.001–0.01"), (1e4, 1e5, "0.01–0.1"), (1e5, 1e6, "0.1–1"), (1e6, 1e7, "1–10"), (1e7, 1e9, "≥10")];
    bins.iter().map(|&(lo, hi, l)| format!("{l}: {}", areas_m2.iter().filter(|&&a| a >= lo && a < hi).count())).collect::<Vec<_>>().join(", ")
}

fn wrap(seeds: &[u64]) {
    println!("| seed | land partitions | test 7: worst steps to sea (bound 4) | test 8 coarse, levels 0–3: cells / failures | test 8 at 102.4 m across both seams: nodes / failures | plan equal at i and i + n·4^k | lakes spilling into lower land beside them (partitions (−1..1)²): lakes / spilling / nodes |");
    println!("|---|---|---|---|---|---|---|");
    for &seed in seeds {
        let p = Plan::new(Config::wrapped(seed, 8));
        let (land, worst, fails) = continent_bound(&p, 0, 0);
        let mut cn = 0; let mut cf = 0;
        for k in 0..=3 { let (n, f) = monotone_coarse(&p, 0, 0, k); cn += n; cf += f; }
        // 102.4 m nodes around the corner where both seams cross (partition (0, 0)).
        let (n, f, _, _) = monotone_fine(&p, -128, -128, 128, 128);
        let period5 = 8i64 << 10;
        let same = (0..2000).all(|t| { let (i, j) = ((t * 37) % 512 - 256, (t * 91) % 512 - 256); p.node(i, j) == p.node(i + period5, j - period5) });
        let (ln, ls, lnodes) = lake_spills(&p, -1, -1, 2);
        println!("| {seed} | {land} | {worst}{} | {cn} / {cf} | {n} / {f} | {} | {ln} / {ls} / {lnodes} |", if fails > 0 { format!(" ({fails} over)") } else { String::new() }, if same { "yes" } else { "NO" });
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(|s| s.as_str()) == Some("wrap") {
        let seeds: Vec<u64> = if args.len() > 1 { args[1..].iter().map(|s| s.parse().unwrap()).collect() } else { (1..=6).collect() };
        wrap(&seeds);
        return;
    }
    let costs_only = args.first().map(|s| s.as_str()) == Some("costs");
    let args: Vec<String> = if costs_only { args[1..].to_vec() } else { args };
    let seeds: Vec<u64> = if args.is_empty() { (1..=6).collect() } else { args.iter().map(|s| s.parse().unwrap()).collect() };
    if !costs_only {
    println!("| seed | test 2: samples / differences | test 3: samples / differences | dry hollows ≥ 100 m³ (largest) | test 7: land partitions, worst steps (bound 4); land turned to inland sea by the bound | test 8 coarse 0–3: cells / failures | test 8 at 102.4 m: nodes / failures | pits | test 1: plan equal (orders, threads) | lakes in the 26.2 km cell (km²) | largest lake (km²) | pools in 4 km (m³): count, largest | step across cells' edges / within, levels 2, 3 (continent), 4, 5 (26.2 km cell) | lakes spilling into lower land beside them (the continent's first 4 partitions with lakes): lakes / spilling / nodes |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
    }
    let mut costs = Vec::new();
    for &seed in &seeds {
        let plan = Arc::new(Plan::new(Config::plane(seed)));
        let (sx, sy) = first_continent(&plan);
        let (ci, cj) = coastal_cell(&plan, sx, sy);
        // Costs first, on a fresh plan: the plan for every 102.4 m node of the 26.2 km cell.
        let t = Instant::now();
        for j in 0..256 { for i in 0..256 { std::hint::black_box(plan.node(ci * 256 + i, cj * 256 + j)); } }
        let plan_ms_km2 = t.elapsed().as_secs_f64() * 1e3 / 687.19;
        let g = Ground::new(plan.clone());
        let (rx, ry) = inland_river(&g, ci, cj);
        let run = |g: &Ground| { let t = Instant::now(); let mut a = 0i64; for j in 0..500 { for i in 0..2000 { a = a.wrapping_add(g.height(rx + i * 4, ry + j * 4)) } } (t.elapsed().as_nanos() as f64 / 1e6, a) };
        run(&g);
        let (h_ns, _) = run(&g);
        // Lake fill: 3 × 3 tiles (1.51 km²) on a fresh plan, all threads.
        let fresh = Ground::new(Arc::new(Plan::new(Config::plane(seed))));
        let (tx, ty) = (rx - rx.rem_euclid(TILE), ry - ry.rem_euclid(TILE));
        let t = Instant::now();
        let _ = from_tiles(&fresh, tx, ty, tx + 3 * TILE, ty + 3 * TILE);
        let fill_s_km2 = t.elapsed().as_secs_f64() / (9.0 * 0.167_772_16);
        costs.push((seed, plan_ms_km2, h_ns, fill_s_km2));
        if costs_only { continue }
        // Test 1: the same nodes through another order on another thread pool, fresh.
        let a = Plan::new(Config::plane(seed));
        for j in (0..64).rev() { for i in (0..64).rev() { a.node(ci * 256 + 96 + i, cj * 256 + 96 + j); } }
        let b = Plan::new(Config::plane(seed));
        rayon::ThreadPoolBuilder::new().num_threads(3).build().unwrap().install(|| (0..64 * 64).into_par_iter().for_each(|k| { b.node(ci * 256 + 96 + k % 64, cj * 256 + 96 + k / 64); }));
        let pa: Vec<Node> = (0..64 * 64).map(|k| a.node(ci * 256 + 96 + k % 64, cj * 256 + 96 + k / 64)).collect();
        let pb: Vec<Node> = (0..64 * 64).map(|k| b.node(ci * 256 + 96 + k % 64, cj * 256 + 96 + k / 64)).collect();
        let t1 = pa == pb;
        // Tests 2 and 3.
        let (n2, d2, _, _) = window_shift(&g, rx, ry, 8192);
        let sp = spill_bound(&g, rx, ry, 40_960, 2_048);
        let dry_big = sp.dry.iter().filter(|&&v| v >= 100.0).count();
        // Tests 7 and 8.
        let (land, worst, over) = continent_bound(&plan, sx, sy);
        let mut cn = 0; let mut cf = 0;
        for k in 0..=3 { let (n, f) = monotone_coarse(&plan, sx, sy, k); cn += n; cf += f; }
        let (fnn, ff, _, _) = monotone_fine(&plan, ci * 256, cj * 256, ci * 256 + 256, cj * 256 + 256);
        let pits = (0..256 * 256).filter(|&k| plan.cell(5, ci * 256 + k % 256, cj * 256 + k / 256).pit).count();
        // Lakes: the planned lakes in the coastal cell at 6.4 m (components of lake water).
        let n = 4096usize;
        let cols: Vec<u8> = (0..n * n).into_par_iter().map(|k| g.column_q((ci << 18) + (k % n) as i64 * 64 + 32, (cj << 18) + (k / n) as i64 * 64 + 32, (k % n) as i64 * 64, (k / n) as i64 * 64).kind).collect();
        let comps = components(&cols, n, n, |v| v == LAKE);
        let mut areas: Vec<f64> = comps.iter().map(|c| c.len() as f64 * 40.96).collect();
        areas.sort_by(|a, b| b.partial_cmp(a).unwrap());
        // The continent's terminal lakes (closed partitions), sampled every 409.6 m.
        let mut terminal: Vec<f64> = Vec::new();
        let s = plan.cfg.sc;
        for ly in 0..s { for lx in 0..s {
            let (pi, pj) = plan.partition_of(sx, sy, lx, ly);
            if !plan.cell(0, pi, pj).closed { continue }
            let m = 256usize;
            let wet = (0..m * m).into_par_iter().filter(|&k| { let (qx, qy) = ((pi << 20) + (k % m) as i64 * 4096 + 2048, (pj << 20) + (k / m) as i64 * 4096 + 2048); g.column_q(qx, qy, qx, qy).kind == LAKE }).count();
            terminal.push(wet as f64 * 0.167_772_16);
        }}
        // Blocks in the relief (cells' edges showing as steps).
        let cell_cells = |k: usize| { let per = 1i64 << (2 * (k - 1)); (0..per * per).map(|t| (ci * per + t % per, cj * per + t / per)).collect::<Vec<_>>() };
        let er: Vec<f64> = vec![
            edge_ratio(&plan, 2, &square_cells(&plan, sx, sy, 2)),
            edge_ratio(&plan, 3, &square_cells(&plan, sx, sy, 3)),
            edge_ratio(&plan, 4, &cell_cells(4)),
            edge_ratio(&plan, 5, &cell_cells(5)),
        ];
        let (_, ln, ls, lnodes) = lake_spills_continent(&plan, sx, sy, 4);
        let largest = areas.first().copied().unwrap_or(0.0) / 1e6;
        let largest_t = terminal.iter().copied().fold(0.0, f64::max);
        println!("| {seed} | {n2} / {d2} | {} / {} | {dry_big} ({:.1} m³) | {land}, {worst}{}; {} converted | {cn} / {cf} | {fnn} / {ff} | {pits} | {} | {} lakes; {} | {:.3} in the cell; terminal: {} | {}, {:.1} | {} | {ln} / {ls} / {lnodes} |",
            sp.n, sp.diff, sp.dry.first().copied().unwrap_or(0.0), if over > 0 { format!(" ({over} over)") } else { String::new() }, plan.converted(sx, sy), if t1 { "yes" } else { "NO" },
            areas.len(), hist(&areas), largest, if terminal.is_empty() { "none on this continent".to_string() } else { terminal.iter().map(|a| format!("{a:.0}")).collect::<Vec<_>>().join(", ") + &format!(" (largest {largest_t:.0})") },
            sp.pools.len(), sp.pools.first().copied().unwrap_or(0.0), er.iter().map(|r| format!("{r:.2}")).collect::<Vec<_>>().join(", "));
        eprintln!("seed {seed} done; overfilled tile samples {}", sp.over);
    }
    println!();
    println!("| seed | plan, ms per km² (budget 10) | `height()`, ns per column, warm, 1 thread (budget 250; today 111–115) | lake fill, s per km², 4 threads (today 0.73–1.05 on this machine) |");
    println!("|---|---|---|---|");
    for (seed, p, h, f) in costs { println!("| {seed} | {p:.2} | {h:.0} | {f:.2} |") }
}
