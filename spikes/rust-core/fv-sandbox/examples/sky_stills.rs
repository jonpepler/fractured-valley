//! Stills of the generated valley's ground across the seam between the
//! simulation's own light (refined ground) and the view's quiet light (the
//! rest), as the sandbox draws them, with the sun at given heights: the
//! valley filled under a day sky, then the sky set, a few ticks run and
//! one view taken (so the far ground has to follow the sky at once).
//!
//!   VK_ICD_FILENAMES=... cargo run --release -p fv-sandbox --example sky_stills -- OUT_DIR 4 -2 -9 cloud
//!   (`cloud`: noon under an overcast sky, the sky's light alone)
use fv_core::rad::Sky;
use fv_core::twilight;
use fv_sandbox::*;

/// A clear sky with the sun `elev` degrees up (as fv-showcase's: twilight
/// below the horizon), from the south-west.
fn sky_at(elev: f64) -> Sky {
    let up = elev.to_radians().sin();
    // The day sky's sun (on a surface facing it) and skylight, W/m².
    let day = |up: f64| ((1000.0 * up.powf(0.6)) as i64, (60.0 * up.sqrt()) as i64);
    if up <= twilight::TOP_UP { return twilight::clear_sky(elev, toward(elev)) }
    let (b, d) = day(up);
    Sky { sun_w_m2: b, sun_dir: toward(elev), sky_w_m2: d, ..Sky::NIGHT }
}

/// The way the sunlight travels with the sun `elev`° up (from the south-west), Q16.
fn toward(elev: f64) -> [i64; 3] {
    let (h, up) = (elev.to_radians().cos(), elev.to_radians().sin());
    [0.6 * h, 0.8 * h, -up].map(|v| (v * 65_536.0) as i64)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let out = a[0].clone();
    std::fs::create_dir_all(&out).unwrap();
    for e in &a[1..] {
        let cloud = e == "cloud";
        let elev: f64 = if cloud { 60.0 } else { e.parse().unwrap() };
        let mut s = fv_wasm::sandbox::Sandbox::generated(40, 7).unwrap();
        let size = s.size();
        let (cx, cy) = (size[0] as i32 / 2, size[1] as i32 / 2);
        let gz = s.ground(cx, cy);
        s.set_focus(cx, cy);
        let (w, h) = (480u32, 300u32);
        s.set_screen(cx, cy, gz, 0, w, h);
        // Refine a patch round the middle (clearing an air cell over the
        // ground asks for its brick at 10 cm), and fill the rest of the
        // valley under the day sky.
        for d in 0..25 { let (x, y) = (cx - 16 + d % 5 * 8, cy - 16 + d / 5 * 8); let z = s.ground(x, y); s.put_box(x, y, z + 3, x, y, z + 3, "air", 0, false, 0, 10.0).unwrap(); }
        let pending = |s: &fv_wasm::sandbox::Sandbox| { let st = s.stats(); let i = st.find("\"pending\":").unwrap() + 10; st[i..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse::<u32>().unwrap() };
        let mut t = 0;
        while pending(&s) > 0 && t < 200 { s.step(1); t += 1 }
        let mut blocks = Blocks::default();
        let mut r = fv_render::Renderer::new_headless(w * 2, h * 2).expect("GPU");
        let take = |s: &mut fv_wasm::sandbox::Sandbox, blocks: &mut Blocks, r: &mut fv_render::Renderer| {
            let f = decode_frame(&s.view()).unwrap();
            if let Some(p) = f.patch { blocks.apply(f.bricks, p) }
            r.set_far_blend(f.blend);
            let (reset, ids) = blocks.take_changed();
            if reset { r.clear_block_groups() }
            for id in ids { let (mut b, mut far) = (Vec::new(), Vec::new()); blocks.turned_brick(id, f.world, false, 0, &mut b, &mut far); r.set_block_group_far(id, b, far) }
            (f.view, f.world)
        };
        while s.unsummarised() > 0 { take(&mut s, &mut blocks, &mut r); s.fill(1e9) }
        take(&mut s, &mut blocks, &mut r);
        // The sky now; the ticks the simulation takes to light everything
        // under it (fv-core traces its steady light in four parts, one a
        // tick); one view.
        s.sim_mut().sky = if cloud { Sky { sky_w_m2: 150, sun_dir: [0, 0, -65_536], clear: false, ..Sky::NIGHT } } else { sky_at(elev) };
        s.step(6);
        let (view, world) = take(&mut s, &mut blocks, &mut r);
        let fine = s.stats();
        let v = compose_world(None, &view, world, &[], &[], false, 1.0, 0);
        r.set_world_box(Some([world[0] as i32, world[1] as i32]));
        r.set_sky(&s.sim().sky);
        let cam = fv_render::Camera { centre: [cx, cy, gz], scale: 2 };
        let mut px = Vec::new();
        for _ in 0..40 { px = r.render(&v, &cam) }
        let name = format!("{out}/stale_fix_{}.png", if cloud { "cloud".to_string() } else if elev < 0.0 { format!("m{}", -elev as i64) } else { format!("{}", elev as i64) });
        let img = image_png(w * 2, h * 2, &px);
        std::fs::write(&name, img).unwrap();
        println!("{name}: sun {elev}°, sky {:?}; {fine}; exposure {:.4} W/m²", s.sim().sky, r.stats.exposure);
    }
}

/// An RGBA picture as a PNG (stored, no compression: zlib's store blocks).
fn image_png(w: u32, h: u32, px: &[u8]) -> Vec<u8> {
    fn crc(data: &[u8]) -> u32 { let mut c = 0xffff_ffffu32; for &b in data { c ^= b as u32; for _ in 0..8 { c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 } } } !c }
    fn adler(data: &[u8]) -> u32 { let (mut a, mut b) = (1u32, 0u32); for &d in data { a = (a + d as u32) % 65521; b = (b + a) % 65521 } (b << 16) | a }
    let mut raw = Vec::with_capacity(((w * 4 + 1) * h) as usize);
    for y in 0..h as usize { raw.push(0); raw.extend_from_slice(&px[y * w as usize * 4..(y + 1) * w as usize * 4]) }
    let mut z = vec![0x78, 0x01];
    for (i, chunk) in raw.chunks(65535).enumerate() {
        let last = (i + 1) * 65535 >= raw.len();
        z.push(last as u8);
        let n = chunk.len() as u16;
        z.extend_from_slice(&n.to_le_bytes());
        z.extend_from_slice(&(!n).to_le_bytes());
        z.extend_from_slice(chunk);
    }
    z.extend_from_slice(&adler(&raw).to_be_bytes());
    let mut o = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |t: &[u8], d: &[u8]| { o.extend_from_slice(&(d.len() as u32).to_be_bytes()); let mut c = t.to_vec(); c.extend_from_slice(d); o.extend_from_slice(&c); o.extend_from_slice(&crc(&c).to_be_bytes()) };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes()); ihdr.extend_from_slice(&h.to_be_bytes()); ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    o
}
