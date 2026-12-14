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
//! With out_dir it checkpoints every 5 days (checkpoint.bin) and, run again
//! with the same arguments, resumes from it.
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
    // a checkpoint in out_dir (written every 5 days) resumes the run where it stopped
    let ck = out.as_ref().map(|o| format!("{o}/checkpoint.bin")).filter(|f| std::path::Path::new(f).exists());
    let mut p = if ck.is_some() { Planet::new(p0.clone()).with_threads(threads) } else if spin > 0 && p0.r > 1 {
        let (r, dt) = (p0.r, p0.dt);
        let mut c = Planet::new(p0.clone().level(1, DT)).with_threads(threads);
        for _ in 0..spin * c.tpd() { c.step() }
        println!("spun up {spin} days at 105 km, refined to r = {r}");
        c.refine(r, dt).with_threads(threads)
    } else { Planet::new(p0).with_threads(threads) };
    let n = p.f.n;
    let nn = n * n;
    let (mut e0, mut w0, mut a0) = (p.energy(), p.water(), p.air());
    let mut ys_yr = (0f64, 0f64);
    let mut d_start = 0i64;
    let mut lens = (0u64, 0u64);
    if let Some(f) = &ck {
        let c = Checkpoint::load(f);
        p.s = c.s; p.sun_total = c.sun; p.olr_total = c.olr; p.ke_total = c.ke;
        (e0, w0, a0) = (c.e0, c.w0, c.a0);
        ys_yr = (c.ys, c.yr);
        d_start = c.day;
        lens = (c.zonal_len, c.frames_len);
        println!("resumed from the checkpoint at day {d_start}");
    }
    if let Some(o) = &out { std::fs::create_dir_all(o).unwrap(); write_fixed(&p, o) }
    // on resume, cut the outputs back to their lengths at the checkpoint and append
    let open = |path: String, len: u64| -> std::fs::File {
        if ck.is_some() {
            let f = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
            f.set_len(len).unwrap();
            std::fs::OpenOptions::new().append(true).open(&path).unwrap()
        } else { std::fs::File::create(&path).unwrap() }
    };
    let mut frames = out.as_ref().map(|o| std::io::BufWriter::new(open(format!("{o}/frames.bin"), lens.1)));
    let mut zonal = out.as_ref().map(|o| {
        let mut f = std::io::BufWriter::new(open(format!("{o}/zonal.csv"), lens.0));
        if ck.is_none() { writeln!(f, "day,row,ts_k,ta_k,t2_k,u1_ms,u2_ms,v1_ms,rain_mm_day,sea_ice_frac,land_ts_k").unwrap() }
        f
    });
    let tpd = p.tpd();
    println!("f0 = {:.3e} s^-1, dt = {} s, {tpd} ticks/day, {n} x {n} cells of {:.2} km", f0 as f64 * 1e-9, p.f.dt, p.f.dx_mm as f64 / 1e6);
    let t0 = std::time::Instant::now();
    let mut rain_day = vec![0i64; nn];
    let (mut ys, mut yr) = ys_yr;
    // the year's sunlight and infrared so far: the totals at the year's start
    let (mut ysun, mut yolr) = match &ck { Some(f) => { let c = Checkpoint::load(f); (c.ysun, c.yolr) } None => (p.sun_total, p.olr_total) };
    for d in d_start..days {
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
                // sea ice: the share of the row's sea cells below freezing; land: the mean over its land cells
                let cells = j * n..(j + 1) * n;
                let sea: Vec<usize> = cells.clone().filter(|&c| !p.f.land[c]).collect();
                let lnd: Vec<usize> = cells.filter(|&c| p.f.land[c]).collect();
                let ice = if sea.is_empty() { f64::NAN } else { sea.iter().filter(|&&c| dg.ts[c] < T_FREEZE).count() as f64 / sea.len() as f64 };
                let lts = if lnd.is_empty() { f64::NAN } else { lnd.iter().map(|&c| dg.ts[c] as f64).sum::<f64>() / lnd.len() as f64 / 1e3 };
                writeln!(z, "{d},{j},{:.2},{:.2},{:.2},{:.2},{:.2},{:.3},{:.3},{:.3},{:.2}", row(&dg.ts, j) / 1e3, row(&ta, j) / 1e3, row(&dg.t2, j) / 1e3,
                    s * row(&p.s.u1, j) / 1e6, s * row(&p.s.u2, j) / 1e6, s * row(&p.s.v1, j) / 1e6, row(&rain_day, j) * 2e-6, ice, lts).unwrap();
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
        if let (Some(o), true) = (&out, (d + 1) % 5 == 0 && d + 1 < days) {
            let zl = { let z = zonal.as_mut().unwrap(); z.flush().unwrap(); z.get_ref().metadata().unwrap().len() };
            let fl = { let f = frames.as_mut().unwrap(); f.flush().unwrap(); f.get_ref().metadata().unwrap().len() };
            let c = Checkpoint { day: d + 1, s: p.s.clone(), sun: p.sun_total, olr: p.olr_total, ke: p.ke_total, e0, w0, a0,
                ys: if (d + 1) % YEAR == 0 { 0.0 } else { ys }, yr: if (d + 1) % YEAR == 0 { 0.0 } else { yr },
                ysun: if (d + 1) % YEAR == 0 { p.sun_total } else { ysun }, yolr: if (d + 1) % YEAR == 0 { p.olr_total } else { yolr },
                zonal_len: zl, frames_len: fl };
            c.save(&format!("{o}/checkpoint.bin"));
        }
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

/// Everything needed to carry on a run: the state, the books' totals and
/// starting values, the year's running sums, and the outputs' lengths.
struct Checkpoint { day: i64, s: State, sun: i128, olr: i128, ke: i128, e0: i128, w0: i128, a0: i128, ys: f64, yr: f64, ysun: i128, yolr: i128, zonal_len: u64, frames_len: u64 }

impl Checkpoint {
    fn fields(s: &State) -> [&Vec<i64>; 13] { [&s.m1, &s.m2, &s.h1, &s.h2, &s.q, &s.hs, &s.soil, &s.sea, &s.river, &s.u1, &s.v1, &s.u2, &s.v2] }
    fn save(&self, path: &str) {
        let mut b: Vec<u8> = Vec::new();
        for v in [self.day, self.s.tick, self.s.m1.len() as i64] { b.extend_from_slice(&v.to_le_bytes()) }
        for v in [self.sun, self.olr, self.ke, self.e0, self.w0, self.a0, self.ysun, self.yolr] { b.extend_from_slice(&v.to_le_bytes()) }
        for v in [self.ys, self.yr] { b.extend_from_slice(&v.to_le_bytes()) }
        for v in [self.zonal_len, self.frames_len] { b.extend_from_slice(&v.to_le_bytes()) }
        for f in Self::fields(&self.s) { for &x in f.iter() { b.extend_from_slice(&x.to_le_bytes()) } }
        let tmp = format!("{path}.tmp");
        std::fs::write(&tmp, &b).unwrap();
        std::fs::rename(&tmp, path).unwrap(); // atomic: a kill mid-write keeps the old checkpoint
    }
    fn load(path: &str) -> Checkpoint {
        let b = std::fs::read(path).unwrap();
        let mut k = 0;
        let mut i64n = || { let v = i64::from_le_bytes(b[k..k + 8].try_into().unwrap()); k += 8; v };
        let (day, tick, nn) = (i64n(), i64n(), i64n() as usize);
        let mut k = 24;
        let mut i128n = || { let v = i128::from_le_bytes(b[k..k + 16].try_into().unwrap()); k += 16; v };
        let (sun, olr, ke, e0, w0, a0, ysun, yolr) = (i128n(), i128n(), i128n(), i128n(), i128n(), i128n(), i128n(), i128n());
        let mut k = 24 + 8 * 16;
        let mut f64n = || { let v = f64::from_le_bytes(b[k..k + 8].try_into().unwrap()); k += 8; v };
        let (ys, yr) = (f64n(), f64n());
        let mut k = 24 + 8 * 16 + 16;
        let mut u64n = || { let v = u64::from_le_bytes(b[k..k + 8].try_into().unwrap()); k += 8; v };
        let (zonal_len, frames_len) = (u64n(), u64n());
        let k0 = 24 + 8 * 16 + 16 + 16;
        let field = |f: usize| -> Vec<i64> { (0..nn).map(|c| { let o = k0 + (f * nn + c) * 8; i64::from_le_bytes(b[o..o + 8].try_into().unwrap()) }).collect() };
        let s = State { tick, m1: field(0), m2: field(1), h1: field(2), h2: field(3), q: field(4), hs: field(5), soil: field(6), sea: field(7), river: field(8),
            u1: field(9), v1: field(10), u2: field(11), v2: field(12) };
        Checkpoint { day, s, sun, olr, ke, e0, w0, a0, ys, yr, ysun, yolr, zonal_len, frames_len }
    }
}
