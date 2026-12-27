//! Far land lit by shares (`Renderer::set_block_group_far`, WO28): the
//! shader's light (the shares times the sky now, shader.wgsl `far_lit`)
//! draws what the same blocks draw with that light worked out on the CPU
//! (`fv_draw::far_light::FarLight::lit`, as the valley did before it sent
//! shares), at noon, at dusk (sun 4°) and under the moon, for every set of
//! open faces, solid or tuft, and shares down to a fiftieth. Needs a GPU
//! adapter (VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json without one).

use fv_core::rad::Sky;
use fv_core::scene::valley;
use fv_core::sim::Sim;
use fv_core::view::{Block, View, ViewCell, Viewer, AIR, FACE_X, FACE_Y, FACE_Z, POROUS, SOLID};
use fv_draw::far_light::{share_q, Shares};
use fv_render::{far_light, Camera, Renderer};

fn sky_at(deg: f64, moon_uw: i64) -> Sky {
    let (u, h) = (deg.to_radians().sin(), deg.to_radians().cos());
    let q = |v: f64| (v * 65536.0) as i64;
    Sky {
        sun_w_m2: if u > 0.0 { (1000.0 * u.powf(0.6)) as i64 } else { 0 },
        sun_dir: [q(-0.6 * h), q(-0.8 * h), q(-u)],
        sky_w_m2: if u > 0.0 { (60.0 * u.sqrt()) as i64 } else { 0 },
        moon_uw_m2: moon_uw,
        moon_dir: [q(0.45), q(-0.35), q(-0.82)],
        ..Sky::NIGHT
    }
}

/// A small valley's solid cells as blocks, each given a set of open faces
/// and shares in turn (all 62 sets, solid and tuft, shares from a fiftieth
/// to all), and the view without them.
fn blocks() -> (View, Vec<Block>, Vec<Shares>) {
    let v = valley(3, 24, 32, 120);
    let sim = Sim::new(v.world, Sky::afternoon());
    let mut view = Viewer::new().view(&sim.world, &sim.light);
    let (nx, ny) = (view.nx, view.ny);
    let levels = [0.02f32, 0.05, 0.1, 0.3, 0.7, 1.0, 0.0];
    let (mut out, mut far) = (Vec::new(), Vec::new());
    for (i, c) in view.cells.iter_mut().enumerate() {
        if c.kind == AIR { continue }
        let k = out.len();
        let faces = (k % 62 + 1) as u8;
        let faces = if faces & 31 == 0 { faces | 16 } else { faces };
        let at = [(i % nx) as i32 + view.at[0], (i / nx % ny) as i32 + view.at[1], (i / (nx * ny)) as i32 + view.at[2]];
        let s = |j: usize| share_q(levels[(k / 62 + j * 3) % levels.len()]);
        let mut cell = *c;
        cell.kind = if faces & 32 != 0 { POROUS } else { SOLID };
        cell.water_mm = 0.0;
        out.push(Block { at, size: 1, faces: FACE_X | FACE_Y | FACE_Z, cell, tint: [1.0; 3] });
        far.push(Shares::new(s(0), s(1), s(2), faces, k as u32));
        *c = ViewCell { kind: AIR, ..ViewCell::default() };
    }
    (view, out, far)
}

#[test]
fn the_shaders_far_light_draws_what_the_cpus_does() {
    let (view, blocks, far) = blocks();
    compare(&view, &blocks, &far, [0.0; 2]);
}

/// The same with the sun's share moving between sweeps (WO28): each block
/// given three traces and either sweep's parity, drawn part-way from one
/// sweep's shadows to the next (`FarLight::blend`) and at either end.
#[test]
fn the_shaders_far_sun_blend_draws_what_the_cpus_does() {
    let (view, blocks, mut far) = blocks();
    let levels = [0.0f32, 0.03, 0.2, 0.5, 0.9, 1.0];
    for (k, s) in far.iter_mut().enumerate() {
        s.was = share_q(levels[k % levels.len()]);
        s.older = share_q(levels[(k / 6 + 2) % levels.len()]);
        s.odd = k / 3 % 2 == 1;
    }
    for blend in [[0.4, 2.0], [0.0, 1.0], [1.0, 1.0], [0.7, 0.0]] { compare(&view, &blocks, &far, blend) }
}

fn compare(view: &View, blocks: &[Block], far: &[Shares], blend: [f32; 2]) {
    assert!(blocks.len() > 62 * 7, "{} blocks", blocks.len());
    let cam = Camera { centre: [12, 12, 8], scale: 1 };
    for (what, sky) in [("noon", sky_at(60.0, 0)), ("dusk", sky_at(4.0, 0)), ("moon", sky_at(-20.0, 2_400))] {
        let fl = fv_draw::far_light::FarLight { blend, ..far_light(&sky) };
        // The CPU's light. (The valley sent it to 16 bits before, with none
        // below a thousandth of a W/m² a band: the moonlit ground lost that.)
        let cpu: Vec<Block> = blocks.iter().zip(far).map(|(b, s)| { let mut b = *b; b.cell.light = fl.lit_q(s); b }).collect();
        // The brightest block shows as full brightness.
        let top = cpu.iter().map(|b| b.cell.light.iter().sum::<f32>()).fold(0.0, f32::max);
        let (mut a, mut b) = (Renderer::new_headless(200, 150).expect("a GPU adapter"), Renderer::new_headless(200, 150).expect("a GPU adapter"));
        for r in [&mut a, &mut b] { r.set_sky(&sky); r.exposure.fixed = Some(top) }
        b.set_far_blend(blend);
        for (g, (chunk, shares)) in cpu.chunks(41).zip(far.chunks(41)).enumerate() {
            a.set_block_group(g as u32, chunk.to_vec());
            let mut plain = chunk.to_vec();
            for p in &mut plain { p.cell.light = [0.0; 3] }
            b.set_block_group_far(g as u32, plain, shares.to_vec());
        }
        let (pa, pb) = (a.render(view, &cam), b.render(view, &cam));
        assert_eq!(pa.len(), pb.len());
        let (mut same, mut lit, mut worst) = (0usize, 0usize, 0i32);
        for (x, y) in pa.chunks(4).zip(pb.chunks(4)) {
            if x[..3] == y[..3] { same += 1 }
            if x[..3].iter().any(|&v| v > 8) { lit += 1 }
            // Within one display step (a third of a stop: ×1.26) or 2 levels.
            for k in 0..3 {
                let (u, v) = (x[k] as i32, y[k] as i32);
                let d = (u - v).abs();
                if d > 2 && (u.max(v) as f32) > 1.26 * (u.min(v) as f32) + 2.0 { worst = worst.max(d) }
            }
        }
        let n = pa.len() / 4;
        let what = format!("{what}, blend {blend:?}");
        eprintln!("{what}: {same} of {n} pixels the same, {lit} lit; worst off by more than a step: {worst}");
        assert!(lit > n / 10, "{what}: too little lit to tell ({lit} of {n})");
        assert_eq!(worst, 0, "{what}: the shader's far light is off by more than one display step");
        assert!(same * 1000 >= n * 995, "{what}: only {same} of {n} pixels the same");
    }
}
