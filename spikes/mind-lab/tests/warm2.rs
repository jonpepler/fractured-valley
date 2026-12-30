//! Lead notes wio5, ryx8, 6s7s (`warm2`): a hearth warms as a fire does. fv-core's burner sends
//! 0.274 of a flame's heat as radiation; over a sphere that is 115 W/m² at 1 m from the hearth's
//! 5.3 kW, 29 at 2 m and under 2 at 8 m, where before the body got 167 W at 1 m and 105 W at 8 m.
//! No rule walks sleepers to the hut.
use fv_mind_lab::wild::save::{load, save};
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM_28DEC as GAME_ARM};
// (These are tests of a part, made on the 28 Dec game arm, before the part was in it.)
use fv_mind_lab::wild::world::What;

fn mode(parts: &str) -> String { expand_mode(&format!("{GAME_ARM}{parts}")) }

#[test]
fn off_by_default_and_on_only_with_the_part() {
    let off = Sim::build(&Spec::new(&mode(""), 1, 1));
    let on = Sim::build(&Spec::new(&mode("+warm2"), 1, 1));
    assert!(!off.w.sw.warm2 && !off.setup.bridge.no_hut);
    assert!(on.w.sw.warm2 && on.setup.bridge.no_hut);
    assert_ne!(off.state_hash(), on.state_hash());
    // (A guess's part changes its value, and the hash, only with `warm2`.)
    let hut = Sim::build(&Spec::new(&mode("+warm2+warmhut80"), 1, 1));
    assert_eq!(hut.w.sw.warm_hut, 80);
    assert_ne!(hut.state_hash(), on.state_hash());
}

#[test]
fn a_hearth_radiates_its_share_of_its_heat_over_the_square_of_the_distance() {
    let mut s = Sim::build(&Spec::new(&mode("+warm2"), 1, 2));
    s.run_days(1, 1);
    // A lit hearth with no other lit hearth within 40 m.
    let lit: Vec<(i32, i32)> = s.w.places.iter().filter(|q| matches!(q.what, What::Hearth(_)) && q.lit && q.amount > 0).map(|q| (q.x, q.y)).collect();
    let &(x, y) = lit.iter().find(|&&(x, y)| lit.iter().filter(|&&(a, b)| (a - x).abs() < 40 && (b - y).abs() < 40).count() == 1).expect("a lit hearth on its own");
    let at = |d: i32| s.w.hearth_flux(x + d, y);
    assert!((113..=117).contains(&at(1)), "1 m: {}", at(1));
    assert!((27..=31).contains(&at(2)), "2 m: {}", at(2));
    assert!((1..=3).contains(&at(8)), "8 m: {}", at(8));
    assert_eq!(at(20), 0);
    // (Positions are whole metres: on the hearth it is taken as 0.5 m, four times 1 m's.)
    assert!((at(0) - 4 * at(1)).abs() <= 4, "0 m: {}", at(0));
}

#[test]
fn a_warm2_run_is_saved_and_a_loaded_run_goes_on_the_same() {
    let mut a = Sim::build(&Spec::new(&mode("+warm2+warmhud300"), 1, 3));
    a.run_days(2, 1);
    let f = save(&mut a, &[]);
    let mut b = load(&f).expect("loads").sim;
    assert!(b.w.sw.warm2 && b.w.sw.warm_huddle == 300);
    assert_eq!(a.state_hash(), b.state_hash());
    a.run_days(1, 1); b.run_days(1, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "a day after loading");
}

/// At 23:00 on nights 2-7 (seed 1, with relief, as the warmth trial's arm), of adults asleep within
/// 10 m of a lit hearth, most lie within 2.5 m: a cold sleeper edges in on a slant too (lead note
/// u015; a step rounded to nothing off the axes left 4 in 10 of them at 5-10 m, cold).
#[test]
fn cold_sleepers_edge_in_to_the_fire_on_a_slant() {
    let mut s = Sim::build(&Spec::new(&mode("+warm2+rhwants+reliefcl+hearthname"), 1, 8));
    s.run_days(2, 1);
    let o: Vec<usize> = (0..s.folk.len()).collect();
    let (mut near, mut all) = (0, 0);
    for _ in 0..6 {
        while s.w.t % fv_mind_lab::wild::world::DAY_S != 23 * 3600 { s.step(1, &o); }
        for i in 0..s.folk.len().min(s.w.bodies.len()) {
            let b = &s.w.bodies[i];
            if !b.alive || b.wanderer || !b.asleep || s.w.age(i) < 16 * 365 { continue; }
            let d = s.w.places.iter().filter(|q| matches!(q.what, What::Hearth(_)) && q.lit).map(|q| ((q.x - b.x) as f64).hypot((q.y - b.y) as f64)).fold(f64::MAX, f64::min);
            if d <= 10.0 { all += 1; if d <= 2.5 { near += 1; } }
        }
        s.step(1, &o);
    }
    assert!(all >= 10, "sleepers by a fire {all}");
    assert!(near * 3 >= all * 2, "{near} of {all} within 2.5 m");
}
