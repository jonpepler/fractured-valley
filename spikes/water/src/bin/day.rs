//! A day of weather over 128 m of the generated valley, drawn as layers:
//! water depth, temperature, snow, and ice with soil moisture.
//!
//! `cargo run --release --bin day [-- --frames DIR]`
//!
//! The weather here is a **test script** (until brief 17's atmosphere
//! exists), not a game mechanism:
//! - 00–06 h: clear night at −8 °C;
//! - 06–09 h: snow, 5 mm/h of water, at −2 °C;
//! - 09–18 h: sun (500 W/m² at noon), air +6 °C;
//! - 18–24 h: rain, 8 mm/h, at +4 °C.
//!
//! It runs together:
//! - the surface layer at 1.6 m with sub-grid curves, its hollows filled to
//!   spill height (dead below);
//! - Green–Ampt soil (loam);
//! - ice and snow by enthalpy, with flowing water carrying its heat.
//!
//! Books (water and energy) are checked every step.

use std::io::Write;
use water::ice::{state, Frost, Sky, T_M};
use water::soil::{Soil, SoilType};
use water::terrain::{fill_to_spill, generator, sample};
use water::{Grid, Open};

const SIDE: i64 = 4; // 40 cm samples
const N: usize = 320; // 128 m
const S: usize = 4; // 1.6 m columns

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let frames = args.iter().position(|a| a == "--frames").map(|i| args[i + 1].clone());
    let gen = generator(1);
    let lat = sample(&gen, 5_000 - 640, 3_000, N, SIDE);
    let fill = fill_to_spill(&lat.ground, N);
    let area = (SIDE * 100) * (SIDE * 100);
    let n = N / S;
    let mut g = Grid::from_samples(n, n, S, &lat.ground, SIDE * 100 * S as i64, 16, 4).with_dead_below_spill(&fill, &lat.ground, S, area);
    g.open = Open { x0: true, x1: true, y0: true, y1: true };
    for c in 0..n * n { g.m[c] = g.dead[c] }
    let mut soil = Soil::new(&g, SoilType { depth: 500_000, ..SoilType::LOAM }, 0, 300, 0);
    for w in soil.w.iter_mut() { *w = 200 * 500_000 / 1_000 * g.dx * g.dx } // moist: 0.20
    let mut fr = Frost::new(&g, T_M + 4_000);
    let (w0, e0) = (fr.water_total(&g) + soil.w.iter().map(|&v| v as i128).sum::<i128>(), fr.energy_total());
    let mut e_out_edges = 0i128; // heat carried off the map by water
    let mut e_into_soil = 0i128; // heat carried into the soil by water soaking in
    let dt = 30_000; // ms
    let sigma = 5.670374e-8f64;
    if let Some(d) = &frames { std::fs::create_dir_all(d).unwrap() }
    let mut log = vec![];
    for step in 0..(24 * 3_600_000 / dt) {
        let t_h = step as f64 * dt as f64 / 3.6e6;
        let (t_air, sun, precip) = if t_h < 6.0 { (-8_000, 0, 0) } else if t_h < 9.0 { (-2_000, 0, 5_000) } else if t_h < 18.0 { (6_000, (500.0 * (std::f64::consts::PI * (t_h - 9.0) / 9.0).sin()) as i64, 0) } else { (4_000, 0, 8_000) };
        let t_air = T_M + t_air;
        // Clear night: a cold sky (0.7 of the air's emission); cloudy: 0.95.
        let lw = if t_h < 6.0 || (9.0..18.0).contains(&t_h) { 0.75 } else { 0.95 };
        let sky = Sky { t_air, sun: sun * 1_000, sky_lw: (lw * sigma * (t_air as f64 / 1e3).powi(4) * 1e3) as i64, h_conv: 8_000, precip_um_per_h: precip };
        fr.before_flow(&g);
        g.step(dt);
        e_out_edges += fr.carry(&g);
        // Soil takes water from the surface; the water's heat goes with it.
        let before = g.m.clone();
        soil.step(&mut g, dt, 0);
        for c in 0..n * n {
            let taken = before[c] - g.m[c];
            if taken > 0 && before[c] > 0 {
                let e = (fr.water_e[c] as i128 * taken as i128 / before[c] as i128) as i64;
                fr.water_e[c] -= e;
                e_into_soil += e as i128;
            }
        }
        fr.step(&mut g, sky, dt);
        let water = fr.water_total(&g) + soil.w.iter().map(|&v| v as i128).sum::<i128>();
        assert_eq!(water + g.books.outflow - fr.books.precip_m, w0, "water books at step {step}");
        assert_eq!(fr.energy_total() + e_out_edges + e_into_soil - fr.books.from_air - fr.books.precip_e, e0, "energy books at step {step}");
        assert_eq!(g.stats.negative, 0);
        if step % 120 == 119 {
            let snow: i64 = fr.snow.iter().sum();
            let ice: i64 = fr.ice.iter().sum();
            let liquid = g.total() as i64;
            log.push((t_h + 1.0 / 120.0 * 120.0 * dt as f64 / 3.6e6, liquid, ice, snow, g.books.outflow, soil.books.infiltrated));
        }
        if let Some(d) = &frames { if step % 20 == 19 { draw(d, (step / 20) as usize, &g, &fr, &soil, t_h, &lat.ground) } }
    }
    println!("## A day over 128 m of the valley: surface water, soil, ice and snow together\n");
    println!("1.6 m columns with sub-grid curves; hollows filled to spill height; loam 0.5 m deep at 20 % moisture; 30 s steps. Weather is a test script (night −8 °C; snow 06–09 h; sun 09–18 h at +6 °C; rain 18–24 h at +4 °C).\n");
    println!("Books exact every step: water (surface + ice + snow + soil + edge outflow − precipitation) and energy (enthalpy + heat carried off the map or into the soil − exchange with the air − precipitation's enthalpy).\n");
    println!("| hour | liquid, m³ | ice, m³ (water) | snow, m³ (water) | run off the map, m³ | soaked in, m³ |");
    println!("|---|---|---|---|---|---|");
    for (h, l, i, s, o, inf) in &log { if (*h as i64) % 3 == 0 || *h as i64 == 24 { println!("| {:.0} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} |", h, *l as f64 / 1e12, *i as f64 / 1e12, *s as f64 / 1e12, *o as f64 / 1e12, *inf as f64 / 1e12) } }
}

