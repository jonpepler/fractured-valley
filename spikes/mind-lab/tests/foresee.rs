//! Lead note snpo (`foresee`): evening, as the eyes see it, brings to mind the night a person has
//! learnt to expect at the place they're at: how lonely they were as they lay down there, and how
//! cold the night got. Nights at home teach less dread than nights out (lonely 110 against 217 on
//! seed 1, cold 189 against 204). The body isn't made colder or lonelier by it.
use fv_mind_lab::wild::bridge::{MentalExt22, Villager};
use fv_mind_lab::wild::save::{load, save};
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM_28DEC as GAME_ARM};
// (These are tests of a part, made on the 28 Dec game arm, before the part was in it.)

fn mode(parts: &str) -> String { expand_mode(&format!("{GAME_ARM}{parts}")) }
const ON: &str = "+rhwants+reliefcl+hearthname+foresee";
fn home(v: &Villager) -> u32 { v.p.lex_place(fv_mind_lab::people::world::CAMP).unwrap_or(u32::MAX) }

#[test]
fn off_by_default_and_on_only_with_the_part() {
    let off = Sim::build(&Spec::new(&mode("+rhwants+reliefcl+hearthname"), 1, 1));
    let on = Sim::build(&Spec::new(&mode(ON), 1, 1));
    assert!(!off.setup.bridge.foresee && on.setup.bridge.foresee);
    assert!(off.folk.iter().all(|v| v.ext22 == MentalExt22::default()));
    assert_ne!(off.state_hash(), on.state_hash());
}

#[test]
fn nights_are_learnt_by_place_and_home_is_dreaded_less_than_nights_out() {
    let mut s = Sim::build(&Spec::new(&mode(ON), 1, 4));
    s.run_days(24, 1);
    let adults: Vec<usize> = (0..s.folk.len()).filter(|&i| s.w.bodies[i].alive && !s.w.bodies[i].wanderer && s.w.age(i) >= 16 * 365).collect();
    let learnt = adults.iter().filter(|&&i| s.folk[i].ext22.learnt > 0).count();
    assert!(learnt * 10 >= adults.len() * 9, "nights learnt by {learnt} of {} adults", adults.len());
    assert!(adults.iter().any(|&i| s.folk[i].ext22.cued > 0), "evening brought a night to mind");
    // What a night is expected to bring, at home and at the places slept out at.
    let (mut h, mut hn, mut o, mut on) = (0i64, 0i64, 0i64, 0i64);
    for &i in &adults {
        let v = &s.folk[i];
        for e in &v.ext22.exp { let x = e.1[0] as i64 + e.1[1] as i64; if e.0 == home(v) { h += x; hn += 1; } else { o += x; on += 1; } }
    }
    assert!(hn > 0 && on > 0, "nights at home {hn}, out {on}");
    assert!(h * on < o * hn, "home's mean {} against out's {}", h / hn, o / on);
    // (Loneliness carries it: as they lie down at home, others are about.)
    let lone = |at_home: bool| { let (mut x, mut n) = (0i64, 0i64); for &i in &adults { let v = &s.folk[i]; for e in &v.ext22.exp { if (e.0 == home(v)) == at_home { x += e.1[1] as i64; n += 1; } } } x / n.max(1) };
    assert!(lone(true) * 3 < lone(false) * 2, "lonely at home {} against out {}", lone(true), lone(false));
    // An expectation only: past FORESEE_CAP no place is kept.
    assert!(s.folk.iter().all(|v| v.ext22.exp.len() <= fv_mind_lab::wild::bridge::FORESEE_CAP));
}

#[test]
fn foreseeing_is_saved_and_a_loaded_run_goes_on_the_same() {
    let mut a = Sim::build(&Spec::new(&mode(ON), 1, 4));
    a.run_days(4, 1);
    assert!(a.folk.iter().any(|v| v.ext22.learnt > 0));
    let f = save(&mut a, &[]);
    let mut b = load(&f).expect("loads").sim;
    assert_eq!(a.state_hash(), b.state_hash());
    for (x, y) in a.folk.iter().zip(&b.folk) { assert_eq!(x.ext22, y.ext22); }
    a.run_days(1, 1); b.run_days(1, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "a day after loading");
    for cut in [8, f.len() / 3, f.len() / 2, f.len() - 9, f.len() - 1] { assert!(load(&f[..cut]).is_err(), "cut at {cut}"); }
    for k in 1..24u64 {
        let at = (fv_mind_lab::rng::hash(7, k, 0, 0x0158) % f.len() as u64) as usize;
        let mut g = f.clone(); g[at] ^= 1 << (k % 8);
        assert!(load(&g).is_err(), "byte {at} changed");
    }
}
