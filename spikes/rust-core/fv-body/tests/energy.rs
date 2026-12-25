//! Constrained total energy expenditure ("tee9", `fv_body::tee`): a
//! person's day, booked exactly every tick, against mind-lab's reference
//! scene (8 h asleep with N = 0, 16 h awake with N = 750 ‰ BMR):
//!
//! | scene                 | BMR MJ | A MJ | N' MJ | TEE MJ | × BMR |
//! |-----------------------|--------|------|-------|--------|-------|
//! | (i) rest              | 6.64   | 0    | 3.32  | 9.97   | 1.50  |
//! | (ii) 2 h walk         | 6.64   | 1.33 | 3.32  | 11.30  | 1.70  |
//! | (iii) 6 h walk + 15 kg| 6.64   | 5.29 | 2.31  | 14.24  | 2.14  |
//!
//! fv-body (these tests, steady state, 1.4 m/s on 30 m legs):
//!
//! | scene                 | BMR MJ | A MJ | N' MJ | TEE MJ | × BMR |
//! |-----------------------|--------|------|-------|--------|-------|
//! | (i) rest, 24 h awake  | 6.644  | 0    | 4.983 | 11.627 | 1.750 |
//! | (i) rest, 8 h asleep  | 6.644  | 0    | 3.322 | 9.966  | 1.500 |
//! | (ii) 2 h walk         | 6.644  | 1.785| 3.322 | 11.752 | 1.769 |
//! | (iii) 6 h walk + 15 kg| 6.644  | 6.503| 1.769 | 14.917 | 2.245 |
//!
//! BMR and N' match mind-lab exactly in (i) and (ii). A differs: walking
//! here is Minetti's 2.5 J/kg/m at 0 % (≈ 245 W at 1.4 m/s, plus ≈ 3 W
//! for getting up to speed after each turn) against mind-lab's ≈ 185 W,
//! and a load costs through Minetti on the whole moving mass (85 kg:
//! ≈ 300 W) against mind-lab's flat +60 W.
//!
//! Long scenes run without stepping the world (no `Sim::step`; the tick is
//! advanced by hand so heat still leaves every second, booked): only the
//! bodies' step, on a strip of flat ground.

use fv_body::body::*;
use fv_body::tee::*;
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::world::World;

const KG: i64 = 1_000_000_000;
const DAY: u64 = TEE_TICKS as u64;
const HOUR: u64 = 3600 * 20;
/// 100 MJ in store: days of food.
const STORE_UJ: i64 = 100_000_000_000_000;
/// The track: from x cell 2 to 302 and back (30 m legs).
const X0: i64 = 2 * CELL + CELL / 2;
const X1: i64 = 302 * CELL + CELL / 2;
const Y: i64 = 4 * CELL + CELL / 2;
const SPEED: i64 = mm_s(1_400);

fn world() -> Sim {
    let mut w = World::new(320, 8, 24, 7, celsius(15));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    for z in 0..2 { for y in 0..8 { for x in 0..320 { w.set(x, y, z, stone) } } }
    Sim::new(w, Sky::NIGHT)
}

fn person(load_kg: i64) -> Bodies {
    let mut b = Body::new(1, Build::PERSON, 70 * KG, [X0, Y, 2 * CELL], STORE_UJ);
    if load_kg > 0 { b.hands[0] = Some(Held { substance: STONE, solid: [0, 0, load_kg * KG], water: 0, energy: 0 }) }
    b.start_energy = b.energy();
    b.start_mass = b.mass();
    let mut bodies = Bodies::default();
    bodies.add(b);
    bodies
}

/// One day's spending, q.
#[derive(Default, Debug, Clone, Copy)]
struct Day { bmr: i128, n: i128, n_full: i128, a: i128, abar_max: i128, abar_min: i128, cut_ticks: u64 }
impl Day {
    fn tee(&self) -> i128 { self.bmr + self.n + self.a }
}

fn mj(q: i128) -> f64 { joules(q) / 1e6 }

