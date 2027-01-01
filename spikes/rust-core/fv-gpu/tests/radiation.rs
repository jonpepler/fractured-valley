//! The radiation phase on the GPU (`fv_gpu::rad::GpuRadiation`), put in the
//! sim in place of fv-core's (`rad::radiate`, the packet method), gives the
//! same world and the same light every tick: the same hash (the steady
//! sources' cache included), the same `Light` (incident light, glow, dose,
//! the steady cache, every part of it), the same edge tallies, and exact
//! books. Each tick traces one part of the steady sources afresh
//! (`rad::steady_part`, part `tick % rad::STEADY_EVERY`) and deposits all
//! four; the scenes run at least two rounds of the parts, so every part is
//! replaced at least twice, and the first tick (no cache yet: every part
//! traced, three in passes of their own) is checked too.
//!
//! `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo test --release -p fv-gpu --test radiation`
#[path = "../../../../ci/gpu/need.rs"] mod need_gpu;
use fv_core::cell::Cell;
use fv_core::rad::{Light, Sky, STEADY_EVERY, STEADY_PARTS};
use fv_core::scene::{campfire, valley};
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;
use fv_gpu::rad::GpuRadiation;
use std::sync::{Arc, Mutex};


fn same_light(t: usize, cpu: &Light, gpu: &Light) {
    let first = |a: &[[i64; 3]], b: &[[i64; 3]]| (0..a.len()).find(|&i| a[i] != b[i]);
    if let Some(i) = first(&cpu.incident, &gpu.incident) { panic!("tick {t}: incident light differs at cell {i}: cpu {:?} gpu {:?}", cpu.incident[i], gpu.incident[i]) }
    if let Some(i) = first(&cpu.glow, &gpu.glow) { panic!("tick {t}: glow differs at cell {i}: cpu {:?} gpu {:?}", cpu.glow[i], gpu.glow[i]) }
    if let Some(i) = (0..cpu.dose.len()).find(|&i| cpu.dose[i] != gpu.dose[i]) { panic!("tick {t}: dose differs at cell {i}: cpu {} gpu {}", cpu.dose[i], gpu.dose[i]) }
    assert_eq!(cpu.absorbed, gpu.absorbed, "tick {t}: absorbed");
    let (a, b) = (cpu.steady.as_deref().expect("cpu steady"), gpu.steady.as_deref().expect("gpu steady"));
    assert_eq!(a.traced, b.traced, "tick {t}: the steady cache's ticks");
    for k in 0..STEADY_PARTS {
        let (a, b) = (&a.parts[k], &b.parts[k]);
        if let Some(i) = (0..cpu.dose.len()).find(|&i| a.get(i) != b.get(i)) {
            panic!("tick {t}: part {k} of the steady cache differs at cell {i}: cpu {:?} gpu {:?}", a.get(i), b.get(i))
        }
        assert_eq!(a, b, "tick {t}: part {k} of the steady cache");
        assert_eq!(a.edge, b.edge, "tick {t}: part {k} of the steady cache's edge");
    }
}

/// Runs both sims `ticks` ticks, the GPU's radiating on the GPU from tick
/// `from` on (before it, both on the CPU: the GPU then starts from the
/// CPU's steady cache). Returns the GPU sim.
fn compare_from(make: impl Fn() -> Sim, ticks: usize, from: usize) -> Option<Sim> {
    let mut cpu = make();
    let mut gpu = make();
    let g = match need_gpu::need(GpuRadiation::new(&gpu.world)) {
        Some(g) => Arc::new(Mutex::new(g)),
        None => return None,
    };
    // Ticks that traced every part (no cache yet), ticks per part traced, packets emitted.
    let mut stats = (0, [0; STEADY_PARTS], 0usize);
    for t in 0..ticks {
        if t == from {
            let g = g.clone();
            gpu.radiate_hook = Some(Box::new(move |w, sky, light| g.lock().unwrap().radiate(w, sky, light)));
        }
        let (all, part) = (cpu.light.steady.is_none(), (cpu.world.tick % STEADY_EVERY) as usize);
        cpu.step();
        gpu.step();
        if t >= from { if all { stats.0 += 1 } else { stats.1[part] += 1 } stats.2 += g.lock().unwrap().counts[0] }
        if let Some(i) = (0..cpu.world.cells.len()).find(|&i| cpu.world.cells[i] != gpu.world.cells[i]) {
            panic!("tick {t}: cell {i} differs\n cpu {:?}\n gpu {:?}", cpu.world.cells[i], gpu.world.cells[i]);
        }
        same_light(t, &cpu.light, &gpu.light);
        assert_eq!(cpu.world.tallies, gpu.world.tallies, "tick {t}: the edge tallies differ");
        assert_eq!(cpu.hash(), gpu.hash(), "tick {t}: the GPU's world differs");
        assert_eq!((gpu.energy_gap(), gpu.mass_gap()), (0, 0), "tick {t}: books");
        assert_eq!(gpu.first_impossible(), None, "tick {t}: a store went negative");
    }
    eprintln!("{} ticks traced every part of the steady sources, {:?} each part; {} packets emitted", stats.0, stats.1, stats.2);
    assert!(stats.1.iter().all(|&k| k >= 2), "every part was replaced at least twice: {:?}", stats.1);
    if from == 0 { assert_eq!(stats.0, 1, "the first tick traces every part") }
    Some(gpu)
}

