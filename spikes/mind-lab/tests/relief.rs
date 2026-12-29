//! Lead notes vpwn and bbun (`relief`, `rhwants`): learning from relief. When a felt need eases,
//! the place the body is at comes to hold what the need wants, read from the mind's own wants;
//! loneliness eased in company credits the people in sight; asleep, company teaches nothing; a
//! pressing need getting worse at a place weakens its hold. `rhwants` founds cold's and
//! loneliness's wants without dirt's link.
use fv_mind_lab::graph::lt;
use fv_mind_lab::store::Store;
use fv_mind_lab::wild::bridge::{relief_learn, MentalExt21, Villager, RELIEF_GAIN};
use fv_mind_lab::wild::save::{load, save};
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM};

fn mode(parts: &str) -> String { expand_mode(&format!("{GAME_ARM}{parts}")) }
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
/// `v` with need `k` at `from` at the last feed and `to` now, learnt (asleep or not).
fn eased(v: &Villager, k: usize, from: i32, to: i32, asleep: bool) -> Villager {
    let mut v = v.clone();
    set_need(&mut v, k, from); v.ext21 = MentalExt21::default(); relief_learn(&mut v, asleep);
    set_need(&mut v, k, to); relief_learn(&mut v, asleep);
    v
}

#[test]
fn relief_credits_the_place_with_what_the_need_wants() {
    let s = Sim::build(&Spec::new(&mode("+rhwants+relief"), 1, 1));
    let (i, pn) = at_home(&s);
    let v = &s.folk[i];
    let ids = v.p.ids;
    // Loneliness eased by 400 awake: the place and "a person" grow linked both ways, by the gain.
    let a = eased(v, 3, 600, 200, false);
    assert_eq!(feels(&a, pn, ids.person) - feels(v, pn, ids.person), 400 * RELIEF_GAIN / 1000);
    assert_eq!(feels(&a, ids.person, pn) - feels(v, ids.person, pn), 400 * RELIEF_GAIN / 1000);
    assert!(a.ext21.up >= 2);
    // Asleep, company teaches nothing; cold eased asleep still credits comfort.
    let b = eased(v, 3, 600, 200, true);
    assert_eq!(feels(&b, pn, ids.person), feels(v, pn, ids.person));
    let c = eased(v, 2, 600, 200, true);
    assert_eq!(feels(&c, pn, ids.comfort) - feels(v, pn, ids.comfort), 400 * RELIEF_GAIN / 1000);
    // Pain's want (danger) is not good, and is never credited.
    let d = eased(v, 5, 600, 200, false);
    assert_eq!(feels(&d, pn, ids.danger), feels(v, pn, ids.danger));
    // A pressing need getting worse there weakens what relief built, by a quarter of the rate.
    let mut e = a.clone();
    let w0 = feels(&e, pn, ids.person);
    set_need(&mut e, 3, 600); e.ext21.last = None; relief_learn(&mut e, false);
    set_need(&mut e, 3, 1000); relief_learn(&mut e, false);
    assert_eq!(w0 - feels(&e, pn, ids.person), 400 * RELIEF_GAIN / 4000);
    assert!(e.ext21.down >= 1);
    // Below pressing, a rise teaches nothing.
    let f = eased(v, 3, 100, 300, false);
    assert_eq!(feels(&f, pn, ids.person), feels(v, pn, ids.person));
}

#[test]
fn the_wants_are_founded_without_dirt_and_the_parts_are_off_by_default() {
    let want = |v: &Villager, a: u32, b: u32, ty: u8| v.p.m.store.find(a, b, ty).is_some();
    let off = Sim::build(&Spec::new(&mode(""), 1, 1));
    let on = Sim::build(&Spec::new(&mode("+rhwants+relief"), 1, 1));
    let (v0, v1) = (&off.folk[0], &on.folk[0]);
    let ids = v1.p.ids;
    assert!(!want(v0, ids.lonely, ids.person, lt::WANTS) && !want(v0, ids.cold, ids.comfort, lt::WANTS));
    assert!(want(v1, ids.lonely, ids.person, lt::WANTS) && want(v1, ids.cold, ids.comfort, lt::WANTS));
    assert!(!want(v1, ids.dirty, ids.water, lt::ASSOC));
    assert!(!off.setup.bridge.relief && on.setup.bridge.relief);
    assert!(off.folk.iter().all(|v| v.ext21 == MentalExt21::default()));
    assert_ne!(off.state_hash(), Sim::build(&Spec::new(&mode("+rhwants"), 1, 1)).state_hash());
    assert_ne!(Sim::build(&Spec::new(&mode("+rhwants"), 1, 1)).state_hash(), on.state_hash());
}

