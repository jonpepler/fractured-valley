//! A person reaches for food in a cell, takes it and eats it all, bite by
//! bite; mass is conserved world → hand → stomach to the µg and energy to
//! the q, and the world's and the body's books stay exact every tick. A
//! take is a reach out, a grasp and a return, timed by the reach's length.

mod common;
use common::{DM, S};
use fv_body::body::*;
use fv_body::eat::{self, Eating, Taking};
use fv_body::wild::Posture;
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
/// The food's and the rock's cells: one cell each, at the low corner of
/// their decimetre (the scene is laid out in decimetres, `common`).
const FOOD: [usize; 3] = [10 * S, 6 * S, 4 * S];
const ROCK: [usize; 3] = [9 * S, 7 * S, 4 * S];
/// Cells to a cubic decimetre (a cell's matter is this share of a 10 cm
/// cell's).
const PER: i64 = (S * S * S) as i64;
/// The body stands here: in line with the food's cell, a step short of it.
const AT: [i64; 3] = [9 * DM + 50_000, 6 * DM + CELL / 2, 4 * DM];

/// Stone ground 0.4 m deep; a small piece of bread and a stone block on it, a cell each.
fn scene() -> World {
    let mut w = common::world(20, 12, 24, 7, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for z in 0..4 { for y in 0..12 { for x in 0..20 { common::set(&mut w, x, y, z, stone) } } }
    let bread = common::bread(&mut w);
    w.set(FOOD[0], FOOD[1], FOOD[2], bread);
    w.set(ROCK[0], ROCK[1], ROCK[2], stone);
    bond_all(&mut w, natural_bonds);
    w
}

fn check(sim: &Sim, bodies: &Bodies, tick: u64) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books at tick {tick}");
    assert!(sim.first_impossible().is_none(), "impossible at tick {tick}");
    for b in &bodies.list { assert_eq!((b.gap(), b.first_impossible()), ((0, 0), None), "body {} books at tick {tick}", b.id) }
}

/// The take under way: a stooping take (`Mode::Take`), or, for food at
/// the feet, the take from the kneel it kneels for first (`rest`; `kneeling`
/// only once knelt).
fn take_of(m: &Mode, any: bool) -> Option<&Taking> {
    match m { Mode::Take(t) => Some(t), Mode::Rest(r) if any || r.settled() => r.take.as_ref().filter(|t| t.tick < t.total()), _ => None }
}

/// Ticks to kneel for a take at the feet, and to stand up after it.
fn kneel_ticks() -> (u64, u64) { (Posture::Kneel.down_ticks() as u64, Posture::Kneel.up_ticks() as u64) }

fn cell_mass(sim: &Sim, c: [usize; 3]) -> i64 { let k = sim.world.get(c[0], c[1], c[2]); k.solid_mass().0 + k.water.0 }

