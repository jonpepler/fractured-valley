//! The seam between the simulation's light (refined ground) and the view's
//! quiet light, by the sun's height: a patch of the generated valley
//! refined, the sky set, the simulation run till its light is all under
//! it, then over the patch's open tops (away from its edges) the mean light
//! each gives, W/m² summed over the bands.
//!
//!   cargo run --release -p fv-wasm --example seam_sky -- 30 4 -2 -9 cloud
//!   (`cloud`: an overcast noon, 150 W/m² of skylight alone; `half`: half
//!   cloud, the sun 45° up at 450 W/m² and 100 W/m² of skylight)
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled};
use fv_core::view::AIR;
fn sky_at(elev: f64) -> Sky {
    let up = elev.to_radians().sin();
    if up <= 0.02 {
        let tw = 3.0 * 10f64.powf(-(-up.asin().to_degrees()) / 3.0);
        let mut s = Sky::NIGHT;
        if tw >= 1.0 { s.sky_w_m2 = tw.round() as i64 } else if tw * 1e6 >= 1.0 { s.moon_uw_m2 = (tw * 1e6) as i64 }
        return s;
    }
    let h = elev.to_radians().cos();
    Sky { sun_w_m2: (1000.0 * up.powf(0.6)) as i64, sun_dir: [0.6 * h, 0.8 * h, -up].map(|v| (v * 65_536.0) as i64), sky_w_m2: (60.0 * up.sqrt()) as i64, ..Sky::NIGHT }
}
/// Cells left out round the patch's edge (the simulation lights a light
/// window's sunward sides as open to a low sun).
const M: usize = 12;

fn main() {
    for e in std::env::args().skip(1) {
        let (cloud, half) = (e == "cloud", e == "half");
        let elev: f64 = if cloud { 60.0 } else if half { 45.0 } else { e.parse().unwrap() };
        let (mut sim, mut v) = fv_wasm::valley::build(40, 7);
        let (cx, cy) = (sim.world.nx / 2, sim.world.ny / 2);
        let top = |sim: &fv_core::sim::Sim, x: usize, y: usize| (0..sim.world.nz).rev().find(|&z| v.quiet_light(sim, x as i64, y as i64, z as i64).is_some()).unwrap();
        let mut n = 0;
        for d in 0..25 { let (x, y) = (cx - 16 + d % 5 * 8, cy - 16 + d / 5 * 8); let z = top(&sim, x, y) + 3; sim.schedule(Scheduled { tick: sim.world.tick, peer: 0, seq: n, command: Command::Put { x: x as u16, y: y as u16, z: z as u16, fill: fv_core::sim::Fill::Air, t: fv_core::units::celsius(10) } }); n += 1 }
        sim.step();
        sim.sky = if cloud { Sky { sky_w_m2: 150, clear: false, ..Sky::NIGHT } } else if half { Sky { sun_w_m2: 450, sky_w_m2: 100, clear: false, ..sky_at(45.0) } } else { sky_at(elev) };
        for _ in 0..8 { sim.step() }
        let (view, _) = v.view(&sim);
        let (mut s, mut q, mut k) = (0.0f64, 0.0f64, 0);
        let mut by = [(0.0f64, 0.0f64, 0usize); 2];
        for z in 0..view.nz - 1 { for y in M..view.ny.saturating_sub(M) { for x in M..view.nx.saturating_sub(M) {
            let c = &view.cells[(z * view.ny + y) * view.nx + x];
            if c.kind == AIR || view.cells[((z + 1) * view.ny + y) * view.nx + x].kind != AIR { continue }
            let (gx, gy, gz) = (view.at[0] as i64 + x as i64, view.at[1] as i64 + y as i64, view.at[2] as i64 + z as i64);
            let Some(l) = v.quiet_light(&sim, gx, gy, gz) else { continue };
            s += c.light.iter().sum::<f32>() as f64; q += l.iter().sum::<f32>() as f64; k += 1;
            let b = &mut by[(c.kind == fv_core::view::POROUS) as usize];
            b.0 += c.light.iter().sum::<f32>() as f64; b.1 += l.iter().sum::<f32>() as f64; b.2 += 1;
        }}}
        println!("sun {elev:5.1}°: {k} refined open tops: simulation {:.4} W/m², quiet light {:.4} W/m², ×{:.2}", s / k.max(1) as f64, q / k.max(1) as f64, q / s.max(1e-12));
        for (name, b) in ["solid tops (soil, stone)", "grass and leaves"].iter().zip(by) { println!("    {name}: {}: simulation {:.4}, quiet light {:.4}, ×{:.2}", b.2, b.0 / b.2.max(1) as f64, b.1 / b.2.max(1) as f64, b.1 / b.0.max(1e-12)) }
    }
}
