//! Static cost: the bound worked out from a description always covers what a call really costs,
//! and reach follows it (the fast brain and a frightened mind are refused expensive habits).
use fv_mind_lab::rng::hash;
use fv_mind_lab::habits::belt::{Belt, Reach, HabitConfig};
use fv_mind_lab::habits::cost::{self, Brain, Ceilings};
use fv_mind_lab::habits::kit;
use fv_mind_lab::habits::lang::*;
use fv_mind_lab::habits::maker::{build, Shape};
use fv_mind_lab::habits::run::Habit;

fn random_rec(seed: u64, i: u64) -> Rec {
    let r = |k: u64, m: u64| (hash(seed, i, k, 0xc057) % m) as i32;
    let kinds = [kind::SEEN, kind::DID, kind::TOLD, kind::SURPRISE, kind::MOVED];
    let mut x = rec_of(&[(F::Kind, kinds[r(0, 5) as usize]), (F::Who, r(1, 12)), (F::Place, r(2, 40)), (F::X, r(3, 64)), (F::Y, r(4, 40)), (F::Act, r(5, 6)),
        (F::Val, r(6, 2001) - 1000), (F::What, r(7, 300)), (F::To, r(8, 12)), (F::Next, r(9, 40)), (F::Goal, r(10, 40))]);
    if r(11, 4) == 0 { x[F::Val as usize] = NONE; }
    fv_mind_lab::habits::belt::stamp(&mut x, i as u32, 301);
    x
}

fn habits() -> Vec<Desc> {
    let mut v: Vec<Desc> = kit::FOUNDATION.iter().chain(kit::SCHEDULES.iter()).map(|s| kit::load(s)).collect();
    for both in [false, true] { for avoid in [false, true] { for journeys in [false, true] { v.push(build(F::Next, kind::MOVED, &Shape::Map { both, avoid, journeys }, 64)); } } }
    v.push(build(F::Place, kind::SEEN, &Shape::Table { feats: vec![Feat::Field(F::Who), Feat::Prev, Feat::Since(25)], cell: Cell::Votes(3), back: true }, 512));
    v
}

#[test]
fn the_bound_covers_every_call() {
    let ds = habits();
    // Small caps make tables fill, evict and stay full: the worst case is reached more often.
    for small in [false, true] {
        let mut belt_habits: Vec<Habit> = ds.iter().map(|d| { let mut d = d.clone(); if small { for s in d.slots.iter_mut() { if !matches!(s.cell, Cell::Ring(_)) { s.cap = 8; } } } Habit::from(d) }).collect();
        let env: Vec<Desc> = belt_habits.iter().map(|t| (*t.desc).clone()).collect();
        let envr: Vec<&Desc> = env.iter().collect();
        let mut worst = vec![(0i64, 0i64, 0i64, 0i64); belt_habits.len()];
        for i in 0..6000u64 {
            let r = random_rec(7 + small as u64, i);
            for (k, t) in belt_habits.iter_mut().enumerate() {
                let b = cost::bound(&t.desc, &envr);
                let used = t.observe(&r, i64::MAX / 4).unwrap();
                assert!(used <= b.observe, "{}: observe used {used} > bound {}", t.desc.name, b.observe);
                worst[k].0 = worst[k].0.max(used); worst[k].1 = b.observe;
                if i % 1000 == 999 { let u = t.forget(i as i32, i64::MAX / 4).unwrap(); assert!(u <= b.forget, "{}: forget {u} > {}", t.desc.name, b.forget); }
            }
            let q = random_rec(99, i);
            for k in 0..belt_habits.len() {
                let t = &belt_habits[k];
                let b = cost::bound(&t.desc, &envr);
                let (a, used) = t.query("", &q, i64::MAX / 4, &belt_habits);
                a.unwrap();
                assert!(used <= b.ask, "{}: ask used {used} > bound {}", t.desc.name, b.ask);
                worst[k].2 = worst[k].2.max(used); worst[k].3 = b.ask;
                for (v, _) in &t.desc.views { let vb = cost::view_bound(&t.desc, v, &envr); let (_, u) = t.query(v, &q, i64::MAX / 4, &belt_habits); assert!(u <= vb, "{} view {v}: {u} > {vb}", t.desc.name); }
            }
        }
        if !small { println!("{:>40} {:>10} {:>10} {:>10} {:>10}", "habit", "observe", "bound", "ask", "bound"); for (d, w) in ds.iter().zip(&worst) { println!("{:>40} {:>10} {:>10} {:>10} {:>10}", d.name, w.0, w.1, w.2, w.3); } }
    }
}

