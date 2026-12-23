//! Rot on the generated valley (a sparse, levels world): its bricks are
//! nearly all held at 40 cm, their solids only kept. Rot goes on in them,
//! with the books exact.
#![cfg(feature = "rot")]

use fv_wasm::sandbox::Sandbox;

#[test]
fn rot_goes_on_in_the_generated_valley_with_the_books_exact() {
    let mut s = Sandbox::generated_in(16, 3, 1000).unwrap();
    s.step(3);
    let sim = s.sim_mut();
    let mut rot = fv_rot::Rot::new();
    let adopted = rot.adopt_surface(sim);
    let columns = sim.world.nx * sim.world.ny;
    assert!(adopted > columns / 2 && adopted < columns * 2, "about a cell a column: {adopted}");
    let t = std::time::Instant::now();
    rot.advance(sim, 30 * fv_rot::kin::DAY_MS);
    let took = t.elapsed();
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books exact");
    assert!(sim.first_impossible().is_none(), "{:?}", sim.first_impossible());
    rot.check(sim).unwrap();
    let respired: i64 = rot.respired.iter().sum();
    eprintln!("valley: {adopted} cells, {} g respired in 30 days, took {took:?}", respired / 1_000_000);
    assert!(respired > 0, "the topsoil rots");
    for _ in 0..8 { sim.step(); assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "the ticks after") }
}
