//! `Config::sight_empty` (`sightempty`; store `research/mind-lab/thirst-d5-trace.md`): two
//! villagers died of thirst on day 5 because their minds placed the stream cells off, they walked
//! to that spot in the dark, saw nothing, and noted it empty by its believed centre; then
//! `empty_fade`'s doubt cut the thirst floor to 55 against food's 1,748.
//! - (a) **Empty is judged by what the body can see from where it stands.** A look that covers none
//!   of the spot is "not found here" and notes nothing; a dim look counts for less than a daylight
//!   one; water (a villager) and food (the fox) alike.
//! - (b) **Doubt lowers the place, never the need.** With every known source doubted, the need's
//!   floor grows with the need, and goes to a search round the least doubtful source.
//!
//! `cargo test --release --test sight_empty -- --nocapture`. `FV_SIGHTEMPTY_OFF=1` runs every test
//! with the part off: each then fails at its "on" assertion.

use fv_mind_lab::fox::scenarios::SEED;
use fv_mind_lab::fox::sim::Sim;
use fv_mind_lab::mind::{Mind, Seeing, Sense, DESPERATE_AT};
use fv_mind_lab::people::scenarios::{Setup, ASH};
use fv_mind_lab::store::Store;

fn on() -> bool { std::env::var("FV_SIGHTEMPTY_OFF").is_err() }

/// Sight in thousandths of a cell: the wild bridge's, `SIGHT_DAY` 5 cells times the light
/// (`bridge::seeing`): full day; dusk (light 100 of 1000); the trace's 05:24 (sky level 6 → 18).
const DAY: i32 = 5000;
const DUSK: i32 = 1500;
const DARK: i32 = 90;

/// A mind's sources of an appetite (`food2`: the second): its things of the appetite's kinds
/// (kind, x, y), from its own memory.
fn sources<S: Store>(m: &Mind<S>, food2: bool) -> Vec<(u16, i32, i32)> {
    let want = if food2 { m.roles.food2 } else { m.roles.food };
    let kinds: Vec<usize> = (0..m.kinds.len()).filter(|&k| m.kinds[k].edible && m.kinds[k].concept == want).collect();
    let mut v = vec![];
    for (k, &(_, n)) in m.entity_nodes.iter().enumerate() {
        let kd = m.entity_kinds[k] as usize;
        if kinds.contains(&kd) { if let Some((x, y)) = m.store.anchor_xy(n) { v.push((kd as u16, x, y)); } }
    }
    v
}

/// Ash, as founded (pacing 2: each landmark up to 2 cells off), with the long sims' water settings
/// and the trace's: thirst past the old cap (`harm1`), the place underfoot judged (`harm2`). The
/// stream as Ash's mind places it, and the senses there with nothing in sight (the real stream is
/// out of sight).
fn ash(se: bool) -> (Mind, Sense, (u16, i32, i32)) {
    let v = Setup::new(1).temper(0).build();
    let mut m = v.folk[ASH].m.clone();
    let c = &mut m.cfg;
    c.desperate = true; c.empty_memory = true; c.judge_by_sight = true; c.harm1 = true; c.harm2 = true;
    c.sight_empty = se;
    let mut s = v.w.sense(ASH, true);
    let st = *sources(&m, false).iter().find(|x| x.1 != 0 || x.2 != 0).expect("Ash knows water");
    s.body.x = st.1; s.body.y = st.2;
    s.body.hunger = 1200;
    s.body.hunger2 = 0;
    s.seen.clear();
    (m, s, st)
}
fn look(m: &mut Mind, s: &Sense, sight: i32) { m.seeing = Seeing { sight, unclear: vec![] }; m.note_empties(s); }
/// The weight of the note on (x, y) of kind k (1000 for a note made with the part off), if any.
fn note_at(m: &Mind, k: u16, x: i32, y: i32) -> Option<i32> {
    m.found_empty.iter().position(|e| e.0 == k && (e.1 - x).abs().max((e.2 - y).abs()) <= 1).map(|i| m.empty_w.get(i).map_or(1000, |&w| w as i32))
}

/// The trace's death: at the spot where the mind puts the stream, before dawn (sky level 6, sight
/// 90 thousandths of a cell), nothing in sight. Off: the spot is noted empty (the place underfoot,
/// `harm2`, by "sight > 0"). On: none of it can be seen, so it is not found here, not empty.
#[test]
fn a_night_look_at_a_misplaced_stream_notes_nothing() {
    let (mut off, s, st) = ash(false);
    look(&mut off, &s, DARK);
    println!("off: notes {:?}", off.found_empty);
    assert!(note_at(&off, st.0, st.1, st.2).is_some(), "off: the misplaced spot is written off in the dark (the trace)");
    let (mut m, s, _) = ash(on());
    look(&mut m, &s, DARK);
    println!("on: notes {:?} weights {:?}", m.found_empty, m.empty_w);
    assert!(m.found_empty.is_empty(), "on: nothing seen of it, so nothing noted");
    // Seeing nothing at all (sight 0) is the same.
    let (mut m, s, _) = ash(on());
    look(&mut m, &s, 0);
    assert!(m.found_empty.is_empty());
}

