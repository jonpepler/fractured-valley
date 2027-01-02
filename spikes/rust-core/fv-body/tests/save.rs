//! Bodies save and restore exactly: every mode round-trips through bytes,
//! bad input is refused, and a world checkpointed mid-scene (walking,
//! climbing, eating, hugging, carrying, falling) and restored with its
//! bodies steps tick for tick the same as the original.

mod common;
use common::DM;
use fv_body::body::*;
use fv_body::climb::{self, Climbing, Grip, Hold, Phase};
use fv_body::eat::{Eating, Taking};
use fv_body::joint::{Joint, Role, Stage};
use fv_body::save::{decode, encode, encode_as, put, sound, take, MAGIC, OLDEST};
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
/// Laid out in decimetres (`common`), the same size in metres whatever a
/// cell is. The climbing wall: x ≥ WALL, y < 6, ground top z 4 to TOP, a
/// 10 cm ledge every 60 cm.
const WALL: usize = 18;
const TOP: usize = 34;
const FOOD: [usize; 3] = [10, 10, 4];

/// Stone ground; a rough stone wall at one end; a piece of wood to eat.
fn scene() -> World {
    let (nx, ny, nz) = (24, 16, 53);
    let mut w = common::world(nx, ny, nz, 7, celsius(15));
    let set = common::set;
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for z in 0..4 { for y in 0..ny { for x in 0..nx { set(&mut w, x, y, z, stone) } } }
    for z in 4..TOP { for y in 0..6 { for x in WALL..nx { set(&mut w, x, y, z, stone) } } }
    for z in (10..TOP - 4).step_by(6) { for y in 0..6 { set(&mut w, WALL - 1, y, z, stone) } }
    // The food: one cell (a 10 cm piece at 10 cm cells, 5 cm at 5 cm), at
    // the low corner of its decimetre.
    let f = food();
    let bread = common::bread(&mut w);
    w.set(f[0] as usize, f[1] as usize, f[2] as usize, bread);
    bond_all(&mut w, natural_bonds);
    w
}

/// The food's cell.
fn food() -> [i64; 3] { common::cell_of_dm(FOOD.map(|v| v as i64)) }

fn um(x10: i64) -> i64 { x10 * DM / 10 + 5_000 }

// Body ids.
const WALKER: u64 = 1;
const HUG_A: u64 = 2;
const HUG_B: u64 = 3;
const CLIMBER: u64 = 4;
const EATER: u64 = 5;
const CARRIER: u64 = 6;
const CARRIED: u64 = 7;
const FALLER: u64 = 8;

fn walk_goal(back: bool) -> [i64; 2] { [if back { um(25) } else { um(160) }, um(75)] }
const CARRY_GOAL: [i64; 2] = [215 * DM / 10, 13 * DM + 50_000];

fn bodies() -> Bodies {
    let mut b = Bodies::default();
    let p = |id, frame, pos| Body::new(id, Build::PERSON, frame, pos, STORE);
    b.add(p(WALKER, 70 * KG, [um(20), um(75), 4 * DM]));
    b.add(p(HUG_A, 70 * KG, [um(30), um(40), 4 * DM]));
    b.add(p(HUG_B, 60 * KG, [um(34), um(40), 4 * DM]));
    b.add(p(CLIMBER, 70 * KG, [WALL as i64 * DM - 250_000, 3 * DM, 4 * DM]));
    b.add(p(EATER, 70 * KG, [9 * DM + 50_000, 10 * DM + 50_000, 4 * DM]));
    b.add(p(CARRIER, 70 * KG, [55 * DM / 10, 13 * DM + 50_000, 4 * DM]));
    b.add(p(CARRIED, 60 * KG, [60 * DM / 10, 13 * DM + 50_000, 4 * DM]));
    let mut f = p(FALLER, 65 * KG, [um(120), um(20), 20 * DM]);
    f.mode = Mode::Fall { from_z: f.pos[2] };
    b.add(f);
    b
}

/// What the scene asks of its bodies: by tick, and in answer to last
/// tick's outcomes. Deterministic, so a restored copy gets the same calls.
fn drive(tick: u64, sim: &mut Sim, b: &mut Bodies, last: &[(u64, Outcome)]) {
    let walk = |b: &mut Bodies, sim: &mut Sim, back| { b.act(WALKER, Act::WalkTo { goal: walk_goal(back), speed: mm_s(1_400) }, sim); };
    match tick {
        0 => walk(b, sim, false),
        1 => { b.act(CLIMBER, Act::ClimbTo { goal: [(WALL as i64 + 2) * DM + 50_000, 3 * DM, TOP as i64 * DM] }, sim); }
        2 => { assert_eq!(b.act(CARRIER, Act::Carry { partner: CARRIED }, sim), None) }
        3 => { assert_eq!(b.act(HUG_A, Act::Hug { partner: HUG_B }, sim), None) }
        5 => assert_eq!(b.act(EATER, Act::Take { cell: food(), hand: 0 }, sim), None),
        _ => {}
    }
    for (id, o) in last {
        match (*id, o) {
            (WALKER, Outcome::Arrived) => { let back = b.list[0].pos[0] > um(100); walk(b, sim, back) }
            (HUG_A, Outcome::Hugged) => { b.act(HUG_A, Act::Hug { partner: HUG_B }, sim); }
            (CARRIER, Outcome::Lifted { .. }) => { b.act(CARRIER, Act::WalkTo { goal: CARRY_GOAL, speed: mm_s(1_400) }, sim); }
            (CARRIER, Outcome::Arrived) => { b.act(CARRIER, Act::Stand, sim); }
            (EATER, Outcome::Took { .. }) => assert_eq!(b.act(EATER, Act::Eat { hand: 0 }, sim), None),
            _ => {}
        }
    }
}

fn check(sim: &Sim, bodies: &Bodies, tick: u64, who: &str) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{who}: world books at tick {tick}");
    assert!(sim.first_impossible().is_none(), "{who}: impossible at tick {tick}");
    for b in &bodies.list { sound(b).unwrap() }
    for b in &bodies.list { assert_eq!(b.gap(), (0, 0), "{who}: body {} books at tick {tick}", b.id) }
}

const LANDING: land::Landing = land::Landing { tick: 1, until: 2, cell: [3, 4, 5], wall: true, force: 6, foot: 5, speed: 4, way: 3, ground: 2 };

fn same(a: &Bodies, b: &Bodies) -> bool { a.list == b.list && a.loads == b.loads && a.pending == b.pending }

