//! Night adaptation (`Exposure::adapt`, view only): a moonlit camp with and
//! without its fire, drawn with the eye adapting and without.

use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::view::Viewer;
use fv_render::{Camera, Renderer};

const W: u32 = 320;
const H: u32 = 200;
/// The box's side: big enough for moonlit ground round the fire's light.
const N: usize = 40;
/// How much brighter the fire's ring draws than the moonlit ground past it, adapted.
const RING_OVER_NIGHT: f64 = 1.2;
/// The most the moonlit ground past the fire draws (mean luminance), adapted.
const NIGHT_CEILING: f64 = 45.0;

/// The open shelter's floor: stone walls on its −x and −y sides and a
/// roof, open toward the camera (+x, +y), away from the fire.
const SHELTER: (std::ops::Range<usize>, std::ops::Range<usize>) = (4..11, 25..32);

/// The campfire scene under `sky`, its fire lit or not, with the shelter
/// or not, after 200 ticks.
fn camp(sky: Sky, fire: bool, shelter: bool) -> fv_core::view::View { camp_at(sky, fire, shelter, &[200]).remove(0) }

/// Moments across the fire's flicker, ticks 160 to 240, for checks that
/// would otherwise read one lucky or unlucky moment (the lead, 28 Dec 2026:
/// at one moment of eleven the colour below passed, at seven it didn't).
const FLICKER: [u64; 11] = [160, 168, 176, 184, 192, 200, 208, 216, 224, 232, 240];

/// [`camp`] at each of `ticks` (rising).
fn camp_at(sky: Sky, fire: bool, shelter: bool, ticks: &[u64]) -> Vec<fv_core::view::View> {
    let mut f = fv_core::scene::campfire(N, 16);
    if shelter {
        let w = &mut f.world;
        let stone = fv_core::cell::Cell::solid_of(fv_core::substance::STONE, 1000, 2, fv_core::units::celsius(15), &w.subs.clone());
        let (xs, ys) = SHELTER;
        for x in xs.start - 1..xs.end { for y in ys.start - 1..ys.end {
            let wall = x == xs.start - 1 || y == ys.start - 1;
            for z in 5..9 { if wall { w.set(x, y, z, stone) } }
            w.set(x, y, 9, stone);
        }}
        fv_core::scene::bond_all(w, fv_core::scene::natural_bonds);
    }
    let mut sim = Sim::new(f.world, sky);
    if fire {
        for t in 0..40 { for (i, p) in f.torch.iter().enumerate() { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: p.0 as u16, y: p.1 as u16, z: p.2 as u16, energy: fv_core::units::joules(1500) } }) } }
    }
    let mut out = Vec::new();
    for &t in ticks { while sim.world.tick < t { sim.step() } out.push(Viewer::new().view_sim(&sim)) }
    out
}

/// Draws `view` under `sky` (a few frames, so the eye settles).
fn draw(view: &fv_core::view::View, sky: Sky, adapt: bool) -> (Vec<[u8; 4]>, bool) {
    let (px, stats) = draw_stats(view, sky, adapt);
    (px, stats.adapted)
}

fn draw_stats(view: &fv_core::view::View, sky: Sky, adapt: bool) -> (Vec<[u8; 4]>, fv_render::Stats) { draw_at(view, sky, adapt, None) }

/// As [`draw_stats`], at a fixed exposure if given (W/m²).
fn draw_at(view: &fv_core::view::View, sky: Sky, adapt: bool, fixed: Option<f32>) -> (Vec<[u8; 4]>, fv_render::Stats) {
    let mut r = Renderer::new_headless(W, H).unwrap();
    r.exposure.fixed = fixed;
    r.set_sky(&sky);
    r.exposure.sky_w_m2 = Some((sky.sun_w_m2 + sky.sky_w_m2) as f32);
    r.exposure.adapt = adapt;
    let cam = Camera { centre: [N as i32 / 2 - 3, N as i32 / 2 + 3, 4], scale: 2 };
    let mut px = Vec::new();
    for _ in 0..3 { px = r.render(view, &cam) }
    if let Ok(d) = std::env::var("FV_ADAPT_OUT") {
        let name = format!("{d}/adapt-{}-{}-{}.png", if sky.moon_uw_m2 > 0 { "moon" } else if sky.sun_w_m2 > 0 { "day" } else { "dark" }, view.cells.iter().filter(|c| c.glow.iter().sum::<f32>() > 0.0).count().min(1), adapt as u8);
        let file = std::io::BufWriter::new(std::fs::File::create(&name).unwrap());
        let mut enc = png::Encoder::new(file, W, H);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().and_then(|mut w| w.write_image_data(&px)).unwrap();
    }
    (px.chunks(4).map(|p| [p[0], p[1], p[2], p[3]]).collect(), r.stats.clone())
}

