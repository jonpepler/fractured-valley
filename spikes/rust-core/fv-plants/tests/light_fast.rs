//! Plan A replayed ([`fv_plants::replay`]) against plan A itself.

use fv_core::substance::*;
use fv_core::world::World;
use fv_plants::calendar::{self, Beam};
use fv_plants::light::{self, scenes};
use fv_plants::replay::{self, Scatter};

fn cells_of(w: &World, sub: u8) -> Vec<[usize; 3]> {
    let mut v = Vec::new();
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx { if w.get(x, y, z).substance == sub { v.push([x, y, z]) } } } }
    v
}

#[test]
fn the_exact_replay_gives_plan_a_bit_for_bit() {
    let all = calendar::beams(172);
    let beams: Vec<Beam> = [0, all.len() / 2, all.len() - 1].iter().map(|&k| all[k]).collect();
    let scenes: [(&str, World, u8); 3] = [
        ("lone crown", scenes::lone_crown(24, 40, 300), LEAVES),
        ("grass under a crown", scenes::grass_under_crown(24, 40, 300), GRASS),
        ("north wall", scenes::north_wall(24, 24, 8), GRASS),
    ];
    for (name, w, sub) in scenes {
        let ps = cells_of(&w, sub);
        for start in [0u64, 5] {
            let mut w = w.clone();
            w.tick = start;
            let sim = fv_core::sim::Sim::new(w, fv_core::rad::Sky::afternoon());
            let a = light::engine_absorbed(&sim, &ps, &beams, 3);
            let b = replay::engine_absorbed_replay(&sim, &ps, &beams, 3, Scatter::Exact);
            assert!(a.iter().any(|&v| v > 0), "{name}: lit");
            let diff = a.iter().zip(&b).filter(|(x, y)| x != y).count();
            assert_eq!(diff, 0, "{name}, start {start}: {diff} of {} cells differ; first {:?}", a.len(), a.iter().zip(&b).find(|(x, y)| x != y));
        }
    }
}

/// p90 |rel. error| per cell over cells with ≥5 % of the brightest (the R2
/// gate, `examples/light_check.rs`), and the total's error.
fn gate(a: &[i64], r: &[i64]) -> (usize, f64, f64) {
    let top = r.iter().copied().max().unwrap_or(0) as f64;
    let mut e: Vec<f64> = a.iter().zip(r).filter(|(_, &y)| y > 0 && y as f64 >= top * 0.05).map(|(&x, &y)| ((x - y) as f64 / y as f64).abs()).collect();
    e.sort_by(|x, y| x.partial_cmp(y).unwrap());
    let (ta, tr): (i64, i64) = (a.iter().sum(), r.iter().sum());
    (e.len(), e[(e.len() - 1) * 9 / 10], (ta - tr) as f64 / tr as f64)
}

#[test]
fn the_default_replay_is_within_the_gate_of_plan_a() {
    let beams = calendar::beams(172);
    let scenes: [(&str, World); 3] = [
        ("open meadow", replay::scenes::meadow(24, 16)),
        ("forest edge", replay::scenes::edge(40, 48)),
        ("dense woodland", scenes::forest(32, 32, 64, 3, 7, 1000).0),
    ];
    for (name, w) in scenes {
        let sim = fv_core::sim::Sim::new(w, fv_core::rad::Sky::afternoon());
        for sub in [GRASS, LEAVES] {
            let ps = cells_of(&sim.world, sub);
            if ps.is_empty() { continue }
            // Many ticks: side beams start at random points each tick, and
            // plan A over 8 ticks is itself 11 to 25 % off.
            let a = replay::engine_absorbed_replay(&sim, &ps, &beams, 512, Scatter::Exact);
            let fast = replay::measure(&sim, &ps, &beams, 8, replay::Method::DEFAULT);
            let (n, p90, total) = gate(&fast, &a);
            eprintln!("{name}, {}: {n} cells gated, p90 {:.1} %, total {:+.2} %", if sub == GRASS { "grass" } else { "leaves" }, p90 * 100.0, total * 100.0);
            assert!(p90 <= 0.10, "{name}: p90 per-cell difference {p90}");
            assert!(total.abs() <= 0.02, "{name}: total difference {total}");
        }
    }
}

