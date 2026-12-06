//! Habits S3: listening (12.7), felt units (12.9), passive rhythms (12.8) and habits grown in
//! sleep. The language's felt forms, the English and the card, the bound, determinism (pinned;
//! threads and orders; native against wasm32 runs `hashes::habits_s3_runs` in determinism.rs),
//! and that the new switches leave everything earlier as it was. The many-valley numbers are made
//! by `--example habits_s1` (modes `hb2`, `rh`, `grow`, `skip`) and `--example habits_s3`.
//! `cargo test --release --test habits_s3 -- --nocapture`
use fv_mind_lab::habits::cost;
use fv_mind_lab::habits::lang::{self, felt, rec_of, Desc, F, NONE};
use fv_mind_lab::habits::run::Habit;
use fv_mind_lab::habits::{card, english, kit};
use fv_mind_lab::people::grow;

fn s1f() -> Vec<Desc> { kit::S1F.iter().map(|s| kit::load(s)).collect() }
fn grown_examples() -> Vec<Desc> { (0..grow::CONCEPT.len()).flat_map(|d| (0..6).map(move |k| lang::parse(&grow::desc_text(d, k, 120 + 15 * k as i32)).unwrap())).collect() }

/// The felt forms parse, round-trip and check; an old habit's bytes are as before.
#[test]
fn felt_forms_round_trip() {
    for d in s1f().into_iter().chain(grown_examples()) {
        assert_eq!(lang::parse(&d.to_string()).unwrap(), d, "text round trip: {}", d.name);
        assert_eq!(Desc::decode(&d.encode()).unwrap(), d, "binary round trip: {}", d.name);
    }
    for (a, b) in kit::S1.iter().zip(kit::S1F.iter()) { let (a, b) = (kit::load(a), kit::load(b)); assert_eq!(a.name, b.name); assert_ne!(a.digest(), b.digest()); }
    for bad in [
        r#"(habit "x" (when all hunger) (slot a (key place) last tick 4) (ask (near a place (walk 0) 1)))"#,
        r#"(habit "x" (when all hunger) (slot a (key place) last tick 4) (ask (near a place (cells 5) 1)))"#,
        r#"(habit "x" (when all hunger) (slot a (key place) last tick 4) (ask (val (walk who place))))"#,
        r#"(habit "x" (when all hunger) (slot a (key place) last tick 4) (ask (val (since who))))"#,
        // (Review L5: one error a case.)
        r#"(habit "x" (when all hunger) (slot a (key place) last tick 4) (ask (near a place (walk 20) 1)) (expect did eat (hours 2)))"#,
        r#"(habit "x" (when all hunger) (slot a (key place) last tick 4) (ask (near a place (walk 20) 1)) (expect did eat (minutes)))"#,
    ] { assert!(lang::parse(bad).is_err(), "should refuse: {bad}"); }
}

