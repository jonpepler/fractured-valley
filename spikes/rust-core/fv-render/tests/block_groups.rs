//! Coarse blocks kept by group (`Renderer::set_block_group`, the browser
//! sandbox's valley bricks) draw exactly what the same blocks draw as one
//! versioned list, also after a group changes. Needs a GPU adapter
//! (VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json without one).

use fv_core::rad::Sky;
use fv_core::scene::valley;
use fv_core::sim::Sim;
use fv_core::view::{Block, View, ViewCell, Viewer, AIR, FACE_X, FACE_Y, FACE_Z};
use fv_render::{Camera, Renderer};

/// A small valley's view with its solid cells moved into blocks.
fn blocky() -> (View, Vec<Block>) {
    let v = valley(3, 24, 32, 120);
    let mut sim = Sim::new(v.world, Sky::afternoon());
    for _ in 0..4 { sim.step() }
    let mut view = Viewer::new().view(&sim.world, &sim.light);
    let (nx, ny) = (view.nx, view.ny);
    let mut blocks = Vec::new();
    for (i, c) in view.cells.iter_mut().enumerate() {
        if c.kind == AIR { continue }
        let at = [(i % nx) as i32 + view.at[0], (i / nx % ny) as i32 + view.at[1], (i / (nx * ny)) as i32 + view.at[2]];
        blocks.push(Block { at, size: 1, faces: FACE_X | FACE_Y | FACE_Z, cell: *c, tint: [1.0; 3] });
        *c = ViewCell { kind: AIR, ..ViewCell::default() };
    }
    (view, blocks)
}

#[test]
fn groups_draw_what_one_versioned_list_draws() {
    let (base, blocks) = blocky();
    assert!(blocks.len() > 500, "{} blocks", blocks.len());
    let cam = Camera { centre: [12, 12, 8], scale: 1 };
    let (mut a, mut b) = (Renderer::new_headless(160, 120).expect("a GPU adapter"), Renderer::new_headless(160, 120).expect("a GPU adapter"));
    // Groups of 37 blocks (several per chunk, chunks of 64 groups).
    let group = |k: usize| (k / 37) as u32;
    for (g, chunk) in blocks.chunks(37).enumerate() { b.set_block_group(g as u32, chunk.to_vec()) }
    let mut va = View { blocks: blocks.clone(), blocks_version: 1, ..clone(&base) };
    let vb = View { blocks: Vec::new(), blocks_version: 0, ..clone(&base) };
    let (pa, pb) = (a.render(&va, &cam), b.render(&vb, &cam));
    assert_eq!(a.stats.blocks, b.stats.blocks);
    assert!(pa == pb, "first frame differs");
    // One group goes, another changes colour (light): only those are resent.
    let gone = 3u32;
    let lit = 5u32;
    let mut after: Vec<Block> = Vec::new();
    for (k, bl) in blocks.iter().enumerate() {
        if group(k) == gone { continue }
        let mut bl = *bl;
        if group(k) == lit { bl.cell.light = [bl.cell.light[0] * 3.0, bl.cell.light[1], bl.cell.light[2] * 0.5] }
        after.push(bl);
    }
    b.set_block_group(gone, Vec::new());
    b.set_block_group(lit, after.iter().zip(blocks.iter().enumerate().filter(|(k, _)| group(*k) != gone)).filter(|(_, (k, _))| group(*k) == lit).map(|(bl, _)| *bl).collect());
    va.blocks = after;
    va.blocks_version = 2;
    let (pa, pb) = (a.render(&va, &cam), b.render(&vb, &cam));
    assert_eq!(a.stats.blocks, b.stats.blocks);
    assert!(pa == pb, "frame after a change differs");
}