#[test]
fn a_person_takes_food_from_a_cell_and_eats_it_all_with_exact_books() {
    let mut sim = Sim::new(scene(), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, AT, 50_000_000_000));
    let mut before = *sim.world.get(FOOD[0], FOOD[1], FOOD[2]);
    let mut took = None;
    let mut ate = None;
    let mut eat_ticks = 0;
    let mut stomach_peak = 0i128;
    let mut at_mouth = Vec::new();
    let mut chew_ticks = 0;
    let mut taking = None;
    let (mut contact, mut took_at) = (0, 0);
    let mut out = Vec::new();
    for tick in 0..4000u64 {
        sim.step();
        if tick == 5 {
            // Out of reach first: a cell across the box.
            assert_eq!(bodies.act(1, Act::Take { cell: common::cell_of_dm([18, 1, 4]), hand: 0 }, &mut sim), Some(Outcome::Refused));
            assert_eq!(bodies.act(1, Act::Take { cell: FOOD.map(|v| v as i64), hand: 0 }, &mut sim), None);
            // Busy reaching: no eat (the hand is empty anyway), no second take.
            assert_eq!(bodies.act(1, Act::Eat { hand: 0 }, &mut sim), Some(Outcome::Refused));
            assert_eq!(bodies.act(1, Act::Take { cell: FOOD.map(|v| v as i64), hand: 1 }, &mut sim), Some(Outcome::Refused));
            // Food at the feet: it kneels first (`rest`), the take waiting.
            let Some(t) = take_of(&bodies.list[0].mode, true) else { panic!("not taking") };
            taking = Some(t.clone());
        }
        if let Some(t) = take_of(&bodies.list[0].mode, false) {
            out.push(t.out());
            // The cell as it is just before the hand closes on it (some of
            // its water has dried off since the start).
            if t.tick + 1 == t.reach { before = *sim.world.get(FOOD[0], FOOD[1], FOOD[2]); contact = tick }
        }
        for (_, o) in bodies.step(&mut sim) {
            match o {
                Outcome::Ate { .. } => ate = Some((tick, o)),
                Outcome::Took { .. } => {
                    took = Some(o);
                    took_at = tick;
                    assert_eq!(bodies.act(1, Act::Eat { hand: 0 }, &mut sim), None);
                }
                _ => {}
            }
        }
        if tick == contact && contact > 0 { assert_eq!(cell_mass(&sim, FOOD), 0, "taken at contact") }
        let b = &bodies.list[0];
        if let Mode::Eat(e) = &b.mode {
            eat_ticks += 1;
            if tick < took_at + 60 { at_mouth.push(eat::hand_at_mouth(e)) }
            if eat::chewing(e) { chew_ticks += 1 }
        }
        stomach_peak = stomach_peak.max(b.stomach);
        assert!(b.heat >= 0, "a bite never leaves the body owing heat: {} q", b.heat);
        check(&sim, &bodies, tick);
        if ate.is_some() { break }
    }
    // Took the whole piece: 25 g of bread and its ~3 g of water.
    let food_mass = before.solid_mass().0 + before.water.0;
    let food_uj = before.chemical(&sim.world.subs).0;
    assert_eq!(took, Some(Outcome::Took { mass: food_mass }));
    assert!((27_900_000 / PER..=28_100_000 / PER).contains(&food_mass), "{food_mass}");
    assert_eq!(cell_mass(&sim, FOOD), 0, "the cell is empty");
    // The reach: the body turned to the cell (it stood facing +x, the cell
    // a step ahead and down at its feet), knelt (the food is at its feet),
    // the hand went out over 0.5–0.9 s, closed on it for 0.2 s, came back,
    // and it stood up; `Took` when it was on its feet.
    let t = taking.unwrap();
    eprintln!("take: out {} ticks, back {} ticks; contact tick {contact}, took at {took_at}; hand out {out:?}", t.reach, t.back);
    assert!((eat::REACH_MIN..=eat::REACH_MAX).contains(&t.reach));
    let (down, up) = kneel_ticks();
    assert_eq!(contact, 4 + down + t.reach as u64); // acted at tick 5, before its step
    assert_eq!(took_at, 4 + down + t.total() as u64 + up);
    assert_eq!(out[0], 0);
    assert_eq!(out[t.reach as usize], 1000);
    assert!(out.windows(2).take(t.reach as usize).all(|w| w[1] >= w[0]), "out, steadily");
    assert_eq!(bodies.list[0].facing, [1000, 0]);
    let (tick, o) = ate.expect("finished eating");
    eprintln!("ate {o:?} at tick {tick} over {eat_ticks} ticks; hand-to-mouth {at_mouth:?}");
    // Every µg went into the stomach, and of its energy what bread is worth (950 ‰), but
    // for what each bite rounds off.
    let Outcome::Ate { mass, energy } = o else { panic!("{o:?}") };
    assert_eq!(mass, food_mass);
    assert!((0..=10 * 50_000).contains(&(food_uj * 950 / 1000 - energy)), "{energy} µJ of {food_uj}");
    let b = &bodies.list[0];
    // (Less what has been digested and breathed out or kept as fat.)
    let gone = food_mass - b.stomach_mass;
    assert!(gone >= 0 && gone < food_mass / 4, "{gone} of {food_mass}");
    assert_eq!(b.gut_ash + b.gut_water, before.solid[2].0 + before.water.0);
    // Its warmth at 37 °C is in the gut's own line (wood's ~2 kJ/kg·K and its
    // water's, from absolute zero), not given to the air as the body's heat.
    let per_g = fv_body::units::joules(b.gut_heat) / (food_mass as f64 / 1e6);
    assert!((500.0..900.0).contains(&per_g), "{per_g} J/g");
    assert!(b.hands[0].is_none());
    // 4 bites of 8 g (the last half of one; a fifth crumb if the piece
    // took up a little dew while the hand was on its way), each a reach (0.7 s) and
    // chewing to the swallow: 18 chews of bread at 1.2 a second, 15 s.
    let bread = common::bread_id(&sim.world);
    let mut left = food_mass;
    let mut expect = 0;
    let mut bites = 0;
    while left > 0 {
        let bite = left.min(eat::BITE);
        left -= bite;
        bites += 1;
        expect += eat::BITE_AT as usize + eat::chew_ticks(bread, bite) as usize;
    }
    let whole = ((28_000_000 / PER + eat::BITE - 1) / eat::BITE) as usize;
    assert!(bites == whole || (bites == whole + 1 && food_mass - whole as i64 * eat::BITE < 1_000), "{bites} bites of {food_mass} µg");
    assert_eq!(eat::chew_ticks(bread, eat::BITE), 18 * 200 / 12);
    // (The eat starts in answer to `Took`, after that tick's step, so that
    // tick counts as eating; the last tick is back to standing.)
    assert_eq!(eat_ticks, expect);
    assert!(chew_ticks > (whole - 1) * 250 && chew_ticks * 2 > eat_ticks, "chewing most of the time: {chew_ticks} of {eat_ticks}");
    // Digestion moves its food energy to the store at 200 W: the stomach
    // never held it all at once (digestion ran alongside), and the store
    // has gained what left it.
    // (One bite, a 5 cm cell's worth, is swallowed whole before any is digested.)
    assert!(stomach_peak > 0 && (stomach_peak < q_of_uj(food_uj) || bites == 1));
    // The hand rises to the mouth over 0.7 s and back.
    // (The first entry is the eat's tick 0, the tick it started.)
    assert_eq!(at_mouth[0], 0);
    assert_eq!(at_mouth[eat::REACH as usize], 1000);
    assert_eq!(at_mouth[1], eat::hand_at_mouth(&Eating { tick: 1, ..Eating::new(0) }));
    // What 25 g of bread holds, before the gut (15.6 MJ/kg volatile, 32.8 char).
    let chem = before.solid[VOLATILE].0 * 15_600 + before.solid[CHAR].0 * 32_800;
    assert_eq!(chem, food_uj);
}