/// The modes seen so far, by name.
#[derive(Default, Debug)]
struct Seen { stand: bool, walk: bool, fall: bool, lie: bool, climb_move: bool, climb_idle: bool, eat_mid: bool, take_mid: bool, hug: bool, carrier: bool, carried: bool, held: bool, carry_hold: bool }
impl Seen {
    fn note(&mut self, bs: &Bodies) {
        for b in &bs.list {
            match &b.mode {
                Mode::Stand => self.stand = true,
                Mode::Walk { .. } => self.walk = true,
                Mode::Fall { .. } => self.fall = true,
                Mode::Lie { .. } => self.lie = true,
                Mode::Climb(c) => match c.phase { Phase::Move { .. } => self.climb_move = true, Phase::Idle { .. } => self.climb_idle = true, _ => {} },
                Mode::Eat(e) => if e.bites > 0 && e.tick > 0 { self.eat_mid = true },
                Mode::Take(t) => if t.took > 0 { self.take_mid = true },
                Mode::Joint(j) => match j.role { Role::Hug => self.hug = true, Role::Carrier => self.carrier = true, Role::Carried => self.carried = true },
                // Quadrupeds' (tests/wildlife.rs runs them through a save).
                // (And the dying: tests/collapse.rs.)
                Mode::Posture(_) | Mode::Pounce(_) | Mode::Fly(_) | Mode::Collapse(_) | Mode::Drink(_) | Mode::Graze(_) => {}
                // The eater's food is at its feet: it kneels to take it
                // (`rest`; tests/posture.rs runs the other postures through
                // a save).
                Mode::Rest(r) => if r.take.as_ref().is_some_and(|t| t.took > 0) { self.take_mid = true },
            }
            if b.hands.iter().any(|h| h.is_some()) { self.held = true }
        }
    }
    /// Right now: climbing mid-move, eating mid-bite or taking with the
    /// food in hand (bringing it back), carrying (held up), walking.
    fn busy(bs: &Bodies) -> bool {
        let m = |id: u64| &bs.list.iter().find(|b| b.id == id).unwrap().mode;
        matches!(m(CLIMBER), Mode::Climb(Climbing { phase: Phase::Move { .. }, .. }))
            && (matches!(m(EATER), Mode::Eat(e) if e.bites > 0 && e.tick > 0) || matches!(m(EATER), Mode::Take(t) if t.took > 0 && t.tick < t.total() - 2)
                || matches!(m(EATER), Mode::Rest(r) if r.take.as_ref().is_some_and(|t| t.took > 0 && t.tick < t.total() - 2)))
            && matches!(m(CARRIER), Mode::Joint(j) if j.stage == Stage::Hold && j.goal.is_some())
            && matches!(m(WALKER), Mode::Walk { .. })
    }
}

/// (a) Every tick of the scene, the bodies round-trip through bytes
/// exactly; by the end every mode has been through.
#[test]
fn every_mode_round_trips_exactly() {
    let mut sim = Sim::new(scene(), Sky::NIGHT);
    let mut bodies = bodies();
    let mut seen = Seen::default();
    let mut last = Vec::new();
    let mut max_bytes = (0, 0);
    for tick in 0..260u64 {
        sim.step();
        drive(tick, &mut sim, &mut bodies, &last);
        // After the acts, before the step: mid-tick state round-trips too.
        let bytes = encode(&bodies);
        assert!(same(&decode(&bytes).unwrap(), &bodies), "tick {tick} after acts");
        last = bodies.step(&mut sim);
        let bytes = encode(&bodies);
        let back = decode(&bytes).unwrap();
        assert!(same(&back, &bodies), "tick {tick}");
        assert_eq!(encode(&back), bytes, "re-encodes to the same bytes, tick {tick}");
        if bytes.len() > max_bytes.0 { max_bytes = (bytes.len(), tick) }
        seen.note(&bodies);
        check(&sim, &bodies, tick, "scene");
    }
    eprintln!("seen {seen:?}; largest save {} bytes (8 bodies) at tick {}", max_bytes.0, max_bytes.1);
    let Seen { stand, walk, fall, lie, climb_move, climb_idle, eat_mid, take_mid, hug, carrier, carried, held, carry_hold: _ } = seen;
    assert!(stand && walk && fall && lie && climb_move && climb_idle && eat_mid && take_mid && hug && carrier && carried && held, "{seen:?}");
}

/// Sizes per body, by mode (for the report).
#[test]
fn bytes_per_body() {
    let one = |b: Body| { let mut bs = Bodies::default(); bs.add(b); encode(&bs).len() - 4 - 4 - 4 - 4 };
    let base = Body::new(1, Build::PERSON, 70 * KG, [0, 0, 4 * CELL], STORE);
    let with = |m: Mode| { let mut b = base.clone(); b.mode = m; b };
    let mut climb = climbing();
    let mut full = base.clone();
    full.feet = [Some(Plant { cell: [1, 2, 3], at: [4, 5, 6] }); 2];
    let mut deer = Body::new(1, Build::DEER, 25 * KG, [0, 0, 4 * CELL], STORE);
    deer.feet = full.feet;
    deer.fore = full.feet;
    full.hands = [Some(Held { substance: 3, solid: [1, 2, 3], water: 4, energy: 5 }); 2];
    eprintln!("stand, no feet: {}", one(base.clone()));
    eprintln!("stand, both feet and both hands full: {}", one(full));
    eprintln!("a deer, four feet planted: {}", one(deer));
    eprintln!("walk: {}", one(with(Mode::Walk { goal: [1, 2], speed: 3 })));
    eprintln!("eat: {}", one(with(Mode::Eat(Eating { hand: 1, tick: 2, bites: 3, mass: 4, energy: 5, mouth_mass: 6, mouth: -7, mouth_dry: 5, chew: 8 }))));
    eprintln!("take: {}", one(with(Mode::Take(taking()))));
    eprintln!("joint: {}", one(with(Mode::Joint(joint()))));
    eprintln!("climb (4 holds, moving, 1 broken + 1 tabu): {}", one(with(Mode::Climb(climb.clone()))));
    climb.broken.clear();
    climb.tabu.clear();
    climb.felt.clear();
    eprintln!("climb (4 holds, moving, no lists): {}", one(with(Mode::Climb(climb))));
}

fn hold(k: i64) -> Hold { Hold { cell: [k, k + 1, k + 2], face: (k % 6) as u8, at: [k * 7, -k, i64::MAX - k], desc: (k * 37) as u8 } }

fn climbing() -> Climbing {
    Climbing {
        goal: [1, -2, 3], into: [1000, 0],
        limbs: [Some(hold(1)), Some(hold(2)), None, Some(hold(4))],
        phase: Phase::Move { limb: 2, from: Some(hold(3)), to: hold(5), t: 7, dur: [1, 72_000, 3], start: [8, 9, 10], mid: [11, 12], z1: 13 },
        grip: [Grip { ma: 1 << 20, mf: 3 }, Grip { ma: 5, mf: 6 }],
        load: [1, 2, 3, i64::MIN], hand_force: [9, 10], floor_z: 40_000, stuck: true,
        broken: vec![([1, 2, 3], 4)], rem_up: i128::MAX, rem_down: -7, best_z: 99, tabu: vec![([5, 6, 7], 1)], last: Some(3),
        felt: vec![([8, 9, 10], 2), ([-1, 0, 1], 4)],
    }
}

