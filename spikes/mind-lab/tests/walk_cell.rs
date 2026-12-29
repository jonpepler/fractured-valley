//! `walkcell` (`BridgeCfg::walkcell`; store `research/mind-lab/wip/larder-walk/`): a desperate
//! walk the mind chose for water goes to the water it knows at the target cell, not to another
//! thing it knows there. Before, the bridge's `walk_to` took the cell to mean any known thing in
//! it, in view first, nearest next: a thirsty villager whose water's cell also held a plant walked
//! to the plant (slot 85 of the store's `T3-base17adbare2c+emptyfade+harmwalk` s8: 86 walks begun,
//! none to water, dead of thirst with water 0.5-1.9 km off).

use fv_mind_lab::people::world::Kind;
use fv_mind_lab::wild::bridge::{cell, JOB_CHILD};
use fv_mind_lab::wild::sense::{Act, Stuff};
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec};

const MODE: &str = "T3-base14";

/// (Seed 2: since the body's wind is its own, seed 8's first such adult is no longer one whose
/// walk goes to the plant without the part.)
fn sim(parts: &str, days: u32) -> Sim { Sim::build(&Spec::new(&expand_mode(&format!("{MODE}{parts}")), 2, days)) }
fn ticks(s: &mut Sim, n: usize) { let o: Vec<usize> = (0..s.people()).collect(); for _ in 0..n { s.step(1, &o); } }

/// The run to day 1 at 07:00, where the thirsty adults are looked for.
fn day1(parts: &str) -> Sim { let mut s = sim(parts, 3); ticks(&mut s, (86_400 + 7 * 3600) / 240); s }

/// Slot `i` of `s0`, made thirsty (dry 5 L) on day 1: if its desperate walk is for water it knows
/// at a cell, out of view, a plant it knows (out of view) is put in that cell, nearer by its
/// reckoning. Returns whether the first walk for the need goes to the plant, and the tick (of 4
/// minutes) by which it has drunk a litre (`i32::MAX`: not in 6 hours); `None` if slot `i` is no
/// such adult.
fn thirsty_with_a_plant_in_the_water_cell(s0: &Sim, i: usize) -> Option<(Option<bool>, i32)> {
    if s0.w.bodies[i].wanderer || !s0.w.bodies[i].alive || s0.folk[i].mental.ext.job == JOB_CHILD { return None; }
    let water = Kind::Water.k();
    let mut t = s0.clone();
    t.w.bodies[i].dry = 5_000;
    ticks(&mut t, 1);
    let v = &t.folk[i];
    let Some(fv_mind_lab::mind::Action::WalkTo { x, y }) = v.p.m.last.action else { return None };
    if !v.p.m.last.why.starts_with("desperate") { return None; }
    if !v.mental.known.iter().any(|k| k.kind == water && cell(k.x) == x && cell(k.y) == y && !k.view) { return None; }
    let mut s = s0.clone();
    s.w.bodies[i].dry = 5_000;
    let m = &mut s.folk[i].mental;
    let p = m.known.iter().position(|k| k.fixed && !k.view && k.look.stuff == Stuff::Leaf && k.look.size != 1)?;
    let (wx, wy, ws) = { let w = m.known.iter().find(|k| k.kind == water && cell(k.x) == x && cell(k.y) == y).unwrap(); (w.x, w.y, w.secs) };
    { let q = &mut m.known[p]; q.x = wx; q.y = wy; q.secs = ws.saturating_sub(1); }
    let ph = m.known[p].h;
    let d0 = s.w.bodies[i].dry;
    let (mut to_plant, mut drank_at) = (None, None);
    for t in 0..6 * 3600 / 240 {
        ticks(&mut s, 1);
        let a = s.folk[i].mental.ext.last_act;
        if to_plant.is_none() && s.folk[i].p.m.walk_for.is_some() { to_plant = Some(a == Act::WalkTo(ph)); }
        if drank_at.is_none() && s.w.bodies[i].dry < d0 - 1_000 { drank_at = Some(t + 1); break; }
        // (the plant stays where the mind was told it is, as a stale memory would)
        let q = &mut s.folk[i].mental.known[p]; if !q.view { q.x = wx; q.y = wy; }
    }
    Some((to_plant, drank_at.map_or(i32::MAX, |t| t as i32)))
}

/// The first such adult in each run (without the part, then with it).
fn first(parts: &str) -> (Option<bool>, i32) {
    let s0 = day1(parts);
    (0..s0.folk.len()).find_map(|i| thirsty_with_a_plant_in_the_water_cell(&s0, i)).expect("a thirsty adult walking for water")
}

#[test]
fn walkcell_a_thirsty_adult_whose_water_cell_holds_a_plant_reaches_the_water() {
    let (plant_off, t_off) = first("");
    let (plant_on, t_on) = first("+walkcell");
    eprintln!("off: to the plant {plant_off:?}, a litre drunk by tick {t_off}; on: to the plant {plant_on:?}, by tick {t_on}");
    assert_eq!(plant_off, Some(true), "off: the walk for water goes to the plant");
    assert_eq!(plant_on, Some(false), "on: it goes to the water");
    // (On main's modes the act layer's own rules still bring the body to water in the end, so the
    // part's effect is the walk's target. Whether the drink comes no later is the known gap below,
    // over every such adult.)
    assert!(t_on < 6 * 3600 / 240, "on: it reaches the water and drinks");
}

/// Known gap (lead note e27u): walkcell makes people drink later. Over every thirsty adult of the
/// scene (each the same slot in both runs), the mean tick of the first litre drunk is no later
/// with the part than without (ticks over 90 counted as 90). It is later: 11.5 against 29.0 (2
/// adults; slot 89 drinks at 44 against 9), and before `herewalk` 12.2 against 14.8 (5 adults;
/// slot 71 at 33 against 20); never earlier. So whether walkcell should be there at all is the
/// first question.
#[test]
#[should_panic(expected = "walkcell: no later on average")]
fn walkcell_makes_nobody_drink_later_on_average() {
    let (off, on) = (day1(""), day1("+walkcell"));
    let mut both = vec![];
    for i in 0..off.folk.len().min(on.folk.len()) {
        let (Some(a), Some(b)) = (thirsty_with_a_plant_in_the_water_cell(&off, i), thirsty_with_a_plant_in_the_water_cell(&on, i)) else { continue };
        both.push((i, a.1.min(90), b.1.min(90)));
    }
    eprintln!("slot, tick without, tick with: {both:?}");
    assert!(!both.is_empty(), "thirsty adults in the scene");
    let (t_off, t_on): (i32, i32) = (both.iter().map(|x| x.1).sum(), both.iter().map(|x| x.2).sum());
    assert!(t_on <= t_off, "walkcell: no later on average: {both:?}");
}

#[test]
fn walkcell_is_off_unless_named_and_tagged_when_on() {
    let off = sim("", 1);
    let on = sim("+walkcell", 1);
    assert!(!off.setup.bridge.walkcell && on.setup.bridge.walkcell);
    assert_ne!(off.state_hash(), on.state_hash());
}
