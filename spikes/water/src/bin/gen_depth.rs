//! Work order 12: the generator's water on the gate's 1 km² (deepest, total),
//! which sets the 1.6 m reference's time step.
//! `gen_depth SEED [--steep] [--painted]` (`--painted`: the water as painted before d8d834d)
use water::terrain::{generator, generator_with, sample, sample_painted, steep_params};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: u64 = a[1].parse().unwrap();
    let g = if a.iter().any(|x| x == "--steep") { generator_with(seed, steep_params()) } else { generator(seed) };
    let lat = if a.iter().any(|x| x == "--painted") { sample_painted(&g, 0, 0, 2_560, 4) } else { sample(&g, 0, 0, 2_560, 4) };
    let max = lat.water.iter().max().unwrap();
    let tot: i128 = lat.water.iter().map(|&w| w as i128 * 160_000).sum();
    let wet = lat.water.iter().filter(|&&w| w > 0).count();
    println!("seed {seed}: deepest {:.2} m, {:.0} m³, wet {:.1} % of samples; the 1.6 m step at that depth ≈ {:.0} ms", *max as f64 / 1e6, tot as f64 / 1e12, 100.0 * wet as f64 / lat.water.len() as f64, 700.0 * 1.6 / (9.81 * *max as f64 / 1e6).sqrt());
}