fn compare(make: impl Fn() -> Sim, ticks: usize) -> Option<Sim> { compare_from(make, ticks, 0) }

fn torch(sim: &mut Sim, cells: &[(usize, usize, usize)], ticks: u64, energy: Energy) {
    for t in 0..ticks { for (i, &(x, y, z)) in cells.iter().enumerate() { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy } }) } }
}

/// A campfire at night: lit only by its own flames and embers.
fn campfire_at_night() -> Sim {
    let f = campfire(24, 16);
    let mut sim = Sim::new(f.world, Sky::NIGHT);
    torch(&mut sim, &f.torch, 30, joules(2_000));
    sim
}

#[test]
fn a_campfire_at_night_radiates_the_same_on_the_gpu() {
    if let Some(sim) = compare(campfire_at_night, 60) {
        assert!(sim.world.cells.iter().any(|c| c.lit), "nothing burnt");
        assert!(sim.light.glow.iter().any(|g| g[0] > 0), "no flame light");
    }
}

#[test]
fn the_gpu_radiation_takes_over_from_the_cpus_steady_cache() {
    // From tick 6, mid-round (parts 0 and 1 traced on ticks 4 and 5, parts
    // 2 and 3 on ticks 2 and 3).
    compare_from(campfire_at_night, 20, 6);
}

/// A checkpoint taken mid-round (part 2's turn next) and resumed, on the
/// CPU and on the GPU: the cache comes back exactly (its four parts, traced
/// on different ticks), and the resumed runs equal the run that went on.
#[test]
fn a_checkpoint_taken_mid_round_resumes_exactly_on_the_gpu() {
    let mut first = campfire_at_night();
    for _ in 0..10 { first.step() }
    assert_eq!(first.world.tick % STEADY_EVERY, 2);
    let bytes = fv_core::checkpoint::export(&first);
    let mut cpu = fv_core::checkpoint::import(&bytes);
    assert_eq!(cpu.light.steady, first.light.steady, "the cache comes back from the checkpoint");
    assert_eq!(cpu.hash(), first.hash(), "the same state");
    let mut gpu = fv_core::checkpoint::import(&bytes);
    let Some(g) = need_gpu::need(GpuRadiation::new(&gpu.world)) else { return };
    let g = Arc::new(Mutex::new(g));
    let g2 = g.clone();
    gpu.radiate_hook = Some(Box::new(move |w, sky, light| g2.lock().unwrap().radiate(w, sky, light)));
    for t in 10..22 {
        first.step();
        cpu.step();
        gpu.step();
        assert_eq!(cpu.hash(), first.hash(), "tick {t}: resumed on the CPU");
        same_light(t, &first.light, &gpu.light);
        assert_eq!(first.world.tallies, gpu.world.tallies, "tick {t}: tallies");
        assert_eq!(first.hash(), gpu.hash(), "tick {t}: resumed on the GPU");
        assert_eq!((gpu.energy_gap(), gpu.mass_gap()), (0, 0), "tick {t}: books");
    }
}

#[test]
fn a_lit_valley_by_day_is_the_same_on_the_gpu() {
    compare(|| {
        let v = valley(7, 32, 32, 60);
        let (cx, cy) = (v.crib.0.min(28), v.crib.1.min(28));
        let gz = v.ground_at(cx, cy) + 1;
        let mut sim = Sim::new(v.world, Sky::afternoon());
        torch(&mut sim, &[(cx, cy, gz)], 40, joules(250));
        sim
    }, 40);
}

