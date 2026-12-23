//! The plants' cost per hectare and memory per tree (WO25 gate: "cost per
//! hectare and memory per tree measured, with a budget proposal").
//!
//!   FV_THREADS=1   cargo run --release -p fv-plants --example budget -- trees [--years 5,20,50] [--species oak,...] [--ckpt DIR]
//!   FV_THREADS=1   cargo run --release -p fv-plants --example budget -- plot --plot meadow|woodland|edge [--size 100] [--age 20] [--reps 5] [--warm-light 30] [--cache DIR] [--lean] [--light plan-a|exact|per-part|one-part]
//!   FV_THREADS=all cargo run --release -p fv-plants --example budget -- plot ...
//!
//! `trees`: one open-grown tree of each species (oak, birch, spruce, hazel),
//! planted as a seedling in spring in a flat soil box (as the nursery does)
//! and read at midsummer of each listed year: graph nodes, heap bytes
//! (`Tree::memory_bytes`: the struct, `nodes` capacity × size_of::<Node>,
//! `root_skip`), and its save bytes (`Tree::encode`).
//!
//! `plot`: a `--size`² cell plot (10 cm cells; 100 = 10 m × 10 m) of
//! stone, soil and a full grass cell on every column:
//! - meadow: grass only;
//! - woodland: seedlings planted on a 2 m grid (2 500 stems/ha), oak, birch,
//!   spruce and hazel in turn, grown `--age` years with grass beneath;
//! - edge: woodland on the west half (x < size/2), meadow on the east half.
//!
//! The plot is grown from day 100 to midsummer-ish (day 160) of its last
//! year with 5-day steps and light every `--warm-light` days (a cheap warm-up), then measured
//! from that state, each timing `--reps` times on a fresh copy, median kept:
//! - flora memory (columns, col_at, trees, seed bank), heap and save bytes;
//! - growth clock, 30 plant-days at the default cadence (step 1 day, grass
//!   light every 7 days, tree light every 30 days), and the same 30 days
//!   with both light refreshes off: light = the difference;
//! - one grass light refresh (`Flora::refresh_light`) and one tree light
//!   refresh (every tree forced due, minus the same day not due);
//! - `--lean` skips the two 30-day runs with light on; the model (growth
//!   with light off + one grass refresh per 7 days + one tree refresh per
//!   30 days) stands in for them (the full runs check the model);
//! - `--cache DIR` keeps the warmed-up plot (world checkpoint and flora) to
//!   measure again without the warm-up, and the warm-up's yearly saves to
//!   resume it;
//! - `--light` picks how the measured runs take in light (default: the
//!   flora's default, the replay with one trace per part); the warm-up
//!   always uses the default, so one cache serves every method;
//! - the live clock: one engine tick of the plot and one `live::pulse`
//!   over every column (`every` = 1 so it fires), after 4 ticks to light it.
//!
//! `FV_THREADS=1` holds fv-core's pool to one thread; `all` (or unset) uses
//! the pool. Each time is given as wall / CPU seconds (CPU: this process's
//! user + system time over all threads, from /proc): on a shared machine
//! the wall time follows the load (printed with each run), the CPU time
//! is the work done.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::rng::hash;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::world::World;
use fv_plants::flora::Flora;
use fv_plants::grass::Column;
use fv_plants::live::{self, LiveTally};
use fv_plants::species::*;
use fv_plants::tree::{self, Node, Seed, Tree};
use std::mem::size_of;
use std::time::Instant;

const PLANT_DOY: u32 = 100;
const SOIL_TOP: usize = 5;

fn load() -> String { std::fs::read_to_string("/proc/loadavg").unwrap_or_default().trim().to_string() }

fn median(mut v: Vec<f64>) -> f64 { v.sort_by(|a, b| a.partial_cmp(b).unwrap()); v[v.len() / 2] }

fn secs<T>(f: impl FnOnce() -> T) -> (T, f64) { let t = Instant::now(); let r = f(); (r, t.elapsed().as_secs_f64()) }

