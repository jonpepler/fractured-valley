//! The GPU diffusion phase, put in the sim in place of the CPU's, gives the
//! same world every tick: the same hash and exact books. Fails where
//! there's no GPU adapter at all (ci/gpu/need.rs); on a machine without a
//! GPU, Mesa's lavapipe will do:
//! `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo test --release -p fv-gpu`
#[path = "../../../../ci/gpu/need.rs"] mod need_gpu;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{campfire, valley};
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::units::*;
use fv_gpu::GpuDiffusion;
use std::sync::{Arc, Mutex};


fn compare(make: impl Fn() -> Sim, ticks: usize, burning: bool) {
    let mut cpu = make();
    let mut gpu = make();
    let g = match need_gpu::need(GpuDiffusion::new(&gpu.world)) {
        Some(g) => Arc::new(Mutex::new(g)),
        None => return,
    };
    gpu.diffuse_hook = Some(Box::new(move |w, flow| g.lock().unwrap().diffuse(w, flow)));
    for t in 0..ticks {
        cpu.step();
        gpu.step();
        assert_eq!(cpu.hash(), gpu.hash(), "tick {t}: the GPU's world differs");
        assert_eq!(cpu.world.tallies, gpu.world.tallies, "tick {t}: the edge tallies differ");
        assert_eq!((gpu.energy_gap(), gpu.mass_gap()), (0, 0), "tick {t}: books");
        assert_eq!(gpu.first_impossible(), None);
    }
    // The flame paths (contact, lean, pressure) were exercised.
    if burning { assert!(gpu.world.cells.iter().any(|c| c.lit), "nothing burnt") }
}

#[test]
fn a_campfire_burns_the_same_on_the_gpu() {
    compare(|| {
        let f = campfire(24, 16);
        let mut sim = Sim::new(f.world, Sky::afternoon());
        for t in 0..30 { for (i, &(x, y, z)) in f.torch.iter().enumerate() { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(2_000) } }) } }
        sim
    }, 60, true);
}

#[test]
fn a_lit_valley_is_the_same_on_the_gpu() {
    compare(|| {
        let v = valley(7, 32, 32, 60);
        let (cx, cy) = (v.crib.0.min(28), v.crib.1.min(28));
        let gz = v.ground_at(cx, cy) as u16 + 1;
        let mut sim = Sim::new(v.world, Sky::afternoon());
        for t in 0..40 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: cx as u16, y: cy as u16, z: gz, energy: joules(250) } }) }
        sim
    }, 60, false);
}

/// The same on the brick pool, with the bricks in a shuffled slot order
/// (or, with `own_slots`, in the slots fv-core's own pool keeps them in).
fn compare_pool(make: impl Fn() -> Sim, ticks: usize, mode: fv_gpu::pool::Mode, compact: bool, own_slots: bool) {
    let mut cpu = make();
    let mut gpu = make();
    let n = gpu.world.bricks();
    let slot_of = if own_slots { gpu.world.index.keys.iter().map(|&k| gpu.world.index.slot(k).unwrap()).collect() } else { fv_gpu::pool::shuffled(n, 99) };
    let g = match need_gpu::need(fv_gpu::pool::PoolDiffusion::with_mode(&gpu.world, slot_of, mode, compact)) {
        Some(g) => Arc::new(Mutex::new(g)),
        None => return,
    };
    gpu.diffuse_hook = Some(Box::new(move |w, flow| g.lock().unwrap().diffuse(w, flow)));
    for t in 0..ticks {
        cpu.step();
        gpu.step();
        assert_eq!(cpu.hash(), gpu.hash(), "tick {t}: the pool's world differs");
        assert_eq!(cpu.world.tallies, gpu.world.tallies, "tick {t}: the edge tallies differ");
        assert_eq!((gpu.energy_gap(), gpu.mass_gap()), (0, 0), "tick {t}: books");
    }
    assert!(gpu.world.cells.iter().any(|c| c.lit), "nothing burnt");
}

fn burning_campfire() -> Sim {
    let f = campfire(24, 16);
    let mut sim = Sim::new(f.world, Sky::afternoon());
    for t in 0..30 { for (i, &(x, y, z)) in f.torch.iter().enumerate() { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(2_000) } }) } }
    sim
}

#[test]
fn a_campfire_burns_the_same_on_a_shuffled_brick_pool() { compare_pool(burning_campfire, 60, fv_gpu::pool::Mode::Workgroup, false, false) }

#[test]
fn a_campfire_burns_the_same_on_a_pool_in_the_worlds_own_slots() { compare_pool(burning_campfire, 60, fv_gpu::pool::Mode::Workgroup, false, true) }

#[test]
fn a_campfire_burns_the_same_on_a_pool_with_a_face_scratch_and_compact_cells() { compare_pool(burning_campfire, 60, fv_gpu::pool::Mode::Scratch, true, false) }

/// Diffusion and carrying both on the GPU, the state staying there between
/// the two: every tick the same as the CPU's.
fn compare_resident(make: impl Fn() -> Sim, ticks: usize, burning: bool) {
    let mut cpu = make();
    let mut gpu = make();
    let n = gpu.world.bricks();
    let g = match need_gpu::need(fv_gpu::pool::PoolDiffusion::with_mode(&gpu.world, fv_gpu::pool::shuffled(n, 5), fv_gpu::pool::Mode::Scratch, true)) {
        Some(g) => Arc::new(Mutex::new(g)),
        None => return,
    };
    let g2 = g.clone();
    gpu.diffuse_hook = Some(Box::new(move |w, flow| g.lock().unwrap().diffuse(w, flow)));
    gpu.advect_hook = Some(Box::new(move |w, flow, steps| g2.lock().unwrap().advect(w, flow, steps)));
    let mut moving = false;
    for t in 0..ticks {
        cpu.step();
        gpu.step();
        moving |= cpu.flow.max_speed() > 0;
        assert_eq!(cpu.hash(), gpu.hash(), "tick {t}: the world differs (diffusion and carrying on the GPU)");
        assert_eq!(cpu.world.tallies, gpu.world.tallies, "tick {t}: the edge tallies differ");
        assert_eq!((gpu.energy_gap(), gpu.mass_gap()), (0, 0), "tick {t}: books");
    }
    assert!(moving, "the air never moved, so carrying wasn't tested");
    if burning { assert!(gpu.world.cells.iter().any(|c| c.lit), "nothing burnt") }
}

#[test]
fn a_campfire_burns_the_same_with_diffusion_and_carrying_on_the_gpu() { compare_resident(burning_campfire, 60, true) }

#[test]
fn a_lit_valley_with_wind_is_the_same_with_carrying_on_the_gpu() {
    compare_resident(|| {
        let v = valley(7, 32, 32, 60);
        let (cx, cy) = (v.crib.0.min(28), v.crib.1.min(28));
        let gz = v.ground_at(cx, cy) as u16 + 1;
        let mut sim = Sim::new(v.world, Sky::afternoon());
        sim.flow.wind = [600, -250];
        for t in 0..40 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: cx as u16, y: cy as u16, z: gz, energy: joules(250) } }) }
        sim
    }, 40, false);
}

