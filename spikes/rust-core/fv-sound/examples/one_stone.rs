//! A stone's landing, piece by piece: where its sound's energy sits.
//! `cargo run --release -p fv-sound --example one_stone`
use fv_core::substance::*;
use fv_sound::{scenes::{drop_one, Drop}, Ears};
fn main() {
    for (name, substance, size) in [("stone 20 cm", STONE, [2, 2, 2]), ("log 1 m", WOOD, [10, 1, 1])] { for on_stone in [false, true] { for height in [2, 13] {
        let (mut sim, at) = drop_one(Drop { substance, size, fill: 1000, moisture: 0, height, on_stone, on_grass: false });
        let mut ears = Ears::new();
        ears.sense(&sim);
        for _ in 0..40 {
            sim.step();
            let ev = ears.sense(&sim);
            for (e, h) in ev.iter().zip(fv_sound::hear_all(&sim.world, at, &ev, 24)) { if let Some(s) = &e.strike { if s.speed_mm_s > 1000 {
                println!("{name} on {}: {:.1} m/s, touch {} us; click {:.1e} J, thump {:.1e} J; octaves heard {:?}", if on_stone { "rock" } else { "soil" }, s.speed_mm_s as f64 / 1e3, s.contact_us, s.click.pj as f64 * 1e-12, s.thump.pj as f64 * 1e-12, h.bands.map(|b| (10.0 * (b.max(1) as f64).log10()) as i64));
                for p in s.partials.iter().take(5) { print!("   {} Hz {:.1e} J, gone in {} ms", p.dhz / 10, p.pj as f64 * 1e-12, 13_816 / p.rate) }
                println!();
            } } }
        }
    } } }
}
