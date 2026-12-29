//! Cost per body (WO24 gate 4): times `Bodies::step` alone (the world is
//! never stepped; bodies only read `sim.world`, and `give_heat` writes it
//! every `HEAT_EVERY` ticks), single-threaded, for idle, walking on flat
//! ground, walking on rough terraced ground, and falling bodies.
//!
//! ```text
//! cargo run --release -p fv-body --example bench               # full table
//! cargo run --release -p fv-body --example bench -- hash       # result hash (to prove a speedup changes nothing)
//! cargo run --release -p fv-body --example bench -- quick      # N = 1000 only
//! cargo run --release -p fv-body --example bench -- n=128      # flat/rough world 128×128 columns (default 512)
//! cargo run --release -p fv-body --example bench -- parts      # manual profile of the pieces of a walking tick
//! ```
//!
//! Wasm: `cargo build --release -p fv-body --example bench --target
//! wasm32-wasip1`, then run the .wasm under a WASI runtime with `n=128`
//! (wasm32 has 4 GB; see research/bodies-animation-2026-12-22/cost.md).
//!
//! World sizes (cells of 10 cm): flat and rough 512×512 columns, fall
//! 128×128×256. Bodies are placed at random (seeded) and pick random goals,
//! re-targeted on arrival, so they spread over the whole box: a realistic
//! spread over memory, not one hot brick.

use fv_body::body::*;
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::noise;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;
use std::hash::{Hash, Hasher};
use std::time::Instant;

const KG: i64 = 1_000_000_000;
const SEED: u64 = 0x5eed_b0d1;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 { lo + (self.next() % (hi - lo) as u64) as i64 }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Scene { Idle, Flat, Rough, Fall }

