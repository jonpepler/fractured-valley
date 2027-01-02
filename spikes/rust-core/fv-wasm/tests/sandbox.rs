//! The sandbox's tools are engine commands: the books stay exact through
//! every edit, nothing goes negative, and the same edits on the same ticks
//! give the same world (and survive a checkpoint while still queued).

use fv_core::sim::{Command, Fill, Scheduled};
use fv_core::substance::*;
use fv_core::units::*;
use fv_wasm::sandbox::{view_wire, Sandbox};

fn gaps(s: &Sandbox) -> (i128, i128) { (s.sim().energy_gap(), s.sim().mass_gap()) }

fn check(s: &Sandbox, what: &str) {
    assert_eq!(gaps(s), (0, 0), "{what}: books at tick {}", s.sim().world.tick);
    assert!(s.sim().first_impossible().is_none(), "{what}: impossible at tick {}: {:?}", s.sim().world.tick, s.sim().first_impossible());
}

/// Every tool, at fixed ticks. Returns each tick's hash.
fn session(ticks: u64) -> (Vec<String>, Sandbox) {
    let mut s = Sandbox::new("ground", 24, 24, 24, 3).unwrap();
    let mut hashes = Vec::new();
    let mut fell = false;
    for t in 0..ticks {
        match t {
            // A stone wall, a pile of kindling with logs on it, a pond.
            2 => { s.put_box(4, 4, 5, 10, 4, 8, "solid", STONE, true, 0, 15.0).unwrap(); }
            3 => { s.put_box(12, 12, 5, 15, 15, 5, "solid", KINDLING, false, 0, 15.0).unwrap(); s.put_box(12, 12, 6, 15, 12, 6, "solid", WOOD, true, 0, 15.0).unwrap(); }
            4 => { s.put_box(3, 16, 4, 6, 19, 4, "air", 0, false, 0, 15.0).unwrap(); }
            5 => { s.put_box(3, 16, 4, 6, 19, 4, "water", 0, false, 60_000, 15.0).unwrap(); }
            // Erase part of the wall.
            8 => { s.put_box(6, 4, 7, 7, 4, 8, "air", 0, false, 0, 15.0).unwrap(); }
            // A bonded block of wood dropped from high up.
            9 => { s.put_box(18, 6, 16, 19, 7, 17, "solid", WOOD, true, 0, 15.0).unwrap(); }
            _ => {}
        }
        // A torch held to the kindling for a while.
        if (10..60).contains(&t) { assert!(s.heat(13, 13, 5, 500)) }
        s.step(1);
        check(&s, "session");
        if s.sim().bodies.in_flight() { fell = true }
        hashes.push(s.hash());
    }
    assert!(fell, "the dropped block never fell");
    (hashes, s)
}

#[test]
fn tools_keep_the_books_exact() {
    let (_, s) = session(160);
    let w = &s.sim().world;
    assert_eq!(w.get(4, 4, 5).substance, STONE, "wall placed");
    assert_eq!(w.get(6, 4, 8).substance, NONE, "wall erased");
    assert!(w.get(4, 17, 4).water.0 > 0, "pond filled");
    assert!(s.sim().books.commands != 0 && s.sim().books.commands_mass != 0, "edits are booked as input");
}

#[test]
fn same_edits_same_world() {
    let (a, _) = session(80);
    let (b, _) = session(80);
    assert_eq!(a, b);
}

#[test]
fn put_is_refused_where_a_piece_lies() {
    let mut s = Sandbox::new("ground", 16, 16, 24, 1).unwrap();
    s.put_box(6, 6, 14, 7, 7, 15, "solid", STONE, true, 0, 15.0).unwrap();
    let mut t = 0;
    while !s.sim().bodies.in_flight() { s.step(1); t += 1; assert!(t < 40, "never fell") }
    let p = s.sim().bodies.occupied(&s.sim().world).into_iter().next().unwrap();
    let before = s.sim().world.get(p[0], p[1], p[2]).substance;
    s.put_box(p[0] as i32, p[1] as i32, p[2] as i32, p[0] as i32, p[1] as i32, p[2] as i32, "solid", IRON, false, 0, 15.0).unwrap();
    s.step(1);
    check(&s, "refused");
    assert_ne!(s.sim().world.get(p[0], p[1], p[2]).substance, IRON, "iron put where a piece lies (was {before})");
}