/// 12.9: no felt habit's English or card speaks of cells or ticks; the conversions are exact at
/// one cell a tick, so S1's felt habits answer as the old ones do.
#[test]
fn felt_english_has_no_cells_or_ticks() {
    let all: Vec<Desc> = s1f().into_iter().chain(grown_examples()).collect();
    let env: Vec<&Desc> = all.iter().collect();
    for d in &all {
        let st = english::statements(d);
        for s in &st {
            println!("{}: {s}", d.name);
            for w in ["cell", "tick"] { assert!(!s.contains(w), "{}: '{w}' in {s}", d.name); }
        }
        // (Review L5: the whole card, the description included.)
        let c = card::card(d, &env, None);
        for w in [" cells", " ticks", "cell ", "ticks "] { assert!(!c.contains(w), "{}: '{w}' on the card", d.name); }
    }
    assert_eq!(felt::walk_min(20, felt::PACE_ONE), 80);
    assert_eq!(felt::cells(80, felt::PACE_ONE), 20);
    assert_eq!(felt::ticks(480), 120);
    let fed = english::statements(&kit::load(kit::FED_NEARBY_F));
    assert_eq!(fed[3], "Then I think of the place within about an hour and a half's walk of here where I last ate (as strongly as 1000 at most).");
    assert_eq!(fed[4], "I expect to eat there within half a day. If I get there and it doesn't happen, I'm surprised, and this habit weakens.");
    let g = english::statements(&lang::parse(&grow::desc_text(0, 1, 120)).unwrap());
    for s in &g { println!("{s}"); }
    assert_eq!(g[0], "When I'm hungry and it's morning:");
    assert_eq!(g[1], "I remember \u{201c}ate\u{201d}: the place where I last ate in the morning, and when.");
    assert_eq!(g[2], "Whenever I eat in the morning, I note the place in \u{201c}ate\u{201d}.");
    assert_eq!(g[3], "Then I think of where I last ate in the morning (as strongly as 800 at most).");
    assert_eq!(g[4], "I expect to eat there within a couple of hours. If I get there and it doesn't happen, I'm surprised, and this habit weakens.");
    // (Review C, L3) a decision stays in the belief.
    let wi = english::statements(&kit::load(kit::WHERE_IS_F));
    assert!(wi.iter().any(|x| x.starts_with("So I believe") && x.contains("if I last saw them less than a few hours ago")), "{wi:?}");
    // Stage C (12.10): what the habit amounts to, as the person's belief.
    assert_eq!(g[5], "So I believe that when I'm hungry and it's morning, where I last ate in the morning will feed me.");
}

/// The felt habits answer exactly as S1's own, on random records and a random map (one cell a
/// tick), and stay within their static bounds.
#[test]
fn felt_s1_answers_as_s1() {
    let (old, new): (Vec<Desc>, Vec<Desc>) = (kit::S1.iter().map(|s| kit::load(s)).collect(), s1f());
    let (eo, en): (Vec<&Desc>, Vec<&Desc>) = (old.iter().collect(), new.iter().collect());
    let mut ho: Vec<Habit> = old.iter().map(|d| Habit::from(d.clone())).collect();
    let mut hn: Vec<Habit> = new.iter().map(|d| Habit::from(d.clone())).collect();
    let geo: Vec<(i32, i32)> = (0..80).map(|k| (fv_mind_lab::rng::hash(3, k, 0, 1) % 64, fv_mind_lab::rng::hash(3, k, 1, 1) % 40)).map(|(x, y)| (x as i32, y as i32)).collect();
    let r = |k: u64, s: u64, m: u64| (fv_mind_lab::rng::hash(11, k, s, 2) % m) as i32;
    for k in 0..4000u64 {
        let rec = rec_of(&[(F::Kind, 1 + r(k, 0, 6)), (F::Act, 1 + r(k, 1, 3)), (F::Who, r(k, 2, 30)), (F::Place, r(k, 3, 80)), (F::Next, r(k, 4, 80)), (F::Goal, r(k, 5, 80)), (F::Tick, k as i32)]);
        for h in 0..ho.len() { ho[h].observe(&rec, 10_000).unwrap(); hn[h].observe(&rec, 10_000).unwrap(); }
        let q = rec_of(&[(F::Who, r(k, 6, 30)), (F::Place, if k % 7 == 0 { NONE } else { r(k, 7, 80) }), (F::Tick, k as i32 + r(k, 8, 120))]);
        for h in 0..ho.len() {
            let bn = cost::bound(&new[h], &en);
            let (a, _) = ho[h].query_mapped("", &q, cost::bound(&old[h], &eo).ask, &ho, &geo);
            let (b, used) = hn[h].query_paced("", &q, bn.ask, &hn, &geo, felt::PACE_ONE);
            assert_eq!(a, b, "{} answers differently", new[h].name);
            assert!(used <= bn.ask);
        }
    }
}

