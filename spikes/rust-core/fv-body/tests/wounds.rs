//! Wounds on bodies (`wounds`): the blood they lose is in the ground, the badly
//! hurt go down and get up or die, and every book stays exact.

mod common;
use common::DM;
use fv_body::body::*;
use fv_body::units::*;
use fv_body::wounds::*;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;

fn scene() -> Sim { on(SOIL) }

fn on(ground: u8) -> Sim {
    let mut w = common::world(40, 24, 40, 7, celsius(15));
    fv_rot::subs::add_local(&mut w.subs);
    let soil = Cell::solid_of(ground, 1000, if ground == SOIL { 100 } else { 2 }, celsius(15), &w.subs);
    for z in 0..4 { for y in 0..24 { for x in 0..40 { common::set(&mut w, x, y, z, soil) } } }
    bond_all(&mut w, natural_bonds);
    Sim::new(w, Sky::NIGHT)
}

fn one(build: Build, z: i64) -> Bodies {
    let mut b = Bodies::default();
    b.add(Body::new(1, build, build.mass, [20 * DM + CELL / 2, 12 * DM + CELL / 2, z * DM], build.store_uj()));
    if z > 4 { b.list[0].mode = Mode::Fall { from_z: z * DM } }
    b
}

/// The body for `s` seconds, on the world's clock only (nothing here needs its
/// physics), books checked each second: what came of it.
fn run(sim: &mut Sim, bodies: &mut Bodies, s: u32) -> Vec<Outcome> {
    let mut all = Vec::new();
    for t in 0..s * 20 {
        sim.world.tick += 1;
        all.extend(bodies.step(sim).into_iter().map(|o| o.1));
        if t % 20 == 0 { check(sim, bodies) }
    }
    all
}

fn check(sim: &Sim, bodies: &Bodies) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
    assert!(sim.first_impossible().is_none(), "{:?}", sim.first_impossible());
    for b in &bodies.list { assert_eq!((b.gap(), b.first_impossible()), ((0, 0), None)) }
}

/// What a wound lets out is what the ground gets, less what is under a drop.
#[test]
fn blood_lost_is_blood_in_the_ground() {
    for build in [Build::MAN, Build::DEER, Build::FOX, Build::HARE] {
        let mut sim = scene();
        let mut bodies = one(build, 4);
        let lean = bodies.list[0].lean;
        bodies.wound(1, Cause::Blade, Site::Arm, Depth::Cut, &sim).unwrap();
        let mut let_out = 0;
        for _ in 0..300 {
            let was = bodies.list[0].wounds.lost_ul;
            run(&mut sim, &mut bodies, 1);
            let_out += (bodies.list[0].wounds.lost_ul as i64 - was as i64).max(0);
        }
        let b = &bodies.list[0];
        eprintln!("{:.1} kg: {} mL lost in 5 minutes, {} drops, {} µg to come", b.build.mass as f64 / 1e9, let_out / 1000, bodies.pours, b.bleeds);
        assert!(bodies.pours > 3 && b.bleeds < bleed::DROP && lean > b.lean && b.thirst > 0);
        assert_eq!((b.faint, b.mode.clone()), (Faint::No, Mode::Stand));
        // Its tissue's loss: blood's dry fifth, as lean tissue has it with its own water.
        let gone = (lean - b.lean) * 1000 / (203 * 33 / 10);
        assert!((gone - let_out * BLOOD).abs() < let_out * BLOOD / 20 + 2 * bleed::DROP, "{gone} µg of {}", let_out * BLOOD);
    }
}

