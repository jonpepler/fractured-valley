//! How far a generated valley's fine open air drifts from its background:
//! `cargo run --release -p fv-soak --example drift -- FILE [EVERY]`
//! Every EVERY ticks (default 10): the lowest and highest share of the
//! background's mass in fine open air within 5 K of it (`air_drift`'s
//! cells), how many are outside 85–115 % (and 50–150 %), the thinnest fine
//! cell that lets air through at any temperature (grass too), and fine
//! bricks. SUN=W sets the sun (0: off). No check stops the run.
use fv_core::substance::NONE;
use fv_soak::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let sc = Scenario::parse(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let every: u64 = a.get(2).map_or(10, |v| v.parse().unwrap());
    let sun: Option<i64> = std::env::var("SUN").ok().and_then(|v| v.parse().ok());
    watch(&sc, |s, tick| {
        if let Some(w) = sun { s.sim_mut().sky.sun_w_m2 = w }
        if tick % every != 0 { return }
        let sim = s.sim();
        let Some(l) = sim.levels.as_deref() else { return };
        let w = &sim.world;
        let (mut lo, mut hi, mut n, mut out, mut far) = (f64::MAX, 0f64, 0u32, 0u32, 0u32);
        let (mut lo_at, mut hi_at) = ([0; 3], [0; 3]);
        let mut thin = (f64::MAX, [0; 3], 0u8);
        for (b, cells) in w.cells.chunks(fv_core::world::BRICK_CELLS).enumerate() {
            let (ox, oy, oz) = w.brick_origin(b);
            if !fv_wasm::valley::fine(sim, fv_wasm::valley::key_of(ox as u16, oy as u16, oz as u16)) { continue }
            for (i, c) in cells.iter().enumerate() {
                let (x, y, z) = fv_core::world::World::local_xyz(i);
                let at = [ox + x, oy + y, oz + z];
                let g: i64 = c.gas.iter().map(|m| m.0).sum();
                let ml = c.gas_volume_ml(&w.subs);
                if ml > 900 { let d = g as f64 / ml as f64 / 1e3; if d < thin.0 { thin = (d, at, c.substance) } }
                if c.substance != NONE || c.water.0 != 0 || g <= 0 { continue }
                let Some(bg) = l.background_air(w, at[0], at[1], at[2]) else { continue };
                let m: i64 = bg.gas.iter().map(|m| m.0).sum();
                if m <= 0 || (c.gas_temperature().0 - bg.gas_temperature().0).abs() > bounds::DRIFT_NEAR_MK { continue }
                let p = g as f64 * 100.0 / m as f64;
                n += 1;
                if !(85.0..=115.0).contains(&p) { out += 1 }
                if !(50.0..=150.0).contains(&p) { far += 1 }
                if p < lo { lo = p; lo_at = at }
                if p > hi { hi = p; hi_at = at }
            }
        }
        let fine = l.is_coarse.len() - l.coarse_bricks();
        if n > 0 { println!("t{tick}: {lo:.1} % at {lo_at:?} to {hi:.1} % at {hi_at:?}; outside 85-115 %: {out} of {n}, outside 50-150 %: {far}; thinnest {:.3} g/l at {:?} (substance {}); fine bricks {fine}", thin.0, thin.1, thin.2) }
    });
}
