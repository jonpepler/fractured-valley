//! Render a small valley headless and check the picture has something in it.
//! Needs a GPU adapter; on a machine without one, point Vulkan at Mesa's
//! software driver: VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json

use fv_core::rad::Sky;
use fv_core::scene::valley;
use fv_core::sim::Sim;
use fv_core::view::Viewer;
use fv_render::{Camera, Renderer};

#[test]
fn renders_a_small_valley() {
    let v = valley(3, 24, 32, 120);
    let mut sim = Sim::new(v.world, Sky::afternoon());
    let mut viewer = Viewer::new();
    let mut view = viewer.view(&sim.world, &sim.light);
    for _ in 0..4 {
        sim.step();
        view = viewer.view(&sim.world, &sim.light);
    }
    let (w, h) = (160, 120);
    let mut r = Renderer::new_headless(w, h).expect("a GPU adapter (try lavapipe, see the file header)");
    let px = r.render(&view, &Camera { centre: [12, 12, 8], scale: 1 });
    assert_eq!(px.len(), (w * h * 4) as usize);
    // Not one flat colour: count distinct pixels.
    let mut colours: Vec<[u8; 4]> = px.chunks(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
    colours.sort();
    colours.dedup();
    assert!(colours.len() > 20, "image looks uniform: {} colours", colours.len());
    assert!(r.stats.blocks > 100, "few sprites: {:?}", r.stats);
}

#[test]
fn a_puddle_darkens_the_stone_it_lies_on() {
    // Wet things look darker (Lekner & Dorf 1988). One sunlit view of stone
    // with a thin puddle on it, drawn as it is and with the water taken out
    // of the snapshot: only the pixels under the water change, and they are
    // darker on average.
    use fv_core::cell::Cell;
    use fv_core::substance::STONE;
    use fv_core::units::celsius;
    use fv_core::world::World;
    let t = celsius(20);
    let mut w = World::new(8, 8, 8, 1, t);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    for z in 0..3 { for y in 0..8 { for x in 0..8 { w.set(x, y, z, stone) } } }
    for y in 3..5 { for x in 3..5 { w.set(x, y, 3, Cell::puddle_um(200, t, &subs)) } }
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut viewer = Viewer::new();
    for _ in 0..20 { sim.step(); viewer.view(&sim.world, &sim.light); }
    let wet_view = viewer.view(&sim.world, &sim.light);
    assert!(wet_view.cells.iter().filter(|c| c.water_mm > 0.0).count() == 4, "the view reports the water");
    let mut dry_view = viewer.view(&sim.world, &sim.light);
    dry_view.cells = wet_view.cells.clone();
    for c in &mut dry_view.cells { c.water_mm = 0.0 }
    let mut r = Renderer::new_headless(64, 48).expect("a GPU adapter (try lavapipe, see the file header)");
    r.exposure.fixed = Some(300.0);
    let camera = Camera { centre: [4, 4, 3], scale: 1 };
    let (dry, wet) = (r.render(&dry_view, &camera), r.render(&wet_view, &camera));
    let lum = |p: &[u8]| p[0] as f64 * 0.2126 + p[1] as f64 * 0.7152 + p[2] as f64 * 0.0722;
    let changed: Vec<(f64, f64)> = dry.chunks(4).zip(wet.chunks(4)).filter(|(a, b)| a != b).map(|(a, b)| (lum(a), lum(b))).collect();
    // Four cells' top faces are 4 × 14 pixels.
    assert!((10..=56).contains(&changed.len()), "only the wet faces change: {} pixels", changed.len());
    let (d, w): (f64, f64) = changed.iter().fold((0.0, 0.0), |(d, w), (a, b)| (d + a, w + b));
    assert!(w < d * 0.95, "and they look darker: {:.0} against {:.0} dry", w / changed.len() as f64, d / changed.len() as f64);
}

#[test]
fn a_pond_shows_water_at_its_level_not_a_dark_floor() {
    // Water standing 23 cm deep in a hollow 30 cm deep cut in stone: drawn
    // as a surface at the water's level, blue as water, not as the hollow's
    // floor darkened (which looked like an empty hole). Without the water
    // the hollow shows its grey floor and walls; with it, a blue surface
    // over all of it, darker than sunlit stone but far from black.
    use fv_core::cell::Cell;
    use fv_core::substance::STONE;
    use fv_core::units::celsius;
    use fv_core::world::World;
    let t = celsius(15);
    let mut w = World::new(16, 16, 8, 1, t);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    for z in 0..6 { for y in 0..16 { for x in 0..16 {
        let hollow = (3..13).contains(&x) && (3..13).contains(&y) && z >= 3;
        w.set(x, y, z, if !hollow { stone } else if z < 5 { Cell::puddle_um(100_000, t, &subs) } else { Cell::puddle_um(30_000, t, &subs) });
    }}}
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut viewer = Viewer::new();
    for _ in 0..12 { sim.step(); viewer.view(&sim.world, &sim.light); }
    let wet_view = viewer.view(&sim.world, &sim.light);
    let mut dry_view = viewer.view(&sim.world, &sim.light);
    dry_view.cells = wet_view.cells.clone();
    for c in &mut dry_view.cells { c.water_mm = 0.0 }
    let mut r = Renderer::new_headless(96, 72).expect("a GPU adapter (try lavapipe, see the file header)");
    r.exposure.fixed = Some(300.0);
    r.sky_light_w_m2 = Some(90.0);
    let camera = Camera { centre: [8, 8, 3], scale: 1 };
    let (dry, wet) = (r.render(&dry_view, &camera), r.render(&wet_view, &camera));
    let changed: Vec<(&[u8], &[u8])> = dry.chunks(4).zip(wet.chunks(4)).filter(|(a, b)| a != b).collect();
    // The surface: 100 cells (a 40 × 20 pixel diamond) at the
    // water's level (1 cell below the brim, the near edge hidden by the
    // brim), hiding the floor and the lower walls of the hollow.
    assert!((200..=500).contains(&changed.len()), "the water's surface covers the hollow: {} pixels", changed.len());
    let bluish = changed.iter().filter(|(_, w)| w[2] as i32 > w[0] as i32 + 8).count();
    assert!(bluish * 10 > changed.len() * 8, "and looks like water: {bluish} of {} bluish", changed.len());
    let lum = |p: &[u8]| p[0] as f64 * 0.2126 + p[1] as f64 * 0.7152 + p[2] as f64 * 0.0722;
    let (d, w): (f64, f64) = changed.iter().fold((0.0, 0.0), |(d, w), (a, b)| (d + lum(a), w + lum(b)));
    assert!(w > d * 0.5, "and not a black hole: {:.0} against {:.0} empty", w / changed.len() as f64, d / changed.len() as f64);
}

#[test]
fn kept_blocks_draw_what_fresh_blocks_draw() {
    // Coarse blocks drawn afresh each frame (version 0) and kept on the GPU
    // between frames (a version) give the same picture, frame after frame,
    // and a new version redraws them.
    use fv_core::view::{Block, ViewCell, POROUS, SOLID};
    use fv_core::substance::{GRASS, STONE};
    let v = valley(3, 24, 32, 120);
    let mut sim = Sim::new(v.world, Sky::afternoon());
    sim.step();
    let mut viewer = Viewer::new();
    let mut view = viewer.view(&sim.world, &sim.light);
    // A dense part at an offset, with blocks round it.
    view.at = [8, 8, 0];
    for i in 0..12 { for j in 0..12 {
        if (2..9).contains(&i) && (2..9).contains(&j) { continue }
        let kind = if (i + j) % 5 == 0 { POROUS } else { SOLID };
        let substance = if kind == POROUS { GRASS } else { STONE };
        view.blocks.push(Block { at: [i * 4, j * 4, 8 + (i % 3) * 4], size: 4, faces: fv_core::view::ALL_FACES, cell: ViewCell { kind, substance, left: 255, light: [40.0, 42.0, 45.0], ..ViewCell::default() }, tint: [1.0, 0.9, 0.8] });
    }}
    let cam = Camera { centre: [24, 24, 10], scale: 1 };
    // Two renderers in step (the eye eases from frame to frame, so each
    // frame is compared with the same frame of the other).
    let mut fresh = Renderer::new_headless(200, 150).expect("a GPU adapter (try lavapipe, see the file header)");
    let mut kept = Renderer::new_headless(200, 150).unwrap();
    let mut step = |view: &fv_core::view::View, version: u64| {
        let mut k = dup(view);
        k.blocks_version = version;
        let (a, b) = (fresh.render(view, &cam), kept.render(&k, &cam));
        (a, b, fresh.stats.blocks, kept.stats.blocks)
    };
    for _ in 0..3 {
        let (a, b, na, nb) = step(&view, 7);
        assert!(a == b, "kept blocks draw differently");
        assert_eq!(na, nb);
    }
    // Same version, different blocks: the kept ones still show; a new
    // version shows the new ones.
    let full = dup(&view);
    view.blocks.truncate(10);
    let (_, stale, _, n_stale) = step(&view, 7);
    // (After that stale frame the two eyes have seen different light, so
    // compare what is drawn, not pixels.)
    let (_, _, na, nb) = step(&view, 8);
    assert_eq!(na, nb, "a new version draws the new blocks");
    assert!(n_stale > nb, "the same version kept the old blocks ({n_stale} vs {nb})");
    let _ = (stale, full);
}

fn dup(v: &fv_core::view::View) -> fv_core::view::View {
    fv_core::view::View { nx: v.nx, ny: v.ny, nz: v.nz, cells: v.cells.clone(), colours: v.colours.clone(), tick: v.tick, bodies: v.bodies.clone(), at: v.at, blocks: v.blocks.clone(), blocks_version: v.blocks_version, tint: v.tint, haze: v.haze.clone() }
}

/// A small world with grass, a leafy bush on a wooden stem and bare stone,
/// lit by the afternoon sun for a few ticks.
fn garden() -> (Sim, Viewer) {
    use fv_core::cell::Cell;
    use fv_core::substance::{GRASS, LEAVES, SOIL, STONE, WOOD};
    use fv_core::units::celsius;
    use fv_core::world::World;
    let t = celsius(15);
    let mut w = World::new(16, 16, 12, 1, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 600, t, &subs);
    let wood = Cell::solid_of(WOOD, 1000, 600, t, &subs);
    let leaves = Cell::solid_of(LEAVES, 1000, 1200, t, &subs);
    for y in 0..16 { for x in 0..16 { for z in 0..3 { w.set(x, y, z, soil) } w.set(x, y, 3, if x < 6 { stone } else { grass }) } }
    for z in 3..7 { w.set(10, 8, z, wood) }
    for z in 6..9 { for y in 7..10 { for x in 9..12 { if w.get(x, y, z).substance == 0 { w.set(x, y, z, leaves) } } } }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut viewer = Viewer::new();
    for _ in 0..4 { sim.step(); viewer.view_sim(&sim); }
    (sim, viewer)
}

#[test]
fn calm_and_bare_living_draws_exactly_what_was_drawn() {
    // No wind (however gusty) and no covers: pixel for pixel the picture
    // without any living things. Wind sways the grass and leaves; a cover
    // changes only its own faces' pixels.
    use fv_draw::{Cover, Face, Growth, Living, Wind};
    let (sim, mut viewer) = garden();
    let view = viewer.view_sim(&sim);
    let camera = Camera { centre: [8, 8, 4], scale: 1 };
    let mut r = Renderer::new_headless(96, 72).expect("a GPU adapter (try lavapipe, see the file header)");
    r.exposure.fixed = Some(200.0);
    let plain = r.render(&view, &camera);
    r.set_living(Living { wind: Wind { xy: [0.0, 0.0], gust: 0.9 }, covers: vec![], ..Living::default() });
    r.time_offset_s = 0.03;
    assert!(r.render(&view, &camera) == plain, "calm air changed the picture");
    r.set_living(Living { wind: Wind { xy: [5.0, 1.0], gust: 0.5 }, ..Living::default() });
    let windy: Vec<Vec<u8>> = (0..6).map(|k| { r.time_offset_s = 0.0; let mut v = viewer.view_sim(&sim); v.tick = view.tick + 3 * k; r.render(&v, &camera) }).collect();
    assert!(windy.iter().any(|w| *w != plain), "wind moved nothing");
    assert!(windy.windows(2).any(|w| w[0] != w[1]), "the foliage stands still in the wind");
    // Plants: an empty list draws as before; grass with no blades left
    // (fill 0) shows the ground under it.
    r.set_living(Living { foliage: vec![], ..Living::default() });
    assert!(r.render(&view, &camera) == plain, "an empty plant list changed the picture");
    let bare: Vec<fv_draw::Leafy> = (6..16).flat_map(|x| (0..16).map(move |y| fv_draw::Leafy { at: [x, y, 3], hue: 40, stress: 0, fill: 0, litter: 0 })).collect();
    r.set_living(Living { foliage: bare, ..Living::default() });
    let mown = r.render(&view, &camera);
    assert!(plain.chunks(4).zip(mown.chunks(4)).filter(|(a, b)| a != b).count() > 100, "fill 0 left the grass standing");
    // Moss on the top of a stone cell in the open.
    r.time_offset_s = 0.0;
    r.set_living(Living { covers: vec![Cover { at: [3, 8, 3], face: Face::Top, growth: Growth::Moss, amount: 255, depth: 120, wet: 255 }], ..Living::default() });
    let mossy = r.render(&view, &camera);
    let changed = plain.chunks(4).zip(mossy.chunks(4)).filter(|(a, b)| a != b).count();
    assert!((4..=20).contains(&changed), "moss covers its one face: {changed} pixels changed");
}

#[test]
fn drawing_never_changes_the_sim() {
    use fv_draw::{Cover, Face, Growth, Living, Wind};
    let (mut a, mut va) = garden();
    let (mut b, _) = garden();
    let mut r = Renderer::new_headless(64, 48).expect("a GPU adapter (try lavapipe, see the file header)");
    r.set_living(Living { wind: Wind { xy: [4.0, -2.0], gust: 0.8 }, covers: vec![Cover { at: [2, 2, 3], face: Face::PlusX, growth: Growth::Lichen, amount: 200, depth: 10, wet: 10 }, Cover { at: [5, 5, 3], face: Face::Top, growth: Growth::Fur { coat: Growth::COAT }, amount: 150, depth: 80, wet: 200 }], ..Living::default() });
    for _ in 0..5 {
        a.step();
        b.step();
        r.render(&va.view_sim(&a), &Camera { centre: [8, 8, 4], scale: 1 });
    }
    assert_eq!(a.hash(), b.hash(), "drawing changed the world");
}

/// A fresh carcass's fur: a 4×4×2 block of flesh on stone, fur on every
/// face the camera sees. A whole coat turns it toward the coat's colour; a
/// coat down to tufts (40) leaves mostly the flesh showing; a soaked coat
/// is darker; odd covers don't panic.
#[test]
fn fur_covers_a_carcass_and_wears_away() {
    use fv_core::substance::{table, STONE};
    use fv_core::view::{View, ViewCell, AIR, SOLID};
    use fv_draw::{Cover, Face, Growth, Living};
    let (n, nz) = (8, 5);
    let lit = [60.0, 58.0, 52.0];
    let mut colours: Vec<[u8; 3]> = table().iter().map(|s| s.colour).collect();
    let flesh = colours.len() as u8;
    colours.push([150, 62, 58]);
    let mut cells = vec![ViewCell { kind: AIR, light: lit, ..ViewCell::default() }; n * n * nz];
    let at = |x: usize, y: usize, z: usize| (z * n + y) * n + x;
    for y in 0..n { for x in 0..n { cells[at(x, y, 0)] = ViewCell { kind: SOLID, substance: STONE, left: 255, light: lit, ..ViewCell::default() } } }
    let body: Vec<[i32; 3]> = (2..6).flat_map(|x| (2..6).flat_map(move |y| (1..3).map(move |z| [x, y, z]))).collect();
    for b in &body { cells[at(b[0] as usize, b[1] as usize, b[2] as usize)] = ViewCell { kind: SOLID, substance: flesh, left: 255, light: lit, ..ViewCell::default() } }
    let view = View { nx: n, ny: n, nz, cells, colours, tick: 0, bodies: Vec::new(), at: [0; 3], blocks: Vec::new(), blocks_version: 0, tint: None, haze: Vec::new() };
    let coat = Growth::COAT;
    let fur = |amount: u8, wet: u8| -> Vec<Cover> {
        body.iter().flat_map(|&a| [Face::Top, Face::PlusX, Face::PlusY].map(move |face| Cover { at: a, face, growth: Growth::Fur { coat }, amount, depth: 60, wet })).collect()
    };
    let mut r = Renderer::new_headless(48, 40).expect("a GPU adapter (try lavapipe, see the file header)");
    r.exposure.fixed = Some(60.0);
    let camera = Camera { centre: [4, 4, 1], scale: 1 };
    let mut draw = |covers: Vec<Cover>| { r.set_living(Living { covers, ..Living::default() }); r.render(&view, &camera) };
    let bare = draw(vec![]);
    let whole = draw(fur(255, 0));
    let tufts = draw(fur(40, 0));
    let soaked = draw(fur(255, 255));
    let px = |img: &[u8], i: usize| [img[4 * i] as f32, img[4 * i + 1] as f32, img[4 * i + 2] as f32];
    // The carcass: the pixels a whole coat changes.
    let region: Vec<usize> = (0..bare.len() / 4).filter(|&i| px(&bare, i) != px(&whole, i)).collect();
    assert!(region.len() > 60, "a whole coat changed only {} pixels", region.len());
    let mean = |img: &[u8]| { let s = region.iter().fold([0.0f32; 3], |a, &i| { let p = px(img, i); [a[0] + p[0], a[1] + p[1], a[2] + p[2]] }); s.map(|v| v / region.len() as f32) };
    let (mb, mw, ms) = (mean(&bare), mean(&whole), mean(&soaked));
    // Toward the coat: flesh is red, the coat a tan with as much green as
    // red in proportion (152, 118, 80): green over red rises.
    let gr = |m: [f32; 3]| m[1] / m[0].max(1.0);
    assert!(gr(mw) > gr(mb) + 0.15, "a whole coat isn't toward its colour: bare {mb:?}, fur {mw:?}");
    // Tufts: most of the carcass still shows its flesh.
    let tufted = region.iter().filter(|&&i| px(&tufts, i) != px(&bare, i)).count();
    assert!(tufted * 10 < region.len() * 4, "a coat down to tufts hides too much: {tufted} of {}", region.len());
    assert!(tufted > 0, "a coat down to tufts shows no tufts");
    // Soaked: darker.
    let luma = |m: [f32; 3]| 0.3 * m[0] + 0.59 * m[1] + 0.11 * m[2];
    assert!(luma(ms) < luma(mw) * 0.85, "a soaked coat isn't darker: dry {mw:?}, wet {ms:?}");
    // Odd covers: on hidden faces, on air, far off, zero and full values,
    // black and white coats, two on one face. Nothing panics.
    let mut odd = fur(255, 0);
    for (k, &a) in body.iter().enumerate() {
        let v = (k * 37 % 256) as u8;
        odd.push(Cover { at: a, face: [Face::Top, Face::Bottom, Face::PlusX, Face::MinusX, Face::PlusY, Face::MinusY][k % 6], growth: Growth::Fur { coat: [v, 255 - v, if k % 2 == 0 { 0 } else { 255 }] }, amount: v, depth: 255 - v, wet: v });
    }
    odd.push(Cover { at: [4, 4, 4], face: Face::Top, growth: Growth::Fur { coat: [255; 3] }, amount: 255, depth: 255, wet: 255 });
    odd.push(Cover { at: [i32::MAX, i32::MIN, 0], face: Face::Top, growth: Growth::Fur { coat: [0; 3] }, amount: 1, depth: 0, wet: 0 });
    odd.push(Cover { at: [3, 3, 2], face: Face::Top, growth: Growth::Mould, amount: 254, depth: 0, wet: 0 });
    for amount in [0u8, 1, 128, 255] { odd.push(Cover { at: [2, 2, 2], face: Face::PlusY, growth: Growth::Fur { coat }, amount, depth: amount, wet: 255 - amount }) }
    assert_eq!(draw(odd).len(), bare.len());
}

/// A solid partly gone (eaten or burnt away) draws smaller the less is
/// left, sitting on its floor; one carrying a solid stays full size; a full
/// cell draws as ever.
#[test]
fn a_partly_gone_solid_draws_smaller() {
    use fv_core::substance::{table, SOIL, STONE};
    use fv_core::view::{View, ViewCell, AIR, SOLID};
    let (n, nz) = (6, 4);
    let lit = [60.0, 58.0, 52.0];
    let cell = |sub: u8, left: u8| ViewCell { kind: SOLID, substance: sub, left, light: lit, ..ViewCell::default() };
    // Stone floor, and on it cells of soil: `column` from the floor up.
    let scene = |column: &[u8]| {
        let mut cells = vec![ViewCell { kind: AIR, light: lit, ..ViewCell::default() }; n * n * nz];
        for i in 0..n * n { cells[i] = cell(STONE, 255) }
        for (k, &left) in column.iter().enumerate() { cells[((k + 1) * n + 2) * n + 2] = cell(SOIL, left) }
        View { nx: n, ny: n, nz, cells, colours: table().iter().map(|s| s.colour).collect(), tick: 0, bodies: Vec::new(), at: [0; 3], blocks: Vec::new(), blocks_version: 0, tint: None, haze: Vec::new() }
    };
    let mut r = Renderer::new_headless(48, 40).expect("a GPU adapter (try lavapipe, see the file header)");
    r.exposure.fixed = Some(60.0);
    let camera = Camera { centre: [3, 3, 1], scale: 1 };
    let bare = r.render(&scene(&[]), &camera);
    let drawn = |r: &mut Renderer, column: &[u8]| {
        let px = r.render(&scene(column), &camera);
        (px.chunks(4).zip(bare.chunks(4)).filter(|(a, b)| a != b).count(), px)
    };
    let sizes: Vec<usize> = [255, 250, 191, 128, 64, 25].iter().map(|&l| drawn(&mut r, &[l]).0).collect();
    assert!(sizes[0] == sizes[1], "nearly full draws full size: {sizes:?}");
    for k in 1..5 { assert!(sizes[k + 1] < sizes[k], "less left, smaller: {sizes:?}") }
    // Under a full cell, half gone, it holds it up: drawn as both full.
    let (_, full) = drawn(&mut r, &[255, 255]);
    let (_, held) = drawn(&mut r, &[128, 255]);
    assert!(full == held, "a cell carrying another keeps its size");
    // On top of the stack it comes down.
    let (top, _) = drawn(&mut r, &[255, 128]);
    let (both, _) = drawn(&mut r, &[255, 255]);
    assert!(top < both, "{top} pixels, full {both}");
}

#[test]
fn far_grass_and_leaves_take_the_season() {
    // Coarse blocks of grass and leaves take the plant looks of the cells
    // they stand for, also when kept between frames under one version.
    use fv_core::view::{Block, ViewCell, POROUS, SOLID};
    use fv_core::substance::{GRASS, LEAVES};
    use fv_draw::{Leafy, Living};
    let v = valley(3, 24, 32, 120);
    let mut sim = Sim::new(v.world, Sky::afternoon());
    sim.step();
    let mut viewer = Viewer::new();
    let mut view = viewer.view(&sim.world, &sim.light);
    view.at = [8, 8, 0];
    let mut dead = Vec::new();
    for i in 0..12 { for j in 0..12 {
        if (2..9).contains(&i) && (2..9).contains(&j) { continue }
        let (kind, substance) = if (i + j) % 3 == 0 { (POROUS, LEAVES) } else { (SOLID, GRASS) };
        let at = [i * 4, j * 4, 8];
        view.blocks.push(Block { at, size: 4, faces: fv_core::view::ALL_FACES, cell: ViewCell { kind, substance, left: 255, light: [40.0, 42.0, 45.0], ..ViewCell::default() }, tint: [1.0; 3] });
        // Its top layer of plants, dead and thin.
        for x in 0..4 { for y in 0..4 { dead.push(Leafy { at: [at[0] + x, at[1] + y, at[2] + 3], hue: 255, stress: 200, fill: 120, litter: 0 }) } }
    }}
    let cam = Camera { centre: [24, 24, 10], scale: 1 };
    let mut kept = Renderer::new_headless(200, 150).unwrap();
    let mut fresh = Renderer::new_headless(200, 150).unwrap();
    let mut k = dup(&view);
    k.blocks_version = 3;
    let green = kept.render(&k, &cam);
    fresh.render(&view, &cam);
    let living = Living { foliage: dead, ..Living::default() };
    kept.set_living(living.clone());
    fresh.set_living(living);
    let (a, b) = (fresh.render(&view, &cam), kept.render(&k, &cam));
    assert!(a == b, "kept blocks missed the new plant looks");
    // Dead grass and leaves: warmer (more red than green) than live ones.
    let warmth = |px: &[u8]| px.chunks(4).map(|p| p[0] as i64 - p[1] as i64).sum::<i64>();
    assert!(warmth(&b) > warmth(&green) + 10_000, "far plants didn't turn ({} vs {})", warmth(&b), warmth(&green));
}

#[test]
fn the_worlds_cut_sides_show_their_layers_not_black() {
    // The sim's light never reaches inside the earth, so the faces where
    // the world's box slices the ground were near-black. They are drawn as a
    // section (view only): a cut face's pixels are lifted to a dim fill in
    // the ground's own colours; every other pixel, an unlit face in a pit
    // inside the world included, is drawn exactly as before.
    use fv_core::cell::Cell;
    use fv_core::substance::{SOIL, STONE};
    use fv_core::units::celsius;
    use fv_core::world::World;
    // (A whole number of bricks, so the view is the world's own size.)
    let n = 16;
    let t = celsius(15);
    let mut w = World::new(n, n, 16, 1, t);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let soil = Cell::solid_of(SOIL, 600, 150, t, &subs);
    for z in 0..6 { for y in 0..n { for x in 0..n { w.set(x, y, z, if z < 3 { stone } else { soil }) } } }
    // A pit in the middle: its sides are inside the world, not cuts.
    for z in 2..6 { for y in 6..10 { for x in 6..10 { w.set(x, y, z, Cell::default()) } } }
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut viewer = Viewer::new();
    for _ in 0..12 { sim.step(); viewer.view(&sim.world, &sim.light); }
    let whole = viewer.view(&sim.world, &sim.light);
    // The same cells as part of a larger world (offset): the renderer knows
    // its edges only from `set_world_box`.
    let mut part = dup(&whole);
    part.at = [2, 3, 0];
    let (wd, ht) = (112i32, 96i32);
    let camera = |at: [i32; 3]| Camera { centre: [at[0] + 8, at[1] + 8, 4], scale: 1 };
    // The pixels of the cut faces: the +x faces of the far x column and the
    // +y faces of the far y row (FACE in shader.wgsl), up to the ground.
    let cut = |at: [i32; 3], zs: std::ops::Range<i32>| {
        let c = camera(at).centre;
        let origin = [wd / 2 - 2 * (c[0] - c[1]) - 2, ht / 2 - (c[0] + c[1] - 2 * c[2]) - 2];
        let mut m = vec![false; (wd * ht) as usize];
        for z in zs.clone() { for k in 0..n as i32 {
            for (x, y, cols) in [(n as i32 - 1, k, [2, 3]), (k, n as i32 - 1, [0, 1])] {
                let (x, y, z) = (x + at[0], y + at[1], z + at[2]);
                let a = [2 * (x - y) + origin[0], x + y - 2 * z + origin[1]];
                for row in 2..4 { for col in cols { m[((a[1] + row) * wd + a[0] + col) as usize] = true } }
            }
        }}
        m
    };
    let lum = |p: &[u8]| p[0] as f64 * 0.2126 + p[1] as f64 * 0.7152 + p[2] as f64 * 0.0722;
    let mean = |px: &[u8], m: &[bool]| { let v: Vec<f64> = px.chunks(4).zip(m).filter(|(_, &i)| i).map(|(p, _)| lum(p)).collect(); v.iter().sum::<f64>() / v.len() as f64 };
    // FV_CUT_OUT=DIR: also save the pictures there, for looking at.
    let save = |path: &str, px: &[u8]| {
        let f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
        let mut e = png::Encoder::new(f, wd as u32, ht as u32);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().and_then(|mut w| w.write_image_data(px)).unwrap();
    };
    let mut r = Renderer::new_headless(wd as u32, ht as u32).expect("a GPU adapter (try lavapipe, see the file header)");
    r.set_sky(&sim.sky);

    // Part of a world, edges unknown: the cut is near-black (the sim's light).
    let mask = cut(part.at, 0..6);
    // (The deep stone: the top soil's cut catches a little of the sim's light.)
    let deep = cut(part.at, 0..3);
    let dark = r.render(&part, &camera(part.at));
    // Edges given: lifted.
    r.set_world_box(Some([part.at[0] + n as i32, part.at[1] + n as i32]));
    let lifted = r.render(&part, &camera(part.at));
    let (before, after) = (mean(&dark, &deep), mean(&lifted, &deep));
    if let Ok(d) = std::env::var("FV_CUT_OUT") {
        save(&format!("{d}/cut-test-dark.png"), &dark);
        save(&format!("{d}/cut-test-lifted.png"), &lifted);
        eprintln!("cut before {before:.1} after {after:.1}");
    }
    assert!(before < 8.0, "without the world's edges the cut is the sim's dark: {before:.1}");
    assert!(after > 25.0 && after < 120.0, "the cut is a dim fill, not black or bright: {after:.1}");
    let mut changed = 0;
    for (i, (a, b)) in dark.chunks(4).zip(lifted.chunks(4)).enumerate() {
        if a != b {
            assert!(mask[i], "only cut faces change: pixel {} {}", i as i32 % wd, i as i32 / wd);
            assert!(lum(b) >= lum(a), "and they only get lighter");
            changed += 1;
        }
    }
    assert!(changed > 50, "the cut faces change: {changed}");
    // Faces inside the world that the sim leaves dark are still drawn as
    // the sim lights them: the pit's shaded walls and floor, darker than
    // the fill, keep their pixels.
    let c = camera(part.at).centre;
    let origin = [wd / 2 - 2 * (c[0] - c[1]) - 2, ht / 2 - (c[0] + c[1] - 2 * c[2]) - 2];
    let mut pit = 0;
    for z in 1..6 { for y in 5..10 { for x in 5..10 {
        let (x, y) = (x + part.at[0], y + part.at[1]);
        let a = [2 * (x - y) + origin[0], x + y - 2 * z + origin[1]];
        for row in 0..4 { for col in 0..4 {
            let i = ((a[1] + row) * wd + a[0] + col) as usize;
            if !mask[i] && lum(&dark[i * 4..i * 4 + 4]) < 20.0 { assert_eq!(dark[i * 4..i * 4 + 4], lifted[i * 4..i * 4 + 4]); pit += 1 }
        }}
    }}}
    assert!(pit > 4, "the pit has dark faces, drawn as before: {pit}");

    // A whole box (no offset, no world box): its far edges are known, and
    // drawn the same way.
    r.set_world_box(None);
    let px = r.render(&whole, &camera([0; 3]));
    let m = cut([0; 3], 0..6);
    let w = mean(&px, &m);
    if let Ok(d) = std::env::var("FV_CUT_OUT") { eprintln!("whole {w:.1} part-all {:.1}", mean(&lifted, &mask)); save(&format!("{d}/cut-test-whole.png"), &px) }
    assert!(w > 25.0 && w < 120.0, "a whole box's cut is the same dim fill: {w:.1}");

    // At night the cut stays dim.
    let mut night = Sim::new(sim.world.clone(), Sky::moon());
    let mut nv = Viewer::new();
    for _ in 0..12 { night.step(); nv.view(&night.world, &night.light); }
    let nview = nv.view(&night.world, &night.light);
    // (A fresh eye: one adapted to the day takes a while to see night.)
    let mut r = Renderer::new_headless(wd as u32, ht as u32).unwrap();
    r.set_sky(&night.sky);
    let px = r.render(&nview, &camera([0; 3]));
    if let Ok(d) = std::env::var("FV_CUT_OUT") { eprintln!("night {:.1}", mean(&px, &m)); save(&format!("{d}/cut-test-night.png"), &px) }
    let nw = mean(&px, &m);
    assert!(nw < w * 0.6, "at night the cut is dimmer than by day: {nw:.1} against {w:.1}");
}

/// A pond in a 32 × 32 grass field (8 × 8 cells of water, its surface a
/// cell below the grass), optionally with a stone cliff rising behind it
/// (−x, −y) that its surface mirrors instead of the sky, simulated under
/// `sky`. Returns the view with its water and the view without it.
fn pond_views(sky: Sky, cliff: bool) -> (fv_core::view::View, fv_core::view::View) {
    use fv_core::cell::Cell;
    use fv_core::substance::{GRASS, SOIL, STONE};
    use fv_core::units::celsius;
    use fv_core::world::World;
    let t = celsius(15);
    let mut w = World::new(32, 32, 16, 1, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 300, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 400, t, &subs);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    for y in 0..32 { for x in 0..32 {
        let pond = (12..20).contains(&x) && (12..20).contains(&y);
        for z in 0..if pond { 3 } else { 5 } { w.set(x, y, z, soil) }
        if pond { for z in 3..5 { w.set(x, y, z, Cell::puddle_um(if z == 4 { 50_000 } else { 100_000 }, t, &subs)) } } else { w.set(x, y, 5, grass) }
        // The cliff: rock to the top of the box along the pond's far sides.
        if cliff && (x < 12 || y < 12) && x < 20 && y < 20 { for z in 6..16 { w.set(x, y, z, stone) } }
    }}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    let mut sim = Sim::new(w, sky);
    let mut viewer = Viewer::new();
    for _ in 0..12 { sim.step(); viewer.view(&sim.world, &sim.light); }
    let wet = viewer.view(&sim.world, &sim.light);
    let mut dry = viewer.view(&sim.world, &sim.light);
    dry.cells = wet.cells.clone();
    for c in &mut dry.cells { c.water_mm = 0.0 }
    (wet, dry)
}

/// `pond_views` drawn under `look` (the sky the colours follow) in a frame
/// inside the field's diamond: the pond's pixels (those the water changes)
/// and the rest (the grass), drawn with the water.
fn pond_pixels(views: &(fv_core::view::View, fv_core::view::View), sky: Sky, look: Sky) -> (Vec<[u8; 4]>, Vec<[u8; 4]>) { pond_pixels_adapting(views, sky, look, false) }

/// `pond_pixels`, the eye adapting to the night or not (`Exposure::adapt`).
fn pond_pixels_adapting(views: &(fv_core::view::View, fv_core::view::View), sky: Sky, look: Sky, adapt: bool) -> (Vec<[u8; 4]>, Vec<[u8; 4]>) {
    let mut r = Renderer::new_headless(60, 28).expect("a GPU adapter (try lavapipe, see the file header)");
    r.exposure.adapt = adapt;
    r.exposure.sky_w_m2 = Some((sky.sun_w_m2 + sky.sky_w_m2) as f32);
    r.sky_light_w_m2 = Some(sky.sky_w_m2 as f32);
    r.set_sky(&look);
    let camera = Camera { centre: [16, 16, 5], scale: 1 };
    // (Drawn a few times, so the exposure settles; then at eight moments a
    // second apart, as the water's glints come and go, all of them.)
    for _ in 0..8 { r.render(&views.1, &camera); r.render(&views.0, &camera); }
    let at = |v: &fv_core::view::View, tick: u64| fv_core::view::View { nx: v.nx, ny: v.ny, nz: v.nz, cells: v.cells.clone(), colours: v.colours.clone(), tick, bodies: v.bodies.clone(), at: v.at, blocks: v.blocks.clone(), blocks_version: v.blocks_version, tint: v.tint, haze: v.haze.clone() };
    let (mut pond, mut field) = (Vec::new(), Vec::new());
    for k in 0..8 {
        let tick = views.0.tick + 20 * k;
        let (dry, wet) = (r.render(&at(&views.1, tick), &camera), r.render(&at(&views.0, tick), &camera));
        for (a, b) in dry.chunks(4).zip(wet.chunks(4)) { let px = [b[0], b[1], b[2], b[3]]; if a != b { pond.push(px) } else { field.push(px) } }
    }
    (pond, field)
}

fn mean_lum(px: &[[u8; 4]]) -> f64 { px.iter().map(|p| p[0] as f64 * 0.2126 + p[1] as f64 * 0.7152 + p[2] as f64 * 0.0722).sum::<f64>() / px.len().max(1) as f64 }

#[test]
fn a_moonlit_pond_keeps_a_faint_sheen_of_the_night_sky() {
    // A pond in a grass field, under the full moon and in the afternoon
    // sun. By moonlight the still water shows a faint sheen of the night
    // sky (not black), yet stays darker than the moonlit grass round it;
    // by day it reads as it always has, darker than the grass and blue.
    let mut means = Vec::new();
    for sky in [Sky::moon(), Sky::afternoon()] {
        let (pond, field) = pond_pixels(&pond_views(sky, false), sky, sky);
        assert!(pond.len() > 100 && field.len() > 400, "pond {} and grass {} pixels", pond.len(), field.len());
        let bluish = pond.iter().filter(|b| b[2] as i32 > b[0] as i32).count();
        means.push((mean_lum(&pond), mean_lum(&field), bluish * 10 > pond.len() * 7));
    }
    let [(moon_pond, moon_grass, _), (day_pond, day_grass, day_blue)] = means[..] else { unreachable!() };
    eprintln!("moonlit pond {moon_pond:.1}, grass {moon_grass:.1}; by day pond {day_pond:.1}, grass {day_grass:.1}");
    // (Without the sheen it showed at ~17, almost black.)
    assert!(moon_pond > 22.0, "a moonlit pond keeps a faint sheen of the sky, not black: {moon_pond:.1}");
    assert!(moon_pond < 0.9 * moon_grass, "but stays darker than the moonlit grass: {moon_pond:.1} against {moon_grass:.1}");
    assert!(day_pond < day_grass && day_pond > 0.3 * day_grass && day_blue, "by day the pond is as it was: {day_pond:.1} against grass {day_grass:.1}");
}

#[test]
fn the_night_sheen_needs_the_moon_and_an_open_sky() {
    // The same moonlit pond drawn with the colours of a moonlit and of a
    // moonless night (the same picture otherwise): the sheen alone
    // differs. In the open, the moon's look adds it; under a cliff, whose
    // rock the surface mirrors instead of the sky, nothing changes.
    let open = pond_views(Sky::moon(), false);
    let (lit, _) = pond_pixels(&open, Sky::moon(), Sky::moon());
    let (dark, _) = pond_pixels(&open, Sky::moon(), Sky::NIGHT);
    assert!(mean_lum(&lit) > mean_lum(&dark) + 4.0, "the moon's look adds the sheen in the open: {:.1} against {:.1}", mean_lum(&lit), mean_lum(&dark));
    let walled = pond_views(Sky::moon(), true);
    let (lit, _) = pond_pixels(&walled, Sky::moon(), Sky::moon());
    let (dark, _) = pond_pixels(&walled, Sky::moon(), Sky::NIGHT);
    assert!(lit.len() > 50, "the pond under the cliff shows: {} pixels", lit.len());
    assert!(lit == dark, "a pond mirroring a cliff gets no sky sheen: {:.1} against {:.1}", mean_lum(&lit), mean_lum(&dark));
    // A moonless night: the pond is no brighter than the grass beside it.
    let (pond, field) = pond_pixels(&pond_views(Sky::NIGHT, false), Sky::NIGHT, Sky::NIGHT);
    eprintln!("moonless pond {:.1}, grass {:.1}", mean_lum(&pond), mean_lum(&field));
    assert!(mean_lum(&pond) <= mean_lum(&field), "a moonless pond no brighter than its grass: {:.1} against {:.1}", mean_lum(&pond), mean_lum(&field));
}

/// How dark a one-cell step down toward the camera draws, against the
/// ground on either side: 1 − (darkest row near the step) ÷ (median row),
/// from rows of pixels across the middle of a patch whose ground is `top`
/// (with a tuft of `tuft` on it, if any) and drops one cell along x + y = 16.
fn step_contrast(top: u8, tuft: Option<u8>) -> f64 {
    step_rows(top, tuft.map(|s| (s, 1000))).0
}

/// The step's rows as `step_contrast` measures them: (how dark its darkest
/// row, how bright its brightest: (brightest row) ÷ (median row) − 1), the
/// tuft filled `share` (out of 1000: less, eaten, rotted or burnt away).
fn step_rows(top: u8, tuft: Option<(u8, i64)>) -> (f64, f64) {
    use fv_core::cell::Cell;
    use fv_core::substance::SOIL;
    use fv_core::units::celsius;
    use fv_core::world::World;
    let t = celsius(15);
    let mut w = World::new(16, 16, 10, 3, t);
    let subs = w.subs.clone();
    let (soil, ground) = (Cell::solid_of(SOIL, 1000, 150, t, &subs), Cell::solid_of(top, 1000, 2, t, &subs));
    for y in 0..16 { for x in 0..16 {
        let h = if x + y < 16 { 4 } else { 3 };
        for z in 0..h { w.set(x, y, z, soil) }
        w.set(x, y, h, ground);
        if let Some((s, share)) = tuft { w.set(x, y, h + 1, Cell::solid_of(s, share, 400, t, &subs)) }
    } }
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut viewer = Viewer::new();
    for _ in 0..10 { sim.step(); viewer.view(&sim.world, &sim.light); }
    let mut view = viewer.view(&sim.world, &sim.light);
    // The same light everywhere: only the drawing of the step shows.
    for c in &mut view.cells { c.light = [100.0; 3] }
    let (w, h) = (64u32, 48u32);
    let mut r = Renderer::new_headless(w, h).expect("a GPU adapter (try lavapipe, see the file header)");
    r.exposure.fixed = Some(300.0);
    let px = r.render(&view, &Camera { centre: [8, 8, 4], scale: 1 });
    let lum = |x: u32, y: u32| { let p = &px[((y * w + x) * 4) as usize..]; p[0] as f64 * 0.2126 + p[1] as f64 * 0.7152 + p[2] as f64 * 0.0722 };
    // Rows across the middle 16 columns, well inside the patch.
    let rows: Vec<f64> = (h / 2 - 10..h / 2 + 10).map(|y| (w / 2 - 8..w / 2 + 8).map(|x| lum(x, y)).sum::<f64>() / 16.0).collect();
    let mut sorted = rows.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median = sorted[sorted.len() / 2];
    (1.0 - sorted[0] / median, sorted[sorted.len() - 1] / median - 1.0)
}

#[test]
fn a_gentle_grass_step_draws_soft_and_a_stone_step_stays_crisp() {
    // Natural ground in 10 cm steps reads as a slope, not a contour map;
    // rock keeps its hard edge (view only).
    use fv_core::substance::{GRASS, SOIL, STONE};
    let (grass, soil, stone) = (step_contrast(SOIL, Some(GRASS)), step_contrast(SOIL, None), step_contrast(STONE, None));
    // (Drawn as a hard edge, as stone still is: grass 0.38, soil 0.22,
    // stone 0.40. The turf's own clumps alone give rows about 0.15.)
    eprintln!("step contrast: grass {grass:.3}, bare soil {soil:.3}, stone {stone:.3}");
    assert!(grass < 0.2, "a grass step draws soft: {grass:.3}");
    assert!(soil < 0.12, "a bare soil step draws soft: {soil:.3}");
    assert!(stone > 0.3, "a stone step keeps its edge: {stone:.3}");
}

#[test]
fn a_bare_soil_step_under_grass_almost_gone_reads_as_soil() {
    // Turf eaten, rotted or burnt almost away (a few blades or flecks of ash
    // left) on 10 cm soil steps: the riser is the soil's, not drawn in the
    // vanished turf's colour (which, almost gone, is ash's pale grey: every
    // step a pale line, a contour map over bare winter ground).
    use fv_core::substance::{GRASS, SOIL};
    let (bare_dark, bare_bright) = step_rows(SOIL, None);
    for share in [20, 100] {
        let (dark, bright) = step_rows(SOIL, Some((GRASS, share)));
        eprintln!("grass {share}‰ left on soil steps: darkest row {dark:.3}, brightest {bright:.3} (bare soil {bare_dark:.3}, {bare_bright:.3})");
        assert!(bright < 0.12, "no pale line at each step: brightest row {bright:.3} over the median");
        assert!(dark < 0.15, "nor a dark one: {dark:.3}");
    }
}

/// Mean luminance of the middle of a 32 × 32 patch of turf on soil, its
/// ground `fall`ing one cell every 6 along +x (−1: rising; 0: flat), all
/// lit alike, so only the drawing's slope shading differs.
fn slope_brightness(fall: i32) -> f64 {
    use fv_core::cell::Cell;
    use fv_core::substance::{GRASS, SOIL};
    use fv_core::units::celsius;
    use fv_core::world::World;
    let t = celsius(15);
    let mut w = World::new(32, 32, 20, 3, t);
    let subs = w.subs.clone();
    let (soil, grass) = (Cell::solid_of(SOIL, 1000, 150, t, &subs), Cell::solid_of(GRASS, 1000, 400, t, &subs));
    for y in 0..32 { for x in 0..32 {
        let h = (8 - fall * (x as i32 - 16) / 6) as usize;
        for z in 0..h { w.set(x, y, z, soil) }
        w.set(x, y, h, grass);
    } }
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut view = Viewer::new().view(&sim.world, &sim.light);
    sim.step();
    for c in &mut view.cells { c.light = [100.0; 3] }
    let (pw, ph) = (160u32, 100u32);
    let mut r = Renderer::new_headless(pw, ph).expect("a GPU adapter (try lavapipe, see the file header)");
    r.exposure.fixed = Some(300.0);
    let px = r.render(&view, &Camera { centre: [16, 16, 8], scale: 1 });
    let region: Vec<[u8; 4]> = (ph / 2 - 15..ph / 2 + 15).flat_map(|y| (pw / 2 - 30..pw / 2 + 30).map(move |x| (y, x))).map(|(y, x)| { let i = ((y * pw + x) * 4) as usize; [px[i], px[i + 1], px[i + 2], px[i + 3]] }).collect();
    mean_lum(&region)
}

#[test]
fn gentle_slopes_shade_by_facing_and_flat_ground_does_not() {
    // Natural ground's tops are shaded by their slope (view only): ground
    // falling toward the view's light (−x, mostly: the screen's left) a little
    // brighter, falling away a little darker; a modest, bounded difference.
    let (toward, flat, away) = (slope_brightness(-1), slope_brightness(0), slope_brightness(1));
    eprintln!("slope brightness: toward {toward:.1}, flat {flat:.1}, away {away:.1}");
    let ratio = toward / away;
    assert!(ratio > 1.1 && ratio < 1.45, "toward ÷ away {ratio:.3}");
    assert!(toward > flat && flat > away);
    assert!(toward / flat < 1.2 && flat / away < 1.25, "each side within bounds");
}

#[test]
fn an_eye_adapted_to_the_night_keeps_the_ponds_rules() {
    // With the eye adapting to the night, the pond still shows darker than
    // the moonlit grass, and a moonless pond no brighter than its grass.
    let (pond, field) = pond_pixels_adapting(&pond_views(Sky::moon(), false), Sky::moon(), Sky::moon(), true);
    eprintln!("adapted: moonlit pond {:.1}, grass {:.1}", mean_lum(&pond), mean_lum(&field));
    assert!(mean_lum(&pond) < 0.9 * mean_lum(&field), "a moonlit pond darker than its grass: {:.1} against {:.1}", mean_lum(&pond), mean_lum(&field));
    let (pond, field) = pond_pixels_adapting(&pond_views(Sky::NIGHT, false), Sky::NIGHT, Sky::NIGHT, true);
    eprintln!("adapted: moonless pond {:.1}, grass {:.1}", mean_lum(&pond), mean_lum(&field));
    assert!(mean_lum(&pond) <= mean_lum(&field), "a moonless pond no brighter than its grass: {:.1} against {:.1}", mean_lum(&pond), mean_lum(&field));
}

/// A crown 3.4 m deep of leaves as sparse as a grown tree's (230 ‰ of a
/// full cell, WO25's oaks and birches) on five stems in a grass field, under
/// the midday sun of `sun_dir`. Returns the light the view gives, green
/// band, averaged over a few ticks: the crown's top cells, its cells under
/// 3 m of leaves, and the open grass tops.
fn crown_light(sun_dir: [i64; 3]) -> (f32, f32, f32) {
    use fv_core::cell::Cell;
    use fv_core::substance::{GRASS, LEAVES, SOIL, WOOD};
    use fv_core::units::celsius;
    use fv_core::view::{cell_view, POROUS};
    use fv_core::world::World;
    let t = celsius(18);
    let (n, nz) = (28, 46);
    let mut w = World::new(n, n, nz, 1, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 900, t, &subs);
    let leaves = Cell::solid_of(LEAVES, 230, 1400, t, &subs);
    let wood = Cell::solid_of(WOOD, 1000, 600, t, &subs);
    for y in 0..n { for x in 0..n { for z in 0..3 { w.set(x, y, z, soil) } w.set(x, y, 3, grass) } }
    for z in 0..10 { for (x, y) in [(9, 9), (18, 9), (9, 18), (18, 18), (14, 14)] { w.set(x, y, z, wood) } }
    for z in 10..44 { for y in 8..20 { for x in 8..20 { w.set(x, y, z, leaves) } } }
    // (The stem rooted in the soil: the crown stays up.)
    fv_core::scene::bond_all(&mut w, |a, b| fv_core::scene::natural_bonds(a, b) || (a.min(b), a.max(b)) == (SOIL.min(WOOD), SOIL.max(WOOD)));
    let sky = Sky { sun_w_m2: 700, sun_dir, sky_w_m2: 90, ..Sky::NIGHT };
    let mut sim = Sim::new(w, sky);
    let (mut top, mut deep, mut open) = ((0.0, 0), (0.0, 0), (0.0, 0));
    for _ in 0..3 {
        sim.step();
        let w = &sim.world;
        let at = |x: usize, y: usize, z: usize| cell_view(w, &sim.light, w.idx(x, y, z));
        for y in 11..17 { for x in 11..17 {
            let (c, d) = (at(x, y, 43), at(x, y, 13));
            assert_eq!((c.kind, d.kind), (POROUS, POROUS));
            top.0 += c.light[1]; top.1 += 1;
            deep.0 += d.light[1]; deep.1 += 1;
        } }
        // Grass well away from the crown and its shadow.
        for y in 0..4 { for x in 0..4 { open.0 += at(x, y, 3).light[1]; open.1 += 1 } }
    }
    let m = |s: (f32, usize)| s.0 / s.1 as f32;
    (m(top), m(deep), m(open))
}

#[test]
fn a_sunlit_crown_top_is_lit_as_the_grass_and_its_inside_darker() {
    // WO32: a summer crown drew near black. The sim records, for a cell
    // light passes into, only what its leaves caught (a sparse crown a
    // tenth of what crosses it), so its top read a quarter of the grass's.
    // The view now gives a porous cell the light arriving at it, as a
    // solid's. Leaves and grass have similar albedos (green 0.12, 0.18),
    // so lit alike they draw alike.
    let (top, deep, open) = crown_light([0, 0, -65_536]);
    eprintln!("overhead sun, green W/m²: crown top {top:.2}, under 3 m of leaves {deep:.2}, open grass {open:.2}");
    assert!(top > 0.0 && open > 0.0);
    assert!((top / open - 1.0).abs() < 0.3, "a sunlit crown top within 30 % of open grass: {top:.2} against {open:.2}");
    assert!(deep < 0.5 * top, "under 3 m of leaves clearly darker: {deep:.2} against the top's {top:.2}");
}

/// A bare winter crown (twigs at 40 ‰ of a full cell, as WO25's grown oaks
/// hold: whole, not burnt) draws as a see-through dither: a 1 m ball of
/// them leaves nearly half its screen box (corners included) and a fifth
/// of its own outline showing the sky and ground behind. A crown of full
/// leaves hides its outline, and so does a grown tree's sparse leaf crown
/// with its plant look (`Leafy`: thinned by its fill, here full).
#[test]
fn a_bare_crown_shows_what_is_behind_it() {
    use fv_core::cell::Cell;
    use fv_core::substance::{KINDLING, LEAVES, STONE};
    use fv_core::units::celsius;
    use fv_core::view::POROUS;
    use fv_core::world::World;
    use fv_draw::{Leafy, Living};
    let (n, nz) = (24, 22);
    let lit = [60.0, 58.0, 52.0];
    // A stone slab, and a ball of `crown` 1 m across (as a young grown
    // oak's) floating over it (not stepped:
    // the view is taken as it stands, lit evenly).
    let scene = |crown: Option<(u8, i64)>| {
        let t = celsius(6);
        let mut w = World::new(n, n, nz, 1, t);
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
        for y in 0..n { for x in 0..n { w.set(x, y, 0, stone) } }
        let mut held = Vec::new();
        if let Some((sub, permille)) = crown {
            let c = Cell::solid_of(sub, permille, 400, t, &subs);
            assert!(!c.opaque(&subs), "{sub} at {permille} ‰ is porous");
            for z in 0..nz { for y in 0..n { for x in 0..n {
                let d = [x as f64 - 11.5, y as f64 - 11.5, z as f64 - 13.0];
                if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= 25.0 { w.set(x, y, z, c); held.push([x as i32, y as i32, z as i32]) }
            } } }
        }
        let sim = Sim::new(w, Sky::NIGHT);
        let mut view = Viewer::new().view(&sim.world, &sim.light);
        for c in view.cells.iter_mut() { c.light = lit }
        if crown.is_some() { assert!(view.cells.iter().any(|c| c.kind == POROUS)) }
        (view, held)
    };
    let mut r = Renderer::new_headless(96, 96).expect("a GPU adapter (try lavapipe, see the file header)");
    r.exposure.fixed = Some(60.0);
    let camera = Camera { centre: [12, 12, 8], scale: 1 };
    let mut draw = |crown: Option<(u8, i64)>, plant: bool| {
        let (view, held) = scene(crown);
        let foliage = if plant { held.iter().map(|&at| Leafy { at, hue: 48, stress: 0, fill: 255, litter: 0 }).collect() } else { Vec::new() };
        r.set_living(Living { foliage, ..Living::default() });
        r.render(&view, &camera)
    };
    let empty = draw(None, false);
    let full = draw(Some((LEAVES, 1000)), false);
    let px = |img: &[u8], i: usize| [img[4 * i], img[4 * i + 1], img[4 * i + 2]];
    // The crown's screen box: where full leaves change the picture.
    let w = 96usize;
    let changed: Vec<usize> = (0..empty.len() / 4).filter(|&i| px(&empty, i) != px(&full, i)).collect();
    let (x0, x1) = (changed.iter().map(|i| i % w).min().unwrap(), changed.iter().map(|i| i % w).max().unwrap());
    let (y0, y1) = (changed.iter().map(|i| i / w).min().unwrap(), changed.iter().map(|i| i / w).max().unwrap());
    let boxed: Vec<usize> = (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| y * w + x)).collect();
    assert!(boxed.len() > 300, "crown box {}×{}", x1 - x0 + 1, y1 - y0 + 1);
    let behind = |img: &[u8]| boxed.iter().filter(|&&i| px(img, i) == px(&empty, i)).count() as f32 / boxed.len() as f32;
    // And of the crown itself (where full leaves hide what's behind).
    let through = |img: &[u8]| changed.iter().filter(|&&i| px(img, i) == px(&empty, i)).count() as f32 / changed.len() as f32;
    let bare = draw(Some((KINDLING, 40)), false);
    let leafy = draw(Some((LEAVES, 275)), true);
    let (b, f, l) = (behind(&bare), behind(&full), behind(&leafy));
    let (bt, lt) = (through(&bare), through(&leafy));
    eprintln!("share of the crown's box showing what's behind: bare twigs {b:.2}, full leaves {f:.2}, grown leaves with their look {l:.2}; of the crown itself: bare {bt:.2}, grown leaves {lt:.2}");
    assert!(b >= 0.45 && b > f + 0.15, "a bare crown hides too much: {b:.2} of its box shows through (full leaves {f:.2})");
    assert!(bt >= 0.2, "a bare crown hides too much of what's behind it: {bt:.2}");
    assert!(f < 0.35, "full leaves show through: {f:.2}");
    assert!(lt < 0.05, "a grown leaf crown with its fill full shows through: {lt:.2}");
}

