//! The generated valley's fine phases on the GPU (`GpuLevels` in
//! `Sim::level_hook`): a sparse world, holding only the bricks near something
//! interesting, gives the same sim hash as the CPU every tick — the world's
//! cells, the flow, the coarse level's cells and registers are all in it.
//!
//! `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo test --release -p fv-gpu --test valley`

#[path = "../../../../ci/gpu/need.rs"] mod need_gpu;
use fv_core::flow::Flow;
use fv_core::gen::{Edits, Generator, Params as GenParams};
use fv_core::levels::{Levels, Params};
use fv_core::rad::Sky;
use fv_core::sim::{Command, Fill, LevelPhases, Scheduled, Sim, WindowLight};
use fv_core::substance::{GRASS, SOIL};
use fv_core::transport::{self, FaceVelocity};
use fv_core::units::*;
use fv_core::world::World;
use fv_gpu::levels::GpuLevels;
use fv_gpu::pool::PoolDiffusion;
use std::sync::{Arc, Mutex};

/// What the GPU's side did, as the tests want to see it.
#[derive(Default, Debug)]
struct Did { phases: u64, flows: u64, reactions: u64, whole: [u64; 2], lights: u64, windows: [u64; 2], boxes: [usize; 2], light_traffic: [u64; 3], waits: u64, too_many: u64, sets: u64, most: usize, out_of_order: bool, steps: i64, given_back: [[u64; 2]; 2], traffic: [u64; 2], keys: Vec<[i32; 3]> }

/// [`GpuLevels`], noting what it was asked.
struct Watched(GpuLevels, Arc<Mutex<Did>>);

impl LevelPhases for Watched {
    fn whole(&mut self, lv: &mut Levels, w: &mut World, flow: &mut Flow, windows_changed: bool, most: i64) -> bool {
        let done = self.0.whole(lv, w, flow, windows_changed, most);
        let mut d = self.1.lock().unwrap();
        d.whole = self.0.pool.whole;
        if !done { return false }
        d.phases += 2;
        d.flows += 1;
        d.reactions += 1;
        d.steps = d.steps.max(transport::advect_steps(w, &*flow, most));
        d.seen(&self.0, w);
        true
    }
    fn diffuse(&mut self, _: &mut Levels, _: &mut World, _: &dyn FaceVelocity) { unreachable!("the sim asks for the flow with it") }
    fn diffuse_and_flow(&mut self, lv: &mut Levels, w: &mut World, flow: &mut Flow) -> bool {
        let flowed = self.0.diffuse_and_flow(lv, w, flow);
        let mut d = self.1.lock().unwrap();
        if self.0.here(w) { d.phases += 1 } else if w.bricks() > 0 { d.too_many += 1 }
        d.seen(&self.0, w);
        d.flows += flowed as u64;
        flowed
    }
    fn advect(&mut self, _: &mut Levels, _: &mut World, _: &dyn FaceVelocity, _: i64) { unreachable!("the sim asks for the reaction with it") }
    fn advect_and_react(&mut self, lv: &mut Levels, w: &mut World, vel: &dyn FaceVelocity, steps: i64) -> bool {
        let reacted = self.0.advect_and_react(lv, w, vel, steps);
        let mut d = self.1.lock().unwrap();
        d.reactions += reacted as u64;
        if self.0.here(w) { d.phases += 1; d.steps = d.steps.max(steps) }
        d.seen(&self.0, w);
        reacted
    }
    fn light(&mut self, lv: &Levels, w: &World, sky: &Sky, windows: &mut [WindowLight]) -> bool {
        let was = self.0.pool.traffic;
        let lit = self.0.light(lv, w, sky, windows);
        let mut d = self.1.lock().unwrap();
        let t = self.0.pool.traffic;
        // (Every window on the GPU, none given back to the CPU.)
        d.lights += (lit && self.0.lit[1] == d.windows[1]) as u64;
        d.windows = self.0.lit;
        for x in windows.iter() { let n = x.world.bricks(); d.boxes = if d.boxes[1] == 0 { [n; 2] } else { [d.boxes[0].min(n), d.boxes[1].max(n)] } }
        for (n, v) in d.light_traffic.iter_mut().zip([t.up - was.up, t.back - was.back, t.waits - was.waits]) { *n += v }
        (d.traffic, d.waits) = ([t.up, t.back], t.waits);
        lit
    }
}

