//! Prints the campfire's flame heat and the roar events it makes: a
//! calibration aid (`cargo run --release -p fv-sound --example fire_probe`).
fn main() {
    let (mut sim, at) = fv_sound::scenes::campfire(24, 24);
    fv_sound::Ears::listen(&mut sim);
    let mut ears = fv_sound::Ears::new();
    for t in 0..1200u64 {
        sim.step();
        let evs = ears.sense(&sim);
        if t % 40 == 0 {
            let flame: i64 = sim.flames.as_deref().unwrap_or(&[]).iter().sum();
            let lit = sim.world.cells.iter().filter(|c| c.lit).count();
            let heard = fv_sound::hear_all(&sim.world, at, &evs, 24);
            let i: i64 = heard.iter().map(|h| h.total()).sum();
            let db = 10.0 * (i.max(1) as f64).log10();
            println!("{t} flame {flame} µJ/tick ({:.1} kW) lit {lit} events {} heard {:.0} dB SPL at the listener", flame as f64 * 20.0 / 1e9, evs.len(), db);
        }
    }
}