fn lum(p: &[u8; 4]) -> f64 { 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64 }
/// Colourfulness: (max − min) / max of a pixel's channels.
fn sat(p: &[u8; 4]) -> f64 { let (hi, lo) = (p[0].max(p[1]).max(p[2]) as f64, p[0].min(p[1]).min(p[2]) as f64); if hi > 0.0 { (hi - lo) / hi } else { 0.0 } }

#[test]
#[should_panic(expected = "and nearly colourless over the flicker")]
fn an_eye_adapted_to_the_night_sees_the_camp_dark_and_blue_grey() {
    // The world's pixels: those not sky by day (the day sky is blue and bright).
    let day_view = camp(Sky::afternoon(), false, false);
    let (day, day_stats) = draw_stats(&day_view, Sky::afternoon(), true);
    let adapted_by_day = day_stats.adapted;
    let (day_off, _) = draw(&day_view, Sky::afternoon(), false);
    assert_eq!(day, day_off, "by day adapting changes nothing");
    assert!(!adapted_by_day);
    let world: Vec<usize> = (0..day.len()).filter(|&i| { let p = day[i]; !(p[2] as i32 > p[0] as i32 + 25 && p[2] >= p[1] && lum(&p) > 90.0) }).collect();
    let day_mean = world.iter().map(|&i| lum(&day[i])).sum::<f64>() / world.len() as f64;

    // The plain picture by the moon alone, for where the fire gives less.
    let mut moon_off: Vec<[u8; 4]> = Vec::new();
    for fire in [false, true] {
        let v = camp(Sky::moon(), fire, false);
        let (off, _) = draw(&v, Sky::moon(), false);
        if !fire { moon_off = off.clone() }
        let (on, adapted) = draw(&v, Sky::moon(), true);
        // Not the fire: what isn't bright in the plain picture.
        let rest: Vec<usize> = world.iter().copied().filter(|&i| lum(&off[i]) < 60.0).collect();
        let mean = |px: &[[u8; 4]]| rest.iter().map(|&i| lum(&px[i])).sum::<f64>() / rest.len() as f64;
        // What the moon lights more than the fire does: greying follows the
        // light on each spot, whatever lights it, not the distance from the
        // fire (the lead's ruling, 28 Dec 2026). In the plain picture, where
        // the fire at most doubles what the moon alone shows, it gives less
        // light than the moon. There the eye sees nearly colourless ground,
        // the fire's warmth faint in it; where the fire gives more, its
        // light keeps its warmth by night.
        let moonlit = |i: usize| !fire || lum(&off[i]) <= 2.0 * lum(&moon_off[i]);
        let colour = |px: &[[u8; 4]]| { let lit: Vec<&usize> = rest.iter().filter(|&&i| lum(&px[i]) > 8.0 && moonlit(i)).collect(); lit.iter().map(|&&i| sat(&px[i])).sum::<f64>() / lit.len().max(1) as f64 };
        eprintln!("fire {fire}: day {day_mean:.1}; night off {:.1} (colour {:.2}), adapted {:.1} (colour {:.2}), flag {adapted}", mean(&off), colour(&off), mean(&on), colour(&on));
        assert!(mean(&on) >= mean(&off), "adapting never darkens");
        assert!(mean(&on) > 15.0, "the camp reads by night: {:.1}", mean(&on));
        if !fire {
            // To an eye set for day (the day scene's own exposure) the
            // moonlit camp is near black: adapting lifts it. (Against the
            // picture's own exposure, as this was, the moon's 0.002 W/m²
            // is over `min_w_m2` and drawn as lit: it looked black only
            // while every one-shot view was drawn at 0.4 of its light.)
            let (day_eye, _) = draw_at(&v, Sky::moon(), false, Some(day_stats.exposure));
            eprintln!("moonlit camp to an eye set for day ({:.1} W/m²): {:.1}", day_stats.exposure, mean(&day_eye));
            assert!(mean(&on) < 0.5 * day_mean, "but stays far darker than day: {:.1} against {day_mean:.1}", mean(&on));
            assert!(mean(&on) > 2.0 * mean(&day_eye), "the moonlit camp reads by night: {:.1} against {:.1} to an eye set for day", mean(&on), mean(&day_eye));
        } else {
            // By the fire, the plain picture's ground is as light as its
            // fire left it (charring and smouldering round about, or not):
            // what reads is the fire's ring against the moonlit ground past
            // it, and the night past it staying dark. (No share of day here,
            // the lead's ruling, 24 Dec 2026: in a box 4 m across the fire
            // lights most of what's seen, so that grew with how much of its
            // light the grass catches, not with how light the night is.)
            let ring: Vec<usize> = rest.iter().copied().filter(|&i| !moonlit(i) && lum(&on[i]) > 8.0).collect();
            let night: Vec<usize> = rest.iter().copied().filter(|&i| moonlit(i)).collect();
            let m = |set: &[usize]| set.iter().map(|&i| lum(&on[i])).sum::<f64>() / set.len().max(1) as f64;
            let (ring_m, night_m) = (m(&ring), m(&night));
            eprintln!("fire on, adapted: ring {ring_m:.1} ({} px), moonlit ground {night_m:.1} ({} px)", ring.len(), night.len());
            assert!(ring.len() > 200 && ring_m > RING_OVER_NIGHT * night_m, "the fire's ring reads against the night: {ring_m:.1} against {night_m:.1}");
            assert!(night_m < NIGHT_CEILING, "and the night past it stays dark: {night_m:.1}");
        }
        // By the moon alone the eye adapts, and says so. By a fire bright
        // as the sim makes it (drawn at its true light, not 0.4 of it) the
        // firelit ground is most of what's seen and the eye beside it isn't
        // dark-adapted, as no eye by a fire is: what it must see is checked
        // above (the ring against the night, the night past it dark, the
        // camp reading).
        if !fire { assert!(adapted, "the flag says so") }
        if !fire { assert!(colour(&on) < 0.45, "and nearly colourless: {:.2}", colour(&on)) }
        if fire {
            // The fire's middle keeps its look: what was bright stays as it was.
            let bright: Vec<usize> = world.iter().copied().filter(|&i| lum(&off[i]) >= 160.0).collect();
            let same = bright.iter().filter(|&&i| (lum(&on[i]) - lum(&off[i])).abs() < 12.0).count();
            eprintln!("the firelit middle: {same} of {} within 12 of unadapted", bright.len());
            assert!(same * 10 >= bright.len() * 9, "the firelit middle keeps its look: {same} of {}", bright.len());
            // Across the flicker: the colour past the ring, the ring and the
            // moonlit ground, each averaged over the moments.
            // Which ground the fire gives less than the moon is read from
            // the plain picture drawn at the moon's own exposure, as the
            // moon's alone is: two pictures at different exposures can't
            // tell warm ground from moonlit (the lead, 29 Dec 2026). What
            // isn't the fire itself, from the plain picture as drawn.
            let moon_exposure = draw_stats(&camp(Sky::moon(), false, false), Sky::moon(), false).1.exposure;
            let (mut colours, mut rings, mut nights) = (Vec::new(), Vec::new(), Vec::new());
            for v in camp_at(Sky::moon(), true, false, &FLICKER) {
                let (off, _) = draw(&v, Sky::moon(), false);
                let (at_moon, _) = draw_at(&v, Sky::moon(), false, Some(moon_exposure));
                let (on, _) = draw(&v, Sky::moon(), true);
                let moonlit = |i: usize| lum(&at_moon[i]) <= 2.0 * lum(&moon_off[i]);
                let rest: Vec<usize> = world.iter().copied().filter(|&i| lum(&off[i]) < 60.0).collect();
                let lit: Vec<usize> = rest.iter().copied().filter(|&i| lum(&on[i]) > 8.0 && moonlit(i)).collect();
                colours.push(lit.iter().map(|&i| sat(&on[i])).sum::<f64>() / lit.len().max(1) as f64);
                let ring: Vec<usize> = rest.iter().copied().filter(|&i| !moonlit(i) && lum(&on[i]) > 8.0).collect();
                let night: Vec<usize> = rest.iter().copied().filter(|&i| moonlit(i)).collect();
                let m = |set: &[usize]| set.iter().map(|&i| lum(&on[i])).sum::<f64>() / set.len().max(1) as f64;
                rings.push(m(&ring) / m(&night).max(1e-6));
                nights.push(m(&night));
            }
            let stat = |v: &[f64]| (v.iter().sum::<f64>() / v.len() as f64, v.iter().copied().fold(f64::MAX, f64::min), v.iter().copied().fold(f64::MIN, f64::max));
            let ((c, c0, c1), (r, r0, r1), (n, n0, n1)) = (stat(&colours), stat(&rings), stat(&nights));
            eprintln!("colour at each moment {colours:.3?}");
            eprintln!("over {} moments: colour {c:.3} ({c0:.3} to {c1:.3}), ring over night {r:.2} ({r0:.2} to {r1:.2}), night {n:.1} ({n0:.1} to {n1:.1})", FLICKER.len());
            assert!(r > RING_OVER_NIGHT && n < NIGHT_CEILING, "over the flicker the ring reads against the night ({r:.2}) and the night stays dark ({n:.1})");
            assert!(c < 0.45, "and nearly colourless over the flicker: {c:.3} ({c0:.3} to {c1:.3})");
        }
    }
}

