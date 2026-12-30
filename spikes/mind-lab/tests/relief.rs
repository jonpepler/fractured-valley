//! Lead notes vpwn, bbun, mqw1 and jm61 (`relief2`, `rhwants`, `hearthname`): learning from relief
//! over a stay at a place. On leaving, the place's links with what each eased need wants move a
//! share (`RELIEF_RATE`) of the way towards the relief felt; so do the need's links with who and
//! what was there (people awake, a lit hearth). A need pressing on arriving that found no relief
//! lowers them; one not needed teaches nothing. Co-activation leaves those links alone.
use fv_mind_lab::graph::lt;
use fv_mind_lab::store::Store;
use fv_mind_lab::wild::bridge::{relief_learn, MentalExt21, Villager, RELIEF_RATE};
use fv_mind_lab::wild::save::{load, save};
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM_28DEC as GAME_ARM};
// (These are tests of a part, made on the 28 Dec game arm, before the part was in it.)

fn mode(parts: &str) -> String { expand_mode(&format!("{GAME_ARM}{parts}")) }
const ON: &str = "+rhwants+relief2+hearthname";
fn feels(v: &Villager, a: u32, b: u32) -> i32 { v.p.m.store.find(a, b, lt::FEELS).map_or(0, |k| v.p.m.store.slow(k) as i32) }
/// The first adult at a place it knows on day 0, with that place's node.
fn at_home(s: &Sim) -> (usize, u32) {
    (0..s.folk.len()).find_map(|i| {
        let v = &s.folk[i];
        if s.w.bodies[i].wanderer || s.w.age(i) < 16 * 365 { return None; }
        let (x, y) = (v.scene.people[v.p.i].x, v.scene.people[v.p.i].y);
        v.p.m.place_index_at(x, y).map(|pi| (i, v.p.m.place_nodes[pi]))
    }).expect("an adult at a place")
}
fn set_need(v: &mut Villager, k: usize, x: i32) {
    let i = v.p.i;
    match k {
        2 => v.scene.rhythms.as_mut().unwrap().cold[i] = x,
        3 => v.scene.rhythms.as_mut().unwrap().lonely[i] = x,
        5 => v.scene.people[i].pain = x,
        _ => unreachable!(),
    }
}
/// One stay where `v` stands: need `k` at `from` on arriving and `to` before leaving (asleep or
/// not), then a step away from every place, which ends the stay.
fn stay(v: &mut Villager, k: usize, from: i32, to: i32, asleep: bool) {
    let i = v.p.i;
    let at = (v.scene.people[i].x, v.scene.people[i].y);
    set_need(v, k, from); v.ext21 = MentalExt21::default(); relief_learn(v, asleep, 0, &[]);
    set_need(v, k, to); relief_learn(v, asleep, 0, &[]);
    v.scene.people[i].x = -20_000; v.scene.people[i].y = -20_000; relief_learn(v, asleep, 0, &[]);
    v.scene.people[i].x = at.0; v.scene.people[i].y = at.1;
}
fn after(v: &Villager, k: usize, from: i32, to: i32, asleep: bool) -> Villager { let mut v = v.clone(); stay(&mut v, k, from, to, asleep); v }
/// `w` moved `RELIEF_RATE` per mille of the way towards `goal`.
fn towards(w: i32, goal: i32) -> i32 { let s = (goal - w) * RELIEF_RATE / 1000; w + if s == 0 { (goal - w).signum() } else { s } }

#[test]
fn a_stay_moves_the_place_towards_the_relief_felt() {
    let s = Sim::build(&Spec::new(&mode(ON), 1, 1));
    let (i, pn) = at_home(&s);
    let v = &s.folk[i];
    let ids = v.p.ids;
    let a = after(v, 3, 600, 200, false);
    assert_eq!(feels(&a, pn, ids.person), towards(feels(v, pn, ids.person), 400));
    assert_eq!(feels(&a, ids.person, pn), towards(feels(v, ids.person, pn), 400));
    // Asleep, company teaches nothing; cold eased asleep still does.
    let b = after(v, 3, 600, 200, true);
    assert_eq!(feels(&b, pn, ids.person), feels(v, pn, ids.person));
    let c = after(v, 2, 600, 200, true);
    assert_eq!(feels(&c, pn, ids.comfort), towards(feels(v, pn, ids.comfort), 400));
    // Pain's want (danger) is not good, and is never credited.
    let d = after(v, 5, 600, 200, false);
    assert_eq!(feels(&d, pn, ids.danger), feels(v, pn, ids.danger));
}

