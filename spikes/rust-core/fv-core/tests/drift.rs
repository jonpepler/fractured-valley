//! Air in a box with nothing in it that makes or takes gas stays at its
//! background density under a breeze (issue #36), at 10 cm and on the
//! coarse level: a uniform wind through an empty box, and a breeze over a
//! stone floor (one not on the flow's 20 cm blocks) and a sharp ramp.
//!
//! Interim gate: while the wind blows, N₂ in every open cell stays within
//! 2 % of its background, and within 0.2 % on average over the open cells
//! (a breeze's own pressure, ρv²/2, is ~10⁻⁶ of it). The books stay exact
//! and nothing goes negative. A 5 m/s wind has looser regression gates
//! for now (#36b; #36c brings it to the interim gate).
//!
//! `cargo test --release -p fv-core --test drift -- --nocapture` prints the measurements.

use fv_core::cell::Cell;
use fv_core::levels::{Params, R};
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

const N2: usize = Gas::Nitrogen as usize;
const NX: usize = 64;
const NY: usize = 16;
const NZ: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ground {
    /// Nothing: air from the floor up.
    Empty,
    /// Stone below z = 5 (the first open cells share a 20 cm block with stone).
    Floor,
    /// Stone below z = 5, rising at 45° from x = 16 to a shelf at z = 17.
    Ramp,
}

/// Stone up to (not including) this height at column x.
fn ground_h(g: Ground, x: usize) -> usize {
    match g {
        Ground::Empty => 0,
        Ground::Floor => 5,
        Ground::Ramp => 5 + x.saturating_sub(16).min(12),
    }
}

/// A 6.4 × 1.6 × 3.2 m box at 15 °C at night, wind `wind` mm/s at its sides.
fn scene(g: Ground, wind: [i64; 2]) -> Sim { scene_wide(g, wind, NY) }

/// [`scene`], `ny` cells wide.
fn scene_wide(g: Ground, wind: [i64; 2], ny: usize) -> Sim {
    let mut w = World::new(NX, ny, NZ, 3, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 0, celsius(15), &subs);
    for z in 0..NZ { for y in 0..ny { for x in 0..NX { if z < ground_h(g, x) { w.set(x, y, z, stone) } } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    sim.flow.wind_mean = wind;
    sim.books = fv_core::ledger::Books::open(&sim.world);
    sim
}

/// Max and mean |N₂ − background| / background (%) over the open 10 cm
/// cells (a whole cell of gas room), and whether any gas is negative.
fn fine_drift(sim: &Sim) -> (f64, f64, bool) {
    let w = &sim.world;
    let bg = FRESH_AIR[N2].0 as f64;
    let (mut mx, mut sum, mut n, mut neg) = (0f64, 0f64, 0f64, false);
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
        let c = w.get(x, y, z);
        neg |= c.gas.iter().any(|m| m.0 < 0);
        if !(c.permeable(&w.subs) && c.gas_volume_ml(&w.subs) == CELL_VOLUME_ML) { continue }
        let d = (c.gas[N2].0 as f64 - bg).abs() / bg * 100.0;
        mx = mx.max(d);
        sum += d;
        n += 1.0;
    }}}
    (mx, sum / n.max(1.0), neg)
}

/// The local wind peak (#55): the fastest air across any 10 cm cell face,
/// as carrying moves it (a face inside a partly closed block balanced), over
/// the wind at the box's sides this tick, with gusts. Also where it is.
/// Standing gate: at most [`PEAK_GATE`] in a steady wind.
fn peak_ratio(sim: &Sim) -> (f64, [usize; 3], usize) {
    let w = &sim.world;
    let wind = ((sim.flow.wind[0] as f64).powi(2) + (sim.flow.wind[1] as f64).powi(2)).sqrt().max(1.0);
    let (mut best, mut at) = (0i64, ([0; 3], 0));
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
        if !w.get(x, y, z).permeable(&w.subs) { continue }
        for axis in 0..3 {
            let mut q = [x, y, z];
            q[axis] += 1;
            if q[axis] >= [w.nx, w.ny, w.nz][axis] || !w.get(q[0], q[1], q[2]).permeable(&w.subs) { continue }
            let v = sim.flow.face_in(w, x as i64, y as i64, z as i64, axis).abs();
            if v > best { best = v; at = ([x, y, z], axis) }
        }
    }}}
    (best as f64 / wind, at.0, at.1)
}

/// [`peak_ratio`]'s standing gate (#55, the lead): ideal flow round a
/// cylinder already doubles the wind at its sides, and a square trunk's
/// corners and separated flow go higher; the 6× jet of #36's tree-only
/// balance fails. It was 2.5×; 2.75× since 24 Dec 2026 (the lead), when
/// grass got its real blade surface, three times as much, and so three times
/// the drag. That leaves about 10 % over the peak of today, so a flow
/// regression of that size still fails. Beside the valley's trunk, with the
/// old drag put back on one kind of plant at a time:
///
/// | Old drag on | Peak |
/// |---|---|
/// | nothing | 2.51× |
/// | leaves | 2.51× |
/// | grass | 2.48× |
/// | both, or before the change | 2.48× |
const PEAK_GATE: f64 = 2.75;

