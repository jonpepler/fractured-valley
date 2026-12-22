//! A body's heat on two levels (`fv_core::levels`): heat given to a cell of
//! a coarse brick goes into its coarse cell as a flame's does, booked in the
//! step's command phase. Written straight into the fine cell it was booked
//! but not counted (a coarse brick's fine gas is a copy), and the generated
//! valley's books came up short by what the air took (soak repro
//! `valley_walker_energy_gap_after_a_flame`, −145 J).

use fv_body::body::Build;
use fv_body::Bodies;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::STONE;
use fv_core::units::celsius;
use fv_core::world::World;

#[test]
fn heat_into_coarse_bricks_keeps_the_books() {
    let mut w = World::new(32, 8, 24, 7, celsius(15));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    for z in 0..2 { for y in 0..8 { for x in 0..32 { w.set(x, y, z, stone) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let bricks = sim.world.bricks();
    // Every brick coarse, and kept so (no regrid).
    sim.enable_levels(fv_core::levels::Params { regrid_every: 0, ..Default::default() }, &vec![true; bricks]);
    let mut bodies = Bodies::default();
    let id = bodies.place(16, 4, 2, Build::PERSON, &sim.world);
    for t in 0..130 {
        bodies.write_loads(&mut sim.world);
        sim.step();
        bodies.step(&mut sim);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {t}");
    }
    let b = bodies.get_mut(id).unwrap();
    assert!(b.given > 0, "the body gave heat to the coarse cells");
}
