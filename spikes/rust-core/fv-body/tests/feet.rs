//! What feet stand on: a sole over all the cells it covers, the ground under the grass and not its tips, and
//! twigs by what they bear (`Bodies::feel_twigs`).

mod common;
use common::{cells, DM};
use fv_body::body::*;
use fv_body::units::*;
use fv_body::wild::Posture;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::world::World;

/// Stone 4 dm deep, and grass `high` dm high on it from `x` = 10 dm on.
fn field(high: usize) -> World {
    let mut w = common::world(40, 12, 32, 7, celsius(15));
    let subs = w.subs.clone();
    let (stone, grass) = (Cell::solid_of(STONE, 1000, 2, celsius(15), &subs), Cell::solid_of(GRASS, 1000, 1000, celsius(15), &subs));
    for y in 0..12 { for x in 0..40 { for z in 0..4 { common::set(&mut w, x, y, z, stone) } for z in 4..4 + high { if x >= 10 { common::set(&mut w, x, y, z, grass) } } } }
    bond_all(&mut w, natural_bonds);
    w
}

fn body(build: Build, at: [i64; 3]) -> Body { Body::new(1, build, build.mass, at, build.store_uj()) }

fn tick(sim: &mut Sim, bodies: &mut Bodies) -> Vec<Outcome> {
    bodies.write_loads(&mut sim.world);
    sim.step();
    let out = bodies.step(sim);
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    for b in &bodies.list { assert_eq!((b.gap(), b.first_impossible(), b.twigs.is_empty()), ((0, 0), None, true)) }
    out.into_iter().map(|o| o.1).collect()
}