#[test]
fn a_hand_takes_at_most_two_kilograms_and_stone_is_not_food() {
    let mut sim = Sim::new(scene(), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, AT, 50_000_000_000));
    sim.step();
    assert_eq!(bodies.act(1, Act::Take { cell: ROCK.map(|v| v as i64), hand: 1 }, &mut sim), None);
    // The rock is behind and to the left: the body turns to it first.
    let mut o = Vec::new();
    let (mut rock, mut after) = (0, 0);
    for tick in 1..60 {
        sim.step();
        if matches!(&bodies.list[0].mode, Mode::Take(t) if t.tick + 1 == t.reach) { rock = cell_mass(&sim, ROCK) }
        o = bodies.step(&mut sim);
        if matches!(&bodies.list[0].mode, Mode::Take(t) if t.tick == t.reach) { after = cell_mass(&sim, ROCK) }
        check(&sim, &bodies, tick);
        if !o.is_empty() { break }
    }
    let [(1, Outcome::Took { mass })] = o[..] else { panic!("{o:?}") };
    assert!(bodies.list[0].facing[1] > 0 && bodies.list[0].facing[0] <= 0, "{:?}", bodies.list[0].facing);
    // A hand's load, or the whole block if it is less (a 5 cm cell of stone).
    assert!(mass <= eat::HAND_LOAD && mass > eat::HAND_LOAD.min(rock) - 10, "{mass}");
    assert_eq!(after, rock - mass, "the rest stays in the cell");
    check(&sim, &bodies, 0);
    assert_eq!(bodies.list[0].mode, Mode::Stand);
    assert_eq!(bodies.act(1, Act::Eat { hand: 1 }, &mut sim), Some(Outcome::Refused));
    assert_eq!(bodies.act(1, Act::Take { cell: ROCK.map(|v| v as i64), hand: 1 }, &mut sim), Some(Outcome::Refused), "hand full");
    for tick in 1..40 { sim.step(); bodies.step(&mut sim); check(&sim, &bodies, tick) }
    // Its weight is on the ground with the body's.
    let w: i64 = bodies.loads.iter().map(|l| l.1).sum();
    assert_eq!(w, bodies.list[0].weight_un());
    // (Its body lighter by what it has breathed out, some milligrams.)
    let breathed = bodies.list[0].given_mass - (bodies.list[0].taken_mass - mass);
    assert!((0..20_000_000).contains(&breathed), "{breathed} µg");
    assert!(bodies.list[0].weight_un() > ((70 * KG + mass - breathed) as i128 * 980_665 / 100_000_000) as i64 - 10);
}