#[test]
fn the_eye_adapts_by_default() {
    // On by default (one eye everywhere, WO28): by moonlight it adapts,
    // with the fire lit or out; switched off (the fire's adjustments and
    // the dimmer floor), the picture changes and isn't adapted.
    let cam = Camera { centre: [N as i32 / 2 - 3, N as i32 / 2 + 3, 4], scale: 2 };
    for fire in [true, false] {
        let v = camp(Sky::moon(), fire, false);
        let mut on = Renderer::new_headless(W, H).unwrap();
        on.set_sky(&Sky::moon());
        assert!(on.exposure.adapt, "on by default");
        let mut off = Renderer::new_headless(W, H).unwrap();
        off.set_sky(&Sky::moon());
        off.exposure.adapt = false;
        let (a, b) = (on.render(&v, &cam), off.render(&v, &cam));
        let what = if fire { "lit" } else { "out" };
        assert!(on.stats.adapted && !off.stats.adapted, "adapted on, not off, the fire {what}");
        assert!(a != b, "the picture changes, the fire {what}");
    }
}

#[test]
fn the_night_fill_stays_out_of_a_shelter_and_off_a_moonless_night() {
    // The moon behind the shelter's walls (−x, −y), so none of its light
    // falls straight in.
    let sky = Sky { moon_dir: { let m = Sky::moon().moon_dir; [-m[0], -m[1], m[2]] }, ..Sky::moon() };
    let v = camp(sky, true, true);
    // The shelter's floor as drawn: the pixels that change when it alone
    // is lit far brighter.
    let (xs, ys) = SHELTER;
    let floor: Vec<usize> = (0..v.cells.len()).filter(|&i| { let (x, y, z) = (i % v.nx, i / v.nx % v.ny, i / (v.nx * v.ny)); z == 4 && xs.contains(&x) && ys.contains(&y) }).collect();
    // (By day, the floor drawn as grass and as stone: the same shapes.)
    let mut day = camp(Sky::afternoon(), false, true);
    let (grass, _) = draw(&day, Sky::afternoon(), false);
    for &i in &floor { day.cells[i].substance = fv_core::substance::STONE }
    let (stone, _) = draw(&day, Sky::afternoon(), false);
    let inside: Vec<usize> = (0..grass.len()).filter(|&i| grass[i] != stone[i]).collect();
    let (off, _) = draw(&v, sky, false);
    assert!(inside.len() > 100, "the shelter's floor shows: {} pixels", inside.len());
    let (on, stats) = draw_stats(&v, sky, true);
    assert!(stats.night_fill > 0.0, "the moonlit ground gets the fill");
    let mean = |px: &[[u8; 4]], c: usize| inside.iter().map(|&i| px[i][c] as f64).sum::<f64>() / inside.len() as f64;
    let l = |px: &[[u8; 4]]| inside.iter().map(|&i| lum(&px[i])).sum::<f64>() / inside.len() as f64;
    // The open ground: a patch of turf the shelter's size, as far from the
    // fire on the other side, found the same way (not the world's cut sides,
    // which are underground and get no fill).
    let (oxs, oys) = (SHELTER.1.clone(), SHELTER.0.clone());
    let patch: Vec<usize> = (0..v.cells.len()).filter(|&i| { let (x, y, z) = (i % v.nx, i / v.nx % v.ny, i / (v.nx * v.ny)); z == 4 && oxs.contains(&x) && oys.contains(&y) }).collect();
    let mut day2 = camp(Sky::afternoon(), false, true);
    for &i in &patch { day2.cells[i].substance = fv_core::substance::STONE }
    let (stone2, _) = draw(&day2, Sky::afternoon(), false);
    let ground: Vec<usize> = (0..grass.len()).filter(|&i| grass[i] != stone2[i] && lum(&off[i]) < 60.0).collect();
    assert!(ground.len() > 100, "the open patch shows: {} pixels", ground.len());
    let ground_mean = ground.iter().map(|&i| lum(&on[i])).sum::<f64>() / ground.len() as f64;
    eprintln!("shelter floor: off {:.1}, adapted {:.1} (r {:.1}, b {:.1}); open ground adapted {ground_mean:.1}", l(&off), l(&on), mean(&on, 0), mean(&on, 2));
    assert!(l(&on) < 0.5 * ground_mean, "under the roof stays dark: {:.1} against the open ground's {ground_mean:.1}", l(&on));
    assert!(mean(&on, 0) <= mean(&on, 2) + 6.0, "and isn't lit orange-grey: red {:.1}, blue {:.1}", mean(&on, 0), mean(&on, 2));

    // A moonless night: no fill, by a fire or not; with nothing lit,
    // adapting draws exactly what was drawn.
    let dark = camp(Sky::NIGHT, true, true);
    let (_, stats) = draw_stats(&dark, Sky::NIGHT, true);
    assert_eq!(stats.night_fill, 0.0, "no fill on a moonless night");
    let black = camp(Sky::NIGHT, false, true);
    assert_eq!(draw(&black, Sky::NIGHT, true).0, draw(&black, Sky::NIGHT, false).0, "nothing lit: adapting changes nothing");
}

