//! The two-level world's fine phases on the GPU (`GpuLevels` in
//! `Sim::level_hook`) give the same sim hash as the CPU every tick — the
//! world's cells, the flow, the coarse level's cells and its registers are
//! all in it — over a quiet two-size box, one in a wind, a grass fire whose
//! regrids change bricks' sizes both ways, and a save and reload part-way.
//! Whole boxes; a sparse world, the generated valley, is in `valley.rs`.
//!
//! `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo test --release -p fv-gpu --test levels`

#[path = "../../../../ci/gpu/need.rs"] mod need_gpu;
use fv_core::cell::Cell;
use fv_core::levels::{Params, Tags};
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;
use fv_gpu::levels::GpuLevels;
use fv_gpu::pool::{shuffled, Mode, PoolDiffusion};

const SOOT: usize = Gas::Soot as usize;

/// A 6.4 × 1.6 × 1.6 m box of air at 15 °C at night, wind `wind` mm/s along +x.
fn air_box(wind: i64) -> Sim {
    let w = World::new(64, 16, 16, 3, celsius(15));
    let mut sim = Sim::new(w, Sky::NIGHT);
    sim.flow.wind_mean = [wind, 0];
    sim
}

/// Bricks whose x (in bricks) is at least `bx0`.
fn from_x(sim: &Sim, bx0: i32) -> Vec<bool> { sim.world.index.keys.iter().map(|k| k[0] >= bx0).collect() }

/// Adds `soot` µg (and `warm` mK of gas temperature) to every cell in the box lo..hi.
fn puff(sim: &mut Sim, lo: [usize; 3], hi: [usize; 3], soot: i64, warm: i64) {
    for z in lo[2]..hi[2] { for y in lo[1]..hi[1] { for x in lo[0]..hi[0] {
        let c = sim.world.get_mut(x, y, z);
        let t = c.gas_temperature();
        c.gas[SOOT] += Mass(soot);
        c.energy = c.gas_capacity() * Temperature(t.0 + warm) + c.latent();
    }}}
    sim.books = fv_core::ledger::Books::open(&sim.world);
}

/// Puts the levels' fine phases on the GPU.
fn install(sim: &mut Sim) -> Option<()> {
    let n = sim.world.bricks();
    let pool = need_gpu::need(PoolDiffusion::with_mode(&sim.world, shuffled(n, 23), Mode::Scratch, true))?;
    sim.level_hook = Some(Box::new(GpuLevels::new(pool)));
    Some(())
}

/// Steps a CPU sim and one with the levels' fine phases on the GPU side by
/// side for `ticks`, comparing the sim hash, the cells, the books and the
/// tallies every tick, and holding the books exact.
fn compare(make: impl Fn() -> Sim, ticks: u64) -> Option<(Sim, Sim)> {
    let (mut a, mut b) = (make(), make());
    install(&mut b)?;
    step_same(&mut a, &mut b, ticks, 0);
    Some((a, b))
}

fn step_same(a: &mut Sim, b: &mut Sim, ticks: u64, from: u64) {
    for t in from + 1..=from + ticks {
        a.step();
        b.step();
        assert!(a.flow == b.flow, "tick {t}: flow differs");
        assert_eq!(a.world.tallies, b.world.tallies, "tick {t}: tallies differ");
        assert_eq!(a.books, b.books, "tick {t}: books differ");
        if let Some(i) = (0..a.world.cells.len()).find(|&i| a.world.cells[i] != b.world.cells[i]) {
            panic!("tick {t}: cell {i} differs\n cpu {:?}\n gpu {:?}", a.world.cells[i], b.world.cells[i]);
        }
        assert_eq!(a.hash(), b.hash(), "tick {t}: sim hash differs");
        assert_eq!((b.energy_gap(), b.mass_gap()), (0, 0), "tick {t}: books not exact");
        assert_eq!(b.first_impossible(), None, "tick {t}: a store went negative");
        let lv = b.levels.as_ref().expect("levels");
        assert_eq!(lv.first_negative, None, "tick {t}: a coarse cell went negative");
    }
}

/// Still air; a warm slab beside the level edge, so heat crosses it and the
/// registers fill, while everything beyond x = 3.2 m sits in 40 cm cells.
fn quiet() -> Sim {
    let mut s = air_box(0);
    puff(&mut s, [16, 0, 0], [32, 16, 16], 0, 10_000);
    let patch = from_x(&s, 4);
    s.enable_levels(Params { regrid_every: 0, ..Params::default() }, &patch);
    s
}

