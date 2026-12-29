//! What a dropped block sounds, tick by tick (one landing is one knock).
use fv_sound::{scenes, sense::Ears};
fn main() {
    let (mut sim, _) = scenes::drops(32, 32);
    Ears::listen(&mut sim);
    let mut ears = Ears::new();
    for t in 0..380u64 {
        sim.step();
        for e in ears.sense(&sim).iter().filter(|e| e.kind.transient()) {
            let Some(s) = &e.strike else { println!("tick {t} {:?} {}", e.kind, e.strength); continue };
            println!("tick {t} hit {} own {} {} g at {} mm/s, contact {} us, click {} pJ, thump {} pJ", e.material, e.material2, s.mass_g, s.speed_mm_s, s.contact_us, s.click.pj, s.thump.pj);
            for p in s.partials.iter().take(8) { print!("  {}Hz {}/s {}", p.dhz / 10, p.rate, p.pj) }
            println!();
        }
    }
}
