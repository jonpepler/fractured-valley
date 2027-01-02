//! People and animals are heard by what their bodies do, and by nothing else.
#![cfg(feature = "bodies")]

use fv_body::{body::*, units::*, Act as Does, Bodies};
use fv_core::substance::*;
use fv_core::world::World;
use fv_core::{cell::Cell, sim::Sim};
use fv_sound::creatures::Creatures;
use fv_sound::ground::{self, Ground};
use fv_sound::scenes::{path, Lie};
use fv_sound::strike::{Landing, Pad};
use fv_sound::tread::{Limb, Print, Sole};
use fv_sound::{Act, Event, Kind};

/// A run of `ticks`, giving each tick's events to `see`, `then` acting before each.
fn run(sim: &mut Sim, bodies: &mut Bodies, ticks: u64, mut then: impl FnMut(u64, &mut Sim, &mut Bodies), mut see: impl FnMut(&Sim, &Bodies, &[Event])) {
    let mut c = Creatures::default();
    c.sense(sim, &bodies.list);
    for t in 0..ticks {
        then(t, sim, bodies);
        bodies.write_loads(&mut sim.world);
        sim.step();
        bodies.step(sim);
        let ev = c.sense(sim, &bodies.list);
        see(sim, bodies, &ev);
    }
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
}

/// One walk along `lie`: all that its feet and legs sounded.
fn walk(build: Build, lie: Lie, v: i64) -> Vec<Event> {
    let (mut sim, _) = path(lie);
    let mut b = Bodies::default();
    let id = b.place(8, 16, 5, build, &sim.world);
    let mut all = Vec::new();
    run(&mut sim, &mut b, 50, |t, sim, b| if t == 0 { b.act(id, Does::WalkTo { goal: [8_800_000, 1_650_000], speed: mm_s(v) }, sim); }, |_, _, ev| all.extend(ev.iter().filter(|e| e.kind != Kind::Voice).cloned()));
    all
}

fn steps(ev: &[Event]) -> i64 { ev.iter().filter(|e| matches!(e.cause.unwrap().act, Act::Lands(_))).count() as i64 }
fn cracks(ev: &[Event]) -> i64 { ev.iter().filter_map(|e| e.strike.as_ref()).map(|s| s.crunch.pj).sum() }

fn food(kind: u8, water: i64, w: &World) -> Held {
    let c = Cell::solid_of(kind, 1000, water, fv_core::units::celsius(15), &w.subs);
    let share = |v: i64| (v as i128 * 4_000_000 / (c.solid_mass().0 + c.water.0) as i128) as i64;
    let solid = c.solid.map(|v| share(v.0));
    // (Its warmth aside: a mouth is what is asked about here.)
    let energy = q_of_uj(solid[0] * w.subs[kind as usize].volatile_chemical.0 + solid[1] * CHAR_CHEMICAL.0);
    Held { substance: kind, solid, water: share(c.water.0), energy }
}

