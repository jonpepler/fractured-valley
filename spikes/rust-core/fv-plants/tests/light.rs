//! The engine's radiation as the plants measure it (`light::engine_absorbed`)
//! against the plain, slower reference.

use fv_core::substance::*;
use fv_core::world::World;
use fv_plants::calendar::{self, Beam};
use fv_plants::light::{self, scenes};

fn cells_of(w: &World, sub: u8) -> Vec<[usize; 3]> {
    let mut v = Vec::new();
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx { if w.get(x, y, z).substance == sub { v.push([x, y, z]) } } } }
    v
}

#[test]
fn plan_a_fast_path_gives_the_same_bits_as_the_reference() {
    // `engine_absorbed` measures in a cheaper copy of the world (clear-air
    // bricks dropped, the surroundings' and sky's heat off); the visible
    // light every cell absorbs must not change at all.
    let all = calendar::beams(172);
    let beams: Vec<Beam> = [0, all.len() / 2, all.len() - 1].iter().map(|&k| all[k]).collect();
    let scenes: [(&str, World, u8); 3] = [
        ("lone crown", scenes::lone_crown(24, 40, 300), LEAVES),
        ("grass under a crown", scenes::grass_under_crown(24, 40, 300), GRASS),
        ("north wall", scenes::north_wall(24, 24, 8), GRASS),
    ];
    for (name, w, sub) in scenes {
        let ps = cells_of(&w, sub);
        let sim = fv_core::sim::Sim::new(w, fv_core::rad::Sky::afternoon());
        let a = light::engine_absorbed_reference(&sim, &ps, &beams, 2);
        let b = light::engine_absorbed(&sim, &ps, &beams, 2);
        assert!(a.iter().any(|&v| v > 0), "{name}: lit");
        assert_eq!(a, b, "{name}");
    }
}
