//! Climbing: a person climbs a rough stone wall and tops out; a sheer iron
//! wall can't be climbed; a wet wall fails where the dry one holds; the
//! cost per metre is in R9's range. The world's and the body's books stay
//! exact every tick.

use fv_body::body::*;
use fv_body::climb;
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
/// The wall's face toward the climber is at x = WALL cells; the ground's
/// top at z = 4 cells; the wall's top at z = TOP cells (3 m up).
const WALL: usize = 6;
const TOP: usize = 34;

/// Ground 4 cells deep, a wall of `sub` from x = WALL, 3 m high, with
/// one-cell ledges sticking out every `ledge` rows (0: none). `moisture` ‰.
fn scene(sub: u8, moisture: i64, ledge: usize, seed: u64) -> World {
    let (nx, ny, nz) = (9, 6, 53);
    let mut w = World::new(nx, ny, nz, seed, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    let wall = Cell::solid_of(sub, 1000, moisture, celsius(15), &subs);
    for z in 0..4 { for y in 0..ny { for x in 0..nx { w.set(x, y, z, stone) } } }
    for z in 4..TOP { for y in 0..ny { for x in WALL..nx { w.set(x, y, z, wall) } } }
    if ledge > 0 {
        for z in (4 + ledge..TOP - 4).step_by(ledge) { for y in 0..ny { w.set(WALL - 1, y, z, wall) } }
    }
    bond_all(&mut w, natural_bonds);
    w
}

/// Every wall cell's pores full of water (a soaked wall).
fn soak(mut w: World) -> World {
    let subs = w.subs.clone();
    for z in 4..TOP { for y in 0..w.ny { for x in WALL - 1..w.nx {
        let c = w.get_mut(x, y, z);
        if c.substance != NONE { c.water = c.water_capacity(&subs) }
    } } }
    w
}

fn check(sim: &Sim, bodies: &Bodies, tick: u64) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books at tick {tick}");
    assert!(sim.first_impossible().is_none(), "impossible at tick {tick}");
    for b in &bodies.list { assert_eq!(b.gap(), (0, 0), "body {} books at tick {tick}", b.id) }
    // A climber's loads on its holds add up to its weight.
    for b in &bodies.list {
        if let Mode::Climb(c) = &b.mode {
            let sum: i64 = climb::loads(c).iter().map(|l| l.1).sum();
            if c.limbs.iter().any(|l| l.is_some()) { assert_eq!(sum, b.weight_un(), "loads at tick {tick}") }
        }
    }
}

struct Run { outcomes: Vec<(u64, Outcome)>, ticks: u64, store_used: i128, rise: i64, mass: i64, final_z: i64 }

/// A person 25 cm from the wall climbs toward its top.
fn climb(w: World, max_ticks: u64) -> Run {
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    let start = [WALL as i64 * CELL - 250_000, 3 * CELL, 4 * CELL];
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, start, 50_000_000_000));
    sim.step();
    bodies.step(&mut sim); // plants the feet
    let store0 = bodies.list[0].store;
    let z0 = bodies.list[0].pos[2];
    let goal = [(WALL as i64 + 2) * CELL + 50_000, 3 * CELL, TOP as i64 * CELL];
    let mut outcomes = Vec::new();
    if let Some(o) = bodies.act(1, Act::ClimbTo { goal }, &mut sim) { outcomes.push((0, o)) }
    let mut ticks = 0;
    for tick in 1..max_ticks {
        sim.step();
        for (_, o) in bodies.step(&mut sim) { outcomes.push((tick, o)) }
        check(&sim, &bodies, tick);
        ticks = tick;
        let b = &bodies.list[0];
        // Done: on top, refused, or down and up again after a fall; or it
        // says it can't go on (it would hang there until its grip fails).
        if matches!(b.mode, Mode::Stand) && outcomes.iter().any(|(_, o)| matches!(o, Outcome::Climbed | Outcome::Refused | Outcome::Up)) { break }
        if outcomes.iter().any(|(_, o)| *o == Outcome::Blocked) { break }
    }
    let b = &bodies.list[0];
    // Net of basal metabolism (80 W, paid every tick by the store).
    let used = store0 - b.store - BASAL_Q * ticks as i128;
    Run { outcomes, ticks, store_used: used, rise: b.pos[2] - z0, mass: b.mass(), final_z: b.pos[2] }
}

