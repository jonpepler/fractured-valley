//! Trees grown on the growth clock keep the engine's books exact, grow into
//! plausible shapes, compete, and seed new ones.
//!
//! Leaf light is the engine's own radiation (ruling R2, plan A), measured
//! on a copy of the world: ~3.5 s a call on a 24×24×64 world, scaling with
//! the world. The default tests are small; the decades-long plausibility
//! runs are in `slow`: `cargo test --release -p fv-plants --test trees slow::
//! -- --nocapture` (tens of minutes each).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::world::World;
use fv_plants::flora::Flora;
use fv_plants::species::*;
use fv_plants::tree::{self, Tree};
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

fn encoded(t: &Tree) -> usize { let mut b = Vec::new(); t.encode(&mut b); b.len() }

fn describe(t: &Tree, sim: &Sim, f: &Flora) -> String {
    let w = &sim.world;
    format!("{} age {}y: height {:.1} m, crown base {:.1} m, stem Ø {} mm at 1.3 m ({} mm at base), leaves {:.2} kg, wood {:.2} kg, roots {:.2} kg, reserve {:.2} kg, nodes {}, shed {}+{} pruned, RAM {} B, encoded {} B, alive {} {:?} (stress years {})",
        t.species().name, t.year, t.height_cells(w) as f64 / 10.0, t.crown_base_cells(w) as f64 / 10.0,
        t.stem_diameter_mm(w, 13), t.stem_diameter_mm(w, 1),
        t.leaf_mass(w) as f64 / 1e9, t.wood_mass(w) as f64 / 1e9, t.roots as f64 / 1e9, t.reserve(w, &f.columns, &f.col_at) as f64 / 1e9,
        t.live_nodes(), t.stats.shed_branches, t.stats.pruned, t.memory_bytes(), encoded(t), t.alive, t.death, t.stress_years)
}

/// Light measured every 60 days with 4 ticks a beam (between measurements
/// it follows the calendar's PAR): keeps engine-light tests affordable.
fn affordable(f: &mut Flora) { f.tree_light_every = 60; f.light_ticks = 4 }

/// Planted in spring (day 100); grows first to midsummer, so each yearly
/// report sees leaves on.
const START: u32 = 100;

fn grow(sim: &mut Sim, flora: &mut Flora, years: u32, what: &str, every: u32) -> f64 {
    let start = Instant::now();
    flora.grow_days(sim, 100);
    for y in 0..years {
        flora.grow_days(sim, 365);
        exact(sim, &format!("{what} year {y}"));
        if (y + 1) % every == 0 || y + 1 == years { for t in flora.trees.iter().take(3) { eprintln!("{what} y{}: {}", y + 1, describe(t, sim, flora)) } }
    }
    start.elapsed().as_secs_f64()
}

/// Seconds the grass columns alone take for `years` on the same world
/// (subtracted to time the trees).
fn grass_only(n: usize, nz: usize, years: u32) -> f64 {
    let mut sim = flat(n, nz);
    let mut flora = Flora::new(&sim, 5, START);
    affordable(&mut flora);
    let start = Instant::now();
    flora.grow_days(&mut sim, 100 + 365 * years);
    start.elapsed().as_secs_f64()
}

/// A flora seed whose background-mortality draws (4.6/max_age a year)
/// spare a lone tree at (24, 24) for `years`: the open-tree tests measure
/// growth, not the lottery.
fn spared_seed(species: u8, years: u64) -> u64 {
    let max_age = SPECIES[species as usize].max_age as u64;
    (5..).find(|&fs| {
        let ts = fv_core::rng::hash(fs, 0, 24, 24);
        (1..=years).all(|y| fv_core::rng::hash(ts, 0, y, 0xdead) % 1_000_000 >= 4_600_000 / max_age)
    }).unwrap()
}