#[test]
fn relief_is_saved_and_a_loaded_run_goes_on_the_same() {
    let mut a = Sim::build(&Spec::new(&mode("+rhwants+relief+hearthname"), 1, 4));
    a.run_days(2, 1);
    assert!(a.folk.iter().any(|v| v.ext21.up > 0), "relief was learnt");
    let f = save(&mut a, &[]);
    let mut b = load(&f).expect("loads").sim;
    assert_eq!(a.state_hash(), b.state_hash());
    for (x, y) in a.folk.iter().zip(&b.folk) { assert_eq!(x.ext21, y.ext21); }
    a.run_days(1, 1); b.run_days(1, 1);
    assert_eq!(a.state_hash(), b.state_hash(), "a day after loading");
    // A broken file is refused, never half loaded: cut short anywhere, or a byte changed.
    for cut in [8, f.len() / 3, f.len() / 2, f.len() - 9, f.len() - 1] { assert!(load(&f[..cut]).is_err(), "cut at {cut}"); }
    for k in 1..24u64 {
        let at = (fv_mind_lab::rng::hash(7, k, 0, 0x0150) % f.len() as u64) as usize;
        let mut g = f.clone(); g[at] ^= 1 << (k % 8);
        assert!(load(&g).is_err(), "byte {at} changed");
    }
}

/// A hearth as a mind senses it (as `bridge::hearthlike`).
fn hearth(k: &fv_mind_lab::wild::bridge::Known) -> bool { k.look.stuff == fv_mind_lab::wild::sense::Stuff::Stone && k.look.size <= 1 }
fn ticks(s: &mut Sim, n: usize) { let o: Vec<usize> = (0..s.folk.len()).collect(); for _ in 0..n { s.step(1, &o); } }

#[test]
fn hearths_have_names_with_the_part_and_a_lit_fire_in_sight_is_credited() {
    let mut off = Sim::build(&Spec::new(&mode("+rhwants+relief"), 1, 1));
    let mut on = Sim::build(&Spec::new(&mode("+rhwants+relief+hearthname"), 1, 1));
    ticks(&mut off, 5); ticks(&mut on, 5);
    assert!(off.folk.iter().any(|v| v.mental.known.iter().any(hearth)), "hearths are seen");
    assert!(off.folk.iter().all(|v| v.mental.known.iter().filter(|k| hearth(k)).all(|k| k.id == 0)), "no name without the part");
    assert!(on.folk.iter().any(|v| v.mental.known.iter().any(|k| hearth(k) && k.id != 0 && k.kind == fv_mind_lab::wild::bridge::hearth_kind())));
    assert_ne!(off.state_hash(), on.state_hash());
    // Someone with a lit hearth in sight now: cold eased there links cold with that fire, and the
    // fire with comfort, as it does the place.
    let (i, fire) = (0..on.folk.len()).find_map(|i| {
        let v = &on.folk[i];
        if on.w.bodies[i].wanderer || on.w.age(i) < 16 * 365 { return None; }
        let m = &v.p.m;
        m.last.percepts.iter().find(|p| m.last.now(p) && v.mental.known.iter().any(|k| k.id == p.entity && k.view && hearth(k) && k.look.glow > 0)).map(|p| (i, p.node))
    }).expect("an adult with a lit hearth in sight");
    let v = &on.folk[i];
    let ids = v.p.ids;
    let a = eased(v, 2, 600, 200, false);
    assert_eq!(feels(&a, ids.cold, fire) - feels(v, ids.cold, fire), 400 * RELIEF_GAIN / 1000);
    assert_eq!(feels(&a, fire, ids.comfort) - feels(v, fire, ids.comfort), 400 * RELIEF_GAIN / 1000);
    // Asleep, the fire is still credited for a body need.
    let b = eased(v, 2, 600, 200, true);
    assert_eq!(feels(&b, fire, ids.comfort) - feels(v, fire, ids.comfort), 400 * RELIEF_GAIN / 1000);
}
