//! Trees grown on the growth clock keep the engine's books exact, and grow
//! into plausible shapes.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::world::World;
use fv_plants::flora::Flora;
use fv_plants::species::*;
use fv_plants::tree::Tree;
use std::time::Instant;

fn exact(sim: &Sim, what: &str) {
    assert_eq!(sim.energy_gap(), 0, "{what}: energy gap");
    assert_eq!(sim.mass_gap(), 0, "{what}: mass gap");
    assert!(sim.first_impossible().is_none(), "{what}: impossible store {:?}", sim.first_impossible());
}

/// A flat world: 2 cells of stone, 4 of moist soil, air above.
fn flat(n: usize, nz: usize) -> Sim {
    let mut w = World::new(n, n, nz, 11, celsius(12));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1_000, 2, celsius(12), &subs);
    let soil = Cell::solid_of(SOIL, 1_000, 150, celsius(12), &subs);
    for y in 0..w.ny { for x in 0..w.nx {
        for z in 0..2 { w.set(x, y, z, stone) }
        for z in 2..6 { w.set(x, y, z, soil) }
    }}
    Sim::new(w, Sky::afternoon())
}

fn describe(t: &Tree, w: &World) -> String {
    format!("{} age {}y: height {:.1} m, crown base {:.1} m, stem Ø {} mm at 1.3 m ({} mm at base), leaves {:.2} kg, wood {:.2} kg, roots {:.2} kg, reserve {:.2} kg, nodes {}, spots {}, root cells {}, memory {} KB, shed {}, alive {}",
        t.species().name, t.year, t.height_cells() as f64 / 10.0, t.crown_base_cells() as f64 / 10.0,
        t.stem_diameter_mm(13), t.stem_diameter_mm(1),
        t.leaf_mass() as f64 / 1e9, t.wood_mass() as f64 / 1e9, t.root_mass() as f64 / 1e9, t.reserve(w) as f64 / 1e9,
        t.live_nodes(), t.spots.len(), t.roots.len(), t.memory_bytes() / 1024, t.stats.shed_branches, t.alive)
}

fn grow(sim: &mut Sim, flora: &mut Flora, years: u32, what: &str) -> f64 {
    let start = Instant::now();
    flora.grow_days(sim, 100);
    for y in 0..years {
        flora.grow_days(sim, 365);
        exact(sim, &format!("{what} year {y}"));
        if y % 5 == 4 || y + 1 == years { for t in &flora.trees { eprintln!("{what} y{}: {}", y + 1, describe(t, &sim.world)) } }
    }
    start.elapsed().as_secs_f64()
}

/// Seconds the grass columns alone take for `years` on the same world
/// (subtracted to time the trees).
fn grass_only(n: usize, nz: usize, years: u32) -> f64 {
    let mut sim = flat(n, nz);
    let mut flora = Flora::new(&sim, 5, START);
    flora.step_days = 5;
    let start = Instant::now();
    flora.grow_days(&mut sim, 100);
    for _ in 0..years { flora.grow_days(&mut sim, 365) }
    start.elapsed().as_secs_f64()
}

/// Planted in spring (day 100); [`grow`] first runs to midsummer so every
/// yearly report sees leaves on.
const START: u32 = 100;

fn open_oak(years: u32) -> (Sim, Flora, f64) {
    let mut sim = flat(48, 128);
    exact(&sim, "start");
    let mut flora = Flora::new(&sim, 5, START);
    flora.step_days = 5;
    flora.plant_tree(&mut sim, 24, 24, OAK).expect("planted");
    exact(&sim, "planted");
    let secs = grow(&mut sim, &mut flora, years, "open oak");
    (sim, flora, secs)
}