/// Diffusion, carrying and reaction all on the GPU, the state staying there
/// from one to the next: every tick the same as the CPU's.
fn compare_three(make: impl Fn() -> Sim, ticks: usize) { compare_three_on(make, ticks, true) }

fn compare_three_on(make: impl Fn() -> Sim, ticks: usize, burning: bool) { compare_phases(make, ticks, burning, false) }

/// Diffusion, the flow, carrying and reaction on the GPU (`with_flow`), or the three without the flow.
fn compare_phases(make: impl Fn() -> Sim, ticks: usize, burning: bool, with_flow: bool) { compare_phases_lazy(make, ticks, burning, with_flow, false) }

/// `lazy`: the state comes back only after the reaction (the four phases' hooks must all be set).
fn compare_phases_lazy(make: impl Fn() -> Sim, ticks: usize, burning: bool, with_flow: bool, lazy: bool) {
    let mut cpu = make();
    let mut gpu = make();
    let n = gpu.world.bricks();
    let g = match need_gpu::need(fv_gpu::pool::PoolDiffusion::with_mode(&gpu.world, fv_gpu::pool::shuffled(n, 11), fv_gpu::pool::Mode::Scratch, true)) {
        Some(mut g) => { g.lazy = lazy; Arc::new(Mutex::new(g)) },
        None => return,
    };
    let (g2, g3, g4) = (g.clone(), g.clone(), g.clone());
    if with_flow { gpu.flow_hook = Some(Box::new(move |w, flow| g4.lock().unwrap().flow_step(w, flow))) }
    gpu.diffuse_hook = Some(Box::new(move |w, flow| g.lock().unwrap().diffuse(w, flow)));
    gpu.advect_hook = Some(Box::new(move |w, flow, steps| g2.lock().unwrap().advect(w, flow, steps)));
    gpu.react_hook = Some(Box::new(move |w, flow| g3.lock().unwrap().react(w, flow)));
    for t in 0..ticks {
        cpu.step();
        gpu.step();
        if cpu.hash() != gpu.hash() {
            let i = (0..cpu.world.cells.len()).find(|&i| cpu.world.cells[i] != gpu.world.cells[i]).unwrap();
            panic!("tick {t}: cell {i} differs\n cpu {:?}\n gpu {:?}", cpu.world.cells[i], gpu.world.cells[i]);
        }
        assert_eq!(cpu.flow, gpu.flow, "tick {t}: the flow differs");
        assert_eq!(cpu.world.tallies, gpu.world.tallies, "tick {t}: the edge tallies differ");
        assert_eq!((gpu.energy_gap(), gpu.mass_gap()), (0, 0), "tick {t}: books");
    }
    if burning { assert!(gpu.world.cells.iter().any(|c| c.lit), "nothing burnt") }
}

#[test]
fn a_campfire_burns_the_same_with_three_phases_on_the_gpu() { compare_three(burning_campfire, 60) }

/// A puddle on humid stone in sun and wind (open water: evaporation by the
/// wind over it, its own heat exchange), all three phases on the GPU.
fn puddle_in_wind() -> Sim {
    use fv_core::cell::Cell;
    use fv_core::substance::*;
    use fv_core::world::World;
    let air = celsius(20);
    let mut w = World::new(16, 16, 16, 9, air);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, air, &subs);
    for z in 0..4 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, stone) } } }
    let humid = |c: &mut Cell| {
        let ml = c.gas_volume_ml(&subs);
        if ml <= 0 || c.gas_mass().0 == 0 { return }
        c.gas[Gas::Vapour as usize] = Mass(fv_core::tables::tables().saturated_at(air) * 85 / 100 * ml / CELL_VOLUME_ML);
        c.set_temperature(air, &subs);
    };
    for c in w.cells.iter_mut() { if c.substance == NONE { humid(c) } }
    let mut wet = Cell::puddle(5, air, &subs);
    humid(&mut wet);
    for y in 6..10 { for x in 6..10 { w.set(x, y, 4, wet) } }
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.flow.wind_mean = [1_500, 400];
    sim
}

#[test]
fn a_puddle_in_wind_dries_the_same_with_three_phases_on_the_gpu() { compare_three_on(puddle_in_wind, 60, false) }

#[test]
fn a_lit_valley_is_the_same_with_three_phases_on_the_gpu() {
    compare_three_on(|| {
        let v = valley(7, 32, 32, 60);
        let (cx, cy) = (v.crib.0.min(28), v.crib.1.min(28));
        let gz = v.ground_at(cx, cy) as u16 + 1;
        let mut sim = Sim::new(v.world, Sky::afternoon());
        for t in 0..40 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: cx as u16, y: cy as u16, z: gz, energy: joules(250) } }) }
        sim
    }, 60, false);
}

/// A campfire with body fat over it: the one substance that takes oxygen,
/// and gives heat, as it turns to gas (`Substance::vapour_burn`).
fn burning_fat() -> Sim {
    let f = campfire(24, 16);
    let mut w = f.world;
    fv_rot::subs::add_local(&mut w.subs);
    let id = fv_rot::subs::fat_id(&w.subs).unwrap();
    let mut c = Cell::solid_of(id, 1000, 150, celsius(15), &w.subs);
    let (cx, cy, _) = f.fire;
    for (i, (x, y)) in [(1, 1), (2, 1), (1, 2), (2, 2)].into_iter().enumerate() {
        // Already hot, each differently, so they burn from the first tick.
        c.set_temperature(celsius(350 + 150 * i as i64), &w.subs);
        w.set(cx + x, cy + y, 6, c);
    }
    let mut sim = Sim::new(w, Sky::afternoon());
    for t in 0..30 { for (i, &(x, y, z)) in f.torch.iter().enumerate() { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(2_000) } }) } }
    sim
}

#[test]
fn burning_fat_is_the_same_on_the_gpu() {
    let mut sim = burning_fat();
    let id = fv_rot::subs::fat_id(&sim.world.subs).unwrap();
    let fat = |s: &Sim| s.world.cells.iter().filter(|c| c.substance == id).map(|c| c.solid[0].0).sum::<i64>();
    let before = fat(&sim);
    for _ in 0..60 { sim.step() }
    assert!(before - fat(&sim) > 100_000, "the fat didn't burn: {} µg", before - fat(&sim));
    compare_phases(burning_fat, 60, true, true)
}