/// The grower's integer test: above the null only with enough repeats, and only when the
/// context predicts the place beyond its base rate.
#[test]
fn grower_test_is_above_the_null_only_when_context_decides() {
    // All of the place's 20 good outcomes fell in a context holding a sixth of the choices.
    assert!(grow::significant(20, 20, 100, 600).is_some());
    // Spread as the context is: not above the null.
    assert!(grow::significant(4, 24, 100, 600).is_none());
    assert!(grow::significant(5, 30, 100, 600).is_none());
    // Too few repeats, however concentrated.
    assert!(grow::significant(4, 4, 10, 600).is_none());
}

use fv_mind_lab::hashes::habits_s3_runs;
use fv_mind_lab::village::runs::{run, run_with, Setup};
use fv_mind_lab::village::year::{run_measured, YearSetup};

// Moved deliberately after the independent review: the grower's first test is z ≥ 4 (H1), a faded
// link out gives no strength (L2), warmth is credited from the sensed part of the day (L1), and a
// grown habit's replay carries the night's time (L5). The third run is now 14 days of seed 2 (with
// z ≥ 4 nothing grows in 8 days of seed 5). Was 0x43881b908d71f677 (seed 5, 8 days),
// 0x3c3d7466a341d15a, 0x9c96a48bddb22a82; the first two did not move.
// (Review C, L6: which change moved which.) Third (rhythms, grown, seed 2, 14 days; was seed 5, 8
// days): z ≥ 4, the sensed-darkness credit and the replay's tick; the run changed too, as nothing
// grows in 8 days at z ≥ 4. Fourth (grown and S1's, standing in) and fifth (the year's start): z ≥ 4,
// L2's strength for a faded link, and L1's sensed darkness. The first two did not move.
// The sixth (stage C) moved once after review C: dozers aren't met at the fire (L7), and a faded
// link is remade weak to relearn (H1). Was 0x47afd87e4354fd8a.
// Stage D added the last two (every stage D switch off by default: the first six did not move).
// Both moved after review D (they run with `stored`, `judged` and `seeds` on): judged checks are no
// longer fluency evidence and "came to me" means their own move or speech to me (H2, M1); stored
// links are kept at the source and a waking counts only when the habit fires (M4); the seeds'
// drift paces are seeded (M5). Were 0xc9fc4ee6d47fd230, 0x71763a405d80df60 (and before the
// seeded starting levels, 0x49929a622836ae8a, 0xe5a46f5845124bac).
// Stage E added the last two (its switches off by default: the first eight did not move). Both
// moved after review E: imagining no longer stops at a glance (M1), social drift forgets where it
// last saw people each night (H2), and the distance check keeps its log (M4). Were
// 0x1b36a4855aafdab7, 0x68ca03f882c902ad.
const PINNED: [u64; 10] = [0x26e24171d3bb6f1e, 0x90090eefa9b793f3, 0x61cbd8ea7fa00d36, 0xaff29848d693803e, 0xcde97a89b4cb5894, 0x90fd1c003fc27f1d, 0x7419d44010b49de3, 0x2079afe8697db13a, 0xb9ad0083fe10d765, 0x7731fcb8d9443c5b];

#[test]
fn habits_s3_runs_give_identical_pinned_hashes() {
    let (a, b) = (habits_s3_runs(), habits_s3_runs());
    for (n, x) in &a { println!("{x:#018x}  {n}"); }
    assert_eq!(a, b);
    assert_eq!(a.iter().map(|x| x.1).collect::<Vec<_>>(), PINNED, "a pinned hash moved: behaviour changed");
}