/// The same over the coarse level's open 40 cm cells (64 open children).
fn coarse_drift(sim: &Sim) -> (f64, f64, bool) {
    let lv = sim.levels.as_ref().unwrap();
    let w = &sim.world;
    let bg = (FRESH_AIR[N2].0 * (R * R * R) as i64) as f64;
    let (mut mx, mut sum, mut n, mut neg) = (0f64, 0f64, 0f64, false);
    for c in 0..lv.coarse.len() {
        neg |= lv.coarse[c][..GASES].iter().any(|&m| m < 0);
        let c3 = lv.cxyz(c);
        let room: i64 = (0..R * R * R).map(|k| w.get(c3[0] * R + k % R, c3[1] * R + k / R % R, c3[2] * R + k / (R * R)).gas_volume_ml(&w.subs)).sum();
        if room != CELL_VOLUME_ML * (R * R * R) as i64 { continue }
        let d = (lv.coarse[c][N2] as f64 - bg).abs() / bg * 100.0;
        mx = mx.max(d);
        sum += d;
        n += 1.0;
    }
    (mx, sum / n.max(1.0), neg)
}

/// Worst max and worst mean drift (%) over `ticks` ticks, at 10 cm or with
/// every brick coarse; checks the books stay exact and nothing goes negative.
fn run(label: &str, g: Ground, wind: [i64; 2], ticks: u64, coarse: bool) -> (f64, f64) { run_change(label, g, wind, None, ticks, coarse) }

/// [`run`], the wind changing to `change.1` at tick `change.0` (it eases in,
/// `flow::WIND_RAMP`).
fn run_change(label: &str, g: Ground, wind: [i64; 2], change: Option<(u64, [i64; 2])>, ticks: u64, coarse: bool) -> (f64, f64) {
    let mut sim = scene(g, wind);
    if coarse {
        let n = sim.world.bricks();
        sim.enable_levels(Params { regrid_every: 0, ..Params::default() }, &vec![true; n]);
    }
    let (mut worst, mut worst_mean, mut at) = (0f64, 0f64, 0);
    let mut peak = (0f64, [0usize; 3], 0usize, 0u64);
    for t in 1..=ticks {
        if let Some((at, to)) = change { if t == at { sim.flow.wind_mean = to } }
        sim.step();
        let (mx, mean, neg) = if coarse { coarse_drift(&sim) } else { fine_drift(&sim) };
        assert!(!neg, "{label}: negative gas at tick {t}");
        if mx > worst { worst = mx; at = t }
        worst_mean = worst_mean.max(mean);
        if !coarse && t > 30 && t % 10 == 0 {
            let (r, p, axis) = peak_ratio(&sim);
            if r > peak.0 { peak = (r, p, axis, t) }
        }
    }
    if !coarse { eprintln!("{label}: wind peak {:.2}× at {:?} axis {} tick {}", peak.0, peak.1, peak.2, peak.3) }
    if !coarse { assert!(peak.0 <= PEAK_GATE, "{label}: local wind peak {:.2}× the wind at {:?} (axis {}), over {PEAK_GATE}×", peak.0, peak.1, peak.2) }
    assert_eq!(sim.mass_gap(), 0, "{label}: mass books");
    assert_eq!(sim.energy_gap(), 0, "{label}: energy books");
    eprintln!("{label}: {ticks} ticks, worst max {worst:.4} % (tick {at}), worst mean {worst_mean:.4} %");
    (worst, worst_mean)
}

fn gate(label: &str, g: Ground, ticks: u64) {
    for coarse in [false, true] {
        let l = format!("{label} ({})", if coarse { "40 cm" } else { "10 cm" });
        let (mx, mean) = run(&l, g, [500, 120], ticks, coarse);
        assert!(mx <= 2.0, "{l}: max {mx:.4} % over the interim gate of 2 %");
        assert!(mean <= 0.2, "{l}: mean {mean:.4} % over the interim gate of 0.2 %");
    }
}

#[test]
fn a_uniform_wind_through_an_empty_box_stays_at_background() { gate("empty box, 0.5 m/s", Ground::Empty, 300) }

#[test]
fn a_breeze_over_a_floor_off_the_flow_blocks_stays_at_background() { gate("floor at z5, 0.5 m/s", Ground::Floor, 150) }

#[test]
fn a_breeze_over_a_sharp_ramp_stays_at_background() { gate("45° ramp, 0.5 m/s", Ground::Ramp, 150) }

/// Where a room's door is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Door { None, Windward, Side, Hole }

/// A room of stone 1 cell thick in a box 3.2 m wide: its walls at x = 16
/// and 47, y = 8 and 23 and its roof at z = 23 (over the floor), each in the
/// first or last layer of an 80 cm block of the coarse flow (so the coarse
/// level sees the room closed too: a 40 cm cell or 80 cm block holding a
/// wall in its middle holds air from both sides of it). A door 0.4 m wide
/// and 0.8 m high in the wall facing the wind (x = 16, y 14..18) or in a
/// side wall along it (y = 8, x 28..32), or none. Bonded at 10 cm, so the
/// walls and roof stand; on the coarse level (whose solids are frozen, and
/// which holds no bonds) unbonded, with the structure check off.
/// The wind over the room, mm/s: along x only, so the side wall's door is
/// along the wind and the windward wall's faces it.
const ROOM_WIND: [i64; 2] = [500, 0];