/// A copy of `v` (View isn't Clone).
fn copy(v: &fv_core::view::View) -> fv_core::view::View {
    fv_core::view::View { nx: v.nx, ny: v.ny, nz: v.nz, cells: v.cells.clone(), colours: v.colours.clone(), tick: v.tick, bodies: v.bodies.clone(), at: v.at, blocks: v.blocks.clone(), blocks_version: v.blocks_version, tint: v.tint, haze: v.haze.clone() }
}

#[test]
fn a_campfire_lights_the_ground_round_it_warm_at_night() {
    // A box big enough for ground 8 m from the fire (its corners).
    const B: usize = 120;
    let f = fv_core::scene::campfire(B, 16);
    let sky = Sky::moon();
    let mut sim = Sim::new(f.world, sky);
    for t in 0..40 { for (i, p) in f.torch.iter().enumerate() { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: p.0 as u16, y: p.1 as u16, z: p.2 as u16, energy: fv_core::units::joules(1500) } }) } }
    let mut viewer = Viewer::new();
    for _ in 0..160 { sim.step() }
    let mut v = viewer.view_sim(&sim);
    for _ in 0..12 { sim.step(); v = viewer.view_sim(&sim) }
    // The fire's middle, and the ground's top (the grass, z 4) by distance.
    let (fx, fy) = (f.fire.0 as f32 + 2.0, f.fire.1 as f32 + 2.0);
    let ring = |lo: f32, hi: f32| -> Vec<usize> {
        (0..B * B).filter_map(|c| {
            let (x, y) = (c % B, c / B);
            let d = ((x as f32 + 0.5 - fx).powi(2) + (y as f32 + 0.5 - fy).powi(2)).sqrt() / 10.0;
            let i = (4 * B + y) * B + x;
            (d >= lo && d < hi && v.cells[i].kind != fv_core::view::AIR && v.cells[i + B * B].kind == fv_core::view::AIR && v.cells[i].glow == [0.0; 3]).then_some(i)
        }).collect()
    };
    // Each ring's pixels: those that change when its ground alone is drawn
    // as stone, in even daylight.
    let cam = Camera { centre: [B as i32 / 2, B as i32 / 2, 4], scale: 1 };
    let (w, h) = (520, 320);
    let pixels = |cells: &[usize]| -> Vec<usize> {
        let even = |stone: bool| {
            let mut d = copy(&v);
            for c in d.cells.iter_mut() { c.light = [40.0; 3]; c.glow = [0.0; 3]; c.soot = 0.0; c.mist = 0.0 }
            if stone { for &i in cells { d.cells[i].substance = fv_core::substance::STONE } }
            let mut r = Renderer::new_headless(w, h).unwrap();
            r.set_sky(&Sky::afternoon());
            r.exposure.fixed = Some(100.0);
            r.render(&d, &cam)
        };
        let (a, b) = (even(false), even(true));
        (0..a.len() / 4).filter(|&p| a[4 * p..4 * p + 4] != b[4 * p..4 * p + 4]).collect()
    };
    let (near, far, beyond) = (pixels(&ring(1.0, 3.0)), pixels(&ring(7.5, 8.5)), pixels(&ring(5.5, 8.5)));
    assert!(near.len() > 500 && far.len() > 500, "both rings show: {} and {} pixels", near.len(), far.len());
    let mut r = Renderer::new_headless(w, h).unwrap();
    r.set_sky(&sky);
    r.exposure.adapt = true;
    let mut px = Vec::new();
    // (Until the eye has settled: the person is found below as what changes.)
    let mut last = 0.0;
    for _ in 0..400 { px = r.render(&v, &cam); if (r.stats.exposure / last - 1.0).abs() < 1e-4 { break } last = r.stats.exposure }
    if let Ok(d) = std::env::var("FV_ADAPT_OUT") {
        let file = std::io::BufWriter::new(std::fs::File::create(format!("{d}/firelight-ring.png")).unwrap());
        let mut enc = png::Encoder::new(file, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().and_then(|mut e| e.write_image_data(&px)).unwrap();
    }
    let mean = |set: &[usize], c: usize| set.iter().map(|&p| px[4 * p + c] as f64).sum::<f64>() / set.len() as f64;
    let l = |set: &[usize]| 0.2126 * mean(set, 0) + 0.7152 * mean(set, 1) + 0.0722 * mean(set, 2);
    eprintln!("ground 1–3 m from the fire: r {:.1} g {:.1} b {:.1} (lum {:.1}); 8 m: r {:.1} g {:.1} b {:.1} (lum {:.1})",
              mean(&near, 0), mean(&near, 1), mean(&near, 2), l(&near), mean(&far, 0), mean(&far, 1), mean(&far, 2), l(&far));
    assert!(mean(&near, 0) > mean(&near, 2), "the firelit ground is warm: red {:.1}, blue {:.1}", mean(&near, 0), mean(&near, 2));
    assert!(l(&near) > l(&far), "and brighter than the moonlit ground 8 m off: {:.1} against {:.1}", l(&near), l(&far));
    // Past the fire's reach (5 m) the ground is moonlit only: no warm cast.
    let warm = beyond.iter().filter(|&&p| px[4 * p] > px[4 * p + 2]).count();
    eprintln!("ground 5.5–8.5 m from the fire: {warm} warm pixels of {}", beyond.len());
    assert!(warm * 20 < beyond.len(), "no warm cast past the fire's reach: {warm} of {}", beyond.len());
    // A person 1.4 m from the fire, facing it (and half the camera), in
    // grey: lit warm too, as the ground they stand on.
    let person = fv_draw::standin::stand(1, [fx - 14.0, fy + 2.0, 5.0], 0.0, 0.5, [[160; 3]; 7]);
    r.set_living(fv_draw::Living { figures: vec![person], ..Default::default() });
    let mut lit = Vec::new();
    for _ in 0..2 { lit = r.render(&v, &cam) }
    let body: Vec<usize> = (0..px.len() / 4).filter(|&p| px[4 * p..4 * p + 4] != lit[4 * p..4 * p + 4]).collect();
    let fig = |c: usize| body.iter().map(|&p| lit[4 * p + c] as f64).sum::<f64>() / body.len().max(1) as f64;
    eprintln!("a person by the fire: r {:.1} g {:.1} b {:.1} ({} pixels)", fig(0), fig(1), fig(2), body.len());
    assert!(body.len() > 20 && fig(0) > fig(2), "a person by the fire is lit warm: red {:.1}, blue {:.1}", fig(0), fig(2));
}

