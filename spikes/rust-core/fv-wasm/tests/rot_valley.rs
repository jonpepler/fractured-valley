//! Rot on the generated valley (a sparse, levels world): its bricks are
//! nearly all held at 40 cm, their solids only kept. Rot goes on in them,
//! with the books exact.
#![cfg(feature = "rot")]

use fv_core::cell::Cell;
use fv_core::world::kept_of;
use fv_wasm::sandbox::Sandbox;

#[test]
fn rot_goes_on_in_the_generated_valley_with_the_books_exact() {
    let mut s = Sandbox::generated_in(16, 3, 1000).unwrap();
    s.step(3);
    let sim = s.sim_mut();
    // A carcass (one cell) laid on the meadow in the middle.
    fv_rot::subs::add_to_world(&mut sim.world);
    let flesh = fv_rot::subs::id_of(&sim.world.subs, fv_rot::subs::FLESH_NAME).unwrap();
    let (x, y) = (sim.world.nx / 2, sim.world.ny / 2);
    let z = (0..sim.world.nz).rev().find(|&z| sim.world.get(x, y, z).solid_mass().0 > 0).unwrap() + 1;
    let was = *sim.world.get(x, y, z);
    let c = kept_of(&Cell::solid_of(flesh, 1000, 2_300, sim.world.ambient, &sim.world.subs));
    // Its matter in, what stood there out (the air it displaces is the
    // climate's, which `edit_kept` books).
    let of = |c: &Cell| { let mut t = fv_core::ledger::Totals::default(); t.add(c, &sim.world.subs); (t.energy(), t.mass()) };
    let (new, old) = (of(&c), of(&kept_of(&was)));
    sim.edit_kept(|w, _| w.set(x, y, z, c));
    sim.books.commands += new.0 - old.0;
    sim.books.commands_mass += new.1 - old.1;
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "placed");
    let mut rot = fv_rot::Rot::new();
    let t = std::time::Instant::now();
    let adopted = rot.adopt_surface(sim);
    let columns = sim.world.nx * sim.world.ny;
    let start = t.elapsed();
    let under = rot.patches.iter().filter(|(k, p)| p.kind == fv_rot::Kind::Soil && k[0].abs_diff(x) + k[1].abs_diff(y) <= 1).count();
    assert_eq!(under, 5, "the soil under it and on its four sides");
    // Living meadow and the soil under it aren't rot's.
    assert!(adopted < columns / 4, "only what's dead and the ground under it: {adopted} of {columns} columns");
    let t = std::time::Instant::now();
    rot.advance(sim, 30 * fv_rot::kin::DAY_MS);
    let took = t.elapsed();
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books exact");
    assert!(sim.first_impossible().is_none(), "{:?}", sim.first_impossible());
    rot.check(sim).unwrap();
    let g = fv_rot::book::ground_under(&sim.world, [x, y, z - 1]);
    eprintln!("soil under the carcass at z {} (carcass at {z}): {} mg of mineral N", g[2], rot.soil_n(g) / 1_000);
    assert!(rot.soil_n(g) > 1_000_000, "it feeds the soil under it");
    let respired: i64 = rot.respired.iter().sum();
    eprintln!("valley: {adopted} cells, {} g respired in 30 days; found in {start:?}, skipped in {took:?}", respired / 1_000_000);
    assert!(respired > 0, "it rots");
    for _ in 0..8 { sim.step(); assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "the ticks after") }
}

/// The demo's own valley, 50 m: what a season's skip costs (printed; run
/// with --nocapture).
#[test]
fn a_season_in_the_demos_valley() {
    let mut s = Sandbox::generated_in(50, 7, 1000).unwrap();
    s.step(1);
    let sim = s.sim_mut();
    fv_rot::subs::add_to_world(&mut sim.world);
    let mut rot = fv_rot::Rot::new();
    let t = std::time::Instant::now();
    let adopted = rot.adopt_surface(sim);
    let found = t.elapsed();
    let t = std::time::Instant::now();
    rot.advance(sim, 91 * fv_rot::kin::DAY_MS);
    let mut kinds = std::collections::BTreeMap::new();
    for p in rot.patches.values() { *kinds.entry(format!("{:?}", p.kind)).or_insert(0) += 1 }
    eprintln!("50 m valley: {adopted} cells {kinds:?}, found in {found:?}, 91 days in {:?}", t.elapsed());
    // As the sandbox does it: a week at a time, looking for ground laid bare each time.
    let t = std::time::Instant::now();
    for _ in 0..13 { rot.advance(sim, 7 * fv_rot::kin::DAY_MS) }
    eprintln!("another 91 days, a week at a time: {:?}, {} cells", t.elapsed(), rot.patches.len());
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
    rot.check(sim).unwrap();
}

