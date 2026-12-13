//! Cost per simulated day on one core (no book checks, no output), and the
//! share of one core at three game speeds.
//! cargo run --release --example cost            # 64 partitions at 105 km
//! N=128 R=4 DT=40 cargo run --release --example cost   # the default world at 26.2 km
//! TICKS=n times n ticks instead of 20 days (for the big worlds).
use planet::*;
fn main() {
    let env = |k: &str, d: i64| std::env::var(k).ok().map(|v| v.parse().unwrap()).unwrap_or(d);
    let p0 = Params::sized(7, env("N", 64) as usize).level(env("R", 1) as usize, env("DT", DT));
    let mut p = Planet::new(p0).with_threads(env("THREADS", 1) as usize);
    let tpd = p.tpd();
    for _ in 0..env("WARM", tpd / 4) { p.step() } // past the start-up transient
    let ticks = env("TICKS", 20 * tpd);
    let t0 = std::time::Instant::now();
    for _ in 0..ticks { p.step() }
    let per_tick = t0.elapsed().as_secs_f64() / ticks as f64;
    let per_day = per_tick * tpd as f64;
    println!("{} x {} cells of {:.1} km, dt {} s, {} thread(s): {:.2} s per simulated day ({:.1} ms per tick, {:.0} ns per cell-tick)",
        p.f.n, p.f.n, p.f.dx_mm as f64 / 1e6, p.f.dt, env("THREADS", 1), per_day, per_tick * 1e3, per_tick / (p.f.n * p.f.n) as f64 * 1e9);
    for (name, real_s) in [("1 game day per real day", 86_400.0), ("1 game day per real hour", 3_600.0), ("1 game day per 10 real minutes", 600.0)] {
        println!("  {name}: {:.4} % of one core", per_day / real_s * 100.0);
    }
}
