//! Cost per simulated day on one core (no book checks, no output), and the
//! share of one core at three game speeds.
//! cargo run --release --example cost
use planet::*;
fn main() {
    let mut p = Planet::new(Params::new(7)).with_threads(1);
    for _ in 0..5 * TPD { p.step() } // past the start-up transient
    let days = 20;
    let t0 = std::time::Instant::now();
    for _ in 0..days * TPD { p.step() }
    let per_day = t0.elapsed().as_secs_f64() / days as f64;
    println!("one core: {:.1} ms per simulated day ({:.1} µs per tick, {:.0} ns per cell-tick)", per_day * 1e3, per_day / TPD as f64 * 1e6,
        per_day / TPD as f64 / (p.f.n * p.f.n) as f64 * 1e9);
    for (name, real_s) in [("1 game day per real day", 86_400.0), ("1 game day per real hour", 3_600.0), ("1 game day per 10 real minutes", 600.0)] {
        println!("  {name}: {:.5} % of one core", per_day / real_s * 100.0);
    }
}
