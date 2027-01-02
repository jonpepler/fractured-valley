//! The bridge test (WO24 gate; decision 22.1: "a person's weight on a
//! bridge can make it collapse"). A plank bridge across a gap: one person
//! crosses and it holds; a crowd stands on it and it breaks, and they fall.
//! Books exact throughout.

mod common;
use common::DM;
use fv_body::body::*;
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::{Cell, BOND_X};
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

const KG: i64 = 1_000_000_000;
/// A decimetre count as a cell index (the scene is laid out in decimetres,
/// `common`, so it is the same size in metres whatever a cell is).
fn c(dm: usize) -> usize { common::cells(dm as i64) as usize }
/// The banks: x < 12 dm and x ≥ 28 dm, stone up to 2 m (top face at z
/// 20 dm). The gap: 1.6 m with a floor at z 4 dm. The plank: wood, `thick`
/// dm thick under z 20 dm (10 cm for 1), 30 cm wide (y 4..7 dm), from x 10
/// to 30 dm, resting on the banks by 20 cm each side, bonded along its
/// length. The plank's wood decayed: `sound` ‰ of its volatile
/// (structural) matter left, the rest gone (rot eats it; char would stay).
fn scene_rot(thick: usize, sound: i64) -> World { scene_rot_at(0, 40, 12, thick, sound) }

/// [`scene_rot`] with the bridge `dx` dm along x in a box `nx` by `ny` dm
/// (the banks reaching the box's ends).
fn scene_rot_at(dx: usize, nx: usize, ny: usize, thick: usize, sound: i64) -> World {
    let mut w = common::world(nx, ny, 32, 11, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    let mut wood = Cell::solid_of(WOOD, 1000, 120, celsius(15), &subs);
    wood.solid[fv_core::cell::VOLATILE].0 = wood.solid[fv_core::cell::VOLATILE].0 * sound / 1000;
    wood.set_temperature(celsius(15), &subs);
    let set = common::set;
    for z in 0..4 { for y in 0..ny { for x in 0..nx { set(&mut w, x, y, z, stone) } } }
    for z in 4..(20 - thick) { for y in 0..ny { for x in (0..dx + 12).chain(dx + 28..nx) { set(&mut w, x, y, z, stone) } } }
    // Bank tops level with the plank's top beyond it.
    for z in (20 - thick)..20 { for y in 0..ny { for x in (0..dx + 10).chain(dx + 30..nx) { set(&mut w, x, y, z, stone) } } }
    for z in (20 - thick)..20 { for y in 4..7 { for x in dx + 10..dx + 30 { set(&mut w, x, y, z, wood) } } }
    bond_all(&mut w, natural_bonds);
    // Wood bonds to wood only within the plank, so it is one beam.
    for z in c(20 - thick)..c(20) { for y in c(4)..c(7) { for x in c(dx + 10)..c(dx + 30) {
        let k = w.get_mut(x, y, z);
        k.bonds &= BOND_X | if z + 1 < c(20) { fv_core::cell::BOND_Z } else { 0 } | if y + 1 < c(7) { fv_core::cell::BOND_Y } else { 0 };
    } } }
    w
}

fn check(sim: &Sim, bodies: &Bodies, tick: u64) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "world books at tick {tick}");
    assert!(sim.first_impossible().is_none(), "impossible at tick {tick}");
    for b in &bodies.list { assert_eq!(b.gap(), (0, 0), "body {} books at tick {tick}", b.id) }
}

fn plank_cells(sim: &Sim, thick: usize) -> usize {
    let mut n = 0;
    for z in c(20 - thick)..c(20) { for y in c(4)..c(7) { for x in c(12)..c(28) { if sim.world.get(x, y, z).substance == WOOD { n += 1 } } } }
    n
}

