//! Lead note hw3h (`feltthings`, part 1 of the fire's step 2): a thing in sight that stays put,
//! which a need felt now has learnt by relief to ease, is one of the mind's options, as food in
//! sight is; and a thing that was there through a stay where the need pressed and didn't ease loses
//! that link on leaving, as the place does. So a bare hearth that warms nobody loses its pull.
use fv_mind_lab::graph::lt;
use fv_mind_lab::store::Store;
use fv_mind_lab::wild::bridge::{relief_learn, MentalExt21, Villager, RELIEF_RATE};
use fv_mind_lab::wild::sense::Stuff;
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM};

fn mode(parts: &str) -> String { expand_mode(&format!("{GAME_ARM}+foresee+firechoice{parts}")) }
fn feels(v: &Villager, a: u32, b: u32) -> i32 { v.p.m.store.find(a, b, lt::FEELS).map_or(0, |k| v.p.m.store.slow(k) as i32) }
fn towards(w: i32, goal: i32) -> i32 { let s = (goal - w) * RELIEF_RATE / 1000; w + if s == 0 { (goal - w).signum() } else { s } }

/// An adult at a place it knows with a hearth in sight now, the hearth's node and whether it burns.
fn by_a_hearth(s: &Sim) -> (usize, u32, bool) {
    (0..s.folk.len()).find_map(|i| {
        let v = &s.folk[i];
        if s.w.bodies[i].wanderer || s.w.age(i) < 16 * 365 || s.w.bodies[i].asleep { return None; }
        let (x, y) = (v.scene.people[v.p.i].x, v.scene.people[v.p.i].y);
        v.p.m.place_index_at(x, y)?;
        let m = &v.p.m;
        let k = v.mental.known.iter().find(|k| k.id != 0 && k.look.stuff == Stuff::Stone && k.look.size <= 1 && m.last.percepts.iter().any(|p| p.entity == k.id && m.last.now(p)))?;
        let p = m.last.percepts.iter().find(|p| p.entity == k.id)?;
        Some((i, p.node, k.look.glow > 0))
    }).expect("an adult by a hearth")
}
/// One stay where `v` stands, cold at `from` on arriving and `to` before leaving, then a step away.
fn stay(v: &mut Villager, from: i32, to: i32) {
    let i = v.p.i;
    let at = (v.scene.people[i].x, v.scene.people[i].y);
    v.scene.rhythms.as_mut().unwrap().cold[i] = from; v.ext21 = MentalExt21::default(); relief_learn(v, false, 0, &[]);
    v.scene.rhythms.as_mut().unwrap().cold[i] = to; relief_learn(v, false, 0, &[]);
    v.scene.people[i].x = -20_000; v.scene.people[i].y = -20_000; relief_learn(v, false, 0, &[]);
    v.scene.people[i].x = at.0; v.scene.people[i].y = at.1;
}

#[test]
fn off_by_default_and_on_only_with_the_part() {
    let off = Sim::build(&Spec::new(&mode(""), 1, 1));
    let on = Sim::build(&Spec::new(&mode("+feltthings"), 1, 1));
    assert!(off.folk.iter().all(|v| v.p.m.cfg.felt_things == [u32::MAX; 7]));
    let v = on.folk.iter().find(|v| v.p.m.cfg.felt_things != [u32::MAX; 7]).expect("a villager with the part");
    // (Every need but pain: what pain is linked to harms.)
    assert_eq!(v.p.m.cfg.felt_things[5], u32::MAX);
    assert_eq!(v.p.m.cfg.felt_things[2], v.p.ids.cold);
    assert_ne!(off.state_hash(), on.state_hash());
}

#[test]
fn a_bare_hearth_that_warms_nobody_loses_its_pull() {
    let mut s = Sim::build(&Spec::new(&mode("+feltthings"), 1, 2));
    s.run_days(1, 1);
    let (i, hn, _) = by_a_hearth(&s);
    let mut v = s.folk[i].clone();
    let cold = v.p.ids.cold;
    let key = v.p.m.store.find(cold, hn, lt::FEELS).unwrap_or_else(|| v.p.m.store.add_link(cold, hn, lt::FEELS, 0, 0));
    v.p.m.store.set_slow(key, 500);
    // Cold pressed and stayed: the hearth's link from cold falls, a share of the way to nothing.
    let mut a = v.clone(); stay(&mut a, 600, 600);
    assert_eq!(feels(&a, cold, hn), towards(500, 0));
    // Over stays like it, the pull is lost.
    for _ in 0..200 { stay(&mut a, 600, 600); }
    assert!(feels(&a, cold, hn) < 50, "left {}", feels(&a, cold, hn));
    // Cold not pressing on arriving: nothing is learnt.
    let mut b = v.clone(); stay(&mut b, 100, 100);
    assert_eq!(feels(&b, cold, hn), 500);
    // Without the part, the same stay leaves the hearth's link alone.
    let mut c = v.clone(); c.p.m.cfg.felt_things = [u32::MAX; 7]; stay(&mut c, 600, 600);
    assert_eq!(feels(&c, cold, hn), 500);
}
