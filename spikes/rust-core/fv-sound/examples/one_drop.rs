//! Single drops: size, fall and ground against pitch, contact and loudness.
use fv_core::substance::*;
use fv_sound::{scenes::{drop_one, Drop}, Ears};
fn main() {
    let log = Drop { substance: WOOD, size: [10, 1, 1], fill: 1000, moisture: 120, height: 8, on_stone: true, on_grass: false };
    let st = Drop { substance: STONE, size: [2, 2, 2], fill: 1000, moisture: 0, height: 1, on_stone: true, on_grass: false };
    let both = |n: &'static str, d: Drop| [(n, d), (n, Drop { on_stone: false, ..d })];
    let mut all: Vec<(&str, Drop)> = Vec::new();
    all.extend(both("stick", Drop { size: [1, 1, 1], fill: std::env::args().nth(1).map_or(500, |a| a.parse().unwrap()), ..log }));
    all.extend(both("cube", Drop { size: [1, 1, 1], ..log }));
    all.extend(both("log 1 m", log));
    all.extend(both("log 2 m", Drop { size: [20, 1, 1], ..log }));
    all.extend(both("log on end", Drop { size: [1, 1, 10], ..log }));
    for h in [1, 2, 13] { all.push(("stone", Drop { height: h, ..st })) }
    all.push(("iron bar", Drop { substance: IRON, size: [5, 1, 1], fill: 100, ..st }));
    for (n, d) in all {
        let (mut sim, _) = drop_one(d);
        let mut ears = Ears::new();
        ears.sense(&sim);
        let mut told = 0;
        for t in 0..40 {
            sim.step();
            if t == 0 && sim.bodies.pieces.is_empty() { println!("{n}: never fell") }
            let a = std::time::Instant::now();
            let ev = ears.sense(&sim);
            let took = a.elapsed();
            for e in ev { if let Some(s) = &e.strike { if told < 2 { told += 1;
                let kin = 0.5 * s.mass_g as f64 * 1e-3 * (s.speed_mm_s as f64 * 1e-3).powi(2);
                println!("{n} on {}: t{t} {} g {} mm/s, {} us, sound {:.2e} J of {kin:.1} (click {:.1e} thump {:.1e}), worked out in {took:.0?}", if d.on_stone { "stone" } else { "soil" }, s.mass_g, s.speed_mm_s, s.contact_us, s.energy() as f64 * 1e-12, s.click.pj as f64 * 1e-12, s.thump.pj as f64 * 1e-12);
                let mut p = s.partials.clone(); p.sort_by_key(|p| -p.pj);
                for p in p.iter().take(5) { print!("   {} Hz {:.1e} J {}/s", p.dhz / 10, p.pj as f64 * 1e-12, p.rate) }
                println!();
            } } }
        }
    }
}
