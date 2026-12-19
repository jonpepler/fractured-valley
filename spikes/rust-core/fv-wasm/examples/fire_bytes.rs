//! Where a valley fire's memory goes: the dead-fuel gate's fire (50 m,
//! dry, 2 m/s, a flame held 120 ticks on open grass) run `ticks` ticks, then
//! what is held between ticks, the most held within the next tick, the
//! process's resident size, and the parts of the held memory this can see.
//!   cargo run --release -p fv-wasm --features fv-core/parallel --example fire_bytes -- 400
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() { let n = LIVE.fetch_add(l.size(), Relaxed) + l.size(); PEAK.fetch_max(n, Relaxed); }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { unsafe { System.dealloc(p, l) }; LIVE.fetch_sub(l.size(), Relaxed); }
}
#[global_allocator]
static A: Counting = Counting;

fn rss() -> usize { std::fs::read_to_string("/proc/self/statm").ok().and_then(|v| v.split_whitespace().nth(1)?.parse::<usize>().ok()).map_or(0, |p| p * 4096) }

fn main() {
    let ticks: u32 = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(400);
    let mb = |b: usize| b as f64 / 1e6;
    let mut s = fv_wasm::sandbox::Sandbox::generated_in(50, 7, 1_000).unwrap();
    // The dead_fuel gate's flame spot and wind (see that example).
    let (fx, fy) = (150, 342);
    let fz = s.ground(fx, fy);
    s.set_wind(904, -1_784);
    for k in 0..ticks {
        if k < 120 { for d in 0..9 { s.heat(fx + d % 3 - 1, fy + d / 3 - 1, fz, 500); } }
        s.step(1);
    }
    let held = LIVE.load(Relaxed);
    PEAK.store(held, Relaxed);
    s.step(1);
    let peak = PEAK.load(Relaxed);
    let sim = s.sim();
    let w = &sim.world;
    let cell = std::mem::size_of::<fv_core::cell::Cell>();
    let bricks = w.bricks();
    let cells = (w.cells.capacity() + w.next.capacity()) * cell;
    let light = (sim.light.incident.capacity() + sim.light.glow.capacity()) * 24 + sim.light.dose.capacity() * 8 + sim.light.absorbed.capacity() * 16;
    let lv = sim.levels.as_ref().unwrap();
    let nf = std::mem::size_of::<fv_core::levels::Fields>();
    let levels = (lv.coarse.capacity() + lv.register.capacity() + lv.dc.capacity()) * nf;
    let flow = sim.flow.vel.capacity() * 12 + sim.flow.pressure.capacity() * 8;
    let gs = w.gen.as_ref().unwrap();
    println!("  generator cache: {} bricks, {:.0} MB", gs.cached(), mb(gs.cache_bytes()));
    let (mut wn, mut wbricks, mut wcells, mut wnext) = (0, 0usize, 0usize, 0usize);
    for wb in sim.window_boxes.iter().flatten() { wn += 1; wbricks += wb.world.bricks(); wcells += wb.world.cells.capacity() * cell; wnext += wb.world.next.capacity() * cell; }
    let lights: usize = sim.lights.iter().map(|l| (l.incident.capacity() + l.glow.capacity()) * 24 + l.dose.capacity() * 8 + l.absorbed.capacity() * 16).sum();
    println!("  window boxes: {wn} of {} windows, {wbricks} bricks: cells {:.0} MB, next {:.0} MB, other windows' light {:.0} MB; levels' own report {:.0} MB", lv.windows.len(), mb(wcells), mb(wnext), mb(lights), mb(lv.bytes()));
    println!("after {ticks} ticks: {bricks} resident bricks ({} at 10 cm); held {:.0} MB between ticks, {:.0} MB at most in the next tick; resident {:.0} MB",
        w.index.keys.iter().filter(|k| !lv.is_coarse_key(**k)).count(), mb(held), mb(peak), mb(rss()));
    println!("  cells and next: {:.0} MB ({cell} B a cell, {:.2} MB a brick); light {:.0} MB; coarse fields, register, dc {:.0} MB ({} coarse cells × {nf} B); fine flow {:.0} MB; the rest held {:.0} MB ({:.2} MB a resident brick)",
        mb(cells), mb(2 * 512 * cell), mb(light), mb(levels), lv.coarse.len(), mb(flow), mb(held.saturating_sub(cells + light + levels + flow)), mb(held.saturating_sub(cells + light + levels + flow)) / bricks.max(1) as f64);
}
