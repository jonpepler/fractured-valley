//! A corrupt or crafted checkpoint never panics the importer
//! (`checkpoint::try_import`): a browser peer is handed a save by another,
//! and in wasm a panic aborts the worker. Valid checkpoints of five kinds
//! of world are cut short (an error each time) and have bytes flipped,
//! XOR 0x01, 0x80 and 0xFF (an error or a simulation, never a panic; those
//! that read, at positions spread evenly and up to a budget per world, are
//! stepped two ticks, also without a panic); unchanged, each comes back
//! with the same hash:
//!
//! - a small whole box with water and queued commands: every length and
//!   every byte;
//! - a small whole box with a bed of grass alight: 200 lengths and 400
//!   positions, and the burning cell's every byte;
//! - a small generated world on two levels, nothing resident: every
//!   length and every byte;
//! - a generated world with bricks refined round a fire: 600 lengths and
//!   2 400 positions (its first and last 800 bytes, 800 spread between);
//! - a generated world mid-split, two windows (`gen_world.rs`'s split
//!   scene, 12 bricks a side): 120 lengths and 160 positions, as an import
//!   takes a quarter of a second;
//! - a generated world of three windows, the last two sharing a flow (bug
//!   116): 60 lengths and 140 positions, its last 80 bytes among them;
//! - a box with a piece asleep: every length, and 24 000 positions (its
//!   first 4 kB, last 8 kB and a stride through the rest).
//!
//! A checkpoint holds its own length (FVRD and FVSA, and FVRC and FVS9
//! before them), so every one cut
//! short is refused, even one cut just before an optional section (`RST1`,
//! `BOD2`, …). So that the readers meet each cut, not only that check, a
//! cut's declared length is made the cut's; a few plain cuts (17 a world)
//! keep the whole length, for the header's refusal. A cut so given its
//! length exactly where an optional section begins is a whole checkpoint
//! without that section: it may read, and then must step.
//!
//! The ignored `every_byte_*` tests sweep every length and every position
//! of each world, in shards (`FV_FUZZ_SHARD=k/n`: positions k, k + n, …),
//! nightly (`.github/workflows/slow-tests.yml`; the split world, 4 of its
//! 256 shards a night, a 64-day turn, in `checkpoint-sweep-split.yml`).