fn open_tree(species: u8, years: u32, plant_doy: u32) -> (Sim, Flora, f64) {
    let mut sim = flat(48, 128);
    let mut flora = Flora::new(&sim, spared_seed(species, 45), plant_doy);
    affordable(&mut flora);
    flora.plant_tree(&mut sim, 24, 24, species).expect("planted");
    exact(&sim, "planted");
    let what = format!("open {}", SPECIES[species as usize].name);
    let secs = if plant_doy == START { grow(&mut sim, &mut flora, years, &what, 10) } else {
        let s = Instant::now();
        for y in 0..years { flora.grow_days(&mut sim, 365); exact(&sim, &format!("{what} {y}")) }
        // Then on to midsummer for the report.
        flora.grow_days(&mut sim, (365 + 200 - plant_doy) % 365);
        s.elapsed().as_secs_f64()
    };
    (sim, flora, secs)
}

/// Wood in the 5 × 5 cells round the stem `up` cells above the soil, µg.
fn stem_wood(sim: &Sim, t: &Tree, up: usize) -> i64 {
    let b = t.base.map(|v| v as usize);
    let mut m = 0;
    for y in b[1] - 2..=b[1] + 2 { for x in b[0] - 2..=b[0] + 2 {
        let c = sim.world.get(x, y, b[2] + up);
        if c.substance == WOOD || c.substance == KINDLING { m += c.solid_mass().0 }
    } }
    m
}

/// A trunk thickens at its foot too, taking the ground from the grass and
/// fallen leaves there, and has no thin neck where a side twig once grew
/// across its way: up to breast height it never thins to under 7/10 of the
/// wood it holds there.
fn trunk_has_no_neck(sim: &Sim, t: &Tree) {
    let by_height: Vec<i64> = (1..=13).map(|u| stem_wood(sim, t, u)).collect();
    eprintln!("stem wood by height, g: {:?}", by_height.iter().map(|m| m / 1_000_000).collect::<Vec<_>>());
    for (k, &m) in by_height.iter().enumerate() {
        assert!(m * 10 >= by_height[12] * 7, "the trunk holds {m} µg {} cm up and {} at 1.3 m", k * 10, by_height[12]);
    }
}

#[test]
fn a_midsummer_seedling_still_grows() {
    let mut sim = flat(24, 64);
    let mut flora = Flora::new(&sim, spared_seed(OAK, 10), 200);
    affordable(&mut flora);
    flora.plant_tree(&mut sim, 12, 12, OAK).expect("planted");
    let s = Instant::now();
    for y in 0..7 { flora.grow_days(&mut sim, 365); exact(&sim, &format!("midsummer {y}")) }
    flora.grow_days(&mut sim, 365);
    exact(&sim, "midsummer 8");
    let t = &flora.trees[0];
    eprintln!("midsummer oak after 8 years ({:.1} s): {}", s.elapsed().as_secs_f64(), describe(t, &sim, &flora));
    assert!(t.height_cells(&sim.world) >= 10 && t.live_nodes() >= 20, "a seedling planted at midsummer is still a dwarf");
}

#[test]
fn hazels_seed_and_seedlings_come_up() {
    // Two hazels (seed from 7 years) and an oak on a small plot, 10 years.
    let mut sim = flat(32, 64);
    let mut flora = Flora::new(&sim, 31, START);
    affordable(&mut flora);
    for &(x, y, s) in &[(8, 8, HAZEL), (24, 24, HAZEL), (8, 24, OAK)] { flora.plant_tree(&mut sim, x, y, s).expect("planted"); }
    let s = Instant::now();
    for y in 0..10 { flora.grow_days(&mut sim, 365); exact(&sim, &format!("seeds {y}")) }
    let set: i64 = flora.trees.iter().map(|t| t.stats.seed_set).sum();
    let alive = flora.trees.iter().filter(|t| t.alive).count();
    eprintln!("seeds ({:.1} s): set {:.1} g, bank {} cohorts, recruits {}, trees {} alive of {}; germination tries [up, blocked, dry, dark, unplantable] {:?}", s.elapsed().as_secs_f64(), set as f64 / 1e6, flora.seeds.len(), flora.recruits, alive, flora.trees.len(), flora.germ_tally);
    for t in flora.trees.iter().take(3) { eprintln!("seeds: {}", describe(t, &sim, &flora)) }
    assert!(set > 0, "mature trees set seed");
    let mut b = Vec::new();
    tree::encode_seeds(&flora.seeds, &mut b);
    let (back, used) = tree::decode_seeds(&b).unwrap();
    assert_eq!((back, used), (flora.seeds.clone(), b.len()));
    let dead = flora.dead_wood_cells(&sim);
    assert!(dead.iter().all(|c| matches!(sim.world.get(c[0], c[1], c[2]).substance, WOOD | KINDLING)));
    if flora.trees.iter().any(|t| !t.alive && t.wood_mass(&sim.world) > 0) { assert!(!dead.is_empty()) }
    eprintln!("seeds: {} dead-wood cells offered to the rotters", dead.len());
}