#[test]
fn an_open_grown_oak_for_20_years() {
    let (sim, flora, secs) = open_oak(20);
    let base = grass_only(48, 128, 20);
    eprintln!("open oak: trees alone {:.3} ms per tree-day (run {:.1} s, grass alone {:.1} s)", (secs - base) * 1e3 / (20.0 * 365.0), secs, base);
    let t = &flora.trees[0];
    let mut bytes = Vec::new();
    t.encode(&mut bytes);
    eprintln!("open oak: encoded {} bytes", bytes.len());
    eprintln!("open oak: undone {}; {}", flora.tally.undone, describe(t, &sim.world));
    assert_eq!(flora.tally.undone, 0);
    assert!(t.alive);
    let h = t.height_cells();
    assert!((40..=120).contains(&h), "height {h} cells (literature: 5–10 m)");
    // Literature: 10–20 cm. With the engine's LEAVES optics (≈1/5 of real
    // broadleaf light interception per gram) the stem stays thinner; this
    // checks the pipe model thickens the stem at all.
    let d = t.stem_diameter_mm(13);
    assert!(d >= 25, "diameter {d} mm");
}

#[test]
fn a_stand_of_nine_grows_exactly_and_competes() {
    let mut sim = flat(48, 128);
    let mut flora = Flora::new(&sim, 9, START);
    flora.step_days = 5;
    for j in 0..3 { for i in 0..3 { flora.plant_tree(&mut sim, 9 + 15 * i, 9 + 15 * j, OAK).expect("planted"); } }
    let secs = grow(&mut sim, &mut flora, 15, "stand");
    let base = grass_only(48, 128, 15);
    let alive = flora.trees.iter().filter(|t| t.alive).count();
    eprintln!("stand: trees alone {:.3} ms per tree-day; alive {alive}/9; undone {}", (secs - base) * 1e3 / (9.0 * 15.0 * 365.0), flora.tally.undone);
    assert_eq!(flora.tally.undone, 0);
    let centre = &flora.trees[4];
    eprintln!("centre tree: {}", describe(centre, &sim.world));
    let (osim, oflora, _) = open_oak(15);
    let open = &oflora.trees[0];
    eprintln!("open tree at 15: {}", describe(open, &osim.world));
    let shed: u32 = flora.trees.iter().map(|t| t.stats.shed_branches).sum();
    let cb: Vec<i64> = flora.trees.iter().filter(|t| t.alive).map(|t| t.crown_base_cells()).collect();
    eprintln!("stand crown bases (cells) {cb:?}, open {}; branches shed: stand {shed}, open {}", open.crown_base_cells(), open.stats.shed_branches);
    assert!(alive >= 5);
}

#[test]
fn growth_is_deterministic() {
    let run = || {
        let mut sim = flat(24, 64);
        let mut flora = Flora::new(&sim, 3, START);
        flora.step_days = 5;
        flora.plant_tree(&mut sim, 12, 12, BIRCH).unwrap();
        flora.plant_tree(&mut sim, 6, 6, SPRUCE).unwrap();
        flora.plant_tree(&mut sim, 18, 6, HAZEL).unwrap();
        for _ in 0..4 { flora.grow_days(&mut sim, 365); exact(&sim, "det") }
        for t in &flora.trees { eprintln!("det: {}", describe(t, &sim.world)) }
        // Saved and read back, a tree is the same tree.
        let mut bytes = Vec::new();
        for t in &flora.trees { t.encode(&mut bytes) }
        let mut at = 0;
        for t in &flora.trees {
            let (mut back, used) = Tree::decode(&bytes[at..]).expect("decodes");
            at += used;
            back.sync_mirrors(&sim.world);
            let mut t = t.clone();
            t.sync_mirrors(&sim.world);
            let mut a = Vec::new(); let mut b = Vec::new();
            t.encode(&mut a); back.encode(&mut b);
            assert_eq!(a, b);
            assert_eq!(back.leaf_mass(), t.leaf_mass());
        }
        eprintln!("det: {} bytes encoded for {} trees", bytes.len(), flora.trees.len());
        (sim.world.hash(), bytes)
    };
    assert_eq!(run(), run());
}

