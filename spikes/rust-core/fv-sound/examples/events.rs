//! Prints every one-shot sound event of a scene (what knocked, broke, popped
//! or bubbled, when, where and with how much energy), to check that each has
//! a cause in the world:
//!   cargo run --release -p fv-sound --example events -- drops|campfire [TICKS]
use fv_sound::{scenes, Ears};

fn main() {
    let scene = std::env::args().nth(1).unwrap_or_else(|| "drops".into());
    let ticks: u64 = std::env::args().nth(2).and_then(|v| v.parse().ok()).unwrap_or(400);
    let mut sim = if scene == "campfire" { scenes::campfire(32, 28).0 } else { scenes::drops(32, 32).0 };
    let mut ears = Ears::new();
    Ears::listen(&mut sim);
    for _ in 0..ticks {
        sim.step();
        for e in ears.sense(&sim).iter().filter(|e| e.kind.transient()) {
            println!("tick {:>5}  {:?} material {} own {} at {:?}  {} pJ", sim.world.tick, e.kind, e.material, e.material2, e.at, e.strength);
        }
        let p: Vec<String> = sim.bodies.pieces.iter().filter(|p| p.asleep.is_none()).map(|p| format!("#{} n{} gw {} ke {}", p.id, p.cells.len(), p.gravity_work, p.kinetic)).collect();
        if scene == "drops" && !p.is_empty() { println!("tick {:>5}      pieces {}", sim.world.tick, p.join("; ")) }
    }
}
