//! What a fire is doing and what is heard of it, second by second
//! (`cargo run --release -p fv-sound --example fire_probe -- kindling|damp|embers|campfire`).
use fv_sound::event::How;
use fv_sound::{hear_all, scenes, Ears, Kind};

fn main() {
    let which = std::env::args().nth(1).unwrap_or("campfire".into());
    let (mut sim, at) = match which.as_str() { "campfire" => scenes::campfire(24, 24), w => scenes::fire(w) };
    Ears::listen(&mut sim);
    let mut ears = Ears::new();
    let (mut n, mut big, mut steam, mut loudest, mut roar) = (0, 0, 0u64, 0i64, 0i64);
    let (mut last, mut hiss) = (String::new(), 0i64);
    for t in 1..=std::env::args().nth(2).and_then(|v| v.parse().ok()).unwrap_or(600u64) {
        sim.step();
        let evs = ears.sense(&sim);
        for h in hear_all(&sim.world, at, &evs, 24) {
            if h.kind == Kind::FireCrackle { loudest = loudest.max(h.total()) } else if h.kind == Kind::FireRoar { roar += h.total() }
        }
        for e in &evs {
            match &e.how { How::Pop(p) => { n += 1; steam += p.steam as u64; if p.um >= 1000 { big += 1 } } How::Flame(f) => last = format!("{f:?}"), _ => {} }
            if e.kind == Kind::Sizzle { hiss += e.strength }
        }
        if t % 40 == 0 {
            let w = &sim.world;
            let kw = sim.flames.as_ref().unwrap().iter().sum::<i64>() as f64 * 20.0 / 1e9;
            let db = |v: i64| 10.0 * (v.max(1) as f64).log10();
            println!("{:4.0} s {kw:6.2} kW, pops {n} ({big} over 1 mm, {} % steam), roar {:5.1} dB, loudest {:.1} dB for 1 s, hiss {:.0} dB at 1 m, water {:.0} g | {last}", t as f64 / 20.0, steam / 10 / (n.max(1) as u64), db(roar / 40), db(loudest), db(hiss / 40 * 10 / 126), w.cells.iter().map(|c| c.water.0).sum::<i64>() as f64 / 1e6);
            (n, big, steam, loudest, roar, hiss) = (0, 0, 0, 0, 0, 0);
        }
    }
}