fn taking() -> Taking { Taking { cell: [1, -2, i64::MAX], hand: 1, tick: 3, reach: 14, back: u32::MAX, from: [-1000, 7], took: i64::MIN } }

fn joint() -> Joint {
    Joint { partner: 7, start: 1234, role: Role::Carried, anchor: [1, 2, 3], t: 4, stage: Stage::Lower, goal: Some([5, 6]), speed: 7, rise: 8, from: [9, -10, i64::MIN] }
}

/// Every variant and option, including ones the scene doesn't reach
/// (a mantle, a lowering carry, extreme values), round-trips exactly.
#[test]
fn every_variant_round_trips_exactly() {
    let base = Body::new(9, Build { height: 1, leg: 2, arm: 3, step_up: 4, step_down: 5, mass: 6, fat: 7, plan: Plan::Biped, who: Who::Man { age: 255 } }, 70 * KG, [-1, -2, -3], STORE);
    let mut modes = vec![
        Mode::Stand, Mode::Walk { goal: [-5, 6], speed: 7 }, Mode::Fall { from_z: -8 }, Mode::Lie { ticks: u32::MAX },
        Mode::Eat(Eating { hand: 1, tick: 9, bites: 10, mass: 11, energy: 12, mouth_mass: i64::MAX, mouth: i128::MIN, mouth_dry: i64::MIN, chew: u32::MAX }),
        Mode::Take(taking()), Mode::Take(Taking { hand: 0, took: 0, ..taking() }),
    ];
    for (k, stage) in [fv_body::drink::Stage::Down, fv_body::drink::Stage::Drink, fv_body::drink::Stage::Up].into_iter().enumerate() {
        modes.push(Mode::Drink(fv_body::drink::Drinking { cell: [1, i64::MIN, k as i64], want: i64::MAX, mass: -3, t: k as u32, down: u32::MAX, stage }));
        modes.push(Mode::Graze(fv_body::graze::Grazing { cell: [1, i64::MIN, k as i64], want: i64::MAX, dry: -4, mass: -3, energy: i64::MIN, t: u32::MAX, stage }));
    }
    // Postures and pounces (WO26).
    for (k, p) in fv_body::wild::Posture::ALL.into_iter().enumerate() {
        modes.push(Mode::Posture(fv_body::wild::Posing { posture: p, t: k as u32 * 7, under: [Some([1, -2, 3]), None, Some([i64::MIN, 0, k as i64])] }));
    }
    for (k, stage) in [fv_body::wild::Stage::Crouch, fv_body::wild::Stage::Flight, fv_body::wild::Stage::Land].into_iter().enumerate() {
        modes.push(Mode::Pounce(fv_body::wild::Pouncing { target: [1, -2, i64::MAX], stage, t: k as u32, n: u32::MAX, from_z: -9 }));
    }
    // A person's postures (WO24, `rest`).
    for (k, p) in fv_body::wild::Posture::PERSON.into_iter().enumerate() {
        use fv_body::rest::{Resting, Stage as RS, Then};
        let stage = [RS::Settle, RS::Hold, RS::Rise, RS::Hold][k];
        modes.push(Mode::Rest(Resting {
            posture: p, from: [None, Some(fv_body::wild::Posture::Sit)][k % 2], stage, t: k as u32, n: u32::MAX - k as u32, low0: -(k as i64), low: i64::MAX - k as i64,
            under: [Some([1, -2, 3]), None, Some([i64::MIN, 0, k as i64]), None],
            then: if k % 2 == 0 { Then::Stand } else { Then::Walk { goal: [i64::MIN, k as i64], speed: 7 } },
            take: if k >= 2 { Some(taking()) } else { None }, up_after: k == 3,
        }));
    }
    // Flights (birds, WO26).
    for (k, stage) in [fv_body::fly::Stage::Crouch, fv_body::fly::Stage::Push, fv_body::fly::Stage::Air, fv_body::fly::Stage::Land].into_iter().enumerate() {
        modes.push(Mode::Fly(fv_body::fly::Flying { goal: [i64::MIN, 2, -3], stage, t: u32::MAX - k as u32, bound: k % 2 == 1, from_z: -(k as i64) }));
    }
    let joints = |a: i64| std::array::from_fn(|k| [a * k as i64, i64::MIN + a.abs(), -a]);
    modes.push(Mode::Collapse(fv_body::collapse::Collapse { t: 7, still: u32::MAX, at: joints(3), was: joints(5), from: joints(-9) }));
    let c = climbing();
    for phase in [Phase::Idle { wait: 3 }, c.phase.clone(), Phase::Move { limb: 0, from: None, to: hold(6), t: 0, dur: [0; 3], start: [0; 3], mid: [0; 2], z1: 0 },
                  Phase::Mantle { t: 5, start: [1, 2, 3], end: [4, 5, 6] }, Phase::Search(climb::Search { order: [3, 2, 1, 0], ..Default::default() }),
                  Phase::Search(climb::Search { t: 3, stage: 3, order: [2, 0, 3, 1], at: climb::At { limb: 3, place: [5, -6], holds: Some(vec![hold(9), hold(10)]) }, judged: 1, ways: vec![
                      climb::Way { strain: -5, limb: 3, to: hold(7), dur: [1, 2, 72_000], mid: [3, i64::MIN], z1: 4 },
                      climb::Way { strain: i64::MAX, limb: 0, to: hold(8), dur: [5, 6, 7], mid: [8, 9], z1: -10 }] })] {
        modes.push(Mode::Climb(Climbing { phase, ..c.clone() }));
    }
    for role in [Role::Hug, Role::Carrier, Role::Carried] {
        for stage in [Stage::Lift, Stage::Hold, Stage::Lower] {
            for goal in [None, Some([-1, i64::MIN])] { modes.push(Mode::Joint(Joint { role, stage, goal, ..joint() })) }
        }
    }
    let mut bs = Bodies::default();
    for (k, m) in modes.into_iter().enumerate() {
        let mut b = base.clone();
        b.id = 100 + k as u64;
        b.mode = m;
        b.swing = k % 2;
        b.feet = [None, Some(Plant { cell: [k as i64, -1, 2], at: [3, 4, 5] })];
        b.hands = [Some(Held { substance: k as u8, solid: [1, 2, 3], water: 4, energy: -(k as i128) }), None];
        b.harm = k as u32;
        b.heat = i128::MIN + k as i128;
        bs.add(b);
    }
    // Quadrupeds: every gallop kind, fore feet, a gait mid-switch.
    let gaits = [GaitKind::Walk, GaitKind::Trot, GaitKind::Pace, GaitKind::Canter, GaitKind::Transverse, GaitKind::Rotary, GaitKind::Bound, GaitKind::HalfBound, GaitKind::Hop];
    for (k, g) in gaits.into_iter().enumerate() {
        let mut ladder = Ladder::three(gaits[(k + 3) % 9], 3, g, i64::MAX);
        ladder.n = 1 + (k % 4) as u8;
        ladder.rungs[3] = Rung { kind: gaits[8 - k], fr: -(k as i64), duty: [k as i64, i64::MIN] };
        let q = Quad { body: 1, half_width: -2, ladder, fore_share: 300 + k as i64, max_hz: k as i64 * 1000 };
        let mut b = Body::new(200 + k as u64, Build { plan: Plan::Quadruped(q), ..Build::DEER }, 25 * KG, [k as i64, 2, 3], STORE);
        b.fore = [Some(Plant { cell: [1, 2, k as i64], at: [4, 5, 6] }), None];
        b.gait = Gait { kind: gaits[8 - k], cycle: k as i64 * 1000, step: -1, went: [4, 5, -6, i64::MAX], offsets: [1, 2, 3, i64::MIN], duty: 600_000, duty_was: -7 };
        bs.add(b);
    }
    // Everything a braking body can be told to do next.
    let at = [1, -2, i64::MAX];
    for (k, act) in [Act::Stand, Act::WalkTo { goal: [1, -2], speed: 3 }, Act::ClimbTo { goal: at }, Act::LetGo, Act::Hug { partner: 4 }, Act::Carry { partner: u64::MAX },
        Act::Eat { hand: 1 }, Act::Take { cell: at, hand: 0 }, Act::Drink { cell: at, mass: 5 }, Act::Graze { cell: at, dry: 6 }, Act::Relieve, Act::Posture(fv_body::wild::Posture::Sit), Act::Pounce { target: at },
        Act::FlyTo { goal: at }].into_iter().enumerate()
    {
        let mut b = Body::new(400 + k as u64, Build::PERSON, 70 * KG, [k as i64, 2, 3], STORE);
        b.next = Some(act);
        b.toward = (k % 2 == 0).then_some([k as i64, -1000]);
        bs.add(b);
    }
    // A bird, with odd wings.
    let mut b = Body::new(300, Build::GREAT_TIT, 18 * KG / 1000, [1, 2, 3], STORE);
    if let Plan::Bird(w) = &mut b.build.plan { w.flap_ticks = u32::MAX; w.bound_ticks = 0; w.flight_x = i64::MIN }
    b.gait = Gait { kind: GaitKind::Hop, cycle: 7, step: 8, went: [8; 4], offsets: [0; 4], duty: 400_000, duty_was: 9 };
    bs.add(b);
    bs.loads = vec![([1, 2, 3], 4), ([-5, 6, 7], i64::MAX)];
    bs.wetted = vec![urine::Wetted { at: [1, -2, 3], water: 4, urea: i64::MIN }];
    bs.bloodied = vec![bleed::Soaked { at: [-1, 2, 3], volatile: 5, mass: 6 }, bleed::Soaked { at: [7, 8, 9], volatile: 0, mass: i64::MAX }];
    bs.pending = vec![
        (1, Outcome::Arrived), (2, Outcome::Stopped), (3, Outcome::Interrupted), (4, Outcome::Exhausted), (5, Outcome::SetDown),
        (6, Outcome::Blocked), (7, Outcome::Slipped { caught: true }), (8, Outcome::Slipped { caught: false }),
        (9, Outcome::Fell { drop: -1, speed: i64::MAX, harm: u32::MAX }), (10, Outcome::Up), (11, Outcome::Climbed), (12, Outcome::Hugged),
        (13, Outcome::Ate { mass: i64::MIN, energy: 5 }), (14, Outcome::Took { mass: 6 }), (15, Outcome::Lifted { mass: 7 }), (u64::MAX, Outcome::Refused),
        (16, Outcome::Posed(fv_body::wild::Posture::Curled)), (17, Outcome::Posed(fv_body::wild::Posture::Alert)),
        (18, Outcome::Pounced { hit: true, miss: 0 }), (19, Outcome::Pounced { hit: false, miss: i64::MIN }),
        (20, Outcome::Landed { miss: i64::MAX }), (21, Outcome::Collapsed), (22, Outcome::Tripped { fell: true }), (23, Outcome::Tripped { fell: false }),
        (21, Outcome::Posed(fv_body::wild::Posture::Lie)), (22, Outcome::Posed(fv_body::wild::Posture::Stoop)), (23, Outcome::Drank { mass: i64::MIN }),
    ];
    let bytes = encode(&bs);
    let back = decode(&bytes).unwrap();
    assert!(same(&back, &bs));
    assert_eq!(encode(&back), bytes);
    // Empty.
    assert!(same(&decode(&encode(&Bodies::default())).unwrap(), &Bodies::default()));
}

