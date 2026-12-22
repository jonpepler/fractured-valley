//! Memory allocations per tick in the crib fire (`fv_wasm::bench`): how
//! many, how many bytes, and how many big ones (≥ 128 KiB: what glibc's
//! malloc hands to mmap by default, each a fresh mapping and page faults).
//!   RAYON_NUM_THREADS=3 cargo run --release -p fv-wasm --features fv-core/parallel --example crib_allocs -- 50 150 10
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

struct Counting;
static COUNT: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
static BIG: AtomicU64 = AtomicU64::new(0);
static BIG_BYTES: AtomicU64 = AtomicU64::new(0);

static TRACE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
thread_local! { static IN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) } }
static SITES: std::sync::Mutex<Vec<(String, u64, u64)>> = std::sync::Mutex::new(Vec::new());

/// With TRACE: who asks for the big ones (the first fv_core frames).
fn trace(size: usize) {
    if IN.with(|f| f.replace(true)) { return }
    let bt = std::backtrace::Backtrace::force_capture().to_string();
    let frames: Vec<&str> = bt.lines().filter(|l| l.contains("fv_core::") && !l.contains(" at ")).map(|l| l.trim().trim_start_matches(|c: char| c.is_ascii_digit() || c == ':' || c == ' ')).take(3).collect();
    let key = frames.join(" < ");
    let mut v = SITES.lock().unwrap();
    match v.iter_mut().find(|e| e.0 == key) { Some(e) => { e.1 += 1; e.2 += size as u64 } None => v.push((key, 1, size as u64)) }
    drop(v);
    IN.with(|f| f.set(false));
}

fn note(size: usize) {
    if size >= 128 << 10 && TRACE.load(Relaxed) { trace(size) }
    COUNT.fetch_add(1, Relaxed);
    BYTES.fetch_add(size as u64, Relaxed);
    if size >= 128 << 10 { BIG.fetch_add(1, Relaxed); BIG_BYTES.fetch_add(size as u64, Relaxed); }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { note(l.size()); unsafe { System.alloc(l) } }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 { note(l.size()); unsafe { System.alloc_zeroed(l) } }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 { note(n); unsafe { System.realloc(p, l, n) } }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { unsafe { System.dealloc(p, l) } }
}

#[global_allocator]
static A: Counting = Counting;

fn main() {
    let a: Vec<u32> = std::env::args().skip(1).map(|v| v.parse().unwrap()).collect();
    let (m, warm, ticks) = (a.first().copied().unwrap_or(50), a.get(1).copied().unwrap_or(150), a.get(2).copied().unwrap_or(10));
    let mut s = fv_wasm::bench::crib_scene(m, warm).unwrap_or_else(|_| panic!("scene"));
    let at = fv_wasm::bench::crib_at(m).unwrap();
    let snap = || [COUNT.load(Relaxed), BYTES.load(Relaxed), BIG.load(Relaxed), BIG_BYTES.load(Relaxed)];
    TRACE.store(std::env::var("TRACE").is_ok(), Relaxed);
    let b0 = snap();
    let mut ms = 0.0;
    for k in warm..warm + ticks { ms += fv_wasm::bench::tick(&mut s, k, at) }
    let b1 = snap();
    let per = |i: usize| (b1[i] - b0[i]) as f64 / ticks as f64;
    println!("{m} m crib, ticks {warm}..{}: {:.0} ms/tick; per tick {:.0} allocations, {:.1} MB; of them ≥128 KiB: {:.0}, {:.1} MB",
        warm + ticks, ms / ticks as f64, per(0), per(1) / 1e6, per(2), per(3) / 1e6);
    TRACE.store(false, Relaxed);
    let mut v = SITES.lock().unwrap().clone();
    v.sort_by_key(|e| std::cmp::Reverse(e.2));
    for (k, n, b) in v.iter().take(15) { println!("  {:7.1} MB/tick in {:5.1} allocations: {k}", *b as f64 / 1e6 / ticks as f64, *n as f64 / ticks as f64) }
}
