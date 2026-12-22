//! The crib fire timed natively, as `crib_bench` in a page.
//!   cargo run --release -p fv-wasm --features phase-timing,fv-core/parallel --example crib_bench -- 50 600 50
//!   ... -- 50 curve 1200   ms per tick, every 50 ticks, from the start
//! Threads: RAYON_NUM_THREADS, with `fv-core/parallel` (fv-wasm builds fv-core
//! without it, so leaving it out runs everything on one thread).
use fv_wasm::bench::{crib_at, crib_bench, crib_scene, tick};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let m: u32 = a.first().map_or(50, |v| v.parse().unwrap());
    if a.get(1).map(String::as_str) == Some("curve") {
        let n: u32 = a.get(2).map_or(1200, |v| v.parse().unwrap());
        let mut s = crib_scene(m, 0).unwrap();
        let at = crib_at(m).unwrap();
        let (mut ms, mut ph) = (0.0, [0.0f64; 7]);
        for k in 0..n {
            ms += tick(&mut s, k, at);
            for (a, b) in ph.iter_mut().zip(s.phase_ms()) { *a += b }
            if (k + 1) % 50 == 0 {
                let p: Vec<String> = ph.iter().map(|v| format!("{:.0}", v / 50.0)).collect();
                println!("t{}: {:.0} ms/tick [{}]", k + 1, ms / 50.0, p.join(" "));
                (ms, ph) = (0.0, [0.0; 7]);
            }
        }
        return;
    }
    let warm: u32 = a.get(1).map_or(600, |v| v.parse().unwrap());
    let ticks: u32 = a.get(2).map_or(50, |v| v.parse().unwrap());
    println!("{}", crib_bench(m, warm, ticks).unwrap_or_else(|_| panic!("crib_bench failed")));
}