/// Anything else is refused cleanly, never a panic.
#[test]
fn bad_input_is_refused() {
    let mut bs = Bodies::default();
    let mut b = Body::new(1, Build::PERSON, 70 * KG, [0, 0, 0], STORE);
    b.mode = Mode::Climb(climbing());
    bs.add(b);
    let mut b = Body::new(2, Build::PERSON, 70 * KG, [0, 0, 0], STORE);
    b.mode = Mode::Eat(Eating { hand: 1, tick: 2, bites: 3, mass: 4, energy: 5, mouth_mass: 6, mouth: -7, mouth_dry: 5, chew: 8 });
    bs.add(b);
    let mut b = Body::new(3, Build::PERSON, 70 * KG, [0, 0, 0], STORE);
    b.mode = Mode::Take(taking());
    bs.add(b);
    let mut b = Body::new(4, Build::HARE, 3 * KG, [0, 0, 0], STORE);
    b.mode = Mode::Posture(fv_body::wild::Posing { posture: fv_body::wild::Posture::Crouch, t: 3, under: [Some([1, 2, 3]), None, None] });
    bs.add(b);
    let mut b = Body::new(5, Build::FOX, 6 * KG, [0, 0, 0], STORE);
    b.mode = Mode::Pounce(fv_body::wild::Pouncing { target: [1, 2, 3], stage: fv_body::wild::Stage::Flight, t: 4, n: 18, from_z: 5 });
    bs.add(b);
    bs.loads = vec![([1, 2, 3], 4)];
    bs.pending = vec![(2, Outcome::Interrupted), (2, Outcome::Ate { mass: 4, energy: 5 }), (4, Outcome::Posed(fv_body::wild::Posture::Crouch)), (5, Outcome::Pounced { hit: false, miss: 7 })];
    bs.list[0].active_sum = 0x0123_4567_89ab_cdef_0123;
    bs.list[1].asleep = true;
    bs.list[1].landed = Some(LANDING);
    let bytes = encode(&bs);
    assert_eq!(&bytes[..4], b"FVBY");
    // Every truncation.
    for n in 0..bytes.len() { assert!(decode(&bytes[..n]).is_err(), "{n} bytes") }
    // A trailing byte.
    let mut long = bytes.clone();
    long.push(0);
    assert!(decode(&long).unwrap_err().contains("trailing"));
    // A future version, and not a save at all.
    let mut v2 = bytes.clone();
    v2[3] = b':';
    assert!(decode(&v2).unwrap_err().contains("unknown version"));
    assert!(decode(b"FVR8....").is_err());
    // Every single byte flipped: refused or decoded, never a panic; and a
    // decoded result always re-encodes to exactly those bytes.
    for i in 0..bytes.len() {
        let mut x = bytes.clone();
        x[i] ^= 0xff;
        if let Ok(d) = decode(&x) { assert_eq!(encode(&d), x, "byte {i}") }
    }
    // A bad mode tag; an eating hand out of range.
    // magic, count, id, build (7 × i64, a who tag and a plan tag), frame, lean, pos, vel, facing, turn.
    let mode_at = 4 + 4 + 8 + 7 * 8 + 2 + 2 * 8 + 3 * 8 * 2 + 2 * 8 + 8;
    let mut x = bytes.clone();
    assert_eq!(x[mode_at], 4, "the first body's mode tag (climb)");
    x[mode_at] = 15;
    assert!(decode(&x).unwrap_err().contains("bad mode tag"));
    // A search's order with a limb twice, and a move that would overflow.
    let climb = |phase: Phase| { let mut one = Bodies::default(); let mut b = Body::new(1, Build::PERSON, 70 * KG, [0, 0, 0], STORE); b.mode = Mode::Climb(Climbing { phase, ..climbing() }); one.add(b); decode(&encode(&one)) };
    assert!(climb(Phase::Search(climb::Search { order: [0, 1, 2, 2], ..Default::default() })).unwrap_err().contains("search order"));
    assert!(climb(Phase::Move { limb: 0, from: None, to: hold(6), t: 0, dur: [u32::MAX, 1, 1], start: [0; 3], mid: [0; 2], z1: 0 }).unwrap_err().contains("ticks"));
    // A grip more tired than tired out, or with less than nothing.
    for g in [Grip { ma: 0, mf: climb::ONE + 1 }, Grip { ma: -1, mf: 0 }, Grip { ma: climb::ONE, mf: 1 }] {
        let mut one = Bodies::default();
        let mut b = Body::new(1, Build::PERSON, 70 * KG, [0, 0, 0], STORE);
        b.mode = Mode::Climb(Climbing { grip: [Grip::default(), g], ..climbing() });
        one.add(b);
        assert!(decode(&encode(&one)).unwrap_err().contains("a grip of"), "{g:?}");
    }
    // A taking hand out of range: a save of one taking body.
    let mut one = Bodies::default();
    let mut b = Body::new(1, Build::PERSON, 70 * KG, [0, 0, 0], STORE);
    b.mode = Mode::Take(taking());
    one.add(b);
    let mut x = encode(&one);
    assert_eq!(x[mode_at], 7, "the take's mode tag");
    // Who a person is: three tags (0 to 2), no fourth.
    let mut y = x.clone();
    let who_at = 4 + 4 + 8 + 7 * 8;
    assert_eq!(y[who_at], 0, "the reference person's tag");
    y[who_at] = 3;
    assert!(decode(&y).unwrap_err().contains("bad who tag"));
    let hand_at = mode_at + 1 + 3 * 8;
    assert_eq!(x[hand_at], 1, "the taking hand");
    x[hand_at] = 2;
    assert!(decode(&x).unwrap_err().contains("taking hand"));
}

