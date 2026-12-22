//! Diagnosis (WO26): the vole field over a run without animals: total mg, per habitat mean per
//! tile, and tiles above a fox's giving-up density, every 10 days. `diag_voles DAYS`.
use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::Sim;
use fv_wildlife::species::FOX;
use fv_wildlife::units::*;
fn main() {
    let days: u32 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(60);
    let mut s = Sim::new(1, 125, 125);
    s.close_books();
    let mut b = MindBrain::new();
    for d in 0..=days {
        if d % 10 == 0 {
            let mut per = [(0i64, 0i64); 5];
            for t in &s.valley.tiles { let h = t.hab as usize; per[h].0 += t.voles; per[h].1 += 1; }
            let tot: i64 = per.iter().map(|p| p.0).sum();
            let above = s.valley.tiles.iter().filter(|t| t.voles > FOX.bite_mg / 4).count();
            println!("day {d:3} voles {:.1} kg dry (= {:.0} voles of 7.5 g, {:.0} fox-days at 200 g/day) | per habitat (tiles, mean mg/tile) {:?} | tiles above fox GUD {}", tot as f64 / 1e6, tot as f64 / 7500.0, tot as f64 / 200_000.0,
                per.iter().map(|p| (p.1, p.0 / p.1.max(1))).collect::<Vec<_>>(), above);
        }
        for _ in 0..DAY { s.step(&mut b); }
    }
}
