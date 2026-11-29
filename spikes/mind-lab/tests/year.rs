//! Round 2, stage 6: a year in three villages, and stage 5's two leak fixes. Determinism (pinned,
//! threads and orders; native against wasm32 is in determinism.rs, which runs `hashes::year_runs`),
//! the seasons, the fixes, and what the year's world founds and scripts. The many-seed numbers
//! are made by `--example year_study`.
//! `cargo test --release --test year -- --nocapture`
use fv_mind_lab::hashes::year_runs;
use fv_mind_lab::people::api::{light_at, tod_of, NIGHT_TOD};
use fv_mind_lab::people::scenarios::{DAY, DUSK, NIGHT};
use fv_mind_lab::people::seasons::{self, Seasons};
use fv_mind_lab::people::world::{Event, Kind, World, SPRING, STREAM};
use fv_mind_lab::village::runs::{self, Setup, UNSEEN};
use fv_mind_lab::village::year::{self, region_of, run_measured, YearSetup, VID, VILLAGES};

// (The two year pins moved once, deliberately, after review: the villages now sit in a row so each
// lives nearest its own water, and villagers know stage 5's share of their bushes.)
const PINNED: [u64; 3] = [0x6950b0662d761baa, 0x97315bf3e5e3d750, 0x005bbba67f675ce3];

#[test]
fn year_runs_give_identical_pinned_hashes() {
    let (a, b) = (year_runs(), year_runs());
    for (n, x) in &a { println!("{x:#018x}  {n}"); }
    assert_eq!(a, b);
    assert_eq!(a.iter().map(|x| x.1).collect::<Vec<_>>(), PINNED, "a pinned hash moved: behaviour changed");
}

#[test]
fn year_same_hash_on_any_thread_count_and_any_order() {
    let mut s = YearSetup::new(5, 3); s.apply_mode("s5+n5");
    let n = 15;
    let fwd: Vec<usize> = (0..n).collect();
    let rev: Vec<usize> = (0..n).rev().collect();
    let mut shuf = fwd.clone();
    for i in (1..n).rev() { let j = (fv_mind_lab::rng::hash(13, i as u64, 0, 0x5f) % (i as u64 + 1)) as usize; shuf.swap(i, j); }
    let reference = run_measured(&s, 1, None, false).0.hash;
    for t in [1, 2, 4, 8] { for (name, o) in [("in order", &fwd), ("reversed", &rev), ("shuffled", &shuf)] {
        let h = run_measured(&s, t, Some(o), false).0.hash;
        println!("{t} thread(s), minds {name}: {h:#018x}");
        assert_eq!(h, reference);
    } }
    // Measuring never changes the run.
    assert_eq!(year::run(&s, 1, None).0.hash, reference);
}

/// Leak fix 1: the body's sleepiness from the light it senses equals the old one from the
/// clock's dusk flag, tick for tick, at stage 5's light (so the fix moves nothing there).
#[test]
fn sleepiness_from_the_light_matches_the_dusk_flag_at_stage_5s_light() {
    let mut w = World::valley(3);
    for d in 0..3 { w.script.push((d * DAY + DUSK, Event::Dusk)); w.script.push((d * DAY + NIGHT, Event::Night)); }
    w.light_drowsy = true;
    let mut rising = 0;
    for _ in 0..3 * DAY {
        w.pre_step();
        let old = if w.people[0].asleep { 0 } else { w.drowsy() };
        assert_eq!(w.drowsy_of(0), old, "tick {}", w.tick);
        if old > 0 { rising += 1; }
        w.post_step(&vec![Default::default(); w.people.len()]);
    }
    assert_eq!(rising, 3 * (NIGHT - DUSK) as i32);
}

/// Leak fix 1 alone moves no mind in stage 5's village (every person's state is identical).
#[test]
fn the_light_fix_moves_no_mind_without_a_newcomer() {
    let run = |m: &str| { let mut s = Setup::new(4, 8, 3); s.apply_mode(m); runs::run(&s, 1, None).1 };
    let (a, b) = (run("s5"), run("s5+fix"));
    for (p, q) in a.folk.iter().zip(&b.folk) { assert_eq!(p.state_hash(), q.state_hash()); }
    assert!(b.w.light_drowsy && !a.w.light_drowsy);
}

