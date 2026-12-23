//! A body dies (`Bodies::die`): it leaves the list and lies as fv-rot's
//! flesh, full cells of `Cell::solid_of(flesh, 1000, 2_300, …)` and one part
//! cell, on the ground under its lying footprint. The body's books close,
//! the world's stay exact on the tick after and long after, held matter
//! drops as itself, a joint partner is let go, and rot then decays the
//! carcass with the books exact.

mod common;
use common::{DM, S};
use fv_body::body::*;
use fv_body::die::{self, Death, Refused, ALL, BODY_T};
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

fn flesh_id(sim: &Sim) -> u8 { sim.world.subs.iter().position(|s| s.name == die::FLESH_NAME).unwrap() as u8 }

/// (x, y) dm on the ground's top (soles at 0.4 m).
fn at(x: i64, y: i64) -> [i64; 3] { [x * DM + CELL / 2, y * DM + CELL / 2, 4 * DM] }

fn joules(q: i128) -> f64 { fv_body::units::joules(q) }

fn check(sim: &Sim, bodies: &Bodies, what: &str) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books: {what}");
    assert!(sim.first_impossible().is_none(), "impossible: {what}: {:?}", sim.first_impossible());
    for b in &bodies.list { assert_eq!(b.gap(), (0, 0), "body {} books: {what}", b.id) }
}

fn cell(sim: &Sim, c: [i64; 3]) -> Cell { *sim.world.get(c[0] as usize, c[1] as usize, c[2] as usize) }
fn wet(c: &Cell) -> i64 { c.solid_mass().0 + c.water.0 }

/// The flesh is fv-rot's form, of the right mass, resting on support, and
/// the world took exactly what the death says.
fn flesh_ok(sim: &Sim, d: &Death, what: &str) {
    assert_eq!(d.flesh_mass + d.kept_mass, d.mass, "{what}: tissue split");
    assert_eq!(d.handed_q + d.die_unplaced_q, d.given, "{what}: the body's ledger");
    assert_eq!((d.handed_q, d.handed_mass as i128), (d.world_uj * Q_PER_UJ, d.world_mass), "{what}: handed = the world's change");
    assert_eq!(d.handed_mass + d.die_unplaced_mass, d.mass + d.held_mass, "{what}: the body's mass ledger");
    let fid = flesh_id(sim);
    let full = Cell::solid_of(fid, 1000, die::FLESH_MOISTURE, BODY_T, &sim.world.subs);
    let fm = wet(&full);
    assert_eq!(d.flesh.len() as i64, d.flesh_mass / fm + (d.flesh_mass % fm > 0) as i64, "{what}: cells");
    let mut sum = 0;
    for (k, &c) in d.flesh.iter().enumerate() {
        let x = cell(sim, c);
        assert_eq!(x.substance, fid, "{what}: flesh at {c:?}");
        if k + 1 < d.flesh.len() || d.flesh_mass % fm == 0 {
            assert_eq!((x.solid, x.water), (full.solid, full.water), "{what}: a full cell of fv-rot's form at {c:?}");
        } else {
            // The part cell: the same form to the µg.
            let dry = x.solid_mass().0;
            assert_eq!(dry, ((wet(&x) as i128 * 1000) / 3300) as i64, "{what}: part cell's dry mass");
            assert!((x.solid[0].0 - dry * 785 / 1000).abs() <= 1 && (x.solid[1].0 - dry * 60 / 1000).abs() <= 1, "{what}: part cell 785/60/155: {:?}", x.solid);
        }
        sum += wet(&x);
        // Resting on support: the cell under it is solid (or flesh).
        let under = cell(sim, [c[0], c[1], c[2] - 1]);
        assert!(c[2] == 0 || under.substance != NONE, "{what}: flesh at {c:?} rests on something");
        // A dead body's tissue is at its 37 °C, nothing added (to a few
        // mK: the stores round).
        let t = x.temperature(&sim.world.subs);
        assert!((t.0 - BODY_T.0).abs() <= 10, "{what}: flesh at {:.3} °C", t.celsius_f64());
    }
    assert_eq!(sum, d.flesh_mass, "{what}: the flesh written is the flesh mass to the µg");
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
    let d = bodies.die(1, &mut sim, ALL).expect("dies");
    assert!(bodies.list.is_empty());
    check(&sim, &bodies, "at death");
    // Everything the body held was given out, and the world took exactly
    // what the death reports; the difference is the explicit booking.
    assert_eq!(d.given, b.energy(), "a standing body gives all it holds");
    assert_eq!(d.mass, 70 * KG);
    assert_eq!(d.coat, [160, 70, 55], "body 1's clothes, as its figure is drawn");
    assert_eq!((d.flesh_mass, d.kept_mass), (70 * KG, 0));
    assert_eq!(sim.totals().energy() - before.energy(), d.world_uj);
    assert_eq!(sim.totals().mass() - before.mass(), d.world_mass);
    // The body's ledger: handed to the world (the world's change) plus
    // the named line make all it held.
    assert_eq!((d.handed_q, d.handed_mass as i128), (d.world_uj * Q_PER_UJ, d.world_mass));
    assert_eq!(d.handed_q + d.die_unplaced_q, b.energy());
    assert_eq!(d.handed_mass + d.die_unplaced_mass, b.mass());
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
    eprintln!("a person's carcass: {} cells, {lx} × {ly} cells, die_unplaced {:.1} MJ, {:.1} g (displaced air)", d.flesh.len(), joules(d.die_unplaced_q) / 1e6, d.die_unplaced_mass as f64 / 1e6);
    assert!(lx > ly, "lies along its heading: {lx} × {ly}");
    tick_on(&mut sim, &mut bodies, 200, "person");
    for &c in &d.flesh { assert_eq!(cell(&sim, c).substance, flesh_id(&sim), "still lies there") }
}

