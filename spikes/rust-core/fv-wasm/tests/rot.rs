//! Rot in the sandbox (WO22's fv-rot, behind the `rot` feature): skipping
//! ahead rots dead matter with the books exact, and after that every tick
//! rots too; the same clicks give the same world.
#![cfg(feature = "rot")]

use fv_core::substance::*;
use fv_wasm::sandbox::Sandbox;

fn check(s: &Sandbox, what: &str) {
    assert_eq!((s.sim().energy_gap(), s.sim().mass_gap()), (0, 0), "{what}: books at tick {}", s.sim().world.tick);
    assert!(s.sim().first_impossible().is_none(), "{what}: impossible at tick {}: {:?}", s.sim().world.tick, s.sim().first_impossible());
    if let Some(r) = s.rot() { r.check(s.sim()).unwrap_or_else(|e| panic!("{what}: rot's own books: {e}")) }
}

fn organic(s: &Sandbox) -> i64 { s.rot().map_or(0, |r| r.patches.values().map(|p| p.organic()).sum()) }

/// A stone slab on the grass with a layer of fallen leaves on it.
fn leaf_litter() -> Sandbox {
    let mut s = Sandbox::new("ground", 16, 16, 16, 2).unwrap();
    s.put_box(4, 4, 5, 11, 11, 5, "solid", STONE, true, 0, 15.0).unwrap();
    s.put_box(5, 5, 6, 10, 10, 6, "solid", LEAVES, false, 0, 15.0).unwrap();
    for _ in 0..3 { s.step(1); check(&s, "placing"); }
    s
}

#[test]
fn skipping_a_season_rots_fallen_leaves_with_the_books_exact() {
    let mut s = leaf_litter();
    assert!(s.rot().is_none(), "no rot until asked");
    // A day first: what's there is adopted, nothing much gone yet.
    assert!(s.advance_rot(86_400.0));
    check(&s, "a day");
    let start = organic(&s);
    assert!(start > 0, "the leaves and soil are rotting");
    assert!(s.advance_rot(91.0 * 86_400.0));
    check(&s, "a season");
    let after = organic(&s);
    assert!(after < start, "a season of rot leaves less organic matter: {start} → {after}");
    // And the world keeps running, rotting every tick.
    for _ in 0..20 { s.step(1); check(&s, "ticks after"); }
    // Leaves dropped later (on the bare stone at the edge) rot too.
    s.put_box(4, 4, 6, 4, 11, 6, "solid", LEAVES, false, 0, 15.0).unwrap();
    let n = s.rot().unwrap().patches.len();
    for _ in 0..3 { s.step(1); check(&s, "new leaves"); }
    assert!(s.rot().unwrap().patches.len() > n, "new leaves taken in");
}

#[test]
fn the_same_skips_give_the_same_world() {
    let run = || {
        let mut s = leaf_litter();
        s.advance_rot(30.0 * 86_400.0);
        for _ in 0..5 { s.step(1); }
        (s.hash(), organic(&s))
    };
    assert_eq!(run(), run());
}

/// The generated valley (WO22's coarse-level rot): a skip rots the ground's
/// top layer, held at 10 cm or 40 cm alike, with the books exact; the world
/// runs on, and the view's water keeps its own colour.
#[test]
fn the_valley_rots_on_a_skip_with_the_books_exact() {
    let mut s = Sandbox::generated(16, 7).unwrap();
    s.step(2);
    check(&s, "the valley");
    let t0 = std::time::Instant::now();
    assert!(s.advance_rot(30.0 * 86_400.0));
    let took = t0.elapsed();
    check(&s, "30 days");
    let n = s.rot().unwrap().patches.len();
    assert!(n > 1000, "the ground's top layer is rotting: {n} cells");
    eprintln!("valley 16 m: 30 days of rot in {took:?}, {n} cells");
    for _ in 0..5 { s.step(1); check(&s, "ticks after"); }
    // Flesh and food came first, so water's made-up id is past them both.
    let subs = s.sim().world.subs.clone();
    let flesh = subs.iter().position(|x| x.name == "flesh").expect("flesh in the valley's table");
    let v = s.valley_view().unwrap();
    assert_eq!(v.colours.len(), subs.len() + 1, "the substances' colours, then water's");
    assert_ne!(v.colours[flesh], v.colours[subs.len()], "water isn't drawn as flesh");
}

/// Soil laid with the tool in the valley after rot started rots too: rot
/// takes the edited cells once their brick is at 10 cm (no rescan of the
/// whole valley).
#[test]
fn soil_laid_in_the_valley_after_rot_started_is_taken() {
    let mut s = Sandbox::generated(16, 7).unwrap();
    s.step(2);
    assert!(s.advance_rot(86_400.0));
    let (x, y, z) = (s.sim().world.nx / 2, s.sim().world.ny / 2, s.sim().world.nz - 2);
    assert!(!s.rot().unwrap().patches.contains_key(&[x, y, z]), "air up there to start with");
    s.put_box(x as i32, y as i32, z as i32, x as i32, y as i32, z as i32, "solid", SOIL, true, 0, 15.0).unwrap();
    let mut taken = false;
    for _ in 0..60 {
        s.step(1);
        check(&s, "after the edit");
        if s.rot().unwrap().patches.contains_key(&[x, y, z]) { taken = true; break }
    }
    assert!(taken, "the soil laid at {:?} is rotting", [x, y, z]);
    assert!(s.advance_rot(7.0 * 86_400.0));
    check(&s, "a week on");
}
