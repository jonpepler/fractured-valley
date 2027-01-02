//! The harness itself: scenarios round-trip through text, generation is a
//! pure function of the seed, a plain run passes and hashes the same on
//! one thread and on all.
use fv_soak::*;

#[test]
fn text_round_trips() {
    for seed in 0..200 {
        let sc = generate(seed, Profile::SOAK);
        assert_eq!(Scenario::parse(&sc.to_text()).unwrap(), sc, "seed {seed}");
    }
}

/// A `need` line: each counter round-trips through text, a bad one is
/// refused, and a quiet box that never shows what it needs fails as
/// `scene_gone` (no known-failure row matches it, so it is reported as new).
#[test]
fn a_scene_that_no_longer_shows_its_need_fails_as_gone() {
    for (name, c) in COUNTERS {
        let text = format!("scene ground 8 8 8 1\nneed {name} > 0\nstep 1\n");
        let sc = Scenario::parse(&text).unwrap();
        assert_eq!(sc.actions[0], Action::Need(c));
        assert_eq!(Scenario::parse(&sc.to_text()).unwrap(), sc);
    }
    assert!(Scenario::parse("scene ground 8 8 8 1\nneed burning\nstep 1\n").is_err());
    assert!(Scenario::parse("scene ground 8 8 8 1\nneed rain > 0\nstep 1\n").is_err());
    let f = run(&Scenario::parse("scene ground 8 8 8 1\nneed burning > 0\nstep 3\n").unwrap(), &Opts::default()).unwrap_err();
    assert_eq!((f.kind.as_str(), f.detail.as_str()), ("scene_gone", "burning stayed 0: this scene no longer shows its problem"));
    // Met once is enough, however it ends.
    run(&Scenario::parse("scene ground 8 8 8 1\nput lo3 lo3 3 1x1x1 solid:1 15\nneed bodies.pieces > 0\nstep 3\n").unwrap(), &Opts::default()).unwrap();
}

#[test]
fn generation_is_deterministic() {
    assert_eq!(generate(7, Profile::SHORT), generate(7, Profile::SHORT));
    assert_ne!(generate(7, Profile::SHORT), generate(8, Profile::SHORT));
}

#[test]
fn a_quiet_box_passes_on_one_thread_and_all() {
    let sc = Scenario::parse("scene ground 16 16 16 3\nstep 5\nwind 800 -300\nstep 5\n").unwrap();
    run_both(&sc, &Opts::default()).unwrap();
}

#[test]
fn bad_float_words_are_found() {
    assert!(bad_float_text("{\"a\":NaN}").is_some());
    assert!(bad_float_text("[1.0, -inf]").is_some());
    assert!(bad_float_text("information, infill, NaNo").is_none());
}

#[test]
fn every_known_failure_names_a_repro_test() {
    // (Or a test elsewhere that reads this list itself and goes red the day
    // it passes while listed: fv-core's limits.rs, bug 111, and
    // window_light.rs, bug 95, and gen_world.rs, row 155; fv-sandbox's
    // night_fire.rs, bug 139.)
    let tests = [include_str!("repros.rs"), include_str!("../../fv-core/tests/limits.rs"), include_str!("../../fv-core/tests/window_light.rs"), include_str!("../../fv-core/tests/gen_world.rs"), include_str!("../../fv-sandbox/tests/night_fire.rs")].concat();
    let list = known();
    let lines = include_str!("../known-failures.tsv").lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).count();
    assert_eq!(list.len(), lines, "a line of known-failures.tsv is short of its seven columns");
    for k in &list {
        assert!(tests.contains(&format!("fn {}()", k.test)), "known-failures.tsv names {} but tests/repros.rs (or fv-core/tests/limits.rs, window_light.rs, gen_world.rs or fv-sandbox/tests/night_fire.rs) has no such test", k.test);
        assert!(!k.contains.is_empty() && k.contains.iter().all(|c| !c.is_empty()), "{}: empty match", k.test);
        assert!(!k.owner.trim().is_empty(), "{}: no owner", k.test);
        assert!(k.bug.parse::<u32>().is_ok(), "{}: no bug number", k.test);
        assert!(k.filed.len() == 10 && k.filed.split('-').count() == 3 && k.filed.split('-').all(|n| n.parse::<u32>().is_ok()), "{}: filed on {:?}, not a date", k.test, k.filed);
    }
}

