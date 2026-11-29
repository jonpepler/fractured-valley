//! A fire in a valley at a size the wind's cost shows: the books, the
//! state hash and ms per tick (research/fluid-audit-2026-11-29). Build with
//! `FV_WIND_FR=4|8` for coarser wind everywhere, or with
//! `--features wind-two-res` and run with `FV_WIND2=1` for coarse wind with a
//! fine window around the fire (`FV_WIND2_FULL=1` makes the window the whole
//! box: the hash must then equal a plain build's).
//!
//!     cargo run --release -p fv-core --features phase-timing --example wind_scale -- 64 32 200
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::units::*;

fn main() {
    let arg = |i: usize, d: usize| std::env::args().nth(i).and_then(|v| v.parse().ok()).unwrap_or(d);
    let (n, nz, ticks) = (arg(1, 64), arg(2, 32), arg(3, 200) as u64);
    let v = fv_core::scene::valley(5, n, nz, 60);
    let (cx, cy) = (v.crib.0.min(n - 4), v.crib.1.min(n - 4));
    let gz = v.ground_at(cx, cy) as u16 + 1;
    let mut sim = Sim::new(v.world, Sky::afternoon());
    for t in 0..40 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: cx as u16, y: cy as u16, z: gz, energy: joules(250) } }) }
    let volatile = |w: &fv_core::world::World| w.cells.iter().map(|c| c.solid[fv_core::cell::VOLATILE].0 as i128).sum::<i128>();
    let v0 = volatile(&sim.world);
    let t0 = std::time::Instant::now();
    for tick in 1..=ticks {
        sim.step();
        assert_eq!(sim.world.first_impossible(), None, "a store went negative at tick {tick}");
        assert_eq!(sim.energy_gap(), 0, "energy books, tick {tick}");
        assert_eq!(sim.mass_gap(), 0, "mass books, tick {tick}");
        if tick % 50 == 0 { println!("tick {tick}: world {:016x} wind {:016x} gap {} {} max wind {} mm/s", sim.world.hash(), { let mut h = fv_core::rng::Hasher::new(0); for v in &sim.flow.vel { for a in v { h.u64(*a as u64) } } h.finish() }, sim.energy_gap(), sim.mass_gap(), sim.flow.max_speed()) }
    }
    let hot = sim.world.cells.iter().filter(|c| c.gas_temperature().0 > sim.world.ambient.0 + 50_000).count();
    println!("RESULT n={n} nz={nz} cells={} fr={} ticks={ticks} ms_per_tick={:.1} burnt_g={:.1} hot_cells={hot} world={:016x}", sim.world.cells.len(), fv_core::flow::FR, t0.elapsed().as_secs_f64() * 1000.0 / ticks as f64, (v0 - volatile(&sim.world)) as f64 * 1e-6, sim.world.hash());
}