#[test]
fn every_sound_names_an_act_that_happened_and_without_creatures_there_is_none() {
    let (mut sim, _) = path(Lie::Litter);
    let mut b = Bodies::default();
    let walker = b.place(8, 20, 7, Build::MAN, &sim.world);
    let deer = b.place(8, 8, 7, Build::DEER, &sim.world);
    let tit = b.place(20, 26, 7, Build::GREAT_TIT, &sim.world);
    let still = b.place(60, 26, 7, Build::WOMAN, &sim.world);
    let (mut acts, mut heard) = (std::collections::BTreeMap::new(), 0);
    let mut before = b.clone();
    run(&mut sim, &mut b, 160, |t, sim, b| match t {
        2 => { b.act(walker, Does::WalkTo { goal: [6_000_000, 2_050_000], speed: mm_s(1_400) }, sim); b.act(deer, Does::WalkTo { goal: [8_000_000, 850_000], speed: mm_s(1_500) }, sim); }
        10 => { b.act(tit, Does::FlyTo { goal: [6_000_000, 2_650_000, 900_000] }, sim); }
        // Everyone goes: nobody is left to make a sound.
        120 => b.list.clear(),
        _ => {}
    }, |sim, b, ev| {
        for e in ev {
            let c = e.cause.expect("a creature's sound without a cause");
            assert_eq!(c.tick, sim.world.tick);
            let (now, was) = (b.list.iter().find(|b| b.id == c.who).expect("nobody by that name"), before.list.iter().find(|b| b.id == c.who).unwrap());
            assert!(c.who != still || c.act == Act::Breathes, "she stood still all along: {c:?}");
            match c.act {
                Act::Lands(k) => assert!(now.foot(k as usize).is_some() && now.foot(k as usize) != was.foot(k as usize), "{c:?}: that foot didn't come down"),
                Act::Slaps(k) | Act::Presses(k) => assert!(now.foot(k as usize).is_some()),
                Act::Brushes => assert_ne!(now.pos, was.pos),
                Act::Flaps => assert!(fv_body::fly::airborne(now)),
                Act::ComesDown => assert!(fv_body::fly::airborne(was) && !fv_body::fly::airborne(now)),
                // (Everyone breathes, for what their bodies burn.)
                Act::Breathes => assert!(now.store < was.store),
                a => panic!("nobody did {a:?}"),
            }
            *acts.entry(format!("{:?} {}", c.act, c.who)).or_insert(0) += 1;
            heard += 1;
        }
        if b.list.is_empty() { assert!(ev.is_empty(), "a sound with nobody there: {ev:?}") }
        before = b.clone();
    });
    eprintln!("{heard} sounds: {acts:?}");
    for (who, what) in [(walker, "Lands"), (deer, "Presses"), (tit, "Flaps")] { assert!(acts.keys().any(|k| k.starts_with(what) && k.ends_with(&who.to_string())), "{what} of {who} never heard: {acts:?}") }
}

#[test]
fn a_heavier_and_a_faster_foot_is_louder() {
    // Energy of a step on dry soil, where only the blow and the grit sound.
    let each = |b, v| { let e = walk(b, Lie::Soil(80), v); e.iter().map(|e| e.strength).sum::<i64>() / steps(&e) };
    let (man, child, running) = (each(Build::MAN, 1_400), each(Build::child(false, 6), 1_400), each(Build::MAN, 3_000));
    eprintln!("a step: man {man} pJ, child {child}, man running {running}");
    assert!(man > 2 * child && running > 2 * man);
}

#[test]
fn a_step_cracks_what_is_dry_and_only_packs_what_is_wet() {
    let each = |lie| { let e = walk(Build::MAN, lie, 1_400); cracks(&e) / steps(&e) };
    let (rock, wet, dry, litter) = (each(Lie::Rock), each(Lie::Soil(300)), each(Lie::Soil(60)), each(Lie::Litter));
    eprintln!("cracking a step, pJ: rock {rock}, wet soil {wet}, dry soil {dry}, litter {litter}");
    assert_eq!((rock, wet), (0, 0));
    assert!(dry > 0 && litter > 20 * dry);
}

#[test]
fn a_footprint_is_as_deep_as_the_load_says() {
    let subs = table();
    let man = Sole::person(65.0, 1.64);
    let heel = man.heel.unwrap().pad;
    // (Set down with no speed to speak of, then the weight.)
    let set_down = |g: &Ground| Print { landing: Landing::soft(1e-3, 1e-3, heel, true, g), ..Print::default() };
    let depth = |water, load| { let mut p = set_down(&Ground::soil(&subs, water)); p.press(load, 1); p.landing.unwrap().sunk()[1] };
    // Firm ground takes a heel standing on the tops of its crumbs; mud lets it
    // in past them, deeper the heavier.
    let (firm, mud, heavier) = (depth(100, 700.0), depth(300, 700.0), depth(300, 1_400.0));
    eprintln!("a heel sinks {:.1} mm in firm soil, {:.1} in mud, {:.1} under twice the load", firm * 1e3, mud * 1e3, heavier * 1e3);
    assert!(firm < 0.002 && mud > 0.008 && heavier > mud);
    // The same ground pressed as hard again gives nothing more.
    let mut p = set_down(&Ground::soil(&subs, 100).under(LEAVES, ground::tangle(0.05, 0.03, 80)));
    assert!(p.press(700.0, 1).pj > 0);
    assert_eq!(p.press(700.0, 1).pj, 0);
}

