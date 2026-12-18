//! Feedback strengths (WO18b step 1): how much the top-of-air budget
//! changes per kelvin of warming, split into its parts, and the total.
//!
//! cargo run --release --example feedback -- <days> <out.csv>
//!
//! Start: CK=<checkpoint.bin from the run tool> (with the run's N, R, DT),
//! else from rest. SUN_PM scales the sunlight (permille, default 1000), for
//! a forced run whose drift against an unforced one gives the total feedback
//! (the Gregory method). THREADS=n as in the run tool. The books are checked
//! every day, as in the run tool.
//!
//! Each day it takes the state at the day's end and recomputes each cell's
//! sunlight absorbed and infrared to space with the tick's own radiation
//! formulas (a copy of the radiation part of `cell`, checked against the
//! tick's own totals), for perturbed copies of the state:
//! - planck: surface and both layers 1 K warmer, vapour unchanged;
//! - vapour: the vapour raised to keep the lower layer's relative humidity
//!   at 1 K warmer, temperatures unchanged: the emissivity's response;
//! - albedo: land 1 K warmer (snow), and the sea given 1 K of open-water
//!   heat (ice melts if it is within that of melting): the surface's
//!   reflection.
//!
//! The cloud is held at the state's own in all three. What's left of the
//! total (Gregory) is the cloud's response plus the change in the vertical
//! temperature profile.
//!
//! Every global mean is given twice: over cells (the torus, area uniform
//! in latitude) and weighted by cos(latitude), as a sphere would weigh it
//! (columns ending `_cos`; net_cos is the day's last tick only).
//!
//! The kernels are written as W/m² per K, positive = amplifying (more net
//! heat in when warmer). Nothing here changes the model.
use planet::fixed::md;
use planet::*;
use std::io::Write;

