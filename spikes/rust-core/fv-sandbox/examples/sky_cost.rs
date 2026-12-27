//! What the sky moving costs, natively, in a generated valley (WO28):
//!
//! - a change of sky: the valley's view after it (nothing is sent: the
//!   shader lights the far land from its shares), and the exposure's
//!   sample lit afresh (fv-render `far_sample`);
//! - a sweep of the shadows after the sun moves 1° at dusk: the slowest
//!   slice (one brick at least), the sweep's whole time, how many bricks
//!   it sends again, and their cost on the screen's side (read, turned,
//!   handed to the renderer);
//! - the frame with the far land lit by the shader against the same blocks
//!   lit on the CPU (lavapipe: a CPU's emulation, for comparing only).
//!
//!   VK_ICD_FILENAMES=... cargo run --release -p fv-sandbox --example sky_cost -- 50 1
//!   (metres, detail 1 = 10 cm or 4 = 40 cm)
use fv_core::rad::Sky;
use fv_render::far_sample::{percentile_mixed, Entry, FarSample};
use fv_sandbox::*;
use std::time::Instant;

fn ms(t: Instant) -> f64 { t.elapsed().as_secs_f64() * 1e3 }
fn sun(e: f64) -> Sky {
    let (u, h) = (e.to_radians().sin(), e.to_radians().cos());
    Sky { sun_w_m2: (1000.0 * u.max(0.0).powf(0.6)) as i64, sun_dir: [0.6 * h, 0.8 * h, -u].map(|v| (v * 65_536.0) as i64), sky_w_m2: (60.0 * u.max(0.0).sqrt()) as i64, ..Sky::NIGHT }
}

