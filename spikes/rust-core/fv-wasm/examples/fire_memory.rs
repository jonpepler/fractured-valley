//! [`fv_wasm::probe::fire`] natively, with a counting allocator: the
//! most memory held at once, and what's held every 20 ticks. The same run
//! in WebAssembly is `web/tests/memory.mjs`.
//!   cargo run --release -p fv-wasm --example fire_memory -- 100 400 1   (metres, ticks, detail)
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

fn main() {
    let a: Vec<u32> = std::env::args().skip(1).map(|v| v.parse().unwrap()).collect();
    let (m, ticks, detail) = (a.first().copied().unwrap_or(100), a.get(1).copied().unwrap_or(400), a.get(2).copied().unwrap_or(1));
    let mb = |b: usize| b as f64 / 1e6;
    fv_wasm::probe::fire(m, ticks, detail, |t, s| if t % 20 == 0 { eprintln!("tick {t}: {:.0} MB held, peak {:.0} MB; {}", mb(LIVE.load(Relaxed)), mb(PEAK.load(Relaxed)), s.stats()) });
    // The process's own high-water mark too (Linux), as a task manager shows it.
    let rss = std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmHWM:")).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())).map_or(0, |kb| kb * 1024);
    println!("{{\"metres\":{m},\"ticks\":{ticks},\"detail\":{detail},\"peak_bytes\":{},\"peak_rss_bytes\":{rss}}}", PEAK.load(Relaxed));
}