/// Leak fix 2: a newcomer and the villagers are founded not knowing where each other are. Without
/// the fix the stranger's founding held the locals' true starting places (stage 5's review 6).
#[test]
fn the_fixed_stranger_does_not_know_where_the_locals_are() {
    let build = |m: &str| { let mut s = Setup::new(2, 10, 1); s.apply_mode(m); runs::build(&s) };
    let (old, new) = (build("s5+stranger"), build("s5+stranger+fix"));
    let k = 9;
    let xy = |v: &fv_mind_lab::people::sim::Valley, i: usize, j: usize| v.folk[i].m.store.anchor(v.folk[i].pnode[j]).unwrap().xy();
    use fv_mind_lab::store::Store;
    let mut leaked = 0;
    for j in 0..k {
        if xy(&old, k, j) == (old.w.people[j].x, old.w.people[j].y) { leaked += 1; }
        assert_eq!(xy(&new, k, j), (UNSEEN as i32, UNSEEN as i32));
        assert_eq!(xy(&new, j, k), (UNSEEN as i32, UNSEEN as i32));
    }
    assert_eq!(leaked, k, "the unfixed stranger knew every local's starting place");
    // Locals still know where each other started (founding: they live together).
    assert_eq!(xy(&new, 0, 1), (new.w.people[1].x, new.w.people[1].y));
}

#[test]
fn the_seasons_change_the_light_and_the_fruit() {
    assert_eq!(seasons::daylight(seasons::MIDSUMMER), 280);
    assert_eq!(seasons::daylight(seasons::MIDSUMMER + 183), 200);
    assert_eq!(seasons::daylight(0), 240);
    let s = Seasons { bushes: vec![(20, 0), (21, 15)] };
    // Noon is bright all year; before sunrise and after sunset it is night.
    for d in [0u32, 91, 182, 274] {
        let (r, ss) = seasons::sun(d);
        let at = |t: i32| s.light(d * DAY + t as u32);
        assert!(at(seasons::NOON).level >= 900, "day {d}");
        if r > 0 { assert_eq!(tod_of(at(r - 1)), NIGHT_TOD); }
        assert_eq!(tod_of(at(ss)), NIGHT_TOD);
        assert!(!at(ss - 1).east && at(r).east);
    }
    // Midwinter's evening sleepiness sets in 34 ticks before midsummer's (sunset: 40).
    let dusk = |d: u32| (0..DAY as i32).find(|&t| { let l = s.light(d * DAY + t as u32); !l.east && l.level < fv_mind_lab::people::world::DIM }).unwrap();
    println!("evening at midsummer {}, midwinter {}, equinox {}", dusk(seasons::MIDSUMMER), dusk(seasons::MIDSUMMER + 183), dusk(0));
    assert_eq!(dusk(seasons::MIDSUMMER) - dusk(seasons::MIDSUMMER + 183), 34);
    // At the equinox the evening falls as at stage 5's light, 20 ticks of dawn aside.
    assert!(light_at(240).level < fv_mind_lab::people::world::DIM);
    // Fruit by season, a bush early by 15 days turning first.
    assert_eq!(s.fruit(20, 10), seasons::FRUIT[0]);
    assert_eq!(s.fruit(20, 100), seasons::FRUIT[1]);
    assert_eq!(s.fruit(20, 300), seasons::FRUIT[3]);
    assert_eq!(s.fruit(21, 80), seasons::FRUIT[1]);
    assert_eq!(s.fruit(20, 80), seasons::FRUIT[0]);
}

#[test]
fn springs_dry_and_fill_again() {
    let mut w = World::valley(1);
    let id = SPRING;
    w.script.push((5, Event::DryWater { id })); w.script.push((9, Event::Refill { id }));
    let wet = |w: &World| w.things.iter().any(|t| t.id == id && t.alive);
    let hollow = |w: &World| w.things.iter().any(|t| t.alive && t.kind == Kind::DryFresh);
    for _ in 0..12 {
        w.pre_step();
        match w.tick { 0..=4 => assert!(wet(&w) && !hollow(&w)), 5..=8 => assert!(!wet(&w) && hollow(&w)), _ => assert!(wet(&w) && !hollow(&w)) }
        w.post_step(&vec![Default::default(); w.people.len()]);
    }
}