/// The reaction alone, with hot fat at a brick's face, and with every list
/// of the bricks that hold it, right or out of date: the same cells.
#[test]
fn fat_at_a_brick_face_and_a_list_out_of_date_burn_the_same_on_the_gpu() {
    let make = |listed: Vec<usize>| {
        let mut w = fv_core::world::World::new(24, 16, 8, 1, celsius(20));
        fv_rot::subs::add_local(&mut w.subs);
        let mut c = Cell::solid_of(fv_rot::subs::fat_id(&w.subs).unwrap(), 1000, 150, celsius(20), &w.subs);
        for (x, y, t) in [(8, 4, 700), (15, 7, 500), (20, 4, 900)] { c.set_temperature(celsius(t), &w.subs); w.set(x, y, 4, c) }
        w.fat_bricks = listed;
        w
    };
    let whole = fv_core::chem::bricks_with_fat(&make(vec![]));
    assert_eq!(whole, [1, 2]);
    let still = fv_core::transport::Still;
    let w = make(vec![]);
    let mut g = match need_gpu::need(fv_gpu::pool::PoolDiffusion::with_mode(&w, fv_gpu::pool::shuffled(w.bricks(), 7), fv_gpu::pool::Mode::Scratch, true)) {
        Some(g) => g,
        None => return,
    };
    for listed in [whole, vec![], vec![0], vec![1], vec![2], vec![5]] {
        let mut cpu = make(listed.clone());
        let mut gpu = cpu.clone();
        let start = cpu.cells.clone();
        for t in 0..10 {
            fv_core::chem::react_in(&mut cpu, &still);
            g.react(&mut gpu, &still);
            assert!(cpu.cells == gpu.cells, "listed {listed:?}: reaction {t} differs");
        }
        let burnt = cpu.cells.iter().zip(&start).filter(|(a, b)| a.solid[0] < b.solid[0]).count();
        assert_eq!(burnt > 0, !listed.is_empty(), "listed {listed:?}: {burnt} cells of fat burnt");
    }
}

#[test]
fn a_campfire_burns_the_same_with_the_flow_on_the_gpu_too() { compare_phases(burning_campfire, 60, true, true) }

#[test]
fn a_windy_puddle_is_the_same_with_the_flow_on_the_gpu_too() { compare_phases(puddle_in_wind, 40, false, true) }

/// The GPU's flame-reach fill reaches exactly the cells the CPU's does, with the same eddy size, every
/// tick of a burning campfire (and some do get reached).
#[test]
fn the_flame_reach_fill_is_the_same_on_the_gpu() {
    let mut sim = burning_campfire();
    let n = sim.world.bricks();
    let mut g = match need_gpu::need(fv_gpu::pool::PoolDiffusion::with_mode(&sim.world, fv_gpu::pool::shuffled(n, 13), fv_gpu::pool::Mode::Scratch, true)) {
        Some(g) => g,
        None => return,
    };
    let mut reached = 0;
    for t in 0..60 {
        sim.step();
        let cpu = fv_core::chem::flame_reach(&sim.world);
        assert_eq!(g.flame_reach(&sim.world), cpu, "tick {t}: flame reach differs");
        reached += cpu.iter().filter(|&&r| r > 0).count();
    }
    assert!(reached > 0, "no flame reached any gas");
}

#[test]
fn a_campfire_burns_the_same_with_the_state_read_back_once_a_tick() { compare_phases_lazy(burning_campfire, 60, true, true, true) }

/// Each brick's hash worked out on the GPU equals World::brick_hash, after
/// the reaction of every tick of a burning campfire (shuffled slots).
#[test]
fn brick_hashes_are_the_same_on_the_gpu() { brick_hashes(burning_campfire()) }

/// Ice is in them, where there is some.
#[test]
fn brick_hashes_of_a_frozen_puddle_are_the_same_on_the_gpu() {
    use fv_core::substance::*;
    let mut w = fv_core::world::World::new(16, 16, 8, 9, celsius(-10));
    let subs = w.subs.clone();
    for y in 0..16 { for x in 0..16 { w.set(x, y, 0, Cell::solid_of(STONE, 1000, 0, celsius(-15), &subs)) } }
    for y in 0..8 { for x in 0..8 { w.set(x, y, 1, Cell::puddle_um(200, celsius(-1), &subs)) } }
    brick_hashes(Sim::new(w, Sky::NIGHT));
}

fn brick_hashes(mut sim: Sim) {
    let n = sim.world.bricks();
    let g = match need_gpu::need(fv_gpu::pool::PoolDiffusion::with_mode(&sim.world, fv_gpu::pool::shuffled(n, 17), fv_gpu::pool::Mode::Scratch, true)) {
        Some(g) => Arc::new(Mutex::new(g)),
        None => return,
    };
    let checked = Arc::new(Mutex::new(0usize));
    let (g2, c2) = (g.clone(), checked.clone());
    sim.react_hook = Some(Box::new(move |w, flow| {
        let mut p = g2.lock().unwrap();
        p.react(w, flow);
        let gpu = p.brick_hashes(w);
        let cpu: Vec<u64> = (0..w.bricks()).map(|b| w.brick_hash(b)).collect();
        assert_eq!(gpu, cpu, "tick {}: brick hashes differ", w.tick);
        *c2.lock().unwrap() += 1;
    }));
    for _ in 0..30 { sim.step() }
    assert_eq!(*checked.lock().unwrap(), 30);
}

/// A 50 kW gas burner (as examples/burner.rs): a fire big enough that its
/// flame patch's D* is more than a cell, so the eddy sizes come from the
/// patch's own release.
fn burner_50kw() -> Sim {
    let (w, cells) = fv_core::scene::burner(24, 24);
    let mut sim = Sim::new(w, Sky::NIGHT);
    sim.flow.wind_mean = [0, 0];
    let per = (50e3 / ((16.0 - 0.58 * 2.257) * 1e6) * 0.05 * 1e9 / cells.len() as f64).round() as i64;
    let mut seq = 0;
    for t in 0..200 { for &(x, y, z) in &cells {
        seq += 1;
        sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Gas { x: x as u16, y: y as u16, z: z as u16, mass: Mass(per) } });
        if t < 40 { seq += 1; sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(200) } }) }
    }}
    sim
}

/// The burner's eddy sizes (per cell, from its patch's D* and the flame's
/// thickness) are the same on the GPU, and some are bigger than a cell.
#[test]
fn a_burners_flame_eddies_are_the_same_on_the_gpu() {
    let mut sim = burner_50kw();
    let n = sim.world.bricks();
    let mut g = match need_gpu::need(fv_gpu::pool::PoolDiffusion::with_mode(&sim.world, fv_gpu::pool::shuffled(n, 19), fv_gpu::pool::Mode::Scratch, true)) {
        Some(g) => g,
        None => return,
    };
    let mut big = 0;
    for t in 0..80 {
        sim.step();
        let cpu = fv_core::chem::flame_reach(&sim.world);
        assert_eq!(g.flame_reach(&sim.world), cpu, "tick {t}: eddy sizes differ");
        big += cpu.iter().filter(|&&r| r as i64 > fv_core::substance::CELL_MM).count();
    }
    assert!(big > 0, "no patch's eddies were bigger than a cell");
}

