//! Memory per cell, measured with a counting allocator: what the world
//! stores (cells, next, tallies, the brick index and the sleep flags), what
//! the whole simulation keeps between ticks, and the most it holds at once
//! during a tick; with bricks asleep and all awake.
//!
//!     cargo run --release -p fv-core --example pool_memory
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::crib_and_tree;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::{GRASS, SOIL, STONE};
use fv_core::units::*;
use fv_core::world::World;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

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

fn deep() -> Sim {
    let n = 48;
    let mut w = World::new(n, n, 32, 7, celsius(18));
    let subs = w.subs.clone();
    let t = celsius(18);
    let (stone, soil, grass) = (Cell::solid_of(STONE, 1000, 2, t, &subs), Cell::solid_of(SOIL, 1000, 150, t, &subs), Cell::solid_of(GRASS, 1000, 200, t, &subs));
    for z in 0..16 { for y in 0..n { for x in 0..n { w.set(x, y, z, if z < 12 { stone } else { soil }) } } }
    for y in 0..n { for x in 0..n { w.set(x, y, 16, grass) } }
    let mut sim = Sim::new(w, Sky::afternoon());
    for t in 0..40 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: 24, y: 24, z: 16, energy: joules(250) } }) }
    sim
}

fn tree() -> Sim {
    let (w, torch) = crib_and_tree(4, 48, 48, true);
    let mut sim = Sim::new(w, Sky::afternoon());
    for t in 0..200 { for (i, p) in torch.iter().enumerate().filter(|(i, _)| i % 3 == 0) { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: p[0] as u16, y: p[1] as u16, z: p[2] as u16, energy: joules(500) } }) } }
    sim
}

fn main() {
    // fv-core's thread pool keeps per-thread buffers: start it first so they
    // aren't counted against the first scene.
    { let mut s = deep(); s.step(); }
    for (name, make) in [("deep", deep as fn() -> Sim), ("tree-dead", tree)] {
        for sleep in [true, false] {
            let base = LIVE.load(Relaxed);
            let mut sim = make();
            sim.world.sleep.enabled = sleep;
            for _ in 0..30 { sim.step() }
            let cells = sim.world.cells.len() as f64;
            let w = &sim.world;
            let s = &w.sleep;
            let vec_bytes = |len: usize, each: usize| (len * each) as f64;
            let world = vec_bytes(w.cells.capacity() + w.next.capacity(), std::mem::size_of::<Cell>())
                + vec_bytes(w.tallies.capacity(), std::mem::size_of::<fv_core::world::Tally>())
                + vec_bytes(w.index.keys.capacity(), 12) + vec_bytes(w.index.neighbours.capacity(), 104) + vec_bytes(w.bricks(), 4)
                + vec_bytes(s.awake.len() * 5, 1) + vec_bytes(s.changed.len(), 64);
            let resident = (LIVE.load(Relaxed) - base) as f64;
            PEAK.store(LIVE.load(Relaxed), Relaxed);
            let before = LIVE.load(Relaxed);
            for _ in 0..10 { sim.step() }
            let peak = (PEAK.load(Relaxed) - base) as f64;
            let _ = before;
            println!("{name}, sleeping {}: {} of {} bricks asleep; world {:.1} B/cell, simulation between ticks {:.1} B/cell, peak during a tick {:.1} B/cell",
                if sleep { "on" } else { "off" }, sim.world.sleep.asleep, sim.world.bricks(), world / cells, resident / cells, peak / cells);
            drop(sim);
        }
    }
}