#[test]
fn known_failure_patterns_need_all_pieces_and_honour_not() {
    let k = Known { test: "t".into(), kind: "temp_range".into(), contains: vec!["surface ".into(), "!surface -".into(), "lit: true".into()], owner: "o".into(), repro: "r".into(), bug: "1".into(), filed: "2026-12-23".into() };
    let list = vec![k];
    let f = |kind: &str, detail: &str| Failure { action: 0, tick: 0, kind: kind.into(), detail: detail.into() };
    assert!(known_match(&f("temp_range", "surface 3289.0 °C, lit: true"), &list).is_some());
    assert!(known_match(&f("temp_range", "surface -50.0 °C, lit: true"), &list).is_none());
    assert!(known_match(&f("temp_range", "surface 3289.0 °C, lit: false"), &list).is_none());
    assert!(known_match(&f("energy_gap", "surface 3289.0 °C, lit: true"), &list).is_none());
}

/// Every line of `known-gaps/*.tsv`, one file per owner, with its file's name.
fn known_gaps() -> Vec<(String, Vec<String>)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("known-gaps");
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "tsv")).collect();
    files.sort();
    files.iter().flat_map(|p| {
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        std::fs::read_to_string(p).unwrap().lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .map(|l| (name.clone(), l.split('\t').map(String::from).collect())).collect::<Vec<_>>()
    }).collect()
}

/// Each known gap names a test that exists and is still expected to fail (or
/// ignored); once it isn't, its line must go. Each owner's file holds its
/// lines only, sorted, and no gap is in two.
#[test]
fn every_known_gap_names_a_test_expected_to_fail() {
    let gaps = known_gaps();
    assert!(!std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("known-gaps.tsv").exists(), "known-gaps.tsv is now one file per owner: known-gaps/README.md");
    for (file, c) in &gaps {
        assert_eq!(c.len(), 4, "known-gaps/{file}: {c:?}");
        let src = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(&c[1])).unwrap();
        let at = src.find(&format!("fn {}()", c[0])).unwrap_or_else(|| panic!("no test {} in {}", c[0], c[1]));
        let attrs = src[..at].rsplit("\n\n").next().unwrap();
        // (One that takes the whole process down can't be marked: it is on the
        // coverage check's list of files no CI job runs instead.)
        let no_job = c[1].strip_prefix("../").is_some_and(|f| include_str!("../../../../ci/coverage/gaps.tsv").lines().any(|l| l.starts_with(&format!("spikes/{f}\t"))));
        assert!(no_job || attrs.contains("#[ignore") || attrs.contains("#[should_panic(expected"), "{} is no longer expected to fail: remove its line from known-gaps/{file}", c[0]);
        assert_eq!(gaps.iter().filter(|(_, o)| o[0] == c[0] && o[1] == c[1]).count(), 1, "{} is listed twice", c[0]);
    }
    for w in gaps.windows(2).filter(|w| w[0].0 == w[1].0) {
        assert_eq!(w[0].1[2], w[1].1[2], "known-gaps/{} holds two owners' lines", w[0].0);
        assert!(w[0].1[0] < w[1].1[0], "known-gaps/{}: keep it sorted by test name ({} goes before {})", w[0].0, w[1].1[0], w[0].1[0]);
    }
}

/// A mirrored fire burns the same both ways (and burns at all).
#[test]
fn a_mirrored_fire_burns_the_same() {
    for seed in [0, 1] { meta::check_mirror_fire(seed).unwrap(); }
}

/// The soak plays a player building on a windy afternoon: some of its seeds,
/// never the short profile's, each with things placed, no fire, and a wind.
#[test]
fn some_soak_seeds_build_then_change_the_wind() {
    let build = |s: &Scenario| matches!(s.scene, Scene::Valley { .. })
        && s.actions.iter().filter(|a| matches!(a, Action::Put { .. })).count() >= 3
        && matches!(s.actions[0], Action::Put { .. })
        && s.actions.iter().all(|a| matches!(a, Action::Put { .. } | Action::Step(_) | Action::Wind(..)))
        && matches!(s.actions[s.actions.len() - 2], Action::Wind(..));
    let n = (0..1000).filter(|&k| build(&generate(k, Profile::SOAK))).count();
    assert!((50..=110).contains(&n), "{n} of 1000 seeds build");
    assert_eq!((0..200).filter(|&k| build(&generate(k, Profile::SHORT))).count(), 0);
}