/// (b) The engine's test: mid-scene, checkpoint the world (fv-core) and the
/// bodies (this module); restore both into a second sim; step both on and
/// they stay the same to the bit, tick for tick, books exact.
#[test]
fn a_world_and_its_bodies_restored_from_a_checkpoint_step_the_same() {
    let mut sim = Sim::new(scene(), Sky::NIGHT);
    let mut bodies = bodies();
    let mut last = Vec::new();
    let mut tick = 0u64;
    // Run until the climber is mid-move, the eater mid-bite or bringing its
    // food back, the carrier walking with its load and the walker walking,
    // all at once.
    loop {
        sim.step();
        drive(tick, &mut sim, &mut bodies, &last);
        last = bodies.step(&mut sim);
        check(&sim, &bodies, tick, "original");
        tick += 1;
        if Seen::busy(&bodies) && tick > 25 { break }
        assert!(tick < 400, "never all busy at once");
    }
    let n = tick;
    let world = fv_core::checkpoint::export(&sim);
    let saved = encode(&bodies);
    let mut copy = fv_core::checkpoint::import_with(&world, &fv_rot::subs::local());
    let mut cbodies = decode(&saved).unwrap();
    let mut clast = last.clone();
    assert_eq!(copy.hash(), sim.hash(), "the same world at the save");
    assert_eq!(encode(&cbodies), saved);
    check(&copy, &cbodies, n, "copy");
    eprintln!("saved at tick {n}: world {} bytes, bodies {} bytes ({} bodies)", world.len(), saved.len(), bodies.list.len());
    let mut seen = Seen::default();
    for t in n..n + 160 {
        sim.step();
        drive(t, &mut sim, &mut bodies, &last);
        last = bodies.step(&mut sim);
        copy.step();
        drive(t, &mut copy, &mut cbodies, &clast);
        clast = cbodies.step(&mut copy);
        assert_eq!(clast, last, "outcomes at tick {t}");
        assert_eq!(copy.hash(), sim.hash(), "world hash at tick {t}");
        assert_eq!(encode(&cbodies), encode(&bodies), "bodies at tick {t}");
        check(&sim, &bodies, t, "original");
        check(&copy, &cbodies, t, "copy");
        seen.note(&bodies);
        if matches!(&bodies.list[CARRIER as usize - 1].mode, Mode::Joint(j) if j.stage == Stage::Hold) { seen.carry_hold = true }
    }
    eprintln!("after the save: {seen:?}");
    assert!(seen.walk && seen.climb_move && seen.eat_mid && seen.carrier && seen.carried, "{seen:?}");
}

/// Put in the world, exported, imported and taken out again, at every stage
/// of a busy scene (walking, climbing, taking, eating, hugging, carrying): the
/// loaded one goes on as the saved one does, by its live digest and the
/// world's, and every number of the dead and the next id with it.
#[test]
fn bodies_travel_in_the_worlds_checkpoint() {
    let mut sim = Sim::new(scene(), Sky::NIGHT);
    let mut bs = bodies();
    // What the dead left, and an id not to be given again.
    (bs.next_id, bs.died) = (40, Died { deaths: 3, fat_q: 5, unplaced_q: -7, unplaced_mass: 9 });
    assert_eq!(take(&mut sim).map(|b| b.is_none()), Ok(true), "a world saved without bodies has none");
    let mut last = Vec::new();
    let mut copies: Vec<(u64, Sim, Bodies, Vec<(u64, Outcome)>)> = Vec::new();
    for t in 0..150u64 {
        sim.step();
        drive(t, &mut sim, &mut bs, &last);
        last = bs.step(&mut sim);
        for (at, w, b, l) in copies.iter_mut() {
            w.step();
            drive(t, w, b, l);
            *l = b.step(w);
            assert_eq!((&*l, w.hash(), b.digest()), (&last, sim.hash(), bs.digest()), "saved at {at}, tick {t}");
        }
        // An act cut short: its outcome waits in the bodies for the next step.
        if t == 40 {
            bs.act(WALKER, Act::Stand, &mut sim);
            for (_, w, b, _) in copies.iter_mut() { b.act(WALKER, Act::Stand, w); }
            assert!(!bs.pending.is_empty());
        }
        if [0, 7, 26, 40, 63, 90].contains(&t) {
            let (hash, digest) = (sim.hash(), bs.digest());
            put(&mut sim, &bs);
            assert_ne!(sim.hash(), hash, "they are in the world's hash");
            let bytes = fv_core::checkpoint::export(&sim);
            sim.ext.clear();
            let mut w = fv_core::checkpoint::import_with(&bytes, &fv_rot::subs::local());
            let b = take(&mut w).unwrap().expect("they came with it");
            assert_eq!((w.hash(), b.digest()), (hash, digest), "tick {t}");
            assert!(take(&mut w).unwrap().is_none(), "taken once");
            check(&w, &b, t, "loaded");
            copies.push((t, w, b, last.clone()));
        }
    }
}

