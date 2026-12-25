//! Char, which in the engine is what matter leaves when it burns. In a dead leaf
//! or in humus that is as much plant as the rest, and rots with it; the charcoal a
//! fire has left doesn't. Rot keeps count of which is which (`Patch::rots_char`).

use fv_core::{cell::*, rad::Sky, sim::Sim, substance::*, units::*, world::World};
use fv_rot::{kin::DAY_MS, *};

const LEAF: [usize; 3] = [1, 1, 1];

/// A cell of wet dead leaves on moist soil at 15 °C, tracked.
fn leaves_on_soil() -> (Sim, Rot) {
    let t = celsius(15);
    let mut w = World::new(3, 3, 3, 1, t);
    for x in 0..3 { for y in 0..3 { w.set(x, y, 0, Cell::solid_of(SOIL, 1000, 200, t, &w.subs)) } }
    w.set(1, 1, 1, Cell::solid_of(LEAVES, 1000, 2_000, t, &w.subs));
    let sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    (sim, rot)
}

/// The leaves' cell changed as heat changes it (its volatile part turned to gas,
/// some char perhaps burnt), then wetted, with the books started afresh.
fn heated(sim: &Sim, volatile_left: i64, char_left: i64) -> Sim {
    let mut w = sim.world.clone();
    let mut c = *w.get(1, 1, 1);
    let t = celsius(15);
    c.solid[VOLATILE].0 = volatile_left;
    c.solid[CHAR].0 = char_left;
    c.water.0 = c.solid_mass().0 * 2;
    c.set_temperature(t, &w.subs);
    w.set(1, 1, 1, c);
    Sim::new(w, Sky::NIGHT)
}

fn years(sim: &mut Sim, rot: &mut Rot, n: i64) {
    for _ in 0..n {
        rot.advance(sim, 365 * DAY_MS);
        rot.check(sim).unwrap();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    }
}

/// The most char that goes with this much humus: 35 to 100 (soil's own make-up,
/// less what never rots), and the 0.1 mg that rot keeps in hand.
fn humus_char(volatile: i64) -> i64 { volatile * 35 / 100 + 101 }

/// Twenty years on, over four fifths of a leaf has gone, and what is left is humus,
/// with no more char than humus has. (It used to leave all of its own, a fifth of
/// it, for good.)
#[test]
fn a_leaf_rots_away_char_and_all() {
    let (mut sim, mut rot) = leaves_on_soil();
    let was = sim.world.get(1, 1, 1).solid;
    years(&mut sim, &mut rot, 20);
    let now = sim.world.get(1, 1, 1).solid;
    eprintln!("a leaf's volatile matter and char, mg: {} and {}, then {} and {}", was[0].0 / 1_000, was[1].0 / 1_000, now[0].0 / 1_000, now[1].0 / 1_000);
    assert!(now[CHAR].0 <= humus_char(now[VOLATILE].0), "{} µg of char left", now[CHAR].0);
    assert!((now[VOLATILE].0 + now[CHAR].0) * 5 < was[VOLATILE].0 + was[CHAR].0);
}

/// Burnt right out, with half its char burnt too, all that is left is charcoal,
/// and twenty years don't touch it.
#[test]
fn charcoal_from_a_fire_never_rots() {
    let (sim, mut rot) = leaves_on_soil();
    let char = sim.world.get(1, 1, 1).solid[CHAR].0;
    let mut sim = heated(&sim, 0, char / 2);
    years(&mut sim, &mut rot, 20);
    assert_eq!(sim.world.get(1, 1, 1).solid[CHAR].0, char / 2);
}

