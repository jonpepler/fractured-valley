//! Replays a scenario file and prints, for one cell, its gas and whether its
//! brick is fine (the real store) or only a copy under the coarse levels.
use fv_soak::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let sc = Scenario::parse(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let at: Vec<usize> = a[2..5].iter().map(|v| v.parse().unwrap()).collect();
    let mut last = String::new();
    watch(&sc, |s, tick| {
        let sim = s.sim();
        let w = &sim.world;
        let k = fv_wasm::valley::key_of(at[0] as u16, at[1] as u16, at[2] as u16);
        let fine = fv_wasm::valley::fine(sim, k);
        let (mut thin_fine, mut thin_copy, mut worst) = (0, 0, i64::MAX);
        for (b, cells) in w.cells.chunks(fv_core::world::BRICK_CELLS).enumerate() {
            let (x, y, z) = w.brick_origin(b);
            let f = fv_wasm::valley::fine(sim, fv_wasm::valley::key_of(x as u16, y as u16, z as u16));
            for c in cells { if c.substance == 0 && c.water.0 == 0 { let g: i64 = c.gas.iter().map(|m| m.0).sum(); if g < 50_000 { if f { thin_fine += 1; worst = worst.min(g) } else { thin_copy += 1 } } } }
        }
        let g = w.try_idx(at[0], at[1], at[2]).map(|i| { let c = &w.cells[i]; (c.gas.iter().map(|m| m.0).sum::<i64>(), c.gas_temperature().0 / 1000) });
        let line = format!("cell fine {fine} gas/K {g:?}; cells under 50 mg/l: fine {thin_fine} (thinnest {}), copies {thin_copy}", if thin_fine > 0 { worst } else { 0 });
        // STOP=1: only say when real cells first run thin, then stop.
        if std::env::var_os("STOP").is_some() { if thin_fine > 50 { println!("tick {tick}: {thin_fine} real cells under 50 mg/l, thinnest {worst} µg"); std::process::exit(0) } return }
        if tick % 20 == 0 || line.contains("fine true gas/K Some((8") { if line != last { println!("t{tick}: {line}"); last = line } }
    });
}
