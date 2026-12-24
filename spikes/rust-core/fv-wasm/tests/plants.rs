//! Plants in the sandbox (WO25's fv-plants, behind the `plants` feature): a
//! tree planted by a click grows over skipped days with the books exact,
//! alongside rot, and the same clicks and skips give the same world.
#![cfg(feature = "plants")]

use fv_wasm::sandbox::Sandbox;

fn check(s: &Sandbox, what: &str) {
    assert_eq!((s.sim().energy_gap(), s.sim().mass_gap()), (0, 0), "{what}: books at tick {}", s.sim().world.tick);
    assert!(s.sim().first_impossible().is_none(), "{what}: impossible at tick {}: {:?}", s.sim().world.tick, s.sim().first_impossible());
}

#[test]
fn a_planted_oak_grows_over_skipped_days() {
    let mut s = Sandbox::new("ground", 24, 24, 24, 3).unwrap();
    s.step(2);
    assert!(s.living_kinds().contains("\"oak\""), "{}", s.living_kinds());
    assert_eq!(s.plant(12, 12, 5, "no such tree"), 0);
    assert!(s.plant(12, 12, 5, "oak") > 0, "an oak on the grass");
    for _ in 0..3 { s.step(1); check(&s, "planted"); }
    let grass0 = s.flora().unwrap().grass_mass(s.sim());
    assert!(s.grow_days(30));
    check(&s, "30 days");
    let f = s.flora().unwrap();
    assert_eq!(f.trees.len(), 1);
    // The plants' looks go to the screen: grass at least, once each change.
    assert!(!s.living_now().foliage.is_empty(), "foliage for drawing");
    assert!(f.grass_mass(s.sim()) != grass0, "the grass grew or died back");
    for _ in 0..10 { s.step(1); check(&s, "ticks after"); }
}

#[cfg(feature = "rot")]
#[test]
fn plants_and_rot_skip_a_season_together() {
    let mut s = Sandbox::new("ground", 16, 16, 20, 2).unwrap();
    s.step(2);
    s.plant(8, 8, 5, "birch");
    // As the page's "skip a season" does: rot, then plants.
    assert!(s.advance_rot(91.0 * 86_400.0));
    assert!(s.grow_days(91));
    check(&s, "a season");
    assert!(s.flora().unwrap().rot_on, "rot owns decay");
    // The grass cells are in rot's care, their live share labelled live.
    let (f, r) = (s.flora().unwrap(), s.rot().unwrap());
    let grass: Vec<_> = f.columns.iter().map(|c| c.grass_at()).filter(|&at| f.grass_live_at(s.sim(), at).is_some()).collect();
    assert!(!grass.is_empty());
    let off: Vec<_> = grass.iter().filter_map(|at| { let got = r.patches.get(at).map(|p| p.work().pool[fv_rot::LIVE]); let organic = s.sim().world.get(at[0], at[1], at[2]).solid[fv_core::cell::VOLATILE].0;
        // Rot labels live the plants' own volatile figure for the grass, at
        // most what the cell holds.
        let want = f.grass_volatile_at(s.sim(), *at).map(|v| v.min(organic)); (got != want).then(|| (*at, got, want, organic)) }).take(5).collect();
    assert!(off.is_empty(), "grass cells whose live label differs (at, rot, plants, organic): {off:?} of {}", grass.len());
    for _ in 0..5 { s.step(1); check(&s, "after"); }
}

#[test]
fn the_same_plantings_give_the_same_world() {
    let run = || {
        let mut s = Sandbox::new("ground", 16, 16, 20, 1).unwrap();
        s.step(1);
        s.plant(5, 9, 5, "spruce");
        s.plant(10, 4, 5, "hazel");
        s.grow_days(20);
        s.step(3);
        s.hash()
    };
    assert_eq!(run(), run());
}