#[test]
fn a_person_climbs_a_rough_stone_wall_with_ledges_and_tops_out() {
    let r = climb(scene(STONE, 2, 6, 7), 3000);
    eprintln!("{:?} in {} ticks", r.outcomes, r.ticks);
    assert!(r.outcomes.iter().any(|(_, o)| *o == Outcome::Climbed), "{:?}", r.outcomes);
    assert_eq!(r.final_z, TOP as i64 * CELL, "standing on top");
    assert!(!r.outcomes.iter().any(|(_, o)| matches!(o, Outcome::Slipped { caught: false })), "{:?}", r.outcomes);
}

/// Smooth iron has no hold a hand can use (every face is drawn smooth:
/// hand quality 0), so the climber finds no first move and is refused on
/// the ground, never leaving it.
#[test]
fn a_sheer_iron_wall_is_refused() {
    let r = climb(scene(IRON, 0, 0, 7), 600);
    eprintln!("{:?} in {} ticks", r.outcomes, r.ticks);
    assert_eq!(r.outcomes.iter().map(|o| o.1.clone()).collect::<Vec<_>>(), vec![Outcome::Refused], "{:?}", r.outcomes);
    assert_eq!(r.final_z, 4 * CELL);
}

/// A person on a stone wall partway up: drive it tick by tick with `f`
/// (tick, sim, bodies, outcomes so far).
fn on_wall(w: World, ticks: u64, mut f: impl FnMut(u64, &mut Sim, &mut Bodies, &[(u64, Outcome)])) -> (Vec<(u64, Outcome)>, Bodies) {
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, [WALL as i64 * CELL - 250_000, 3 * CELL, 4 * CELL], 50_000_000_000));
    sim.step();
    bodies.step(&mut sim);
    let goal = [(WALL as i64 + 2) * CELL + 50_000, 3 * CELL, TOP as i64 * CELL];
    assert_eq!(bodies.act(1, Act::ClimbTo { goal }, &mut sim), None);
    let mut outcomes = Vec::new();
    for tick in 1..ticks {
        f(tick, &mut sim, &mut bodies, &outcomes);
        sim.step();
        for (_, o) in bodies.step(&mut sim) { outcomes.push((tick, o)) }
        check(&sim, &bodies, tick);
    }
    (outcomes, bodies)
}

/// Dig out one cell (booked, as a player's edit).
fn dig(sim: &mut Sim, c: [i64; 3]) {
    use fv_core::sim::{Command, Fill, Scheduled};
    let command = Command::Put { x: c[0] as u16, y: c[1] as u16, z: c[2] as u16, fill: Fill::Air, t: celsius(15) };
    sim.schedule(Scheduled { tick: sim.world.tick, peer: 0, seq: 0, command });
}

/// A hand's hold is dug out from under it: that contact fails at once (the
/// climber is caught by the other three, or falls).
#[test]
fn a_climber_whose_hold_is_taken_slips() {
    let mut dug = None;
    let (out, _) = on_wall(scene(STONE, 2, 6, 7), 600, |tick, sim, bodies, _| {
        let b = &bodies.list[0];
        let Mode::Climb(c) = &b.mode else { return };
        if dug.is_none() && b.pos[2] > 4 * CELL + 800_000 && matches!(c.phase, climb::Phase::Idle { .. }) {
            if let Some(h) = c.limbs[0] { dig(sim, h.cell); dug = Some((tick, h.cell)) }
        }
    });
    let (t, cell) = dug.expect("got 0.8 m up");
    eprintln!("dug {cell:?} at {t}: {out:?}");
    let next = out.iter().find(|o| o.0 >= t).expect("an outcome after");
    assert_eq!(next.0, t, "at once");
    assert!(matches!(next.1, Outcome::Slipped { .. }), "{next:?}");
}

