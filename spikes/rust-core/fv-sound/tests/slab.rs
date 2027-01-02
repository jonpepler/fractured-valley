//! What is struck rings too: a floor of boards answers a block of wood with notes of its
//! own, and the ground doesn't.

use fv_core::cell::Cell;
use fv_core::scene;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::world::World;
use fv_sound::ground::Ground;
use fv_sound::material::{self, Material};
use fv_sound::modes::{Lump, Ring};
use fv_sound::slab::{fewer, Slab, NOTES};
use fv_sound::strike::{Fall, Landing, Strike};
use std::rc::Rc;

/// A floor of `of`, `cells` thick, with its top at z = 9, over `under` (or nothing): 4 m by
/// 3 m, on walls of stone. Bonded, unless `loose`.
fn floor(of: u8, cells: usize, under: u8, loose: bool) -> World {
    let mut w = World::new(40, 30, 24, 1, celsius(15));
    let subs = w.subs.clone();
    let c = |id| Cell::solid_of(id, 1000, 0, celsius(15), &subs);
    for z in 0..10 { for y in 0..30 { for x in 0..40 {
        let inside = (5..35).contains(&x) && (5..25).contains(&y);
        let id = if z + cells > 9 { of } else if inside && z > 0 { under } else { STONE };
        if id != NONE { w.set(x, y, z, c(id)) }
    } } }
    if !loose { scene::bond_all(&mut w, scene::natural_bonds) }
    w
}
fn of(id: u8) -> Material { material::of(id, &table(), 0) }
fn slab(w: &World, id: u8, at: [usize; 2]) -> Option<Slab> { Slab::at(w, [at[0], at[1], 9], &of(id)) }
/// A block of wood, 20 by 10 by 20 cm, let go a metre over it, on its edge.
fn drop(slab: Option<Slab>, id: u8) -> Strike {
    let wood = of(WOOD);
    let cells: Vec<Lump> = (0..4).map(|k| Lump { at: [k % 2, 0, k / 2], fill: 1.0 }).collect();
    let on = Ground { slab, ..Ground::bare(id, of(id)) };
    let mut l = Landing::new(Rc::new(Ring::of(&cells, &wood).unwrap()), &wood, &on, Fall { up: [0.6, 0.0, 0.8], speed: 4.4, spin: [0.0; 3], grass: false, rattle: true }, 1, 2).unwrap();
    l.go(&mut i64::MAX.clone(), f64::INFINITY, &mut |_, _, _, _| {});
    l.tell(0, 0).unwrap()
}
/// The energy in its notes under `hz` and over, pJ.
fn parts(s: &Strike, hz: u32) -> [i64; 2] { let f = |low: bool| s.partials.iter().filter(|p| (p.dhz / 10 < hz) == low).map(|p| p.pj).sum(); [f(true), f(false)] }

#[test]
fn a_block_on_a_wooden_floor_gives_two_rings() {
    let w = floor(WOOD, 1, NONE, false);
    let it = slab(&w, WOOD, [15, 12]).expect("a floor");
    assert!((it.sides[0] - 4.0).abs() < 1e-9 && (it.sides[1] - 3.0).abs() < 1e-9 && it.under == 0.0);
    let (rock, boards) = (drop(None, WOOD), drop(Some(it), WOOD));
    let (a, b) = (parts(&rock, 1_000), parts(&boards, 1_000));
    eprintln!("its own notes from {} Hz; under 1 kHz {} uJ with no floor to ring, {} with one; over, {} and {}", rock.partials[0].dhz / 10, a[0] / 1_000_000, b[0] / 1_000_000, a[1] / 1_000_000, b[1] / 1_000_000);
    // The block's are all over 1 kHz, and stay as they were; the floor's are under it.
    assert!(a[0] == 0 && b[0] > a[1] / 10 && b[0] < 30 * a[1]);
    for p in &rock.partials { assert!(boards.partials.contains(p), "a note of the block's own changed: {p:?}") }
    assert!(boards.partials.len() <= 20 + NOTES && boards.later.iter().all(|h| h.ring.len() == boards.partials.len()));
    // Never more than the block brought.
    let heard: f64 = boards.energy() as f64 * 1e-12;
    assert!(heard < 0.25 * 0.5 * boards.mass_g as f64 * 1e-3 * 4.4 * 4.4, "{heard} J");
}

#[test]
fn solid_ground_and_loose_stones_are_no_floor() {
    assert_eq!(slab(&floor(STONE, 9, STONE, false), STONE, [15, 12]), None, "rock a metre deep");
    assert_eq!(slab(&floor(SOIL, 1, NONE, false), SOIL, [15, 12]), None, "soil");
    assert_eq!(slab(&floor(WOOD, 1, NONE, true), WOOD, [15, 12]), None, "blocks side by side");
    assert!(slab(&floor(BRICK, 2, NONE, false), BRICK, [15, 12]).is_some_and(|s| (s.deep - 0.2).abs() < 1e-9));
}

