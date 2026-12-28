//! Climbing: a person climbs a rough stone wall and tops out; a sheer iron
//! wall can't be climbed; a wet wall fails where the dry one holds; the
//! cost per metre is in R9's range. The world's and the body's books stay
//! exact every tick.

mod common;
use common::{cells, DM};
use fv_body::body::*;
use fv_body::climb;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

const KG: i64 = 1_000_000_000;
/// The scene is laid out in decimetres (`common`): the wall's face toward
/// the climber is at x = WALL dm; the ground's top at z = 4 dm (40 cm);
/// the wall's top at z = TOP dm (3 m up).
const WALL: usize = 6;
const TOP: usize = 34;
/// The ground's top, µm.
const FLOOR: i64 = 4 * DM;

/// Ground 40 cm deep, a wall of `sub` from x = WALL, 3 m high, with
/// 10 cm ledges sticking out every `ledge` dm (0: none). `moisture` ‰.
fn scene(sub: u8, moisture: i64, ledge: usize, seed: u64) -> World {
    let (nx, ny, nz) = (9, 6, 53);
    let mut w = common::world(nx, ny, nz, seed, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    let wall = Cell::solid_of(sub, 1000, moisture, celsius(15), &subs);
    for z in 0..4 { for y in 0..ny { for x in 0..nx { common::set(&mut w, x, y, z, stone) } } }
    for z in 4..TOP { for y in 0..ny { for x in WALL..nx { common::set(&mut w, x, y, z, wall) } } }
    if ledge > 0 {
        for z in (4 + ledge..TOP - 4).step_by(ledge) { for y in 0..ny { common::set(&mut w, WALL - 1, y, z, wall) } }
    }
    bond_all(&mut w, natural_bonds);
    w
}

/// A decimetre count as a cell index (a `usize` for loops over cells).
fn c(dm: usize) -> usize { cells(dm as i64) as usize }

/// Every wall cell's pores full of water (a soaked wall).
fn soak(mut w: World) -> World {
    let subs = w.subs.clone();
    for z in c(4)..c(TOP) { for y in 0..w.ny { for x in c(WALL - 1)..w.nx {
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

struct Run { outcomes: Vec<(u64, Outcome)>, moves: u32, ticks: u64, store_used: i128, rise: i64, mass: i64, final_z: i64 }

/// A person 25 cm from the wall climbs toward its top.
fn climb(w: World, max_ticks: u64) -> Run {
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    let start = [WALL as i64 * DM - 250_000, 3 * DM, FLOOR];
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, start, 50_000_000_000));
    sim.step();
    bodies.step(&mut sim); // plants the feet
    let store0 = bodies.list[0].store;
    let z0 = bodies.list[0].pos[2];
    let goal = [(WALL as i64 + 2) * DM + 50_000, 3 * DM, TOP as i64 * DM];
    let mut outcomes = Vec::new();
    if let Some(o) = bodies.act(1, Act::ClimbTo { goal }, &mut sim) { outcomes.push((0, o)) }
    let mut ticks = 0;
    let mut moves = 0;
    for tick in 1..max_ticks {
        sim.step();
        for (_, o) in bodies.step(&mut sim) { outcomes.push((tick, o)) }
        check(&sim, &bodies, tick);
        ticks = tick;
        // A move begun: its first tick done.
        if matches!(&bodies.list[0].mode, Mode::Climb(c) if matches!(c.phase, climb::Phase::Move { t: 1, .. })) { moves += 1 }
        let b = &bodies.list[0];
        // Done: on top, refused, or down and up again after a fall; or it
        // says it can't go on (it would hang there until its grip fails).
        if matches!(b.mode, Mode::Stand) && outcomes.iter().any(|(_, o)| matches!(o, Outcome::Climbed | Outcome::Refused | Outcome::Up)) { break }
        if outcomes.iter().any(|(_, o)| *o == Outcome::Blocked) { break }
    }
    let b = &bodies.list[0];
    // Net of resting metabolism (BMR + N', 134.6 W, paid every tick by the
    // store; a climb this short leaves the day's mean activity far under
    // A0, so N is never cut and the rate is the same every tick).
    assert_eq!(fv_body::tee::n_factor_permille(b), 1000);
    let used = store0 - b.store - fv_body::tee::resting_q(b) * ticks as i128;
    Run { outcomes, moves, ticks, store_used: used, rise: b.pos[2] - z0, mass: b.mass(), final_z: b.pos[2] }
}

#[test]
fn a_person_climbs_a_rough_stone_wall_with_ledges_and_tops_out() {
    let r = climb(scene(STONE, 2, 6, 7), 3000);
    eprintln!("{:?} in {} ticks", r.outcomes, r.ticks);
    assert!(r.outcomes.iter().any(|(_, o)| *o == Outcome::Climbed), "{:?}", r.outcomes);
    assert_eq!(r.final_z, TOP as i64 * DM, "standing on top");
    assert!(!r.outcomes.iter().any(|(_, o)| matches!(o, Outcome::Slipped { caught: false })), "{:?}", r.outcomes);
}

/// Smooth iron has no hold a hand can use (every face is drawn smooth:
/// hand quality 0), so the climber finds no first move and is refused on
/// the ground, never leaving it.
#[test]
fn a_sheer_iron_wall_is_refused() {
    let r = climb(scene(IRON, 0, 0, 7), 2000);
    eprintln!("{:?} in {} ticks", r.outcomes, r.ticks);
    assert_eq!(r.outcomes.iter().map(|o| o.1.clone()).collect::<Vec<_>>(), vec![Outcome::Refused], "{:?}", r.outcomes);
    assert_eq!(r.final_z, FLOOR);
}

/// A person on a stone wall partway up: drive it tick by tick with `f`
/// (tick, sim, bodies, outcomes so far).
fn on_wall(w: World, ticks: u64, mut f: impl FnMut(u64, &mut Sim, &mut Bodies, &[(u64, Outcome)])) -> (Vec<(u64, Outcome)>, Bodies) {
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, [WALL as i64 * DM - 250_000, 3 * DM, FLOOR], 50_000_000_000));
    sim.step();
    bodies.step(&mut sim);
    let goal = [(WALL as i64 + 2) * DM + 50_000, 3 * DM, TOP as i64 * DM];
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
        if dug.is_none() && b.pos[2] > FLOOR + 800_000 && matches!(c.phase, climb::Phase::Idle { .. }) {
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
        if asked.0.is_none() && matches!(&b.mode, Mode::Climb(c) if c.limbs[0].is_some() && b.pos[2] < FLOOR + 300_000) {
            asked.0 = Some(bodies.act(1, Act::Stand, sim));
        }
    });
    eprintln!("{asked:?} {out:?}");
    assert_eq!(asked.0, Some(Some(Outcome::Stopped)));
    assert!(out.iter().any(|o| o.1 == Outcome::Interrupted));
    assert_eq!((bodies.list[0].mode.clone(), bodies.list[0].pos[2]), (Mode::Stand, FLOOR));
    let (out, bodies) = on_wall(scene(STONE, 2, 6, 7), 900, |_, sim, bodies, _| {
        let b = &bodies.list[0];
        if asked.1.is_none() && matches!(&b.mode, Mode::Climb(c) if matches!(c.phase, climb::Phase::Idle { .. })) && b.pos[2] > FLOOR + 1_000_000 {
            asked.1 = Some(bodies.act(1, Act::Stand, sim));
            asked.2 = Some(bodies.act(1, Act::LetGo, sim));
        }
    });
    eprintln!("{asked:?} {out:?}");
    assert_eq!((asked.1, asked.2), (Some(Some(Outcome::Refused)), Some(None)));
    assert!(out.iter().any(|o| matches!(o.1, Outcome::Fell { .. })), "{out:?}");
    assert_eq!(bodies.list[0].pos[2], FLOOR);
}

