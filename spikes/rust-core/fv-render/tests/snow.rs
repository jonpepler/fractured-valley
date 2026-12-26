//! Lying snow (WO28, view only, `fv_draw::Snow`): none draws exactly what
//! was drawn before; a centimetre covers less of a meadow than six; its
//! patches are the world's (they hold still as the camera pans); it lies
//! only on tops open to the sky; and lit snow is brighter than the bare
//! ground under it without clipping to flat white. Needs a GPU adapter;
//! without one: VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json
//!
//! `FV_SNOW_OUT=<dir>` also writes stills of the meadow in daylight at 3×
//! (`snow_1cm.png`, `snow_6cm.png`, `snow_melting_2cm.png` and the bare
//! `snow_none.png`).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::{BRICK, GRASS, SOIL, STONE, WOOD};
use fv_core::view::{View, Viewer};
use fv_draw::{Living, Snow};
use fv_render::{Camera, Renderer};

/// Cells to ten centimetres (the scene is laid out in tens of centimetres).
const K: usize = 100 / fv_core::substance::CELL_MM as usize;
const N: usize = 40;
const GROUND: usize = 4;
/// The hut's roof: a stone slab on four posts, over x, y in this range.
const ROOF: std::ops::Range<usize> = 26..34;
const ROOF_Z: usize = GROUND + 6;
/// A patch of bare soil (no grass), x, y in this range.
const BARE: std::ops::Range<usize> = 8..14;

/// A meadow: soil under one cell of grass, a few tall plants (grass three
/// cells high), a stone wall 30 cm high, a patch of bare soil, and a hut's
/// roof on posts. Lit by an afternoon sky.
fn meadow() -> View {
    let t = fv_core::units::celsius(2);
    let mut w = fv_core::world::World::new(N * K, N * K, 16 * K, 3, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 250, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 600, t, &subs);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let wood = Cell::solid_of(WOOD, 1000, 150, t, &subs);
    let k = |a: usize| a * K..(a + 1) * K;
    let put = |w: &mut fv_core::world::World, x: usize, y: usize, z: usize, c: Cell| { for xx in k(x) { for yy in k(y) { for zz in k(z) { w.set(xx, yy, zz, c) } } } };
    for y in 0..N { for x in 0..N {
        for z in 0..GROUND { put(&mut w, x, y, z, soil) }
        if !(BARE.contains(&x) && BARE.contains(&y)) { put(&mut w, x, y, GROUND, grass) }
    } }
    // Tall plants.
    for (x, y) in [(18, 10), (19, 10), (18, 11), (6, 26), (24, 22), (25, 22), (12, 30)] {
        for z in GROUND..GROUND + 3 { put(&mut w, x, y, z, grass) }
    }
    // The wall.
    for x in 4..22 { for z in GROUND..GROUND + 3 { put(&mut w, x, 20, z, stone) } }
    // The hut's roof on posts.
    for (x, y) in [(ROOF.start, ROOF.start), (ROOF.end - 1, ROOF.start), (ROOF.start, ROOF.end - 1), (ROOF.end - 1, ROOF.end - 1)] {
        for z in GROUND..ROOF_Z { put(&mut w, x, y, z, wood) }
    }
    for x in ROOF { for y in ROOF { put(&mut w, x, y, ROOF_Z, stone) } }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut viewer = Viewer::new();
    for _ in 0..3 { sim.step(); viewer.view_sim(&sim); }
    viewer.view_sim(&sim)
}

const CAMERA: Camera = Camera { centre: [(N / 2 * K) as i32, (N / 2 * K) as i32, (GROUND * K) as i32], scale: 1 };

fn draw(view: &View, size: [u32; 2], camera: Camera, exposure: f32, snow: Snow) -> Vec<u8> {
    let mut r = Renderer::new_headless(size[0], size[1]).expect("a GPU adapter (try lavapipe, see the file header)");
    r.set_sky(&Sky::afternoon());
    // (0: metered on the sky's light, as the showcase does.)
    if exposure > 0.0 { r.exposure.fixed = Some(exposure) } else { let s = Sky::afternoon(); r.exposure.sky_w_m2 = Some((s.sun_w_m2 + s.sky_w_m2) as f32); r.sky_light_w_m2 = Some(s.sky_w_m2 as f32) }
    r.set_living(Living { snow, ..Living::default() });
    r.render(view, &camera)
}

/// The renderer's origin: the native pixel of the world's (0, 0, 0) corner.
fn origin(size: [u32; 2], c: Camera) -> [i32; 2] {
    let [cx, cy, cz] = c.centre;
    [size[0] as i32 / 2 - 2 * (cx - cy) - 2, size[1] as i32 / 2 - (cx + cy - 2 * cz) - 2]
}