use fv_core::cell::{Cell, BOND_X, BOND_Y, BOND_Z};
use fv_core::checkpoint;
use fv_core::gen::{Edits, Generator, Params as GenParams};
use fv_core::levels::Params;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::{Command, Fill, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::{World, B};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// The split scene's box, bricks a side.
const SPLIT_N: i32 = 12;

/// A whole 8 × 8 × 8 box: a stone floor, a pool of water on it, warm air,
/// and commands queued for ticks to come.
fn small_box() -> Sim {
    let mut w = World::new(8, 8, 8, 3, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for z in 0..2 { for y in 0..8 { for x in 0..8 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    for y in 2..6 { for x in 2..6 { w.set(x, y, 2, Cell::puddle(60, celsius(15), &subs)) } }
    w.set(4, 4, 5, Cell::air(celsius(70), &subs));
    let mut sim = Sim::new(w, Sky::afternoon());
    for _ in 0..3 { sim.step() }
    let t = sim.world.tick;
    sim.schedule(Scheduled { tick: t + 2, peer: 1, seq: 0, command: Command::Heat { x: 3, y: 3, z: 2, energy: joules(300) } });
    sim.schedule(Scheduled { tick: t + 3, peer: 0, seq: 1, command: Command::Put { x: 6, y: 6, z: 2, fill: Fill::Water { um: 20_000 }, t: celsius(15) } });
    sim.schedule(Scheduled { tick: t + 4, peer: 0, seq: 2, command: Command::Put { x: 1, y: 6, z: 2, fill: Fill::Solid { substance: WOOD, moisture: 120, bonds: 0 }, t: celsius(15) } });
    sim
}

/// A whole 8 × 8 × 8 box: a 3 × 3 bed of dry grass on stone, lit at a
/// corner by a held flame and 20 ticks on from catching, so a cell holds
/// a front and what it caught with (`Cell::caught`).
fn burning() -> Sim {
    let mut w = World::new(8, 8, 8, 8, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for z in 0..3 { for y in 0..8 { for x in 0..8 { w.set(x, y, z, stone) } } }
    for y in 3..6 { for x in 3..6 { w.set(x, y, 3, Cell::solid_of(GRASS, 1000, 100, celsius(15), &subs)) } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut caught = None;
    for t in 0..400u64 {
        if caught.is_none() { sim.schedule(Scheduled { tick: t, peer: 0, seq: t as u32, command: Command::Heat { x: 3, y: 3, z: 3, energy: joules(400) } }) }
        sim.step();
        if caught.is_none() && sim.world.get(3, 3, 3).caught > 0 { caught = Some(t) }
        if caught.is_some_and(|c| t == c + 20) { break }
    }
    assert!(sim.world.get(3, 3, 3).front > 0 && sim.world.get(3, 3, 3).caught > 0, "a cell alight");
    sim
}

/// Where a whole box's checkpoint holds the cell at `at` (its first byte):
/// found by its first bytes, up to and with its first solid's mass.
fn cell_at(sim: &Sim, bytes: &[u8], at: [usize; 3]) -> usize {
    let c = sim.world.get(at[0], at[1], at[2]);
    let mut pat = vec![c.substance, c.bonds, c.marks()];
    pat.extend_from_slice(&c.front.to_le_bytes());
    pat.extend_from_slice(&c.caught.to_le_bytes());
    pat.extend_from_slice(&c.solid[0].0.to_le_bytes());
    let found: Vec<usize> = bytes.windows(pat.len()).enumerate().filter(|(_, w)| *w == &pat[..]).map(|(i, _)| i).collect();
    assert_eq!(found.len(), 1, "the cell's bytes, once");
    found[0]
}

/// [`small_box`]'s floor and pool on a −5 °C day, frost on grass beside it: a
/// checkpoint with ice in it (`FVRI`), some of its cells with ice and some not.
fn frozen_box() -> Sim {
    let t = celsius(-5);
    let mut w = World::new(8, 8, 8, 3, t);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    for z in 0..2 { for y in 0..8 { for x in 0..8 { w.set(x, y, z, stone) } } }
    for y in 2..6 { for x in 2..6 { w.set(x, y, 2, Cell::puddle(60, celsius(-1), &subs)) } }
    w.set(7, 7, 2, Cell::solid_of(GRASS, 1000, 900, t, &subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    for _ in 0..3 { sim.step() }
    assert!(sim.world.cells.iter().any(|c| c.ice.0 > 0 && c.water.0 > 0));
    sim
}

/// The same on a sparse pool, part of it kept (`FVSI`).
fn frozen_sparse() -> Sim {
    let t = celsius(-5);
    let mut sim = Sim::new(World::new(64, 16, 16, 3, t), Sky::NIGHT);
    let subs = sim.world.subs.clone();
    let mut soil = Cell::solid_of(SOIL, 1000, 100, t, &subs);
    for _ in 0..40 { fv_core::chem::freeze_and_melt(&mut soil, &subs) }
    for y in 0..16 { for x in 0..64 { sim.world.set(x, y, 0, soil) } }
    sim.books = fv_core::ledger::Books::open(&sim.world);
    let start: Vec<bool> = sim.world.index.keys.iter().map(|k| k[0] >= 2).collect();
    sim.enable_levels(Params { sparse: true, ..Params::default() }, &start);
    for _ in 0..5 { sim.step() }
    assert!(!sim.world.kept.is_empty());
    sim
}

/// [`refined`] with ice in the pores of some of its resident ground, so in
/// the edits its checkpoint holds them as (`gen`'s `FVR2` regions).
fn frozen_refined() -> Sim {
    let mut sim = refined();
    let subs = sim.world.subs.clone();
    let mut left = 40;
    for c in sim.world.cells.iter_mut().filter(|c| c.substance == SOIL && c.water.0 > 0) {
        if left == 0 { break }
        left -= 1;
        (c.ice, c.water) = (c.water, Mass(0));
        c.set_temperature(celsius(-2), &subs);
    }
    assert_eq!(left, 0);
    sim
}

/// [`small_box`], 2 × 2 bricks of it, with snow lying on it of three kinds
/// (untrodden, trodden, and none where nothing lies open): section `SNO1`.
fn snowy() -> Sim {
    use fv_core::snow::{Block, Snow};
    let mut w = World::new(16, 16, 8, 3, celsius(-5));
    let subs = w.subs.clone();
    for y in 0..16 { for x in 0..16 { w.set(x, y, 0, Cell::solid_of(STONE, 1000, 0, celsius(-5), &subs)) } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut l = Snow::over(&sim.world);
    l.step(&Block { ms: 10_800_000, air: celsius(-5), vapour_ug_per_l: 2_000, wind_mm_s: 3_000, snow_um: 9_000, ground: celsius(1), ground_g: 2_000, ..Block::default() }, &mut sim.books);
    assert!(l.tread(3, 3, 40_000) && l.tread(12, 12, 20_000));
    l.set_open(12, 2, 0, &mut sim.books);
    sim.snow = Some(Box::new(l));
    for _ in 0..3 { sim.step() }
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
    sim
}

/// The generator: small lake tiles, so a flipped parameter costs little
/// to generate afresh.
fn gen() -> Generator { Generator::new(7, GenParams { lake_tile: 1_024, tile_margin: 256, ..GenParams::default() }) }

/// A grass cell beside the river (world cells), as `gen_world.rs` finds it.
fn grass(g: &Generator) -> [i64; 3] {
    for d in 0..400i64 {
        let (x, y) = (g.params().valley_x + 30 + d, 160);
        let z = g.height(x, y) + 1;
        let key = [x.div_euclid(8) as i32, y.div_euclid(8) as i32, z.div_euclid(8) as i32];
        let l = ((z.rem_euclid(8) * 8 + y.rem_euclid(8)) * 8 + x.rem_euclid(8)) as usize;
        if g.brick(key).cell(l).substance == GRASS { return [x, y, z] }
    }
    panic!("no grass")
}

/// A box `n` × `n` bricks round the grass, its full height span, a 4 × 4
/// grass fire heated for `heat` ticks, on two levels with `p` (the fire's
/// bricks refined if `refine`)
/// (`gen_world.rs`'s `valley_with`).
fn valley(n: i32, heat: u64, refine: bool, p: Params) -> Sim { valley_of(gen(), n, heat, refine, p) }

/// [`valley`] of generator `g`.
fn valley_of(g: Generator, n: i32, heat: u64, refine: bool, p: Params) -> Sim {
    let f = grass(&g);
    let (x0, y0) = ((f[0] / 8) as i32 - n / 2, (f[1] / 8) as i32 - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    let corner = [x0, y0, lo];
    let w = g.pool(Edits::new(), corner, [n as usize, n as usize, (hi - lo + 3) as usize], (g.params().floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::afternoon());
    let at = [f[0] - corner[0] as i64 * 8, f[1] - corner[1] as i64 * 8, f[2] - corner[2] as i64 * 8].map(|v| v as usize);
    let (mut fine, mut seq) = (Vec::new(), 0);
    for t in 0..heat { for dy in 0..4 { for dx in 0..4 {
        seq += 1;
        sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: (at[0] + dx) as u16, y: (at[1] + dy) as u16, z: at[2] as u16, energy: joules(400) } });
    }}}
    for dy in 0..4 { for dx in 0..4 { let k = [((at[0] + dx) / B) as i32, ((at[1] + dy) / B) as i32, (at[2] / B) as i32]; if !fine.contains(&k) { fine.push(k) } } }
    if !refine { fine.clear() }
    sim.enable_levels_gen(p, &fine);
    sim
}

/// A small generated world on two levels, nothing refined (so no brick
/// resident and no window: the split world below has those), a tick on,
/// heat still queued: the save and the level state.
fn generated() -> Sim {
    let mut sim = valley(4, 4, false, Params::default());
    sim.step();
    sim
}

/// A generated world on two levels, a tick into a fire on a 2 × 2 brick
/// box: its bricks round the fire resident, a window's flow and light.
fn refined() -> Sim {
    let mut sim = valley(2, 4, true, Params::default());
    sim.step();
    sim
}

/// [`refined`] with bricks waiting to be refined at the coarse step's end
/// (`Levels::refine_soon`, as the structure check leaves it for a loose
/// piece in coarse bricks; bug 98): two coarse level bricks, one named twice.
fn waiting() -> Sim {
    let mut sim = refined();
    let lv = sim.levels.as_mut().unwrap();
    let coarse: Vec<[i32; 3]> = (0..lv.slots.len()).filter(|&s| lv.is_coarse[s]).map(|s| lv.slots.keys[s]).collect();
    assert!(coarse.len() >= 2, "coarse level bricks to wait");
    lv.refine_soon = vec![coarse[coarse.len() - 1], coarse[0], coarse[coarse.len() - 1]];
    sim
}

/// [`generated`] with a small source's purse not full (row 151): a
/// person's warmth, 50 J over the ground in the box's middle, two ticks
/// before the save.
fn purse() -> Sim {
    let mut sim = generated();
    let (x, y) = (sim.world.nx / 2, sim.world.ny / 2);
    let mut z = 1;
    while z + 1 < sim.world.nz && !(sim.world.get(x, y, z).substance == fv_core::substance::NONE && sim.world.get(x, y, z - 1).substance != fv_core::substance::NONE) { z += 1 }
    let tick = sim.world.tick;
    sim.schedule(fv_core::sim::Scheduled { tick, peer: 0, seq: 1, command: fv_core::sim::Command::Heat { x: x as u16, y: y as u16, z: (z + 1) as u16, energy: fv_core::units::Energy(50_000_000) } });
    for _ in 0..2 { sim.step() }
    assert!(!sim.levels.as_ref().unwrap().purse.is_empty(), "a purse not full");
    sim
}

/// The split scene of `gen_world.rs` (`split_windows_are_exact_…`): the
/// fire's windows split; taken once there are two.
fn split() -> Sim {
    let mut sim = valley(SPLIT_N, 60, true, Params { split: 99, ..Params::default() });
    for t in 0..60 {
        sim.step();
        let wins = sim.levels.as_ref().unwrap().clusters(&sim.world).len();
        if wins >= 2 && t >= 5 && !sim.bodies.in_flight() && sim.lights.len() + 1 >= 2 { return sim }
    }
    panic!("the fire's windows split")
}

/// `sim` as a build from before touching windows shared one flow (29 Dec
/// 2026) held it: each window its own flow over it and a brick more, giving
/// the transport its window's faces only.
fn air_apart(sim: &mut Sim) {
    use fv_core::flow::{Flow, FlowEdge, FR};
    let l = sim.levels.as_ref().unwrap();
    let nb = [sim.world.bx, sim.world.by, sim.world.bz].map(|v| v as i32);
    let had: Vec<Flow> = { let e = sim.flow.edge.as_ref().unwrap(); core::iter::once(sim.flow.clone()).chain(e.others.iter().cloned()).collect() };
    let mut flows = l.windows.iter().map(|[a, b]| {
        let lo: [i32; 3] = core::array::from_fn(|k| (a[k] - 1).max(0));
        let hi: [i32; 3] = core::array::from_fn(|k| (b[k] + 1).min(nb[k] - 1));
        let [cx, cy, cz] = core::array::from_fn(|k| (hi[k] - lo[k] + 1) as usize * B / FR);
        let at = lo.map(|v| v as i64 * B as i64);
        let vel = (0..cx * cy * cz).map(|i| {
            let q = [i % cx, i / cx % cy, i / (cx * cy)].map(|v| (v * FR) as i64);
            had.iter().find_map(|f| {
                let o = f.edge.as_ref().unwrap().origin;
                let l: [i64; 3] = core::array::from_fn(|k| at[k] + q[k] - o[k]);
                let n = [f.cx, f.cy, f.cz].map(|v| (v * FR) as i64);
                (0..3).all(|k| l[k] >= 0 && l[k] < n[k]).then(|| { let [x, y, z] = l.map(|v| v as usize / FR); f.vel[(z * f.cy + y) * f.cx + x] })
            }).unwrap_or([0; 3])
        }).collect();
        let domain = core::array::from_fn(|k| if k % 2 == 0 { lo[k / 2] == 0 } else { hi[k / 2] == nb[k / 2] - 1 });
        let core = Some([a.map(|v| v as i64 * B as i64), b.map(|v| (v as i64 + 1) * B as i64)]);
        let coarse = sim.flow.edge.as_ref().unwrap().coarse.clone();
        Flow { cx, cy, cz, vel, pressure: vec![0; cx * cy * cz], edge: Some(Box::new(FlowEdge { origin: at, domain, coarse, others: Vec::new(), core })), exposure: Default::default(), agg: Default::default(), ..sim.flow.clone() }
    }).collect::<Vec<Flow>>().into_iter();
    let mut first = flows.next().unwrap();
    first.edge.as_mut().unwrap().others = flows.collect();
    sim.flow = first;
}

/// The windows whose air another's flow covers.
fn sharing(sim: &Sim) -> usize { sim.flow.edge.as_ref().unwrap().others.iter().filter(|f| f.vel.is_empty()).count() }

/// A plank of six stone cells let go leaning on a post, on a stone floor,
/// until it sleeps (as `falls.rs`'s leaning plank, in a smaller box): its
/// checkpoint has a sleeping piece (`BOD2`).
fn sleeping_piece() -> Sim {
    let mut w = World::new(16, 16, 16, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, stone) } } }
    for z in 4..14 { w.set(12, 8, z, stone) }
    let plank: Vec<[usize; 3]> = (4..10).map(|z| [8usize, 8, z]).collect();
    for q in &plank { w.set(q[0], q[1], q[2], stone) }
    bond_all(&mut w, natural_bonds);
    w.get_mut(8, 8, 3).bonds &= !BOND_Z;
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &plank, &mut tally);
    sim.books.record(&tally);
    let h = sim.bodies.pieces[0].handle;
    let b = &mut sim.bodies.physics.bodies[h];
    let t = b.translation();
    b.set_position(fv_core::bodies::Pose::from_parts(t, fv_core::bodies::Rotation::from_axis_angle(fv_core::bodies::Vector::Y, 30f32.to_radians())), true);
    let mut tick = 0;
    while !(sim.bodies.pieces.iter().any(|p| p.asleep.is_some()) && !sim.bodies.in_flight()) {
        sim.step();
        tick += 1;
        assert!(tick < 1_000, "the plank fell asleep");
    }
    sim
}

fn message(p: &(dyn std::any::Any + Send)) -> String {
    p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "?".into())
}

/// `f(k, items[k])` for every k, on every core: the failures counted (the
/// first few kept, with their item).
fn sweep(items: &[usize], f: impl Fn(usize, usize) -> Option<String> + Sync) -> (usize, Vec<String>) {
    let next = AtomicUsize::new(0);
    let failed = AtomicUsize::new(0);
    let firsts = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 16);
    std::thread::scope(|s| for _ in 0..threads {
        s.spawn(|| loop {
            let k = next.fetch_add(1, Ordering::Relaxed);
            let Some(&i) = items.get(k) else { break };
            if let Some(why) = f(k, i) {
                failed.fetch_add(1, Ordering::Relaxed);
                let mut v = firsts.lock().unwrap();
                if v.len() < 12 { v.push(format!("{i}: {why}")) }
            }
        });
    });
    let mut v = firsts.into_inner().unwrap();
    v.sort();
    (failed.into_inner(), v)
}

/// `k` positions spread evenly through `len` bytes.
fn spread(len: usize, k: usize) -> Vec<usize> { let mut v: Vec<usize> = (0..k).map(|i| i * len / k).collect(); v.dedup(); v }

/// Positions to flip: all of a short checkpoint; of a long one, its first
/// 4 kB, last 8 kB and an even stride through the middle, 20 000 at least.
fn positions(len: usize, all: bool) -> Vec<usize> {
    if all || len <= 24_000 { return (0..len).collect() }
    let (head, tail) = (4_096, 8_192);
    let step = ((len - head - tail) / 12_000).max(1);
    (0..head).chain((head..len - tail).step_by(step)).chain(len - tail..len).collect()
}

/// The sections a checkpoint may end before (each optional, after the
/// next piece id).
const OPTIONAL: [&[u8; 4]; 11] = [b"CSP1", b"RST1", b"RSP1", b"BOD2", b"UNH1", b"NEW1", b"AIR1", b"SNO1", b"EXT1", b"CFK1", b"LVL1"];

/// `bytes` cut at `n`, its declared length (bytes 4..12) made `n` if
/// `relength` (and the cut holds it): so a reader meets the cut, where the
/// header's length check would otherwise refuse it first.
fn cut(bytes: &[u8], n: usize, relength: bool) -> Vec<u8> {
    let mut b = bytes[..n].to_vec();
    if relength && n >= 12 { b[4..12].copy_from_slice(&(n as u64).to_le_bytes()) }
    b
}

/// Why `bytes` cut at `n` ([`cut`]) wasn't refused by `import`, if it
/// wasn't: a panic, or reading. A cut given its own length exactly where an
/// optional section begins ([`OPTIONAL`]) is a whole checkpoint without it:
/// that may read (counted in `ends`), and must then step two ticks.
fn cut_refused(bytes: &[u8], n: usize, relength: bool, ends: &AtomicUsize, import: impl Fn(&[u8]) -> Result<Sim, String>) -> Option<String> {
    let b = cut(bytes, n, relength);
    match catch_unwind(AssertUnwindSafe(|| import(&b))) {
        Err(p) => Some(format!("{}panicked: {}", if relength { "" } else { "a plain cut " }, message(&*p))),
        Ok(Err(_)) => None,
        Ok(Ok(mut s)) => {
            if !(relength && OPTIONAL.iter().any(|t| bytes[n..].starts_with(&t[..]))) { return Some(format!("{}read as a checkpoint", if relength { "" } else { "a plain cut " })) }
            ends.fetch_add(1, Ordering::Relaxed);
            catch_unwind(AssertUnwindSafe(|| { s.step(); s.step() })).err().map(|p| format!("whole up to {}, read, then a step panicked: {}", String::from_utf8_lossy(&bytes[n..n + 4]), message(&*p)))
        }
    }
}

/// Cuts `sim`'s checkpoint short (at lengths `cuts`, every one if `None`)
/// and flips its bytes (at `flips`; else every one with `all`, else
/// [`positions`]); panics if anything panicked.
fn fuzz(name: &str, sim: &Sim, all: bool, cuts: Option<Vec<usize>>, flips: Option<Vec<usize>>, step: usize) { fuzz_by(name, sim, all, cuts, flips, step, checkpoint::try_import) }

/// [`fuzz`], read by `import` (a peer's reader there).
fn fuzz_by(name: &str, sim: &Sim, all: bool, cuts: Option<Vec<usize>>, flips: Option<Vec<usize>>, step: usize, import: impl Fn(&[u8]) -> Result<Sim, String> + Sync) {
    let bytes = checkpoint::export(sim);
    let t0 = std::time::Instant::now();
    // Unchanged: the same simulation.
    let back = import(&bytes).unwrap_or_else(|e| panic!("{name}: its own checkpoint refused: {e}"));
    assert_eq!(back.hash(), sim.hash(), "{name}: the same hash through a checkpoint");
    drop(back);

    // Cut short: an error, never a panic. Each cut's declared length is
    // made the cut's ([`cut`]), so the readers meet the cut, not only the
    // header's length check; a few cuts keep the whole checkpoint's
    // length, which the header refuses.
    let lens: Vec<usize> = cuts.unwrap_or_else(|| (0..bytes.len()).collect());
    let ends = AtomicUsize::new(0);
    let (bad, firsts) = sweep(&lens, |_, n| cut_refused(&bytes, n, true, &ends, &import));
    if !firsts.is_empty() { let _ = std::panic::take_hook(); }
    assert!(firsts.is_empty(), "{name}: {bad} of {} lengths cut short didn't give an error; the first: {firsts:#?}", lens.len());
    let plain: Vec<usize> = spread(bytes.len(), 16).into_iter().chain([bytes.len() - 1]).collect();
    let (bad, firsts) = sweep(&plain, |_, n| cut_refused(&bytes, n, false, &ends, &import));
    if !firsts.is_empty() { let _ = std::panic::take_hook(); }
    assert!(firsts.is_empty(), "{name}: {bad} of {} plain cuts didn't give an error; the first: {firsts:#?}", plain.len());
    let t_cut = t0.elapsed();

    // Flipped bytes: an error or a simulation that steps, never a panic.
    let at = flips.unwrap_or_else(|| positions(bytes.len(), all));
    let (oks, errs, stepped) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
    let every = (at.len() / step.max(1)).max(1);
    let (panics, firsts) = sweep(&at, |k, i| {
        let mut why = None;
        for m in [0x01u8, 0x80, 0xFF] {
            let mut b = bytes.clone();
            b[i] ^= m;
            let s = match catch_unwind(AssertUnwindSafe(|| import(&b))) {
                Err(p) => { why.get_or_insert(format!("^{m:#04x} import panicked: {}", message(&*p))); continue }
                Ok(Err(_)) => { errs.fetch_add(1, Ordering::Relaxed); continue }
                Ok(Ok(s)) => s,
            };
            oks.fetch_add(1, Ordering::Relaxed);
            // (Spread through the positions, not only the first that read.)
            if k % every != 0 || stepped.fetch_add(1, Ordering::Relaxed) >= step { continue }
            let mut s = s;
            if let Err(p) = catch_unwind(AssertUnwindSafe(|| { s.step(); s.step() })) { why.get_or_insert(format!("^{m:#04x} read, then a step panicked: {}", message(&*p))); }
        }
        why
    });
    let stepped = stepped.into_inner().min(step);
    eprintln!(
        "{name}: {} bytes; {} lengths cut short refused ({} of them whole up to an optional section, read and stepped) and {} plain cuts, in {:.1?}; {} positions × 3 flips ({} read, {stepped} of them stepped 2 ticks; {} refused) in {:.1?}; {panics} panicked",
        bytes.len(), lens.len(), ends.into_inner(), plain.len(), t_cut, at.len(), oks.into_inner(), errs.into_inner(), t0.elapsed() - t_cut,
    );
    if panics > 0 { let _ = std::panic::take_hook(); }
    assert_eq!(panics, 0, "{name}: {panics} of {} flipped positions panicked; the first: {firsts:#?}", at.len());
}

/// A generated world as made, before its levels are enabled: no window, no
/// light, no resident brick.
fn unlevelled() -> Sim { unlevelled_in([6, 6, 8]) }

/// [`unlevelled`] in a box of `n` bricks.
fn unlevelled_in(n: [usize; 3]) -> Sim {
    let g = Generator::new(7, Default::default());
    let corner = [(g.params().valley_x / 8) as i32, 20, 0];
    let floor = (g.params().floor_z / 8) as i32;
    Sim::new(g.pool(Edits::new(), corner, n, floor), Sky::afternoon())
}

/// Bug 31: a generated world saved before its levels are enabled reads back
/// from a file of the player's own (an empty coarse record, a window of
/// zeros), and runs on as the one saved, with its levels enabled or not. A
/// peer's is refused, saying why. So is any other sparse checkpoint without
/// its levels, wherever it comes from: with a window, or with a command
/// queued (heat put where no brick is stops the step).
#[test]
fn a_generated_world_saved_before_its_levels_reads_back() {
    let bytes = checkpoint::export(&unlevelled());
    for levels in [false, true] {
        let (mut sim, mut back) = (unlevelled(), checkpoint::try_import_local(&bytes).unwrap_or_else(|e| panic!("refused: {e}")));
        assert_eq!(back.hash(), sim.hash(), "as read");
        assert!(checkpoint::export(&back) == bytes, "saved again, the same bytes");
        for s in [&mut sim, &mut back] {
            if levels { s.enable_levels_gen(Params::default(), &[[2, 2, 5]]) }
            for _ in 0..3 { s.step() }
        }
        assert_eq!(back.hash(), sim.hash(), "three ticks on, levels {levels}");
        assert_eq!((back.energy_gap(), back.mass_gap()), (0, 0));
    }
    let why = checkpoint::try_import(&bytes).err().expect("a peer's read");
    assert!(why.contains("before its levels"), "{why}");
    // A window, and everything after the world's own part cut away.
    let b = checkpoint::export(&refined());
    let mut tried = 0;
    for t in OPTIONAL {
        let Some(n) = rfind(&b, t) else { continue };
        let why = checkpoint::try_import_local(&cut(&b, n, true)).err().unwrap_or_else(|| panic!("cut at {}: read without its levels", String::from_utf8_lossy(t)));
        assert!(!why.is_empty());
        tried += 1;
    }
    assert!(tried >= 2, "cut at its flow's key and its levels at least");
    let mut queued = unlevelled();
    queued.schedule(Scheduled { tick: 1, peer: 0, seq: 0, command: Command::Heat { x: 1, y: 1, z: 1, energy: joules(1) } });
    let why = checkpoint::try_import_local(&checkpoint::export(&queued)).err().expect("read with a command queued");
    assert!(why.contains("without its levels"), "{why}");
}

/// A file a stranger posted is the player's own once opened: a world saved
/// before its levels reads from one only if its box is small enough to run
/// without them (too wide, too high and too many bricks are each refused,
/// saying why), unless a native tool asks for any.
#[test]
fn a_world_saved_before_its_levels_reads_only_if_its_box_is_small() {
    // (Each really saved in its box: a save holds its box's ground's hash.)
    let sized = |n: [u64; 3]| checkpoint::export(&unlevelled_in(n.map(|v| v as usize)));
    let wide = (checkpoint::BARE_WIDE_MM / (8 * fv_core::substance::CELL_MM)) as u64;
    let (high, most) = (checkpoint::BARE_HIGH_BRICKS, checkpoint::BARE_BRICKS);
    for n in [[wide, 1, 1], [1, wide, 1], [1, 1, high], [most / 128, 128, 1]] {
        checkpoint::try_import_local(&sized(n)).unwrap_or_else(|e| panic!("{n:?} refused: {e}"));
    }
    let any = checkpoint::Limits { before_levels: checkpoint::BeforeLevels::Any, ..checkpoint::Limits::OWN };
    for n in [[wide + 1, 1, 1], [1, wide + 1, 1], [1, 1, high + 1], [most / 128 + 1, 128, 1]] {
        let why = checkpoint::try_import_local(&sized(n)).err().unwrap_or_else(|| panic!("{n:?} read"));
        assert!(why.contains("too large to run without them"), "{n:?}: {why}");
        checkpoint::try_import_limited(&sized(n), &[], any).unwrap_or_else(|e| panic!("{n:?} refused though asked for: {e}"));
        let why = checkpoint::try_import(&sized(n)).err().expect("read from a peer");
        assert!(why.contains("before its levels"), "{why}");
    }
}

#[test]
fn a_corrupt_checkpoint_never_panics_the_importer() {
    // Panics are caught and counted, not printed one by one.
    std::panic::set_hook(Box::new(|_| {}));
    fuzz("a small box", &small_box(), true, None, None, 5_000);
    // (A cell alight, holding what its front caught with: its every byte,
    // and a cut through it.)
    let f = burning();
    let b = checkpoint::export(&f);
    let at = cell_at(&f, &b, [3, 3, 3]);
    fuzz("a bed of grass alight", &f, false, Some(spread(b.len(), 200).into_iter().chain(at..at + 12).collect()), Some(spread(b.len(), 400).into_iter().chain(at..at + 120).collect()), 200);
    // (Cells a body fills: the upper half of the marks byte.)
    let mut f = small_box();
    for z in 0..f.world.nz { f.world.fill([3, 3, z], 15 - z as u8 % 4) }
    fuzz("a small box with somebody in it", &f, true, None, None, 5_000);
    let g = generated();
    assert!(g.levels.is_some() && g.world.gen.is_some(), "a generated world on two levels");
    fuzz("a generated world", &g, true, None, None, 2_000);
    // (Read from the player's own file only: within a peer's limits but for
    // that. Its box's size is flipped too: a larger one is refused.)
    fuzz_by("a generated world, its levels not enabled yet", &unlevelled(), true, None, None, 2_000, |b| checkpoint::try_import_limited(b, &[], checkpoint::Limits { before_levels: checkpoint::BeforeLevels::Small, ..checkpoint::Limits::PEER }));
    let b = checkpoint::export(&unlevelled());
    let (bad, firsts) = sweep(&(0..b.len()).collect::<Vec<_>>(), |_, i| {
        let mut d = b.clone();
        d[i] ^= 0x80;
        catch_unwind(AssertUnwindSafe(|| checkpoint::try_import(&d).is_ok())).map_or(Some("panicked".into()), |ok| ok.then(|| "read".into()))
    });
    assert_eq!(bad, 0, "a peer's world without its levels, damaged: {firsts:#?}");
    // Nor one with a part of the levels it hasn't: bricks waiting to be
    // refined (CRS1). Refused from the player's own file, whole or damaged.
    let mut w = b.clone();
    w.extend_from_slice(b"CRS1");
    w.extend_from_slice(&1u64.to_le_bytes());
    w.extend_from_slice(&[0; fv_core::levels::WAITING_BYTES]);
    relen(&mut w);
    let why = checkpoint::try_import_local(&w).err().expect("read without its levels, with bricks waiting to be refined");
    assert!(why.contains("without its levels"), "{why}");
    let (bad, firsts) = sweep(&(0..w.len()).collect::<Vec<_>>(), |_, i| [0x01u8, 0x80, 0xFF].iter().find_map(|m| {
        let mut d = w.clone();
        d[i] ^= m;
        catch_unwind(AssertUnwindSafe(|| checkpoint::try_import_local(&d).is_ok())).map_or(Some(format!("^{m:#04x} panicked")), |ok| ok.then(|| format!("^{m:#04x} read")))
    }));
    assert_eq!(bad, 0, "a world without its levels, with bricks waiting to be refined, damaged: {firsts:#?}");
    // (Some 6 ms an import: 600 lengths and 2 400 positions, its first
    // and last 800 bytes and 800 spread between.)
    let r = refined();
    let n = checkpoint::export(&r).len();
    fuzz("a generated world, refined", &r, false, Some(spread(n, 600)), Some((0..800).chain(spread(n, 800)).chain(n - 800..n).collect()), 200);
    // (A quarter of a second an import: 120 lengths and 160 positions,
    // spread evenly, and the first 40 bytes, its header.)
    let s = split();
    assert!(s.lights.len() >= 1, "two windows");
    let n = checkpoint::export(&s).len();
    fuzz("a generated world, split", &s, false, Some(spread(n, 120)), Some((0..40).chain(spread(n, 120)).collect()), 8);
    // (As a build from before 29 Dec 2026 saved it: a flow a window.)
    let mut s = s;
    air_apart(&mut s);
    let n = checkpoint::export(&s).len();
    fuzz("a generated world, split, a flow a window", &s, false, Some(spread(n, 60)), Some(spread(n, 60)), 8);
    // (Two touching windows after one apart, so a flow larger than its window
    // that isn't the first: bug 116. The windows' list is in the last bytes.)
    let mut s = placed(PLACED[0].1, true);
    for _ in 0..3 { s.step() }
    assert_eq!(shares(&s), [1, 2]);
    let n = checkpoint::export(&s).len();
    fuzz("a generated world, a window apart before two that touch", &s, false, Some(spread(n, 60)), Some(spread(n, 60).into_iter().chain(n - 80..n).collect()), 8);
    let p = sleeping_piece();
    assert!(p.bodies.pieces.iter().any(|p| p.asleep.is_some()));
    let n = checkpoint::export(&p).len();
    fuzz("a sleeping piece", &p, false, None, Some(positions(n, false)), 500);
    // (Every optional section a whole box's checkpoint holds, the sleeping
    // plank's box with the rest: every length and its sections' bytes.)
    let e = every_section();
    let b = checkpoint::export(&e);
    let from = find(&b, b"BOD2", 0).expect("its pieces");
    fuzz("every section", &e, false, None, Some((0..4_096).chain(from..b.len()).collect()), 500);
    // (Bricks waiting to be refined, `CRS1`: its section's every byte.)
    let wt = waiting();
    let b = checkpoint::export(&wt);
    let (at, _) = section(&b, b"CRS1", fv_core::levels::WAITING_BYTES).expect("bricks waiting");
    fuzz("bricks waiting to be refined", &wt, false, Some(spread(b.len(), 200).into_iter().chain(at..at + 40).collect()), Some((at..at + 40).collect()), 40);
    // (A small source's purse, `CSP1`: its section's every byte.)
    let pu = purse();
    let b = checkpoint::export(&pu);
    let (at, _) = section(&b, b"CSP1", fv_core::levels::PURSE_BYTES).expect("a purse");
    fuzz("a small source's purse", &pu, false, Some(spread(b.len(), 200).into_iter().chain(at..at + 40).collect()), Some((at..at + 40).collect()), 40);
    // (A sparse pool that isn't generated: its kept bricks and level state.)
    let q = sparse_plain();
    let n = checkpoint::export(&q).len();
    fuzz("a sparse pool, not generated", &q, false, Some(spread(n, 400)), Some(positions(n, false)), 200);
    // (Ice in a whole box, in a sparse pool's kept bricks, and in a
    // generated world's edits.)
    fuzz("a frozen box", &frozen_box(), true, None, None, 2_000);
    // (Lying snow: every cut and every bit of its section.)
    let b = checkpoint::export(&snowy());
    let at = find(&b, b"SNO1", 0).expect("lying snow");
    fuzz("a box with snow lying", &snowy(), false, Some((at..b.len()).collect()), Some((at..b.len()).collect()), 200);
    for (name, sim, tags) in [("a frozen sparse pool", frozen_sparse(), [b"FVSI", b"FVSI"]), ("a generated world with frozen ground", frozen_refined(), [b"FVSA", b"FVR2"])] {
        let b = checkpoint::export(&sim);
        assert!(&b[..4] == tags[0] && find(&b, tags[1], 0).is_some(), "{name}: {:?}", String::from_utf8_lossy(&b[..4]));
        let at = find(&b, tags[1], 0).unwrap();
        fuzz(name, &sim, false, Some(spread(b.len(), 200)), Some((0..40).chain(at..(at + 400).min(b.len())).chain(spread(b.len(), 800)).collect()), 100);
    }
    let _ = std::panic::take_hook();
}

/// A region's tag and what its cells hold must agree, and a cell marked as
/// holding ice must hold some.
#[test]
fn ice_that_doesnt_match_its_tag_is_refused() {
    let b = checkpoint::export(&frozen_refined());
    let at = find(&b, b"FVR2", 0).expect("a region with ice");
    let mut c = b.clone();
    c[at + 3] = b'1';
    refused_bytes(&c, "ice in a region whose tag says it holds none");
    let b = checkpoint::export(&refined());
    let at = find(&b, b"FVR1", 0).expect("a region without");
    let mut c = b.clone();
    c[at + 3] = b'2';
    refused_bytes(&c, "no ice in a region whose tag says it holds some");
    let sim = frozen_box();
    let b = checkpoint::export(&sim);
    let ice = sim.world.cells.iter().find(|c| c.ice.0 > 0).unwrap().ice.0.to_le_bytes();
    let at = find(&b, &ice, 0).unwrap();
    let mut c = b.clone();
    c[at..at + 8].fill(0);
    refused_bytes(&c, "a cell marked as holding ice, with none");
}

/// A cell's bonds take three bits. Another of the byte's bits set (one damaged bit in a save without
/// ice) was kept, and the next save with ice in it read that cell's oxygen as ice, and opened.
#[test]
fn a_stray_bit_beside_a_cells_bonds_is_refused_and_never_written() {
    let mut sim = frozen_box();
    let sims = [frozen_box(), small_box()];
    for s in &sims {
        let b = checkpoint::export(s);
        // The first cell with a solid: its stuff, its bonds, its marks, and then its front and what it caught with (none).
        let c = s.world.cells.iter().find(|c| c.substance == STONE).unwrap();
        let ice = if c.ice.0 > 0 { 1 << 7 } else { 0 };
        let mut pat = vec![c.substance, c.bonds | ice, c.marks(), 0, 0, 0, 0];
        pat.extend(c.solid.iter().flat_map(|m| m.0.to_le_bytes()));
        let at = find(&b, &pat, 0).unwrap() + 1;
        for bit in 3..7 { let mut d = b.clone(); d[at] |= 1 << bit; refused_bytes(&d, "bonded in a way there isn't"); }
        if b[..4] == *b"FVRD" { let mut d = b.clone(); d[at] |= 1 << 7; refused_bytes(&d, "bonded in a way there isn't"); }
    }
    let i = sim.world.cells.iter().position(|c| c.ice.0 == 0 && c.substance == NONE).unwrap();
    sim.world.cells[i].bonds = 1 << 7;
    let back = checkpoint::try_import(&checkpoint::export(&sim)).unwrap();
    assert_eq!((back.energy_gap(), back.mass_gap()), (0, 0));
}

/// Lying snow that can't be, or bytes that lay it otherwise than the writer
/// would, are refused by name.
#[test]
fn snow_that_cannot_lie_is_refused() {
    let b = checkpoint::export(&snowy());
    let at = find(&b, b"SNO1", 0).unwrap() + 4;
    // The size (two words), the kinds, four sums of 16 bytes, then each kind:
    // six words (ice, water, heat, depth, albedo, footprint) and a crust byte.
    let (kinds, first) = (at + 16, at + 24 + 64);
    let n = u64::from_le_bytes(b[kinds..kinds + 8].try_into().unwrap()) as usize;
    assert_eq!(n, 3);
    let runs = first + n * 49;
    let word = |i: usize| i64::from_le_bytes(b[i..i + 8].try_into().unwrap());
    assert!(word(first) > 0 && word(first + 24) > 0, "ice, and a depth");
    let edit = |at: usize, v: i64| { let mut c = b.clone(); c[at..at + 8].copy_from_slice(&v.to_le_bytes()); c };
    let cant = "lying snow that can't be";
    for (c, why) in [
        (edit(at, 3), "not the box's 2 × 2"), (edit(at, 1 << 40), "not the box's 2 × 2"), (edit(kinds, 0), "kinds of lying snow"), (edit(kinds, 1 << 50), "kinds of lying snow"),
        // Ice, water, heat, depth, whiteness and footprint, each past its bounds.
        (edit(first, -1), cant), (edit(first, 0), cant), (edit(first, i64::MIN), cant), (edit(first, i64::MAX), cant), (edit(first + 8, 1 << 53), cant), (edit(first + 24, 1), cant), (edit(first + 8, 1 << 30), cant),
        (edit(first + 16, -1), cant), (edit(first + 16, word(first + 16) / 10 * 11), cant), (edit(first + 24, -1), cant),
        (edit(first + 24, 1 << 62), cant), (edit(first + 32, 1_000_001), cant), (edit(first + 40, word(first + 24) + 1), cant),
        // The sums: what fell, and what drained.
        (edit(at + 24, -12_345), "isn't what fell"), (edit(at + 24 + 32, 5), "isn't what fell"),
        (edit(runs, 0), "don't cover the box"), (edit(runs, 1 << 50), "runs of snowy columns"),
        (splice(&b, first + 48, 1, &[2]), "a crust"), (splice(&b, runs + 8, 4, &5u32.to_le_bytes()), "out of bounds"),
        (splice(&b, runs + 12, 2, &9u16.to_le_bytes()), "out of bounds"), (splice(&b, runs + 14, 1, &[65]), "out of bounds"),
    ] { refused_bytes(&c, why) }
}

/// The sleeping plank's box with every other optional section a whole
/// box's checkpoint may hold: a stone cell settled with its resting pose
/// (`RST1`, `RSP1`), a cell nothing holds (`UNH1`), new matter in a cell
/// the plank lies in (`NEW1`), the outside air a day's weather set
/// (`AIR1`) and an extension entry (`EXT1`).
fn every_section() -> Sim {
    let mut sim = sleeping_piece();
    let subs = sim.world.subs.clone();
    sim.world.set(2, 2, 4, Cell::solid_of(STONE, 1000, 2, celsius(18), &subs));
    sim.bodies.record_settled(&sim.world, vec![[2, 2, 4]]);
    let pose = [0.25f32, 0.25, 0.45, 0.0, 0.0, 0.0, 1.0].map(f32::to_bits);
    sim.bodies.settled[0].rest = Some(fv_core::bodies::RestPose { pose, map: vec![([2, 2, 4], [0, 0, 0])] });
    sim.bodies.unheld.insert([14, 14, 4]);
    let q = *sim.bodies.sleeping_cells().iter().next().expect("the plank's cells");
    sim.world.set(q[0], q[1], q[2], Cell::solid_of(STONE, 1000, 2, celsius(18), &subs));
    sim.bodies.restore_new_matter(&sim.world, &[q]);
    sim.world.outside_air = Cell::air(celsius(22), &subs);
    sim.ext.insert(u32::from_le_bytes(*b"TEST"), vec![7; 24]);
    sim
}

/// A sparse pool that isn't generated (`levels.rs`'s strips): 8 × 2 × 2
/// bricks of grass, the first two columns refined, five ticks on.
fn sparse_plain() -> Sim {
    let w = World::new(64, 16, 16, 3, celsius(15));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let subs = sim.world.subs.clone();
    let grass = Cell::solid_of(GRASS, 1000, 100, celsius(15), &subs);
    for y in 0..16 { for x in 0..64 { sim.world.set(x, y, 0, grass) } }
    sim.books = fv_core::ledger::Books::open(&sim.world);
    let start: Vec<bool> = sim.world.index.keys.iter().map(|k| k[0] >= 2).collect();
    sim.enable_levels(Params { sparse: true, ..Params::default() }, &start);
    for _ in 0..5 { sim.step() }
    sim
}

/// Refused cleanly, saying why: not a checkpoint, an old version,
/// trailing bytes, a box larger than the bytes hold.
#[test]
fn bad_checkpoints_are_refused_saying_why() {
    let sim = small_box();
    let bytes = checkpoint::export(&sim);
    let err = |b: &[u8]| checkpoint::try_import(b).err().expect("refused");
    assert_eq!(err(b""), "not a checkpoint");
    assert_eq!(err(b"PNG\x89 and more"), "not a checkpoint");
    let mut old = bytes.clone();
    old[..4].copy_from_slice(b"FVR9");
    assert!(err(&old).starts_with("an FVS6 or FVR9 checkpoint"), "{}", err(&old));
    let mut long = bytes.clone();
    long.push(0);
    assert!(err(&long).contains("trailing bytes"), "{}", err(&long));
    // A box claiming more cells than the bytes hold allocates nothing.
    let mut huge = bytes.clone();
    huge[12..20].copy_from_slice(&(1u64 << 16).to_le_bytes());
    assert!(err(&huge).starts_with("a box of"), "{}", err(&huge));
    // Cut short anywhere, even just before an optional section: refused.
    assert!(err(&bytes[..bytes.len() - 1]).starts_with("a checkpoint cut short"), "{}", err(&bytes[..bytes.len() - 1]));
    assert!(err(&bytes[..8]).starts_with("a checkpoint cut short"), "{}", err(&bytes[..8]));
    let at = bytes.windows(4).rposition(|w| w == b"NID1").expect("NID1");
    assert!(err(&bytes[..at]).starts_with("a checkpoint cut short"));
    // The versions before, which didn't hold their length: refused.
    for m in [b"FVRB", b"FVRA", b"FVS8", b"FVS7"] {
        let mut b = bytes.clone();
        b[..4].copy_from_slice(m);
        let e = err(&b);
        assert!(e.starts_with(&format!("an {} checkpoint", String::from_utf8_lossy(m))) && e.contains("FVS9 and FVRC only"), "{e}");
    }
    // `import` panics with the same words.
    let p = catch_unwind(|| checkpoint::import(&old)).err().expect("a panic");
    assert!(message(&*p).starts_with("an FVS6 or FVR9 checkpoint"));
}

/// `sim`'s checkpoint with bytes `at..at + len` replaced by `with`, its
/// declared length made right.
fn splice(bytes: &[u8], at: usize, len: usize, with: &[u8]) -> Vec<u8> {
    let mut b = [&bytes[..at], with, &bytes[at + len..]].concat();
    let n = b.len() as u64;
    b[4..12].copy_from_slice(&n.to_le_bytes());
    b
}

/// Where `pat` first is in `bytes`, from `from`.
fn find(bytes: &[u8], pat: &[u8], from: usize) -> Option<usize> { bytes[from..].windows(pat.len()).position(|w| w == pat).map(|i| i + from) }

fn words(v: impl IntoIterator<Item = u64>) -> Vec<u8> { v.into_iter().flat_map(|w| w.to_le_bytes()).collect() }

/// A split world's checkpoint with its other windows' flows and lights
/// taken out, their count made 0 and its length made right, is a
/// well-formed checkpoint whose levels have more windows than flows: a
/// step would take a light that isn't there. Refused, saying why.
#[test]
fn a_checkpoint_with_fewer_window_flows_than_windows_is_refused() {
    let s = split();
    let others = &s.flow.edge.as_ref().unwrap().others;
    assert!(!others.is_empty() && s.lights.len() == others.len(), "two windows or more");
    let bytes = checkpoint::export(&s);
    assert!(checkpoint::try_import(&bytes).is_ok());
    // The others' count, then the first one's blocks and origin.
    let o = &others[0];
    let e = o.edge.as_ref().unwrap();
    let head = words([others.len() as u64, o.cx as u64, o.cy as u64, o.cz as u64].into_iter().chain(e.origin.map(|v| v as u64)));
    let at = find(&bytes, &head, 12).expect("the other windows' section");
    let end = find(&bytes, b"NID1", at).expect("NID1 after them");
    let b = splice(&bytes, at, end - at, &words([0]));
    let why = checkpoint::try_import(&b).err().expect("refused");
    assert!(why.contains("window flows") && why.contains("windows"), "{why}");
    // Each one's own place: the second window's flow moved a brick along x.
    let mut moved = bytes.clone();
    let x = (e.origin[0] + B as i64) as u64;
    let k = at + 8 + 24;
    moved[k..k + 8].copy_from_slice(&x.to_le_bytes());
    match checkpoint::try_import(&moved) {
        Ok(_) => panic!("a window's flow moved off its window read"),
        Err(why) => assert!(why.contains("beyond the box") || why.contains("not the"), "{why}"),
    }
}

/// Windows that touch share one flow, held by the first of them; no save
/// says which do, a load works it out. Saved on each of six ticks, a split
/// world reads back the same and plays on as the running one does, from a
/// peer's bytes too, the firelight handed from one window to the ground
/// outside it (bug 95) included; one where none of them holds the flow, or two do, is
/// refused.
#[test]
fn touching_windows_share_one_flow_through_a_save() {
    let mut s = split();
    while sharing(&s) == 0 { assert!(s.world.tick < 90, "no windows ever touched"); s.step() }
    // (The refusals below are tried on the world as saved here, its windows
    // sharing a flow: six ticks on, as the fire goes, they may not be.)
    let shared = checkpoint::export(&s);
    let mut handed = 0;
    for _ in 0..6 {
        let bytes = checkpoint::export(&s);
        let mut b = checkpoint::try_import(&bytes).unwrap();
        assert_eq!((b.hash(), sharing(&b)), (s.hash(), sharing(&s)));
        assert!(checkpoint::export(&b) == bytes, "the same bytes again");
        s.step();
        b.step();
        assert_eq!(b.hash(), s.hash(), "a tick on");
        assert!(b.outside_light == s.outside_light, "the firelight handed on, a tick on");
        handed += s.outside_light.len();
        assert_eq!((s.energy_gap(), s.mass_gap(), s.first_impossible()), (0, 0, None));
    }
    assert!(handed > 0, "no firelight left a window, so its hand-over was never tried");
    // No flow at all, or every window's empty: refused.
    let mut none = checkpoint::import(&shared);
    let e = none.flow.edge.as_mut().unwrap();
    let k = e.others.iter().position(|f| f.vel.is_empty()).unwrap_or(0);
    let empty = e.others[k].clone();
    e.others = vec![empty; e.others.len()];
    (none.flow.cx, none.flow.cy, none.flow.cz) = (0, 0, 0);
    none.flow.vel.clear();
    none.flow.pressure.clear();
    let why = checkpoint::try_import(&checkpoint::export(&none)).err().expect("a world whose windows have no flow read");
    assert!(why.contains("beyond its window's flow"), "{why}");
    // The flow held by another of them besides the first.
    let mut other = checkpoint::import(&shared);
    let e = other.flow.edge.as_mut().unwrap();
    let k = e.others.iter().position(|f| f.vel.is_empty()).expect("windows sharing");
    let held = (other.flow.cx, other.flow.cy, other.flow.cz);
    let e = other.flow.edge.as_mut().unwrap();
    let edge = (e.origin, e.domain);
    let f = &mut e.others[k];
    (f.cx, f.cy, f.cz) = held;
    f.vel = vec![[0; 3]; held.0 * held.1 * held.2];
    f.pressure = vec![0; f.vel.len()];
    let fe = f.edge.as_mut().unwrap();
    (fe.origin, fe.domain) = edge;
    let why = checkpoint::try_import(&checkpoint::export(&other)).err().expect("two of the windows that share a flow holding it read");
    assert!(why.contains("not the"), "{why}");
}

/// Places of single bricks held finely, each with its ring a window of its
/// own: two within four bricks of each other along each axis share a flow.
/// The windows come in the order of (z, y, x).
const PLACED: [(&str, &[[i32; 2]], &[usize]); 6] = [
    ("a single first", &[[3, 2], [3, 11], [7, 11]], &[1, 2]),
    ("a single between", &[[3, 3], [12, 5], [3, 7]], &[2, 1]),
    ("a single last", &[[3, 2], [7, 2], [5, 12]], &[2, 1]),
    ("two pairs", &[[3, 2], [7, 2], [3, 11], [7, 11]], &[2, 2]),
    ("three touching", &[[2, 6], [6, 6], [10, 6]], &[3]),
    ("a single, then three touching", &[[6, 2], [2, 11], [6, 11], [10, 11]], &[1, 3]),
];

/// Two sizes of ground (generated, or a plain sparse pool), its fine bricks
/// at `at`, in a light wind under the afternoon sky.
fn placed(at: &[[i32; 2]], generated: bool) -> Sim {
    let p = Params { split: 99, regrid_every: 0, sparse: true, ..Params::default() };
    let mut sim = if generated {
        let mut sim = valley(16, 0, false, Params { split: 99, regrid_every: 0, ..Params::default() });
        let z = grass(&gen())[2];
        let corner = sim.world.gen.as_ref().unwrap().corner;
        let k = z.div_euclid(8) as i32 - corner[2];
        let keys: Vec<[i32; 3]> = at.iter().map(|&[x, y]| [x, y, k]).collect();
        let Sim { world, books, levels, .. } = &mut sim;
        assert!(levels.as_mut().unwrap().refine_at_boundary(world, books, &keys));
        sim
    } else {
        let mut w = World::new(128, 128, 32, 3, celsius(15));
        let subs = w.subs.clone();
        let soil = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
        for z in 0..10 { for y in 0..128 { for x in 0..128 { w.set(x, y, z, soil) } } }
        bond_all(&mut w, natural_bonds);
        let mut sim = Sim::new(w, Sky::afternoon());
        let coarse: Vec<bool> = sim.world.index.keys.iter().map(|k| !(k[2] == 1 && at.contains(&[k[0], k[1]]))).collect();
        sim.enable_levels(p, &coarse);
        sim
    };
    sim.flow.wind_mean = [900, 400];
    sim
}

/// How many windows share each flow, in the order of the flows' windows.
fn shares(sim: &Sim) -> Vec<usize> {
    let e = sim.flow.edge.as_ref().unwrap();
    let mut n: Vec<([i64; 3], [i64; 3], usize)> = Vec::new();
    for f in core::iter::once(&sim.flow).chain(&e.others) {
        let fe = f.edge.as_ref().unwrap();
        match fe.core.filter(|_| f.vel.is_empty()) {
            None => { let o = fe.origin; n.push((o, core::array::from_fn(|a| o[a] + ([f.cx, f.cy, f.cz][a] * fv_core::flow::FR) as i64), 1)) }
            Some([lo, hi]) => n.iter_mut().find(|(a, b, _)| (0..3).all(|k| a[k] <= lo[k] && hi[k] <= b[k])).expect("the flow over a window without its own").2 += 1,
        }
    }
    n.iter().map(|v| v.2).collect()
}

/// Bug 116: a flow over windows that touch is larger than the window that
/// holds it, and its light only as large as the window. Read as large as the
/// flow, a save was refused ("a steady light part ends early") whenever that
/// window wasn't the world's first. Windows in every order, saved after each
/// of eight ticks, read back the same by a peer and from a file, and play on
/// the same.
#[test]
fn windows_that_touch_come_through_a_save_in_every_order() {
    let mut refused = Vec::new();
    for generated in [true, false] { for (name, at, want) in PLACED {
        let mut s = placed(at, generated);
        let (mut lit, mut later) = (0, 0);
        for t in 1..=8 {
            s.step();
            assert_eq!(shares(&s), want, "{name}, tick {t}: {:?}", s.levels.as_ref().unwrap().windows);
            lit += s.lights.iter().filter(|l| l.steady.is_some()).count();
            later += shares(&s)[1..].iter().filter(|&&n| n > 1).count();
            let bytes = checkpoint::export(&s);
            let got = [checkpoint::try_import(&bytes), checkpoint::try_import_local(&bytes)];
            if let Some(why) = got.iter().find_map(|g| g.as_ref().err()) { refused.push(format!("{name} (generated: {generated}), tick {t}: {why}")); break }
            for b in got { let mut b = b.unwrap();
                assert_eq!(b.hash(), s.hash(), "{name}, tick {t}");
                assert_eq!(b.lights.iter().map(|l| l.incident.len()).collect::<Vec<_>>(), s.lights.iter().map(|l| l.incident.len()).collect::<Vec<_>>(), "{name}, tick {t}: the lights' sizes");
                assert!(checkpoint::export(&b) == bytes, "{name}, tick {t}: the same bytes again");
                if t % 4 != 1 { continue }
                let mut on = checkpoint::import(&bytes);
                for k in 0..3 { b.step(); on.step(); assert_eq!(b.hash(), on.hash(), "{name}, tick {t}, {k} on") }
            }
        }
        assert!(lit > 0, "{name}: no window's steady light was ever saved");
        assert_eq!(later > 0, want[1..].iter().any(|&n| n > 1), "{name}");
    }}
    assert!(refused.is_empty(), "refused: {refused:#?}");
}

/// The windows' list is found by the level state's tag, `LVL1`: the same four
/// letters elsewhere in a save, with bytes after them that aren't its level
/// state, change nothing. A list put in earlier on purpose, of as many windows
/// but one of another size, is refused.
#[test]
fn a_level_tag_by_chance_in_a_save_changes_nothing() {
    let mut s = placed(PLACED[0].1, true);
    for _ in 0..3 { s.step() }
    for decoy in [b"LVL1".to_vec(), b"LVL1LVL1 and LVL1".to_vec(), [&b"LVL1"[..], &[0; 400]].concat(), [&b"LVL1"[..], &[0xff; 400]].concat()] {
        let mut d = checkpoint::import(&checkpoint::export(&s));
        d.ext.insert(u32::from_le_bytes(*b"TEST"), decoy);
        let b = checkpoint::try_import(&checkpoint::export(&d)).unwrap();
        assert_eq!(b.hash(), d.hash());
    }
    // This save's own level state, its last window a brick shorter.
    let bytes = checkpoint::export(&s);
    let at = find(&bytes, b"LVL1", 0).expect("its levels");
    let mut other = checkpoint::import(&bytes);
    other.levels.as_mut().unwrap().windows[2][1][0] -= 1;
    let fake = checkpoint::export(&other);
    let from = find(&fake, b"LVL1", 0).expect("its levels");
    assert_eq!(at, from);
    let mut d = checkpoint::import(&bytes);
    d.ext.insert(u32::from_le_bytes(*b"TEST"), fake[from..].to_vec());
    assert!(checkpoint::try_import(&checkpoint::export(&d)).is_err(), "a light of another window's size read");
}

/// A save from before touching windows shared one flow has one a window:
/// it opens with the hash that build gave it, saves back the same bytes,
/// and at its next tick the touching windows' air is joined, the books
/// exact, the same on every machine that loads it.
#[test]
fn a_save_with_a_flow_a_window_opens_and_joins_them() {
    let mut s = split();
    while sharing(&s) == 0 { assert!(s.world.tick < 90, "no windows ever touched"); s.step() }
    let joined = sharing(&s);
    air_apart(&mut s);
    assert_eq!(sharing(&s), 0);
    let bytes = checkpoint::export(&s);
    let (mut a, mut b) = (checkpoint::try_import(&bytes).unwrap(), checkpoint::try_import_local(&bytes).unwrap());
    assert_eq!((a.hash(), sharing(&a)), (s.hash(), 0), "as it was saved");
    assert!(checkpoint::export(&a) == bytes, "the same bytes again");
    for t in 0..6 {
        for x in [&mut a, &mut b, &mut s] { x.step(); assert_eq!((x.energy_gap(), x.mass_gap(), x.first_impossible()), (0, 0, None), "{t}") }
        assert_eq!((a.hash(), b.hash()), (s.hash(), s.hash()), "{t}");
        if t == 0 { assert_eq!(sharing(&a), joined, "joined at the first tick") }
    }
}

/// A small save claiming more resident bricks than a checkpoint may hold
/// is refused before a key is read or a brick made (a generated world
/// makes each from its key).
#[test]
fn a_checkpoint_claiming_too_many_resident_bricks_is_refused() {
    let g = generated();
    let bytes = checkpoint::export(&g);
    // (Nothing resident: no window light and no keys, then the generated
    // flag and the box's corner.)
    let corner = g.world.gen.as_ref().unwrap().corner;
    let mut pat = words([0, 0]);
    pat.push(1);
    pat.extend(words(corner.map(|v| v as i64 as u64)));
    let at = find(&bytes, &pat, 12).expect("the resident keys") + 8;
    for n in [(1u64 << 14) + 1, 1 << 40, u64::MAX] {
        // As many keys as claimed, in the box and in order, while there's room.
        let keys = if n < 1 << 20 { words((0..n).flat_map(|i| [i % 4, (i / 4) % 4, i / 16])) } else { Vec::new() };
        let b = splice(&bytes, at, 8, &[words([n]), keys].concat());
        let t = std::time::Instant::now();
        let why = checkpoint::try_import(&b).err().expect("refused");
        assert!(why.contains("resident bricks, more than a checkpoint may hold"), "{n}: {why}");
        assert!(t.elapsed() < std::time::Duration::from_secs(2), "refused at once");
    }
}

/// A store nearly empty may be very hot (a skin burnt to its last µg of
/// char, some 500 nJ/K, holding 50 J reads 10^8 K): a checkpoint holding
/// one reads. A store with no capacity holding more than rounding leaves
/// (an air cell's surface layer with 2^56 µJ, which the first µg of dew
/// would turn into a temperature past an i64) is refused.
#[test]
fn hot_near_empty_stores_read_and_full_stores_with_no_capacity_are_refused() {
    let mut w = World::new(8, 8, 8, 3, celsius(15));
    let subs = w.subs.clone();
    let mut burnt = Cell::solid_of(GRASS, 1000, 0, celsius(15), &subs);
    let char_g = (1..1_000_000).find(|&m| { let mut c = burnt; c.solid = [Mass(0), Mass(m), Mass(0)]; c.skin_capacity(&subs).0 >= 400 }).expect("a char mass");
    burnt.solid = [Mass(0), Mass(char_g), Mass(0)];
    burnt.set_temperature(celsius(15), &subs);
    burnt.skin = joules(50);
    assert!((400..=1_000).contains(&burnt.skin_capacity(&subs).0), "{:?}", burnt.skin_capacity(&subs));
    assert!(burnt.surface_temperature(&subs).0 > 50_000_000_000, "{:?}", burnt.surface_temperature(&subs));
    w.set(3, 3, 3, burnt);
    let sim = Sim::new(w, Sky::afternoon());
    let back = checkpoint::try_import(&checkpoint::export(&sim)).unwrap_or_else(|e| panic!("a burnt skin refused: {e}"));
    assert_eq!(back.hash(), sim.hash());

    let mut w = World::new(8, 8, 8, 3, celsius(15));
    let mut air = Cell::air(celsius(15), &w.subs);
    assert_eq!(air.skin_capacity(&w.subs).0, 0);
    air.skin = Energy(1 << 56);
    w.set(3, 3, 3, air);
    let why = checkpoint::try_import(&checkpoint::export(&Sim::new(w, Sky::afternoon()))).err().expect("refused");
    assert!(why.contains("temperature out of bounds"), "{why}");
}

/// The box's sides carry the wind as it is, beyond the most the flow gives
/// a face inside ([`fv_core::flow::MAX_SPEED`]), and a window's new
/// blocks start from them (`Levels::update_window`): a window's flow
/// may hold a velocity up to the strongest wind
/// ([`fv_core::flow::MAX_WIND`]). (A step leaves none beyond `MAX_SPEED`:
/// it closes the box's side faces and clamps the rest, and a checkpoint is
/// taken between ticks. So the face is set here, at a refined window's box
/// edge, to 20 m/s: it reads and steps. Past the strongest wind: refused.)
#[test]
fn a_window_flow_as_fast_as_the_strongest_wind_reads() {
    let sim = refined();
    let bytes = checkpoint::export(&sim);
    let (f, e) = (&sim.flow, sim.flow.edge.as_ref().unwrap());
    assert!(e.domain[1], "the window at the box's +x side");
    let head = words([f.cx as u64, f.cy as u64, f.cz as u64].into_iter().chain(e.origin.map(|v| v as u64)));
    let at = find(&bytes, &head, 12).expect("the window's flow") + 48 + 6 + if e.core.is_some() { 48 } else { 0 };
    // Block (cx − 1, 0, 0)'s + face along x: the box's side.
    let k = at + (f.cx - 1) * 3 * 8;
    assert_eq!(i64::from_le_bytes(bytes[k..k + 8].try_into().unwrap()), f.vel[f.cx - 1][0] as i64);
    for (v, reads) in [(20_000i64, true), (-fv_core::flow::MAX_WIND, true), (fv_core::flow::MAX_WIND + 1, false)] {
        let mut b = bytes.clone();
        b[k..k + 8].copy_from_slice(&v.to_le_bytes());
        match checkpoint::try_import(&b) {
            Ok(mut s) if reads => { assert_eq!(s.flow.vel[f.cx - 1][0] as i64, v); s.step(); s.step() }
            Err(why) if !reads => assert!(why.contains("a flow velocity"), "{why}"),
            r => panic!("{v} mm/s: {:?}", r.map(|_| "read")),
        }
    }
}

/// Moisture a command or a scene may give (a `Put`'s u16 per mille of the
/// heaviest solid, a valley's grass at any per mille) more than the pores
/// hold, which stays until it evaporates: a checkpoint holding it reads.
#[test]
fn the_wettest_cells_a_command_or_scene_makes_read() {
    for sub in [STONE, IRON] {
        let mut sim = small_box();
        let t = sim.world.tick;
        sim.schedule(Scheduled { tick: t, peer: 0, seq: 9, command: Command::Put { x: 4, y: 4, z: 1, fill: Fill::Solid { substance: sub, moisture: u16::MAX, bonds: BOND_X | BOND_Y | BOND_Z }, t: celsius(15) } });
        sim.step();
        assert!(sim.world.get(4, 4, 1).water.0 > 100_000_000_000, "{sub}: {:?}", sim.world.get(4, 4, 1).water);
        let back = checkpoint::try_import(&checkpoint::export(&sim)).unwrap_or_else(|e| panic!("{sub}: refused: {e}"));
        assert_eq!(back.hash(), sim.hash());
    }
    let v = fv_core::scene::valley(7, 24, 24, i32::MAX as i64);
    let sim = Sim::new(v.world, Sky::afternoon());
    let back = checkpoint::try_import(&checkpoint::export(&sim)).unwrap_or_else(|e| panic!("the wettest valley refused: {e}"));
    assert_eq!(back.hash(), sim.hash());
}

/// A sleeping piece whose rotation is no rotation (a zero quaternion, or
/// one far from unit length), or of no mass or less: refused.
#[test]
fn a_sleeping_piece_without_a_rotation_or_a_mass_is_refused() {
    let bytes = checkpoint::export(&sleeping_piece());
    // (After BOD2: the next id, the count, then the first piece's pose:
    // translation, rotation x, y, z, w, mass, start z, each an f32 in a word.)
    let at = bytes.windows(4).rposition(|w| w == b"BOD2").expect("BOD2") + 4 + 16;
    let with = |k: usize, v: &[f32]| { let mut b = bytes.clone(); for (j, x) in v.iter().enumerate() { b[at + 8 * (k + j)..at + 8 * (k + j + 1)].copy_from_slice(&(x.to_bits() as u64).to_le_bytes()) } b };
    assert!(checkpoint::try_import(&with(0, &[])).is_ok());
    for (k, v, says) in [(3, &[0.0f32, 0.0, 0.0, 0.0][..], "rotation"), (3, &[0.0, 0.0, 0.0, 2.0], "rotation"), (7, &[0.0], "mass"), (7, &[-1.0], "mass")] {
        let why = checkpoint::try_import(&with(k, v)).err().unwrap_or_else(|| panic!("{v:?} at {k} read"));
        assert!(why.contains(says), "{why}");
    }
}

/// The shard of positions this run takes, `FV_FUZZ_SHARD=k/n` (positions
/// k, k + n, …; lengths too): all of them without it.
fn shard() -> (usize, usize) {
    let Ok(v) = std::env::var("FV_FUZZ_SHARD") else { return (0, 1) };
    let (k, n) = v.split_once('/').expect("FV_FUZZ_SHARD=k/n");
    let (k, n): (usize, usize) = (k.parse().expect("k"), n.parse().expect("n"));
    assert!(k < n, "FV_FUZZ_SHARD: k < n");
    (k, n)
}

/// Every length and every position (all three flips) of `sim`'s
/// checkpoint in this run's [`shard`], every one that reads stepped two
/// ticks.
fn every_byte(name: &str, sim: &Sim) {
    let (k, n) = shard();
    let len = checkpoint::export(sim).len();
    let mine: Vec<usize> = (k..len).step_by(n).collect();
    std::panic::set_hook(Box::new(|_| {}));
    fuzz(&format!("{name}, shard {k}/{n}"), sim, false, Some(mine.clone()), Some(mine), usize::MAX);
    let _ = std::panic::take_hook();
}

/// A puddle in the small box holding absurd heat in its water's store is
/// refused, or steps without a panic: as it boils away the store's
/// temperature rises (water takes less heat as vapour than it held), and
/// once overflowed it (bytes 22 496 and 24 496 XOR 0x01, the top byte of
/// the store of the puddle's cells (3, 3, 2) and (3, 5, 2): 72 GJ), or the
/// heat flow beside it (2^51 µJ and up, 900 000 K) in its first step.
#[test]
fn a_puddle_holding_absurd_heat_is_refused_or_steps() {
    let base = small_box();
    let bytes = checkpoint::export(&base);
    let step = |b: &[u8]| -> Result<String, String> {
        match catch_unwind(AssertUnwindSafe(|| checkpoint::try_import(b))) {
            Err(p) => Err(format!("import panicked: {}", message(&*p))),
            Ok(Err(e)) => Ok(format!("refused: {e}")),
            Ok(Ok(mut s)) => catch_unwind(AssertUnwindSafe(|| { s.step(); s.step() })).map(|_| "read and stepped".into()).map_err(|p| format!("a step panicked: {}", message(&*p))),
        }
    };
    // The flips the sweep found.
    for i in [22_496usize, 24_496] {
        let mut b = bytes.clone();
        b[i] ^= 0x01;
        let r = step(&b).unwrap_or_else(|e| panic!("byte {i} ^0x01: {e}"));
        eprintln!("byte {i} ^0x01: {r}");
    }
    // And the store itself, at each power of two from 2^40 µJ to 2^62, in
    // each of the two cells (so the case holds if the layout moves).
    for at in [[3usize, 3, 2], [3, 5, 2]] {
        let c = base.world.get(at[0], at[1], at[2]);
        assert!(c.water.0 > 0 && c.solid.iter().all(|m| m.0 == 0), "{at:?}: a puddle");
        for k in 40..=62 {
            let mut s = checkpoint::try_import(&bytes).unwrap();
            let mut c = *s.world.get(at[0], at[1], at[2]);
            c.solid_energy = Energy(c.solid_energy.0 | 1 << k);
            s.world.set(at[0], at[1], at[2], c);
            let r = step(&checkpoint::export(&s)).unwrap_or_else(|e| panic!("{at:?} with 2^{k} µJ: {e}"));
            if k % 4 == 0 { eprintln!("{at:?} with 2^{k} µJ: {r}") }
        }
    }
}

/// Where section `tag` begins in a checkpoint of a generated world on
/// levels, and its entries' count: the one whose entries end where the
/// next of `CLF1`, `CNB1`, `CBF1` or `LVL1` begins (cells may hold the
/// same four bytes by chance).
fn section(bytes: &[u8], tag: &[u8; 4], entry: usize) -> Option<(usize, u64)> {
    let mut from = 0;
    while let Some(p) = find(bytes, tag, from) {
        from = p + 1;
        let Some(n) = bytes.get(p + 4..p + 12).map(|w| u64::from_le_bytes(w.try_into().unwrap())) else { continue };
        let end = (n as usize).checked_mul(entry).and_then(|v| v.checked_add(p + 12));
        if end.and_then(|e| bytes.get(e..e + 4)).is_some_and(|t| [&b"CLF1"[..], b"CNB1", b"CBF1", b"LVL1"].contains(&t)) { return Some((p, n)) }
    }
    None
}

/// A generated world on two levels with leaves sheltering its coarse wind
/// (`CLF1`) and refined ground noted as holding what it no longer does
/// (`CNB1`): the refined valley's fire, run on until both hold entries.
fn leafy_and_noted() -> (Sim, Vec<u8>) {
    let mut sim = valley(2, 4, true, Params::default());
    for _ in 0..80 {
        sim.step();
        let b = checkpoint::export(&sim);
        let leaves = section(&b, b"CLF1", fv_core::levels::LEAF_BLOCK_BYTES).map_or(0, |s| s.1);
        let noted = section(&b, b"CNB1", fv_core::levels::NOTED_BYTES).map_or(0, |s| s.1);
        if leaves > 0 && noted > 0 { return (sim, b) }
    }
    panic!("no leaves and noted ground in 80 ticks")
}

/// The leaves (`CLF1`) and the noted ground (`CNB1`) a generated world's
/// checkpoint holds (main 93ffd07) read back exactly: the same hash, the
/// same checkpoint again, and the same three ticks on as the world saved.
#[test]
fn leaves_and_noted_ground_read_back_exactly() {
    let (mut sim, bytes) = leafy_and_noted();
    let mut back = checkpoint::try_import(&bytes).unwrap_or_else(|e| panic!("refused: {e}"));
    assert_eq!(back.hash(), sim.hash(), "the same world");
    assert_eq!(checkpoint::export(&back), bytes, "the same checkpoint again");
    for _ in 0..3 { sim.step(); back.step() }
    assert_eq!(back.hash(), sim.hash(), "three ticks on");
}

/// `CLF1` and `CNB1` cut short, with any byte flipped, or with counts and
/// entries past what the levels hold: refused, saying why, never a panic
/// (and those that read step two ticks).
#[test]
fn leaves_and_noted_ground_out_of_bounds_are_refused() {
    let (sim, bytes) = leafy_and_noted();
    let bricks = sim.levels.as_ref().unwrap().brick_order().len();
    let try_ = |b: &[u8]| -> Result<Result<(), String>, String> {
        match catch_unwind(AssertUnwindSafe(|| checkpoint::try_import(b))) {
            Err(p) => Err(format!("import panicked: {}", message(&*p))),
            Ok(Err(e)) => Ok(Err(e)),
            Ok(Ok(mut s)) => catch_unwind(AssertUnwindSafe(|| { s.step(); s.step() })).map(|_| Ok(())).map_err(|p| format!("a step panicked: {}", message(&*p))),
        }
    };
    let refused = |b: &[u8], what: &str, says: &str| match try_(b) {
        Ok(Err(e)) => assert!(e.contains(says), "{what}: {e}"),
        Ok(Ok(())) => panic!("{what}: read"),
        Err(e) => panic!("{what}: {e}"),
    };
    std::panic::set_hook(Box::new(|_| {}));
    for (tag, entry) in [(b"CLF1", fv_core::levels::LEAF_BLOCK_BYTES), (b"CNB1", fv_core::levels::NOTED_BYTES)] {
        let tag: &[u8; 4] = tag;
        let name = String::from_utf8_lossy(tag).into_owned();
        let (p, n) = section(&bytes, tag, entry).unwrap();
        let end = p + 12 + n as usize * entry;
        // Cut anywhere in it (its length made the cut's): refused.
        for at in p + 1..end { match try_(&cut(&bytes, at, true)) { Err(e) => panic!("{name} cut at {at}: {e}"), Ok(Ok(())) => panic!("{name} cut at {at}: read"), Ok(Err(_)) => {} } }
        // Each byte flipped three ways: an error or a world that steps.
        let mut read = 0;
        for at in p..end { for m in [0x01u8, 0x80, 0xFF] { let mut b = bytes.clone(); b[at] ^= m; match try_(&b) { Err(e) => panic!("{name} byte {at} ^{m:#04x}: {e}"), Ok(Ok(())) => read += 1, Ok(Err(_)) => {} } } }
        eprintln!("{name}: {n} entries, {} bytes; {read} of {} flips read and stepped", end - p, 3 * (end - p));
        // Counts past the bytes, and past the levels with the bytes there.
        for c in [u64::MAX, 1 << 40, n + 1] { refused(&splice(&bytes, p + 4, 8, &c.to_le_bytes()), &format!("{name} count {c}"), "") }
        // (One more than the level bricks, or their coarse cells, hold.)
        let most = if &tag[..] == b"CLF1" { bricks } else { bricks * fv_core::levels::CC };
        let extra = most + 1 - n as usize;
        let mut b = splice(&bytes, end, 0, &vec![0u8; extra * entry]);
        b[p + 4..p + 12].copy_from_slice(&(n + extra as u64).to_le_bytes());
        refused(&b, &format!("{name} count {} with its bytes", n + extra as u64), "for");
        // An entry for no level brick or cell, and two out of order.
        refused(&splice(&bytes, p + 12, 4, &u32::MAX.to_le_bytes()), &format!("{name} entry {}", u32::MAX), "of");
        if n >= 2 {
            let first = bytes[p + 12..p + 16].to_vec();
            refused(&splice(&bytes, p + 12 + entry, 4, &first), &format!("{name} the first entry twice"), "out of order");
        }
    }
    // The noted ground's own values: flags past 1, room and drag past what
    // any cell makes, background air past a coarse cell's bounds.
    let (p, _) = section(&bytes, b"CNB1", fv_core::levels::NOTED_BYTES).unwrap();
    let e0 = p + 12;
    let field = |i: usize| e0 + 4 + i * 8;
    let nf = (fv_core::levels::NOTED_BYTES - 4) / 8 - 7;
    for (i, v, what) in [(nf + 1, 2u64, "flag"), (nf + 3, 7, "flag"), (nf, u64::MAX, "room"), (nf, 1 << 40, "room"), (nf + 2, 1 << 40, "drag"), (nf + 2, u64::MAX, "drag"), (0, i64::MAX as u64, "air"), (nf - 1, i64::MIN as u64, "air")] {
        refused(&splice(&bytes, field(i), 8, &v.to_le_bytes()), &format!("CNB1 {what} {v:#x}"), "");
    }
    let _ = std::panic::take_hook();
}

/// Every section tag the checkpoint writer emits has a checked reader (read
/// with `next_is`, as `try_import` reads them all) and is in a checkpoint
/// the fuzz sweep above (`a_corrupt_checkpoint_never_panics_the_importer`)
/// or this file's section cases cut and flip. A new section fails this
/// until its reader and a fuzz case come with it (CLAUDE.md).
#[test]
fn section_tags_have_checked_readers() {
    let src = include_str!("../src/checkpoint.rs");
    let tags = |pat: &str| -> std::collections::BTreeSet<String> {
        src.match_indices(pat).filter_map(|(i, _)| src.get(i + pat.len()..i + pat.len() + 4)).filter(|t| t.bytes().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())).map(str::to_string).collect()
    };
    let written = tags("extend_from_slice(b\"");
    let read = tags("next_is(b\"");
    assert!(written.len() >= 13, "the writer's tags: {written:?}");
    let unread: Vec<_> = written.difference(&read).collect();
    assert!(unread.is_empty(), "section tags written with no checked reader: {unread:?}");
    // In the checkpoints the sweep and the section cases take apart.
    let worlds: Vec<Vec<u8>> = [small_box(), generated(), refined(), sleeping_piece(), sparse_plain(), every_section(), leafy_and_noted().0, waiting(), unlevelled(), frozen_box(), frozen_sparse(), snowy(), purse()].iter().map(checkpoint::export).collect();
    let uncovered: Vec<_> = written.iter().filter(|t| !worlds.iter().any(|b| find(b, t.as_bytes(), 0).is_some())).collect();
    assert!(uncovered.is_empty(), "section tags no fuzz case's checkpoint holds: {uncovered:?}");
    // A generated world's save (gen.rs) ends with its ground's hash, read
    // with `next_is` too, in the sweep's generated world and fuzzed in
    // `a_checkpoint_carries_its_grounds_hash`.
    let gen = include_str!("../src/gen.rs");
    assert!(gen.contains("extend_from_slice(b\"FVGH\")") && gen.contains("next_is(b\"FVGH\")"), "the ground's hash written and read");
    assert!(find(&worlds[1], b"FVGH", 0).is_some(), "the generated world's save holds its ground's hash");
}

#[test]
#[ignore = "nightly: every byte (slow-tests.yml)"]
fn every_byte_of_a_small_box() { every_byte("a small box", &small_box()) }

#[test]
#[ignore = "nightly: every byte (slow-tests.yml)"]
fn every_byte_of_a_generated_world() { every_byte("a generated world", &generated()) }

#[test]
#[ignore = "nightly: every byte (slow-tests.yml)"]
fn every_byte_of_a_refined_world() { every_byte("a generated world, refined", &refined()) }

#[test]
#[ignore = "nightly: every byte (slow-tests.yml)"]
fn every_byte_of_a_split_world() { every_byte("a generated world, split", &split()) }

#[test]
#[ignore = "nightly: every byte (slow-tests.yml)"]
fn every_byte_of_a_sleeping_piece() { every_byte("a sleeping piece", &sleeping_piece()) }

// ─── The v3 review's findings (25 Dec): each refused, saying why, where
// a real checkpoint never goes; and what a real one holds still reads.

/// A copy of `sim`, through its checkpoint.
fn copy(sim: &Sim) -> Sim { checkpoint::import(&checkpoint::export(sim)) }

/// `sim`'s checkpoint refused, saying `says`, in under two seconds.
fn refused(sim: &Sim, says: &str) {
    let t = std::time::Instant::now();
    let why = match catch_unwind(AssertUnwindSafe(|| checkpoint::try_import(&checkpoint::export(sim)))) {
        Err(p) => panic!("import panicked: {}", message(&*p)),
        Ok(Ok(_)) => panic!("read (wanted refused: {says})"),
        Ok(Err(e)) => e,
    };
    assert!(why.contains(says), "{why} (wanted {says})");
    assert!(t.elapsed() < std::time::Duration::from_secs(2), "refused at once, not in {:?}", t.elapsed());
}

/// `sim`'s checkpoint read back with its hash, then stepped `n` ticks.
fn reads(sim: &Sim, n: usize) {
    let mut back = checkpoint::try_import(&checkpoint::export(sim)).unwrap_or_else(|e| panic!("refused: {e}"));
    assert_eq!(back.hash(), sim.hash());
    for _ in 0..n { back.step() }
}

/// A small box with a lone stone cell settled (RST1) and a resting pose
/// (RSP1) `rest`.
fn settled_with(rest: Option<fv_core::bodies::RestPose>) -> Sim {
    let mut s = small_box();
    s.queue.clear();
    let subs = s.world.subs.clone();
    s.world.set(4, 4, 6, Cell::solid_of(STONE, 1000, 2, celsius(15), &subs));
    s.bodies.record_settled(&s.world, vec![[4, 4, 6]]);
    s.bodies.settled[0].rest = rest;
    s
}

/// Finding 1: a settled piece's resting pose (RSP1) of no cells (which
/// panicked rebuilding its body), of cells not its own, offsets far
/// outside any box, or a rotation that isn't one: refused. One as
/// `Bodies::settle` records it reads.
#[test]
fn review_a_resting_pose_of_no_cells_or_no_rotation_is_refused() {
    let pose = |q: [f32; 4]| [0.45f32, 0.45, 0.65, q[0], q[1], q[2], q[3]].map(f32::to_bits);
    let unit = pose([0.0, 0.0, 0.0, 1.0]);
    reads(&settled_with(Some(fv_core::bodies::RestPose { pose: unit, map: vec![([4, 4, 6], [0, 0, 0])] })), 3);
    // (An offset below zero, as a sleeping piece's may be: reads and steps.)
    reads(&settled_with(Some(fv_core::bodies::RestPose { pose: unit, map: vec![([4, 4, 6], [-1, -1, -1])] })), 30);
    refused(&settled_with(Some(fv_core::bodies::RestPose { pose: unit, map: vec![] })), "resting cells aren't its cells");
    refused(&settled_with(Some(fv_core::bodies::RestPose { pose: unit, map: vec![([4, 4, 5], [0, 0, 0])] })), "resting cells aren't its cells");
    refused(&settled_with(Some(fv_core::bodies::RestPose { pose: unit, map: vec![([4, 4, 6], [1 << 20, 0, 0])] })), "far outside any box");
    refused(&settled_with(Some(fv_core::bodies::RestPose { pose: pose([0.0; 4]), map: vec![([4, 4, 6], [0, 0, 0])] })), "isn't a rotation");
    refused(&settled_with(Some(fv_core::bodies::RestPose { pose: pose([0.0, 0.0, 0.0, 2.0]), map: vec![([4, 4, 6], [0, 0, 0])] })), "isn't a rotation");
}

/// Finding 2: a queued held flame that takes heat out (no caller makes
/// one), which ran a cell's store below zero or past an i64: refused in a
/// checkpoint by the check every command meets when its tick comes.
#[test]
fn review_a_queued_command_taking_heat_out_is_refused() {
    let mut s = small_box();
    let t = s.world.tick;
    s.schedule(Scheduled { tick: t, peer: 0, seq: 9, command: Command::Heat { x: 3, y: 3, z: 5, energy: Energy(-1) } });
    refused(&s, "a queued command out of bounds: a held flame of -1");
    let mut s = small_box();
    s.schedule(Scheduled { tick: t, peer: 0, seq: 9, command: Command::Put { x: 3, y: 3, z: 5, fill: Fill::Air, t: Temperature(-5) } });
    refused(&s, "a queued command out of bounds");
}

/// Ask A: the same check on live commands, when their tick comes, on every
/// peer alike. Two worlds given the same commands, a bad one among good
/// ones (heat taken out, and heat into one cell past what a cell holds,
/// counted in the order they are applied): both refuse the same, never
/// panic, and stay equal to each other, and to a world never sent them.
#[test]
fn review_two_peers_refuse_the_same_bad_live_commands_and_stay_equal() {
    let (mut a, mut b, mut c) = (small_box(), small_box(), small_box());
    let t = a.world.tick;
    let good = |seq| Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: 3, y: 3, z: 2, energy: joules(200) } };
    let mut bad = vec![Scheduled { tick: t, peer: 1, seq: 0, command: Command::Heat { x: 3, y: 3, z: 5, energy: Energy(-(1 << 56)) } }];
    // (200 flames of 2^56 µJ on one air cell: the first is let in, the rest
    // past what a cell holds. Before, 128 of these overflowed the store.)
    bad.extend((0..200).map(|i| Scheduled { tick: t, peer: 2, seq: i, command: Command::Heat { x: 5, y: 5, z: 6, energy: Energy(1 << 56) } }));
    bad.push(Scheduled { tick: t, peer: 3, seq: 0, command: Command::Gas { x: 3, y: 3, z: 5, mass: Mass(-1) } });
    for s in [&mut a, &mut b] { s.schedule(good(10)); for x in &bad { s.schedule(*x) } s.schedule(good(11)) }
    c.schedule(good(10));
    c.schedule(good(11));
    c.schedule(bad[1]);
    for s in [&mut a, &mut b, &mut c] { catch_unwind(AssertUnwindSafe(|| { s.step(); s.step() })).unwrap_or_else(|p| panic!("a step panicked: {}", message(&*p))) }
    assert_eq!(a.hash(), b.hash(), "both peers alike");
    assert_eq!(a.hash(), c.hash(), "as if the refused were never sent");
    assert_eq!(a.refused.len(), 201, "{:?}", a.refused.iter().map(|r| &r.1).collect::<Vec<_>>());
    assert_eq!(a.refused.iter().map(|r| (r.0, r.1.clone())).collect::<Vec<_>>(), b.refused.iter().map(|r| (r.0, r.1.clone())).collect::<Vec<_>>());
    assert!(a.refused.iter().any(|r| r.1.contains("held flame of -")) && a.refused.iter().any(|r| r.1.contains("past what a cell may hold")) && a.refused.iter().any(|r| r.1.contains("gas of -1")));
    assert_eq!((a.energy_gap(), a.mass_gap()), (0, 0));
    assert!(a.first_impossible().is_none());
}