/// More load never makes a structure safer: 3,000 random ones. Only the
/// filed bug's own form (bug 26: a rotten wood piece that sags over 1 cm
/// isn't checked) is let by, through the known list.
#[test]
fn more_load_never_makes_a_structure_safer() {
    use fv_soak::loads::*;
    let known = fv_soak::known();
    let mut broke = 0;
    for seed in 0..3_000 {
        match check(&Frame::random(seed)) {
            Ok(Outcome::BreaksFrom(_)) => broke += 1,
            Ok(_) => {}
            Err(e) => {
                let f = fv_soak::Failure { action: usize::MAX, tick: 0, kind: "meta_load".into(), detail: e };
                assert!(fv_soak::known_match(&f, &known).is_some(), "seed {seed}: {}", f.detail);
            }
        }
    }
    assert!(broke > 1_000, "the weights break something: {broke}");
}

/// The steam limit against the steam tables, kg/m³ (IAPWS), and where it ends.
#[test]
fn saturated_steam_matches_the_steam_tables() {
    for (c, want) in [(100.0, 0.5982), (150.0, 2.548), (200.0, 7.861), (250.0, 19.97), (300.0, 46.17), (350.0, 113.6)] {
        let got = bounds::saturated_steam_ug_per_ml(c) / 1_000.0;
        assert!((got / want - 1.0).abs() < 0.002, "{c} °C: {got} against {want}");
    }
    assert_eq!((bounds::saturated_steam_ug_per_ml(375.0), bounds::saturated_steam_ug_per_ml(-1.0)), (0.0, 0.0));
}

/// Gas squeezed past the limit is still found: steam past saturation in
/// stone, wet or dry, and air at any temperature.
#[test]
fn the_gas_limit_only_gives_way_to_steam_in_pores() {
    use fv_core::{cell::Cell, substance::*, units::*};
    // Water in a 10 cm cell, less in a smaller one; gas in µg a millilitre of pores.
    let play = |t: i64, water: i64, gas: Gas, density: i64| {
        let mut s = start(Scene::Ground { nx: 8, ny: 8, nz: 8, seed: 1 }).unwrap();
        let subs = s.sim().world.subs.clone();
        let mut c = Cell::solid_of(STONE, 1_000, 0, celsius(t), &subs);
        c.water = Mass(water * CELL_VOLUME_ML / 1_000);
        c.gas = Default::default();
        c.gas[gas as usize] = Mass(density * c.gas_volume_ml(&subs));
        c.set_temperature(celsius(t), &subs);
        s.sim_mut().world.set(4, 4, 1, c);
        s.sim_mut().books = fv_core::ledger::Books::open(&s.sim().world);
        check(&s, &Opts::default()).map(|f| f.0)
    };
    let dense = Some("gas_density".to_string());
    assert_eq!(play(300, 5_000_000, Gas::Vapour, 46_000), None, "saturated steam over water, 46 g/L");
    assert_eq!(play(300, 5_000_000, Gas::Vapour, 50_000), dense, "past saturation");
    assert_eq!(play(300, 0, Gas::Vapour, 46_000), None, "the same, its last water just gone");
    assert_eq!(play(300, 0, Gas::Vapour, 50_000), dense, "past saturation, dry");
    assert_eq!(play(900, 0, Gas::Vapour, 530_000), dense, "past the critical point (bug 10)");
    assert_eq!(play(300, 5_000_000, Gas::Nitrogen, 46_000), dense, "air, not steam");
    assert_eq!(play(200, 5_000_000, Gas::Vapour, 46_000), dense, "too dense for 200 °C");
}

