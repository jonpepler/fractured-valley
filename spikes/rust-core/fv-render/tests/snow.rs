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
/// A second, in front of the hut, where its shadow falls: x, y.
const BARE2: [std::ops::Range<usize>; 2] = [22..36, 34..40];

/// A meadow: soil under one cell of grass, a few tall plants (grass three
/// cells high), a stone wall 30 cm high, a patch of bare soil, and a hut's
/// roof on posts. Lit by an afternoon sky.
fn meadow() -> View { meadow_lit(3) }

/// The meadow after `ticks` of light (sunbeams come a few at a time: a
/// few ticks light the tops by the sky alone).
fn meadow_lit(ticks: usize) -> View {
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
        if !(BARE.contains(&x) && BARE.contains(&y)) && !(BARE2[0].contains(&x) && BARE2[1].contains(&y)) { put(&mut w, x, y, GROUND, grass) }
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
    for _ in 0..ticks { sim.step(); viewer.view_sim(&sim); }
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
    // (Lit for 40 ticks, so the sun's beams have reached the tops.)
    let view = meadow_lit(40);
    let size = [660, 420];
    let cam = Camera { scale: 3, ..CAMERA };
    let far = far_meadow();
    for (name, snow) in [("none", Snow::default()), ("1cm", Snow::even(10, false)), ("6cm", Snow::even(60, false)), ("melting_2cm", Snow::even(20, true)), ("far_6cm", Snow::even(60, false))] {
        let (v, c) = if name == "far_6cm" { (&far, Camera { scale: 3, ..FAR_CAMERA }) } else { (&view, cam) };
        let px = draw(v, size, c, 0.0, snow);
        let path = format!("{dir}/snow_{name}.png");
        let file = std::io::BufWriter::new(std::fs::File::create(&path).expect("create png"));
        let mut enc = png::Encoder::new(file, size[0], size[1]);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().and_then(|mut w| w.write_image_data(&px)).expect("write png");
    }
}

/// A flat meadow 48 × 32 (in tens of centimetres), its far part (x ≥ 24)
/// drawn as 4-cell coarse blocks, as far land is: for the hand-over.
fn far_meadow() -> View {
    use fv_core::view::{Block, ViewCell, AIR, FACE_TOP_SHADED, FACE_X, FACE_Y, FACE_Z, POROUS, SOLID};
    let t = fv_core::units::celsius(2);
    let (n, m) = (48 * K, 32 * K);
    let mut w = fv_core::world::World::new(n, m, 12 * K, 3, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 250, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 600, t, &subs);
    for y in 0..m { for x in 0..n { for z in 0..GROUND * K { w.set(x, y, z, soil) } for z in GROUND * K..(GROUND + 1) * K { w.set(x, y, z, grass) } } }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut viewer = Viewer::new();
    for _ in 0..40 { sim.step(); viewer.view_sim(&sim); }
    let mut view = viewer.view_sim(&sim);
    // As fv-render's `foliage` example coarsens: each 4-cell cube one
    // block of its most common top substance, lit by its open cells' mean.
    let x0 = 24 * K;
    let (nx, ny, nz) = (view.nx, view.ny, view.nz);
    let idx = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    let (bx, by, bz) = ((nx - x0) / 4, ny / 4, nz / 4);
    let mut looks = vec![None; bx * by * bz];
    for k in 0..bz { for j in 0..by { for i in 0..bx {
        let (mut solid, mut porous, mut top_sub, mut top_z) = (0, 0, 0u8, 0);
        let (mut light, mut lit) = ([0.0f32; 3], 0);
        for z in 0..4 { for y in 0..4 { for x in 0..4 {
            let (cx, cy, cz) = (x0 + i * 4 + x, j * 4 + y, k * 4 + z);
            let c = &view.cells[idx(cx, cy, cz)];
            if c.kind == AIR { continue }
            if c.kind == SOLID { solid += 1 } else { porous += 1 }
            if z >= top_z { top_z = z; top_sub = c.substance }
            let open = cz + 1 >= nz || view.cells[idx(cx, cy, cz + 1)].kind == AIR;
            if open && c.light.iter().sum::<f32>() > 0.0 { for b in 0..3 { light[b] += c.light[b] } lit += 1 }
        }}}
        let kind = if solid >= 32 { SOLID } else if porous >= 16 { POROUS } else { continue };
        let light = light.map(|v| v / lit.max(1) as f32);
        looks[(k * by + j) * bx + i] = Some(ViewCell { kind, substance: top_sub, left: 255, light, ..ViewCell::default() });
    }}}
    let look = |i: usize, j: usize, k: usize| (i < bx && j < by && k < bz).then(|| looks[(k * by + j) * bx + i]).flatten();
    for k in 0..bz { for j in 0..by { for i in 0..bx {
        let Some(cell) = look(i, j, k) else { continue };
        let solid = |l: Option<ViewCell>| l.is_some_and(|c| c.kind == SOLID);
        let mut faces = 0;
        if !solid(look(i + 1, j, k)) { faces |= FACE_X }
        if !solid(look(i, j + 1, k)) { faces |= FACE_Y }
        if !solid(look(i, j, k + 1)) { faces |= FACE_Z }
        if faces == 0 { continue }
        if faces & FACE_Z != 0 && ((i > 0 && look(i - 1, j, k + 1).is_some()) || (j > 0 && look(i, j - 1, k + 1).is_some())) { faces |= FACE_TOP_SHADED }
        view.blocks.push(Block { at: [(x0 + i * 4) as i32, (j * 4) as i32, (k * 4) as i32], size: 4, faces, cell, tint: [1.0; 3] });
    }}}
    for z in 0..nz { for y in 0..ny { for x in x0..nx { view.cells[idx(x, y, z)] = ViewCell { kind: AIR, ..view.cells[idx(x, y, z)] } } } }
    view
}