/// The scene with `people` standing in the middle of the span (or walking
/// across if `cross`), the plank `thick` dm and rotten: 1 ‰ of its wood
/// sound. (The structure solve carries a one-cell beam on shear alone, so
/// sound wood would hold ~1 MN here; see the note to the engine worker on
/// bending.)
fn setup(thick: usize, people: u64, cross: bool) -> (Sim, Bodies) {
    let mut sim = Sim::new(scene_rot(thick, 1), Sky::NIGHT);
    let mut bodies = Bodies::default();
    for k in 0..people {
        let (x, goal) = if cross { (3 * DM + k as i64 * 60_000, 36 * DM) } else { (18 * DM + (k as i64 % 4) * 100_000 + 50_000, 0) };
        let y = 4 * DM + 50_000 + (k as i64 / 4 % 3) * DM;
        let mut b = Body::new(k + 1, Build::PERSON, 70 * KG, [x, y, 20 * DM], 50_000_000_000);
        b.facing = [1000, 0];
        bodies.add(b);
        if cross { bodies.act(k + 1, Act::WalkTo { goal: [goal, y], speed: mm_s(1_300) }, &mut sim); }
    }
    (sim, bodies)
}

/// One tick: the bodies' loads written, the world's tick, the bodies'.
/// Returns the falls seen.
fn tick(sim: &mut Sim, bodies: &mut Bodies) -> usize {
    bodies.write_loads(&mut sim.world);
    sim.step();
    bodies.step(sim).iter().filter(|(_, o)| matches!(o, Outcome::Fell { .. })).count()
}

/// Run `ticks` ticks of [`setup`], the books checked every tick. Returns
/// (broke, falls seen).
fn run(thick: usize, people: u64, cross: bool, ticks: u64) -> (bool, usize) {
    let (mut sim, mut bodies) = setup(thick, people, cross);
    let full = plank_cells(&sim, thick);
    let mut falls = 0;
    for t in 0..ticks {
        falls += tick(&mut sim, &mut bodies);
        check(&sim, &bodies, t);
    }
    (plank_cells(&sim, thick) < full, falls)
}

#[test]
fn one_person_crosses_and_the_plank_holds() {
    let (broke, falls) = run(1, 1, true, 260);
    assert!(!broke && falls == 0, "broke {broke}, falls {falls}");
}

#[test]
fn a_crowd_on_the_plank_breaks_it_and_falls() {
    let (broke, falls) = run(1, 16, false, 200);
    assert!(broke, "16 people (11 kN) on a 1.6 m span of rotten one-cell plank");
    assert!(falls > 0, "they fell with it");
}

/// One man, dropped onto the plank that holds eight standing: from two metres his landing breaks it, from a hand's
/// breadth it doesn't.
#[test]
fn a_man_who_drops_onto_the_plank_breaks_it() {
    for (dm, breaks) in [(1, false), (20, true)] {
        let (mut sim, mut bodies) = setup(1, 1, false);
        let full = plank_cells(&sim, 1);
        // (Over its middle.)
        bodies.list[0].pos = [20 * DM + 50_000, 5 * DM + 50_000, (20 + dm) * DM];
        bodies.list[0].mode = Mode::Fall { from_z: (20 + dm) * DM };
        for t in 0..60 { tick(&mut sim, &mut bodies); check(&sim, &bodies, t) }
        assert_eq!(plank_cells(&sim, 1) < full, breaks, "from {dm} dm");
    }
}

/// Whether the rotten one-cell plank breaks under `kn` kN on its middle.
fn breaks_under(kn: i64) -> bool {
    let mut sim = Sim::new(scene_rot(1, 1), Sky::NIGHT);
    let full = plank_cells(&sim, 1);
    let loads = mid_loads(kn, 0);
    // Written before every step: the step clears it.
    for _ in 0..30 { sim.world.body_loads = loads.clone(); sim.step() }
    plank_cells(&sim, 1) < full
}

/// The load that breaks it is between six and eight kN: nine to twelve people.
#[test]
fn the_plank_breaks_between_six_and_eight_kilonewtons() {
    assert!(!breaks_under(2) && !breaks_under(6), "it holds eight people");
    assert!(breaks_under(8) && breaks_under(12), "and breaks under twelve");
}

/// And under far more, it breaks too. (From 16 kN up it once didn't break at
/// all: the structure check took any piece sagging over 1 cm for a loose
/// mechanism and broke nothing in it, held up as the plank is. WO31 bug 26,
/// found by WO24.)
#[test]
fn a_load_more_than_enough_breaks_the_plank_too() {
    for kn in [16, 40] { assert!(breaks_under(kn), "holds under a load that is more than enough: {kn} kN") }
}

