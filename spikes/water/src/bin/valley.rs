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
    Cheap(u32, i64) }

const SIDE_CELLS: i64 = 4; // 40 cm samples
const N: usize = 2_560; // 1 024 m

struct Run { name: &'static str, g: Grid, s: usize, wall: f64, steps: u64, hydro: Vec<i64>, m0: Vec<i64>, pool0: i128 }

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
    let gen = generator(seed);
    eprintln!("seed {seed}, storm {storm} min at {} mm/h", rain_um / 1_000);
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
    let pooled = cheap || args.iter().any(|a| a == "--pools");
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
    let build = |name, s: usize, k, kf, how: How| {
        let n = N / s;
        let mut g = Grid::from_samples(n, n, s, &lat.ground, SIDE_CELLS * 100 * s as i64, k, kf);
        if how == How::Dead { g = g.with_dead_storage(&lat.ground, s, sample_area) }
        if matches!(how, How::Sills | How::PoolsSills) { g = g.with_spill_sills(&lat.ground, &fill, s) }
        if matches!(how, How::Pools | How::PoolsSills) { g = g.with_pools(tree40.clone().unwrap(), s, sample_area) }
        if how == How::Pools16 { g = g.with_pools(tree160.clone().unwrap(), s / 4, sample_area * 16) }
        if let How::Cheap(k, min_m3) = how {
            // Lakes of at least `min_m3` are bodies; smaller hollows are column dead storage.
            g = g.with_pools_min(tree40.as_ref().unwrap(), min_m3 * 1_000_000_000_000 / sample_area, s, sample_area);
            g.pools.as_mut().unwrap().relevel_every = k;
        }
        g.open = Open { x0: true, x1: true, y0: true, y1: true };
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
        Run { name, g, s, wall: 0.0, steps: 0, hydro: vec![], m0, pool0 }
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
                let t = Instant::now();
                for _ in 0..steps { g.rain(rain, dt); g.step(dt) }
                let all = t.elapsed().as_secs_f64() * 1e9 / (steps as f64 * n);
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
    if cheap {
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
    for r in &runs { eprintln!("{:12} {}² columns, {} B per column as stored, water {:.0} m³", r.name, r.g.nx, r.g.bytes_per_cell(), r.g.total() as f64 / 1e12) }

    let minutes = settle + storm + drain;
    let mut frame = 0;
    if let Some(d) = &frames { std::fs::create_dir_all(d).unwrap() }
    for minute in 0..minutes {
        let rain = if minute >= settle && minute < settle + storm { rain_um } else { 0 };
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
        None => Reference { hydro: runs[0].hydro.clone(), total: runs[0].g.total(), blocks: block(&runs[0]) },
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
struct Reference { hydro: Vec<i64>, total: i128, blocks: Vec<i64> }

impl Reference {
    fn save(&self, f: &str) {
        let mut s = format!("# 1.6 m reference: outflow per minute (µg), total stored at the end (µg), storage per 25.6 m block (µg)\nhydro");
        for h in &self.hydro { s += &format!(" {h}") }
        s += &format!("\ntotal {}\nblocks", self.total);
        for b in &self.blocks { s += &format!(" {b}") }
        s += "\n";
        std::fs::write(f, s).unwrap();
    }
    fn load(f: &str) -> Reference {
        let s = std::fs::read_to_string(f).unwrap();
        let line = |k: &str| s.lines().find(|l| l.starts_with(k)).unwrap().split_whitespace().skip(1).map(|v| v.parse::<i128>().unwrap()).collect::<Vec<_>>();
        Reference { hydro: line("hydro").iter().map(|&v| v as i64).collect(), total: line("total")[0], blocks: line("blocks").iter().map(|&v| v as i64).collect() }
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