/// Stone with ledges for 1.8 m, then a sheer iron wall bonded onto it (no
/// ledges: the stone's ledges above 1.8 m are cut off): a dead end at any
/// cell size. (The iron is bonded to the stone so that it stays put:
/// unbonded, the engine dropped the whole iron block as a falling piece at
/// 10 cm cells on its first structure tick, and kept it at 5 cm.)
fn iron_capped() -> World {
    let mut w = scene(STONE, 2, 6, 7);
    let subs = w.subs.clone();
    let iron = Cell::solid_of(IRON, 1000, 0, celsius(15), &subs);
    let air = Cell::air(celsius(15), &subs);
    for z in c(22)..c(TOP) { for y in 0..w.ny { for x in c(WALL - 1)..w.nx { if x >= c(WALL) { w.set(x, y, z, iron) } else { w.set(x, y, z, air) } } } }
    bond_all(&mut w, |a, b| natural_bonds(a, b) || (a, b) == (IRON, STONE) || (a, b) == (STONE, IRON));
    w
}

/// Under the iron the climber gets up the stone and is stuck. It says
/// `Blocked` each time it re-plans and fails, no more often than every 20
/// ticks.
#[test]
fn a_stuck_climber_says_blocked_again_and_again() {
    let (out, _) = on_wall(iron_capped(), 1500, |_, _, _, _| {});
    let blocked: Vec<u64> = out.iter().filter(|o| o.1 == Outcome::Blocked).map(|o| o.0).collect();
    eprintln!("{out:?}");
    assert!(blocked.len() >= 2, "{out:?}");
    assert!(blocked.windows(2).all(|p| p[1] - p[0] >= climb::BLOCKED_EVERY as u64), "{blocked:?}");
}

