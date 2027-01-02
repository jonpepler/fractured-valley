//! A body dies (`Bodies::die`): it leaves the list and lies as fv-rot's
//! flesh, full cells of `Cell::solid_of(flesh, 1000, 2_300, …)` and one part
//! cell, on the ground under its lying footprint. The body's books close,
//! the world's stay exact on the tick after and long after, held matter
//! drops as itself, a joint partner is let go, and rot then decays the
//! carcass with the books exact.

mod common;
use common::{DM, S};
use fv_body::body::*;
use fv_body::die::{self, Death, Refused, BODY_T};
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

const KG: i64 = 1_000_000_000;
const STORE: i64 = 50_000_000_000;

/// Stone ground 0.4 m deep, 4 m × 2.4 m, 2 m of air over it; fv-rot's
/// local substances in the table (unless `flesh` is false).
fn scene(flesh: bool) -> World {
    let mut w = common::world(40, 24, 20, 7, celsius(15));
    if flesh { fv_rot::subs::add_local(&mut w.subs); }
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs);
    for z in 0..4 { for y in 0..24 { for x in 0..40 { common::set(&mut w, x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    w
}

fn fat_id(sim: &Sim) -> u8 { fv_rot::subs::fat_id(&sim.world.subs).unwrap() }
fn flesh_id(sim: &Sim) -> u8 { sim.world.subs.iter().position(|s| s.name == die::FLESH_NAME).unwrap() as u8 }

/// (x, y) dm on the ground's top (soles at 0.4 m).
fn at(x: i64, y: i64) -> [i64; 3] { [x * DM + CELL / 2, y * DM + CELL / 2, 4 * DM] }

fn joules(q: i128) -> f64 { fv_body::units::joules(q) }

fn check(sim: &Sim, bodies: &Bodies, what: &str) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books: {what}");
    assert!(sim.first_impossible().is_none(), "impossible: {what}: {:?}", sim.first_impossible());
    for b in &bodies.list { assert_eq!((b.gap(), b.first_impossible()), ((0, 0), None), "body {} books: {what}", b.id) }
}

fn cell(sim: &Sim, c: [i64; 3]) -> Cell { *sim.world.get(c[0] as usize, c[1] as usize, c[2] as usize) }
fn wet(c: &Cell) -> i64 { c.solid_mass().0 + c.water.0 }

/// The flesh is fv-rot's form, of the right mass, resting on support, and
/// the world took exactly what the death says.
fn flesh_ok(sim: &Sim, d: &Death, what: &str) {
    assert_eq!(d.breath_q + d.handed_q + d.die_fat_q + d.die_unplaced_q, d.given, "{what}: the body's ledger");
    assert_eq!((d.handed_q, d.handed_mass as i128), (d.world_uj * Q_PER_UJ, d.world_mass), "{what}: handed = the world's change");
    assert_eq!(d.handed_mass + d.die_unplaced_mass, d.mass + d.held_mass, "{what}: the body's mass ledger");
    let (fid, fat) = (flesh_id(sim), fat_id(sim));
    let full = Cell::solid_of(fid, 1000, die::FLESH_MOISTURE, BODY_T, &sim.world.subs);
    let full_fat = sim.world.subs[fat as usize].full_mass.0;
    let (mut sum, mut greasy, mut part, mut mix) = (0, 0, 0, 0.0);
    for &c in &d.flesh {
        let x = cell(sim, c);
        let dry = x.solid_mass().0;
        if x.substance == fat {
            // Pure fat and its tissue's water, no more than a cell holds.
            assert!(x.solid[1].0 == 0 && x.solid[2].0 == 0 && dry <= full_fat && (x.water.0 - dry * 150 / 1000).abs() <= 1, "{what}: fat at {c:?}: {:?} {:?}", x.solid, x.water);
            greasy += dry;
        } else {
            assert_eq!(x.substance, fid, "{what}: flesh at {c:?}");
            // 785/60/155 and 2.3 of water, by what char there is; and fat in
            // it, 2.51 of volatile matter for one, and so much less water.
            let [v, c, m] = x.solid.map(|q| q.0 as f64);
            let lean = c * 1000.0 / 60.0;
            let mixed = v - lean * 0.785;
            // (The last cell has a µg of rounding from each of the others; a
            // µg of char stands for 17 of all.)
            let round = 17.0 * d.flesh.len() as f64 + 60.0;
            assert!(m >= 0.0 && (m - lean * 0.155).abs() < round && mixed > -round, "{what}: {:?}", x.solid);
            mix += mixed / 2.5096;
            // (A fat body's is a little drier: up to an eighth. The last cell has the rounding of them all.)
            let wet = (x.water.0 as f64 + mixed * 1.5096 / 2.5096) / lean;
            assert!((2.0..2.302).contains(&wet), "{what}: {wet} of water at {c:?}");
            if dry < full.solid_mass().0 - 3 { part += 1 }
        }
        sum += wet(&x);
        // Resting on support: the cell under it is solid (or flesh).
        let under = cell(sim, [c[0], c[1], c[2] - 1]);
        assert!(c[2] == 0 || under.substance != NONE, "{what}: flesh at {c:?} rests on something");
        // A dead body's tissue is at its 37 °C (to a few mK: the stores
        // round), and a little fat mixed in warms it a hair (a hare 0.1 °C).
        let t = x.temperature(&sim.world.subs);
        assert!((-10..=250).contains(&(t.0 - BODY_T.0)), "{what}: flesh at {:.3} °C", t.celsius_f64());
    }
    assert!(part <= 1, "{what}: one part cell of flesh");
    assert!(mix < full_fat as f64 / 80.0 && (greasy == 0 || mix < 20_000.0), "{what}: {mix} µg of fat mixed in");
    let n = |m: i64, of: i64| (m + of - 1) / of;
    let lean = d.mass - greasy;
    assert!((d.flesh.len() as i64 - n(lean, wet(&full)) - n(greasy, full_fat)).abs() <= 1, "{what}: no more cells than it fills: {}", d.flesh.len());
    // All its store is in the world, as fat or in its flesh.
    assert_eq!(d.die_fat_q, 0, "{what}: {} J of fat lost", joules(d.die_fat_q));
    assert_eq!(sum, d.mass, "{what}: the flesh written is all of it to the µg");
    small_rest(d, what);
}

/// What is left over is heat alone, and little: under 2 kJ per kg of the
/// body. No matter, and no air, is on it.
fn small_rest(d: &Death, what: &str) {
    let kg = (d.mass + d.held_mass) as f64 / KG as f64;
    let kj = joules(d.die_unplaced_q) / 1e3;
    eprintln!("{what}: {kg:.3} kg gave {:.1} MJ: fat's line {:.2} MJ, the rest {kj:.3} kJ and {} mg", joules(d.given) / 1e6, joules(d.die_fat_q) / 1e6, d.die_unplaced_mass / 1000);
    assert!(kj.abs() < 2.0 * kg + 0.5, "{what}: {kj} kJ unplaced from {kg} kg");
    assert_eq!(d.die_unplaced_mass, 0, "{what}: every µg is in the world");
}

/// The world ticks on with the carcass, exact every tick.
fn tick_on(sim: &mut Sim, bodies: &mut Bodies, n: u64, what: &str) -> Vec<(u64, Outcome)> {
    let mut all = Vec::new();
    for t in 0..n {
        bodies.write_loads(&mut sim.world);
        sim.step();
        all.extend(bodies.step(sim));
        check(sim, bodies, &format!("{what}, tick {t} after"));
    }
    all
}

#[test]
fn a_person_dies_standing_and_lies_as_flesh_with_exact_books() {
    let mut sim = Sim::new(scene(true), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, at(20, 12), STORE));
    for _ in 0..30 { sim.step(); bodies.step(&mut sim); }
    check(&sim, &bodies, "before");
    let b = bodies.list[0].clone();
    let before = sim.totals();
    let out = (sim.books.climate_thermal, sim.books.climate_gas);
    let d = bodies.die(1, &mut sim).expect("dies");
    assert!(bodies.list.is_empty());
    check(&sim, &bodies, "at death");
    // Everything the body held was given out, and the world took exactly
    // what the death reports; the difference is the explicit booking.
    assert_eq!(d.given, b.energy(), "a standing body gives all it holds");
    assert_eq!(d.mass + d.breath_mass, b.mass());
    assert_eq!(d.coat, [160, 70, 55], "body 1's clothes, as its figure is drawn");
    // (But for the air the flesh pushed outside.)
    let (warm, gas) = (sim.books.climate_thermal - out.0, std::array::from_fn::<i128, GASES, _>(|k| sim.books.climate_gas[k] - out.1[k]));
    let away = warm + (0..GASES).map(|k| gas[k] * GAS_CHEMICAL[k].0 as i128).sum::<i128>();
    assert_eq!(sim.totals().energy() - before.energy(), d.world_uj + d.breath_q / Q_PER_UJ - away);
    assert_eq!(sim.totals().mass() - before.mass(), d.world_mass + d.breath_mass as i128 - gas.iter().sum::<i128>());
    let litres = gas.iter().sum::<i128>() as f64 / 1.2e6;
    assert!((10.0..40.0).contains(&litres), "air made way for 70 kg (what is dry in it: its water is in its pores): {litres} L");
    // The body's ledger: handed to the world (the world's change) plus
    // the named line make all it held.
    assert_eq!((d.handed_q, d.handed_mass as i128), (d.world_uj * Q_PER_UJ, d.world_mass));
    assert_eq!(d.breath_q + d.handed_q + d.die_fat_q + d.die_unplaced_q, b.energy());
    assert_eq!(d.breath_mass + d.handed_mass + d.die_unplaced_mass, b.mass());
    assert!((0..5_000_000).contains(&d.breath_mass), "a second's breath at most: {} µg", d.breath_mass);
    assert!(b.heat > 0, "it had heat to give");
    let chem: i128 = d.flesh.iter().map(|&c| cell(&sim, c).chemical(&sim.world.subs).0 as i128).sum();
    assert_eq!(chem, d.chemical_uj, "the flesh's chemical energy is fv-core's count of its matter");
    // The dry matter is 300/990 of the wet (21.2 kg): 15.6 MJ/kg on its
    // 785 ‰ volatile part and fv-core's char 32.8 MJ/kg on its 60 ‰: 301.5 MJ.
    assert!((chem - 301_509_000_000_000).abs() < 1_000_000_000_000, "{chem} µJ");
    flesh_ok(&sim, &d, "person");
    // It lies along its heading (+x), about as long as it was tall.
    let xs: Vec<i64> = d.flesh.iter().map(|c| c[0]).collect();
    let ys: Vec<i64> = d.flesh.iter().map(|c| c[1]).collect();
    let (lx, ly) = (xs.iter().max().unwrap() - xs.iter().min().unwrap() + 1, ys.iter().max().unwrap() - ys.iter().min().unwrap() + 1);
    eprintln!("a person's carcass: {} cells, {lx} × {ly} cells, die_unplaced {:.1} MJ, {} µg", d.flesh.len(), joules(d.die_unplaced_q) / 1e6, d.die_unplaced_mass);
    assert!(lx > ly, "lies along its heading: {lx} × {ly}");
    tick_on(&mut sim, &mut bodies, 200, "person");
    for &c in &d.flesh { assert!(fv_rot::subs::is_tissue(&sim.world.subs, cell(&sim, c).substance), "still lies there") }
}

#[test]
fn a_deer_and_a_bird_die_the_same_way() {
    let mut sim = Sim::new(scene(true), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let deer = bodies.place(10 * S as i64, 6 * S as i64, 4 * S as i64, Build::DEER, &sim.world);
    let bird = bodies.place(30 * S as i64, 18 * S as i64, 4 * S as i64, Build::GREAT_TIT, &sim.world);
    for _ in 0..30 { sim.step(); bodies.step(&mut sim); }
    check(&sim, &bodies, "before");
    let (e, m) = (bodies.list[0].energy(), bodies.list[0].mass());
    let d = bodies.die(deer, &mut sim).expect("the deer dies");
    assert_eq!((d.given, d.mass + d.breath_mass), (e, m));
    assert_eq!(d.coat, pose::ROE_FUR, "a roe's coat");
    flesh_ok(&sim, &d, "deer");
    check(&sim, &bodies, "deer dead");
    let m = bodies.list[0].mass();
    let d2 = bodies.die(bird, &mut sim).expect("the bird dies");
    assert_eq!(d2.mass + d2.breath_mass, m);
    assert_eq!(d2.coat, pose::TIT_FEATHER);
    assert_eq!(d2.flesh.len(), 1, "18 g: one part cell");
    flesh_ok(&sim, &d2, "bird");
    assert!(bodies.list.is_empty());
    check(&sim, &bodies, "both dead");
    tick_on(&mut sim, &mut bodies, 100, "deer and bird");
}

#[test]
fn refusals_change_nothing() {
    let mut sim = Sim::new(scene(true), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, at(20, 12), STORE));
    sim.step(); bodies.step(&mut sim);
    assert_eq!(bodies.die(9, &mut sim), Err(Refused::NoBody));

    // No flesh in the table: refused, nothing changes.
    let mut sim = Sim::new(scene(false), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, at(20, 12), STORE));
    sim.step(); bodies.step(&mut sim);
    let (h, b) = (sim.hash(), bodies.list.clone());
    assert_eq!(bodies.die(1, &mut sim), Err(Refused::NoFlesh));
    assert_eq!((sim.hash(), &bodies.list), (h, &b));
}

