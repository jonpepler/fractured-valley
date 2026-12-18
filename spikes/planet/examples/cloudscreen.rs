//! Screening for WO18b step 4 (cloud option C): cloud from the sub-grid
//! spread of humidity, on real model states.
//!
//! CK=<checkpoint> [N R DT THREADS] cargo run --release --example cloudscreen -- <days>
//!
//! Steps the model as it is and, at each day's end, prints the lower
//! layer's humidity distribution and the sunlight the clouds reflect now.
//! For each candidate spread σ (permille of saturation at 105 km, shrunk
//! as the cube root of the cell size at finer levels) it finds the
//! brightness CMAX at which the top-hat cloud
//! cloud = CMAX × clamp((rh − (1000 − σ)) / 2σ, 0, 1)
//! reflects the same sunlight as today's cloud. A σ that needs the same
//! CMAX at both levels would make the cloud independent of the level (none
//! does: WO18b). It also prints the share of unstable columns and of the
//! sunlit area raining this tick (the FIT and RAIN lines), for other cloud
//! rules. SHRINK=1 shrinks σ as the cube root of the cell size.
//! Diagnostic only: nothing here changes the model.
use planet::fixed::md;
use planet::*;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: i64 = args.get(1).map(|a| a.parse().unwrap()).unwrap_or(5);
    let env = |k: &str, d: i64| std::env::var(k).ok().map(|v| v.parse().unwrap()).unwrap_or(d);
    let p0 = Params::sized(7, env("N", 64) as usize).level(env("R", 1) as usize, env("DT", DT));
    let mut p = Planet::new(p0).with_threads(env("THREADS", 0) as usize);
    load(&mut p, &std::env::var("CK").expect("CK=<checkpoint>"));
    let sigmas = [100i64, 200, 300, 400, 500];
    let shrink = |r: i64| -> f64 { (1.0 / r as f64).cbrt() };
    let n = p.f.n;
    let nn = n * n;
    let tpd = p.tpd();
    let mut hist = [0u64; 12];
    let (mut now, mut cand, mut frac) = (0f64, vec![0f64; sigmas.len()], vec![0f64; sigmas.len()]);
    let (mut conv, mut convf, mut sunsum) = (0f64, 0f64, 0f64);
    let r0s = [1i64, 3, 10]; // mm/day at which the rain cloud is full
    let mut rainc = vec![0f64; r0s.len()];
    for _ in 0..days {
        for k in 0..tpd {
            p.step();
            if k % (tpd / 8) != 0 { continue } // eight samples a day, so the sun's whole day counts
            let dg = p.temps();
            let (s, f) = (&p.s, &p.f);
            let day = ((s.tick / f.tpd) % YEAR) as usize;
            for c in 0..nn {
                let rh = rh_pm(f, s.q[c], s.m1[c], dg.t1[c]);
                hist[(rh / 100).clamp(0, 11) as usize] += 1;
                let sun = f.insol[day * n + c / n] as f64;
                sunsum += sun;
                // convective instability as the column physics computes it (J/kg)
                let inst = md(s.h1[c], G_MM, s.m1[c]) + md(s.q[c], LAT * G_MM, s.m1[c]) - md(s.h2[c], G_MM, s.m2[c]);
                let cv = inst.clamp(0, D_SCALE) as f64 / D_SCALE as f64;
                conv += sun * cv; convf += cv;
                // rain this tick (2 mg units) as mm/day
                let mmd = p.out.rain[c] as f64 * 2e-3 * (86_400 / f.dt) as f64;
                for (i, &r0) in r0s.iter().enumerate() { rainc[i] += sun * (mmd / r0 as f64).min(1.0); }
                now += sun * cloud_pm(f, rh) as f64 / 1000.0;
                for (i, &s0) in sigmas.iter().enumerate() {
                    let sg = s0 as f64 * if std::env::var("SHRINK").is_ok() { shrink(f.r) } else { 1.0 };
                    let cf = ((rh as f64 - (1000.0 - sg)) / (2.0 * sg)).clamp(0.0, 1.0);
                    cand[i] += sun * cf;
                    frac[i] += cf;
                }
            }
        }
    }
    let tot: u64 = hist.iter().sum();
    let pct: Vec<String> = hist.iter().map(|&h| format!("{:.1}", 100.0 * h as f64 / tot as f64)).collect();
    println!("level r={}: rh histogram (permille bins of 100, last ≥1100): {}", p.f.r, pct.join(" "));
    let norm = |x: f64| x / tot as f64;
    println!("reflected by today's cloud: {:.4} of the sunlight (brightness {}); unstable share {:.3}, sun-weighted {:.4}", now / sunsum, p.f.cloud_max, norm(convf), conv / sunsum);
    // for the 2x2 fit across levels: sun-weighted top-hat fractions per sigma, unshrunk and shrunk
    for (i, &r0) in r0s.iter().enumerate() { println!("RAIN r={} r0={} rc={:.5}", p.f.r, r0, rainc[i] / sunsum); }
    for (i, &s0) in sigmas.iter().enumerate() { println!("FIT r={} sigma={} cf={:.5} conv={:.5} now={:.5}", p.f.r, s0, cand[i] / sunsum, conv / sunsum, now / sunsum); }
    for (i, &s0) in sigmas.iter().enumerate() {
        println!("  sigma {s0} (here {:.0}): CMAX for the same reflection {:.0} permille; mean cloud fraction {:.3}", s0 as f64 * shrink(p.f.r), norm(now) / norm(cand[i]) * 1000.0, norm(frac[i]));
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