/// Worlds with people in them saved by the builds of 24 December 2026, 07:48 UTC (d6507e3, the
/// oldest that loads) and 25 December, 14:12 UTC (c9a4f84, the last before today's layout), 40
/// ticks in, a man and a fox walking and a woman sitting down. They open, and run on as they were: the books
/// exact, the walkers there, the sitter still down. (10 cm cells: they are records.)
#[cfg(not(feature = "cell-5cm"))]
#[test]
fn old_saves_with_people_open_and_run_on() {
    for (from, file) in [('F', &include_bytes!("saves/people-F.save.gz")[..]), ('S', &include_bytes!("saves/people-S.save.gz")[..])] {
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(file), &mut bytes).unwrap();
        // (As the page opens a file of one's own; from another player an old one is refused.)
        let mut sim = fv_core::checkpoint::try_import_local(&bytes).unwrap();
        assert_eq!(&sim.ext[&fv_core::ext_tags::BODIES][..4], format!("FVB{from}").as_bytes());
        let mut b = take(&mut sim).unwrap().expect("people");
        assert_eq!(b.list.iter().map(|b| b.id).collect::<Vec<_>>(), [1, 2, 3]);
        assert!(b.list.iter().all(|b| b.wounds == Default::default() && b.thirst == 0 && b.stumbles == 0 && b.faint == wounds::Faint::No), "in good health");
        assert!(matches!(b.list[0].mode, Mode::Walk { .. }) && matches!(b.list[2].mode, Mode::Walk { .. }));
        let mut said = Vec::new();
        for t in 0..600 {
            check(&sim, &b, t, "an old save");
            b.write_loads(&mut sim.world);
            sim.step();
            said.extend(b.step(&mut sim));
        }
        eprintln!("{from}: {said:?}");
        assert_eq!(said.iter().filter(|o| o.1 == Outcome::Arrived).map(|o| o.0).collect::<std::collections::BTreeSet<_>>(), [1, 3].into());
        assert!(matches!(&b.list[1].mode, Mode::Rest(r) if r.settled() && r.posture == fv_body::wild::Posture::Sit), "{:?}", b.list[1].mode);
        // Saved again, it is of today's kind.
        put(&mut sim, &b);
        assert_eq!(&sim.ext[&fv_core::ext_tags::BODIES][..4], MAGIC);
    }
}

/// Every version between: what it had comes back, and the rest is what a healthy body has.
#[test]
fn every_older_layout_reads_back() {
    let mut sim = Sim::new(scene(), Sky::NIGHT);
    let mut bs = bodies();
    let mut last = Vec::new();
    for t in 0..60u64 { sim.step(); drive(t, &mut sim, &mut bs, &last); last = bs.step(&mut sim) }
    // (One with something of everything that came later.)
    let b = &mut bs.list[0];
    (b.thirst, b.bladder, b.urea, b.urea_owed, b.bleeds, b.unbled) = (1, 2, 3, 4, 5, 6);
    b.wounds.add_break(fv_wounds::Cause::Fall, fv_wounds::Bone::Tibia, false, 7, 500, 65_000);
    (b.faint, b.rise, b.turn, b.light, b.stumbles) = (wounds::Faint::Down, Rise::Asked, 8, 9, 1);
    (b.next, b.toward, b.seen) = (Some(Act::Stand), Some([10, 11]), sight::Seen { sum: 12, ticks: 1, last: 13 });
    (b.gait.went, b.gait.duty_was) = ([14; 4], 15);
    b.dung = [16, 17];
    b.waste = [18, 19];
    b.landed = Some(LANDING);
    b.bone = -777;
    bs.airs = true;
    b.dries = true;
    for v in OLDEST..=MAGIC[3] {
        let old = encode_as(&bs, v);
        assert_eq!(old[3], v);
        let back = decode(&old).unwrap();
        // (Written the same again: nothing it held was lost.)
        assert_eq!(encode_as(&back, v), old, "version {}", v as char);
        for b in &back.list { sound(b).unwrap() }
        assert_eq!(back.airs, v >= b'X');
        // What it hadn't got is a healthy body's, one not told or turning to do anything.
        let new = Body::new(1, Build::PERSON, 70 * KG, [0, 0, 0], STORE);
        for (b, was) in back.list.iter().zip(&bs.list) {
            let had = |from: u8| v >= from;
            // (One switch for them all, from 'I' to 'X', until each had its own.)
            assert_eq!(b.dries, had(b'I') && (!had(b'Y') || was.dries));
            assert_eq!(b.thirst, if had(b'G') { was.thirst } else { 0 });
            assert_eq!((b.bladder, b.urea, b.urea_owed), if had(b'J') { (was.bladder, was.urea, was.urea_owed) } else { (0, 0, 0) });
            assert_eq!((&b.wounds, b.bleeds, b.unbled, b.faint), if had(b'L') { (&was.wounds, was.bleeds, was.unbled, was.faint) } else { (&new.wounds, 0, 0, wounds::Faint::No) });
            assert_eq!((b.gait.went, b.gait.duty_was), if had(b'M') { (was.gait.went, was.gait.duty_was) } else { ([was.gait.step; 4], was.gait.duty) });
            assert_eq!(b.rise, if had(b'N') { was.rise } else { new.rise });
            assert_eq!(b.turn, if had(b'O') { was.turn } else { 0 });
            assert_eq!(&b.next, if had(b'Q') { &was.next } else { &None });
            assert_eq!(b.light, if had(b'R') { was.light } else { new.light });
            assert_eq!(b.toward, if had(b'S') { was.toward } else { None });
            assert_eq!((b.dung, b.waste), if had(b'U') { (was.dung, was.waste) } else { ([0; 2], [0; 2]) });
            assert_eq!((b.seen, b.stumbles), if had(b'T') { (was.seen, was.stumbles) } else { (new.seen, 0) });
            assert_eq!(b.landed, if had(b'W') { was.landed } else if had(b'V') { was.landed.map(|l| land::Landing { wall: false, ..l }) } else { None });
            assert_eq!(b.bone, if had(b'W') { was.bone } else { bone::draw(0, was.id) });
        }
        for n in [0, 5, old.len() / 2, old.len() - 1] { assert!(decode(&old[..n]).is_err(), "version {} cut at {n}", v as char) }
        let mut more = old.clone();
        more.push(0);
        assert!(decode(&more).unwrap_err().contains("trailing"));
    }
    assert!(decode(b"FVBE\0\0\0\0").unwrap_err().contains("unknown version"));
}

