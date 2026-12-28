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
            let (x, y) = fire_spot(k, cx, cy);
            let z = s.ground(x, y);
            for d in 0..9 { s.heat(x + d % 3 - 1, y + d / 3 - 1, z, 500); }
        }
        s.step(1);
        s.view();
        each(t + 1, &s);
    }
}

/// Where [`fire`] lights its `k`th grass fire (box cells), round the
/// middle (cx, cy): 5 m east and 2 m north of the last, from 15 m west and
/// 6 m south of it.
pub fn fire_spot(k: i32, cx: i32, cy: i32) -> (i32, i32) {
    let cells = |mm: i64| (mm / fv_core::substance::CELL_MM) as i32;
    (cx + (k - 3) * cells(5_000), cy + (k - 3) * cells(2_000))
}

/// [`fire`] in WebAssembly: the memory's size (bytes) after every
/// `every`th tick (see `web/tests/memory.mjs`).
#[wasm_bindgen]
pub fn fire_memory(metres: u32, ticks: u32, detail: u32, every: u32) -> Vec<f64> {
    let mut out = Vec::new();
    fire(metres, ticks, detail, |t, _| if t % every.max(1) == 0 { out.push(crate::sandbox::memory_bytes()) });
    out
}

#[cfg(test)]
mod tests {
    /// The fires are 5 m and 2 m apart whatever the cell's size.
    #[test]
    fn the_fires_are_laid_by_the_metre() {
        let mm = |c: i32| c as i64 * fv_core::substance::CELL_MM;
        let (x0, y0) = super::fire_spot(0, 1_000, 1_000);
        let (x1, y1) = super::fire_spot(1, 1_000, 1_000);
        assert_eq!((mm(x1 - x0), mm(y1 - y0)), (5_000, 2_000));
        assert_eq!((mm(1_000 - x0), mm(1_000 - y0)), (15_000, 6_000), "from 15 m west and 6 m south of the middle");
    }
}
