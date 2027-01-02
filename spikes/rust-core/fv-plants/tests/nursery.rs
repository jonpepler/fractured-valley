//! A tree grown in the nursery can be lifted, saved and transplanted into
//! another world with the books exact, and goes on growing there.
//!
//! No engine ticks here: a tree grown in place has no bonds, so the first
//! structure pass drops its crown as hundreds of pieces (and near-empty
//! twig cells in them go negative), transplanted or not (22 Dec). That is
//! the tree code's and the engine's to settle, not the nursery's.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::world::World;
use fv_plants::flora::Flora;
use fv_plants::nursery::{self, Grown, Refusal};
use fv_plants::species::{BIRCH, OAK};
use std::sync::OnceLock;
use std::time::Instant;

fn exact(sim: &Sim, what: &str) {
    assert_eq!(sim.energy_gap(), 0, "{what}: energy gap");
    assert_eq!(sim.mass_gap(), 0, "{what}: mass gap");
    assert!(sim.first_impossible().is_none(), "{what}: impossible store {:?}", sim.first_impossible());
}

/// A 48×48 meadow: 2 cells of stone, 4 of moist soil, grass on top (z 6).
fn meadow(nz: usize) -> Sim {
    let mut w = World::new(48, 48, nz, 3, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1_000, 2, celsius(15), &subs);
    let soil = Cell::solid_of(SOIL, 1_000, 150, celsius(15), &subs);
    let grass = Cell::solid_of(GRASS, 1_000, 900, celsius(15), &subs);
    for y in 0..w.ny { for x in 0..w.nx {
        for z in 0..2 { w.set(x, y, z, stone) }
        for z in 2..6 { w.set(x, y, z, soil) }
        w.set(x, y, 6, grass);
    }}
    Sim::new(w, Sky::afternoon())
}

fn flora(sim: &Sim) -> Flora {
    let mut f = Flora::new(sim, 9, nursery::LIFT_DOY);
    f.tree_light_every = 30;
    f
}

/// A 5-year oak, grown once for all the tests.
fn oak5() -> &'static Grown {
    static G: OnceLock<Grown> = OnceLock::new();
    G.get_or_init(|| {
        let s = Instant::now();
        let g = nursery::grow(OAK, 5, 1);
        eprintln!("nursery: 5-year oak in {:.1} s: {:?}, {} tissue cells, {} root cells, {} B encoded, alive {}",
            s.elapsed().as_secs_f64(), g.stats, g.cells.len(), g.roots.len(), g.encode().len(), g.tree.alive);
        g
    })
}

fn height(g: &Grown) -> usize { 6 + g.stats.height_cells as usize + 24 }

#[test]
fn a_transplanted_oak_keeps_the_books_and_grows() {
    let g = oak5();
    assert!(g.tree.alive, "the nursery oak died");
    assert!(g.stats.height_cells >= 5 && g.stats.wood > 0 && g.stats.leaves > 0, "{:?}", g.stats);
    let mut sim = meadow(height(g));
    sim.step();
    let mut f = flora(&sim);
    exact(&sim, "meadow");
    let id = f.transplant(&mut sim, g, 24, 24).expect("transplanted at the centre");
    exact(&sim, "transplanted");
    let t = f.trees.iter().find(|t| t.id == id).unwrap().clone();
    assert_eq!(t.base, [24, 24, 5]);
    assert_eq!(t.wood_mass(&sim.world), g.stats.wood, "wood read back from the cells");
    assert_eq!(t.leaf_mass(&sim.world), g.stats.leaves, "leaves read back from the cells");
    assert_eq!(t.height_cells(&sim.world), g.stats.height_cells as i64);
    let live: i64 = f.live_soil_cells(&sim).iter().map(|x| x.1).sum();
    assert!(live >= g.stats.roots + g.stats.reserve, "roots and reserve in the soil: {live}");
    let (h0, w0) = (t.height_cells(&sim.world), t.wood_mass(&sim.world));
    let s = Instant::now();
    f.grow_days(&mut sim, 365);
    exact(&sim, "a year after");
    let t = f.trees.iter().find(|t| t.id == id).unwrap();
    let (h1, w1) = (t.height_cells(&sim.world), t.wood_mass(&sim.world));
    eprintln!("transplanted oak, a year on ({:.1} s): height {h0} → {h1} cells, wood {:.1} → {:.1} g, alive {}", s.elapsed().as_secs_f64(), w0 as f64 / 1e6, w1 as f64 / 1e6, t.alive);
    assert!(t.alive);
    assert!(w1 > w0 || h1 > h0, "it grew");
}

#[test]
fn an_oak_fits_at_the_edge_and_no_further() {
    let g = oak5();
    // The tree's reach west of its base (tissue and roots).
    let west = g.cells.iter().map(|c| c.0[0] as i64).chain(g.roots.iter().map(|r| r.0 as i64)).min().unwrap();
    let x = (-west) as usize;
    let mut sim = meadow(height(g));
    let mut f = flora(&sim);
    assert_eq!(f.transplant_why(&mut sim, g, x - 1, 24).err().map(|e| matches!(e, Refusal::Outside | Refusal::NoRootSoil)), Some(true), "one cell too far west");
    exact(&sim, "refused at the edge");
    f.transplant(&mut sim, g, x, 24).expect("fits at the edge");
    exact(&sim, "transplanted at the edge");
}

