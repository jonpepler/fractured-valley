//! Spike for brief 17: moist air blown over a ridge, with cloud and rain
//! emerging from conservation laws (`water::atmos`).
//!
//! `cargo run --release --bin weather [-- --frames DIR]`
//!
//! A 40 km × 10 km vertical slice (400 m columns, 250 m layers), a ridge
//! 1.2 km high, wind 10 m/s, air at 15 °C at sea level and 85 % humidity.
//! Six hours. Books checked every step: water (in − out − on the ground)
//! and energy (in − out) against the change in the slice.

use std::io::Write;
use std::time::Instant;
use water::atmos::Slice;

fn main() {
    if std::env::args().any(|a| a == "--debug") { debug(); return }
    let args: Vec<String> = std::env::args().collect();
    let frames = args.iter().position(|a| a == "--frames").map(|i| args[i + 1].clone());
    let (nx, nz, dx, dz) = (100usize, 40usize, 400i64, 250i64);
    let mut s = Slice::ridge(nx, nz, dx, dz, 1_200, 4_000, 10, 288_150, 850);
    let vt = 5; // m/s
    let dt = s.max_dt_ms(vt).min(60_000);
    let (w0, e0) = (s.water(), s.energy());
    let hours = 6;
    let steps = hours * 3_600_000 / dt;
    let t = Instant::now();
    if let Some(d) = &frames { std::fs::create_dir_all(d).unwrap() }
    let mut hourly = vec![];
    for k in 0..steps {
        s.step(dt, vt);
        let b = s.books;
        assert_eq!(s.water() + b.water_out + b.rain_ground - b.water_in, w0, "water books at step {k}");
        assert_eq!(s.energy() + b.energy_out - b.energy_in, e0, "energy books at step {k}");
        assert!(s.vap.iter().chain(&s.cld).chain(&s.rain).all(|&v| v >= 0), "negative water at step {k}");
        if (k + 1) * dt % 3_600_000 < dt { hourly.push(s.ground_rain.clone()) }
        if let Some(d) = &frames { if (k + 1) * dt % 120_000 < dt { frame(d, &s, (k + 1) * dt / 60_000) } }
    }
    let wall = t.elapsed().as_secs_f64();
    let cells = (nx * nz) as f64;
    println!("## Moist air over a ridge: cloud and rain from conservation laws\n");
    println!("40 km × 10 km slice, 400 m × 250 m cells ({} × {}), ridge 1.2 km, wind 10 m/s, 15 °C and 85 % humidity at sea level; {} h in {} steps of {:.1} s.\n", nx, nz, hours, steps, dt as f64 / 1000.0);
    println!("Books: water and energy exact at every step (change in the slice = inflow − outflow − rain on the ground), and no store ever negative.\n");
    let area = dx as f64; // m² of ground per column (1 m deep slice)
    let mm = |m: i64| m as f64 / 1e9 / area; // µg of water over dx·1 m → mm
    let last = hourly.last().unwrap();
    println!("Rain on the ground after {hours} h (mm), every 2 km; the ridge's crest is at 20 km:\n");
    println!("| x, km | ground, m | rain, mm |");
    println!("|---|---|---|");
    for i in (0..nx).step_by(5) { println!("| {:.1} | {} | {:.2} |", (i as f64 + 0.5) * dx as f64 / 1e3, s.ground[i], mm(last[i])) }
    let band = |a: usize, b: usize| (a..b).map(|i| mm(last[i])).sum::<f64>() / (b - a) as f64;
    println!("\nMean rain: upwind plain (0–12 km) {:.2} mm; windward slope (12–20 km) {:.2} mm; crest and just past it (20–28 km) {:.2} mm; far lee (32–40 km) {:.2} mm.", band(0, 30), band(30, 50), band(50, 70), band(80, 100));
    println!("Rain falls at 5 m/s from cloud 1–2 km up while the wind carries it at 10 m/s, so it lands a few km past where it formed (spillover); the descending lee air dries the cloud out, and the far lee is the rain shadow.");
    let b = s.books;
    println!("Water brought in: {:.0} t; carried out: {:.0} t; rained out: {:.0} t ({:.1} % of what came in).", b.water_in as f64 / 1e12, b.water_out as f64 / 1e12, b.rain_ground as f64 / 1e12, 100.0 * b.rain_ground as f64 / b.water_in as f64);
    let cloud: i64 = s.cld.iter().sum();
    println!("Cloud water in the slice at the end: {:.1} t.", cloud as f64 / 1e12);
    println!("\nCost: {:.0} ns per cell-step on one thread ({} cells × {} steps in {:.2} s).", wall * 1e9 / (cells * steps as f64), nx * nz, steps, wall);
}

/// A frame: cloud (white) and rain (blue) over the slice, ground brown.
fn frame(dir: &str, s: &Slice, minute: i64) {
    let (nx, nz, px) = (s.nx, s.nz, 8usize);
    let (w, h) = (nx * px, nz * px * 2 + 40);
    let mut img = vec![[20u8, 30, 60]; w * h];
    for k in 0..nz { for i in 0..nx {
        let c = k * nx + i;
        let col = if s.air[c] == 0 { [110, 80, 50] } else {
            let qc = (s.cld[c] as f64 / s.air[c] as f64 * 1e3).min(2.0) / 2.0;
            let qr = (s.rain[c] as f64 / s.air[c] as f64 * 1e3).min(1.0);
            let sky = [40.0 + 60.0 * k as f64 / nz as f64, 70.0 + 60.0 * k as f64 / nz as f64, 140.0];
            let mut p = [sky[0] + (230.0 - sky[0]) * qc, sky[1] + (230.0 - sky[1]) * qc, sky[2] + (235.0 - sky[2]) * qc];
            p = [p[0] * (1.0 - 0.6 * qr), p[1] * (1.0 - 0.3 * qr), p[2] + (255.0 - p[2]) * qr * 0.5];
            [p[0] as u8, p[1] as u8, p[2] as u8]
        };
        for y in 0..px * 2 { for x in 0..px { img[((nz - 1 - k) * px * 2 + y) * w + i * px + x] = col } }
    }}
    // Rain on the ground so far, as bars under the slice.
    let max = s.ground_rain.iter().copied().max().unwrap_or(1).max(1);
    for i in 0..nx { let hgt = (s.ground_rain[i] as f64 / max as f64 * 38.0) as usize; for y in 0..hgt { for x in 0..px { img[(h - 1 - y) * w + i * px + x] = [80, 150, 255] } } }
    let _ = minute;
    let mut f = std::fs::File::create(format!("{dir}/w{:04}.ppm", minute)).unwrap();
    write!(f, "P6\n{w} {h}\n255\n").unwrap();
    f.write_all(&img.iter().flat_map(|p| p.iter().copied()).collect::<Vec<u8>>()).unwrap();
}

#[allow(dead_code)]
pub fn debug() {
    let s = Slice::ridge(100, 40, 400, 250, 1_200, 4_000, 10, 288_150, 850);
    for k in [0usize, 2, 4, 8, 16] {
        let c = k * 100 + 5;
        let t = s.temp_mk(c);
        let qs = s.qsat_mk(t, k);
        println!("k {k}: T {:.2} K, q_v {:.2} g/kg, q_sat {:.2} g/kg, air {}", t as f64 / 1e3, s.vap[c] as f64 / s.air[c] as f64 * 1e3, qs as f64 / 1e3, s.air[c]);
    }
}