/// Ground height (top solid cell row) per column, and the world.
fn build(scene: Scene, n: usize) -> (World, Vec<i64>) {
    let (nz, fall) = match scene { Scene::Fall => (256, true), Scene::Rough => (40, false), _ => (24, false) };
    let mut w = World::new(n, n, nz, 7, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    let soil = Cell::solid_of(SOIL, 1000, 150, celsius(15), &subs);
    let mut ground = vec![0i64; n * n];
    for y in 0..n { for x in 0..n {
        let top = if scene == Scene::Rough {
            // Terraces 3 cells high (walkable steps), with bumps of up to 2
            // cells on top: some steps up to 5 (blocked), some drops.
            let t = noise(SEED, x as i64, y as i64, 20) * 15 / 1000 / 3 * 3;
            let bump = noise(SEED ^ 1, x as i64, y as i64, 4) * 3 / 1000;
            3 + t + bump
        } else { 3 };
        for z in 0..=top as usize { w.set(x, y, z, if z + 1 >= top as usize { soil } else { stone }) }
        ground[y * n + x] = top;
    }}
    let _ = fall;
    (w, ground)
}

fn place(bodies: &mut Bodies, sim: &mut Sim, ground: &[i64], n: i64, count: usize, scene: Scene, rng: &mut Rng) {
    let margin = 4;
    for id in 0..count as u64 {
        let (x, y) = (rng.range(margin, n - margin), rng.range(margin, n - margin));
        let top = ground[(y * n + x) as usize];
        let pos = [x * CELL + rng.range(0, CELL), y * CELL + rng.range(0, CELL), if scene == Scene::Fall { rng.range(150, 220) * CELL } else { (top + 1) * CELL }];
        let mut b = Body::new(id, Build::PERSON, 70 * KG, pos, 1_000_000_000_000);
        if scene == Scene::Fall {
            b.mode = Mode::Fall { from_z: pos[2] };
            b.vel = [rng.range(-20_000, 20_000), rng.range(-20_000, 20_000), 0];
        }
        bodies.add(b);
    }
    for id in 0..count as u64 {
        match scene {
            Scene::Idle => { bodies.act(id, Act::Stand, sim); }
            Scene::Flat | Scene::Rough => { retarget(bodies, sim, id, n, rng); }
            Scene::Fall => {}
        }
    }
}

fn retarget(bodies: &mut Bodies, sim: &mut Sim, id: u64, n: i64, rng: &mut Rng) {
    let goal = [rng.range(4 * CELL, (n - 4) * CELL), rng.range(4 * CELL, (n - 4) * CELL)];
    let speed = if rng.next() % 4 == 0 { mm_s(3_000) } else { mm_s(1_400) };
    let _ = bodies.act(id, Act::WalkTo { goal, speed }, sim);
}

struct Result { kinds: std::collections::BTreeMap<String, usize>, ns_all: u128, ns_heat: u128, ticks: u64, heat_ticks: u64, ns_loads: u128, outcomes: usize, hash: u64, modes: [usize; 4] }

fn run(sim: &mut Sim, scene: Scene, count: usize, ticks: u64, warm: u64, hashing: bool) -> Result {
    let n = sim.world.nx as i64;
    let mut rng = Rng(SEED ^ count as u64 ^ (scene as u64) << 32);
    let ground: Vec<i64> = (0..(n * n) as usize).map(|i| {
        let (x, y) = (i % n as usize, i / n as usize);
        (0..sim.world.nz).rev().find(|&z| fv_body::ground::solid(&sim.world, [x as i64, y as i64, z as i64])).unwrap_or(0) as i64
    }).collect();
    let mut bodies = Bodies::default();
    place(&mut bodies, sim, &ground, n, count, scene, &mut rng);
    sim.world.tick = 1; // not a heat tick to start
    let mut r = Result { kinds: Default::default(), ns_all: 0, ns_heat: 0, ticks: 0, heat_ticks: 0, ns_loads: 0, outcomes: 0, hash: 0, modes: [0; 4] };
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for t in 0..warm + ticks {
        let t0 = Instant::now();
        let out = bodies.step(sim);
        let dt = t0.elapsed().as_nanos();
        let heat = sim.world.tick % HEAT_EVERY == 0;
        if t >= warm {
            r.ns_all += dt;
            r.ticks += 1;
            if heat { r.ns_heat += dt; r.heat_ticks += 1 }
            r.outcomes += out.len();
            for (_, o) in &out { *r.kinds.entry(format!("{o:?}").split([' ', '{']).next().unwrap_or("").to_string()).or_default() += 1 }
            for b in &bodies.list {
                r.modes[match b.mode { Mode::Stand => 0, Mode::Walk { .. } => 1, Mode::Fall { .. } => 2, _ => 3 }] += 1;
            }
        }
        if hashing { format!("{out:?}").hash(&mut h) }
        // Not timed: drive the bodies on.
        for (id, o) in out {
            match (scene, o) {
                (Scene::Flat | Scene::Rough, Outcome::Arrived | Outcome::Blocked | Outcome::Up) => retarget(&mut bodies, sim, id, n, &mut rng),
                _ => {}
            }
        }
        if scene == Scene::Fall {
            for b in bodies.list.iter_mut() {
                if let Mode::Lie { .. } = b.mode {
                    b.pos[2] = rng.range(150, 220) * CELL;
                    b.vel = [rng.range(-20_000, 20_000), rng.range(-20_000, 20_000), 0];
                    b.mode = Mode::Fall { from_z: b.pos[2] };
                }
            }
        }
        sim.world.tick += 1;
    }
    // loads() alone (it runs at the end of every step): its share.
    let t0 = Instant::now();
    let reps = 20;
    for _ in 0..reps { std::hint::black_box(loads(&bodies.list, &sim.world)); }
    r.ns_loads = t0.elapsed().as_nanos() / reps;
    if hashing { format!("{:?}", bodies.list).hash(&mut h); r.hash = h.finish() }
    r
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let hashing = args.iter().any(|a| a == "hash");
    let quick = args.iter().any(|a| a == "quick");
    eprintln!("size_of::<Cell>() = {} B, size_of::<Body>() = {} B", std::mem::size_of::<Cell>(), std::mem::size_of::<Body>());
    if args.iter().any(|a| a == "parts") { parts(); return }
    if hashing {
        let mut all = 0u64;
        for scene in [Scene::Idle, Scene::Flat, Scene::Rough, Scene::Fall] {
            let n = if scene == Scene::Fall { 128 } else { 256 };
            let (w, _) = build(scene, n);
            let mut sim = Sim::new(w, Sky::NIGHT);
            let r = run(&mut sim, scene, 1000, 2000, 0, true);
            println!("{scene:?}: hash {:016x}  outcomes {}  world {:016x}  {:?}", r.hash, r.outcomes, sim.world.hash(), r.kinds);
            all ^= r.hash.rotate_left(scene as u32 * 13) ^ sim.world.hash();
        }
        println!("ALL {all:016x}");
        return;
    }
    let big: usize = args.iter().find_map(|a| a.strip_prefix("n=")).map_or(512, |v| v.parse().expect("n=<cells>"));
    let ticks: u64 = args.iter().find_map(|a| a.strip_prefix("ticks=")).map_or(1000, |v| v.parse().expect("ticks=<n>"));
    let counts: &[usize] = if quick { &[1000] } else { &[100, 1000, 5000] };
    println!("| scene | N | ticks | µs/body/tick (all) | µs/body/tick (no heat tick) | heat tick extra, µs/body | heat share | loads() µs/body | ms/tick | stand/walk/fall/other % |");
    println!("|---|---:|---:|---:|---:|---:|---:|---:|---:|---|");
    for scene in [Scene::Idle, Scene::Flat, Scene::Rough, Scene::Fall] {
        let n = if scene == Scene::Fall { 128 } else { big };
        let t0 = Instant::now();
        let (w, _) = build(scene, n);
        let mut sim = Sim::new(w, Sky::NIGHT);
        eprintln!("{scene:?}: world {}×{}×{} = {} cells, built in {:.1} s", sim.world.nx, sim.world.ny, sim.world.nz, sim.world.cells.len(), t0.elapsed().as_secs_f64());
        for &count in counts {
            let r = run(&mut sim, scene, count, ticks, 40, false);
            let per = |ns: u128, t: u64| ns as f64 / 1000.0 / t.max(1) as f64 / count as f64;
            let all = per(r.ns_all, r.ticks);
            let plain = per(r.ns_all - r.ns_heat, r.ticks - r.heat_ticks);
            let heat_tick = per(r.ns_heat, r.heat_ticks);
            let extra = heat_tick - plain;
            let share = (all - plain) / all * 100.0;
            let tot: usize = r.modes.iter().sum();
            let m = r.modes.map(|k| k * 100 / tot.max(1));
            println!("| {scene:?} | {count} | {ticks} | {all:.3} | {plain:.3} | {extra:.3} | {share:.1} % | {:.3} | {:.3} | {}/{}/{}/{} |",
                r.ns_loads as f64 / 1000.0 / count as f64, r.ns_all as f64 / 1e6 / r.ticks as f64, m[0], m[1], m[2], m[3]);
            eprintln!("  outcomes {:?}", r.kinds);
        }
    }
}

/// Manual profile: the pieces a walking tick is made of, each timed alone
/// over the same spread of inputs a walker sees.
fn parts() {
    use std::hint::black_box as bb;
    let (w, _) = build(Scene::Flat, 512);
    let mut rng = Rng(SEED);
    let k = 1 << 16;
    let cols: Vec<[i64; 2]> = (0..k).map(|_| [rng.range(4, 508), rng.range(4, 508)]).collect();
    let pts: Vec<[i64; 2]> = (0..k).map(|_| [rng.range(0, 51_200_000), rng.range(0, 51_200_000)]).collect();
    let time = |name: &str, f: &mut dyn FnMut(usize) -> i64| {
        let t0 = Instant::now();
        let mut acc = 0i64;
        for r in 0..20 { for i in 0..k { acc = acc.wrapping_add(f(i ^ r)) } }
        let ns = t0.elapsed().as_nanos() as f64 / (20 * k) as f64;
        bb(acc);
        println!("{name:<40} {ns:8.1} ns");
    };
    time("ground::solid (random column, z=3)", &mut |i| fv_body::ground::solid(&w, [cols[i % k][0], cols[i % k][1], 3]) as i64);
    time("ground::support (flat, found at d=0)", &mut |i| fv_body::ground::support(&w, cols[i % k][0], cols[i % k][1], 3, 4, 6).unwrap_or(0));
    time("ground::clear (17 cells)", &mut |i| fv_body::ground::clear(&w, cols[i % k][0], cols[i % k][1], 3, 17) as i64);
    time("walk::minetti_walk", &mut |i| fv_body::walk::minetti_walk((i % 900) as i64 - 450));
    time("walk::minetti_run", &mut |i| fv_body::walk::minetti_run((i % 900) as i64 - 450));
    time("walk::run_speed", &mut |i| fv_body::walk::run_speed(900_000 + (i % 7) as i64));
    time("walk::stride", &mut |i| fv_body::walk::stride(70_000 + (i % 1000) as i64, 900_000));
    time("walk::toward", &mut |i| fv_body::walk::toward(pts[i % k], pts[(i + 1) % k], 1000).1);
    time("units::isqrt (i128)", &mut |i| isqrt((pts[i % k][0] as i128) * 3000) as i64);
    let subs = w.subs.clone();
    time("subs.clone() (give_heat)", &mut |i| { let s = bb(&subs).clone(); s.len() as i64 + i as i64 });
    // A whole walking tick for one body, flat.
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut b = Body::new(0, Build::PERSON, 70 * KG, [10 * CELL, 10 * CELL, 4 * CELL], 1_000_000_000_000);
    let mut gx = 500 * CELL;
    let t0 = Instant::now();
    let reps = 2_000_000;
    for _ in 0..reps {
        if fv_body::walk::step(&mut b, &sim.world, [gx, 10 * CELL], mm_s(1_400)).is_some() { gx = if gx > 100 * CELL { 10 * CELL } else { 500 * CELL }; b.mode = Mode::Walk { goal: [gx, 10 * CELL], speed: mm_s(1_400) } }
    }
    println!("{:<40} {:8.1} ns", "walk::step (one body, hot cache)", t0.elapsed().as_nanos() as f64 / reps as f64);
    let _ = &mut sim;
}