/// Findings 4 and 5: a level buffer or a sparse pool's ring wider than
/// anything sets (each brick walked (2r + 1)³ bricks round): refused. The
/// widest set reads: 99 in a pool that isn't generated (`levels.rs`'s
/// every-brick-resident test), 3 in a generated world (the v4 review: its
/// scenes use 1 or 2, and ring 12 asked for 2.1 GB at the first regrid).
#[test]
fn review_a_level_buffer_or_ring_wider_than_any_set_is_refused() {
    for (world, cases) in [
        (sparse_plain(), vec![(99, 1, None), (1, 99, None), (100, 1, Some("a level buffer of 100")), (i32::MAX, 1, Some("a level buffer of")), (-1, 1, Some("a level buffer of -1")), (1, 100, Some("ring of 100")), (1, i32::MAX, Some("ring of"))]),
        (refined(), vec![(3, 1, None), (1, 3, None), (4, 1, Some("buffer of 4")), (1, 4, Some("ring of 4")), (100, 1, Some("a level buffer of 100")), (-1, 1, Some("a level buffer of -1")), (1, 100, Some("ring of 100")), (1, i32::MAX, Some("ring of"))]),
    ] {
        for (buffer, ring, says) in cases {
            let mut s = copy(&world);
            let lv = s.levels.as_mut().unwrap();
            (lv.p.buffer, lv.p.ring) = (buffer, ring);
            match says { None => reads(&s, 0), Some(says) => refused(&s, says) }
        }
    }
}

