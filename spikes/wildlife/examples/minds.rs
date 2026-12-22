//! A valley with minds: founders know nothing; print counts, condition, thinks and cost.
use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use std::time::Instant;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let years: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let size: i32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(250);
    let seed: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut s = Sim::new(seed, size, size);
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let km2 = (size as i64 * 8).pow(2) / 1_000_000;
    let mut k = 0u64;
    for (sp, per_km2) in [(ROE_I, 10i64), (HARE_I, 15), (FOX_I, 1), (TIT_I, 40)] {
        for j in 0..(per_km2 * km2).max(2) {
            k += 1;
            let x = (fv_mind_lab::rng::hash(seed, k, 1, 0xf0) % w as u64) as i32; let y = (fv_mind_lab::rng::hash(seed, k, 2, 0xf0) % h as u64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].mature_d + 100, x, y);
        }
    }
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    let t0 = Instant::now();
    for d in 0..years * 365 {
        for _ in 0..DAY { s.step(&mut b); }
        if d % 15 == 0 {
            let mut line = format!("day {d:4} {:6.1}s:", t0.elapsed().as_secs_f64());
            for sp in 0..4u8 {
                let v: Vec<_> = s.animals.iter().filter(|a| a.sp == sp).collect();
                let c = if v.is_empty() { 0 } else { v.iter().map(|a| a.condition()).sum::<i64>() / v.len() as i64 };
                line += &format!(" {}:{} c{}", &ALL[sp as usize].name[..3], v.len(), c);
            }
            let places: usize = b.minds.iter().map(|m| m.mind.place_nodes.len()).sum::<usize>() / b.minds.len().max(1);
            println!("{line} | thinks {} idles {} places/mind {} | births {:?} deaths {:?} | gap {} {}", b.thinks, b.idles, places, s.stats.births, s.stats.deaths, s.mass_gap(), s.energy_gap());
        }
    }
}