#[test]
fn a_heel_on_rock_stops_as_measured() {
    // On rock there is only the pad. One that loses nothing: hardest after the
    // 17.5 ms that were measured, and as hard as its law says, 3/2·mv²/x at its
    // deepest x = v·17.5 ms/1.402.
    let subs = table();
    let rock = Ground::bare(STONE, fv_sound::material::of(STONE, &subs, 0));
    let (kg, v) = (0.063 * 77.0, 0.57);
    let pad = Pad { loss: 0.0, ..Pad::stopping(35e-4, kg, v, 0.0175) };
    let l = Limb { kg, pad }.land(&rock, v, true, None).unwrap();
    let hard = 1.5 * kg * v * v / (v * 0.0175 / 1.402);
    eprintln!("hardest after {} µs, {:.1} N against {hard:.1}", l.peak_us, l.peak_n);
    // (The first touch is counted from a hundredth of the push on.)
    assert!((l.peak_us as f64 / 17_500.0 - 1.0).abs() < 0.1 && (l.peak_n / hard - 1.0).abs() < 0.05);
    // Flesh loses some of it: it is let go sooner and more weakly, so all it is
    // given in the end is less than twice what it brought.
    let flesh = Sole::person(77.0, 1.7).heel.unwrap().land(&rock, v, true, None).unwrap();
    let push = |l: &Landing| { let s = l.tell(0, 0).unwrap(); 2.0 / core::f64::consts::PI * l.peak_n * s.thump.us as f64 * 1e-6 / (kg * v) };
    eprintln!("given back: {:.2} of its speed, and {:.2} by flesh", push(&l) - 1.0, push(&flesh) - 1.0);
    assert!((push(&l) - 2.0).abs() < 0.08 && (1.4..1.85).contains(&push(&flesh)));
}

/// Feet and stones land by one rule: a soft thing made ever harder, and no
/// heavier, comes to sound as a hard one its size does.
#[test]
fn a_foot_is_a_soft_stone() {
    let subs = table();
    let soil = Ground::soil(&subs, 150);
    let heel = Sole::person(65.0, 1.64).heel.unwrap();
    let mut was = (u32::MAX, 0i64);
    for harder in [1.0, 10.0, 100.0, 1_000.0, 100_000.0] {
        let l = Limb { pad: Pad { stiff: heel.pad.stiff * harder, ..heel.pad }, ..heel }.land(&soil, 0.6, true, None).unwrap().tell(0, 0).unwrap();
        eprintln!("{harder} times as stiff: stops in {} µs, click {} pJ, thump {} pJ", l.click.us, l.click.pj, l.thump.pj);
        assert!(l.click.us <= was.0 && l.click.pj >= was.1);
        was = (l.click.us, l.click.pj);
    }
    // (A stone of its weight and width: 4 kg on 32 cm², from the code for stones.)
    let stone = { let m = fv_sound::material::of(STONE, &subs, 0); let h = (heel.kg / m.density / (heel.pad.area)).max(0.01); let side = heel.pad.area.sqrt(); let r = fv_sound::modes::Making::new(&[fv_sound::modes::Lump { at: [0, 0, 0], fill: 1.0 }], [side, side, h], &m, 512).unwrap().hurry(&mut i64::MAX.clone()); fv_sound::strike::Landing::new(std::rc::Rc::new(r), &m, &soil, fv_sound::strike::Fall { up: [0.0, 0.0, 1.0], speed: 0.6, spin: [0.0; 3], grass: false, rattle: false }, 1, 1).map(|mut l| { l.go(&mut i64::MAX.clone(), f64::INFINITY, &mut |_, _, _, _| {}); l.tell(0, 0).unwrap() }).unwrap() };
    eprintln!("a stone of that weight: {} µs, click {} pJ, thump {} pJ", stone.click.us, stone.click.pj, stone.thump.pj);
    assert!((0.3..3.0).contains(&(was.0 as f64 / stone.click.us as f64)));
}