/// Stone walls with ledges, dry and then soaked (every pore full), eight
/// seeds: the wet ledges and polished faces lose their friction (R9 Q1:
/// granite −0.2 for a hand, smooth rock 0.55 → 0.25 hand, 0.15 foot), so
/// the hands need more load to pull in and the feet slide, and each move
/// is placed and tested with more care (`climb::durations_of`). Dry, every
/// wall goes; soaked, not every one does, and each that does takes at
/// least a quarter longer than it did dry.
///
/// The climber plans with the friction it believes (`climb::mu_planned`:
/// for a hold not yet felt, a share of the water film drawn per person and
/// per judgement around half — people misjudge slippery footing as
/// grippier than it is; a hold felt through a move, the true one), the
/// world checks the real one, so on a soaked wall a stance resting on a
/// hold just placed can slip when tried. Dry, belief and world agree.
/// Slips (caught or not) per move begun, over the eight seeds: dry 0 in
/// 109, soaked 6 in 90 (0.067 a move, on 6 of 8 walls). The soaked rate
/// must beat the dry one by at least 0.04 a move (one slip in 25 moves:
/// over ~90 soaked moves that is about four slips more than dry), with at
/// least four soaked slips, so one or two unlucky slips can't pass it.
#[test]
fn a_wet_wall_fails_where_the_dry_one_holds() {
    let (mut dry_up, mut wet_up, mut dry_falls) = (0, 0, 0);
    // Moves and slips (caught or not), dry and soaked, over the seeds.
    let slips = |r: &Run| r.outcomes.iter().filter(|(_, o)| matches!(o, Outcome::Slipped { .. })).count() as u32;
    let (mut dm, mut ds, mut wm, mut ws) = (0u32, 0u32, 0u32, 0u32);
    for seed in 1..=8u64 {
        let dry = climb(scene(STONE, 2, 6, seed), 1500);
        let wet = climb(soak(scene(STONE, 2, 6, seed)), 1500);
        eprintln!("seed {seed}\n  dry: {:?}\n  wet: {:?}", dry.outcomes, wet.outcomes);
        let rate = |r: &Run| slips(r) as f64 / r.moves.max(1) as f64;
        eprintln!("  dry: {} moves, {} slips, {:.3} a move; soaked: {} moves, {} slips, {:.3} a move", dry.moves, slips(&dry), rate(&dry), wet.moves, slips(&wet), rate(&wet));
        (dm, ds, wm, ws) = (dm + dry.moves, ds + slips(&dry), wm + wet.moves, ws + slips(&wet));
        let up = |r: &Run| r.outcomes.iter().find(|(_, o)| *o == Outcome::Climbed).map(|o| o.0);
        dry_up += up(&dry).is_some() as u32;
        dry_falls += dry.outcomes.iter().filter(|(_, o)| *o == Outcome::Slipped { caught: false }).count();
        wet_up += up(&wet).is_some() as u32;
        if let (Some(d), Some(w)) = (up(&dry), up(&wet)) { assert!(4 * w >= 5 * d, "seed {seed}: wet {w} ticks vs dry {d}") }
    }
    eprintln!("all seeds: dry {ds} slips in {dm} moves ({:.3}), soaked {ws} in {wm} ({:.3})", ds as f64 / dm as f64, ws as f64 / wm as f64);
    assert_eq!(dry_up, 8, "every dry wall goes");
    assert_eq!(dry_falls, 0, "no one falls off a dry wall: a climber foresees its hands tiring");
    assert!(wet_up < 8, "{wet_up} of 8 soaked walls went");
    let (dry_rate, wet_rate) = (ds as f64 / dm.max(1) as f64, ws as f64 / wm.max(1) as f64);
    assert!(ws >= 4 && wet_rate >= dry_rate + 0.04, "slips a move: dry {dry_rate:.3}, soaked {wet_rate:.3}");
}

/// How fast a person climbs (Kozma & Pontzer 2021: experienced climbers at
/// self-selected speed, 0.16 ± 0.03 m/s on an easy 5.6 gym route, 0.11 ±
/// 0.03 on a 5.10; R9's 0.11–0.19). A move's look, shift and reach come
/// from the move (`climb::durations_of`), so an easy stone wall with
/// ledges every 60 cm goes at 0.11–0.19 m/s, and the same wall soaked —
/// or a wall of small edges — goes slower.
#[test]
fn climbing_speed_is_a_measured_climbers() {
    let r = climb(scene(STONE, 2, 6, 7), 3000);
    let speed = r.rise as f64 / 1e6 / (r.ticks as f64 * 0.05);
    eprintln!("{speed:.3} m/s over {:.2} m in {} ticks", r.rise as f64 / 1e6, r.ticks);
    assert_eq!(r.rise, 3_000_000);
    assert!((0.11..=0.19).contains(&speed), "{speed} m/s");
}

/// Each part of a move against its hold, its water and the hands' fatigue:
/// a smaller hold, a wet one or a tired climber takes longer; a longer
/// reach takes longer.
#[test]
fn a_moves_length_follows_the_hold_the_water_and_fatigue() {
    use climb::{durations_of, Hold};
    let h = |desc: u8, face: u8| Hold { cell: [0; 3], face, at: [0; 3], desc };
    let jug = h(7 | (1 << 3) | (1 << 5), 4);
    let edge_30 = h(5 | (0 << 3) | (1 << 5), 0);
    let edge_8 = h(2 | (0 << 3) | (1 << 5), 0);
    let total = |d: [u32; 3]| d.iter().sum::<u32>();
    let d = |to: &Hold, travel: i64, film: i64, mf: i64| durations_of(to, false, travel, 100_000, 300_000, film, mf, 0);
    let one = 1i64 << 30;
    eprintln!("jug {:?} 30 mm {:?} 8 mm {:?} 8 mm wet {:?} 8 mm tired {:?}", d(&jug, 500_000, 0, 0), d(&edge_30, 500_000, 0, 0), d(&edge_8, 500_000, 0, 0), d(&edge_8, 500_000, 255, 0), d(&edge_8, 500_000, 0, one / 2));
    assert!(total(d(&jug, 500_000, 0, 0)) < total(d(&edge_30, 500_000, 0, 0)));
    assert!(total(d(&edge_30, 500_000, 0, 0)) < total(d(&edge_8, 500_000, 0, 0)));
    assert!(total(d(&edge_8, 500_000, 0, 0)) < total(d(&edge_8, 500_000, 255, 0)));
    assert!(total(d(&edge_8, 500_000, 0, 0)) < total(d(&edge_8, 500_000, 0, one / 2)));
    assert!(total(d(&edge_8, 200_000, 0, 0)) < total(d(&edge_8, 700_000, 0, 0)));
    // The look is the hold's test; the reach is at least the rise at 0.3 m/s.
    assert!(d(&jug, 500_000, 0, 0)[0] < d(&edge_8, 500_000, 0, 0)[0]);
    assert!(d(&jug, 0, 0, 0)[2] >= 20);
}