/// CIE L*a*b* (D65) of an 8-bit sRGB colour.
fn lab(c: [f64; 3]) -> [f64; 3] {
    let lin = c.map(|v| { let v = v / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } });
    let xyz = [
        (0.4124 * lin[0] + 0.3576 * lin[1] + 0.1805 * lin[2]) / 0.95047,
        0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2],
        (0.0193 * lin[0] + 0.1192 * lin[1] + 0.9505 * lin[2]) / 1.08883,
    ];
    let f = xyz.map(|t| if t > 216.0 / 24389.0 { t.cbrt() } else { (24389.0 / 27.0 * t + 16.0) / 116.0 });
    [116.0 * f[1] - 16.0, 500.0 * (f[0] - f[1]), 200.0 * (f[1] - f[2])]
}

/// A bare winter crown (WO25's grown oaks: twigs of kindling at 20 to 40 ‰
/// of a full cell, held to their trunk) over turf, under the 21 Dec noon sun
/// (15° up, from −y) and sky, lit by the simulation. The view, the
/// renderer's exposure, and the crown's cells, trunk excluded.
fn winter_crown() -> (Sim, fv_core::view::View, Vec<usize>) {
    use fv_core::cell::Cell;
    use fv_core::substance::{GRASS, KINDLING, SOIL, WOOD};
    use fv_core::units::celsius;
    use fv_core::world::World;
    let t = celsius(6);
    let (n, nz) = (32, 28);
    let mut w = World::new(n, n, nz, 1, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, 436, 477, t, &subs);
    let wood = Cell::solid_of(WOOD, 1000, 600, t, &subs);
    // Twigs at 40 ‰ near the middle, the thinnest (22 ‰, which the light
    // all but never meets: see `fv_core::view::light_unseen`) outside.
    let (twigs, tips) = (Cell::solid_of(KINDLING, 40, 400, t, &subs), Cell::solid_of(KINDLING, 22, 400, t, &subs));
    assert!(!fv_core::view::unseen_by_light(&twigs, &subs) && fv_core::view::unseen_by_light(&tips, &subs));
    for y in 0..n { for x in 0..n { for z in 0..3 { w.set(x, y, z, soil) } w.set(x, y, 3, grass) } }
    for z in 0..16 { w.set(12, 10, z, wood) }
    let mut crown = Vec::new();
    for z in 10..nz { for y in 0..n { for x in 0..n {
        let d = [x as f64 - 12.0, y as f64 - 10.0, z as f64 - 17.0];
        let r2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
        if r2 <= 36.0 && w.get(x, y, z).substance == fv_core::substance::NONE { w.set(x, y, z, if r2 <= 12.0 { twigs } else { tips }); crown.push((z * n + y) * n + x) }
    } } }
    // Twigs held to each other and the trunk, as a grown tree's are.
    let held = |a: u8, b: u8| matches!((a, b), (KINDLING, KINDLING) | (KINDLING, WOOD) | (WOOD, KINDLING));
    fv_core::scene::bond_all(&mut w, |a, b| fv_core::scene::natural_bonds(a, b) || held(a, b) || (a.min(b), a.max(b)) == (SOIL.min(WOOD), SOIL.max(WOOD)));
    let e = 15f64.to_radians();
    let q = |v: f64| (v * 65_536.0) as i64;
    let mut sim = Sim::new(w, Sky { sun_w_m2: 230, sun_dir: [0, q(e.cos()), -q(e.sin())], sky_w_m2: 40, ..Sky::NIGHT });
    let mut viewer = Viewer::new();
    let mut view = viewer.view_sim(&sim);
    for _ in 0..6 { sim.step(); view = viewer.view_sim(&sim) }
    assert!(view.bodies.is_empty(), "the crown hangs together");
    (sim, view, crown)
}