/// What the year founds and scripts: no person is placed, led, told or made hungry after the
/// start; only nights and the seasons' water are scripted. Each village has its own things under
/// the same words; other villagers are people nobody has met.
#[test]
fn the_year_scripts_only_the_world() {
    let mut s = YearSetup::new(9, 600); s.apply_mode("s5+n4");
    let (v, info) = year::build(&s);
    for (_, e) in &v.w.script { assert!(matches!(e, Event::Night | Event::DryWater { .. } | Event::Refill { .. } | Event::AgeAt { .. }), "{e:?}"); }
    // Two years: each spring dries and fills twice.
    assert_eq!(v.w.script.iter().filter(|x| matches!(x.1, Event::DryWater { .. })).count(), 2 * VILLAGES);
    assert_eq!(v.w.script.iter().filter(|x| matches!(x.1, Event::Refill { .. })).count(), 2 * VILLAGES);
    for (i, p) in v.folk.iter().enumerate() {
        let k = info.village[i];
        use fv_mind_lab::store::Store;
        // Its own camp and stream (if it knows it), under stage 5's words, in its own valley.
        let camp = p.lex_place(fv_mind_lab::people::world::CAMP).unwrap();
        let (x, y) = p.m.store.anchor(camp).unwrap().xy();
        assert_eq!(region_of(x, y), Some(k));
        if let Some(sn) = p.lex_place(STREAM) { let (x, y) = p.m.store.anchor(sn).unwrap().xy(); assert_eq!(region_of(x, y), Some(k)); }
        // Water and bushes it knows are things of the world (their world ids).
        for (q, &(id, _)) in p.m.entity_nodes.iter().enumerate() {
            if p.m.entity_kinds[q] == Kind::Water.k() || p.m.entity_kinds[q] == Kind::Berry.k() { assert!(v.w.things.iter().any(|t| t.id == id), "{id}"); }
        }
        for j in 0..v.folk.len() {
            if j == i { continue; }
            let a = p.m.store.anchor(p.pnode[j]).unwrap().xy();
            if info.village[j] != k { assert_eq!(a, (UNSEEN as i32, UNSEEN as i32)); assert_eq!(p.warmth(j), 0); assert_eq!(p.trust(j), 500); }
            else { assert_eq!(a, (v.w.people[j].x, v.w.people[j].y)); }
        }
        assert_eq!(p.hunt.as_ref().unwrap().deer(), fv_mind_lab::people::world::DEER_ID + k as u32);
    }
    // Village k's things carry k·VID; every one lies in its own valley.
    for t in &v.w.things { assert_eq!(region_of(t.x, t.y), Some((t.id / VID) as usize), "{}", t.name); }
}

/// Habits stay buildable in the year (off in every study run: stage 5 found them 4 times the cost
/// for no measured change).
#[test]
fn habits_still_run_in_the_year() {
    let mut s = YearSetup::new(3, 2); s.apply_mode("s5+n3+habits");
    let (_, v, _) = run_measured(&s, 1, None, false);
    assert!(v.folk.iter().all(|p| p.s5().unwrap().belt.is_some()));
}

/// (Review) Each village's own stream, spring and camp are nearer its camp than any other
/// village's, in every seed (a first layout, a mirrored triangle, put a neighbour's stream nearer
/// for two villages).
#[test]
fn each_village_lives_nearest_its_own_water() {
    use fv_mind_lab::people::world::{d2, CAMP};
    for seed in 1..=60u64 {
        let mut s = YearSetup::new(seed, 1); s.apply_mode("s5+n4");
        let (v, info) = year::build(&s);
        for k in 0..VILLAGES {
            let c = info.camps[k];
            for base in [STREAM, SPRING, CAMP] {
                let own = v.w.things.iter().find(|t| t.id == base + k as u32 * VID).unwrap();
                for g in (0..VILLAGES).filter(|&g| g != k) {
                    let other = v.w.things.iter().find(|t| t.id == base + g as u32 * VID).unwrap();
                    assert!(d2(c.0, c.1, own.x, own.y) < d2(c.0, c.1, other.x, other.y), "seed {seed}: village {k}'s {} is nearer village {g}'s", own.name);
                }
            }
        }
    }
}

/// (Review) Determinism past the springs drying and filling: 9 people for 240 days, one hash on
/// 1 and 4 threads, minds in order and reversed.
#[test]
fn a_long_year_is_deterministic() {
    let mut s = YearSetup::new(4, 240); s.apply_mode("s5+n3");
    let rev: Vec<usize> = (0..9).rev().collect();
    let a = run_measured(&s, 1, None, false).0.hash;
    let b = run_measured(&s, 4, Some(&rev), false).0.hash;
    println!("240 days: {a:#018x}");
    assert_eq!(a, b);
    assert_eq!(a, LONG_PIN, "the long year's pinned hash moved");
}
const LONG_PIN: u64 = 0xd26cd51774b671ce;
