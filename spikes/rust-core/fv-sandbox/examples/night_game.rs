//! Night stills of the generated valley drawn as the game draws them: the
//! sandbox's own world and views (`Sandbox::generated`), and the screen's
//! drawing as `web.rs`'s `Screen::draw` does it: the renderer's own eye
//! (no fixed exposure: it adapts frame by frame), the sky and living
//! things the worker sends, a frame a tick. For comparing with the night
//! sheet's strip C (WO28, the lead's notes of 27 and 28 Dec), at its size
//! and scale: 320×200, each sprite pixel 2 screen pixels.
//!
//! Cases: `moon`, `moon-fire`, `stars`, `stars-fire`, `dusk3` (the sun 3°
//! down, clear), `sun0` and `sun10` (the sun at the horizon and 10° up),
//! `halfmoon`, or `sun<degrees>` for any sun height (clear), each with `-fire` (`STEP` ticks a frame after the first 200; `PAN` cells sideways and back from then), `-out` (lit, then burnt down for `OUTTICKS` ticks) or
//! not, or `-hot` (the fire's place bare soil, heated as the fire is: a
//! fine box with no fire, smoke or flame). `FIXEXP=<W/m²>` draws at that
//! exposure with the eye's adapting off. A person stands by the fire's place (a stand-in
//! figure, drawn among the living things the worker sends).
//!
//!   VK_ICD_FILENAMES=... cargo run --release -p fv-sandbox --example night_game -- OUT_DIR moon moon-fire stars stars-fire dusk3
use fv_core::rad::Sky;
use fv_core::substance::{KINDLING, SOIL, WOOD};
use fv_core::twilight;
use fv_sandbox::*;
use fv_sandbox::living::{compose_living, decode_living};