#[test]
fn a_deer_and_a_bird_die_the_same_way() {
    let mut sim = Sim::new(scene(true), Sky::NIGHT);
    let mut bodies = Bodies::default();
    let deer = bodies.place(10 * S as i64, 6 * S as i64, 4 * S as i64, Build::DEER, &sim.world);
    let bird = bodies.place(30 * S as i64, 18 * S as i64, 4 * S as i64, Build::GREAT_TIT, &sim.world);
    for _ in 0..30 { sim.step(); bodies.step(&mut sim); }
    check(&sim, &bodies, "before");
    let e = bodies.list[0].energy();
    let d = bodies.die(deer, &mut sim, ALL).expect("the deer dies");
    assert_eq!((d.given, d.mass), (e, Build::DEER.mass));
    assert_eq!(d.coat, pose::ROE_FUR, "a roe's coat");
    flesh_ok(&sim, &d, "deer");
    check(&sim, &bodies, "deer dead");
    let d2 = bodies.die(bird, &mut sim, ALL).expect("the bird dies");
    assert_eq!(d2.mass, Build::GREAT_TIT.mass);
    assert_eq!(d2.coat, pose::TIT_FEATHER);
    assert_eq!(d2.flesh.len(), 1, "18 g: one part cell");
    flesh_ok(&sim, &d2, "bird");
    assert!(bodies.list.is_empty());
    check(&sim, &bodies, "both dead");
    tick_on(&mut sim, &mut bodies, 100, "deer and bird");
}

#[test]
fn part_of_a_body_and_refusals() {
    let mut sim = Sim::new(scene(true), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, at(20, 12), STORE));
    sim.step(); bodies.step(&mut sim);
    assert_eq!(bodies.die(9, &mut sim, ALL), Err(Refused::NoBody));
    let d = bodies.die(1, &mut sim, 100).expect("dies");
    assert_eq!(d.flesh_mass, (70 * KG as i128 * 100 / 255) as i64);
    assert_eq!(d.kept_mass, 70 * KG - d.flesh_mass);
    flesh_ok(&sim, &d, "part");
    check(&sim, &bodies, "part");

    // No flesh in the table: refused, nothing changes.
    let mut sim = Sim::new(scene(false), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, at(20, 12), STORE));
    sim.step(); bodies.step(&mut sim);
    let (h, b) = (sim.hash(), bodies.list.clone());
    assert_eq!(bodies.die(1, &mut sim, ALL), Err(Refused::NoFlesh));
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
    let d = bodies.die(1, &mut sim, ALL).expect("dies");
    check(&sim, &bodies, "dead");
    assert_eq!(d.given, e);
    assert_eq!(d.dropped.len(), 1);
    assert_eq!(d.held_mass, h.mass());
    assert_eq!(d.mass + d.held_mass, m, "tissue and what it held: all of it");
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
    let d = bodies.die(who, &mut sim, ALL).expect("dies");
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
    let d = bodies.die(2, &mut sim, ALL).expect("dies");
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
    let d = bodies.die(1, &mut sim, ALL).expect("dies");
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
    let d = bodies.die(1, &mut sim, ALL).expect("dies");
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
    bodies.die(2, &mut sim, ALL).expect("dies");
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
    let given = bodies.list[0].energy();
    let d = bodies.die(1, &mut sim, die::ALL).unwrap();
    check(&sim, &bodies, "a villager's death");
    flesh_ok(&sim, &d, "a villager");
    assert_eq!((d.mass, d.flesh_mass, d.given), (51 * KG, 51 * KG, given));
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
    assert_eq!(bodies.die(1, &mut sim, ALL), Err(Refused::NoRoom));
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
    let d1 = bodies.die(b, &mut sim, ALL).unwrap();
    let mut bodies = save::decode(&save::encode(&bodies)).unwrap();
    let c = bodies.place(30 * n, 5 * n, z, Build::FOX, &sim.world);
    assert!(c > b && b > a, "{a} {b} {c}");
    let d2 = bodies.die(c, &mut sim, ALL).unwrap();
    assert_eq!(bodies.died, Died { deaths: 2, unplaced_q: d1.die_unplaced_q + d2.die_unplaced_q, unplaced_mass: (d1.die_unplaced_mass + d2.die_unplaced_mass) as i128 });
    let d3 = bodies.die(a, &mut sim, ALL).unwrap();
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
        let c = [j[0].floor() as i64, j[1].floor() as i64, j[2].floor() as i64];
        let near = space.iter().any(|s| (0..3).all(|k| (s[k] - c[k]).abs() <= S as i64));
        assert!(near, "joint {j:?} outside the deer's space");
    }
    let d = bodies.die(1, &mut sim, ALL).unwrap();
    for c in d.flesh.iter().chain(&d.dropped) { assert!(!space.contains(c), "flesh at {c:?} in the deer") }
    flesh_ok(&sim, &d, "beside a deer");
    tick_on(&mut sim, &mut bodies, 40, "beside a deer");
}
