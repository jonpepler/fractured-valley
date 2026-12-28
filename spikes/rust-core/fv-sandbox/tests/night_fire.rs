//! A campfire at night drawn as the game draws it (WO28; the lead's checks
//! of 28 Dec 2026 for "matches strip C"): the generated valley, its views
//! and the renderer's own adapting eye, a frame a tick, as
//! `examples/night_game.rs` and `web.rs`'s `Screen::draw`. By the moon and
//! by starlight alone, close up (the fire fills the view) and wide (the
//! fire small in the valley):
//!
//! - a fire never makes the land it doesn't light brighter;
//! - its pool falls off from bright by the fire to dim at the rim in
//!   several visible steps, not one flat colour;
//! - by starlight the pool is the moonlit fire's, the land round it darker;
//! - the eye never jumps as the fire takes.
//!
//! (That the pool runs on past the fine ground without an edge waits on the
//! simulation: a fire's light that leaves a light window is counted as gone
//! to the sky, and the coarse ground round it gets none: engine, WO28's note
//! of 28 Dec.)

use fv_core::rad::Sky;
use fv_core::substance::{KINDLING, SOIL, WOOD};
use fv_core::twilight;
use fv_sandbox::living::{compose_living, decode_living};
use fv_sandbox::*;
use fv_wasm::sandbox::Sandbox;

const W: u32 = 320;
const H: u32 = 200;

fn lum(p: &[u8]) -> f64 { 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64 }

/// What a camera saw: the last picture without the fire, the last with it,
/// and the exposure each frame while the fire took.
struct Seen { cold: Vec<u8>, lit: Vec<u8>, exposures: Vec<f32> }

