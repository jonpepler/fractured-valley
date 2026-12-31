//! `Config::forage` (decision 25: WO26's "is this food worth it" moved into the mind). The layer
//! says what each food in sight is worth (`Worth::of`, net of the walk) and what eating paid
//! (`Worth::got`); the mind keeps the expected rate itself (`Mind::forage_rate`), learns it from
//! what eating yields, lets it wear off faster the hungrier it feels, and weighs food against it
//! in `choose`: food worth less than expected is not hidden but scores lower, and looking
//! elsewhere is an option. On the fox, at the berry bush (the berries a cell off), with the
//! mind lab's sight options on as WO26's animals have them. Off (the default) every pin stands.

use fv_mind_lab::fox::scenarios::SEED;
use fv_mind_lab::fox::sim::Sim;
use fv_mind_lab::fox::world::Kind;
use fv_mind_lab::long::ck::{forage_ck, Ck, Cx};
use fv_mind_lab::mind::{Action, Forage, Worth};

const BERRIES: u32 = 3;
const BUSH: (i32, i32) = (52, 8);
const F: Forage = Forage { span: 200, floor: 40, harm_settles: true };

#[derive(Clone, Copy)]
struct Setup {
    on: bool,
    /// Give the mind a worth at all (`Sense::worth`).
    priced: bool,
    /// The berries' worth at tick t.
    worth: fn(usize) -> i64,
    /// Hunger held each tick (`None`: the world's).
    hunger: Option<i32>,
    /// The expected rate at the start (and fed already).
    expect: Option<i64>,
    /// The berries refilled each tick.
    refill: bool,
    at: (i32, i32),
}
const BASE: Setup = Setup { on: true, priced: true, worth: |_| 1000, hunger: Some(500), expect: None, refill: true, at: BUSH };

#[derive(Clone, Debug)]
struct Tick { a: Action, why: String, rate: i64, hash: u64, sees_berries: bool }

fn sim(c: Setup) -> Sim {
    let mut s = Sim::new(SEED);
    s.m.cfg.sight_options = true;
    s.m.cfg.forage = c.on.then_some(F);
    if let Some(e) = c.expect { s.m.forage_rate = e; s.m.forage_fed = true; }
    s.w.foxes[0].x = c.at.0; s.w.foxes[0].y = c.at.1;
    if let Some(h) = c.hunger { s.w.foxes[0].hunger = h; }
    s
}
/// One tick of the test layer: the world's sense, with the berries priced and what the last
/// tick's bite paid.
fn tick(s: &mut Sim, c: Setup, t: usize, prev: Option<Action>) -> Tick {
    if let Some(h) = c.hunger { s.w.foxes[0].hunger = h; }
    if c.refill { for e in s.w.entities.iter_mut().filter(|e| e.kind == Kind::Berry) { e.servings = 6; } }
    s.w.pre_step();
    let mut sense = s.w.sense(0);
    let sees_berries = sense.seen.iter().any(|e| e.id == BERRIES && e.available);
    if c.priced {
        let of = if sees_berries { vec![(BERRIES, (c.worth)(t))] } else { vec![] };
        let got = matches!(prev, Some(Action::Eat { entity: BERRIES })).then(|| (c.worth)(t.saturating_sub(1)));
        sense.worth = Some(Worth { of, got, trip: None });
    }
    let a = s.m.live(&sense);
    s.w.post_step(&[a]);
    Tick { a, why: s.m.last.why.clone(), rate: s.m.forage_rate, hash: s.m.state_hash(), sees_berries }
}
fn run(c: Setup, n: usize) -> Vec<Tick> {
    let mut s = sim(c);
    let mut out: Vec<Tick> = vec![];
    for t in 0..n { let prev = out.last().map(|x| x.a); out.push(tick(&mut s, c, t, prev)); }
    out
}
fn first_eat(r: &[Tick]) -> Option<usize> { r.iter().position(|x| matches!(x.a, Action::Eat { .. })) }
fn show(label: &str, r: &[Tick]) {
    println!("{label}: first bite {:?}, rate at the end {}", first_eat(r), r.last().map_or(0, |x| x.rate));
    for (i, x) in r.iter().enumerate().filter(|(i, _)| i % 20 == 0 || *i < 3) { println!("  {i:4} {:?} rate {}  {}", x.a, x.rate, x.why); }
}