/// A seedling planted in midwinter keeps the rest of its seed as store and
/// comes into leaf in spring. (It once had neither leaves nor store, never
/// woke, and starved.)
#[test]
fn a_seedling_planted_in_winter_wakes_in_spring() {
    for species in [OAK, BIRCH, SPRUCE, HAZEL] {
        let mut sim = flat(24, 48);
        let mut flora = Flora::new(&sim, spared_seed(species, 4), 0);
        affordable(&mut flora);
        flora.plant_tree(&mut sim, 12, 12, species).expect("planted");
        exact(&sim, "planted");
        assert_eq!(flora.trees[0].leaf_mass(&sim.world), 0, "no leaves in January");
        flora.grow_days(&mut sim, 180);
        let june = flora.trees[0].leaf_mass(&sim.world);
        assert!(june > 0, "species {species}: in leaf by the end of June");
        flora.grow_days(&mut sim, 365);
        exact(&sim, "a year on");
        let t = &flora.trees[0];
        assert!(t.alive && t.leaf_mass(&sim.world) > june, "species {species}: growing a year on");
    }
}

/// Wood gets its share of what a tree makes as it makes it: a birch with a
/// good income thickens every year. (It once saved for all of next spring's
/// leaves first and stood still some years, which the slow-growth rule took
/// for starving.) Known gap: young trees still store about four times what
/// real ones do at the end of winter, because shoots here lengthen in spring
/// only, out of the store.
#[test]
fn a_healthy_birch_thickens_every_year() {
    let mut sim = flat(48, 90);
    let mut flora = Flora::new(&sim, spared_seed(BIRCH, 12), START);
    affordable(&mut flora);
    flora.plant_tree(&mut sim, 24, 24, BIRCH).expect("planted");
    let mut last = 0;
    for y in 1..=9 {
        flora.grow_days(&mut sim, 365);
        exact(&sim, &format!("year {y}"));
        let (t, w) = (&flora.trees[0], &sim.world);
        assert!(t.alive);
        let (d, leaf, wood, store) = (t.stem_diameter_um(w, 2), t.leaf_mass(w), t.wood_mass(w), t.reserve(w, &flora.columns, &flora.col_at));
        // Mean stored sugar and starch, mg per g: leaves 144, roots 106,
        // stems 70 (Martínez-Vilalta et al. 2016, Ecol. Monogr. 86:495–516).
        let usual = (leaf * 144 + t.roots * 106 + wood * 70) / 1_000;
        eprintln!("year {y}: stem {:.1} mm (+{:.1}), wood {} g, leaves {} g, store {} g, {:.1} × usual", d as f64 / 1e3, (d - last) as f64 / 1e3, wood / 1_000_000, leaf / 1_000_000, store / 1_000_000, store as f64 / usual as f64);
        if y >= 3 { assert!(d - last >= 1_000, "year {y}: the stem grew {} µm", d - last) }
        last = d;
    }
}

/// A birch stand 12 m across after 20 years: 144 trees, 1 m apart. Trees
/// near the edge get light from the side all the way down, so a plot must be
/// wide to have a middle that doesn't. (A 4.8 m plot, 7.5 m tall, had none:
/// its crowns started no higher than a lone tree's.)
struct Stand { alive: usize, starved: usize, shed: u32, edge: Vec<i64>, inner: Vec<i64> }

