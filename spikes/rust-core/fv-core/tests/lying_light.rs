//! Light and lying pieces (bug 88): a sleeping piece stands in the grid
//! while light is traced (`Bodies::occupy`), so a stone or log lying loose
//! casts a shadow as one that is part of the ground does.

use fv_core::bodies::{Asleep, Bodies};
use fv_core::cell::Cell;
use fv_core::rad::{self, Sky};
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

/// A cell's side, m (10 cm, or 5 with `cell-5cm`).
const CELL: f32 = CELL_MM as f32 / 1000.0;

/// A stone slab 12 cells long, 6 wide and one thick, held in the air over
/// a stone floor, tilted `deg`° about its width, put to sleep where it is
/// (no physics runs: radiation alone, under a sun straight overhead).
fn slab(deg: f32) -> Sim {
    let mut w = World::new(32, 16, 24, 3, celsius(15));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
    for z in 0..4 { for y in 0..16 { for x in 0..32 { w.set(x, y, z, stone) } } }
    let cells: Vec<[usize; 3]> = (10..22).flat_map(|x| (5..11).map(move |y| [x, y, 12usize])).collect();
    for q in &cells { w.set(q[0], q[1], q[2], stone) }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &cells, &mut tally);
    sim.books.record(&tally);
    assert_eq!(sim.bodies.pieces.len(), 1, "one slab");
    let h = sim.bodies.pieces[0].handle;
    let b = &mut sim.bodies.physics.bodies[h];
    let t = b.translation();
    b.set_position(fv_core::bodies::Pose::from_parts(t, fv_core::bodies::Rotation::from_axis_angle(fv_core::bodies::Vector::Y, deg.to_radians())), true);
    let map: Vec<[usize; 3]> = sim.bodies.cells().map(|(p, _, _)| Bodies::cell_of(p)).collect();
    sim.bodies.pieces[0].asleep = Some(Asleep { map, support: Vec::new(), leans: Vec::new() });
    sim.bodies.rebuild_lying(&mut sim.world);
    sim
}

/// Visible light on the floor's top cells over `ticks` of radiation, per
/// cell (x, y) of the floor.
fn floor_light(sim: &mut Sim, ticks: u32) -> Vec<Vec<f64>> {
    let sky = Sky { sun_w_m2: 800, sun_dir: [0, 0, -65_536], sky_w_m2: 0, ..Sky::NIGHT };
    let mut sum = vec![vec![0.0; 16]; 32];
    for _ in 0..ticks {
        let chosen = sim.bodies.occupants(&sim.world);
        let held = sim.bodies.occupy(&mut sim.world, chosen);
        rad::radiate(&mut sim.world, &sky, &mut sim.light);
        sim.bodies.vacate(&mut sim.world, held);
        for x in 0..32 { for y in 0..16 { sum[x][y] += sim.light.incident[sim.world.idx(x, y, 3)].iter().sum::<i64>() as f64 } }
    }
    sum
}

