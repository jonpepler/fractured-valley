//! What one change of sky costs, view to screen, in a generated valley:
//! every drawn cell and block lit again from its shares (fv-wasm), the
//! patch made into bytes, read back, turned and handed to the renderer, and
//! the next frame drawn (against a frame with nothing new).
//!
//!   VK_ICD_FILENAMES=... cargo run --release -p fv-sandbox --example resend_cost -- 50 1 640 400
//!   (metres, detail 1 or 4, the native image's width and height: what's on
//!   it is drawn at 10 cm when zoomed in, the rest at 40 cm)
use fv_core::rad::Sky;
use fv_sandbox::*;
use std::time::Instant;

fn ms(t: Instant) -> f64 { t.elapsed().as_secs_f64() * 1e3 }
fn sun(e: f64) -> Sky { let (u, h) = (e.to_radians().sin(), e.to_radians().cos()); Sky { sun_w_m2: (1000.0 * u.powf(0.6)) as i64, sun_dir: [0.6 * h, 0.8 * h, -u].map(|v| (v * 65_536.0) as i64), sky_w_m2: (60.0 * u.sqrt()) as i64, ..Sky::NIGHT } }

fn main() {
    let a: Vec<u32> = std::env::args().skip(1).map(|s| s.parse().unwrap()).collect();
    let (m, detail, iw, ih) = (a[0], a[1] as u8, a[2] as i32, a[3] as i32);
    let (mut sim, mut v) = fv_wasm::valley::build(m, 7);
    sim.sky = sun(20.0);
    let w = &sim.world;
    let (cx, cy) = (w.nx as i32 / 2, w.ny as i32 / 2);
    v.set_detail(detail);
    v.set_screen(fv_wasm::valley::Screen { centre: [cx, cy, w.nz as i32 / 2], turns: 0, half: [iw / 2, ih / 2] });
    while v.unsummarised() + v.shadows_left() > 0 { v.fill(&sim, 1e9) }
    let nb = [w.nx / fv_core::world::B, w.ny / fv_core::world::B, w.nz / fv_core::world::B];
    let mut r = fv_render::Renderer::new_headless(480, 300).expect("GPU");
    let mut blocks = Blocks::default();
    let cam = fv_render::Camera { centre: [cx, cy, w.nz as i32 / 2], scale: 1 };
    for round in 0..4 {
        // Round 0: the first full patch; later rounds: the sky's light 5 %
        // weaker (as at dusk), so every drawn cell and block is lit again.
        if round > 0 { sim.sky.sky_w_m2 = sim.sky.sky_w_m2 * 95 / 100; sim.sky.sun_w_m2 = sim.sky.sun_w_m2 * 95 / 100 }
        let t = Instant::now();
        v.fill(&sim, 0.0);
        let t_relight = ms(t);
        let t = Instant::now();
        let (view, patch) = v.view(&sim);
        let t_view = ms(t);
        let t = Instant::now();
        let bytes = fv_wasm::valley::encode(&sim.world, nb, &view, patch.as_ref());
        let t_enc = ms(t);
        let t = Instant::now();
        let f = decode_frame(&bytes).unwrap();
        if let Some(p) = f.patch { blocks.apply(f.bricks, p) }
        let t_dec = ms(t);
        let t = Instant::now();
        let (_, ids) = blocks.take_changed();
        for id in &ids { let (mut b, mut far) = (Vec::new(), Vec::new()); blocks.turned_brick(*id, f.world, false, 0, &mut b, &mut far); r.set_block_group_far(*id, b, far) }
        let t_turn = ms(t);
        let comp = compose_world(None, &f.view, f.world, &[], &[], false, 1.0, 0);
        let t = Instant::now();
        let _ = r.render(&comp, &cam);
        let t_draw = ms(t);
        let t = Instant::now();
        let _ = r.render(&comp, &cam);
        let t_idle = ms(t);
        println!("{m} m, detail {detail}, image {iw}×{ih}, round {round}: {} bricks sent, {} drawn held; relight {t_relight:.1} ms, view {t_view:.1} ms, {:.2} MB encoded {t_enc:.1} ms, decoded {t_dec:.1} ms, turned and set {t_turn:.1} ms; frame {t_draw:.0} ms vs {t_idle:.0} ms idle (lavapipe)", ids.len(), blocks.len(), bytes.len() as f64 / 1e6);
    }
}