/// Run `days` days: asleep the first `sleep` hours of each, walking
/// `walk` hours from hour `sleep` on, standing the rest. Checks every
/// tick that the body pays exactly BMR + N' + A, that its books close,
/// that Ā follows `S += A − ⌊S/N⌋` to the q, and the world's books every
/// hour. Returns each day's spending.
fn run(sim: &mut Sim, bodies: &mut Bodies, days: u64, sleep: u64, walk: u64, mut each_day: impl FnMut(u64, &Day, &mut Bodies)) -> Vec<Day> {
    let mut out = Vec::new();
    let mut s_expect = bodies.list[0].active_sum;
    for day in 0..days {
        let mut d = Day { abar_min: i128::MAX, ..Day::default() };
        for t in 0..DAY {
            let hour = t / HOUR;
            let should_walk = hour >= sleep && hour < sleep + walk;
            {
                let b = &mut bodies.list[0];
                b.asleep = hour < sleep;
            }
            let walking = matches!(bodies.list[0].mode, Mode::Walk { .. });
            if should_walk && !walking {
                let goal = if bodies.list[0].pos[0] < (X0 + X1) / 2 { X1 } else { X0 };
                assert_eq!(bodies.act(1, Act::WalkTo { goal: [goal, Y], speed: SPEED }, sim), None);
            }
            // (He brakes first: `Body::next`.)
            if !should_walk && walking && bodies.list[0].next.is_none() {
                assert!(matches!(bodies.act(1, Act::Stand, sim), None | Some(Outcome::Stopped)));
            }
            // What the step will take for resting, from the state before it.
            let b = &bodies.list[0];
            let (bmr, n, n_full) = (bmr_q(b), n_q(b), n_full_q(b));
            let abar = abar_q(b);
            let store0 = b.store;
            sim.world.tick += 1;
            let outs = bodies.step(sim);
            for (_, o) in &outs { assert!(matches!(o, Outcome::Arrived | Outcome::Interrupted | Outcome::Stopped), "{o:?}") }
            let b = &bodies.list[0];
            let a = store0 - bmr - n - b.store;
            assert!(a >= 0, "day {day} tick {t}: negative activity {a}");
            assert_eq!(b.starving, 0);
            s_expect += a - s_expect / TEE_TICKS;
            assert_eq!(b.active_sum, s_expect, "day {day} tick {t}: Ā's sum");
            assert_eq!((b.gap(), b.first_impossible()), ((0, 0), None), "day {day} tick {t}: body books");
            if t % HOUR == 0 { assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books day {day} tick {t}") }
            d.bmr += bmr;
            d.n += n;
            d.n_full += n_full;
            d.a += a;
            d.abar_max = d.abar_max.max(abar);
            d.abar_min = d.abar_min.min(abar);
            if n < n_full { d.cut_ticks += 1 }
        }
        each_day(day, &d, bodies);
        s_expect = bodies.list[0].active_sum;
        out.push(d);
    }
    out
}

fn report(name: &str, d: &Day) {
    let b = d.bmr;
    eprintln!(
        "{name}: BMR {:.3} MJ  A {:.3}  N' {:.3} (of {:.3})  TEE {:.3} MJ = {:.3}× BMR  Ā {:.1}–{:.1} W (A0 {:.1} W)  N cut {} ticks",
        mj(d.bmr), mj(d.a), mj(d.n), mj(d.n_full), mj(d.tee()), d.tee() as f64 / b as f64,
        mw(d.abar_min) as f64 / 1e3, mw(d.abar_max) as f64 / 1e3, mw(henry_q(70 * KG) * A0_PERMILLE / 1000) as f64 / 1e3, d.cut_ticks,
    );
}

/// Henry 2005 for the reference man is exactly mind-lab's 76.9 W; N 57.675 W.
#[test]
fn the_reference_man_s_bmr_is_76_9_watts() {
    let b = Body::new(1, Build::PERSON, 70 * KG, [0; 3], 0);
    assert_eq!(bmr_q(&b), 76_900 * Q_PER_MW_TICK);
    assert_eq!(n_full_q(&b) * 1000, 750 * 76_900 * Q_PER_MW_TICK);
    assert_eq!(resting_q(&b), (76_900 + 57_675) * Q_PER_MW_TICK);
    // 1 587 kcal/day = 6.64 MJ/day.
    assert!((mj(bmr_q(&b) * TEE_TICKS) - 6.644).abs() < 0.001);
    // Henry by mass: 60 kg 1 445 kcal/day, 80 kg 1 729 (scaled by 76.9/76.85).
    let w = |kg: i64| mw(henry_q(kg * KG)) as f64 / 1e3;
    let henry_w = |kg: f64| (14.2 * kg + 593.0) * 4184.0 / 86400.0 * 76.9 / (1587.0 * 4184.0 / 86400.0);
    for kg in [50, 60, 80, 90] { assert!((w(kg) - henry_w(kg as f64)).abs() < 0.002, "{kg} kg: {} vs {}", w(kg), henry_w(kg as f64)) }
    // A quadruped keeps Kleiber, and pays no N.
    let deer = Body::new(2, Build::DEER, 25 * KG, [0; 3], 0);
    assert_eq!(resting_q(&deer), deer.basal_q());
    assert_eq!(n_full_q(&deer), 0);
}

/// The constraint by hand: N uncut up to A0 = ½ BMR, cut 80 % of N per BMR
/// of activity above that, gone at A0 + 1.25 BMR.
#[test]
fn n_is_cut_above_a0() {
    let mut b = Body::new(1, Build::PERSON, 70 * KG, [0; 3], 0);
    let bmr = bmr_q(&b);
    let at = |b: &mut Body, abar_mw: i128| { b.active_sum = steady_sum(abar_mw * Q_PER_MW_TICK); n_factor_permille(b) };
    assert_eq!(at(&mut b, 0), 1000);
    assert_eq!(at(&mut b, 38_450), 1000);
    assert_eq!(at(&mut b, 38_450 + 76_900 / 4), 800);
    assert_eq!(at(&mut b, 38_450 + 76_900), 200);
    assert_eq!(at(&mut b, 38_450 + 76_900 * 5 / 4), 0);
    assert_eq!(at(&mut b, 1_000_000), 0);
    b.active_sum = steady_sum(bmr);
    assert_eq!(n_q(&b), n_full_q(&b) * 600 / 1000);
    b.asleep = true;
    assert_eq!((n_q(&b), resting_q(&b)), (0, bmr));
}

/// (i) A rest day, standing: awake all 24 h (fv-body has no sleep) is
/// exactly 1.75 × BMR; with 8 h asleep (N = 0) exactly 1.50 × BMR =
/// 9.97 MJ, mind-lab's reference row.
#[test]
fn a_rest_day_is_1_75_bmr_awake_and_1_50_bmr_with_8_hours_asleep() {
    let bmr_day = henry_q(70 * KG) * TEE_TICKS;
    for (sleep, permille) in [(0, 1750), (8, 1500)] {
        let mut sim = world();
        let mut bodies = person(0);
        let d = run(&mut sim, &mut bodies, 1, sleep, 0, |_, _, _| {})[0];
        report(&format!("(i) rest, {sleep} h asleep"), &d);
        assert_eq!(d.a, 0);
        // Unfed, they are 0.4 % lighter by the end, and pay for the weight
        // they have: over the day, its middle.
        let want = henry_q((70 * KG + bodies.list[0].frame) / 2) * TEE_TICKS;
        assert!(want < bmr_day);
        assert!((d.bmr - want).abs() * 100_000 < 30 * bmr_day, "{} of {} MJ", mj(d.bmr), mj(want));
        // (Heavier early in the day, asleep, than late.)
        assert!((d.tee() * 1000 - d.bmr * permille).abs() < d.bmr / 2, "{} of {} MJ", mj(d.tee()), mj(d.bmr));
    }
    // 9.97 MJ/day.
    assert!((mj(bmr_day * 3 / 2) - 9.966).abs() < 0.001);
}

/// Walk `walk` hours a day carrying `load` kg until steady: one day from
/// rest, then Ā set to that day's mean (near the periodic steady state),
/// then five more days (Ā's error falls by e each day); the last is
/// reported and must match the one before within 0.05 %, but for the fat
/// breathed out: they are unfed, and pay for the weight they still have.
fn steady(walk: u64, load: i64) -> Day {
    let mut sim = world();
    let mut bodies = person(load);
    let mut frames = Vec::new();
    let days = run(&mut sim, &mut bodies, 6, 8, walk, |day, d, bodies| {
        frames.push(bodies.list[0].frame as f64);
        if day == 0 { bodies.list[0].active_sum = steady_sum(d.a / TEE_TICKS) }
    });
    let (d2, d3) = (days[4], days[5]);
    let lighter = (frames[4] - frames[5]) / frames[4];
    assert!((0.003..0.006).contains(&lighter), "{lighter} lighter in a day");
    // Less spent, by no more than that (a resting rate has a part that
    // doesn't go by weight).
    let less = (d2.tee() - d3.tee()) as f64 / d3.tee() as f64;
    assert!((-0.0005..lighter + 0.0005).contains(&less), "not steady: {:.4} vs {:.4} MJ", mj(d2.tee()), mj(d3.tee()));
    d3
}

/// (ii) 2 h walking a day at 1.4 m/s (30 m legs, turning at each end): Ā
/// stays under A0 all day, N is never cut. mind-lab: 11.30 MJ = 1.70×.
#[test]
fn two_hours_walking_a_day_leaves_n_uncut() {
    let d = steady(2, 0);
    report("(ii) 2 h walk", &d);
    assert_eq!(d.cut_ticks, 0);
    assert_eq!(d.n, d.n_full);
    // (Six days unfed: a little lighter, and paying for that.)
    let full = henry_q(70 * KG) * TEE_TICKS;
    assert!(d.bmr < full && d.bmr * 100 > full * 98, "{} of {} MJ", mj(d.bmr), mj(full));
    assert!((d.n * 1000 - d.bmr * 750 * 16 / 24).abs() < d.bmr / 2);
    assert!(d.abar_max < henry_q(70 * KG) / 2);
    let x = d.tee() as f64 / d.bmr as f64;
    assert!((1.6..1.8).contains(&x), "{x}× BMR");
}

/// (iii) 6 h walking a day with 15 kg in hand: Ā passes A0 and N is cut.
/// mind-lab (flat +60 W load): 14.24 MJ = 2.14×, N' 2.31 MJ.
#[test]
fn six_hours_walking_with_15_kg_cuts_n() {
    let d = steady(6, 15);
    report("(iii) 6 h walk + 15 kg", &d);
    assert!(d.cut_ticks > 0);
    assert!(d.n < d.n_full);
    assert!(d.abar_max > henry_q(70 * KG) / 2);
    let x = d.tee() as f64 / d.bmr as f64;
    assert!((1.9..2.5).contains(&x), "{x}× BMR");
}

/// A man as `Bodies::place` makes him walks six hours of a day and eats
/// nothing: he lives on his fat, 343 MJ of it at the start, enough for
/// about a month, and every tick's books are exact.
#[test]
fn a_placed_man_lives_a_day_unfed_on_his_fat() {
    let mut sim = world();
    let mut bodies = Bodies::default();
    bodies.place(2, 4, 2, Build::MAN, &sim.world);
    let b0 = bodies.list[0].clone();
    assert!((mj(b0.store) - 343.5).abs() < 0.1, "{} MJ", mj(b0.store));
    let d = run(&mut sim, &mut bodies, 1, 8, 6, |_, _, _| {})[0];
    report("a placed man, 6 h walk, unfed", &d);
    let b = &bodies.list[0];
    assert_eq!(b0.store - b.store, d.tee(), "all of the day's spending came from his fat");
    // Lighter by the fat that was, to a breath's worth, and no less lean.
    assert_eq!(b.lean, b0.lean);
    let (lost, fat) = (b0.mass() - b.mass(), (d.tee() / Q_PER_UJ) as i64 / FAT_UJ_PER_UG);
    eprintln!("{:.0} g lighter", lost as f64 / 1e6);
    assert!((lost - fat).abs() < 30_000, "{lost} µg of {fat}");
    let days = mj(b.store) / mj(d.tee());
    eprintln!("{:.0} MJ left: {days:.0} days more", mj(b.store));
    assert!((20.0..40.0).contains(&days), "{days} days");
}