/// Kozma & Pontzer 2021: net power on the wall is 40.1·v + 5.98 W/kg, so
/// the net cost per vertical metre at mean vertical speed v is
/// 40.1 + 5.98 / v J/kg. Over their measured self-selected speeds,
/// 0.11–0.19 m/s, that is 71.6–94.5 J/kg/m: the band, rounded out to
/// 71–95. And at this climb's own speed the cost is the formula's within
/// 5 % (the lift is ΔPE ÷ 0.245 = 40.0 J/kg/m, not 40.1; the run also
/// counts the ticks on the ground before the first move and the mantle).
#[test]
fn climbing_costs_per_metre_within_r9s_range() {
    let r = climb(scene(STONE, 2, 6, 7), 3000);
    let j_per_kg_m = fv_body::units::joules(r.store_used) / (r.mass as f64 / KG as f64) / (r.rise as f64 / 1e6);
    let speed = r.rise as f64 / 1e6 / (r.ticks as f64 * 0.05);
    let kp = 40.1 + 5.98 / speed;
    eprintln!("{j_per_kg_m:.1} J/kg/m over {:.2} m at {speed:.3} m/s (Kozma & Pontzer: {kp:.1})", r.rise as f64 / 1e6);
    assert_eq!(r.rise, 3_000_000);
    assert!((71.0..=95.0).contains(&j_per_kg_m), "{j_per_kg_m} J/kg/m");
    assert!((j_per_kg_m - kp).abs() <= 0.05 * kp, "{j_per_kg_m} J/kg/m vs {kp}");
}

/// The solid matter in the box: every grid cell and every falling or
/// sleeping piece's cells, µg.
fn solid_in_box(sim: &Sim) -> i128 {
    let grid: i128 = sim.world.cells.iter().map(|c| c.solid_mass().0 as i128).sum();
    let pieces: i128 = sim.bodies.cells().map(|(_, _, c)| c.solid_mass().0 as i128).sum();
    grid + pieces
}

/// A sheer soil bank: a side hold on soil shears out at c_u × area
/// (R9 Q3: tens of newtons), far under a hand's load: it breaks under the
/// hand weighting it, or under the hand testing it first (`climb::tested`).
/// Each time one crumbles its clod really breaks off: the wall loses that matter, the
/// clod falls (fv-core takes the loose cell as a piece), the solid matter
/// in the box is the same every tick, and the books stay exact.
#[test]
fn a_soil_walls_holds_break_off_and_fall() {
    let mut sim = Sim::new(scene(SOIL, 200, 0, 3), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, [WALL as i64 * DM - 250_000, 3 * DM, FLOOR], 50_000_000_000));
    sim.step();
    bodies.step(&mut sim);
    let goal = [(WALL as i64 + 2) * DM + 50_000, 3 * DM, TOP as i64 * DM];
    bodies.act(1, Act::ClimbTo { goal }, &mut sim);
    let wall = |sim: &Sim| -> i128 {
        let w = &sim.world;
        let mut m = 0i128;
        for z in c(4)..c(TOP) { for y in 0..w.ny { for x in c(WALL)..w.nx { m += w.get(x, y, z).solid_mass().0 as i128 } } }
        m
    };
    let (box0, wall0) = (solid_in_box(&sim), wall(&sim));
    let mut outcomes = Vec::new();
    let mut lost_at = None;
    let mut pieces = 0;
    // Ticks at which a hold under test was pulled off (`climb::tested`).
    let mut test_broke = Vec::new();
    for tick in 1..1500u64 {
        let testing = matches!(&bodies.list[0].mode, Mode::Climb(c) if climb::testing(c).is_some_and(|(_, k, n)| k + 1 == n));
        let broken0 = if let Mode::Climb(c) = &bodies.list[0].mode { c.broken.len() } else { 0 };
        sim.step();
        for (_, o) in bodies.step(&mut sim) { outcomes.push((tick, o)) }
        if testing && matches!(&bodies.list[0].mode, Mode::Climb(c) if c.broken.len() > broken0) { test_broke.push(tick) }
        check(&sim, &bodies, tick);
        assert_eq!(solid_in_box(&sim), box0, "solid matter in the box at tick {tick}");
        if lost_at.is_none() && wall(&sim) < wall0 { lost_at = Some(tick) }
        pieces = pieces.max(sim.bodies.pieces.len());
        if lost_at.is_some_and(|t| tick > t + 200) { break }
    }
    eprintln!("{outcomes:?}\nwall lost {} µg first at {lost_at:?}; up to {pieces} pieces", wall0 - wall(&sim));
    let t = lost_at.expect("a hold broke off");
    // It broke under a weighted hand or foot (a slip), or under a test's
    // pull before it was weighted (a rejection).
    assert!(test_broke.contains(&t) || outcomes.iter().any(|(k, o)| *k == t && matches!(o, Outcome::Slipped { .. })), "the climber's hold failed as it broke (tests broke at {test_broke:?})");
    assert!(pieces >= 1, "the clod fell as a piece");
}