#[test]
fn dry_food_cracks_and_wet_food_tears() {
    let chewed = |kind, water| {
        let (mut sim, _) = path(Lie::Rock);
        let mut b = Bodies::default();
        let id = b.place(20, 16, 5, Build::MAN, &sim.world);
        let h = food(kind, water, &sim.world);
        // (What it holds came from outside this world: into its own books.)
        let body = b.get_mut(id).unwrap();
        body.taken += h.energy;
        body.taken_mass += h.mass();
        body.hands[0] = Some(h);
        let mut all = Vec::new();
        run(&mut sim, &mut b, 270, |t, sim, b| if t == 2 { assert_eq!(b.act(id, Does::Eat { hand: 0 }, sim), None) }, |_, b, ev| {
            let ev: Vec<Event> = ev.iter().filter(|e| e.cause.unwrap().act != Act::Breathes).cloned().collect();
            for e in &ev { assert_eq!(e.kind, Kind::Mouth); assert!(matches!(b.list[0].mode, Mode::Eat(_)) || e.cause.unwrap().act == Act::Swallows) }
            all.extend(ev);
        });
        let of = |a| all.iter().filter(|e| e.cause.unwrap().act == a).map(|e| e.strength).collect::<Vec<_>>();
        (of(Act::Bites), of(Act::Chews), of(Act::Swallows))
    };
    // (Grass for both, dry as hay and wet: a twig is no food, and is refused.)
    let (dry, wet) = (chewed(GRASS, 60), chewed(GRASS, 2_000));
    eprintln!("dry {dry:?}\nwet {wet:?}");
    assert!(dry.1.len() >= 8 && dry.2.len() == 1 && !wet.0.is_empty());
    assert!(dry.0[0] > 5 * wet.0[0] && dry.1[0] > 5 * wet.1[0]);
    // It is softer by the end of the mouthful.
    assert!(dry.1.last().unwrap() < &(dry.1[0] / 2));
}

/// A man falls, and in one run starts to die in mid-air. Nothing lands before it
/// meets the ground: he falls the rest of the way joint by joint, and only they
/// are heard.
#[test]
fn a_man_who_dies_as_he_falls_is_heard_when_he_strikes_and_not_before() {
    let fall = |dies: Option<u64>| {
        let (mut sim, _) = path(Lie::Soil(150));
        let mut b = Bodies::default();
        let id = b.place(20, 16, 5, Build::MAN, &sim.world);
        let ground = b.get_mut(id).unwrap().pos[2];
        let man = b.get_mut(id).unwrap();
        man.pos[2] += 2_000_000;
        man.mode = Mode::Fall { from_z: man.pos[2] };
        let mut all = Vec::new();
        run(&mut sim, &mut b, 60, |t, sim, b| if dies == Some(t) { assert!(b.collapse(id, sim)) }, |_, b, ev| {
            for e in ev { let c = e.cause.unwrap(); if matches!(c.act, Act::ComesDown | Act::Slumps(_)) { all.push((c.act, c.tick, b.list[0].pos[2] - ground)) } }
        });
        all
    };
    let (lives, dies) = (fall(None), fall(Some(5)));
    eprintln!("lives {lives:?}\ndies {dies:?}");
    assert!(lives.len() == 1 && lives[0].0 == Act::ComesDown && lives[0].2.abs() < 100_000, "one landing, on the ground: {lives:?}");
    assert!(!dies.is_empty() && dies.iter().all(|a| matches!(a.0, Act::Slumps(_))), "only joints strike: {dies:?}");
    assert!(dies[0].1 > 8, "in mid-air: {dies:?}");
}

/// Nobody breathes who burns nothing.
#[test]
fn a_body_that_burns_nothing_takes_no_breath() {
    let (mut sim, _) = path(Lie::Rock);
    let mut b = Bodies::default();
    let id = b.place(20, 16, 5, Build::MAN, &sim.world);
    let mut was = (0, 0);
    let (mut alive, mut spent) = (0, 0);
    let mut c = Creatures::default();
    for t in 0..400 {
        sim.step();
        // (From tick 200 on his body is held still from outside: it isn't stepped,
        // so nothing in it is spent.)
        if t < 200 { b.step(&mut sim); }
        let n = c.sense(&sim, &b.list).iter().filter(|e| e.kind == Kind::Voice).count();
        let man = b.get_mut(id).unwrap();
        let now = (man.store, man.stomach);
        if t > 0 && now == was { spent += n } else { alive += n }
        was = now;
    }
    eprintln!("{alive} ticks of breath as he burnt, {spent} when he didn't");
    assert!(alive > 50 && spent == 0);
}