/// Rows of trees across the stand, and the rows from the edge in (the
/// outermost is 0) that count as its middle.
const ROWS: usize = 12;
const INNER_ROW: usize = 3;

fn birch_stand(seed: u64) -> Stand {
    let mut sim = flat(10 * ROWS, 128);
    let mut flora = Flora::new(&sim, seed, START);
    affordable(&mut flora);
    for j in 0..ROWS { for i in 0..ROWS { flora.plant_tree(&mut sim, 4 + 10 * i, 4 + 10 * j, BIRCH).expect("planted"); } }
    grow(&mut sim, &mut flora, 20, &format!("stand {seed}"), 20);
    assert_eq!(flora.tally.undone, 0);
    for t in flora.trees.iter().filter(|t| t.alive) { assert_eq!(t.loose_cells(&sim.world), 0, "tree {} has twigs hanging on nothing", t.id) }
    let first = || flora.trees.iter().filter(|t| t.id < (ROWS * ROWS) as u32);
    let row = |t: &Tree| { let (i, j) = (t.id as usize % ROWS, t.id as usize / ROWS); i.min(j).min(ROWS - 1 - i).min(ROWS - 1 - j) };
    let bases = |rows: std::ops::Range<usize>| first().filter(|t| t.alive && rows.contains(&row(t))).map(|t| t.crown_base_cells(&sim.world)).collect();
    Stand {
        alive: first().filter(|t| t.alive).count(),
        starved: first().filter(|t| t.death == Some(tree::Death::Starvation)).count(),
        shed: flora.trees.iter().map(|t| t.stats.shed_branches).sum(),
        edge: bases(0..1), inner: bases(INNER_ROW..ROWS),
    }
}

/// An open-grown birch after 20 years, from a flora seed at or after `from`
/// whose tree outlives them: its crown base (cells) and branches shed.
fn open_birch(from: u64) -> (i64, u32) {
    let max_age = SPECIES[BIRCH as usize].max_age as u64;
    let seed = (from..).find(|&fs| {
        let ts = fv_core::rng::hash(fs, 0, 24, 24);
        (1..=45).all(|y| fv_core::rng::hash(ts, 0, y, 0xdead) % 1_000_000 >= 4_600_000 / max_age)
    }).unwrap();
    let mut sim = flat(48, 128);
    let mut flora = Flora::new(&sim, seed, START);
    affordable(&mut flora);
    flora.plant_tree(&mut sim, 24, 24, BIRCH).expect("planted");
    grow(&mut sim, &mut flora, 20, &format!("open birch {seed}"), 20);
    let t = &flora.trees[0];
    assert!(t.alive);
    (t.crown_base_cells(&sim.world), t.stats.shed_branches)
}

#[test]
fn growth_is_deterministic_and_saves() {
    let run = || {
        let mut sim = flat(24, 64);
        let mut flora = Flora::new(&sim, 3, START);
        affordable(&mut flora);
        flora.plant_tree(&mut sim, 12, 12, BIRCH).unwrap();
        flora.plant_tree(&mut sim, 6, 6, SPRUCE).unwrap();
        flora.plant_tree(&mut sim, 18, 6, HAZEL).unwrap();
        for _ in 0..4 { flora.grow_days(&mut sim, 365); exact(&sim, "det") }
        for t in &flora.trees { eprintln!("det: {}", describe(t, &sim, &flora)) }
        // What one batched engine-light measurement costs here.
        let mut cells = Vec::new();
        for t in &flora.trees { cells.extend(t.light_samples(&sim.world).0) }
        let s0 = Instant::now();
        let got = fv_plants::light::engine_absorbed(&sim, &cells, &fv_plants::calendar::beams(180), flora.light_ticks);
        eprintln!("det: one engine light call, {} cells, {} ticks/beam, {}×{}×{} world: {:.2} s (sum {} J/day)", cells.len(), flora.light_ticks, sim.world.nx, sim.world.ny, sim.world.nz, s0.elapsed().as_secs_f64(), got.iter().sum::<i64>());
        // Saved and read back, a tree is the same tree.
        let mut bytes = Vec::new();
        for t in &flora.trees { t.encode(&mut bytes) }
        let mut at = 0;
        for t in &flora.trees {
            let (back, used) = Tree::decode(&bytes[at..]).expect("decodes");
            at += used;
            let mut b = Vec::new();
            back.encode(&mut b);
            let mut a = Vec::new();
            t.encode(&mut a);
            assert_eq!(a, b);
            assert_eq!(back.leaf_mass(&sim.world), t.leaf_mass(&sim.world));
        }
        (sim.world.hash(), bytes)
    };
    assert_eq!(run(), run());
}