/// Standing, his weight is on the cells under both soles, evenly but for the rounding, whichever way he faces; at the edge of a
/// drop on those that are there.
#[test]
fn a_sole_presses_on_all_it_covers() {
    for facing in [[1000, 0], [0, 1000], [707, 707], [-1000, 0]] {
        let mut sim = Sim::new(field(0), Sky::NIGHT);
        let mut bodies = Bodies::default();
        bodies.add(Body { facing, ..body(Build::MAN, [6 * DM + 50_000, 6 * DM + 50_000, 4 * DM]) });
        tick(&mut sim, &mut bodies);
        let b = &bodies.list[0];
        let w = b.weight_un();
        assert_eq!(bodies.loads.iter().map(|l| l.1).sum::<i64>(), w);
        // (Two soles of 25 by 9.5 cm: 480 cm².)
        let most = bodies.loads.iter().map(|l| l.1).max().unwrap();
        println!("{facing:?}: {} cells, the most on one {} N of {}", bodies.loads.len(), most / 1_000_000, w / 1_000_000);
        assert!(bodies.loads.len() >= 5 && most * 100 < w * 35);
        let far = |c: &[i64; 3]| (0..2).map(|k| (c[k] * CELL + CELL / 2 - b.pos[k]).abs()).max().unwrap();
        assert!(bodies.loads.iter().all(|l| far(&l.0) < 300_000 && ground::firm(&sim.world, l.0)));
    }
    // His toes over a drop.
    let mut w = field(0);
    let air = Cell::air(celsius(15), &w.subs.clone());
    for x in 7..12 { for y in 0..12 { for z in 1..4 { common::set(&mut w, x, y, z, air) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(body(Build::MAN, [6 * DM + 90_000, 6 * DM, 4 * DM]));
    tick(&mut sim, &mut bodies);
    assert_eq!(bodies.loads.iter().map(|l| l.1).sum::<i64>(), bodies.list[0].weight_un());
    assert!(bodies.loads.iter().all(|l| l.0[0] < cells(7)) && bodies.loads.len() >= 3, "{:?}", bodies.loads);
    // An animal's foot is on the cell it is on.
    let mut bodies = Bodies::default();
    let mut sim = Sim::new(field(0), Sky::NIGHT);
    bodies.add(body(Build::DEER, [6 * DM, 6 * DM, 4 * DM]));
    tick(&mut sim, &mut bodies);
    assert!(bodies.loads.iter().all(|l| bodies.list[0].plants().any(|p| p.cell == l.0)));
}

/// From bare ground into grass a foot high and on through it, everybody walks on the ground, at the cost and in the time of
/// bare ground.
#[test]
fn everybody_wades_through_the_grass() {
    for (build, mm) in [(Build::MAN, 1_300), (Build::villager(true, 5), 900), (Build::DEER, 1_200), (Build::DEER, 5_000), (Build::FOX, 1_200), (Build::HARE, 2_000)] {
        let walk = |high: usize| {
            let mut sim = Sim::new(field(high), Sky::NIGHT);
            let mut bodies = Bodies::default();
            bodies.add(body(build, [5 * DM, 6 * DM, 4 * DM]));
            assert_eq!(bodies.act(1, Act::WalkTo { goal: [34 * DM, 6 * DM], speed: mm_s(mm) }, &mut sim), None);
            for t in 0..300 {
                sim.world.tick += 1;
                let out = bodies.step(&mut sim);
                let b = &bodies.list[0];
                assert_eq!(b.pos[2], 4 * DM, "off the ground at tick {t}");
                assert!(b.plants().all(|p| p.at[2] == 4 * DM) && bodies.loads.iter().all(|l| l.0[2] == cells(4) - 1));
                if out.iter().any(|o| o.1 == Outcome::Arrived) { return (t, b.store, b.gravity_work) }
            }
            panic!("never got there");
        };
        assert_eq!(walk(0), walk(1));
        assert_eq!(walk(0), walk(3));
    }
}

/// Put on the tips of the grass (as a world saved before may have him), he lets himself down to the ground; dropped into it, he
/// lands on the ground; placed in it, he stands there.
#[test]
fn nobody_stands_on_the_tips() {
    for build in [Build::MAN, Build::DEER, Build::HARE] {
        let mut sim = Sim::new(field(3), Sky::NIGHT);
        let mut bodies = Bodies::default();
        bodies.add(body(build, [20 * DM + 50_000, 6 * DM + 50_000, 7 * DM]));
        walk::stand_feet(&mut bodies.list[0], &sim.world);
        for _ in 0..3 { tick(&mut sim, &mut bodies); }
        let b = &bodies.list[0];
        assert_eq!((b.pos[2], &b.mode), (4 * DM, &Mode::Stand));
        assert!(b.plants().count() == b.feet_n() && b.plants().all(|p| p.at[2] == 4 * DM));
        let mut bodies = Bodies::default();
        bodies.add(Body { mode: Mode::Fall { from_z: 15 * DM }, ..body(build, [20 * DM, 6 * DM, 15 * DM]) });
        let mut out = Vec::new();
        for _ in 0..80 { out.extend(tick(&mut sim, &mut bodies)) }
        assert!(out.iter().any(|o| matches!(o, Outcome::Fell { drop: 1_100_000, .. })) && bodies.list[0].pos[2] == 4 * DM, "{out:?}");
        let mut bodies = Bodies::default();
        bodies.place(cells(30), cells(6), cells(20), build, &sim.world);
        assert_eq!((bodies.list[0].pos[2], &bodies.list[0].mode), (4 * DM, &Mode::Stand));
    }
}

/// A bird placed over grass is on the tips, where it stands, and can fly off.
#[test]
fn a_bird_is_placed_on_the_grass() {
    let mut sim = Sim::new(field(3), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(cells(20), cells(6), cells(20), Build::GREAT_TIT, &sim.world);
    assert_eq!((bodies.list[0].pos[2], &bodies.list[0].mode), (7 * DM, &Mode::Stand));
    assert_eq!(bodies.act(id, Act::FlyTo { goal: [5 * DM, 6 * DM, 4 * DM] }, &mut sim), None);
    let mut out = Vec::new();
    for _ in 0..200 { out.extend(tick(&mut sim, &mut bodies)); if !out.is_empty() { break } }
    assert!(matches!(out[..], [Outcome::Landed { .. }]), "{out:?}");
}

/// Leaves as high as a man, or with only air under them, stop him as they did.
#[test]
fn a_hedge_is_no_grass() {
    let mut w = field(0);
    let leaves = Cell::solid_of(LEAVES, 1000, 1000, celsius(15), &w.subs.clone());
    for y in 0..12 { for z in 4..24 { common::set(&mut w, 15, y, z, leaves) } }
    for (z, r) in [(4, true), (8, true), (9, false), (15, false)] { assert_eq!(ground::rooted(&w, [cells(15), cells(3), cells(z)]), r, "{z}") }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(body(Build::MAN, [8 * DM, 6 * DM, 4 * DM]));
    bodies.act(1, Act::WalkTo { goal: [30 * DM, 6 * DM], speed: mm_s(1_000) }, &mut sim);
    let mut out = Vec::new();
    for _ in 0..60 { sim.world.tick += 1; out.extend(bodies.step(&mut sim).into_iter().map(|o| o.1)) }
    assert_eq!(out, [Outcome::Blocked]);
}

/// Who faints in tall grass comes to lie on the ground, and dies there: the books close.
#[test]
fn who_faints_in_the_grass_lies_on_the_ground() {
    let mut w = field(2);
    fv_rot::subs::add_local(&mut w.subs);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(body(Build::MAN, [20 * DM, 6 * DM, 4 * DM]));
    tick(&mut sim, &mut bodies);
    assert!(bodies.collapse(1, &sim));
    let mut out = Vec::new();
    for _ in 0..200 { out.extend(tick(&mut sim, &mut bodies)); if out.contains(&Outcome::Collapsed) { break } }
    let Mode::Collapse(c) = &bodies.list[0].mode else { panic!("{:?}", bodies.list[0].mode) };
    let low = c.at.iter().map(|p| p[2]).max().unwrap();
    assert!(low < 4 * DM + 250_000, "his highest joint at {low}, on the tips and not the ground");
    let d = bodies.die(1, &mut sim).unwrap();
    assert!(!d.flesh.is_empty());
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
}

/// A stone post 1 m high at either end of a rod of kindling 1 dm thick filling `fill` ‰ of its cells.
fn rod(fill: i64) -> Sim {
    let mut w = field(0);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    let twig = Cell::solid_of(KINDLING, fill, 100, celsius(15), &subs);
    for y in 5..7 { for z in 4..14 { for x in (4..10).chain(20..26) { common::set(&mut w, x, y, z, stone) } } }
    for x in 10..20 { common::set(&mut w, x, 6, 13, twig) }
    bond_all(&mut w, natural_bonds);
    Sim::new(w, Sky::NIGHT)
}

/// A step with twigs that bear `mn` wherever there is wood.
fn on_twigs(sim: &mut Sim, bodies: &mut Bodies, mn: i64) -> Vec<Outcome> {
    sim.world.tick += 1;
    bodies.feel_twigs(sim, |w, cells| cells.iter().map(|c| matches!(w.get(c[0], c[1], c[2]).substance, WOOD | KINDLING).then_some(mn)).collect());
    let out = bodies.step(sim);
    for b in &bodies.list { assert_eq!((b.gap(), b.twigs.len()), ((0, 0), 0)) }
    out.into_iter().map(|o| o.1).collect()
}

/// A tit lands on a twig that fills a twentieth of its cell, stays, hops along it and flies off. Without anybody to say what it
/// bears, or if that is too little, it goes through to the ground.
#[test]
fn a_thin_twig_carries_a_tit() {
    let tit = |mn: i64| {
        let mut sim = rod(50);
        let mut bodies = Bodies::default();
        bodies.add(body(Build::GREAT_TIT, [14 * DM + 50_000, 3 * DM, 4 * DM]));
        let goal = [14 * DM + 50_000, 6 * DM + 50_000, 14 * DM];
        assert_eq!(bodies.act(1, Act::FlyTo { goal }, &mut sim), None);
        let mut out = Vec::new();
        for _ in 0..120 { out.extend(on_twigs(&mut sim, &mut bodies, mn)); if !out.is_empty() { break } }
        for _ in 0..20 { out.extend(on_twigs(&mut sim, &mut bodies, mn)) }
        (sim, bodies, out)
    };
    let (mut sim, mut bodies, out) = tit(5_000);
    assert!(matches!(out[..], [Outcome::Landed { miss: 0..20_000 }]) && bodies.list[0].pos[2] == 14 * DM && bodies.list[0].mode == Mode::Stand, "{out:?}");
    let back = save::decode(&save::encode(&bodies)).unwrap();
    assert_eq!(back.digest(), bodies.digest());
    // Along it.
    assert_eq!(bodies.act(1, Act::WalkTo { goal: [18 * DM + 50_000, 6 * DM + 50_000], speed: mm_s(200) }, &mut sim), None);
    let mut out = Vec::new();
    for _ in 0..200 { out.extend(on_twigs(&mut sim, &mut bodies, 5_000)); assert_eq!(bodies.list[0].pos[2], 14 * DM, "{out:?}"); if !out.is_empty() { break } }
    assert_eq!(out, [Outcome::Arrived]);
    assert_eq!(bodies.act(1, Act::FlyTo { goal: [14 * DM, 2 * DM, 4 * DM] }, &mut sim), None);
    for _ in 0..200 { out.extend(on_twigs(&mut sim, &mut bodies, 5_000)); if out.len() > 1 { break } }
    assert!(matches!(out[..], [_, Outcome::Landed { .. }]) && bodies.list[0].pos[2] == 4 * DM, "{out:?}");
    // (0.18 N of bird comes down on it with 1.2.)
    let (_, bodies, out) = tit(300);
    assert_eq!(bodies.list[0].pos[2], 4 * DM, "{out:?}");
}

/// A man isn't held by a twig for all it fills its cell, and is by one that bears him.
#[test]
fn a_man_wants_a_bough() {
    for (mn, falls) in [(100_000, true), (2_000_000, false)] {
        let mut sim = rod(1000);
        let mut bodies = Bodies::default();
        bodies.add(body(Build::MAN, [7 * DM, 6 * DM + 50_000, 14 * DM]));
        assert_eq!(bodies.act(1, Act::WalkTo { goal: [23 * DM, 6 * DM + 50_000], speed: mm_s(800) }, &mut sim), None);
        let mut out = Vec::new();
        for _ in 0..160 {
            bodies.snap_branches(&mut sim, |w, on| if on.iter().map(|o| o.1).sum::<i64>() > mn { vec![(0..w.nx).flat_map(|x| (0..w.ny).flat_map(move |y| (0..w.nz).map(move |z| [x, y, z]))).filter(|c| w.get(c[0], c[1], c[2]).substance == KINDLING).collect()] } else { vec![] });
            out.extend(on_twigs(&mut sim, &mut bodies, mn));
        }
        if falls { assert!(matches!(out[..], [Outcome::Fell { drop: 1_000_000, .. }, ..]), "{out:?}"); assert_eq!(bodies.list[0].pos[2], 4 * DM) }
        else { assert_eq!((out, bodies.list[0].pos[2]), (vec![Outcome::Arrived], 14 * DM)) }
    }
}

/// Dead wood that burns or rots away under somebody holds them no longer than anything else would: with next to none of it left,
/// they fall. A living twig as thin holds a tit.
#[test]
fn what_is_left_of_a_plank_holds_nobody() {
    for (build, living, falls) in [(Build::MAN, false, true), (Build::FOX, false, true), (Build::GREAT_TIT, true, false)] {
        let mut sim = rod(1000);
        let mut bodies = Bodies::default();
        bodies.add(body(build, [15 * DM + 50_000, 6 * DM + 50_000, 14 * DM]));
        let mut step = |sim: &mut Sim, bodies: &mut Bodies| {
            sim.world.tick += 1;
            bodies.feel_twigs(sim, |w, cells| cells.iter().map(|c| (living && w.get(c[0], c[1], c[2]).substance == KINDLING).then_some(5_000)).collect());
            bodies.step(sim)
        };
        for _ in 0..5 { assert!(step(&mut sim, &mut bodies).is_empty()) }
        assert_eq!(bodies.list[0].pos[2], 14 * DM);
        let thin = Cell::solid_of(KINDLING, 50, 100, celsius(15), &sim.world.subs.clone());
        for x in 10..20 { common::set(&mut sim.world, x, 6, 13, thin) }
        for _ in 0..60 { step(&mut sim, &mut bodies); }
        assert_eq!(bodies.list[0].pos[2] < 14 * DM, falls, "{:?}", bodies.list[0].mode);
    }
}

/// A real birch, nine years old: its thinnest living wood that bears a tit and fills less than a fifth of its cell is a perch
/// for one, and a man set over it falls through.
#[cfg(not(feature = "cell-5cm"))]
#[test]
fn a_birch_twig_is_a_perch() {
    let g = fv_plants::nursery::grow(fv_plants::species::BIRCH, 9, 1);
    let reach = g.cells.iter().flat_map(|(p, _)| [p[0].abs(), p[1].abs()]).max().unwrap() as usize;
    let (n, nz) = ((2 * reach + 16).next_multiple_of(8), (g.stats.height_cells as usize + 48).next_multiple_of(8));
    let mut w = World::new(n, n, nz, 1, celsius(15));
    let subs = w.subs.clone();
    for y in 0..n { for x in 0..n { for z in 0..16 { w.set(x, y, z, Cell::solid_of(SOIL, 1_000, 150, celsius(15), &subs)) } } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut flora = fv_plants::flora::Flora::new(&sim, 1, 172);
    flora.transplant_why(&mut sim, &g, n / 2, n / 2).expect("room for it");
    let w = &sim.world;
    let all: Vec<[usize; 3]> = (20..nz - 10).flat_map(|z| (0..n).flat_map(move |y| (0..n).map(move |x| [x, y, z]))).filter(|c| {
        let c = c.map(|v| v as i64);
        ground::wood(w, c) && !ground::solid(w, c) && (1..6).all(|k| !ground::solid(w, [c[0], c[1], c[2] + k]) && !ground::wood(w, [c[0], c[1], c[2] + k]))
    }).collect();
    let bears = flora.bears(w, &all);
    let (at, mn) = all.iter().zip(&bears).filter_map(|(c, b)| b.map(|b| (*c, b.load_mn))).filter(|b| b.1 > 2_000).min_by_key(|b| (b.1, b.0)).expect("a thin twig");
    println!("{} thin twigs with room over them; {at:?} bears {mn} mN", all.len());
    for (build, stays) in [(Build::GREAT_TIT, true), (Build::MAN, false)] {
        let mut bodies = Bodies::default();
        // (As gently as a bird comes down.)
        let z = (at[2] as i64 + 1) * CELL + 10_000;
        bodies.add(Body { mode: Mode::Fall { from_z: z }, ..body(build, [at[0] as i64 * CELL + CELL / 2, at[1] as i64 * CELL + CELL / 2, z]) });
        for _ in 0..40 {
            sim.world.tick += 1;
            bodies.feel_twigs(&mut sim, |w, c| flora.bears(w, c).into_iter().map(|b| b.map(|b| b.load_mn)).collect());
            bodies.step(&mut sim);
        }
        let b = &bodies.list[0];
        assert_eq!(b.pos[2] == (at[2] as i64 + 1) * CELL, stays, "{:?} at {}", b.mode, b.pos[2]);
    }
}

/// In a posture in the grass, loads and picture are the ground's: as on bare ground.
#[test]
fn sitting_in_the_grass_is_sitting_on_the_ground() {
    let sit = |high: usize| {
        let mut sim = Sim::new(field(high), Sky::NIGHT);
        let mut bodies = Bodies::default();
        bodies.add(body(Build::MAN, [20 * DM + 50_000, 6 * DM + 50_000, 4 * DM]));
        assert_eq!(bodies.act(1, Act::Posture(Posture::Sit), &mut sim), None);
        for _ in 0..60 { sim.world.tick += 1; bodies.step(&mut sim); }
        (bodies.loads.clone(), bodies.list[0].gravity_work, bodies.figures(Some(&sim.world), 100, 0.0)[0].joints.clone())
    };
    assert_eq!(sit(0), sit(2));
}
