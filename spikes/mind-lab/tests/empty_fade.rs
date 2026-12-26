//! Foraging from hunger (store `research/mind-lab/hunger-foraging-design.md`, the trace in
//! `bare-starvation-trace.md`), on the fox mind (the animal species, one appetite):
//! - `Config::empty_fade` (`emptyfade`): a found-empty note is a doubt that fades. Desperately
//!   hungry with every known food source noted empty long ago, the mind goes back to one (off: no
//!   floor, it never does: the bare run's starvers); a fresh note still holds the source down; the
//!   half-life is learnt from a regrowth seen; a note from another season band counts for nothing.
//! - `Config::harm_walk` (`harmwalk`): exhausted with a need past its old cap and a known source,
//!   the mind walks to it, never standing (off: the floor yields to tiredness and sleep is barred
//!   while harmed, so it stands: the bare run's thirst death); with no way known, it sleeps.

use fv_mind_lab::fox::scenarios::SEED;
use fv_mind_lab::fox::sim::Sim;
use fv_mind_lab::fox::world::Event;
use fv_mind_lab::mind::{Action, DESPERATE_AT};
use fv_mind_lab::store::Store;

const BUSH: (i32, i32) = (52, 8);

/// A fox that has learnt the berry bush (20 ticks beside it, fed), with the long sims' food
/// settings on.
fn fox() -> Sim {
    let mut s = Sim::new(SEED);
    let c = &mut s.m.cfg;
    c.desperate = true; c.empty_memory = true;
    s.w.foxes[0].x = 52; s.w.foxes[0].y = 9;
    for _ in 0..20 { s.w.foxes[0].hunger = 0; s.w.pre_step(); let se = s.w.sense(0); let a = s.m.live(&se); s.w.post_step(&[a]); }
    s
}
/// The food sources the fox knows: its things of a food kind, and the centres of its learnt
/// places (where a place's expectation stands for them).
fn food_spots(s: &Sim) -> Vec<(u16, i32, i32)> {
    let m = &s.m;
    let food: Vec<usize> = (0..m.kinds.len()).filter(|&k| m.kinds[k].edible && m.kinds[k].concept == m.roles.food).collect();
    let mut v = vec![];
    for (k, &(_, n)) in m.entity_nodes.iter().enumerate() {
        let kd = m.entity_kinds[k] as usize;
        if food.contains(&kd) { if let Some((x, y)) = m.store.anchor_xy(n) { v.push((kd as u16, x, y)); } }
    }
    for (_, x, y) in m.learnt_places() { for &k in &food { v.push((k as u16, x, y)); } }
    v
}
/// Note every known food source empty, made at tick `t` in season band `band`.
fn note_all(s: &mut Sim, t: u32, band: u8) {
    let spots = food_spots(s);
    s.m.found_empty.clear(); s.m.empty_at.clear();
    for sp in spots { s.m.found_empty.push(sp); s.m.empty_at.push((t, band)); }
}
/// Runs `n` ticks from the meadow with the sense's hunger at `hunger` and drowsiness at
/// `drowsy`: (action, why, position) each tick.
fn run(s: &mut Sim, n: usize, hunger: i32, drowsy: i32) -> Vec<(Action, String, (i32, i32))> {
    let mut out = vec![];
    for _ in 0..n {
        s.w.foxes[0].hunger = hunger.min(1000);
        s.w.pre_step();
        let mut se = s.w.sense(0);
        se.body.hunger = hunger; se.body.drowsy = drowsy;
        let a = s.m.live(&se);
        s.w.post_step(&[a]);
        out.push((a, s.m.last.why.clone(), (s.w.foxes[0].x, s.w.foxes[0].y)));
    }
    out
}
fn show(label: &str, r: &[(Action, String, (i32, i32))]) {
    println!("{label}:");
    for (t, (a, why, p)) in r.iter().enumerate().take(30) { println!("  t{t} {p:?} {a:?}  {why}"); }
}
fn best(r: &[(Action, String, (i32, i32))]) -> i32 { r.iter().filter_map(|x| x.1.rsplit_once("(score ").and_then(|(_, t)| t.trim_end_matches(')').parse::<i32>().ok())).max().unwrap_or(0) }
fn at_food(p: (i32, i32)) -> bool { [(52, 8), (22, 8)].iter().any(|q| (p.0 - q.0).abs().max((p.1 - q.1).abs()) <= 2) }
fn near_bush(p: (i32, i32)) -> bool { (p.0 - BUSH.0).abs().max((p.1 - BUSH.1).abs()) <= 2 }