/// Off, a sense's worth is ignored: the same run with and without it, tick for tick, state and all.
#[test]
fn off_the_worth_changes_nothing() {
    let c = Setup { on: false, hunger: None, ..BASE };
    let priced = run(c, 400);
    let plain = run(Setup { priced: false, ..c }, 400);
    assert!(priced.iter().any(|x| matches!(x.a, Action::Eat { .. })), "it eats");
    for (a, b) in priced.iter().zip(&plain) { assert_eq!((a.a, &a.why, a.hash), (b.a, &b.why, b.hash)); }
    assert!(priced.iter().all(|x| x.rate == 0));
}

/// The expected rate is learnt from what eating yields: the first meal sets it, eating richer food
/// raises it over the span, and hungry ticks after food that get nothing lower it.
#[test]
fn the_expected_rate_is_learnt_from_what_eating_yields() {
    let r = run(Setup { worth: |t| if t < 150 { 1000 } else { 4000 }, hunger: Some(400), ..BASE }, 300);
    show("learn", &r);
    let e = first_eat(&r).expect("it eats");
    assert_eq!(r[e + 1].rate, 1000, "the first meal sets it");
    let at = |t: usize| r[t].rate;
    assert!(at(299) > 1000 && at(299) < 4000, "richer food raises it over the span, not at once: {}", at(299));
    // Hungry and kept from food (nothing in sight priced, no bite): it falls.
    let mut s = sim(Setup { expect: Some(1000), at: (10, 30), ..BASE });
    let c = Setup { expect: Some(1000), at: (10, 30), priced: true, worth: |_| 0, refill: false, ..BASE };
    for e in s.w.entities.iter_mut().filter(|e| e.kind == Kind::Berry) { e.servings = 0; }
    let mut prev = None;
    let mut rates = vec![];
    for t in 0..60 { let x = tick(&mut s, c, t, prev); prev = Some(x.a); rates.push(x.rate); }
    println!("kept from food: {:?}", &rates[..10]);
    assert!(rates[59] < 1000, "getting nothing while hungry wears it down: {}", rates[59]);
}

/// The hungrier it feels, the faster a rate it no longer gets wears off (the span times the cube
/// of 1 - hunger, never under the floor).
#[test]
fn hunger_wears_the_expectation_off_faster() {
    let fall = |h: i32| {
        let c = Setup { expect: Some(10_000), at: (10, 30), hunger: Some(h), worth: |_| 0, refill: false, ..BASE };
        let mut s = sim(c);
        for e in s.w.entities.iter_mut().filter(|e| e.kind == Kind::Berry) { e.servings = 0; }
        let mut prev = None;
        let mut last = 0;
        for t in 0..80 { let x = tick(&mut s, c, t, prev); prev = Some(x.a); last = x.rate; }
        last
    };
    let (mild, sharp) = (fall(300), fall(950));
    println!("after 80 hungry ticks: hunger 300 → {mild}, hunger 950 → {sharp}");
    assert!(sharp < mild && mild < 10_000, "hungrier, it settles sooner: {sharp} against {mild}");
}

/// The comparison: berries worth less than expected are not eaten on sight, and not hidden: they
/// stay in sight, available, and are weighed (worth, expectation and the verdict in the log). The
/// same berries worth more are eaten at once. The senses differ only in the worth.
#[test]
fn food_worth_less_than_expected_is_weighed_not_hidden() {
    let poor = run(Setup { expect: Some(1000), worth: |_| 300, hunger: Some(400), ..BASE }, 6);
    let rich = run(Setup { expect: Some(1000), worth: |_| 3000, hunger: Some(400), ..BASE }, 6);
    show("poor", &poor); show("rich", &rich);
    assert!(matches!(rich[0].a, Action::Eat { entity: BERRIES }), "worth it: eaten at once");
    assert!(!matches!(poor[0].a, Action::Eat { .. }), "worth less: not eaten on sight");
    assert!(poor[0].sees_berries, "the berries are still in sight and available");
    assert!(poor[0].why.contains("worth 300, expected 9") && poor[0].why.contains("worth less"), "the log shows the worth, the expectation and the verdict: {}", poor[0].why);
    assert!(rich[0].why.contains("worth 3000, expected 9") && rich[0].why.contains("worth it"), "{}", rich[0].why);
    // (Off, the same worth makes no difference: the berries are eaten.)
    let off = run(Setup { on: false, expect: Some(1000), worth: |_| 300, hunger: Some(400), ..BASE }, 2);
    assert!(matches!(off[0].a, Action::Eat { entity: BERRIES }));
}