#[test]
fn with_rot_on_roots_are_left_to_the_rotters() {
    // Roots and reserves are explicit tree state; with rot on, dead fine
    // roots stay in the soil (no respiring of them here), and the flora
    // reports each root cell's live mass for the rotters.
    let mut sim = flat(24, 64);
    let mut flora = Flora::new(&sim, 7, START);
    affordable(&mut flora);
    flora.rot_on = true;
    flora.plant_tree(&mut sim, 12, 12, OAK).unwrap();
    for y in 0..3 { flora.grow_days(&mut sim, 365); exact(&sim, &format!("rot on {y}")) }
    let t = &flora.trees[0];
    let live = flora.live_soil_cells(&sim);
    let reported: i64 = live.iter().map(|x| x.1).sum();
    eprintln!("rot on: roots {:.1} g, reserve {:.1} g; live soil cells {} holding {:.1} g", t.roots as f64 / 1e6, t.reserve as f64 / 1e6, live.len(), reported as f64 / 1e6);
    assert!(t.roots > 0 && t.reserve > 0);
    assert!(reported >= (t.roots + t.reserve) * 9 / 10, "the rotters are told about the tree's roots and reserves");
    let mut b = Vec::new();
    t.encode(&mut b);
    let (back, _) = Tree::decode(&b).unwrap();
    assert_eq!((back.roots, back.reserve), (t.roots, t.reserve));
}

/// Slow gates (minutes each): pushes skip them (`-- --skip slow::`), CI runs
/// them every night (`plants-gates.yml`), and they're run before a landing
/// that changes growth (`cargo test --release -p fv-plants slow::`).
mod slow {
    use super::*;

    /// Open-grown oak at 20 years, gated against real growth:
    /// - stem: Forestry Commission Information Note 12 (White 1998, "Estimating
    ///   the age of large and veteran trees in Britain"), Table 1a: common and
    ///   sessile oak in core development (to ~70–100 years) lay rings of 4 mm a
    ///   year open-grown on a good sheltered site (5 mm ideal, 3.5 mm average
    ///   parkland), i.e. 7–10 mm of diameter a year (girth ≈ 2.5 cm/yr): dbh
    ///   100–200 mm at 20 years, allowing a few years of establishment.
    /// - height: 7–13 m at 20 years (the lead's band, 8–12 m, ± a cell row).
    #[test]
    fn an_open_grown_oak_for_20_years() {
        let (mut sim, mut flora, secs) = open_tree(OAK, 20, START);
        let t = &flora.trees[0];
        let (h, d, ram, enc) = (t.height_cells(&sim.world), t.stem_diameter_mm(&sim.world, 13), t.memory_bytes(), encoded(t));
        let base = grass_only(48, 128, 20);
        eprintln!("open oak: {:.1} s for 20 years ({:.1} s of it grass alone): trees {:.2} ms per tree-day; undone {}", secs, base, (secs - base) * 1e3 / (20.0 * 365.0), flora.tally.undone);
        eprintln!("GATE open oak at 20: dbh {d} mm (FC IN 12: 100–200), height {h} cells (70–130), {ram} B RAM, {enc} B encoded");
        assert_eq!(flora.tally.undone, 0);
        assert!(t.alive);
        assert!((100..=200).contains(&d), "dbh at 20 years: {d} mm (FC IN 12 open-grown oak: 100–200 mm)");
        assert!((70..=130).contains(&h), "height at 20 years: {h} cells (7–13 m)");
        trunk_has_no_neck(&sim, t);
        // One piece, in leaf and bare (a leaf can be all that joins a twig).
        assert_eq!(t.loose_cells(&sim.world), 0, "twigs hang on nothing");
        flora.grow_days(&mut sim, 180);
        assert_eq!((flora.trees[0].leaf_mass(&sim.world), flora.trees[0].loose_cells(&sim.world)), (0, 0), "twigs hang on nothing once bare");
        for _ in 0..10 { sim.step() }
        assert!(sim.bodies.pieces.is_empty(), "{} pieces fell off the bare oak", sim.bodies.pieces.len());
        assert!(ram <= 20 * 1024 && enc <= 20 * 1024, "memory: {ram} B in RAM, {enc} B encoded");
    }

