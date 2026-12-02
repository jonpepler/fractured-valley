//! Habits S1 (hand-written habits as big nodes) and S2 (thought chains): the language's new
//! parts, the English and the card, the static bound, determinism (pinned; threads and orders;
//! native against wasm32 is in determinism.rs, which runs `hashes::habits_s1_runs`), and that
//! recording chains changes no choice. The many-valley numbers are made by
//! `--example habits_s1`.
//! `cargo test --release --test habits_s1 -- --nocapture`
use fv_mind_lab::habits::cost;
use fv_mind_lab::habits::lang::{self, rec_of, Desc, F, NONE};
use fv_mind_lab::habits::run::Habit;
use fv_mind_lab::habits::{card, english, kit};
use fv_mind_lab::hashes::habits_s1_runs;
use fv_mind_lab::village::runs::{run, run_with, Setup};
use fv_mind_lab::village::year::{run_measured, YearSetup};

// Moved deliberately after the review (findings 4 and 9): habit work is charged to the mind's
// budget, meals are felt from any drop, and records go only to habits that watch them; and S2's
// "someone on my mind" follows the question's rule (finding 3). Was 0x302d8f5d746b00e3,
// 0x1aec84fc3108576a, 0x102bffe7b6bb46eb.
const PINNED: [u64; 5] = [0xf0d810ffbc4cbfe3, 0xb3e66006213a8d4a, 0x4b295a23e93fe375, 0x58a97a3ee508d733, 0xe40e16990e914d1b];

fn s1() -> Vec<Desc> { kit::S1.iter().map(|s| kit::load(s)).collect() }
fn every_kit_habit() -> Vec<Desc> { kit::S1.iter().chain(kit::FOUNDATION.iter()).chain(kit::SCHEDULES.iter()).chain(kit::PLAY.iter()).chain([kit::GO_FIND, kit::MAKER, kit::FRUGAL_MAKER].iter()).map(|s| kit::load(s)).collect() }

#[test]
fn s1_habits_parse_round_trip_and_are_checked() {
    for d in s1() {
        assert_eq!(lang::parse(&d.to_string()).unwrap(), d, "text round trip: {}", d.name);
        assert_eq!(Desc::decode(&d.encode()).unwrap(), d, "binary round trip: {}", d.name);
        println!("{}: {} bytes", d.name, d.size());
    }
    // A habit of the old kind is written byte for byte as before (version 2): its digest can't move.
    let t = kit::load(kit::TIMETABLE);
    assert_eq!(t.encode()[0], 2);
    assert_eq!(s1()[0].encode()[0], 3);
    // Bad node parts are refused.
    for bad in [
        r#"(habit "x" (when all hunger) (slot a (key place) last tick 4) (ask (near a place 0 1)))"#,
        r#"(habit "x" (when all hunger) (slot a (key entity) last tick 4) (ask (near a place 5 1)))"#,
        r#"(habit "x" (when all hunger) (slot a (key place) last tick 4) (ask (near a place 5 1)) (push 2000))"#,
        r#"(habit "x" (when all hunger) (slot a (key place) last tick 4) (ask (near a place 5 1)) (push 500 nope))"#,
        r#"(habit "x" (when all hunger) (slot a (key place) last tick 4) (ask (near a place 5 1)) (expect did eat 0))"#,
        r#"(habit "x" (when all hunger) (slot a (key place) last tick 4) (ask (val (dist who place))))"#,
    ] { assert!(lang::parse(bad).is_err(), "should refuse: {bad}"); }
}

/// Every statement of the English, for every habit in the kit (odd ones included), and the exact
/// words for fed-nearby (the owner's example).
#[test]
fn every_habit_has_english_and_a_card() {
    let all = every_kit_habit();
    let env: Vec<&Desc> = all.iter().collect();
    for d in &all {
        let st = english::statements(d);
        assert!(st.len() >= 2, "{}", d.name);
        for s in &st { assert!(s.ends_with('.') || s.ends_with(':'), "{}: {s}", d.name); assert!(!s.contains("slot "), "{}: unnamed slot in {s}", d.name); }
        let c = card::card(d, &env, None);
        for part in ["Inputs", "Memory", "Decisions", "Outputs", "Strength and record", "Worst-case cost"] { assert!(c.contains(part), "{}: no {part}", d.name); }
    }
    let fed = english::statements(&kit::load(kit::FED_NEARBY));
    for s in &fed { println!("{s}"); }
    assert_eq!(fed[0], "When I'm hungry and I'm at a place I know:");
    assert_eq!(fed[1], "I remember \u{201c}ate\u{201d}: for each place, when I last ate there (up to 64 places).");
    assert_eq!(fed[2], "Whenever I eat, I note the time against the place in \u{201c}ate\u{201d}.");
    assert_eq!(fed[3], "Then I think of the place within 20 cells of here where I last ate (as strongly as 1000 at most).");
    // Decisions are found wherever they are: where-is decides between last seen and usual.
    let w = card::decisions(&kit::load(kit::WHERE_IS));
    assert!(w.iter().any(|x| x.part == "when asked" && x.cond.contains("less than 60 ticks ago")), "{:?}", w.iter().map(|x| &x.cond).collect::<Vec<_>>());
}