#[test]
fn a_floor_sounds_by_its_size_its_stuff_and_what_it_lies_on() {
    let notes = |w: &World, id: u8| slab(w, id, [15, 12]).unwrap().notes(&of(id), 8_000.0);
    let (thin, thick) = (notes(&floor(WOOD, 1, NONE, false), WOOD), notes(&floor(WOOD, 2, NONE, false), WOOD));
    let (laid, iron) = (notes(&floor(WOOD, 1, SOIL, false), WOOD), notes(&floor(IRON, 1, NONE, false), IRON));
    // Near 300 Hz: how long until 60 dB are gone.
    let lasts = |n: &[fv_sound::slab::Note]| 13.8 / n.iter().min_by(|a, b| (a.omega - 1_885.0).abs().total_cmp(&(b.omega - 1_885.0).abs())).unwrap().rate;
    eprintln!("lowest: thin {:.0} Hz, thick {:.0}; lasts: boards {:.2} s, on soil {:.2}, iron {:.2}", thin[0].omega / 6.283, thick[0].omega / 6.283, lasts(&thin), lasts(&laid), lasts(&iron));
    // (A thick one has fewer notes under 1 kHz.)
    let low = |n: &[fv_sound::slab::Note]| n.iter().filter(|n| n.omega < 6_283.0).count();
    assert!(low(&thin) > low(&thick) * 5 / 4, "{} and {}", low(&thin), low(&thick));
    assert!(lasts(&laid) < 0.6 * lasts(&thin) && lasts(&iron) > 3.0 * lasts(&thin));
    // By the textbook: the lowest note of a board 1 m by 0.7 m and 3 cm thick, held at its
    // edges.
    let board = Slab { deep: 0.03, sides: [1.0, 0.7], at: [0.4, 0.4], under: 0.0 };
    let (m, e, g) = (of(WOOD).density * 0.03, of(WOOD).young * 0.03f64.powi(3) / 12.0, of(WOOD).grain.across);
    let (x, y) = (3.1416f64.powi(2), (3.1416f64 / 0.7).powi(2));
    let book = ((e * x * x + 2.0 * e * g.sqrt() * x * y + e * g * y * y) / m).sqrt();
    let lowest = board.notes(&of(WOOD), 8_000.0)[0].omega;
    eprintln!("a board's lowest: {:.1} Hz, by the book {:.1}", lowest / 6.2832, book / 6.2832);
    assert!((lowest / book - 1.0).abs() < 0.02);
    // Twice as thick it is nearly twice as high.
    let twice = Slab { deep: 0.06, ..board }.notes(&of(WOOD), 8_000.0)[0].omega / lowest;
    assert!((1.8..2.0).contains(&twice), "{twice}");
}

#[test]
fn whatever_is_struck_however_it_stays_sensible() {
    for id in [WOOD, BRICK, STONE, IRON] { for deep in [1e-4, 0.03, 0.5] { for sides in [[0.2, 0.2], [0.2, 6.5], [6.5, 6.5]] { for at in [[0.5, 0.5], [0.01, 0.99]] { for under in [0.0, 1e6] {
        let s = Slab { deep, sides, at, under };
        let n = s.notes(&of(id), 8_000.0);
        for (push, time, soft) in [(1e-9, 1e-7, false), (10.0, 1e-3, false), (1e6, 0.1, true)] {
            let brought = push * 3.0;
            let e = s.struck(&of(id), &n, push, time, soft, brought);
            let (some, loud) = fewer(&n, &[e.clone()]);
            assert!(some.len() <= NOTES && some.len() == loud[0].len());
            assert!(e.iter().all(|v| v.is_finite() && *v >= 0.0) && e.iter().sum::<f64>() <= brought);
            assert!((loud[0].iter().sum::<f64>() - e.iter().sum::<f64>()).abs() <= 1e-9 * brought, "grouping lost some");
            assert!(some.windows(2).all(|w| w[1].omega >= w[0].omega) && some.iter().all(|n| n.rate > 0.0 && n.rate.is_finite()));
        }
    } } } } }
}

/// The same in the world itself: what falls there finds out by itself what it lands on.
#[test]
fn a_block_let_go_in_the_world_finds_the_floor_it_lands_on() {
    use fv_core::{rad::Sky, sim::Sim};
    let first = |under: u8| {
        let mut w = floor(WOOD, 1, under, false);
        let c = Cell::solid_of(WOOD, 1000, 0, celsius(15), &w.subs);
        for z in 18..20 { for x in 15..17 { w.set(x, 12, z, c) } }
        scene::bond_all(&mut w, scene::natural_bonds);
        let mut sim = Sim::new(w, Sky::afternoon());
        sim.flow.wind_mean = [0, 0];
        fv_sound::Ears::listen(&mut sim);
        let mut ears = fv_sound::Ears::new();
        for _ in 0..40 { sim.step(); if let Some(s) = ears.sense(&sim).into_iter().find_map(|e| e.strike) { assert!(s.mass_g < 3_000, "the floor fell"); return *s } }
        panic!("nothing fell")
    };
    let (hollow, laid) = (first(NONE), first(SOIL));
    let (a, b) = (parts(&hollow, 1_000), parts(&laid, 1_000));
    eprintln!("under 1 kHz: {} uJ over a hollow, {} on soil; over, {} and {}", a[0] / 1_000_000, b[0] / 1_000_000, a[1] / 1_000_000, b[1] / 1_000_000);
    assert!(b[0] > 0 && a[0] > 2 * b[0], "boards on soil ring, and over a hollow longer");
}