    /// Crowded birches thin themselves, shed branches in the shade and carry
    /// their crowns higher in the middle of the stand than at its edge.
    #[test]
    fn a_birch_stand_lifts_its_crowns() {
        let seeds = [1u64, 2];
        let (stands, open): (Vec<Stand>, Vec<(i64, u32)>) = std::thread::scope(|s| {
            let st: Vec<_> = seeds.map(|k| s.spawn(move || birch_stand(k))).into_iter().collect();
            let op: Vec<_> = [1_000u64, 2_000].map(|k| s.spawn(move || open_birch(k))).into_iter().collect();
            (st.into_iter().map(|h| h.join().unwrap()).collect(), op.into_iter().map(|h| h.join().unwrap()).collect())
        });
        let mean = |v: &[i64]| v.iter().sum::<i64>() as f64 / v.len().max(1) as f64;
        for (k, t) in seeds.iter().zip(&stands) {
            eprintln!("seed {k}: alive {} of {}, starved {}, shed {}; crown base, outermost row {:.1} cells {:?}, row {} and further in {:.1} {:?}", t.alive, ROWS * ROWS, t.starved, t.shed, mean(&t.edge), t.edge, INNER_ROW + 1, mean(&t.inner), t.inner);
        }
        // Per 25 trees planted (10 000 stems/ha).
        let per_25 = |f: &dyn Fn(&Stand) -> f64| stands.iter().map(f).sum::<f64>() / stands.len() as f64 * 25.0 / (ROWS * ROWS) as f64;
        let (alive, starved, shed) = (per_25(&|t| t.alive as f64), per_25(&|t| t.starved as f64), per_25(&|t| t.shed as f64));
        let edge = mean(&stands.iter().flat_map(|t| t.edge.clone()).collect::<Vec<_>>());
        let inner = mean(&stands.iter().flat_map(|t| t.inner.clone()).collect::<Vec<_>>());
        let open_shed = open.iter().map(|o| o.1 as f64).sum::<f64>() / open.len() as f64;
        eprintln!("GATE birch stand, 2 plots: alive {alive:.1} of 25 (5–10), starved {starved:.1}; crown base {inner:.1} cells inside vs {edge:.1} at the edge (lone trees {:?}); branches shed {shed:.0} per 25 trees vs {open_shed:.1}", open.iter().map(|o| o.0).collect::<Vec<_>>());
        // Self-thinning: 2 000–4 000 stems/ha at 20 years. A natural silver
        // birch stand on former farmland went from 11 600/ha at 8 years to
        // 2 733/ha at 17 (Aosaar, Mander, Varik et al. 2016, Silva Fennica
        // 50(4), article 1628, table 3), so about 7 in every 25 here.
        assert!((5.0..=10.0).contains(&alive) && starved > 0.0, "self-thinning: {alive:.1} of 25 alive, {starved:.1} starved");
        // [U]: 1.25 is ours, set on 24 Dec before the first 20-year run ended.
        // (A lone tree is no yardstick: the node budget prunes its low twigs.)
        assert!(inner >= 1.25 * edge, "crown base inside the stand {inner:.1} cells vs {edge:.1} at its edge");
        // Shading in the stand sheds far more branches than in the open.
        assert!(shed > 4.0 * open_shed.max(1.0), "stand sheds {shed:.0} per 25 trees, open {open_shed:.1}");
    }

