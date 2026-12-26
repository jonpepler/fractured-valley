//! A slab falling onto flat ground and coming to rest, with the work the
//! falling-pieces step does counted (#72): what it looks at grows with the
//! piece, not with the piece times the ground under it. Counted, not timed,
//! so it holds on any machine. (Its own file: the counters are shared by every
//! thread, so no other test may run beside it.)

use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::cell::Cell;
use fv_core::world::World;
use std::sync::atomic::Ordering::Relaxed;

const N: usize = 16;

#[test]
fn a_slab_coming_to_rest_is_checked_against_the_ground_near_it_only() {
    let mut w = World::new(32, 32, 16, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..3 { for y in 0..32 { for x in 0..32 { w.set(x, y, z, stone) } } }
    // A slab N × N cells, one thick, three cells over the ground.
    for y in 10..10 + N { for x in 10..10 + N { w.set(x, y, 6, stone) } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let cells = (N * N) as u64;
    fv_core::support::FACE_PAIRS.store(0, Relaxed);
    rapier3d::parry::query::details::VOXEL_PART_PAIRS.store(0, Relaxed);
    let (mut fell, mut steps) = (false, 0u64);
    let (mut worst_faces, mut worst_pairs) = (0u64, 0u64);
    for tick in 0..300 {
        sim.step();
        let faces = fv_core::support::FACE_PAIRS.swap(0, Relaxed);
        let pairs = rapier3d::parry::query::details::VOXEL_PART_PAIRS.swap(0, Relaxed);
        worst_faces = worst_faces.max(faces);
        worst_pairs = worst_pairs.max(pairs);
        if !sim.bodies.pieces.is_empty() { fell = true; steps += 1 }
        if fell && sim.bodies.pieces.is_empty() { eprintln!("slab at rest by tick {tick}"); break }
    }
    assert!(fell, "the slab came loose");
    assert!(sim.bodies.pieces.is_empty(), "the slab came to rest within 300 ticks");
    eprintln!("slab of {cells} cells, {steps} ticks loose: at most {worst_faces} face pairs and {worst_pairs} voxel–part pairs a tick");
    // Each cell's bottom face can meet only the ground tops within a cell of
    // it (9) and those of the slab's own cells beside it: 16 per cell is
    // room to spare. Checked against every ground top under the slab, it
    // was some (N + 2)² per cell.
    assert!(worst_faces <= 16 * cells, "{worst_faces} face pairs in one tick for a slab of {cells} cells");
    // Each ground voxel under the slab is checked against the slab's cells
    // near it, and each band of the ground that shares one shape once
    // against the whole slab, 4 physics steps a tick: about 85 per cell
    // here, so 150 is room to spare. Each against the whole slab, it was
    // the slab's cells per voxel (N² = 256 a cell here).
    assert!(worst_pairs <= 150 * cells, "{worst_pairs} voxel–part pairs in one tick for a slab of {cells} cells");
}
