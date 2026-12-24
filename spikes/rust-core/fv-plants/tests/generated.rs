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

/// The same in WO19's 16 m valley (it took 7 minutes while plan A lit the
/// whole valley; seconds with [`fv_plants::near`]).
#[test]
#[cfg_attr(debug_assertions, ignore)]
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

/// A seedling planted on ground nothing has refined: the engine holds its
/// ground at 10 cm within a coarse step, it grows, its ground may lapse
/// while the valley ticks, and it grows on; a tree lifted from the nursery
/// goes in the same way. Books exact throughout. (Release only: 10 m of
/// valley's light.)
#[test]
#[cfg_attr(debug_assertions, ignore)]
fn trees_are_planted_and_grow_on_untouched_valley_ground() {
    use fv_plants::flora::NoPlant;
    use fv_plants::nursery::Refusal;
    let mut sim = generated(10, 3, 0, 0);
    sim.step();
    let mut flora = Flora::new(&sim, 3, 100);
    flora.step_days = 7;
    let coarse = |sim: &Sim, p: [usize; 3]| !fv_plants::book::editable(sim, p);
    // Level enough ground with soil, away from the edge, still at 40 cm.
    let spot = |f: &Flora, sim: &Sim, from: usize| f.columns.iter().filter(|c| c.soil >= 4 && (from..from + 8).contains(&(c.x as usize)) && (30..60).contains(&(c.y as usize)) && coarse(sim, c.soil_at(0)))
        .map(|c| (c.x as usize, c.y as usize)).next().expect("soil still at 40 cm");
    let (x, y) = spot(&flora, &sim, 28);
    let mut later = 0;
    let k = loop {
        let before = (sim.energy_gap(), sim.mass_gap(), flora.trees.len());
        match flora.plant_tree_why(&mut sim, x, y, 1) {
            Ok(k) => break k,
            Err(NoPlant::Later) => { assert_eq!(before, (sim.energy_gap(), sim.mass_gap(), flora.trees.len())); later += 1; assert!(later < 64); sim.step() }
            Err(e) => panic!("{e:?}"),
        }
    };
    assert!(later > 0, "it asked mid-step at least once");
    exact(&sim, "planted");
    let base = flora.trees[k].base.map(|v| v as usize);
    assert!(!coarse(&sim, base));
    let tissue = |f: &Flora, sim: &Sim| f.trees[k].leaf_mass(&sim.world) + f.trees[k].wood_mass(&sim.world) + f.trees[k].roots + f.trees[k].reserve;
    let m0 = tissue(&flora, &sim);
    let grow = |flora: &mut Flora, sim: &mut Sim, days: u32| {
        for _ in 0..64 { if flora.hold_ground(sim) == fv_plants::ground::Ground::Held { break } sim.step() }
        assert_eq!(flora.hold_ground(sim), fv_plants::ground::Ground::Held);
        let t = std::time::Instant::now();
        flora.grow_days(sim, days);
        eprintln!("{days} days: {:?}", t.elapsed());
        exact(sim, "grown");
    };
    grow(&mut flora, &mut sim, 56);
    let m1 = tissue(&flora, &sim);
    assert!(m1 > m0, "the seedling grew: {m0} -> {m1}");
    // The valley ticks on; quiet ground round it may go back to 40 cm.
    for _ in 0..40 { sim.step() }
    exact(&sim, "ticked");
    let all = flora.trees[k].ground(&sim.world, &flora.columns, &flora.col_at);
    eprintln!("after 40 ticks {} of its {} bricks are back at 40 cm", fv_plants::ground::coarse(&sim, &all).len(), all.len());
    assert!(!fv_plants::foliage::leafy(&flora, &sim).is_empty());
    grow(&mut flora, &mut sim, 28);
    assert!(tissue(&flora, &sim) > m1, "and grew on");
    // A tree of two years from the nursery.
    let g = fv_plants::nursery::grow(1, 2, 1);
    let (x, y) = spot(&flora, &sim, 60);
    let mut later = 0;
    loop {
        match flora.transplant_why(&mut sim, &g, x, y) {
            Ok(_) => break,
            Err(Refusal::Later) => { later += 1; assert!(later < 64); sim.step() }
            Err(e) => panic!("{e:?}"),
        }
    }
    exact(&sim, "transplanted");
    grow(&mut flora, &mut sim, 14);
    for _ in 0..10 { sim.step() }
    exact(&sim, "ticked again");
    assert!(flora.trees.iter().all(|t| t.alive), "both stand");
}

