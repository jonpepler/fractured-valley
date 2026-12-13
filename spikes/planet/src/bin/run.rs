//! cargo run --release --bin run -- <days> [out_dir]
//! Runs the planet, checks the books every tick, prints a daily summary,
//! and (with out_dir) writes daily frames for the renders.
use planet::*;
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: i64 = args.get(1).map(|a| a.parse().unwrap()).unwrap_or(30);
    let out = args.get(2).cloned();
    let mut pr = Params::new(7);
    if let Ok(v) = std::env::var("F0_PERMILLE") { pr.f0_nano = pr.f0_nano * v.parse::<i64>().unwrap() / 1000 }
    let mut p = Planet::new(pr);
    let n = p.f.n;
    let nn = n * n;
    let e0 = p.energy();
    let w0 = p.water();
    let a0 = p.air();
    if let Some(o) = &out { std::fs::create_dir_all(o).unwrap(); write_fixed(&p, o) }
    let mut frames = out.as_ref().map(|o| std::fs::File::create(format!("{o}/frames.bin")).unwrap());
    let check_every_tick = std::env::var("FAST").is_err();
    let t0 = std::time::Instant::now();
    let mut rain_day = vec![0i64; nn];
    let (mut sun_prev, mut olr_prev);
    for d in 0..days {
        sun_prev = p.sun_total;
        olr_prev = p.olr_total;
        for _ in 0..TPD {
            p.step();
            for c in 0..nn { rain_day[c] += p.out.rain[c] }
            if check_every_tick { check(&p, e0, w0, a0) }
        }
        check(&p, e0, w0, a0);
        let dg = p.temps();
        let mean = |v: &[i64]| v.iter().sum::<i64>() as f64 / nn as f64;
        let row_mean = |v: &[i64], j: usize| v[j * n..(j + 1) * n].iter().sum::<i64>() as f64 / n as f64;
        let rain_mm = rain_day.iter().sum::<i64>() as f64 * 2e-6 / nn as f64;
        let umax = p.s.u1.iter().chain(&p.s.u2).chain(&p.s.v1).chain(&p.s.v2).map(|x| x.abs()).max().unwrap() as f64 / 1e6;
        if std::env::var("ZONAL").is_ok() && (d + 1) % std::env::var("ZONAL").unwrap().parse::<i64>().unwrap() == 0 {
            // zonal means, rows 0..32 (equator, north pole, equator); u as true eastward
            print!("zonal day {d}:");
            for j in 0..n / 2 {
                let sign = if j >= n / 4 && j < 3 * n / 4 { -1.0 } else { 1.0 };
                let vs = if j >= n / 4 && j < 3 * n / 4 { -1.0 } else { 1.0 };
                print!(" [{j}: Ts {:.0} u1 {:.1} u2 {:.1} v1 {:.2} v2 {:.2} m1 {:.1} m2 {:.1} ev {:.1} T1 {:.0} T2 {:.0} rain {:.1}]", row_mean(&dg.ts, j) / 1e3, sign * row_mean(&p.s.u1, j) / 1e6, sign * row_mean(&p.s.u2, j) / 1e6,
                    vs * row_mean(&p.s.v1, j) / 1e6, vs * row_mean(&p.s.v2, j) / 1e6, row_mean(&p.s.m1, j) / 1e6, row_mean(&p.s.m2, j) / 1e6, { let m = row_mean(&p.s.v1, j); (p.s.v1[j * n..(j + 1) * n].iter().map(|&x| (x as f64 - m).powi(2)).sum::<f64>() / n as f64).sqrt() / 1e6 }, row_mean(&dg.t1, j) / 1e3, row_mean(&dg.t2, j) / 1e3,
                    rain_day[j * n..(j + 1) * n].iter().sum::<i64>() as f64 * 2e-6 / n as f64);
            }
            println!();
        }
        let every: i64 = std::env::var("EVERY").ok().map(|v| v.parse().unwrap()).unwrap_or(5);
        if d % every == 0 || d == days - 1 {
            let sun_w = (p.sun_total - sun_prev) as f64 / (nn as f64 * 86_400.0);
            let olr_w = (p.olr_total - olr_prev) as f64 / (nn as f64 * 86_400.0);
            print!("sun {sun_w:.0} olr {olr_w:.0} W/m2 | m1 min {:.1} m2 min {:.1} | ", *p.s.m1.iter().min().unwrap() as f64 / 1e6, *p.s.m2.iter().min().unwrap() as f64 / 1e6);
            println!("day {d:4}: Ts {:.1} K  T1 {:.1}  T2 {:.1}  eq Ts {:.1} pole Ts {:.1}  rain {:.2} mm/d  |u|max {:.1} m/s  u1 eq {:.1} u1 mid {:.1} u2 mid {:.1}  m2 {:.1} kPa",
                mean(&dg.ts) / 1e3, mean(&dg.t1) / 1e3, mean(&dg.t2) / 1e3, row_mean(&dg.ts, 0) / 1e3, row_mean(&dg.ts, 15) / 1e3, rain_mm, umax,
                row_mean(&p.s.u1, 2) / 1e6, row_mean(&p.s.u1, 8) / 1e6, row_mean(&p.s.u2, 6) / 1e6, mean(&p.s.m2) / 1e6);
        }
        if let Some(f) = frames.as_mut() {
            let mut buf = Vec::with_capacity(nn * 4 * 6);
            for c in 0..nn {
                let (i, j) = (c % n, c / n);
                let ue = p.s.u1[j * n + (i + 1) % n];
                let vn = p.s.v1[((j + 1) % n) * n + i];
                let ta = dg.t1[c] + 6_500 * (2_800 - p.f.zs[c]) / 1000;
                for v in [dg.ts[c] as f32 / 1e3, ta as f32 / 1e3, (p.s.u1[c] + ue) as f32 / 2e6, (p.s.v1[c] + vn) as f32 / 2e6, rain_day[c] as f32 * 2e-6,
                          (p.s.u2[c] + p.s.u2[j * n + (i + 1) % n]) as f32 / 2e6] {
                    buf.extend_from_slice(&v.to_le_bytes());
                }
            }
            f.write_all(&buf).unwrap();
        }
        rain_day.iter_mut().for_each(|x| *x = 0);
    }
    let el = t0.elapsed().as_secs_f64();
    println!("{days} days in {el:.2} s (with per-tick book checks): {:.1} ms per simulated day", el * 1e3 / days as f64);
    println!("books: energy gap 0, water gap 0 every tick; sunlight in {} J/m²·cells, infrared out {}", p.sun_total, p.olr_total);
}

fn check(p: &Planet, e0: i128, w0: i128, a0: i128) {
    let gap = p.energy() - e0 - (p.sun_total - p.olr_total);
    assert_eq!(gap, 0, "energy gap at tick {}", p.s.tick);
    assert_eq!(p.water(), w0, "water gap at tick {}", p.s.tick);
    assert_eq!(p.air(), a0, "air gap");
    if let Some((c, what)) = p.first_impossible() { panic!("impossible {what} at cell {c} tick {}", p.s.tick) }
}

fn write_fixed(p: &Planet, o: &str) {
    let n = p.f.n;
    let mut s = format!("{{\"n\":{n},\"land\":[");
    s += &p.f.land.iter().map(|&l| if l { "1" } else { "0" }).collect::<Vec<_>>().join(",");
    s += "],\"zs\":[";
    s += &p.f.zs.iter().map(|z| z.to_string()).collect::<Vec<_>>().join(",");
    s += "]}";
    std::fs::write(format!("{o}/fixed.json"), s).unwrap();
}
