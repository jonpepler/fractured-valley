//! How long a sweep of the far land's shadows takes in real play (WO28):
//! the generated valley `METRES` wide (default 256, the largest the page
//! offers), driven as the page's worker drives it at 1× (a tick each 50
//! ms: the step, the view with its 12 ms budget, then the spare time's
//! fill, at most 30 ms), with the sun turned 1.5° after the drawing is
//! done. Prints the sweep's seconds of wall time and how many ticks.
//!
//!   cargo run --release -p fv-sandbox --example sweep_time -- 256
use fv_core::rad::Sky;
use std::time::Instant;

fn sky_at(elev: f64) -> Sky {
    let (u, h) = (elev.to_radians().sin(), elev.to_radians().cos());
    let az = 250f64.to_radians();
    let toward = [az.sin() * h, az.cos() * h, -u];
    Sky { sun_w_m2: (1000.0 * u.powf(0.6)) as i64, sun_dir: toward.map(|v| (v * 65_536.0) as i64), sky_w_m2: (60.0 * u.sqrt()) as i64, ..Sky::NIGHT }
}

fn main() {
    let metres: u32 = std::env::args().nth(1).map_or(256, |s| s.parse().unwrap());
    let t = Instant::now();
    let mut s = fv_wasm::sandbox::Sandbox::generated(metres, 7).unwrap();
    let size = s.size();
    let (cx, cy) = (size[0] as i32 / 2, size[1] as i32 / 2);
    let gz = s.ground(cx, cy);
    s.set_focus(cx, cy);
    s.set_screen(cx, cy, gz, 0, 960, 600);
    s.sim_mut().sky = sky_at(10.0);
    while s.unsummarised() + s.shadows_left() > 0 { let _ = s.view(); s.fill(1e9) }
    let _ = s.view();
    eprintln!("{metres} m valley {size:?} built and drawn in {:.1} s", t.elapsed().as_secs_f64());
    for (k, e) in [8.5, 7.0].into_iter().enumerate() {
        s.sim_mut().sky = sky_at(e);
        let t0 = Instant::now();
        let (mut ticks, mut started) = (0u32, false);
        loop {
            let tick = Instant::now();
            s.step(1);
            let _ = s.view();
            started |= s.shadows_left() > 0;
            let wait = 50.0 - tick.elapsed().as_secs_f64() * 1e3;
            if wait > 6.0 && s.unsummarised() + s.shadows_left() > 0 { s.fill((wait - 3.0).min(30.0)) }
            ticks += 1;
            // (Waiting out the rest of the tick costs nothing here: the
            // wall time counted is the worker's, a tick each 50 ms.)
            if started && s.shadows_left() == 0 { break }
            assert!(ticks < 100_000, "no sweep");
        }
        let busy = t0.elapsed().as_secs_f64();
        println!("sweep {k}: {ticks} ticks = {:.1} s of play at 1x ({busy:.1} s busy here)", ticks as f64 * 0.05);
    }
}