#[test]
fn kept_groups_take_new_plant_looks() {
    // Groups of grass and leaf blocks are made again when the plant looks
    // change (a season passes), and draw what the same blocks drawn fresh
    // each frame do: before, after, and after the looks go again.
    use fv_core::substance::{GRASS, LEAVES};
    use fv_core::view::{ViewCell, ALL_FACES, POROUS, SOLID};
    use fv_draw::{Leafy, Living};
    let v = valley(3, 24, 32, 120);
    let mut sim = Sim::new(v.world, Sky::afternoon());
    sim.step();
    let mut view = Viewer::new().view(&sim.world, &sim.light);
    // (Offset, and blocks inside the view's box, so the list and the kept
    // groups are drawn as the same part of a larger world over the same
    // depth range.)
    view.at = [1, 1, 0];
    let (mut rows, mut dead) = (vec![Vec::new(); 6], Vec::new());
    for i in 0..6 { for j in 0..6 {
        let (kind, substance) = if (i + j) % 3 == 0 { (POROUS, LEAVES) } else { (SOLID, GRASS) };
        let at = [i * 4, j * 4, 8];
        let b = Block { at, size: 4, faces: ALL_FACES, cell: ViewCell { kind, substance, left: 255, light: [40.0 + i as f32, 42.0, 45.0 + j as f32], ..ViewCell::default() }, tint: [1.0; 3] };
        view.blocks.push(b);
        rows[j as usize].push(b);
        for x in 0..4 { for y in 0..4 { dead.push(Leafy { at: [at[0] + x, at[1] + y, at[2] + 3], hue: 255, stress: 200, fill: 120, litter: 0 }) } }
    }}
    let cam = Camera { centre: [12, 12, 10], scale: 1 };
    let (mut kept, mut fresh) = (Renderer::new_headless(200, 150).expect("a GPU adapter"), Renderer::new_headless(200, 150).expect("a GPU adapter"));
    // One group a row, spread over several chunks.
    for (j, row) in rows.into_iter().enumerate() { kept.set_block_group(j as u32 * 40, row) }
    let bare = View { blocks: Vec::new(), ..clone(&view) };
    let green = kept.render(&bare, &cam);
    let f0 = fresh.render(&view, &cam);
    assert!(green == f0, "first frame differs");
    for living in [Living { foliage: dead, ..Living::default() }, Living::default()] {
        kept.set_living(living.clone());
        fresh.set_living(living);
        let (k, f) = (kept.render(&bare, &cam), fresh.render(&view, &cam));
        assert_eq!(kept.stats.blocks + kept.stats.tufts, fresh.stats.blocks + fresh.stats.tufts);
        assert!(k == f, "kept groups missed the new plant looks");
    }
    let dead_frame = { kept.set_living(Living { foliage: vec![Leafy { at: [0, 0, 11], hue: 255, stress: 255, fill: 40, litter: 0 }], ..Living::default() }); kept.render(&bare, &cam) };
    assert!(dead_frame != green, "a group's plant look didn't show");
}

fn clone(v: &View) -> View {
    View { nx: v.nx, ny: v.ny, nz: v.nz, cells: v.cells.clone(), colours: v.colours.clone(), tick: v.tick, bodies: v.bodies.clone(), at: v.at, blocks: v.blocks.clone(), blocks_version: v.blocks_version, tint: v.tint, haze: v.haze.clone() }
}

/// Groups outside a whole box's view (`at` [0, 0, 0], no `View::blocks`):
/// the view is still part of a larger world, and the groups' depth keys
/// widen the range, as the same blocks in `View::blocks` do.
#[test]
fn groups_beyond_a_box_draw_what_the_list_draws() {
    let (base, blocks) = blocky();
    assert_eq!(base.at, [0; 3]);
    // The blocks moved beside the (now empty of solids) box and above it,
    // so their depth keys run past its own.
    let shift = [base.nx as i32, 2, 3];
    let moved: Vec<Block> = blocks.iter().map(|b| Block { at: [b.at[0] + shift[0], b.at[1] + shift[1], b.at[2] + shift[2]], ..*b }).collect();
    // The box keeps a little ground of its own, so it has light to smooth.
    let mut own = clone(&base);
    for b in blocks.iter().filter(|b| b.at[2] <= 1) {
        let a = own.at;
        let k = (((b.at[2] - a[2]) as usize * own.ny + (b.at[1] - a[1]) as usize) * own.nx) + (b.at[0] - a[0]) as usize;
        own.cells[k] = b.cell;
    }
    let cam = Camera { centre: [base.nx as i32, 12, 8], scale: 1 };
    let (mut a, mut b) = (Renderer::new_headless(200, 140).expect("a GPU adapter"), Renderer::new_headless(200, 140).expect("a GPU adapter"));
    for (g, chunk) in moved.chunks(53).enumerate() { b.set_block_group(g as u32, chunk.to_vec()) }
    let va = View { blocks: moved.clone(), blocks_version: 1, ..clone(&own) };
    let vb = View { blocks: Vec::new(), blocks_version: 0, ..clone(&own) };
    for k in 0..2 {
        let (pa, pb) = (a.render(&va, &cam), b.render(&vb, &cam));
        assert_eq!((a.stats.blocks, a.stats.tufts), (b.stats.blocks, b.stats.tufts), "frame {k}");
        let differ = pa.chunks(4).zip(pb.chunks(4)).filter(|(x, y)| x != y).count();
        assert_eq!(differ, 0, "frame {k}: {differ} pixels differ");
    }
}