fn room(door: Door, bonded: bool) -> Sim {
    let mut sim = scene_wide(Ground::Floor, ROOM_WIND, 32);
    let subs = sim.world.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 0, celsius(15), &subs);
    for z in 5..=23 { for y in 8..=23 { for x in 16..=47 {
        let wall = x == 16 || x == 47 || y == 8 || y == 23 || z == 23;
        let doorway = z < 13 && match door { Door::None => false, Door::Windward => x == 16 && (14..18).contains(&y), Door::Side => y == 8 && (28..32).contains(&x), Door::Hole => x == 16 && y == 16 && z == 8 };
        if wall && !doorway { sim.world.set(x, y, z, stone) }
    }}}
    if bonded { fv_core::scene::bond_all(&mut sim.world, fv_core::scene::natural_bonds) } else {
        sim.world.tick = 1;
        sim.structure_every = u64::MAX;
    }
    sim.books = fv_core::ledger::Books::open(&sim.world);
    sim
}

/// A sparse pool's window whose edge falls in the closed room's air (its
/// 10 cm cells x 16..39, the room's walls at x 16 and 47): the room's air
/// there is as sheltered as in the whole box (no wind reaches it), and the
/// air outside the room in the window is exposed. A window's sides, top and
/// floor inside the box take the coarse level's exposure beyond them, not
/// the box's wind (issue #36's review).
#[test]
fn a_window_whose_edge_falls_in_a_closed_room_leaves_its_air_sheltered() {
    let mut sim = room(Door::None, false);
    let coarse: Vec<bool> = sim.world.index.keys.iter().map(|k| !(k[0] == 3 && (1..=2).contains(&k[1]) && k[2] == 1)).collect();
    sim.enable_levels(Params { sparse: true, regrid_every: 0, ..Params::default() }, &coarse);
    for _ in 0..8 { sim.step() }
    let f = &sim.flow;
    let o = f.edge.as_ref().expect("a window").origin;
    assert!(o[0] + 2 * f.cx as i64 <= 47, "the window's edge in the room: {o:?}, {} blocks along x", f.cx);
    let (mut inside, mut outside) = (Vec::new(), Vec::new());
    for bz in 0..f.cz { for by in 0..f.cy { for bx in 0..f.cx {
        let c = [o[0] + 2 * bx as i64, o[1] + 2 * by as i64, o[2] + 2 * bz as i64];
        let d = f.exposure.dist[(bz * f.cy + by) * f.cx + bx];
        if (18..=44).contains(&c[0]) && (10..=20).contains(&c[1]) && (6..=20).contains(&c[2]) { inside.push(d) }
        if c[1] <= 4 && c[2] >= 6 { outside.push(d) }
    }}}
    eprintln!("window over the room: {} blocks inside, nearest {:?}; {} outside, nearest {:?}", inside.len(), inside.iter().min(), outside.len(), outside.iter().min());
    assert!(!inside.is_empty() && inside.iter().all(|&d| d as usize == fv_core::flow::EXPOSE_REACH), "the room's air in the window is sheltered: {inside:?}");
    assert!(outside.iter().any(|&d| d == 0), "the air outside the room is exposed");
}

/// The gas (µg) the closed room holds: its 40 cm cells x 4..=11, y 2..=5,
/// z 1..=5 (10 cm cells x 16..47, y 8..23, z 4..23: its air, walls, roof
/// and the floor's top layer), counted as the world holds it: at 10 cm its
/// cells; on two levels its coarse cells the fine level doesn't cover and
/// the fine level's cells (not the coarse bricks' ghosts). Read between
/// coarse steps, when nothing is owed between the levels.
fn room_gas(sim: &Sim) -> i64 {
    let gas = |c: &Cell| c.gas.iter().map(|m| m.0).sum::<i64>();
    let inside = |x: usize, y: usize, z: usize| (16..=47).contains(&x) && (8..=23).contains(&y) && (4..=23).contains(&z);
    let w = &sim.world;
    let Some(lv) = sim.levels.as_deref() else {
        return (4..=23).flat_map(|z| (8..=23).flat_map(move |y| (16..=47).map(move |x| (x, y, z)))).map(|(x, y, z)| gas(&w.get(x, y, z))).sum();
    };
    assert_eq!(lv.sub, 0, "between coarse steps");
    let mut m = 0i64;
    for c in 0..lv.coarse.len() {
        let c3 = lv.cxyz(c);
        if !lv.covered(c) && inside(c3[0] * R, c3[1] * R, c3[2] * R) { m += lv.coarse[c][..GASES].iter().sum::<i64>() }
    }
    for b in 0..w.bricks() {
        if lv.is_coarse_key(w.index.keys[b]) { continue }
        let (ox, oy, oz) = w.brick_origin(b);
        for l in 0..fv_core::world::BRICK_CELLS {
            let (lx, ly, lz) = World::local_xyz(l);
            let (x, y, z) = (ox + lx, oy + ly, oz + lz);
            if inside(x, y, z) { m += gas(&w.get(x, y, z)) }
        }
    }
    m
}

