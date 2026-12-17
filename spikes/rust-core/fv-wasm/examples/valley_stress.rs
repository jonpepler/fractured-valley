//! A fire front in the generated valley, the view made every tick at a
//! detail: for finding faults the browser shows only as "unreachable".
//!   cargo run --release -p fv-wasm --example valley_stress -- 100 4
use fv_wasm::sandbox::Sandbox;

fn main() {
    let a: Vec<u32> = std::env::args().skip(1).map(|v| v.parse().unwrap()).collect();
    let (m, detail) = (a.first().copied().unwrap_or(100), a.get(1).copied().unwrap_or(4));
    let mut s = Sandbox::generated(m, 7).unwrap();
    s.set_detail(detail);
    while s.unsummarised() > 0 { s.view(); s.fill(1e9); }
    let size = s.size();
    let (cx, cy) = (size[0] as i32 / 2 + 30, size[1] as i32 / 2 + 50);
    for t in 0..260 {
        if t < 120 {
            let k = t / 20;
            let (x, y) = (cx + (k - 3) * 5, cy + (k - 3) * 2);
            let z = s.ground(x, y);
            for d in 0..9 { s.heat(x + d % 3 - 1, y + d / 3 - 1, z, 500); }
        }
        s.step(1);
        let b = s.view();
        if t % 20 == 0 { eprintln!("tick {t}: {} B, {}", b.len(), s.stats()) }
    }
}
