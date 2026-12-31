//! Two camps, one put out, and a torch carried: stills (WO28, lead note 35u3).
use fv_core::rad::Sky;
use fv_core::substance::{KINDLING, SOIL, WOOD};
use fv_core::twilight;
use fv_sandbox::*;

const W: u32 = 640;
const H: u32 = 400;

/// The way the sunlight travels with the sun `elev`° up, from the south-west (as `dusk_clip`), Q16.
fn toward(elev: f64) -> [i64; 3] {
    let (h, up) = (elev.to_radians().cos(), elev.to_radians().sin());
    let az = (250.0 - 1.3 * (8.0 - elev)).to_radians();
    [az.sin() * h, az.cos() * h, -up].map(|v| (v * 65_536.0) as i64)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let out = a[0].clone();
    std::fs::create_dir_all(&out).unwrap();
    let sky = if a.get(1).map_or(false, |c| c == "stars") { twilight::clear_sky(-18.0, toward(-18.0)) } else { Sky::moon() };
    let scale: u32 = std::env::var("SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let mut s = fv_wasm::sandbox::Sandbox::generated(40, 7).unwrap();
    s.set_film(true);
    let size = s.size();
    let (cx, cy) = (size[0] as i32 / 2, size[1] as i32 / 2);
    let gz = s.ground(cx, cy);
    s.set_focus(cx, cy);
    s.set_screen(cx, cy, gz, 0, W, H);
    // Two camps 4 m apart: A to the west, B to the east.
    let camps = [(cx - 22, cy - 2), (cx + 18, cy - 2)];
    let mut torch: Vec<Vec<(i32, i32, i32)>> = vec![Vec::new(), Vec::new()];
    let mut fire_cells: Vec<Vec<(i32, i32, i32)>> = vec![Vec::new(), Vec::new()];
    for (c, &(fx, fy)) in camps.iter().enumerate() {
        for y in fy - 4..fy + 8 { for x in fx - 4..fx + 8 {
            let z = s.ground(x, y);
            s.put_box(x, y, z, x, y, z, "solid", SOIL, false, 0, 10.0).unwrap();
            s.put_box(x, y, z + 1, x, y, z + 6, "air", 0, false, 0, 10.0).unwrap();
            let (i, j) = (x - fx, y - fy);
            if (0..4).contains(&i) && (0..4).contains(&j) {
                s.put_box(x, y, z + 1, x, y, z + 1, "solid", KINDLING, false, 0, 15.0).unwrap();
                s.put_box(x, y, z + 2, x, y, z + 2, "solid", if (x + y) % 2 == 0 { KINDLING } else { WOOD }, false, 0, 15.0).unwrap();
                if j == 0 || j == 3 { s.put_box(x, y, z + 3, x, y, z + 3, "solid", WOOD, false, 0, 15.0).unwrap(); }
                if [(0, 0), (2, 1), (1, 3), (3, 2)].contains(&(i, j)) { torch[c].push((x, y, z + 1)) }
                fire_cells[c].push((x, y, z));
            }
        }}
    }
    s.sim_mut().sky = sky;
    let pending = |s: &fv_wasm::sandbox::Sandbox| { let st = s.stats(); let i = st.find("\"pending\":").unwrap() + 10; st[i..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse::<u32>().unwrap() };
    let mut t = 0;
    while pending(&s) > 0 && t < 200 { s.step(1); t += 1 }
    let mut blocks = Blocks::default();
    let mut r = fv_render::Renderer::new_headless(W, H).expect("GPU");
    let cam = fv_render::Camera { centre: [cx, cy, gz], scale };
    let take = |s: &mut fv_wasm::sandbox::Sandbox, blocks: &mut Blocks, r: &mut fv_render::Renderer| {
        let f = decode_frame(&s.view()).unwrap();
        if let Some(p) = f.patch { blocks.apply(f.bricks, p) }
        let (reset, ids) = blocks.take_changed();
        r.set_far_blend(f.blend); if reset { r.clear_block_groups() }
        for id in ids { let (mut b, mut far) = (Vec::new(), Vec::new()); blocks.turned_brick(id, f.world, false, 0, &mut b, &mut far); r.set_block_group_far(id, b, far) }
        (f.view, f.world)
    };
    while s.unsummarised() + s.shadows_left() > 0 { take(&mut s, &mut blocks, &mut r); s.fill(1e9) }
    // Lit: both camps 200 ticks; at tick 280 camp A is put out (its
    // burning cells taken away); from 300 a torch (a stone block 0.2 m
    // across and 0.3 m tall at 1300 °C) is carried from beside camp B
    // northwards, a cell every 2 ticks.
    let stills = [278u32, 281, 290, 310, 330, 350, 370];
    let (tx, ty) = (camps[1].0 + 8, camps[1].1 + 8);
    let mut held: Vec<(i32, i32, i32)> = Vec::new();
    for k in 0..=370u32 {
        if k < 200 { for c in &torch { for p in c { s.heat(p.0, p.1, p.2, 250); } } }
        if k == 280 { for &(x, y, z) in &fire_cells[0] { s.put_box(x, y, z + 1, x, y, z + 6, "air", 0, false, 0, 10.0).unwrap(); } }
        if k >= 300 && k % 2 == 0 {
            for (x, y, z) in held.drain(..) { s.put_box(x, y, z, x + 1, y + 1, z + 2, "air", 0, false, 0, 10.0).unwrap(); }
            let y = ty + ((k - 300) / 2) as i32;
            let z = s.ground(tx, y).max(s.ground(tx + 1, y)).max(s.ground(tx, y + 1)).max(s.ground(tx + 1, y + 1)) + 2;
            s.put_box(tx, y, z, tx + 1, y + 1, z + 2, "solid", fv_core::substance::STONE, false, 0, 1300.0).unwrap();
            held.push((tx, y, z));
        }
        s.step(1);
        let (view, world) = take(&mut s, &mut blocks, &mut r);
        s.fill(30.0);
        // (The sim's light on each camp's ground about its logs, 0.4 to
        // 1.2 m from its middle: the truth the drawing is judged by.)
        if k % 10 == 9 {
            let (nx, ny) = (view.nx, view.ny);
            let mut out = Vec::new();
            for &(fx, fy) in &camps {
                let (mx, my) = (fx as f32 + 1.5, fy as f32 + 1.5);
                let (mut sum, mut n) = (0.0f32, 0);
                for i in 0..view.cells.len() - nx * ny {
                    let (c, up) = (&view.cells[i], &view.cells[i + nx * ny]);
                    if c.kind == fv_core::view::AIR || up.kind != fv_core::view::AIR { continue }
                    let (x, y) = ((view.at[0] + (i % nx) as i32) as f32 + 0.5, (view.at[1] + (i / nx % ny) as i32) as f32 + 0.5);
                    let d = ((x - mx).powi(2) + (y - my).powi(2)).sqrt();
                    if (4.0..12.0).contains(&d) { sum += c.light.iter().sum::<f32>(); n += 1 }
                }
                out.push(format!("{:.3}", sum / n.max(1) as f32));
            }
            eprintln!("TRUTH tick {k}: ground light about A {} about B {}", out[0], out[1]);
        }
        let v = compose_world(None, &view, world, &[], &[], false, 1.0, 0);
        r.set_sky(&s.sim().sky);
        r.set_world_box(Some([world[0] as i32, world[1] as i32]));
        let px = r.render(&v, &cam);
        if stills.contains(&k) { std::fs::write(format!("{out}/camps-{k:04}.png"), image_png(W, H, &px)).unwrap(); }
    }
}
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