/// Light measured near the plants ([`fv_plants::near`]) is at least as close
/// to the truth as plan A over the whole valley, and within plan A's own gate
/// (ruling R2, as `tests/light_fast.rs`): 90 % of the cells that get at least
/// 5 % of the brightest within 10 %, the total within 2 %. The truth here:
/// the mean of 16 whole valleys with 16 shapes of clear air round them, which
/// evens out where the beams happen to enter. Grass on refined ground at the
/// valley's middle and by its corner, in midsummer and under March's low
/// sun. (Release only: plan A over 10 m of valley.)
#[test]
#[cfg_attr(debug_assertions, ignore)]
fn light_near_the_plants_beats_the_whole_valleys() {
    use fv_plants::near::{absorbed_in, Shape};
    use fv_plants::replay::{measure, Method, Scatter};
    let mut sim = generated(10, 3, 0, 4);
    for _ in 0..3 { sim.step() }
    let mut keys = std::collections::BTreeSet::new();
    let flora = Flora::new(&sim, 3, 100);
    for c in flora.columns.iter().filter(|c| c.x < 16 && c.y < 16) { let p = c.grass_at(); fv_plants::ground::bricks(&sim.world, p.map(|v| v as i64 - 1), p.map(|v| v as i64 + 1), &mut keys); }
    for _ in 0..64 { if fv_plants::ground::hold(&mut sim, &keys) == fv_plants::ground::Ground::Held { break } sim.step() }
    let cells: Vec<[usize; 3]> = flora.columns.iter().filter(|c| c.has_grass(&sim.world) && fv_plants::book::editable(&sim, c.grass_at())).map(|c| c.grass_at()).collect();
    let corner = cells.iter().filter(|p| p[0] < 16 && p[1] < 16).count();
    assert!(corner > 50 && cells.len() > corner + 200, "{} cells, {corner} by the corner", cells.len());
    for doy in [172, 75] {
        let beams = fv_plants::calendar::beams(doy);
        let mut truth = vec![0i64; cells.len()];
        for k in 0..16 {
            let shape = Shape { margin: 99, air: 1 + k % 4, pad: [k % 5, k * 3 % 5] };
            for (t, v) in truth.iter_mut().zip(absorbed_in(&sim, &cells, &beams, 8, Scatter::PerPart, shape)) { *t += v }
        }
        for t in &mut truth { *t /= 16 }
        let top = *truth.iter().max().unwrap() as f64;
        let off = |v: &[i64]| {
            let mut e: Vec<f64> = v.iter().zip(&truth).filter(|(_, &t)| t as f64 >= top * 0.05).map(|(&v, &t)| ((v - t) as f64 / t as f64).abs()).collect();
            e.sort_by(f64::total_cmp);
            let (a, b): (i64, i64) = (v.iter().sum(), truth.iter().sum());
            (e[(e.len() - 1) * 9 / 10], (a - b) as f64 / b as f64)
        };
        let t = std::time::Instant::now();
        let whole = off(&fv_plants::light::engine_absorbed(&sim, &cells, &beams, 8));
        let (tw, t) = (t.elapsed(), std::time::Instant::now());
        let near = off(&measure(&sim, &cells, &beams, 8, Method::DEFAULT));
        eprintln!("day {doy}, p90 and total against the truth: whole valley {:.1} %, {:+.2} % in {tw:.1?}; near {:.1} %, {:+.2} % in {:.1?}", whole.0 * 100.0, whole.1 * 100.0, near.0 * 100.0, near.1 * 100.0, t.elapsed());
        assert!(near.0 <= whole.0, "day {doy}: near {} against {}", near.0, whole.0);
        assert!(near.0 <= 0.10 && near.1.abs() <= 0.02, "day {doy}: {near:?}");
    }
}
/// WO19, 23 December: an oak planted in the dry-season valley never grew.
/// Cured grass stands two cells tall there, so its first leaves hung over a
/// tuft, joined to nothing, and fell. Planted on such a tuft, it keeps its
/// leaves and lays wood; and tall straw left standing falls in time.
#[test]
#[cfg_attr(debug_assertions, ignore)]
fn a_seedling_grows_where_tall_dead_grass_stood() {
    let mut sim = generated(16, 7, 1_000, 0);
    for _ in 0..2 { sim.step() }
    let mut f = Flora::new(&sim, sim.world.seed, 100);
    f.step_days = 7;
    let c = *f.columns.iter().find(|c| c.soil >= 4 && (70..90).contains(&(c.x as usize)) && (70..90).contains(&(c.y as usize)) && c.straw_over(&sim.world).is_some()).expect("tall grass near the middle");
    let k = loop {
        match f.plant_tree_why(&mut sim, c.x as usize, c.y as usize, 0) { Ok(k) => break k, Err(fv_plants::flora::NoPlant::Later) => sim.step(), Err(e) => panic!("{e:?}") }
    };
    exact(&sim, "planted");
    let straw = |f: &Flora, sim: &Sim| f.columns.iter().filter(|c| fv_plants::book::editable(sim, c.soil_at(0))).filter_map(|c| c.straw_over(&sim.world)).map(|p| sim.world.get(p[0], p[1], p[2]).solid_mass().0).sum::<i64>();
    let (wood, before) = (f.trees[k].wood_mass(&sim.world), straw(&f, &sim));
    assert!(f.trees[k].leaf_mass(&sim.world) > 0 && before > 0);
    f.grow_days(&mut sim, 91);
    exact(&sim, "a season");
    let (t, left) = (&f.trees[k], straw(&f, &sim));
    eprintln!("oak on a tall tuft after a season: leaves {} mg, wood {} mg (from {}); tall straw {} g, from {}", t.leaf_mass(&sim.world) / 1_000, t.wood_mass(&sim.world) / 1_000, wood / 1_000, left / 1_000_000, before / 1_000_000);
    assert!(t.alive && t.leaf_mass(&sim.world) > 0, "it keeps its leaves");
    assert!(t.wood_mass(&sim.world) > wood, "and lays wood");
    assert!(left * 2 < before, "the tall straw falls");
}