/// Engine condition 5: the books stay exact through a break under load,
/// every tick, and the break did happen with bodies on it.
#[test]
fn books_exact_through_a_break_under_load() {
    let (mut sim, mut bodies) = setup(1, 16, false);
    let full = plank_cells(&sim, 1);
    let mut broke_at = None;
    for t in 0..200 {
        tick(&mut sim, &mut bodies);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {t}");
        check(&sim, &bodies, t);
        if broke_at.is_none() && plank_cells(&sim, 1) < full { broke_at = Some(t) }
    }
    let t = broke_at.expect("the plank broke under the crowd");
    // It broke on a structure tick (the tick's number before stepping).
    assert_eq!(t % sim.structure_every, 0, "broke at tick {t}");
}

/// The first tick a body stands on the plank's span with nothing in flight.
fn walk_onto_plank(sim: &mut Sim, bodies: &mut Bodies) {
    for _ in 0..400 {
        tick(sim, bodies);
        let on = bodies.list.iter().any(|b| { let f = b.feet_cell(); (c(12) as i64..c(28) as i64).contains(&f[0]) && !matches!(b.mode, Mode::Fall { .. }) });
        if on && !sim.bodies.in_flight() && sim.world.tick % sim.structure_every != 0 { return }
    }
    panic!("nobody reached the plank");
}

/// Engine condition 1: the loads are derived, not saved. Saved mid-walk on
/// the plank and imported, with the bodies cloned, the copy (writing its
/// loads from its bodies before its first step, as before every one) keeps
/// the original's hash tick for tick, through the break. And the loads
/// matter: a third copy that writes none goes its own way.
#[test]
fn checkpoint_mid_walk_keeps_the_hash() {
    let (mut sim, mut bodies) = setup(1, 16, true);
    let full = plank_cells(&sim, 1);
    walk_onto_plank(&mut sim, &mut bodies);
    let bytes = fv_core::checkpoint::export(&sim);
    let mut copy = fv_core::checkpoint::import(&bytes);
    let mut copy_bodies = bodies.clone();
    let mut bare = fv_core::checkpoint::import(&bytes);
    let mut bare_bodies = bodies.clone();
    assert_eq!(copy.hash(), sim.hash(), "the hash on import");
    let mut parted = false;
    for t in 0..240 {
        tick(&mut sim, &mut bodies);
        tick(&mut copy, &mut copy_bodies);
        assert_eq!(copy.hash(), sim.hash(), "hash {t} ticks after the import");
        assert_eq!(copy_bodies.list.iter().map(|b| (b.pos, b.gap())).collect::<Vec<_>>(), bodies.list.iter().map(|b| (b.pos, b.gap())).collect::<Vec<_>>(), "bodies {t} ticks after the import");
        check(&sim, &bodies, t);
        // (The bare copy: the world's tick with no loads written.)
        bare.step();
        bare_bodies.step(&mut bare);
        parted |= bare.hash() != sim.hash();
    }
    assert!(plank_cells(&sim, 1) < full, "the crowd broke the plank after the import");
    assert!(parted, "without the loads the world goes otherwise");
}

// (Engine condition 2, a load waking a sleeping brick: no brick of this
// small box can sleep, every one touching its sides or top; see fv-core's
// `tests/sleep.rs`, `a_body_load_wakes_a_sleeping_brick`.)

/// Engine condition 2: the map lives one tick. The step clears it, so a
/// caller that writes once and stops sees no load at the next check.
#[test]
fn the_step_clears_the_loads() {
    let (mut sim, bodies) = setup(1, 16, false);
    let full = plank_cells(&sim, 1);
    sim.step();
    // Written only on tick 1 (not a structure tick): the checks on ticks
    // 10, 20, 30, 40 see nothing, and the plank holds.
    bodies.write_loads(&mut sim.world);
    assert!(!sim.world.body_loads.is_empty());
    sim.step();
    assert!(sim.world.body_loads.is_empty(), "cleared by the step");
    for _ in 0..40 { sim.step() }
    assert_eq!(plank_cells(&sim, 1), full, "a load from a tick between checks is not seen");
}

