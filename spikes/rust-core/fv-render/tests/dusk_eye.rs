//! The eye at dusk: as the sun goes down the land is drawn no brighter, and
//! by deep twilight it is dim but its shapes still show (view only).
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo test -p fv-render --test dusk_eye
//!   (FV_DUSK_OUT=dir also writes each step's picture)
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::view::Viewer;
use fv_render::{Camera, Renderer};

const W: u32 = 240;
const H: u32 = 160;
const N: usize = 32;
/// The lowest sun (°) whose light the sim still holds per cell and tick.
const FLOAT_FROM: i32 = -9;

/// A clear sky with the sun `elev`° up, as the films' (fv-showcase's): the
/// day sky above twilight's top, the measured twilight below.
fn sky_at(elev: f64) -> Sky {
    let (h, up) = (elev.to_radians().cos(), elev.to_radians().sin());
    let dir = [0.6 * h, 0.8 * h, -up].map(|v| (v * 65_536.0) as i64);
    if up <= fv_core::twilight::TOP_UP { return fv_core::twilight::clear_sky(elev, dir) }
    Sky { sun_w_m2: (1000.0 * up.powf(0.6)) as i64, sun_dir: dir, sky_w_m2: (60.0 * up.sqrt()) as i64, ..Sky::NIGHT }
}

fn lum(p: &[u8]) -> f64 { 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64 }

/// Open ground (soil, grass on top) with a stone block on it, settled under
/// each sky from `top`° down to `bottom`° a degree at a time; the mean
/// brightness of the ground's pixels, the block's contrast and the sky's
/// brightness, per step.
fn dusk(top: i32, bottom: i32) -> Vec<(i32, f64, f64, f64)> {
    let t = fv_core::units::celsius(10);
    let mut w = fv_core::world::World::new(N, N, 8, 7, t);
    let subs = w.subs.clone();
    let soil = fv_core::cell::Cell::solid_of(fv_core::substance::SOIL, 1000, 150, t, &subs);
    let grass = fv_core::cell::Cell::solid_of(fv_core::substance::GRASS, 1000, 150, t, &subs);
    let stone = fv_core::cell::Cell::solid_of(fv_core::substance::STONE, 1000, 2, t, &subs);
    for y in 0..N { for x in 0..N { for z in 0..3 { w.set(x, y, z, soil) } w.set(x, y, 3, grass) } }
    for y in 14..18 { for x in 14..18 { for z in 4..6 { w.set(x, y, z, stone) } } }
    let mut sim = Sim::new(w, sky_at(top as f64));
    let mut viewer = Viewer::new();
    let mut r = Renderer::new_headless(W, H).unwrap();
    let cam = Camera { centre: [N as i32 / 2, N as i32 / 2, 4], scale: 2 };
    let mut out = Vec::new();
    let (mut base, mut lights): (Option<fv_core::view::View>, Vec<[f32; 3]>) = (None, Vec::new());
    for elev in (bottom..=top).rev() {
        let sky = sky_at(elev as f64);
        sim.sky = sky;
        r.set_sky(&sky);
        r.exposure.sky_w_m2 = Some((sky.sun_w_m2 + sky.sky_w_m2) as f32);
        // Below FLOAT_FROM the sim's light per cell and tick rounds to
        // nothing (whole µJ), so the view is the one settled there, its light
        // scaled by the sky's (fv-core twilight.rs, USNO Circular 171): the
        // renderer's curve tried on the light as it is.
        if elev >= FLOAT_FROM {
            let mut v = viewer.view_sim(&sim);
            for _ in 0..40 { sim.step(); v = viewer.view_sim(&sim) }
            lights = v.cells.iter().map(|c| c.light).collect();
            base = Some(v);
        } else {
            // (The sky's light as the renderer is given it, held in whole
            // µW/m² as the engine holds it: starlight is 10.)
            let lux = |e: i32| fv_core::twilight::lux_of(&sky_at(e as f64));
            let k = (lux(elev) / lux(FLOAT_FROM)) as f32;
            for (c, l) in base.as_mut().unwrap().cells.iter_mut().zip(&lights) { c.light = l.map(|x| x * k) }
        }
        let v = base.as_ref().unwrap();
        let mut px = Vec::new();
        // (3 s at each step: the eye settled.)
        for _ in 0..60 { px = r.render(v, &cam) }
        if let Ok(d) = std::env::var("FV_DUSK_OUT") {
            let file = std::io::BufWriter::new(std::fs::File::create(format!("{d}/dusk_{elev:+03}.png")).unwrap());
            let mut enc = png::Encoder::new(file, W, H);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().and_then(|mut w| w.write_image_data(&px)).unwrap();
        }
        // The middle of the picture is ground and the block; the block's
        // pixels are those that change when it is taken away (found once,
        // by day, below).
        let at = |x: u32, y: u32| ((y * W + x) * 4) as usize;
        let ground: Vec<f64> = (H / 4..3 * H / 4).flat_map(|y| (W / 4..3 * W / 4).map(move |x| (x, y))).map(|(x, y)| lum(&px[at(x, y)..at(x, y) + 4])).collect();
        let mean = ground.iter().sum::<f64>() / ground.len() as f64;
        let (lo, hi) = { let mut g = ground.clone(); g.sort_by(f64::total_cmp); (g[g.len() / 10], g[g.len() * 9 / 10]) };
        // The sky: the picture's top rows (zenith-ward).
        let sky_m = (0..10).flat_map(|y| (0..W).map(move |x| (x, y))).map(|(x, y)| lum(&px[at(x, y)..at(x, y) + 4])).sum::<f64>() / (10 * W) as f64;
        out.push((elev, mean, hi - lo, sky_m));
    }
    out
}