/// With a big vessel cut he goes down within minutes, can do nothing, and dies:
/// told once, and his flesh lies where he fell.
#[test]
fn a_cut_vessel_brings_him_down_and_kills() {
    let mut sim = scene();
    let mut bodies = one(Build::MAN, 4);
    // Until the dice open one.
    for t in 0..200 {
        sim.world.tick = t;
        if bodies.wound(1, Cause::Blade, Site::Neck, Depth::Deep, &sim).unwrap().vessel { break }
        bodies.list[0].wounds = Default::default();
    }
    assert!(bodies.list[0].wounds.list[0].vessel);
    let (mut down, mut dead) = (None, None);
    for s in 0..1_200 {
        let o = run(&mut sim, &mut bodies, 1);
        if o.contains(&Outcome::Down) { assert!(down.replace(s).is_none(), "told once"); assert_eq!(bodies.act(1, Act::Stand, &mut sim), Some(Outcome::Refused)); }
        if o.contains(&Outcome::Collapsed) { assert!(dead.replace(s).is_none(), "told once"); }
    }
    let (down, dead) = (down.expect("he goes down"), dead.expect("he dies"));
    eprintln!("down at {down} s, dead at {dead} s");
    assert!((60..600).contains(&down) && down < dead && dead < 900);
    assert!(matches!(bodies.list[0].mode, Mode::Collapse(_)));
    let d = bodies.die(1, &mut sim).unwrap();
    assert!(!d.flesh.is_empty());
    check(&sim, &bodies);
}

/// One who has lost a third of it but no more bleeds no longer and lies
/// helpless, and can be saved and loaded so. With enough made good it gets up. So
/// does an animal.
#[test]
fn who_faints_gets_up_again() {
    for build in [Build::MAN, Build::DEER, Build::FOX] {
        let mut sim = scene();
        let mut bodies = one(build, 4);
        faint(&mut bodies);
        assert_eq!(run(&mut sim, &mut bodies, 10), [Outcome::Down], "{:?}", build.plan);
        assert_eq!(bodies.act(1, Act::Stand, &mut sim), Some(Outcome::Refused));
        let back = save::decode(&save::encode(&bodies)).unwrap();
        assert_eq!(back.digest(), bodies.digest());
        run(&mut sim, &mut bodies, 600);
        let b = &bodies.list[0];
        assert_eq!((b.faint, b.mode.clone()), (Faint::No, Mode::Stand));
        assert_eq!(bodies.act(1, Act::WalkTo { goal: [30 * DM, 12 * DM], speed: 50_000 }, &mut sim), None);
        run(&mut sim, &mut bodies, 1);
    }
}

/// Just too little blood to stay up.
fn faint(bodies: &mut Bodies) {
    let b = &mut bodies.list[0];
    b.wounds.lost_ul = Wounds::volume((b.build.mass / 1_000_000) as u32, species(&b.build)) * 301;
}

/// Getting up once it can is its mind's choice, where that mind does choose.
#[test]
fn who_faints_lies_until_he_chooses() {
    for build in [Build::MAN, Build::DEER] {
        let mut sim = scene();
        let mut bodies = one(build, 4);
        bodies.list[0].rise = Rise::Chosen;
        faint(&mut bodies);
        run(&mut sim, &mut bodies, 10);
        assert!(!bodies.list[0].can_rise());
        run(&mut sim, &mut bodies, 600);
        assert_eq!(bodies.list[0].faint, Faint::No);
        rises_when_asked(&mut sim, &mut bodies);
    }
}

/// It lies there, able to get up; asked, it does, and then waits to be asked
/// again the next time.
fn rises_when_asked(sim: &mut Sim, bodies: &mut Bodies) {
    assert!(bodies.list[0].can_rise() && bodies.list[0].mode != Mode::Stand, "got up by himself");
    let back = save::decode(&save::encode(bodies)).unwrap();
    assert_eq!(back.digest(), bodies.digest());
    let o = bodies.act(1, Act::Stand, sim);
    assert_ne!(o, Some(Outcome::Refused));
    run(sim, bodies, 5);
    assert_eq!((bodies.list[0].mode.clone(), bodies.list[0].rise, bodies.list[0].can_rise()), (Mode::Stand, Rise::Chosen, false));
}