/// WO28: a bare crown drew as a near-black navy block. Its thinnest twigs
/// record no light at all (the simulation's light all but never meets
/// them), the rest were lit by as little as a third of the light arriving
/// (the view took every tuft to catch at least 5 %), and every gap where
/// the sky showed between them took the outline's dark.
/// Now the crown draws as the twigs' own bark colour in the light they
/// get: the mean colour of everything the crown changes in the picture
/// within ΔE (CIE76) 12 of the mean of its twig pixels alone (the pixels
/// that follow the twigs' light), and warm (red over blue) like bark. Its
/// sunlit twigs are lit at least 40 % as well as the open turf.
#[test]
fn a_bare_crown_draws_as_bark_in_the_light_it_gets() {
    use fv_core::view::{AIR, POROUS};
    let (sim, view, crown) = winter_crown();
    let (nx, ny) = (view.nx, view.ny);
    // Its twigs facing the sun (the crown's −y half, top half) against open turf.
    let green = |i: usize| view.cells[i].light[1];
    let sunny: Vec<usize> = crown.iter().copied().filter(|&i| view.cells[i].kind == POROUS && i / nx % ny < 10 && i / (nx * ny) >= 17).collect();
    let twig = sunny.iter().map(|&i| green(i)).sum::<f32>() / sunny.len() as f32;
    let turf = (0..4).flat_map(|y| (24..28).map(move |x| (3 * ny + y) * nx + x)).map(green).sum::<f32>() / 16.0;
    eprintln!("21 Dec noon, green W/m²: sunlit twigs {twig:.2}, open turf {turf:.2}");
    assert!(twig > 0.4 * turf, "sunlit twigs lit {twig:.2} against open turf {turf:.2}");
    // The picture as drawn, with no crown, and with the twigs twice as lit.
    let (pw, ph) = (160u32, 140u32);
    let mut r = Renderer::new_headless(pw, ph).expect("a GPU adapter (try lavapipe, see the file header)");
    r.set_sky(&sim.sky);
    let camera = Camera { centre: [14, 14, 12], scale: 1 };
    r.render(&view, &camera);
    r.exposure.fixed = Some(r.stats.exposure);
    let drawn = r.render(&view, &camera);
    let mut bare = dup(&view);
    for &i in &crown { bare.cells[i].kind = AIR; bare.cells[i].substance = fv_core::substance::NONE }
    let without = r.render(&bare, &camera);
    let mut brighter = dup(&view);
    for &i in &crown { brighter.cells[i].light = brighter.cells[i].light.map(|l| l * 2.0) }
    let lit2 = r.render(&brighter, &camera);
    let px = |img: &[u8], i: usize| [img[4 * i] as f64, img[4 * i + 1] as f64, img[4 * i + 2] as f64];
    let all = 0..(pw * ph) as usize;
    let crown_px: Vec<usize> = all.clone().filter(|&i| px(&drawn, i) != px(&without, i)).collect();
    let twig_px: Vec<usize> = all.filter(|&i| px(&drawn, i) != px(&lit2, i)).collect();
    assert!(twig_px.len() > 100, "twig pixels: {}", twig_px.len());
    let mean = |set: &[usize]| { let s = set.iter().fold([0.0; 3], |a, &i| { let p = px(&drawn, i); [a[0] + p[0], a[1] + p[1], a[2] + p[2]] }); s.map(|v| v / set.len() as f64) };
    let (c, t) = (mean(&crown_px), mean(&twig_px));
    let (lc, lt) = (lab(c), lab(t));
    let de = ((lc[0] - lt[0]).powi(2) + (lc[1] - lt[1]).powi(2) + (lc[2] - lt[2]).powi(2)).sqrt();
    eprintln!("bare crown: {} pixels, mean sRGB {c:.0?}; its twigs' {} pixels {t:.0?}; ΔE {de:.1}", crown_px.len(), twig_px.len());
    assert!(de < 12.0, "the crown draws {c:.0?}, its twigs {t:.0?}: ΔE {de:.1}");
    assert!(c[0] > c[2] && t[0] > t[2], "bark is warm, not navy: crown {c:.0?}, twigs {t:.0?}");
}