#[test]
fn habits_s3_same_hash_on_any_thread_count_and_any_order() {
    let n = 12;
    let fwd: Vec<usize> = (0..n).collect();
    let rev: Vec<usize> = (0..n).rev().collect();
    let mut shuf = fwd.clone();
    for i in (1..n).rev() { let j = (fv_mind_lab::rng::hash(19, i as u64, 0, 0x5f) % (i as u64 + 1)) as usize; shuf.swap(i, j); }
    // (Review H1: with z ≥ 4 little grows in a short run; this one grows one habit in 14 days.)
    let mut s = Setup::new(2, n, 14); s.apply_mode("s5+once+sight+rh+grow+hb2+skip");
    let (r0, v0) = run(&s, 1, None);
    let grown: usize = v0.folk.iter().filter_map(|p| p.s5().and_then(|x| x.big.as_ref())).map(|b| b.origin.iter().filter(|o| o.grown).count()).sum();
    println!("grown habits in 14 days: {grown}");
    assert!(grown > 0, "nothing grew: the run doesn't test growing");
    for t in [1, 2, 4, 8] { for (name, o) in [("in order", &fwd), ("reversed", &rev), ("shuffled", &shuf)] {
        let h = run(&s, t, Some(o)).0.hash;
        println!("{t} thread(s), minds {name}: {h:#018x}");
        assert_eq!(h, r0.hash);
    } }
    let mut y = YearSetup::new(6, 3); y.apply_mode("s5+once+sight+rh+grow+hb2+n4");
    let yr = run_measured(&y, 1, None, false).0.hash;
    let yrev: Vec<usize> = (0..12).rev().collect();
    for t in [2, 4] { assert_eq!(run_measured(&y, t, Some(&yrev), false).0.hash, yr); }
    // Stage E: its switches, on any thread count and mind order.
    let mut s = Setup::new(2, n, 6); s.apply_mode("s5+once+sight+rh0+cons+free+grow+clear+distance+clock+seeds+mimic");
    let r0 = run(&s, 1, None).0.hash;
    for t in [2, 4, 8] { for o in [&fwd, &rev, &shuf] { assert_eq!(run(&s, t, Some(o)).0.hash, r0, "stage E: {t} threads"); } }
    // Stage D: all four switches, on any thread count and mind order.
    let mut s = Setup::new(2, n, 6); s.apply_mode("s5+once+sight+rh0+cons+free+grow+settle+stored+judged+seeds");
    let r0 = run(&s, 1, None).0.hash;
    for t in [2, 4, 8] { for o in [&fwd, &rev, &shuf] { assert_eq!(run(&s, t, Some(o)).0.hash, r0, "stage D: {t} threads"); } }
    // Each new switch is in the hash.
    let h = |m: &str| { let mut s = Setup::new(5, n, 3); s.apply_mode(m); run(&s, 1, None).0.hash };
    let base = h("s5+once+sight");
    let mut seen = vec![base];
    for m in ["hb2", "rh", "rh+grow", "hb2+ctell", "hb2+skip", "rh+grow+hb2", "rh+grownull", "rh0", "rh0+free+grow", "rh0+cons", "rh0+cons+free+grow", "rh0+cons+free+grow+settle", "rh0+cons+free+grow+settle2", "rh0+cons+free+grow+stored", "rh0+cons+free+grow+judged", "rh0+cons+free+grow+seeds", "rh0+cons+free+grow+clear", "rh0+cons+free+grow+distance", "rh0+cons+free+grow+clock", "rh0+cons+free+grow+seeds+mimic", "rh0+cons+free+grow+clockall", "rh0+cons+free+grow+mimicnull"] { let x = h(&format!("s5+once+sight+{m}")); assert!(!seen.contains(&x), "{m} is not in the hash"); seen.push(x); }
}

/// With rhythms on, recording chains still changes no choice (the lives are tick for tick the same).
#[test]
fn recording_chains_with_rhythms_changes_no_choice() {
    for seed in 1..=2 {
        let lives = |mode: &str| {
            let mut s = Setup::new(seed, 14, 4); s.apply_mode(mode);
            let mut where_: Vec<(i32, i32)> = vec![];
            let (_, v) = run_with(&s, 1, None, &mut |v, _| { for q in &v.w.people { where_.push((q.x, q.y)); } });
            (where_, v.folk.iter().map(|p| p.m.state_hash()).fold(0u64, |a, x| a.rotate_left(7) ^ x))
        };
        assert_eq!(lives("s5+once+sight+rh"), lives("s5+once+sight+rh+chains"), "seed {seed}");
    }
}

