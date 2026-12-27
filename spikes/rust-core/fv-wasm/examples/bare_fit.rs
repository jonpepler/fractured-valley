//! Bare open soil, far light against the simulation's, on a 10 cm box
//! (all of it simulated, as `light_check`): the box `light_check` uses,
//! with a patch of its ground cleared to bare soil (the grass and what is
//! on it taken off), the sky held, then over the patch's tops (3 cells in
//! from its edge) the simulation's light and the far light the same cell
//! would get, with the far drawing's sky share. For fitting the far
//! light's sky term on bare tops (WO28: the cleared ground by the dusk
//! clip's campfire read 3–5× darker far than near).
//!
//!   cargo run --release -p fv-wasm --example bare_fit -- s3 s150c 3
use fv_core::cell::Cell;
use fv_core::gen::{Edits, Generator, Params};
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::{NONE, SOIL};
use fv_core::units::celsius;

fn sky_of(spec: &str) -> Sky {
    if let Some(n) = spec.strip_prefix('s') {
        let (n, cloud) = n.strip_suffix('c').map_or((n, false), |n| (n, true));
        return Sky { sky_w_m2: n.parse().unwrap(), clear: !cloud, ..Sky::NIGHT };
    }
    let e: f64 = spec.parse::<f64>().unwrap().to_radians();
    Sky { sun_w_m2: (1000.0 * e.sin().powf(0.6)) as i64, sun_dir: [0.6 * e.cos(), 0.8 * e.cos(), -e.sin()].map(|v| (v * 65_536.0) as i64), sky_w_m2: (60.0 * e.sin().sqrt()) as i64, ..Sky::NIGHT }
}

fn main() {
    for spec in std::env::args().skip(1) {
        let sky = sky_of(&spec);
        let g = Generator::new(7, Params::default());
        let b = fv_core::world::B as i32;
        let n = (100 / b + 1) as i32;
        let (vx, vy) = (g.params().valley_x, 160i64);
        let t = g.trees(vx - 400, vy - 400, vx + 400, vy + 400)[0];
        let (cx, cy) = ((t[0] / b as i64) as i32, (t[1] / b as i64) as i32);
        let (x0, y0) = (cx - n / 2, cy - n / 2);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for by in y0..y0 + n { for bx in x0..x0 + n { let (s, t) = g.column_span(bx, by); lo = lo.min(s); hi = hi.max(t) } }
        let mut w = g.world(&Edits::new(), [x0, y0, lo - 1], [n as usize, n as usize, (hi - lo + 4) as usize]);
        // The patch: 24×24 cells in the box's south-west quarter.
        let (px, py, m) = (w.nx / 4 - 12, w.ny / 4 - 12, 24);
        let subs = w.subs.clone();
        for y in py..py + m { for x in px..px + m {
            let top = (0..w.nz).rev().find(|&z| { let c = w.cells[w.idx(x, y, z)]; c.substance != NONE && c.solid_mass().0 > 0 && c.substance != fv_core::substance::GRASS }).unwrap();
            w.set(x, y, top, Cell::solid_of(SOIL, 1000, 150, celsius(10), &subs));
            for z in top + 1..(top + 6).min(w.nz) { w.set(x, y, z, Cell::air(celsius(10), &subs)) }
        }}
        let mut sim = Sim::new(w, sky);
        println!("{spec}: sun {} W/m², sky {} W/m²", sky.sun_w_m2, sky.sky_w_m2);
        let mut done = 0;
        for at in [40, 200] {
            while done < at { sim.step(); done += 1 }
            let v = fv_wasm::valley::Valley::for_dense(&sim.world, sim.sky);
            let w = &sim.world;
            let (mut k, mut s, mut q, mut sh) = (0.0, 0.0, 0.0, 0.0);
            for y in py + 3..py + m - 3 { for x in px + 3..px + m - 3 {
                let Some(z) = (0..w.nz).rev().find(|&z| w.cells[w.idx(x, y, z)].substance == SOIL && w.cells[w.idx(x, y, z)].solid_mass().0 > 0) else { continue };
                let (gx, gy, gz) = (x as i64, y as i64, z as i64);
                let Some(ql) = v.quiet_light(&sim, gx, gy, gz) else { continue };
                let (_, _, parts) = v.quiet_parts(&sim, gx, gy, gz).unwrap();
                let sl = fv_core::view::cell_view(w, &sim.light, w.idx(x, y, z)).light;
                k += 1.0; s += sl.iter().sum::<f32>() as f64; q += ql.iter().sum::<f32>() as f64; sh += parts[1] as f64;
            }}
            println!("  tick {at}: {k} bare tops, simulation {:.4}, far {:.4}, far/sim ×{:.2}; far sky share {:.3}", s / k, q / k, q / s.max(1e-12), sh / k);
        }
    }
}