#[test]
fn a_burner_is_the_same_with_four_phases_on_the_gpu() { compare_phases_lazy(burner_50kw, 80, true, true, true) }

/// Runs `ticks` whole ticks of `scene` with diffusion, the flow, carrying and
/// the reaction on the GPU in one submit a tick, against the CPU: world
/// hash, flow, sim hash and books every tick. Every tick must hold in one
/// submit (no fill needing more than TICK_ROUNDS rounds). Returns the most
/// carrying sub-steps any tick used.
fn compare_ticks(scene: fn() -> Sim, ticks: u64) -> u32 { compare_ticks_with(scene, ticks, fv_gpu::pool::TICK_ROUNDS) }

fn compare_ticks_with(scene: fn() -> Sim, ticks: u64, rounds: u32) -> u32 {
    let (mut a, mut b) = (scene(), scene());
    let n = b.world.bricks();
    let g = match need_gpu::need(fv_gpu::pool::PoolDiffusion::with_mode(&b.world, fv_gpu::pool::shuffled(n, 23), fv_gpu::pool::Mode::Scratch, true)) {
        Some(mut g) => { g.tick_rounds = rounds; Arc::new(Mutex::new(g)) },
        None => return 0,
    };
    let log = Arc::new(Mutex::new((0u64, 0u32)));
    let (g2, l2) = (g.clone(), log.clone());
    b.tick_hook = Some(Box::new(move |w, flow, max| {
        let mut p = g2.lock().unwrap();
        let held = p.tick(w, flow, max);
        let mut l = l2.lock().unwrap();
        if held { l.0 += 1 }
        l.1 = l.1.max(p.last_steps);
    }));
    for t in 0..ticks {
        a.step();
        b.step();
        assert_eq!(a.world.hash(), b.world.hash(), "tick {t}: world differs");
        assert!(a.flow == b.flow, "tick {t}: flow differs");
        assert_eq!(a.hash(), b.hash(), "tick {t}: sim hash differs");
        assert_eq!((b.energy_gap(), b.mass_gap()), (0, 0), "tick {t}: books");
    }
    let (held, steps) = *log.lock().unwrap();
    if rounds == fv_gpu::pool::TICK_ROUNDS { assert_eq!(held, ticks, "ticks that held in one submit") }
    else if !need_gpu::optional() { assert!(held < ticks, "with {rounds} round(s) a fill should overrun") }
    steps
}

/// With a single round per fill, a spreading flame overruns it: those ticks
/// are run again phase by phase, and the results are still exact.
#[test]
fn a_tick_whose_flame_reach_overruns_is_run_again_exactly() { compare_ticks_with(burning_campfire, 30, 1); }

/// As above while the wind ramps up (`Flow::tick_wind`): a tick run again
/// moves the ramp one step, as the CPU does, not two.
#[test]
fn a_tick_run_again_while_the_wind_rises_ramps_it_once() {
    compare_ticks_with(|| { let mut sim = burning_campfire(); sim.flow.wind_now = Some([0, 0]); sim.flow.wind_mean = [3_000, 0]; sim }, 30, 1);
}

#[test]
fn a_campfire_burns_the_same_with_one_submit_a_tick() { compare_ticks(burning_campfire, 60); }

#[test]
fn a_burner_is_the_same_with_one_submit_a_tick() { compare_ticks(burner_50kw, 80); }

#[test]
fn a_lit_valley_in_wind_is_the_same_with_one_submit_a_tick() {
    let steps = compare_ticks(lit_valley_in_wind, 40);
    if !need_gpu::optional() { assert!(steps >= 2, "the wind should need two carrying sub-steps or more: {steps}") }
}

/// The lit valley in a strong wind (wind_mean, so the flow keeps it).
fn lit_valley_in_wind() -> Sim {
    let v = valley(7, 32, 32, 60);
    let (cx, cy) = (v.crib.0.min(28), v.crib.1.min(28));
    let gz = v.ground_at(cx, cy) as u16 + 1;
    let mut sim = Sim::new(v.world, Sky::afternoon());
    sim.flow.wind_mean = [1600, -700];
    for t in 0..40 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: cx as u16, y: cy as u16, z: gz, energy: joules(250) } }) }
    sim
}

/// Somebody stands in and round `sim`'s fire (`Cell::filled`): every cell of
/// the columns through and beside its middle that holds no solid block is
/// filled, by 1 to 15 sixteenths, its gas left as it was.
fn stood_in(mut sim: Sim) -> Sim {
    let w = &mut sim.world;
    let (cx, cy) = (w.nx / 2, w.ny / 2);
    let mut n = 0u8;
    for z in 0..w.nz { for y in cy - 3..cy + 3 { for x in cx - 3..cx + 3 {
        if (x + y + z) % 3 == 0 || !w.get(x, y, z).permeable(&w.subs) { continue }
        n = n % 15 + 1;
        w.fill([x, y, z], n);
    } } }
    assert!(w.filled().len() > 60);
    sim
}

#[test]
fn a_fire_somebody_stands_in_burns_the_same_on_the_gpu() {
    compare(|| stood_in(burning_campfire()), 40, true);
    compare_phases_lazy(|| stood_in(burning_campfire()), 50, true, true, true);
}

#[test]
fn a_fire_somebody_stands_in_burns_the_same_with_one_submit_a_tick() { compare_ticks(|| stood_in(burning_campfire()), 50); }

#[test]
fn a_windy_puddle_somebody_stands_in_is_the_same_on_the_gpu() { compare_phases(|| stood_in(puddle_in_wind()), 40, false, true) }

/// Wet leaves buried at 99 °C in the ground scene: mist forms and clears in
/// their pores, each step held short of equilibrium (chem.rs `largest`,
/// WO31 bug 13), the same on the GPU.
#[test]
fn mist_in_wet_leaves_near_boiling_is_the_same_on_the_gpu() {
    use fv_core::cell::Cell;
    use fv_core::substance::*;
    use fv_core::world::World;
    compare_three_on(|| {
        let (nx, ny, nz) = (8, 16, 8);
        let mut w = World::new(nx, ny, nz, 1, celsius(15));
        let subs = w.subs.clone();
        let t = celsius(15);
        let (stone, soil, grass) = (Cell::solid_of(STONE, 1000, 2, t, &subs), Cell::solid_of(SOIL, 1000, 150, t, &subs), Cell::solid_of(GRASS, 1000, 900, t, &subs));
        for y in 0..ny { for x in 0..nx {
            for z in 0..4 { w.set(x, y, z, if z < 2 { stone } else { soil }) }
            w.set(x, y, 4, grass);
        }}
        for y in 8..12 { for x in 1..4 { w.set(x, y, 2, Cell::solid_of(LEAVES, 1000, 1_400, celsius(99), &subs)) } }
        fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
        Sim::new(w, Sky::afternoon())
    }, 70, false);
}

