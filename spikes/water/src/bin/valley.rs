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
use std::sync::Arc;
use water::pools::Tree;
use water::terrain::fill_to_spill;
use water::{Grid, Open};

#[derive(Copy, Clone, PartialEq, Eq)]
enum How { Plain, Dead, Pools, PoolsSills, Sills, Pools16, /// Level out every K steps; only lakes of at least this many m³.
    Cheap(u32, i64), /// Pools ≥ 100 m³ and each column's n derived from its fine ground (WO8).
    Derived, /// Pools ≥ 100 m³, levels above the small hollows' water (WO8's storage alone).
    Lifted, /// WO12 diagnostic: floor sills and derived tables on the raw ground, no pools and no lifted hollows.
    DerivedPlain }

const SIDE_CELLS: i64 = 4; // 40 cm samples
const N: usize = 2_560; // 1 024 m

struct Run { name: &'static str, g: Grid, s: usize, wall: f64, steps: u64, hydro: Vec<i64>, m0: Vec<i64>, pool0: i128,
    /// A no-rain twin (`--dry-reference`): the outflow the start-up water alone gives.
    dry: Option<Box<Grid>>, dhydro: Vec<i64>,
    /// Storage per 6.4 m block at the end of the storm, and its no-rain twin's (WO12).
    mid: Vec<i64>, dmid: Vec<i64> }

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let quick = args.iter().any(|a| a == "--quick");
    let frames = args.iter().position(|a| a == "--frames").map(|i| args[i + 1].clone());
    let frames_only = frames.is_some();
    let arg = |k: &str| args.iter().position(|a| a == k).map(|i| args[i + 1].clone());
    // `--storm MIN,MM_PER_H` and `--seed S`: another storm or another generated terrain.
    let (storm_min, rain_um) = arg("--storm").map(|v| { let p: Vec<i64> = v.split(',').map(|x| x.parse().unwrap()).collect(); (p[0] as usize, p[1] * 1_000) }).unwrap_or((30, 30_000));
    let seed: u64 = arg("--seed").map(|v| v.parse().unwrap()).unwrap_or(1);
    let (settle, storm, drain) = if quick { (2, 3, 2) } else { (10, storm_min, 30) };

    let t0 = Instant::now();
    // `--steep`: a steeper valley (twice the relief), for a terrain nothing was tuned on.
    let steep = args.iter().any(|a| a == "--steep");
    let gen = if steep { water::terrain::generator_with(seed, water::terrain::steep_params()) } else { generator(seed) };
    // `--panels DIR`: one 640 px picture per run per minute (`r{run}_{minute}.ppm`), to compose later.
    let panels = arg("--panels");
    eprintln!("seed {seed}{}, storm {storm} min at {} mm/h", if steep { " (steep)" } else { "" }, rain_um / 1_000);
    let lat = sample(&gen, 0, 0, N, SIDE_CELLS);
    eprintln!("sampled {}² points at 40 cm in {:.1} s", N, t0.elapsed().as_secs_f64());
    let sample_area = (SIDE_CELLS * 100) * (SIDE_CELLS * 100); // mm²

    // `--pools`: level-pool lakes (and spill-path sills) on the coarse grids.
    // `--pools-cheap`: the cheaper settings (level out every K steps, large hollows only).
    let cheap = args.iter().any(|a| a == "--pools-cheap");
    // `--pools-n`: the cheap setting with a rougher Manning n on the coarse levels.
    let rough = args.iter().any(|a| a == "--pools-n");
    // `--n-check`: the 1.6 m reference with the recommended settings and
    // without the coarse n, for another storm or terrain (frames: the first four).
    let ncheck = args.iter().any(|a| a == "--n-check");
    let rough = rough || ncheck;
    // `--cost`: clean one-thread cost per column-step of each setting, still and in rain.
    let cost = args.iter().any(|a| a == "--cost");
    let cheap = cheap || rough || cost;
    let pooled = cheap || args.iter().any(|a| a == "--pools" || a == "--derived");
    let (fill, tree40, tree160, lat160) = if pooled {
        let t = Instant::now();
        let fill = fill_to_spill(&lat.ground, N);
        let tree40 = Arc::new(Tree::build(&lat.ground, N));
        // The hollows the 1.6 m reference resolves: the tree of its block-mean ground.
        let lat160 = lat.coarsen(4);
        let tree160 = Arc::new(Tree::build(&lat160.ground, N / 4));
        eprintln!("depression trees in {:.1} s: {} nodes at 40 cm, {} at 1.6 m; {:.0} m³ below the spills",
            t.elapsed().as_secs_f64(), tree40.nodes.len(), tree160.nodes.len(),
            fill.iter().zip(&lat.ground).map(|(f, g)| (f - g) as f64).sum::<f64>() * sample_area as f64 / 1e12);
        (fill, Some(tree40), Some(tree160), Some(lat160))
    } else { (vec![], None, None, None) };
    // `--derived`: pools ≥ 100 m³ with and without each column's derived conveyance (WO8).
    let derived = args.iter().any(|a| a == "--derived");
    let tree40 = if derived && tree40.is_none() { Some(Arc::new(Tree::build(&lat.ground, N))) } else { tree40 };
    let min100 = 100 * 1_000_000_000_000 / sample_area;
    let small_filled = if derived { tree40.as_ref().unwrap().filled_small(&lat.ground, min100) } else { vec![] };
    let fine = if derived {
        let t = Instant::now();
        // `--fine-small-filled`: the fine steady storage from the ground the coarse
        // grid uses (small hollows filled), not the raw ground.
        let fg = if args.iter().any(|a| a == "--fine-small-filled") { &small_filled } else { &lat.ground };
        // `--engine-routing`: the fine flow routed by the engine's own face law (work order 12).
        let mut f = if args.iter().any(|a| a == "--engine-routing") { water::subgrid::Fine::new_engine_routed(fg, N, SIDE_CELLS * 100, 4, 4, 35, &[4, 16]) } else { water::subgrid::Fine::new(fg, N, SIDE_CELLS * 100, 4, 4, 35) };
        // `--no-edge-tables`: map-edge columns without tables, as in work order 8.
        f.edges = !args.iter().any(|a| a == "--no-edge-tables");
        // `--wo12-tables`: tables up the whole ladder, as in work order 12 (not ended at the top rain rate).
        f.rain_top = !args.iter().any(|a| a == "--wo12-tables");
        eprintln!("fine steady storage (1.6 m cells, {} rates) in {:.1} s", f.rates.len(), t.elapsed().as_secs_f64());
        for (k, rt) in f.rates.iter().enumerate() {
            let v: i64 = f.v.iter().map(|v| v[k]).sum();
            eprintln!("  rain {:.2} mm/h: fine cells hold {:.0} m³ live at steady flow", *rt as f64 / 1e3, v as f64 / 1e12);
        }
        Some(f)
    } else { None };
    let graded = args.iter().any(|a| a == "--graded");
    // `--graded-from N`: the lowest graded strip is N samples (default 1).
    let graded_from = arg("--graded-from").map(|v| v.parse::<usize>().unwrap()).unwrap_or(1);
    // `--strips K`: K equal strips per coarse column's stage curve (default 32, work order 12).
    let strips = arg("--strips").and_then(|v| v.parse::<usize>().ok()).unwrap_or(32);
    let build = |name, s: usize, k: usize, kf, how: How| {
        let k = if s > 4 { strips } else { k };
        let n = N / s;
        let lifted = matches!(how, How::Derived | How::Lifted);
        // Coarse grids: 32 equal strips (work order 12; `--strips K` for others,
        // 16 as in work orders 5–8), or graded strips with `--graded`; the 1.6 m
        // grid's 16 strips are its 16 samples either way.
        let gr: &[i64] = if lifted { &small_filled } else { &lat.ground };
        // Adaptive strips (work order 15, the default; the lead's ruling): 32 only where
        // the low ground needs them, at a 10 cm tolerance (`--adaptive TOL_MM` for
        // another). `--strips K` (e.g. `--strips 32`, work order 12's setting) or
        // `--graded` for equal or graded strips everywhere.
        let adaptive = arg("--adaptive").map(|v| v.parse::<i64>().unwrap() * 1_000)
            .or((matches!(arg("--strips").as_deref(), None | Some("adaptive")) && !graded).then_some(100_000));
        let mut g = if s > 4 && adaptive.is_some() { Grid::from_samples_adaptive(n, n, s, gr, SIDE_CELLS * 100 * s as i64, kf, adaptive.unwrap()) } else if s > 4 && graded { Grid::from_samples_graded_from(n, n, s, gr, SIDE_CELLS * 100 * s as i64, k, kf, graded_from) } else { Grid::from_samples(n, n, s, gr, SIDE_CELLS * 100 * s as i64, k, kf) };
        if how == How::Dead { g = g.with_dead_storage(&lat.ground, s, sample_area) }
        if matches!(how, How::Sills | How::PoolsSills) { g = g.with_spill_sills(&lat.ground, &fill, s) }
        if matches!(how, How::Pools | How::PoolsSills) { g = g.with_pools(tree40.clone().unwrap(), s, sample_area) }
        if how == How::Pools16 { g = g.with_pools(tree160.clone().unwrap(), s / 4, sample_area * 16) }
        if lifted || how == How::DerivedPlain { g = g.with_floor_sills() }
        let how = if how == How::DerivedPlain {
            let tab = fine.as_ref().unwrap().tables(&g, &lat.ground, N, s, 4);
            g = g.with_subgrid(tab);
            How::Plain
        } else if how == How::Derived {
            let t = Instant::now();
            let tab = fine.as_ref().unwrap().tables(&g, &small_filled, N, s, 4);
            let ns: Vec<i64> = tab.iter().flat_map(|t| t.iter().map(|e| e.1)).collect();
            let mut ns2 = ns.clone(); ns2.sort_unstable();
            let q = |p: usize| ns2.get(ns2.len() * p / 100).copied().unwrap_or(0);
            eprintln!("{name}: derived tables in {:.2} s; n (thousandths) p5 {} p25 {} p50 {} p75 {} p95 {}", t.elapsed().as_secs_f64(), q(5), q(25), q(50), q(75), q(95)); let _ = q(99);
            if args.iter().any(|a| a == "--tables") { for c in [41 * (n / 40) * 10 + n / 4, n * n / 2 + n / 4, n * n / 3 + n / 3, n * n / 4 + 3 * n / 4] { eprintln!("  column {c}: z0 {} : {:?}", g.cells[c].z[0], tab[c].iter().map(|&(e, nn)| (e - g.cells[c].z[0], nn)).collect::<Vec<_>>()) } }
            g = g.with_subgrid(tab);
            How::Cheap(1, 100)
        } else if how == How::Lifted { How::Cheap(1, 100) } else { how };
        g.lift_small = lifted;
        if let How::Cheap(k, min_m3) = how {
            // Lakes of at least `min_m3` are bodies; smaller hollows are column dead storage.
            g = g.with_pools_min(tree40.as_ref().unwrap(), min_m3 * 1_000_000_000_000 / sample_area, s, sample_area);
            g.pools.as_mut().unwrap().relevel_every = k;
        }
        g.open = Open { x0: true, x1: true, y0: true, y1: true };
        // `--energy`: the energy-head form where flow speeds up (work order 15), on every grid, the reference's included.
        g.energy_contraction = args.iter().any(|a| a == "--energy");
        for j in 0..n { for i in 0..n {
            let mut m = 0;
            for yy in 0..s { for xx in 0..s { m += lat.water[(j * s + yy) * N + i * s + xx] * sample_area } }
            g.m[j * n + i] = m;
        }}
        match how {
            How::Pools | How::PoolsSills | How::Cheap(..) => g.init_pools(&lat.water),
            How::Pools16 => g.init_pools(&lat160.as_ref().unwrap().water),
            _ => {}
        }
        let m0 = g.m.clone();
        let pool0 = g.pools.as_ref().map(|p| p.total()).unwrap_or(0);
        Run { name, g, s, wall: 0.0, steps: 0, hydro: vec![], m0, pool0, dry: None, dhydro: vec![], mid: vec![], dmid: vec![] }
    };
    if cost {
        let rows: &[(&str, usize, How)] = &[
            ("25.6m plain", 64, How::Plain), ("25.6m + column dead storage", 64, How::Dead),
            ("25.6m + pools, all hollows", 64, How::Cheap(1, 0)), ("25.6m + pools ≥ 10 m³", 64, How::Cheap(1, 10)),
            ("25.6m + pools ≥ 100 m³", 64, How::Cheap(1, 100)), ("25.6m + pools ≥ 1000 m³", 64, How::Cheap(1, 1000)),
            ("25.6m + pools ≥ 100 m³, level out every 10", 64, How::Cheap(10, 100)), ("25.6m + pools, all, every 10", 64, How::Cheap(10, 0)),
            ("6.4m plain", 16, How::Plain), ("6.4m + column dead storage", 16, How::Dead),
            ("6.4m + pools, all hollows", 16, How::Cheap(1, 0)), ("6.4m + pools ≥ 10 m³", 16, How::Cheap(1, 10)),
            ("6.4m + pools ≥ 100 m³", 16, How::Cheap(1, 100)), ("6.4m + pools ≥ 1000 m³", 16, How::Cheap(1, 1000)),
            ("6.4m + pools ≥ 100 m³, level out every 10", 16, How::Cheap(10, 100)), ("6.4m + pools, all, every 10", 16, How::Cheap(10, 0)),
        ];
        let rows: &[(&str, usize, How)] = if derived { &[
            ("25.6m + pools ≥ 100 m³", 64, How::Cheap(1, 100)), ("25.6m + pools ≥ 100 m³ + derived", 64, How::Derived),
            ("6.4m + pools ≥ 100 m³", 16, How::Cheap(1, 100)), ("6.4m + pools ≥ 100 m³ + derived", 16, How::Derived),
        ] } else { rows };
        if derived && !args.iter().any(|a| a == "--no-oneoff") {
            // The one-off derivation, one thread: fine steady storage, then each level's tables.
            let one = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
            one.install(|| {
                let t = Instant::now();
                let f = water::subgrid::Fine::new(&lat.ground, N, SIDE_CELLS * 100, 4, 4, 35);
                let tf = t.elapsed().as_secs_f64();
                println!("## One-off derivation, one thread\n- fine steady storage: {:.1} s for {} fine cells ({:.1} µs each)", tf, f.v.len(), tf * 1e6 / f.v.len() as f64);
                for s in [64usize, 16] {
                    let g = Grid::from_samples(N / s, N / s, s, &small_filled, SIDE_CELLS * 100 * s as i64, 16, 16).with_floor_sills();
                    let t = Instant::now();
                    let _ = f.tables(&g, &small_filled, N, s, 4);
                    let tt = t.elapsed().as_secs_f64();
                    let nc = (N / s) * (N / s);
                    println!("- {:.1} m columns: tables {:.3} s for {} columns ({:.1} µs each); with their fine cells' share, {:.0} µs per column", s as f64 * 0.4, tt, nc, tt * 1e6 / nc as f64, (tt + tf) * 1e6 / nc as f64);
                }
            });
        }
        println!("## Cost per column-step, one thread (1 km² of the valley, 40 cm ground)");
        println!("| setting | still: ns per column-step | of which the pool pass | in 30 mm/h rain: ns per column-step | of which the pool pass |");
        println!("|---|---|---|---|---|");
        let one = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        for &(name, s, how) in rows {
            let r = build(name, s, 16, 16, how);
            let n = (r.g.nx * r.g.ny) as f64;
            let time = |mut g: Grid, rain: i64| -> (f64, f64) { one.install(|| {
                let dt = g.cfl_ms();
                for _ in 0..20 { g.rain(rain, dt); g.step(dt) }
                let steps = (4e6 / n).clamp(50.0, 2_000.0) as usize;
                let p0 = g.pools.as_ref().map(|p| p.nanos).unwrap_or(0);
                // The fastest of 10 equal chunks (work order 15): the machine is shared, and the
                // minimum is the least disturbed by other work.
                let chunk = steps.div_ceil(10);
                let mut best = f64::MAX;
                for _ in 0..10 {
                    let t = Instant::now();
                    for _ in 0..chunk { g.rain(rain, dt); g.step(dt) }
                    best = best.min(t.elapsed().as_secs_f64());
                }
                let steps = chunk * 10;
                let all = best * 1e9 / (chunk as f64 * n);
                let pool = (g.pools.as_ref().map(|p| p.nanos).unwrap_or(0) - p0) as f64 / (steps as f64 * n);
                (all, pool)
            })};
            let (a, b) = time(r.g.clone(), 0);
            let (c, d) = time(r.g, 30_000);
            println!("| {name} | {a:.0} | {b:.0} | {c:.0} | {d:.0} |");
        }
        return;
    }
    if args.iter().any(|a| a == "--settle-walls") { settle_walls(build("6.4m, walls", 16, 16, 16, How::Plain)); return }
    // `--save-reference FILE`: run only the 1.6 m reference and save what the
    // comparison needs (outflow per minute, storage per 25.6 m block).
    // `--reference FILE`: compare against that file instead of re-running it.
    let save_ref = args.iter().position(|a| a == "--save-reference").map(|i| args[i + 1].clone());
    let load_ref = args.iter().position(|a| a == "--reference").map(|i| args[i + 1].clone());
    let mut runs = vec![];
    if load_ref.is_none() { runs.push(build("1.6m", 4, 16, 4, How::Plain)) }
    if save_ref.is_none() && !pooled {
        runs.extend([build("6.4m", 16, 16, 16, How::Plain), build("25.6m", 64, 16, 16, How::Plain), build("25.6m naive", 64, 1, 1, How::Plain)]);
        if !frames_only { runs.push(build("6.4m + dead storage", 16, 16, 16, How::Dead)); runs.push(build("25.6m + dead storage", 64, 16, 16, How::Dead)) }
    }
    if derived {
        for (nm, s, how) in [("25.6m pools", 64, How::Cheap(1, 100)), ("25.6m pools + derived", 64, How::Derived), ("25.6m pools + storage only", 64, How::Lifted),
            ("6.4m pools", 16, How::Cheap(1, 100)), ("6.4m pools + derived", 16, How::Derived), ("6.4m pools + storage only", 16, How::Lifted),
            ("6.4m derived, no pools", 16, How::DerivedPlain), ("25.6m derived, no pools", 64, How::DerivedPlain)] {
            // The no-pools diagnostics run only when named with `--only`.
            if how == How::DerivedPlain && arg("--only").is_none() { continue }
            if s == 16 && args.iter().any(|a| a == "--no-6m") { continue }
            // `--only A;B`: just the runs whose names are listed.
            if let Some(o) = arg("--only") { if !o.split(';').any(|x| x == nm) { continue } }
            runs.push(build(nm, s, 16, 16, how));
        }
    } else if cheap {
        let names: &[(&'static str, usize, How)] = &[
            ("25.6m + level pools, all hollows", 64, How::Cheap(1, 0)),
            ("25.6m + pools ≥ 10 m³, small hollows dead", 64, How::Cheap(1, 10)),
            ("25.6m + pools ≥ 100 m³, small hollows dead", 64, How::Cheap(1, 100)),
            ("25.6m + pools ≥ 1000 m³, small hollows dead", 64, How::Cheap(1, 1000)),
            ("25.6m + pools ≥ 100 m³, level out every 10", 64, How::Cheap(10, 100)),
            ("6.4m + level pools, all hollows", 16, How::Cheap(1, 0)),
            ("6.4m + pools ≥ 10 m³, small hollows dead", 16, How::Cheap(1, 10)),
            ("6.4m + pools ≥ 100 m³, small hollows dead", 16, How::Cheap(1, 100)),
            ("6.4m + pools ≥ 1000 m³, small hollows dead", 16, How::Cheap(1, 1000)),
            ("6.4m + pools ≥ 100 m³, level out every 10", 16, How::Cheap(10, 100)),
        ];
        let rough_names: &[(&'static str, usize, How, i64)] = &[
            ("25.6m + pools ≥ 100 m³, every 10, n 0.035", 64, How::Cheap(10, 100), 35),
            ("25.6m + pools ≥ 100 m³, every 10, n 0.05", 64, How::Cheap(10, 100), 50),
            ("25.6m + pools ≥ 100 m³, every 10, n 0.07", 64, How::Cheap(10, 100), 70),
            ("25.6m + pools ≥ 100 m³, every 10, n 0.10", 64, How::Cheap(10, 100), 100),
            ("6.4m + pools ≥ 100 m³, every 10, n 0.05", 16, How::Cheap(10, 100), 50),
            ("6.4m + pools ≥ 100 m³, every 10, n 0.07", 16, How::Cheap(10, 100), 70),
        ];
        let check_names: &[(&'static str, usize, How, i64)] = &[
            ("25.6m + pools ≥ 100 m³, n 0.035", 64, How::Cheap(1, 100), 35),
            ("25.6m + pools ≥ 100 m³, n 0.10", 64, How::Cheap(1, 100), 100),
            ("6.4m + pools ≥ 100 m³, n 0.05", 16, How::Cheap(1, 100), 50),
            ("6.4m + pools ≥ 100 m³, n 0.035", 16, How::Cheap(1, 100), 35),
        ];
        if ncheck { for &(nm, s, how, n) in check_names { let mut r = build(nm, s, 16, 16, how); r.g.n_milli = n; runs.push(r) } }
        else if rough { for &(nm, s, how, n) in rough_names { let mut r = build(nm, s, 16, 16, how); r.g.n_milli = n; runs.push(r) } }
        else { for &(n, s, how) in names { runs.push(build(n, s, 16, 16, how)) } }
        for r in &runs { if let Some(p) = &r.g.pools { eprintln!("{}: {} tree nodes", r.name, p.tree.nodes.len()) } }
    } else if pooled {
        if frames_only {
            runs.extend([build("25.6m", 64, 16, 16, How::Plain), build("25.6m + level pools", 64, 16, 16, How::Pools), build("6.4m", 16, 16, 16, How::Plain)]);
        } else {
            runs.extend([
                build("6.4m", 16, 16, 16, How::Plain), build("25.6m", 64, 16, 16, How::Plain),
                build("6.4m + dead storage", 16, 16, 16, How::Dead), build("25.6m + dead storage", 64, 16, 16, How::Dead),
                build("6.4m + level pools", 16, 16, 16, How::Pools), build("25.6m + level pools", 64, 16, 16, How::Pools),
                build("6.4m + pools + spill sills", 16, 16, 16, How::PoolsSills), build("25.6m + pools + spill sills", 64, 16, 16, How::PoolsSills),
                build("6.4m + spill sills", 16, 16, 16, How::Sills), build("25.6m + spill sills", 64, 16, 16, How::Sills),
                build("6.4m + pools of 1.6 m hollows", 16, 16, 16, How::Pools16), build("25.6m + pools of 1.6 m hollows", 64, 16, 16, How::Pools16),
            ]);
        }
    }
    // `--coarse-local-inertial`: the coarse grids without momentum advection
    // (the plain local-inertial law, valid where the Froude number is low).
    if args.iter().any(|a| a == "--coarse-local-inertial") { for r in runs.iter_mut().skip(1) { r.g.advect = false } }
    // `--calibrate K,MIN` (work order 15): a short run of each derived grid at
    // generation, at steady rain of rung K for MIN minutes; each hillslope
    // column (interior, no lake share, carrying no more than its own ground's
    // flow at the top rain rate) then has its table's n scaled so it would
    // hold what its fine cells hold at the flow it carried (`calib_factor`).
    if let Some(v) = arg("--calibrate") {
        let p: Vec<usize> = v.split(',').map(|x| x.parse().unwrap()).collect();
        let (k, mins) = (p[0], p[1]);
        let f = fine.as_ref().unwrap();
        for r in runs.iter_mut().filter(|r| r.g.ntab.is_some()) {
            let s = r.s;
            let mut g = r.g.clone();
            let cn = g.nx;
            let lad: Vec<Vec<(i64, i128)>> = { let all: Vec<Vec<(i64, i128)>> = (0..f.rates.len()).map(|kk| f.targets(&g, s, 4, kk)).collect(); (0..cn * cn).map(|c| all.iter().map(|a| a[c]).collect()).collect() };
            let cr = water::subgrid::Routing::new(&water::subgrid::block_means(&small_filled, N, s), cn, g.dx);
            let area_s = g.strip_area();
            let v0: Vec<i64> = (0..cn * cn).map(|c| { let (l0, _) = water::subgrid::steady_level(&g, c, &cr.outs[c], 1, 35); g.cells[c].wet(l0).1 * area_s }).collect();
            let (mut outm, mut tlast, mut t) = (vec![0i128; cn * cn], 0i64, 0i64);
            let total = mins as i64 * 60_000;
            while t < total {
                let dt = g.cfl_ms().min(total - t);
                g.rain(f.rates[k], dt); g.step(dt); t += dt;
                if total - t < 300_000 {
                    tlast += dt;
                    let (fx, fy) = (&g.fx_m, &g.fy_m);
                    for c in 0..cn * cn { let (i, j) = (c % cn, c / cn);
                        outm[c] += ((-fx[j * (cn + 1) + i]).max(0) + fx[j * (cn + 1) + i + 1].max(0) + (-fy[j * cn + i]).max(0) + fy[(j + 1) * cn + i].max(0)) as i128 }
                }
            }
            let tab = r.g.ntab.as_mut().unwrap();
            let (mut done, mut fsum) = (0usize, 0i128);
            for c in 0..cn * cn {
                let (i, j) = (c % cn, c / cn);
                if i == 0 || j == 0 || i + 1 == cn || j + 1 == cn || r.g.dead[c] > 0 || tab[c].is_empty() { continue }
                let q = (outm[c] << g.mass_shift) * 1_000 / tlast.max(1) as i128;
                let Some(want) = water::subgrid::v_at_flow(&lad[c], &f.rates, q) else { continue };
                let held = g.m[c] - g.lift(c) - v0[c];
                let fc = water::subgrid::calib_factor(want, held);
                for e in tab[c].iter_mut() { e.1 = ((e.1 as i128 * fc as i128) >> 16).clamp(35, 1_000_000) as i64 }
                done += 1; fsum += fc as i128;
            }
            eprintln!("{}: calibrated {done} columns, mean factor {:.2}", r.name, fsum as f64 / done.max(1) as f64 / 65_536.0);
        }
    }
    let dry_ref = arg("--dry-reference");
    if dry_ref.is_some() { for r in runs.iter_mut() { r.dry = Some(Box::new(r.g.clone())) } }
    for r in &runs { eprintln!("{:12} {}² columns, {} B per column as stored, water {:.0} m³, {} columns with 32 strips", r.name, r.g.nx, r.g.bytes_per_cell(), r.g.total() as f64 / 1e12, r.g.strips32()) }

    // `--steady-check K,MIN` (work order 15): steady rain at rung K of the
    // ladder for MIN minutes on each derived grid, then each column's live
    // storage and throughflow against its table's target.
    if let Some(v) = arg("--steady-check") {
        let p: Vec<usize> = v.split(',').map(|x| x.parse().unwrap()).collect();
        let (k, mins) = (p[0], p[1]);
        let f = fine.as_ref().unwrap();
        let rate = f.rates[k];
        println!("## Steady check: rain {:.2} mm/h (rung {k}) for {mins} min, from the water at rest", rate as f64 / 1e3);
        for r in runs.iter_mut().filter(|r| r.g.ntab.is_some()) {
            let s = r.s;
            let tg = f.targets(&r.g, s, 4, k);
            let cn = r.g.nx;
            let cr = water::subgrid::Routing::new(&water::subgrid::block_means(&small_filled, N, s), cn, r.g.dx);
            let area_s = r.g.strip_area();
            let v0: Vec<i64> = (0..cn * cn).map(|c| { let (l0, _) = water::subgrid::steady_level(&r.g, c, &cr.outs[c], 1, 35); r.g.cells[c].wet(l0).1 * area_s }).collect();
            let mut outm = vec![0i128; cn * cn];
            let mut tlast = 0i64;
            let total = mins as i64 * 60_000;
            let mut t = 0i64;
            while t < total {
                let dt = r.g.cfl_ms().min(total - t);
                r.g.rain(rate, dt); r.g.step(dt); t += dt;
                if total - t < 300_000 {
                    tlast += dt;
                    let (fx, fy) = (&r.g.fx_m, &r.g.fy_m);
                    for c in 0..cn * cn { let (i, j) = (c % cn, c / cn);
                        outm[c] += ((-fx[j * (cn + 1) + i]).max(0) + fx[j * (cn + 1) + i + 1].max(0) + (-fy[j * cn + i]).max(0) + fy[(j + 1) * cn + i].max(0)) as i128 }
                }
            }
            assert_eq!(r.g.ledger(), r.m0.iter().map(|&m| m as i128).sum::<i128>());
            assert!(r.g.first_negative().is_none());
            // live storage now, and throughflow (µg/s) over the last 5 minutes
            let live: Vec<i64> = (0..cn * cn).map(|c| r.g.m[c] - r.g.lift(c) - v0[c]).collect();
            let qe: Vec<i128> = outm.iter().map(|&o| (o << r.g.mass_shift) * 1000 / tlast as i128).collect();
            let interior = |c: usize| { let (i, j) = (c % cn, c / cn); i > 0 && j > 0 && i + 1 < cn && j + 1 < cn };
            let own = (r.g.dx as i128 * r.g.dx as i128) * rate as i128 / 3_600;
            let pool = |c: usize| r.g.dead[c] > 0;
            let mut idx: Vec<usize> = (0..cn * cn).filter(|&c| interior(c) && !pool(c)).collect();
            println!("\n### {} ({} interior columns without a lake share)", r.name, idx.len());
            println!("| class | columns | target live storage, m³ | held, m³ | error | target throughflow, l/s | measured, l/s | error |");
            println!("|---|---|---|---|---|---|---|---|");
            let row = |name: String, sl: &[usize]| {
                let (a, b): (i64, i64) = (sl.iter().map(|&c| tg[c].0).sum(), sl.iter().map(|&c| live[c]).sum());
                let (qa, qb): (i128, i128) = (sl.iter().map(|&c| tg[c].1).sum(), sl.iter().map(|&c| qe[c]).sum());
                let u = (1i128 << r.g.mass_shift) as f64;
                println!("| {name} | {} | {:.0} | {:.0} | {:+.1} % | {:.0} | {:.0} | {:+.1} % |", sl.len(), a as f64 * u / 1e12, b as f64 * u / 1e12, 100.0 * (b as f64 / a as f64 - 1.0), qa as f64 / 1e9, qb as f64 / 1e9, 100.0 * (qb as f64 / qa as f64 - 1.0));
            };
            row("all".into(), &idx);
            idx.sort_by_key(|&c| tg[c].1 / own.max(1));
            for q in 0..5 { row(format!("contributing area, fifth {} (≤ {} columns' rain)", q + 1, tg[idx[((q + 1) * idx.len() / 5).min(idx.len() - 1)]].1 / own.max(1)), &idx[q * idx.len() / 5..(q + 1) * idx.len() / 5]) }
            let sl: Vec<i64> = (0..cn * cn).map(|c| { let (i, j) = (c % cn, c / cn);
                let bm = |i: usize, j: usize| r.g.cells[j * cn + i].p[r.g.cells[j * cn + i].z.len()] / r.g.cells[j * cn + i].z.len() as i64;
                let gx = bm((i + 1).min(cn - 1), j) - bm(i.saturating_sub(1), j); let gy = bm(i, (j + 1).min(cn - 1)) - bm(i, j.saturating_sub(1));
                ((gx as f64).hypot(gy as f64)) as i64 }).collect();
            idx.sort_by_key(|&c| sl[c]);
            for q in 0..5 { row(format!("slope, fifth {}", q + 1), &idx[q * idx.len() / 5..(q + 1) * idx.len() / 5]) }
            if let Some(d) = arg("--dump") {
                let mut w = String::new();
                let all: Vec<Vec<(i64, i128)>> = (0..f.rates.len()).map(|kk| f.targets(&r.g, s, 4, kk)).collect();
                for c in 0..cn * cn {
                    // What the derivation's face law passes at the column's level now, with
                    // its table n: with the ground's drop (as derived) and with the
                    // water surface's drop to each neighbour (as the engine sees it).
                    let eta = r.g.stage(c);
                    let nn = water::subgrid::n_at(&r.g.ntab.as_ref().unwrap()[c], eta, 35, r.g.cells[c].z[0]);
                    let qd = water::subgrid::q_at(&r.g, c, &cr.outs[c], eta, nn);
                    let outs_s: Vec<water::subgrid::Out> = cr.outs[c].iter().map(|o| { let mut o = *o; if let Some(t) = o.to { o.drop = (eta - r.g.stage(t as usize)).max(1) } o }).collect();
                    let qs = water::subgrid::q_at(&r.g, c, &outs_s, eta, nn);
                    w += &format!("{c} {} {} {} {} {} {} {} {} {} {} {} {}", interior(c) as u8, pool(c) as u8, tg[c].0, live[c], tg[c].1, qe[c], r.g.lift(c), sl[c], qd, qs, nn, eta - r.g.cells[c].z[0]);
                    for kk in 0..f.rates.len() { w += &format!(" {} {}", all[kk][c].0, all[kk][c].1) }
                    w += "\n";
                }
                std::fs::write(format!("{d}-{s}-{k}.txt"), w).unwrap();
            }
        }
        return;
    }
    // `--coarse-cap MS`: cap the coarse grids' time step (a diagnostic, work order 12).
    let coarse_cap = arg("--coarse-cap").map(|v| v.parse::<i64>().unwrap());
    let minutes = settle + storm + drain;
    let mut frame = 0;
    if let Some(d) = &frames { std::fs::create_dir_all(d).unwrap() }
    for minute in 0..minutes {
        let rain = if minute >= settle && minute < settle + storm { rain_um } else { 0 };
        for r in runs.iter_mut() {
            let out0 = r.g.books.outflow;
            let t = Instant::now();
            r.steps += match coarse_cap { Some(cap) if r.s > 4 => { let mut left = 60_000; let mut n = 0; while left > 0 { let dt = r.g.cfl_ms().min(cap).min(left); if rain > 0 { r.g.rain(rain, dt) } r.g.step(dt); left -= dt; n += 1 } n }, _ => r.g.advance(60_000, rain) };
            r.wall += t.elapsed().as_secs_f64();
            r.hydro.push((r.g.books.outflow - out0) as i64);
            if let Some(d) = r.dry.as_mut() { let o = d.books.outflow; match coarse_cap { Some(cap) if r.s > 4 => { let mut left = 60_000; while left > 0 { let dt = d.cfl_ms().min(cap).min(left); d.step(dt); left -= dt } }, _ => { d.advance(60_000, 0); } } r.dhydro.push((d.books.outflow - o) as i64) }
            if r.g.first_negative().is_some() { panic!("{} negative", r.name) }
            assert_eq!(r.g.ledger(), r.m0.iter().map(|&m| m as i128).sum::<i128>(), "{} books", r.name);
            assert_eq!(r.g.stats.negative, 0, "{} went negative in a step", r.name);
        }
        if minute + 1 == settle { report_settle(&runs) }
        if minute + 1 == settle + storm { for r in runs.iter_mut() {
            if r.s <= 16 { r.mid = block6(&r.g, r.s); if let Some(d) = &r.dry { r.dmid = block6(d, r.s) } }
            else { r.mid = r.g.m.clone(); if let Some(d) = &r.dry { r.dmid = d.m.clone() } }
        } }
        if minute + 1 == settle + storm && args.iter().any(|a| a == "--diag") {
            for r in &runs {
                let (nx, ny) = (r.g.nx, r.g.ny);
                let (mut li, mut le, mut di) = (0i64, 0i64, 0i64);
                let mut by_n = [0i64; 4];
                for c in 0..nx * ny {
                    let (i, j) = (c % nx, c / nx);
                    let live = r.g.m[c] - r.g.dead[c];
                    if i == 0 || j == 0 || i + 1 == nx || j + 1 == ny { le += live } else { li += live; di += r.g.dead[c] }
                    if let Some(t) = &r.g.ntab { let n = water::subgrid::n_at(&t[c], r.g.stage(c), 35, r.g.cells[c].z[0]); by_n[if n < 100 { 0 } else if n < 500 { 1 } else if n < 2000 { 2 } else { 3 }] += live }
                }
                eprintln!("\n{} end of storm: live interior {:.0} m³, live edge ring {:.0} m³, dead interior {:.0} m³; live by n now (<0.1, <0.5, <2, ≥2): {:?} m³", r.name, li as f64 / 1e12, le as f64 / 1e12, di as f64 / 1e12, by_n.map(|v| (v as f64 / 1e12) as i64));
            }
        }
        if let Some(d) = &frames { write_frame(d, frame, &runs, &lat.ground, minute + 1, rain > 0); frame += 1 }
        if let Some(d) = &panels {
            std::fs::create_dir_all(d).unwrap();
            for (p, r) in runs.iter().enumerate() { write_panel(&format!("{d}/r{p}_{minute:04}.ppm"), r, &lat.ground) }
        }
        eprint!("\rminute {}/{}", minute + 1, minutes);
    }
    eprintln!();

    if pooled {
        println!("\n## Level pools at the end");
        println!("| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |");
        println!("|---|---|---|---|---|---|---|---|---|");
        for r in &runs { if let Some(p) = &r.g.pools {
            println!("| {} | {:.0} | {:.0} | {:.0} | {} | {} | {} | {} | {:.0} |", r.name, p.total() as f64 / 1e12, r.pool0 as f64 / 1e12, p.stats.captured as f64 / 1e12, p.stats.merges, p.stats.splits, p.stats.overflows, p.tree.nodes.len(), p.nanos as f64 / r.g.stats.cell_steps as f64);
        }}
    }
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
    let rf = match &load_ref {
        Some(f) => Reference::load(f),
        None => Reference { hydro: runs[0].hydro.clone(), total: runs[0].g.total(), blocks: block(&runs[0]), mid: runs[0].mid.clone() },
    };
    if let Some(f) = &save_ref { rf.save(f); eprintln!("reference saved to {f}") }
    let sum = |h: &[i64], a: usize, b: usize| h[a..b].iter().sum::<i64>() as f64 / 1e12;
    let (st, dr) = (settle + storm, minutes);
    let late = settle + storm / 2; // the storm's second half, near equilibrium with the rain
    println!("\n## Against the 1.6 m reference (outflow in m³; error against the reference)");
    println!("| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |");
    println!("|---|---|---|---|---|---|---|---|");
    for r in &runs {
        let (a, b) = (sum(&r.hydro, late, st), sum(&r.hydro, st, dr));
        let (ra, rb) = (sum(&rf.hydro, late, st), sum(&rf.hydro, st, dr));
        let (e, re) = (r.g.total() as f64 / 1e12, rf.total as f64 / 1e12);
        println!("| {} | {:.0} | {:+.1} % | {:.0} | {:+.1} % | {:.0} | {:+.1} % | exact (ledger 0 every minute) |", r.name, a, 100.0 * (a / ra - 1.0), b, 100.0 * (b / rb - 1.0), e, 100.0 * (e / re - 1.0));
    }
    // After the settle: what ran off before the rain, and the change in
    // storage from the rain's start (rain − outflow since), against the
    // reference's, as a share of the reference's storage at the end.
    println!("\n## Errors measured after the pre-rain settle (the gate's figures)");
    println!("| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |");
    println!("|---|---|---|---|---|---|---|");
    let rb = &rf.blocks;
    let tot: i64 = rb.iter().sum();
    for r in &runs {
        let rain = r.g.books.rain as f64 / 1e12;
        let (s0, rs0) = (sum(&r.hydro, 0, settle), sum(&rf.hydro, 0, settle));
        let (a, b) = (sum(&r.hydro, late, st), sum(&r.hydro, st, dr));
        let (ra, rbb) = (sum(&rf.hydro, late, st), sum(&rf.hydro, st, dr));
        let (d, rd) = (rain - sum(&r.hydro, settle, dr), rain - sum(&rf.hydro, settle, dr));
        let (e, re) = (r.g.total() as f64 / 1e12, rf.total as f64 / 1e12);
        let l1: i64 = block(r).iter().zip(rb).map(|(a, c)| (a - c).abs()).sum();
        println!("| {} | {:+.1} % | {:+.1} % | {:+.1} % | {:+.1} % | {:+.1} % | {:.1} % |", r.name, 100.0 * (s0 / rs0 - 1.0), 100.0 * (a / ra - 1.0), 100.0 * (b / rbb - 1.0),
            100.0 * (d - rd) / re, 100.0 * (e / re - 1.0), 100.0 * l1 as f64 / tot as f64);
    }
    // The rain's own response: each grid's outflow less its no-rain twin's,
    // against the reference's less the no-rain reference's. This removes the
    // start-up water still draining after the settle.
    if let Some(f) = &dry_ref {
        // The no-rain reference may still be running: wait for its file.
        while !std::path::Path::new(f).exists() { eprintln!("waiting for {f}"); std::thread::sleep(std::time::Duration::from_secs(60)) }
        let rd = Reference::load(f);
        let resp = |h: &[i64], d: &[i64], a: usize, b: usize| (a..b).map(|i| h[i] - d[i]).sum::<i64>() as f64 / 1e12;
        println!("\n## The rain's own response (outflow less the same grid's with no rain)");
        println!("| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |");
        println!("|---|---|---|---|---|");
        let (ra, rbb) = (resp(&rf.hydro, &rd.hydro, late, st), resp(&rf.hydro, &rd.hydro, st, dr));
        let rain = runs.first().map(|r| r.g.books.rain as f64 / 1e12).unwrap_or(0.0);
        // Water the rain left on the map: rain − its response (exact for any run length).
        let rs = rain - resp(&rf.hydro, &rd.hydro, settle, dr);
        for r in &runs {
            let (a, b) = (resp(&r.hydro, &r.dhydro, late, st), resp(&r.hydro, &r.dhydro, st, dr));
            let e = r.g.books.rain as f64 / 1e12 - resp(&r.hydro, &r.dhydro, settle, dr);
            println!("| {} | {:+.1} % | {:+.1} % | {:+.1} % | {:.0} m³ against {:.0} |", r.name, 100.0 * (a / ra - 1.0), 100.0 * (b / rbb - 1.0), 100.0 * (e - rs) / (rf.total as f64 / 1e12), e, rs);
        }
        // Where the water is at the end, split: the start-up water alone
        // (no-rain runs) and the rain's own water (wet less dry), each on
        // the 25.6 m blocks against the reference's. Only when both runs end
        // at the same minute.
        if rd.hydro.len() == minutes {
            let rt: i64 = rf.blocks.iter().sum();
            println!("\n## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split");
            println!("| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |");
            println!("|---|---|---|---|");
            for r in &runs {
                let (bw, bd) = (block(r), { let mut d = vec![0i64; 1600]; let g = r.dry.as_ref().unwrap(); let f = 64 / r.s;
                    for c in 0..g.nx * g.ny { d[((c / g.nx) / f) * 40 + (c % g.nx) / f] += g.m[c] } d });
                let l = |a: &dyn Fn(usize) -> i64, b: &dyn Fn(usize) -> i64| 100.0 * (0..1600).map(|k| (a(k) - b(k)).abs()).sum::<i64>() as f64 / rt as f64;
                println!("| {} | {:.1} % | {:.1} % | {:.1} % |", r.name, l(&|k| bw[k], &|k| rf.blocks[k]), l(&|k| bd[k], &|k| rd.blocks[k]),
                    l(&|k| bw[k] - bd[k], &|k| rf.blocks[k] - rd.blocks[k]));
            }
        }
        // Where the 6.4 m grids hold the rain at the end of the storm (WO12):
        // the rain's own water (wet − dry) per 6.4 m block against the
        // reference's, by the block's ground slope and by how much rain the
        // reference holds there, in five classes of equal count.
        if !rf.mid.is_empty() && !rd.mid.is_empty() {
            let n6 = 160;
            let gm: Vec<i64> = (0..n6 * n6).map(|k| { let (i, j) = (k % n6, k / n6); let mut t = 0; for yy in 0..16 { for xx in 0..16 { t += lat.ground[(j * 16 + yy) * N + i * 16 + xx] } } t / 256 }).collect();
            let slope: Vec<i64> = (0..n6 * n6).map(|k| { let (i, j) = (k % n6, k / n6);
                let dx = gm[j * n6 + (i + 1).min(n6 - 1)] - gm[j * n6 + i.saturating_sub(1)];
                let dy = gm[(j + 1).min(n6 - 1) * n6 + i] - gm[j.saturating_sub(1) * n6 + i];
                ((dx * dx + dy * dy) as f64).sqrt() as i64 }).collect();
            let rr: Vec<i64> = (0..n6 * n6).map(|k| rf.mid[k] - rd.mid[k]).collect();
            for (title, key) in [("ground slope", &slope), ("the reference's rain storage", &rr)] {
                for r in runs.iter().filter(|r| r.s >= 16 && !r.mid.is_empty() && !r.dmid.is_empty()) {
                    // Classes at the run's own resolution: its columns, by the mean key of their 6.4 m blocks.
                    let f = r.s / 16; // 6.4 m blocks per column side (1 or 4)
                    let nc = n6 / f;
                    let colkey: Vec<i64> = (0..nc * nc).map(|c| { let (i, j) = (c % nc, c / nc); let mut t = 0; for yy in 0..f { for xx in 0..f { t += key[(j * f + yy) * n6 + i * f + xx] } } t / (f * f) as i64 }).collect();
                    let colref: Vec<i64> = (0..nc * nc).map(|c| { let (i, j) = (c % nc, c / nc); let mut t = 0; for yy in 0..f { for xx in 0..f { t += rr[(j * f + yy) * n6 + i * f + xx] } } t }).collect();
                    let mut idx: Vec<usize> = (0..nc * nc).collect();
                    idx.sort_by_key(|&c| colkey[c]);
                    println!("\n## {}: the rain's own water at the end of the storm, per column, by {title} (five classes of equal count)", r.name);
                    println!("| class | reference, m³ | {}, m³ | error |", r.name);
                    println!("|---|---|---|---|");
                    for q in 0..5 {
                        let sl = &idx[q * idx.len() / 5..(q + 1) * idx.len() / 5];
                        let rsum: i64 = sl.iter().map(|&c| colref[c]).sum();
                        let v: i64 = sl.iter().map(|&c| r.mid[c] - r.dmid[c]).sum();
                        println!("| {} | {:.0} | {:.0} | {:+.1} % |", q + 1, rsum as f64 / 1e12, v as f64 / 1e12, 100.0 * (v as f64 / rsum as f64 - 1.0));
                    }
                }
            }
        }
        println!("reference response per minute from the rain's start: {}", (settle..dr).map(|i| format!("{:.0}", (rf.hydro[i] - rd.hydro[i]) as f64 / 1e12)).collect::<Vec<_>>().join(" "));
        for r in &runs { println!("{} response: {}", r.name, (settle..dr).map(|i| format!("{:.0}", (r.hydro[i] - r.dhydro[i]) as f64 / 1e12)).collect::<Vec<_>>().join(" ")) }
    }
    // Full hydrograph after the rain starts, every minute (for plots and checks).
    println!("\n## Outflow per minute from the rain's start, m³");
    println!("reference: {}", rf.hydro[settle..].iter().map(|h| format!("{:.0}", *h as f64 / 1e12)).collect::<Vec<_>>().join(" "));
    for r in &runs { println!("{}: {}", r.name, r.hydro[settle..].iter().map(|h| format!("{:.0}", *h as f64 / 1e12)).collect::<Vec<_>>().join(" ")) }
    if args.iter().any(|a| a == "--diag") {
        // Storage at the end by the block's slope (from its 40 cm ground), against the reference.
        let bm = water::subgrid::block_means(&lat.ground, N, 64);
        let slope: Vec<i64> = (0..1600).map(|c| { let (i, j) = (c % 40, c / 40);
            let gx = bm[j * 40 + (i + 1).min(39)] - bm[j * 40 + i.saturating_sub(1)];
            let gy = bm[(j + 1).min(39) * 40 + i] - bm[j.saturating_sub(1) * 40 + i];
            ((gx * gx + gy * gy) as f64).sqrt() as i64 }).collect();
        let mut srt = slope.clone(); srt.sort_unstable();
        let cut = [srt[400], srt[800], srt[1200]];
        let class = |c: usize| cut.iter().filter(|&&k| slope[c] >= k).count();
        eprintln!("slope quartile cuts (per mille): {:?}", cut.map(|k| k / 51_200));
        let tot = |b: &[i64]| { let mut t = [0i64; 4]; for c in 0..1600 { t[class(c)] += b[c] } t.map(|v| (v as f64 / 1e12) as i64) };
        eprintln!("reference end storage by slope quartile (flat→steep): {:?} m³", tot(&rf.blocks));
        for r in &runs { eprintln!("{}: {:?} m³", r.name, tot(&block(r)));
            let f = 64 / r.s; let mut d = vec![0i64; 1600];
            for c in 0..r.g.nx * r.g.ny { d[((c / r.g.nx) / f) * 40 + (c % r.g.nx) / f] += r.g.dead[c] }
            eprintln!("   of which dead: {:?} m³", tot(&d)) }
        let mut cap = vec![0i64; 1600];
        for k in 0..N * N { cap[((k / N) / 64) * 40 + (k % N) / 64] += (fill[k] - lat.ground[k]) * sample_area }
        eprintln!("hollow capacity (40 cm fill to spill): {:?} m³", tot(&cap));
    }
    // `--hollows` (work order 15): what the small hollows and the lake bodies hold at the end, with and without rain.
    if args.iter().any(|a| a == "--hollows") {
        let t160 = Tree::build(&lat.coarsen(4).ground, N / 4);
        let cap160: i64 = t160.small_hold(min100 / 16, 1, 1, N / 4, sample_area * 16).iter().sum();
        let cap40: i64 = tree40.as_ref().unwrap().small_hold(min100, 1, 1, N, sample_area).iter().sum();
        println!("\n## Small hollows (< 100 m³) and lake bodies at the end, m³ (work order 15)");
        println!("- capacity of the small hollows: {:.0} at 40 cm (the coarse grids'), {:.0} at 1.6 m (what the reference's ground resolves)", cap40 as f64 / 1e12, cap160 as f64 / 1e12);
        println!("| grid | small hollows, with rain | without | bodies, with rain | without |");
        println!("|---|---|---|---|---|");
        for r in &runs { if let (Some(p), Some(d)) = (&r.g.pools, r.dry.as_ref().and_then(|d| d.pools.as_ref())) {
            println!("| {} | {:.0} | {:.0} | {:.0} | {:.0} |", r.name, p.small.iter().sum::<i64>() as f64 / 1e12, d.small.iter().sum::<i64>() as f64 / 1e12, p.total() as f64 / 1e12, d.total() as f64 / 1e12);
        }}
    }
    // Where the water is at the end, compared on the 25.6 m blocks.
    println!("\n## Storage per 25.6 m block at the end, against the reference");
    let rb = &rf.blocks;
    let tot: i64 = rb.iter().sum();
    for r in &runs {
        let b = block(r);
        let l1: i64 = b.iter().zip(rb).map(|(a, c)| (a - c).abs()).sum();
        println!("- {}: L1 difference {:.1} % of the reference's storage", r.name, 100.0 * l1 as f64 / tot as f64);
    }
}

/// Storage per 25.6 m block (40 × 40 blocks), µg.
fn block(r: &Run) -> Vec<i64> {
    let f = 64 / r.s; let n = 40;
    let mut b = vec![0; n * n];
    for j in 0..r.g.ny { for i in 0..r.g.nx { b[(j / f) * n + i / f] += r.g.m[j * r.g.nx + i] } }
    b
}

/// What the comparison needs from the 1.6 m reference.
struct Reference { hydro: Vec<i64>, total: i128, blocks: Vec<i64>,
    /// Storage per 6.4 m block at the end of the storm (WO12; empty in older files).
    mid: Vec<i64> }

/// Storage per 6.4 m block (160²) of a grid of `s`-sample columns (s ≤ 16).
fn block6(g: &Grid, s: usize) -> Vec<i64> {
    let f = 16 / s; let n = 160;
    let mut b = vec![0; n * n];
    for j in 0..g.ny { for i in 0..g.nx { b[(j / f) * n + i / f] += g.m[j * g.nx + i] } }
    b
}

impl Reference {
    fn save(&self, f: &str) {
        let mut s = format!("# 1.6 m reference: outflow per minute (µg), total stored at the end (µg), storage per 25.6 m block (µg)\nhydro");
        for h in &self.hydro { s += &format!(" {h}") }
        s += &format!("\ntotal {}\nblocks", self.total);
        for b in &self.blocks { s += &format!(" {b}") }
        s += "\n";
        if !self.mid.is_empty() { s += "mid"; for b in &self.mid { s += &format!(" {b}") } s += "\n" }
        std::fs::write(f, s).unwrap();
    }
    fn load(f: &str) -> Reference {
        let s = std::fs::read_to_string(f).unwrap();
        let line = |k: &str| s.lines().find(|l| l.starts_with(k)).unwrap().split_whitespace().skip(1).map(|v| v.parse::<i128>().unwrap()).collect::<Vec<_>>();
        let mid = if s.lines().any(|l| l.starts_with("mid")) { line("mid").iter().map(|&v| v as i64).collect() } else { vec![] };
        Reference { hydro: line("hydro").iter().map(|&v| v as i64).collect(), total: line("total")[0], blocks: line("blocks").iter().map(|&v| v as i64).collect(), mid }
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
    for (p, r) in runs.iter().enumerate().take(4) {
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

/// One run's picture alone (640 px, as one panel of `write_frame`).
fn write_panel(path: &str, r: &Run, ground: &[i64]) {
    let px = 640;
    let mut img = vec![[16u8, 16, 16]; px * px];
    let mut zg = vec![0i64; px * px];
    for j in 0..px { for i in 0..px {
        let mut s = 0; for yy in 0..4 { for xx in 0..4 { s += ground[(j * 4 + yy) * N + i * 4 + xx] } }
        zg[j * px + i] = s / 16;
    }}
    let f = r.s / 4;
    let eta: Vec<i64> = (0..r.g.m.len()).map(|c| if r.g.m[c] == 0 { i64::MIN } else { r.g.stage(c) }).collect();
    for j in 0..px { for i in 0..px {
        let z = zg[j * px + i];
        let zx = zg[j * px + (i + 1).min(px - 1)];
        let zy = zg[((j + 1).min(px - 1)) * px + i];
        let shade = (128 + ((zx - z) - (zy - z)) / 2_000).clamp(40, 230) as u8;
        let d = eta[(j / f) * r.g.nx + i / f].saturating_sub(z);
        img[j * px + i] = if d > 2_000 {
            let t = (d as f64 / 2e6).min(1.0);
            [(30.0 * (1.0 - t)) as u8, (120.0 - 80.0 * t) as u8, (220.0 - 90.0 * t) as u8]
        } else if d > 200 { [90, 160, 230] } else { [shade, shade, (shade as u16 * 9 / 10) as u8] };
    }}
    let mut fh = std::fs::File::create(path).unwrap();
    write!(fh, "P6\n{px} {px}\n255\n").unwrap();
    fh.write_all(&img.iter().flat_map(|p| p.iter().copied()).collect::<Vec<u8>>()).unwrap();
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