#[test]
fn dying_while_holding_drops_the_matter_as_itself() {
    let mut w = scene(true);
    let food = [21 * S, 12 * S, 4 * S];
    w.set(food[0], food[1], food[2], Cell::solid_of(WOOD, 100, 120, celsius(15), &w.subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, [20 * DM + 50_000, 12 * DM + CELL / 2, 4 * DM], STORE));
    sim.step(); bodies.step(&mut sim);
    let c = [food[0] as i64, food[1] as i64, food[2] as i64];
    assert_eq!(bodies.act(1, Act::Take { cell: c, hand: 0 }, &mut sim), None);
    let mut held = None;
    for _ in 0..200 {
        sim.step();
        bodies.step(&mut sim);
        if let Some(h) = bodies.list[0].hands[0] { held = Some(h); break }
    }
    let h = held.expect("took it");
    check(&sim, &bodies, "holding");
    // Dies mid-take, the piece in hand.
    let e = bodies.list[0].energy();
    let m = bodies.list[0].mass();
    let d = bodies.die(1, &mut sim).expect("dies");
    check(&sim, &bodies, "dead");
    assert_eq!(d.given, e);
    assert_eq!(d.dropped.len(), 1);
    assert_eq!(d.held_mass, h.mass());
    assert_eq!(d.breath_mass + d.mass + d.held_mass, m, "tissue and what it held: all of it");
    let x = cell(&sim, d.dropped[0]);
    assert_eq!((x.substance, x.solid.map(|v| v.0), x.water.0), (WOOD, h.solid, h.water), "dropped as itself");
    assert_ne!(cell(&sim, [d.dropped[0][0], d.dropped[0][1], d.dropped[0][2] - 1]).substance, NONE, "on something");
    flesh_ok(&sim, &d, "holder");
    tick_on(&mut sim, &mut bodies, 100, "holder");
}

