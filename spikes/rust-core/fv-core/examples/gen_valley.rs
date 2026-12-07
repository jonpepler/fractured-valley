//! A generated valley on the sparse World and sparse levels: what a world
//! costs as its area grows, with and without a small grass fire.
//!
//! The box is a square of the default generator's valley (`gen::Params`),
//! centred across the river, its full height span from `column_span` (plus
//! two layers of air). Nothing is resident at the start; a fire refines
//! the bricks it is lit in, and the levels follow what happens.
//!
//!     SIDE=64,256,1000 FIRE=0,1 TICKS=300 cargo run --release -p fv-core --example gen_valley
//!
//! `RISE` sets `Tags::rise` (mK). `TOL=0` runs with no tolerance (exact; level bricks are let go only
//! when exactly at the background). `SAVE=1` also exports a checkpoint,
//! imports it, and checks both carry on with the same hash. `FV_THREADS=1`
//! runs single-threaded (the hash must not change).
use fv_core::gen::{Edits, Generator, Params as GenParams};
use fv_core::levels::{Params, DEFAULT_TOL};
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::GRASS;
use fv_core::units::*;
use fv_core::world::B;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() { let now = LIVE.fetch_add(l.size(), Relaxed) + l.size(); PEAK.fetch_max(now, Relaxed); }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { unsafe { System.dealloc(p, l) }; LIVE.fetch_sub(l.size(), Relaxed); }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, n) };
        if !q.is_null() {
            if n >= l.size() { let now = LIVE.fetch_add(n - l.size(), Relaxed) + n - l.size(); PEAK.fetch_max(now, Relaxed); } else { LIVE.fetch_sub(l.size() - n, Relaxed); }
        }
        q
    }
}
#[global_allocator]
static A: Counting = Counting;

fn mib(b: usize) -> f64 { b as f64 / (1u64 << 20) as f64 }

/// The box: corner key and size in bricks, for a square `side_m` across.
fn region(gen: &Generator, side_m: usize) -> ([i32; 3], [usize; 3]) {
    let n = (side_m * 10).div_ceil(B) as i32;
    let x0 = ((gen.params().valley_x as i32) / B as i32 - n / 2).max(0);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in 0..n { for bx in x0..x0 + n {
        let (f, l) = gen.column_span(bx, by);
        lo = lo.min(f);
        hi = hi.max(l);
    }}
    ([x0, 0, lo], [n as usize, n as usize, (hi - lo + 1 + 2) as usize])
}

/// A grass cell near a fixed place (box coordinates).
fn grass_near_middle(gen: &Generator, corner: [i32; 3], size: [usize; 3]) -> [usize; 3] {
    // The same place in every box (inside the smallest): 30 cells beside
    // the valley's mean course, 32 m along it.
    let _ = size;
    let (cx, cy) = (gen.params().valley_x, 320i64);
    for r in 0..2_000i64 {
        for dx in -r..=r { for dy in [-r, r] {
            let (x, y) = (cx + dx + 30, cy + dy);
            let h = gen.height(x, y);
            let z = h + 1;
            let key = [x.div_euclid(8) as i32, y.div_euclid(8) as i32, z.div_euclid(8) as i32];
            let l = ((z.rem_euclid(8) * 8 + y.rem_euclid(8)) * 8 + x.rem_euclid(8)) as usize;
            // Grass (not a tree or the water).
            let ok = gen.brick(key).cell(l).substance == GRASS;
            if ok { return [(x - corner[0] as i64 * 8) as usize, (y - corner[1] as i64 * 8) as usize, (z - corner[2] as i64 * 8) as usize] }
        }}
    }
    panic!("no grass near the middle")
}