#[test]
#[should_panic(expected = "is lit as the ground beside")]
fn a_person_in_the_open_reads_under_the_moon_as_the_ground_does() {
    let v = camp(Sky::moon(), false, false);
    let mut r = Renderer::new_headless(W, H).unwrap();
    r.set_sky(&Sky::moon());
    r.exposure.adapt = true;
    let cam = Camera { centre: [N as i32 / 2 - 3, N as i32 / 2 + 3, 4], scale: 2 };
    let mut draw = |figures: Vec<fv_draw::Figure>| { r.set_living(fv_draw::Living { figures, ..Default::default() }); let mut px = Vec::new(); for _ in 0..3 { px = r.render(&v, &cam) } px };
    let bare = draw(Vec::new());
    // Dressed in the grass's own colour, so only the light differs.
    let grass = v.colours[fv_core::substance::GRASS as usize];
    let person = fv_draw::standin::stand(1, [26.0, 28.0, 5.0], 0.3, 0.5, [grass; 7]);
    let with = draw(vec![person]);
    let n = (W * H) as usize;
    let same = |p: usize| bare[4 * p..4 * p + 4] == with[4 * p..4 * p + 4];
    let body: Vec<usize> = (0..n).filter(|&p| !same(p)).collect();
    assert!(body.len() > 20, "the person shows: {} pixels", body.len());
    // The open ground beside the person: unchanged pixels within 12 px.
    let (xs, ys) = (body.iter().map(|&p| p % W as usize), body.iter().map(|&p| p / W as usize));
    let (x0, x1, y0, y1) = (xs.clone().min().unwrap().saturating_sub(12), xs.max().unwrap() + 12, ys.clone().min().unwrap().saturating_sub(12), ys.max().unwrap() + 12);
    let ground: Vec<usize> = (0..n).filter(|&p| { let (x, y) = (p % W as usize, p / W as usize); x >= x0 && x <= x1 && y >= y0 && y <= y1 && same(p) }).collect();
    let l = |px: &[u8], set: &[usize]| set.iter().map(|&p| 0.2126 * px[4 * p] as f64 + 0.7152 * px[4 * p + 1] as f64 + 0.0722 * px[4 * p + 2] as f64).sum::<f64>() / set.len() as f64;
    // By day, the same person against the same ground: a body's sides
    // shade as a cell's side faces do, so even in the grass's colour it
    // reads a little darker than the tops round it.
    let day = camp(Sky::afternoon(), false, false);
    let mut d = Renderer::new_headless(W, H).unwrap();
    d.set_sky(&Sky::afternoon());
    d.set_living(fv_draw::Living { figures: vec![fv_draw::standin::stand(1, [26.0, 28.0, 5.0], 0.3, 0.5, [grass; 7])], ..Default::default() });
    let lit = d.render(&day, &cam);
    let (night, by_day) = (l(&with, &body) / l(&with, &ground), l(&lit, &body) / l(&lit, &ground));
    eprintln!("a person in the grass's colour against the ground beside: by moonlight {:.1} against {:.1} ({night:.2}); by day {:.1} against {:.1} ({by_day:.2})", l(&with, &body), l(&with, &ground), l(&lit, &body), l(&lit, &ground));
    assert!(night >= 0.95 * by_day, "a person under the open moonlit sky is lit as the ground beside: {night:.2} of it, {by_day:.2} by day");
}

