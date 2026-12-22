//! Diagnosis (WO26): a vole field grazed down to 20 mg a tile on day 80 (as foxes left it in the
//! gate runs), then left alone: does it come back? `diag_vole_recover DAYS`.
use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::Sim;
use fv_wildlife::units::*;
fn main() {
    let days: u32 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(200);
    let mut s = Sim::new(1, 125, 125);
    let mut b = MindBrain::new();
    for _ in 0..80 * DAY { s.step(&mut b); }
    for t in s.valley.tiles.iter_mut() { if t.voles > 20 { let d = t.voles - 20; t.voles = 20; t.litter.0[Sub::Lean as usize] += d; } }
    for d in 0..=days {
        if d % 20 == 0 { let v: i64 = s.valley.tiles.iter().map(|t| t.voles).sum(); println!("day {} voles {:.2} kg dry", 80 + d, v as f64 / 1e6); }
        for _ in 0..DAY { s.step(&mut b); }
    }
}