    #[test]
    fn parents_seed_a_new_generation() {
        let mut sim = flat(48, 128);
        let mut flora = Flora::new(&sim, 21, START);
        affordable(&mut flora);
        for &(x, y, s) in &[(12, 12, HAZEL), (36, 36, HAZEL), (12, 36, OAK), (36, 12, BIRCH), (24, 24, HAZEL)] { flora.plant_tree(&mut sim, x, y, s).expect("planted"); }
        let start = Instant::now();
        flora.grow_days(&mut sim, 100);
        for y in 0..30 {
            flora.grow_days(&mut sim, 365);
            exact(&sim, &format!("regeneration year {y}"));
            if (y + 1) % 5 == 0 {
                let alive = flora.trees.iter().filter(|t| t.alive).count();
                let bank: i64 = flora.seeds.iter().map(|s| s.mass as i64).sum();
                eprintln!("regeneration y{}: trees {} alive of {}, recruits {}, seed bank {} cohorts {:.1} g, germination tries [up, blocked, dry, dark, unplantable] {:?}", y + 1, alive, flora.trees.len(), flora.recruits, flora.seeds.len(), bank as f64 / 1e6, flora.germ_tally);
            }
        }
        let secs = start.elapsed().as_secs_f64();
        let tree_days: f64 = flora.trees.iter().map(|t| t.age_days as f64).sum();
        eprintln!("regeneration: {:.1} s for {:.0} tree-days ({:.3} ms per tree-day incl. grass); seed set {:.1} g", secs, tree_days, secs * 1e3 / tree_days, flora.trees.iter().map(|t| t.stats.seed_set).sum::<i64>() as f64 / 1e6);
        for t in flora.trees.iter().take(4) { eprintln!("parent: {}", describe(t, &sim, &flora)) }
        assert!(flora.recruits >= 3, "seedlings appear");
        // Wood nobody living owns is offered to the rotters.
        let dead = flora.dead_wood_cells(&sim);
        eprintln!("regeneration: {} dead-wood cells for the rotters", dead.len());
        assert!(dead.iter().all(|c| matches!(sim.world.get(c[0], c[1], c[2]).substance, WOOD | KINDLING)));
        if flora.trees.iter().any(|t| !t.alive && t.wood_mass(&sim.world) > 0) { assert!(!dead.is_empty()) }
        let mut b = Vec::new();
        tree::encode_seeds(&flora.seeds, &mut b);
        let (back, used) = tree::decode_seeds(&b).unwrap();
        assert_eq!((back, used), (flora.seeds.clone(), b.len()));
    }

    /// Crowded trees keep to their own cells and stay in one piece, from one
    /// growth step to the next. (A shoot once grew diagonally past a neighbour's twig, took
    /// that twig for its own joint, and when the neighbour shed it as many as
    /// 31 cells of branch hung on nothing until autumn.)
    #[test]
    fn crowded_birches_share_no_twigs_and_none_hang_loose() {
        let n = 6;
        let mut sim = flat(10 * n, 128);
        let mut flora = Flora::new(&sim, 2, START);
        affordable(&mut flora);
        for j in 0..n { for i in 0..n { flora.plant_tree(&mut sim, 4 + 10 * i, 4 + 10 * j, BIRCH).expect("planted"); } }
        for step in 1..=9 * 73 {
            flora.grow_days(&mut sim, 5);
            let mut owner = std::collections::HashMap::new();
            for t in flora.trees.iter().filter(|t| t.alive) {
                assert_eq!(t.loose_cells(&sim.world), 0, "step {step}: tree {} has twigs hanging on nothing", t.id);
                for c in t.claimed_cells(&sim.world) { if let Some(o) = owner.insert(c, t.id) { panic!("step {step}: trees {o} and {} both claim cell {c}", t.id) } }
            }
        }
        exact(&sim, "a crowd");
    }
}
