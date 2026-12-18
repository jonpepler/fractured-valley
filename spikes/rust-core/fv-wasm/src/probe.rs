//! A fixed fire in the generated valley, for measuring memory: the same
//! run natively (`examples/fire_memory.rs`, with a counting allocator) and
//! in WebAssembly (`web/scripts/fire-memory.mjs`, the memory's size).
//! A torch is held on a 3×3 patch of ground for the first 120 ticks,
//! moving 5 m every 20; the view is made every tick, as the page does,
//! drawn `detail` cells on a side (1: 10 cm, as the page draws a valley
//! that fits the window; 4: 40 cm).
use crate::sandbox::Sandbox;
use wasm_bindgen::prelude::*;

/// Run the fire on a valley `metres` across for `ticks` ticks, its view at
/// `detail`, calling
/// `each(tick)` after each one.
pub fn fire(metres: u32, ticks: u32, detail: u32, mut each: impl FnMut(u32, &Sandbox)) {
    let mut s = Sandbox::generated(metres, 7).unwrap_or_else(|_| panic!("no valley of {metres} m"));
    s.set_detail(detail);
    while s.unsummarised() > 0 { s.view(); s.fill(1e9); }
    let size = s.size();
    let (cx, cy) = (size[0] as i32 / 2, size[1] as i32 / 2);
    for t in 0..ticks {
        if t < 120 {
            let k = t as i32 / 20;
            let (x, y) = (cx + (k - 3) * 50, cy + (k - 3) * 20);
            let z = s.ground(x, y);
            for d in 0..9 { s.heat(x + d % 3 - 1, y + d / 3 - 1, z, 500); }
        }
        s.step(1);
        s.view();
        each(t + 1, &s);
    }
}

/// [`fire`] in WebAssembly: the memory's size (bytes) after every
/// `every`th tick (see `web/tests/memory.mjs`).
#[wasm_bindgen]
pub fn fire_memory(metres: u32, ticks: u32, detail: u32, every: u32) -> Vec<f64> {
    let mut out = Vec::new();
    fire(metres, ticks, detail, |t, _| if t % every.max(1) == 0 { out.push(crate::sandbox::memory_bytes()) });
    out
}