#[test]
fn a_hundred_stays_leave_the_pull_where_ten_did() {
    let s = Sim::build(&Spec::new(&mode(ON), 1, 1));
    let (i, pn) = at_home(&s);
    let ids = s.folk[i].p.ids;
    let mut v = s.folk[i].clone();
    for _ in 0..10 { stay(&mut v, 2, 600, 200, false); }
    let ten = feels(&v, pn, ids.comfort);
    for _ in 10..100 { stay(&mut v, 2, 600, 200, false); }
    let hundred = feels(&v, pn, ids.comfort);
    assert!((hundred - ten).abs() <= 400 * 3 / 100, "ten stays {ten}, a hundred {hundred}");
    assert!(hundred <= 400, "never past the relief felt: {hundred}");
}

#[test]
fn only_a_need_that_was_there_and_found_nothing_lowers_the_pull() {
    let s = Sim::build(&Spec::new(&mode(ON), 1, 1));
    let (i, pn) = at_home(&s);
    let ids = s.folk[i].p.ids;
    let mut v = s.folk[i].clone();
    for _ in 0..5 { stay(&mut v, 2, 600, 200, false); }
    let w = feels(&v, pn, ids.comfort);
    // Cold on arriving, and no warmer for the stay: the expectation falls.
    let a = after(&v, 2, 600, 600, false);
    assert_eq!(feels(&a, pn, ids.comfort), towards(w, 0));
    // Warm already, nothing to ease: nothing is learnt.
    let b = after(&v, 2, 100, 100, false);
    assert_eq!(feels(&b, pn, ids.comfort), w);
}

#[test]
fn co_activation_leaves_relief_links_alone_and_the_parts_are_off_by_default() {
    let want = |v: &Villager, a: u32, b: u32, ty: u8| v.p.m.store.find(a, b, ty).is_some();
    let off = Sim::build(&Spec::new(&mode(""), 1, 1));
    let on = Sim::build(&Spec::new(&mode(ON), 1, 1));
    let (v0, v1) = (&off.folk[0], &on.folk[0]);
    let ids = v1.p.ids;
    assert!(!want(v0, ids.lonely, ids.person, lt::WANTS) && !want(v0, ids.cold, ids.comfort, lt::WANTS));
    assert!(want(v1, ids.lonely, ids.person, lt::WANTS) && want(v1, ids.cold, ids.comfort, lt::WANTS));
    assert!(!want(v1, ids.dirty, ids.water, lt::ASSOC));
    assert!(off.folk.iter().all(|v| v.ext21 == MentalExt21::default() && v.p.m.cfg.relief_objs == [u32::MAX; 5]));
    // The objects are what the needs want: water, food, rest, comfort, a person.
    let mut o = vec![ids.water, ids.food, ids.rest, ids.comfort, ids.person]; o.sort_unstable();
    let adult = (0..on.folk.len()).find(|&i| !on.w.bodies[i].wanderer).unwrap();
    assert_eq!(on.folk[adult].p.m.cfg.relief_objs.to_vec(), o);
    assert!(on.folk.iter().enumerate().all(|(i, v)| !on.w.bodies[i].wanderer || v.p.m.cfg.relief_objs == [u32::MAX; 5]));
    assert_ne!(off.state_hash(), on.state_hash());
}

#[test]
#[should_panic(expected = "replaced by relief2")]
fn the_first_relief_rule_is_refused_by_name() { let _ = Sim::build(&Spec::new(&mode("+relief"), 1, 1)); }

/// A hearth as a mind senses it (as `bridge::hearthlike`).
fn hearth(k: &fv_mind_lab::wild::bridge::Known) -> bool { k.look.stuff == fv_mind_lab::wild::sense::Stuff::Stone && k.look.size <= 1 }
fn ticks(s: &mut Sim, n: usize) { let o: Vec<usize> = (0..s.folk.len()).collect(); for _ in 0..n { s.step(1, &o); } }

#[test]
fn hearths_have_names_with_the_part_and_a_lit_fire_in_sight_is_credited() {
    let mut off = Sim::build(&Spec::new(&mode("+rhwants+relief2"), 1, 1));
    let mut on = Sim::build(&Spec::new(&mode(ON), 1, 1));
    ticks(&mut off, 5); ticks(&mut on, 5);
    assert!(off.folk.iter().any(|v| v.mental.known.iter().any(hearth)), "hearths are seen");
    assert!(off.folk.iter().all(|v| v.mental.known.iter().filter(|k| hearth(k)).all(|k| k.id == 0)), "no name without the part");
    assert!(on.folk.iter().any(|v| v.mental.known.iter().any(|k| hearth(k) && k.id != 0 && k.kind == fv_mind_lab::wild::bridge::hearth_kind())));
    let (i, fire) = (0..on.folk.len()).find_map(|i| {
        let v = &on.folk[i];
        if on.w.bodies[i].wanderer || on.w.age(i) < 16 * 365 { return None; }
        let m = &v.p.m;
        m.last.percepts.iter().find(|p| m.last.now(p) && v.mental.known.iter().any(|k| k.id == p.entity && k.view && hearth(k) && k.look.glow > 0)).map(|p| (i, p.node))
    }).expect("an adult with a lit hearth in sight");
    let v = &on.folk[i];
    let ids = v.p.ids;
    // Cold eased by it, awake or asleep: cold comes to want that fire, and the fire holds comfort.
    for asleep in [false, true] {
        let a = after(v, 2, 600, 200, asleep);
        assert_eq!(feels(&a, ids.cold, fire), towards(feels(v, ids.cold, fire), 400));
        assert_eq!(feels(&a, fire, ids.comfort), towards(feels(v, fire, ids.comfort), 400));
    }
}