/// How much of a wet hold's film a climber takes in (`climb::film_seen_q8`)
/// is drawn per person and per judgement: always within 5–95 %, centred
/// near half over many people, and spread — some people read wet rock
/// well (over 70 %), others badly (under 30 %). The same judgement drawn
/// twice is the same; another tick's differs for some hold.
#[test]
fn people_misjudge_wet_holds_each_their_own_way() {
    let w = common::world(4, 4, 4, 11, celsius(15));
    let h = climb::Hold { cell: [1, 1, 1], face: 1, at: [0; 3], desc: 0 };
    let v: Vec<i64> = (0..200u64).map(|id| climb::film_seen_q8(&w, id, &h)).collect();
    let mean = v.iter().sum::<i64>() / v.len() as i64;
    let (lo, hi) = (v.iter().filter(|&&k| k < 77).count(), v.iter().filter(|&&k| k > 179).count());
    eprintln!("mean {mean}/256, {lo} under 30 %, {hi} over 70 %, min {} max {}", v.iter().min().unwrap(), v.iter().max().unwrap());
    assert!(v.iter().all(|&k| (13..=243).contains(&k)));
    assert!((112..=144).contains(&mean), "{mean}");
    assert!(lo >= 5 && hi >= 5, "{lo} {hi}");
    assert_eq!(climb::film_seen_q8(&w, 3, &h), climb::film_seen_q8(&w, 3, &h));
    let mut w2 = common::world(4, 4, 4, 11, celsius(15));
    w2.tick = 1;
    assert!((0..20u64).any(|id| climb::film_seen_q8(&w, id, &h) != climb::film_seen_q8(&w2, id, &h)));
}

/// Touch corrects the judgement (Joh et al. 2007, Experiment 5): on a
/// soaked wall, a hold that has borne a limb through a move (felt) and
/// was then left is planned with the true friction (`climb::mu_planned` = `mu_q6`), while a wet hold not yet
/// touched is planned with the friction the climber sees (`mu_seen`),
/// which is more than the true one. The felt holds are a ring of
/// `climb::FELT`.
#[test]
fn a_touched_hold_is_planned_with_its_true_friction() {
    let mut checked = 0;
    // On a soaked wall many climbers come off before they leave a hold they
    // have felt; over a few walls some climber gets past one.
    for seed in 1..=4u64 {
    let before = checked;
    let (out, _) = on_wall(soak(scene(STONE, 2, 6, seed)), 900, |_, sim, bodies, _| {
        let b = &bodies.list[0];
        let Mode::Climb(c) = &b.mode else { return };
        let w = &sim.world;
        assert!(c.felt.len() <= climb::FELT);
        for &(cell, face) in &c.felt {
            if c.limbs.iter().flatten().any(|l| (l.cell, l.face) == (cell, face)) { continue }
            // A hold left behind: true friction, and the eye alone would have got it wrong.
            let h = climb::Hold { cell, face, at: [0; 3], desc: climb::descriptor(w, cell, face) };
            if climb::film(w, cell, face) == 0 { continue }
            assert_eq!(climb::mu_planned(w, b.id, c, &h, false), climb::mu_q6(w, &h, false));
            assert!(climb::mu_seen(w, b.id, &h, false) > climb::mu_q6(w, &h, false));
            checked += 1;
        }
        // A wet face nobody has touched, beside the wall's foot: seen, not true.
        let cell = [cells(WALL as i64), 0, cells(5)];
        if !c.felt.contains(&(cell, 1)) {
            let h = climb::Hold { cell, face: 1, at: [0; 3], desc: climb::descriptor(w, cell, 1) };
            assert_eq!(climb::mu_planned(w, b.id, c, &h, false), climb::mu_seen(w, b.id, &h, false));
            assert!(climb::mu_planned(w, b.id, c, &h, false) > climb::mu_q6(w, &h, false));
        }
    });
    eprintln!("seed {seed}: {} checks of left holds; {out:?}", checked - before);
    }
    assert!(checked > 0, "some climber left a hold it had been on");
}

/// A climb run tick by tick, noting each hold a limb tested and then did
/// not take (rejected), with whether it crumbled; and calling `f` each tick.
fn rejections(w: World, ticks: u64, mut f: impl FnMut(u64, &Sim, &Bodies)) -> (Vec<(u64, climb::Hold, bool)>, Vec<(u64, Outcome)>) {
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, [WALL as i64 * DM - 250_000, 3 * DM, FLOOR], 50_000_000_000));
    sim.step();
    bodies.step(&mut sim);
    let goal = [(WALL as i64 + 2) * DM + 50_000, 3 * DM, TOP as i64 * DM];
    assert_eq!(bodies.act(1, Act::ClimbTo { goal }, &mut sim), None);
    let (mut rejected, mut outcomes) = (Vec::new(), Vec::new());
    for tick in 1..ticks {
        let before = if let Mode::Climb(c) = &bodies.list[0].mode { Some(c.clone()) } else { None };
        sim.step();
        for (_, o) in bodies.step(&mut sim) { outcomes.push((tick, o)) }
        check(&sim, &bodies, tick);
        f(tick, &sim, &bodies);
        let (Some(p), Mode::Climb(c)) = (&before, &bodies.list[0].mode) else { continue };
        if let (Some((l, k, n)), climb::Phase::Move { to, .. }) = (climb::testing(p), &p.phase) {
            // While it tests, the limb bears nothing: the hold isn't one of its contacts.
            assert_eq!(p.limbs[l], None);
            if k + 1 == n && c.limbs[l] != Some(*to) {
                assert!(c.tabu.contains(&(to.cell, to.face)), "a rejected hold is tabu");
                rejected.push((tick, *to, c.broken.contains(&(to.cell, to.face))));
            }
        }
        if matches!(bodies.list[0].mode, Mode::Stand) && outcomes.iter().any(|(_, o)| matches!(o, Outcome::Climbed | Outcome::Refused | Outcome::Up)) { break }
    }
    (rejected, outcomes)
}