/// Two people, one carrying the other; `who` dies once the load is up.
fn carry_and_die(who: u64) -> (Sim, Bodies, Death, Vec<(u64, Outcome)>) {
    let mut sim = Sim::new(scene(true), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, at(15, 12), STORE));
    bodies.add(Body::new(2, Build::PERSON, 60 * KG, [15 * DM + CELL / 2 + 500_000, 12 * DM + CELL / 2, 4 * DM], STORE));
    sim.step(); bodies.step(&mut sim);
    assert_eq!(bodies.act(1, Act::Carry { partner: 2 }, &mut sim), None);
    let mut up = false;
    for _ in 0..100 {
        sim.step();
        if bodies.step(&mut sim).iter().any(|o| matches!(o.1, Outcome::Lifted { .. })) { up = true; break }
    }
    assert!(up, "lifted");
    assert_eq!(bodies.act(1, Act::WalkTo { goal: [30 * DM, 12 * DM + CELL / 2], speed: mm_s(1_000) }, &mut sim), None);
    for _ in 0..10 { sim.step(); bodies.step(&mut sim); }
    check(&sim, &bodies, "carrying");
    let e = bodies.list.iter().find(|b| b.id == who).unwrap().energy();
    let d = bodies.die(who, &mut sim).expect("dies");
    if who == 2 { assert!(d.given > e, "the carried body falls the rest of the way: its height is heat") }
    check(&sim, &bodies, "dead");
    flesh_ok(&sim, &d, "carry");
    let out = tick_on(&mut sim, &mut bodies, 120, "after the carry");
    (sim, bodies, d, out)
}

#[test]
fn a_carrier_dies_and_the_carried_body_falls_free() {
    let (_, bodies, _, out) = carry_and_die(1);
    assert_eq!(bodies.list.len(), 1);
    assert_eq!(out.first(), Some(&(2, Outcome::Interrupted)), "the carried body is let go: {out:?}");
    assert!(out.iter().any(|o| o.0 == 2 && matches!(o.1, Outcome::Fell { .. })), "and lands: {out:?}");
}

#[test]
fn a_carried_body_dies_and_the_carrier_stops() {
    let (_, bodies, _, out) = carry_and_die(2);
    assert_eq!(bodies.list.len(), 1);
    assert_eq!(out.first(), Some(&(1, Outcome::Interrupted)), "{out:?}");
    assert_eq!(bodies.list[0].mode, Mode::Stand);
}

#[test]
fn a_hugger_dies_and_the_other_is_let_go() {
    let mut sim = Sim::new(scene(true), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, at(15, 12), STORE));
    bodies.add(Body::new(2, Build::PERSON, 60 * KG, [15 * DM + CELL / 2 + 400_000, 12 * DM + CELL / 2, 4 * DM], STORE));
    sim.step(); bodies.step(&mut sim);
    assert_eq!(bodies.act(1, Act::Hug { partner: 2 }, &mut sim), None);
    for _ in 0..10 { sim.step(); bodies.step(&mut sim); }
    let d = bodies.die(2, &mut sim).expect("dies");
    flesh_ok(&sim, &d, "hug");
    let out = tick_on(&mut sim, &mut bodies, 40, "after the hug");
    assert_eq!(out.first(), Some(&(1, Outcome::Interrupted)), "{out:?}");
    assert_eq!(bodies.list[0].mode, Mode::Stand);
}

#[test]
fn dying_mid_fall_lies_on_the_ground_below() {
    let mut sim = Sim::new(scene(true), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, [20 * DM + CELL / 2, 12 * DM + CELL / 2, 15 * DM], STORE));
    bodies.list[0].mode = Mode::Fall { from_z: 15 * DM };
    for _ in 0..5 { sim.step(); bodies.step(&mut sim); }
    let b = bodies.list[0].clone();
    assert!(matches!(b.mode, Mode::Fall { .. }) && b.vel[2] < 0, "falling");
    let d = bodies.die(1, &mut sim).expect("dies");
    // Its height above the ground and its motion became heat.
    assert_eq!(d.given, b.energy() + potential(b.mass(), b.pos[2] - 4 * DM));
    assert!(d.flesh.iter().all(|c| c[2] < cells(7)), "on the ground, not in the air: {:?}", d.flesh.iter().map(|c| c[2]).max());
    assert_eq!(d.flesh.iter().map(|c| c[2]).min(), Some(cells(4)));
    flesh_ok(&sim, &d, "faller");
    check(&sim, &bodies, "dead");
    tick_on(&mut sim, &mut bodies, 100, "faller");
}

fn cells(dm: i64) -> i64 { common::cells(dm) }

#[test]
fn rot_decays_the_carcass_with_the_books_exact() {
    use fv_rot::{kin::DAY_MS, Kind, Rot};
    let mut sim = Sim::new(scene(true), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, at(20, 12), STORE));
    for _ in 0..5 { sim.step(); bodies.step(&mut sim); }
    let d = bodies.die(1, &mut sim).expect("dies");
    let mut rot = Rot::new();
    rot.params.every = 20;
    for &c in &d.flesh {
        let at = [c[0] as usize, c[1] as usize, c[2] as usize];
        assert!(rot.adopt(&sim, at), "rot takes the flesh at {c:?}");
        rot.set_coat(at, d.coat);
    }
    assert_eq!(rot.coats.len(), d.flesh.len());
    assert!(rot.patches.values().all(|p| p.kind == Kind::Flesh));
    let exact = |sim: &Sim, rot: &Rot, what: &str| {
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{what}");
        assert!(sim.first_impossible().is_none(), "{what}: {:?}", sim.first_impossible());
        rot.check(sim).unwrap_or_else(|e| panic!("{what}: labels: {e}"));
    };
    exact(&sim, &rot, "deposited");
    for t in 0..400 {
        sim.step();
        rot.after_tick(&mut sim);
        if t % 20 == 19 { exact(&sim, &rot, &format!("tick {t}")) }
    }
    let organic0: i64 = d.flesh.iter().map(|&c| cell(&sim, c).solid[0].0).sum();
    for day in 0..10 {
        rot.advance(&mut sim, DAY_MS);
        exact(&sim, &rot, &format!("day {day}"));
    }
    let s = rot.sums();
    eprintln!("ten days: respired {} g of the carcass's {} g of organic matter", s.respired / 1_000_000, organic0 / 1_000_000);
    assert!(s.respired > 0, "the carcass rots");
}

#[test]
fn a_death_round_trips_through_a_save() {
    let mut sim = Sim::new(scene(true), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, at(15, 12), STORE));
    bodies.add(Body::new(2, Build::PERSON, 60 * KG, [15 * DM + CELL / 2 + 400_000, 12 * DM + CELL / 2, 4 * DM], STORE));
    sim.step(); bodies.step(&mut sim);
    assert_eq!(bodies.act(1, Act::Hug { partner: 2 }, &mut sim), None);
    sim.step(); bodies.step(&mut sim);
    bodies.die(2, &mut sim).expect("dies");
    // The dead body is gone; the partner's `Interrupted` waits.
    let bytes = save::encode(&bodies);
    let back = save::decode(&bytes).expect("decodes");
    assert_eq!((&back.list, &back.loads, &back.pending), (&bodies.list, &bodies.loads, &bodies.pending));
    assert_eq!(back.pending, vec![(1, Outcome::Interrupted)]);
}