/// Engine condition 4: on two levels (`Sim::step_levels`), with every brick
/// refined, the loads reach the structure check the same way: the crowd
/// breaks the plank, the books exact every tick.
#[test]
fn on_two_levels_the_crowd_breaks_the_plank() {
    let (mut sim, mut bodies) = setup(1, 16, false);
    let bricks = sim.world.bricks();
    sim.enable_levels(fv_core::levels::Params { regrid_every: 0, ..Default::default() }, &vec![false; bricks]);
    let full = plank_cells(&sim, 1);
    let mut falls = 0;
    for t in 0..200 {
        falls += tick(&mut sim, &mut bodies);
        check(&sim, &bodies, t);
    }
    assert!(plank_cells(&sim, 1) < full, "the plank broke on two levels");
    assert!(falls > 0, "they fell with it");
}

/// The plank's cells (relative to the bridge's start `dx`, dm) that are wood.
fn plank_wood(sim: &Sim, dx: usize) -> Vec<[usize; 3]> {
    let mut v = Vec::new();
    for z in 0..c(32) { for y in c(4)..c(7) { for x in c(10)..c(30) { if sim.world.get(c(dx) + x, y, z).substance == WOOD { v.push([x, y, z]) } } } }
    v
}

/// The plank's top row of cells (under z 20 dm).
fn top_row() -> usize { c(20) - 1 }

/// `kn` kN on the top of the plank's middle 20 cm by 30 cm (relative to the
/// bridge's start, dm), shared evenly over its cells (six at 10 cm).
fn mid_loads(kn: i64, dx: usize) -> std::collections::BTreeMap<[usize; 3], i64> {
    let mut loads = std::collections::BTreeMap::new();
    let n = ((c(21) - c(19)) * (c(7) - c(4))) as i64;
    for y in c(4)..c(7) { for x in c(dx + 19)..c(dx + 21) { loads.insert([x, y, top_row()], kn * 1_000_000_000 / n); } }
    loads
}

/// The sparse pool's bridge: 3.2 m along (4 bricks at 10 cm), in a box
/// 9.6 m long whose first 1.6 m and last 1.6 m start coarse.
const SDX: usize = 32;
fn sparse_sim() -> Sim {
    let mut sim = Sim::new(scene_rot_at(SDX, 96, 16, 1, 1), Sky::NIGHT);
    // A brick is 8 cells: coarse where it starts under 16 dm or at 80 dm on.
    let start: Vec<bool> = sim.world.index.keys.iter().map(|k| (k[0] as usize * 8) < c(16) || (k[0] as usize * 8) >= c(80)).collect();
    sim.enable_levels(fv_core::levels::Params { sparse: true, ..Default::default() }, &start);
    sim
}

