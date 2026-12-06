//! What a mostly quiet world costs on two levels, as its quiet area grows:
//! memory (a counting allocator), wall time per tick and cell-steps.
//!
//! The scene is tests/levels.rs's strip (grass along the floor of a box
//! 1.6 m wide and 1.6 m tall, wind 1 m/s), made longer: NX cells long
//! (default 256, the 25.6 m strip). FIRE=0 lights nothing; otherwise the
//! grass at x = 0.2–0.4 m is heated for 5 s, as in the tests. Bricks from
//! x = 1.6 m start coarse.
//!
//!     NX=256,512,1024,2048 TICKS=200 cargo run --release -p fv-core --example quiet_valley
//!
//! Levels run on the sparse pool unless `SPARSE=0`. `FINE=1` also runs the same strip all at 10 cm. With `--features
//! phase-timing` each run prints its phase times when it ends.
use fv_core::cell::Cell;
use fv_core::levels::Params;
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::GRASS;
use fv_core::units::*;
use fv_core::world::World;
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

const NY: usize = 16;
const NZ: usize = 16;

fn strip(nx: usize, fire: bool) -> Sim {
    let w = World::new(nx, NY, NZ, 3, celsius(15));
    let mut sim = Sim::new(w, Sky::NIGHT);
    sim.flow.wind_mean = [1_000, 0];
    let subs = sim.world.subs.clone();
    let grass = Cell::solid_of(GRASS, 1000, 100, celsius(15), &subs);
    for y in 0..NY { for x in 0..nx { sim.world.set(x, y, 0, grass) } }
    sim.books = fv_core::ledger::Books::open(&sim.world);
    if fire {
        let mut seq = 0;
        for t in 0..100 { for x0 in fires() { for y in 0..NY { for x in x0..x0 + 2 {
            seq += 1;
            sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: 0, energy: joules(400) } });
        }}}}
    }
    sim
}

/// Where fires are lit (x of the first lit cell): `FIRES` (default 2).
fn fires() -> Vec<usize> { std::env::var("FIRES").ok().map(|v| v.split(',').map(|s| s.parse().unwrap()).collect()).unwrap_or(vec![2]) }

fn mib(b: usize) -> f64 { b as f64 / (1u64 << 20) as f64 }

fn run(nx: usize, fire: bool, levels: bool, ticks: u64) {
    let base = LIVE.load(Relaxed);
    let mut sim = strip(nx, fire);
    if levels {
        let f = fires();
        let start: Vec<bool> = sim.world.index.keys.iter().map(|k| f.iter().all(|&x0| (k[0] - (x0 / 8) as i32).abs() > 1)).collect();
        let sparse = std::env::var("SPARSE").ok().as_deref() != Some("0");
        sim.enable_levels(Params { sparse, ..Params::default() }, &start);
    }
    let cells = nx * NY * NZ;
    let (mut ms, mut live_sum, mut peak_max, mut n) = (0f64, 0usize, 0usize, 0u64);
    let (mut ms_late, mut n_late) = (0f64, 0u64);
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
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {t}");
        assert!(sim.world.first_impossible().is_none(), "impossible at tick {t}");
        if let Some(l) = sim.levels.as_ref() { assert!(l.first_impossible().is_none(), "coarse impossible at tick {t}") }
    }
    let (fine_steps, coarse_steps, coarse_bricks) = match sim.levels.as_ref() {
        Some(l) => (l.fine_cell_steps, l.coarse_cell_steps, l.coarse_bricks()),
        None => (cells as u64 * ticks, 0, 0),
    };
    if let Some(l) = sim.levels.as_ref() {
        if std::env::var("BG").is_ok() {
            let (mut n, mut dev, mut dmax) = (0, 0, [0i64; 2]);
            for c in 0..l.coarse.len() {
                if l.covered(c) { continue }
                n += 1;
                let b = l.background(&sim.world, c);
                if b != l.coarse[c] { dev += 1; dmax[0] = dmax[0].max((b[0] - l.coarse[c][0]).abs()); dmax[1] = dmax[1].max((b[fv_core::levels::ENERGY] - l.coarse[c][fv_core::levels::ENERGY]).abs()) }
            }
            eprintln!("coarse cells {n}, differing from background {dev}, max |d| gas0 {} energy {}", dmax[0], dmax[1]);
        }
    }
    println!(
        "{} nx {nx:5} ({:5.1} m) fire {} levels {} | {:6.1} ms/tick (second half {:6.1}) | live {:7.1} MiB mean, peak {:7.1} MiB | fine cell-steps/tick {:8.0} ({:.3}x of all-10cm) coarse cell-steps {} | coarse bricks at end {}/{} | resident bricks {} | hash {:016x}\n    {}",
        match sim.levels.as_ref() { Some(l) if l.p.sparse => "sparse", Some(_) => "dense ", None => "fine  " }, nx as f64 / 10.0, fire as u8, levels as u8, ms / ticks as f64, ms_late / n_late.max(1) as f64, mib(live_sum / n as usize), mib(peak_max),
        fine_steps as f64 / ticks as f64, fine_steps as f64 / (cells as f64 * ticks as f64), coarse_steps, coarse_bricks, sim.levels.as_ref().map_or(sim.world.bricks(), |l| l.box_bricks()), sim.world.bricks(), sim.hash(), parts(&sim)
    );
}

/// What the state holds between ticks, by part, MiB: the pool's cells
/// (state and scratch), kept solids, the level state, the fine flow, light.
fn parts(sim: &Sim) -> String {
    let w = &sim.world;
    let cell = core::mem::size_of::<Cell>();
    let pool = (w.cells.capacity() + w.next.capacity()) * cell;
    let kept: usize = w.kept.values().map(|k| k.bytes()).sum();
    let lv = sim.levels.as_ref().map_or(0, |l| l.bytes());
    let flow = sim.flow.vel.capacity() * 12 + sim.flow.pressure.capacity() * 8;
    let light = sim.light.incident.capacity() * 24 + sim.light.glow.capacity() * 24 + sim.light.dose.capacity() * 8;
    format!("pool {:.2} + kept {:.2} ({} bricks) + levels {:.2} + flow {:.2} + light {:.2} MiB", mib(pool), mib(kept), w.kept.len(), mib(lv), mib(flow), mib(light))
}

fn main() {
    // Start the thread pool first, so its buffers aren't counted.
    { let _ = strip(16, false); }
    let ticks: u64 = std::env::var("TICKS").ok().and_then(|v| v.parse().ok()).unwrap_or(200);
    let nxs: Vec<usize> = std::env::var("NX").ok().map(|v| v.split(',').map(|s| s.parse().unwrap()).collect()).unwrap_or(vec![256]);
    let fires: Vec<bool> = match std::env::var("FIRE").ok().as_deref() { Some("0") => vec![false], Some("1") => vec![true], _ => vec![true, false] };
    let fine = std::env::var("FINE").ok().as_deref() == Some("1");
    for &nx in &nxs {
        for &fire in &fires {
            if fine { run(nx, fire, false, ticks) }
            run(nx, fire, true, ticks);
        }
    }
}