/// Finding 6: a settled record spanning far more than its cells can (a
/// piece is joined face to face, so k cells span at most k − 1, and settle
/// at most a face aside), whose digest walked the box every few ticks:
/// refused, as are records out of order or of no cells, and records whose
/// surroundings together span more than 2^20 (`MAX_SETTLED_WALK`) cells.
#[test]
fn review_a_settled_record_spanning_the_box_is_refused() {
    let mut s = small_box();
    s.queue.clear();
    s.bodies.settled.push(fv_core::bodies::Settled { cells: vec![[0, 0, 2], [6, 6, 2]], around: 0, rest: None });
    reads(&s, 0); // (2 cells may span 2·2 + 2 = 6 across, 7 cells; 8 is past it.)
    let mut s = small_box();
    s.bodies.settled.push(fv_core::bodies::Settled { cells: vec![[0, 0, 2], [7, 0, 2]], around: 0, rest: None });
    refused(&s, "a settled piece of 2 cells across 8 × 1 cells");
    let mut s = small_box();
    s.bodies.settled.push(fv_core::bodies::Settled { cells: vec![[1, 0, 2], [0, 0, 2]], around: 0, rest: None });
    refused(&s, "out of order");
    let mut s = small_box();
    s.bodies.settled.push(fv_core::bodies::Settled { cells: vec![], around: 0, rest: None });
    refused(&s, "of no cells");
    // (A tall box: each 2-cell record, a cell and one dropped to the
    // floor, walks 4 × 3 × 1 026 cells; 86 of them, past 2^20.)
    for (n, ok) in [(85, true), (86, false)] {
        let mut w = World::new(8, 8, 1_024, 3, celsius(15));
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
        for y in 0..8 { for x in 0..8 { w.set(x, y, 0, stone) } }
        let mut s = Sim::new(w, Sky::NIGHT);
        for i in 0..n { s.bodies.settled.push(fv_core::bodies::Settled { cells: vec![[i % 7, 0, 0], [i % 7 + 1, 0, 1_023]], around: 0, rest: None }) }
        if ok { reads(&s, 0) } else { refused(&s, "surroundings span") }
    }
}

