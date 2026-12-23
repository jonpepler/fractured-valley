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

/// The open shelter's floor: stone walls on its −x and −y sides and a
/// roof, open toward the camera (+x, +y), away from the fire.
const SHELTER: (std::ops::Range<usize>, std::ops::Range<usize>) = (4..11, 25..32);

/// The campfire scene under `sky`, its fire lit or not, with the shelter
/// or not, after 200 ticks.
fn camp(sky: Sky, fire: bool, shelter: bool) -> fv_core::view::View {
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
    for _ in 0..200 { sim.step() }
    Viewer::new().view_sim(&sim)
}

/// Draws `view` under `sky` (a few frames, so the eye settles).
fn draw(view: &fv_core::view::View, sky: Sky, adapt: bool) -> (Vec<[u8; 4]>, bool) {
    let (px, stats) = draw_stats(view, sky, adapt);
    (px, stats.adapted)
}

fn draw_stats(view: &fv_core::view::View, sky: Sky, adapt: bool) -> (Vec<[u8; 4]>, fv_render::Stats) {
    let mut r = Renderer::new_headless(W, H).unwrap();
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
fn an_eye_adapted_to_the_night_sees_the_camp_dark_and_blue_grey() {
    // The world's pixels: those not sky by day (the day sky is blue and bright).
    let day_view = camp(Sky::afternoon(), false, false);
    let (day, adapted_by_day) = draw(&day_view, Sky::afternoon(), true);
    let (day_off, _) = draw(&day_view, Sky::afternoon(), false);
    assert_eq!(day, day_off, "by day adapting changes nothing");
    assert!(!adapted_by_day);
    let world: Vec<usize> = (0..day.len()).filter(|&i| { let p = day[i]; !(p[2] as i32 > p[0] as i32 + 25 && p[2] >= p[1] && lum(&p) > 90.0) }).collect();
    let day_mean = world.iter().map(|&i| lum(&day[i])).sum::<f64>() / world.len() as f64;

    for fire in [false, true] {
        let v = camp(Sky::moon(), fire, false);
        let (off, _) = draw(&v, Sky::moon(), false);
        let (on, adapted) = draw(&v, Sky::moon(), true);
        // Not the fire: what isn't bright in the plain picture.
        let rest: Vec<usize> = world.iter().copied().filter(|&i| lum(&off[i]) < 60.0).collect();
        let mean = |px: &[[u8; 4]]| rest.iter().map(|&i| lum(&px[i])).sum::<f64>() / rest.len() as f64;
        let colour = |px: &[[u8; 4]]| { let lit: Vec<&usize> = rest.iter().filter(|&&i| lum(&px[i]) > 8.0).collect(); lit.iter().map(|&&i| sat(&px[i])).sum::<f64>() / lit.len().max(1) as f64 };
        eprintln!("fire {fire}: day {day_mean:.1}; night off {:.1} (colour {:.2}), adapted {:.1} (colour {:.2}), flag {adapted}", mean(&off), colour(&off), mean(&on), colour(&on));
        assert!(mean(&on) >= mean(&off), "adapting never darkens");
        assert!(mean(&on) > 15.0 && mean(&on) > 2.0 * mean(&off), "the camp reads by night: {:.1} against {:.1} unadapted", mean(&on), mean(&off));
        assert!(adapted, "the flag says so");
        assert!(mean(&on) < 0.5 * day_mean, "but stays far darker than day: {:.1} against {day_mean:.1}", mean(&on));
        assert!(colour(&on) < 0.45, "and nearly colourless: {:.2}", colour(&on));
        if fire {
            // The fire's middle keeps its look: what was bright stays as it was.
            let bright: Vec<usize> = world.iter().copied().filter(|&i| lum(&off[i]) >= 160.0).collect();
            let same = bright.iter().filter(|&&i| (lum(&on[i]) - lum(&off[i])).abs() < 12.0).count();
            assert!(same * 10 >= bright.len() * 9, "the firelit middle keeps its look: {same} of {}", bright.len());
        }
    }
}

#[test]
fn without_adapting_nothing_changes() {
    let v = camp(Sky::moon(), true, false);
    let mut a = Renderer::new_headless(W, H).unwrap();
    a.set_sky(&Sky::moon());
    let mut b = Renderer::new_headless(W, H).unwrap();
    b.set_sky(&Sky::moon());
    b.exposure.adapt = true;
    b.exposure.adapt = false;
    let cam = Camera { centre: [N as i32 / 2 - 3, N as i32 / 2 + 3, 4], scale: 2 };
    assert_eq!(a.render(&v, &cam), b.render(&v, &cam));
    assert!(!a.stats.adapted && !b.stats.adapted);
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