const FAR_CAMERA: Camera = Camera { centre: [(24 * K) as i32, (16 * K) as i32, (GROUND * K) as i32], scale: 1 };

#[test]
fn near_and_far_land_show_as_much_snow_at_the_hand_over() {
    let view = far_meadow();
    let size = [400, 240];
    let bare = draw(&view, size, FAR_CAMERA, EXPOSURE, Snow::default());
    // Which pixels are far land: those that change with the blocks tinted.
    let mut tinted = copy(&view);
    for b in tinted.blocks.iter_mut() { b.tint = [0.5; 3] }
    let t = draw(&tinted, size, FAR_CAMERA, EXPOSURE, Snow::default());
    let mut empty = copy(&view);
    for c in empty.cells.iter_mut() { c.kind = fv_core::view::AIR; c.substance = 0 }
    empty.blocks.clear();
    let sky = draw(&empty, size, FAR_CAMERA, EXPOSURE, Snow::default());
    let px = |v: &[u8], p: usize| [v[4 * p], v[4 * p + 1], v[4 * p + 2]];
    let (w, h) = (size[0] as usize, size[1] as usize);
    // 0 sky, 1 near, 2 far.
    let class: Vec<u8> = (0..w * h).map(|p| if px(&bare, p) == px(&sky, p) { 0 } else if px(&bare, p) != px(&t, p) { 2 } else { 1 }).collect();
    // Within 24 pixels of the seam, along the row: both kinds of land close by.
    let near_seam = |p: usize, other: u8| { let (x, y) = (p % w, p / w); (x.saturating_sub(24)..(x + 25).min(w)).any(|xx| class[y * w + xx] == other) };
    for depth in [10u16, 20, 60] {
        let snowy = draw(&view, size, FAR_CAMERA, EXPOSURE, Snow::even(depth, false));
        let (mut n, mut ns, mut f, mut fs) = (0, 0, 0, 0);
        for p in 0..w * h {
            // Snow: changed, and pale grey (not grass, soil or a shade of them).
            let c = px(&snowy, p);
            let (hi, lo) = (*c.iter().max().unwrap() as i32, *c.iter().min().unwrap() as i32);
            let s = c != px(&bare, p) && hi - lo < hi / 4 + 8;
            match class[p] { 1 if near_seam(p, 2) => { n += 1; if s { ns += 1 } } 2 if near_seam(p, 1) => { f += 1; if s { fs += 1 } } _ => {} }
        }
        let (a, b) = (ns as f32 / n as f32, fs as f32 / f as f32);
        eprintln!("{depth} mm: near {a:.3} ({n} px), far {b:.3} ({f} px)");
        assert!(n > 500 && f > 500, "the seam is seen ({n} near, {f} far pixels)");
        assert!((a - b).abs() < 0.05, "at {depth} mm the near land shows {a:.3} snow, the far {b:.3}: a seam");
    }
}