/// A wet 66 mg tuft in a sealed 49 °C pocket: evaporation held short of
/// equilibrium at the surface temperature it leaves (chem.rs `largest`,
/// WO31 bug 14), the same on the GPU.
#[test]
fn a_wet_tuft_drying_in_a_hot_pocket_is_the_same_on_the_gpu() {
    use fv_core::cell::Cell;
    use fv_core::substance::*;
    use fv_core::world::World;
    compare_three_on(|| {
        let t = celsius(15);
        let mut w = World::new(8, 8, 8, 1, t);
        let subs = w.subs.clone();
        for y in 0..8 { for x in 0..8 { for z in 0..4 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 150, t, &subs)) } } }
        let hot = Temperature(celsius(49).0 + 100);
        let mut c = Cell::air(hot, &subs);
        c.substance = GRASS;
        c.solid = [Mass(50142), Mass(13191), Mass(2652)];
        c.water = Mass(27892);
        c.set_temperature(hot, &subs);
        w.set(3, 3, 3, c);
        Sim::new(w, Sky::afternoon())
    }, 30, false);
}

/// A living lawn (stomata holding its water back), a wet one (rain on the
/// blades beyond the tissue's water) and cured grass, in the afternoon sun
/// and then at night: the stomata's conductance follows the sky, and the
/// GPU's substance table must follow it too.
fn lawn_day_and_night() -> Sim {
    use fv_core::cell::Cell;
    use fv_core::substance::{GRASS, SOIL};
    use fv_core::world::World;
    let n = 8;
    let mut w = World::new(n, n, 12, 11, celsius(18));
    let subs = w.subs.clone();
    let t = celsius(18);
    for y in 0..n { for x in 0..n {
        for z in 0..5 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 200, t, &subs)) }
        let moisture = match x % 3 { 0 => 1_200, 1 => 2_000, _ => 150 };
        w.set(x, y, 5, Cell { living: moisture > 150, ..Cell::solid_of(GRASS, 400, moisture, t, &subs) });
    }}
    Sim::new(w, Sky::afternoon())
}

/// Steps both sims `ticks` ticks, switching both to night halfway.
fn day_then_night(a: &mut Sim, b: &mut Sim, ticks: usize, mut check: impl FnMut(usize, &Sim, &Sim)) {
    for t in 0..ticks {
        if t == ticks / 2 { a.sky = Sky::NIGHT; b.sky = Sky::NIGHT }
        a.step();
        b.step();
        check(t, a, b);
    }
}

#[test]
fn a_living_lawn_transpires_the_same_by_day_and_night_with_three_phases_on_the_gpu() {
    let (mut cpu, mut gpu) = (lawn_day_and_night(), lawn_day_and_night());
    let n = gpu.world.bricks();
    let g = match need_gpu::need(fv_gpu::pool::PoolDiffusion::with_mode(&gpu.world, fv_gpu::pool::shuffled(n, 11), fv_gpu::pool::Mode::Scratch, true)) {
        Some(g) => Arc::new(Mutex::new(g)),
        None => return,
    };
    let (g2, g3) = (g.clone(), g.clone());
    gpu.diffuse_hook = Some(Box::new(move |w, flow| g.lock().unwrap().diffuse(w, flow)));
    gpu.advect_hook = Some(Box::new(move |w, flow, steps| g2.lock().unwrap().advect(w, flow, steps)));
    gpu.react_hook = Some(Box::new(move |w, flow| g3.lock().unwrap().react(w, flow)));
    let before: i64 = cpu.world.cells.iter().map(|c| c.water.0).sum();
    day_then_night(&mut cpu, &mut gpu, 60, |t, cpu, gpu| {
        if cpu.hash() != gpu.hash() {
            let i = (0..cpu.world.cells.len()).find(|&i| cpu.world.cells[i] != gpu.world.cells[i]).unwrap();
            panic!("tick {t}: cell {i} differs\n cpu {:?}\n gpu {:?}", cpu.world.cells[i], gpu.world.cells[i]);
        }
        assert_eq!((gpu.energy_gap(), gpu.mass_gap()), (0, 0), "tick {t}: books");
    });
    let after: i64 = cpu.world.cells.iter().map(|c| c.water.0).sum();
    assert!(after < before, "the lawn gave off water");
}

#[test]
fn a_living_lawn_transpires_the_same_by_day_and_night_with_one_submit_a_tick() {
    let (mut a, mut b) = (lawn_day_and_night(), lawn_day_and_night());
    let n = b.world.bricks();
    let g = match need_gpu::need(fv_gpu::pool::PoolDiffusion::with_mode(&b.world, fv_gpu::pool::shuffled(n, 23), fv_gpu::pool::Mode::Scratch, true)) {
        Some(g) => Arc::new(Mutex::new(g)),
        None => return,
    };
    b.tick_hook = Some(Box::new(move |w, flow, max| { g.lock().unwrap().tick(w, flow, max); }));
    day_then_night(&mut a, &mut b, 60, |t, a, b| {
        assert_eq!(a.world.hash(), b.world.hash(), "tick {t}: world differs");
        assert!(a.flow == b.flow, "tick {t}: flow differs");
        assert_eq!((b.energy_gap(), b.mass_gap()), (0, 0), "tick {t}: books");
    });
}
/// Wet wood and wet stone put in at 150 °C: boiling held to the vapour the
/// pores have room for at the temperature it leaves (chem.rs; WO31's flash
/// repros), the same on the GPU.
#[test]
fn hot_wet_wood_and_stone_boil_the_same_on_the_gpu() {
    use fv_core::cell::Cell;
    use fv_core::substance::*;
    use fv_core::world::World;
    for (what, water) in [(WOOD, 150), (STONE, 2)] {
        compare_three_on(|| {
            let t = celsius(15);
            let mut w = World::new(8, 8, 8, 1, t);
            let subs = w.subs.clone();
            for y in 0..8 { for x in 0..8 { for z in 0..4 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 150, t, &subs)) } } }
            w.set(3, 3, 3, Cell::solid_of(what, 1000, water, celsius(150), &subs));
            Sim::new(w, Sky::afternoon())
        }, 30, false);
    }
}

