//! Replays a scenario file and prints, for one cell, its gas and whether its
//! brick is fine (the real store) or only a copy under the coarse levels.
//! STOP=1: stop when real cells first run thin. SUM=1: only a summary: the
//! most thin cells and coarse cells at once, and how much of the valley was
//! fine. SUN=W: a sun of W W/m² straight down (0: off);
//! unset, the sandbox's afternoon sun, 700 W/m².
use fv_soak::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let sc = Scenario::parse(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let at: Vec<usize> = a[2..5].iter().map(|v| v.parse().unwrap()).collect();
    let mut last = String::new();
    let sun: Option<i64> = std::env::var("SUN").ok().and_then(|v| v.parse().ok());
    let (mut first, mut most, mut most_coarse, mut fine_bricks, mut low, mut when) = (std::collections::HashMap::new(), 0usize, 0usize, 0usize, i64::MAX, 0u64);
    let summary = std::env::var_os("SUM").is_some();
    watch(&sc, |s, tick| {
        if let Some(w) = sun { let k = &mut s.sim_mut().sky; k.sun_w_m2 = w; k.sun_dir = [0, 0, -65_536]; }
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
        if summary {
            // A coarse cell counts as thin once it holds under a twentieth
            // of the air it started with, if that was at least 0.3 g/l over
            // its 64 litres (one mostly in the ground never held much).
            let mut coarse = 0;
            if let Some(l) = sim.levels.as_deref() {
                for c in (0..l.coarse.len()).filter(|&c| !l.covered(c)) {
                    let g: i64 = (0..fv_core::substance::GASES).map(|f| l.coarse[c][f] + l.dc[c][f] + if l.p.reflux { l.register[c][f] } else { 0 }).sum();
                    let start = *first.entry(l.cxyz(c)).or_insert(g);
                    if start >= 64 * 300_000 && g < start / 20 { coarse += 1 }
                }
            }
            if thin_fine > most { most = thin_fine; when = tick } if thin_fine > 0 { low = low.min(worst) }
            most_coarse = most_coarse.max(coarse);
            fine_bricks = fine_bricks.max(sim.levels.as_deref().map_or(0, |l| l.is_coarse.len() - l.coarse_bricks()));
            return;
        }
        // STOP=1: only say when real cells first run thin, then stop.
        if std::env::var_os("STOP").is_some() { if thin_fine > 50 { println!("tick {tick}: {thin_fine} real cells under 50 mg/l, thinnest {worst} µg"); std::process::exit(0) } return }
        if tick % 20 == 0 || line.contains("fine true gas/K Some((8") { if line != last { println!("t{tick}: {line}"); last = line } }
    });
    if summary { println!("most thin fine cells {most} (tick {when}, thinnest {} µg), most thin coarse cells {most_coarse}, most fine bricks {fine_bricks}", if most > 0 { low } else { 0 }) }
}
