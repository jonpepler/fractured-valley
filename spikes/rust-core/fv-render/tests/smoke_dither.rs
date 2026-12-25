//! Smoke's dither is fixed to the world: a camp fire's soot drawn with the
//! camera one cell apart dithers the same pixels of the smoke, so panning
//! doesn't make the pattern slide across it.
//!
//! `FV_SMOKE_OUT=<dir>` also writes the two frames' smoke, cropped in the
//! same world place and scaled up 4×, as `smoke_dither_{a,b}.png`.

use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::view::{View, Viewer};
use fv_render::{Camera, Renderer};

const W: u32 = 320;
const H: u32 = 200;
const N: usize = 40;

/// The campfire after 200 ticks, burning, with its glow taken out (no
/// flames or bloom: only the smoke and what is behind it) and its soot
/// thickened.
fn camp() -> View {
    let f = fv_core::scene::campfire(N, 16);
    let mut sim = Sim::new(f.world, Sky::afternoon());
    for t in 0..40 { for (i, p) in f.torch.iter().enumerate() { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: p.0 as u16, y: p.1 as u16, z: p.2 as u16, energy: fv_core::units::joules(1500) } }) } }
    for _ in 0..200 { sim.step() }
    let mut v = Viewer::new().view_sim(&sim);
    // Thickened, so there's a good patch of smoke to see the dither in.
    for c in v.cells.iter_mut() { c.glow = [0.0; 3]; c.soot *= 8.0 }
    v
}

fn copy(v: &View) -> View {
    View { nx: v.nx, ny: v.ny, nz: v.nz, cells: v.cells.clone(), colours: v.colours.clone(), tick: v.tick, bodies: v.bodies.clone(), at: v.at, blocks: v.blocks.clone(), blocks_version: v.blocks_version, tint: v.tint, haze: v.haze.clone() }
}

fn draw(view: &View, cam: &Camera) -> Vec<u8> {
    let mut r = Renderer::new_headless(W, H).unwrap();
    r.set_sky(&Sky::afternoon());
    r.exposure.fixed = Some(100.0);
    r.render(view, cam)
}

/// The native pixel's world place at camera centre `c` (lib.rs's origin).
fn origin(c: [i32; 3]) -> [i32; 2] { [W as i32 / 2 - 2 * (c[0] - c[1]) - 2, H as i32 / 2 - (c[0] + c[1] - 2 * c[2]) - 2] }

#[test]
fn smoke_dithers_the_same_pixels_of_itself_when_the_camera_pans_a_cell() {
    let smoky = camp();
    let mut clear = copy(&smoky);
    for c in clear.cells.iter_mut() { c.soot = 0.0; c.mist = 0.0 }
    let ca = [N as i32 / 2 - 3, N as i32 / 2 + 3, 6];
    let cb = [ca[0] + 1, ca[1], ca[2]];
    // Each frame's smoke: the pixels the smoke changes, by world place.
    let frame = |c: [i32; 3]| {
        let cam = Camera { centre: c, scale: 1 };
        let (s, n) = (draw(&smoky, &cam), draw(&clear, &cam));
        let o = origin(c);
        let mask: std::collections::HashMap<[i32; 2], bool> = (0..(W * H) as usize)
            .map(|p| ([(p as u32 % W) as i32 - o[0], (p as u32 / W) as i32 - o[1]], s[4 * p..4 * p + 3] != n[4 * p..4 * p + 3]))
            .collect();
        (s, o, mask)
    };
    let (a, oa, ma) = frame(ca);
    let (b, ob, mb) = frame(cb);
    assert_eq!(oa, [ob[0] + 2, ob[1] + 1], "a cell's pan moves the world by (2, 1) native pixels");
    // Compare where both frames see, inside the smoke's box (and a margin).
    let smoke: Vec<[i32; 2]> = ma.iter().filter(|(_, &m)| m).map(|(w, _)| *w).collect();
    assert!(smoke.len() > 200, "the fire smokes: {} pixels", smoke.len());
    let lo = [smoke.iter().map(|w| w[0]).min().unwrap() - 2, smoke.iter().map(|w| w[1]).min().unwrap() - 2];
    let hi = [smoke.iter().map(|w| w[0]).max().unwrap() + 3, smoke.iter().map(|w| w[1]).max().unwrap() + 3];
    let (mut differ, mut seen) = (0, 0);
    for y in lo[1]..hi[1] { for x in lo[0]..hi[0] {
        if let (Some(p), Some(q)) = (ma.get(&[x, y]), mb.get(&[x, y])) { seen += 1; if p != q { differ += 1 } }
    }}
    if let Ok(d) = std::env::var("FV_SMOKE_OUT") {
        // The same world box from each frame, 4× nearest-neighbour.
        let (cw, ch) = ((hi[0] - lo[0]) as u32, (hi[1] - lo[1]) as u32);
        for (px, o, name) in [(&a, oa, "a"), (&b, ob, "b")] {
            let mut img = vec![0u8; (cw * ch * 16 * 4) as usize];
            for y in 0..ch * 4 { for x in 0..cw * 4 {
                let (sx, sy) = (lo[0] + (x / 4) as i32 + o[0], lo[1] + (y / 4) as i32 + o[1]);
                let d = 4 * (y * cw * 4 + x) as usize;
                if sx >= 0 && sy >= 0 && (sx as u32) < W && (sy as u32) < H {
                    let s = 4 * (sy as u32 * W + sx as u32) as usize;
                    img[d..d + 4].copy_from_slice(&px[s..s + 4]);
                    img[d + 3] = 255;
                }
            }}
            let file = std::io::BufWriter::new(std::fs::File::create(format!("{d}/smoke_dither_{name}.png")).unwrap());
            let mut enc = png::Encoder::new(file, cw * 4, ch * 4);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().and_then(|mut w| w.write_image_data(&img)).unwrap();
        }
    }
    eprintln!("smoke pixels {}, compared {seen}, mask differs at {differ}", smoke.len());
    assert!(seen > smoke.len(), "both frames see the smoke");
    assert_eq!(differ, 0, "smoke's dither mask, aligned in world space, is the same after a one-cell pan");
}