#[test]
fn queued_edits_survive_a_checkpoint() {
    let mut s = fv_wasm::sandbox::scene("ground", 16, 16, 16, 2).unwrap();
    for (seq, fill) in [Fill::Solid { substance: WOOD, moisture: 120, bonds: 0 }, Fill::Water { um: 20_000 }, Fill::Air].into_iter().enumerate() {
        s.schedule(Scheduled { tick: 3, peer: 0, seq: seq as u32, command: Command::Put { x: 5 + seq as u16, y: 5, z: 5, fill, t: celsius(30) } });
    }
    s.step();
    let bytes = fv_core::checkpoint::export(&s);
    let mut r = fv_core::checkpoint::import(&bytes);
    for _ in 0..10 { s.step(); r.step(); assert_eq!(s.hash(), r.hash()) }
    assert_eq!(s.world.get(5, 5, 5).substance, WOOD);
    assert_eq!((s.energy_gap(), s.mass_gap()), (0, 0));
}

#[test]
fn the_view_wire_carries_every_seen_cell() {
    let mut s = Sandbox::new("campfire", 32, 32, 16, 1).unwrap();
    s.step(20);
    let b = s.view();
    assert_eq!(&b[..4], view_wire::MAGIC);
    let n = 32 * 32 * 16;
    // Kind and substance go in runs, and only the cells a camera could see
    // carry numbers (25 bytes or so each): under half what the first form
    // took (2 bytes every cell, 52 each seen one).
    let v = fv_core::view::Viewer::new().view_sim(s.sim());
    let mut seen = 0;
    for z in 0..v.nz { for y in 0..v.ny { for x in 0..v.nx { if view_wire::seen(&v, x, y, z) { seen += 1 } } } }
    assert!(seen > 32 * 32, "{seen} seen");
    let first_form = n * 2 + seen * 52;
    assert!(b.len() * 2 < first_form, "{} bytes, against {first_form} before", b.len());
    assert!(b.len() < seen * 25 + n / 8, "{} bytes for {seen} seen of {n} cells", b.len());
}

/// The world after the tool session, as a fixed hash. CI runs this with
/// and without `phase-timing`: timing reads the wall clock but must never
/// change the world, so both builds must give this hash.
#[test]
fn golden_session_hash_with_or_without_timing() {
    let (hashes, _) = session(80);
    assert_eq!(hashes.last().unwrap(), GOLDEN, "timing {}", cfg!(feature = "phase-timing"));
}
/// (Re-pinned for issue #55: a partly open block's imbalance leaves through
/// all its open inner faces, so the air differs. Re-pinned again when the
/// tools' edits began to make the next tick trace the steady light afresh
/// (`Sim::writes_seen`) instead of depositing the cells' old light: was
/// d321f070e6775e7e. And when a landed cell kept only what its pores hold
/// of the air (WO31 bug 12): was a6f697de275ba33e. And when evaporation,
/// dew and mist were held short of equilibrium (WO31 bugs 13, 14): was
/// c1c04013192b88b7. And when a held torch stopped at the flame's 1 500 K
/// and a shrinking core kept its temperature (WO31 bugs 6, 16): was
/// c8b4e11f5f49d8df. And when a flame reached only fuel gas that could hold
/// a flame sheet (`chem::flammable`): was 9bbcb6c30fd903ed. And, together,
/// when the inner surface was worked out to the cubic millimetre (WO31 bugs
/// 18, 20), mist among blades settled on them, the pressure excess was
/// signed (bug 30) and side sunbeams started at a fresh point each tick:
/// was cd1b7cba67db9054. Blades and leaves with their real surface and the
/// meadow's own stomata: was 9b4bb47745bc809b. And when a flame radiated
/// its fixed share of the gas's heat, its own glow included: was
/// 90f363c3d9921756. And when what falls got no motion but from its fall (bug
/// 89): the same up to tick 18, till the dropped block lands: was
/// c0cce300d05f5ac4. And when steam in a closed solid's pores condensed
/// to equilibrium within the tick (WO31 bug 36; the ground under the torch
/// and round the pond): was 7dfaeaec12087b81. And when open water sent and
/// took radiation in proportion to its depth (WO31 bug 71; the pond): was
/// e5a564241b9620dd. And when the torch must boil off live grass's water
/// before it lights, with no fire from warmth alone (bug 94): was
/// 8c55dea54b7178c0. And for fine fuel that burns what it caught with over
/// its residence time and goes out when it can't hold its own front (the
/// lit rule): was aa6de2ff134a7b97. And when the sky's light came into the box
/// through its sides: was 70a8ad048da6c232. And for a part-full cell's solid
/// being one slab (bug 74): was c5f0bb9632141b3b. And when the air a landing piece
/// puts out came to be shared by the open cells round it (bugs 12, 110): the
/// same up to tick 30, till the dropped block lands, then the air round it, and
/// from there a little everywhere. And, landed together with that, when drops of
/// mist settled on nothing hotter than boiling: the twig under the torch from
/// tick 25, by micrograms: was e994952cf2d66e0d. Those two and bug 74 were made
/// apart; this is all three: without bug 74 it is a29317f4daa6ca1a.)
const GOLDEN: &str = "7f8ef9ebd32d4922";
