//! Falling through branches (`Bodies::snap_branches`, `land::through`): several limbs, several people, birds,
//! ground held coarse, and what each limb takes of the fall. Small scenes; the real trees are in `branches.rs`.

mod common;
use common::DM;
use fv_body::body::*;
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::{Cell, BOND_X};
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::world::World;

/// A man's weight, mN.
const W: i64 = Build::MAN.mass / 1_000_000 * 981 / 100;

/// Two walls with a gap of 4 dm between them, a limb across it at each height of `limbs` (dm).
fn scene(limbs: &[usize]) -> Sim {
    let mut w = common::world(8, 8, 40, 7, celsius(15));
    let [stone, wood] = [(STONE, 2), (WOOD, 100)].map(|(s, wet)| Cell::solid_of(s, 1000, wet, celsius(15), &w.subs));
    for y in 0..8 { for x in 0..8 { for z in 0..if (2..6).contains(&x) { 2 } else { 16 } { common::set(&mut w, x, y, z, stone) } } }
    for z in limbs { for x in 2..6 { for y in 3..5 { common::set(&mut w, x, y, *z, wood) } } }
    bond_all(&mut w, natural_bonds);
    // (Held at both ends.)
    let s = common::S;
    for z in limbs.iter().flat_map(|z| z * s..(z + 1) * s) { for y in 3 * s..5 * s { for x in 2 * s - 1..6 * s { w.get_mut(x, y, z).bonds |= BOND_X } } }
    Sim::new(w, Sky::NIGHT)
}

/// Each decimetre of height with wood in it is a limb: it breaks under more than `mn` on it.
fn by_limb(w: &World, on: &[([usize; 3], i64)], mn: i64) -> Vec<Vec<[usize; 3]>> {
    let mut sum = std::collections::BTreeMap::new();
    for (c, f) in on { *sum.entry(c[2] / common::S).or_insert(0) += f }
    let wood = |c: &[usize; 3]| w.get(c[0], c[1], c[2]).substance == WOOD;
    sum.into_iter().filter(|(_, f)| *f > mn).map(|(d, _)| (d * common::S..(d + 1) * common::S).flat_map(|z| (0..w.ny).flat_map(move |y| (0..w.nx).map(move |x| [x, y, z]))).filter(wood).collect()).collect()
}

fn man(id: u64, z: i64, v: i64) -> Body {
    let mut b = Body::new(id, Build::MAN, Build::MAN.mass, [4 * DM + 50_000, 4 * DM + 50_000, z], Build::MAN.store_uj());
    b.vel[2] = v;
    b.start_energy = b.energy();
    b.mode = Mode::Fall { from_z: z };
    b
}

fn tick(sim: &mut Sim, bodies: &mut Bodies, mn: i64) -> (usize, Vec<(u64, Outcome)>) {
    let n = bodies.snap_branches(sim, |w, on| by_limb(w, on, mn));
    bodies.write_loads(&mut sim.world);
    sim.step();
    let out = bodies.step(sim);
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    for b in &bodies.list { assert_eq!((b.gap(), b.first_impossible()), ((0, 0), None)) }
    (n, out)
}

/// Two limbs two decimetres apart, both met in one tick at 8 m/s, neither fit to stop him: he goes through both.
#[test]
fn two_limbs_in_one_tick() {
    let mut sim = scene(&[8, 10]);
    let mut bodies = Bodies::default();
    bodies.add(man(1, 13 * DM, -400_000));
    let (mut broke, mut out) = (0, Vec::new());
    for _ in 0..5 { let (n, o) = tick(&mut sim, &mut bodies, W / 10); broke += n; out.extend(o) }
    assert_eq!((broke, bodies.list[0].pos[2]), (2, 2 * DM), "{out:?}");
    assert!(matches!(out[..], [(1, Outcome::Fell { drop: 1_100_000, .. })]), "{out:?}");
}

/// The more a limb holds before it breaks, the more it slows him; awake or asleep; never the other way, and never faster.
#[test]
fn a_stronger_limb_slows_more() {
    for asleep in [false, true] {
        let mut was = 300_001;
        for tenths in [1, 5, 10, 20, 30, 60, 90, 110] {
            let mut sim = scene(&[10]);
            let mut bodies = Bodies::default();
            bodies.add(Body { asleep, ..man(1, 13 * DM, -300_000) });
            let n = bodies.snap_branches(&mut sim, |w, on| by_limb(w, on, W * tenths / 10));
            let v = -bodies.list[0].vel[2];
            println!("asleep {asleep}, a limb of {tenths}/10 of his weight: {n} broke, 300000 to {v} µm a tick");
            assert!(n == 1 && v > 0 && v < was, "{tenths}: {v} after {was}");
            was = v;
            assert_eq!(bodies.list[0].gap(), (0, 0));
        }
        assert!(was < 230_000, "{was}");
    }
}

