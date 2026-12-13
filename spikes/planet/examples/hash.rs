//! A fingerprint of the state after a few simulated days, for checking that
//! a refactor keeps the bits. cargo run --release --example hash [days]
use planet::*;
fn main() {
    let days: i64 = std::env::args().nth(1).map(|a| a.parse().unwrap()).unwrap_or(2);
    let mut p = Planet::new(Params::new(7));
    for _ in 0..days * p.tpd() { p.step() }
    let s = &p.s;
    let mut h: u64 = 1469598103934665603;
    for v in [&s.m1, &s.m2, &s.h1, &s.h2, &s.q, &s.hs, &s.soil, &s.sea, &s.river, &s.u1, &s.v1, &s.u2, &s.v2] {
        for &x in v.iter() { h = (h ^ x as u64).wrapping_mul(1099511628211) }
    }
    println!("{h:016x} energy {}", p.energy());
}