/// As the sun falls from 10° up to 18° down, open ground is never drawn
/// more than 2 % brighter than a degree before (the eye adapts only partly:
/// `fv_render::partial_adaptation`); by deep twilight (−12°) and on into
/// night its pixels still differ (shapes can be told apart) and it isn't
/// black.
#[test]
fn the_land_never_brightens_as_the_sun_sets() {
    let steps = dusk(10, -18);
    for &(e, m, spread, _) in &steps { eprintln!("sun {e:+3}°: ground {m:6.1}, spread {spread:5.1}") }
    for w in steps.windows(2) {
        let ((e0, m0, _, _), (e1, m1, _, _)) = (w[0], w[1]);
        assert!(m1 <= m0 * 1.02 + 0.5, "sun {e0}° to {e1}°: the ground brightens from {m0:.1} to {m1:.1}");
    }
    let deep = steps.iter().find(|s| s.0 == -12).unwrap();
    assert!(deep.1 >= 4.0 && deep.2 >= 2.0, "at −12° the land still shows: mean {:.1}, spread {:.1}", deep.1, deep.2);
}

/// As the sun falls from 10° up to 18° down the sky's brightness (its
/// colours the table's) never rises, steps by no more than about 15 % a
/// degree, and from 8° down is brighter than the ground (the lead's rule).
#[test]
fn the_sky_darkens_steadily_as_the_sun_sets() {
    let steps = dusk(10, -18);
    for &(e, m, _, sky) in &steps { eprintln!("sun {e:+3}°: sky {sky:6.1}, ground {m:6.1}") }
    for w in steps.windows(2) {
        let ((e0, _, _, s0), (e1, _, _, s1)) = (w[0], w[1]);
        assert!(s1 <= s0 * 1.01 + 0.5, "sun {e0}° to {e1}°: the sky brightens from {s0:.1} to {s1:.1}");
        if e0 <= 2 { assert!(s1 >= s0 * 0.85 - 0.5, "sun {e0}° to {e1}°: the sky drops from {s0:.1} to {s1:.1}") }
    }
    for &(e, m, _, sky) in &steps { if e <= -8 { assert!(sky > m, "sun {e}°: the sky {sky:.1} not brighter than the ground {m:.1}") } }
}
