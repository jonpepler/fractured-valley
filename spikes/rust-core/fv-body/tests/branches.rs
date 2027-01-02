//! A living branch too thin for whoever is on it gives way under them
//! (`Bodies::snap_branches`).

mod common;
use common::DM;
use fv_body::body::{Body, Build, Mode, Outcome};
use fv_body::units::*;
use fv_body::{Act, Bodies};
use fv_core::cell::{Cell, BOND_X};
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::{KINDLING, STONE, WOOD};
use fv_core::units::celsius;
use fv_core::world::World;

/// Two stone walls 2 m high with a gap 1 m wide between them, a branch of `of` laid over it.
fn scene(of: u8) -> Sim {
    let mut w = common::world(40, 16, 48, 7, celsius(15));
    let [stone, branch] = [(STONE, 2), (of, 100)].map(|(s, wet)| Cell::solid_of(s, 1000, wet, celsius(15), &w.subs));
    for y in 0..16 { for x in 0..40 { for z in 0..if (15..25).contains(&x) { 2 } else { 22 } { common::set(&mut w, x, y, z, stone) } } }
    for x in 15..25 { for y in 7..9 { common::set(&mut w, x, y, 21, branch) } }
    bond_all(&mut w, natural_bonds);
    // (Held at both ends, as if it grew there.)
    for y in 7 * common::S..9 * common::S { for x in 15 * common::S - 1..25 * common::S { for z in 21 * common::S..22 * common::S { w.get_mut(x, y, z).bonds |= BOND_X } } }
    Sim::new(w, Sky::NIGHT)
}

/// The whole branch, if all that is on it comes to more than `mn`.
fn all_or_none(w: &World, on: &[([usize; 3], i64)], mn: Option<i64>) -> Vec<Vec<[usize; 3]>> {
    if on.iter().map(|o| o.1).sum::<i64>() <= mn.unwrap_or(i64::MAX) { return Vec::new() }
    let of = |c: &[usize; 3]| matches!(w.get(c[0], c[1], c[2]).substance, WOOD | KINDLING);
    vec![(0..w.nz).flat_map(|z| (0..w.ny).flat_map(move |y| (0..w.nx).map(move |x| [x, y, z]))).filter(of).collect()]
}

/// Goes over the branch, which bears `mn`; the books checked every tick.
fn over(build: Build, of: u8, mn: Option<i64>) -> (Vec<Outcome>, usize, Body) {
    let mut sim = scene(of);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, build, build.mass, [10 * DM + CELL / 2, 8 * DM, 22 * DM], build.store_uj()));
    assert_eq!(bodies.act(1, Act::WalkTo { goal: [30 * DM, 8 * DM], speed: mm_s(800) }, &mut sim), None);
    let (mut out, mut broke) = (Vec::new(), 0);
    for tick in 0..200 {
        let n = bodies.snap_branches(&mut sim, |w, on| { assert!(on.iter().all(|(c, _)| w.get(c[0], c[1], c[2]).substance == of)); all_or_none(w, on, mn) });
        broke += n;
        bodies.write_loads(&mut sim.world);
        sim.step();
        out.extend(bodies.step(&mut sim).into_iter().map(|o| o.1));
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        assert_eq!(sim.bodies.first_impossible(&sim.world.subs), None);
    }
    (out, broke, bodies.list.remove(0))
}

/// A bough that bears three times a man's weight holds one walking over it, and so does wood that no
/// living tree answers for. One that bears a tenth of it breaks under him, and he falls the
/// 2 m to the ground between the walls. A fox crosses that one.
#[test]
fn a_branch_breaks_under_who_is_too_heavy_for_it() {
    let man = Build::MAN.mass / 1_000_000 * 981 / 100; // mN
    for (what, build, mn, breaks) in [("a bough", Build::MAN, Some(3 * man), false), ("dead wood", Build::MAN, None, false), ("a thin branch", Build::MAN, Some(man / 10), true), ("a fox on it", Build::FOX, Some(4 * man / 10), false)] {
        let (out, broke, b) = over(build, WOOD, mn);
        eprintln!("{what}: {out:?}, {broke} limbs broke, at z {} mm", b.pos[2] / 1000);
        assert_eq!(broke > 0, breaks, "{what}");
        if breaks {
            assert!(out.iter().any(|o| matches!(o, Outcome::Fell { drop, .. } if *drop > 15 * DM)), "{what}: {out:?}");
            assert!(b.pos[2] <= 5 * DM, "{what}: down between the walls");
        } else { assert_eq!((out, b.pos[2], b.mode), (vec![Outcome::Arrived], 22 * DM, Mode::Stand), "{what}") }
    }
}

