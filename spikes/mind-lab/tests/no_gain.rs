//! Lead notes dtk7, d5wt (`nogain`, `mind::Config::no_gain`): something I go for that brings me
//! nothing loses its pull, by degrees, and it comes back. Judged over an hour of going for it, so
//! a way round that gets no nearer for a while is kept. Made cases, on one villager's mind.
use fv_mind_lab::mind::{Action, Mind, Percept, Sense, NOGAIN_MAX, NOGAIN_PATIENCE};
use fv_mind_lab::people::scenarios::{Setup, ASH};

fn lived(on: bool) -> (Mind, Sense, u16) {
    let mut v = Setup::new(1).temper(0).build();
    v.run(50);
    let s = v.w.sense(ASH, true);
    let mut m = v.folk[ASH].m.clone();
    m.cfg.no_gain = on;
    let k = m.kinds.iter().position(|k| k.edible).expect("something edible") as u16;
    (m, s, k)
}
fn seen(entity: u32, kind: u16, x: i32, y: i32) -> Percept { Percept { entity, kind, x, y, place: None, approaching: false, node: 0, expected: 0, error: 0, moved: 0 } }
/// Going for `entity` at `d` cells east of me at tick `t`, my need `need`.
fn go(m: &mut Mind, s: &Sense, t: u32, entity: u32, kind: u16, d: i32, need: i32) {
    let mut s = s.clone(); s.tick = t; s.body.hunger = need; s.body.hunger2 = need;
    let p = seen(entity, kind, s.body.x + d, s.body.y);
    m.weigh_no_gain(&s, &[p], &Action::Eat { entity });
}
fn idle(m: &mut Mind, s: &Sense, t: u32) { let mut s = s.clone(); s.tick = t; m.weigh_no_gain(&s, &[], &Action::Stay); }

#[test]
fn off_it_changes_nothing() {
    let (mut m, s, k) = lived(false);
    let h = m.state_hash();
    for t in 0..40 { go(&mut m, &s, 1000 + t, 7, k, 5, 500); }
    assert!(m.no_gain.is_empty() && m.doubt_of(7) == 0);
    assert_eq!(m.state_hash(), h);
}

#[test]
fn going_for_it_with_nothing_coming_of_it_loses_its_pull_and_it_comes_back() {
    let (mut m, s, k) = lived(true);
    // An hour going for it, no nearer, the need not easing: no doubt yet.
    for t in 0..=NOGAIN_PATIENCE { go(&mut m, &s, 1000 + t, 7, k, 5, 500); assert_eq!(m.doubt_of(7), 0, "tick {t}"); }
    // Then it grows by degrees, to its most.
    let mut last = 0;
    for t in NOGAIN_PATIENCE + 1..NOGAIN_PATIENCE + 40 { go(&mut m, &s, 1000 + t, 7, k, 5, 500); let d = m.doubt_of(7); assert!(d >= last && d <= NOGAIN_MAX); last = d; }
    assert_eq!(last, NOGAIN_MAX);
    // Not going for it, it comes back, by degrees.
    let t0 = 1000 + NOGAIN_PATIENCE + 40;
    idle(&mut m, &s, t0 + 30);
    let mid = m.doubt_of(7);
    assert!(mid > 0 && mid < NOGAIN_MAX, "{mid}");
    idle(&mut m, &s, t0 + 200);
    assert_eq!(m.doubt_of(7), 0);
}

#[test]
fn a_way_round_that_gets_no_nearer_for_a_while_keeps_its_pull() {
    let (mut m, s, k) = lived(true);
    // Round a lake: 40 minutes getting farther (5 to 15 cells), then nearer again: never doubted.
    for t in 0..10 { go(&mut m, &s, 1000 + t, 7, k, 5 + t as i32, 500); }
    for t in 10..40 { go(&mut m, &s, 1000 + t, 7, k, (15 - (t as i32 - 10)).max(0), 500); assert_eq!(m.doubt_of(7), 0, "tick {t}"); }
    // A need that eases counts too: no nearer, but drinking.
    let (mut m, s, k) = lived(true);
    for t in 0..60 { go(&mut m, &s, 1000 + t, 7, k, 0, 800 - 40 * t as i32); }
    assert_eq!(m.doubt_of(7), 0);
}

#[test]
fn turning_between_two_things_neither_of_which_comes_nearer_doubts_both() {
    // (Seed 1, body 143: two points of one river, 511 m and 735 m off, the choice turning each think.)
    let (mut m, s, k) = lived(true);
    for t in 0..50 { if t % 2 == 0 { go(&mut m, &s, 1000 + t, 7, k, 8, 600); } else { go(&mut m, &s, 1000 + t, 8, k, 12, 600); } }
    assert!(m.doubt_of(7) > 0 && m.doubt_of(8) > 0, "{} {}", m.doubt_of(7), m.doubt_of(8));
}

#[test]
fn a_desperate_walk_to_a_dry_source_that_brings_nothing_loses_its_pull() {
    // (Seed 3, body 39: the walk to a dry reach was a drink there, refused each tick, for 36 h.)
    let (mut m, s, _) = lived(true);
    m.walk_for = Some(m.roles.food);
    let (x, y) = (s.body.x + 4, s.body.y);
    let cell = fv_mind_lab::mind::no_gain_cell(x, y);
    for t in 0..80u32 {
        let mut s2 = s.clone(); s2.tick = 1000 + t; s2.body.hunger = 700 + t as i32;
        m.weigh_no_gain(&s2, &[], &Action::WalkTo { x, y });
        if t <= NOGAIN_PATIENCE { assert_eq!(m.doubt_of(cell), 0, "tick {t}"); }
    }
    assert_eq!(m.doubt_of(cell), NOGAIN_MAX);
    // Not a desperate walk: nothing is weighed.
    let (mut m, s, _) = lived(true);
    m.walk_for = None;
    for t in 0..80u32 { let mut s2 = s.clone(); s2.tick = 1000 + t; m.weigh_no_gain(&s2, &[], &Action::WalkTo { x: s.body.x + 4, y: s.body.y }); }
    assert!(m.no_gain.is_empty());
}