#[test]
fn composition_is_costed_and_works() {
    let mut b = Belt::new(HabitConfig { on: true, ..HabitConfig::default() });
    let tt = b.add(kit::load(kit::TIMETABLE));
    let rt = b.add(kit::load(kit::ROUTES));
    let gf = b.add(kit::load(kit::GO_FIND));
    // Ash is at place 7 in the mornings; from place 1 towards 7 I go by 3.
    for d in 0..4u32 { b.tell(rec_of(&[(F::Kind, kind::SEEN), (F::Who, 0), (F::Place, 7)]), d * 301 + 60); b.tell(rec_of(&[(F::Kind, kind::MOVED), (F::Place, 1), (F::Next, 3), (F::Goal, 7)]), d * 301 + 100); }
    let calm = Reach::calm(Brain::Slow);
    let (a, used) = b.ask(gf, rec_of(&[(F::Who, 0), (F::Place, 1)]), 4 * 301 + 61, calm).unwrap();
    println!("go-find: {a:?}, {used} fuel; bounds: timetable {}, routes {}, go-find {}", b.bounds[tt].ask, b.bounds[rt].ask, b.bounds[gf].ask);
    assert_eq!(a[0].0, 3);
    assert!(b.bounds[gf].ask >= b.bounds[tt].ask + b.bounds[rt].ask, "a composed habit's bound includes its sub-habits'");
    assert!(used <= b.bounds[gf].ask);
}

#[test]
fn reach_follows_cost_and_stress() {
    let mut b = Belt::new(HabitConfig { on: true, ..HabitConfig::default() });
    let cheap = b.add(kit::load(kit::ROUTES));
    let map = b.add(build(F::Next, kind::MOVED, &Shape::Map { both: true, avoid: true, journeys: false }, 512));
    let c = Ceilings::default();
    println!("routes bound {}, map bound {}; ceilings fast {} slow {}", b.bounds[cheap].ask, b.bounds[map].ask, c.fast, c.slow);
    assert!(b.reachable(cheap, Reach::calm(Brain::Fast)), "the fast brain can use a cheap habit");
    assert!(!b.reachable(map, Reach::calm(Brain::Fast)), "the fast brain is refused the map");
    assert!(b.reachable(map, Reach::calm(Brain::Slow)), "calm thought can use the map");
    // A reactive temperament's stress cut (250 + 900 × 0.7 = 880) at high stress.
    let scared = Reach { brain: Brain::Slow, stress: 900, cut: 880 };
    assert!(!b.reachable(map, scared), "a frightened mind cannot reach its map");
    assert!(b.reachable(cheap, scared), "but can still use the way it knows");
    assert!(b.reachable(map, Reach { brain: Brain::Idle, stress: 1000, cut: 1000 }), "idle time is not cut");
    assert!(b.ask(map, rec_of(&[(F::Place, 1), (F::Goal, 2)]), 5, scared).is_none());
    assert_eq!(b.stats.refused, 1);
}

/// Adversarial descriptions: caps of 1, nested blends of chains, paths with avoid, and two habits
/// that ask each other (a cycle, cut at depth 4). The bound still covers every call.
#[test]
fn the_bound_covers_nasty_habits() {
    let srcs = [
        r#"(habit "a" (uses b) (slot s (key place) (votes 4) place 1) (slot c (key place) count int 1)
            (observe (if (= kind moved) (put s (place) next 1) (put s (next) place 1) (put c (place) 0 val)))
            (ask (blend (500 (chain s (it) place 16)) (300 (path s place goal 32 (avoid c 1))) (200 (sub b "" ((place place) (goal goal)))))))"#,
        r#"(habit "b" (uses a) (slot s (key place) (votes 4) place 2)
            (observe (if (= kind moved) (put s (place) next 1) (drop s (next) place)))
            (ask (first (if (< (sub a "" ((place place)) 0) 3) (top s (place) 4) (val (sub a "" ((place next) (goal goal)) 1))) (path s place goal 32)))
            (view deep (blend (1 (sub a "" ((place place) (goal goal)))) (1 (sub a "" ((place goal) (goal place)))))))"#,
        r#"(habit "h" (slot s (key entity tod) (hist 8) tod 1) (slot r (key) (ring 3) int 1)
            (observe (push r) (put s (who tod) (% tod 8) 1) (fade s 1))
            (ask (blend (1 (top s (who tod) 8)) (2 (top s (who (+ tod 1)) 8)) (3 (chain s (who it) tod 16)))) (forget (fade s 1)))"#,
    ];
    let ds: Vec<Desc> = srcs.iter().map(|s| fv_mind_lab::habits::lang::parse(s).unwrap_or_else(|e| panic!("{e}"))).collect();
    let envr: Vec<&Desc> = ds.iter().collect();
    let mut habits: Vec<Habit> = ds.iter().map(|d| Habit::from(d.clone())).collect();
    let mut worst = vec![0i64; ds.len()];
    for i in 0..4000u64 {
        let mut r = random_rec(11, i);
        r[F::Place as usize] %= 6; r[F::Next as usize] %= 6; r[F::Goal as usize] %= 6;
        for t in habits.iter_mut() { let b = cost::bound(&t.desc, &envr); let u = t.observe(&r, i64::MAX / 4).unwrap(); assert!(u <= b.observe, "{} observe {u} > {}", t.desc.name, b.observe); }
        let q = random_rec(12, i);
        for (k, t) in habits.iter().enumerate() {
            for v in std::iter::once("").chain(t.desc.views.iter().map(|x| x.0.as_str())) {
                let b = cost::view_bound(&t.desc, v, &envr);
                let (_, u) = t.query(v, &q, i64::MAX / 4, &habits);
                assert!(u <= b, "{} view '{v}': {u} > {b}", t.desc.name);
                worst[k] = worst[k].max(u);
            }
        }
    }
    for (d, w) in ds.iter().zip(&worst) { println!("{}: worst {w}, bound {}", d.name, cost::bound(d, &envr).ask); }
}