/// The search (`climb::tested`): a hand or foot tests a poor or doubtful
/// hold before weighting it, and rejects it when it grips worse than it
/// looked or pulls off. On dry stone the climber's eyes are right (no
/// film to misjudge) and stone flakes hold a person, so nothing is
/// rejected; on a soaked wall some hold is found slick by touch (its true
/// friction under what was planned with); on a soil wall, holds pull off
/// under the test and their flakes break off for real.
#[test]
fn a_climber_tests_holds_and_rejects_slick_or_loose_ones() {
    let (mut wet, mut loose) = (0, 0);
    for seed in 1..=4u64 {
        let (dry, _) = rejections(scene(STONE, 2, 6, seed), 1500, |_, _, _| {});
        assert!(dry.is_empty(), "seed {seed}: dry stone rejected {dry:?}");
        let (soaked, _) = rejections(soak(scene(STONE, 2, 6, seed)), 1500, |_, _, _| {});
        eprintln!("seed {seed} soaked: {soaked:?}");
        for (tick, h, crumbled) in &soaked { if !crumbled { wet += 1; eprintln!("  tick {tick}: slick {:?} face {}", h.cell, h.face) } }
        let (soil, _) = rejections(scene(SOIL, 150, 6, seed), 1500, |_, _, _| {});
        eprintln!("seed {seed} soil: {soil:?}");
        loose += soil.iter().filter(|r| r.2).count();
    }
    assert!(wet >= 1, "no soaked hold was found slick");
    assert!(loose >= 1, "no soil hold pulled off under a test");
}

/// A mantle ends with the feet on the top: through the mantle the drawn
/// soles never go above the top face by more than a step over the lip
/// (20 cm), and at its last frame and the standing frame after it both
/// feet stand on the top face (the foot joint a sole above it).
#[test]
fn a_mantle_ends_with_the_feet_on_the_top() {
    use fv_draw::biped::{L_FOOT, R_FOOT};
    // Figures are drawn in cells: `pose::K` cells to the 10 cm unit.
    let k = fv_body::pose::K;
    let top = TOP as f32 * k;
    let sole = fv_body::pose::SOLE * k;
    let (mut mantled, mut stood) = (0, false);
    let (_, outcomes) = rejections(scene(STONE, 2, 6, 7), 3000, |tick, sim, bodies| {
        let b = &bodies.list[0];
        for frac in [0.0f32, 0.5, 0.99] {
            let f = fv_body::pose::figure_in(b, Some(&sim.world), None, sim.world.tick, frac);
            let feet = [f.joints[L_FOOT], f.joints[R_FOOT]];
            match &b.mode {
                Mode::Climb(c) => if let climb::Phase::Mantle { t, .. } = c.phase {
                    mantled += 1;
                    for p in feet { assert!(p[2] <= top + 2.0 * k, "tick {tick}: a foot at {p:?} rises past the top"); }
                    if t + 1 == climb::MANTLE_TICKS && frac > 0.9 {
                        for p in feet { assert!((p[2] - (top + sole)).abs() < 0.05 * k, "tick {tick}: last mantle frame, foot at {p:?}, top {top}") }
                    }
                },
                Mode::Stand if b.pos[2] == TOP as i64 * DM && !stood => {
                    stood = true;
                    for p in feet { assert!((p[2] - (top + sole)).abs() < 0.05 * k, "tick {tick}: standing, foot at {p:?}") }
                }
                _ => {}
            }
        }
    });
    assert!(outcomes.iter().any(|(_, o)| *o == Outcome::Climbed), "{outcomes:?}");
    assert!(mantled > 0 && stood);
}