/// The lead's check (31 Dec): a 10 cm slab tilted 0 to 45° in steps of 5
/// lets no more than 5 % of the light through its middle, and its shadow is
/// no wider than its real outline by more than a cell.
#[test]
fn a_lying_slab_shades_at_any_tilt() {
    for step in 0..=9 {
        let deg = 5.0 * step as f32;
        let mut sim = slab(deg);
        let light = floor_light(&mut sim, 8);
        // Open floor beside the slab (y 13..16), the same x.
        let open: f64 = (0..32).map(|x| (13..16).map(|y| light[x][y]).sum::<f64>()).sum::<f64>() / (32.0 * 3.0);
        assert!(open > 0.0, "the sun lights the floor");
        // Under the middle: where the slab's centre line falls, ±2 cells, y 7..9.
        let xs: Vec<f32> = sim.bodies.cells().map(|(p, _, _)| p[0]).collect();
        let mid = (xs.iter().cloned().fold(f32::MAX, f32::min) + xs.iter().cloned().fold(f32::MIN, f32::max)) / 2.0;
        let mx = (mid / CELL) as usize;
        let under: f64 = (mx - 2..mx + 2).map(|x| (7..9).map(|y| light[x][y]).sum::<f64>()).sum::<f64>() / 8.0;
        let through = under / open;
        // The outline seen from above along x: the slab's length and thickness, tilted.
        let (c, s) = (deg.to_radians().cos(), deg.to_radians().sin());
        let outline = 12.0 * c + 1.0 * s;
        let shaded = (0..32).filter(|&x| light[x][8] < 0.5 * open).count() as f32;
        eprintln!("tilt {deg:>2}°: {:.1} % through the middle; shadow {shaded} cells across, outline {outline:.1}", 100.0 * through);
        assert!(through <= 0.05, "tilt {deg}°: {:.1} % of the light comes through the slab's middle", 100.0 * through);
        assert!(shaded <= outline + 1.0, "tilt {deg}°: the shadow is {shaded} cells across, the slab {outline:.1}");
        assert!(shaded >= outline - 1.0, "tilt {deg}°: the shadow is {shaded} cells across, the slab {outline:.1}");
    }
}

/// A stone lying asleep at 900 °C glows: at night the floor beside it gets
/// visible light from it, where beside the same stone cold it gets none.
#[test]
fn a_glowing_stone_lying_loose_lights_the_ground_beside_it() {
    let beside = |hot: bool| {
        let mut sim = slab(0.0);
        // Lower it to lie just over the floor, and heat it through.
        let h = sim.bodies.pieces[0].handle;
        let b = &mut sim.bodies.physics.bodies[h];
        let mut t = b.translation();
        t.z -= 8.0 * CELL;
        b.set_position(fv_core::bodies::Pose::from_parts(t, fv_core::bodies::Rotation::IDENTITY), true);
        let subs = sim.world.subs.clone();
        if hot { for (_, c) in sim.bodies.pieces[0].cells.iter_mut() { *c = Cell::solid_of(STONE, 1000, 2, celsius(900), &subs) } }
        let map: Vec<[usize; 3]> = sim.bodies.cells().map(|(p, _, _)| Bodies::cell_of(p)).collect();
        assert!(map.iter().all(|q| q[2] == 4), "lying on the floor");
        sim.bodies.pieces[0].asleep = Some(Asleep { map, support: Vec::new(), leans: Vec::new() });
        sim.bodies.rebuild_lying(&mut sim.world);
        let mut sum = 0.0;
        for _ in 0..8 {
            let chosen = sim.bodies.occupants(&sim.world);
        let held = sim.bodies.occupy(&mut sim.world, chosen);
            rad::radiate(&mut sim.world, &Sky::NIGHT, &mut sim.light);
            sim.bodies.vacate(&mut sim.world, held);
            // The floor's top in a ring two cells wide round the slab.
            for x in 8..24 { for y in 3..13 {
                if (10..22).contains(&x) && (5..11).contains(&y) { continue }
                sum += sim.light.incident[sim.world.idx(x, y, 3)].iter().sum::<i64>() as f64;
            } }
        }
        (sum, sim)
    };
    let (cold, _) = beside(false);
    let (hot, sim) = beside(true);
    eprintln!("floor beside the slab at night: {cold:.0} µJ cold, {hot:.0} µJ at 900 °C");
    assert_eq!(cold, 0.0, "a cold stone sends no visible light");
    assert!(hot > 0.0, "a stone at 900 °C lying loose lights the ground beside it");
    // And it gave that light from its own heat: its cells cooled.
    let t = sim.bodies.pieces[0].cells.iter().map(|(_, c)| c.surface_temperature(&sim.world.subs).celsius_f64()).fold(f64::MIN, f64::max);
    assert!(t < 900.0, "its skin cooled by radiating: hottest {t:.1} °C");
}
