//! Fire as the mind's own acts (lead note mqw1, piece 2): `Action::Light` and `Action::Tend`. No
//! mind chooses them yet, so every run is as before; here a deed that carries one becomes the
//! body's act at that hearth, named since `hearthname`.
use fv_mind_lab::mind::Action;
use fv_mind_lab::wild::bridge::{translate_action, BridgeCfg};
use fv_mind_lab::wild::sense::{Act, Stuff};
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM};
use fv_mind_lab::wild::world::{DAY_S, TICK};

#[test]
fn a_light_or_a_tend_at_a_named_hearth_becomes_the_bodys_act() {
    let mut s = Sim::build(&Spec::new(&expand_mode(&format!("{GAME_ARM}+hearthname")), 1, 3));
    let o: Vec<usize> = (0..s.people()).collect();
    let cfg: BridgeCfg = s.setup.bridge.clone();
    let hearth = |l: &fv_mind_lab::wild::sense::Look| l.stuff == Stuff::Stone && l.size <= 1;
    let mut found = None;
    for _ in 0..2 * DAY_S / TICK {
        s.step(1, &o);
        found = (0..s.folk.len()).find_map(|i| {
            let b = &s.w.bodies[i];
            if !b.alive || b.wanderer || b.asleep || !s.w.adult(i) { return None; }
            let k = s.folk[i].mental.known.iter().find(|k| k.view && k.id != 0 && k.secs <= 20 && hearth(&k.look))?;
            let w = s.folk[i].mental.known.iter().find(|k| k.view && k.id != 0 && k.fixed && k.look.stuff == Stuff::Wood).map(|k| k.id);
            Some((i, k.id, k.h, w))
        });
        if found.is_some() { break; }
    }
    let (i, id, h, wood) = found.expect("an adult by a named hearth");
    let f = fv_mind_lab::wild::feed::build(&s.w, i).0;
    assert_eq!(translate_action(&mut s.folk[i].clone(), Action::Light { entity: id }, &f, &cfg), Act::LightFire(h));
    assert_eq!(translate_action(&mut s.folk[i].clone(), Action::Tend { entity: id }, &f, &cfg), Act::Tend(h));
    // At anything but a hearth, or a thing it doesn't know, it is no fire act.
    if let Some(w) = wood { assert!(!matches!(translate_action(&mut s.folk[i].clone(), Action::Light { entity: w }, &f, &cfg), Act::LightFire(_) | Act::Tend(_))); }
    let a = translate_action(&mut s.folk[i].clone(), Action::Tend { entity: u32::MAX - 1 }, &f, &cfg);
    assert!(!matches!(a, Act::LightFire(_) | Act::Tend(_)), "a thing it doesn't know: {a:?}");
}

#[test]
fn fire_acts_need_the_body_standing() {
    assert!(fv_mind_lab::mind::needs_standing(&Action::Light { entity: 1 }));
    assert!(fv_mind_lab::mind::needs_standing(&Action::Tend { entity: 1 }));
}