const W: u32 = 320;
const H: u32 = 200;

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
    for case in &a[1..] {
        let out_fire = case.ends_with("-out");
        let fire = case.ends_with("-fire") || case.ends_with("-hot") || out_fire;
        let sky = match case.trim_end_matches("-fire").trim_end_matches("-hot").trim_end_matches("-out") {
            "moon" => Sky::moon(),
            // A half moon: about a tenth of the full moon's light (the
            // phase law), from the same place.
            "halfmoon" => Sky { moon_uw_m2: 240, ..Sky::moon() },
            // The sun 18° down and no moon: the clear twilight's floor, the
            // night sky's own light (fv-core `twilight`).
            "stars" => twilight::clear_sky(-18.0, toward(-18.0)),
            "dusk3" => twilight::clear_sky(-3.0, toward(-3.0)),
            "sun10" => { let u = 10f64.to_radians().sin(); Sky { sun_w_m2: (1000.0 * u.powf(0.6)) as i64, sun_dir: toward(10.0), sky_w_m2: (60.0 * u.sqrt()) as i64, ..Sky::NIGHT } }
            "sun0" => twilight::clear_sky(0.0, toward(0.0)),
            other if other.starts_with("sun") => { let e: f64 = other[3..].parse().unwrap(); if e > 1.15 { let u = e.to_radians().sin(); Sky { sun_w_m2: (1000.0 * u.powf(0.6)) as i64, sun_dir: toward(e), sky_w_m2: (60.0 * u.sqrt()) as i64, ..Sky::NIGHT } } else { twilight::clear_sky(e, toward(e)) } }
            other => panic!("unknown case {other}"),
        };
        let mut s = fv_wasm::sandbox::Sandbox::generated(40, 7).unwrap();
        s.set_film(true);
        let size = s.size();
        let (cx, cy) = (size[0] as i32 / 2, size[1] as i32 / 2);
        let gz = s.ground(cx, cy);
        s.set_focus(cx, cy);
        s.set_screen(cx, cy, gz, 0, W, H);
        for d in 0..25 { let (x, y) = (cx - 16 + d % 5 * 8, cy - 16 + d / 5 * 8); let z = s.ground(x, y); s.put_box(x, y, z + 3, x, y, z + 3, "air", 0, false, 0, 10.0).unwrap(); }
        // The campfire as `dusk_clip` lays it (the sandbox's campfire scene's
        // 4×4 of kindling and wood on a patch cleared to soil); unlit
        // without a fire, so both pictures show the same ground.
        let (fx, fy) = (cx + 3, cy + 3);
        let mut torch = Vec::new();
        for y in fy - 4..fy + 8 { for x in fx - 4..fx + 8 {
            let z = s.ground(x, y);
            s.put_box(x, y, z, x, y, z, "solid", SOIL, false, 0, 10.0).unwrap();
            s.put_box(x, y, z + 1, x, y, z + 4, "air", 0, false, 0, 10.0).unwrap();
            let (i, j) = (x - fx, y - fy);
            if case.ends_with("-hot") && (0..4).contains(&i) && (0..4).contains(&j) { if [(0, 0), (2, 1), (1, 3), (3, 2)].contains(&(i, j)) { torch.push((x, y, z)) } continue }
            if (0..4).contains(&i) && (0..4).contains(&j) {
                s.put_box(x, y, z + 1, x, y, z + 1, "solid", KINDLING, false, 0, 15.0).unwrap();
                // (`SMALL`: the kindling alone, to burn down in a few
                // hundred ticks.)
                if std::env::var("SMALL").is_ok() { if [(0, 0), (2, 1), (1, 3), (3, 2)].contains(&(i, j)) { torch.push((x, y, z + 1)) } continue }
                s.put_box(x, y, z + 2, x, y, z + 2, "solid", if (x + y) % 2 == 0 { KINDLING } else { WOOD }, false, 0, 15.0).unwrap();
                if j == 0 || j == 3 { s.put_box(x, y, z + 3, x, y, z + 3, "solid", WOOD, false, 0, 15.0).unwrap(); }
                if [(0, 0), (2, 1), (1, 3), (3, 2)].contains(&(i, j)) { torch.push((x, y, z + 1)) }
            }
        }}
        let (px_, py_) = (fx - 8, fy + 2);
        // (In tens of centimetres, as stand-ins are made; scaled to cells.)
        let k = 100.0 / fv_core::substance::CELL_MM as f32;
        let person = fv_draw::standin::stand(1, [(px_ as f32 + 0.5) / k, (py_ as f32 + 0.5) / k, (s.ground(px_, py_) + 1) as f32 / k], 0.3, 0.0, fv_draw::standin::person_colours(4)).scaled(k);
        s.sim_mut().sky = sky;
        let pending = |s: &fv_wasm::sandbox::Sandbox| { let st = s.stats(); let i = st.find("\"pending\":").unwrap() + 10; st[i..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse::<u32>().unwrap() };
        let mut t = 0;
        while pending(&s) > 0 && t < 200 { s.step(1); t += 1 }
        let mut blocks = Blocks::default();
        let mut r = fv_render::Renderer::new_headless(W, H).expect("GPU");
        if let Ok(e) = std::env::var("FIXEXP") { r.exposure.fixed = Some(e.parse().unwrap()); r.exposure.adapt = false }
        let take = |s: &mut fv_wasm::sandbox::Sandbox, blocks: &mut Blocks, r: &mut fv_render::Renderer| {
            let f = decode_frame(&s.view()).unwrap();
            if let Some(p) = f.patch { blocks.apply(f.bricks, p) }
            r.set_far_blend(f.blend);
            let (reset, ids) = blocks.take_changed();
            if reset { r.clear_block_groups() }
            for id in ids { let (mut b, mut far) = (Vec::new(), Vec::new()); blocks.turned_brick(id, f.world, false, 0, &mut b, &mut far); r.set_block_group_far(id, b, far) }
            (f.view, f.world)
        };
        while s.unsummarised() + s.shadows_left() > 0 { take(&mut s, &mut blocks, &mut r); s.fill(1e9) }
        // Lit as the campfire scene lights it (250 J into each torch cell a
        // tick for 200 ticks), and a tick a frame from there, the eye
        // adapting as the game's does, for 300 frames (15 s at 20 a second).
        let cam = fv_render::Camera { centre: [cx, cy, gz], scale: std::env::var("SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(2) };
        let mut px = Vec::new();
        // A burnt-out fire: lit as above, then left `OUTTICKS` ticks (3000,
        // 2½ minutes) to burn down before the frames.
        if out_fire {
            for _ in 0..200 { for p in &torch { s.heat(p.0, p.1, p.2, 250); } s.step(1); }
            let n: u32 = std::env::var("OUTTICKS").ok().and_then(|v| v.parse().ok()).unwrap_or(3000);
            for _ in 0..n / 100 { s.step(100); take(&mut s, &mut blocks, &mut r); s.fill(1e9); }
        }
        let frames: u32 = std::env::var("FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(300);
        let mut log = String::new();
        for k in 0..frames {
            if fire && !out_fire && k < 200 { for p in &torch { s.heat(p.0, p.1, p.2, 250); } }
            // (`STEP` ticks a frame once the fire is left to itself, to watch
            // it burn down in fewer frames.)
            s.step(if k < 200 { 1 } else { std::env::var("STEP").ok().and_then(|v| v.parse().ok()).unwrap_or(1) });
            let (view, world) = take(&mut s, &mut blocks, &mut r);
            s.fill(30.0);
            let v = compose_world(None, &view, world, &[], &[], false, 1.0, 0);
            if let Ok(l) = decode_living(&s.living()) {
                let mut figures = l.figures;
                figures.push(person.clone());
                let next = fv_draw::Living { tick: l.tick, figures, covers: l.covers.unwrap_or_default(), foliage: l.foliage.unwrap_or_default(), twigs: l.twigs.unwrap_or_default(), wind: l.wind, ..Default::default() };
                r.set_living(compose_living(None, &next, world, 1.0, 0));
                if let Some(sk) = l.sky { r.set_sky(&sk) }
            } else { r.set_sky(&s.sim().sky); r.set_living(fv_draw::Living { figures: vec![person.clone()], ..Default::default() }) }
            r.set_world_box(Some([world[0] as i32, world[1] as i32]));
            // (`PAN`: from frame 200 the camera slides that many cells
            // sideways and back, evenly, over the rest of the frames.)
            let cam = match std::env::var("PAN").ok().and_then(|v| v.parse::<f32>().ok()) {
                Some(p) if k >= 200 && frames > 200 => { let t = (k - 200) as f32 / (frames - 200) as f32; let o = (p * (1.0 - (2.0 * t - 1.0).abs())).round() as i32; fv_render::Camera { centre: [cam.centre[0] + o, cam.centre[1] - o, cam.centre[2]], ..cam } }
                _ => cam,
            };
            px = r.render(&v, &cam);
            let st = &r.stats;
            log += &format!("{k},{:.6e},{:.4},{:.4},{:.4}\n", st.exposure, st.fire_pool, st.dim_curve, st.fire_eye);
            if let Ok(every) = std::env::var("EVERY") { if k % every.parse::<u32>().unwrap() == 0 {
                std::fs::write(format!("{out}/game-{case}-{k:05}.png"), image_png(W, H, &px)).unwrap();
                if std::env::var("EXPLOG").is_ok() { std::fs::write(format!("{out}/game-{case}-exposure.csv"), format!("frame,exposure,pool,dim_curve,fire_eye\n{log}")).unwrap() }
            } }
        }
        if std::env::var("EXPLOG").is_ok() { std::fs::write(format!("{out}/game-{case}-exposure.csv"), format!("frame,exposure,pool,dim_curve,fire_eye\n{log}")).unwrap() }
        let name = format!("{out}/game-{case}.png");
        std::fs::write(&name, image_png(W, H, &px)).unwrap();
        let st = &r.stats;
        println!("{name}: exposure {:.5} W/m², adapted {}, dim curve {:.3}, fire eye {:.2}, pool {:.2}, night fill {:.5}, low sky {:?}", st.exposure, st.adapted, st.dim_curve, st.fire_eye, st.fire_pool, st.night_fill, st.low_sky);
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