fn run(side_m: usize, fire: bool, ticks: u64, tol: bool, save: bool) {
    let base = LIVE.load(Relaxed);
    // `SEED` (default 7) and `CLIMATE`: `afternoon` (default: the
    // generator's climate, 15 °C, ~50 % humidity, afternoon sky), `dry`
    // (25 °C, 26 % humidity, afternoon sky) or `night` (5 °C, 88 %, night sky).
    let seed: u64 = std::env::var("SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(7);
    let climate = std::env::var("CLIMATE").unwrap_or_default();
    let mut gp = GenParams::default();
    let mut sky = Sky::afternoon();
    let set = |gp: &mut GenParams, t0: i64, vapour: i64| { gp.climate.t0 = celsius(t0); gp.climate.vapour_per_l = vapour; gp.climate.ground = Temperature(celsius(t0).0 - 6_500 * 120 * fv_core::substance::CELL_MM / 1_000_000) };
    match climate.as_str() { "dry" => set(&mut gp, 25, 6_000), "night" => { set(&mut gp, 5, 6_000); sky = Sky::NIGHT } _ => {} }
    let gen = Generator::new(seed, gp);
    let t0 = Instant::now();
    let (corner, size) = region(&gen, side_m);
    let span_s = t0.elapsed().as_secs_f64();
    let ambient_layer = (gen.params().floor_z / B as i64) as i32;
    let w = gen.pool(Edits::new(), corner, size, ambient_layer);
    let mut sim = Sim::new(w, sky);
    let mut p = Params { sparse: true, ..Params::default() };
    if !tol { p.tol = [0; fv_core::levels::NF] }
    // `RISE` (mK): how much a coarse cell holding fuel may warm between
    // regrids before it refines (`Tags::rise`, default 1 K).
    if let Some(r) = std::env::var("RISE").ok().and_then(|v| v.parse().ok()) { p.tags.rise = r }
    let _ = DEFAULT_TOL;
    let mut fine = Vec::new();
    let heat: i64 = std::env::var("HEAT").ok().and_then(|v| v.parse().ok()).unwrap_or(400);
    if fire {
        let g = grass_near_middle(&gen, corner, size);
        let mut seq = 0;
        for t in 0..100 { for dy in 0..4 { for dx in 0..4 {
            let (x, y, z) = (g[0] + dx, g[1] + dy, g[2]);
            seq += 1;
            sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(heat) } });
        }}}
        for dy in 0..4 { for dx in 0..4 { let k = [((g[0] + dx) / B) as i32, ((g[1] + dy) / B) as i32, (g[2] / B) as i32]; if !fine.contains(&k) { fine.push(k) } } }
    }
    sim.enable_levels_gen(p, &fine);
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at the start");
    let (mut ms, mut live_sum, mut peak_max, mut n) = (0f64, 0usize, 0usize, 0u64);
    let (mut ms_late, mut n_late) = (0f64, 0u64);
    let mut most_level = 0;
    let mut noise: Vec<Vec<i64>> = vec![Vec::new(); fv_core::levels::NF];
    let mut most_res = 0;
    for t in 1..=ticks {
        PEAK.store(LIVE.load(Relaxed), Relaxed);
        let t0 = Instant::now();
        sim.step();
        let dt = t0.elapsed().as_secs_f64() * 1e3;
        ms += dt;
        if t > ticks / 2 { ms_late += dt; n_late += 1 }
        live_sum += LIVE.load(Relaxed) - base;
        peak_max = peak_max.max(PEAK.load(Relaxed) - base);
        n += 1;
        let l = sim.levels.as_ref().unwrap();
        most_level = most_level.max(l.slots.len());
        most_res = most_res.max(sim.world.bricks());
        // `NOISE=1` (with `HEAT=0`): what quiet 10 cm ground does to the
        // coarse air round it, per field: every uncovered level cell's
        // deviation from the background, each coarse step after tick 40.
        if std::env::var("NOISE").is_ok() && t > 40 && t % 4 == 0 {
            for c in 0..l.coarse.len() { if l.covered(c) { continue } let d = l.deviation(c, sim.world.ambient);
                for f in 0..fv_core::levels::NF { noise[f].push(d[f]) } }
        }
        if std::env::var("VERBOSE").is_ok() && t % 10 == 0 {
            let fire = l.fire_bricks(&sim.world).iter().filter(|&&f| f).count();
            let refined = (0..l.slots.len()).filter(|&s| !l.is_coarse[s]).count();
            let g = l.gen.as_ref().unwrap();
            let mut over = [0usize; fv_core::levels::NF];
            let mut worst = [0i64; fv_core::levels::NF];
            for c in 0..l.coarse.len() { if l.covered(c) { continue } for f in 0..fv_core::levels::NF { let d = (l.coarse[c][f] - g.bg[c][f]).abs(); if d > l.p.tol[f] { over[f] += 1 } worst[f] = worst[f].max(d) } }
            eprintln!("   cells over tol per field {over:?}, worst {worst:?}");
            eprintln!("t {t}: {dt:.0} ms, resident {}, refined {refined}, fire bricks {fire}, level bricks {}, windows {:?}, live {:.0} MiB", sim.world.bricks(), l.slots.len(), l.windows, mib(LIVE.load(Relaxed) - base));
        }
        if t % 50 == 0 || t == ticks || std::env::var("CHECK").is_ok() {
            assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {t}");
            assert!(sim.world.first_impossible().is_none(), "impossible at tick {t}");
            assert!(l.first_impossible().is_none(), "coarse impossible at tick {t}");
        }
    }
    if std::env::var("NOISE").is_ok() {
        let q = |v: &mut Vec<i64>, p: usize| { v.sort_unstable(); if v.is_empty() { 0 } else { v[(v.len() - 1) * p / 1000] } };
        let p999: Vec<i64> = noise.iter_mut().map(|v| q(v, 999)).collect();
        let p99: Vec<i64> = noise.iter_mut().map(|v| q(v, 990)).collect();
        let max: Vec<i64> = noise.iter_mut().map(|v| q(v, 1000)).collect();
        println!("noise over {} samples: p99 {p99:?}, p99.9 {p999:?}, max {max:?}", noise[0].len());
    }
    let l = sim.levels.as_ref().unwrap();
    let g = l.gen.as_ref().unwrap();
    let wg = sim.world.gen.as_ref().unwrap();
    let total_bricks = size[0] * size[1] * size[2];
    let edited = wg.edits.bricks();
    let kept_edited = wg.edits.keys().into_iter().filter(|k| sim.world.index.slot([k[0] - corner[0], k[1] - corner[1], k[2] - corner[2]]).is_none()).count();
    let t_save = Instant::now();
    let bytes = fv_core::checkpoint::export(&sim);
    let save_ms = t_save.elapsed().as_secs_f64() * 1e3;
    let record = l.coarse_record(&sim.world);
    let b = &sim.books;
    println!(
        "side {side_m:5} m ({}x{}x{} bricks, {:.1} M; span {:.1}s) fire {} tol {} | {:6.2} ms/tick (second half {:6.2}) | live {:7.2} MiB mean, peak {:7.2} MiB | resident {} (most {most_res}), level bricks {} (most {most_level}; let go {}, added {}), kept (edited, not resident) {kept_edited}, edited {edited}, generated-only {} | save {:.1} KiB ({} coarse record cells, export {save_ms:.0} ms) | climate store {} J, gases {:?} µg | hash {:016x}",
        size[0], size[1], size[2], total_bricks as f64 / 1e6, span_s, fire as u8, tol as u8, ms / ticks as f64, ms_late / n_late.max(1) as f64, mib(live_sum / n as usize), mib(peak_max),
        sim.world.bricks(), l.slots.len(), g.released, g.added, total_bricks - sim.world.bricks() - kept_edited, bytes.len() as f64 / 1024.0, record.len(),
        b.climate_thermal / 1_000_000, b.climate_gas, sim.hash()
    );
    println!("    {}", parts(&sim));
    if save {
        let mut b2 = fv_core::checkpoint::import(&bytes);
        assert_eq!(b2.hash(), sim.hash(), "the imported world hashes the same");
        for t in 0..20 {
            sim.step();
            b2.step();
            assert_eq!(b2.hash(), sim.hash(), "tick {t} after import");
        }
        assert_eq!((b2.energy_gap(), b2.mass_gap()), (0, 0));
        println!("    save: import, then 20 ticks, same hash every tick");
    }
}