/// A grown habit is an ordinary habit node: its English, card and bound come from the language,
/// its strength is its link out to the place it pushes, and every grown place in a short run is
/// one the mind knows.
#[test]
fn grown_habits_are_ordinary_habit_nodes() {
    let mut s = Setup::new(2, 12, 14); s.apply_mode("s5+once+sight+rh+grow");
    let (_, v) = run(&s, 1, None);
    let mut k = 0;
    for p in &v.folk {
        let Some(b) = p.s5().and_then(|x| x.big.as_ref()) else { continue };
        let env: Vec<&Desc> = b.habits.iter().map(|h| &*h.desc).collect();
        for h in 0..b.habits.len() {
            let o = b.origin[h];
            assert!(o.grown);
            let d = &b.habits[h].desc;
            assert_eq!(lang::parse(&d.to_string()).unwrap(), **d);
            assert!(english::statements(d).iter().all(|s| !s.contains("tick") && !s.contains("cell")));
            assert!(card::card(d, &env, None).contains("Decisions"));
            assert!(p.m.place_learnt(o.target as usize));
            assert!(cost::bound(d, &env).ask <= 16, "{}: ask bound {}", d.name, cost::bound(d, &env).ask);
            println!("person {}: {} ({} good of {}; strength {})", p.i, d.name, o.good, o.n, p.hb_strength(h));
            k += 1;
        }
    }
    assert!(k > 0);
}

/// Stage C (12.14): consequences others perceive. Smelling someone dirty cools warmth towards
/// them; sitting at the evening fire together warms it; both happen in a short village, and the
/// stage-C switches leave the run deterministic across threads.
#[test]
fn stage_c_consequences_happen_and_are_deterministic() {
    let mut s = Setup::new(2, 12, 14); s.apply_mode("s5+once+sight+rh0+cons+free+grow");
    let (r1, v) = run(&s, 1, None);
    let (smelt, fire): (u32, u32) = v.folk.iter().filter_map(|p| p.s5().and_then(|x| x.cons.as_ref())).fold((0, 0), |a, c| (a.0 + c.smelt, a.1 + c.met_at_fire));
    let missed: u32 = v.folk.iter().filter_map(|p| p.s5().and_then(|x| x.cons.as_ref())).map(|c| c.missed).sum();
    println!("smelt {smelt}, met at the fire {fire}, missed {missed}");
    assert!(smelt > 0 && fire > 0 && missed > 0);
    // (Review C, L6) the direction: smelling someone dirty lowers my warmth towards them.
    let mut s2 = Setup::new(3, 12, 1); s2.apply_mode("s5+once+sight+rh0+cons");
    let mut v2 = fv_mind_lab::village::runs::build(&s2);
    let mut sense = v2.w.sense(0, false);
    sense.smell = vec![(fv_mind_lab::people::world::person_id(1), 600)];
    let before = v2.folk[0].warmth(1);
    let w = v2.w.clone();
    v2.folk[0].rh_consequences(&sense, &w);
    let after = v2.folk[0].warmth(1);
    println!("warmth towards a dirty neighbour: {before} → {after}");
    assert!(after < before);
    for t in [2, 4] { let rev: Vec<usize> = (0..12).rev().collect(); assert_eq!(run(&s, t, Some(&rev)).0.hash, r1.hash); }
}