#[test]
fn a_blocked_transplant_is_refused_and_changes_nothing() {
    let g = oak5();
    let mut sim = meadow(height(g));
    let mut f = flora(&sim);
    // A stone in the crown's way.
    let (rel, _) = g.cells.iter().max_by_key(|c| c.0[2]).unwrap();
    let p = [(24 + rel[0] as i64) as usize, (24 + rel[1] as i64) as usize, (5 + rel[2] as i64) as usize];
    let stone = Cell::solid_of(STONE, 1_000, 2, celsius(15), &sim.world.subs);
    let before = *sim.world.get(p[0], p[1], p[2]);
    sim.world.set(p[0], p[1], p[2], stone);
    sim.books.commands_mass += stone.solid_mass().0 as i128 + stone.water.0 as i128 + stone.gas_mass().0 as i128 - (before.solid_mass().0 + before.water.0 + before.gas_mass().0) as i128;
    let mut tb = fv_core::ledger::Totals::default();
    tb.add(&before, &sim.world.subs);
    let mut ta = fv_core::ledger::Totals::default();
    ta.add(&stone, &sim.world.subs);
    sim.books.commands += ta.energy() - tb.energy();
    exact(&sim, "stone placed");
    let hash = fv_core::ledger::Totals::of(&sim.world);
    assert_eq!(f.transplant_why(&mut sim, g, 24, 24), Err(Refusal::Blocked));
    assert_eq!(fv_core::ledger::Totals::of(&sim.world), hash, "nothing changed");
    assert!(f.trees.is_empty());
    // Beside it there is room; but not on top of the tree just planted.
    // (12, 12), or as near as the tree's reach west and south (tissue and
    // roots) lets it stand inside the box.
    let reach = |a: usize| g.cells.iter().map(|c| c.0[a] as i64).chain(g.roots.iter().map(|r| if a == 0 { r.0 as i64 } else { r.1 as i64 })).min().unwrap();
    let (x, y) = ((-reach(0)).max(12) as usize, (-reach(1)).max(12) as usize);
    f.transplant(&mut sim, g, x, y).unwrap_or_else(|| panic!("room at ({x}, {y})"));
    assert_eq!(f.transplant_why(&mut sim, g, x, y), Err(Refusal::Blocked));
    exact(&sim, "after refusals");
    assert_eq!(f.trees.len(), 1);
}

#[test]
fn grown_trees_save_and_are_deterministic() {
    let g = oak5();
    let b = g.encode();
    let back = Grown::decode(&b).expect("decodes");
    assert_eq!(back.encode(), b, "round trip");
    // Lifted in frost: its ice comes back too, and the file says it holds some.
    let mut icy = Grown::decode(&b).unwrap();
    let wet = icy.cells.iter_mut().find(|(_, c)| c.water.0 > 0).map(|(_, c)| c).expect("a wet cell");
    (wet.ice, wet.water) = (wet.water, fv_core::units::Mass(0));
    let i = icy.encode();
    assert_eq!((&b[..4], &i[..4], i.len()), (&b"FVG1"[..], &b"FVGI"[..], b.len() + 8));
    assert_eq!(Grown::decode(&i).expect("decodes").encode(), i, "round trip, frozen");
    assert!((0..i.len()).step_by(97).all(|n| Grown::decode(&i[..n]).is_none()), "cut short, refused");
    assert!(Grown::decode(&b[..b.len() - 1]).is_none(), "a truncated save is refused");
    // A file that can't be read says why.
    use fv_plants::{nursery::Unreadable, tree};
    let at = 4 + 1 + 4 + 8 + 4 + (4 + 4 + 4 * 8) + 4;
    assert_eq!(b[at], tree::FORMAT, "where the tree's version is");
    let with = |v: u8| { let mut c = b.clone(); c[at] = v; Grown::decode_why(&c).err() };
    assert_eq!((with(tree::FORMAT), with(tree::FORMAT + 1), with(tree::FORMAT_OLDEST - 1)), (None, Some(Unreadable::Newer(tree::FORMAT + 1)), Some(Unreadable::Older(tree::FORMAT_OLDEST - 1))));
    assert_eq!((Grown::decode_why(b"FVG").err(), Grown::decode_why(&b[..b.len() - 1]).err()), (Some(Unreadable::NotATree), Some(Unreadable::Damaged)));
    // Determinism on a short grow (two of them).
    let s = Instant::now();
    let a = nursery::grow(OAK, 1, 77).encode();
    let c = nursery::grow(OAK, 1, 77).encode();
    eprintln!("two 1-year oaks: {:.1} s, {} B", s.elapsed().as_secs_f64(), a.len());
    assert_eq!(a, c, "same seed, same bytes");
    assert_ne!(a, nursery::grow(OAK, 1, 78).encode(), "another seed, another tree");
}

/// WO32's case: a world that starts on 21 March. A birch lifted bare stands
/// bare until spring, then comes into leaf and keeps its crown.
#[test]
fn a_bare_birch_placed_in_march_leafs_out_in_spring() {
    let g = nursery::grow_bare(BIRCH, 5, 1);
    assert!(g.tree.alive && g.doy == nursery::BARE_LIFT_DOY);
    assert_eq!(g.stats.leaves, 0, "lifted bare");
    let mut sim = meadow(height(&g));
    let mut f = Flora::new(&sim, 9, 80);
    f.tree_light_every = 30;
    f.transplant(&mut sim, &g, 24, 24).expect("transplanted");
    let look = |f: &Flora, sim: &Sim| { let t = &f.trees[0]; (t.leaf_mass(&sim.world), t.wood_mass(&sim.world), t.height_cells(&sim.world)) };
    let march = look(&f, &sim);
    assert_eq!(march.0, 0, "bare on 21 March");
    f.grow_days(&mut sim, 71);
    exact(&sim, "31 May");
    let may = look(&f, &sim);
    eprintln!("bare birch, leaves / wood / height: 21 March {march:?}, 31 May {may:?}");
    assert!(f.trees[0].alive && may.0 > 0, "in leaf by the end of May");
    assert!(may.1 >= march.1 && may.2 >= march.2, "it keeps its crown");
}