/// The turf in a bare crown's shadow draws as a little darker turf: no
/// warmer, by red − blue, than the sunlit turf beside it (each the pixels
/// that follow those cells' light).
#[test]
fn the_ground_under_a_bare_crown_is_darker_turf() {
    let (sim, view, _) = winter_crown();
    let (nx, ny) = (view.nx, view.ny);
    let top = |x: usize, y: usize| (3 * ny + y) * nx + x;
    let open = view.cells[top(26, 2)].light[1];
    let (mut shade, mut sun) = (Vec::new(), Vec::new());
    for y in 0..ny { for x in 0..nx {
        let l = view.cells[top(x, y)].light[1];
        if l < 0.7 * open && y > 10 { shade.push(top(x, y)) } else if l > 0.95 * open && x > 20 { sun.push(top(x, y)) }
    } }
    assert!(shade.len() > 10 && sun.len() > 10, "shaded turf {}, sunlit {}", shade.len(), sun.len());
    let (pw, ph) = (160u32, 140u32);
    let mut r = Renderer::new_headless(pw, ph).expect("a GPU adapter (try lavapipe, see the file header)");
    r.set_sky(&sim.sky);
    let camera = Camera { centre: [14, 14, 12], scale: 1 };
    r.render(&view, &camera);
    r.exposure.fixed = Some(r.stats.exposure);
    let drawn = r.render(&view, &camera);
    let px = |img: &[u8], i: usize| [img[4 * i] as f64, img[4 * i + 1] as f64, img[4 * i + 2] as f64];
    // The pixels of a set of cells: those that change when they're lit more.
    let pixels_of = |r: &mut Renderer, cells: &[usize]| {
        let mut v = dup(&view);
        for &i in cells { v.cells[i].light = v.cells[i].light.map(|l| l * 1.5) }
        let img = r.render(&v, &camera);
        (0..(pw * ph) as usize).filter(|&i| px(&img, i) != px(&drawn, i)).collect::<Vec<_>>()
    };
    let (sp, lp) = (pixels_of(&mut r, &shade), pixels_of(&mut r, &sun));
    let stat = |set: &[usize]| { let n = set.len() as f64; (set.iter().map(|&i| { let p = px(&drawn, i); p[0] - p[2] }).sum::<f64>() / n, set.iter().map(|&i| { let p = px(&drawn, i); 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2] }).sum::<f64>() / n) };
    let ((sw, sl), (lw, ll)) = (stat(&sp), stat(&lp));
    eprintln!("turf in the crown's shadow: {} pixels, red − blue {sw:.1}, luminance {sl:.1}; sunlit: {} pixels, {lw:.1}, {ll:.1}", sp.len(), lp.len());
    assert!(sp.len() > 50 && lp.len() > 50);
    assert!(sw <= lw, "shaded turf warmer than sunlit: red − blue {sw:.1} against {lw:.1}");
    assert!(sl < ll, "shaded turf darker: {sl:.1} against {ll:.1}");
}