/// Stage D (12.15): every place a mind knows is said in words, never by a number, and every grown
/// habit's belief and card say no raw place number.
#[test]
fn places_are_said_in_words() {
    let mut s = Setup::new(2, 12, 14); s.apply_mode("s5+once+sight+rh0+cons+free+grow");
    let (_, v) = run(&s, 1, None);
    let mut said = std::collections::BTreeSet::new();
    let (mut dup, mut learnt) = (0, 0);
    for p in &v.folk {
        let mut mine = std::collections::BTreeMap::new();
        for pi in 0..p.m.place_nodes.len() {
            let w = p.place_words(pi);
            assert!(!w.chars().any(|c| c.is_ascii_digit()), "person {}: {w}", p.i);
            if p.m.place_learnt(pi) { learnt += 1; *mine.entry(w.clone()).or_insert(0) += 1; }
            said.insert(w);
        }
        // (Review D, L4) a mind's learnt places read apart.
        dup += mine.values().filter(|&&k| k > 1).map(|k| k - 1).sum::<usize>();
        let Some(b) = p.s5().and_then(|x| x.big.as_ref()) else { continue };
        for h in 0..b.habits.len() {
            let o = b.origin[h];
            if !o.grown || o.target < 0 { continue; }
            let belief = p.belief_words(o.drive as usize, o.tod as usize, o.target as usize);
            let live = card::Live { belief: belief.clone(), ..Default::default() };
            let c = card::card(&b.habits[h].desc, &[&*b.habits[h].desc], Some(&live));
            let text = c.split("<details>").next().unwrap();
            // No raw place number anywhere on the card: "place 8", "bush 3".
            for w in ["place ", "bush "] { for (i, _) in text.match_indices(w) { assert!(!text[i + w.len()..].starts_with(|c: char| c.is_ascii_digit()), "a raw place number on the card: {belief}"); } }
            assert!(!belief.chars().any(|ch| ch.is_ascii_digit()), "{belief}");
            println!("{belief}");
        }
    }
    println!("{} different place phrases, e.g. {:?}; {dup} of {learnt} learnt places read as another of the same mind's", said.len(), said.iter().take(8).collect::<Vec<_>>());
    assert!(dup * 50 <= learnt, "places not told apart: {dup} of {learnt}");
}

/// Stage D (12.16): a think ends once its choice has settled. With `settle` every person reads fewer
/// links (the same number of thinks), and off, nothing moves (the pins above).
#[test]
fn settled_thinks_read_fewer_links() {
    let reads = |m: &str| { let mut s = Setup::new(2, 12, 6); s.apply_mode(m); let (r, _) = run(&s, 1, None); (r.visits, r.pthinks.iter().sum::<u32>()) };
    let (off, t0) = reads("s5+once+sight+rh0+cons+free");
    let (on, t1) = reads("s5+once+sight+rh0+cons+free+settle");
    println!("link reads: {off} every hop, {on} ending once settled ({} per mille); thinks {t0} and {t1}", on * 1000 / off.max(1));
    assert_eq!(t0, t1, "settling changes how long a think is, not how often");
    assert!(on < off * 9 / 10, "settling saved less than a tenth");
}

/// Stage D (12.20): habits stored, not weakened. Nights leave a habit's links out as they were
/// (only kept and broken predictions move them); disuse fades its access; a dormant habit's links
/// are still there.
#[test]
fn stored_habits_keep_their_links() {
    use fv_mind_lab::store::Store;
    let mut s = Setup::new(2, 12, 14); s.apply_mode("s5+once+sight+rh0+cons+free+grow+stored");
    let (_, v) = run(&s, 1, None);
    let mut k = 0;
    for p in &v.folk {
        let Some(b) = p.s5().and_then(|x| x.big.as_ref()) else { continue };
        assert_eq!(b.access.len(), b.habits.len());
        for h in 0..b.habits.len() {
            let x = b.stats[h];
            let a = b.access[h];
            assert!((0..=1000).contains(&a));
            // Never fired: only faded, from where it started.
            if x.fired == 0 { assert!(a < fv_mind_lab::people::bighabit::ACCESS_START); }
            // Its links out are all there; with nothing kept or broken, at the founding strength.
            for &u in &b.from[h] { assert!(p.m.store.find(b.node[h], u, fv_mind_lab::graph::lt::ASSOC).is_some(), "a stored habit lost a link"); }
            if x.kept == 0 && x.broken == 0 && b.from[h].len() == 1 { assert_eq!(p.hb_stored_strength(h), fv_mind_lab::people::grow::GROWN_START); }
            assert_eq!(x.relearned, 0);
            k += 1;
        }
    }
    assert!(k > 0, "nothing grew");
}