/// This process's CPU time so far, s (user + system, all threads), from
/// /proc (Linux; 0 elsewhere): the work done, whatever the machine's load.
fn cpu_s() -> f64 {
    let Ok(stat) = std::fs::read_to_string("/proc/self/stat") else { return 0.0 };
    let f: Vec<&str> = stat.rsplit(')').next().unwrap_or("").split_whitespace().collect();
    let t = |k: usize| f.get(k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    (t(11) + t(12)) / 100.0
}

/// Wall and CPU seconds of `f`.
fn timed<T>(f: impl FnOnce() -> T) -> (T, f64, f64) { let (t0, c0) = (Instant::now(), cpu_s()); let r = f(); (r, t0.elapsed().as_secs_f64(), cpu_s() - c0) }

/// Stone 0–1, moist soil 2–5, optionally a full grass cell at 6, air above.
fn field(nx: usize, ny: usize, nz: usize, seed: u64, grass: bool) -> World {
    let t = fv_core::units::celsius(12);
    let mut w = World::new(nx, ny, nz, seed, t);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1_000, 2, t, &subs);
    let soil = Cell::solid_of(SOIL, 1_000, 150, t, &subs);
    let g = Cell::solid_of(GRASS, 1_000, 1_200, t, &subs);
    for y in 0..ny { for x in 0..nx {
        for z in 0..2 { w.set(x, y, z, stone) }
        for z in 2..=SOIL_TOP { w.set(x, y, z, soil) }
        if grass { w.set(x, y, SOIL_TOP + 1, g) }
    }}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

/// Height in cells for trees `years` old (as the nursery: ≤ 15 m of air).
fn nz_for(years: u32) -> usize { SOIL_TOP + 2 + (16 + 7 * years as usize).min(150) + 4 }

/// A flora seed whose tree 0 at (c, c) escapes background mortality for
/// `years` + 1 new years (the nursery's rule; starvation can still kill it).
fn spared(seed: u64, species: u8, c: usize, years: u32) -> u64 {
    let max_age = SPECIES[species as usize].max_age.max(1) as u64;
    (0u64..).map(|k| if k == 0 { seed } else { hash(seed, k, 0x5afe, 0) }).find(|&fs| {
        let ts = hash(fs, 0, c as u64, c as u64);
        (1..=years as u64 + 1).all(|y| hash(ts, 0, y, 0xdead) % 1_000_000 >= 4_600_000 / max_age)
    }).unwrap()
}

fn tree_save_bytes(t: &Tree) -> usize { let mut v = Vec::new(); t.encode(&mut v); v.len() }

// ------------------------------------------------------------------ trees

fn trees(years: &[u32], species: &[u8], ckpt: Option<&str>) {
    let last = *years.iter().max().unwrap();
    let n = if last <= 6 { 32 } else if last <= 12 { 48 } else { 64 };
    println!("== memory per tree: open-grown, read at midsummer (day 200); size_of::<Tree>() = {} B, size_of::<Node>() = {} B, MAX_NODES = {}", size_of::<Tree>(), size_of::<Node>(), tree::MAX_NODES);
    println!("   load {}", load());
    println!("{:<7} {:>5} {:>6} {:>6} {:>6} {:>8} {:>9} {:>8} {:>9} {:>6} {:>10}", "species", "years", "nodes", "live", "cap", "heap_B", "save_B", "height_m", "tissue_c", "trees", "grow_s/yr");
    for &sp in species {
        let name = SPECIES[sp as usize].name;
        let nz = nz_for(last);
        let c = n / 2;
        let fseed = spared(7, sp, c, last);
        let mut sorted = years.to_vec();
        sorted.sort();
        // Resume from the newest yearly checkpoint, if any.
        let mut start = None;
        if let Some(dir) = ckpt {
            std::fs::create_dir_all(dir).unwrap();
            for y in (1..=last).rev() {
                if let (Ok(w), Ok(f)) = (std::fs::read(format!("{dir}/{name}-y{y}.fvck")), std::fs::read(format!("{dir}/{name}-y{y}.flora"))) { start = Some((y, w, f)); break }
            }
        }
        let (mut sim, mut flora, mut done_y) = match start {
            Some((y, w, f)) => {
                let sim = fv_core::checkpoint::import(&w);
                let fl = load_flora(&sim, &f);
                eprintln!("{name}: resumed at year {y}");
                (sim, fl, y)
            }
            None => {
                let mut sim = Sim::new(field(n, n, nz, 7, false), Sky::afternoon());
                let mut flora = Flora::new(&sim, fseed, PLANT_DOY);
                flora.plant_tree(&mut sim, c, c, sp).expect("room to plant");
                (sim, flora, 0)
            }
        };
        flora.tree_light_every = 30;
        flora.step_days = 3;
        // Grow year by year to midsummer (day 200), reading at the listed years.
        while done_y < last {
            let from = if done_y == 0 { 0 } else { done_y * 365 + (200 - PLANT_DOY) };
            let y = done_y + 1;
            let (_, s) = secs(|| flora.grow_days(&mut sim, y * 365 + (200 - PLANT_DOY) - from));
            done_y = y;
            sim.sync();
            let t = &flora.trees[0];
            if sorted.contains(&y) {
                let tissue = t.claimed_cells(&sim.world).len();
                println!("{:<7} {:>5} {:>6} {:>6} {:>6} {:>8} {:>9} {:>8.1} {:>9} {:>6} {:>10.1}{}", name, y, t.nodes.len(), t.live_nodes(), t.nodes.capacity(), t.memory_bytes(), tree_save_bytes(t), t.height_cells(&sim.world) as f64 / 10.0, tissue, flora.trees.iter().filter(|t| t.alive).count(), s, if t.alive { "" } else { "  (dead)" });
            } else {
                eprintln!("{name}: year {y} grown in {s:.0} s, {} nodes, load {}", t.nodes.len(), load());
            }
            if let Some(dir) = ckpt {
                std::fs::write(format!("{dir}/{name}-y{y}.fvck"), fv_core::checkpoint::export(&sim)).unwrap();
                std::fs::write(format!("{dir}/{name}-y{y}.flora"), save_flora(&flora)).unwrap();
            }
        }
    }
}

/// The flora a tree-box run needs to resume (no grass: columns are re-found).
fn save_flora(f: &Flora) -> Vec<u8> {
    let mut o = Vec::new();
    for v in [f.seed, f.day, f.start_doy as u64, f.next_id as u64, f.germ_year as u64, f.recruits as u64, f.trees.len() as u64] { o.extend_from_slice(&v.to_le_bytes()) }
    for t in &f.trees { t.encode(&mut o) }
    tree::encode_seeds(&f.seeds, &mut o);
    // Columns' plant state (live shoot, roots, light), by position.
    o.extend_from_slice(&(f.columns.len() as u64).to_le_bytes());
    for c in &f.columns {
        o.extend_from_slice(&c.x.to_le_bytes());
        o.extend_from_slice(&c.y.to_le_bytes());
        for v in [c.live, c.roots, c.par_j] { o.extend_from_slice(&v.to_le_bytes()) }
    }
    o
}

fn load_flora(sim: &Sim, b: &[u8]) -> Flora {
    let u = |k: usize| u64::from_le_bytes(b[k * 8..k * 8 + 8].try_into().unwrap());
    let mut f = Flora::new(sim, u(0), u(2) as u32);
    f.day = u(1);
    f.next_id = u(3) as u32;
    f.germ_year = u(4) as u32;
    f.recruits = u(5) as u32;
    let mut at = 7 * 8;
    for _ in 0..u(6) { let (t, used) = Tree::decode(&b[at..]).expect("a tree"); f.trees.push(t); at += used }
    let (seeds, used) = tree::decode_seeds(&b[at..]).expect("a seed bank");
    f.seeds = seeds;
    at += used;
    if at + 8 <= b.len() {
        let n = u64::from_le_bytes(b[at..at + 8].try_into().unwrap()) as usize;
        at += 8;
        let nx = sim.world.nx;
        for _ in 0..n {
            let r = &b[at..at + 28];
            at += 28;
            let (x, y) = (u16::from_le_bytes([r[0], r[1]]) as usize, u16::from_le_bytes([r[2], r[3]]) as usize);
            let v = |k: usize| i64::from_le_bytes(r[4 + 8 * k..12 + 8 * k].try_into().unwrap());
            let i = f.col_at[y * nx + x];
            if i != u32::MAX { let c = &mut f.columns[i as usize]; c.live = v(0); c.roots = v(1); c.par_j = v(2) }
        }
    }
    f
}

// ------------------------------------------------------------------ plots

struct Plot { sim_world: World, flora: Flora, warm_s: f64 }

/// Plantings on a 2 m (20-cell) grid, species in turn, inside x < `x_max`.
fn plantings(n: usize, x_max: usize) -> Vec<(usize, usize, u8)> {
    let order = [OAK, BIRCH, SPRUCE, HAZEL];
    let mut v = Vec::new();
    let mut k = 0;
    for y in (10..n).step_by(20) { for x in (10..x_max).step_by(20) {
        v.push((x, y, order[(k + y / 20) % 4]));
        k += 1;
    }}
    v
}

fn build(kind: &str, n: usize, age: u32, warm_light: u32, cache: Option<&str>) -> Plot {
    let tag = cache.map(|d| { std::fs::create_dir_all(d).unwrap(); format!("{d}/{kind}-n{n}-a{age}-l{warm_light}") });
    if let Some(t) = &tag {
        if let (Ok(w), Ok(f)) = (std::fs::read(format!("{t}.fvck")), std::fs::read(format!("{t}.flora"))) {
            let sim = fv_core::checkpoint::import(&w);
            let mut flora = load_flora(&sim, &f);
            flora.step_days = 1;
            flora.light_every = 7;
            flora.tree_light_every = tree::LIGHT_EVERY;
            eprintln!("{kind} {n}: warm-up read from {t}");
            return Plot { sim_world: sim.world, flora, warm_s: 0.0 };
        }
    }
    let trees = kind != "meadow";
    let years = if trees { age } else { 1 };
    // A warm-up interrupted part way resumes from its newest yearly save.
    let part = |k: u32| tag.as_ref().map(|t| (format!("{t}.part{k}.fvck"), format!("{t}.part{k}.flora")));
    let resume = (1..years).rev().find_map(|k| { let (a, b) = part(k)?; Some((k, std::fs::read(a).ok()?, std::fs::read(b).ok()?)) });
    let (mut sim, mut flora, from) = match resume {
        Some((k, w, f)) => {
            let sim = fv_core::checkpoint::import(&w);
            let flora = load_flora(&sim, &f);
            eprintln!("{kind} {n}: warm-up resumed after year {k}");
            (sim, flora, k)
        }
        None => {
            let nz = if trees { nz_for(age) } else { 16 };
            let mut sim = Sim::new(field(n, n, nz, 11, true), Sky::afternoon());
            // The world rounds up to whole bricks: plant and count over all of it.
            let n = sim.world.nx;
            let mut flora = Flora::new(&sim, 11, PLANT_DOY);
            let x_max = match kind { "woodland" => n, "edge" => n / 2, _ => 0 };
            for (x, y, s) in plantings(n, x_max) {
                if flora.plant_tree(&mut sim, x, y, s).is_none() { eprintln!("couldn't plant {} at ({x}, {y})", SPECIES[s as usize].name) }
            }
            (sim, flora, 0)
        }
    };
    // Warm-up: cheap cadence, to day 160 of the last year (meadow: 1 year),
    // a year at a time.
    flora.step_days = 5;
    flora.light_every = warm_light;
    flora.tree_light_every = warm_light;
    let mut warm_s = 0.0;
    for k in from + 1..years {
        warm_s += secs(|| flora.grow_days(&mut sim, 365)).1;
        if let Some((a, b)) = part(k) {
            sim.sync();
            std::fs::write(a, fv_core::checkpoint::export(&sim)).unwrap();
            std::fs::write(b, save_flora(&flora)).unwrap();
        }
    }
    warm_s += secs(|| flora.grow_days(&mut sim, 60)).1;
    sim.sync();
    flora.step_days = 1;
    flora.light_every = 7;
    flora.tree_light_every = tree::LIGHT_EVERY;
    if let Some(t) = &tag {
        std::fs::write(format!("{t}.fvck"), fv_core::checkpoint::export(&sim)).unwrap();
        std::fs::write(format!("{t}.flora"), save_flora(&flora)).unwrap();
    }
    Plot { sim_world: sim.world.clone(), flora, warm_s }
}

fn fresh(p: &Plot) -> (Sim, Flora) { (Sim::new(p.sim_world.clone(), Sky::afternoon()), p.flora.clone()) }

fn plot(kind: &str, n: usize, age: u32, reps: usize, warm_light: u32, cache: Option<&str>, lean: bool, light: fv_plants::replay::Method) {
    let threads = std::env::var("FV_THREADS").unwrap_or("all".into());
    set_threads(&threads_list()[0]);
    let mut p = build(kind, n, age, warm_light, cache);
    p.flora.light_method = light;
    let n = p.sim_world.nx;
    let ha = 1e6 / (n as f64 * n as f64); // plots per hectare (10 cm cells: 1 000 × 1 000 to a hectare)
    let area_m2 = (n * n) as f64 / 100.0;
    let f = &p.flora;
    let alive = f.trees.iter().filter(|t| t.alive).count();
    println!("== plot {kind} {n}×{n} cells ({area_m2} m², ×{ha:.0} to a hectare), age {} y, FV_THREADS={threads}, world {}×{}×{} = {} cells × {} B", if kind == "meadow" { 0 } else { age }, p.sim_world.nx, p.sim_world.ny, p.sim_world.nz, p.sim_world.cells.len(), size_of::<Cell>());
    println!("   load {}; warm-up {:.1} s (5-day steps, light every {warm_light} days); light {light:?}", load(), p.warm_s);
    // ---- memory
    let col_b = f.columns.capacity() * size_of::<Column>() + f.col_at.capacity() * 4;
    let tree_b: usize = f.trees.iter().map(|t| t.memory_bytes()).sum::<usize>() + (f.trees.capacity() - f.trees.len()) * size_of::<Tree>();
    let seed_b = f.seeds.capacity() * size_of::<Seed>();
    let nodes: usize = f.trees.iter().map(|t| t.nodes.len()).sum();
    let max_nodes = f.trees.iter().map(|t| t.nodes.len()).max().unwrap_or(0);
    let tree_save: usize = f.trees.iter().map(tree_save_bytes).sum();
    let mut seed_save = Vec::new();
    tree::encode_seeds(&f.seeds, &mut seed_save);
    // Columns would save live + roots (2 × i64) each; there is no flora save yet.
    let col_save = f.columns.len() * 16;
    println!("   trees {} ({} alive, {:.0}/ha alive), nodes {} (max {}), seeds {} cohorts, recruits {}", f.trees.len(), alive, alive as f64 * ha, nodes, max_nodes, f.seeds.len(), f.recruits);
    println!("   memory heap B: columns+col_at {col_b}, trees {tree_b}, seeds {seed_b}, total {} → per ha {:.2} MB", col_b + tree_b + seed_b, (col_b + tree_b + seed_b) as f64 * ha / 1e6);
    println!("   save B: trees {tree_save}, seeds {}, columns (16 B each, no save fn) {col_save}, total {} → per ha {:.2} MB", seed_save.len(), tree_save + seed_save.len() + col_save, (tree_save + seed_save.len() + col_save) as f64 * ha / 1e6);
    println!("   engine cells (not flora): {:.1} MB here → {:.0} MB/ha", p.sim_world.cells.len() as f64 * size_of::<Cell>() as f64 / 1e6, p.sim_world.cells.len() as f64 * size_of::<Cell>() as f64 * ha / 1e6);
    // Timings, once per thread setting (FV_THREADS=1,all measures both from one warm-up).
    for threads in threads_list() {
        set_threads(&threads);
        println!("   timings with FV_THREADS={threads}, load {}", load());
        // ---- growth clock (each timing: wall and CPU seconds; median of `reps`)
        let days = 30u32;
        let mut t: std::collections::BTreeMap<&str, Vec<(f64, f64)>> = Default::default();
        let mut put = |k: &'static str, w: f64, c: f64| t.entry(k).or_default().push((w, c));
        for _ in 0..reps {
            if !lean {
                let (mut sim, mut fl) = fresh(&p);
                let (_, w, c) = timed(|| fl.grow_days(&mut sim, days));
                put("full", w / days as f64, c / days as f64);
            }
            let (mut sim, mut fl) = fresh(&p);
            fl.light_every = 0;
            fl.tree_light_every = u32::MAX;
            let (_, w, c) = timed(|| fl.grow_days(&mut sim, days));
            put("bare", w / days as f64, c / days as f64);
            if !lean {
                let (mut sim, mut fl) = fresh(&p);
                fl.step_days = 5;
                fl.light_every = 30;
                let (_, w, c) = timed(|| fl.grow_days(&mut sim, days));
                put("step5", w / days as f64, c / days as f64);
            }
            let (mut sim, mut fl) = fresh(&p);
            fl.step_days = 5;
            fl.light_every = 0;
            fl.tree_light_every = u32::MAX;
            let (_, w, c) = timed(|| fl.grow_days(&mut sim, days));
            put("bare5", w / days as f64, c / days as f64);
            let (mut sim, mut fl) = fresh(&p);
            let (_, w, c) = timed(|| fl.refresh_light(&mut sim));
            put("grass_light", w, c);
            if !p.flora.trees.is_empty() {
                let (mut sim, mut fl) = fresh(&p);
                fl.light_every = 0;
                for t in fl.trees.iter_mut() { t.light_age = u32::MAX / 2 }
                let (_, w1, c1) = timed(|| fl.grow_days(&mut sim, 1));
                let (mut sim, mut fl) = fresh(&p);
                fl.light_every = 0;
                fl.tree_light_every = u32::MAX;
                let (_, w0, c0) = timed(|| fl.grow_days(&mut sim, 1));
                put("tree_light", (w1 - w0).max(0.0), (c1 - c0).max(0.0));
            }
        }
        // ---- live clock
        for _ in 0..reps {
            let (mut sim, fl) = fresh(&p);
            for _ in 0..4 { sim.step() }
            let (_, w, c) = timed(|| sim.step());
            put("tick", w, c);
            let mut cols = fl.columns.clone();
            let mut tally = LiveTally::default();
            let (_, w, c) = timed(|| live::pulse(&mut sim, &mut cols, 1, &mut tally));
            put("pulse", w, c);
        }
        let m = |k: &str| -> (f64, f64) { t.get(k).map_or((0.0, 0.0), |v| (median(v.iter().map(|x| x.0).collect()), median(v.iter().map(|x| x.1).collect()))) };
        let (full, bare, step5, bare5, gl, tl, tick, pulse) = (m("full"), m("bare"), m("step5"), m("bare5"), m("grass_light"), m("tree_light"), m("tick"), m("pulse"));
        // The model: growth with light off, plus one grass refresh every 7
        // days and one tree refresh every 30 (default cadence), or both every
        // 30 days on 5-day steps.
        let model = (bare.0 + gl.0 / 7.0 + tl.0 / 30.0, bare.1 + gl.1 / 7.0 + tl.1 / 30.0);
        let model5 = (bare5.0 + (gl.0 + tl.0) / 30.0, bare5.1 + (gl.1 + tl.1) / 30.0);
        println!("   model ms per plant-day: default (1-day steps, grass light 7 d, tree light 30 d) {:.1} / {:.1}; 5-day steps, light 30 d {:.1} / {:.1}; light off on 5-day steps {:.2} / {:.2}", model.0 * 1e3, model.1 * 1e3, model5.0 * 1e3, model5.1 * 1e3, bare5.0 * 1e3, bare5.1 * 1e3);
        println!("   model per hectare s per plant-day: default {:.0} / {:.0}, 5-day steps + light 30 d {:.0} / {:.0}", model.0 * ha, model.1 * ha, model5.0 * ha, model5.1 * ha);
        println!("   (each figure: wall / CPU, median of {reps})");
        if lean {
            println!("   growth clock ms per plant-day (30 days, light off): {:.1} / {:.1}; per hectare s per plant-day {:.2} / {:.2}", bare.0 * 1e3, bare.1 * 1e3, bare.0 * ha, bare.1 * ha);
        } else {
            println!("   growth clock ms per plant-day (30 days): default {:.1} / {:.1}, light off {:.1} / {:.1} → light {:.1} / {:.1}; step 5 d + light 30 d {:.1} / {:.1}", full.0 * 1e3, full.1 * 1e3, bare.0 * 1e3, bare.1 * 1e3, (full.0 - bare.0) * 1e3, (full.1 - bare.1) * 1e3, step5.0 * 1e3, step5.1 * 1e3);
            println!("   per hectare s per plant-day: default {:.1} / {:.1}, growth {:.2} / {:.2}, light {:.1} / {:.1}; step 5 d + light 30 d {:.1} / {:.1}", full.0 * ha, full.1 * ha, bare.0 * ha, bare.1 * ha, (full.0 - bare.0) * ha, (full.1 - bare.1) * ha, step5.0 * ha, step5.1 * ha);
        }
        println!("   one grass light refresh {:.0} / {:.0} ms (per ha {:.0} / {:.0} s); one tree light refresh {:.0} / {:.0} ms (per ha {:.0} / {:.0} s)", gl.0 * 1e3, gl.1 * 1e3, gl.0 * ha, gl.1 * ha, tl.0 * 1e3, tl.1 * 1e3, tl.0 * ha, tl.1 * ha);
        println!("   live clock: one tick {:.0} / {:.0} ms, one pulse {:.2} / {:.2} ms ({:.2} % of a tick by CPU; at every 200 ticks {:.4} %); per ha: pulse {:.2} / {:.2} s, tick {:.0} / {:.0} s", tick.0 * 1e3, tick.1 * 1e3, pulse.0 * 1e3, pulse.1 * 1e3, pulse.1 / tick.1.max(1e-9) * 100.0, pulse.1 / tick.1.max(1e-9) / 2.0, pulse.0 * ha, pulse.1 * ha, tick.0 * ha, tick.1 * ha);
        let f2 = |v: (f64, f64)| format!("{:.3}/{:.3}", v.0 * 1e3, v.1 * 1e3);
        println!("RESULT light={light:?} kind={kind} n={n} age={age} threads={threads} ha_x={ha:.2} trees_alive={alive} nodes={nodes} heap_B={} save_B={} full_ms_day={} bare_ms_day={} step5_ms_day={} grass_light_ms={} tree_light_ms={} tick_ms={} pulse_ms={} bare5_ms_day={} model_ms_day={} model5_ms_day={}", col_b + tree_b + seed_b, tree_save + seed_save.len() + col_save, f2(full), f2(bare), f2(step5), f2(gl), f2(tl), f2(tick), f2(pulse), f2(bare5), f2(model), f2(model5));
    }
}

/// FV_THREADS: "1" (one thread), "all" or unset (fv-core's pool), or a list ("1,all").
fn threads_list() -> Vec<String> { std::env::var("FV_THREADS").unwrap_or("all".into()).split(',').map(String::from).collect() }

fn set_threads(t: &str) { fv_core::world::THREADS.store(if t == "1" { 1 } else { 0 }, core::sync::atomic::Ordering::Relaxed) }

fn main() {
    set_threads(&threads_list()[0]);
    let a: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str, d: &str| -> String { a.iter().position(|x| x == k).and_then(|i| a.get(i + 1).cloned()).unwrap_or(d.into()) };
    match a.first().map(String::as_str) {
        Some("trees") => {
            let years: Vec<u32> = get("--years", "5,20,50").split(',').map(|s| s.parse().unwrap()).collect();
            let species: Vec<u8> = get("--species", "oak,birch,spruce,hazel").split(',').map(|s| SPECIES.iter().position(|p| p.name == s).expect("species is oak, birch, spruce or hazel") as u8).collect();
            let ckpt = a.iter().position(|x| x == "--ckpt").and_then(|i| a.get(i + 1)).cloned();
            trees(&years, &species, ckpt.as_deref());
        }
        Some("plot") => {
            let size: usize = get("--size", "100").parse().unwrap();
            let age: u32 = get("--age", "20").parse().unwrap();
            let reps: usize = get("--reps", "5").parse().unwrap();
            let warm_light: u32 = get("--warm-light", "30").parse().unwrap();
            let cache = a.iter().position(|x| x == "--cache").and_then(|i| a.get(i + 1)).cloned();
            let lean = a.iter().any(|x| x == "--lean");
            use fv_plants::replay::{Method, Scatter};
            let light = match get("--light", "default").as_str() {
                "default" => Method::DEFAULT,
                "plan-a" => Method::PlanA,
                "exact" => Method::Replay(Scatter::Exact),
                "per-part" => Method::Replay(Scatter::PerPart),
                "one-part" => Method::Replay(Scatter::OnePart),
                other => panic!("--light is plan-a, exact, per-part or one-part, not {other}"),
            };
            for kind in get("--plot", "meadow").split(',') { plot(kind, size, age, reps, warm_light, cache.as_deref(), lean, light) }
        }
        _ => eprintln!("usage: budget trees [--years 5,20,50] [--species oak,birch,spruce,hazel] [--ckpt DIR] | budget plot --plot meadow,woodland,edge [--size 100] [--age 20] [--reps 5] [--warm-light 30] [--cache DIR] [--lean] [--light plan-a|exact|per-part|one-part]"),
    }
}
