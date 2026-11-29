//! Round 2, stage 4: procedures and plans. The world rules first (frozen), then procedures and
//! their cost, roles competing, approach planning, the main comparison and the betrayal, and
//! determinism. `--nocapture` prints the numbers; the per-valley data and the note's full tables
//! come from `cargo run --release --example stage4_study -- 300`.
//! `cargo test --release --test procedures -- --nocapture`

use fv_mind_lab::hunt::approach::{self, Belief, Method};
use fv_mind_lab::hunt::procs::LEFT_THIRST;
use fv_mind_lab::hunt::rules;
use fv_mind_lab::hunt::runs::{BCase, Lean, BETRAY_TICKS, HUNT_TICKS};
use fv_mind_lab::hunt::runs4::*;
use fv_mind_lab::people::world::{occludes, Event};

const N: u64 = 200;

#[test]
fn the_world_rules_are_frozen() {
    let f = rules::fingerprint();
    println!("rules fingerprint {f:#018x}");
    assert_eq!(f, rules::FROZEN, "a hunting world rule changed: rerun every comparison and say so in the note");
    // Line of sight: a rock between blocks; beside the line it doesn't; on an end it doesn't.
    assert!(occludes(0, 0, 10, 0, 5, 0) && occludes(0, 0, 10, 0, 9, 1));
    assert!(!occludes(0, 0, 10, 0, 5, 2) && !occludes(0, 0, 10, 0, 10, 0) && !occludes(0, 0, 10, 0, 12, 0));
    // Applied on the hunt's world, and only there.
    let v = build4(&Case4::new(1, 1, Arm::Alone, false));
    assert!(v.w.los && v.w.cover);
    let mut c = Case4::new(1, 1, Arm::Alone, false); c.rules = false;
    assert!(!build4(&c).w.los);
}

#[test]
fn planning_reads_only_beliefs_and_has_a_cost_ceiling() {
    // A watcher between start and goal, a believed rock beside the way: the plan goes round.
    let b = Belief { watchers: vec![(30, 20, 2)], blockers: vec![(30, 26)], grid: (64, 40) };
    let calm = approach::plan((10, 20), (50, 20), &b, 0, 355);
    println!("calm: {:?} route {:?} fuel {} of bound {} (ceiling {})", calm.method, calm.route, calm.fuel, calm.bound, calm.ceiling);
    assert_eq!(calm.method, Method::Around);
    assert!(calm.fuel <= calm.bound, "the bound covers the cost");
    assert!(calm.route.iter().all(|&(x, y)| (x - 30) * (x - 30) + (y - 20) * (y - 20) > 13 * 13 || occludes(30, 20, x, y, 30, 26)), "the route keeps out of the believed view");
    // The same problem with no watcher in the way: straight there.
    assert_eq!(approach::plan((10, 20), (50, 20), &Belief { watchers: vec![(30, 38, 0)], blockers: vec![], grid: (64, 40) }, 0, 355).method, Method::Direct);
    // A stressed, reactive mind can't afford it, and goes straight.
    let r = approach::plan((10, 20), (50, 20), &b, 1000, 880);
    println!("stressed: {:?} bound {} ceiling {}", r.method, r.bound, r.ceiling);
    assert_eq!(r.method, Method::Refused);
    assert_eq!(r.route, vec![(50, 20)]);
    // (Review: the first version never stepped the world.) A hunter's belief is its own mind's:
    // move the deer out of everyone's sight and run the valley; the belief of where the deer is
    // stays where the hunter last saw it, not where the deer is.
    let mut v = build4(&Case4::new(4, 1, Arm::Alone, true));
    let hp = v.folk[1].hunt.as_ref().unwrap().plan.clone().unwrap();
    let before = v.folk[1].belief(&hp);
    v.w.deer[0].x = 62; v.w.deer[0].y = 38; v.w.deer[0].px = 62; v.w.deer[0].py = 38;
    let order: Vec<usize> = (0..4).collect();
    for _ in 0..3 { v.step(1, &order); }
    let seen = v.w.people.iter().any(|p| (p.x - 62).abs().max((p.y - 38).abs()) <= 10);
    assert!(!seen);
    assert_eq!(v.folk[1].belief(&hp).watchers, before.watchers, "planning knows only what the mind believes");
}