/// A climber standing on a ledge that sticks out past its hands: what the
/// hands must pull is what tips it out about its feet, W × (centre of mass −
/// feet) ÷ (hands' height over the feet), not as if they bore its whole
/// weight; and a second foot, however poor its hold, never asks more of a
/// hand than the climber has when one foot alone would not.
#[test]
fn the_hands_pull_only_what_tips_the_body_about_its_feet() {
    let w = scene(STONE, 2, 6, 3);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, [WALL as i64 * DM - 250_000, 3 * DM, FLOOR], 50_000_000_000));
    sim.step();
    bodies.step(&mut sim);
    bodies.act(1, Act::ClimbTo { goal: [(WALL as i64 + 2) * DM + 50_000, 3 * DM, TOP as i64 * DM] }, &mut sim);
    let b = bodies.list[0].clone();
    let Mode::Climb(c) = &b.mode else { panic!("not climbing") };
    let (wall, ledge) = (WALL as i64, WALL as i64 - 1);
    // Incut jugs for the hands (depth 7, angle 0, an edge), so no load is
    // needed on them to pull; the feet flat on the ledge.
    let hold = |x: i64, y: i64, z: i64, face: u8, at: [i64; 3], desc: u8| Some(climb::Hold { cell: common::cell_of_dm([x, y, z]), face, at, desc });
    let (z, up) = (10 * DM + DM, 900_000);
    let hand = |y: i64| hold(wall, y, 19, 1, [wall * DM, y * DM + DM / 2, z + up], 7 | 1 << 5);
    let foot = |y: i64| hold(ledge, y, 10, 4, [ledge * DM + 25_000, y * DM + DM / 2, z], 7 | 1 << 3 | 1 << 5);
    let com_out = 150_000;
    let pos = [wall * DM - com_out, 3 * DM, z];
    let s = climb::split(&b, c, &sim.world, &[hand(4), hand(1), foot(3), foot(2)], pos, false, false);
    assert!(s.ok);
    let want = b.weight_un() as i128 * (com_out - 75_000) as i128 / up as i128 / 2;
    assert_eq!(s.vert[0] + s.vert[1], 0, "the ledge bears the weight");
    for h in s.hand { assert!((h as i128 - want).abs() <= 2, "a hand pulls {h} µN, not {want}") }

    // Weak hands (12 mm edges) over one good foot: it holds. A second foot
    // up on a smooth face, higher, changes nothing for the worse.
    let edge = |y: i64| hold(wall, y, 19, 1, [wall * DM, y * DM + DM / 2, z + up], 2 | 1 << 3 | 1 << 5);
    let smear = hold(wall, 3, 17, 1, [wall * DM, 3 * DM + DM / 2, z + 700_000], 1 << 3);
    let one = climb::split(&b, c, &sim.world, &[edge(4), edge(1), None, foot(2)], pos, false, false);
    let two = climb::split(&b, c, &sim.world, &[edge(4), edge(1), smear, foot(2)], pos, false, false);
    assert!(one.ok, "{one:?}");
    assert!(two.ok, "{two:?}");
}

/// A climber in a dead end looks around for longer than a tick, some of the
/// holds at a time (`climb::WORK_PER_TICK`): it hangs still meanwhile, and
/// the world and the body saved at any stage of the search go on just as the
/// first ones do, to the bit, through the whole tick.
#[test]
fn a_long_look_for_a_way_up_takes_a_few_ticks_and_survives_a_save() {
    let mut sim = Sim::new(iron_capped(), Sky::NIGHT);
    let mut bodies = Bodies::default();
    bodies.add(Body::new(1, Build::PERSON, 70 * KG, [WALL as i64 * DM - 250_000, 3 * DM, FLOOR], 50_000_000_000));
    sim.step();
    bodies.step(&mut sim);
    assert_eq!(bodies.act(1, Act::ClimbTo { goal: [(WALL as i64 + 2) * DM + 50_000, 3 * DM, TOP as i64 * DM] }, &mut sim), None);
    // Saved at the first of each: looking for a way out, and judging what
    // could follow one, some judged already.
    let point = |s: &climb::Search| match (s.stage, s.judged) { (3, 1..) => 3, (3, 0) => 2, (2, _) => 1, _ => 0 };
    let mut copies: Vec<(usize, u64, Sim, Bodies)> = Vec::new();
    let mut seen = [false; 4];
    let (mut long, mut longest, mut still) = (0, 0, None);
    for tick in 1..700 {
        sim.step();
        let out = bodies.step(&mut sim);
        check(&sim, &bodies, tick);
        for (p, at, s, b) in copies.iter_mut() {
            s.step();
            assert_eq!(b.step(s), out, "outcomes at tick {tick}, saved at {at} (point {p})");
            assert_eq!(s.hash(), sim.hash(), "world at tick {tick}, saved at {at} (point {p})");
            assert_eq!(save::encode(b), save::encode(&bodies), "body at tick {tick}, saved at {at} (point {p})");
        }
        copies.retain(|c| tick < c.1 + 60);
        let b = &bodies.list[0];
        let Mode::Climb(c) = &b.mode else { break };
        if let climb::Phase::Search(s) = &c.phase {
            if long > 0 { assert_eq!(still, Some(b.pos), "still while it looks") }
            (long, still) = (long + 1, Some(b.pos));
            longest = longest.max(long);
            let p = point(s);
            if !seen[p] {
                seen[p] = true;
                let world = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
                let back = save::decode(&save::encode(&bodies)).expect("a save reads back");
                assert_eq!(back.list, bodies.list);
                for b in &back.list { save::sound(b).unwrap() }
                copies.push((p, tick, world, back));
            }
        } else { long = 0 }
    }
    eprintln!("the longest look {longest} ticks; saved at points {seen:?}");
    assert!(seen[1] && seen[3], "saved while looking for ways out, and with some judged: {seen:?}");
    // Five seconds at most: climbers commonly pause several seconds to read
    // a move, so that is plausible. This guards against a hang; it doesn't
    // say how long a look should be. (5 cm cells have four times the holds.)
    assert!(longest <= if cells(1) > 1 { 160 } else { 100 }, "{longest} ticks");
}