/// The static bound covers every call of S1's habits, `near` and `dist` included, on random
/// records and a random map, with tables full.
#[test]
fn the_bound_covers_s1s_habits() {
    let ds = s1();
    let env: Vec<&Desc> = ds.iter().collect();
    let mut hs: Vec<Habit> = ds.iter().map(|d| Habit::from(d.clone())).collect();
    let geo: Vec<(i32, i32)> = (0..80).map(|k| (fv_mind_lab::rng::hash(3, k, 0, 1) % 64, fv_mind_lab::rng::hash(3, k, 1, 1) % 40)).map(|(x, y)| (x as i32, y as i32)).collect();
    let r = |k: u64, s: u64, m: u64| (fv_mind_lab::rng::hash(9, k, s, 2) % m) as i32;
    let mut worst = vec![0i64; ds.len()];
    for k in 0..6000u64 {
        let kind = 1 + r(k, 0, 6);
        let rec = rec_of(&[(F::Kind, kind), (F::Act, 1 + r(k, 1, 3)), (F::Who, r(k, 2, 30)), (F::Place, r(k, 3, 80)), (F::Next, r(k, 4, 80)), (F::Goal, r(k, 5, 80)), (F::Tick, k as i32)]);
        for (h, x) in hs.iter_mut().enumerate() {
            let b = cost::bound(&ds[h], &env);
            let used = x.observe(&rec, b.observe).expect("an observe within its bound");
            assert!(used <= b.observe);
        }
        let q = rec_of(&[(F::Who, r(k, 6, 30)), (F::Place, if k % 7 == 0 { NONE } else { r(k, 7, 80) }), (F::Tick, k as i32)]);
        for h in 0..hs.len() {
            let b = cost::bound(&ds[h], &env);
            let (res, used) = hs[h].query_mapped("", &q, b.ask, &hs, &geo);
            assert!(res.is_ok(), "{} ran out within its bound", ds[h].name);
            worst[h] = worst[h].max(used);
            for (v, _) in &ds[h].views { let vb = cost::view_bound(&ds[h], v, &env); let (res, used) = hs[h].query_mapped(v, &q, vb, &hs, &geo); assert!(res.is_ok() && used <= vb); }
        }
        if k % 300 == 299 { for (h, x) in hs.iter_mut().enumerate() { let b = cost::bound(&ds[h], &env); let used = x.forget(k as i32, b.forget.max(1)).unwrap(); assert!(used <= b.forget.max(1)); } }
    }
    for (h, d) in ds.iter().enumerate() { println!("{}: worst ask {} against bound {}", d.name, worst[h], cost::bound(d, &env).ask); }
}

#[test]
fn habits_s1_runs_give_identical_pinned_hashes() {
    let (a, b) = (habits_s1_runs(), habits_s1_runs());
    for (n, x) in &a { println!("{x:#018x}  {n}"); }
    assert_eq!(a, b);
    assert_eq!(a.iter().map(|x| x.1).collect::<Vec<_>>(), PINNED, "a pinned hash moved: behaviour changed");
}