/// Stage D (12.17, 12.19): feeling judged is checked as predictions about others, and each
/// person's seeds start apart and drift.
#[test]
fn judged_and_seeds_happen() {
    let mut s = Setup::new(2, 12, 10); s.apply_mode("s5+once+sight+rh0+cons+free+grow+judged+seeds");
    let (_, v) = run(&s, 1, None);
    let j: Vec<_> = v.folk.iter().filter_map(|p| p.s5().and_then(|x| x.judged.as_deref())).collect();
    let (ck, cb) = (j.iter().map(|x| x.close_kept).sum::<u32>(), j.iter().map(|x| x.close_broken).sum::<u32>());
    println!("closeness checks: {ck} kept, {cb} broken");
    assert!(ck + cb > 0);
    let sd: Vec<_> = v.folk.iter().filter_map(|p| p.s5().and_then(|x| x.seeds.as_deref())).collect();
    assert_eq!(sd.len(), 12);
    assert!(sd.iter().any(|x| x.start[0] != sd[0].start[0]), "seeds don't differ");
    assert!(sd.iter().any(|x| x.fire != x.start[0] || x.smell != x.start[1]), "no seed drifted");
    for x in &sd { assert!((250..=1750).contains(&x.fire) && (250..=1750).contains(&x.smell)); }
}

/// Stage E (12.21): with `clear`, most choices are acted on after a glance (one hop), the rest
/// thought through; thinking falls; and each person's threshold is their own and drifts.
#[test]
fn clear_choices_are_acted_on_without_thinking() {
    let reads = |m: &str| { let mut s = Setup::new(2, 12, 6); s.apply_mode(m); run(&s, 1, None) };
    let (off, _) = reads("s5+once+sight+rh0+cons+free+grow");
    let (on, v) = reads("s5+once+sight+rh0+cons+free+grow+clear");
    let c: Vec<_> = v.folk.iter().filter_map(|p| p.s5().and_then(|x| x.clear.as_deref())).collect();
    let (t, k) = (c.iter().map(|x| x.thinks).sum::<u32>(), c.iter().map(|x| x.skips).sum::<u32>());
    println!("acted on a glance: {k} of {t}; link reads {} against {}", on.visits, off.visits);
    assert!(k * 2 > t && k < t, "the rule doesn't choose");
    assert!(on.visits < off.visits * 8 / 10);
    assert!(c.iter().any(|x| x.start != c[0].start) && c.iter().any(|x| x.margin != x.start));
}

/// Stage E (12.22, 12.23, 12.24): kept-at-a-distance checks run against each person's own history,
/// body clocks shift some people's sleep pressure into the day, and observed reactions are seen.
#[test]
fn distance_clock_and_mimic_happen() {
    let mut s = Setup::new(2, 12, 14); s.apply_mode("s5+once+sight+rh0+cons+free+grow+distance+clock+seeds+mimic");
    let (_, v) = run(&s, 1, None);
    let s5: Vec<_> = v.folk.iter().filter_map(|p| p.s5()).collect();
    let checks: u32 = s5.iter().filter_map(|x| x.distance.as_ref()).map(|d| d.checks).sum();
    let shifted = s5.iter().filter_map(|x| x.clock.as_ref()).filter(|c| c.start > 0).count();
    let seen: u32 = s5.iter().filter_map(|x| x.mimic.as_ref()).map(|m| m.seen_averse + m.seen_tolerant).sum();
    println!("distance checks {checks}; clocks shifted {shifted} of 12; reactions seen {seen}");
    assert!(checks > 0 && shifted > 0 && seen > 0);
}
