//! The generated valley's fine phases on the GPU (`GpuLevels` in
//! `Sim::level_hook`): a sparse world, holding only the bricks near something
//! interesting, gives the same sim hash as the CPU every tick — the world's
//! cells, the flow, the coarse level's cells and registers are all in it.
//!
//! `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo test --release -p fv-gpu --test valley`

#[path = "../../../../ci/gpu/need.rs"] mod need_gpu;
use fv_core::gen::{Edits, Generator, Params as GenParams};
use fv_core::levels::{Levels, Params};
use fv_core::rad::Sky;
use fv_core::sim::{Command, Fill, LevelPhases, Scheduled, Sim};
use fv_core::substance::GRASS;
use fv_core::transport::FaceVelocity;
use fv_core::units::*;
use fv_core::world::World;
use fv_gpu::levels::GpuLevels;
use fv_gpu::pool::PoolDiffusion;
use std::sync::{Arc, Mutex};

/// What the GPU's side did, as the tests want to see it.
#[derive(Default, Debug)]
struct Did { phases: u64, too_many: u64, sets: u64, most: usize, out_of_order: bool, steps: i64, traffic: [u64; 2], keys: Vec<[i32; 3]> }

/// [`GpuLevels`], noting what it was asked.
struct Watched(GpuLevels, Arc<Mutex<Did>>);

impl LevelPhases for Watched {
    fn diffuse(&mut self, lv: &mut Levels, w: &mut World, vel: &dyn FaceVelocity) {
        self.0.diffuse(lv, w, vel);
        let mut d = self.1.lock().unwrap();
        if self.0.here(w) { d.phases += 1 } else if w.bricks() > 0 { d.too_many += 1 }
        if d.keys != w.index.keys { d.sets += 1; d.keys = w.index.keys.clone() }
        d.most = d.most.max(w.bricks());
        d.out_of_order |= self.0.pool.slot_of.windows(2).any(|s| s[0] > s[1]);
    }
    fn advect(&mut self, lv: &mut Levels, w: &mut World, vel: &dyn FaceVelocity, steps: i64) {
        self.0.advect(lv, w, vel, steps);
        let mut d = self.1.lock().unwrap();
        if self.0.here(w) { d.phases += 1; d.steps = d.steps.max(steps) }
        d.traffic = [self.0.pool.traffic.up, self.0.pool.traffic.back];
    }
}

impl Did {
    /// Says how much crossed between the CPU and the GPU a tick.
    fn say(&self, scene: &str, ticks: u64) { eprintln!("{scene}: at most {} bricks, {} carrying sub-steps; KB a tick up {}, back {}", self.most, self.steps, self.traffic[0] / ticks / 1_000, self.traffic[1] / ticks / 1_000) }
}