/// A closed room in the wind on a sparse pool, with a window inside it
/// (10 cm cells x 24..31, y 8..23, z 8..15, its side walls' middles) and
/// the rest of the room and the air outside on the coarse level: no gas
/// passes its walls, to the microgram, at every coarse step over 150 ticks
/// (issue #51: the coarse faces pushed and mixed air through a wall of
/// solid children, as if the face were open, and the room gained 0.13 %).
/// The air in the window stays as still as the whole box's (at rest there):
/// within 0.5 mm/s (the roof's cooling to the night sky, given to the 40 cm
/// cells' air, once drew air to the room's top and stirred it at 3 mm/s).
#[test]
fn a_closed_room_on_a_sparse_pool_keeps_its_gas_exactly() {
    let mut sim = room(Door::None, false);
    let coarse: Vec<bool> = sim.world.index.keys.iter().map(|k| !(k[0] == 3 && (1..=2).contains(&k[1]) && k[2] == 1)).collect();
    sim.enable_levels(Params { sparse: true, regrid_every: 0, ..Params::default() }, &coarse);
    let m0 = room_gas(&sim);
    let mut gains = Vec::new();
    for t in 1..=150u64 {
        sim.step();
        if sim.levels.as_ref().unwrap().sub == 0 { gains.push((t, room_gas(&sim) - m0)) }
    }
    eprintln!("closed room on a sparse pool: {} µg of gas, gained {:?} µg at ticks {:?}", m0, gains.iter().map(|g| g.1).filter(|&g| g != 0).collect::<Vec<_>>(), gains.iter().filter(|g| g.1 != 0).map(|g| g.0).collect::<Vec<_>>());
    assert!(gains.iter().all(|g| g.1 == 0), "the room's gas changed: {gains:?}");
    assert_eq!(sim.mass_gap(), 0);
    // The window's air inside the room (10 cm cells x 25..38, y 10..21,
    // z 9..14), as still as the whole box's.
    let cv = fv_core::transport::CellVelocity::new(&sim.world, &sim.flow);
    let f = |x: i64, y: i64, z: i64, a: usize| fv_core::transport::FaceVelocity::face(&cv, x, y, z, a);
    let (mut sum, mut n) = (0f64, 0f64);
    for z in 9..15i64 { for y in 10..22i64 { for x in 25..39i64 {
        let c = |a: usize| { let mut q = [x, y, z]; q[a] -= 1; (f(x, y, z, a) + f(q[0], q[1], q[2], a)) as f64 / 2.0 };
        sum += (c(0).powi(2) + c(1).powi(2) + c(2).powi(2)).sqrt();
        n += 1.0;
    }}}
    eprintln!("closed room on a sparse pool: the window's air in the room at {:.2} mm/s", sum / n);
    assert!(sum / n <= 0.5, "the closed room's air moves at {:.2} mm/s", sum / n);
}

/// Mean air speed (mm/s) over the last 50 of 150 ticks in the room's cells
/// `inside(x, y)` picks: at 10 cm from the faces carrying uses (the cells
/// inside the walls), on the coarse level from the coarse flow's faces of
/// the 40 cm cells wholly inside the walls (`inside` of their first cell).
fn room_speed(door: Door, coarse: bool, inside: &dyn Fn(usize, usize) -> bool) -> f64 {
    let mut sim = room(door, !coarse);
    if coarse {
        let n = sim.world.bricks();
        sim.enable_levels(Params { regrid_every: 0, ..Params::default() }, &vec![true; n]);
    }
    let (mut sum, mut cnt) = (0f64, 0f64);
    for t in 1..=150 {
        sim.step();
        if t <= 100 { continue }
        let speed = |f: &dyn Fn(i64, i64, i64, usize) -> i64, x: i64, y: i64, z: i64| -> f64 {
            let c = |a: usize| { let mut q = [x, y, z]; q[a] -= 1; (f(x, y, z, a) + f(q[0], q[1], q[2], a)) as f64 / 2.0 };
            (c(0).powi(2) + c(1).powi(2) + c(2).powi(2)).sqrt()
        };
        if coarse {
            let lv = sim.levels.as_ref().unwrap();
            let f = |x: i64, y: i64, z: i64, a: usize| lv.flow.cell_face(x, y, z, a);
            // 40 cm cells wholly inside: x 20..44, y 12..20, z 8..20.
            for cz in 2..5 { for cy in 3..5 { for cx in 5..11 {
                if !inside(cx * R, cy * R) { continue }
                sum += speed(&f, cx as i64, cy as i64, cz as i64);
                cnt += 1.0;
            }}}
        } else {
            let cv = fv_core::transport::CellVelocity::new(&sim.world, &sim.flow);
            let f = |x: i64, y: i64, z: i64, a: usize| fv_core::transport::FaceVelocity::face(&cv, x, y, z, a);
            for z in 5..23 { for y in 9..23 { for x in 17..47 {
                if !inside(x, y) { continue }
                sum += speed(&f, x as i64, y as i64, z as i64);
                cnt += 1.0;
            }}}
        }
    }
    assert_eq!(sim.mass_gap(), 0);
    sum / cnt.max(1.0)
}

fn level(coarse: bool) -> &'static str { if coarse { "40 cm" } else { "10 cm" } }

#[test]
fn a_closed_rooms_air_stays_still_in_the_wind() {
    let v: Vec<f64> = [false, true].map(|coarse| {
        let v = room_speed(Door::None, coarse, &|_, _| true);
        eprintln!("closed room ({}): mean speed inside {v:.2} mm/s", level(coarse));
        v
    }).to_vec();
    for v in v { assert!(v <= 5.0, "a closed room's air moves at {v:.2} mm/s") }
}