/// The same spot at dusk and in full day: the dusk look covers part of it and counts for less;
/// the daylight look covers the thing's spot whole. Nothing steps: the stream's floor, standing
/// there, falls by the share seen (and its note's doubt): at dusk it keeps most of it; in full day
/// none is left. Without `empty_fade`, the note's weight is its doubt.
#[test]
fn a_dim_look_counts_for_less_than_a_daylight_look() {
    let w = |sight: i32| {
        let (mut m, s, st) = ash(on());
        look(&mut m, &s, sight);
        let full = { let (m0, _, _) = ash(on()); m0.desperate_floors(&s, &|_| 0, 1).iter().filter(|x| x.2 == (st.1, st.2)).map(|x| x.1).max().unwrap_or(0) };
        let fl = m.desperate_floors(&s, &|_| 0, 1).iter().filter(|x| x.2 == (st.1, st.2)).map(|x| x.1).max().unwrap_or(0);
        (note_at(&m, st.0, st.1, st.2), m.empty_doubt(st.0 as usize, st.1, st.2), fl, full)
    };
    let (dusk, day) = (w(DUSK), w(DAY));
    println!("dusk: weight {:?}, doubt {}, stream floor {} of {}; day: weight {:?}, doubt {}, stream floor {} of {}", dusk.0, dusk.1, dusk.2, dusk.3, day.0, day.1, day.2, day.3);
    assert_eq!(day.0, Some(1000), "a daylight look at the thing's spot judges it whole");
    assert!(dusk.0.is_some_and(|w| w > 0 && w < 500), "on: a dusk look counts, for less");
    assert_eq!(dusk.1, dusk.0.unwrap(), "on: without empty_fade the note's doubt is its weight");
    assert!(dusk.2 > dusk.3 / 2 && dusk.2 < dusk.3, "on: at dusk the stream keeps most of its floor, lowered in proportion");
    assert!(day.2 <= 1, "on: seen whole and empty, nothing is left of it here");
}

/// With `empty_fade`, the doubt a look leaves is its weight: a dusk note is a smaller doubt than a
/// daylight one, and a later dusk look doesn't weaken a daylight note.
#[test]
fn with_emptyfade_the_doubt_is_the_look_s_weight() {
    let doubt = |sights: &[i32]| {
        let (mut m, s, st) = ash(on());
        m.cfg.empty_fade = Some((100_000, 100_000));
        for &x in sights { look(&mut m, &s, x); }
        m.empty_doubt(st.0 as usize, st.1, st.2)
    };
    let (dusk, day, day_dusk) = (doubt(&[DUSK]), doubt(&[DAY]), doubt(&[DAY, DUSK]));
    println!("doubt: dusk {dusk}, day {day}, day then dusk {day_dusk}");
    assert_eq!(day, 1000);
    assert!(dusk > 0 && dusk < 500, "a dusk look leaves less doubt");
    assert_eq!(day_dusk, 1000, "a weaker look leaves a stronger note as it is");
}

/// Food, on the fox (one appetite): at the bush as its mind places it, nothing in sight. In the
/// dark, on: nothing noted (off: noted). In daylight: noted, whole.
#[test]
fn food_is_judged_by_sight_too() {
    let mk = |se: bool, sight: i32| {
        let mut f = Sim::new(SEED);
        let c = &mut f.m.cfg;
        c.desperate = true; c.empty_memory = true; c.judge_by_sight = true; c.sight_empty = se;
        let bush = *sources(&f.m, false).first().expect("the fox knows food");
        let mut s = f.w.sense(0);
        s.body.x = bush.1; s.body.y = bush.2; s.body.hunger = DESPERATE_AT + 300;
        s.seen.clear();
        f.m.seeing = Seeing { sight, unclear: vec![] };
        f.m.note_empties(&s);
        note_at(&f.m, bush.0, bush.1, bush.2)
    };
    let (off_dark, on_dark, on_dusk, on_day) = (mk(false, DUSK.min(1000)), mk(on(), DARK), mk(on(), DUSK), mk(on(), DAY));
    println!("fox: off at sight 1000 {off_dark:?}; on: dark {on_dark:?}, dusk {on_dusk:?}, day {on_day:?}");
    assert_eq!(off_dark, Some(1000), "off: a look that sees only its own cell writes the bush off");
    assert_eq!(on_dark, None, "on: in the dark the bush isn't found here, not empty");
    assert!(on_dusk.is_some_and(|w| w < 500), "on: a dusk look counts for less");
    assert_eq!(on_day, Some(1000), "on: daylight judges it");
}