/// A person on ground kept as block groups, with no dense cells under them
/// (as the game draws its whole valley: WO28, 28 Dec, the villager drawn
/// pure black by moonlight and at dusk), takes the light of the block they
/// stand on, as they would from the same ground drawn as cells: not black.
#[test]
fn a_person_on_kept_blocks_is_lit_by_the_ground_they_stand_on() {
    let (base, blocks) = blocky();
    // A slab of soil 24 × 24 cells, its top at z 4, under the moon's light
    // (as the sim gives a moonlit top, W/m² by band).
    let soil = blocks.iter().find(|b| b.cell.substance == fv_core::substance::SOIL).expect("soil").cell;
    let light = [0.004, 0.005, 0.007];
    let (n, nz) = (24usize, 12usize);
    let slab: Vec<Block> = (0..n * n).flat_map(|i| (0..4).map(move |z| (i, z))).map(|(i, z)| Block { at: [(i % n) as i32, (i / n) as i32, z], size: 1, faces: if z == 3 { FACE_X | FACE_Y | FACE_Z } else { FACE_X | FACE_Y }, cell: ViewCell { light, ..soil }, tint: [1.0; 3] }).collect();
    let empty = View { nx: n, ny: n, nz, cells: vec![ViewCell { kind: AIR, ..ViewCell::default() }; n * n * nz], at: [0; 3], blocks: Vec::new(), blocks_version: 0, ..clone(&base) };
    let mut dense = clone(&empty);
    for b in &slab { dense.cells[(b.at[2] as usize * n + b.at[1] as usize) * n + b.at[0] as usize] = b.cell }
    let k = 100.0 / fv_core::substance::CELL_MM as f32;
    let living = || fv_draw::Living { figures: vec![fv_draw::standin::stand(1, [12.5 / k, 12.5 / k, 4.0 / k], 0.0, 0.0, fv_draw::standin::person_colours(4)).scaled(k)], ..Default::default() };
    let cam = Camera { centre: [12, 12, 4], scale: 2 };
    let figure_luma = |r: &mut Renderer, v: &View, name: &str| {
        r.set_sky(&Sky::moon());
        r.exposure.fixed = Some(0.01);
        let bare = r.render(v, &cam);
        r.set_living(living());
        let px = r.render(v, &cam);
        if let Ok(d) = std::env::var("FV_DUMP") { std::fs::write(format!("{d}/{name}.rgba"), &px).unwrap() }
        let lit: Vec<f64> = bare.chunks(4).zip(px.chunks(4)).filter(|(a, b)| a != b).map(|(_, b)| 0.2126 * b[0] as f64 + 0.7152 * b[1] as f64 + 0.0722 * b[2] as f64).collect();
        assert!(lit.len() > 20, "the person shows: {} pixels", lit.len());
        lit.iter().sum::<f64>() / lit.len() as f64
    };
    let on_cells = figure_luma(&mut Renderer::new_headless(160, 120).expect("a GPU adapter"), &dense, "cells");
    let mut kept = Renderer::new_headless(160, 120).expect("a GPU adapter");
    for (g, chunk) in slab.chunks(48).enumerate() { kept.set_block_group(g as u32, chunk.to_vec()) }
    let on_blocks = figure_luma(&mut kept, &empty, "kept");
    // The game's far land: 40 cm blocks (four cells a side), lit by their
    // shares of the moon and sky; the person's feet on the fine ground two
    // cells under the coarse block's top, sunk into it as drawn.
    let coarse: Vec<Block> = (0..36).map(|i| Block { at: [(i % 6) * 4, (i / 6) * 4, 4], size: 4, faces: FACE_X | FACE_Y | FACE_Z, cell: soil, tint: [1.0; 3] }).collect();
    let shares: Vec<fv_draw::far_light::Shares> = (0..36).map(|i| fv_draw::far_light::Shares::new(0, 255, 255, fv_draw::far_light::PZ | fv_draw::far_light::PX | fv_draw::far_light::PY, i)).collect();
    let mut far = Renderer::new_headless(160, 120).expect("a GPU adapter");
    far.set_block_group_far(0, coarse, shares);
    let at_z = |z: f32| fv_draw::Living { figures: vec![fv_draw::standin::stand(1, [12.5 / k, 13.5 / k, z / k], 0.0, 0.0, fv_draw::standin::person_colours(4)).scaled(k)], ..Default::default() };
    far.set_sky(&Sky::moon());
    far.exposure.fixed = Some(0.01);
    let bare = far.render(&empty, &cam);
    let mut luma = |living: fv_draw::Living| {
        far.set_living(living);
        let px = far.render(&empty, &cam);
        // (Only the person's own pixels: those above the block's top row.)
        let lit: Vec<f64> = bare.chunks(4).zip(px.chunks(4)).filter(|(a, b)| a != b).map(|(_, b)| 0.2126 * b[0] as f64 + 0.7152 * b[1] as f64 + 0.0722 * b[2] as f64).collect();
        (lit.iter().sum::<f64>() / lit.len().max(1) as f64, lit.len())
    };
    let (on_top, _) = luma(at_z(8.0));
    let (on_coarse, n) = luma(at_z(6.0));
    let lit = vec![0; n];
    eprintln!("the person's mean brightness by moonlight: on cells {on_cells:.1}, on kept blocks {on_blocks:.1}; on a 40 cm block lit by shares {on_top:.1}, sunk two cells into it {on_coarse:.1}");
    assert!(on_cells > 15.0, "seen by moonlight on cells: {on_cells:.1}");
    assert!(on_blocks > 0.7 * on_cells && on_blocks < 1.3 * on_cells, "lit by the ground they stand on, as on cells: {on_blocks:.1} against {on_cells:.1}");
    // (Drawn black, as before the fix, a person here measures under 5.)
    assert!(on_top > 10.0, "seen by moonlight on a 40 cm block: {on_top:.1}");
    assert!(lit.len() > 20 && on_coarse > 0.7 * on_top, "lit by the 40 cm block they stand in, as on its top: {on_coarse:.1} against {on_top:.1}");
}