#[test]
fn procedures_run_between_thinks_and_steering_costs_more_at_equal_behaviour() {
    let (mut idle, mut same, mut fuel) = (0u64, 0u32, [0u64; 2]);
    for seed in 1..=40 {
        let mut c = Case4::new(seed, 1, Arm::Alone, false); c.every = 4;
        idle += hunt4(&c).1.idle_ticks as u64;
        let f = hunt4(&Case4::new(seed, 1, Arm::Planned, true)).1;
        let mut c = Case4::new(seed, 1, Arm::Planned, true); c.steer = 1;
        let s = hunt4(&c).1;
        if f.trace_hash == s.trace_hash { same += 1; }
        fuel[0] += f.plan_fuel; fuel[1] += s.plan_fuel + s.steer_fuel;
    }
    println!("thinking every 4: procedure ticks between thinks {idle} over 40 lone hunts; follow vs steer: same behaviour {same}/40, planning fuel {} vs {}", fuel[0], fuel[1]);
    assert!(idle > 0, "at a slow rate the procedure runs on the ticks between thinks");
    assert_eq!(same, 40, "steering in the shadow behaves exactly as following");
    assert!(fuel[1] > 10 * fuel[0], "steering every step costs much more planning than following a plan");
}

#[test]
fn roles_compete_thirst_wins_and_temperament_shows_in_the_mind() {
    // Staged thirst: Bryn made very thirsty at tick 12 (round 1: it left its role 1 time in 11).
    let (mut joined, mut left, mut left0) = (0, 0, 0);
    for seed in 1..=N {
        for (dose, l) in [(950, &mut left), (0, &mut left0)] {
            let evs = if dose > 0 { vec![(12, Event::SetThirst { who: 1, v: dose })] } else { vec![] };
            let (_, _, v) = hunt4_ev(&Case4::new(seed, 1, Arm::Planned, true), &evs);
            let h = v.folk[1].hunt.as_ref().unwrap();
            if !h.log.decisions.iter().any(|d| d.2) { continue; }
            if dose > 0 { joined += 1; }
            if h.s4.as_ref().unwrap().log.left.iter().any(|x| x.1 == LEFT_THIRST && x.0 >= 12) { *l += 1; }
        }
    }
    println!("Bryn very thirsty at tick 12: of {joined} hunts it joined, it left its role for water in {left} (not thirsty: {left0})");
    assert!(left * 3 > joined, "thirst wins often (round 1: 1 in 11)");
    assert!(left > 10 * left0.max(1), "and because of thirst");
    // Temperament: reactive minds are more stressed during hunts (in the mind); outcomes are printed.
    let mut stress = [0u64; 3];
    let mut caught = [0u32; 3];
    for seed in 1..=60 { for set in 0..3 { let (o, x, _) = hunt4(&Case4::new(seed, set, Arm::Alone, false)); stress[set] += x.stress_sum / x.person_ticks.max(1) as u64; caught[set] += o.caught.is_some() as u32; } }
    println!("alone, 60 valleys: mean stress calm/seeded/reactive {stress:?} (summed per hunt), caught {caught:?}");
    assert!(stress[2] > stress[0], "a reactive hunter is more stressed than a calm one");
}

#[test]
fn the_main_comparison_planned_against_alone() {
    let (mut p, mut a, mut po, mut ao) = (0, 0, 0, 0);
    for seed in 1..=N {
        let cp = hunt4(&Case4::new(seed, 1, Arm::Planned, true)).0.caught.is_some();
        let ca = hunt4(&Case4::new(seed, 1, Arm::Alone, false)).0.caught.is_some();
        p += cp as u32; a += ca as u32;
        if cp && !ca { po += 1; } if ca && !cp { ao += 1; }
    }
    let pv = sign_test(po, ao);
    println!("{N} valleys: planned (with approach planning) caught {p}, alone {a}; only planned {po}, only alone {ao}; sign test p = {pv:.4}");
    // The stage's pass would be p > a. Measured: it fails (the note says why). The assertion
    // holds the measured claim, so a change that reverses it is noticed.
    assert!(p < a && pv < 0.05, "measured: planned hunts catch less often than the same people alone");
}

