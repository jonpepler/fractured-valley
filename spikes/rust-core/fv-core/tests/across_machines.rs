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
//!
//! A second scene pins a generated valley with a grass fire on two levels,
//! its windows split (the sparse pool, the generator, refluxing, the
//! regrid and split windows' flows): its hash after 60 ticks.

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
// (Re-pinned for issue #55: a partly open block's imbalance now leaves
// through all its open inner faces in proportion to their area, not along
// a tree of them, so the air around the post differs; the loose pieces
// don't. Without it the hash is unchanged.)
// (Re-pinned when a landed cell kept only what its pores hold of the air,
// the rest moving on as squeezed air does (WO31 bug 12): was
// 0x9346_b636_53ce_ec81. The loose pieces don't change.)
// (Re-pinned when a cell short of air draws it in as one over pushes it out
// (bug 30: the pressure excess is signed): was 0x2bcd_9acf_2b38_be99.)
// (Re-pinned when a piece came to hold only the motion its fall gave it (bug 89: 37 ticks to
// rest, from 34): was 0x31c7_41d1_cd98_9cf0. The loose pieces don't change.)
// (Moved with bug 74, a part-full cell's solid being one slab, from
// 0x4a79_85eb_5195_342d.)
// (Re-pinned when the air a landing piece puts out came to be shared by the open cells round it
// (bugs 12 and 110): was 0x5441_7ec5_7854_193b. The same up to tick 34, when they land; then the
// air differs, and the heat it trades. What lies where, the bonds and the 37 ticks don't change.)
const LANDED: u64 = 0x3772_6c2d_c5c7_d46e;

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

/// The generated valley's fire on two levels with split windows (see the top).
/// (Re-pinned for issue #36b, where the 40 cm level carries air in as many
/// sub-steps as its fastest face needs and air may reach 7.6 m/s, giving
/// 0x86e9_00eb_89ee_e7d8; for issue #55, see `LANDED`, giving
/// 0x9b58_e14d_fbcb_6818; and for the dry season's dead fuel, `gen::Params::dryness`:
/// the grass lit here is now cured, a fifth of it living; was
/// 0x861b_31a7_890a_026a before a changed window's flow started its pressure
/// afresh and the windows' ghosts took their coarse cell's heat as booked so
/// far this coarse step; and for the background's own coarse flow, which the
/// 40 cm level nets each face with, and the limiter not scaling a drained
/// cell's inflow by its own budget: was 0x1d62_1de0_8952_bc38; and for
/// evaporation, dew and mist held short of equilibrium at the temperature
/// they leave (WO31 bugs 13 and 14): was 0xbc10_647c_b942_a89c; and for
/// the torch held to a cell never heating it past the flame's 1 500 K, and
/// a burning solid's core keeping its temperature as it shrinks (WO31 bugs
/// 6 and 16): was 0x2e8f_f567_338e_0a6b; and for a fine/coarse face
/// moving only what's beyond its background exchange, as a coarse face
/// does (WO31 bug 19): was 0xfb20_7820_ab07_1251; and for
/// living grass's and leaves' stomata holding their tissue water back: was
/// 0x5572_cc47_a4d3_b8c9; and for wet solids above 100 °C boiling only as
/// fast as their vapour leaves, its saturation from the steam tables
/// (WO31's flashing wood and stone): was 0xfefe_770f_6d04_979f; and for
/// a flame reaching, and the levels counting as fire, only fuel gas that
/// could hold a flame sheet (`chem::flammable`; the long strip's faint
/// plume): was 0xf053_061b_5234_4dd0; and, together, for the inner surface
/// worked out to the cubic millimetre (WO31 bugs 18 and 20), mist among
/// blades settling on them, the signed pressure excess (bug 30) and side
/// sunbeams starting at a fresh point of their face each tick: was
/// 0x9c8f_d5f4_6dff_bd89; and the coarse cells beside the fine level carrying
/// by the windows' flow (WO31 bug 19): was 0x57e6_976c_30ea_2100; for blades, leaves and twigs with real leaf
/// volume, surface and strength, the meadow's own stomata, and wind that
/// blades and leaves shelter each other from and that fades among them: was
/// 0x9ca2_0ecf_5f0c_c0c3; and a flame radiating its fixed share of the
/// gas's heat, its own glow included: was 0x512c_cd18_5388_4202; and for
/// grass and leaves in blocks held at 40 cm that warm and cool themselves and
/// trade that heat with the air (bug 85): was 0x22dc_ff21_9ebc_93b2; and for
/// soil poorer in organic matter with depth: was 0xa97f_c7c1_0985_b8cb; and
/// for firelight leaving a window's sides walked on over valley ground
/// (bug 95): was 0x8d50_c1bf_5551_f584; and for steam in a closed solid's pores
/// condensing to equilibrium within the tick, not at an outer face's dew rate
/// (WO31 bug 36; the ground under the fire): was 0x3c3d_606b_8735_ef6f; and for
/// light grass that takes and sends infrared in shares of at most half a
/// kelvin, not whole packets (bug 85, second half): was 0x012d_a52b_caf7_948a;
/// and for windows that touch sharing one wind (WO31 bug 112): was
/// 0x203c_0b8a_443f_f3d0; and for fuel that lights only from a flame, a hot
/// solid touching it or its own heat at ignition, a flame first boiling off
/// the skin's water (bug 94): was 0x875f_2667_9d18_aa77; and for the heat the
/// windows give ground the pool doesn't hold, in 40 cm cells without open
/// air, going to the climate store, not the cells' pore air (WO31 bug 47):
/// was 0xe78f_c29c_9c87_34c1; and for fine fuel that burns what it caught
/// with over its residence time and goes out when it can't hold its own
/// front (the lit rule): was 0xeade_67fe_3f12_d5ac; and for the pore air of
/// a 40 cm cell with no open air taking its stone's temperature each coarse
/// step (bug 135): was 0x604a_e8b3_e71d_4d9e; and for
/// the sky's light coming into a window through its sides as well as its
/// top: was 0xe2e1_c90b_776d_75a3.)
// (Moved with bug 74, a part-full cell's solid being one slab, from
// 0x7546_0170_8af8_7b78.)
const VALLEY_FIRE: u64 = 0xfcdf_4612_13dc_42b0;