fn draw(dir: &str, k: usize, g: &Grid, fr: &Frost, soil: &Soil, t_h: f64, ground: &[i64]) {
    let n = g.nx;
    let px = 4; // pixels per column
    let w = 2 * n * px + 6;
    let mut img = vec![[16u8, 16, 16]; w * w];
    for c in 0..n * n {
        let (i, j) = (c % n, c / n);
        let z = (0..16).map(|q| ground[(j * S + q / 4) * N + i * S + q % 4]).sum::<i64>() / 16;
        let zx = (0..16).map(|q| ground[(j * S + q / 4) * N + (i + 1).min(n - 1) * S + q % 4]).sum::<i64>() / 16;
        let shade = (128 + (zx - z) / 3_000).clamp(50, 210) as u8;
        let gray = [shade, shade, shade];
        let depth = g.stage(c) - g.cells[c].z[0];
        // 1: water depth.
        let p1 = if g.m[c] > g.dead[c] / 2 && depth > 2_000 { let t = (depth as f64 / 1.5e6).min(1.0); [(40.0 * (1.0 - t)) as u8, (140.0 - 90.0 * t) as u8, (230.0 - 80.0 * t) as u8] } else { gray };
        // 2: temperature of what's on top (snow, ice, water), blue below 0 °C, red above.
        let tt = if fr.snow[c] > 0 { Some(state(fr.snow[c], fr.snow_e[c]).0) } else if fr.ice[c] > 0 { Some(T_M) } else if g.m[c] > 0 { Some(state(g.m[c], fr.water_e[c]).0) } else { None };
        let p2 = match tt { Some(t) if t == T_M => [235, 235, 235], Some(t) => { let d = ((t - T_M) as f64 / 8_000.0).clamp(-1.0, 1.0); if d < 0.0 { [(200.0 * (1.0 + d)) as u8, (200.0 * (1.0 + d)) as u8, 255] } else { [255, (200.0 * (1.0 - d)) as u8, (200.0 * (1.0 - d)) as u8] } } None => gray };
        // 3: snow depth (water equivalent).
        let swe = fr.snow[c] / (g.dx * g.dx); // µm
        let p3 = if swe > 100 { let t = (swe as f64 / 15_000.0).min(1.0); [(150.0 + 105.0 * t) as u8, (150.0 + 105.0 * t) as u8, (170.0 + 85.0 * t) as u8] } else { gray };
        // 4: ice (cyan) over soil moisture (brown→green).
        let p4 = if fr.ice[c] > 0 { let t = (fr.ice_um(g, c) as f64 / 40_000.0).min(1.0); [(100.0 + 100.0 * t) as u8, 230, 255] } else { let th = soil.theta(g, c) as f64; let t = ((th - 150.0) / 313.0).clamp(0.0, 1.0); [(140.0 - 100.0 * t) as u8, (100.0 + 80.0 * t) as u8, (60.0 + 40.0 * t) as u8] };
        for (p, (ox, oy)) in [p1, p2, p3, p4].iter().zip([(0, 0), (n * px + 6, 0), (0, n * px + 6), (n * px + 6, n * px + 6)]) {
            for y in 0..px { for x in 0..px { img[(oy + (n - 1 - j) * px + y) * w + ox + i * px + x] = *p } }
        }
    }
    let _ = t_h;
    let mut f = std::fs::File::create(format!("{dir}/d{k:04}.ppm")).unwrap();
    write!(f, "P6\n{w} {w}\n255\n").unwrap();
    f.write_all(&img.iter().flat_map(|p| p.iter().copied()).collect::<Vec<u8>>()).unwrap();
}
