//! How long the generated valley's view takes: the first frame, how many
//! frames (and how long) until the whole valley is in, then each frame of
//! the idle valley, then frames during a grass fire.
//!
//!   cargo run --release -p fv-wasm --example valley_view -- 50 100 256
//!
//! With `FV_MEM_ONLY=1`, only draws each whole valley at 10 cm (to watch
//! the memory it takes).
use fv_wasm::sandbox::Sandbox;
use std::time::Instant;

fn ms(t: Instant) -> f64 { t.elapsed().as_secs_f64() * 1e3 }

fn main() {
    if std::env::var("FV_MEM_ONLY").is_ok() {
        // Only fill a whole valley at 10 cm (to see the memory it takes).
        for m in std::env::args().skip(1).map(|a| a.parse::<u32>().unwrap()) { println!("{m} m: {} drawn", blocks(m)) }
        return;
    }
    for m in std::env::args().skip(1).map(|a| a.parse::<u32>().unwrap()) {
        let t = Instant::now();
        let mut s = Sandbox::generated(m, 7).unwrap();
        let build = ms(t);
        let t = Instant::now();
        let first = s.view();
        let first_ms = ms(t);
        let (mut frames, t) = (0, Instant::now());
        while s.unsummarised() > 0 { s.view(); frames += 1 }
        let fill_ms = ms(t);
        // Idle: view alone, every frame (no ticks, so nothing changes).
        let t = Instant::now();
        let mut bytes = 0;
        for _ in 0..20 { bytes = s.view().len(); }
        let idle = ms(t) / 20.0;
        let size = s.size();
        let (cx, cy) = (size[0] as i32 / 2, size[1] as i32 / 2);
        let gz = s.ground(cx, cy);
        let (mut view_ms, mut most, mut parts) = (0.0f64, 0usize, [0.0f64; 3]);
        for t in 0..80 {
            if t < 60 { for d in 0..16 { s.heat(cx + d % 4, cy + d / 4, gz, 400); } }
            s.step(1);
            let v = Instant::now(); let b = s.view(); view_ms += ms(v); most = most.max(b.len());
            let p = s.view_parts_ms(); for k in 0..3 { parts[k] += p[k] / 80.0 }
        }
        println!("{m} m ({}×{}×{} cells): build {build:.0} ms; first view {first_ms:.1} ms ({} B); whole valley in after {frames} more views, {fill_ms:.0} ms; idle view {idle:.2} ms ({bytes} B); view during a fire {:.1} ms/frame (largest {most} B); {} drawn; during the fire: update {:.1} ms, refined cells {:.1} ms, haze {:.1} ms", size[0], size[1], size[2], first.len(), view_ms / 80.0, blocks(m), parts[0], parts[1], parts[2]);
    }
}

/// How many 40 cm blocks a whole valley draws (what the screen holds).
#[allow(dead_code)]
pub fn blocks(m: u32) -> usize {
    let (sim, mut v) = fv_wasm::valley::build(m, 7);
    while v.unsummarised() > 0 { v.fill(&sim, 1000.0) }
    v.view(&sim);
    v.current().len()
}
