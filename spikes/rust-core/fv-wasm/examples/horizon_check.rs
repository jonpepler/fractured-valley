//! Horizon heights against traced shares for the far land's sunlight (WO28
//! study): the share of open tops lit wrongly, by scene, sun height and lag.
//!
//!   cargo run --release -p fv-wasm --example horizon_check -- 16
fn main() {
    let m: f64 = std::env::args().nth(1).map_or(16.0, |s| s.parse().unwrap());
    let t = std::time::Instant::now();
    let rows = fv_wasm::valley::horizon_check(m, &[60.0, 8.0, 4.0, 2.0, -2.0], &[1.0, 3.0, 6.0]);
    println!("{:7} {:>5} {:>4} {:>6}  wrong: shares  aimed  horizon  +band   hybrid", "scene", "sun", "lag", "tops");
    for r in rows {
        println!("{:7} {:5.0} {:4.0} {:6}         {:5.1}% {:5.1}%  {:5.1}%  {:5.1}%  {:5.1}%", r.scene, r.sun, r.lag, r.n, r.wrong[0] * 100.0, r.wrong[1] * 100.0, r.wrong[2] * 100.0, r.wrong[3] * 100.0, r.wrong[4] * 100.0);
    }
    eprintln!("{:.0} s", t.elapsed().as_secs_f64());
}