/// Two who hit it together break one that would have held either: each is slowed by his half of what it held.
#[test]
fn two_on_one_limb_are_both_slowed() {
    let slowed = |n: u64, mn: i64| {
        let mut sim = scene(&[10]);
        let mut bodies = Bodies::default();
        for id in 1..=n { bodies.add(man(id, 13 * DM, -300_000)) }
        let broke = bodies.snap_branches(&mut sim, |w, on| by_limb(w, on, mn));
        (broke, bodies.list.iter().map(|b| b.vel[2]).collect::<Vec<_>>())
    };
    let (one, two) = (slowed(1, 6 * W), slowed(2, 12 * W));
    assert_eq!((one.0, two.0), (1, 1));
    assert!(one.1[0] > -290_000 && two.1[0] == two.1[1], "{one:?} {two:?}");
    assert!((one.1[0] - two.1[0]).abs() < 3_000, "{one:?} {two:?}");
}

/// Two who land on a cell at different times hit it one after the other: the engine is told of the harder, not of both at once.
#[test]
fn landings_apart_are_not_one() {
    let mut sim = scene(&[]);
    let mut bodies = Bodies::default();
    bodies.add(man(1, 5 * DM, -100_000));
    bodies.add(man(2, 10 * DM, 0));
    let mut hardest = [0i64; 2];
    for _ in 0..25 {
        bodies.write_loads(&mut sim.world);
        for b in &bodies.list { if let Some(l) = b.landed { hardest[b.id as usize - 1] = l.force } }
        let most = sim.world.body_loads.values().max().copied().unwrap_or(0);
        assert!(most <= hardest[0].max(hardest[1]) + 2 * W * 1000, "{most} of {hardest:?}");
        sim.step();
        bodies.step(&mut sim);
    }
    assert!(hardest[0] > 5 * W * 1000 && hardest[1] > 5 * W * 1000, "{hardest:?}");
}

/// A tit touching down weighs what it lands with too: a twig that bears one and a half of it goes from under it, one that bears
/// twenty holds.
#[test]
fn a_bird_lands_with_its_force() {
    let u = Build::GREAT_TIT;
    for (weights, holds) in [(15, false), (200, true)] {
        let mut sim = scene(&[10]);
        let mut bodies = Bodies::default();
        bodies.add(Body::new(1, u, u.mass, [150_000, 4 * DM + 50_000, 16 * DM], u.store_uj()));
        let mn = bodies.list[0].weight_un() / 1000 * weights / 10;
        assert_eq!(bodies.act(1, Act::FlyTo { goal: [4 * DM + 50_000, 4 * DM + 50_000, 11 * DM] }, &mut sim), None);
        let (mut broke, mut out) = (0, Vec::new());
        for _ in 0..60 { let (n, o) = tick(&mut sim, &mut bodies, mn); broke += n; out.extend(o) }
        assert_eq!(broke == 0, holds, "{out:?}");
        if holds { assert!(out.iter().any(|o| matches!(o.1, Outcome::Landed { .. })) && bodies.list[0].pos[2] == 11 * DM, "{out:?}") }
    }
}

/// Going up past a weak limb (a body thrown up from just over it) isn't turned round by it.
#[test]
fn nobody_is_turned_round() {
    let mut sim = scene(&[10]);
    let mut bodies = Bodies::default();
    bodies.add(man(1, 11 * DM + 1_000, 10_000));
    bodies.snap_branches(&mut sim, |w, on| by_limb(w, on, W / 10));
    assert_eq!(bodies.list[0].vel[2], 10_000);
}

/// A limb that reaches into ground held coarse can't break till that is fine. It stops him, and then goes, as he
/// lies there, by the force he hit it with.
#[test]
fn a_limb_in_coarse_ground_breaks_once_it_is_fine() {
    let mut w = common::world(16, 8, 40, 7, celsius(15));
    let [stone, wood] = [(STONE, 2), (WOOD, 100)].map(|(s, wet)| Cell::solid_of(s, 1000, wet, celsius(15), &w.subs));
    for y in 0..8 { for x in 0..16 { for z in 0..2 { common::set(&mut w, x, y, z, stone) } for z in 2..11 { if x == 0 { common::set(&mut w, x, y, z, stone) } } } }
    // (Not bonded, or it couldn't be held coarse; so the engine's own look at joints is kept off it below.)
    for x in 1..12 { common::set(&mut w, x, 4, 10, wood) }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let far = 8 * DM / (fv_core::world::B as i64 * CELL);
    let coarse: Vec<bool> = sim.world.index.keys.iter().map(|k| k[0] as i64 >= far).collect();
    assert!(coarse.iter().any(|c| *c) && coarse.iter().any(|c| !*c));
    sim.enable_levels(fv_core::levels::Params { regrid_every: 0, ..Default::default() }, &coarse);
    let mut bodies = Bodies::default();
    bodies.add(man(1, 16 * DM, -200_000));
    let (mut broke, mut out) = (0, Vec::new());
    let every = sim.structure_every;
    sim.world.tick = 1;
    for _ in 0..60 {
        broke += bodies.snap_branches(&mut sim, |w, on| by_limb(w, on, 3 * W));
        bodies.write_loads(&mut sim.world);
        sim.structure_every = 1 << 40;
        sim.step();
        sim.structure_every = every;
        out.extend(bodies.step(&mut sim));
        assert_eq!((sim.energy_gap(), sim.mass_gap(), bodies.list[0].gap()), (0, 0, (0, 0)));
    }
    assert_eq!((broke, bodies.list[0].pos[2]), (1, 2 * DM), "{out:?}");
}
