//! How long the generated valley takes to draw in full, at 10 cm and at
//! 40 cm (zoomed out), from the first view, and how many bricks were drawn
//! on the way (a brick drawn twice is wasted work).
//!   cargo run --release -p fv-wasm --example valley_fill -- 100 256
use fv_wasm::sandbox::Sandbox;
use std::time::Instant;

fn main() {
    for m in std::env::args().skip(1).map(|a| a.parse::<u32>().unwrap()) {
        for (name, detail) in [("40 cm", 4), ("10 cm", 1)] {
            let mut s = Sandbox::generated(m, 7).unwrap();
            s.set_detail(detail);
            let t = Instant::now();
            s.view();
            let first = t.elapsed().as_secs_f64() * 1e3;
            let t = Instant::now();
            while s.unsummarised() > 0 { s.fill(1e9); }
            let fill = t.elapsed().as_secs_f64();
            let t = Instant::now();
            let b = s.view();
            let last = t.elapsed().as_secs_f64() * 1e3;
            let (bricks, draws) = s.fill_counts();
            println!("{m} m at {name}: first view {first:.0} ms; whole valley drawn {fill:.1} s; {draws} brick drawings for {bricks} bricks ({:.1} each); the view after {last:.0} ms, {} B", draws as f64 / bricks.max(1) as f64, b.len());
        }
    }
}