/// Sunlight absorbed and infrared to space (J/m² over `dt`), as in `cell`.
#[allow(clippy::too_many_arguments)]
fn rad(f: &Fixed, q: i64, cloud: i64, t1: i64, t2: i64, ts: i64, ts_alb: i64, ice: bool, land: bool, j: usize, day: usize, dt: i64) -> (i64, i64) {
    let n = f.n;
    let sun_top = f.insol[day * n + j] * dt / 1000;
    let a2 = sun_top * 8 / 100;
    let a1 = sun_top * 12 / 100;
    let at_ground = sun_top - md(sun_top, cloud, 1000) - a1 - a2;
    let albedo = if land { ALB_LAND + (ALB_SNOW - ALB_LAND) * (273_000 - ts_alb).clamp(0, 5_000) / 5_000 } else if ice { ALB_ICE } else { ALB_SEA };
    let sun = a1 + a2 + at_ground * (1000 - albedo) / 1000;
    let eps1 = eps_vapour(EPS1, q, EPS_A1, 960);
    let eps2 = eps_vapour(EPS2, q, EPS_A2, 900);
    let up0 = emit(ts, 1000, dt);
    let e1 = emit(t1, eps1, dt);
    let e2 = emit(t2, eps2, dt);
    let up1 = up0 - md(up0, eps1, 1000) + e1;
    let olr = up1 - md(up1, eps2, 1000) + e2;
    (sun, olr)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: i64 = args.get(1).map(|a| a.parse().unwrap()).unwrap_or(30);
    let out = args.get(2).cloned().unwrap_or("feedback.csv".into());
    let env = |k: &str, d: i64| std::env::var(k).ok().map(|v| v.parse().unwrap()).unwrap_or(d);
    let p0 = Params::sized(7, env("N", 64) as usize).level(env("R", 1) as usize, env("DT", DT));
    let mut p = Planet::new(p0).with_threads(env("THREADS", 0) as usize);
    if let Ok(ck) = std::env::var("CK") { load(&mut p, &ck) }
    let sun_pm = env("SUN_PM", 1000);
    if sun_pm != 1000 { for x in p.f.insol.iter_mut() { *x = *x * sun_pm / 1000 } }
    let (e0, w0, a0) = (p.energy() - (p.sun_total - p.olr_total), p.water(), p.air());
    let n = p.f.n;
    let nn = n * n;
    let tpd = p.tpd();
    let mut w = std::io::BufWriter::new(std::fs::File::create(&out).unwrap());
    writeln!(w, "day,ts_k,net_wm2,sun_wm2,olr_wm2,check_sun,check_olr,k_planck,k_vapour,k_albedo,ice_share,ts_cos,net_cos,k_planck_cos,k_vapour_cos,k_albedo_cos").unwrap();
    // a sphere's area weights: cos(latitude) of each row (rows rise from the
    // equator to the pole at n/4, back to the equator at n/2, then the south)
    let q4 = n / 4;
    let wrow: Vec<f64> = (0..n).map(|j| { let k = j % (2 * q4); let x = if k < q4 { k as f64 + 0.5 } else { (2 * q4 - k) as f64 - 0.5 }; (x / q4 as f64 * std::f64::consts::FRAC_PI_2).cos() }).collect();
    let wsum: f64 = wrow.iter().sum::<f64>() * n as f64;
    const KDT: i64 = 3_600; // the kernels' time step: an hour, so integer rounding is small
    for d in 0..days {
        let (s0, o0) = (p.sun_total, p.olr_total);
        for _ in 0..tpd { p.step() }
        assert_eq!(p.energy() - e0, p.sun_total - p.olr_total, "energy gap");
        assert_eq!(p.water(), w0, "water gap");
        assert_eq!(p.air(), a0, "air gap");
        assert!(p.first_impossible().is_none());
        let secs = (tpd * p.f.dt) as f64 * nn as f64;
        let (sun, olr) = ((p.sun_total - s0) as f64 / secs, (p.olr_total - o0) as f64 / secs);
        let dg = p.temps();
        let s = &p.s;
        let f = &p.f;
        let day = ((s.tick / f.tpd) % YEAR) as usize;
        // the tick's own sunlight and infrared against this copy at the tick's dt (on the state after the tick: a check, not exact)
        let (mut cs, mut co) = (0i64, 0i64);
        let (mut pl, mut vp, mut al) = (0i64, 0i64, 0i64);
        let (mut tsw, mut netw, mut plw, mut vpw, mut alw) = (0f64, 0f64, 0f64, 0f64, 0f64);
        let mut ice_n = 0usize;
        let mut sea_n = 0usize;
        for c in 0..nn {
            let j = c / n;
            let land = f.land[c];
            let (q, m1, t1, t2, ts) = (s.q[c], s.m1[c], dg.t1[c], dg.t2[c], dg.ts[c]);
            let ice = !land && ts < T_FREEZE;
            if !land { sea_n += 1; if ice { ice_n += 1 } }
            let cl = f.cloud0 + CLOUD1 * (rh_pm(f, q, m1, t1) - 500).clamp(0, 500) / 500; // cloud as the tick makes it, held fixed below
            let (x, y) = rad(f, q, cl, t1, t2, ts, ts, ice, land, j, day, f.dt);
            cs += x; co += y;
            let base = rad(f, q, cl, t1, t2, ts, ts, ice, land, j, day, KDT);
            // planck: all temperatures +1 K, vapour and reflection as they were
            let pk = rad(f, q, cl, t1 + 1000, t2 + 1000, ts + 1000, ts, ice, land, j, day, KDT);
            pl += (pk.0 - pk.1) - (base.0 - base.1);
            let wr = wrow[j] / KDT as f64;
            plw += ((pk.0 - pk.1) - (base.0 - base.1)) as f64 * wr;
            tsw += ts as f64 / 1e3 * wrow[j];
            netw += (p.out.sun[c] - p.out.olr[c]) as f64 / f.dt as f64 * wrow[j];
            // vapour: keep the lower layer's relative humidity at +1 K
            let q2 = md(q, qs_at(&f.qs, t1 + 1000), qs_at(&f.qs, t1).max(1));
            let vk = rad(f, q2, cl, t1, t2, ts, ts, ice, land, j, day, KDT);
            vp += (vk.0 - vk.1) - (base.0 - base.1);
            vpw += ((vk.0 - vk.1) - (base.0 - base.1)) as f64 * wr;
            // albedo: snow on land at +1 K; sea ice given 1 K of open-water heat
            let (ts_a, ice_a) = if land { (ts + 1000, false) } else { (ts, surface_t(s.hs[c] + C_SEA, false) < T_FREEZE) };
            let ak = rad(f, q, cl, t1, t2, ts, ts_a, ice_a, land, j, day, KDT);
            al += (ak.0 - ak.1) - (base.0 - base.1);
            alw += ((ak.0 - ak.1) - (base.0 - base.1)) as f64 * wr;
        }
        let kw = |x: i64| x as f64 / KDT as f64 / nn as f64;
        let ts_mean = dg.ts.iter().sum::<i64>() as f64 / nn as f64 / 1e3;
        let cw = |x: i64| x as f64 / f.dt as f64 / nn as f64;
        writeln!(w, "{},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.4},{:.4},{:.4},{:.4},{:.3},{:.3},{:.4},{:.4},{:.4}", d + 1, ts_mean, sun - olr, sun, olr, cw(cs), cw(co),
            kw(pl), kw(vp), kw(al), ice_n as f64 / sea_n.max(1) as f64, tsw / wsum, netw / wsum, plw / wsum, vpw / wsum, alw / wsum).unwrap();
        if (d + 1) % 30 == 0 { w.flush().unwrap(); eprintln!("day {}: Ts {:.2} net {:+.2} planck {:+.3} vapour {:+.3} albedo {:+.3}", d + 1, ts_mean, sun - olr, kw(pl), kw(vp), kw(al)) }
    }
}

/// Loads a checkpoint written by the run tool (same layout).
fn load(p: &mut Planet, path: &str) {
    let b = std::fs::read(path).unwrap();
    let i64at = |k: usize| i64::from_le_bytes(b[k..k + 8].try_into().unwrap());
    let i128at = |k: usize| i128::from_le_bytes(b[k..k + 16].try_into().unwrap());
    let (tick, nn) = (i64at(8), i64at(16) as usize);
    assert_eq!(nn, p.f.n * p.f.n, "checkpoint size: set N and R to the run's");
    p.sun_total = i128at(24);
    p.olr_total = i128at(40);
    p.ke_total = i128at(56);
    let k0 = 24 + 8 * 16 + 16 + 16;
    let field = |f: usize| -> Vec<i64> { (0..nn).map(|c| i64at(k0 + (f * nn + c) * 8)).collect() };
    p.s = State { tick, m1: field(0), m2: field(1), h1: field(2), h2: field(3), q: field(4), hs: field(5), soil: field(6), sea: field(7), river: field(8),
        u1: field(9), v1: field(10), u2: field(11), v2: field(12) };
}