/// Half burnt, or charred without a flame (to rot the same: the volatile part
/// goes and its char stays), the char of the half that went is charcoal, to the
/// 1/1000, and what of the leaf is left rots as ever.
#[test]
fn a_half_burnt_leaf_keeps_its_charcoal_and_rots_the_rest() {
    let (sim, mut rot) = leaves_on_soil();
    let c = sim.world.get(1, 1, 1).solid;
    let mut sim = heated(&sim, c[VOLATILE].0 / 2, c[CHAR].0);
    years(&mut sim, &mut rot, 1);
    let p = rot.patches[&LEAF];
    let inert = sim.world.get(1, 1, 1).solid[CHAR].0 - p.rots_char as i64;
    assert!((inert - c[CHAR].0 / 2).abs() <= c[CHAR].0 / 1_000, "{inert} µg of charcoal, of {}", c[CHAR].0);
    years(&mut sim, &mut rot, 19);
    let [humus, Mass(left), _] = sim.world.get(1, 1, 1).solid;
    eprintln!("of {} mg of a half burnt leaf's char, {} mg were charcoal, {} mg are left after 20 years", c[CHAR].0 / 1_000, inert / 1_000, left / 1_000);
    assert!(left >= inert && left - inert <= humus_char(humus.0), "{} µg over", left - inert);
}

/// However much char burns, never more is counted to rot than is there.
#[test]
fn no_more_char_is_counted_to_rot_than_is_there() {
    for (v, ch) in [(1, 1), (1, 0), (3, 10), (10, 3), (10, 0), (0, 10)] {
        let (sim, mut rot) = leaves_on_soil();
        let c = sim.world.get(1, 1, 1).solid;
        let mut sim = heated(&sim, c[VOLATILE].0 * v / 10, c[CHAR].0 * ch / 10);
        rot.advance(&mut sim, 30 * DAY_MS);
        rot.check(&sim).unwrap();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "{v} and {ch} tenths left");
    }
}

/// All of a leaf's nitrogen is accounted for as it rots away: what it had, and
/// what the soil had, is still in one of them, or went off as ammonia.
#[test]
fn a_leafs_nitrogen_is_all_accounted_for() {
    let (mut sim, mut rot) = leaves_on_soil();
    let all = |r: &Rot| { let s = r.sums(); (s.n.iter().sum::<i128>() + s.nh4 + s.no3) as i64 + r.volatilised };
    let leaf = rot.patches[&LEAF].n.iter().map(|&v| v as i64).sum::<i64>();
    let dry = sim.world.get(1, 1, 1).solid;
    // 48.4 % carbon of all its dry matter, char and all, at a C:N of 50.
    let (_, cn) = quality(LEAVES);
    assert!((leaf - n_of_dry(dry[0].0 + dry[1].0, cn)).abs() <= 5, "{leaf}");
    let was = all(&rot);
    years(&mut sim, &mut rot, 20);
    let left = rot.patches.get(&LEAF).map_or(0, |p| p.n.iter().map(|&v| v as i64).sum::<i64>() + (p.nh4 + p.no3) as i64);
    eprintln!("of a leaf's {leaf} µg of nitrogen {left} are left where it lay after 20 years");
    assert_eq!(all(&rot), was);
}

/// An eater takes a leaf's char with the rest of it, a mouthful at a time, so no
/// bite leaves charcoal behind.
#[test]
fn an_eater_leaves_no_charcoal() {
    let (mut sim, mut rot) = leaves_on_soil();
    let was = sim.world.get(1, 1, 1).solid;
    let mut eaten = 0;
    for _ in 0..40 {
        eaten += rot.rot_take(&mut sim, LEAF, 50_000);
        rot.check(&sim).unwrap();
        assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None));
    }
    let c = sim.world.get(1, 1, 1).solid;
    let p = rot.patches[&LEAF];
    assert_eq!(eaten, was[0].0 + was[1].0 - c[0].0 - c[1].0, "it gets all that went");
    let inert = c[CHAR].0 - p.rots_char as i64;
    eprintln!("after 40 bites, {} mg of {}: char {} mg of {}, {inert} µg of it charcoal", eaten / 1_000, (was[0].0 + was[1].0) / 1_000, c[1].0 / 1_000, was[1].0 / 1_000);
    assert_eq!(inert, 0);
}