/// Rot never takes the plants' live soil matter (roots, reserves, seeds):
/// after skips of rot and growth, every live soil cell still holds at least
/// its live figure, and rot labels it live.
#[cfg(feature = "rot")]
#[test]
fn rot_leaves_live_roots_alone() {
    let mut s = Sandbox::new("ground", 16, 16, 20, 4).unwrap();
    s.step(2);
    assert!(s.plant(8, 8, 5, "oak") > 0);
    for k in 0..3 {
        assert!(s.advance_rot(60.0 * 86_400.0));
        assert!(s.grow_days(60));
        check(&s, "skips");
        let live = s.flora().unwrap().live_soil_volatile(s.sim());
        assert!(!live.is_empty(), "the grass and the oak have roots");
        // Rot again, before the plants move anything: nothing live goes.
        assert!(s.advance_rot(30.0 * 86_400.0));
        let rot = s.rot().unwrap();
        for &(at, m) in &live {
            // Rot's live label is the plants' exact volatile figure for the
            // tissue (roots, reserves, seed), whatever it's made of.
            let held = s.sim().world.get(at[0], at[1], at[2]).solid[fv_core::cell::VOLATILE].0;
            assert!(held >= m, "skip {k}: cell {at:?} holds {held} µg organic, under its live {m}");
            assert_eq!(rot.patches.get(&at).map(|p| p.work().pool[fv_rot::LIVE]), Some(m), "skip {k}: {at:?} labelled live");
        }
        check(&s, "after rot");
    }
}

/// Ground changed after the plants started (a soil mound built by hand):
/// a tree can be planted on top, and it grows with the books exact.
#[test]
fn a_tree_grows_on_a_mound_built_after_the_plants_began() {
    use fv_core::substance::SOIL;
    let mut s = Sandbox::new("ground", 16, 16, 20, 5).unwrap();
    s.step(2);
    assert!(s.plant(12, 12, 5, "hazel") > 0, "the plants begin");
    s.put_box(3, 3, 5, 6, 6, 6, "solid", SOIL, true, 0, 15.0).unwrap();
    for _ in 0..3 { s.step(1); check(&s, "mound"); }
    let k = s.plant(4, 4, 7, "oak");
    assert!(k > 0, "an oak on the mound");
    // Rooted in the mound's top soil (z 6), not at the old ground (z 3).
    assert_eq!(s.flora().unwrap().trees[k as usize - 1].base[2], 6, "the oak stands on the mound");
    assert!(s.grow_days(30));
    check(&s, "grown");
    assert_eq!(s.flora().unwrap().trees.len(), 2);
}

/// A death can be what starts rot (WO24's bodies): even then rot labels the
/// plants' live soil matter live from the first tick, and takes none of it.
#[cfg(all(feature = "rot", feature = "bodies"))]
#[test]
fn rot_started_by_a_death_leaves_live_roots_alone() {
    let mut s = Sandbox::new("ground", 16, 16, 20, 4).unwrap();
    s.step(2);
    assert!(s.plant(8, 8, 5, "oak") > 0);
    assert!(s.grow_days(60));
    assert!(s.rot().is_none(), "rot not started yet");
    s.place_body(3, 3, 19, "person");
    s.step(5);
    assert!(s.body_dies());
    for _ in 0..80 { s.step(1); if s.rot().is_some() { break } }
    assert!(s.rot().is_some(), "they came down and lie as flesh");
    let live = s.flora().unwrap().live_soil_volatile(s.sim());
    assert!(!live.is_empty(), "the grass and the oak have roots");
    for _ in 0..20 { s.step(1); check(&s, "ticks after the death") }
    let rot = s.rot().unwrap();
    for &(at, m) in &live {
        let held = s.sim().world.get(at[0], at[1], at[2]).solid[fv_core::cell::VOLATILE].0;
        assert!(held >= m, "cell {at:?} holds {held} µg organic, under its live {m}");
        assert_eq!(rot.patches.get(&at).map(|p| p.work().pool[fv_rot::LIVE]), Some(m), "{at:?} labelled live");
    }
}

/// In the generated valley (WO25's two-level planting): a tree planted on
/// 40 cm ground comes once the engine has refined it, and grows over a
/// skipped season with the books exact.
#[test]
fn a_tree_planted_in_the_valley_grows_over_a_season() {
    let mut s = Sandbox::generated(16, 7).unwrap();
    s.step(2);
    let (x, y) = (s.sim().world.nx as i32 / 2, s.sim().world.ny as i32 / 2);
    let r = s.plant(x, y, 0, "oak");
    assert!(r > 0, "planted, or waiting for the ground ({r})");
    let mut ticks = 0;
    while s.flora().map_or(0, |f| f.trees.len()) == 0 {
        s.step(1); ticks += 1;
        check(&s, "waiting for the ground");
        assert!(ticks < 64, "the tree came within a few coarse steps");
    }
    let t0 = std::time::Instant::now();
    assert!(s.grow_days(91));
    eprintln!("valley 16 m: planted after {ticks} ticks; 91 days grown in {:?}", t0.elapsed());
    check(&s, "a season on");
    assert!(s.flora().unwrap().trees.iter().any(|t| t.alive), "the tree lives");
    for _ in 0..5 { s.step(1); check(&s, "ticks after") }
}