/// The far half of a room from its door stays within 5 mm/s, whether the
/// door faces the wind (a jet comes in, turns and goes back out near the
/// door) or sits in a side wall along it.
#[test]
fn the_far_half_of_a_room_with_an_open_door_stays_nearly_still() {
    let mut bad = Vec::new();
    for coarse in [false, true] {
        let near = room_speed(Door::Windward, coarse, &|x, _| x < 32);
        let far = room_speed(Door::Windward, coarse, &|x, _| x >= 32);
        eprintln!("door facing the wind ({}): mean speed in the near half {near:.2} mm/s, the far half {far:.2} mm/s", level(coarse));
        if far > 5.0 { bad.push(format!("windward door, {}: {far:.2} mm/s", level(coarse))) }
        // (Its far half: y 16..23; on the coarse level the 40 cm cells y 16..20.)
        let near = room_speed(Door::Side, coarse, &|_, y| y < 16);
        let far = room_speed(Door::Side, coarse, &|_, y| y >= 16);
        eprintln!("door in a side wall ({}): mean speed in the near half {near:.2} mm/s, the far half {far:.2} mm/s", level(coarse));
        if far > 5.0 { bad.push(format!("side door, {}: {far:.2} mm/s", level(coarse))) }
    }
    assert!(bad.is_empty(), "the far half of a room with a door: {bad:?}");
}

/// #36b's 5 m/s regression gates (the lead, 17 Dec): at 40 cm, worst
/// [`FIVE_COARSE`]; at 10 cm, in a wind that rises to 5 m/s (it eases in),
/// [`FIVE_FINE_RAMPED`]. Worst cell % and mean %. Today's level and a
/// margin, not the interim 2 % / 0.2 %: the 40 cm drift at 5 m/s (8.7 % on
/// the floor, 11 % on the ramp; a 5 m/s wind's own pressure is ~0.015 %)
/// is #36c, to be fixed in the N-level refactor to 2 % / 0.2 %.
const FIVE_COARSE: (f64, f64) = (12.0, 3.0);
const FIVE_FINE_RAMPED: (f64, f64) = (8.0, 0.6);

/// 5 m/s from still air (gusts to 7 m/s): at 40 cm within
/// [`FIVE_COARSE`]; at 10 cm the wind starting at once (9.6–11.3 % at tick
/// 1, the box's sides pushing still air) is logged only (see the ramped
/// test). The books stay exact and nothing goes negative.
#[test]
fn a_five_metre_wind_is_measured() {
    for g in [Ground::Floor, Ground::Ramp] {
        for coarse in [false, true] {
            let l = format!("{g:?}, 5 m/s ({})", if coarse { "40 cm" } else { "10 cm" });
            let (mx, mean) = run(&l, g, [5_000, 1_200], 300, coarse);
            if coarse { assert!(mx <= FIVE_COARSE.0 && mean <= FIVE_COARSE.1, "{l}: max {mx:.4} %, mean {mean:.4} %, over {FIVE_COARSE:?}") }
        }
    }
}

/// The wind rising from 0.5 to 5 m/s at tick 30 (#36b's ramped change: it
/// eases in over 9 s, `flow::WIND_RAMP`): within [`FIVE_FINE_RAMPED`] at
/// 10 cm and [`FIVE_COARSE`] at 40 cm.
#[test]
fn a_wind_rising_to_five_metres_stays_near_its_background() {
    for g in [Ground::Floor, Ground::Ramp] {
        for coarse in [false, true] {
            let l = format!("{g:?}, 0.5 to 5 m/s ({})", if coarse { "40 cm" } else { "10 cm" });
            let (mx, mean) = run_change(&l, g, [500, 120], Some((30, [5_000, 1_200])), 330, coarse);
            let gate = if coarse { FIVE_COARSE } else { FIVE_FINE_RAMPED };
            assert!(mx <= gate.0 && mean <= gate.1, "{l}: max {mx:.4} %, mean {mean:.4} %, over {gate:?}");
        }
    }
}

/// `FV_ROOM_STILL=<dir>`: writes the 10 cm speed field of the rooms with a
/// door at tick 150, plan view at z = 8 (0.3 m over the floor), as
/// `<dir>/room-<door>.csv` (x, y, u, v, w in mm/s), for a look at it.
#[test]
fn room_still() {
    let Ok(dir) = std::env::var("FV_ROOM_STILL") else { return };
    for door in [Door::Windward, Door::Side] {
        let mut sim = room(door, true);
        for _ in 0..150 { sim.step() }
        let cv = fv_core::transport::CellVelocity::new(&sim.world, &sim.flow);
        let f = |x: i64, y: i64, z: i64, a: usize| fv_core::transport::FaceVelocity::face(&cv, x, y, z, a);
        let mut out = String::from("x,y,u,v,w,solid\n");
        let z = 8i64;
        for y in 0..sim.world.ny as i64 { for x in 0..sim.world.nx as i64 {
            let c = |a: usize| { let mut q = [x, y, z]; q[a] -= 1; (f(x, y, z, a) + f(q[0], q[1], q[2], a)) as f64 / 2.0 };
            let solid = !sim.world.get(x as usize, y as usize, z as usize).permeable(&sim.world.subs);
            out += &format!("{x},{y},{},{},{},{}\n", c(0), c(1), c(2), solid as u8);
        }}
        std::fs::write(format!("{dir}/room-{door:?}.csv"), out).unwrap();
    }
}