#[test]
fn a_valley_fire_on_split_windows_gives_the_same_bits_on_every_machine() {
    use fv_core::gen::{Edits, Generator, Params as GenParams};
    use fv_core::levels::Params;
    use fv_core::sim::{Command, Scheduled};
    use fv_core::world::B;
    let g = Generator::new(7, GenParams::default());
    // The first grass east of the valley floor on row 160, and a box of 16 x 16 bricks round it.
    let f = (0..400i64).map(|d| { let (x, y) = (g.params().valley_x + 30 + d, 160); [x, y, g.height(x, y) + 1] })
        .find(|p| { let key = [p[0].div_euclid(8) as i32, p[1].div_euclid(8) as i32, p[2].div_euclid(8) as i32]; let l = ((p[2].rem_euclid(8) * 8 + p[1].rem_euclid(8)) * 8 + p[0].rem_euclid(8)) as usize; g.brick(key).cell(l).substance == GRASS }).expect("grass");
    let n = 16;
    let (x0, y0) = ((f[0] / 8) as i32 - n / 2, (f[1] / 8) as i32 - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    let corner = [x0, y0, lo];
    let w = g.pool(Edits::new(), corner, [n as usize, n as usize, (hi - lo + 3) as usize], (g.params().floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::afternoon());
    let p = [f[0] - corner[0] as i64 * 8, f[1] - corner[1] as i64 * 8, f[2] - corner[2] as i64 * 8].map(|v| v as usize);
    let (mut seq, mut fine) = (0, Vec::new());
    for t in 0..60 { for dy in 0..4 { for dx in 0..4 {
        seq += 1;
        sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: (p[0] + dx) as u16, y: (p[1] + dy) as u16, z: p[2] as u16, energy: joules(400) } });
    }}}
    for dy in 0..4 { for dx in 0..4 { let k = [((p[0] + dx) / B) as i32, ((p[1] + dy) / B) as i32, (p[2] / B) as i32]; if !fine.contains(&k) { fine.push(k) } } }
    sim.enable_levels_gen(Params { split: 99, ..Params::default() }, &fine);
    let (mut most, mut left_out, mut pieces) = (0, 0, 0);
    for _ in 0..60 {
        sim.step();
        pieces = pieces.max(sim.bodies.pieces.len());
        most = most.max(sim.levels.as_ref().unwrap().windows.len());
        // The windows leave out bricks of clear coarse air (the same bits).
        left_out = left_out.max(sim.window_boxes.iter().flatten().map(|wb| wb.world.dense_bricks() - wb.world.bricks()).sum::<usize>());
    }
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books");
    assert!(most > 1, "the windows split");
    assert!(left_out > 0, "the windows hold every brick of their boxes");
    // A guard for the class of bug that broke a grown birch into 1,161
    // falling twigs (joints too weak to hold, each piece then stepped and
    // pushed out every tick): the valley's own trees and ground stay put.
    // (Pieces counts resting ones too; this fire makes none at all.)
    assert!(pieces <= 20, "at most 20 loose pieces at once in the valley: {pieces}");
    let h = sim.hash();
    println!("across machines: valley fire {h:#018x} after 60 ticks, at most {most} windows, at most {left_out} bricks left out, at most {pieces} loose pieces");
    assert_eq!(h, VALLEY_FIRE, "this machine's valley fire differs from Linux x86");
}

/// The principal inertia of an L of three blocks, to the last bit. It comes from
/// glamx's eigenvalues, whose published version asks the system for cosines, so
/// it differed between a native build and the browser's (soak seed 9, 24 December
/// 2026). Ours doesn't (`spikes/vendor/README.md`). Few shapes show it: of 80
/// uneven ones tried, this alone. The published one gives 3c088887, 3c75c292 and
/// 3c962fc8 on Linux.
#[test]
fn a_falling_pieces_inertia_is_the_same_to_the_bit() {
    use rapier3d::prelude::*;
    let cells = [[0f32, 0., 0.], [1., 0., 0.], [1., 0., 1.]];
    let mean: [f32; 3] = std::array::from_fn(|i| cells.iter().map(|p| p[i]).sum::<f32>() / 3.);
    let mut about = [[0f32; 3]; 3]; // kg·m² for 1 kg blocks
    for p in &cells {
        let r: [f32; 3] = std::array::from_fn(|i| (p[i] - mean[i]) * 0.1);
        let far = r[0] * r[0] + r[1] * r[1] + r[2] * r[2];
        for i in 0..3 { for j in 0..3 { about[i][j] += if i == j { far + 0.01 / 6. } else { 0. } - r[i] * r[j] } }
    }
    let m = MassProperties::with_inertia_matrix(Vector::ZERO, 3.0, Matrix::from_cols_array_2d(&about));
    let i = m.principal_inertia();
    let mut got = [i.x, i.y, i.z].map(f32::to_bits);
    got.sort();
    assert_eq!(got, [0x3c08_8888, 0x3c75_c28e, 0x3c96_2fc9], "{got:x?}");
}