/// Grass on soil under a clear night sky, the air humid: the sky's cold
/// chills the blades below the air.
#[test]
fn dew_under_a_clear_night_sky_is_the_same_on_the_gpu() {
    compare(|| {
        let air = celsius(15);
        let mut w = World::new(16, 16, 16, 9, air);
        let subs = w.subs.clone();
        let sat = fv_core::tables::tables().saturated_at(air);
        let humid = |c: &mut Cell| {
            let ml = c.gas_volume_ml(&subs);
            if ml <= 0 || c.gas_mass().0 == 0 { return }
            c.gas[Gas::Vapour as usize] = Mass(sat * 95 / 100 * ml / 1_000);
            c.set_temperature(air, &subs);
        };
        let soil = Cell::solid_of(SOIL, 1000, 150, air, &subs);
        let mut grass = Cell::solid_of(GRASS, 1000, 0, air, &subs);
        humid(&mut grass);
        for y in 0..16 { for x in 0..16 { for z in 0..4 { w.set(x, y, z, soil) } w.set(x, y, 4, grass) } }
        for c in w.cells.iter_mut() { if c.substance == NONE { humid(c) } }
        let mut outside = w.outside_air;
        humid(&mut outside);
        w.outside_air = outside;
        let mut sim = Sim::new(w, Sky { clear: true, ..Sky::NIGHT });
        sim.flow.wind_mean = [0, 0];
        sim
    }, 40);
}

/// Moss on soil under a clear night sky: matter with far more surface than a
/// black cube's six faces, whose own packets it mostly stops itself.
#[test]
fn moss_under_a_clear_night_sky_is_the_same_on_the_gpu() {
    let chilled = compare(|| {
        let air = celsius(15);
        let mut w = World::new(16, 16, 16, 9, air);
        let subs = w.subs.clone();
        let (soil, moss) = (Cell::solid_of(SOIL, 1000, 150, air, &subs), Cell::solid_of(MOSS, 1000, 8_000, air, &subs));
        for y in 0..16 { for x in 0..16 { for z in 0..4 { w.set(x, y, z, soil) } w.set(x, y, 4, moss) } }
        let mut sim = Sim::new(w, Sky { clear: true, ..Sky::NIGHT });
        sim.flow.wind_mean = [0, 0];
        sim
    }, 40);
    if let Some(sim) = chilled {
        let t = sim.world.get(8, 8, 4).surface_temperature(&sim.world.subs);
        assert!(t < celsius(15), "the moss cools: {:.2} °C", t.0 as f64 / 1e3 - 273.15);
    }
}

/// A radioactive rock on stone: ionising packets, decay heat, dose.
/// Scraps too light to take an infrared packet whole (bug 85) and films of
/// water microns thin (bug 71), in smoke and mist, by a campfire: each takes
/// its share of a packet and passes the rest on, the same on both.
#[test]
fn scraps_of_grass_and_thin_films_by_a_fire_are_the_same_on_the_gpu() {
    compare(|| {
        let f = campfire(24, 16);
        let mut w = f.world;
        let (t, subs) = (celsius(15), w.subs.clone());
        for y in 0..24 { for x in 0..24 {
            let Some(z) = (0..15).rev().find(|&z| w.get(x, y, z).has_solid()).map(|z| z + 1) else { continue };
            if f.torch.iter().any(|p| p.0.abs_diff(x) < 3 && p.1.abs_diff(y) < 3) { continue }
            let mut c = if (x + y) % 4 == 0 {
                let mut c = Cell::puddle_um(10, t, &subs);
                c.water = Mass(CELL_VOLUME_ML * (5 + (x * y) as i64 % 90));
                c
            } else {
                let mut c = Cell::solid_of([GRASS, LEAVES, KINDLING][x % 3], 1000, 100, t, &subs);
                let all = c.solid_mass().0;
                let m = [20, 49, 400, 3_000][y % 4] * CELL_VOLUME_ML;
                for s in &mut c.solid { s.0 = s.0 * m / all }
                c.water.0 = c.water.0 * m / all;
                c
            };
            if x % 5 == 0 { c.gas[Gas::Soot as usize] = Mass(CELL_VOLUME_ML * 2) }
            if y % 5 == 0 { c.gas[Gas::Droplets as usize] = Mass(CELL_VOLUME_ML * 20) }
            c.set_temperature(t, &subs);
            w.set(x, y, z, c);
        } }
        let mut sim = Sim::new(w, Sky::afternoon());
        torch(&mut sim, &f.torch, 30, joules(2_000));
        sim
    }, 40);
}