/// The valley's own people (a woman of 51 kg, lying at rest when she dies)
/// go the same way: all of her tissue as flesh, every book exact.
#[test]
fn a_villager_dies_lying_down() {
    let mut sim = Sim::new(scene(true), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let build = Build::villager(true, 30);
    bodies.add(Body::new(1, build, build.mass, at(20, 12), STORE));
    assert_eq!(bodies.act(1, Act::Posture(fv_body::wild::Posture::Lie), &mut sim), None);
    let out = tick_on(&mut sim, &mut bodies, 120, "lying down");
    assert!(out.contains(&(1, Outcome::Posed(fv_body::wild::Posture::Lie))), "{out:?}");
    let (given, m) = (bodies.list[0].energy(), bodies.list[0].mass());
    let d = bodies.die(1, &mut sim).unwrap();
    check(&sim, &bodies, "a villager's death");
    flesh_ok(&sim, &d, "a villager");
    assert_eq!((d.mass + d.breath_mass, d.given), (m, given));
    assert!(bodies.list.is_empty() && bodies.loads.is_empty());
    tick_on(&mut sim, &mut bodies, 60, "after a villager's death");
}

/// Shut in a stone shaft with no room for the flesh: refused, and the
/// world, the bodies and the books are as they were.
#[test]
fn no_room_changes_nothing() {
    let mut w = scene(true);
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs);
    for z in 4..20 { for y in 0..24 { for x in 0..40 { if (x, y) != (20, 12) { common::set(&mut w, x, y, z, stone) } } } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, at(20, 12), STORE));
    bodies.step(&mut sim);
    let (h, saved, books) = (sim.hash(), save::encode(&bodies), sim.books.clone());
    assert_eq!(bodies.die(1, &mut sim), Err(Refused::NoRoom));
    assert_eq!((sim.hash(), save::encode(&bodies)), (h, saved));
    assert_eq!(sim.books, books);
}

/// The dead's ids aren't given again, and what their books couldn't place
/// is kept as a running total, across a save.
#[test]
fn the_deaths_are_counted_and_their_ids_stay_theirs() {
    let mut sim = Sim::new(scene(true), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let (z, n) = (4 * S as i64, S as i64);
    let a = bodies.place(8 * n, 12 * n, z, Build::MAN, &sim.world);
    let b = bodies.place(30 * n, 12 * n, z, Build::HARE, &sim.world);
    let d1 = bodies.die(b, &mut sim).unwrap();
    let mut bodies = save::decode(&save::encode(&bodies)).unwrap();
    let c = bodies.place(30 * n, 5 * n, z, Build::FOX, &sim.world);
    assert!(c > b && b > a, "{a} {b} {c}");
    let d2 = bodies.die(c, &mut sim).unwrap();
    assert_eq!(bodies.died, Died { deaths: 2, fat_q: d1.die_fat_q + d2.die_fat_q, unplaced_q: d1.die_unplaced_q + d2.die_unplaced_q, unplaced_mass: (d1.die_unplaced_mass + d2.die_unplaced_mass) as i128 });
    let d3 = bodies.die(a, &mut sim).unwrap();
    assert_eq!(bodies.died.deaths, 3);
    assert_eq!(bodies.place(8 * n, 5 * n, z, Build::MAN, &sim.world), c + 1, "no one is left, and still a new id");
    let _ = d3;
    check(&sim, &bodies, "three deaths");
}

/// Flesh is laid clear of all of a deer standing by, legs, trunk and head.
#[test]
fn flesh_is_laid_clear_of_a_deer_standing_by() {
    let mut sim = Sim::new(scene(true), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, at(20, 12), STORE));
    bodies.add(Body::new(2, Build::DEER, Build::DEER.mass, at(26, 12), STORE));
    sim.step(); bodies.step(&mut sim);
    let deer = bodies.list[1].clone();
    let space = die::space_of(&deer);
    // The space holds the drawn deer: every joint of its figure is in it.
    let fig = &bodies.figures(Some(&sim.world), 0, 0.0)[1];
    for j in fig.joints.iter().take(fig.plan.joints()) {
        let c = j.map(|v| v.floor() as i64);
        let near = space.iter().any(|s| (0..3).all(|k| (s[k] - c[k]).abs() <= S as i64));
        assert!(near, "joint {j:?} outside the deer's space");
    }
    let d = bodies.die(1, &mut sim).unwrap();
    for c in d.flesh.iter().chain(&d.dropped) { assert!(!space.contains(c), "flesh at {c:?} in the deer") }
    flesh_ok(&sim, &d, "beside a deer");
    tick_on(&mut sim, &mut bodies, 40, "beside a deer");
}

/// A living body counts its tissue by fv-rot's flesh, whatever is in its
/// world's table: the constants here are fv-rot's.
#[test]
fn a_living_bodys_tissue_is_the_flesh_it_becomes() {
    let f = fv_rot::subs::flesh();
    assert_eq!((f.composition, f.volatile_chemical, f.specific_heat, f.typical_moisture), (die::FLESH_PARTS, die::FLESH_CHEMICAL, die::FLESH_HEAT, die::FLESH_MOISTURE));
    // 4.31 MJ/kg, and 1.1 MJ/kg of warmth from absolute zero.
    assert!((die::tissue_chemical_uj(KG) - 4_307_000_000_000).abs() < 1_000_000_000, "{}", die::tissue_chemical_uj(KG));
    // A placed man: 13.5 % fat at 39 MJ/kg in store, the rest lean.
    let sim = Sim::new(scene(true), Sky::NIGHT);
    let mut bodies = Bodies::default();
    for (b, fat) in [(Build::MAN, 135), (Build::WOMAN, 209)] {
        let id = bodies.place(20 * S as i64, 12 * S as i64, 4 * S as i64, b, &sim.world);
        let b = bodies.get_mut(id).unwrap().clone();
        assert_eq!(b.build.fat, b.frame / 1000 * fat);
        assert_eq!((b.lean, b.store), (b.frame - b.build.fat, q_of_uj(b.build.fat * FAT_UJ_PER_UG)));
        assert_eq!(b.energy(), b.store + q_of_uj(die::tissue_chemical_uj(b.lean) + die::tissue_warmth_uj(&b.build, b.lean, b.build.fat, 0)));
        eprintln!("{} kg: {:.0} MJ of fat, {:.0} MJ of lean tissue", b.frame / KG, joules(b.store) / 1e6, die::tissue_chemical_uj(b.lean) as f64 / 1e12);
    }
}

