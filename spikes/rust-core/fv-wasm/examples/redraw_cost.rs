//! What a sweep of the shadows costs in a generated valley, at 40 cm and
//! at 10 cm: the valley filled, the sun moved 2°, then the time until
//! every drawn brick is traced toward it again; and the time to light
//! every drawn cell or block afresh from its shares (a change of sky).
//!
//!   cargo run --release -p fv-wasm --example redraw_cost -- 50
use fv_core::rad::Sky;
use std::time::Instant;
fn sun(e: f64) -> Sky { let (u, h) = (e.to_radians().sin(), e.to_radians().cos()); Sky { sun_w_m2: (1000.0 * u.powf(0.6)) as i64, sun_dir: [0.6 * h, 0.8 * h, -u].map(|v| (v * 65_536.0) as i64), sky_w_m2: (60.0 * u.sqrt()) as i64, ..Sky::NIGHT } }
fn main() {
    let m: u32 = std::env::args().nth(1).map_or(50, |s| s.parse().unwrap());
    for detail in [fv_wasm::valley::DETAIL_40CM, fv_wasm::valley::DETAIL_10CM] {
        let (mut sim, mut v) = fv_wasm::valley::build(m, 7);
        v.set_detail(detail);
        sim.sky = sun(20.0);
        while v.unsummarised() > 0 { v.fill(&sim, 1e9) }
        v.view(&sim);
        let drawn = v.current().len();
        sim.sky = sun(22.0);
        let t = Instant::now();
        v.fill(&sim, 0.0);
        let relight = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        while v.unsummarised() + v.shadows_left() > 0 { v.fill(&sim, 1e9) }
        let sweep = t.elapsed().as_secs_f64() * 1e3;
        let (_, p) = v.view(&sim);
        println!("{m} m at detail {detail}: {drawn} drawn; every one lit from its shares in {relight:.1} ms; shadows swept in {sweep:.0} ms; {} bricks sent", p.map_or(0, |p| p.bricks.len()));
    }
}