/// A box of the generated valley `n` × `n` bricks round grass beside the
/// river, its full height, and that grass's place in it.
fn valley(seed: u64, n: i32) -> (Sim, [usize; 3]) {
    let g = Generator::new(seed, GenParams { lake_tile: 1_024, tile_margin: 256, ..GenParams::default() });
    let f = (0..400i64).map(|d| { let (x, y) = (g.params().valley_x + 30 + d, 160); [x, y, g.height(x, y) + 1] }).find(|&[x, y, z]| {
        let k = [x.div_euclid(8) as i32, y.div_euclid(8) as i32, z.div_euclid(8) as i32];
        g.brick(k).cell(((z.rem_euclid(8) * 8 + y.rem_euclid(8)) * 8 + x.rem_euclid(8)) as usize).substance == GRASS
    }).expect("grass beside the river");
    let (x0, y0) = ((f[0] / 8) as i32 - n / 2, (f[1] / 8) as i32 - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    let w = g.pool(Edits::new(), [x0, y0, lo], [n as usize, n as usize, (hi - lo + 3) as usize], (g.params().floor_z / 8) as i32);
    let p = [f[0] - x0 as i64 * 8, f[1] - y0 as i64 * 8, f[2] - lo as i64 * 8].map(|v| v as usize);
    (Sim::new(w, Sky::afternoon()), p)
}

/// Whether two of the detailed windows touch: within two bricks of each other.
fn touching(s: &Sim) -> bool {
    let w = &s.levels.as_ref().unwrap().windows;
    (0..w.len()).any(|i| w[i + 1..].iter().any(|b| (0..3).all(|k| w[i][0][k] - 1 <= b[1][k] + 1 && b[0][k] - 1 <= w[i][1][k] + 1)))
}

fn brick_of(p: [usize; 3]) -> [i32; 3] { p.map(|v| (v / 8) as i32) }

/// Puts the levels' fine phases on the GPU.
fn install(sim: &mut Sim) -> Option<Arc<Mutex<Did>>> {
    let pool = need_gpu::need(PoolDiffusion::sparse(&sim.world))?;
    let did = Arc::new(Mutex::new(Did::default()));
    sim.level_hook = Some(Box::new(Watched(GpuLevels::new(pool), did.clone())));
    Some(did)
}

/// Steps a CPU sim and one with its fine phases on the GPU side by side,
/// `drive` acting on both before each tick; everything equal every tick, and
/// the books exact.
fn step_same(a: &mut Sim, b: &mut Sim, from: u64, ticks: u64, mut drive: impl FnMut(&mut Sim, u64)) {
    for t in from + 1..=from + ticks {
        drive(a, t);
        drive(b, t);
        a.step();
        b.step();
        assert_eq!(a.world.index.keys, b.world.index.keys, "tick {t}: other bricks held");
        if let Some(i) = (0..a.world.cells.len()).find(|&i| a.world.cells[i] != b.world.cells[i]) {
            let coarse = b.levels.as_ref().unwrap().coarse_slots(&b.world)[i / 512];
            panic!("tick {t}: cell {} of brick {:?} (coarse: {coarse}) differs\n cpu {:?}\n gpu {:?}", i % 512, a.world.index.keys[i / 512], a.world.cells[i], b.world.cells[i]);
        }
        assert!(a.flow == b.flow, "tick {t}: flow differs");
        assert_eq!(a.world.tallies, b.world.tallies, "tick {t}: tallies differ");
        assert_eq!(a.books, b.books, "tick {t}: books differ");
        assert_eq!(a.hash(), b.hash(), "tick {t}: sim hash differs");
        assert_eq!((b.energy_gap(), b.mass_gap()), (0, 0), "tick {t}: books not exact");
        assert_eq!(b.first_impossible(), None, "tick {t}: a store went negative");
    }
}

/// A still valley, 16 m across: a patch of 27 bricks held at 10 cm (grass,
/// soil, air) with its ring of ghosts, for 200 ticks.
#[test]
fn a_still_valley_matches_the_cpu_every_tick() {
    let make = || {
        let (mut s, p) = valley(7, 20);
        s.flow.wind_mean = [0, 0];
        let k = brick_of(p);
        let fine: Vec<[i32; 3]> = (0..27).map(|j| [k[0] + j % 3 - 1, k[1] + j / 3 % 3 - 1, k[2] + j / 9 - 1]).collect();
        s.enable_levels_gen(Params { regrid_every: 0, ..Params::default() }, &fine);
        s
    };
    let (mut a, mut b) = (make(), make());
    let Some(did) = install(&mut b) else { return };
    assert!(!b.world.index.full, "a sparse world");
    step_same(&mut a, &mut b, 0, 200, |_, _| ());
    let d = did.lock().unwrap();
    d.say("still valley", 200);
    assert_eq!(d.phases, 400, "two phases a tick on the GPU");
    assert!(d.most > 27, "the refined bricks and their ring: {}", d.most);
}

/// A substance added to the world and its generator while they run (as rot's
/// `add_to_world` adds some), then a cell of it put down in ground held finely.
#[test]
fn a_substance_added_later_matches_the_cpu_every_tick() {
    let make = || {
        let (mut s, p) = valley(7, 20);
        s.flow.wind_mean = [0, 0];
        s.enable_levels_gen(Params { regrid_every: 0, ..Params::default() }, &[brick_of(p)]);
        (s, p)
    };
    let ((mut a, p), (mut b, _)) = (make(), make());
    let Some(did) = install(&mut b) else { return };
    let new = a.world.subs.len();
    step_same(&mut a, &mut b, 0, 40, |s, t| {
        if t == 6 { let iron = s.world.subs[fv_core::substance::IRON as usize].clone(); s.world.gen.as_mut().unwrap().gen.subs.push(iron.clone()); s.world.subs.push(iron) }
        if t != 9 { return }
        let tick = s.world.tick;
        s.schedule(Scheduled { tick, peer: 0, seq: 1, command: Command::Put { x: p[0] as u16, y: p[1] as u16, z: p[2] as u16, fill: Fill::Solid { substance: new as u8, moisture: 0, bonds: 0 }, t: celsius(300) } });
    });
    assert!(b.world.cells.iter().any(|c| c.substance as usize == new && c.solid_mass().0 > 0), "a cell of the new substance");
    let d = did.lock().unwrap();
    assert_eq!((d.phases, d.sets), (80, 1), "every phase on the GPU, the held bricks the same throughout");
}

/// A device with room for fewer bricks than the valley comes to hold: the
/// ticks past its room run on the CPU, and it takes up again after them.
#[test]
fn a_valley_past_the_devices_room_matches_the_cpu_every_tick() {
    let make = || {
        let (mut s, p) = valley(7, 20);
        s.flow.wind_mean = [0, 0];
        s.enable_levels_gen(Params::default(), &[brick_of(p)]);
        (s, p)
    };
    let ((mut a, p), (mut b, _)) = (make(), make());
    let Some(mut pool) = need_gpu::need(PoolDiffusion::sparse(&b.world)) else { return };
    pool.max_slots = 30;
    let did = Arc::new(Mutex::new(Did::default()));
    b.level_hook = Some(Box::new(Watched(GpuLevels::new(pool), did.clone())));
    step_same(&mut a, &mut b, 0, 100, |s, t| {
        if t % 40 != 9 { return }
        let k = brick_of(p);
        let Sim { world, books, levels, .. } = s;
        assert!(levels.as_mut().unwrap().refine_at_boundary(world, books, &[[k[0] + 1, k[1], k[2]], [k[0] - 1, k[1], k[2]], [k[0], k[1] + 1, k[2]]]));
    });
    let d = did.lock().unwrap();
    assert!(d.too_many > 0 && d.phases > 0, "ticks on the CPU {}, phases on the GPU {}", d.too_many, d.phases);
}

/// The held bricks change: ground refined here and there in turn, and let go
/// again by the regrids. Bricks keep their places on the GPU while they are
/// held and new ones take what is free, so its order comes apart from the
/// world's.
#[test]
fn bricks_that_come_and_go_match_the_cpu_every_tick() {
    let make = || {
        let (mut s, p) = valley(7, 20);
        s.flow.wind_mean = [0, 0];
        s.enable_levels_gen(Params::default(), &[brick_of(p)]);
        (s, p)
    };
    let ((mut a, p), (mut b, _)) = (make(), make());
    let Some(did) = install(&mut b) else { return };
    step_same(&mut a, &mut b, 0, 200, |s, t| {
        if t % 20 != 1 { return }
        // Every fifth coarse step, ground a few bricks on, back and forth.
        let j = (t / 20) as i32;
        let k = brick_of(p);
        let Sim { world, books, levels, .. } = s;
        assert!(levels.as_mut().unwrap().refine_at_boundary(world, books, &[[k[0] + [2, -4, 5, -2, 0][j as usize % 5], k[1] + j % 4, k[2]]]));
    });
    let d = did.lock().unwrap();
    d.say("bricks coming and going", 200);
    assert!(d.sets >= 5, "the held bricks changed {} times", d.sets);
    assert!(d.out_of_order, "the pool's order stayed the world's");
}

/// The first air above the ground at (x, y).
fn ground_at(s: &Sim, x: usize, y: usize) -> usize {
    (1..s.world.nz).rev().find(|&z| s.world.get(x, y, z - 1).substance != fv_core::substance::NONE).expect("ground")
}

/// A wind across the valley, 7.6 m/s, and ground held finely with the air
/// over it, 4.8 m up (there it takes several carrying sub-steps a tick): the detailed part's edge trades air
/// with the coarse cells beyond, what the background would bring there
/// booked to the climate, and the background's own flow beside it.
#[test]
fn a_valley_in_a_wind_matches_the_cpu_every_tick() {
    let make = || {
        let (mut s, p) = valley(7, 20);
        s.flow.wind_mean = [7_000, -3_000];
        let k = brick_of(p);
        let fine: Vec<[i32; 3]> = (0..24).map(|j| [k[0] + j % 2, k[1] + j / 2 % 2, k[2] + j / 4]).collect();
        s.enable_levels_gen(Params { regrid_every: 0, ..Params::default() }, &fine);
        s
    };
    let (mut a, mut b) = (make(), make());
    let Some(did) = install(&mut b) else { return };
    step_same(&mut a, &mut b, 0, 200, |_, _| ());
    let d = did.lock().unwrap();
    assert_eq!(d.phases, 400, "two phases a tick on the GPU");
    d.say("valley in a wind", 200);
    assert!(d.steps > 1, "carrying took one sub-step throughout");
    let lv = b.levels.as_ref().unwrap();
    assert!(lv.bg_flow.as_ref().is_some_and(|f| f.vel.iter().flatten().any(|&v| v.abs() > 1_000)), "the background's own wind blows");
    assert!(b.books.climate_gas.iter().any(|&g| g != 0), "the background's exchange at the edge went to the climate");
}

/// Someone walks across in the wind, 100 W, the ground round them refined
/// as they come to it and let go behind them, and digs a cell out and puts
/// a stone down on the way.
#[test]
fn a_walker_in_the_wind_matches_the_cpu_every_tick() {
    let make = || {
        let (mut s, p) = valley(11, 20);
        s.flow.wind_mean = [-3_000, 1_500];
        s.enable_levels_gen(Params::default(), &[brick_of(p)]);
        (s, p)
    };
    let ((mut a, p), (mut b, _)) = (make(), make());
    let Some(did) = install(&mut b) else { return };
    step_same(&mut a, &mut b, 0, 240, |s, t| {
        let (x, y) = (p[0], (p[1] + t as usize * 7 / 20).min(s.world.ny - 9));
        let z = ground_at(s, x, y);
        let k = brick_of([x, y, z]);
        if t % 4 == 1 {
            let Sim { world, books, levels, .. } = s;
            let lv = levels.as_mut().unwrap();
            if lv.is_coarse_key(k) || world.index.slot(k).is_none() { assert!(lv.refine_at_boundary(world, books, &[k])) }
        }
        let tick = s.world.tick;
        let at = |z: usize| (x as u16, y as u16, z as u16);
        let (cx, cy, cz) = at(z);
        s.schedule(Scheduled { tick, peer: 0, seq: t as u32 * 4, command: Command::Heat { x: cx, y: cy, z: cz, energy: joules(5) } });
        // An edit, on ground held finely.
        if t % 40 == 20 && s.world.index.slot(k).is_some() {
            let fill = if t % 80 == 20 { Fill::Solid { substance: fv_core::substance::STONE, moisture: 0, bonds: 0 } } else { Fill::Air };
            s.schedule(Scheduled { tick, peer: 0, seq: t as u32 * 4 + 1, command: Command::Put { x: cx, y: cy, z: cz, fill, t: celsius(15) } });
        }
    });
    let d = did.lock().unwrap();
    d.say("walker in the wind", 240);
    assert!(d.sets >= 5 && d.out_of_order, "the detailed part moved ({} sets of bricks)", d.sets);
}

/// A grass fire in a light wind: its tags refine the ground ahead of it and
/// let the bricks it has done with go. Saved part-way through a coarse step
/// on the GPU, loaded on a fresh one, and stepped on against the CPU.
#[test]
fn a_fire_saved_part_way_matches_the_cpu_every_tick() {
    let make = || {
        let (mut s, p) = valley(7, 8);
        s.flow.wind_mean = [1_000, 0];
        let mut seq = 0;
        for t in 0..30 { for dy in 0..2 { for dx in 0..2 {
            seq += 1;
            s.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: (p[0] + dx) as u16, y: (p[1] + dy) as u16, z: p[2] as u16, energy: joules(400) } });
        }}}
        s.enable_levels_gen(Params::default(), &[brick_of(p)]);
        s
    };
    let (mut a, mut b) = (make(), make());
    let Some(did) = install(&mut b) else { return };
    let fine = |s: &Sim| -> std::collections::BTreeSet<[i32; 3]> { let lv = s.levels.as_ref().unwrap(); s.world.index.keys.iter().copied().filter(|&k| !lv.is_coarse_key(k)).collect() };
    let (mut finer, mut coarser, mut was) = (0, 0, fine(&b));
    let mut follow = |s: &Sim| { let now = fine(s); finer += now.difference(&was).count(); coarser += was.difference(&now).count(); was = now };
    for t in 0..70 { step_same(&mut a, &mut b, t, 1, |_, _| ()); follow(&b) }
    let burnt = |s: &Sim| s.world.cells.iter().any(|c| c.lit);
    assert!(burnt(&b), "the grass caught");
    assert_ne!(b.levels.as_ref().unwrap().sub, 0, "part-way through a coarse step");
    let saved = fv_core::checkpoint::export(&b);
    assert_eq!(saved, fv_core::checkpoint::export(&a), "the save made on the GPU");
    let mut b = fv_core::checkpoint::import(&saved);
    let Some(did2) = install(&mut b) else { return };
    for t in 70..160 { step_same(&mut a, &mut b, t, 1, |_, _| ()); follow(&b) }
    let (d, d2) = (did.lock().unwrap(), did2.lock().unwrap());
    d.say("fire, to its save", 70);
    d2.say("fire, from its save", 90);
    eprintln!("finer {finer}, coarser {coarser}, most bricks {}, sets {} + {}", d.most.max(d2.most), d.sets, d2.sets);
    assert!(finer > 0 && coarser > 0, "bricks changed size both ways ({finer} finer, {coarser} coarser)");
}