#[test]
fn a_radioactive_rock_is_the_same_on_the_gpu() {
    if let Some(sim) = compare(|| {
        let mut w = World::new(16, 16, 16, 9, celsius(15));
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
        for z in 0..6 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, stone) } } }
        let ore = Cell::solid_of(ORE, 1000, 0, celsius(15), &subs);
        for z in 5..8 { for y in 6..9 { for x in 6..9 { w.set(x, y, z, ore) } } }
        Sim::new(w, Sky::NIGHT)
    }, 30) {
        assert!(sim.light.dose.iter().any(|&d| d > 0), "no dose");
    }
}

/// Puddles, mist and smoke under a full moon: open water's two emitters and
/// its optical depth, drops and soot in the air, moonlight through the top
/// and the moonward sides.
#[test]
fn puddles_in_mist_under_the_moon_are_the_same_on_the_gpu() {
    compare(|| {
        let air = celsius(12);
        let mut w = World::new(16, 16, 16, 21, air);
        let subs = w.subs.clone();
        let soil = Cell::solid_of(SOIL, 1000, 150, air, &subs);
        let warm = celsius(30);
        for y in 0..16 { for x in 0..16 {
            for z in 0..3 { w.set(x, y, z, soil) }
            if (x + 2 * y) % 5 < 2 { w.set(x, y, 3, Cell::puddle(((x + y) % 4) as i64 * 20 + 5, warm, &subs)) }
        } }
        for z in 4..12 { for y in 0..16 { for x in 0..16 {
            let c = w.get_mut(x, y, z);
            if (x * 7 + y * 3 + z) % 4 == 0 { c.gas[Gas::Droplets as usize] = Mass(2_000 + 300 * z as i64) }
            if (x + y + z) % 6 == 0 { c.gas[Gas::Soot as usize] = Mass(40 + 5 * x as i64) }
            let t = Temperature(air.0 + 400 * z as i64);
            c.set_temperature(t, &subs);
        } } }
        Sim::new(w, Sky::moon())
    }, 32);
}

/// Too few packet slots: the GPU finds out from the prefix sum's totals,
/// makes more and runs the tick again, with the same result.
#[test]
fn too_few_packet_slots_grow_and_give_the_same_result() {
    let mut cpu = campfire_at_night();
    let mut gpu = campfire_at_night();
    let Some(mut g) = need_gpu::need(GpuRadiation::new(&gpu.world)) else { return };
    g.capacity = [8, 8, 2];
    // (The first tick traces every part, three in passes of their own, each
    // checked against the slots.)
    let g = Arc::new(Mutex::new(g));
    let g2 = g.clone();
    gpu.radiate_hook = Some(Box::new(move |w, sky, light| g2.lock().unwrap().radiate(w, sky, light)));
    for t in 0..12 {
        cpu.step();
        gpu.step();
        same_light(t, &cpu.light, &gpu.light);
        assert_eq!(cpu.hash(), gpu.hash(), "tick {t}");
        assert_eq!(cpu.world.tallies, gpu.world.tallies, "tick {t}");
    }
    let cap = g.lock().unwrap().capacity;
    assert!(cap[0] > 8 && cap[1] > 8, "the slots grew: {cap:?}");
}

/// The beams' scatter pool too small (none, then 100 packets): the tick
/// runs again with a bigger pool and comes out the same, sunlight on the
/// valley. (Which slot a scatter lands in never matters.)
#[test]
fn beam_scatters_are_the_same_whatever_the_pool() {
    for k in [0, 100] {
        let mut cpu = Sim::new(valley(7, 32, 32, 60).world, Sky::afternoon());
        let mut gpu = Sim::new(valley(7, 32, 32, 60).world, Sky::afternoon());
        let Some(mut g) = need_gpu::need(GpuRadiation::new(&gpu.world)) else { return };
        g.set_scatter_capacity(k);
        let g = Arc::new(Mutex::new(g));
        let g2 = g.clone();
        gpu.radiate_hook = Some(Box::new(move |w, sky, light| g2.lock().unwrap().radiate(w, sky, light)));
        for t in 0..9 {
            cpu.step();
            gpu.step();
            same_light(t, &cpu.light, &gpu.light);
            assert_eq!(cpu.hash(), gpu.hash(), "{k} slots, tick {t}");
            assert_eq!(cpu.world.tallies, gpu.world.tallies, "{k} slots, tick {t}");
        }
        let g = g.lock().unwrap();
        assert!(g.scatters > k && g.scatter_capacity >= g.scatters, "the pool grew: {} for {} scatters", g.scatter_capacity, g.scatters);
    }
}