#[test]
fn relief_is_saved_and_a_loaded_run_goes_on_the_same() {
    let mut a = Sim::build(&Spec::new(&mode(ON), 1, 4));
    a.run_days(4, 1);
    assert!(a.folk.iter().any(|v| v.ext21.up > 0), "relief was learnt");
    // (A newborn has taken a slot whose founding mind had other links for relief: the case a load
    // must give back from the file.)
    let fresh = Sim::build(&Spec::new(&mode(ON), 1, 4));
    assert!(a.folk.iter().zip(&fresh.folk).any(|(x, y)| x.p.m.cfg.relief_objs != y.p.m.cfg.relief_objs), "a slot changed hands");
    let f = save(&mut a, &[]);
    let mut b = load(&f).expect("loads").sim;
    assert_eq!(a.state_hash(), b.state_hash());
    for (x, y) in a.folk.iter().zip(&b.folk) { assert_eq!(x.ext21, y.ext21); assert_eq!(x.p.m.cfg.relief_objs, y.p.m.cfg.relief_objs); }
    a.run_days(1, 1); b.run_days(1, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "a day after loading");
    // A broken file is refused, never half loaded: cut short anywhere, or a byte changed.
    for cut in [8, f.len() / 3, f.len() / 2, f.len() - 9, f.len() - 1] { assert!(load(&f[..cut]).is_err(), "cut at {cut}"); }
    for k in 1..24u64 {
        let at = (fv_mind_lab::rng::hash(7, k, 0, 0x0154) % f.len() as u64) as usize;
        let mut g = f.clone(); g[at] ^= 1 << (k % 8);
        assert!(load(&g).is_err(), "byte {at} changed");
    }
}

#[test]
fn reliefcl_learns_from_cold_and_loneliness_only_and_leaves_food_and_water_to_eating_and_drinking() {
    use fv_mind_lab::wild::bridge::RELIEF_CL;
    let s = Sim::build(&Spec::new(&mode("+rhwants+reliefcl+hearthname"), 1, 1));
    let (i, pn) = at_home(&s);
    let v = &s.folk[i];
    let ids = v.p.ids;
    assert_eq!(s.setup.bridge.relief_only, RELIEF_CL);
    let mut o = vec![ids.comfort, ids.person]; o.sort_unstable();
    assert_eq!(v.p.m.cfg.relief_objs.iter().copied().filter(|&x| x != u32::MAX).collect::<Vec<_>>(), o);
    // Cold eased teaches comfort, as under relief2.
    let mut c = v.clone(); set_need(&mut c, 2, 600); c.ext21 = MentalExt21::default();
    relief_learn(&mut c, false, RELIEF_CL, &[]); set_need(&mut c, 2, 200); relief_learn(&mut c, false, RELIEF_CL, &[]);
    let at = (c.scene.people[c.p.i].x, c.scene.people[c.p.i].y);
    c.scene.people[c.p.i].x = -20_000; relief_learn(&mut c, false, RELIEF_CL, &[]); c.scene.people[c.p.i].x = at.0;
    assert_eq!(feels(&c, pn, ids.comfort), towards(feels(v, pn, ids.comfort), 400));
    // Thirst eased teaches nothing under reliefcl.
    let mut t = v.clone(); t.ext21 = MentalExt21::default(); t.scene.people[t.p.i].thirst = 600;
    relief_learn(&mut t, false, RELIEF_CL, &[]); t.scene.people[t.p.i].thirst = 200; relief_learn(&mut t, false, RELIEF_CL, &[]);
    t.scene.people[t.p.i].x = -20_000; relief_learn(&mut t, false, RELIEF_CL, &[]);
    assert_eq!(feels(&t, pn, ids.water), feels(v, pn, ids.water));
    assert_ne!(s.state_hash(), Sim::build(&Spec::new(&mode(ON), 1, 1)).state_hash());
}
