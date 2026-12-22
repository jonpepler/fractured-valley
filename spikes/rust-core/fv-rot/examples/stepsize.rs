//! Litter mass lost over 91 days at 15 °C by step size (the equivalence gate's probe).
//!   cargo run --release -p fv-rot --example stepsize
use fv_core::cell::Cell; use fv_core::rad::Sky; use fv_core::sim::Sim; use fv_core::substance::*; use fv_core::units::*; use fv_core::world::World;
use fv_rot::book::Clock; use fv_rot::*;
fn main() {
    for step_min in [1i64, 10, 60, 360, 1440] {
        let t = celsius(15);
        let mut w = World::new(4, 4, 4, 1, t);
        w.set(1, 1, 0, Cell::solid_of(SOIL, 1000, 250, t, &w.subs));
        w.set(1, 1, 1, Cell::solid_of(LEAVES, 1000, 1500, t, &w.subs));
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt_all(&sim);
        let l0 = sim.world.get(1, 1, 1).solid[0].0;
        for _ in 0..91 * 1440 / step_min { rot.step(&mut sim, step_min * 60_000, Clock::Climate) }
        let p = rot.patches[&[1, 1, 1]].work();
        println!("step {step_min:>5} min: litter lost {} µg; pools {:?}", l0 - sim.world.get(1, 1, 1).solid[0].0, p.pool);
    }
}