#[test]
fn habits_s1_same_hash_on_any_thread_count_and_any_order() {
    let n = 12;
    let fwd: Vec<usize> = (0..n).collect();
    let rev: Vec<usize> = (0..n).rev().collect();
    let mut shuf = fwd.clone();
    for i in (1..n).rev() { let j = (fv_mind_lab::rng::hash(17, i as u64, 0, 0x5f) % (i as u64 + 1)) as usize; shuf.swap(i, j); }
    let mut s = Setup::new(4, n, 3); s.apply_mode("s5+once+sight+hb+chains");
    let reference = run(&s, 1, None).0.hash;
    for t in [1, 2, 4, 8] { for (name, o) in [("in order", &fwd), ("reversed", &rev), ("shuffled", &shuf)] {
        let h = run(&s, t, Some(o)).0.hash;
        println!("{t} thread(s), minds {name}: {h:#018x}");
        assert_eq!(h, reference);
    } }
    let mut y = YearSetup::new(5, 2); y.apply_mode("s5+once+sight+hb+chains+n4");
    let yr = run_measured(&y, 1, None, false).0.hash;
    let m = 12;
    let yrev: Vec<usize> = (0..m).rev().collect();
    for t in [2, 4] { assert_eq!(run_measured(&y, t, Some(&yrev), false).0.hash, yr); }
    // Each switch is in the hash.
    let base = { let mut s = Setup::new(4, n, 3); s.apply_mode("s5+once+sight"); run(&s, 1, None).0.hash };
    for m in ["hb", "chains"] { let mut s = Setup::new(4, n, 3); s.apply_mode(&format!("s5+once+sight+{m}")); assert_ne!(run(&s, 1, None).0.hash, base, "{m} is not in the hash"); }
    let hb = { let mut s = Setup::new(4, n, 3); s.apply_mode("s5+once+sight+hb"); run(&s, 1, None).0.hash };
    for m in ["hbout", "hb-fed", "hb-water"] { let mut s = Setup::new(4, n, 3); s.apply_mode(&format!("s5+once+sight+{m}")); let h = run(&s, 1, None).0.hash; assert_ne!(h, hb, "{m}"); assert_ne!(h, base, "{m}"); }
}

/// S2's record reads the mind and changes no choice: the same lives, tick for tick.
#[test]
fn recording_chains_changes_no_choice() {
    for seed in 1..=3 {
        let lives = |mode: &str| {
            let mut s = Setup::new(seed, 16, 4); s.apply_mode(mode);
            let mut where_: Vec<(i32, i32)> = vec![];
            let (rec, v) = run_with(&s, 1, None, &mut |v, _| { for q in &v.w.people { where_.push((q.x, q.y)); } });
            let chosen: u64 = v.folk.iter().map(|p| p.m.state_hash()).fold(0, |a, x| a.rotate_left(7) ^ x);
            (where_, rec.day.iter().map(|d| (d.meals, d.drinks, d.gossip, d.said)).collect::<Vec<_>>(), chosen)
        };
        let (a, b) = (lives("s5+once+sight"), lives("s5+once+sight+chains"));
        assert_eq!(a.0, b.0, "seed {seed}: someone moved differently");
        assert_eq!(a.1, b.1);
        assert_eq!(a.2, b.2, "seed {seed}: a mind differs");
        let mut s = Setup::new(seed, 16, 4); s.apply_mode("s5+once+sight+chains");
        let v = run(&s, 1, None).1;
        let c = v.folk.iter().filter_map(|p| p.s5().and_then(|x| x.chains.as_ref())).fold((0u64, 0usize), |a, c| (a.0 + c.stats.eps, a.1 + c.table.len()));
        println!("seed {seed}: identical lives; {} choices recorded, {} patterns kept", c.0, c.1);
        assert!(c.0 > 0 && c.1 > 0);
    }
}

/// S1's habits work as machinery: they fire, push, are followed sometimes, predict, and their
/// strength moves both ways; nothing takes the body.
#[test]
fn s1_habits_fire_push_and_learn() {
    let mut s = Setup::new(2, 16, 6); s.apply_mode("s5+once+sight+hb");
    let v = run(&s, 1, None).1;
    let ds = s1();
    for (h, d) in ds.iter().enumerate() {
        let (mut fired, mut followed, mut kept, mut broken) = (0, 0, 0, 0);
        let mut strengths = vec![];
        for p in &v.folk { let b = p.s5().unwrap().big.as_ref().unwrap(); fired += b.stats[h].fired; followed += b.stats[h].followed; kept += b.stats[h].kept; broken += b.stats[h].broken; strengths.push(p.hb_strength(h)); }
        println!("{}: fired {fired}, followed {followed}, kept {kept}, broken {broken}, strengths {:?}", d.name, strengths);
        if d.node.as_ref().is_some_and(|n| !n.inputs.is_empty()) { assert!(fired > 0, "{} never fired", d.name); }
        if d.name != "drink-spots" { assert!(kept + broken > 0, "{} never tested a prediction", d.name); }
    }
    // Strength moved away from where it was founded, both ways, for fed-nearby.
    let st: Vec<i32> = v.folk.iter().map(|p| p.hb_strength(0)).collect();
    assert!(st.iter().any(|&x| x > 300) && st.iter().any(|&x| x < 300), "{st:?}");
}

