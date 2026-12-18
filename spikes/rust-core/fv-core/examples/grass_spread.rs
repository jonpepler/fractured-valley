//! How fast a flame runs through a strip of grass on soil, 6.4 m along the
//! wind and 1.6 m across: the share of it cured (dead, at `dead` ‰
//! moisture; the rest living, at 1 200 ‰), its moisture and the wind.
//!   cargo run --release -p fv-core --example grass_spread -- 800 80 500 1600
//! (cured share ‰, dead moisture ‰, wind mm/s, ticks)
use fv_core::cell::Cell;
use fv_core::rng::hash;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::rad::Sky;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

fn main() {
    let a: Vec<i64> = std::env::args().skip(1).map(|v| v.parse().unwrap()).collect();
    let (cured, dead, wind, ticks) = (a.first().copied().unwrap_or(800), a.get(1).copied().unwrap_or(80), a.get(2).copied().unwrap_or(500), a.get(3).copied().unwrap_or(1_600) as u64);
    // Rise along x, cells per 1 000 cells (the ground in steps of whole cells).
    let slope = a.get(4).copied().unwrap_or(0);
    // The cured grass's load, per mille of a grass cell's (5 g: 0.5 kg/m²).
    let load = a.get(5).copied().unwrap_or(1_000);
    let h = |x: usize| 2 + (x as i64 * slope / 1_000) as usize;
    let (nx, ny) = (64usize, 16usize);
    let w = World::new(nx, ny, 16 + (64 * slope / 1_000) as usize, 3, celsius(15));
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.flow.wind_mean = [wind, 0];
    let subs = sim.world.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, celsius(15), &subs);
    let live = Cell::solid_of(GRASS, 1000, 1_200, celsius(15), &subs);
    let cure = Cell::solid_of(GRASS, load, dead, celsius(15), &subs);
    for y in 0..ny { for x in 0..nx {
        for z in 0..h(x) { sim.world.set(x, y, z, soil) }
        sim.world.set(x, y, h(x), if (hash(7, x as u64, y as u64, 2) % 1000) < cured as u64 { cure } else { live });
    }}
    fv_core::scene::bond_all(&mut sim.world, fv_core::scene::natural_bonds);
    sim.books = fv_core::ledger::Books::open(&sim.world);
    let full = cure.solid_mass().0.min(live.solid_mass().0);
    let mut seq = 0;
    for t in 0..120 { for y in 7..10 { for x in 2..5 {
        seq += 1;
        sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: h(x) as u16, energy: joules(500) } });
    }}}
    let mut front = Vec::new();
    for t in 1..=ticks {
        sim.step();
        if t % 100 == 0 {
            let burnt: Vec<(usize, usize)> = (0..ny).flat_map(|y| (0..nx).map(move |x| (x, y))).filter(|&(x, y)| sim.world.get(x, y, h(x)).solid_mass().0 * 2 < full).collect();
            let far = burnt.iter().map(|b| b.0).max().unwrap_or(0) as f64 / 10.0;
            front.push((t as f64 / 20.0, far));
            println!("{:5.0} s: {} cells burnt, front {far:.1} m; gaps {} {}", t as f64 / 20.0, burnt.len(), sim.energy_gap(), sim.mass_gap());
        }
    }
    let (a, b) = (front[front.len() / 2], front[front.len() - 1]);
    println!("cured {cured} ‰ at {dead} ‰, wind {wind} mm/s: {:.2} m/min over the last half", (b.1 - a.1) / (b.0 - a.0) * 60.0);
}