fn copy(v: &View) -> View {
    View { nx: v.nx, ny: v.ny, nz: v.nz, cells: v.cells.clone(), colours: v.colours.clone(), tick: v.tick, bodies: v.bodies.clone(), at: v.at, blocks: v.blocks.clone(), blocks_version: v.blocks_version, tint: v.tint, haze: v.haze.clone() }
}

fn changed(a: &[u8], b: &[u8]) -> usize { a.chunks(4).zip(b.chunks(4)).filter(|(p, q)| p != q).count() }

const SIZE: [u32; 2] = [360, 220];
const EXPOSURE: f32 = 300.0;

#[test]
fn no_snow_draws_exactly_what_was_drawn() {
    let view = meadow();
    let bare = draw(&view, SIZE, CAMERA, EXPOSURE, Snow::default());
    let mut r = Renderer::new_headless(SIZE[0], SIZE[1]).unwrap();
    r.set_sky(&Sky::afternoon());
    r.exposure.fixed = Some(EXPOSURE);
    assert_eq!(bare, r.render(&view, &CAMERA), "an empty Snow draws as no Living at all");
    assert_eq!(bare, draw(&view, SIZE, CAMERA, EXPOSURE, Snow::even(0, false)), "no depth draws nothing");
    assert_eq!(bare, draw(&view, SIZE, CAMERA, EXPOSURE, Snow { depth_mm: vec![60; 7], crust: false }), "a list that fits no view draws nothing");
}

#[test]
fn a_centimetre_covers_less_of_the_meadow_than_six() {
    let view = meadow();
    let bare = draw(&view, SIZE, CAMERA, EXPOSURE, Snow::default());
    let one = changed(&bare, &draw(&view, SIZE, CAMERA, EXPOSURE, Snow::even(10, false)));
    let six = changed(&bare, &draw(&view, SIZE, CAMERA, EXPOSURE, Snow::even(60, false)));
    // The world seen: what isn't sky.
    let mut empty = copy(&view);
    for c in empty.cells.iter_mut() { c.kind = fv_core::view::AIR; c.substance = 0 }
    let seen = changed(&bare, &draw(&empty, SIZE, CAMERA, EXPOSURE, Snow::default()));
    assert!(one > seen / 20, "a centimetre shows ({one} of {seen} pixels)");
    assert!(six as f32 > 1.5 * one as f32, "six centimetres cover much more than one ({six} against {one} pixels)");
    // The meadow at 6 cm is mostly white.
    assert!(six > seen / 3, "six centimetres cover most of the meadow ({six} of {seen})");
}

#[test]
fn the_snow_holds_still_when_the_camera_pans_a_pixel() {
    // Two pixels wider (or taller) puts the world one pixel further right
    // (or down): the snow's pixels, from the world's origin, must be the
    // same, and the same colours (but the sky's).
    let view = meadow();
    let snowy = |size: [u32; 2]| {
        let (bare, s) = (draw(&view, size, CAMERA, EXPOSURE, Snow::default()), draw(&view, size, CAMERA, EXPOSURE, Snow::even(20, false)));
        let o = origin(size, CAMERA);
        let mut m = std::collections::HashMap::new();
        for y in 0..size[1] as i32 { for x in 0..size[0] as i32 {
            let i = (y as usize * size[0] as usize + x as usize) * 4;
            if s[i..i + 4] != bare[i..i + 4] { m.insert([x - o[0], y - o[1]], [s[i], s[i + 1], s[i + 2]]); }
        } }
        m
    };
    let a = snowy(SIZE);
    assert!(a.len() > 500, "the snow shows: {} pixels", a.len());
    for size in [[SIZE[0] + 2, SIZE[1]], [SIZE[0], SIZE[1] + 2]] {
        let o = origin(size, CAMERA);
        let b = snowy(size);
        // Where both frames see (a margin in from the edges).
        let inside = |w: &[i32; 2], s: [u32; 2], o: [i32; 2]| { let (x, y) = (w[0] + o[0], w[1] + o[1]); x > 2 && y > 2 && x < s[0] as i32 - 3 && y < s[1] as i32 - 3 };
        let oa = origin(SIZE, CAMERA);
        // (The colours too, but where a buried blade tip leaves the sky
        // showing: the sky is drawn by rows of the screen.)
        let sky = |c: &[u8; 3]| c[2] > c[0] + 30 && c[2] >= c[1];
        let differ = a.iter().filter(|(w, _)| inside(w, SIZE, oa) && inside(w, size, o)).filter(|(w, c)| b.get(*w).is_none_or(|d| d != *c && !(sky(c) && sky(d)))).count()
            + b.iter().filter(|(w, _)| inside(w, SIZE, oa) && inside(w, size, o)).filter(|(w, _)| !a.contains_key(*w)).count();
        assert_eq!(differ, 0, "{differ} snow pixels moved against the world when the image grew to {size:?}");
    }
}

