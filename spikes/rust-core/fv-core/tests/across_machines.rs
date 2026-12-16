//! The two places that still use floating point inside a tick, kept as
//! named exceptions (store decisions/06-rust-rebuild.md §6.10): falling
//! pieces (rapier, f32 with enhanced determinism) and the structure check
//! (f64). This test pins what both give for a scripted collapse, so the
//! same test on another machine (Linux x86, the M4 Pro, wasm) shows whether
//! they still give the same bits there.
//!
//! The scene: a wooden post with an iron block on top, overhanging on +x.
//! At tick 0 the post's foot is cut away on one side. The structure check
//! finds the post and block loose, they fall, lean and land.
//!
//! Pinned, both from Linux x86: the loose-piece set the structure check
//! finds, and the world's hash once everything has landed. If a machine
//! disagrees, the test prints both values.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::structure;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

fn scene() -> World {
    let mut w = World::new(40, 40, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    let wood = Cell::solid_of(WOOD, 1000, 120, celsius(18), &subs);
    let iron = Cell::solid_of(IRON, 1000, 0, celsius(18), &subs);
    for z in 0..4 { for y in 0..40 { for x in 0..40 { w.set(x, y, z, stone) } } }
    for z in 4..14 { for y in 19..21 { for x in 19..21 { w.set(x, y, z, wood) } } }
    for z in 14..17 { for y in 18..21 { for x in 19..22 { w.set(x, y, z, iron) } } }
    bond_all(&mut w, natural_bonds);
    // Cut the post's foot: the bottom two layers of wood become air.
    let air = Cell::air(celsius(18), &subs);
    for z in 4..6 { for y in 19..21 { for x in 19..21 { w.set(x, y, z, air) } } }
    w
}

/// FNV-1a over the loose pieces' cells, each piece sorted, pieces sorted.
fn loose_hash(loose: &[Vec<[usize; 3]>]) -> u64 {
    let mut pieces: Vec<Vec<[usize; 3]>> = loose.iter().map(|p| { let mut p = p.clone(); p.sort(); p }).collect();
    pieces.sort();
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for p in &pieces {
        for c in p { for v in c { for b in (*v as u64).to_le_bytes() { h ^= b as u64; h = h.wrapping_mul(0x100_0000_01b3) } } }
        h ^= 0xff; h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

const LOOSE: u64 = 0xee68_2399_9aa5_b261;
// (Gap B: pieces collide as boxes 4 mm in from their cells' sides, over mirrored
// ground past the box's sides; they settle squared up into the grid as a
// block, or fall asleep where the rule holds them; and the settled pieces
// and sleeping pieces are in the hash.)
// (Re-pinned for issue #36: the air around the post moves differently — the
// box's sides take the pressure solve's push, the flow counts each block
// face by its open area and balances the 10 cm faces inside partly open
// blocks, the solve is red-black SOR with a coarse correction, and eddy
// damping relaxes toward the wind where the air is exposed to it — so the
// air in the landed hash differs; the loose pieces don't.)
// (Re-pinned for where each settled piece lay as a body, now in the hash; the
// collapse itself unchanged: without it the hash is 0x6068_c781_4cb7_5624.)
// (Re-pinned again for issue #46: the 10 cm flow's over term sends a
// block's excess gas out over six ticks rather than four, and air through
// a narrow opening loses speed to an orifice loss, so the air around the
// post moves a little differently and the landed hash's air differs; the
// loose pieces and where the post lands don't.)
// (Re-pinned for issue #54: Rapier splits a step at a piece's first
// impact (CCD, 4 substeps), a light piece under a much heavier one
// dominates it in the solver, and a moving piece left over 5 mm in the
// ground is moved back out, so the pieces land on slightly different
// paths and come to rest sooner (34 ticks, from 45); the loose pieces
// don't change.)
const LANDED: u64 = 0x88b2_e33a_c29c_6521;

#[test]
fn a_scripted_collapse_gives_the_same_bits_on_every_machine() {
    // The structure check alone, on the scene as cut.
    let mut w = scene();
    let report = structure::settle(&mut w);
    let loose = loose_hash(&report.loose);
    let cells: usize = report.loose.iter().map(|p| p.len()).sum();

    // The whole collapse: fall, lean, land, come to rest.
    let mut sim = Sim::new(scene(), Sky::NIGHT);
    let mut fell = false;
    let mut ticks = 0;
    for tick in 0..1200 {
        sim.step();
        ticks = tick + 1;
        if sim.bodies.in_flight() { fell = true }
        if fell && !sim.bodies.in_flight() { break }
    }
    assert!(fell && !sim.bodies.in_flight(), "the post and block fell and came to rest");
    let landed = sim.hash();
    println!("across machines: loose {loose:#018x} ({} pieces, {cells} cells), landed {landed:#018x} after {ticks} ticks", report.loose.len());
    assert_eq!((loose, landed), (LOOSE, LANDED), "this machine's structure check or falling pieces differ from Linux x86");
}
