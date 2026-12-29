//! Landings out of the ordinary: too heavy, too big, or not all of one thing.

use fv_core::{cell::Cell, rad::Sky, scene, sim::Sim, substance::*, units::celsius, world::World};
use fv_sound::strike::{strike, Fall, Strike};
use fv_sound::{material, modes::{Lump, Ring}, Ears, Kind};

/// Drop what `put` puts in the air over rock: the first landing heard in
/// `ticks`, and the heaviest piece there was, g.
fn landing(ticks: u64, put: impl Fn(&mut dyn FnMut([usize; 3], u8, i64))) -> (Option<Box<Strike>>, i64) {
    let mut w = World::new(32, 32, 32, 5, celsius(15));
    let subs = w.subs.clone();
    let mut set = |at: [usize; 3], s: u8, water: i64| w.set(at[0], at[1], at[2], Cell::solid_of(s, 1000, water, celsius(15), &subs));
    for y in 0..32 { for x in 0..32 { for z in 0..3 { set([x, y, z], STONE, 2) } } }
    put(&mut set);
    scene::bond_all(&mut w, scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut ears = Ears::new();
    ears.sense(&sim);
    let mut most = 0;
    for _ in 0..ticks {
        sim.step();
        for p in &sim.bodies.pieces { most = most.max(p.cells.iter().map(|(_, c)| c.solid_mass().0 + c.water.0).sum::<i64>() / 1_000_000) }
        let heard = ears.sense(&sim).into_iter().filter(|e| e.kind == Kind::Impact).find_map(|e| e.strike);
        if heard.is_some() { return (heard, most) }
    }
    (None, most)
}

/// A block of rock over a metre across is in touch with soil for so long that
/// a step of its landing is longer than the most a step in the air may be.
/// It stopped the game: `clamp` panics when its least is over its most.
#[test]
fn a_boulder_on_soil_lands() {
    let subs = World::new(8, 8, 8, 1, celsius(15)).subs;
    let (rock, soil) = (material::of(STONE, &subs, 0), material::of(SOIL, &subs, 0));
    let block: Vec<Lump> = (0..14 * 14 * 14).map(|i| Lump { at: [i % 14, i / 14 % 14, i / 196], fill: 1.0 }).collect();
    let ring = Ring::of(&block, &rock).expect("rings");
    for grass in [false, true] { for place in 0..8 {
        let s = strike(&ring, &rock, &soil, Fall { up: [0.0, 0.0, 1.0], speed: 4.2, spin: [0.0; 3], grass, rattle: true }, 5, place).expect("it is heard");
        assert!(s.mass_g > 5_000_000 && s.thump.pj > 0, "{s:?}");
    } }
}

/// Leaves left on a log weigh what leaves weigh: a full cell of them is not
/// a full cell of wood.
#[test]
fn leaves_on_a_log_do_not_weigh_as_wood() {
    let (heard, grams) = landing(40, |set| for x in 8..16 { set([x, 12, 9], WOOD, 100); for (y, z) in [(11, 9), (13, 9), (12, 10)] { set([x, y, z], LEAVES, 1_000) } });
    let said = heard.expect("it lands and is heard").mass_g as i64;
    assert!((said - grams).abs() <= grams / 20, "a {grams} g piece landed as if it weighed {said} g");
}

/// A big piece's ringing is worked out on coarser cells than its own, but it
/// lands on its own: here a tree's foot comes down on a stump no wider.
#[test]
fn a_tree_that_lands_on_its_stump_is_heard() {
    // (0.4 m takes 0.29 s. Later the crown would hit the ground, and be heard.)
    let (heard, _) = landing(9, |set| {
        for z in 3..8 { set([16, 16, z], STONE, 2) }
        for z in 12..20 { set([16, 16, z], WOOD, 100) }
        for z in 20..24 { for y in 11..21 { for x in 11..21 { set([x, y, z], WOOD, 100) } } }
    });
    assert!(heard.is_some(), "it lands in silence");
}

/// What is left of a long stick when all but a thousandth has burnt away
/// touches down with next to nothing, and sounds with no more than that.
#[test]
fn a_landing_is_never_louder_than_its_fall() {
    let subs = World::new(8, 8, 8, 1, celsius(15)).subs;
    for (own, ground, length, fill, speed) in [(KINDLING, SOIL, 48, 0.001, 0.14), (WOOD, IRON, 2_000, 0.15, 9.0)] {
        let (m, g) = (material::of(own, &subs, 0), material::of(ground, &subs, 0));
        let ring = Ring::of(&(0..length).map(|x| Lump { at: [x, 0, 0], fill }).collect::<Vec<_>>(), &m).expect("rings");
        for place in 0..8 {
            let s = strike(&ring, &m, &g, Fall { up: [0.0, 0.0, 1.0], speed, spin: [0.0; 3], grass: false, rattle: false }, 5, place).expect("it is heard");
            let had = (0.5 * ring.mass * speed * speed * 1.1 * 1e12) as i128;
            assert!((s.click.pj as i128) <= had && (s.thump.pj as i128) <= had && s.energy() >= 0, "{had} pJ came down, and it sounds as {:?} and {:?}", s.click, s.thump);
        }
    }
}