impl Did {
    /// Notes how the pool stands after a phase.
    fn seen(&mut self, g: &GpuLevels, w: &World) {
        if self.keys != w.index.keys { self.sets += 1; self.keys = w.index.keys.clone() }
        self.most = self.most.max(w.bricks());
        self.out_of_order |= g.pool.slot_of.windows(2).any(|s| s[0] > s[1]);
        self.given_back = g.given_back;
        let t = g.pool.traffic;
        (self.traffic, self.waits) = ([t.up, t.back], t.waits);
    }

    /// Says how much crossed between the CPU and the GPU a tick.
    fn say(&self, scene: &str, ticks: u64) {
        let [up, back, waits] = self.light_traffic;
        eprintln!("{scene}: at most {} bricks, {} carrying sub-steps; KB a tick up {}, back {}, waits {:.2}; ticks in one go {}, begun again {}; of the traffic the light in {:.1} windows of {} to {} bricks: up {}, back {}, waits {:.1}", self.most, self.steps, self.traffic[0] / ticks / 1_000, self.traffic[1] / ticks / 1_000, self.waits as f64 / ticks as f64, self.whole[0], self.whole[1],
            self.windows.iter().sum::<u64>() as f64 / ticks as f64, self.boxes[0], self.boxes[1], up / ticks / 1_000, back / ticks / 1_000, waits as f64 / ticks as f64)
    }
}

/// A box of the generated valley `n` × `n` bricks round grass beside the
/// river, its full height, and that grass's place in it.
fn valley(seed: u64, n: i32) -> (Sim, [usize; 3]) { valley_in(seed, n, GenParams::default().climate) }

