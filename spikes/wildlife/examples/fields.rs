//! The vole and caterpillar fields alone (no animals): voles per ha and caterpillar g/m² by
//! habitat through three years, to check them against `rulings-sources.md` (R1).
use fv_wildlife::sim::{Brain, Sim};
use fv_wildlife::body::Intent;
use fv_wildlife::world::HABITATS;
struct None_;
impl Brain for None_ { fn decide(&mut self, _: &Sim, _: usize) -> Intent { Intent::Rest } }
fn main() {
    let mut s = Sim::new(1, 120, 120);
    s.close_books();
    for d in 0..3 * 365u32 {
        for _ in 0..fv_wildlife::units::DAY { s.step(&mut None_); }
        if d % 30 == 0 {
            let mut line = format!("day {d:4}:");
            for h in HABITATS.iter().skip(1) {
                let ts: Vec<_> = s.valley.tiles.iter().filter(|t| t.hab == *h).collect();
                if ts.is_empty() { continue; }
                let v = ts.iter().map(|t| t.voles).sum::<i64>() as f64 / ts.len() as f64; // mg per tile
                let i = ts.iter().map(|t| t.insects).sum::<i64>() as f64 / ts.len() as f64;
                let g = ts.iter().map(|t| t.veg[0]).sum::<i64>() as f64 / ts.len() as f64;
                line += &format!(" {:?}: voles {:.0}/ha cat {:.2} g/m2 grass {:.0} g/m2 |", h, v / 7500.0 / 64.0 * 10_000.0, i / 1000.0 / 64.0, g / 1000.0 / 64.0);
            }
            println!("{line}");
        }
    }
    assert_eq!(s.mass_gap(), 0); assert_eq!(s.energy_gap(), 0);
}
