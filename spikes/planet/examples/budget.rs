//! WO18 diagnostic: the surface energy budget of hot polar summer land.
//! cargo run --release --example budget -- RUN_DIR (a run tool output dir with
//! checkpoint.bin; N/R/DT as the run). Prints, for land cells poleward of
//! 60° in the summer hemisphere, the mean per-m² flux of each surface term
//! at the checkpoint's state, using the model's own formulas.
use planet::*;
fn main() {
    let dir = std::env::args().nth(1).expect("run dir");
    let env = |k: &str, d: i64| std::env::var(k).ok().map(|v| v.parse().unwrap()).unwrap_or(d);
    let mut p = Planet::new(Params::sized(7, env("N", 64) as usize).level(env("R", 1) as usize, env("DT", DT)));
    let b = std::fs::read(format!("{dir}/checkpoint.bin")).unwrap();
    let rd = |o: usize| i64::from_le_bytes(b[o..o + 8].try_into().unwrap());
    let (day, tick, nn) = (rd(0), rd(8), rd(16) as usize);
    let k0 = 24 + 8 * 16 + 16 + 16;
    let field = |f: usize| -> Vec<i64> { (0..nn).map(|c| rd(k0 + (f * nn + c) * 8)).collect() };
    let s = &mut p.s;
    s.tick = tick; s.m1 = field(0); s.m2 = field(1); s.h1 = field(2); s.h2 = field(3); s.q = field(4); s.hs = field(5); s.soil = field(6);
    s.u1 = field(9); s.v1 = field(10);
    let (f, s) = (&p.f, &p.s);
    let n = f.n;
    let doy = ((tick / f.tpd) % YEAR) as usize;
    let north_summer = (91..274).contains(&doy);
    let dt = f.dt as f64;
    let mut acc = [0f64; 10];
    let mut cnt = 0f64;
    for c in 0..nn {
        let j = c / n;
        let lat = (2.0 * std::f64::consts::PI * (j as f64 + 0.5) / n as f64).sin().asin().to_degrees();
        if !f.land[c] || (north_summer && lat < 60.0) || (!north_summer && lat > -60.0) { continue }
        let ts = surface_t(s.hs[c], true);
        let t1 = layer_t(s.h1[c], s.m1[c], GZ1);
        let t2 = layer_t(s.h2[c], s.m2[c], GZ2);
        let q = s.q[c];
        let rh = rh_pm(f, q, s.m1[c], t1);
        let cloud = f.cloud0 + CLOUD1 * (rh - 500).clamp(0, 500) / 500;
        let top = f.insol[doy * n + j] as f64 / 1000.0;
        let ground = top * (1.0 - cloud as f64 / 1000.0 - 0.20);
        let alb = (ALB_LAND + (ALB_SNOW - ALB_LAND) * (273_000 - ts).clamp(0, 5_000) / 5_000) as f64 / 1000.0;
        let sun = ground * (1.0 - alb);
        let eps1 = eps_vapour(EPS1, q, EPS_A1, 960);
        let up0 = emit(ts, 1000, f.dt) as f64 / dt;
        let e1 = emit(t1, eps1, f.dt) as f64 / dt;
        let e2 = emit(t2, eps_vapour(EPS2, q, EPS_A2, 900), f.dt) as f64 / dt;
        let dn = e2 * (1.0 - eps1 as f64 / 1000.0) + e1;
        let ta = t1 + 6_500 * (2_800 - f.zs[c]) / 1000;
        let i = c % n;
        let speed = 5_000 + ((s.u1[c].abs() + s.u1[j * n + (i + 1) % n].abs() + s.v1[c].abs() + s.v1[((j + 1) % n) * n + i].abs()) / 2) / 1000;
        let k = KSH + speed / 1000;
        let k = if ts > ta { 3 * k } else { k };
        let sh = (ts - ta) as f64 / 1000.0 * k as f64;
        let q1 = q as f64 * 19_620.0 / s.m1[c] as f64;
        let dq = (qs_at(&f.qs, ts) as f64 - q1 * 1.5).max(0.0);
        let ev = speed as f64 * dq * 78.0 / 1e8 * (s.soil[c] as f64 / SOIL_CAP as f64); // units of 2 mg/m²/s
        let lh = ev * LAT as f64;
        for (a, v) in acc.iter_mut().zip([ts as f64 / 1000.0 - 273.15, top, cloud as f64 / 10.0, alb, sun, dn - up0, sh, lh, s.soil[c] as f64 / SOIL_CAP as f64, rh as f64 / 10.0]) { *a += v }
        cnt += 1.0;
    }
    let a: Vec<f64> = acc.iter().map(|x| x / cnt).collect();
    println!("day {day} (day of year {doy}), {} summer land cells poleward of 60°:", cnt as i64);
    println!("  Ts {:.1} C; top-of-air sun {:.0} W/m²; cloud {:.1} %; albedo {:.2}; soil wetness {:.2}; lower-layer RH {:.0} %", a[0], a[1], a[2], a[3], a[8], a[9]);
    println!("  surface: absorbed sun +{:.0}, net infrared {:+.0}, sensible −{:.0}, latent −{:.0} W/m² (residual {:+.0} warms the 2.4 m soil)", a[4], a[5], a[6], a[7], a[4] + a[5] - a[6] - a[7]);
}