/// A placed woman's fat lies as fat, all its 418 MJ in the world. Starved to nothing left, or nearly,
/// she is lighter by the fat she burnt: the line is never below
/// zero, and the world gains only what she had.
#[test]
fn a_bodys_fat_lies_as_fat() {
    for (what, left) in [("a woman", 1000), ("a starving woman", 50), ("a starved woman", 0)] {
        let mut sim = Sim::new(scene(true), Sky::NIGHT);
        let mut bodies = Bodies::default();
        let id = bodies.place(20 * S as i64, 12 * S as i64, 4 * S as i64, Build::WOMAN, &sim.world);
        let b = bodies.get_mut(id).unwrap();
        // Burnt at once, most of its heat gone already: what's left turns the
        // fat's water to vapour at the next breath, and then goes too.
        let burnt = b.store * (1000 - left) / 1000;
        b.store -= burnt;
        b.heat += burnt / 10;
        b.given += burnt - burnt / 10;
        for _ in 0..20 { sim.step(); bodies.step(&mut sim); }
        let b = bodies.get_mut(id).unwrap();
        assert!(b.heat >= 0);
        b.given += b.heat;
        b.heat = 0;
        // (Until the air it warmed has blown away.)
        for _ in 0..400 { sim.step(); bodies.step(&mut sim); }
        check(&sim, &bodies, what);
        let b = bodies.list[0].clone();
        let d = bodies.die(id, &mut sim).unwrap();
        check(&sim, &bodies, what);
        // She has breathed the burnt fat out.
        assert_eq!(d.mass + d.breath_mass, b.mass());
        let fat = (b.store.max(0) / Q_PER_UJ) as i64 / FAT_UJ_PER_UG;
        assert!((d.mass - b.lean - fat).abs() < 10_000, "{what}: {} of {}", d.mass, b.lean + fat);
        assert_eq!(d.breath_q + d.handed_q + d.die_fat_q + d.die_unplaced_q, d.given);
        small_rest(&d, what);
        assert_eq!(d.die_fat_q, 0, "{what}: {} J", joules(d.die_fat_q));
        let lies: i64 = d.flesh.iter().map(|&c| cell(&sim, c)).filter(|c| c.substance == fat_id(&sim)).map(|c| c.solid[0].0).sum();
        // (The starved woman's last few grams are in her flesh.)
        if left > 0 { assert_eq!(lies, d.mass - b.lean, "{what}: every µg of it as fat") } else { assert_eq!(lies, 0) }
        assert_eq!(bodies.died.fat_q, d.die_fat_q);
        // The food energy in the flesh is what she had, no more.
        let had = die::tissue_chemical_uj(b.lean) as i128 + b.store / Q_PER_UJ;
        assert!(d.chemical_uj <= had + 1_000, "{what}: {} µJ of {had}", d.chemical_uj);
        // (A breath's worth went last, up to a second's.)
        assert!(d.chemical_uj >= had - 1_000_000, "{what}: all of it, to a joule: {} of {had}", d.chemical_uj);
        let sum: i64 = d.flesh.iter().map(|&c| wet(&cell(&sim, c))).sum();
        assert_eq!(sum, d.mass, "{what}: all of her to the µg");
        tick_on(&mut sim, &mut bodies, 60, what);
    }
}

/// What is in the stomach goes into the carcass, with the food energy it
/// still has, whatever it was: half digested, all digested, or richer than
/// flesh could be.
#[test]
fn the_guts_contents_go_into_the_carcass() {
    // (What, whose, grams in all, grams of it water, MJ.)
    for (what, build, g, water, mj) in [("half digested", Build::MAN, 1_400, 700, 10), ("berries, all digested", Build::MAN, 1_000, 840, 0), ("char", Build::MAN, 300, 0, 9), ("a deer full of leaves", Build::DEER, 1_500, 700, 12)] {
        let mut sim = Sim::new(scene(true), Sky::NIGHT);
        let mut bodies = Bodies::default();
        let id = bodies.place(20 * S as i64, 12 * S as i64, 4 * S as i64, build, &sim.world);
        let b = bodies.get_mut(id).unwrap();
        let (gut, uj) = (g * 1_000_000, mj * 1_000_000_000_000);
        b.stomach_mass = gut;
        b.stomach = q_of_uj(uj);
        b.gut_water = water * 1_000_000;
        b.gut_heat = q_of_uj(die::warmth_uj([gut - b.gut_water, 0, 0], b.gut_water, die::FLESH_HEAT));
        b.start_energy = b.energy();
        b.start_mass = b.mass();
        let (frame, before) = (b.frame, b.clone());
        let d = bodies.die(id, &mut sim).unwrap();
        check(&sim, &bodies, what);
        assert_eq!((d.mass, d.given), (frame + gut, before.energy()));
        let sum: i64 = d.flesh.iter().map(|&c| wet(&cell(&sim, c))).sum();
        assert_eq!(sum, d.mass, "{what}: all of it, to the µg");
        // Its food energy, to under a joule.
        let chem = d.chemical_uj - die::tissue_chemical_uj(before.lean) as i128 - before.store / Q_PER_UJ;
        assert!((chem - uj as i128).abs() < 1_000_000, "{what}: {chem} µJ of {uj}");
        let full = Cell::solid_of(flesh_id(&sim), 1000, die::FLESH_MOISTURE, BODY_T, &sim.world.subs);
        for &c in &d.flesh { let x = cell(&sim, c); if x.substance != flesh_id(&sim) { continue } assert!(x.solid_mass().0 <= full.solid_mass().0 && x.water.0 <= full.water.0, "{what}: no cell holds more than a full one") }
        // The water comes out as water, not ash.
        let wet_flesh = die::flesh_parts(before.lean).1;
        let water_out: i64 = d.flesh.iter().map(|&c| cell(&sim, c).water.0).sum();
        assert_eq!(water_out, wet_flesh + water * 1_000_000, "{what}: its water to the µg");
        let drift = joules(d.die_unplaced_q) / 1e3;
        eprintln!("{what}: {} cells, the rest {drift:.1} kJ", d.flesh.len());
        assert!(drift.abs() < 0.4 * g as f64, "{what}: {drift} kJ unplaced for {g} g in the gut");
        tick_on(&mut sim, &mut bodies, 40, what);
    }
}

/// A last meal isn't fat. A body that died with food in its gut has no more fat to rot
/// than one that died empty, and with no flies keeps no larger share of its soft matter,
/// a month or a year on: a big body, whose fat lies in cells of its own, and small ones that have it mixed in.
#[test]
fn a_last_meal_rots_with_the_body_and_is_not_taken_for_fat() {
    use fv_rot::{kin::DAY_MS, Rot, LIT_S};
    // Leaves, wet: 700 g of water a kg, 18.1 MJ a kg dry; or lean meat.
    let (leaves, meat) = ((700, 5_430), (697, 4_310));
    for (what, build, share, (wet, kj)) in [("a man, leaves", Build::MAN, 20, leaves), ("a man, meat", Build::MAN, 20, meat), ("a hare", Build::HARE, 40, leaves), ("a great tit", Build::GREAT_TIT, 40, leaves)] {
        let run = |fed: bool| {
            let mut sim = Sim::new(scene(true), Sky::NIGHT);
            let mut bodies = Bodies::default();
            let id = bodies.place(20 * S as i64, 12 * S as i64, 4 * S as i64, build, &sim.world);
            let b = bodies.get_mut(id).unwrap();
            let gut = if fed { b.mass() * share / 1_000 } else { 0 };
            (b.stomach_mass, b.gut_water, b.stomach) = (gut, gut * wet / 1_000, q_of_uj(gut * kj));
            b.gut_heat = q_of_uj(die::warmth_uj([gut - b.gut_water, 0, 0], b.gut_water, die::FLESH_HEAT));
            (b.start_energy, b.start_mass) = (b.energy(), b.mass());
            let d = bodies.die(id, &mut sim).unwrap();
            let mut rot = Rot::new();
            rot.params.insects = false;
            for &c in &d.flesh { assert!(rot.adopt(&sim, c.map(|v| v as usize))) }
            let fat: i64 = rot.patches.values().map(|p| p.pool[LIT_S] as i64).sum();
            let soft = |sim: &Sim| d.flesh.iter().map(|&c| cell(sim, c).solid[0].0).sum::<i64>();
            let had = soft(&sim);
            let left = [30, 335].map(|n| { for _ in 0..n { rot.advance(&mut sim, DAY_MS) } soft(&sim) });
            check(&sim, &bodies, what);
            rot.check(&sim).unwrap();
            (fat, had, left)
        };
        let ((fat, had, left), (fat_fed, had_fed, left_fed)) = (run(false), run(true));
        eprintln!("{what}: mg of fat {} empty, {} fed; g of soft matter {} and {}, after a month {} and {}, a year {} and {}", fat / 1000, fat_fed / 1000,
            had / 1_000_000, had_fed / 1_000_000, left[0] / 1_000_000, left_fed[0] / 1_000_000, left[1] / 1_000_000, left_fed[1] / 1_000_000);
        assert!((fat_fed - fat).abs() <= fat / 1_000 + 1_000, "{what}: {fat_fed} µg of fat fed, {fat} empty");
        for k in 0..2 { assert!(left_fed[k] as f64 / had_fed as f64 <= left[k] as f64 / had as f64 + 0.002, "{what}: the meal keeps longer than the body: {left:?} of {had}, {left_fed:?} of {had_fed}") }
    }
}