/// The fire of bug 112, its detailed part split into windows wherever it can
/// be: windows that touch share one wind, over the box round them all, and
/// the level edge runs between them. A wind of 3 m/s gets up on the way.
#[test]
fn a_fire_whose_windows_touch_matches_the_cpu_every_tick() {
    let make = || {
        let (mut s, p) = valley(7, 16);
        let (mut seq, mut fine) = (0, Vec::new());
        for dy in 0..4 { for dx in 0..4 {
            for t in 0..60 {
                seq += 1;
                s.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: (p[0] + dx) as u16, y: (p[1] + dy) as u16, z: p[2] as u16, energy: joules(400) } });
            }
            let k = brick_of([p[0] + dx, p[1] + dy, p[2]]);
            if !fine.contains(&k) { fine.push(k) }
        }}
        s.enable_levels_gen(Params { split: 99, ..Params::default() }, &fine);
        s
    };
    let (mut a, mut b) = (make(), make());
    let Some(did) = install(&mut b) else { return };
    let (mut touched, mut most) = (0, 0);
    for t in 0..85 {
        if t == 24 { for s in [&mut a, &mut b] { s.flow.wind_mean = [0, 3_000] } }
        step_same(&mut a, &mut b, t, 1, |_, _| ());
        touched += touching(&b) as u32;
        most = most.max(b.levels.as_ref().unwrap().windows.len());
    }
    let d = did.lock().unwrap();
    d.say("a fire's windows", 85);
    eprintln!("windows touched after {touched} ticks, at most {most} of them");
    assert!(touched >= 40, "windows touched after {touched} ticks of 85, at most {most} of them");
    assert_eq!(d.too_many, 0, "every phase on the GPU");
}