/// Marking what is alive reaches plants on ground no 10 cm cells are held
/// for: grass put down by hand there, and a tree that died, whose ground the
/// engine lets go (WO31 bug 34: both were written to out of bounds, which
/// ended the browser's page).
#[test]
fn plants_on_ground_let_go_are_marked_living_or_dead() {
    let mut sim = generated(10, 5, 1_000, 0);
    for _ in 0..3 { sim.step() }
    let mut flora = Flora::new(&sim, 3, 170);
    // Grass where a column has none marked: as if just put down.
    let i = flora.columns.iter().position(|c| c.has_grass(&sim.world) && c.live > 0 && { let g = c.grass_at(); sim.world.try_idx(g[0], g[1], g[2]).is_none() }).expect("grass on ground let go");
    let g = flora.columns[i].grass_at();
    let was = *sim.world.get(g[0], g[1], g[2]);
    flora.columns[i].live = was.solid_mass().0;
    sim.edit_kept(|w, _| w.set(g[0], g[1], g[2], fv_core::cell::Cell { living: false, ..was }));
    flora.mark_living(&mut sim);
    assert!(sim.world.get(g[0], g[1], g[2]).living, "live grass is marked");
    flora.columns[i].live = 0;
    flora.mark_living(&mut sim);
    assert!(!sim.world.get(g[0], g[1], g[2]).living, "and straw isn't");
    // A leafy place of a dead tree, up where nothing is held.
    let (x, y) = (sim.world.nx / 2, sim.world.ny / 2);
    let k = (0..64).find_map(|_| match flora.plant_tree_why(&mut sim, x, y, 0) { Ok(k) => Some(k), Err(_) => { sim.step(); None } }).expect("a seedling");
    let mut t = flora.trees[k].clone();
    let away = (0..sim.world.nx).step_by(B).find(|&x| { let c = flora.columns[flora.col_at[y * sim.world.nx + x] as usize].grass_at(); sim.world.try_idx(c[0], c[1], c[2]).is_none() }).expect("ground let go");
    let b = flora.columns[flora.col_at[y * sim.world.nx + away] as usize];
    t.base = b.soil_at(0).map(|v| v as u16);
    t.alive = false;
    assert!(t.claimed_cells(&sim.world).iter().any(|&i| i >= sim.world.cells.len()), "it reaches past what is held");
    // Leaves marked living in the air round its foot, on some of its places.
    let leaf = fv_core::world::kept_of(&fv_core::cell::Cell { living: true, ..fv_core::cell::Cell::solid_of(fv_core::substance::LEAVES, 100, 1_000, fv_core::units::celsius(12), &sim.world.subs) });
    let mut put = Vec::new();
    sim.edit_kept(|w, _| for z in 1..5 { for y in b.y as usize - 1..b.y as usize + 2 { for x in (b.x as usize).max(1) - 1..b.x as usize + 2 {
        let p = [x, y, b.top as usize + z];
        if !w.get(p[0], p[1], p[2]).has_solid() { w.set(p[0], p[1], p[2], leaf); put.push(p) }
    }}});
    let gaps = (sim.energy_gap(), sim.mass_gap());
    flora.trees[k] = t;
    flora.mark_living(&mut sim);
    let dead = put.iter().filter(|p| !sim.world.get(p[0], p[1], p[2]).living).count();
    eprintln!("{dead} of {} leaf cells are the dead tree's", put.len());
    assert!(dead > 0 && dead < put.len(), "its own leaves are marked dead, no others");
    assert_eq!((sim.energy_gap(), sim.mass_gap()), gaps, "marking moves no matter");
    // And days pass over it all.
    flora.grow_days(&mut sim, 2);
}