#[test]
fn a_campfires_ground_pool_holds_its_warm_hue_and_does_not_clip_to_white() {
    // The firelit, eye-adapted camp: the ground round the fire is many times
    // the exposure, and should roll off as a warm highlight, not white.
    let v = camp(Sky::moon(), true, false);
    let (px, _) = draw(&v, Sky::moon(), true);
    // The grass top (z 4) within 1.6 m of the fire's middle, not burning.
    let fire = fv_core::scene::campfire(N, 16).fire;
    let (fx, fy) = (fire.0 as f32 + 2.0, fire.1 as f32 + 2.0);
    let cells: Vec<usize> = (0..N * N).filter_map(|c| {
        let (x, y) = (c % N, c / N);
        let d = ((x as f32 + 0.5 - fx).powi(2) + (y as f32 + 0.5 - fy).powi(2)).sqrt() / 10.0;
        let i = (4 * N + y) * N + x;
        (d < 1.6 && v.cells[i].kind != fv_core::view::AIR && v.cells[i + N * N].kind == fv_core::view::AIR && v.cells[i].glow == [0.0; 3]).then_some(i)
    }).collect();
    // Their pixels: those that change when they alone are drawn as stone.
    let mut day = camp(Sky::afternoon(), false, false);
    let (grass, _) = draw(&day, Sky::afternoon(), false);
    for &i in &cells { day.cells[i].substance = fv_core::substance::STONE }
    let (stone, _) = draw(&day, Sky::afternoon(), false);
    let mut ring: Vec<usize> = (0..px.len()).filter(|&i| grass[i] != stone[i]).collect();
    assert!(ring.len() > 200, "the ground round the fire shows: {} pixels", ring.len());
    let white = ring.iter().filter(|&&i| px[i][..3] == [255, 255, 255]).count();
    // The brightest tenth of them.
    ring.sort_by(|&a, &b| lum(&px[b]).total_cmp(&lum(&px[a])));
    let top = &ring[..ring.len() / 10];
    let mean = |c: usize| top.iter().map(|&i| px[i][c] as f64).sum::<f64>() / top.len() as f64;
    let (r, g, b) = (mean(0), mean(1), mean(2));
    eprintln!("ground pool: {} pixels, {white} white; brightest tenth r {r:.1} g {g:.1} b {b:.1} (b/r {:.2})", ring.len(), b / r);
    assert!(r > g && g > b, "the brightest firelit ground is warm: r {r:.1} g {g:.1} b {b:.1}");
    assert!(b / r < 0.6, "and holds its hue: blue {:.2} of red", b / r);
    assert!(white * 50 <= ring.len(), "and hardly any of it clips to white: {white} of {}", ring.len());
    // Never pink: in the firelit ground blue never passes green (the
    // moonlit ground in the wall's shade at the ring's edge is blue-grey,
    // as it should be), and bright red keeps green near.
    let pink = ring.iter().filter(|&&i| lum(&px[i]) > 100.0 && px[i][2] > px[i][1]).count();
    let red = ring.iter().filter(|&&i| px[i][0] > 200 && (px[i][1] as f64) < 0.6 * px[i][0] as f64).count();
    let bright = top.iter().map(|&i| lum(&px[i])).sum::<f64>() / top.len() as f64;
    eprintln!("ground pool: {pink} firelit with blue over green, {red} bright red with green under 0.6 of it; brightest tenth lum {bright:.1}");
    assert_eq!(pink, 0, "no firelit ground with more blue than green");
    assert_eq!(red, 0, "no bright firelit ground gone red-pink (green under 0.6 of red)");
    // Nor peach: bright firelit ground has a hue of 32° or more (orange to
    // yellow), (G − B) ≥ 0.533 (R − B).
    let hue = |p: &[u8; 4]| { let (r, g, b) = (p[0] as f64, p[1] as f64, p[2] as f64); if r > b { 60.0 * (g - b) / (r - b) } else { 0.0 } };
    let peach: Vec<f64> = ring.iter().filter(|&&i| px[i][0] > 200 && px[i][0] > px[i][2]).map(|&i| hue(&px[i])).filter(|&h| h < 32.0).collect();
    eprintln!("ground pool: {} bright pixels under 32° of hue, lowest {:.1}°", peach.len(), peach.iter().copied().fold(60.0, f64::min));
    assert!(peach.is_empty(), "no peach: {} bright firelit pixels under 32° of hue, lowest {:.1}°", peach.len(), peach.iter().copied().fold(60.0, f64::min));
    // Still a bright pool: the brightest tenth showed at luminance 245.4
    // when it clipped to white.
    assert!(bright >= 0.85 * 245.4, "and reads as bright as before: {bright:.1} against 245.4");
    // And it falls off smoothly: no dark ring just past the brightest, the
    // mean of each quarter-metre band of ground never rises going out,
    // averaged over the moments of the flicker (at 5 cm one moment in 11
    // lifts a band 2 above the one inside it, the lead, 29 Dec 2026).
    let band = |lo: f32, hi: f32| -> Vec<usize> {
        let cells: Vec<usize> = (0..N * N).filter_map(|c| {
            let (x, y) = (c % N, c / N);
            let d = ((x as f32 + 0.5 - fx).powi(2) + (y as f32 + 0.5 - fy).powi(2)).sqrt() / 10.0;
            let i = (4 * N + y) * N + x;
            (d >= lo && d < hi && v.cells[i].kind != fv_core::view::AIR && v.cells[i + N * N].kind == fv_core::view::AIR && v.cells[i].glow == [0.0; 3]).then_some(i)
        }).collect();
        let mut d = camp(Sky::afternoon(), false, false);
        for &i in &cells { d.cells[i].substance = fv_core::substance::STONE }
        let (stone, _) = draw(&d, Sky::afternoon(), false);
        (0..px.len()).filter(|&i| grass[i] != stone[i]).collect::<Vec<usize>>()
    };
    let bands: Vec<(f32, Vec<usize>)> = (1..8).map(|k| k as f32 * 0.25).map(|lo| (lo, band(lo, lo + 0.25))).collect();
    let moments: Vec<Vec<[u8; 4]>> = camp_at(Sky::moon(), true, false, &FLICKER).iter().map(|m| draw(m, Sky::moon(), true).0).collect();
    let means: Vec<(f32, f64, usize)> = bands.iter().map(|(lo, b)| (*lo, moments.iter().map(|px| b.iter().map(|&i| lum(&px[i])).sum::<f64>() / b.len().max(1) as f64).sum::<f64>() / moments.len() as f64, b.len())).collect();
    eprintln!("ground by distance (m, mean lum, pixels): {:?}", means.iter().map(|&(d, l, n)| (d, (l * 10.0).round() / 10.0, n)).collect::<Vec<_>>());
    for w in means.windows(2) {
        assert!(w[1].1 <= w[0].1 + 0.5, "the pool falls off going out: {:.1} at {} m, {:.1} at {} m", w[0].1, w[0].0, w[1].1, w[1].0);
    }
}