/// Review: a habit's bound must hold whatever order the mind's habits arrive in. A habit that asks a
/// map it does not have yet (or itself), and a sub-habit replaced by a dearer one, must not leave
/// a stale, too-small bound: the call would run out of fuel, and reach would be decided wrongly.
#[test]
fn the_bound_follows_the_tools_a_mind_has_now() {
    let mut b = Belt::new(HabitConfig { on: true, ..HabitConfig::default() });
    // near-goal first: no map yet.
    let ng = b.add(kit::load(kit::NEAR_GOAL));
    let before = b.bounds[ng].ask;
    // Then the map it asks for (found by its role name), and one that asks itself.
    let mut m = build(F::Next, kind::MOVED, &Shape::Map { both: true, avoid: true, journeys: false }, 512); m.name = "map".into();
    let mi = b.add(m);
    let selfish = b.add(fv_mind_lab::habits::lang::parse(r#"(habit "selfish" (uses selfish map)
        (ask (blend (1 (sub map "route" ((place place) (goal goal)))) (1 (sub selfish "" ((place place) (goal goal)))))))"#).unwrap());
    for k in 0..40 { b.tell(rec_of(&[(F::Kind, kind::MOVED), (F::Place, k % 20), (F::Next, (k * 7 + 3) % 20)]), k as u32); }
    println!("near-goal bound {before} before the map, {} after; map {}; selfish {}", b.bounds[ng].ask, b.bounds[mi].ask, b.bounds[selfish].ask);
    for (t, q) in [(ng, rec_of(&[(F::Goal, 3)])), (selfish, rec_of(&[(F::Place, 0), (F::Goal, 19)]))] {
        // Measured without a limit, against the bound the belt holds now.
        let (_, used) = b.habits[t].query("", &q, i64::MAX / 4, &b.habits);
        assert!(used <= b.bounds[t].ask, "{}: used {used} > held bound {}", b.habits[t].desc.name, b.bounds[t].ask);
        let env: Vec<&Desc> = b.habits.iter().map(|t| &*t.desc).collect();
        assert_eq!(b.bounds[t].ask, cost::bound(&b.habits[t].desc, &env).ask, "the held bound is the bound over the habits the mind has now");
        let spent = b.stats.spent;
        b.ask(t, q, 50, Reach::calm(Brain::Idle)).unwrap();
        assert_eq!(b.stats.spent, spent, "{}: a call limited to its bound does not run out", b.habits[t].desc.name);
    }
}

/// Review: a tell is never cut short half-way through a habit's observe block, even when a table
/// is full and every new entry evicts (who-knows costs up to about 720 then).
#[test]
fn a_tell_is_never_cut_short() {
    let mut b = Belt::new(HabitConfig { on: true, ..HabitConfig::default() });
    for d in habits() { b.add(d); }
    for i in 0..6000u64 { let mut r = random_rec(21, i); r[F::Kind as usize] = [kind::TOLD, kind::SEEN, kind::MOVED][i as usize % 3]; b.tell(r, i as u32); }
    assert_eq!(b.stats.spent, 0, "no tell ran out of fuel");
}
