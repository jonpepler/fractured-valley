//! Rot on the generated valley (a sparse, levels world): bricks the world
//! keeps only as a frozen record (not resident at full detail) are left
//! alone, as the engine leaves them, and the books stay exact.
#![cfg(feature = "rot")]

use fv_wasm::sandbox::Sandbox;

#[test]
fn rot_on_the_generated_valley_leaves_put_away_bricks_alone() {
    let mut s = Sandbox::generated_in(16, 3, 1000).unwrap();
    s.step(3);
    let sim = s.sim_mut();
    let w = &sim.world;
    let mut organic = 0;
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
        if w.try_idx(x, y, z).is_some() && w.get(x, y, z).solid[fv_core::cell::VOLATILE].0 > 0 { organic += 1 }
    }}}
    let mut rot = fv_rot::Rot::new();
    let adopted = rot.adopt_all(sim);
    // Only cells at full detail are taken in (dead matter only, so at most
    // the resident cells holding organic matter).
    assert!(adopted <= organic, "adopted {adopted}, resident organic cells {organic}");
    rot.advance(sim, 30 * fv_rot::kin::DAY_MS);
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books exact");
    assert!(sim.first_impossible().is_none(), "{:?}", sim.first_impossible());
    rot.check(sim).unwrap();
    eprintln!("valley: {organic} resident cells with organic matter, {adopted} adopted");
}