/// In the valley rot tracks only dead things and the ground round them, so
/// the live label goes only to cells it takes; a death next to a tree takes
/// the ground round the body, roots and all, and those roots are labelled
/// live at once and never rot.
#[cfg(all(feature = "rot", feature = "bodies"))]
#[test]
fn a_death_beside_a_valley_tree_leaves_its_roots_alone() {
    let mut s = Sandbox::generated(16, 7).unwrap();
    s.step(2);
    let (x, y) = (s.sim().world.nx as i32 / 2, s.sim().world.ny as i32 / 2);
    assert!(s.plant(x, y, 0, "oak") > 0);
    for _ in 0..64 { s.step(1); if s.flora().map_or(0, |f| f.trees.len()) > 0 { break } }
    assert!(s.grow_days(60));
    check(&s, "the oak grown");
    s.place_body(x + 2, y, s.sim().world.nz as i32 - 1, "person");
    for _ in 0..10 { s.step(1); }
    assert!(s.body_dies());
    for _ in 0..64 { s.step(1); check(&s, "dying"); if s.living_now().figures.is_empty() { break } }
    assert!(s.living_now().figures.is_empty(), "the death came");
    for _ in 0..20 { s.step(1); check(&s, "rotting") }
    assert!(s.advance_rot(30.0 * 86_400.0));
    check(&s, "a month on");
    let live = s.flora().unwrap().live_soil_volatile(s.sim());
    let rot = s.rot().unwrap();
    let mut taken = 0;
    for &(at, m) in &live {
        let Some(p) = rot.patches.get(&at) else { continue };
        taken += 1;
        let held = s.sim().world.get(at[0], at[1], at[2]).solid[fv_core::cell::VOLATILE].0;
        assert!(held >= m, "cell {at:?} holds {held} µg organic, under its live {m}");
        assert_eq!(p.work().pool[fv_rot::LIVE], m, "{at:?} labelled live");
    }
    eprintln!("live root cells rot took: {taken} of {}", live.len());
}

/// The valley measures plant light monthly (`light_every` 30) to keep a
/// season's skip quick. Over a year that should move a young oak's and the
/// grass's growth by under 5 % against weekly light (24 Dec: 0.7 % and
/// 0.01 %). The oak is a seedling throughout (about 11 g), so this says
/// nothing of grown crowns. Run every night (`slow-tests.yml`).
#[test]
#[ignore = "slow: two valley years of growth; run nightly by slow-tests.yml"]
fn monthly_valley_light_grows_within_five_percent_of_weekly() {
    let grow = |every: u32| {
        let mut s = Sandbox::generated(16, 7).unwrap();
        s.step(2);
        let (x, y) = (s.sim().world.nx as i32 / 2, s.sim().world.ny as i32 / 2);
        assert!(s.plant(x, y, 0, "oak") > 0);
        for _ in 0..64 { s.step(1); if s.flora().map_or(0, |f| f.trees.len()) > 0 { break } }
        { let f = s.flora_mut().unwrap(); f.light_every = every; f.tree_light_every = every; }
        for _ in 0..4 { assert!(s.grow_days(91)); }
        check(&s, "a year on");
        let f = s.flora().unwrap();
        let t = &f.trees[0];
        (t.leaf_mass(&s.sim().world) + t.wood_mass(&s.sim().world), f.grass_mass(s.sim()))
    };
    let (weekly, monthly) = (grow(7), grow(30));
    eprintln!("a valley year: tree {} vs {} µg, grass {} vs {} µg (weekly vs monthly light)", weekly.0, monthly.0, weekly.1, monthly.1);
    let off = |a: i64, b: i64| (a - b).abs() as f64 / a.max(1) as f64;
    assert!(off(weekly.0, monthly.0) < 0.05, "tree biomass moves {:.1} %", 100.0 * off(weekly.0, monthly.0));
    assert!(off(weekly.1, monthly.1) < 0.05, "grass biomass moves {:.1} %", 100.0 * off(weekly.1, monthly.1));
}