/// The dead seen from above: how many cells of flesh lie in each column.
fn plan_of(d: &Death) -> (Vec<String>, [i64; 3]) {
    let r = |k: usize| (d.flesh.iter().map(|c| c[k]).min().unwrap(), d.flesh.iter().map(|c| c[k]).max().unwrap());
    let (x, y, z) = (r(0), r(1), r(2));
    let rows = (y.0..=y.1).rev().map(|j| (x.0..=x.1).map(|i| match d.flesh.iter().filter(|c| c[0] == i && c[1] == j).count() { 0 => '.', n => char::from_digit(n as u32, 10).unwrap() }).collect()).collect();
    (rows, [x.1 - x.0 + 1, y.1 - y.0 + 1, z.1 - z.0 + 1])
}

/// The dead lie as the bodies they were: as long as they were tall, a hand
/// or two deep, with legs, arms, neck and head to be seen; in no more cells
/// than their mass fills, all in one piece.
#[test]
fn the_dead_lie_in_the_shape_of_their_bodies() {
    let [bedded, curled] = [fv_body::wild::Posture::Bedded, fv_body::wild::Posture::Curled].map(|posture| Mode::Posture(fv_body::wild::Posing { posture, t: 100, under: [None; 3] }));
    for (what, build, mode, facing) in [
        ("a man", Build::MAN, Mode::Stand, [1000, 0]), ("a woman turned", Build::WOMAN, Mode::Stand, [600, 800]),
        ("a roe", Build::DEER, Mode::Stand, [1000, 0]), ("a bedded roe", Build::DEER, bedded, [1000, 0]),
        ("a curled fox", Build::FOX, curled, [1000, 0]), ("a fox", Build::FOX, Mode::Stand, [1000, 0]), ("a hare", Build::HARE, Mode::Stand, [1000, 0]),
    ] {
        let mut sim = Sim::new(scene(true), Sky::NIGHT);
        let mut bodies = Bodies::default();
        let mut b = Body::new(1, build, build.mass, at(20, 12), STORE);
        b.facing = facing;
        b.mode = mode;
        bodies.add(b);
        let d = bodies.die(1, &mut sim).unwrap();
        flesh_ok(&sim, &d, what);
        let (rows, size) = plan_of(&d);
        eprintln!("{what}: {} cells, {size:?}", d.flesh.len());
        for r in &rows { eprintln!("    {r}") }
        // Told where it lies: here on open ground, as planned but for a cell
        // or so (a fox is only 7).
        let l = d.lies.clone().unwrap();
        assert_eq!((l.pos, l.facing, l.build), (at(20, 12), facing, build), "{what}");
        assert!((800..=1000).contains(&l.laid) && (l.laid >= 900 || d.flesh.len() < 10), "{what}: {} per mille laid", l.laid);
        // An animal is its coat all over; a person's hands and head are bare,
        // about a head and two hands of them, and the rest is clothes.
        assert_eq!(d.coats.len(), d.flesh.len());
        let bare = d.coats.iter().filter(|c| **c != d.coat).count() * 1000 / d.coats.len();
        eprintln!("    bare: {bare} per mille");
        if build.plan == Plan::Biped { assert!((95..180).contains(&bare), "{what}: {bare} per mille bare") } else { assert_eq!(bare, 0, "{what}: fur all over") }
        // In no more cells than its mass fills (`flesh_ok`), and one piece:
        // every cell touches another (corners count).
        let mut piece = vec![d.flesh[0]];
        let mut i = 0;
        while i < piece.len() {
            let p = piece[i];
            for c in &d.flesh { if !piece.contains(c) && (0..3).all(|k| (c[k] - p[k]).abs() <= 1) { piece.push(*c) } }
            i += 1;
        }
        assert_eq!(piece.len(), d.flesh.len(), "{what}: all in one piece");
        assert!(size[2] * CELL <= 250_000, "{what}: lies flat, not in a heap: {size:?}");
        // Its longest way across, against the length it should lie: a person's
        // height, an animal's trunk, neck and head.
        let far = d.flesh.iter().flat_map(|a| d.flesh.iter().map(move |b| ((a[0] - b[0]).pow(2) + (a[1] - b[1]).pow(2)) as f64)).fold(0.0, f64::max).sqrt() * CELL as f64 / 1e6;
        let long = match build.plan { Plan::Quadruped(q) => q.body + (build.height - build.leg).max(q.body / 4), _ => build.height } as f64 / 1e6;
        eprintln!("    {far:.2} m across; the body is {long:.2} m");
        // (Four cells of hare can't be as long as a hare.)
        if !what.contains("curled") && d.flesh.len() > 6 { assert!((0.7 * long..1.25 * long).contains(&far), "{what}: {far} m of {long} m") }
        tick_on(&mut sim, &mut bodies, 60, what);
    }
}

/// A person who dies half way up a wall falls and lies along its foot, on
/// the ground and out of the stone, with every book exact.
#[test]
fn dying_on_a_wall_lies_at_its_foot() {
    let mut w = scene(true);
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs);
    for z in 4..19 { for y in 0..24 { for x in 24..40 { common::set(&mut w, x, y, z, stone) } } }
    for y in 0..24 { common::set(&mut w, 23, y, 10, stone) }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, [24 * DM - 250_000, 12 * DM + CELL / 2, 4 * DM], STORE));
    sim.step(); bodies.step(&mut sim);
    assert_eq!(bodies.act(1, Act::ClimbTo { goal: [26 * DM, 12 * DM + CELL / 2, 19 * DM] }, &mut sim), None);
    let mut up = false;
    for _ in 0..600 {
        sim.step(); bodies.step(&mut sim);
        if matches!(bodies.list[0].mode, Mode::Climb(_)) && bodies.list[0].pos[2] > 7 * DM { up = true; break }
    }
    assert!(up, "off the ground: {:?}", bodies.list[0].pos);
    let b = bodies.list[0].clone();
    let d = bodies.die(1, &mut sim).expect("dies");
    assert_eq!(d.given, b.energy() + potential(b.mass(), b.pos[2] - 4 * DM), "its height is heat");
    check(&sim, &bodies, "dead at the wall");
    flesh_ok(&sim, &d, "climber");
    let (rows, size) = plan_of(&d);
    for r in &rows { eprintln!("    {r}") }
    assert!(size[1] > size[0], "along the wall: {size:?}");
    assert!(d.flesh.iter().all(|c| c[2] < cells(7)), "on the ground");
    tick_on(&mut sim, &mut bodies, 60, "climber");
}