/// Steam in dry pores never passes the densest steam it or a cell touching it
/// held the tick before (lead, 24 Dec). It may rise below that: at host p4's
/// seed 7100599 a stone cell that had boiled dry was fed by wet stone holding
/// three times as much, which the first rule ("never rises") wrongly failed.
#[test]
fn steam_in_dry_pores_comes_only_from_its_neighbours() {
    use fv_core::{cell::Cell, substance::*, units::*};
    let mut s = start(Scene::Ground { nx: 8, ny: 8, nz: 8, seed: 1 }).unwrap();
    let subs = s.sim().world.subs.clone();
    // Steam in µg in the cell looked at (10 ml of pores) and in the one beside it.
    let mut set = |s: &mut fv_wasm::sandbox::Sandbox, steam: i64, water: i64, beside: i64| {
        for (x, steam, water) in [(4, steam, water), (5, beside, 9)] {
            let mut c = Cell::solid_of(STONE, 1_000, 0, celsius(300), &subs);
            c.water = Mass(water);
            c.gas = Default::default();
            c.gas[Gas::Vapour as usize] = Mass(steam);
            s.sim_mut().world.set(x, 4, 1, c);
        }
    };
    let mut seen = Steam::default();
    let mut next = |s: &mut fv_wasm::sandbox::Sandbox, steam, water, beside| { set(s, steam, water, beside); seen.check(s, false).map(|f| f.0) };
    let rises = Some("steam_rises".to_string());
    assert_eq!(next(&mut s, 200_000, 9, 0), None);
    assert_eq!(next(&mut s, 300_000, 9, 0), None, "water boiling");
    assert_eq!(next(&mut s, 310_000, 0, 0), None, "the last of it boiled this tick");
    assert_eq!(next(&mut s, 310_000, 0, 0), None, "level");
    assert_eq!(next(&mut s, 250_000, 0, 0), None, "venting");
    assert_eq!(next(&mut s, 250_001, 0, 0), rises, "from nowhere");
    assert_eq!(next(&mut s, 200_000, 0, 300_000), None, "venting again, beside denser steam");
    assert_eq!(next(&mut s, 290_000, 0, 300_000), None, "fed by its neighbour");
    assert_eq!(next(&mut s, 300_001, 0, 290_000), rises, "past every neighbour");
    assert_eq!(next(&mut s, 250_000, 0, 290_000), None);
    assert_eq!(next(&mut s, 280_000, 0, 250_000), None, "its neighbour held more the tick before");
    assert_eq!(next(&mut s, 281_000, 0, 400_000), rises, "what the neighbour gained this tick doesn't count");
    assert_eq!(seen.check(&s, true), None, "nothing is compared after an edit");
}

/// Frost doesn't stop a run, isn't lost, and hides nothing: a fault in another
/// cell, a cell that has lost its air, or a burning one is reported first.
#[test]
fn frost_is_reported_last_and_hides_nothing() {
    use fv_core::{cell::Cell, substance::*, units::*};
    let look = |air: i64, lit: bool, steam: i64| {
        let mut s = start(Scene::Ground { nx: 8, ny: 8, nz: 8, seed: 1 }).unwrap();
        let subs = s.sim().world.subs.clone();
        let mut c = Cell::solid_of(GRASS, 1_000, 300, celsius(-3), &subs);
        for g in &mut c.gas { g.0 = g.0 * air / 100 }
        c.set_temperature(celsius(-3), &subs);
        c.lit = lit;
        s.sim_mut().world.set(2, 2, 1, c);
        // Later in the walk than the frost.
        let mut c = Cell::solid_of(STONE, 1_000, 0, celsius(15), &subs);
        c.gas[Gas::Vapour as usize].0 += steam;
        c.set_temperature(celsius(15), &subs);
        s.sim_mut().world.set(5, 5, 1, c);
        s.sim_mut().books = fv_core::ledger::Books::open(&s.sim().world);
        let mut frost = None;
        let found = check_past_frost(&s, &Opts::default(), &mut frost).map(|f| f.0);
        (found, frost.is_some(), check(&s, &Opts::default()).map(|f| f.0))
    };
    let (ice, dense) = (Some("water_unfrozen".to_string()), Some("gas_density".to_string()));
    assert_eq!(look(100, false, 0), (None, true, ice.clone()), "only cold");
    assert_eq!(look(20, false, 0), (ice.clone(), false, ice.clone()), "it has lost its air");
    assert_eq!(look(100, true, 0), (ice.clone(), false, ice.clone()), "it's burning");
    assert_eq!(look(100, false, 900_000), (dense.clone(), true, dense), "another fault behind it");
    // Moist soil put down at −20 °C, which held liquid water to a run's end
    // before the engine had ice, freezes: nothing is left to report. (No
    // whole run is known to end in frost now, so that a run carries on
    // past it and then reports it is only tested by `check_past_frost` above.)
    let sc = Scenario::parse("fv-soak 1\nscene ground 8 8 8 1\nput lo3 lo3 1 1x1x1 solid:3 -20\nstep 1\nstep 5\n").unwrap();
    let (o, frost) = run_past_frost(&sc, &Opts::default()).unwrap();
    assert_eq!((o.ticks, frost.map(|f| f.kind)), (6, None));
    assert_eq!(run(&sc, &Opts::default()).err().map(|f| f.kind), None);
}

