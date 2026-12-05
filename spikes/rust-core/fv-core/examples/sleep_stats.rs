//! Sleeping bricks in the golden scenes: how many bricks (and cells) sleep
//! each tick, the time per tick with sleeping on and off (best of `REPS`
//! runs, default 3), and whether the two runs agree bit for bit; then the
//! bytes the world stores per cell.
//!
//!     cargo run --release -p fv-core --example sleep_stats [scene ...]
//!
//! Scenes: valley (seed 5, 32³, lit 40 ticks), tree-dead (48³, torch for 200
//! ticks), campfire (40×40×32), deep (48×48×32 on 1.6 m of rock, a grass
//! fire), valley-no-ore (the valley with its radioactive ore turned to
//! stone). `TICKS` sets the ticks (default: 40 for the valley, 200 else).
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{campfire, crib_and_tree, valley};
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::{GRASS, ORE, SOIL, STONE};
use fv_core::units::*;
use fv_core::world::{World, BRICK_CELLS};
use std::time::Instant;

fn heat(sim: &mut Sim, ticks: u64, points: &[[usize; 3]], energy: Energy) {
    for t in 0..ticks { for (i, p) in points.iter().enumerate() { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: p[0] as u16, y: p[1] as u16, z: p[2] as u16, energy } }) } }
}

/// A grass fire on deep ground: rock to 1.2 m, soil to 1.6 m, grass on top.
pub fn deep(n: usize, nz: usize) -> (World, [usize; 3]) {
    let mut w = World::new(n, n, nz, 7, celsius(18));
    let subs = w.subs.clone();
    let t = celsius(18);
    let (stone, soil, grass) = (Cell::solid_of(STONE, 1000, 2, t, &subs), Cell::solid_of(SOIL, 1000, 150, t, &subs), Cell::solid_of(GRASS, 1000, 200, t, &subs));
    for z in 0..16 { for y in 0..n { for x in 0..n { w.set(x, y, z, if z < 12 { stone } else { soil }) } } }
    for y in 0..n { for x in 0..n { w.set(x, y, 16, grass) } }
    (w, [n / 2, n / 2, 16])
}

fn scene(name: &str) -> (Sim, u64) {
    match name {
        "valley" | "valley-no-ore" => {
            let mut v = valley(5, 32, 32, 60);
            if name == "valley-no-ore" {
                let subs = v.world.subs.clone();
                let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
                for i in 0..v.world.cells.len() { if v.world.cells[i].substance == ORE { v.world.cells[i] = Cell { bonds: v.world.cells[i].bonds, ..stone } } }
            }
            let (cx, cy) = (v.crib.0.min(28), v.crib.1.min(28));
            let gz = v.ground_at(cx, cy) + 1;
            let mut sim = Sim::new(v.world, Sky::afternoon());
            heat(&mut sim, 40, &[[cx, cy, gz]], joules(250));
            (sim, 40)
        }
        "tree-dead" => {
            let (w, torch) = crib_and_tree(4, 48, 48, true);
            let mut sim = Sim::new(w, Sky::afternoon());
            let points: Vec<[usize; 3]> = torch.iter().enumerate().filter(|(i, _)| i % 3 == 0).map(|(_, p)| *p).collect();
            heat(&mut sim, 200, &points, joules(500));
            (sim, 200)
        }
        "campfire" => {
            let s = campfire(40, 32);
            let mut sim = Sim::new(s.world, Sky::afternoon());
            let points: Vec<[usize; 3]> = s.torch.iter().map(|p| [p.0, p.1, p.2]).collect();
            heat(&mut sim, 100, &points, joules(250));
            (sim, 200)
        }
        "deep" => {
            let (w, p) = deep(48, 32);
            let mut sim = Sim::new(w, Sky::afternoon());
            heat(&mut sim, 40, &[p], joules(250));
            (sim, 200)
        }
        s => panic!("unknown scene {s}"),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let names: Vec<&str> = if args.is_empty() { vec!["valley", "tree-dead", "campfire", "deep", "valley-no-ore"] } else { args.iter().map(|s| s.as_str()).collect() };
    let reps: usize = std::env::var("REPS").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    for name in names {
        let ticks = std::env::var("TICKS").ok().and_then(|v| v.parse().ok()).unwrap_or(scene(name).1);
        // Sleeping on and off, tick by tick: the same bits, and how many sleep.
        let (mut on, _) = scene(name);
        let (mut off, _) = scene(name);
        off.world.sleep.enabled = false;
        let bricks = on.world.bricks();
        let (mut asleep_sum, mut asleep_max, mut first_asleep) = (0usize, 0usize, None);
        for t in 1..=ticks {
            on.step();
            off.step();
            assert_eq!(on.hash(), off.hash(), "{name}: tick {t} differs with sleeping on");
            let a = on.world.sleep.asleep;
            asleep_sum += a;
            asleep_max = asleep_max.max(a);
            if a > 0 && first_asleep.is_none() { first_asleep = Some(t) }
        }
        assert_eq!((on.energy_gap(), on.mass_gap(), on.world.first_impossible()), (0, 0, None));
        println!("{name}: {ticks} ticks, {bricks} bricks; asleep: mean {:.1} bricks ({:.1} % of cells), most {asleep_max} ({:.1} %), first at tick {first_asleep:?}; same bits every tick",
            asleep_sum as f64 / ticks as f64, asleep_sum as f64 * 100.0 / (ticks as f64 * bricks as f64), asleep_max as f64 * 100.0 / bricks as f64);
        // Time per tick, best of `reps` whole runs.
        let time = |sleep: bool| -> f64 {
            (0..reps).map(|_| {
                let (mut s, _) = scene(name);
                s.world.sleep.enabled = sleep;
                let t0 = Instant::now();
                for _ in 0..ticks { s.step() }
                t0.elapsed().as_secs_f64() * 1000.0 / ticks as f64
            }).fold(f64::MAX, f64::min)
        };
        let (t_on, t_off) = (time(true), time(false));
        println!("{name}: ms/tick sleeping {t_on:.2}, all awake {t_off:.2} ({:+.1} %)", (t_on / t_off - 1.0) * 100.0);
        // Bytes stored per cell.
        let w = &on.world;
        let cells = w.cells.len();
        let cell = std::mem::size_of::<Cell>();
        let s = &w.sleep;
        let per_brick_index = std::mem::size_of::<[i32; 3]>() + std::mem::size_of::<[u32; 26]>() + std::mem::size_of::<u32>();
        let per_brick_flags = 5 * std::mem::size_of::<bool>() + std::mem::size_of::<[u64; 8]>();
        let tally = std::mem::size_of::<fv_core::world::Tally>();
        let bytes = 2 * cells * cell + w.bricks() * (tally + per_brick_index + per_brick_flags);
        let _ = s;
        println!("{name}: stored per cell {:.1} B (cells {cell} + next {cell} + tally {:.2} + index {:.3} + flags {:.3})",
            bytes as f64 / cells as f64, tally as f64 / BRICK_CELLS as f64, per_brick_index as f64 / BRICK_CELLS as f64, per_brick_flags as f64 / BRICK_CELLS as f64);
    }
}
