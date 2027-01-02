//! What the sound of a tree coming down costs, tick by tick: sensing and
//! hearing, one thread.
//!
//!   cargo run --release -p fv-sound --example tree_cost [-- TICKS]

use fv_sound::{hear_all, scenes, Ears, Kind};
use std::time::Instant;

fn main() {
    let ticks: u64 = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(160);
    let (mut sim, at) = scenes::felled();
    let mut ears = Ears::new();
    ears.head = Some(at);
    Ears::listen(&mut sim);
    ears.sense(&sim);
    let mut each = Vec::new();
    for t in 0..ticks {
        sim.step();
        let t0 = Instant::now();
        let ev = ears.sense(&sim);
        let heard = hear_all(&sim.world, at, &ev, 24);
        each.push((t0.elapsed().as_secs_f64() * 1e3, t));
        let hits = ev.iter().filter(|e| e.kind == Kind::Impact).count();
        if hits > 0 { println!("tick {t}: {} pieces, {hits} landings, {} breaks, {} voices, {:.2} ms", sim.bodies.pieces.len(), ev.iter().filter(|e| e.kind == Kind::Break).count(), heard.len(), each[each.len() - 1].0) }
    }
    println!("mean {:.3} ms", each.iter().map(|e| e.0).sum::<f64>() / ticks as f64);
    each.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("dearest: {}", each.iter().take(8).map(|(ms, t)| format!("{ms:.2} ms (tick {t})")).collect::<Vec<_>>().join(", "));
}