/// The reach's time grows with its length (Fitts), and a stoop for a low
/// target adds to it: a table-height cell beside the body is quick, one at
/// the feet two cells off slow; both within 0.5–0.9 s, the return ~0.5 s.
#[test]
fn a_reach_takes_longer_the_further_and_lower_it_goes() {
    let b = Body::new(1, Build::PERSON, 70 * KG, AT, 50_000_000_000);
    let near_table = eat::reach_ticks(&b, common::cell_of_dm([10, 6, 12]));
    let far_table = eat::reach_ticks(&b, common::cell_of_dm([13, 6, 12]));
    let floor = eat::reach_ticks(&b, common::cell_of_dm([11, 6, 4]));
    eprintln!("table beside {near_table:?}, table 0.4 m off {far_table:?}, floor {floor:?} (ticks out, back)");
    assert!(near_table.0 < far_table.0 && far_table.0 < floor.0);
    assert!(near_table.0 >= eat::REACH_MIN && floor.0 <= eat::REACH_MAX);
    assert_eq!(near_table.1, 10);
    assert!(floor.1 > near_table.1);
    assert_eq!(eat::log2_permille(8, 1), 3000);
    assert_eq!(eat::log2_permille(3, 1), 1584);
}

/// A take cut short: before contact nothing moves (only `Interrupted`);
/// after it the hand keeps what it took (`Interrupted`, then `Took`). And
/// a take whose cell is emptied before the hand gets there ends `Refused`
/// at the return. Books exact throughout.
#[test]
fn a_take_cut_short_or_beaten_to_the_food_ends_in_an_outcome() {
    let start = || {
        let mut sim = Sim::new(scene(), Sky::NIGHT);
        let mut bodies = Bodies::default();
        bodies.add(Body::new(1, Build::PERSON, 70 * KG, AT, 50_000_000_000));
        sim.step();
        assert_eq!(bodies.act(1, Act::Take { cell: FOOD.map(|v| v as i64), hand: 0 }, &mut sim), None);
        (sim, bodies)
    };
    let steps = |sim: &mut Sim, bodies: &mut Bodies, n: u64| { let mut v = Vec::new(); for t in 0..n { sim.step(); v.extend(bodies.step(sim)); check(sim, bodies, t) } v };
    // The food is at the feet: it kneels first (`rest`), and a take cut
    // short stands up again (`Up` once on its feet).
    let reach = match take_of(&start().1.list[0].mode, true) { Some(t) => t.reach as u64, None => panic!("not taking") };
    let (down, up) = kneel_ticks();
    // Before contact.
    let (mut sim, mut bodies) = start();
    let food = cell_mass(&sim, FOOD);
    assert!(steps(&mut sim, &mut bodies, down + reach - 2).is_empty());
    assert_eq!(bodies.act(1, Act::Stand, &mut sim), None);
    assert_eq!(steps(&mut sim, &mut bodies, 1), vec![(1, Outcome::Interrupted)]);
    assert_eq!(steps(&mut sim, &mut bodies, up), vec![(1, Outcome::Up)]);
    assert!(bodies.list[0].hands[0].is_none() && cell_mass(&sim, FOOD) > food - 100_000);
    // After contact.
    let (mut sim, mut bodies) = start();
    assert!(steps(&mut sim, &mut bodies, down + reach + 1).is_empty());
    let m = bodies.list[0].hands[0].unwrap().mass();
    assert_eq!(bodies.act(1, Act::WalkTo { goal: [3 * DM, 3 * DM], speed: mm_s(1_000) }, &mut sim), None);
    assert_eq!(steps(&mut sim, &mut bodies, 1)[..2], [(1, Outcome::Interrupted), (1, Outcome::Took { mass: m })]);
    // Beaten to it: the cell is emptied mid-reach.
    let (mut sim, mut bodies) = start();
    steps(&mut sim, &mut bodies, 3);
    let k = *sim.world.get(FOOD[0], FOOD[1], FOOD[2]);
    let uj = k.skin.0 + k.solid_energy.0 + k.nuclear.0 + k.chemical(&sim.world.subs).0;
    let mass = k.solid_mass().0 + k.water.0;
    // Take it away as another taker would: write the cell, book it.
    {
        let c = sim.world.get_mut(FOOD[0], FOOD[1], FOOD[2]);
        c.solid = [Mass(0); 3];
        c.water = Mass(0);
        c.skin = Energy(0);
        c.solid_energy = Energy(0);
        c.nuclear = Energy(0);
    }
    sim.books.commands -= uj as i128;
    sim.books.commands_mass -= mass as i128;
    let o = steps(&mut sim, &mut bodies, 140);
    assert_eq!(o, vec![(1, Outcome::Refused)]);
    assert!(bodies.list[0].hands[0].is_none());
    assert_eq!(bodies.list[0].mode, Mode::Stand);
}
