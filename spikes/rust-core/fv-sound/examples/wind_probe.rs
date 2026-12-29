//! What the wind is doing and what is heard of it, second by second
//! (`cargo run --release -p fv-sound --example wind_probe -- MM_S [tree]`).
use fv_sound::event::How;
use fv_sound::{hear_all, scenes, Ears, Kind};

fn main() {
    let mm_s = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(1_500);
    let (mut sim, at) = scenes::breeze(mm_s, std::env::args().any(|a| a == "tree"));
    let mut ears = Ears::new();
    ears.head = Some(at);
    let mut spent = std::time::Duration::ZERO;
    for t in 1..=200u64 {
        sim.step();
        let t0 = std::time::Instant::now();
        let ev = ears.sense(&sim);
        let heard = hear_all(&sim.world, at, &ev, 24);
        spent += t0.elapsed();
        if t % 20 != 0 { continue }
        let db = |k: Kind| 10.0 * (heard.iter().filter(|h| h.kind == k).map(|h| h.total()).sum::<i64>().max(1) as f64).log10();
        let (mut air, mut touches, mut hz) = (vec![], 0, 0);
        for e in &ev { match &e.how { How::Stir(s) => { air.push(s.air_mm_s); touches += s.touches } How::Hum(h) => hz = hz.max(*h), _ => {} } }
        println!("{:3} s box {:5} mm/s, air in plants {:?}-{:?}, {touches} touches/s, hum to {hz} Hz | heard: rustle {:.0} dB, hum {:.0}, rumble {:.0}", t / 20, sim.flow.wind[0], air.iter().min(), air.iter().max(), db(Kind::WindVeg), db(Kind::WindHum), db(Kind::WindOpen));
    }
    println!("{} pieces; leaves left {}", sim.bodies.pieces.len(), sim.world.cells.iter().filter(|c| c.substance == fv_core::substance::LEAVES).count());
    println!("{:.3} ms a tick", spent.as_secs_f64() * 1000.0 / 200.0);
}