/// Twigs too, which are kindling to the engine.
#[test]
fn a_twig_breaks_as_wood_does() {
    let (out, broke, _) = over(Build::MAN, KINDLING, Some(3_800));
    assert!(broke > 0 && out.iter().any(|o| matches!(o, Outcome::Fell { .. })), "{broke}: {out:?}");
}

/// Whatever else he is at up there, he comes down when it breaks, standing or
/// sitting.
#[test]
fn it_breaks_whatever_he_does_on_it() {
    use fv_body::wild::Posture;
    for act in [None, Some(Act::Posture(Posture::Sit))] {
        let mut sim = scene(WOOD);
        let mut bodies = Bodies::default();
        bodies.add(Body::new(1, Build::MAN, Build::MAN.mass, [20 * DM, 8 * DM, 22 * DM], Build::MAN.store_uj()));
        let mut out = Vec::new();
        for tick in 0..260 {
            if tick == 5 { if let Some(a) = act.clone() { assert_eq!(bodies.act(1, a, &mut sim), None) } }
            let holds = if tick < 100 { 5_000_000 } else { 50_000 };
            let n = bodies.snap_branches(&mut sim, |w, on| all_or_none(w, on, Some(holds)));
            assert!(tick >= 100 || n == 0, "{n} broke before they were weak");
            bodies.write_loads(&mut sim.world);
            sim.step();
            out.extend(bodies.step(&mut sim).into_iter().map(|o| o.1));
            assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        }
        assert!(out.iter().any(|o| matches!(o, Outcome::Fell { drop, .. } if *drop > 15 * DM)) && bodies.list[0].pos[2] <= 5 * DM, "{act:?}: {out:?}");
    }
}

/// Dropped `dm` onto the middle of the branch, which bears `mn` on it: what came of it, how many limbs broke, the
/// body, and its landings. The books checked every tick.
fn drop_onto(build: Build, dm: i64, mn: i64) -> (Vec<Outcome>, usize, Body, Vec<fv_body::land::Landing>) {
    let mut sim = scene(WOOD);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, build, build.mass, [20 * DM, 8 * DM, (22 + dm) * DM], build.store_uj()));
    if dm > 0 { bodies.list[0].mode = Mode::Fall { from_z: (22 + dm) * DM } }
    let (mut out, mut broke, mut landings) = (Vec::new(), 0, Vec::new());
    for tick in 0..80 {
        broke += bodies.snap_branches(&mut sim, |w, on| all_or_none(w, on, Some(mn)));
        assert_eq!((bodies.list[0].gap(), bodies.list[0].first_impossible()), ((0, 0), None), "tick {tick}");
        bodies.write_loads(&mut sim.world);
        sim.step();
        out.extend(bodies.step(&mut sim).into_iter().map(|o| o.1));
        landings.extend(bodies.landings(sim.world.tick).map(|l| *l.1));
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "tick {tick}");
        assert_eq!((bodies.list[0].gap(), bodies.list[0].first_impossible()), ((0, 0), None), "tick {tick}");
    }
    (out, broke, bodies.list.remove(0), landings)
}

/// A limb that holds six times a man's weight bears him standing, and dropped on from a hand's
/// breadth; dropped on from two metres it breaks, and he goes on through it to the ground 2 m down, slower than if it
/// had not been there and faster than if it had stopped him. A bough five times as strong catches him.
#[test]
fn a_fall_breaks_a_branch_that_bears_him_standing() {
    let man = Build::MAN.mass / 1_000_000 * 981 / 100; // mN
    for dm in [0, 1] {
        let (out, broke, b, _) = drop_onto(Build::MAN, dm, 6 * man);
        assert_eq!((broke, b.pos[2]), (0, 22 * DM), "from {dm} dm: {out:?}");
    }
    let (out, broke, b, l) = drop_onto(Build::MAN, 20, 6 * man);
    println!("limb of 6 weights, from 2 m: {out:?}, {l:?}");
    let Some(Outcome::Fell { drop, speed, .. }) = out.iter().find(|o| matches!(o, Outcome::Fell { .. })) else { panic!("{out:?}") };
    assert_eq!((broke, *drop, l.len()), (1, 40 * DM, 1), "one fall, all the way");
    assert!(b.pos[2] == 2 * DM && l[0].cell[2] < 2 * common::S as i64);
    let free = |dm: i64| isqrt(2 * G as i128 * (dm * DM) as i128) as i64;
    assert!(*speed < free(40) - free(40) / 50 && *speed > free(20), "{speed} of {}", free(40));
    let (out, broke, b, l) = drop_onto(Build::MAN, 20, 30 * man);
    assert_eq!((broke, b.pos[2], l.len()), (0, 22 * DM, 1), "{out:?}");
    // A tit may drop on one that bears a twentieth of him.
    let (out, broke, b, _) = drop_onto(Build::GREAT_TIT, 5, man / 20);
    assert_eq!((broke, b.pos[2]), (0, 22 * DM), "{out:?}");
}

