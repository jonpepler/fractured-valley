//! Checks that the slow clock holds a cell's temperatures while it rots.
//!   cargo run --release -p fv-rot --example drift
use fv_core::cell::Cell; use fv_core::rad::Sky; use fv_core::sim::Sim; use fv_core::substance::*; use fv_core::units::*; use fv_core::world::World;
use fv_rot::kin::DAY_MS; use fv_rot::*;
fn main() {
    for (name, wood) in [("food", false), ("leaves", true)] {
        let mut w = World::new(4, 4, 4, 1, celsius(4));
        let (_, food) = subs::add_local(&mut w.subs);
        let s = if wood { LEAVES } else { food };
        w.set(1, 1, 1, Cell::solid_of(s, 1000, if wood { 1500 } else { 600 }, celsius(4), &w.subs));
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt(&sim, [1, 1, 1]);
        for d in 0..=120 {
            if d % 30 == 0 {
                let c = sim.world.get(1, 1, 1);
                println!("{name} day {d}: core {:.3} °C, surface {:.3} °C, gas {:.3} °C", c.solid_temperature(&sim.world.subs).celsius_f64(), c.surface_temperature(&sim.world.subs).celsius_f64(), c.gas_temperature().celsius_f64());
            }
            rot.advance(&mut sim, DAY_MS);
        }
    }
}