/// An animal that falls from standing has its legs away from the camera
/// (which looks from +x +y), whichever way it faced, and says which side.
#[test]
fn a_dead_animals_legs_are_away_from_the_camera() {
    for facing in [[1000, 0], [0, 1000], [-1000, 0], [0, -1000], [600, 800], [800, -600]] {
        let mut sim = Sim::new(scene(true), Sky::NIGHT);
        let mut bodies = Bodies::default();
        let mut b = Body::new(1, Build::DEER, Build::DEER.mass, at(20, 12), Build::DEER.store_uj());
        b.facing = facing;
        bodies.add(b);
        let d = bodies.die(1, &mut sim).unwrap();
        let l = d.lies.clone().unwrap();
        assert_eq!((l.how, l.left), (die::How::Stretched, facing[0] < facing[1]));
        // Its cells reach further that way from the trunk's line.
        let side = |c: &[i64; 3]| { let v = [c[0] * CELL + CELL / 2 - l.pos[0], c[1] * CELL + CELL / 2 - l.pos[1]]; (v[1] * facing[0] - v[0] * facing[1]) / 1000 * if l.left { 1 } else { -1 } };
        let (legs, back) = (d.flesh.iter().map(side).max().unwrap(), -d.flesh.iter().map(side).min().unwrap());
        assert!(legs >= back + DM, "{facing:?}: {legs} µm on the legs' side, {back} on the other");
        let far = if l.left { -facing[1] + facing[0] } else { facing[1] - facing[0] };
        assert!(far < 0, "{facing:?}: the legs' side is away from +x +y");
    }
}

/// fv-body's fat is fv-rot's: its energy, water and heat capacity.
#[test]
fn fat_is_fv_rots() {
    let f = fv_rot::subs::fat();
    assert_eq!((f.name, f.volatile_chemical.0, f.specific_heat), (die::FAT_NAME, FAT_UJ_PER_UG, die::FLESH_HEAT));
    assert_eq!((die::FAT_WATER, die::FAT_LEAST), (fv_rot::subs::FAT_WATER, f.full_mass.0 / 80));
}

/// Fat lies inside the trunk with flesh over it, as far as that can be, and
/// under the coat: a man's, a woman's (twice as much), a fat roe's.
#[test]
fn fat_lies_inside_the_trunk() {
    let mut roe = Build::DEER;
    roe.fat *= 2;
    for (what, build, under) in [("a man", Build::MAN, 900), ("a woman", Build::WOMAN, 600), ("a fat roe", roe, 500), ("a tit", Build::GREAT_TIT, 0)] {
        let mut sim = Sim::new(scene(true), Sky::NIGHT);
        let mut bodies = Bodies::default();
        bodies.add(Body::new(1, build, build.mass, at(20, 12), build.store_uj()));
        let d = bodies.die(1, &mut sim).unwrap();
        flesh_ok(&sim, &d, what);
        let is_fat = |c: &[i64; 3]| cell(&sim, *c).substance == fat_id(&sim);
        let fat: Vec<_> = d.flesh.iter().filter(|c| is_fat(c)).collect();
        let covered = fat.iter().filter(|c| d.flesh.contains(&[c[0], c[1], c[2] + 1])).count();
        let kg = fat.iter().map(|c| cell(&sim, **c).solid[0].0).sum::<i64>() as f64 / KG as f64;
        eprintln!("{what}: {kg:.2} kg of fat in {} of {} cells, {covered} with flesh over", fat.len(), d.flesh.len());
        if build.fat < 10_000_000 { assert!(fat.is_empty()); continue }
        assert!((kg - build.fat as f64 / KG as f64).abs() < 1e-3);
        assert!(covered * 1000 >= fat.len() * under, "{what}: {covered} of {}", fat.len());
        // Its bare skin and hair aside, all its fat is under its coat.
        for (c, k) in d.flesh.iter().zip(&d.coats) { if is_fat(c) { assert_eq!(*k, d.coat, "{what}: at {c:?}") } }
        tick_on(&mut sim, &mut bodies, 60, what);
    }
}

/// Too little fat for a cell of its own is in the flesh, all its energy: a
/// tit's gram, and what a starved adult has left. Nothing is on the fat's
/// line, whatever is in the store, down to the last µg and below it.
#[test]
fn a_little_fat_is_in_the_flesh() {
    // What the same body leaves unplaced with no fat at all.
    let bare = |build: Build| {
        let mut sim = Sim::new(scene(true), Sky::NIGHT);
        let mut bodies = Bodies::default();
        bodies.add(Body::new(1, build, build.mass, at(20, 12), 0));
        joules(bodies.die(1, &mut sim).unwrap().die_unplaced_q)
    };
    for (what, build, fat_uj) in [
        ("a tit", Build::GREAT_TIT, Build::GREAT_TIT.store_uj()), ("a starved man", Build::MAN, die::FAT_LEAST / 2 * FAT_UJ_PER_UG), ("a starved woman", Build::WOMAN, die::FAT_LEAST / 10 * FAT_UJ_PER_UG + 12_345),
        ("one with a µg", Build::MAN, FAT_UJ_PER_UG), ("one with less", Build::MAN, 20_000), ("one with nothing", Build::MAN, 0),
    ] {
        let mut sim = Sim::new(scene(true), Sky::NIGHT);
        let mut bodies = Bodies::default();
        bodies.add(Body::new(1, build, build.mass, at(20, 12), fat_uj));
        let b = bodies.list[0].clone();
        let d = bodies.die(1, &mut sim).unwrap();
        check(&sim, &bodies, what);
        assert_eq!((d.die_fat_q, bodies.died.fat_q), (0, 0), "{what}");
        // Its warmth is all there too, to the rounding under a µg of fat and
        // of the flesh that holds it.
        let more = joules(d.die_unplaced_q) - bare(build);
        eprintln!("{what}: {more:.3} J more unplaced than with no fat; flesh at {:.3} °C", cell(&sim, d.flesh[0]).temperature(&sim.world.subs).celsius_f64());
        assert!(more.abs() < 0.06, "{what}: {more} J unplaced for its fat");
        assert!(d.flesh.iter().all(|&c| cell(&sim, c).substance == flesh_id(&sim)), "{what}: all flesh");
        let had = die::tissue_chemical_uj(b.lean) as i128 + fat_uj as i128;
        assert!((0..100_000).contains(&(had - d.chemical_uj)), "{what}: {} µJ of {had}", d.chemical_uj);
        let sum: i64 = d.flesh.iter().map(|&c| wet(&cell(&sim, c))).sum();
        assert_eq!(sum, b.mass(), "{what}: to the µg");
        flesh_ok(&sim, &d, what);
        tick_on(&mut sim, &mut bodies, 40, what);
    }
}