/// Finding 7: one edited at the four corners of the page's widest valley
/// (256 m) reads, and touches four lake tiles at most, within what an edit
/// log may make the generator fill (`gen::MAX_LAKE_SAMPLES`).
#[test]
fn review_an_edit_log_over_many_lake_tiles_is_refused() {
    use fv_core::gen::{Coarse, Save};
    let p = GenParams::default();
    let g = Generator::new(7, p);
    let subs = g.subs.clone();
    let save = |e: &Edits| Save::export_parts(&g, e, &Coarse::new(8));
    // The 256 m valley's box (`fv-wasm` `valley::build_in`): 2 560 cells
    // across, centred on the river at row 160; edited at its corners.
    let (cx, cy, half) = (p.valley_x, 160i64, 1_280i64);
    let mut e = Edits::new();
    for (x, y) in [(cx - half, cy - half), (cx + half - 1, cy - half), (cx - half, cy + half - 1), (cx + half - 1, cy + half - 1)] {
        e.set(&g, x, y, g.height(x, y) + 3, Cell::air(celsius(20), &subs));
    }
    let tiles: std::collections::BTreeSet<(i64, i64)> = [cx - half - 8, cx + half + 16].iter().flat_map(|&x| [cy - half - 8, cy + half + 16].map(|y| (x.div_euclid(p.lake_tile), y.div_euclid(p.lake_tile)))).collect();
    eprintln!("the 256 m valley's corners: {} lake tiles", tiles.len());
    assert!(tiles.len() <= 4);
    assert!(Save::try_import_bounded(&save(&e), &[]).is_ok(), "the widest valley's edits read");
    // (A log over more tiles is refused before the generator fills them:
    // `gen.rs`'s `an_edit_log_over_more_lake_tiles_than_a_box_holds_is_refused`,
    // as filling 65 here would take a minute.)
}

