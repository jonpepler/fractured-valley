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

fn clone(v: &View) -> View {
    View { nx: v.nx, ny: v.ny, nz: v.nz, cells: v.cells.clone(), colours: v.colours.clone(), tick: v.tick, bodies: v.bodies.clone(), at: v.at, blocks: v.blocks.clone(), blocks_version: v.blocks_version, tint: v.tint, haze: v.haze.clone() }
}