/// Flesh, whose water the reaction leaves to its hide (`fv_core::hide`): cool it
/// loses a little once a second, at 120 °C it boils, the same on the GPU.
#[test]
fn flesh_keeps_its_water_until_it_boils_the_same_on_the_gpu() {
    use fv_core::cell::Cell;
    use fv_core::substance::*;
    use fv_core::world::World;
    let scene = || {
        let t = celsius(15);
        let mut w = World::new(8, 8, 8, 1, t);
        let (flesh, _) = fv_rot::subs::add_local(&mut w.subs);
        let subs = w.subs.clone();
        for y in 0..8 { for x in 0..8 { for z in 0..4 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 150, t, &subs)) } } }
        // Whole and thin (air passes a cell under a twentieth full), cool and hot.
        for (x, full, c) in [(1, 1000, 30), (3, 18, 30), (5, 1000, 120), (6, 18, 97)] { w.set(x, 3, 4, Cell::solid_of(flesh, full, 2_300, celsius(c), &subs)) }
        Sim::new(w, Sky::afternoon())
    };
    let mut sim = scene();
    let water = |s: &Sim, x: usize| s.world.get(x, 3, 4).water.0;
    let before = [1, 3, 5].map(|x| water(&sim, x));
    for _ in 0..30 { sim.step() }
    let after = [1, 3, 5].map(|x| water(&sim, x));
    assert!((0..2).all(|k| after[k] < before[k] && (before[k] - after[k]) * 1_000 < before[k]), "cool flesh dries slowly");
    assert!((before[2] - after[2]) > 20 * (before[0] - after[0]), "hot flesh boils");
    compare_three_on(scene, 30, false);
}

/// A lawn in a wind with six times the blades of a full cell: its leaves'
/// drag passes the 16 bits a layer has, and stops there the same on both.
#[test]
fn grass_far_too_thick_shelters_the_same_on_the_gpu() {
    use fv_core::cell::Cell;
    use fv_core::substance::*;
    use fv_core::world::World;
    let scene = || {
        let t = celsius(15);
        let mut w = World::new(16, 8, 16, 1, t);
        let subs = w.subs.clone();
        for y in 0..8 { for x in 0..16 {
            for z in 0..3 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 200, t, &subs)) }
            for z in 3..5 { w.set(x, y, z, Cell::solid_of(GRASS, 6000, 100, t, &subs)) }
        }}
        let mut sim = Sim::new(w, Sky::afternoon());
        sim.flow.wind_mean = [2_000, 0];
        sim
    };
    let sim = scene();
    assert!(4 * fv_core::flow::leaf_drag(sim.world.get(4, 4, 4), &sim.world.subs) > 0xffff, "thick enough to pass the limit");
    compare_phases(scene, 30, false, true);
}

/// Mist in a lawn on a still night, settling on the blades as water
/// (chem.rs `DROP_FALL_UM_S`): the same on the GPU, bit for bit.
#[test]
fn mist_among_grass_settles_the_same_on_the_gpu() {
    use fv_core::cell::Cell;
    use fv_core::substance::*;
    use fv_core::world::World;
    let scene = || {
        let t = celsius(8);
        let mut w = World::new(8, 8, 8, 1, t);
        let subs = w.subs.clone();
        for y in 0..8 { for x in 0..8 {
            for z in 0..3 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 200, t, &subs)) }
            let mut g = Cell::solid_of(GRASS, 1000, 1_200, t, &subs);
            g.gas[Gas::Vapour as usize] = Mass(fv_core::tables::tables().saturated_at(t) * g.gas_volume_ml(&subs) / 1_000);
            g.gas[Gas::Droplets as usize] = Mass(2_000 + 100 * x as i64);
            g.set_temperature(t, &subs);
            w.set(x, y, 3, g);
        }}
        Sim::new(w, Sky::NIGHT)
    };
    // Settling ran: the mist thinned and the blades got wetter.
    let mut sim = scene();
    let drops = |s: &Sim| s.world.cells.iter().map(|c| c.gas[Gas::Droplets as usize].0).sum::<i64>();
    let water = |s: &Sim| s.world.cells.iter().map(|c| c.water.0).sum::<i64>();
    let (d0, w0) = (drops(&sim), water(&sim));
    for _ in 0..30 { sim.step() }
    assert!(drops(&sim) < d0 && water(&sim) > w0, "mist settled: drops {d0} → {}, water {w0} → {}", drops(&sim), water(&sim));
    compare_three_on(scene, 30, false);
}

/// Hot iron dropped in dry grass, with no flame (bug 94): the grass beside it
/// starts its front from the iron's face, a neighbour the reaction reads.
fn hot_iron_in_grass() -> Sim {
    use fv_core::{cell::Cell, substance::{GRASS, IRON, SOIL}, units::celsius, world::World};
    let t = celsius(20);
    let mut w = World::new(16, 16, 16, 11, t);
    let subs = w.subs.clone();
    for y in 0..16 { for x in 0..16 {
        for z in 0..2 { w.set(x, y, z, Cell::solid_of(SOIL, 1_000, 100, t, &subs)) }
        w.set(x, y, 2, Cell::solid_of(GRASS, 400, 80, t, &subs));
    }}
    // On a brick's face (bricks are 8 cells), so its neighbours span two bricks.
    let mut iron = Cell::solid_of(IRON, 1_000, 0, t, &subs);
    iron.set_temperature(celsius(800), &subs);
    w.set(8, 7, 2, iron);
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    Sim::new(w, Sky::afternoon())
}

#[test]
fn hot_iron_lights_grass_the_same_with_four_phases_on_the_gpu() { compare_phases_lazy(hot_iron_in_grass, 80, true, true, true) }

/// A flame held to one tuft of a bed of warm, damp grass, none of it alight
/// (bug 94): the flame first boils the tuft's skin dry, then its front starts;
/// the warm grass out of its reach stays unlit.
fn torch_on_warm_grass() -> Sim {
    use fv_core::{cell::Cell, substance::{GRASS, SOIL}, units::celsius, world::World};
    let mut w = World::new(16, 16, 16, 11, celsius(20));
    let subs = w.subs.clone();
    for y in 0..16 { for x in 0..16 {
        for z in 0..2 { w.set(x, y, z, Cell::solid_of(SOIL, 1_000, 100, celsius(20), &subs)) }
        w.set(x, y, 2, Cell::solid_of(GRASS, 400, 300, celsius(70), &subs));
    }}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    for t in 0..40 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: 8, y: 7, z: 2, energy: joules(60) } }) }
    sim
}

#[test]
fn a_torch_on_warm_unlit_grass_is_the_same_with_four_phases_on_the_gpu() {
    let mut s = torch_on_warm_grass();
    let mut waits = 0;
    while s.world.get(8, 7, 2).front == 0 && s.world.tick < 40 { s.step(); waits += 1 }
    let far = s.world.get(1, 1, 2);
    eprintln!("the front starts after {waits} ticks of flame; far grass at {} mK", far.solid_temperature(&s.world.subs).0);
    assert!((4..40).contains(&waits), "the tuft's front starts after {waits} ticks of flame");
    assert!(!far.lit && far.front == 0, "warm grass far from the flame lit");
    // (Not alight at its end: the damp, sparse tuft goes out some 15 ticks
    // after the torch is lifted, at tick 40, as fine fuel that can't hold
    // its own front does since the lit rule. It caught, above.)
    compare_phases_lazy(torch_on_warm_grass, 60, false, true, true);
}