/// A real birch, nine years old: a limb too thin for a man breaks off whole when he is set down
/// on it, the books exact, and bears a great tit. (He may be left on what is beside it.)
/// (With 10 cm cells: fv-plants' figures are for those, and it has no 5 cm ones yet, WO25.)
#[cfg(not(feature = "cell-5cm"))]
#[test]
fn a_limb_of_a_birch_breaks_under_a_man_and_not_a_tit() {
    let g = fv_plants::nursery::grow(fv_plants::species::BIRCH, 9, 1);
    let reach = g.cells.iter().flat_map(|(p, _)| [p[0].abs(), p[1].abs()]).max().unwrap() as usize;
    let (n, nz) = ((2 * reach + 16).next_multiple_of(8), (g.stats.height_cells as usize + 48).next_multiple_of(8));
    for (build, breaks) in [(Build::MAN, true), (Build::GREAT_TIT, false)] {
        let mut w = World::new(n, n, nz, 1, celsius(15));
        let subs = w.subs.clone();
        for y in 0..n { for x in 0..n { for z in 0..16 { w.set(x, y, z, Cell::solid_of(fv_core::substance::SOIL, 1_000, 150, celsius(15), &subs)) } } }
        bond_all(&mut w, natural_bonds);
        let mut sim = Sim::new(w, Sky::NIGHT);
        let mut flora = fv_plants::flora::Flora::new(&sim, 1, 172);
        flora.transplant_why(&mut sim, &g, n / 2, n / 2).expect("room for it");
        // The place furthest out from the stem that is thick enough to stand on at all
        // (`ground::solid`) and doesn't bear half a man (319 N: his other foot may stand on
        // something that does).
        let w = &sim.world;
        let all: Vec<[usize; 3]> = (20..nz).flat_map(|z| (0..n).flat_map(move |y| (0..n).map(move |x| [x, y, z]))).filter(|c| fv_body::ground::solid(w, c.map(|v| v as i64))).collect();
        let out = |c: &[usize; 3]| (0..2).map(|a| (c[a] as i64 - n as i64 / 2).pow(2)).sum::<i64>();
        let thin: Vec<_> = all.iter().zip(flora.bears(w, &all)).filter(|(c, b)| b.is_some_and(|b| b.load_mn < 300_000) && fv_body::ground::open(w, [c[0] as i64, c[1] as i64, c[2] as i64 + 1])).collect();
        let (&at, bears) = thin.iter().copied().max_by_key(|(c, _)| (out(c), **c)).expect("a limb");
        eprintln!("{} such places; {at:?}, {} cells² out, bears {bears:?}", thin.len(), out(&at));
        let wood = |w: &World| w.cells.iter().filter(|c| matches!(c.substance, WOOD | KINDLING)).count();
        let before = wood(w);
        let mut bodies = Bodies::default();
        // (The man with a foot right on it: he stands with them a hand's breadth to either side.)
        let side = if breaks { DM } else { 0 };
        let pos = [at[0] as i64 * CELL + CELL / 2, at[1] as i64 * CELL + CELL / 2 - side, (at[2] as i64 + 1) * CELL];
        bodies.add(Body::new(1, build, build.mass, pos, build.store_uj()));
        let (mut broke, mut lost, mut load) = (0, 0, 0);
        for tick in 0..20 {
            broke += bodies.snap_branches(&mut sim, |w, on| {
                load = load.max(on.iter().filter(|o| o.0 == at).map(|o| o.1).sum());
                flora.breaks(w, on)
            });
            if broke > 0 && lost == 0 { lost = before - wood(&sim.world) }
            bodies.write_loads(&mut sim.world);
            sim.step();
            bodies.step(&mut sim);
            assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
            assert_eq!(sim.bodies.first_impossible(&sim.world.subs), None);
        }
        let b = &bodies.list[0];
        eprintln!("{broke} limbs broke, the first of {lost} of {before} cells; from {} mm to {} mm", pos[2] / 1000, b.pos[2] / 1000);
        // (The scene, before the rule: another way of growing may put his weight elsewhere.)
        let bears = bears.unwrap().load_mn;
        assert_eq!(load > bears, breaks, "the scene doesn't test this: {load} mN on a limb that bears {bears}; pick another place to stand");
        if breaks { assert!(broke > 0 && lost > 0) } else { assert_eq!((broke, b.pos[2]), (0, pos[2])) }
    }
}