/// (b) The trace's fade: every water source Ash knows noted empty just now (a long half-life:
/// doubt 1000), thirst rising. Off: each source's floor is cut by its doubt to 1, whatever the
/// thirst. On: the least doubtful keeps the need's whole floor, which rises with thirst, and it is
/// a search round that source (more likely empty than not); in the choice, a search walk.
#[test]
fn lost_every_source_it_grows_more_restless_as_thirst_grows() {
    let floor = |se: bool, thirst: i32| {
        let (mut m, mut s, _) = ash(se);
        m.cfg.empty_fade = Some((100_000, 100_000));
        m.cfg.harm2 = false;
        m.fade_now = s.tick;
        for sp in sources(&m, false) { m.found_empty.push(sp); m.empty_at.push((s.tick, u8::MAX)); m.empty_w.push(1000); }
        // (At camp, by sight full day; nothing in sight.)
        let camp = m.learnt_places()[0];
        s.body.x = camp.1; s.body.y = camp.2;
        s.body.hunger = thirst;
        m.seeing = Seeing { sight: DAY, unclear: vec![] };
        let fl = m.desperate_floors_s(&s, &|_| 0, 1);
        let best = fl.iter().map(|x| x.1).max().unwrap_or(0);
        let search = fl.iter().any(|x| x.3);
        let mut c = m.clone();
        c.live(&s);
        (best, search, c.last.why.clone())
    };
    let levels = [DESPERATE_AT + 100, DESPERATE_AT + 300, 1000, 1400];
    let off: Vec<_> = levels.iter().map(|&t| floor(false, t)).collect();
    let on_: Vec<_> = levels.iter().map(|&t| floor(on(), t)).collect();
    for (i, t) in levels.iter().enumerate() { println!("thirst {t}: off {:?}; on {:?}", off[i], on_[i]); }
    assert!(off.iter().all(|x| x.0 <= 1), "off: the doubt cuts the thirst floor to nothing at every thirst (the trace's 55)");
    assert!(on_.windows(2).all(|w| w[1].0 > w[0].0), "on: the floor rises with thirst");
    assert!(on_.iter().all(|x| x.1), "on: every source doubted: the floor is a search");
    assert!(on_.last().unwrap().2.starts_with("search round"), "on: thirsty, it searches");
}

/// The mode part sets the switch and gives the minds their seeing; without it, neither.
#[test]
fn the_mode_part_sets_the_switch() {
    use fv_mind_lab::wild::sim::Setup as Wild;
    let (a, b) = (Wild::of("T3-base13+sightempty"), Wild::of("T3-base13"));
    assert!(a.sightempty && a.bridge.seeing);
    assert!(!b.sightempty);
}

/// (b) No step: with every water source doubted by `w` (notes of that weight, no fade), each
/// source keeps the floor less its doubt, and the search round the least doubtful takes the rest,
/// in proportion, at any `w`.
#[test]
fn the_need_s_floor_is_shared_in_proportion_to_doubt() {
    let split = |w: u16| {
        let (mut m, mut s, _) = ash(on());
        m.cfg.harm2 = false;
        for sp in sources(&m, false) { m.found_empty.push(sp); m.empty_at.push((s.tick, u8::MAX)); m.empty_w.push(w); }
        let camp = m.learnt_places()[0];
        s.body.x = camp.1; s.body.y = camp.2; s.body.hunger = 1000;
        m.seeing = Seeing { sight: DAY, unclear: vec![] };
        let fl = m.desperate_floors_s(&s, &|_| 0, 1);
        let src = fl.iter().filter(|x| !x.3).map(|x| x.1).max().unwrap_or(0);
        let search = fl.iter().filter(|x| x.3).map(|x| x.1).max().unwrap_or(0);
        (src, search)
    };
    let r: Vec<(u16, (i64, i64))> = [0u16, 200, 600, 1000].iter().map(|&w| (w, split(w))).collect();
    for x in &r { println!("doubt {}: source {}, search {}", x.0, x.1 .0, x.1 .1); }
    assert_eq!(r[0].1, (4000, 0), "no doubt: the source has it all");
    if on() {
        assert_eq!(r[1].1, (3200, 800));
        assert_eq!(r[2].1, (1600, 2400));
    }
    assert_eq!(r[3].1, (1, 4000), "on: all doubt: the search has it all");
}
