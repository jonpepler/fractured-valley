//! One cell and those above and below it, tick by tick, printed when they
//! change much: `cargo run --release -p fv-soak --example cell_at -- FILE X Y Z`
use fv_soak::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let sc = Scenario::parse(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let at: Vec<usize> = a[2..5].iter().map(|v| v.parse().unwrap()).collect();
    let mut last = Vec::new();
    watch(&sc, |s, tick| {
        let sim = s.sim();
        let w = &sim.world;
        let now: Vec<String> = [at[2] + 1, at[2], at[2] - 1].iter().map(|&z| {
            if w.bricks() == 0 || w.index.slot([(at[0] / 8) as i32, (at[1] / 8) as i32, (z / 8) as i32]).is_none() { return format!("z {z}: not held") }
            let c = w.get(at[0], at[1], z);
            format!("z {z}: sub {} solid {} mg water {} g core {:.0} C surface {:.0} C gas {:.0} C ({} mg) opaque {} living {} heat {} J skin {} J", c.substance, c.solid_mass().0 / 1000, c.water.0 / 1_000_000,
                c.solid_temperature(&w.subs).0 as f64 / 1e3 - 273.15, c.surface_temperature(&w.subs).0 as f64 / 1e3 - 273.15, c.gas_temperature().0 as f64 / 1e3 - 273.15, c.gas_mass().0 / 1000, c.opaque(&w.subs), c.living, c.solid_energy.0 / 1_000_000, c.skin.0 / 1_000_000)
        }).collect();
        if now != last { println!("tick {tick}\n  {}", now.join("\n  ")); last = now }
    });
}