/// A room with a door facing the wind, or a hut with a 10 cm hole, over
/// `ticks` (a multiple of 300): per third, the fastest face in the opening
/// (mm/s) and the room's gas swing (largest less smallest total, ppm of
/// the mean). `steady`: the wind held at 500 mm/s, without its gusts.
fn opening_series(door: Door, ticks: u64, steady: bool) -> ([i64; 3], [i64; 3]) {
    let mut sim = room(door, true);
    let third = ticks / 3;
    let (mut peak, mut lo, mut hi) = ([0i64; 3], [i64::MAX; 3], [i64::MIN; 3]);
    let cells: Vec<(i64, i64)> = match door { Door::Hole => vec![(16, 8)], _ => (14..18).flat_map(|y| (5..13).map(move |z| (y, z))).collect() };
    for t in 0..ticks {
        if steady {
            // The flow's gust this tick (`Flow::step`), and the mean that cancels it.
            let w = &sim.world;
            let g = (fv_core::rng::hash(w.seed, w.tick / 40, 0, 0x91) % 801) as i64 - 400;
            let m = (300..1_000).find(|&m| m + m * g / 1000 >= ROOM_WIND[0]).unwrap();
            // Held there, not ramped to (`flow::WIND_RAMP`).
            sim.flow.wind_mean = [m, 0];
            sim.flow.wind_now = Some([m, 0]);
        }
        sim.step();
        let b = (t / third) as usize;
        let cv = fv_core::transport::CellVelocity::new(&sim.world, &sim.flow);
        let f = |x: i64, y: i64, z: i64| fv_core::transport::FaceVelocity::face(&cv, x, y, z, 0).abs();
        let m = cells.iter().map(|&(y, z)| f(16, y, z).max(f(15, y, z))).max().unwrap();
        peak[b] = peak[b].max(m);
        let mass: i64 = (17..47).flat_map(|x| (9..23).flat_map(move |y| (5..23).map(move |z| (x, y, z)))).map(|(x, y, z)| sim.world.get(x, y, z).gas_mass().0).sum();
        lo[b] = lo[b].min(mass);
        hi[b] = hi[b].max(mass);
    }
    assert_eq!(sim.mass_gap(), 0);
    (peak, core::array::from_fn(|b| (hi[b] - lo[b]) * 1_000_000 / ((hi[b] + lo[b]) / 2).max(1)))
}