/// Low on the wall, `Stand` steps off onto the ground (`Stopped`); high
/// up, it's refused, and `LetGo` drops the climber (`Fell`).
#[test]
fn a_climber_can_step_off_low_or_let_go_high() {
    let mut asked = (None, None, None);
    let (out, bodies) = on_wall(scene(STONE, 2, 6, 7), 40, |_, sim, bodies, _| {
        let b = &bodies.list[0];
        if asked.0.is_none() && matches!(&b.mode, Mode::Climb(c) if c.limbs[0].is_some() && b.pos[2] < 4 * CELL + 300_000) {
            asked.0 = Some(bodies.act(1, Act::Stand, sim));
        }
    });
    eprintln!("{asked:?} {out:?}");
    assert_eq!(asked.0, Some(Some(Outcome::Stopped)));
    assert!(out.iter().any(|o| o.1 == Outcome::Interrupted));
    assert_eq!((bodies.list[0].mode.clone(), bodies.list[0].pos[2]), (Mode::Stand, 4 * CELL));
    let (out, bodies) = on_wall(scene(STONE, 2, 6, 7), 900, |_, sim, bodies, _| {
        let b = &bodies.list[0];
        if asked.1.is_none() && matches!(&b.mode, Mode::Climb(c) if matches!(c.phase, climb::Phase::Idle { .. })) && b.pos[2] > 4 * CELL + 1_000_000 {
            asked.1 = Some(bodies.act(1, Act::Stand, sim));
            asked.2 = Some(bodies.act(1, Act::LetGo, sim));
        }
    });
    eprintln!("{asked:?} {out:?}");
    assert_eq!((asked.1, asked.2), (Some(Some(Outcome::Refused)), Some(None)));
    assert!(out.iter().any(|o| matches!(o.1, Outcome::Fell { .. })), "{out:?}");
    assert_eq!(bodies.list[0].pos[2], 4 * CELL);
}

/// Stone with ledges for 1.5 m, then sheer iron: the climber gets up the
/// stone and is stuck. It says `Blocked` each time it re-plans and fails,
/// no more often than every 20 ticks.
#[test]
fn a_stuck_climber_says_blocked_again_and_again() {
    let mut w = scene(STONE, 2, 6, 7);
    let subs = w.subs.clone();
    let iron = Cell::solid_of(IRON, 1000, 0, celsius(15), &subs);
    for z in 18..TOP { for y in 0..w.ny { for x in WALL - 1..w.nx { if x >= WALL || w.get(x, y, z).substance != NONE { w.set(x, y, z, iron) } } } }
    bond_all(&mut w, natural_bonds);
    let (out, _) = on_wall(w, 1500, |_, _, _, _| {});
    let blocked: Vec<u64> = out.iter().filter(|o| o.1 == Outcome::Blocked).map(|o| o.0).collect();
    eprintln!("{out:?}");
    assert!(blocked.len() >= 2, "{out:?}");
    assert!(blocked.windows(2).all(|p| p[1] - p[0] >= climb::BLOCKED_EVERY as u64), "{blocked:?}");
}

/// Stone walls with ledges, dry and then soaked (every pore full): the
/// wet ledges and polished faces lose their friction (R9 Q1: granite
/// −0.2 for a hand, smooth rock 0.55 → 0.25 hand, 0.15 foot), so the
/// hands need more load to pull in and the feet slide. Dry, every wall
/// goes; soaked, most don't.
#[test]
fn a_wet_wall_fails_where_the_dry_one_holds() {
    let (mut dry_up, mut wet_up) = (0, 0);
    for seed in 1..=4u64 {
        let dry = climb(scene(STONE, 2, 6, seed), 800);
        let wet = climb(soak(scene(STONE, 2, 6, seed)), 800);
        eprintln!("seed {seed}\n  dry: {:?}\n  wet: {:?}", dry.outcomes, wet.outcomes);
        dry_up += dry.outcomes.iter().any(|(_, o)| *o == Outcome::Climbed) as u32;
        wet_up += wet.outcomes.iter().any(|(_, o)| *o == Outcome::Climbed) as u32;
    }
    assert_eq!(dry_up, 4, "every dry wall goes");
    assert!(wet_up <= 1, "{wet_up} of 4 soaked walls went");
}

/// R9 Q4: net cost ΔPE ÷ 0.245 plus 5.98 W/kg on the wall; at the measured
/// 0.11–0.19 m/s that is 40–95 J per kg per vertical metre.
#[test]
fn climbing_costs_per_metre_within_r9s_range() {
    let r = climb(scene(STONE, 2, 6, 7), 3000);
    let j_per_kg_m = fv_body::units::joules(r.store_used) / (r.mass as f64 / KG as f64) / (r.rise as f64 / 1e6);
    let speed = r.rise as f64 / 1e6 / (r.ticks as f64 * 0.05);
    eprintln!("{j_per_kg_m:.1} J/kg/m over {:.2} m at {speed:.3} m/s", r.rise as f64 / 1e6);
    assert_eq!(r.rise, 3_000_000);
    assert!((40.0..=95.0).contains(&j_per_kg_m), "{j_per_kg_m} J/kg/m");
}
