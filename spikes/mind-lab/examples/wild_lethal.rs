//! Note 06 (`rest3`): how often bodies are within `LETHAL_HOURS` of a lethal limit, and which.
//! `cargo run --release --example wild_lethal -- MODE SEED DAYS`
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec};
use fv_mind_lab::wild::world::{DEAD_DRY, TICK};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut s = Sim::build(&Spec::new(&expand_mode(&a[1]), a[2].parse().unwrap(), a[3].parse().unwrap()));
    let days: u64 = a[3].parse().unwrap();
    let (mut n, mut near, mut dry, mut asleep_near) = (0u64, 0u64, 0u64, 0u64);
    for t in 0..days * 86_400 / TICK {
        s.step(1, &(0..s.folk.len()).collect::<Vec<_>>());
        if t % 15 != 0 { continue; }
        for i in 0..s.w.bodies.len() {
            let b = &s.w.bodies[i];
            if !b.alive { continue; }
            n += 1;
            let h = s.w.life_hours(i);
            if (h as i32) < fv_mind_lab::mind::LETHAL_HOURS { near += 1; if b.dry > DEAD_DRY - 24 * 15 * 7 { dry += 1; } if b.asleep { asleep_near += 1; } }
        }
    }
    println!("person-hours {n}: within 24 h of a lethal limit {near} ({:.2}%), of them by thirst {dry}, asleep {asleep_near}", near as f64 * 100.0 / n as f64);
}