/// A lone crown with what the dry scenes lack: pools on the ground, wet
/// grass, mist and smoke in the air (the replay's water, drop and soot
/// paths), against plan A over all 14 beams and 8 ticks.
#[test]
fn the_exact_replay_gives_plan_a_bit_for_bit_in_mist_smoke_and_pools() {
    use fv_core::units::{grams, Mass};
    let mut w = scenes::lone_crown(24, 40, 300);
    for y in 0..w.ny { for x in 0..w.nx {
        let mut c = *w.get(x, y, 3);
        if (x + 2 * y) % 7 == 0 {
            // A pool where the grass was: open water, 3–10 cm deep.
            let mut p = *w.get(x, y, 10);
            p.water = grams(300 + 100 * ((x * y) % 8) as i64);
            w.set(x, y, 3, p);
        } else if (x + y) % 3 == 0 {
            c.water = Mass(c.water.0 * 2);
            w.set(x, y, 3, c);
        }
        for z in 28..32 { let mut a = *w.get(x, y, z); a.gas[Gas::Droplets as usize] = Mass(20_000 + 20_000 * (x % 5) as i64); w.set(x, y, z, a) }
        if x < 6 { for z in 6..12 { let mut a = *w.get(x, y, z); a.gas[Gas::Soot as usize] = Mass(20_000); w.set(x, y, z, a) } }
    }}
    let ps: Vec<[usize; 3]> = [GRASS, LEAVES, NONE].iter().flat_map(|&s| cells_of(&w, s).into_iter().filter(move |p| s != NONE || p[2] == 3)).collect();
    let sim = fv_core::sim::Sim::new(w, fv_core::rad::Sky::afternoon());
    assert!(ps.iter().any(|p| sim.world.get(p[0], p[1], p[2]).open_water()), "pools");
    let beams = calendar::beams(172);
    let a = light::engine_absorbed(&sim, &ps, &beams, 8);
    let b = replay::engine_absorbed_replay(&sim, &ps, &beams, 8, Scatter::Exact);
    assert!(a.iter().any(|&v| v > 0), "lit");
    assert!(ps.iter().zip(&a).any(|(p, &v)| v > 0 && sim.world.get(p[0], p[1], p[2]).open_water()), "lit pools");
    let diff = a.iter().zip(&b).filter(|(x, y)| x != y).count();
    assert_eq!(diff, 0, "{diff} of {} cells differ; first {:?}", a.len(), a.iter().zip(&b).find(|(x, y)| x != y));
}

/// The same in a big box (96 + 96 + 64 cells, so the engine's packets may
/// cross 512, not 200: `rad::packet_steps`), counted in the air too, where a
/// packet out of steps leaves its light. A replay that stopped at 200 left
/// light in mid-air that the engine carries on.
#[test]
fn the_exact_replay_gives_plan_a_bit_for_bit_in_a_big_box() {
    let w = scenes::lone_crown(96, 64, 300);
    assert!(fv_core::rad::packet_steps(&w) > fv_core::rad::MAX_STEPS);
    let ps: Vec<[usize; 3]> = [GRASS, LEAVES, NONE].iter().flat_map(|&s| cells_of(&w, s)).collect();
    let all = calendar::beams(172);
    let beams: Vec<Beam> = [0, all.len() / 2].iter().map(|&k| all[k]).collect();
    let sim = fv_core::sim::Sim::new(w, fv_core::rad::Sky::afternoon());
    let a = light::engine_absorbed(&sim, &ps, &beams, 4);
    let b = replay::engine_absorbed_replay(&sim, &ps, &beams, 4, Scatter::Exact);
    assert!(a.iter().any(|&v| v > 0), "lit");
    let diff = a.iter().zip(&b).filter(|(x, y)| x != y).count();
    assert_eq!(diff, 0, "{diff} of {} cells differ; first {:?}", a.len(), a.iter().zip(&b).find(|(x, y)| x != y));
}

/// The growth clock with the exact replay grows the same world, bit for
/// bit, as with plan A: grass light every 7 days and tree light every 10
/// (measured at the start of each step, before water is shared), over a
/// small meadow with an oak and a birch.
#[test]
fn the_growth_clock_grows_the_same_world_with_the_exact_replay_as_with_plan_a() {
    use fv_plants::flora::Flora;
    let run = |m: replay::Method| {
        let mut sim = fv_core::sim::Sim::new(replay::scenes::meadow(24, 32), fv_core::rad::Sky::afternoon());
        let mut f = Flora::new(&sim, 5, 130);
        f.light_method = m;
        f.light_every = 7;
        f.tree_light_every = 10;
        assert!(f.plant_tree(&mut sim, 7, 8, fv_plants::species::OAK).is_some(), "an oak");
        assert!(f.plant_tree(&mut sim, 16, 15, fv_plants::species::BIRCH).is_some(), "a birch");
        f.grow_days(&mut sim, 40);
        sim.sync();
        let mut trees = Vec::new();
        for t in &f.trees { t.encode(&mut trees) }
        (sim.world.hash(), f.columns.iter().map(|c| (c.par_j, c.live, c.roots)).collect::<Vec<_>>(), trees)
    };
    let (a, b) = (run(replay::Method::PlanA), run(replay::Method::Replay(Scatter::Exact)));
    assert!(a.1.iter().any(|c| c.0 > 0), "grass lit");
    assert_eq!(a.0, b.0, "world");
    assert_eq!(a.1, b.1, "grass columns");
    assert_eq!(a.2, b.2, "trees");
}