/// The overflows a debug build panicked on (a release build wrapped): a
/// tick past any a world reaches, a flow's pressure past what its solve
/// carries, the books past MAX_BOOK, the levels' sub-step or step counts
/// past theirs. Refused.
#[test]
fn review_counts_and_totals_past_their_bounds_are_refused() {
    let mut s = small_box();
    s.queue.clear();
    s.world.tick = u64::MAX;
    refused(&s, "beyond any a world reaches");
    let mut s = small_box();
    s.world.tick = (1 << 48) - 1;
    s.queue.clear();
    reads(&s, 2);
    let mut s = small_box();
    s.flow.pressure[0] = i64::MAX;
    refused(&s, "a flow pressure");
    let mut s = small_box();
    s.flow.pressure[0] = fv_core::flow::MAX_PRESSURE;
    reads(&s, 0);
    let mut s = small_box();
    s.books.radiation_in = i128::MAX;
    refused(&s, "a total of the books");
    let mut s = small_box();
    s.books.start.thermal = -(1 << 93);
    refused(&s, "a total of the books");
    let r = refined();
    let mut s = copy(&r);
    s.levels.as_mut().unwrap().sub = u64::MAX;
    refused(&s, "ticks into a coarse step");
    let mut s = copy(&r);
    s.levels.as_mut().unwrap().steps = u64::MAX;
    refused(&s, "coarse steps");
    let mut s = copy(&r);
    s.levels.as_mut().unwrap().flow.pressure[0] = i64::MIN;
    refused(&s, "a flow pressure");
    // (i64::MIN, whose `abs` a release build left negative, past every
    // bound: a wind, an amount.)
    let mut s = small_box();
    s.flow.wind = [i64::MIN, 0];
    refused(&s, "a wind out of bounds");
    let mut s = copy(&r);
    s.levels.as_mut().unwrap().flow.wind = [i64::MIN, 0];
    refused(&s, "a coarse wind out of bounds");
    let mut s = copy(&r);
    s.levels.as_mut().unwrap().edge_tally.energy_in = i64::MAX;
    refused(&s, "an edge tally");
}