/// [`valley`] in another climate.
fn valley_in(seed: u64, n: i32, climate: fv_core::gen::Climate) -> (Sim, [usize; 3]) {
    let g = Generator::new(seed, GenParams { lake_tile: 1_024, tile_margin: 256, climate, ..GenParams::default() });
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
fn step_same(a: &mut Sim, b: &mut Sim, from: u64, ticks: u64, drive: impl FnMut(&mut Sim, u64)) {
    let mut drive = drive;
    for t in from..from + ticks {
        step_equal(a, b, t, 1, &mut drive);
        assert_eq!(b.first_impossible(), None, "tick {}: a store went negative", t + 1);
    }
}

/// [`step_same`], without asking whether anything is impossible.
fn step_equal(a: &mut Sim, b: &mut Sim, from: u64, ticks: u64, mut drive: impl FnMut(&mut Sim, u64)) {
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
    assert_eq!((d.phases, d.flows, d.reactions, d.lights), (400, 200, 200, 200), "two phases a tick on the GPU, the flow, the reaction and the light");
    let waits = d.waits - d.light_traffic[2];
    assert!(d.whole[0] >= 199 && waits <= 202, "one wait a tick but for the light's: {} ticks in one go, {waits} waits", d.whole[0]);
    assert!(d.most > 27, "the refined bricks and their ring: {}", d.most);
}

/// Ground held finely in places far apart, each with a window of its own, by
/// day: all their light in one go, though they come, change size and go, and
/// so take each other's places in the list.
#[test]
fn several_windows_match_the_cpu_every_tick() {
    let make = || {
        let (mut s, p) = valley(7, 20);
        s.flow.wind_mean = [0, 0];
        s.enable_levels_gen(Params::default(), &[brick_of(p)]);
        (s, p)
    };
    let ((mut a, p), (mut b, _)) = (make(), make());
    let Some(did) = install(&mut b) else { return };
    let k = brick_of(p);
    let mut most = 0;
    for t in 0..44 {
        step_same(&mut a, &mut b, t, 1, |s, t| {
            // (Refined again at each coarse step, for as long as they are wanted.)
            if t % 4 != 1 { return }
            let at: &[[i32; 2]] = match t { 0..9 => &[[0, 0]], 9..21 => &[[0, 0], [-7, -5], [6, 6]], 21..33 => &[[-7, -5], [-6, -5], [6, 6], [6, -7]], _ => &[[6, -7]] };
            let bricks: Vec<[i32; 3]> = at.iter().map(|d| {
                let (x, y) = ((k[0] + d[0]) as usize * 8 + 4, (k[1] + d[1]) as usize * 8 + 4);
                brick_of([x, y, ground_at(s, x, y)])
            }).filter(|&k| s.world.index.slot(k).is_none() || s.levels.as_ref().unwrap().is_coarse_key(k)).collect();
            let Sim { world, books, levels, .. } = s;
            if !bricks.is_empty() { assert!(levels.as_mut().unwrap().refine_at_boundary(world, books, &bricks)) }
        });
        most = most.max(b.levels.as_ref().unwrap().windows.len());
    }
    let d = did.lock().unwrap();
    d.say("several windows", 44);
    assert!(most >= 3, "at most {most} windows at a time");
    assert_eq!(d.lights, 44, "every window's light on the GPU");
    assert!(d.light_traffic[2] < 44 + 20, "a wait a tick for all of them, and seldom another: {}", d.light_traffic[2]);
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
    let mut gpu = GpuLevels::new(pool);
    // (And for smaller windows than it comes to have: the CPU lights those.)
    gpu.max_window = 40;
    b.level_hook = Some(Box::new(Watched(gpu, did.clone())));
    step_same(&mut a, &mut b, 0, 100, |s, t| {
        if t % 40 != 9 { return }
        let k = brick_of(p);
        let Sim { world, books, levels, .. } = s;
        assert!(levels.as_mut().unwrap().refine_at_boundary(world, books, &[[k[0] + 1, k[1], k[2]], [k[0] - 1, k[1], k[2]], [k[0], k[1] + 1, k[2]]]));
    });
    let d = did.lock().unwrap();
    assert!(d.too_many > 0 && d.phases > 0, "ticks on the CPU {}, phases on the GPU {}", d.too_many, d.phases);
    assert!(d.windows.iter().all(|&n| n > 0), "windows lit on the GPU and on the CPU: {:?} (of {:?} bricks)", d.windows, d.boxes);
}

/// A device without the memory for more bricks than it first made room for
/// (64): the same, and it is not asked again.
#[test]
fn a_valley_past_the_devices_memory_matches_the_cpu_every_tick() {
    let make = || {
        let (mut s, p) = valley(7, 20);
        s.flow.wind_mean = [0, 0];
        s.enable_levels_gen(Params::default(), &[brick_of(p)]);
        (s, p)
    };
    let ((mut a, p), (mut b, _)) = (make(), make());
    let Some(mut pool) = need_gpu::need(PoolDiffusion::sparse(&b.world)) else { return };
    pool.memory_for = 64;
    let did = Arc::new(Mutex::new(Did::default()));
    b.level_hook = Some(Box::new(Watched(GpuLevels::new(pool), did.clone())));
    step_same(&mut a, &mut b, 0, 60, |s, t| {
        // (Then, all of it let go, one brick again.)
        if t != 9 && t != 41 { return }
        let k = brick_of(p);
        let row: Vec<[i32; 3]> = if t == 9 { (-3..=3).filter(|&d| d != 0).map(|d| [k[0] + d, k[1], k[2]]).collect() } else { vec![k] };
        let Sim { world, books, levels, .. } = s;
        assert!(levels.as_mut().unwrap().refine_at_boundary(world, books, &row));
    });
    let d = did.lock().unwrap();
    assert!(d.most > 64 && d.too_many > 0 && d.phases > 2 * 9, "at most {} bricks; ticks on the CPU {}, phases on the GPU {}", d.most, d.too_many, d.phases);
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
    assert_eq!((d.phases, d.flows, d.reactions, d.lights), (400, 200, 200, 200), "two phases a tick on the GPU, the flow, the reaction and the light");
    let waits = d.waits - d.light_traffic[2];
    assert!(d.whole[0] >= 199 && waits <= 202, "one wait a tick but for the light's: {} ticks in one go, {waits} waits", d.whole[0]);
    d.say("valley in a wind", 200);
    assert!(d.steps > 1, "carrying took one sub-step throughout");
    let lv = b.levels.as_ref().unwrap();
    assert!(lv.bg_flow.as_ref().is_some_and(|f| f.vel.iter().flatten().any(|&v| v.abs() > 1_000)), "the background's own wind blows");
    assert!(b.books.climate_gas.iter().any(|&g| g != 0), "the background's exchange at the edge went to the climate");
}

/// Two windows that touch, whose air is solved as one over the box round
/// them both, and a third far off with its own, where something hot is: two
/// flows a tick, many of their bricks not held, in a wind.
#[test]
fn windows_that_touch_match_the_cpu_every_tick() {
    let make = || {
        let (mut s, p) = valley(7, 20);
        s.flow.wind_mean = [3_000, -1_000];
        let k = brick_of(p);
        let far = [k[0] - 6, k[1] - 2, k[2]];
        s.enable_levels_gen(Params { regrid_every: 0, ..Params::default() }, &[k, [k[0] + 3, k[1] + 3, k[2] + 1], far]);
        let [x, y, z] = far.map(|v| v as u16 * 8 + 4);
        for t in 5..15 { s.schedule(Scheduled { tick: t, peer: 0, seq: t as u32, command: Command::Heat { x, y, z, energy: joules(300) } }) }
        s
    };
    let (mut a, mut b) = (make(), make());
    let Some(did) = install(&mut b) else { return };
    step_same(&mut a, &mut b, 0, 1, |_, _| ());
    let others = &b.flow.edge.as_ref().expect("windows").others;
    let blocks: Vec<usize> = std::iter::once(&b.flow).chain(others).map(|f| f.vel.len()).collect();
    assert_eq!((blocks.len(), blocks.iter().filter(|&&n| n == 0).count()), (3, 1), "three windows, one covered by another's flow: blocks {blocks:?}");
    assert!(blocks.iter().sum::<usize>() > b.world.bricks() * 64, "bricks of the windows that aren't held");
    step_same(&mut a, &mut b, 1, 59, |_, _| ());
    let d = did.lock().unwrap();
    d.say("windows that touch", 60);
    assert_eq!((d.phases, d.flows, d.reactions), (120, 60, 60), "every phase on the GPU, and the flow");
    assert_eq!((d.whole, d.waits - d.light_traffic[2]), ([60, 0], 60), "every tick in one go, but for the light");
}

/// Windows too large for the device, for a while: the CPU does their flow
/// between the card's diffusion and carrying, and the card takes up again
/// after. (Stepped as a page does.)
#[test]
fn windows_past_the_devices_room_match_the_cpu_every_tick() {
    let make = || {
        let (mut s, p) = valley(7, 8);
        s.flow.wind_mean = [2_000, 1_000];
        s.enable_levels_gen(Params { regrid_every: 0, ..Params::default() }, &[brick_of(p)]);
        s
    };
    let (mut a, mut b) = (make(), make());
    let Some(pool) = need_gpu::need(PoolDiffusion::sparse(&b.world)) else { return };
    let mut gpu = GpuLevels::new(pool);
    for t in 1..=30 {
        gpu.pool.most_blocks = if (11..=20).contains(&t) { 100 } else { usize::MAX };
        a.step();
        fv_gpu::wait::block(gpu.step(&mut b));
        assert!(a.flow == b.flow, "tick {t}: flow differs");
        assert_eq!(a.hash(), b.hash(), "tick {t}: sim hash differs");
        assert_eq!((b.energy_gap(), b.mass_gap(), b.first_impossible()), (0, 0, None), "tick {t}: books");
    }
    assert_eq!((gpu.done, gpu.flows), ([30, 30], 20), "both phases on the GPU throughout, the flow but for ten ticks");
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
    assert_eq!((d.phases, d.flows, d.lights), (480, 240, 240), "two phases a tick on the GPU, the flow and the light");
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
    assert_eq!((d.flows, d2.flows), (70, 90), "every tick's flow on the GPU");
    assert_eq!((d.lights, d2.lights), (70, 90), "every tick's light on the GPU");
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

/// More of one gas than the compact cell's 32 bits hold (4.29 kg; the engine
/// allows a cell 100 kg), poured in by commands: the CPU does the phases that
/// meet such a cell, to its own bits, and the GPU takes up again after. First
/// hot cells just within the range, then 90 kg in one.
#[test]
fn a_cell_of_more_gas_than_32_bits_matches_the_cpu_every_tick() {
    let make = || {
        let (mut s, p) = valley(7, 8);
        s.flow.wind_mean = [0, 0];
        let k = brick_of(p);
        s.enable_levels_gen(Params { regrid_every: 0, ..Params::default() }, &[k, [k[0], k[1], k[2] + 1]]);
        (s, p)
    };
    let ((mut a, p), (mut b, _)) = (make(), make());
    let Some(did) = install(&mut b) else { return };
    let c = [p[0], p[1], ground_at(&a, p[0], p[1]) + 3];
    step_same(&mut a, &mut b, 0, 24, |s, t| {
        let mut seq = t as u32 * 100;
        let mut say = |[x, y, z]: [usize; 3], what: fn(u16, u16, u16) -> Command| { seq += 1; s.schedule(Scheduled { tick: t - 1, peer: 0, seq, command: what(x as u16, y as u16, z as u16) }) };
        if t == 5 {
            let within = |x, y, z| Command::Gas { x, y, z, mass: Mass(4_294_000_000) };
            say(c, within);
            for (a, d) in [(0, 1i64), (0, -1), (1, 1), (1, -1), (2, 1), (2, -1)] {
                let mut q = c;
                q[a] = (q[a] as i64 + d) as usize;
                say(q, within);
                say(q, |x, y, z| Command::Heat { x, y, z, energy: joules(1_500_000) });
            }
        }
        if t == 14 { say(c, |x, y, z| Command::Gas { x, y, z, mass: Mass(90_000_000_000) }) }
    });
    let d = did.lock().unwrap();
    eprintln!("given back {:?} (diffusion, carrying; before, part-way), phases on the GPU {}", d.given_back, d.phases);
    assert!(d.given_back[0][0] > 0 && d.given_back[1][0] > 0, "no phase met a cell over the range: {:?}", d.given_back);
    assert!(b.world.cells.iter().all(|c| c.gas.iter().all(|g| u32::try_from(g.0).is_ok())), "the gas never spread thin enough for the GPU again");
}

/// Air drawn into one cell from all sides, faster than anything blows.
struct Into([usize; 3]);
impl FaceVelocity for Into {
    fn face(&self, x: i64, y: i64, z: i64, axis: usize) -> i64 {
        let c = self.0.map(|v| v as i64);
        let mut below = c;
        below[axis] -= 1;
        if [x, y, z] == c { -500 } else if [x, y, z] == below { 500 } else { 0 }
    }
}

/// Diffusion, then carrying, that fills a cell past the compact cell's range
/// part-way, beside the level edge, whose faces carrying books as its
/// sub-steps go: the CPU's phase from the start, nothing booked twice, and
/// the GPU's next is right.
#[test]
fn a_phase_past_32_bits_part_way_is_begun_again_on_the_cpu() {
    let make = || {
        let (mut s, p) = valley(7, 8);
        s.flow.wind_mean = [0, 0];
        let k = brick_of(p);
        s.enable_levels_gen(Params { regrid_every: 0, ..Params::default() }, &[k, [k[0], k[1], k[2] + 1]]);
        s.step();
        // (A finely held cell of air with a coarse brick's cells at its side.)
        let (x, y) = (k[0] as usize * 8, p[1]);
        let z = ground_at(&s, x, y).max(ground_at(&s, x - 1, y)) + 1;
        (s, [x, y, z])
    };
    let ((mut a, c), (mut b, _)) = (make(), make());
    let Some(pool) = need_gpu::need(PoolDiffusion::sparse(&b.world)) else { return };
    let mut gpu = GpuLevels::new(pool);
    let (mut la, mut lb) = (a.levels.take().unwrap(), b.levels.take().unwrap());
    let still = fv_core::transport::Still;
    let same = |a: &Sim, b: &Sim, la: &Levels, lb: &Levels, when: &str| {
        assert!(a.world.cells == b.world.cells, "{when}: cells differ");
        assert_eq!(a.world.tallies, b.world.tallies, "{when}: tallies differ");
        assert_eq!((&la.register, &la.pulled, la.to_climate, la.to_climate_gas), (&lb.register, &lb.pulled, lb.to_climate, lb.to_climate_gas), "{when}: the edge's books differ");
    };
    // Air of 4.29 kg of oxygen a cell in `c` and the six cells round it, `c`'s
    // cold and the rest at `t`. (A coarse brick's next cells are its cells
    // between phases.)
    let fill = |w: &mut World, t: Temperature| {
        for (dx, dy, dz) in [(0, 0, 0), (-1, 0, 0), (1, 0, 0), (0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1)] {
            let q = [c[0] as i64 + dx, c[1] as i64 + dy, c[2] as i64 + dz].map(|v| v as usize);
            let (m, o2) = (Mass(4_294_900_000), fv_core::substance::Gas::Oxygen as usize);
            let cell = w.get_mut(q[0], q[1], q[2]);
            cell.gas = [Mass(0); 7];
            cell.gas[o2] = m;
            cell.energy = (m * fv_core::substance::GAS_SPECIFIC_HEAT[o2]) * if q == c { celsius(0) } else { t };
        }
        w.next.clone_from(&w.cells);
    };
    // Every cell's gas well within the range again.
    let thin = |w: &mut World| { for c in w.cells.iter_mut() { for g in c.gas.iter_mut() { g.0 = g.0.min(2_000_000_000) } } w.next.clone_from(&w.cells) };
    let was = la.register.clone();
    for (w, what) in [(1u64, "at first"), (2, "after going over")] {
        la.diffuse(&mut a.world, &still);
        gpu.diffuse(&mut lb, &mut b.world, &still);
        same(&a, &b, &la, &lb, "diffusion");
        la.advect(&mut a.world, &Into(c), 4);
        gpu.advect(&mut lb, &mut b.world, &Into(c), 4);
        assert_eq!(gpu.done, [w, w], "both phases on the GPU {what}");
        same(&a, &b, &la, &lb, "carrying");
        if w == 2 { break }
        for s in [&mut a, &mut b] { fill(&mut s.world, celsius(1_500)) }
        la.diffuse(&mut a.world, &still);
        gpu.diffuse(&mut lb, &mut b.world, &still);
        assert_eq!(gpu.given_back, [[0, 1], [0, 0]], "diffusion took the cell over part-way");
        same(&a, &b, &la, &lb, "diffusion over the range");
        for s in [&mut a, &mut b] { fill(&mut s.world, celsius(0)) }
        la.advect(&mut a.world, &Into(c), 4);
        gpu.advect(&mut lb, &mut b.world, &Into(c), 4);
        assert_eq!(gpu.given_back, [[0, 1], [0, 1]], "carrying took the cell over part-way");
        same(&a, &b, &la, &lb, "carrying over the range");
        for s in [&mut a, &mut b] { thin(&mut s.world) }
    }
    assert_ne!(la.register, was, "the edge booked something");
}

/// [`GpuLevels::step`], which a web page awaits, is the same tick as
/// `Sim::step` with the phases in the hook: a fire in a wind, its bricks
/// coming and going and its coarse steps beside it. Some ticks are begun
/// with too few rounds for the flames' reach: given up at the end, and done
/// again phase by phase with no trace of the first try.
#[test]
fn a_tick_a_page_can_await_matches_the_cpu_every_tick() {
    let make = || {
        let (mut s, p) = valley(7, 8);
        s.flow.wind_mean = [2_000, 0];
        for t in 0..20 { s.schedule(Scheduled { tick: t, peer: 0, seq: t as u32 + 1, command: Command::Heat { x: p[0] as u16, y: p[1] as u16, z: p[2] as u16, energy: joules(1_500) } }) }
        s.enable_levels_gen(Params::default(), &[brick_of(p)]);
        s
    };
    let (mut a, mut b) = (make(), make());
    let Some(pool) = need_gpu::need(PoolDiffusion::sparse(&b.world)) else { return };
    let mut gpu = GpuLevels::new(pool);
    let mut on_gpu = 0;
    for t in 1..=60 {
        if t % 7 == 0 { gpu.pool.level_rounds = 1 }
        a.step();
        fv_gpu::wait::block(gpu.step(&mut b));
        on_gpu += gpu.here(&b.world) as u64;
        assert_eq!(a.world.index.keys, b.world.index.keys, "tick {t}: other bricks held");
        assert!(a.flow == b.flow, "tick {t}: flow differs");
        assert_eq!(a.hash(), b.hash(), "tick {t}: sim hash differs");
        assert_eq!((b.energy_gap(), b.mass_gap(), b.first_impossible()), (0, 0, None), "tick {t}: books");
    }
    assert_eq!((on_gpu, gpu.flows), (60, 60), "the phases and the flow ran on the GPU");
    let [whole, again] = gpu.pool.whole;
    assert!(whole > 30 && again > 3, "{whole} ticks in one go, {again} begun again");
    assert!(gpu.lit[0] >= 60 && gpu.lit[1] == 0, "so did the light: {:?}", gpu.lit);
    assert!(b.world.cells.iter().any(|c| c.lit), "the grass caught");
}

/// Hot fat in a finely held brick with a coarse brick's open air at its side:
/// it burns against none of that air, which no phase of the 10 cm cells steps.
#[test]
fn hot_fat_beside_a_coarse_brick_matches_the_cpu_every_tick() {
    let make = || {
        let (mut s, p) = valley(7, 8);
        s.flow.wind_mean = [0, 0];
        fv_rot::subs::add_to_world(&mut s.world);
        let k = brick_of(p);
        s.enable_levels_gen(Params { regrid_every: 0, ..Params::default() }, &[k, [k[0], k[1], k[2] + 1]]);
        let (x, y) = (k[0] as usize * 8 + 7, p[1]);
        let z = ground_at(&s, x, y).max(ground_at(&s, x + 1, y)) + 1;
        let lv = s.levels.as_ref().unwrap();
        assert!(!lv.is_coarse_key(brick_of([x, y, z])) && lv.is_coarse_key(brick_of([x + 1, y, z])), "a coarse brick beside it");
        let fat = fv_rot::subs::fat_id(&s.world.subs).unwrap();
        s.schedule(Scheduled { tick: 0, peer: 0, seq: 1, command: Command::Put { x: x as u16, y: y as u16, z: z as u16, fill: Fill::Solid { substance: fat, moisture: 0, bonds: 0 }, t: celsius(600) } });
        s
    };
    let (mut a, mut b) = (make(), make());
    let Some(did) = install(&mut b) else { return };
    step_same(&mut a, &mut b, 0, 12, |_, _| ());
    assert_eq!(did.lock().unwrap().reactions, 12, "on the GPU");
}

/// Carrying on the GPU after the CPU's own diffusion, on a pool that has done
/// none: which cells let air through is worked out for it.
#[test]
fn carrying_after_the_cpus_diffusion_matches_the_cpu() {
    let make = || {
        let (mut s, p) = valley(7, 8);
        s.flow.wind_mean = [3_000, 0];
        s.enable_levels_gen(Params { regrid_every: 0, ..Params::default() }, &[brick_of(p)]);
        for _ in 0..3 { s.step() }
        s
    };
    let (mut a, mut b) = (make(), make());
    let Some(pool) = need_gpu::need(PoolDiffusion::sparse(&b.world)) else { return };
    let mut gpu = GpuLevels::new(pool);
    let (mut la, mut lb) = (a.levels.take().unwrap(), b.levels.take().unwrap());
    // (Diffusion is given back for a cell of 5 kg of oxygen, gone again before carrying.)
    let i = a.world.cells.iter().position(|c| c.gas[1].0 > 100_000).unwrap();
    let was = a.world.cells[i].gas[1];
    let hold = |w: &mut World, m: Mass| { w.cells[i].gas[1] = m; w.next[i].gas[1] = m };
    for w in [&mut a.world, &mut b.world] { hold(w, Mass(5_000_000_000)) }
    la.diffuse(&mut a.world, &a.flow);
    gpu.diffuse(&mut lb, &mut b.world, &b.flow);
    for w in [&mut a.world, &mut b.world] { hold(w, was) }
    let before = a.world.cells.clone();
    la.advect(&mut a.world, &a.flow, 4);
    gpu.advect(&mut lb, &mut b.world, &b.flow, 4);
    assert_eq!((gpu.done, gpu.given_back), ([0, 1], [[1, 0], [0, 0]]), "carrying alone ran on the GPU");
    assert!(a.world.cells != before, "the wind carried something");
    assert!(a.world.cells == b.world.cells, "cells differ");
    assert_eq!(la.register, lb.register, "the edge's books differ");
}

/// A storm over a few bricks and some open water, faster than 32 bits hold
/// the products of (42 m/s and up), and then one with more carrying sub-steps
/// than the GPU takes: those are the CPU's.
#[test]
fn a_storm_matches_the_cpu_every_tick() {
    for (wind, most) in [(118_000, 8), (170_000, 1_000)] {
        let make = || {
            let (mut s, p) = valley(7, 3);
            s.flow.wind_mean = [wind, -wind / 2];
            s.advect_steps = most;
            let k = brick_of(p);
            let fine: Vec<[i32; 3]> = (0..18).map(|j| [j % 3, j / 3 % 3, k[2] + j / 9]).collect();
            s.enable_levels_gen(Params { regrid_every: 0, ..Params::default() }, &fine);
            let z = ground_at(&s, p[0], p[1]);
            s.schedule(Scheduled { tick: 0, peer: 0, seq: 1, command: Command::Put { x: p[0] as u16, y: p[1] as u16, z: z as u16, fill: Fill::Water { um: 50_000 }, t: celsius(40) } });
            s
        };
        let (mut a, mut b) = (make(), make());
        let Some(did) = install(&mut b) else { return };
        step_same(&mut a, &mut b, 0, 6, |_, _| ());
        let d = did.lock().unwrap();
        assert_eq!((d.flows, d.lights), (6, 6), "{wind} mm/s: the flow and the light on the GPU");
        assert_eq!(d.given_back[1][0] > 0, most > 64, "{wind} mm/s: carrying given back: {:?}", d.given_back);
    }
}

/// Frost in a valley: moist soil put down frozen at −15 °C beside the river, and on it a shallow
/// puddle or frozen grass at −1 °C, in a breeze at 15 °C. Frost settles on the soil and the grass
/// thaws, in bricks the GPU spreads heat and air through.
#[test]
fn frozen_ground_in_a_valley_matches_the_cpu_every_tick() {
    let make = || {
        let (mut s, p) = valley(7, 20);
        s.flow.wind_mean = [1_500, 0];
        let k = brick_of(p);
        let fine: Vec<[i32; 3]> = (0..27).map(|j| [k[0] + j % 3 - 1, k[1] + j / 3 % 3 - 1, k[2] + j / 9 - 1]).collect();
        s.enable_levels_gen(Params { regrid_every: 0, ..Params::default() }, &fine);
        let mut seq = 0;
        for dy in 0..4usize { for dx in 0..6usize {
            let (x, y) = (p[0] + dx, p[1] + dy);
            let g = ground_at(&s, x, y);
            let mut put = |z: usize, fill: Fill, t: Temperature| { seq += 1; s.schedule(Scheduled { tick: 1, peer: 0, seq, command: Command::Put { x: x as u16, y: y as u16, z: z as u16, fill, t } }) };
            put(g, Fill::Solid { substance: SOIL, moisture: 200, bonds: 0 }, celsius(-15));
            if dx < 3 { put(g + 1, Fill::Water { um: 3_000 }, celsius(1)) } else { put(g + 1, Fill::Solid { substance: GRASS, moisture: 900, bonds: 0 }, celsius(-1)) }
        }}
        s
    };
    let (mut a, mut b) = (make(), make());
    let Some(did) = install(&mut b) else { return };
    let ice = |s: &Sim, sub: u8| s.world.cells.iter().filter(|c| c.substance == sub).map(|c| c.ice.0).sum::<i64>();
    let mut seen = Vec::new();
    for k in 0..12 {
        step_same(&mut a, &mut b, k * 10, 10, |_, _| ());
        seen.push([SOIL, GRASS].map(|sub| ice(&b, sub)));
    }
    did.lock().unwrap().say("frozen ground", 120);
    let (first, last) = (seen[0], seen[11]);
    assert!(first[0] > 1_000_000 && last[0] > first[0] && last[1] < first[1], "ice in soil and in grass, every ten ticks: {seen:?}");
    assert_eq!(did.lock().unwrap().phases, 240, "every phase on the GPU");
}

/// A valley in Siberian frost, air and ground at −38 °C: the ground freezes right through in
/// its first ticks, and moist ground holds its air at that temperature all the same. (The
/// generator knows no frost: ground nobody holds finely keeps its water liquid, which
/// `first_impossible` rightly finds. The game's valley is at 14 °C.)
#[test]
fn a_frosty_valley_matches_the_cpu_every_tick() {
    let climate = fv_core::gen::Climate { t0: celsius(-38), ground: celsius(-38), vapour_per_l: 100, ..GenParams::default().climate };
    for seed in [20, 21, 22] {
        let make = || {
            let (mut s, p) = valley_in(seed, 20, climate);
            s.flow.wind_mean = [1_500, 0];
            let k = brick_of(p);
            let fine: Vec<[i32; 3]> = (0..27).map(|j| [k[0] + j % 3 - 1, k[1] + j / 3 % 3 - 1, k[2] + j / 9 - 1]).collect();
            s.enable_levels_gen(Params { regrid_every: 0, ..Params::default() }, &fine);
            s
        };
        let (mut a, mut b) = (make(), make());
        let Some(did) = install(&mut b) else { return };
        step_equal(&mut a, &mut b, 0, 60, |_, _| ());
        did.lock().unwrap().say("frosty valley", 60);
        let frozen = b.world.cells.iter().filter(|c| c.substance == SOIL && c.ice.0 > 0 && c.water.0 == 0).count();
        assert!(frozen > 100, "seed {seed}: {frozen} cells of soil frozen right through");
    }
}