#[test]
fn the_betrayal_with_route_planning() {
    let (mut dee, mut grp, mut first_dee_side, mut innocent_blamed, mut verdicts_nobody) = (0, 0, 0, 0, 0);
    for seed in 1..=16 { for set in 0..3 {
        let (o, x, _) = betrayal4(&BCase::new(seed, set, Lean::Cai), true);
        dee += o.dee_struck; grp += o.group_struck;
        if x.first_blow_by_dee_side == Some(true) { first_dee_side += 1; }
        let (o2, x2, _) = betrayal4(&BCase::new(seed, set, Lean::Nobody), true);
        innocent_blamed += x2.breach_beliefs.len();
        verdicts_nobody += o2.verdicts.iter().filter(|v| v.1.is_some()).count();
    } }
    println!("48 runs, Cai tells, route planning: blows on Dee {dee}, on the group {grp}; Dee's side struck first in {first_dee_side}");
    println!("48 runs, nobody tells: breaches that became beliefs about members {innocent_blamed}; verdicts of betrayal {verdicts_nobody}");
    assert!(innocent_blamed > 0, "innocent breaches still leave beliefs (9.9)");
    assert!(dee > grp, "measured: the counter-plan still doesn't turn the ambush round");
}

#[test]
fn stage4_is_deterministic() {
    let a = fv_mind_lab::hashes::stage4_runs(1);
    for (n, h) in &a { println!("{h:#018x}  {n}"); }
    assert_eq!(a, fv_mind_lab::hashes::stage4_runs(4), "the same on 4 threads");
    assert_eq!(a.iter().map(|x| x.1).collect::<Vec<_>>(), PINNED, "a pinned hash moved: behaviour changed");
    let orders: [Vec<usize>; 3] = [vec![0, 1, 2, 3], vec![3, 2, 1, 0], vec![2, 0, 3, 1]];
    let mut slow = Case4::new(7, 2, Arm::Planned, true); slow.every = 4;
    let r = (drive4(&Case4::new(7, 1, Arm::Planned, true), 1, &orders[0], 120), drive4(&slow, 1, &orders[0], 120), drive_betrayal4(&BCase::new(9, 2, Lean::Bryn), 1, &orders[0], 120));
    for t in [1, 2, 4, 8] { for o in &orders {
        assert_eq!(drive4(&Case4::new(7, 1, Arm::Planned, true), t, o, 120), r.0, "planned hunt, {t} threads, order {o:?}");
        assert_eq!(drive4(&slow, t, o, 120), r.1, "every 4, {t} threads, order {o:?}");
        assert_eq!(drive_betrayal4(&BCase::new(9, 2, Lean::Bryn), t, o, 120), r.2, "betrayal, {t} threads, order {o:?}");
    } }
    // Not blind: routes on or off, steering, the rules, one unit of trust.
    let base = drive4(&Case4::new(2, 1, Arm::Planned, true), 1, &orders[0], HUNT_TICKS / 2);
    let mut c = Case4::new(2, 1, Arm::Planned, true); c.rules = false;
    for (what, h) in [("routes", drive4(&Case4::new(2, 1, Arm::Planned, false), 1, &orders[0], HUNT_TICKS / 2)), ("rules", drive4(&c, 1, &orders[0], HUNT_TICKS / 2)), ("set", drive4(&Case4::new(2, 0, Arm::Planned, true), 1, &orders[0], HUNT_TICKS / 2))] {
        assert_ne!(h, base, "{what} must move the hash");
    }
    let _ = BETRAY_TICKS;
}

/// Pinned when stage 4 was written; re-pinned after review (the stalker goal fix). Native and
/// wasm32 agree (`tests/determinism.rs`).
const PINNED: [u64; 4] = [0x7f0ca8f390d382cf, 0xa361bd7f54515e3b, 0x1f2e385cf79796e7, 0xd78b4d86710980e1];