/// Hot stone facing a stone wall 21 clear bricks away, at night: packets
/// cross the bricks a step each and reach the wall with the step cap
/// (rad::MAX_STEPS cells) near, so after the wall reflects them they walk
/// on cell by cell from the cell before it, or stop where the cap finds them.
#[test]
fn light_reflected_by_a_wall_beyond_clear_bricks_is_the_same_on_the_gpu() {
    let make = || {
        let mut w = World::new(184, 48, 32, 9, celsius(18));
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
        for z in 0..32 { for y in 0..48 { w.set(176, y, z, stone) } }
        let hot: Vec<(usize, usize, usize)> = (13..19).flat_map(|z| (21..27).map(move |y| (6, y, z))).collect();
        for &(x, y, z) in &hot { w.set(x, y, z, stone) }
        let mut sim = Sim::new(w, Sky::NIGHT);
        torch(&mut sim, &hot, 9, joules(20_000));
        sim
    };
    compare(make, 9);
}

/// A low sun (7°, on the diagonal) over a wide flat patch: side beams start at
/// a fresh point on their face each tick and cross more than 200 cells
/// before they meet the ground (rad::trace_beam's cap is the box's span).
#[test]
fn low_sun_over_a_wide_patch_is_the_same_on_the_gpu() {
    compare(|| {
        let mut w = World::new(112, 112, 20, 9, celsius(15));
        let subs = w.subs.clone();
        let soil = Cell::solid_of(SOIL, 1000, 150, celsius(15), &subs);
        for y in 0..112 { for x in 0..112 { for z in 0..3 { w.set(x, y, z, soil) } } }
        let e = 7f64.to_radians();
        let d = [e.cos() / 2f64.sqrt(), e.cos() / 2f64.sqrt(), -e.sin()];
        let sun_dir = d.map(|c| (c * 65536.0) as i64);
        Sim::new(w, Sky { sun_w_m2: 900, sun_dir, sky_w_m2: 0, ..Sky::NIGHT })
    }, 3 * STEADY_PARTS);
}

/// The land beyond the box's sides (rad::Horizon) on the GPU: a stone box
/// with a tunnel opening at its side under the stone (closed side cells),
/// under a bright sky.
#[test]
fn a_tunnel_s_mouth_sees_no_sky_on_the_gpu_either() {
    compare(|| {
        let (n, nz) = (24, 32);
        let mut w = World::new(n, n, nz, 11, celsius(10));
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(10), &subs);
        for z in 0..20 { for y in 0..n { for x in 0..n { w.set(x, y, z, stone) } } }
        for z in 8..12 { for y in 10..14 { for x in 0..16 { w.set(x, y, z, Cell::air(celsius(10), &subs)) } } }
        Sim::new(w, Sky { sky_w_m2: 150, ..Sky::NIGHT })
    }, 12);
}

/// A box of a generated valley by its river: the banks rise beyond its
/// sides, so its side cells see a horizon above level, the same on the GPU.
#[test]
fn a_box_in_a_valley_sees_the_same_banks_on_the_gpu() {
    compare(|| {
        use fv_core::gen::{Edits, Generator, Params};
        let g = Generator::new(0x5eed_0f_7a11e7, Params::default());
        let y = 400;
        let rx = g.river_x(y);
        let ground = (0..32).map(|dx| g.height(rx - 8 + dx, y)).min().unwrap();
        let corner = [(rx - 8).div_euclid(8) as i32, (y - 16).div_euclid(8) as i32, (ground - 8).div_euclid(8) as i32];
        let size = [4, 4, 6];
        let mut w = g.world(&Edits::new(), corner, size);
        w.gen = Some(Box::new(fv_core::world::GenSource::new(g.clone(), corner, Edits::new()).with_box(size)));
        Sim::new(w, Sky { sky_w_m2: 150, ..Sky::NIGHT })
    }, 12);
}
