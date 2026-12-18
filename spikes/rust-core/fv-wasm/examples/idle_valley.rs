//! What a quiet generated valley costs a tick with no fire, as the page
//! runs it (a step and the view), `metres` across, in a season `dryness`
//! per mille dry (−1: no dead fuel, as before it): untouched, and with a
//! patch brought to 10 cm by a touch (100 J on grass, over the 50 J that stays coarse) and left alone, which
//! should go back to sleep.
//!   cargo run --release -p fv-wasm --example idle_valley -- 50 600 1000
use fv_core::cell::Cell;
use fv_wasm::sandbox::Sandbox;

/// Box cell (x, y, z): resident, or as the generator has it.
fn cell_at(s: &Sandbox, x: i32, y: i32, z: i32) -> Option<Cell> {
    let w = &s.sim().world;
    if x < 0 || y < 0 || z < 0 || x as usize >= w.nx || y as usize >= w.ny || z as usize >= w.nz { return None }
    let (x, y, z) = (x as usize, y as usize, z as usize);
    Some(match w.try_idx(x, y, z) {
        Some(i) => w.cells[i],
        None => *w.gen.as_ref()?.cells([(x / 8) as i32, (y / 8) as i32, (z / 8) as i32]).cell(((z % 8) * 8 + y % 8) * 8 + x % 8),
    })
}

fn run(s: &mut Sandbox, ticks: i64) -> f64 {
    let t0 = std::time::Instant::now();
    for _ in 0..ticks { s.step(1); s.view(); }
    t0.elapsed().as_secs_f64() * 1e3 / ticks as f64
}

fn main() {
    let a: Vec<i64> = std::env::args().skip(1).map(|v| v.parse().unwrap()).collect();
    let (m, ticks, dryness) = (a.first().copied().unwrap_or(50), a.get(1).copied().unwrap_or(600), a.get(2).copied().unwrap_or(1_000));
    let mut s = Sandbox::generated_in(m as u32, 7, dryness as i32).unwrap();
    while s.unsummarised() > 0 { s.view(); s.fill(1e9); }
    for _ in 0..100 { s.step(1); s.view(); }
    let idle = run(&mut s, ticks);
    // A touch on grass near the middle.
    let n = s.size();
    let (cx, cy) = (n[0] as i32 / 2, n[1] as i32 / 2);
    let spot = (0..200).flat_map(|d| [(cx + d, cy), (cx, cy + d)]).find(|&(x, y)| { let z = s.ground(x, y); z >= 0 && cell_at(&s, x, y, z).is_some_and(|c| c.substance == fv_core::substance::GRASS) }).expect("grass");
    let z = s.ground(spot.0, spot.1);
    s.heat(spot.0, spot.1, z, 100);
    for _ in 0..200 { s.step(1); s.view(); }
    let touched = run(&mut s, ticks);
    let w = &s.sim().world;
    println!("{m} m valley, dryness {dryness}: idle {idle:.2} ms a tick (step and view); after a touch on grass, {touched:.2} ms a tick, {} resident bricks, {} asleep", w.bricks(), w.sleep.asleep);
}
