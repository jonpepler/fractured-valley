//! The sound budget on the generated valley: event work (sense + hear) per
//! tick on one thread, while a fire lit in the middle burns, and the packet
//! bytes the page would drain, and the dearest single ticks.
//!
//!   cargo run --release -p fv-wasm --example sound_bench [-- METRES [TICKS [PEOPLE]]]

use fv_wasm::sandbox::Sandbox;

fn main() {
    let metres: u32 = std::env::args().nth(1).and_then(|v| v.parse().ok()).unwrap_or(50);
    let ticks: u64 = std::env::args().nth(2).and_then(|v| v.parse().ok()).unwrap_or(600);
    let mut s = Sandbox::generated(metres, 7).expect("valley");
    let size = s.size();
    let (cx, cy) = (size[0] as i32 / 2, size[1] as i32 / 2);
    let gz = s.ground(cx, cy);
    // People round the listener, every other one walking off as the fire is lit.
    #[cfg(feature = "bodies")]
    for k in 0..std::env::args().nth(3).and_then(|v| v.parse().ok()).unwrap_or(0) {
        let (x, y) = (cx - 60 + 30 * (k % 5), cy - 60 + 30 * (k / 5));
        s.place_body(x, y, size[2] as i32 - 1, "person");
        if k % 2 == 0 { s.walk_to(x + 40, y + 25, false); }
    }
    s.sound_on(true);
    s.sound_listener(cx, cy, gz + 16);
    println!("valley {metres} m: {}×{}×{} cells, ground at z {gz}", size[0], size[1], size[2]);
    let (mut bytes, mut window_ms, mut window_ticks) = (0usize, 0.0f64, 0u64);
    let mut last_ms = 0.0;
    let mut each: Vec<(f64, u64)> = Vec::new();
    for t in 0..ticks {
        // The sandbox's ignite tool, held to the grass for five seconds.
        if (20..120).contains(&t) { for dy in -1..=1 { for dx in -1..=1 { s.heat(cx + dx, cy + dy, gz as i32 + 1, 500); } } }
        let tick_ms = s.step(1);
        bytes += s.sound_take().len();
        let now = s.sound_ms_per_tick() * (t + 1) as f64;
        window_ms += now - last_ms;
        each.push((now - last_ms, t));
        last_ms = now;
        window_ticks += 1;
        if (t + 1) % 100 == 0 {
            println!("tick {:>4}: sim {tick_ms:>7.1} ms/tick, sound {:.3} ms/tick over the last {window_ticks}", t + 1, window_ms / window_ticks as f64);
            (window_ms, window_ticks) = (0.0, 0);
        }
    }
    println!("mean sound work {:.3} ms/tick over {ticks} ticks; {bytes} packet bytes ({:.1} B/tick)", s.sound_ms_per_tick(), bytes as f64 / ticks as f64);
    each.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("dearest ticks: {}", each.iter().take(8).map(|(ms, t)| format!("{ms:.2} ms (tick {t})")).collect::<Vec<_>>().join(", "));
    println!("99 in 100 ticks under {:.2} ms", each[each.len() / 100].0);
    assert_eq!(s.sim().energy_gap(), 0);
    assert_eq!(s.sim().mass_gap(), 0);
}