#[test]
fn no_snow_lies_under_the_roof() {
    let view = meadow();
    let bare = draw(&view, SIZE, CAMERA, EXPOSURE, Snow::default());
    let snowy = draw(&view, SIZE, CAMERA, EXPOSURE, Snow::even(80, false));
    // Where the ground under the roof shows: it changes if drawn as brick.
    let mut marked = copy(&view);
    let (nx, ny) = (marked.nx, marked.ny);
    for z in 0..=GROUND * K { for y in ROOF.start * K..ROOF.end * K { for x in ROOF.start * K..ROOF.end * K { marked.cells[(z * ny + y) * nx + x].substance = BRICK } } }
    let floor = draw(&marked, SIZE, CAMERA, EXPOSURE, Snow::default());
    let under: Vec<usize> = (0..bare.len() / 4).filter(|&p| bare[4 * p..4 * p + 4] != floor[4 * p..4 * p + 4]).collect();
    assert!(under.len() > 20, "the ground under the roof is seen ({} pixels)", under.len());
    let snowed = under.iter().filter(|&&p| bare[4 * p..4 * p + 4] != snowy[4 * p..4 * p + 4]).count();
    assert_eq!(snowed, 0, "{snowed} of {} pixels of ground under the roof took snow", under.len());
    // (The roof's own top does take it.)
    assert!(changed(&bare, &snowy) > 1000);
}

#[test]
fn lit_snow_is_brighter_than_the_bare_ground_without_clipping() {
    let view = meadow();
    // Bare soil's top faces: the pixels the patch changes if drawn as brick.
    let mut marked = copy(&view);
    let (nx, ny) = (marked.nx, marked.ny);
    let z = GROUND * K - 1;
    for y in (BARE.start + 1) * K..(BARE.end - 1) * K { for x in (BARE.start + 1) * K..(BARE.end - 1) * K { marked.cells[(z * ny + y) * nx + x].substance = BRICK } }
    let luma = |p: &[u8]| 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32;
    // In ordinary light, and exposed for the shadows (the snow pushed far
    // past white were it drawn as it comes).
    for exposure in [EXPOSURE, EXPOSURE / 20.0] {
        let bare = draw(&view, SIZE, CAMERA, exposure, Snow::default());
        let top: Vec<usize> = { let m = draw(&marked, SIZE, CAMERA, exposure, Snow::default()); (0..bare.len() / 4).filter(|&p| bare[4 * p..4 * p + 4] != m[4 * p..4 * p + 4]).collect() };
        assert!(top.len() > 30, "the bare patch is seen ({} pixels)", top.len());
        let snowy = draw(&view, SIZE, CAMERA, exposure, Snow::even(200, false));
        let mean = |px: &[u8]| top.iter().map(|&p| luma(&px[4 * p..4 * p + 3])).sum::<f32>() / top.len() as f32;
        let (b, s) = (mean(&bare), mean(&snowy));
        assert!(s > b + 30.0, "lit snow ({s:.0}) is much brighter than the bare soil ({b:.0}) at exposure {exposure}");
        let clipped = top.iter().filter(|&&p| snowy[4 * p..4 * p + 3].iter().any(|&c| c == 255)).count();
        assert_eq!(clipped, 0, "{clipped} of {} snow pixels clip at exposure {exposure}", top.len());
        let shades: std::collections::HashSet<[u8; 3]> = top.iter().map(|&p| [snowy[4 * p], snowy[4 * p + 1], snowy[4 * p + 2]]).collect();
        assert!(shades.len() > 3, "the snow keeps its texture at exposure {exposure} ({} shades)", shades.len());
    }
}

/// The stills (only with `FV_SNOW_OUT`): the meadow in daylight at 3×.
#[test]
fn stills() {
    let Ok(dir) = std::env::var("FV_SNOW_OUT") else { return };
    let view = meadow();
    let size = [660, 420];
    let cam = Camera { scale: 3, ..CAMERA };
    for (name, snow) in [("none", Snow::default()), ("1cm", Snow::even(10, false)), ("6cm", Snow::even(60, false)), ("melting_2cm", Snow::even(20, true))] {
        let px = draw(&view, size, cam, 0.0, snow);
        let path = format!("{dir}/snow_{name}.png");
        let file = std::io::BufWriter::new(std::fs::File::create(&path).expect("create png"));
        let mut enc = png::Encoder::new(file, size[0], size[1]);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().and_then(|mut w| w.write_image_data(&px)).expect("write png");
    }
}