/// The snow's brightness against bare soil's, before the tone curve, in
/// sun and in shade (only with `FV_SNOW_MEASURE`): printed.
#[test]
fn measure() {
    let Ok(ticks) = std::env::var("FV_SNOW_MEASURE") else { return };
    let view = meadow_lit(ticks.parse().unwrap_or(3));
    let (nx, ny) = (view.nx, view.ny);
    let z = GROUND * K - 1;
    // The bare soil tops' cells, by their light.
    let mut cells: Vec<(f32, usize)> = Vec::new();
    for y in 0..ny { for x in 0..nx {
        let (cx, cy) = (x / K, y / K);
        let bare = (BARE.contains(&cx) && BARE.contains(&cy)) || (BARE2[0].contains(&cx) && BARE2[1].contains(&cy));
        let i = (z * ny + y) * nx + x;
        if bare { cells.push((view.cells[i].light.iter().sum(), i)) }
    } }
    cells.sort_by(|a, b| a.0.total_cmp(&b.0));
    let roof = ((ROOF.start + 2) * K..(ROOF.end - 2) * K).flat_map(|y| ((ROOF.start + 2) * K..(ROOF.end - 2) * K).map(move |x| (x, y))).fold(([0.0f32; 3], 0), |(a, n), (x, y)| { let l = view.cells[((ROOF_Z * K + K - 1) * ny + y) * nx + x].light; ([a[0] + l[0], a[1] + l[1], a[2] + l[2]], n + 1) });
    eprintln!("roof top light {:.1?} W/m²; bare soil light from {:.1} to {:.1} (sum)", roof.0.map(|v| v / roof.1 as f32), cells[0].0, cells[cells.len() - 1].0);
    // Metered on the sky, as the showcase draws (and the stills).
    const EXPOSURE: f32 = 0.0;
    let unaces = |y: f32| { let y = y.min(0.9999); let (a, b, c) = (2.51 - 2.43 * y, 0.03 - 0.59 * y, -0.14 * y); (-b + (b * b - 4.0 * a * c).sqrt()) / (2.0 * a) / 0.9 };
    let lin = |c: u8| { let c = c as f32 / 255.0; if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } };
    let bare = draw(&view, SIZE, CAMERA, EXPOSURE, Snow::default());
    let snowy = draw(&view, SIZE, CAMERA, EXPOSURE, Snow::even(200, false));
    let soil = view.colours[SOIL as usize].map(lin);
    eprintln!("soil colour {:?} linear {soil:.3?}; snow albedo 0.78 0.80 0.83, ratio {:.2?}", view.colours[SOIL as usize], [0.78 / soil[0], 0.80 / soil[1], 0.83 / soil[2]]);
    let n = cells.len();
    for (name, group) in [("sun", &cells[n - n / 5..]), ("shade", &cells[..n / 5])] {
        let mut marked = copy(&view);
        for &(_, i) in group { marked.cells[i].substance = BRICK }
        let m = draw(&marked, SIZE, CAMERA, EXPOSURE, Snow::default());
        let pix: Vec<usize> = (0..bare.len() / 4).filter(|&p| bare[4 * p..4 * p + 4] != m[4 * p..4 * p + 4]).collect();
        let mean = |px: &[u8]| { let mut s = [0.0f32; 3]; for &p in &pix { for k in 0..3 { s[k] += unaces(lin(px[4 * p + k])) } } s.map(|v| v / pix.len() as f32) };
        let (b, s) = (mean(&bare), mean(&snowy));
        let light = group.iter().fold([0.0f32; 3], |a, &(_, i)| { let l = view.cells[i].light; [a[0] + l[0], a[1] + l[1], a[2] + l[2]] }).map(|v| v / group.len() as f32);
        eprintln!("{name}: {} px, cell light {light:.1?} W/m² (r:g:b {:.2}:{:.2}:1); drawn bare {b:.3?} snow {s:.3?}, snow ÷ bare {:.2?}", pix.len(), light[0] / light[2], light[1] / light[2], [s[0] / b[0], s[1] / b[1], s[2] / b[2]]);
    }
}