/// Numbers no body could have are refused when a world is loaded: lengths of time, counts,
/// divisors, less than nothing of something.
#[test]
fn a_body_that_could_not_be_is_refused() {
    let mut sim = Sim::new(scene(), Sky::NIGHT);
    let deer = || Body::new(1, Build::DEER, 25 * KG, [DM, DM, DM], STORE);
    let man = || Body::new(1, Build::MAN, Build::MAN.mass, [DM, DM, DM], STORE);
    let quad = |f: fn(&mut Quad)| { let mut b = deer(); if let Plan::Quadruped(q) = &mut b.build.plan { f(q) } b };
    let down = |at: [i64; 3], was: [i64; 3], t: u32| Mode::Collapse(fv_body::collapse::Collapse { t, still: t, at: [at; fv_body::collapse::JOINTS], was: [was; fv_body::collapse::JOINTS], from: [was; fv_body::collapse::JOINTS] });
    let bad: Vec<(&str, Body)> = vec![
        ("a leg", Body { build: Build { leg: 0, ..Build::MAN }, ..man() }),
        ("a build's mass", Body { build: Build { mass: 0, ..Build::MAN }, ..man() }),
        ("a count of gaits", quad(|q| q.ladder.n = 0)),
        ("a count of gaits", quad(|q| q.ladder.n = 200)),
        ("a duty", quad(|q| q.ladder.rungs[0].duty = [0, 0])),
        ("a time to lie", Body { mode: Mode::Lie { ticks: u32::MAX }, ..man() }),
        ("a pace", Body { mode: Mode::Walk { goal: [0, 0], speed: i64::MAX }, ..man() }),
        ("a place", Body { pos: [i64::MAX, 0, 0], ..man() }),
        ("a stomach", Body { stomach_mass: -1, ..man() }),
        ("dung", Body { dung: [0, -1], ..deer() }),
        ("waste", Body { waste: [-1, 0], ..deer() }),
        ("a time to graze", Body { mode: Mode::Graze(fv_body::graze::Grazing { cell: [1; 3], want: 1, dry: 0, mass: 0, energy: 0, t: u32::MAX, stage: fv_body::drink::Stage::Drink }), ..deer() }),
        ("a wish to eat", Body { next: Some(Act::Graze { cell: [1; 3], dry: -1 }), ..deer() }),
        ("a place in a stride", { let mut b = deer(); b.gait.cycle = i64::MIN; b }),
        ("a person's leg", Body { build: Build { leg: 200_000, ..Build::MAN }, ..man() }),
        ("harm", Body { harm: u32::MAX, ..man() }),
        ("a bone's strength", Body { bone: i32::MIN, ..man() }),
        ("a landing", Body { landed: Some(land::Landing { force: -1, ..LANDING }), ..man() }),
        ("a landing's time", Body { landed: Some(land::Landing { tick: u64::MAX, ..LANDING }), ..man() }),
        ("how long a landing lasts", Body { landed: Some(land::Landing { until: 1 << 61, ..LANDING }), ..man() }),
        ("how long a landing lasts", Body { landed: Some(land::Landing { until: 0, ..LANDING }), ..man() }),
        ("where it landed", Body { landed: Some(land::Landing { cell: [0, i64::MIN, 0], ..LANDING }), ..man() }),
        ("an id", Body { id: u64::MAX, ..man() }),
        ("holds on to itself", Body { mode: Mode::Joint(Joint { partner: 1, anchor: [0; 3], from: [0; 3], goal: None, rise: 0, speed: 0, ..joint() }), ..man() }),
        ("a joint's speed", Body { mode: down([DM + 20_000_000, DM, DM], [DM; 3], 0), ..man() }),
        ("a joint's way", Body { mode: down([DM + 900_000_000, DM, DM], [DM + 900_000_000, DM, DM], 0), ..man() }),
        ("outside the world", Body { pos: [-20 * DM, DM, DM], ..man() }),
    ];
    // Someone who has lain where they fell for five days is let in.
    let mut one = Bodies::default();
    one.add(Body { mode: down([DM; 3], [DM; 3], 5 * 24 * 72_000), ..man() });
    put(&mut sim, &one);
    assert!(take(&mut sim).unwrap().is_some());
    // Two of the same id; blood spilt past the world's edge.
    let mut two = Bodies::default();
    two.list = vec![man(), man()];
    put(&mut sim, &two);
    assert!(take(&mut sim).unwrap_err().contains("two bodies with the id"));
    let mut spilt = Bodies::default();
    spilt.bloodied = vec![fv_body::bleed::Soaked { at: [0, 1 << 40, 0], volatile: 1, mass: 1 }];
    put(&mut sim, &spilt);
    assert!(take(&mut sim).unwrap_err().contains("outside the world"));
    for (what, b) in bad {
        assert!(sound(&deer()).is_ok() && sound(&man()).is_ok());
        let mut one = Bodies::default();
        one.add(b);
        put(&mut sim, &one);
        let e = take(&mut sim).unwrap_err();
        // (A count of gaits is refused as it is read.)
        assert!(e.contains(what) || what == "a count of gaits", "{what}: {e}");
    }
}

/// A climber whose hold is on the world's own floor (as one is who starts from it), or, in a
/// damaged save, anywhere outside: the world runs on.
#[test]
fn a_hold_outside_the_world_is_not_looked_up_in_it() {
    let far = |cell: [i64; 3], face: u8| Hold { cell, face, at: cell.map(|v| v * CELL), desc: climb::descriptor(&scene(), cell, face) };
    for cell in [[3, 3, -1], [-5, 3, 2], [3, 1 << 20, 2]] { for face in 0..5u8 {
        let mut sim = Sim::new(scene(), Sky::NIGHT);
        let mut bs = Bodies::default();
        let h = far(cell, face);
        for phase in [Phase::Idle { wait: 0 }, Phase::Move { limb: 0, from: Some(h), to: h, t: 0, dur: [5, 5, 5], start: [0; 3], mid: [0; 2], z1: 0 },
                      Phase::Search(climb::Search { order: [3, 2, 1, 0], at: climb::At { limb: 1, place: [0, 0], holds: Some(vec![h]) }, ways: vec![climb::Way { strain: 1, limb: 0, to: h, dur: [1, 2, 3], mid: [0; 2], z1: 0 }], ..Default::default() })] {
            let mut b = Body::new(bs.list.len() as u64 + 1, Build::PERSON, 70 * KG, [3 * DM, 3 * DM, 4 * DM], STORE);
            b.mode = Mode::Climb(Climbing { goal: [0, 0, 0], into: [1, 0], limbs: [Some(h); 4], phase, load: [0; 4], hand_force: [0; 2], rem_up: 0, rem_down: 0, best_z: 0, floor_z: 4 * DM, stuck: false, broken: vec![], tabu: vec![], felt: vec![], last: None, ..climbing() });
            bs.add(b);
        }
        put(&mut sim, &bs);
        let Ok(Some(mut bs)) = take(&mut sim) else { panic!("{cell:?} {face}: refused") };
        for _ in 0..3 { bs.write_loads(&mut sim.world); sim.step(); bs.step(&mut sim); }
    } }
}