/// Finding 7, from the box's geometry (lead, 25 Dec): a generated world's
/// import fills the lake tiles its box's footprint touches, and no more.
/// A peer's (`try_import`) box whose footprint asks for more lake samples
/// than the widest valley a peer can send (256 m: 2 × 2 default tiles) is
/// refused before any is filled, whatever box it claims; and an edit
/// outside the box, which the engine never records, is refused on every
/// path.
#[test]
fn review_a_peers_generated_box_past_the_widest_valley_or_an_edit_outside_it_is_refused() {
    let g = generated();
    let bytes = checkpoint::export(&g);
    assert!(checkpoint::try_import(&bytes).is_ok());
    // (Counted in samples: this world's small lake tiles, 1 024 cells and
    // 256 of margin, 147 456 samples each, fill four default tiles'
    // samples at some 400 tiles, 20 a side: 20 480 cells.)
    for n in [24_576u64, 65_536] {
        let mut b = bytes.clone();
        b[12..20].copy_from_slice(&n.to_le_bytes());
        b[20..28].copy_from_slice(&n.to_le_bytes());
        let t = std::time::Instant::now();
        let why = match checkpoint::try_import(&b) { Ok(s) => panic!("{n}: read, a box of {} × {} cells", s.world.nx, s.world.ny), Err(e) => e };
        assert!(why.contains("lake samples, more than a world sent by a peer"), "{n}: {why}");
        assert!(t.elapsed() < std::time::Duration::from_secs(2), "{:?}", t.elapsed());
    }
    // An edit a brick beyond the box's +x side.
    let gn = gen();
    let f = grass(&gn);
    let n = 4;
    let (x0, y0) = ((f[0] / 8) as i32 - n / 2, (f[1] / 8) as i32 - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = gn.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    for (bx, inside) in [(x0 + n - 1, true), (x0 + n, false)] {
        let mut e = Edits::new();
        let (x, y) = (bx as i64 * 8 + 3, y0 as i64 * 8 + 3);
        e.set(&gn, x, y, gn.height(x, y) + 2, Cell::air(celsius(20), &gn.subs.clone()));
        let w = gn.pool(e, [x0, y0, lo], [n as usize, n as usize, (hi - lo + 3) as usize], (gn.params().floor_z / 8) as i32);
        let mut sim = Sim::new(w, Sky::afternoon());
        sim.enable_levels_gen(Params::default(), &[]);
        sim.step();
        let b = checkpoint::export(&sim);
        for (path, r) in [("peer", checkpoint::try_import(&b)), ("local", checkpoint::try_import_local(&b))] {
            match r {
                Ok(s) => { assert!(inside, "{path}: an edit outside the box read"); assert_eq!(s.hash(), sim.hash()) }
                Err(why) => assert!(!inside && why.contains("outside the world's box"), "{path}: {why}"),
            }
        }
    }
}


// ─── The v4 review's findings (25 Dec), as its probes made them: each
// refused, saying why, or read and stepped without a panic. Its checkpoint
// rewriter (`rebuild`) swaps a generated world's box, generator and level
// bricks.

fn var(out: &mut Vec<u8>, mut v: u64) { while v >= 0x80 { out.push(v as u8 | 0x80); v >>= 7 } out.push(v as u8) }
fn zig(out: &mut Vec<u8>, v: i64) { var(out, ((v << 1) ^ (v >> 63)) as u64) }
fn rvar(b: &[u8], at: &mut usize) -> u64 { let (mut v, mut s) = (0u64, 0); loop { let x = b[*at]; *at += 1; v |= ((x & 0x7f) as u64) << s; if x < 0x80 { return v } s += 7 } }
fn rzig(b: &[u8], at: &mut usize) -> i64 { let v = rvar(b, at); ((v >> 1) as i64) ^ -((v & 1) as i64) }
fn rfind(b: &[u8], t: &[u8]) -> Option<usize> { b.windows(t.len()).rposition(|w| w == t) }
fn relen(b: &mut Vec<u8>) { let n = b.len() as u64; b[4..12].copy_from_slice(&n.to_le_bytes()) }

/// A level brick for `rebuild`: its key, flags (1: coarse) and temperature.
struct LB { k: [i32; 3], flags: u64, t: i64 }

/// A generated (nothing resident) checkpoint `ck` with its box `boxn`
/// (cells), its generator's parameters and its level bricks replaced, and
/// `fixed` levels if given (CFK1 and CBF1 dropped).
fn rebuild(ck: &[u8], boxn: Option<[u64; 3]>, params: Option<GenParams>, bricks: &[LB], fixed: Option<Vec<bool>>) -> Vec<u8> {
    use fv_core::gen::Save;
    use fv_core::levels::{CC, NF};
    let s = find(ck, b"FVG3", 0).unwrap();
    let slen = u64::from_le_bytes(ck[s - 8..s].try_into().unwrap()) as usize;
    let mut out = ck[..s - 8].to_vec();
    if let Some(n) = boxn { for a in 0..3 { out[12 + 8 * a..20 + 8 * a].copy_from_slice(&n[a].to_le_bytes()) } }
    let save = &ck[s..s + slen];
    // (Its ground's hash taken again, as its writer would, over the box it
    // has now (its columns): the save read without it.)
    assert_eq!(&save[slen - 12..slen - 8], b"FVGH", "the save ends with its ground's hash");
    let corner: [i32; 3] = core::array::from_fn(|a| i64::from_le_bytes(ck[s - 32 + 8 * a..s - 24 + 8 * a].try_into().unwrap()) as i32);
    let n = boxn.unwrap_or_else(|| core::array::from_fn(|a| u64::from_le_bytes(ck[12 + 8 * a..20 + 8 * a].try_into().unwrap())));
    let sv = Save::try_import(&save[..slen - 12]).unwrap();
    let (gen, edits) = match params { None => (sv.gen, sv.edits), Some(p) => (Generator::new(sv.gen.seed(), p), Edits::new()) };
    let save = Save::export_parts_with(&gen, &edits, &sv.coarse, &[], Some((corner, n.map(|v| v / 8))));
    out.extend_from_slice(&(save.len() as u64).to_le_bytes());
    out.extend_from_slice(&save);
    let lvl = rfind(ck, b"LVL1").unwrap();
    let cfk = rfind(&ck[..lvl], b"CFK1").unwrap();
    out.extend_from_slice(&ck[s + slen..cfk]);
    out.extend_from_slice(b"LVL1");
    let body = &ck[lvl + 4..];
    let mut head = body[..112].to_vec();
    head[96..104].copy_from_slice(&0i64.to_le_bytes());
    match &fixed {
        None => out.extend_from_slice(&head),
        Some(f) => { out.extend_from_slice(&head[..72]); out.extend_from_slice(&(f.len() as i64).to_le_bytes()); for &v in f { out.extend_from_slice(&(v as i64).to_le_bytes()) } out.extend_from_slice(&head[80..]) }
    }
    let mut at = 112;
    for _ in 0..8 { rzig(body, &mut at); }
    let ring = rzig(body, &mut at); if ring < 0 { rzig(body, &mut at); }
    for _ in 0..(3 + GASES + 2) { rzig(body, &mut at); }
    out.extend_from_slice(&body[112..at]);
    var(&mut out, bricks.len() as u64);
    let mut last = [0i64; 3];
    for b in bricks {
        for a in 0..3 { zig(&mut out, b.k[a] as i64 - last[a]); last[a] = b.k[a] as i64 }
        var(&mut out, b.flags); var(&mut out, 0);
        for _ in 0..4 { zig(&mut out, 0) }
        for _ in 0..CC { zig(&mut out, b.t); if b.flags & 1 == 0 { for _ in 0..NF { zig(&mut out, 0) } } }
    }
    var(&mut out, 0);
    for _ in 0..fv_core::ledger::Totals::WORDS { var(&mut out, 0) }
    relen(&mut out);
    out
}

/// `ck` with its generated world's ring set to `ring`.
fn with_ring(ck: &[u8], ring: i64) -> Vec<u8> {
    let lvl = rfind(ck, b"LVL1").unwrap() + 4;
    let mut at = lvl + 112;
    for _ in 0..8 { rzig(ck, &mut at); }
    let start = at;
    let old = rzig(ck, &mut at);
    let split = if old < 0 { Some(rzig(ck, &mut at)) } else { None };
    let mut out = ck[..start].to_vec();
    match split { Some(s) => { zig(&mut out, -1 - ring); zig(&mut out, s) } None => zig(&mut out, ring) }
    out.extend_from_slice(&ck[at..]);
    relen(&mut out);
    out
}

/// Refused at once, saying `says`, on the peer path and the local one.
fn refused_bytes(b: &[u8], says: &str) {
    for (path, f) in [("peer", checkpoint::try_import as fn(&[u8]) -> Result<Sim, String>), ("local", checkpoint::try_import_local)] {
        let t = std::time::Instant::now();
        let why = match catch_unwind(AssertUnwindSafe(|| f(b))) { Err(p) => panic!("{path}: import panicked: {}", message(&*p)), Ok(Ok(_)) => panic!("{path}: read (wanted: {says})"), Ok(Err(e)) => e };
        assert!(why.contains(says), "{path}: {why} (wanted {says})");
        assert!(t.elapsed() < std::time::Duration::from_secs(2), "{path}: {:?}", t.elapsed());
    }
}

fn levels_of(sim: &Sim) -> Vec<LB> {
    let lv = sim.levels.as_ref().unwrap();
    lv.slots.keys.iter().enumerate().map(|(s, k)| LB { k: *k, flags: lv.is_coarse[s] as u64, t: 288_150 }).collect()
}

fn input(name: &str) -> Vec<u8> { std::fs::read(format!("{}/tests/review-inputs/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap() }

/// Finding 1: a refined level brick that isn't resident (one byte, `01` →
/// `00`, panicked a step later): refused, in a generated world and in a
/// sparse pool that isn't.
#[test]
fn review4_a_refined_level_brick_that_isnt_resident_is_refused() {
    let g = generated();
    let ck = checkpoint::export(&g);
    let mut bricks = levels_of(&g);
    assert!(checkpoint::try_import(&rebuild(&ck, None, None, &bricks, None)).is_ok(), "rebuilt as it was");
    bricks[0].flags = 0;
    refused_bytes(&rebuild(&ck, None, None, &bricks, None), "isn't resident");
    let q = sparse_plain();
    let ck = checkpoint::export(&q);
    let lvl = rfind(&ck, b"LVL1").unwrap() + 4;
    let n = q.world.bx * q.world.by * q.world.bz;
    let mut flipped = 0;
    for b in 0..n {
        let at = lvl + 112 + 8 * b;
        if ck[at] != 1 || q.world.index.slot(q.levels.as_ref().unwrap().slots.keys[b]).is_some() { continue }
        let mut c = ck.clone();
        c[at] = 0;
        refused_bytes(&c, "isn't resident");
        flipped += 1;
    }
    assert!(flipped > 0, "a coarse brick not resident to flip");
}

/// Findings 2 and 3: a generated world's ring or buffer past what the
/// generated scenes use (ring 12 asked for 2.1 GB at the first regrid), or
/// fixed levels (a regrid adds bricks they don't cover: a panic at step
/// 7), refused. The review's file.
#[test]
fn review4_a_generated_worlds_wide_ring_or_fixed_levels_are_refused() {
    let r = refined();
    let ck = checkpoint::export(&r);
    assert!(checkpoint::try_import(&with_ring(&ck, 2)).is_ok(), "ring 2, as gen_world.rs's");
    for ring in [4, 12, 99] { refused_bytes(&with_ring(&ck, ring), "a generated world's ring") }
    let lvl = rfind(&ck, b"LVL1").unwrap() + 4;
    let mut b = ck.clone();
    assert_eq!(i64::from_le_bytes(b[lvl + 24..lvl + 32].try_into().unwrap()), 1, "the buffer");
    b[lvl + 24..lvl + 32].copy_from_slice(&99i64.to_le_bytes());
    refused_bytes(&b, "buffer of 99");
    refused_bytes(&input("gen_fixed.fvs9"), "fixed levels in a generated world");
    let g = generated();
    let bricks = levels_of(&g);
    let mut f = vec![false; bricks.len()];
    f[0] = true;
    refused_bytes(&rebuild(&checkpoint::export(&g), None, None, &bricks, Some(f)), "fixed levels in a generated world");
}

/// Finding 4: generator parameters whose river reaches past the raw blocks
/// kept (93 s for this 4 kB file): refused. Finding 5: lake tiles thrashed
/// across level bricks round-robin over five tiles (53 s): a peer's
/// refused at once by its footprint; and, below, an import walks each tile
/// once however its level bricks are ordered.
#[test]
fn review4_slow_rivers_and_lake_thrash_are_refused_or_cheap() {
    refused_bytes(&input("slow_river.fvs9"), "more than the generator keeps");
    let t = std::time::Instant::now();
    let why = checkpoint::try_import(&input("lake_thrash.fvs9")).err().expect("a peer's refused");
    assert!(why.contains("lake samples"), "{why}");
    assert!(t.elapsed() < std::time::Duration::from_secs(2));
    // Level bricks round-robin over six of this world's small lake tiles
    // (1 024 cells), row after row: each tile filled once (the import's
    // own check refuses one that filled more than its box's tiles).
    let g = generated();
    let ck = checkpoint::export(&g);
    let bz = g.world.bz as u64;
    // (A tile is 128 bricks across.)
    let xs: Vec<i32> = (0..6).map(|k| k * 128 + 1).collect();
    let mut bricks = Vec::new();
    for y in 0..6 { for &x in &xs { bricks.push(LB { k: [x, y, 0], flags: 1, t: 288_150 }) } }
    let b = rebuild(&ck, Some([8_192, 64, bz * 8]), None, &bricks, None);
    for (path, r) in [("peer", checkpoint::try_import(&b)), ("local", checkpoint::try_import_local(&b))] {
        let mut s = r.unwrap_or_else(|e| panic!("{path}: {e}"));
        catch_unwind(AssertUnwindSafe(|| for _ in 0..3 { s.step() })).unwrap_or_else(|p| panic!("{path}: {}", message(&*p)));
    }
}

/// Finding 6: more level bricks than a generated world holds (some 6 400
/// at most in the page's widest valley; 300 000 peaked at 3.2 GB): refused
/// before any is made.
#[test]
fn review4_more_level_bricks_than_a_generated_world_holds_are_refused() {
    let g = generated();
    let ck = checkpoint::export(&g);
    let bz = g.world.bz as u64;
    let n = fv_core::levels::MAX_GEN_LEVEL_BRICKS as i32 + 1;
    let side = 1_024;
    let bricks: Vec<LB> = (0..n).map(|i| LB { k: [i % side, i / side, 0], flags: 1, t: 0 }).collect();
    refused_bytes(&rebuild(&ck, Some([side as u64 * 8, 1_024 * 8, bz * 8]), None, &bricks, None), "more than a generated world may hold");
}

/// The coarse level's parts (its wind's key, leaves, noted ground and
/// background flow) are written only just before the level itself: any of
/// them with no level after it is no save this game makes, refused saying
/// why, from a peer and from a player's own file alike.
#[test]
fn parts_of_the_coarse_level_without_the_level_are_refused() {
    let ck = checkpoint::export(&small_box());
    assert!(checkpoint::try_import(&ck).is_ok());
    for tag in [b"CFK1", b"CLF1", b"CNB1", b"CBF1"] {
        let mut b = ck.clone();
        b.extend_from_slice(tag);
        b.extend_from_slice(&0u64.to_le_bytes());
        relen(&mut b);
        let name = std::str::from_utf8(tag).unwrap();
        for (path, r) in [("peer", checkpoint::try_import(&b)), ("local", checkpoint::try_import_local(&b))] {
            let why = r.err().unwrap_or_else(|| panic!("{name} with no level read ({path})"));
            assert!(why.contains("no coarse level after them"), "{name} ({path}): {why}");
        }
    }
}

/// The coarse flow's key (CFK1) names a brick covered since the coarse step's
/// start (`levels::NEW_SINCE_KEY`, bug 96) only within a coarse step: there it
/// reads, at a step's boundary it is refused, as is any other openness but 0
/// or 1, saying why.
#[test]
fn a_coarse_flow_key_names_bricks_covered_since_only_within_a_step() {
    let mark = |sim: &Sim, v: u8| {
        let mut b = checkpoint::export(sim);
        let at = rfind(&b[..rfind(&b, b"LVL1").unwrap()], b"CFK1").unwrap() + 4;
        assert!(u64::from_le_bytes(b[at..at + 8].try_into().unwrap()) > 0, "a key to mark");
        b[at + 8] = v;
        b
    };
    let mut sim = refined();
    assert_ne!(sim.levels.as_ref().unwrap().sub, 0);
    for v in [0, 1, fv_core::levels::NEW_SINCE_KEY] { assert!(checkpoint::try_import(&mark(&sim, v)).is_ok(), "openness {v} within a step") }
    let why = checkpoint::try_import(&mark(&sim, 3)).err().expect("openness 3 refused");
    assert!(why.contains("openness 3"), "{why}");
    while sim.levels.as_ref().unwrap().sub != 0 { sim.step() }
    let why = checkpoint::try_import(&mark(&sim, fv_core::levels::NEW_SINCE_KEY)).err().expect("a brick covered since the key refused at a step's boundary");
    assert!(why.contains("boundary"), "{why}");
}

/// Bug 98: the bricks waiting to be refined at the coarse step's end
/// (`CRS1`) read back exactly (the same hash, the same checkpoint again, and
/// the same ticks on, through the step's end that refines them); a save
/// from before (no `CRS1`) reads with none; and a section naming bricks
/// out of order, twice, outside the box, that aren't level bricks, or more
/// than there are is refused, saying why.
#[test]
fn bricks_waiting_to_be_refined_read_back_exactly() {
    let mut sim = waiting();
    let bytes = checkpoint::export(&sim);
    let (at, n) = section(&bytes, b"CRS1", fv_core::levels::WAITING_BYTES).expect("bricks waiting");
    assert_eq!(n, 2, "each brick once");
    let mut back = checkpoint::try_import(&bytes).unwrap_or_else(|e| panic!("refused: {e}"));
    assert_eq!(back.hash(), sim.hash(), "the same world");
    assert_eq!(checkpoint::export(&back), bytes, "the same checkpoint again");
    for t in 0..8 { sim.step(); back.step(); assert_eq!(back.hash(), sim.hash(), "{} ticks on", t + 1) }
    assert!(sim.levels.as_ref().unwrap().refine_soon.is_empty(), "refined at the step's end");
    // From before: no section, none waiting.
    let mut old = bytes[..at].to_vec();
    old.extend_from_slice(&bytes[at + 12 + 2 * fv_core::levels::WAITING_BYTES..]);
    relen(&mut old);
    let o = checkpoint::try_import(&old).unwrap_or_else(|e| panic!("a save from before refused: {e}"));
    assert!(o.levels.as_ref().unwrap().refine_soon.is_empty(), "none waiting");
    // Refused, saying why.
    let key = |b: &[u8], i: usize| -> [i32; 3] { core::array::from_fn(|a| i32::from_le_bytes(b[at + 12 + i * 12 + a * 4..at + 16 + i * 12 + a * 4].try_into().unwrap())) };
    let with = |keys: &[[i32; 3]], count: Option<u64>| {
        let mut b = bytes[..at + 4].to_vec();
        b.extend_from_slice(&count.unwrap_or(keys.len() as u64).to_le_bytes());
        for k in keys.iter().flatten() { b.extend_from_slice(&k.to_le_bytes()) }
        b.extend_from_slice(&bytes[at + 12 + 2 * fv_core::levels::WAITING_BYTES..]);
        relen(&mut b);
        checkpoint::try_import(&b).err().unwrap_or_else(|| panic!("{keys:?} read"))
    };
    let (k0, k1) = (key(&bytes, 0), key(&bytes, 1));
    let lv = sim.levels.as_ref().unwrap();
    let nb = lv.nb.map(|v| v as i32);
    let not_level = (0..nb[2]).flat_map(|z| (0..nb[1]).flat_map(move |y| (0..nb[0]).map(move |x| [x, y, z]))).find(|&k| lv.slot_of(k).is_none());
    for (keys, count, why) in [
        (vec![k1, k0], None, "out of order"),
        (vec![k0, k0], None, "twice"),
        (vec![[nb[0], 0, 0]], None, "outside the box"),
        (vec![[-1, 0, 0]], None, "outside the box"),
        (vec![k0], Some(u64::MAX), "bricks waiting to be refined: 18446744073709551615 can't fit"),
        (vec![k0], Some(2), ""),
    ] { let e = with(&keys, count); assert!(e.contains(why), "{keys:?}: {e}") }
    if let Some(k) = not_level { let e = with(&[k], None); assert!(e.contains("isn't a level brick"), "{e}") }
}

/// Bug 101: a damaged save's cell holding water near the most a cell may
/// read (`world::MAX_CELL_WATER`) overflowed its surface layer's heat
/// capacity while the importer checked it. Under the bound, a cell of
/// iron, of grass and of open water reads and steps 100 ticks (run with
/// overflow checks on: `ci/overflow.mjs`); past it, it is refused.
#[test]
fn a_cell_with_water_at_the_bound_reads_and_steps() {
    for sub in [IRON, GRASS, NONE] {
        let mut sim = small_box();
        let subs = sim.world.subs.clone();
        let mut c = if sub == NONE { Cell::puddle(60, celsius(15), &subs) } else { Cell::solid_of(sub, 1000, 0, celsius(15), &subs) };
        c.water = fv_core::units::Mass(fv_core::world::MAX_CELL_WATER - 1);
        c.set_temperature(celsius(15), &subs);
        sim.world.set(1, 1, 2, c);
        let mut back = checkpoint::try_import(&checkpoint::export(&sim)).unwrap_or_else(|e| panic!("{sub}: refused: {e}"));
        for _ in 0..100 { back.step() }
        c.water = fv_core::units::Mass(fv_core::world::MAX_CELL_WATER + 1);
        sim.world.set(1, 1, 2, c);
        let why = checkpoint::try_import(&checkpoint::export(&sim)).err().unwrap_or_else(|| panic!("{sub}: past the bound, read"));
        assert!(why.contains("mass out of bounds"), "{sub}: {why}");
    }
}

/// A world from before 27 December 2026 (`gen::FVGR`, its grass and leaves
/// the rows of then): [`refined`]'s fire, on that ground, a tick in.
fn refined_before_27_dec() -> Sim {
    let mut sim = valley_of(gen().with_tag(fv_core::gen::FVGR), 2, 4, true, Params::default());
    sim.step();
    sim
}

/// Its checkpoint, the generator tag written FVG2, as that build wrote it
/// (without its ground's hash, which came after).
fn as_fvg2(sim: &Sim) -> Vec<u8> {
    let b = checkpoint::export(sim);
    let at = find(&b, b"FVGR", 0).expect("its save's tag");
    let mut b = without_ground_hash(&b, at);
    b[at..at + 4].copy_from_slice(b"FVG2");
    b
}

/// Checkpoint `b` as a build from before a save held its ground's hash
/// wrote it: its save (its generator's tag at `at`) without its last
/// twelve bytes (`FVGH` and the hash), and the save's and the
/// checkpoint's lengths so much less.
fn without_ground_hash(b: &[u8], at: usize) -> Vec<u8> {
    const HEAD_BYTES: usize = 12;
    let n = u64::from_le_bytes(b[at - 8..at].try_into().unwrap()) as usize;
    let end = at + n;
    assert_eq!(&b[end - 12..end - 8], b"FVGH", "the save ends with its ground's hash");
    let mut old = [&b[..end - 12], &b[end..]].concat();
    old[at - 8..at].copy_from_slice(&((n - 12) as u64).to_le_bytes());
    let len = old.len() as u64;
    old[4..HEAD_BYTES].copy_from_slice(&len.to_le_bytes());
    old
}

/// The generator tag of 27 Dec's worlds (CLAUDE.md: a changed save section,
/// its checked reader, round trip and fuzz case): an FVGR world comes back
/// through its checkpoint with its rows, tag and hash; written FVG2, as the
/// build of then wrote it, it is the same world read as from before then
/// (`Limits::before_27_dec`), and a peer's is read as today's FVG2; cut or
/// flipped, either is refused or steps, never panics.
#[test]
fn a_world_from_before_27_dec_reads_back_and_never_panics_the_importer() {
    let sim = refined_before_27_dec();
    assert_eq!(sim.world.subs[GRASS as usize].porosity, table_before_27_dec()[GRASS as usize].porosity, "run with the rows of then");
    let back = checkpoint::try_import(&checkpoint::export(&sim)).unwrap();
    assert_eq!((back.hash(), back.world.gen.as_ref().unwrap().gen.tag().tag, back.world.subs.len()), (sim.hash(), *b"FVGR", sim.world.subs.len()));
    assert_eq!(back.world.subs[LEAVES as usize].surface_per_volume, 6_000);
    assert_eq!(checkpoint::export(&back), checkpoint::export(&sim), "saved again, the same bytes");
    let old = as_fvg2(&sim);
    let limits = checkpoint::Limits { before_27_dec: true, ..checkpoint::Limits::OWN };
    let read = checkpoint::try_import_limited(&old, &[], limits).unwrap();
    assert_eq!((read.hash(), read.world.gen.as_ref().unwrap().gen.tag().tag), (sim.hash(), *b"FVGR"), "an FVG2 of then, told so");
    let today = checkpoint::try_import(&old).unwrap();
    assert_eq!(today.world.gen.as_ref().unwrap().gen.tag().tag, *b"FVG2", "not told: today's FVG2 (it can't say)");
    assert_eq!(today.world.subs[GRASS as usize].porosity, table()[GRASS as usize].porosity);
    std::panic::set_hook(Box::new(|_| {}));
    let n = old.len();
    fuzz("a generated world from before 27 Dec, refined", &sim, false, Some(spread(n, 200)), Some((0..400).chain(spread(n, 400)).collect()), 60);
    // Written FVG2, read as of then and as today's: refused or read, never a panic.
    let at: Vec<usize> = (0..400).chain(spread(n, 400)).collect();
    let (panics, firsts) = sweep(&at, |_, i| {
        for m in [0x01u8, 0x80, 0xFF] {
            let mut b = old.clone();
            b[i] ^= m;
            for before in [false, true] {
                let limits = checkpoint::Limits { before_27_dec: before, ..checkpoint::Limits::OWN };
                if let Err(p) = catch_unwind(AssertUnwindSafe(|| checkpoint::try_import_limited(&b, &[], limits).map(|mut s| s.step()))) { return Some(format!("^{m:#04x} at {i} ({}): {}", if before { "as of then" } else { "as today's" }, message(&*p))) }
            }
        }
        None
    });
    let _ = std::panic::take_hook();
    assert_eq!(panics, 0, "{panics} flipped positions of an FVG2 of then panicked; the first: {firsts:#?}");
}

/// A generated world's checkpoint carries its ground's hash (`FVGH`, its
/// save's last twelve bytes: `Generator::ground_hash` over its edited and
/// resident bricks): it reads back the same world, and its checkpoint is
/// the same bytes again. Relabelled as an older generator's (FVG2: even
/// soil), it opens as the FVG3 whose ground has the hash, the same world:
/// a save's tag can't steer it onto other ground. Any byte of the hash
/// changed, no generator's ground has it: refused, saying so, never
/// opened on the wrong ground; its tag changed, the save's bytes don't
/// end where they should: refused. Without the hash (a checkpoint from
/// before) it reads as it always did.
#[test]
fn a_checkpoint_carries_its_grounds_hash() {
    // (A checkpoint's magic and length.)
    const HEAD_BYTES: usize = 12;
    let sim = refined();
    assert!(sim.world.index.len() > 0, "resident bricks");
    let b = checkpoint::export(&sim);
    let at = find(&b, b"FVGH", 0).expect("its ground's hash");
    assert_eq!(find(&b, b"FVGH", at + 1), None, "once");
    let back = checkpoint::try_import(&b).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back.hash(), sim.hash());
    assert_eq!(checkpoint::export(&back), b);
    // The save: its length (8 bytes) before its tag; it ends with the hash.
    let p = find(&b, b"FVG3", HEAD_BYTES).expect("the generator's tag");
    let n = u64::from_le_bytes(b[p - 8..p].try_into().unwrap()) as usize;
    assert_eq!(p + n, at + 12, "the save ends with its ground's hash");
    // Relabelled.
    let mut c = b.clone();
    c[p..p + 4].copy_from_slice(b"FVG2");
    let back = checkpoint::try_import(&c).unwrap_or_else(|e| panic!("relabelled: {e}"));
    assert_eq!((back.world.gen.as_ref().unwrap().gen.tag().tag, back.hash()), (*b"FVG3", sim.hash()));
    // Damaged.
    for i in at..at + 12 {
        for m in [0x01u8, 0x80] {
            let mut c = b.clone();
            c[i] ^= m;
            let why = checkpoint::try_import(&c).err().unwrap_or_else(|| panic!("byte {} of the hash ^{m:#x}: read", i - at));
            if i >= at + 4 { assert!(why.contains("made by a different version of the game"), "{why}") } else { assert!(why.contains("trailing bytes in a save"), "{why}") }
        }
    }
    // From before: no hash.
    let old = without_ground_hash(&b, p);
    assert_eq!(old.len(), b.len() - 12);
    let back = checkpoint::try_import(&old).unwrap_or_else(|e| panic!("from before: {e}"));
    assert_eq!(back.hash(), sim.hash(), "from before: the same world");
    assert_eq!(checkpoint::export(&back), b, "saved again, with its hash");
    // And cut and flipped anywhere in the hash: an error or a world that
    // steps, never a panic.
    std::panic::set_hook(Box::new(|_| {}));
    fuzz("a ground's hash", &sim, false, Some((at - 4..at + 16).collect()), Some((at - 4..at + 12).collect()), 4);
    let _ = std::panic::take_hook();
}

/// Checkpoint `b` with its generated world's save (its generator's tag at
/// `p`) replaced by `save`, the save's and the checkpoint's lengths with it.
fn with_save(b: &[u8], p: usize, save: &[u8]) -> Vec<u8> {
    const HEAD_BYTES: usize = 12;
    let n = u64::from_le_bytes(b[p - 8..p].try_into().unwrap()) as usize;
    let mut out = [&b[..p - 8], &(save.len() as u64).to_le_bytes()[..], save, &b[p + n..]].concat();
    let len = out.len() as u64;
    out[4..HEAD_BYTES].copy_from_slice(&len.to_le_bytes());
    out
}

/// The corner and size (bricks) of generated world `sim`'s box.
fn box_of(sim: &Sim) -> ([i32; 3], [u64; 3]) {
    let w = &sim.world;
    (w.gen.as_ref().unwrap().corner, [w.bx, w.by, w.bz].map(|v| v as u64))
}

/// A valley nobody has edited (nothing edited, nothing resident) still has
/// its land's shape in its ground's hash: the ground at eight columns
/// spread over its box. Its generator made to shape the land otherwise
/// under the same tag (the same seed, the hills' detail changed: the
/// materials' cells the same, so they alone can't tell), its checkpoint,
/// its hash the one written for the land it had, is refused: from a peer
/// saying its ground was made by another version, naming the tag; from the
/// player's own file the same, and that the file is unharmed
/// (`gen::ground_refused` finds the tag in either, for the page to offer
/// to open it anyway). With the hash of the land it has, it isn't refused
/// for its ground.
#[test]
fn an_unedited_valleys_ground_hash_holds_the_lands_shape() {
    use fv_core::gen::{ground_refused, Save, GROUND_REFUSED};
    let sim = generated();
    let g = sim.world.gen.as_ref().unwrap();
    assert!(sim.world.index.keys.is_empty() && g.edits.is_empty(), "nothing resident, nothing edited");
    let over = Some(box_of(&sim));
    let b = checkpoint::export(&sim);
    let p = find(&b, b"FVG3", 12).expect("its save");
    let n = u64::from_le_bytes(b[p - 8..p].try_into().unwrap()) as usize;
    let save = &b[p..p + n];
    assert_eq!(save[n - 8..], g.gen.ground_hash(&[], over).to_le_bytes(), "the materials and the box's columns");
    let sv = Save::try_import(&save[..n - 12]).unwrap();
    let mut shaped = *sv.gen.params();
    shaped.octaves[2].1 += 3;
    let other = Generator::new(sv.gen.seed(), shaped);
    assert_eq!(other.ground_hash(&[], None), sv.gen.ground_hash(&[], None), "the materials alone can't tell the land's shape");
    assert_ne!(other.ground_hash(&[], over), sv.gen.ground_hash(&[], over), "the columns can");
    // Its hash the one of the land it had.
    let mut forged = Save::export_parts_with(&other, &sv.edits, &sv.coarse, &[], over);
    let m = forged.len();
    forged[m - 8..].copy_from_slice(&save[n - 8..]);
    let c = with_save(&b, p, &forged);
    let peer = checkpoint::try_import(&c).err().expect("a peer's refused");
    assert!(peer.starts_with(GROUND_REFUSED) && !peer.contains("unharmed"), "{peer}");
    assert_eq!(ground_refused(&peer), Some("FVG3"), "{peer}");
    let own = checkpoint::try_import_local(&c).err().expect("the player's own refused");
    assert!(own.starts_with(GROUND_REFUSED) && own.ends_with("; your file is unharmed"), "{own}");
    assert_eq!(ground_refused(&own), Some("FVG3"), "{own}");
    assert_eq!(ground_refused("a checkpoint cut short"), None);
    // Its own land's hash: not refused for its ground.
    let honest = with_save(&b, p, &Save::export_parts_with(&other, &sv.edits, &sv.coarse, &[], over));
    if let Err(e) = checkpoint::try_import(&honest) { assert!(!e.contains(GROUND_REFUSED), "{e}") }
}

/// The ground hash's trailer (`FVGH`) on bad input, from a peer and from
/// the player's own file: cut short, refused saying so; a wrong value,
/// refused; given twice, refused (the save's bytes don't end where they
/// should); on an older generator's save (FVGR, and an FVGR written FVG2)
/// it reads back on the ground it was saved on, the same world.
#[test]
fn a_ground_hash_trailer_cut_short_wrong_twice_or_on_an_old_tag() {
    use fv_core::gen::GROUND_REFUSED;
    let sim = refined();
    let b = checkpoint::export(&sim);
    let p = find(&b, b"FVG3", 12).expect("its save");
    let n = u64::from_le_bytes(b[p - 8..p].try_into().unwrap()) as usize;
    let save = b[p..p + n].to_vec();
    let paths = |c: &[u8]| [checkpoint::try_import(c), checkpoint::try_import_local(c)];
    for (what, s, says) in [
        ("cut short", save[..n - 5].to_vec(), "ground hash (FVGH) cut short"),
        ("its tag alone", save[..n - 8].to_vec(), "ground hash (FVGH) cut short"),
        ("a wrong value", { let mut s = save.clone(); s[n - 8] ^= 0x10; s }, GROUND_REFUSED),
        ("given twice", [&save[..], &save[n - 12..]].concat(), "trailing bytes in a save"),
    ] {
        for r in paths(&with_save(&b, p, &s)) {
            let why = r.err().unwrap_or_else(|| panic!("{what}: read"));
            assert!(why.contains(says), "{what}: {why}");
        }
    }
    // On the tags of before.
    let old = refined_before_27_dec();
    let b = checkpoint::export(&old);
    let at = find(&b, b"FVGR", 12).expect("its save");
    let n = u64::from_le_bytes(b[at - 8..at].try_into().unwrap()) as usize;
    assert_eq!(&b[at + n - 12..at + n - 8], b"FVGH", "an FVGR save carries its ground's hash");
    let mut as_fvg2 = b.clone();
    as_fvg2[at..at + 4].copy_from_slice(b"FVG2");
    for (what, c) in [("FVGR", &b), ("FVGR written FVG2", &as_fvg2)] {
        for r in paths(c) {
            let s = r.unwrap_or_else(|e| panic!("{what}: {e}"));
            assert_eq!((s.hash(), s.world.gen.as_ref().unwrap().gen.tag().tag), (old.hash(), *b"FVGR"), "{what}");
        }
    }
}

/// A peer's save may hold any hash and any list of bricks: the ground's
/// hash is taken over at most 64 of them and 8 columns, sampled before any
/// is made, once a tag a peer may send. A generated world's checkpoint
/// naming 16 384 resident bricks (the most a checkpoint may hold) in a box
/// a thousand bricks tall, its hash wrong, is refused for its ground in
/// well under two seconds, none of its bricks made but the sample.
#[test]
fn a_peers_save_with_a_huge_brick_list_and_a_wrong_hash_is_refused_quickly() {
    use fv_core::gen::GROUND_REFUSED;
    let g = generated();
    let (corner, nb) = box_of(&g);
    let ck = checkpoint::export(&g);
    let bz = 1_024u64;
    let big = rebuild(&ck, Some([nb[0] * 8, nb[1] * 8, bz * 8]), None, &[], None);
    let p = find(&big, b"FVG3", 12).expect("its save");
    // The resident keys' count, before the generated-world flag (1) and
    // its corner.
    let at = p - 8 - 24 - 1 - 8;
    assert_eq!(big[at + 8], 1, "a generated world");
    assert_eq!(u64::from_le_bytes(big[at..at + 8].try_into().unwrap()), 0, "nothing resident");
    let mut keys = Vec::new();
    for z in 0..bz as i64 { for y in 0..nb[1] as i64 { for x in 0..nb[0] as i64 { keys.push([x, y, z]) } } }
    keys.truncate(1 << 14);
    let mut c = big[..at].to_vec();
    c.extend_from_slice(&(keys.len() as u64).to_le_bytes());
    for k in &keys { for v in k { c.extend_from_slice(&v.to_le_bytes()) } }
    c.extend_from_slice(&big[at + 8..]);
    let p = p + keys.len() * 24;
    // Its hash wrong.
    let n = u64::from_le_bytes(c[p - 8..p].try_into().unwrap()) as usize;
    c[p + n - 1] ^= 0x55;
    let len = c.len() as u64;
    c[4..12].copy_from_slice(&len.to_le_bytes());
    let _ = corner;
    let t = std::time::Instant::now();
    let why = checkpoint::try_import(&c).err().expect("refused");
    let took = t.elapsed();
    eprintln!("{} resident bricks, a wrong hash: refused in {took:?}: {why}", keys.len());
    assert!(why.starts_with(GROUND_REFUSED), "{why}");
    assert!(took < std::time::Duration::from_secs(2), "{took:?}");
}

/// A save with a sleeping piece buried in real ground is refused, and says
/// why (bug 145): a cell the plank lies in turned to stone that isn't new
/// matter (as a damaged or made-up save could hold). The same stone kept as
/// new matter, as the engine keeps it, reads (what the piece rests on is
/// 0.2 mm off, not 85).
#[test]
fn a_sleeping_piece_buried_in_the_ground_is_refused() {
    let mut sim = sleeping_piece();
    let i = sim.bodies.pieces.iter().position(|p| p.asleep.is_some()).unwrap();
    let q = *sim.bodies.occupied(&sim.world).iter().find(|q| { let c = sim.world.get(q[0], q[1], q[2]); c.substance == NONE || !c.opaque(&sim.world.subs) }).expect("an open cell the plank lies in");
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &sim.world.subs);
    sim.world.set(q[0], q[1], q[2], stone);
    sim.bodies.dirty = true;
    // As new matter: read, and the plank lies on what it rests on.
    let kept = checkpoint::export(&sim);
    let read = checkpoint::try_import(&kept).expect("stone new in the plank's cells reads");
    assert!(read.bodies.depth_in_solid_mm(&read.world, i, false) < 1.0, "lying on what it rests on: {:.1} mm", read.bodies.depth_in_solid_mm(&read.world, i, false));
    // As ground: refused, with the reason.
    sim.bodies.restore_new_matter(&sim.world, &[]);
    assert!(sim.bodies.new_matter(&sim.world).is_empty());
    let buried = checkpoint::export(&sim);
    let why = checkpoint::try_import(&buried).err().expect("a sleeping piece in the ground is refused");
    assert!(why.contains("sleeping piece") && why.contains("into the ground"), "{why}");
    eprintln!("refused: {why}");
}
