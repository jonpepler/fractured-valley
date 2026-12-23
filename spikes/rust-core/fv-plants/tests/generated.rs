//! Plants on a generated valley: a sparse "levels" world, its bricks the
//! generator's until something refines them (as fv-wasm's
//! `Sandbox::generated_in` builds it).

use fv_core::gen::{Edits, Generator, Params as GenParams};
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::world::B;
use fv_plants::flora::Flora;

/// fv-wasm `valley::build_in(metres, seed, dryness)`, without the view;
/// `fine`: the ground bricks of a square this many bricks across at the
/// valley's centre start refined (0: none, as the sandbox starts).
fn generated(metres: u32, seed: u64, dryness: i64, fine: usize) -> Sim {
    let g = Generator::new(seed, GenParams { dryness, ..GenParams::default() });
    let n = ((metres as usize * 10).div_ceil(B)).max(4) as i32;
    let (cx, cy) = ((g.params().valley_x / B as i64) as i32, 160 / B as i32);
    let (x0, y0) = (cx - n / 2, cy - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    let size = [n as usize, n as usize, (hi - lo + 3) as usize];
    let w = g.pool(Edits::new(), [x0, y0, lo], size, (g.params().floor_z / B as i64) as i32);
    let mut keys = Vec::new();
    let c = w.nx / B / 2 - fine / 2;
    for by in c..c + fine { for bx in c..c + fine {
        // The bricks of the ground's top and the one above it.
        let (x, y) = (bx * B + B / 2, by * B + B / 2);
        let top = (0..w.nz).rev().find(|&z| w.get(x, y, z).has_solid()).unwrap_or(0);
        for bz in (top / B).saturating_sub(1)..=(top / B + 1).min(w.bz - 1) { keys.push([bx as i32, by as i32, bz as i32]) }
    }}
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.enable_levels_gen(fv_core::levels::Params::default(), &keys);
    sim
}

fn exact(sim: &Sim, what: &str) {
    assert_eq!(sim.energy_gap(), 0, "{what}: energy gap");
    assert_eq!(sim.mass_gap(), 0, "{what}: mass gap");
    assert!(sim.first_impossible().is_none(), "{what}: impossible store {:?}", sim.first_impossible());
}

/// A month of growth: books exact; returns the flora.
fn month(sim: &mut Sim) -> Flora {
    for _ in 0..3 { sim.step() }
    exact(sim, "start");
    let mut flora = Flora::new(sim, 3, 100);
    let fine = flora.columns.iter().filter(|c| fv_plants::book::editable(sim, c.grass_at())).count();
    eprintln!("{} columns ({fine} at 10 cm), {} cells resident of {}", flora.columns.len(), sim.world.cells.len(), sim.world.dense_cells());
    let t = std::time::Instant::now();
    flora.grow_days(sim, 30);
    eprintln!("30 days: {:?}; stored {} J, undone {}", t.elapsed(), flora.tally.stored / 1_000_000, flora.tally.undone);
    exact(sim, "grown");
    flora
}

/// WO19's repro: nothing refined (the sandbox's valley as generated). The
/// plants wait with their bricks: nothing grows, nothing breaks.
#[test]
fn plants_wait_in_a_generated_valley_nothing_refined() {
    let mut sim = generated(16, 3, 1_000, 0);
    let flora = month(&mut sim);
    assert_eq!(flora.columns.len(), 160 * 160);
    assert_eq!(flora.tally.stored, 0, "no 10 cm cells: nothing to grow in");
    assert_eq!(flora.tally.undone, 0, "waiting is no failure");
}

/// With a patch of the valley refined, the grass there grows and its light
/// is measured in the valley as the engine lights it. (Release only: the
/// light is measured over the whole valley, 10 m across.)
#[test]
#[cfg_attr(debug_assertions, ignore)]
fn plants_grow_a_month_in_a_generated_valley() { grows(10) }

/// The same in WO19's 16 m valley (about 7 minutes on 4 cores, release).
#[test]
#[ignore]
fn plants_grow_a_month_in_the_16_m_valley() { grows(16) }

fn grows(metres: u32) {
    let mut sim = generated(metres, 3, 1_000, 4);
    let before: i64 = { let f = Flora::new(&sim, 3, 100); f.grass_mass(&sim) };
    let flora = month(&mut sim);
    let lit = flora.columns.iter().filter(|c| c.par_j > 0).count();
    eprintln!("grass {} → {} g; {lit} columns lit", before / 1_000_000, flora.grass_mass(&sim) / 1_000_000);
    assert!(lit > 0, "grass on refined ground gets light");
    assert!(flora.tally.stored > 0, "the grass stored something");
}
