use planet::*;
fn main() {
    let th: usize = std::env::var("THREADS").ok().map(|v| v.parse().unwrap()).unwrap_or(1);
    let mut p = Planet::new(Params::new(7).level(4, 40)).with_threads(th);
    let mut acc = [0f64; 4];
    for _ in 0..200 { let t = p.step_timed(); for k in 0..4 { acc[k] += t[k] } }
    let nn = (p.f.n * p.f.n) as f64;
    println!("ns per cell-tick: diag {:.0} u {:.0} v {:.0} cell {:.0}", acc[0] / 200.0 / nn * 1e9, acc[1] / 200.0 / nn * 1e9, acc[2] / 200.0 / nn * 1e9, acc[3] / 200.0 / nn * 1e9);
}