/// Fire is how most of the valley's ground dies: turf that burns away, or
/// is dug up, leaves soil nothing feeds, and rot takes it at the next skip.
#[test]
fn ground_burnt_or_dug_bare_is_tracked_at_the_next_skip() {
    use fv_core::cell::VOLATILE;
    use fv_core::substance::{GRASS, SOIL};
    let mut s = Sandbox::generated_in(8, 3, 1000).unwrap();
    s.step(1);
    let (nx, ny, nz) = { let w = &s.sim().world; (w.nx, w.ny, w.nz) };
    let top = |s: &Sandbox, x: usize, y: usize, sub: u8| (0..nz).rev().find(|&z| s.sim().world.get(x, y, z).substance == sub);
    let mut rot = fv_rot::Rot::new();
    rot.adopt_surface(s.sim());
    assert_eq!(rot.adopt_laid_bare(s.sim()), 0, "nothing has died yet");
    // Light the meadow in the middle, upwind or not, and let it burn.
    let (x, y) = (nx / 2, ny / 2);
    let g = top(&s, x, y, GRASS).expect("meadow");
    let green = |s: &Sandbox, x: usize, y: usize, share: i64| top(s, x, y, SOIL).is_some_and(|z| {
        let (w, over) = (&s.sim().world, s.sim().world.get(x, y, z + 1));
        let full = &w.subs[GRASS as usize];
        over.substance == GRASS && over.solid[VOLATILE].0 * share >= full.full_mass.0 * full.composition[VOLATILE] / 1_000
    });
    let grew: Vec<(usize, usize)> = (0..nx).flat_map(|x| (0..ny).map(move |y| (x, y))).filter(|&(x, y)| green(&s, x, y, 5)).collect();
    // (Until enough of it has gone, however fast fire spreads.)
    for t in 0..600 {
        if t < 60 { s.heat(x as i32, y as i32, g as i32, 2_000); }
        s.step(1);
        if t % 40 == 39 && grew.iter().filter(|&&(x, y)| !green(&s, x, y, 20)).count() >= 12 { break }
    }
    let burnt: Vec<[usize; 3]> = grew.iter().filter(|&&(x, y)| !green(&s, x, y, 20)).filter_map(|&(x, y)| Some([x, y, top(&s, x, y, SOIL)?])).collect();
    // And dig a hole in the far corner: turf and a cell of soil out.
    let (hx, hy) = (12, 12);
    let hz = top(&s, hx, hy, SOIL).unwrap();
    s.put_box(hx as i32, hy as i32, hz as i32, hx as i32, hy as i32, hz as i32 + 3, "air", 0, false, 0, 15.0).map_err(|_| ()).unwrap();
    s.step(40);
    assert_ne!(s.sim().world.get(hx, hy, hz).substance, SOIL, "dug");
    let known = rot.patches.len();
    let sim = s.sim_mut();
    rot.advance(sim, fv_rot::kin::DAY_MS);
    eprintln!("{} columns burnt bare; rot took {} more cells", burnt.len(), rot.patches.len() - known);
    assert!(burnt.len() >= 5, "the meadow burnt");
    for at in &burnt { assert!(rot.soil_nitrogen(*at).is_some(), "burnt ground at {at:?} is tracked") }
    assert!(rot.soil_nitrogen([hx, hy, hz - 1]).is_some(), "so is the hole's floor");
    assert!(rot.patches.len() - known <= 2 * burnt.len() + 40, "and not the living meadow round it");
    // Its humus runs down.
    let humus = |r: &fv_rot::Rot| burnt.iter().map(|a| r.patches[a].organic()).sum::<i64>();
    let before = humus(&rot);
    rot.advance(sim, 90 * fv_rot::kin::DAY_MS);
    assert!(humus(&rot) < before);
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
    rot.check(sim).unwrap();
}