/// In a sealed stone room, 3.8 × 2.2 × 1.5 m inside: a death takes nothing from the air
/// of any other cell, and no air comes or goes after. (Alive, a body takes up
/// room too, with `Bodies::airs` on (`air`), but its air is in the cells beside it, and comes back as
/// it dies, as if it had walked out; what makes way for its flesh then is out
/// of the room's air, not squeezed into the rest.)
#[test]
fn a_death_in_a_sealed_room_leaves_its_air_alone() {
    let mut w = scene(true);
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    let (nx, ny, nz) = (w.nx / S, w.ny / S, w.nz / S);
    let shut = |x: usize, y: usize, z: usize| x == 0 || y == 0 || x == nx - 1 || y == ny - 1 || z == nz - 1;
    for z in 4..nz { for y in 0..ny { for x in 0..nx { if shut(x, y, z) { common::set(&mut w, x, y, z, stone) } } } }
    bond_all(&mut w, natural_bonds);
    let run = |dies: bool, airs: bool| {
        let mut sim = Sim::new(w.clone(), Sky::NIGHT);
        let mut bodies = Bodies { airs, ..Default::default() };
        bodies.add(Body::new(1, Build::MAN, Build::MAN.mass, at(20, 12), Build::MAN.store_uj()));
        for _ in 0..20 { sim.step(); bodies.step(&mut sim); }
        // The air inside the walls (the flesh's pores too), without its
        // water: vapour, and the mist warm flesh makes.
        let dry = |c: &Cell| (0..GASES).filter(|&k| k != Gas::Vapour as usize && k != Gas::Droplets as usize).map(|k| c.gas[k].0).sum::<i64>();
        let all = |sim: &Sim| {
            let mut t = 0i128;
            for z in 4 * S..(nz - 1) * S { for y in S..(ny - 1) * S { for x in S..(nx - 1) * S { t += dry(sim.world.get(x, y, z)) as i128 } } }
            t
        };
        // The room with nobody in it: the air is back where they stood.
        let before = {
            let mut left = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
            assert_eq!(left.hash(), sim.hash());
            Bodies::default().step(&mut left);
            assert_eq!(left.hash() != sim.hash(), airs, "somebody stood there");
            assert_eq!(all(&left), all(&sim));
            left.world
        };
        let mut lies = Vec::new();
        if dies {
            let pos = bodies.list[0].pos;
            let away = sim.books.climate_gas;
            let d = bodies.die(1, &mut sim).unwrap();
            check(&sim, &bodies, "sealed");
            assert_eq!(d.die_unplaced_mass, 0);
            // No other cell changed but the few its last breath went into.
            let mut breath = 0;
            for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
                let c = [x as i64, y as i64, z as i64];
                if before.get(x, y, z) == sim.world.get(x, y, z) || d.flesh.contains(&c) { continue }
                assert!((0..2).all(|k| (c[k] * CELL + CELL / 2 - pos[k]).abs() < 600_000), "{c:?} changed");
                breath += 1;
            } } }
            assert!(breath < 40, "{breath} cells changed beside its flesh");
            let gone: i128 = (0..GASES).map(|k| sim.books.climate_gas[k] - away[k]).sum();
            assert!(gone > 0, "{gone} µg made way");
            lies = d.flesh;
        }
        let start = all(&sim);
        let (gas, edge) = (sim.totals().gas_mass, sim.books.edge_gas);
        let mut most = 0.0f64;
        for t in 0..200 {
            sim.step();
            bodies.step(&mut sim);
            if t % 20 == 19 { check(&sim, &bodies, "sealed, after") }
        }
        // Nothing made or lost any of it: all that changes is what seeps
        // through the stone's pores at the world's edge, gas by gas. (The
        // living man breathes.)
        for k in [Gas::Oxygen, Gas::Nitrogen, Gas::CarbonDioxide].map(|k| k as usize) {
            if dies { assert_eq!(sim.totals().gas_mass[k] - gas[k], sim.books.edge_gas[k] - edge[k], "gas {k}") }
        }
        // How dense its open air is, furthest from the usual (‰), in the room it has:
        // a cell the living man fills has less.
        let usual = FRESH_AIR.iter().map(|g| g.0).sum::<i64>() as f64;
        for z in 4..nz - 1 { for y in 1..ny - 1 { for x in 1..nx - 1 {
            let c = sim.world.get(x * S, y * S, z * S);
            if c.substance == NONE { most = most.max((c.gas.iter().map(|g| g.0).sum::<i64>() as f64 / (usual * c.gas_volume_ml(&sim.world.subs) as f64 / CELL_VOLUME_ML as f64) - 1.0).abs() * 1000.0) }
        } } }
        (start, all(&sim), most, lies.len(), sim.books.edge_gas, sim.books.climate_gas)
    };
    for airs in [false, true] {
        let (alive, dead) = (run(false, airs), run(true, airs));
        eprintln!("alive: {alive:?}\ndead: {dead:?}");
        let seeps = |r: &(i128, i128, f64, usize, [i128; GASES], [i128; GASES])| (r.1 - r.0) as f64 / r.0 as f64 * 1e6;
        eprintln!("into the walls' pores: {:.2} ppm beside the living, {:.2} beside the dead", seeps(&alive), seeps(&dead));
        assert!(seeps(&dead).abs() < 20.0 && seeps(&alive).abs() < 20.0, "the room keeps its air");
        // (Warmest, so thinnest, against the body: nearer at 5 cm.)
        assert!(dead.2 < 100.0 && alive.2 < 100.0, "as dense as warm air is: {} and {} ‰", dead.2, alive.2);
    }
}

/// A hare's 100 g of fat, too little to bear anything, lies on its trunk, not
/// off by itself; and one with more fat than its flesh has water to make way
/// for (no real one) still dies with every µg and joule in the world.
#[test]
fn a_little_lump_of_fat_lies_on_the_trunk() {
    for (what, build, mass, fat) in [("a hare", Build::HARE, Build::HARE.mass, 100_000_000i64), ("a fox", Build::FOX, Build::FOX.mass, 130_000_000), ("a roe", Build::DEER, Build::DEER.mass, 150_000_000),
        ("a tit, two thirds fat", Build::GREAT_TIT, Build::GREAT_TIT.mass, Build::GREAT_TIT.mass * 2 / 3)] {
        let mut sim = Sim::new(scene(true), Sky::NIGHT);
        let mut bodies = Bodies::default();
        bodies.add(Body::new(1, build, mass, at(20, 12), fat * FAT_UJ_PER_UG));
        let d = bodies.die(1, &mut sim).unwrap();
        check(&sim, &bodies, what);
        assert_eq!((d.die_fat_q, d.die_unplaced_mass), (0, 0), "{what}");
        let lump: Vec<_> = d.flesh.iter().filter(|&&c| cell(&sim, c).substance == fat_id(&sim)).collect();
        assert!(!lump.is_empty(), "{what}");
        let near = |c: &[i64; 3]| d.flesh.iter().any(|o| o != c && cell(&sim, *o).substance == flesh_id(&sim) && (0..3).all(|k| (o[k] - c[k]).abs() <= 1));
        for c in &lump { assert!(near(c), "{what}: {c:?} lies by itself among {:?}", d.flesh) }
        if build.plan != Build::GREAT_TIT.plan && S == 1 { assert!(d.flesh.contains(&[lump[0][0], lump[0][1], lump[0][2] - 1]), "{what}: on the trunk") }
        let sum: i64 = d.flesh.iter().map(|&c| wet(&cell(&sim, c))).sum();
        assert_eq!(sum, d.mass, "{what}: to the µg");
        tick_on(&mut sim, &mut bodies, 40, what);
    }
}

/// One with no heat to give, lifted onto a bank or breathing out its last
/// vapour: its flesh is a hair cooler, and nothing is below nothing.
#[test]
fn the_cold_die_with_no_debt() {
    let mut sim = Sim::new(scene(true), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let id = bodies.place(20 * S as i64, 12 * S as i64, 4 * S as i64, Build::MAN, &sim.world);
    for _ in 0..19 { sim.step(); bodies.step(&mut sim); }
    let b = bodies.get_mut(id).unwrap();
    // (All its heat given at once.)
    b.given += b.heat;
    b.heat = 0;
    let d = bodies.die(id, &mut sim).unwrap();
    check(&sim, &bodies, "cold");
    assert_eq!((d.die_fat_q, d.die_unplaced_mass), (0, 0));
    assert!((0..Q_PER_UJ * 1_000_000).contains(&d.die_unplaced_q), "{} J", joules(d.die_unplaced_q));
}