/// A hot cell whose 4.85 kg of water boils off in one tick, part of its
/// vapour becoming drops: past a compact cell's 32 bits after the reaction's
/// first kernel, within them after its second.
#[test]
fn a_reaction_past_32_bits_between_its_kernels_is_the_same_on_the_gpu() {
    let mut cpu = fv_core::world::World::new(16, 8, 8, 1, celsius(20));
    fv_rot::subs::add_local(&mut cpu.subs);
    let hide = cpu.subs.iter().position(|s| s.hide.present()).expect("a hide") as u8;
    let gas = [1, 0, 7, 873_746, 102_897, 11_895, 711].map(Mass);
    let c = Cell { solid: [Mass(784_000_000), Mass(0), Mass(8_000_000)], water: Mass(4_852_000_000), gas, energy: Energy(3_129_490_080), solid_energy: Energy(8_161_427_171_666), skin: Energy(69_585_234_234_015), ..Cell::solid_of(hide, 1000, 0, celsius(20), &cpu.subs) };
    cpu.set(9, 3, 4, c);
    let mut gpu = cpu.clone();
    let still = fv_core::transport::Still;
    let Some(mut g) = need_gpu::need(fv_gpu::pool::PoolDiffusion::with_mode(&cpu, fv_gpu::pool::shuffled(cpu.bricks(), 7), fv_gpu::pool::Mode::Scratch, true)) else { return };
    fv_core::chem::react_in(&mut cpu, &still);
    g.react(&mut gpu, &still);
    let after = cpu.get(9, 3, 4);
    let (vapour, drops) = (after.gas[fv_core::substance::Gas::Vapour as usize].0, after.gas[fv_core::substance::Gas::Droplets as usize].0);
    assert!(vapour.max(drops) <= u32::MAX as i64 && vapour + drops > u32::MAX as i64, "{vapour} µg of vapour and {drops} of drops");
    assert!(cpu.cells == gpu.cells, "cells differ\n cpu {:?}\n gpu {:?}", after, gpu.get(9, 3, 4));
}

// ── freezing and melting (chem::freeze_and_melt, sublimate) ────────────────

/// Diffusion, the flow, carrying and the reaction on the GPU against the
/// CPU, every cell compared every tick (so a difference shows where it is); `each`
/// sees the CPU's sim after each tick.
fn compare_cells(make: impl Fn() -> Sim, ticks: usize, mut each: impl FnMut(usize, &Sim)) {
    let (mut cpu, mut gpu) = (make(), make());
    let n = gpu.world.bricks();
    let g = match need_gpu::need(fv_gpu::pool::PoolDiffusion::with_mode(&gpu.world, fv_gpu::pool::shuffled(n, 11), fv_gpu::pool::Mode::Scratch, true)) {
        Some(g) => Arc::new(Mutex::new(g)),
        None => return,
    };
    let (g2, g3, g4) = (g.clone(), g.clone(), g.clone());
    gpu.flow_hook = Some(Box::new(move |w, flow| g4.lock().unwrap().flow_step(w, flow)));
    gpu.diffuse_hook = Some(Box::new(move |w, flow| g.lock().unwrap().diffuse(w, flow)));
    gpu.advect_hook = Some(Box::new(move |w, flow, steps| g2.lock().unwrap().advect(w, flow, steps)));
    gpu.react_hook = Some(Box::new(move |w, flow| g3.lock().unwrap().react(w, flow)));
    for t in 0..ticks {
        cpu.step();
        gpu.step();
        if let Some(i) = (0..cpu.world.cells.len()).find(|&i| cpu.world.cells[i] != gpu.world.cells[i]) {
            panic!("tick {t}: cell {i} differs\n cpu {:?}\n gpu {:?}", cpu.world.cells[i], gpu.world.cells[i]);
        }
        assert_eq!(cpu.hash(), gpu.hash(), "tick {t}: the world differs");
        assert_eq!(cpu.flow, gpu.flow, "tick {t}: the flow differs");
        assert_eq!(cpu.world.tallies, gpu.world.tallies, "tick {t}: the edge tallies differ");
        assert_eq!((gpu.energy_gap(), gpu.mass_gap()), (0, 0), "tick {t}: books");
        assert_eq!(gpu.first_impossible(), None, "tick {t}: a store went negative");
        each(t, &cpu);
    }
}

/// Ice, liquid water and vapour in the cells `f` picks.
fn waters(s: &Sim, f: impl Fn(&Cell) -> bool) -> [i64; 3] {
    s.world.cells.iter().filter(|c| f(c)).fold([0; 3], |a, c| [a[0] + c.ice.0, a[1] + c.water.0, a[2] + c.gas[fv_core::substance::Gas::Vapour as usize].0])
}

/// The water a cell holds, frozen.
fn frozen(mut c: Cell, t: Temperature, subs: &[fv_core::substance::Substance]) -> Cell { c.ice = c.water; c.water = Mass(0); c.set_temperature(t, subs); c }

/// A thin puddle at −1 °C on stone at −15 °C under −10 °C air on a clear
/// night: part freezes at once, and more as the stone draws its heat.
#[test]
fn a_thin_puddle_on_cold_stone_freezes_the_same_on_the_gpu() {
    use fv_core::substance::*;
    use fv_core::world::World;
    let make = || {
        let mut w = World::new(16, 16, 8, 9, celsius(-10));
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 0, celsius(-15), &subs);
        for y in 0..16 { for x in 0..16 { for z in 0..3 { w.set(x, y, z, stone) } } }
        for y in 4..12 { for x in 4..12 { w.set(x, y, 3, Cell::puddle_um(200, celsius(-1), &subs)) } }
        let mut sim = Sim::new(w, Sky { clear: true, ..Sky::NIGHT });
        sim.flow.wind_mean = [0, 0];
        sim
    };
    let mut ice = Vec::new();
    compare_cells(make, 30, |_, s| ice.push(waters(s, |c| c.substance == NONE)[0]));
    if ice.is_empty() { return }
    assert!(ice[0] > 0 && ice[ice.len() - 1] > ice[0], "the puddle froze, and went on freezing: {ice:?}");
}