fn parts(sim: &Sim) -> String {
    let w = &sim.world;
    let cell = core::mem::size_of::<fv_core::cell::Cell>();
    let pool = (w.cells.capacity() + w.next.capacity()) * cell;
    let g = w.gen.as_ref().unwrap();
    let edits = g.edits.memory_bytes();
    let cache = g.cache_bytes();
    let lv = sim.levels.as_ref().map_or(0, |l| l.bytes());
    let flow = sim.flow.vel.capacity() * 12 + sim.flow.pressure.capacity() * 8 + sim.flow.edge.as_ref().map_or(0, |e| e.others.iter().map(|o| o.vel.capacity() * 12 + o.pressure.capacity() * 8).sum());
    let light = sim.light.incident.capacity() * 24 + sim.light.glow.capacity() * 24 + sim.light.dose.capacity() * 8;
    let wins: usize = sim.window_boxes.iter().flatten().map(|b| (b.world.cells.capacity() + b.world.next.capacity()) * cell).sum();
    format!("pool {:.2} + edits {:.2} + generator cache {:.2} ({} bricks) + levels {:.2} + flow {:.2} + light {:.2} + window boxes {:.2} MiB", mib(pool), mib(edits), mib(cache), g.cached(), mib(lv), mib(flow), mib(light), mib(wins))
}

fn main() {
    if std::env::var("FV_THREADS").ok().as_deref() == Some("1") { fv_core::world::THREADS.store(1, Relaxed) }
    { let _ = Generator::new(1, GenParams::default()).brick([0, 0, 0]); }
    let ticks: u64 = std::env::var("TICKS").ok().and_then(|v| v.parse().ok()).unwrap_or(300);
    let sides: Vec<usize> = std::env::var("SIDE").ok().map(|v| v.split(',').map(|s| s.parse().unwrap()).collect()).unwrap_or(vec![64, 256, 1000]);
    let fires: Vec<bool> = std::env::var("FIRE").ok().map(|v| v.split(',').map(|s| s == "1").collect()).unwrap_or(vec![false, true]);
    let tol = std::env::var("TOL").ok().as_deref() != Some("0");
    let save = std::env::var("SAVE").ok().as_deref() == Some("1");
    for &side in &sides { for &fire in &fires { run(side, fire, ticks, tol, save) } }
}