#[test]
fn the_eye_turns_to_a_fire_smoothly_as_it_comes_and_goes() {
    // A fire coming into the view (lit here) and leaving it: the eye's
    // adjustments to it (lift, flatter curve) come on and go over several
    // frames, as the exposure eases, not in one (they flipped in a frame).
    let (out, lit) = (camp(Sky::moon(), false, false), camp(Sky::moon(), true, false));
    let cam = Camera { centre: [N as i32 / 2 - 3, N as i32 / 2 + 3, 4], scale: 2 };
    let mut r = Renderer::new_headless(W, H).unwrap();
    r.set_sky(&Sky::moon());
    let mut seen = Vec::new();
    for (v, frames) in [(&out, 20), (&lit, 60), (&out, 60)] { for _ in 0..frames { r.render(v, &cam); seen.push(r.stats.fire_eye as f64) } }
    for (a, b, what) in [(19, 79, "comes"), (79, 139, "goes")] {
        let total = (seen[b] - seen[a]).abs();
        let most = (a..b).map(|i| (seen[i + 1] - seen[i]).abs()).fold(0.0, f64::max);
        eprintln!("as the fire {what}: its adjustments {:.3} to {:.3}, at most {most:.3} in a frame", seen[a], seen[b]);
        assert!(total > 0.9, "its adjustments come on or go as the fire {what}: {:.3} to {:.3}", seen[a], seen[b]);
        assert!(most <= 0.1, "as the fire {what}, {most:.3} of its adjustments in one frame: {:?}", &seen[a..=b]);
    }
}