/// A panic's report names the project's functions it came through.
#[test]
fn a_panic_says_where_it_came_from() {
    let trace = "   0: __rustc::rust_begin_unwind\n   1: core::panicking::panic_fmt\n   3: <fv_core::world::World>::wrote\n             at ./src/world.rs:814:20\n   4: fv_plants::flora::Flora::mark_living::h0123456789abcdef\n   5: <fv_wasm::sandbox::Sandbox>::grow_days\n   6: fv_soak::run_past_frost\n   7: fv_soak::main\n";
    assert_eq!(panicked_in(trace).as_deref(), Some("World::wrote < Flora::mark_living < Sandbox::grow_days"));
    assert_eq!(panicked_in("   0: core::panicking::panic_fmt\n"), None);
}

/// A piece asleep deep in the ground or another piece, or one with no room to
/// burn, is found; at the engine's bound of 10 mm it isn't.
#[test]
fn a_deep_sleeper_is_found() {
    let quiet = || start(Scene::Ground { nx: 8, ny: 8, nz: 8, seed: 1 }).unwrap();
    let kind = |s: &fv_wasm::sandbox::Sandbox| check(s, &Opts::default()).map(|f| f.0);
    let mut s = quiet();
    s.sim_mut().bodies.max_sleep_depth_um = 10_000;
    s.sim_mut().bodies.max_sleep_pair_um = 10_000;
    assert_eq!(kind(&s), None, "at the bound");
    s.sim_mut().bodies.max_sleep_depth_um = 10_001;
    assert_eq!(kind(&s).as_deref(), Some("deep_sleep"), "into the ground");
    let mut s = quiet();
    s.sim_mut().bodies.max_sleep_pair_um = 10_001;
    assert_eq!(kind(&s).as_deref(), Some("deep_sleep"), "into another piece");
    let mut s = quiet();
    s.sim_mut().bodies.heat_snap_failed = 1;
    assert_eq!(kind(&s).as_deref(), Some("deep_sleep"), "no room to burn");
}

