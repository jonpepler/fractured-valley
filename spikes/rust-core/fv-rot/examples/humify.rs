//! How long leaf litter takes to become soil where it lies, by temperature.
//!   cargo run --release -p fv-rot --example humify
use fv_core::cell::Cell; use fv_core::rad::Sky; use fv_core::sim::Sim; use fv_core::substance::*; use fv_core::units::*; use fv_core::world::World;
use fv_rot::kin::DAY_MS; use fv_rot::*;
fn main() {
    for t in [5, 15, 25] {
        let mut w = World::new(4, 4, 4, 1, celsius(t));
        w.set(1, 1, 0, Cell::solid_of(SOIL, 1000, 250, celsius(t), &w.subs));
        w.set(1, 1, 1, Cell::solid_of(LEAVES, 1000, 1500, celsius(t), &w.subs));
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut rot = Rot::new();
        rot.adopt_all(&sim);
        let mut when = None;
        for m in 0..240 {
            rot.advance(&mut sim, 30 * DAY_MS);
            if when.is_none() && rot.patches[&[1, 1, 1]].kind == Kind::Soil { when = Some(m + 1) }
        }
        let p = &rot.patches[&[1, 1, 1]];
        println!("{t} °C: litter became soil after {when:?} months; after 20 y: pools {:?}, {} ‰ of start left", p.pool, rot.rot_state([1, 1, 1]).unwrap().left_permille);
    }
}