/// A flat 32 × 32 meadow of turf on soil in the afternoon sun, its grass as plants (`hue`, `stress`, `fill`,
/// see `fv_draw::Leafy`), drawn at native scale with a fixed exposure; the
/// middle of it as (mean luminance step between neighbouring pixels, sRGB
/// 0–255; mean saturation, HSV 0–1; mean luminance).
fn meadow_patch(look: Option<(u8, u8, u8)>) -> (f64, f64, f64) {
    let (px, pw, ph) = meadow_pixels(look);
    let at = |x: u32, y: u32| { let i = ((y * pw + x) * 4) as usize; [px[i] as f64, px[i + 1] as f64, px[i + 2] as f64] };
    let lum = |c: [f64; 3]| c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722;
    let (mut step, mut sat, mut l, mut n) = (0.0, 0.0, 0.0, 0.0);
    for y in ph / 2 - 15..ph / 2 + 15 { for x in pw / 2 - 30..pw / 2 + 30 {
        let c = at(x, y);
        let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        step += ((lum(c) - lum(at(x + 1, y))).abs() + (lum(c) - lum(at(x, y + 1))).abs()) / 2.0;
        sat += if hi > 0.0 { (hi - lo) / hi } else { 0.0 };
        l += lum(c);
        n += 1.0;
    } }
    (step / n, sat / n, l / n)
}