/// Run the plain box and the sparse pool side by side for `ticks` ticks,
/// `kn` kN on the plank's middle from tick `from` (written before every
/// step), the books exact every tick on both and the plank's wood and the
/// unheld cells the same (in the bridge's own coordinates) every tick.
/// With `twin_at`, the sparse pool is also saved after that many ticks and
/// imported, and the copy keeps its hash tick for tick. Returns the tick
/// the plank first lost a cell.
fn plain_and_sparse(kn: i64, from: u64, ticks: u64, twin_at: Option<u64>) -> Option<u64> {
    let mut a = Sim::new(scene_rot_at(0, 40, 16, 1, 1), Sky::NIGHT);
    let mut b = sparse_sim();
    let mut twin: Option<Sim> = None;
    let full = plank_wood(&a, 0);
    assert_eq!(plank_wood(&b, SDX), full);
    let mut broke = None;
    let mut window_checks = 0;
    for t in 0..ticks {
        if twin_at == Some(t) {
            let bytes = fv_core::checkpoint::export(&b);
            let c = fv_core::checkpoint::import(&bytes);
            assert_eq!(c.hash(), b.hash(), "the hash on import");
            twin = Some(c);
        }
        let on = t >= from;
        if on {
            a.world.body_loads = mid_loads(kn, 0);
            b.world.body_loads = mid_loads(kn, SDX);
            if let Some(c) = twin.as_mut() { c.world.body_loads = mid_loads(kn, SDX) }
        }
        // The windowed path is what's under test: on a loaded structure
        // tick the loads lie in a window whose corner isn't the box's, so
        // their window coordinates differ from the box's.
        if on && b.world.tick % b.structure_every == 0 && broke.is_none() {
            let lv = b.levels.as_ref().unwrap();
            assert!(lv.p.sparse && b.world.bricks() < lv.box_bricks(), "a sparse pool, some bricks not resident");
            let inside: Vec<_> = lv.windows.iter().filter(|wn| b.world.body_loads.keys().all(|p| (0..3).all(|k| p[k] / 8 >= wn[0][k] as usize && p[k] / 8 <= wn[1][k] as usize))).collect();
            assert_eq!(inside.len(), 1, "the loads lie in one window: {:?}", lv.windows);
            let o = inside[0][0];
            assert!(o[0] > 0, "the window's corner {o:?} is not the box's");
            window_checks += 1;
        }
        a.step();
        b.step();
        for (s, name) in [(&a, "plain"), (&b, "sparse")] {
            assert_eq!((s.energy_gap(), s.mass_gap()), (0, 0), "{name} books at tick {t}");
            assert!(s.first_impossible().is_none(), "{name} impossible at tick {t}");
        }
        if let Some(c) = twin.as_mut() {
            c.step();
            assert_eq!(c.hash(), b.hash(), "the imported copy's hash at tick {t}");
            assert_eq!((c.energy_gap(), c.mass_gap()), (0, 0), "the copy's books at tick {t}");
            assert!(c.first_impossible().is_none(), "the copy impossible at tick {t}");
        }
        // What the structure left on the bridge (its top row), and every cell of
        // wood until a broken piece lands: where pieces land differs with
        // levels by design (fv-core `tests/falls.rs`: they tumble through
        // air carried at 40 cm).
        let landed = |s: &Sim, dx: usize| plank_wood(s, dx).iter().any(|p| p[2] < top_row());
        if landed(&a, 0) || landed(&b, SDX) {
            let top = |s: &Sim, dx: usize| plank_wood(s, dx).into_iter().filter(|p| p[2] == top_row()).collect::<Vec<_>>();
            assert_eq!(top(&b, SDX), top(&a, 0), "the plank on the bridge at tick {t}");
        } else {
            assert_eq!(plank_wood(&b, SDX), plank_wood(&a, 0), "the plank at tick {t}");
        }
        let ub: std::collections::BTreeSet<[usize; 3]> = b.bodies.unheld.iter().map(|p| [p[0] - c(SDX), p[1], p[2]]).collect();
        assert_eq!(ub, a.bodies.unheld, "unheld at tick {t}");
        if broke.is_none() && plank_wood(&a, 0) != full { broke = Some(t) }
    }
    if from < ticks && broke.is_none() { assert!(window_checks > 0, "a loaded structure tick ran in a window") }
    broke
}

/// Engine's condition (WO24 review): a body load on a plank inside a fine
/// window of the sparse pool (each window solved in its own world, the
/// loads moved into its coordinates) bends or breaks it exactly as in a
/// plain box: 6 kN on the rotten plank holds in both, 12 kN breaks it in
/// both on the same tick with the same cells, unheld the same every tick,
/// the wood the same every tick until the broken pieces land; the sparse
/// pool saved and imported before the break keeps its hash every tick
/// through it; the books exact throughout. And with no load it holds.
#[test]
fn a_load_in_a_sparse_window_acts_as_in_a_plain_box() {
    assert_eq!(plain_and_sparse(6, 0, 45, None), None, "6 kN holds");
    assert_eq!(plain_and_sparse(0, 99, 45, None), None, "no load holds");
    let broke = plain_and_sparse(12, 13, 60, Some(16)).expect("12 kN breaks the plank");
    assert_eq!(broke, 20, "on the first structure tick under the load");
}