/// (Review finding 7) odd and generated habits: every `if`, wherever it is, is a decision on the
/// card; the English names the kind of record and what was done, in either order, and never shows
/// a raw code.
#[test]
fn odd_and_generated_habits_read_and_draw() {
    let odd = [
        r#"(habit "odd1" (when any hunger thirst) (slot a (key place) last tick 8) (slot b (key) (votes 2) place 1)
          (observe (if (and (= act eat) (= kind did)) (put a (place) (if (< tick 100) tick 0) 1)) (if (= kind seen) (if (= who 3) (put b () place 5))))
          (ask (if (< (- tick (get a (place) at)) 30) (top b () 1) (if (= tod 2) (top a (place) 1) (val none)))) (push 500) (expect did eat 50))"#,
        r#"(habit "odd2" (when all evening) (slot c (key place) (votes 2) place 8)
          (observe (if (= kind did) (put c ((if (= act 1) place 0)) place 1))) (ask (top c ((if (< tod 2) place 0)) 1)) (push 300))"#,
        r#"(habit "odd3" (slot c (key place) last tick 8) (observe (if (and (= 2 kind) (= 2 act)) (put c (place) tick 1)))
          (ask (first (near c place 10 1) (top c ((if (= 1 kind) place 0)) 1) (val place))))"#,
    ];
    let ifs = |t: &str| t.matches("(if ").count();
    for src in odd {
        let d = lang::parse(src).unwrap();
        let st = english::statements(&d);
        for x in &st { println!("{x}"); assert!(!x.contains("what I did is 1") && !x.contains("kind of record is"), "{x}"); }
        let firsts = d.to_string().matches("(first").count();
        let ds = card::decisions(&d);
        assert_eq!(ds.len(), ifs(&d.to_string()) + if firsts > 0 { 2 } else { 0 }, "{}: every if is a decision", d.name);
    }
    // Either order of an event reads the same.
    assert!(english::statements(&lang::parse(odd[0]).unwrap())[3].starts_with("Whenever I eat"));
    assert!(english::statements(&lang::parse(odd[2]).unwrap()).iter().any(|x| x.starts_with("Whenever I drink")));
    // Generated habits: ifs nested at random in values, keys and answers.
    let r = |k: u64, s: u64, m: u64| fv_mind_lab::rng::hash(21, k, s, 3) % m;
    let field = ["tick", "place", "tod", "who"];
    for k in 0..300u64 {
        let e = |s: u64| -> String { let (a, b) = (field[r(k, s, 4) as usize], r(k, s + 1, 50)); if r(k, s + 2, 2) == 0 { format!("(if (< {a} {b}) place 0)") } else { "place".into() } };
        let kind = ["seen", "did", "moved"][r(k, 9, 3) as usize];
        let cond = if r(k, 10, 2) == 0 { format!("(= kind {kind})") } else { format!("(and (= act {}) (= {} kind))", 1 + r(k, 11, 3), 1 + r(k, 12, 3)) };
        let ask = if r(k, 13, 2) == 0 { format!("(if (= tod {}) (top s ({}) 1) (val none))", r(k, 14, 6), e(20)) } else { format!("(top s ({}) 2)", e(30)) };
        let src = format!("(habit \"g{k}\" (when all hunger) (slot s (key place) (votes 2) place 16) (observe (if {cond} (put s ({}) {} 1))) (ask {ask}) (push 400))", e(40), e(50));
        let d = lang::parse(&src).unwrap_or_else(|x| panic!("{x}\n{src}"));
        assert_eq!(card::decisions(&d).len(), ifs(&d.to_string()), "{src}");
        for x in english::statements(&d) { assert!(x.ends_with('.') || x.ends_with(':'), "{x}"); assert!(!x.contains("what I did is 1") && !x.contains("kind of record is 1"), "{x}"); }
    }
}

/// (Review finding 11) recording chains changes no choice with habits on either.
#[test]
fn recording_chains_changes_nothing_with_habits_on() {
    let lives = |mode: &str| {
        let mut s = Setup::new(5, 14, 4); s.apply_mode(mode);
        let mut where_: Vec<(i32, i32)> = vec![];
        let (rec, v) = run_with(&s, 1, None, &mut |v, _| { for q in &v.w.people { where_.push((q.x, q.y)); } });
        (where_, rec.day.iter().map(|d| (d.meals, d.drinks, d.gossip, d.said)).collect::<Vec<_>>(), v.folk.iter().map(|p| p.m.state_hash()).collect::<Vec<_>>())
    };
    let (a, b) = (lives("s5+once+sight+hb"), lives("s5+once+sight+hb+chains"));
    assert_eq!(a.0, b.0); assert_eq!(a.1, b.1); assert_eq!(a.2, b.2);
}