/// In a gusty wind a room breathing through its door, or a hut through a
/// 10 cm hole, stays bounded: the opening's fastest flow in the last third
/// of 30 s no faster than in the first, and the room's gas within 0.05 %
/// in the last two thirds. The first third holds the filling (a wind
/// switched on over still air), bounded on its own at 0.055 %: with the
/// over term softened to six ticks (`flow::OVER_TICKS`, which takes the
/// steady hut's ringing from ±213 to ±8 mm/s) the room with its door to
/// the wind fills a little further before it settles, [510, 374, 277] ppm
/// by third against [427, 353, 279] at four. (Before the pressure solve's
/// coarse correction, the room breathed in a growing oscillation, its gas
/// swinging ±2 %: issue #36.)
#[test]
fn a_room_breathing_through_its_door_in_gusts_stays_bounded() {
    let mut bad = Vec::new();
    for door in [Door::Windward, Door::Hole] {
        let (peak, swing) = opening_series(door, 600, false);
        eprintln!("{door:?} in gusts, 600 ticks: opening's fastest per third {peak:?} mm/s, gas swing {swing:?} ppm");
        if peak[2] > peak[0] || swing[0] > 550 || swing[1..].iter().any(|&s| s > 500) { bad.push(format!("{door:?}: {peak:?} mm/s, {swing:?} ppm")) }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// In a steady wind the exchange through the door or hole dies away: the
/// last third's fastest flow at most half the first third's. (The start
/// is a wind switched on over still air, so the first third holds the
/// filling; a door facing a steady wind settles to a stagnant pocket, the
/// room at the door's stagnation pressure, with no net flow left to drive
/// any: half is a loose bound on a decay that should be much faster.)
#[test]
fn a_room_breathing_through_its_door_in_a_steady_wind_settles() {
    let mut bad = Vec::new();
    for door in [Door::Windward, Door::Hole] {
        let (peak, swing) = opening_series(door, 600, true);
        eprintln!("{door:?} in a steady wind, 600 ticks: opening's fastest per third {peak:?} mm/s, gas swing {swing:?} ppm");
        if peak[2] * 2 > peak[0] { bad.push(format!("{door:?}: {peak:?} mm/s")) }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// In a steady wind a hut's 10 cm hole, or a door facing the wind, rings
/// down: over the last 60 ticks (two of the ringing's former periods) each
/// of the opening's faces swings by at most a tenth of the first third's
/// fastest flow (half its largest less its smallest: a steady draught in at
/// one part of a door and out at another is not ringing), and over the
/// last third the room's gas stays within 10 ppm of a straight line fitted
/// to it. (The line is logged: the room's air cools a little at night and
/// more comes in, slowly, which is not ringing.) Pushed in and out by the
/// over term through the hole, with the pressure solve's push lagging the
/// room's excess, the hut rang at ±210 mm/s, its gas swinging ±60 ppm,
/// undamped (issue #36).
/// `FV_OPENING_TRACE=1` logs the opening every 10 ticks.
#[test]
fn an_opening_in_a_steady_wind_rings_down() {
    let mut bad = Vec::new();
    for door in [Door::Hole, Door::Windward] {
        let r = ring_down(door, 600);
        eprintln!("{door:?} in a steady wind, 600 ticks: opening's fastest in the first third {} mm/s, its swing in the last 60 ticks ±{} mm/s; the room's gas in the last third {} ppm about its trend of {:+} ppm per 100 ticks", r.first, r.last, r.swing, r.trend);
        if r.last * 10 > r.first || r.swing > 10 { bad.push(format!("{door:?}: {} → ±{} mm/s, {} ppm", r.first, r.last, r.swing)) }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// What [`ring_down`] measures.
struct RingDown {
    /// The opening's fastest face in the first third, mm/s.
    first: i64,
    /// Its faces' largest swing in the last 60 ticks (half the largest less the smallest), mm/s.
    last: i64,
    /// The room's gas in the last third: its largest departure either side
    /// of the least-squares line through it (the larger less the smaller),
    /// and the line's slope, ppm of the mean (per 100 ticks).
    swing: i64,
    trend: i64,
}

/// [`opening_series`] in a steady wind.
fn ring_down(door: Door, ticks: u64) -> RingDown {
    let mut sim = room(door, true);
    let trace = std::env::var("FV_OPENING_TRACE").is_ok();
    let mut first = 0i64;
    let mut masses: Vec<i64> = Vec::new();
    // The opening's cells (y, z).
    let cells: Vec<(i64, i64)> = match door { Door::Hole => vec![(16, 8)], _ => (14..18).flat_map(|y| (5..13).map(move |z| (y, z))).collect() };
    let (mut fmin, mut fmax) = (vec![i64::MAX; cells.len()], vec![i64::MIN; cells.len()]);
    for t in 0..ticks {
        // The flow's gust this tick (`Flow::step`), and the mean that cancels it.
        let w = &sim.world;
        let g = (fv_core::rng::hash(w.seed, w.tick / 40, 0, 0x91) % 801) as i64 - 400;
        let m = (300..1_000).find(|&m| m + m * g / 1000 >= ROOM_WIND[0]).unwrap();
        // Held there, not ramped to (`flow::WIND_RAMP`).
        sim.flow.wind_mean = [m, 0];
        sim.flow.wind_now = Some([m, 0]);
        sim.step();
        let cv = fv_core::transport::CellVelocity::new(&sim.world, &sim.flow);
        let f = |x: i64, y: i64, z: i64| fv_core::transport::FaceVelocity::face(&cv, x, y, z, 0);
        // Each cell's faster face: the opening's (x = 15|16) or the next (16|17).
        let v: Vec<i64> = cells.iter().map(|&(y, z)| if f(16, y, z).abs() > f(15, y, z).abs() { f(16, y, z) } else { f(15, y, z) }).collect();
        if t < ticks / 3 { first = first.max(v.iter().map(|v| v.abs()).max().unwrap()) }
        if t >= ticks - 60 { for k in 0..v.len() { fmin[k] = fmin[k].min(v[k]); fmax[k] = fmax[k].max(v[k]) } }
        let mass: i64 = (17..47).flat_map(|x| (9..23).flat_map(move |y| (5..23).map(move |z| (x, y, z)))).map(|(x, y, z)| sim.world.get(x, y, z).gas_mass().0).sum();
        if trace && t % 10 == 0 { eprintln!("{door:?} t {t} fastest {} net {} mass {mass}", v.iter().max_by_key(|v| v.abs()).unwrap(), v.iter().sum::<i64>()) }
        if t >= ticks * 2 / 3 { masses.push(mass) }
    }
    assert_eq!(sim.mass_gap(), 0);
    assert_eq!(sim.energy_gap(), 0);
    let last = (0..cells.len()).map(|k| (fmax[k] - fmin[k]) / 2).max().unwrap();
    // The least-squares line, in integers: slope = Σ(t − t̄)(m − m̄) / Σ(t − t̄)², with t in halves (t̄ may be a half).
    let n = masses.len() as i128;
    let mean = masses.iter().map(|&m| m as i128).sum::<i128>() / n;
    let tt = |k: usize| 2 * k as i128 - (n - 1);
    let sxy: i128 = masses.iter().enumerate().map(|(k, &m)| tt(k) * (m as i128 - mean)).sum();
    let sxx: i128 = (0..masses.len()).map(|k| tt(k) * tt(k)).sum();
    // Departures from the line (× sxx, so exact).
    let dev: Vec<i128> = masses.iter().enumerate().map(|(k, &m)| (m as i128 - mean) * sxx - tt(k) * sxy).collect();
    let span = dev.iter().max().unwrap() - dev.iter().min().unwrap();
    RingDown {
        first,
        last,
        swing: (span * 1_000_000 / (sxx * mean)) as i64,
        // Per tick: 2 · sxy / sxx (t in halves).
        trend: (2 * sxy * 100 * 1_000_000 / (sxx * mean)) as i64,
    }
}

/// `FV_HUT_LAG=1`: the hut in a steady wind, logged: the ticks by which the
/// pressure difference across the hole lags the room's gas over the last
/// third (the lag of the largest correlation), with [`ring_down`]'s numbers.
#[test]
fn hut_lag() {
    let Ok(which) = std::env::var("FV_HUT_LAG") else { return };
    let door = if which == "w" { Door::Windward } else { Door::Hole };
    let mut sim = room(door, true);
    let (mut gas, mut dp) = (Vec::new(), Vec::new());
    for t in 0..600 {
        let w = &sim.world;
        let g = (fv_core::rng::hash(w.seed, w.tick / 40, 0, 0x91) % 801) as i64 - 400;
        let m = (300..1_000).find(|&m| m + m * g / 1000 >= ROOM_WIND[0]).unwrap();
        // Held there, not ramped to (`flow::WIND_RAMP`).
        sim.flow.wind_mean = [m, 0];
        sim.flow.wind_now = Some([m, 0]);
        sim.step();
        if t < 400 { continue }
        gas.push((17..47).flat_map(|x| (9..23).flat_map(move |y| (5..23).map(move |z| (x, y, z)))).map(|(x, y, z)| sim.world.get(x, y, z).gas_mass().0).sum::<i64>() as f64);
        let f = &sim.flow;
        let p = |x: usize| f.pressure[(4 * f.cy + 8) * f.cx + x] as f64;
        dp.push(p(8) - p(7));
    }
    let detrend = |v: &mut Vec<f64>| { let n = v.len() as f64; let tm = (n - 1.0) / 2.0; let m = v.iter().sum::<f64>() / n; let b = v.iter().enumerate().map(|(k, x)| (k as f64 - tm) * (x - m)).sum::<f64>() / v.iter().enumerate().map(|(k, _)| (k as f64 - tm).powi(2)).sum::<f64>(); for (k, x) in v.iter_mut().enumerate() { *x -= m + b * (k as f64 - tm) } };
    detrend(&mut gas);
    detrend(&mut dp);
    let corr = |l: usize| -> f64 { (0..gas.len() - l).map(|k| gas[k] * dp[k + l]).sum::<f64>() };
    let best = (0..12).max_by(|&a, &b| corr(a).partial_cmp(&corr(b)).unwrap()).unwrap();
    let r = ring_down(door, 600);
    eprintln!("LAG {door:?} {best} ticks; gas rms {:.0} µg, Δp rms {:.1}; first {} last ±{} swing {} ppm trend {:+}", (gas.iter().map(|x| x * x).sum::<f64>() / gas.len() as f64).sqrt(), (dp.iter().map(|x| x * x).sum::<f64>() / dp.len() as f64).sqrt(), r.first, r.last, r.swing, r.trend);
}

/// `FV_AFTER_WIND=1`: the drift while the wind blows 150 ticks and 150
/// after it stops, on each ground (logged; the earlier "2.67 % after the
/// wind stopped").
#[test]
fn after_the_wind() {
    if std::env::var("FV_AFTER_WIND").is_err() { return }
    for g in [Ground::Floor, Ground::Ramp, Ground::Empty] {
        let mut sim = scene(g, [500, 120]);
        let (mut during, mut after) = (0f64, Vec::new());
        for t in 1..=300 {
            if t == 151 { sim.flow.wind_mean = [0, 0] }
            sim.step();
            let (mx, _, _) = fine_drift(&sim);
            if t <= 150 { during = during.max(mx) } else if t % 25 == 0 { after.push(format!("{mx:.3}")) }
        }
        eprintln!("{g:?}: worst {during:.3} % with wind; after it stops, every 25 ticks: {after:?} %");
    }
}

/// The golden valley (seed 5, 32³, unlit) in its 0.5 m/s breeze: the wind
/// beside the trees' trunks (#55). Before #55 a cell beside a trunk carried
/// 2.6–3.5 m/s, a jet through one inner face of a partly closed block.
#[test]
fn the_breeze_past_the_valley_trees_makes_no_jet() {
    let v = fv_core::scene::valley(5, 32, 32, 60);
    let mut sim = Sim::new(v.world, Sky::afternoon());
    let mut peak = (0f64, [0usize; 3], 0usize, 0u64);
    let mut wind_then = [0i64; 2];
    for t in 1..=120u64 {
        sim.step();
        if t > 30 && t % 10 == 0 {
            let (r, p, axis) = peak_ratio(&sim);
            if r > peak.0 { peak = (r, p, axis, t); wind_then = sim.flow.wind }
        }
    }
    let [x, y, z] = peak.1;
    let what: Vec<String> = [(1i64, 0i64, 0i64), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)].iter().filter_map(|&(dx, dy, dz)| {
        let q = [x as i64 + dx, y as i64 + dy, z as i64 + dz];
        let w = &sim.world;
        (q.iter().all(|&c| c >= 0) && (q[0] as usize) < w.nx && (q[1] as usize) < w.ny && (q[2] as usize) < w.nz).then(|| {
            if w.get(q[0] as usize, q[1] as usize, q[2] as usize).permeable(&w.subs) { "air".to_string() } else { "solid".to_string() }
        })
    }).collect();
    eprintln!("valley: wind peak {:.2}× at {:?} axis {} tick {} (neighbours {:?}), wind then {:?} mm/s, mean {:?}", peak.0, peak.1, peak.2, peak.3, what, wind_then, sim.flow.wind_mean);
    assert!(peak.0 <= PEAK_GATE, "valley: local wind peak {:.2}× the wind at {:?} (axis {}), over {PEAK_GATE}×", peak.0, peak.1, peak.2);
}

/// A save taken while the wind eases toward a new one carries on with the
/// same bits (the ramp is in the checkpoint, `Flow::wind_now`), and the
/// ramp reaches the new wind in its time and stays there.
#[test]
fn a_save_while_the_wind_changes_carries_on_identically() {
    let mut sim = scene(Ground::Floor, [500, 120]);
    for t in 1..=40u64 {
        if t == 10 { sim.flow.wind_mean = [5_000, 1_200] }
        sim.step();
    }
    let now = sim.flow.wind_now.expect("ramping");
    assert!(now != sim.flow.wind_mean && now[0] > 500, "mid-ramp at tick 40: {now:?}");
    let mut copy = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
    assert_eq!(copy.hash(), sim.hash(), "the save's own hash");
    for t in 41..=80u64 {
        sim.step();
        copy.step();
        assert_eq!(copy.hash(), sim.hash(), "tick {t}");
    }
    assert_eq!(sim.flow.wind_now, Some([5_000, 1_200]), "the ramp reaches the new wind (45 ticks at 100 mm/s)");
}