/// Motion may come only from a fall (bug 89), whichever piece has it, also
/// once one is gone; raising a piece may take from it.
#[test]
fn motion_that_heat_paid_for_is_found() {
    // Each tick: the pieces (number, work, motion), what raising took, the books' work; all in J.
    type Tick = (&'static [(u64, f64, f64)], f64, f64);
    let play = |ticks: &[Tick]| {
        let (mut p, uj) = (Paid::default(), |j: f64| (j * 1e6).round() as i64);
        ticks.iter().find_map(|(b, raised, booked)| p.judge(b.iter().map(|&(id, w, k)| (id, uj(w), uj(k))), uj(*raised), uj(*booked), false)).map(|f| f.0)
    };
    // Falls (all its work is motion), lands (all heat), lies there.
    assert_eq!(play(&[(&[(1, 0.0, 0.0)], 0.0, 0.0), (&[(1, 10.0, 10.0)], 0.0, 10.0), (&[(1, 12.0, 0.0)], 0.0, 12.0), (&[(1, 12.0, 0.0)], 0.0, 12.0)]), None);
    // Moves again with nothing given.
    let bad = Some("motion_unpaid".to_string());
    assert_eq!(play(&[(&[(1, 12.0, 0.0)], 0.0, 12.0), (&[(1, 12.0, 1.0)], 0.0, 12.0)]), bad);
    // As much, but it fell further for it.
    assert_eq!(play(&[(&[(1, 12.0, 0.0)], 0.0, 12.0), (&[(1, 13.0, 1.0)], 0.0, 13.0)]), None);
    // Another one moves, the first having gone into the ground.
    assert_eq!(play(&[(&[(1, 12.0, 0.0), (2, 1.0, 0.0)], 0.0, 13.0), (&[(2, 1.0, 1.0)], 0.0, 13.0)]), bad);
    // Raised by 1 J: its work goes down by that, and `raised` says so.
    assert_eq!(play(&[(&[(1, 12.0, 0.0)], 0.0, 12.0), (&[(1, 11.0, 0.0)], 1.0, 11.0)]), None);
    // A part of it is split off and lands within the tick, never seen, with its share of the work.
    assert_eq!(play(&[(&[(1, 12.0, 0.0)], 0.0, 12.0), (&[(1, 11.0, 0.0)], 0.0, 12.0)]), None);
    // And one that gains motion for nothing in that same tick.
    assert_eq!(play(&[(&[(1, 12.0, 0.0)], 0.0, 12.0), (&[(1, 11.0, 1.0)], 0.0, 12.0)]), bad);
    // It pushes litter up out of its way, which only the books have.
    assert_eq!(play(&[(&[(1, 12.0, 0.0)], 0.0, 12.0), (&[(1, 12.0, 0.0)], 0.0, 11.0)]), None);
    // Both in one scene, with nothing moving; and a fall after them.
    let gaps: [Tick; 2] = [(&[(1, 12.0, 0.0)], 0.0, 12.0), (&[(1, 11.0, 0.0)], 0.0, 11.0)];
    assert_eq!(play(&gaps), None);
    assert_eq!(play(&[gaps[0], gaps[1], (&[(1, 11.0, 0.0), (2, 1.0, 1.0)], 0.0, 12.0)]), None);
    // After them, motion for nothing is still found.
    assert_eq!(play(&[gaps[0], gaps[1], (&[(1, 11.0, 1.0)], 0.0, 11.0)]), bad);
    // Rounding: a thousandth of what the fall gave, and 1 mJ.
    assert_eq!(play(&[(&[(1, 12.0, 0.0)], 0.0, 12.0), (&[(1, 12.0, 0.013)], 0.0, 12.0)]), None);
    assert_eq!(play(&[(&[(1, 12.0, 0.0)], 0.0, 12.0), (&[(1, 12.0, 0.013001)], 0.0, 12.0)]), bad);
}

/// A landing piece may be over 10 mm into a sleeper while that shrinks every
/// tick and is soon over (lead, 24 Dec); one that stalls, grows or stays fails.
#[test]
fn a_landing_may_press_in_only_briefly() {
    let play = |depths: &[u64], what: &str| {
        let mut l = Landing::default();
        depths.iter().enumerate().find_map(|(t, &mm)| l.judge(t as u64, mm * 1_000, what.into()).map(|f| (t, f.0)))
    };
    let leaf = "piece 11 into piece 12 moving";
    assert_eq!(play(&[0, 13, 6, 3], leaf), None, "host p9's landing");
    // As the engine worker worked it out from the solver: 1 tick, 3 and 5.
    assert_eq!([12_600, 20_000, 50_000].map(Landing::ticks), [1, 3, 5]);
    assert_eq!(play(&[50, 40, 30, 22, 14, 9], leaf), None, "a deeper one, under 10 mm on the fifth tick");
    assert_eq!(play(&[13, 13], leaf), Some((1, "deep_sleep".into())), "stalled");
    assert_eq!(play(&[13, 14], leaf), Some((1, "deep_sleep".into())), "growing");
    assert_eq!(play(&[50, 40, 30, 22, 14, 11], leaf), Some((5, "deep_sleep".into())), "too long");
    assert_eq!(play(&[13, 13], "piece 11 into the ground"), None, "not a landing: `check` fails it at once");
}


/// The shrinker keeps to one form of a kind that covers several faults, and
/// lets the numbers and the pieces change.
#[test]
fn shrinking_keeps_to_one_form_of_deep_sleep() {
    let of = |kind: &str, detail: &str| form(&Failure { action: 0, tick: 0, kind: kind.into(), detail: detail.into() });
    let fell = of("deep_sleep", "a piece fell asleep 50.5 mm into another");
    assert_eq!(fell, of("deep_sleep", "a piece fell asleep 12.0 mm into another"));
    assert_ne!(fell, of("deep_sleep", "a piece fell asleep 50.5 mm into the ground"));
    let asleep = |mm: &str, piece: u32| of("deep_sleep", &format!("a sleeping piece is {mm} mm into something, 0 failed to square up on heat: piece {piece} into piece 3 asleep"));
    assert_ne!(fell, asleep("10.8", 1));
    assert_eq!(asleep("10.8", 1), asleep("40.0", 2));
    assert_eq!(of("temp_range", "gas 4000.0 °C at [1, 2, 3]"), of("temp_range", "surface -120.0 °C at [4, 5, 6]"), "other kinds as before");
}

/// What bodies leave on lines of their own moves only when one bled, emptied
/// its bladder or died (WO24; lead's ask, 24 Dec).
#[test]
fn bodies_lines_move_only_with_their_counts() {
    let q = fv_body::units::Q_PER_UJ;
    let mut b = fv_body::Bodies { pours: 1, soaked_q: 100 * q, ..Default::default() };
    let mut seen = Spills::default();
    let mut next = |b: &fv_body::Bodies| { let before = seen; let r = seen.check(Some(b)).map(|f| f.1.split(':').next().unwrap().to_string()); if r.is_some() { seen = before } r };
    assert_eq!(next(&b), None, "a pour");
    assert_eq!(next(&b), None, "nothing");
    b.soaked_q += 1;
    assert_eq!(next(&b).as_deref(), Some("heat went into the soil's line with nobody bleeding"));
    b.pours = 3;
    b.soaked_q = 98 * q;
    assert_eq!(next(&b), None, "rounding, 1 µJ a pour");
    b.pours = 4;
    b.soaked_q -= q + 1;
    assert_eq!(next(&b).as_deref(), Some("the soil's line gave heat back"));
    b.soaked_q = 98 * q;
    b.died = fv_body::Died { deaths: 1, fat_q: 5, unplaced_q: -3, unplaced_mass: 2 };
    assert_eq!(next(&b), None, "a death");
    for f in [(|d: &mut fv_body::Died| d.fat_q += 1) as fn(&mut fv_body::Died), |d| d.unplaced_q -= 1, |d| d.unplaced_mass += 1] {
        let mut c = b.clone();
        f(&mut c.died);
        assert_eq!(next(&c).as_deref(), Some("the deaths' lines moved with nobody dying"));
    }
    b.pours = 3;
    assert_eq!(next(&b).as_deref(), Some("a count went down"));
}

/// A living body off its own books is found.
#[test]
fn a_body_off_its_books_is_found() {
    let mut s = start(Scene::Ground { nx: 16, ny: 16, nz: 24, seed: 1 }).unwrap();
    s.place_body(8, 8, s.ground(8, 8) + 1, "person");
    s.step(5);
    let mut b = s.bodies().unwrap().clone();
    assert_eq!(Spills::default().check(Some(&b)), None);
    b.list[0].given += 1;
    assert_eq!(Spills::default().check(Some(&b)).map(|f| f.0).as_deref(), Some("body_gap"));
}

/// A world with a person and a plant plays on the same from its save; one with
/// a change the save doesn't have is found.
#[test]
fn a_saved_world_plays_on_the_same() {
    let world = || {
        let mut s = start(Scene::Ground { nx: 16, ny: 16, nz: 24, seed: 1 }).unwrap();
        s.plant(12, 12, 0, "oak");
        s.place_body(4, 4, s.ground(4, 4) + 1, "person");
        s.step(20);
        s
    };
    assert_eq!(check_reload(&mut world()), Ok(true));
    let mut other = world();
    other.heat(8, 8, other.ground(8, 8), 1);
    let f = stays_the_same(&mut world(), &mut other).expect("one joule more is a difference");
    assert!(f.0 == "reload" && f.1.contains("world "), "{f:?}");
}

/// Some of the soak's seeds drop people, never the short profile's (their
/// scenarios are as they were), and among them are falls that draw blood.
#[test]
fn some_soak_seeds_drop_people_and_draw_blood() {
    let falls = |s: &Scenario| matches!(s.scene, Scene::Ground { nz: 96, .. });
    let seeds: Vec<u64> = (0..1000).filter(|&k| falls(&generate(k, Profile::SOAK))).collect();
    assert!((25..=75).contains(&seeds.len()), "{} of 1000 seeds", seeds.len());
    assert_eq!((0..200).filter(|&k| falls(&generate(k, Profile::SHORT))).count(), 0);
    let mut pours = 0;
    for &k in &seeds[..2] {
        let (o, _) = run_past_frost(&generate(k, Profile::SOAK), &Opts { floats: false, ..Opts::default() }).unwrap_or_else(|f| panic!("seed {k}: {f:?}"));
        eprintln!("seed {k}: {:?}, reloaded {}", o.spills, o.reloaded);
        pours += o.spills.pours;
    }
    assert!(pours > 0, "nobody bled");
}


/// Every run names its three dearest ticks, dearest first, and what each was
/// doing (they are how a stutter is found before it is a freeze).
#[test]
#[cfg(target_os = "linux")]
fn a_run_names_its_slowest_ticks() {
    let sc = fv_soak::Scenario::parse("scene ground 16 16 12 1\nstep 3\nwind 500 0\nheat lo4 lo4 0 500 2\nstep 5\n").unwrap();
    let o = fv_soak::run(&sc, &fv_soak::Opts::default()).unwrap();
    assert_eq!(o.slowest.len(), 3, "{:?}", o.slowest);
    assert!(o.slowest.is_sorted_by(|a, b| a.ms >= b.ms), "{:?}", o.slowest);
    let lines: Vec<String> = sc.to_text().lines().skip(2).map(String::from).collect();
    for t in &o.slowest { assert!(lines.iter().any(|l| t.doing.contains(&format!("({l}): "))) && t.doing.contains(" ms by the clock ("), "{t:?}"); }
}

/// Damp leaves dried by the wind, still warming up again, are no fault, nor is
/// one a burst of radiation cooled (25,344,456 and 24,410,982), nor now the
/// scrap that burnt itself to -145 °C (53, bug 65: since the lit rule's
/// version 4 a scrap turns to gas a share of the fuel it caught with, not of
/// a full tuft's).
#[test]
fn a_dried_leaf_may_take_its_time_to_warm() {
    use fv_soak::meta::{check_scrap, Scrap};
    for seed in [25_006_537, 25_006_617, 25_344_456, 24_410_982, 53] { check_scrap(&Scrap::random(seed)).unwrap() }
}

/// Two open cells of one 2x2x2 block that touch only along an edge split it;
/// with a third between them, or in two blocks, they don't.
#[test]
fn a_block_of_air_is_split_only_when_its_parts_do_not_touch() {
    let w = |stones: &[[usize; 3]]| { let mut w = fv_core::world::World::new(8, 8, 8, 1, fv_core::units::celsius(15)); let s = fv_core::cell::Cell::solid_of(fv_core::substance::STONE, 1000, 0, fv_core::units::celsius(15), &w.subs.clone()); for p in stones { w.set(p[0], p[1], p[2], s) } w };
    let all = |keep: &[[usize; 3]]| -> Vec<[usize; 3]> { (0..8).map(|d| [2 + (d & 1), 2 + (d >> 1 & 1), 2 + (d >> 2)]).filter(|p| !keep.contains(p)).collect() };
    assert!(!in_split_block(&w(&[]), [2, 2, 2]), "open air");
    assert!(in_split_block(&w(&all(&[[2, 2, 3], [2, 3, 2]])), [2, 2, 3]), "along an edge");
    assert!(!in_split_block(&w(&all(&[[2, 2, 3], [2, 3, 2], [2, 2, 2]])), [2, 2, 3]), "joined");
    assert!(!in_split_block(&w(&all(&[[2, 2, 3]])), [2, 2, 3]), "one cell");
    assert!(!in_split_block(&w(&all(&[])), [2, 2, 3]), "all stone");
}
