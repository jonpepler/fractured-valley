//! A person takes food from a cell and eats it all, bite by bite; mass is
//! conserved world → hand → stomach to the µg and energy to the q, and the
//! world's and the body's books stay exact every tick.

use fv_body::body::*;
use fv_body::eat::{self, Eating};
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::{Cell, CHAR, VOLATILE};
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

const KG: i64 = 1_000_000_000;
const FOOD: [usize; 3] = [10, 6, 4];
const ROCK: [usize; 3] = [9, 7, 4];

/// Stone ground 4 cells deep; a small piece of wood (the stand-in for
/// food: fv-core has none yet) and a stone block on it.
fn scene() -> World {
    let mut w = World::new(20, 12, 24, 7, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for z in 0..4 { for y in 0..12 { for x in 0..20 { w.set(x, y, z, stone) } } }
    w.set(FOOD[0], FOOD[1], FOOD[2], Cell::solid_of(WOOD, 100, 120, celsius(15), &subs));
    w.set(ROCK[0], ROCK[1], ROCK[2], stone);
    bond_all(&mut w, natural_bonds);
    w
}

fn check(sim: &Sim, bodies: &Bodies, tick: u64) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books at tick {tick}");
    assert!(sim.first_impossible().is_none(), "impossible at tick {tick}");
    for b in &bodies.list { assert_eq!(b.gap(), (0, 0), "body {} books at tick {tick}", b.id) }
}

fn cell_mass(sim: &Sim, c: [usize; 3]) -> i64 { let k = sim.world.get(c[0], c[1], c[2]); k.solid_mass().0 + k.water.0 }

#[test]
fn a_person_takes_food_from_a_cell_and_eats_it_all_with_exact_books() {
    let mut sim = Sim::new(scene(), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, [9 * CELL + 50_000, 6 * CELL + 50_000, 4 * CELL], 50_000_000_000));
    let mut before = *sim.world.get(FOOD[0], FOOD[1], FOOD[2]);
    let mut took = None;
    let mut ate = None;
    let mut eat_ticks = 0;
    let mut stomach_peak = 0i128;
    let mut at_mouth = Vec::new();
    let mut chew_ticks = 0;
    for tick in 0..4000u64 {
        sim.step();
        if tick == 5 {
            // Out of reach first: a cell across the box.
            assert_eq!(bodies.act(1, Act::Take { cell: [18, 1, 4], hand: 0 }, &mut sim), Some(Outcome::Refused));
            // (Some of its water has dried off since the start.)
            before = *sim.world.get(FOOD[0], FOOD[1], FOOD[2]);
            took = bodies.act(1, Act::Take { cell: FOOD.map(|v| v as i64), hand: 0 }, &mut sim);
            check(&sim, &bodies, tick);
            assert_eq!(bodies.act(1, Act::Eat { hand: 0 }, &mut sim), None);
        }
        for (_, o) in bodies.step(&mut sim) { if let Outcome::Ate { .. } = o { ate = Some((tick, o)) } }
        let b = &bodies.list[0];
        if let Mode::Eat(e) = &b.mode {
            eat_ticks += 1;
            if tick < 60 { at_mouth.push(eat::hand_at_mouth(e)) }
            if eat::chewing(e) { chew_ticks += 1 }
        }
        stomach_peak = stomach_peak.max(b.stomach);
        check(&sim, &bodies, tick);
        if ate.is_some() { break }
    }
    // Took the whole piece: 50 g of wood and its ~6 g of water.
    let food_mass = before.solid_mass().0 + before.water.0;
    let food_uj = before.chemical(&sim.world.subs).0;
    assert_eq!(took, Some(Outcome::Took { mass: food_mass }));
    assert!((55_900_000..=56_000_000).contains(&food_mass));
    assert_eq!(cell_mass(&sim, FOOD), 0, "the cell is empty");
    let (tick, o) = ate.expect("finished eating");
    eprintln!("ate {o:?} at tick {tick} over {eat_ticks} ticks; hand-to-mouth {at_mouth:?}");
    // Every µg went into the stomach, and all its food energy, to the µJ.
    assert_eq!(o, Outcome::Ate { mass: food_mass, energy: food_uj });
    let b = &bodies.list[0];
    assert_eq!(b.stomach_mass, food_mass);
    assert!(b.hands[0].is_none());
    // 7 bites of 8 g (the last a little less), each a reach (0.7 s) and
    // chewing to the swallow: 28 chews of wood at 1.2 a second, ~23 s. The
    // last tick is back to standing.
    let mut left = food_mass;
    let mut expect = 0;
    let mut bites = 0;
    while left > 0 {
        let bite = left.min(eat::BITE);
        left -= bite;
        bites += 1;
        expect += eat::BITE_AT as usize + eat::chew_ticks(WOOD, bite) as usize;
    }
    assert_eq!(bites, 7);
    assert_eq!(eat::chew_ticks(WOOD, eat::BITE), 28 * 200 / 12);
    assert_eq!(eat_ticks + 1, expect);
    assert!(chew_ticks > 6 * 400, "chewing most of the time: {chew_ticks} of {eat_ticks}");
    // Digestion moves its food energy to the store at 200 W: the stomach
    // never held it all at once (digestion ran alongside), and the store
    // has gained what left it.
    assert!(stomach_peak > 0 && stomach_peak < q_of_uj(food_uj));
    // The hand rises to the mouth over 0.7 s and back.
    assert_eq!(at_mouth[eat::REACH as usize - 1], 1000);
    assert_eq!(at_mouth[0], eat::hand_at_mouth(&Eating { tick: 1, ..Eating::new(0) }));
    // ~0.62 MJ of "food" in 50 g of wood (15.6 MJ/kg volatile, 32.8 char).
    let chem = before.solid[VOLATILE].0 * 15_600 + before.solid[CHAR].0 * 32_800;
    assert_eq!(chem, food_uj);
}

#[test]
fn a_hand_takes_at_most_two_kilograms_and_stone_is_not_food() {
    let mut sim = Sim::new(scene(), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, [9 * CELL + 50_000, 6 * CELL + 50_000, 4 * CELL], 50_000_000_000));
    sim.step();
    let rock = cell_mass(&sim, ROCK);
    let o = bodies.act(1, Act::Take { cell: ROCK.map(|v| v as i64), hand: 1 }, &mut sim);
    let Some(Outcome::Took { mass }) = o else { panic!("{o:?}") };
    assert!(mass <= eat::HAND_LOAD && mass > eat::HAND_LOAD - 10, "{mass}");
    assert_eq!(cell_mass(&sim, ROCK), rock - mass, "the rest stays in the cell");
    check(&sim, &bodies, 0);
    assert_eq!(bodies.act(1, Act::Eat { hand: 1 }, &mut sim), Some(Outcome::Refused));
    assert_eq!(bodies.act(1, Act::Take { cell: ROCK.map(|v| v as i64), hand: 1 }, &mut sim), Some(Outcome::Refused), "hand full");
    for tick in 1..40 { sim.step(); bodies.step(&mut sim); check(&sim, &bodies, tick) }
    // Its weight is on the ground with the body's.
    let w: i64 = bodies.loads.iter().map(|l| l.1).sum();
    assert_eq!(w, bodies.list[0].weight_un());
    assert!(bodies.list[0].weight_un() > (72 * KG as i128 * 980_665 / 100_000_000) as i64 - 10);
}