fn main() {
    let a: Vec<u32> = std::env::args().skip(1).map(|s| s.parse().unwrap()).collect();
    let (m, detail) = (a[0], a[1] as u8);
    let (mut sim, mut v) = fv_wasm::valley::build(m, 7);
    v.set_detail(detail);
    sim.sky = sun(5.0);
    let t = Instant::now();
    while v.unsummarised() + v.shadows_left() > 0 { v.fill(&sim, 1e9) }
    println!("{m} m at detail {detail}: drawn in {:.0} ms (sun 5°)", ms(t));
    let w = &sim.world;
    let nb = [w.nx / fv_core::world::B, w.ny / fv_core::world::B, w.nz / fv_core::world::B];
    let world = [w.nx, w.ny, w.nz];
    let (view, patch) = v.view(&sim);
    let bytes = fv_wasm::valley::encode(&sim.world, nb, &view, patch.as_ref(), [0.0; 2]);
    let mut blocks = Blocks::default();
    let f = decode_frame(&bytes).unwrap();
    blocks.apply(f.bricks, f.patch.unwrap());
    let (_, ids) = blocks.take_changed();
    // The renderer's sample of the far land, as set_block_group_far keeps it.
    let mut sample = FarSample::default();
    let (mut all_b, mut all_f) = (Vec::new(), Vec::new());
    for id in &ids {
        let (mut b, mut far) = (Vec::new(), Vec::new());
        blocks.turned_brick(*id, world, false, 0, &mut b, &mut far);
        sample.set(*id, b.iter().zip(&far).map(|(b, s)| Entry::new(*s, b.faces & fv_core::view::FACE_Z != 0)).collect());
        all_b.extend(b);
        all_f.extend(far);
    }
    println!("  {} far cells or blocks in {} bricks ({:.1} MB sent at 13 bytes each)", sample.len(), ids.len(), sample.len() as f64 * 13e-6);
    // A change of sky (the sun 0.1° lower: no sweep yet).
    let mut worst = 0.0f64;
    for k in 1..=5 {
        sim.sky = sun(5.0 - 0.1 * k as f64);
        let t = Instant::now();
        v.fill(&sim, 0.0);
        let (_, p) = v.view(&sim);
        let t_view = ms(t);
        assert!(p.is_none(), "a change of sky sent bricks");
        let t = Instant::now();
        let l = sample.lights(&fv_render::far_light(&sim.sky), 0.00003);
        let key = percentile_mixed(&[], &[], &l.lit, l.weight, 0.75);
        let t_sample = ms(t);
        worst = worst.max(t_view + t_sample);
        if k == 1 { println!("  a change of sky: fill + view {t_view:.2} ms (nothing sent), exposure's sample ({} lit) {t_sample:.2} ms, key {key:.3} W/m²", l.lit.len()) }
    }
    println!("  slowest of 5 changes of sky: {worst:.2} ms");
    // A sweep: the sun 1° lower than when last swept, run as the browser
    // runs it: each view, fill for the budget (the worker's most, 30 ms),
    // then the view and its patch; the screen reads, turns and sets what
    // changed (on the page's thread, beside the worker's).
    let mut r = fv_render::Renderer::new_headless(480, 300).expect("GPU");
    sim.sky = sun(4.0);
    let (mut views, mut sent, mut items, mut worker_most, mut screen_most, mut sent_most, mut fill_most, mut screen_all, mut fill_all) = (0, 0, 0, 0.0f64, 0.0f64, 0, 0.0f64, 0.0f64, 0.0f64);
    let t_all = Instant::now();
    let mut f = None;
    loop {
        let t = Instant::now();
        v.fill(&sim, 30.0);
        fill_most = fill_most.max(ms(t));
        fill_all += ms(t);
        let (view, patch) = v.view(&sim);
        let bytes = fv_wasm::valley::encode(&sim.world, nb, &view, patch.as_ref(), [0.0; 2]);
        worker_most = worker_most.max(ms(t));
        let t = Instant::now();
        let fr = decode_frame(&bytes).unwrap();
        if let Some(p) = fr.patch.clone() { sent += p.bricks.len(); sent_most = sent_most.max(p.bricks.len()); items += p.bricks.iter().map(|b| b.2.len()).sum::<usize>(); blocks.apply(fr.bricks, p) }
        let (_, ids) = blocks.take_changed();
        for id in &ids { let (mut b, mut far) = (Vec::new(), Vec::new()); blocks.turned_brick(*id, world, false, 0, &mut b, &mut far); r.set_block_group_far(*id, b, far) }
        screen_most = screen_most.max(ms(t));
        screen_all += ms(t);
        f = Some(fr);
        views += 1;
        if v.shadows_left() == 0 { break }
    }
    let f = f.unwrap();
    println!("  a sweep at dusk (sun 5° to 4°), 30 ms fills: {views} views, {:.0} ms; {sent} bricks ({items} cells or blocks) sent again, at most {sent_most} in a view; slowest view: fill {fill_most:.1} ms, worker {worker_most:.1} ms (fill, view, encode), screen {screen_most:.1} ms (read, turn, set); in all, fills {fill_all:.0} ms, screen {screen_all:.1} ms ({:.1} µs a brick sent)", ms(t_all), screen_all * 1e3 / sent.max(1) as f64);
    // Frames: the shader's far light against the CPU's.
    let comp = compose_world(None, &f.view, f.world, &[], &[], false, 1.0, 0);
    let cam = fv_render::Camera { centre: [world[0] as i32 / 2, world[1] as i32 / 2, world[2] as i32 / 2], scale: 1 };
    let light = fv_render::far_light(&sim.sky);
    let time = |r: &mut fv_render::Renderer| { let _ = r.render(&comp, &cam); let t = Instant::now(); for _ in 0..5 { let _ = r.render(&comp, &cam); } ms(t) / 5.0 };
    let (mut cpu, mut gpu) = (fv_render::Renderer::new_headless(480, 300).expect("GPU"), fv_render::Renderer::new_headless(480, 300).expect("GPU"));
    for r in [&mut cpu, &mut gpu] { r.set_sky(&sim.sky) }
    for (g, (b, s)) in all_b.chunks(512).zip(all_f.chunks(512)).enumerate() {
        cpu.set_block_group(g as u32, b.iter().zip(s).map(|(b, s)| { let mut b = *b; b.cell.light = light.lit_q(s); b }).collect());
        gpu.set_block_group_far(g as u32, b.to_vec(), s.to_vec());
    }
    let (tc, tg) = (time(&mut cpu), time(&mut gpu));
    println!("  frame (lavapipe, 480×300): far light from the CPU {tc:.0} ms, from the shader {tg:.0} ms");
}