/// The valley under `sky`, its campfire laid as `dusk_clip` lays it and lit
/// as the campfire scene lights it, seen by a camera at each of `scales`.
fn campfire(sky: Sky, scales: &[u32]) -> Vec<Seen> {
    let mut s = Sandbox::generated(40, 7).unwrap();
    s.set_film(true);
    let size = s.size();
    let (cx, cy) = (size[0] as i32 / 2, size[1] as i32 / 2);
    let gz = s.ground(cx, cy);
    s.set_focus(cx, cy);
    s.set_screen(cx, cy, gz, 0, W, H);
    for d in 0..25 { let (x, y) = (cx - 16 + d % 5 * 8, cy - 16 + d / 5 * 8); let z = s.ground(x, y); s.put_box(x, y, z + 3, x, y, z + 3, "air", 0, false, 0, 10.0).unwrap(); }
    let (fx, fy) = (cx + 3, cy + 3);
    let mut torch = Vec::new();
    for y in fy - 4..fy + 8 { for x in fx - 4..fx + 8 {
        let z = s.ground(x, y);
        s.put_box(x, y, z, x, y, z, "solid", SOIL, false, 0, 10.0).unwrap();
        s.put_box(x, y, z + 1, x, y, z + 4, "air", 0, false, 0, 10.0).unwrap();
        let (i, j) = (x - fx, y - fy);
        if (0..4).contains(&i) && (0..4).contains(&j) {
            s.put_box(x, y, z + 1, x, y, z + 1, "solid", KINDLING, false, 0, 15.0).unwrap();
            s.put_box(x, y, z + 2, x, y, z + 2, "solid", if (x + y) % 2 == 0 { KINDLING } else { WOOD }, false, 0, 15.0).unwrap();
            if j == 0 || j == 3 { s.put_box(x, y, z + 3, x, y, z + 3, "solid", WOOD, false, 0, 15.0).unwrap(); }
            if [(0, 0), (2, 1), (1, 3), (3, 2)].contains(&(i, j)) { torch.push((x, y, z + 1)) }
        }
    }}
    s.sim_mut().sky = sky;
    let pending = |s: &Sandbox| { let st = s.stats(); let i = st.find("\"pending\":").unwrap() + 10; st[i..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse::<u32>().unwrap() };
    let mut t = 0;
    while pending(&s) > 0 && t < 200 { s.step(1); t += 1 }
    let mut blocks = Blocks::default();
    let mut rs: Vec<fv_render::Renderer> = scales.iter().map(|_| fv_render::Renderer::new_headless(W, H).expect("a GPU adapter")).collect();
    let take = |s: &mut Sandbox, blocks: &mut Blocks, rs: &mut [fv_render::Renderer]| {
        let f = decode_frame(&s.view()).unwrap();
        if let Some(p) = f.patch { blocks.apply(f.bricks, p) }
        let (reset, ids) = blocks.take_changed();
        for r in rs.iter_mut() { r.set_far_blend(f.blend); if reset { r.clear_block_groups() } }
        for id in ids {
            let (mut b, mut far) = (Vec::new(), Vec::new());
            blocks.turned_brick(id, f.world, false, 0, &mut b, &mut far);
            for r in rs.iter_mut() { r.set_block_group_far(id, b.clone(), far.clone()) }
        }
        (f.view, f.world)
    };
    while s.unsummarised() + s.shadows_left() > 0 { take(&mut s, &mut blocks, &mut rs); s.fill(1e9) }
    let mut seen: Vec<Seen> = scales.iter().map(|_| Seen { cold: Vec::new(), lit: Vec::new(), exposures: Vec::new() }).collect();
    // 40 frames for the eye to settle on the cold camp; then the fire lit
    // (250 J into each torch cell a tick for 200 ticks) and 40 frames more.
    for k in 0..280u32 {
        let heating = (40..240).contains(&k);
        if heating { for p in &torch { s.heat(p.0, p.1, p.2, 250); } }
        s.step(1);
        let (view, world) = take(&mut s, &mut blocks, &mut rs);
        s.fill(30.0);
        let v = compose_world(None, &view, world, &[], &[], false, 1.0, 0);
        for (j, r) in rs.iter_mut().enumerate() {
            if let Ok(l) = decode_living(&s.living()) {
                let next = fv_draw::Living { tick: l.tick, figures: l.figures, covers: l.covers.unwrap_or_default(), foliage: l.foliage.unwrap_or_default(), twigs: l.twigs.unwrap_or_default(), wind: l.wind, ..Default::default() };
                r.set_living(compose_living(None, &next, world, 1.0, 0));
                if let Some(sk) = l.sky { r.set_sky(&sk) }
            } else { r.set_sky(&s.sim().sky) }
            r.set_world_box(Some([world[0] as i32, world[1] as i32]));
            let px = r.render(&v, &fv_render::Camera { centre: [fx + 2, fy + 2, gz], scale: scales[j] });
            if k == 39 { seen[j].cold = px.clone() }
            if k >= 40 { seen[j].exposures.push(r.stats.exposure) }
            if k == 279 { seen[j].lit = px }
        }
    }
    seen
}

/// Where the fire is in a picture: the middle of its brightest pixels.
fn fire_at(px: &[u8]) -> (f64, f64) {
    let mut l: Vec<f64> = px.chunks(4).map(lum).collect();
    let mut sorted = l.clone();
    sorted.sort_by(f64::total_cmp);
    let cut = sorted[sorted.len() * 997 / 1000];
    let (mut x, mut y, mut n) = (0.0, 0.0, 0.0);
    for (i, v) in l.iter_mut().enumerate() { if *v >= cut { x += (i % W as usize) as f64; y += (i / W as usize) as f64; n += 1.0 } }
    (x / n, y / n)
}

/// The firelit pool: warm pixels (redder than blue), not the flames.
fn pool(px: &[u8]) -> Vec<usize> { (0..px.len() / 4).filter(|&i| { let p = &px[i * 4..i * 4 + 4]; p[0] as i32 > p[2] as i32 + 12 && lum(p) < 235.0 }).collect() }

/// The pool's mean brightness in rings outward from the fire, `ring`
/// picture pixels wide (iso: across counts half), rings of 20 pixels or
/// more only.
fn falloff(px: &[u8], ring: f64) -> Vec<f64> {
    let (fx, fy) = fire_at(px);
    let mut sums: Vec<(f64, usize)> = Vec::new();
    for i in pool(px) {
        let (x, y) = ((i % W as usize) as f64, (i / W as usize) as f64);
        let r = (((x - fx) / 2.0).powi(2) + (y - fy).powi(2)).sqrt();
        let k = (r / ring) as usize;
        if sums.len() <= k { sums.resize(k + 1, (0.0, 0)) }
        sums[k].0 += lum(&px[i * 4..i * 4 + 4]);
        sums[k].1 += 1;
    }
    sums.into_iter().filter(|s| s.1 >= 20).map(|s| s.0 / s.1 as f64).collect()
}

#[test]
fn a_campfire_at_night_lights_its_pool_and_leaves_the_land_round_it_dark() {
    let moon = Sky::moon();
    let stars = twilight::clear_sky(-18.0, [0, 0, 65_536]);
    // Close: the fire fills much of the view. Wide: small in the valley.
    let scales = [4, 1];
    let by_moon = campfire(moon, &scales);
    let by_stars = campfire(stars, &scales);
    for (j, &scale) in scales.iter().enumerate() {
        for (what, seen) in [("moon", &by_moon[j]), ("stars", &by_stars[j])] {
            // Land the fire doesn't light: neither in its pool nor its
            // flames, and seen before it was lit (not the black past the
            // world's edge).
            let warm: std::collections::HashSet<usize> = pool(&seen.lit).into_iter().collect();
            let land: Vec<usize> = (0..seen.lit.len() / 4).filter(|i| !warm.contains(i) && lum(&seen.lit[i * 4..i * 4 + 4]) < 200.0 && (2.0..200.0).contains(&lum(&seen.cold[i * 4..i * 4 + 4]))).collect();
            let mean = |px: &[u8]| land.iter().map(|&i| lum(&px[i * 4..i * 4 + 4])).sum::<f64>() / land.len().max(1) as f64;
            let (cold, lit) = (mean(&seen.cold), mean(&seen.lit));
            let rings = falloff(&seen.lit, 3.0 * scale as f64);
            eprintln!("{what}, scale {scale}: land {cold:.1} cold, {lit:.1} with the fire ({} px); pool {} px, rings {:?}", land.len(), warm.len(), rings.iter().map(|v| v.round()).collect::<Vec<_>>());
            assert!(land.len() > 2000, "{what}, scale {scale}: land beyond the fire in view ({} px)", land.len());
            assert!(lit <= cold * 1.03 + 0.5, "{what}, scale {scale}: a fire never makes the land it doesn't light brighter: {lit:.1} against {cold:.1}");
            // Falloff: past the flames (the brightest ring), the pool dims
            // ring by ring (each no brighter than the last but a little)
            // to under half at its rim, in at least three visible steps.
            let top = rings.iter().cloned().fold(0.0, f64::max);
            let from = rings.iter().position(|&v| v == top).unwrap();
            let past = &rings[from..];
            assert!(past.len() >= 4, "{what}, scale {scale}: a pool of several rings: {past:?}");
            assert!(past.windows(2).all(|w| w[1] <= w[0] + 4.0), "{what}, scale {scale}: the pool dims outward: {past:?}");
            let steps = past.windows(2).filter(|w| w[0] - w[1] >= 6.0).count();
            assert!(steps >= 3, "{what}, scale {scale}: in visible steps ({steps}): {past:?}");
            assert!(*past.last().unwrap() < 0.5 * top, "{what}, scale {scale}: dim at its rim: {past:?}");
            // The eye takes the fire in over a second or so, never with a
            // jump from one frame to the next.
            let jump = seen.exposures.windows(2).map(|w| (w[1] / w[0]).max(w[0] / w[1])).fold(1.0f32, f32::max);
            assert!(jump < 1.25, "{what}, scale {scale}: the eye never jumps: {jump:.2} in a frame");
        }
        // By starlight the pool is the moonlit fire's; the land round it
        // darker.
        let pool_mean = |px: &[u8]| { let p = pool(px); p.iter().map(|&i| lum(&px[i * 4..i * 4 + 4])).sum::<f64>() / p.len().max(1) as f64 };
        let (pm, ps) = (pool_mean(&by_moon[j].lit), pool_mean(&by_stars[j].lit));
        eprintln!("scale {scale}: pool {pm:.1} by the moon, {ps:.1} by starlight");
        assert!(ps > 0.8 * pm && ps < 1.25 * pm, "scale {scale}: the starlit fire's pool is the moonlit one's: {ps:.1} against {pm:.1}");
        let land_mean = |seen: &Seen| { let warm: std::collections::HashSet<usize> = pool(&seen.lit).into_iter().collect(); let v: Vec<f64> = (0..seen.lit.len() / 4).filter(|i| !warm.contains(i) && lum(&seen.lit[i * 4..i * 4 + 4]) < 200.0).map(|i| lum(&seen.lit[i * 4..i * 4 + 4])).collect(); v.iter().sum::<f64>() / v.len().max(1) as f64 };
        let (lm, ls) = (land_mean(&by_moon[j]), land_mean(&by_stars[j]));
        assert!(ls < lm, "scale {scale}: by starlight the land round the fire is darker: {ls:.1} against {lm:.1}");
    }
}
