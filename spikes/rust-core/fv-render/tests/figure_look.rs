//! Figure looks (WO30): the pixel-art styles a figure can be drawn in. The
//! current look is unchanged pixel for pixel, each style draws something
//! different, and per-figure radii take effect. Needs a GPU adapter;
//! without one: VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::{GRASS, SOIL};
use fv_core::view::Viewer;
use fv_draw::standin::{self, DEER};
use fv_draw::{Figure, Hint, Living, Plan};
use fv_render::{Camera, FigureLook, Renderer};

fn fnv(px: &[u8]) -> u64 {
    let mut h: u64 = 1469598103934665603;
    for b in px { h = (h ^ *b as u64).wrapping_mul(1099511628211) }
    h
}

/// A person, a deer and a bird on a 24 × 24 patch of grass.
fn cast() -> Vec<Figure> {
    vec![
        standin::walker(1, [6.0, 14.0, 5.0], 0.0, 0.6, standin::person_colours(4)),
        standin::quadruped(2, [10.0, 6.0, 5.0], 0.3, 1.0, Hint::Walk, DEER),
        standin::bird_perched(3, [16.0, 16.0, 5.0], 1.0, 0.5, 3.0, Hint::Stand, standin::CROW),
    ]
}

fn renderer() -> (Renderer, fv_core::view::View, String) {
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(24, 24, 20, 3, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 400, t, &subs);
    for y in 0..24 { for x in 0..24 { for z in 0..4 { w.set(x, y, z, soil) } w.set(x, y, 4, grass) } }
    let mut sim = Sim::new(w, Sky::afternoon());
    for _ in 0..5 { sim.step() }
    let v = Viewer::new().view_sim(&sim);
    let mut r = Renderer::new_headless(240, 160).expect("a GPU adapter (try lavapipe, see the file header)");
    r.set_sky(&sim.sky);
    let name = r.device().adapter_info().name;
    (r, v, name)
}

fn draw(r: &mut Renderer, v: &fv_core::view::View, figures: Vec<Figure>) -> Vec<u8> {
    r.set_living(Living { figures, ..Living::default() });
    r.render(v, &Camera { centre: [12, 12, 6], scale: 2 })
}

#[test]
fn the_current_look_draws_figures_as_before() {
    let (mut r, v, gpu) = renderer();
    // B2 is the default (the owner's pick); the look before it is kept.
    assert_eq!(r.figure_look(), FigureLook::PixelBare);
    assert_eq!(FigureLook::default(), FigureLook::PixelBare);
    r.set_figure_look(FigureLook::Current);
    let default = draw(&mut r, &v, cast());
    // Taken before the looks existed (fv-render at 4f3b52d + 3 commits,
    // cfb45ca), on Mesa's software rasteriser; other GPUs round differently.
    // The box's cut sides drawn as a section, not dark purple, moved it
    // from f0558d645112ef2b.
    if gpu.contains("llvmpipe") {
        assert_eq!(format!("{:016x}", fnv(&default)), "5c8d30b4045c157b");
    } else {
        eprintln!("skipping the pixel hash on {gpu}");
    }
}

#[test]
fn every_look_draws_differently_and_shows_the_figures() {
    let (mut r, v, _) = renderer();
    let bare = draw(&mut r, &v, Vec::new());
    let looks = [FigureLook::Current, FigureLook::Pixel, FigureLook::PixelBare, FigureLook::PixelMin, FigureLook::PixelMinBig];
    let mut frames = Vec::new();
    for look in looks {
        r.set_figure_look(look);
        assert_eq!(r.figure_look(), look);
        let px = draw(&mut r, &v, cast());
        let changed = px.chunks(4).zip(bare.chunks(4)).filter(|(a, b)| a != b).count();
        assert!(changed > 200, "{look:?} shows the figures: {changed} pixels");
        frames.push(px);
    }
    for i in 0..frames.len() { for j in i + 1..frames.len() { assert_ne!(frames[i], frames[j], "{:?} = {:?}", looks[i], looks[j]) } }
    // A look with no figures draws nothing different.
    r.set_figure_look(FigureLook::PixelMin);
    assert_eq!(draw(&mut r, &v, Vec::new()), bare);
}

#[test]
fn a_figures_own_radii_take_effect_and_can_be_cleared() {
    let (mut r, v, _) = renderer();
    let plain = draw(&mut r, &v, cast());
    // The deer (id 2) twice as thick in every bone.
    let thick: Vec<(f32, f32)> = Plan::Quadruped.bones().iter().map(|&(_, _, a, b, _)| (a * 30.0, b * 30.0)).collect();
    r.set_figure_radii(2, Some(thick));
    let fat = draw(&mut r, &v, cast());
    assert_ne!(fat, plain);
    r.set_figure_radii(2, None);
    assert_eq!(draw(&mut r, &v, cast()), plain);
    r.set_figure_radii(2, Some(vec![(1.0, 1.0); 19]));
    r.clear_figure_radii();
    assert_eq!(draw(&mut r, &v, cast()), plain);
    // Unusable radii (NaN, infinite, zero, negative) are ignored: the deer
    // draws exactly as its plan has it, and nothing panics.
    for bad in [f32::NAN, f32::INFINITY, 0.0, -1.0] {
        r.set_figure_radii(2, Some(vec![(bad, 1.0); 19]));
        assert_eq!(draw(&mut r, &v, cast()), plain, "radius {bad}");
    }
}

/// Stills of every look for review, when FV_FIGURE_LOOK_PNG names a
/// directory (otherwise nothing): `figure_look-<look>.png` at scale 4.
#[test]
fn stills_for_review() {
    let Ok(dir) = std::env::var("FV_FIGURE_LOOK_PNG") else { return };
    let (mut r, v, _) = renderer();
    for look in [FigureLook::Current, FigureLook::Pixel, FigureLook::PixelBare, FigureLook::PixelMin, FigureLook::PixelMinBig] {
        r.set_figure_look(look);
        r.set_living(Living { figures: cast(), ..Living::default() });
        let mut big = Renderer::new_headless(480, 320).unwrap();
        big.set_figure_look(look);
        big.set_living(Living { figures: cast(), ..Living::default() });
        let px = big.render(&v, &Camera { centre: [12, 12, 6], scale: 4 });
        let f = std::fs::File::create(format!("{dir}/figure_look-{look:?}.png")).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(f), 480, 320);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&px).unwrap();
    }
}