/// Each field a body has changes the digest, those a person never uses too.
#[test]
fn the_digest_sees_every_field() {
    let mut bs = Bodies::default();
    bs.add(Body::new(1, Build::PERSON, 70 * KG, [1, 2, 3], STORE));
    let mut seen = vec![bs.digest()];
    assert_eq!(bs.clone().digest(), seen[0]);
    let mut with = |f: &dyn Fn(&mut Bodies)| { let mut c = bs.clone(); f(&mut c); let d = c.digest(); assert!(!seen.contains(&d)); seen.push(d) };
    let p = Some(Plant { cell: [1, 2, 3], at: [4, 5, 6] });
    with(&|b| b.next_id += 1);
    with(&|b| b.list[0].dries = true);
    with(&|b| b.eyes = true);
    with(&|b| b.airs = true);
    with(&|b| b.list[0].light = 0);
    with(&|b| b.list[0].seen.ticks = 1);
    with(&|b| b.list[0].stumbles = 1);
    with(&|b| b.list[0].toward = Some([0, 1000]));
    with(&|b| b.list[0].thirst = 1);
    with(&|b| b.list[0].bladder = 1);
    with(&|b| b.list[0].urea = 1);
    with(&|b| b.list[0].bleeds = 1);
    with(&|b| b.list[0].unbled = 1);
    with(&|b| b.list[0].rise = Rise::Chosen);
    with(&|b| b.list[0].turn = -1);
    with(&|b| b.list[0].next = Some(Act::Stand));
    with(&|b| b.list[0].next = Some(Act::Eat { hand: 1 }));
    with(&|b| b.list[0].faint = wounds::Faint::Down);
    with(&|b| b.list[0].wounds.lost_ul = 1);
    with(&|b| b.list[0].urea_owed = 1);
    with(&|b| b.bloodied.push(bleed::Soaked { at: [1, 2, 3], volatile: 4, mass: 5 }));
    with(&|b| b.wetted.push(urine::Wetted { at: [1, 2, 3], water: 4, urea: 5 }));
    with(&|b| b.loads.push(([1, 2, 3], 4)));
    with(&|b| b.pending.push((1, Outcome::Up)));
    with(&|b| b.died.deaths = 1);
    with(&|b| b.died.unplaced_q = -1);
    with(&|b| b.soaked_q = 1);
    with(&|b| b.pours = 1);
    with(&|b| b.list[0].fore[1] = p);
    with(&|b| b.list[0].feet[1] = p);
    with(&|b| b.list[0].gait.step = 1);
    with(&|b| b.list[0].gait.went[3] = 1);
    with(&|b| b.list[0].gait.duty_was = 1);
    with(&|b| b.list[0].gait.cycle = 1);
    with(&|b| b.list[0].vel[2] = -1);
    with(&|b| b.list[0].swing = 1);
    with(&|b| b.list[0].heat += 1);
    with(&|b| b.list[0].heat += 1 << 64);
    with(&|b| b.list[0].gut_ash = 1);
    with(&|b| b.list[0].dung = [1, 0]);
    with(&|b| b.list[0].dung = [0, 1]);
    with(&|b| b.list[0].waste = [1, 0]);
    with(&|b| b.list[0].waste = [0, 1]);
    with(&|b| b.list[0].next = Some(Act::Graze { cell: [1, 2, 3], dry: 4 }));
    with(&|b| b.list[0].absorbed_q = 1);
    with(&|b| b.list[0].asleep = true);
    with(&|b| b.list[0].bone += 1);
    with(&|b| b.list[0].landed = Some(LANDING));
    with(&|b| b.list[0].landed = Some(land::Landing { wall: false, ..LANDING }));
    with(&|b| b.list[0].landed = Some(land::Landing { force: 7, ..LANDING }));
    with(&|b| b.list[0].build.fat += 1);
    with(&|b| b.list[0].mode = Mode::Joint(joint()));
    with(&|b| b.list[0].mode = Mode::Climb(climbing()));
    with(&|b| b.list[0].hands[1] = Some(Held { substance: 3, solid: [1, 2, 3], water: 4, energy: 5 }));
}

/// What isn't ours is refused and left where it is, never a panic.
#[test]
fn a_bad_slot_is_refused() {
    let mut sim = Sim::new(scene(), Sky::NIGHT);
    let mut bs = bodies();
    let tag = fv_core::ext_tags::BODIES;
    for bad in [vec![], b"FVB".to_vec(), b"FVMA\0\0\0\0".to_vec(), { let mut b = encode(&bs); b.pop(); b }, { let mut b = encode(&bs); b[3] = b'~'; b }] {
        sim.ext.insert(tag, bad.clone());
        assert!(take(&mut sim).is_err());
        assert_eq!(sim.ext.get(&tag), Some(&bad));
    }
    bs.list[0].hands[0] = Some(Held { substance: 250, solid: [1, 2, 3], water: 4, energy: 5 });
    put(&mut sim, &bs);
    assert!(take(&mut sim).unwrap_err().contains("substance 250"));
    // Urine or blood waiting for rot in a cell outside the world (rot reads
    // that cell): refused, saying where. In the world, it reads.
    let mut bs = bodies();
    let (nx, nz) = (sim.world.nx as i64, sim.world.nz as i64);
    for (at, ok) in [([0, 0, 0], true), ([nx - 1, 0, nz - 1], true), ([nx, 0, 0], false), ([0, -1, 0], false), ([0, 0, nz], false)] {
        bs.wetted = vec![fv_body::urine::Wetted { at, water: 1, urea: 1 }];
        bs.bloodied = Vec::new();
        put(&mut sim, &bs);
        match take(&mut sim) { Ok(_) => assert!(ok, "urine at {at:?} read"), Err(e) => assert!(!ok && e.contains("urine in cell"), "{at:?}: {e}") }
        bs.wetted = Vec::new();
        bs.bloodied = vec![fv_body::bleed::Soaked { at, volatile: 1, mass: 1 }];
        put(&mut sim, &bs);
        match take(&mut sim) { Ok(_) => assert!(ok, "blood at {at:?} read"), Err(e) => assert!(!ok && e.contains("blood in cell"), "{at:?}: {e}") }
        sim.ext.clear();
    }
}