/// Frozen wet soil and frozen puddles on it at +4 °C in the afternoon sun:
/// the ice melts, in the surface layer and the core, toward 0 °C.
#[test]
fn frozen_soil_and_puddles_thaw_the_same_on_the_gpu() {
    use fv_core::substance::*;
    use fv_core::world::World;
    let make = || {
        let t = celsius(4);
        let mut w = World::new(16, 16, 8, 9, t);
        let subs = w.subs.clone();
        let soil = frozen(Cell::solid_of(SOIL, 1000, 200, t, &subs), t, &subs);
        for y in 0..16 { for x in 0..16 { for z in 0..4 { w.set(x, y, z, soil) } } }
        for y in 5..11 { for x in 5..11 { w.set(x, y, 4, frozen(Cell::puddle_um(500, t, &subs), t, &subs)) } }
        Sim::new(w, Sky::afternoon())
    };
    let (mut soil, mut puddles) = (Vec::new(), Vec::new());
    compare_cells(make, 30, |_, s| { soil.push(waters(s, |c| c.substance == SOIL)); puddles.push(waters(s, |c| c.substance == NONE)) });
    if soil.is_empty() { return }
    for (what, w) in [("soil", &soil), ("puddles", &puddles)] {
        assert!(w.iter().all(|w| w[1] > 0), "the frozen {what} melted: {w:?}");
    }
}

/// Grass at −5 °C on frozen soil: humid air (what saturates it at 0 °C)
/// leaves dew on the blades that freezes as frost; in dry air beside frozen
/// puddles on stone, the frost and the puddles' ice sublimate.
#[test]
fn frost_forms_and_sublimates_the_same_on_the_gpu() {
    use fv_core::substance::*;
    use fv_core::world::World;
    for humid in [true, false] {
        let make = || {
            let t = celsius(-5);
            let mut w = World::new(16, 16, 8, 9, t);
            let subs = w.subs.clone();
            let sat0 = fv_core::tables::tables().saturated_at(celsius(0));
            let air = |c: &mut Cell| {
                let ml = c.gas_volume_ml(&subs);
                if ml <= 0 || c.gas_mass().0 == 0 { return }
                c.gas[Gas::Vapour as usize] = Mass(if humid { sat0 * ml / 1_000 } else { 0 });
                c.set_temperature(t, &subs);
            };
            let ground = if humid { Cell::solid_of(SOIL, 1000, 150, t, &subs) } else { Cell::solid_of(STONE, 1000, 0, t, &subs) };
            let mut grass = Cell::solid_of(GRASS, 1000, 0, t, &subs);
            if !humid { grass.ice = Mass(200_000) }
            air(&mut grass);
            for y in 0..16 { for x in 0..16 {
                for z in 0..4 { w.set(x, y, z, ground) }
                if humid || x < 8 { w.set(x, y, 4, grass) }
                else if y % 2 == 0 { let mut p = frozen(Cell::puddle_um(100, t, &subs), t, &subs); air(&mut p); w.set(x, y, 4, p) }
            }}
            for c in w.cells.iter_mut() { if c.substance == NONE && !c.has_solid() { air(c) } }
            let mut outside = w.outside_air;
            air(&mut outside);
            w.outside_air = outside;
            let mut sim = Sim::new(w, if humid { Sky { clear: true, ..Sky::NIGHT } } else { Sky::afternoon() });
            sim.flow.wind_mean = [0, 0];
            sim
        };
        let (mut grass, mut puddles) = (Vec::new(), Vec::new());
        compare_cells(make, 30, |_, s| { grass.push(waters(s, |c| c.substance == GRASS)); puddles.push(waters(s, |c| c.substance == NONE)) });
        if grass.is_empty() { return }
        let (first, last) = (grass[0], grass[grass.len() - 1]);
        if humid {
            assert!(first[0] > 0 && last[0] > first[0], "dew froze on the blades as frost: {grass:?}");
            assert!(grass.iter().all(|w| w[1] * 10 <= w[0]), "as ice, not water: {grass:?}");
        } else {
            assert!(last[0] < first[0] && grass.iter().all(|w| w[1] == 0), "the frost sublimated, without melting: {grass:?}");
            assert!(puddles[puddles.len() - 1][0] < puddles[0][0], "and the frozen puddles' ice: {puddles:?}");
        }
    }
}

/// A torch in frozen grass at −10 °C: the grass thaws, dries, catches (a
/// front, and what it caught with) and burns beside grass still holding ice.
#[test]
fn a_fire_in_frozen_grass_burns_the_same_on_the_gpu() {
    use fv_core::{sim::{Command, Scheduled}, substance::*, world::World};
    let make = || {
        let t = celsius(-10);
        let mut w = World::new(16, 16, 8, 9, t);
        let subs = w.subs.clone();
        let grass = frozen(Cell::solid_of(GRASS, 1000, 150, t, &subs), t, &subs);
        for y in 0..16 { for x in 0..16 {
            for z in 0..3 { w.set(x, y, z, Cell::solid_of(STONE, 1000, 0, t, &subs)) }
            w.set(x, y, 3, grass);
        }}
        let mut sim = Sim::new(w, Sky::NIGHT);
        for k in 0..80u64 { for (n, x) in (6..9u16).enumerate() { sim.schedule(Scheduled { tick: k, peer: 0, seq: n as u32, command: Command::Heat { x, y: 8, z: 3, energy: joules(400) } }) } }
        sim
    };
    let mut both = 0;
    compare_cells(make, 100, |_, s| both += (s.world.cells.iter().any(|c| c.caught > 0) && s.world.cells.iter().any(|c| c.substance == GRASS && c.ice.0 > 0 && c.water.0 > 0)) as usize);
    assert!(need_gpu::optional() || both > 20, "grass alight beside grass half thawed in {both} ticks of 100");
}

/// Puddles frozen right through (open water that is all ice: its depth,
/// its room and its layer's conduction as ice) beside liquid ones, on
/// stone warming in the afternoon sun: some at −2 °C stay ice a while,
/// some at +0.5 °C start melting at once.
#[test]
fn frozen_through_puddles_beside_liquid_ones_melt_the_same_on_the_gpu() {
    use fv_core::substance::*;
    use fv_core::world::World;
    let make = || {
        let t = celsius(5);
        let mut w = World::new(16, 16, 8, 9, t);
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 0, t, &subs);
        for y in 0..16 { for x in 0..16 { for z in 0..3 { w.set(x, y, z, stone) } } }
        for y in 4..12 { for x in 4..12 {
            let p = Cell::puddle_um(2_000, celsius(2), &subs);
            w.set(x, y, 3, match x % 3 { 0 => p, 1 => frozen(p, celsius(-2), &subs), _ => frozen(p, Temperature(celsius(0).0 + 500), &subs) });
        }}
        Sim::new(w, Sky::afternoon())
    };
    let thawing = |c: &Cell| c.substance == NONE && c.solid_mass().0 == 0;
    let (mut all_ice, mut melted) = (0, 0);
    compare_cells(make, 30, |_, s| {
        all_ice = all_ice.max(s.world.cells.iter().filter(|c| thawing(c) && c.water.0 == 0 && c.ice.0 > 0).count());
        melted = melted.max(s.world.cells.iter().filter(|c| thawing(c) && c.water.0 > 0 && c.ice.0 > 0).count());
    });
    assert!(need_gpu::optional() || (all_ice > 0 && melted > 0), "puddles all ice ({all_ice}) and melting ({melted})");
}