/// The meadow of `meadow_patch`, drawn: its RGBA pixels, width, height.
fn meadow_pixels(look: Option<(u8, u8, u8)>) -> (Vec<u8>, u32, u32) {
    use fv_core::cell::Cell;
    use fv_core::substance::{GRASS, SOIL};
    use fv_core::units::celsius;
    use fv_core::world::World;
    use fv_draw::{Leafy, Living};
    let t = celsius(8);
    let mut w = World::new(32, 32, 12, 3, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    for y in 0..32 { for x in 0..32 {
        for z in 0..5 { w.set(x, y, z, soil) }
        w.set(x, y, 5, Cell::solid_of(GRASS, 1000, 400, t, &subs));
    } }
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut viewer = Viewer::new();
    for _ in 0..6 { sim.step(); viewer.view(&sim.world, &sim.light); }
    let view = viewer.view(&sim.world, &sim.light);
    let (pw, ph) = (160u32, 100u32);
    let mut r = Renderer::new_headless(pw, ph).expect("a GPU adapter (try lavapipe, see the file header)");
    r.exposure.fixed = Some(300.0);
    if let Some((hue, stress, fill)) = look {
        let foliage = (0..32).flat_map(|x| (0..32).map(move |y| Leafy { at: [x, y, 5], hue, stress, fill, litter: 0 })).collect();
        r.set_living(Living { foliage, ..Living::default() });
    }
    let px = r.render(&view, &Camera { centre: [16, 16, 5], scale: 1 });
    (px, pw, ph)
}

#[test]
fn a_late_march_meadow_draws_as_calm_straw_and_summer_stays_green() {
    // Last year's dead grass, thinned over the winter (fill 110 of 255, dry
    // and a little live: hue 240), on dark soil: a calm, dull buff field,
    // not a saturated yellow-on-black-brown checker at pixel scale (each
    // thinned blade's gap showing the soil: before, steps 15.8 between
    // neighbouring pixels and saturation 0.54). Summer turf stays green
    // and lively.
    let (step, sat, lum) = meadow_patch(Some((240, 160, 110)));
    eprintln!("late March straw on soil: step {step:.2}, saturation {sat:.3}, luminance {lum:.1}");
    assert!(step < 10.0, "neighbouring pixels differ by {step:.2} on average: a noisy checker");
    assert!(step / lum < 0.16, "contrast {:.3} of its brightness", step / lum);
    assert!(sat < 0.45, "saturation {sat:.3}: yellow, not dull straw");
    let (step, sat, lum) = meadow_patch(Some((48, 0, 255)));
    let (_, plain_sat, plain_lum) = meadow_patch(None);
    eprintln!("summer turf: step {step:.2}, saturation {sat:.3}, luminance {lum:.1} (no plant looks: {plain_sat:.3}, {plain_lum:.1})");
    assert!(sat > 0.6 && (sat - plain_sat).abs() < 0.03, "summer grass stays green: saturation {sat:.3}");
    assert!(step > 4.0, "and lively: step {step:.2}");
    // Straw still partly alive (hue 200): new shoots among it, a muted
    // green in small tufts of a few pixels, not single bright specks.
    let (px, pw, ph) = meadow_pixels(Some((200, 60, 110)));
    let green = |x: u32, y: u32| { let i = ((y * pw + x) * 4) as usize; let (r, g, b) = (px[i] as f64, px[i + 1] as f64, px[i + 2] as f64); g > r * 1.05 && g > b * 1.3 };
    let (mut shoots, mut tufted, mut n) = (0, 0, 0);
    for y in ph / 2 - 15..ph / 2 + 15 { for x in pw / 2 - 30..pw / 2 + 30 {
        n += 1;
        if !green(x, y) { continue }
        shoots += 1;
        if green(x - 1, y) || green(x + 1, y) || green(x, y - 1) || green(x, y + 1) { tufted += 1 }
    } }
    let share = shoots as f64 / n as f64;
    let clustered = tufted as f64 / shoots.max(1) as f64;
    eprintln!("part-live straw: shoots on {share:.3} of pixels, {clustered:.2} of them beside another");
    assert!(share > 0.01, "no new shoots: {share:.3} of pixels");
    assert!(clustered > 0.7, "shoots are single specks: only {clustered:.2} beside another");
}

/// Still water's glints (WO28, the lead's pool note of 27 Dec 2026: the
/// owner took the pool for an oddly shining rock, its white dots jumping to
/// new places all at once each second). Drawn tick after tick at dawn, the
/// sun 6° up, a pond's glints come and go a few at a time, each brightening
/// and fading over several frames rather than in one, the water's average
/// brightness steady; the pattern does move; and it belongs to the water,
/// not the screen: moved with the camera, the same water shows the same.
#[test]
fn a_ponds_glints_fade_in_their_own_time_without_shimmer() {
    let up = 6f64.to_radians();
    let sky = Sky { sun_w_m2: (1000.0 * up.sin().powf(0.6)) as i64, sun_dir: [0.6 * up.cos(), 0.8 * up.cos(), -up.sin()].map(|v| (v * 65_536.0) as i64), sky_w_m2: (60.0 * up.sin().sqrt()) as i64, ..Sky::NIGHT };
    let (mut wet, dry) = pond_views(sky, false);
    let (w, h, scale) = (240u32, 128u32, 2u32);
    let mut r = Renderer::new_headless(w, h).expect("a GPU adapter (try lavapipe, see the file header)");
    r.exposure.sky_w_m2 = Some((sky.sun_w_m2 + sky.sky_w_m2) as f32);
    r.sky_light_w_m2 = Some(sky.sky_w_m2 as f32);
    r.set_sky(&sky);
    let camera = Camera { centre: [16, 16, 5], scale };
    // (Late in a long run, a year and more: the glints keep their time.)
    let t0 = 400_000_000u64;
    // (Drawn a few times first, so the exposure settles.)
    let mut dry_px = Vec::new();
    for _ in 0..8 { dry_px = r.render(&dry, &camera); r.render(&wet, &camera); }
    let lum = |p: &[u8]| 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64;
    // (5 s: every glint's period, 3–5 s, comes round once whole.)
    let frames: Vec<Vec<u8>> = (0..100).map(|f| { wet.tick = t0 + f; r.render(&wet, &camera) }).collect();
    let water: Vec<usize> = (0..(w * h) as usize).filter(|&i| frames[0][4 * i..4 * i + 3] != dry_px[4 * i..4 * i + 3]).collect();
    assert!(water.len() > 200, "the pond shows: {} pixels", water.len());
    // Each water pixel's range over the clip: a glint's full swing.
    let range: Vec<f64> = water.iter().map(|&i| { let l: Vec<f64> = frames.iter().map(|f| lum(&f[4 * i..4 * i + 3])).collect(); l.iter().cloned().fold(f64::MIN, f64::max) - l.iter().cloned().fold(f64::MAX, f64::min) }).collect();
    let moving = range.iter().filter(|&&r| r > 0.0).count();
    let means: Vec<f64> = frames.iter().map(|f| water.iter().map(|&i| lum(&f[4 * i..4 * i + 3])).sum::<f64>() / water.len() as f64).collect();
    let avg = means.iter().sum::<f64>() / means.len() as f64;
    let (mut most_changed, mut worst_jump) = (0usize, 0.0f64);
    for pair in frames.windows(2) {
        let mut changed = 0;
        for (k, &i) in water.iter().enumerate() {
            let d = (lum(&pair[1][4 * i..4 * i + 3]) - lum(&pair[0][4 * i..4 * i + 3])).abs();
            if d > 0.0 { changed += 1 }
            // (A glint goes from nothing to its brightest in six steps:
            // never more than half its swing at once, two levels spare.)
            if d > 0.5 * range[k] + 2.0 { worst_jump = worst_jump.max(d - 0.5 * range[k]) }
        }
        most_changed = most_changed.max(changed);
    }
    let swing = means.iter().map(|m| (m / avg - 1.0).abs()).fold(0.0, f64::max);
    eprintln!("pond glints at dawn: {} water pixels, {moving} change over 5 s, at most {most_changed} in a frame; mean {avg:.1}, ±{:.1} %", water.len(), 100.0 * swing);
    assert!(moving * 100 > water.len() * 3, "the glints move: {moving} of {} pixels change in 5 s", water.len());
    // (Under one in twelve of the water's pixels in any frame: the old
    // glints all moved at once, a quarter of the water every second.)
    assert!(most_changed * 100 <= water.len() * 8, "a few at a time, not all at once: {most_changed} of {} in one frame", water.len());
    assert_eq!(worst_jump, 0.0, "a glint brightens over several frames, not in one");
    // (This pond is 145 art pixels, a dozen or so glint sites: a few per
    // cent, as one comes and another goes.)
    assert!(swing < 0.06, "the water's average brightness stays steady: ±{:.1} %", 100.0 * swing);
    // The same water seen from a camera a cell over (x + 1: the picture
    // moves 2 art pixels left and 1 up), at the same tick: the same glints.
    wet.tick = t0 + 30;
    let moved = r.render(&wet, &Camera { centre: [17, 16, 5], scale });
    let (mut same, mut both) = (0, 0);
    for &i in &water {
        let (x, y) = ((i as u32 % w) as i32 - 2 * scale as i32, (i as u32 / w) as i32 - scale as i32);
        if x < 0 || y < 0 { continue }
        let j = (y as u32 * w + x as u32) as usize;
        both += 1;
        if frames[30][4 * i..4 * i + 3] == moved[4 * j..4 * j + 3] { same += 1 }
    }
    eprintln!("moved with the camera: {same} of {both} water pixels the same");
    assert!(same * 100 >= both * 98, "the glints belong to the water, not the screen: {same} of {both} the same");
}

#[test]
fn a_pond_under_full_cloud_mirrors_a_grey_sky_not_a_blue_one() {
    // Still water mirrors the sky above it: blue under a clear afternoon,
    // greyer under full cloud. WO32's year film (8 Dec to 3 Jan) showed the
    // pond as blue under 83–98 % cloud as the clear sky's mirror: blue/red
    // 1.45 here, the film's pool [100, 114, 134]. The look's overcast sky
    // itself keeps a slate tint, which the water's ripples carry.
    let low = { let (c, s) = (15f64.to_radians().cos(), 15f64.to_radians().sin()); [0.6 * c, 0.8 * c, -s].map(|v| (v * 65_536.0) as i64) };
    // (A December midday, the sun 15° up, as the showcase's weather sends
    // it under 95 % cloud.)
    let overcast = Sky { sun_w_m2: 65, sun_dir: low, sky_w_m2: 98, clear: false, ..Sky::NIGHT };
    let blue = |px: &[[u8; 4]]| px.iter().map(|p| (p[2] as f64 + 1.0) / (p[0] as f64 + 1.0)).sum::<f64>() / px.len().max(1) as f64;
    let rgb = |px: &[[u8; 4]]| [0, 1, 2].map(|k| px.iter().map(|p| p[k] as f64).sum::<f64>() / px.len().max(1) as f64);
    let mut seen = Vec::new();
    for sky in [Sky::afternoon(), overcast] {
        let (pond, _) = pond_pixels(&pond_views(sky, false), sky, sky);
        eprintln!("sun {} W/m², sky {} W/m²: pond rgb {:.0?}, blue/red {:.2}", sky.sun_w_m2, sky.sky_w_m2, rgb(&pond), blue(&pond));
        assert!(pond.len() > 50, "the pond in view");
        seen.push(blue(&pond));
    }
    assert!(seen[0] > 1.5, "under a clear sky the pond reads blue: blue/red {:.2}", seen[0]);
    assert!(seen[1] < 1.38, "under full cloud greyer: blue/red {:.2} (the clear sky's blue mirrored: 1.45)", seen[1]);
}