/// Every known food source noted empty long ago, desperately hungry at the meadow: on, the fox
/// goes back to the bush; off (as the bare run's starvers), no floor, and it never goes.
#[test]
fn an_old_empty_note_fades_and_a_hungry_mind_goes_back() {
    let mk = |on: bool| {
        let mut s = fox();
        s.m.cfg.empty_fade = on.then_some((10, 10));
        note_all(&mut s, 0, u8::MAX);
        s.w.foxes[0].x = 34; s.w.foxes[0].y = 17;
        run(&mut s, 200, DESPERATE_AT + 300, 0)
    };
    let (off, on) = (mk(false), mk(true));
    show("off", &off); show("on", &on);
    let (bo, bn) = (best(&off[..5]), best(&on[..5]));
    println!("best score, first 5 ticks: off {bo}, on {bn}");
    assert!(off[..5].iter().all(|x| !x.1.starts_with("desperate")) && bo < 1000, "off: every source written off: no floor, only the ordinary pull");
    assert!(on[..5].iter().all(|x| x.1.starts_with("desperate")) && bn > 2 * bo, "on: a desperate walk to a doubtful source");
    assert!(on.iter().any(|x| near_bush(x.2)), "on: it gets back to the bush");
}

/// A note just made holds its source down: the same run with the notes fresh (a long half-life)
/// pulls far less than with them old: no more than the ordinary pull, under half the old notes'.
#[test]
fn a_fresh_empty_note_still_holds_the_source_down() {
    let best = |fresh: bool| {
        let mut s = fox();
        s.m.cfg.empty_fade = Some(if fresh { (100_000, 100_000) } else { (10, 10) });
        let now = if fresh { s.w.tick } else { 0 };
        note_all(&mut s, now, u8::MAX);
        s.w.foxes[0].x = 34; s.w.foxes[0].y = 17;
        let r = run(&mut s, 5, DESPERATE_AT + 300, 0);
        show(if fresh { "fresh" } else { "old" }, &r);
        best(&r)
    };
    let (f, o) = (best(true), best(false));
    println!("best score: fresh {f}, old {o}");
    assert!(o > 1000 && f < 1000 && f * 2 < o, "a fresh note holds the source down, an old one lets it pull");
}

/// The half-life is learnt from a regrowth seen (a running mean over 8), and only a lower bound
/// past it moves it from "still empty"; a note from another season band counts for nothing.
#[test]
fn the_half_life_is_learnt_and_seasons_are_kept_apart() {
    let mut s = fox();
    s.m.cfg.empty_fade = Some((80, 80));
    let k = (0..s.m.kinds.len()).find(|&k| s.m.kinds[k].edible && s.m.kinds[k].concept == s.m.roles.food).unwrap();
    s.m.found_empty = vec![(k as u16, 52, 8)]; s.m.empty_at = vec![(1000, u8::MAX)];
    s.m.fade_now = 1000;
    assert_eq!(s.m.empty_doubt(k, 52, 8), 1000, "just noted: sure it's empty");
    s.m.fade_now = 1080;
    assert_eq!(s.m.empty_doubt(k, 52, 8), 500, "a half-life on: half");
    s.m.fade_now = 1400;
    assert_eq!(s.m.drop_empty_near(k as u16, 52, 8, true), 1);
    assert_eq!(s.m.fade_half(k), 80 + (400 - 80) / 8, "a regrowth of 400 ticks seen: the half-life moves an eighth of the way");
    s.m.found_empty = vec![(k as u16, 52, 8)]; s.m.empty_at = vec![(1400, 1)];
    s.m.season = 1;
    assert!(s.m.empty_doubt(k, 52, 8) > 0, "same band: the note counts");
    s.m.season = 2;
    assert_eq!(s.m.empty_doubt(k, 52, 8), 0, "another band: empty in winter says nothing of spring");
}

/// The thirst deadlock: exhausted (drowsiness 900), the need at 1,500 (past its old cap, harm1),
/// food known 18 cells off or more, its distance weighed as a far one's (`walk_cost` 1: the bare
/// run's 3.5 km), the dog gone. On, the fox walks there and arrives, never standing on the way;
/// off (as the bare run's slot 40), the floor yields to tiredness and sleep is barred while
/// harmed: it stands.
#[test]
fn exhausted_past_the_cap_it_walks_to_the_source_never_standing() {
    let mk = |on: bool| {
        let mut s = fox();
        let c = &mut s.m.cfg;
        c.desperate_rest = true; c.exhausted_sleeps = true; c.harm1 = true; c.harm_walk = on; c.walk_cost = 1;
        s.m.found_empty.clear(); s.m.empty_at.clear();
        let t = s.w.tick; s.at(t, Event::NoDog);
        s.w.foxes[0].x = 34; s.w.foxes[0].y = 17;
        run(&mut s, 120, 1500, 900)
    };
    let (off, on) = (mk(false), mk(true));
    show("off", &off); show("on", &on);
    let stands = |r: &[(Action, String, (i32, i32))]| r.iter().take_while(|x| !at_food(x.2)).filter(|x| matches!(x.0, Action::Stay)).count();
    assert!(!off.iter().any(|x| at_food(x.2)) && stands(&off) > 60, "off: it stands, short of the source");
    let arrived = on.iter().position(|x| at_food(x.2)).expect("on: it arrives");
    println!("on: arrived at tick {arrived}, stood {} ticks on the way", stands(&on));
    assert_eq!(stands(&on), 0, "on: never standing on the way");
}