/// Walls unlike the ones the planner's numbers were set on (`scene`): `kind`
/// 0 an overhang (each 0.5 m of height leans 10 cm further out, 11°, over a
/// lip 10 cm deep), 4 the same with a 10 cm ledge every 0.6 m, 1 rubble (every 10 cm block of the face stands out 0, 10
/// or 20 cm), 2 single knobs (sheer, one 10 cm block for each 0.4 × 0.4 m, in a
/// random place), 3 a slab (10 cm back for each 0.2 m up, 63°, with no ledge
/// but the steps). Dry stone, 3 m.
fn other_wall(kind: usize, seed: u64) -> World {
    let (nx, ny, nz) = (24, 6, 53);
    let mut w = common::world(nx, ny, nz, seed, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for z in 0..4 { for y in 0..ny { for x in 0..nx { common::set(&mut w, x, y, z, stone) } } }
    let pick = |a: usize, b: usize, n: u64| (fv_core::rng::hash(seed, a as u64, b as u64, 0x77616c6c) % n) as usize;
    for z in 4..TOP { for y in 0..ny {
        let up = z - 4;
        let face = match kind {
            // (The overhang leans out from 0.6 m further in, so there is room to stand under it.)
            0 => 12 - up / 5,
            4 => 12 - up / 5 - (up % 6 == 5 && up < 28) as usize,
            1 => WALL + 2 - pick(z, y, 3),
            2 => WALL + 1 - ((up % 4, y % 3) == (pick(up / 4, y / 3, 4), pick(up / 4 + 100, y / 3, 3))) as usize,
            _ => WALL + up / 2,
        };
        for x in face..nx { common::set(&mut w, x, y, z, stone) }
    } }
    bond_all(&mut w, natural_bonds);
    w
}

/// Climbing walls it was never tuned on (`other_wall`), one of each. How
/// many it climbs is a finding, printed, not a promise; what holds on every
/// one is that the books are exact and it comes to an end or keeps to the wall.
#[test]
fn it_tries_walls_of_other_kinds() {
    let seeds: Vec<u64> = match std::env::var("SEEDS") { Ok(s) => s.split(',').map(|v| v.parse().unwrap()).collect(), _ => vec![1] };
    for kind in 0..5 {
        for &seed in &seeds {
            let foot = if kind % 4 == 0 { 12 } else { WALL } as i64;
            let mut sim = Sim::new(other_wall(kind, seed), Sky::NIGHT);
            let mut bodies = Bodies::default();
            bodies.add(Body::new(1, Build::PERSON, 70 * KG, [foot * DM - 350_000, 3 * DM, FLOOR], 50_000_000_000));
            sim.step();
            bodies.step(&mut sim);
            let goal = [[9, 9, 9, 21, 9][kind] * DM + 50_000, 3 * DM, TOP as i64 * DM];
            let first = bodies.act(1, Act::ClimbTo { goal }, &mut sim);
            let (mut best, mut worst, mut end, mut falls, mut slips) = (0, 0.0f64, format!("{first:?}"), Vec::new(), 0);
            for tick in 1..1600 {
                sim.step();
                let t = std::time::Instant::now();
                let out = bodies.step(&mut sim);
                worst = worst.max(t.elapsed().as_secs_f64() * 1e3);
                check(&sim, &bodies, tick);
                best = best.max(bodies.list[0].pos[2] - FLOOR);
                for (_, o) in out { match o {
                    Outcome::Fell { drop, harm, .. } => falls.push((drop / 10_000, harm)),
                    Outcome::Slipped { caught: true } => slips += 1,
                    Outcome::Slipped { .. } => {}
                    o => if !end.contains(&format!("{o:?}")) { end = format!("{end} {o:?}@{tick}") }
                } }
                if !matches!(bodies.list[0].mode, Mode::Climb(_)) { break }
            }
            println!("W {} {seed}: {end}; best {} cm; falls (cm, harm) {falls:?}; caught slips {slips}; worst tick {worst:.0} ms", ["overhang", "rubble", "knobs", "slab", "ledged-overhang"][kind], best / 10_000);
        }
    }
}

/// Known gap (23 Dec 2026, owner WO24): hands read only one move ahead;
/// hangs from small edges on ledged overhangs (kind 4 of `other_wall`). The
/// body takes a stance whose next move asks a hand for more than its edge
/// gives. Most of these walls should be climbed; few are.
#[test]
#[should_panic(expected = "ledged overhangs climbed")]
fn most_ledged_overhangs_are_climbed() {
    let climbed = (1..=3).filter(|&seed| {
        let mut sim = Sim::new(other_wall(4, seed), Sky::NIGHT);
        let mut bodies = Bodies::default();
        bodies.add(Body::new(1, Build::PERSON, 70 * KG, [12 * DM - 350_000, 3 * DM, FLOOR], 50_000_000_000));
        sim.step();
        bodies.step(&mut sim);
        if bodies.act(1, Act::ClimbTo { goal: [9 * DM + 50_000, 3 * DM, TOP as i64 * DM] }, &mut sim).is_some() { return false }
        for _ in 1..1600 {
            sim.step();
            if bodies.step(&mut sim).iter().any(|(_, o)| matches!(o, Outcome::Climbed { .. })) { return true }
            if !matches!(bodies.list[0].mode, Mode::Climb(_)) { return false }
        }
        false
    }).count();
    assert!(climbed >= 2, "{climbed} of 3 ledged overhangs climbed");
}
