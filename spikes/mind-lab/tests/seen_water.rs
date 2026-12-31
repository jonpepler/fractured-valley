//! Seen water remembered (`seenwater`, `mind::Config::seen_water`; store
//! `research/mind-lab/runs/water-choice/missing-water.md`). Seen: on the game's recipe, seed 10,
//! day 19, a thirsty adult stood ten hours at a woodpile whose place had come to expect water,
//! 525 m from water it had seen and knew (the bridge kept it) but that was never a thing of its
//! mind. Its desperate floor aimed at the place's centre, 1 cell off, so it stayed; drinking needs
//! the water within 1 cell. Water found on a walk only ever became the place's expectation.
use fv_mind_lab::mind::{key, DESPERATE_AT, IGNORE_BELOW};
use fv_mind_lab::people::world::Kind;
use fv_mind_lab::store::Store;
use fv_mind_lab::wild::bridge::cell;
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec};
use fv_mind_lab::wild::world::{DAY_S, TICK};

// (Made before `plants4` (lead note uxhv) and held there: with it fewer thirsty hours fall near
// water not aimed at, 22 of 136 on 31 Dec, under the fifth this test shows the fault by.)
const GAME: &str = "T3-base13t+emptyfade+harmwalk+noplants4";

/// Hourly, over `days` of seed 10: thirsty person-hours knowing fixed water within 1 km (the
/// bridge's `Known`), and of those, how many no desperate floor can aim at: no water thing of the
/// mind within 1 cell of any such water, nor a place expecting water centred within 1 cell. And
/// the run's state hash.
fn count(mode: &str, days: u64) -> (u64, u64, u64) {
    let mut s = Sim::build(&Spec::new(&expand_mode(mode), 10, days as u32));
    let wk = Kind::Water.k();
    let (mut knows, mut lost) = (0u64, 0u64);
    for _ in 0..days * (DAY_S / TICK) {
        let o: Vec<usize> = (0..s.folk.len()).collect();
        s.step(1, &o);
        if s.w.t % 3600 >= TICK { continue; }
        for i in 0..s.w.bodies.len().min(s.folk.len()) {
            let b = &s.w.bodies[i];
            let v = &s.folk[i];
            if !b.alive || b.wanderer || v.mental.needs[0] < DESPERATE_AT { continue; }
            let (mm, me) = (&v.p.m, v.mental.me);
            let wplaces: Vec<(i32, i32)> = mm.learnt_places().into_iter().filter(|&(pi, _, _)| mm.expect[pi].get(key(wk, false)).is_some_and(|&e| e as i32 >= IGNORE_BELOW)).map(|(_, x, y)| (x, y)).collect();
            let things: Vec<(i32, i32)> = mm.entity_nodes.iter().enumerate().filter(|(k, _)| mm.entity_kinds[*k] == wk).filter_map(|(_, &(_, n))| mm.store.anchor_xy(n)).collect();
            let near: Vec<(i32, i32)> = v.mental.known.iter().filter(|k| k.kind == wk as u16 && k.fixed)
                .filter(|k| (((k.x - me.0) as f64).hypot((k.y - me.1) as f64) * b.pace as f64 / 1000.0) as i64 <= 1000).map(|k| (cell(k.x), cell(k.y))).collect();
            if near.is_empty() { continue; }
            knows += 1;
            let aimed = |c: &(i32, i32)| things.iter().chain(wplaces.iter()).any(|&(x, y)| (x - c.0).abs().max((y - c.1).abs()) <= 1);
            if !near.iter().any(aimed) { lost += 1; }
        }
    }
    (knows, lost, s.state_hash())
}

#[test]
fn a_thirsty_person_can_aim_at_water_it_has_seen() {
    let (k0, l0, h0) = count(GAME, 20);
    let (k1, l1, h1) = count(&format!("{GAME}+seenwater"), 20);
    println!("seed 10, 20 days: thirsty knowing water within 1 km {k0} person-hours, none of it aimable {l0}; with seenwater {k1}, {l1}");
    // Today the fault is common: a fifth or more of such hours.
    assert!(k0 > 50 && l0 * 5 >= k0, "the fault is seen: {l0} of {k0}");
    // Remembered, nearly always aimable (a few hours: water seen before its place was learnt).
    assert!(k1 > 50 && l1 * 20 <= k1, "seen water is aimable: {l1} of {k1} not");
    assert_ne!(h0, h1, "seenwater is hashed when on");
}