/// One who fell and is down stays down, and is told of once.
#[test]
fn down_where_he_fell() {
    let mut sim = scene();
    let mut bodies = one(Build::MAN, 14);
    bodies.list[0].wounds.lost_ul = 4_550 * 320;
    let o = run(&mut sim, &mut bodies, 20);
    assert_eq!(o.iter().filter(|o| **o == Outcome::Down).count(), 1, "{o:?}");
    assert!(bodies.list[0].faint == Faint::Down && !o.contains(&Outcome::Up));
}

/// Getting up from a fall is a mind's choice too, once he is past the daze.
#[test]
fn who_falls_lies_until_he_chooses() {
    let mut sim = scene();
    let mut bodies = one(Build::MAN, 14);
    bodies.list[0].rise = Rise::Chosen;
    let mut dazed = false;
    let mut o = Vec::new();
    for _ in 0..20 {
        o.extend(run(&mut sim, &mut bodies, 1));
        if matches!(bodies.list[0].mode, Mode::Lie { ticks } if ticks > 0) { dazed = true; assert_eq!(bodies.act(1, Act::Stand, &mut sim), Some(Outcome::Refused)); }
    }
    assert!(!o.contains(&Outcome::Up) && (dazed || bodies.list[0].can_rise()));
    rises_when_asked(&mut sim, &mut bodies);
}

/// Bleeding as he falls, what he loses goes down to the ground or is written
/// down: none is missing.
#[test]
fn blood_lost_in_the_air_is_counted() {
    let mut sim = scene();
    let mut bodies = one(Build::MAN, 36);
    bodies.wound(1, Cause::Blade, Site::Leg, Depth::Deep, &sim).unwrap();
    let mut out = 0;
    let mut from_air = 0;
    for _ in 0..40 {
        let (p, m) = (bodies.pours, bodies.list[0].mass());
        sim.world.tick += 1;
        bodies.step(&mut sim);
        // (A breath is far less than a drop.)
        if bodies.pours > p { out += (m - bodies.list[0].mass()) / bleed::DROP * bleed::DROP; if matches!(bodies.list[0].mode, Mode::Fall { .. }) { from_air += 1 } }
        check(&sim, &bodies);
    }
    let b = &bodies.list[0];
    let lost = b.wounds.lost_ul as i64 * BLOOD;
    assert!(lost > bleed::DROP && from_air + bodies.pours > 0);
    assert!((out + b.unbled + b.bleeds - lost).abs() < 2 * bleed::DROP, "{out} poured, {} held and {} to come, of {lost}", b.unbled, b.bleeds);
}

/// A healed body is whole again, and dry ones make blood slowly.
#[test]
fn healing_ends_and_the_dry_make_blood_slowly() {
    let mut sim = scene();
    let mut bodies = one(Build::MAN, 4);
    bodies.list[0].wounds.lost_ul = 50;
    run(&mut sim, &mut bodies, 3);
    assert_eq!(bodies.list[0].wounds, Wounds::default());
    let mut b = bodies.list[0].clone();
    assert_eq!(refill(&b), 1000);
    b.thirst = b.build.mass / 1000 * DRY / 2;
    assert!((499..=501).contains(&refill(&b)));
    b.thirst *= 3;
    assert_eq!(refill(&b), 0);
}

/// A hard landing wounds, a hop down doesn't.
#[test]
fn a_hard_fall_wounds() {
    for (z, hurt) in [(14, false), (36, true)] {
        let mut sim = scene();
        let mut bodies = one(Build::MAN, z);
        let o = run(&mut sim, &mut bodies, 3);
        assert!(o.iter().any(|o| matches!(o, Outcome::Fell { .. })));
        assert_eq!(!bodies.list[0].wounds.list.is_empty(), hurt, "from {z} dm: {o:?}");
        assert!(bodies.list[0].wounds.list.iter().all(|w| w.cause == Cause::Fall));
    }
    assert_eq!(of_fall(0, 0), None);
    assert_eq!(of_fall(1000, 0), Some((Site::Leg, Depth::Deep)));
}

