//! Screening for WO18b gap 1: how the vapour feedback changes with the
//! shape of the emissivity-vs-vapour curve, on real model states.
//!
//! CK=<checkpoint> [N R DT THREADS] cargo run --release --example epscurve -- <days>
//!
//! Steps the model as it is for `days`, and at each day's end, for each
//! candidate curve, finds the shift of both layers' dry emissivity that
//! keeps the state's outgoing infrared equal to today's curve (so the
//! balance is kept to first order), then measures the Planck and vapour
//! kernels as the feedback tool does (cloud held fixed). Torus and
//! cos(latitude) means. Diagnostic only: nothing here changes the model.
//!
//! A candidate is either a straight line with an optional knee (base +
//! min(q, knee)/s + max(q − knee, 0)/s_hi, s = 20 000 lower, 25 000 upper:
//! the pre-WO18b curve without a knee) or a log curve (base + a per doubling
//! of q + q0), capped at 960 lower and 900 upper. Shifts are against today's
//! dry values; outgoing infrared is matched to the pre-WO18b model's.
use planet::fixed::md;
use planet::*;

#[derive(Clone, Copy)]
struct Curve { name: &'static str, kind: u8, mul: i64, knee: i64, hi_mul: i64 }

/// log2(x) in 1/1024ths: the bit position, plus a straight line between powers of two.
fn log2_fx(x: i64) -> i64 { let k = 63 - x.leading_zeros() as i64; 1024 * k + (((x - (1 << k)) << 10) >> k) }

fn eps(base: i64, s: i64, c: Curve, q: i64, cap: i64) -> i64 {
    if c.kind == 1 {
        // log: base + a × log2(1 + q/q0), a permille per doubling (lower layer; upper 4/5 of it)
        let a = c.mul * 20_000 / s;
        return (base + a * (log2_fx(q + c.knee) - log2_fx(c.knee)) / 1024).clamp(0, cap);
    }
    let lo = q.min(c.knee);
    let hi = (q - c.knee).max(0);
    (base + lo * 10 / (s * c.mul) + hi * 100 / (s * c.mul * c.hi_mul)).clamp(0, cap)
}

/// Infrared to space (J/m² over dt).
fn olr(c: Curve, d: i64, q: i64, t1: i64, t2: i64, ts: i64, dt: i64) -> i64 {
    let e1 = eps(EPS1 + d, 20_000, c, q, 960);
    let e2 = eps(EPS2 + d, 25_000, c, q, 900);
    let up0 = emit(ts, 1000, dt);
    let up1 = up0 - md(up0, e1, 1000) + emit(t1, e1, dt);
    up1 - md(up1, e2, 1000) + emit(t2, e2, dt)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: i64 = args.get(1).map(|a| a.parse().unwrap()).unwrap_or(10);
    let env = |k: &str, d: i64| std::env::var(k).ok().map(|v| v.parse().unwrap()).unwrap_or(d);
    let p0 = Params::sized(7, env("N", 64) as usize).level(env("R", 1) as usize, env("DT", DT));
    let mut p = Planet::new(p0).with_threads(env("THREADS", 0) as usize);
    load(&mut p, &std::env::var("CK").expect("CK=<checkpoint>"));
    // mul and hi_mul are tenths: mul 10 is today's slope, 20 half as steep
    const BIG: i64 = i64::MAX / 4;
    const OLD: i64 = 520 - EPS1; // the old dry values were 520 and 300, both this far from today's
    assert_eq!(300 - EPS2, OLD);
    let cands = [
        Curve { name: "straight", kind: 0, mul: 10, knee: BIG, hi_mul: 10 }, // matched to itself
        Curve { name: "knee10,/4", kind: 0, mul: 10, knee: 5_000_000, hi_mul: 40 },
        Curve { name: "log 2kg a140", kind: 1, mul: 140, knee: 1000000, hi_mul: 0 },
        Curve { name: "log 2kg a150", kind: 1, mul: 150, knee: 1000000, hi_mul: 0 },
        Curve { name: "log 2kg a160", kind: 1, mul: 160, knee: 1000000, hi_mul: 0 },
        Curve { name: "log 5kg a160", kind: 1, mul: 160, knee: 2500000, hi_mul: 0 },
        Curve { name: "log 5kg a170", kind: 1, mul: 170, knee: 2500000, hi_mul: 0 },
        Curve { name: "log 10kg a200", kind: 1, mul: 200, knee: 5000000, hi_mul: 0 },
    ];
    let n = p.f.n;
    let nn = n * n;
    let tpd = p.tpd();
    let q4 = n / 4;
    let wrow: Vec<f64> = (0..n).map(|j| { let k = j % (2 * q4); let x = if k < q4 { k as f64 + 0.5 } else { (2 * q4 - k) as f64 - 0.5 }; (x / q4 as f64 * std::f64::consts::FRAC_PI_2).cos() }).collect();
    let wsum: f64 = wrow.iter().sum::<f64>() * n as f64;
    const KDT: i64 = 3_600;
    let mut acc = vec![[0f64; 6]; cands.len()]; // shift, olr, planck, vapour, planck_cos, vapour_cos
    for _ in 0..days {
        for _ in 0..tpd { p.step() }
        let dg = p.temps();
        let (s, f) = (&p.s, &p.f);
        let cells: Vec<(i64, i64, i64, i64, i64, usize)> = (0..nn).map(|c| {
            let t1 = dg.t1[c];
            (s.q[c], md(s.q[c], qs_at(&f.qs, t1 + 1000), qs_at(&f.qs, t1).max(1)), t1, dg.t2[c], dg.ts[c], c / n)
        }).collect();
        let total = |c: Curve, d: i64| -> i64 { cells.iter().map(|&(q, _, t1, t2, ts, _)| olr(c, d, q, t1, t2, ts, KDT)).sum() };
        let target = total(cands[0], OLD); // the pre-WO18b model: the straight line at the old dry values (520, 300)
        for (i, &c) in cands.iter().enumerate() {
            // OLR falls as the base rises: bisect for the shift that matches today's
            let (mut lo, mut hi) = (-700i64, 400i64);
            while hi - lo > 1 { let m = (lo + hi) / 2; if total(c, m) > target { lo = m } else { hi = m } }
            let d = if (total(c, lo) - target).abs() < (total(c, hi) - target).abs() { lo } else { hi };
            let (mut pl, mut vp, mut plw, mut vpw) = (0f64, 0f64, 0f64, 0f64);
            for &(q, q2, t1, t2, ts, j) in &cells {
                let b = olr(c, d, q, t1, t2, ts, KDT);
                let pk = -(olr(c, d, q, t1 + 1000, t2 + 1000, ts + 1000, KDT) - b) as f64 / KDT as f64;
                let vk = -(olr(c, d, q2, t1, t2, ts, KDT) - b) as f64 / KDT as f64;
                pl += pk; vp += vk; plw += pk * wrow[j]; vpw += vk * wrow[j];
            }
            if std::env::var("SLOPE").is_ok() && i == 1 {
                let o = |d: i64| total(c, d) as f64 / KDT as f64 / nn as f64;
                eprintln!("{}: olr at shift {}: {:.2}; per 10 permille: {:+.3} W/m2", c.name, d, o(d), (o(d + 20) - o(d - 20)) / 4.0);
            }
            let a = &mut acc[i];
            a[0] += d as f64; a[1] += total(c, d) as f64 / KDT as f64 / nn as f64;
            a[2] += pl / nn as f64; a[3] += vp / nn as f64; a[4] += plw / wsum; a[5] += vpw / wsum;
        }
    }
    println!("{:<16} {:>6} {:>7} {:>7} {:>7} {:>7} {:>7}", "curve", "shift", "olr", "planck", "vapour", "pl_cos", "vp_cos");
    for (i, c) in cands.iter().enumerate() {
        let a = acc[i].map(|x| x / days as f64);
        println!("{:<16} {:>6.0} {:>7.2} {:>7.3} {:>7.3} {:>7.3} {:>7.3}", c.name, a[0], a[1], a[2], a[3], a[4], a[5]);
    }
}

/// Loads a checkpoint written by the run tool (same layout as the feedback tool).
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
