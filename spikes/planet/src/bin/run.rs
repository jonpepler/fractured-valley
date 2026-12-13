//! cargo run --release --bin run -- <days> [out_dir]
//!
//! Runs the planet from rest, checks the books at the end of every day
//! (they're cumulative, so a daily check proves every tick in between;
//! tests/books.rs checks each tick), prints one line per simulated year,
//! and with out_dir writes:
//! - frames.bin: one frame per day from day FRAMES_FROM (default 730),
//!   n × n × 6 f32 (surface T, near-surface air T, u, v at the surface in
//!   K and m/s, rain mm/day, upper-layer u);
//! - zonal.csv: per day and row, zonal means (u and v as true east and
//!   north, see README);
//! - fixed.json: the land mask and heights.
//! THREADS=n uses an n-thread pool; N=128 runs a 128-partition world;
//! R=4 DT=40 runs the 26.2 km level; SPINUP=d starts it from d days of
//! the 105 km level (Planet::refine). Days count from the refinement.
use planet::*;
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: i64 = args.get(1).map(|a| a.parse().unwrap()).unwrap_or(30);
    let out = args.get(2).cloned();
    let frames_from: i64 = std::env::var("FRAMES_FROM").ok().map(|v| v.parse().unwrap()).unwrap_or(730);
    let threads: usize = std::env::var("THREADS").ok().map(|v| v.parse().unwrap()).unwrap_or(0);
    let env = |k: &str, d: i64| std::env::var(k).ok().map(|v| v.parse().unwrap()).unwrap_or(d);
    let p0 = Params::sized(7, env("N", 64) as usize).level(env("R", 1) as usize, env("DT", DT));
    let f0 = p0.f0_nano;
    // SPINUP=d: run the 105 km level for d days first, then refine to R
    let spin = env("SPINUP", 0);
    assert_eq!(spin % YEAR, 0, "SPINUP is whole years, so the run's days stay calendar days");
    let mut p = if spin > 0 && p0.r > 1 {
        let (r, dt) = (p0.r, p0.dt);
        let mut c = Planet::new(p0.clone().level(1, DT)).with_threads(threads);
        for _ in 0..spin * c.tpd() { c.step() }
        println!("spun up {spin} days at 105 km, refined to r = {r}");
        c.refine(r, dt).with_threads(threads)
    } else { Planet::new(p0).with_threads(threads) };
    let n = p.f.n;
    let nn = n * n;
    let (e0, w0, a0) = (p.energy(), p.water(), p.air());
    if let Some(o) = &out { std::fs::create_dir_all(o).unwrap(); write_fixed(&p, o) }
    let mut frames = out.as_ref().map(|o| std::io::BufWriter::new(std::fs::File::create(format!("{o}/frames.bin")).unwrap()));
    let mut zonal = out.as_ref().map(|o| {
        let mut f = std::io::BufWriter::new(std::fs::File::create(format!("{o}/zonal.csv")).unwrap());
        writeln!(f, "day,row,ts_k,ta_k,t2_k,u1_ms,u2_ms,v1_ms,rain_mm_day").unwrap();
        f
    });
    let tpd = p.tpd();
    println!("f0 = {:.3e} s^-1, dt = {} s, {tpd} ticks/day, {n} x {n} cells of {:.2} km", f0 as f64 * 1e-9, p.f.dt, p.f.dx_mm as f64 / 1e6);
    let t0 = std::time::Instant::now();
    let mut rain_day = vec![0i64; nn];
    let (mut ys, mut yr, mut ysun, mut yolr) = (0f64, 0f64, p.sun_total, p.olr_total);
    for d in 0..days {
        for _ in 0..tpd {
            p.step();
            for c in 0..nn { rain_day[c] += p.out.rain[c] }
        }
        check(&p, e0, w0, a0);
        let dg = p.temps();
        let row = |v: &[i64], j: usize| v[j * n..(j + 1) * n].iter().sum::<i64>() as f64 / n as f64;
        ys += dg.ts.iter().sum::<i64>() as f64 / nn as f64 / 1e3;
        yr += rain_day.iter().sum::<i64>() as f64 * 2e-6 / nn as f64;
        let ta: Vec<i64> = (0..nn).map(|c| dg.t1[c] + 6_500 * (2_800 - p.f.zs[c]) / 1000).collect();
        if let Some(z) = zonal.as_mut() {
            for j in 0..n {
                // rows n/4..3n/4 are the globe's far side: east and north point the other way
                let s = if j >= n / 4 && j < 3 * n / 4 { -1.0 } else { 1.0 };
                writeln!(z, "{d},{j},{:.2},{:.2},{:.2},{:.2},{:.2},{:.3},{:.3}", row(&dg.ts, j) / 1e3, row(&ta, j) / 1e3, row(&dg.t2, j) / 1e3,
                    s * row(&p.s.u1, j) / 1e6, s * row(&p.s.u2, j) / 1e6, s * row(&p.s.v1, j) / 1e6, row(&rain_day, j) * 2e-6).unwrap();
            }
        }
        if let Some(f) = frames.as_mut().filter(|_| d >= frames_from) {
            let mut buf = Vec::with_capacity(nn * 24);
            for c in 0..nn {
                let (i, j) = (c % n, c / n);
                let e = j * n + (i + 1) % n;
                let no = ((j + 1) % n) * n + i;
                for v in [dg.ts[c] as f32 / 1e3, ta[c] as f32 / 1e3, (p.s.u1[c] + p.s.u1[e]) as f32 / 2e6, (p.s.v1[c] + p.s.v1[no]) as f32 / 2e6,
                          rain_day[c] as f32 * 2e-6, (p.s.u2[c] + p.s.u2[e]) as f32 / 2e6] {
                    buf.extend_from_slice(&v.to_le_bytes());
                }
            }
            f.write_all(&buf).unwrap();
        }
        rain_day.iter_mut().for_each(|x| *x = 0);
        if (d + 1) % YEAR == 0 || d + 1 == days {
            let nd = ((d % YEAR) + 1) as f64;
            let secs = nd * 86_400.0 * nn as f64;
            let umax = p.s.u1.iter().chain(&p.s.u2).chain(&p.s.v1).chain(&p.s.v2).map(|x| x.abs()).max().unwrap() as f64 / 1e6;
            println!("year {} (to day {}): mean Ts {:.2} K, rain {:.3} mm/day, sunlight in {:.2} W/m2, infrared out {:.2} W/m2, net {:+.3} W/m2, max wind {:.1} m/s",
                d / YEAR + 1, d + 1, ys / nd, yr / nd, (p.sun_total - ysun) as f64 / secs, (p.olr_total - yolr) as f64 / secs,
                ((p.sun_total - ysun) - (p.olr_total - yolr)) as f64 / secs, umax);
            ys = 0.0; yr = 0.0; ysun = p.sun_total; yolr = p.olr_total;
        }
    }
    let el = t0.elapsed().as_secs_f64();
    println!("{days} days in {el:.1} s wall: {:.1} ms per simulated day (incl. daily book checks and output)", el * 1e3 / days as f64);
    println!("books exact at every day end. Open terms: sunlight in {} J, infrared out {} J (per m2, summed over cells). Internal: heat -> kinetic {} J.",
        p.sun_total, p.olr_total, p.ke_total);
}

fn check(p: &Planet, e0: i128, w0: i128, a0: i128) {
    assert_eq!(p.energy() - e0, p.sun_total - p.olr_total, "energy gap at tick {}", p.s.tick);
    assert_eq!(p.water(), w0, "water gap at tick {}", p.s.tick);
    assert_eq!(p.air(), a0, "air gap");
    if let Some((c, what)) = p.first_impossible() { panic!("impossible {what} at cell {c} tick {}", p.s.tick) }
}

fn write_fixed(p: &Planet, o: &str) {
    let n = p.f.n;
    let join = |v: Vec<String>| v.join(",");
    let s = format!("{{\"n\":{n},\"dx_km\":{},\"f0\":{},\"land\":[{}],\"zs\":[{}]}}", p.f.dx_mm as f64 / 1e6, p.p.f0_nano as f64 * 1e-9,
        join(p.f.land.iter().map(|&l| (l as u8).to_string()).collect()), join(p.f.zs.iter().map(|z| z.to_string()).collect()));
    std::fs::write(format!("{o}/fixed.json"), s).unwrap();
}