/// Dying of anything else, or already down, is told once too.
#[test]
fn the_fallen_can_die() {
    let mut sim = scene();
    let mut bodies = one(Build::WOMAN, 4);
    bodies.list[0].wounds.lost_ul = Wounds::volume(55_000, species(&Build::WOMAN)) * 350;
    assert_eq!(run(&mut sim, &mut bodies, 10), [Outcome::Down]);
    assert!(bodies.collapse(1, &sim) && !bodies.collapse(1, &sim));
    assert_eq!(run(&mut sim, &mut bodies, 5), [Outcome::Collapsed]);
}

/// On bare rock it stays on him, once and for all: it isn't poured later.
#[test]
fn on_rock_it_is_written_down() {
    let mut sim = on(STONE);
    let mut bodies = one(Build::MAN, 4);
    let m = bodies.list[0].lean;
    bodies.wound(1, Cause::Blade, Site::Arm, Depth::Cut, &sim).unwrap();
    run(&mut sim, &mut bodies, 60);
    let b = &bodies.list[0];
    let lost = b.wounds.lost_ul as i64 * BLOOD;
    assert!(lost > 0 && bodies.pours == 0 && b.lean == m);
    assert!(b.bleeds < bleed::DROP && (b.unbled + b.bleeds - lost).abs() < lost / 20, "{} and {} of {lost}", b.unbled, b.bleeds);
}

/// One who faints as he gets up is down again: he gets up when his mind chooses to
/// anew, not by himself for having been asked before. (WO31's soak saw it.) A man
/// from a faint and from a fall; a roe from a fall (from a faint it is up at once, so
/// it can't faint on the way).
#[test]
fn who_faints_getting_up_chooses_again() {
    for (what, build, fell) in [("a man who fainted", Build::MAN, false), ("a man who fell", Build::MAN, true), ("a roe that fell", Build::DEER, true)] {
        let mut sim = scene();
        let mut bodies = one(build, if fell { 14 } else { 4 });
        bodies.list[0].rise = Rise::Chosen;
        if !fell { faint(&mut bodies) }
        for _ in 0..700 { if bodies.list[0].can_rise() && bodies.list[0].mode != Mode::Stand { break } run(&mut sim, &mut bodies, 1); }
        assert!(bodies.list[0].can_rise(), "{what}: never able to");
        assert_ne!(bodies.act(1, Act::Stand, &mut sim), Some(Outcome::Refused), "{what}");
        sim.step();
        bodies.step(&mut sim);
        let b = &bodies.list[0];
        assert!(matches!(b.mode, Mode::Lie { ticks } if ticks > 0) && b.rise == Rise::Asked, "{what}: getting up, {:?}", b.mode);
        faint(&mut bodies);
        let (mut up, mut down) = (0, 0);
        for _ in 0..620 { for o in run(&mut sim, &mut bodies, 1) { up += (o == Outcome::Up) as u32; down += (o == Outcome::Down) as u32 } }
        assert_eq!((down, bodies.list[0].faint, bodies.list[0].rise, up), (1, Faint::No, Rise::Chosen, 0), "{what}");
        rises_when_asked(&mut sim, &mut bodies);
    }
}

/// One who fainted, came to, and dies as he still lies there is told of as any dead
/// (he used to lie there for ever, neither risen nor dead).
#[test]
fn who_came_to_and_dies_lying_there_is_told_of() {
    let mut sim = scene();
    let mut bodies = one(Build::MAN, 4);
    bodies.list[0].rise = Rise::Chosen;
    faint(&mut bodies);
    for _ in 0..700 { if bodies.list[0].can_rise() { break } run(&mut sim, &mut bodies, 1); }
    assert!(bodies.list[0].can_rise() && matches!(bodies.list[0].mode, Mode::Collapse(_)), "{:?}", bodies.list[0].mode);
    assert!(bodies.collapse(1, &sim), "he dies");
    assert!(!bodies.collapse(1, &sim), "once");
    assert_eq!(run(&mut sim, &mut bodies, 5), [Outcome::Collapsed]);
}
