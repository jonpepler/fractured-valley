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
    // (Offset, and blocks inside the view's box: kept groups neither make
    // the view a part of a larger world nor widen its depth range, as the
    // view's own blocks do.)
    view.at = [1, 1, 0];
    let (mut rows, mut dead) = (vec![Vec::new(); 6], Vec::new());
    for i in 0..6 { for j in 0..6 {
        let (kind, substance) = if (i + j) % 3 == 0 { (POROUS, LEAVES) } else { (SOLID, GRASS) };
        let at = [i * 4, j * 4, 8];
        let b = Block { at, size: 4, faces: ALL_FACES, cell: ViewCell { kind, substance, left: 255, light: [40.0 + i as f32, 42.0, 45.0 + j as f32], ..ViewCell::default() }, tint: [1.0; 3] };
        view.blocks.push(b);
        rows[j as usize].push(b);
        for x in 0..4 { for y in 0..4 { dead.push(Leafy { at: [at[0] + x, at[1] + y, at[2] + 3], hue: 255, stress: 200, fill: 120 }) } }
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
    let dead_frame = { kept.set_living(Living { foliage: vec![Leafy { at: [0, 0, 11], hue: 255, stress: 255, fill: 40 }], ..Living::default() }); kept.render(&bare, &cam) };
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
