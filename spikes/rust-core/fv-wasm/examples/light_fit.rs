//! The quiet light against the simulation's on a 10 cm box, kind by kind
//! (`light_check`), under sky-only skies and the afternoon: for fitting
//! the far light's sky and sun terms per surface apart (WO28).
//!
//!   cargo run --release -p fv-wasm --example light_fit -- cloud twilight afternoon
use fv_core::rad::Sky;
fn main() {
    for e in std::env::args().skip(1) {
        let sky = match e.as_str() { "cloud" => Sky { sky_w_m2: 150, clear: false, ..Sky::NIGHT }, "twilight" => Sky { sky_w_m2: 2, ..Sky::NIGHT }, _ => Sky::afternoon() };
        let (_, rows) = fv_wasm::valley::light_check_under(10.0, 40, sky);
        println!("{e}:");
        for r in &rows { let (s, v) = (r.sim.iter().sum::<f64>(), r.view.iter().sum::<f64>()); println!("  {} n {} sim {s:.4} view {v:.4} ×{:.3}", r.what, r.n, v / s.max(1e-12)) }
    }
}