/// A warm, sooty puff carried by a 1 m/s wind through the level edge.
fn windy() -> Sim {
    let mut s = air_box(1_000);
    puff(&mut s, [2, 4, 4], [10, 12, 12], 2_000, 0);
    let patch = from_x(&s, 4);
    s.enable_levels(Params { regrid_every: 0, ..Params::default() }, &patch);
    s
}

/// A 4 m/s wind (several carrying sub-steps a tick) from the coarse half,
/// whose air holds less than a microgram of soot for each ghost: the ghosts
/// show less than they hold (`Levels::carry_scale`).
fn trace() -> Sim {
    let mut s = air_box(-4_000);
    puff(&mut s, [32, 0, 0], [33, 16, 16], 1, 0);
    let patch = from_x(&s, 4);
    s.enable_levels(Params { regrid_every: 0, ..Params::default() }, &patch);
    s
}

/// A warm, sooty puff in a 0.7 m/s wind, the regrids following it (bricks
/// change size both ways while it moves).
fn plume() -> Sim {
    let mut s = air_box(700);
    puff(&mut s, [4, 4, 2], [12, 12, 10], 3_000, 15_000);
    s.enable_levels(Params { tags: Tags { t_spread: 2_000, soot_spread: 200, ..Tags::default() }, ..Params::default() }, &vec![false; 32]);
    s
}

/// A strip of grass lit at one end; the fire's own tags refine bricks ahead
/// of it and let the burnt ground coarsen behind it.
fn grass_fire() -> Sim {
    let mut sim = air_box(1_000);
    let subs = sim.world.subs.clone();
    let grass = Cell::solid_of(GRASS, 1000, 100, celsius(15), &subs);
    for y in 0..16 { for x in 0..64 { sim.world.set(x, y, 0, grass) } }
    sim.books = fv_core::ledger::Books::open(&sim.world);
    let mut seq = 0;
    for t in 0..100 { for y in 0..16 { for x in 2..4 {
        seq += 1;
        sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: 0, energy: joules(400) } });
    }}}
    let start = from_x(&sim, 2);
    sim.enable_levels(Params::default(), &start);
    sim
}

#[test]
fn a_quiet_two_size_box_matches_the_cpu_every_tick() {
    if let Some((_, b)) = compare(quiet, 200) {
        assert!(b.levels.as_ref().unwrap().coarse_bricks() > 0, "bricks stayed coarse");
    }
}

#[test]
fn a_two_size_box_in_a_wind_matches_the_cpu_every_tick() {
    if let Some((mut a, mut b)) = compare(windy, 200) {
        // The register is applied and cleared at each coarse step's end
        // (tick 200 is one), so to see that the wind really drives gas
        // through the edge, step into the next coarse step and look mid-step.
        step_same(&mut a, &mut b, 2, 200);
        let lv = b.levels.as_ref().unwrap();
        assert!(lv.register.iter().any(|r| r.iter().any(|&v| v != 0)), "nothing crossed the edge");
    }
}

#[test]
fn a_trace_of_soot_at_the_edge_matches_the_cpu_every_tick() { compare(trace, 120); }

#[test]
fn a_plume_through_regrids_matches_the_cpu_every_tick() {
    if let Some((_, b)) = compare(plume, 200) {
        assert!(b.levels.as_ref().unwrap().regrids_changed > 0, "no brick changed size");
    }
}

#[test]
fn a_grass_fire_with_size_changes_matches_the_cpu_every_tick() {
    if let Some((_, b)) = compare(grass_fire, 240) {
        assert!(b.world.cells.iter().any(|c| c.lit), "nothing burnt");
        assert!(b.levels.as_ref().unwrap().regrids_changed > 0, "no brick changed size");
    }
}

#[test]
fn a_checkpoint_mid_coarse_step_carries_on_identically_on_the_gpu() {
    let mut a = plume();
    let mut b = plume();
    if install(&mut b).is_none() { return }
    step_same(&mut a, &mut b, 42, 0);
    {
        let lv = b.levels.as_ref().unwrap();
        assert!(lv.sub != 0 && lv.any_coarse(), "mid coarse step, with bricks coarse");
    }
    let saved = fv_core::checkpoint::export(&b);
    drop(b); // the pool with it, before the reloaded sim makes its own
    let mut c = fv_core::checkpoint::import(&saved);
    assert_eq!(a.hash(), c.hash(), "the reload");
    if install(&mut c).is_none() { return }
    step_same(&mut a, &mut c, 60, 42);
}