/// Beside the river, a flame held under deep water and a fire on the bank,
/// for 48 ticks: heat and light that reach ground on the coarse level with no
/// gas in it wait for the brick to be fine, or go to the climate store (WO31
/// bug 118), and the ground against the sides of the detailed windows stays
/// covered (bug 119).
#[test]
fn a_fire_by_deep_water_matches_the_cpu_every_tick() {
    let make = || {
        let g = Generator::new(7, GenParams { lake_tile: 1_024, tile_margin: 256, ..GenParams::default() });
        let c = [(g.params().valley_x / 8) as i32 - 18, 27];
        let lo = (c[1]..c[1] + 8).flat_map(|y| (c[0]..c[0] + 8).map(move |x| (x, y))).map(|(x, y)| g.column_span(x, y).0).min().unwrap();
        let mut s = Sim::new(g.pool(Edits::new(), [c[0], c[1], lo], [8, 8, 16], (g.params().floor_z / 8) as i32), Sky::afternoon());
        let mut seq = 0;
        for [x, y] in [[0i64, 32], [56, 8]] {
            let z = g.height(c[0] as i64 * 8 + x, c[1] as i64 * 8 + y) + 1 - lo as i64 * 8;
            for tick in 0..40 { for i in 0..9 { seq += 1; s.schedule(Scheduled { tick, peer: 0, seq, command: Command::Heat { x: (x + i % 3) as u16, y: (y + i / 3) as u16, z: z as u16, energy: joules(400) } }) } }
        }
        s.enable_levels_gen(Params::default(), &[]);
        s
    };
    let (mut a, mut b) = (make(), make());
    let Some(did) = install(&mut b) else { return };
    step_same(&mut a, &mut b, 0, 48, |_, _| ());
    let d = did.lock().unwrap();
    d.say("a fire by deep water", 48);
    assert!(d.phases > 0 && d.too_many == 0, "every phase on the GPU: {} on it, {} not", d.phases, d.too_many);
}
