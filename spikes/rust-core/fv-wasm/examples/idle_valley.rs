//! What a quiet generated valley costs a tick, with no fire: `metres`
//! across, `ticks` ticks after the first 100, in a season `dryness` per
//! mille dry (−1: no dead fuel, as before it).
//!   cargo run --release -p fv-wasm --example idle_valley -- 50 600 1000
fn main() {
    let a: Vec<i64> = std::env::args().skip(1).map(|v| v.parse().unwrap()).collect();
    let (m, ticks, dryness) = (a.first().copied().unwrap_or(50), a.get(1).copied().unwrap_or(600), a.get(2).copied().unwrap_or(1_000));
    let (mut sim, _) = fv_wasm::valley::build_in(m as u32, 7, dryness);
    for _ in 0..100 { sim.step() }
    let t0 = std::time::Instant::now();
    for _ in 0..ticks { sim.step() }
    let ms = t0.elapsed().as_secs_f64() * 1e3 / ticks as f64;
    let asleep = sim.world.sleep.asleep;
    println!("{m} m valley, dryness {dryness}: {ms:.2} ms a tick over {ticks} ticks (after 100); {} resident bricks, {asleep} asleep", sim.world.bricks());
}