/// With no way known (every source noted empty, no fading), exhausted and past the cap: on, it
/// sleeps (nothing can be done); off, it stands awake.
#[test]
fn exhausted_past_the_cap_with_no_way_it_sleeps() {
    let mk = |on: bool| {
        let mut s = fox();
        let c = &mut s.m.cfg;
        c.desperate_rest = true; c.exhausted_sleeps = true; c.harm1 = true; c.harm_walk = on;
        note_all(&mut s, 0, u8::MAX);
        s.w.foxes[0].x = 34; s.w.foxes[0].y = 17;
        run(&mut s, 60, 1500, 900)
    };
    let (off, on) = (mk(false), mk(true));
    show("off", &off); show("on", &on);
    assert!(!off.iter().any(|x| matches!(x.0, Action::Sleep)), "off: never sleeps");
    assert!(on.iter().any(|x| matches!(x.0, Action::Sleep)), "on: sleeps");
}

/// The mode parts: `emptyfade` seeds its half-lives at `EF_SEED` (water 3 days, food 7, in mind
/// ticks), `efx2` doubles both and `efhalf` halves both (neither does anything without
/// `emptyfade`), and `harmwalk` is its own part. Each part is off unless named.
#[test]
fn the_mode_parts_set_the_seeds() {
    use fv_mind_lab::wild::sim::{Setup, EF_SEED};
    assert_eq!(EF_SEED, (3 * 360, 7 * 360));
    let of = |m: &str| { let s = Setup::of(m); (s.ef_seed(), s.harmwalk) };
    assert_eq!(of("once"), (None, false), "off unless named");
    assert_eq!(of("once+emptyfade"), (Some(EF_SEED), false));
    assert_eq!(of("once+emptyfade+efx2"), (Some((EF_SEED.0 * 2, EF_SEED.1 * 2)), false));
    assert_eq!(of("once+emptyfade+efhalf"), (Some((EF_SEED.0 / 2, EF_SEED.1 / 2)), false));
    assert_eq!(of("once+efx2"), (None, false), "a seed arm alone does nothing");
    assert_eq!(of("once+harmwalk"), (None, true));
}

/// `Config::food_by_edible` (for animals): with one appetite every edible kind answers it. The fox's
/// foods are all of its food concept already, so turning it on changes nothing it does: the same
/// acts, tick for tick, as off (only the setting's own hash tag differs).
#[test]
fn food_by_edible_changes_nothing_for_a_mind_whose_foods_are_its_food() {
    let mk = |on: bool| {
        let mut s = fox();
        s.m.cfg.food_by_edible = on; s.m.cfg.empty_fade = Some((10, 10));
        note_all(&mut s, 0, u8::MAX);
        s.w.foxes[0].x = 34; s.w.foxes[0].y = 17;
        run(&mut s, 120, DESPERATE_AT + 300, 0).into_iter().map(|x| (x.0, x.2)).collect::<Vec<_>>()
    };
    assert_eq!(mk(false), mk(true));
}

/// `Mind::fade_kind` (for animals): a note's half-life set per kind overrides the appetite's, is
/// learnt per kind from a regrowth seen, and `u32::MAX` (a carcass) never fades nor learns.
#[test]
fn a_half_life_can_be_set_and_learnt_per_kind() {
    let mut s = fox();
    s.m.cfg.empty_fade = Some((80, 80));
    let k = (0..s.m.kinds.len()).find(|&k| s.m.kinds[k].edible && s.m.kinds[k].concept == s.m.roles.food).unwrap();
    s.m.fade_kind = vec![0; s.m.kinds.len()];
    assert_eq!(s.m.fade_half(k), 80, "0: the appetite's");
    s.m.fade_kind[k] = 40;
    assert_eq!(s.m.fade_half(k), 40, "set per kind");
    s.m.found_empty = vec![(k as u16, 52, 8)]; s.m.empty_at = vec![(1000, u8::MAX)];
    s.m.fade_now = 1360;
    assert_eq!(s.m.drop_empty_near(k as u16, 52, 8, true), 1);
    assert_eq!(s.m.fade_half(k), 40 + (360 - 40) / 8, "learnt for this kind");
    assert_eq!(s.m.fade_h, [0, 0], "the appetite's own is untouched");
    s.m.fade_kind[k] = u32::MAX;
    s.m.found_empty = vec![(k as u16, 52, 8)]; s.m.empty_at = vec![(1000, u8::MAX)];
    s.m.fade_now = 1_000_000;
    assert!(s.m.empty_doubt(k, 52, 8) > 990, "never: still sure it's empty");
    s.m.drop_empty_near(k as u16, 52, 8, true);
    assert_eq!(s.m.fade_half(k), u32::MAX, "never: not learnt");
}