/// A hungry mind settles for less: with poor berries in reach and nothing better, its expectation
/// wears down until they are worth it, sooner the hungrier it is.
#[test]
fn a_hungry_mind_settles_for_less() {
    let at = |h: i32| {
        let r = run(Setup { expect: Some(1000), worth: |_| 300, hunger: Some(h), ..BASE }, 300);
        let e = first_eat(&r);
        if let Some(e) = e { println!("hunger {h}: first bite at {e}, rate {}  {}", r[e].rate, r[e].why); }
        e
    };
    let (mild, sharp) = (at(400), at(950));
    let (mild, sharp) = (mild.expect("at 400 it eats in the end"), sharp.expect("at 950 it eats"));
    assert!(sharp < mild, "the hungrier eats sooner: {sharp} against {mild}");
}

/// Saved and loaded mid-run (the mind's `Ck` and `forage_ck`), the run goes on as the one that
/// never stopped.
#[test]
fn resume_equals_unbroken() {
    let c = Setup { hunger: None, worth: |t| 500 + (t as i64 % 97) * 20, ..BASE };
    let mut a = sim(c);
    let mut out: Vec<Tick> = vec![];
    for t in 0..250 { let prev = out.last().map(|x| x.a); out.push(tick(&mut a, c, t, prev)); }
    assert!(a.m.forage_rate > 0 && a.m.forage_fed);
    let mut w = Cx::writer();
    a.m.ck(&mut w); forage_ck(&mut a.m, &mut w);
    let mut b = Sim::new(SEED);
    b.m.cfg = a.m.cfg;
    b.w = a.w.clone();
    let mut r = Cx::reader(w.buf);
    b.m.ck(&mut r); forage_ck(&mut b.m, &mut r);
    assert!(!r.bad() && r.at_end(), "{:?}", r.error());
    assert_eq!(a.m.state_hash(), b.m.state_hash());
    let (mut pa, mut pb) = (out.last().map(|x| x.a), out.last().map(|x| x.a));
    for t in 250..600 {
        let x = tick(&mut a, c, t, pa); let y = tick(&mut b, c, t, pb);
        assert_eq!((x.a, x.rate, x.hash), (y.a, y.rate, y.hash), "tick {t}");
        pa = Some(x.a); pb = Some(y.a);
    }
}

/// The pinned-style runs (`hashes::forage_runs`, also built for wasm32 in `determinism.rs`) repeat, and the switch on differs.
#[test]
fn forage_runs_repeat() {
    let (a, b) = (fv_mind_lab::hashes::forage_runs(), fv_mind_lab::hashes::forage_runs());
    assert_eq!(a, b);
    assert!(a[0].1 != a[1].1 && a[1].1 != a[2].1);
}

/// Food in reach is not eaten outright while better food is in sight: it competes in the choice, on the scale of worth, keeping
/// the margin food in reach has (`SWITCH_MARGIN`, a quarter) over food elsewhere, which looks no better than halfway between its
/// worth and the expected rate. (WO26: hares took picked-over ground underfoot and starved beside better, February to April.)
#[test]
fn food_in_reach_competes_with_better_in_sight() {
    let go = |far: i64| {
        let mut s = sim(Setup { expect: Some(500), hunger: Some(400), ..BASE });
        let e = s.w.entities.iter().find(|e| e.id == BERRIES).unwrap().clone();
        s.w.entities.push(fv_mind_lab::fox::world::Entity { id: 50, name: "more berries".into(), x: 55, y: 8, px: 55, py: 8, ..e });
        s.w.foxes[0].hunger = 400;
        s.w.pre_step();
        let mut sense = s.w.sense(0);
        assert!(sense.seen.iter().any(|e| e.id == 50), "the other bush is in sight");
        sense.worth = Some(Worth { of: vec![(BERRIES, 600), (50, far)], got: None, trip: None });
        let a = s.m.live(&sense);
        println!("far berries worth {far}: {a:?}  {}", s.m.last.why);
        (a, s.m.last.why.clone())
    };
    let (near, _) = go(650);
    let (better, why) = go(1500);
    assert!(matches!(near, Action::Eat { entity: BERRIES }), "a little better elsewhere: it eats what is in reach");
    assert!(matches!(better, Action::WalkTo { x: 55, y: 8 }), "much better in sight: it goes to it");
    assert!(why.contains("looks worth"), "{why}");
}
