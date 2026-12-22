//! A fresh carcass (a deer lying on its side, in the grass) with its fur:
//! the coat whole, half gone and down to tufts, dry and soaked, by day and
//! at dusk, beside the bare flesh and a long winter fox coat. For looking
//! at how fur covers draw.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release -p fv-render --example fur -- OUT_DIR
//!
//! Writes OUT_DIR/fur_<sky>_<look>.png (each ×4) and OUT_DIR/fur_sheet.png:
//! rows dry day, wet day, dry dusk, wet dusk; columns bare flesh, coat
//! 255, 150, 40, and a fox coat (depth 120).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_draw::{Cover, Face, Growth, Living};
use fv_render::{Camera, Renderer};

const N: usize = 32;

/// The carcass's cells: a body on its side along x, a neck and head, and
/// two pairs of legs lying out toward +y.
fn carcass() -> Vec<[usize; 3]> {
    let mut v = Vec::new();
    for x in 10..18 { for y in 11..15 { for z in 4..7 {
        // Rounded: the body's top corners and ends taken off.
        let end = x == 10 || x == 17;
        let top = z == 6;
        let side = y == 11 || y == 14;
        if (top && side) || (end && (top || side)) { continue }
        v.push([x, y, z])
    } } }
    // The neck and head lie on the ground.
    for x in 18..20 { for y in 12..14 { v.push([x, y, 4]) } }
    for x in 20..23 { for y in 12..14 { for z in 4..6 { if !(x == 22 && z == 5) { v.push([x, y, z]) } } } }
    for &x in &[11usize, 12, 15, 16] { for y in 15..18 { v.push([x, y, 4]) } }
    v
}

fn world(flesh_colour: [u8; 3]) -> (fv_core::world::World, Vec<[usize; 3]>) {
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(N, N, 16, 7, t);
    // Flesh as fv-rot has it (its colour), standing in on a local substance.
    let mut flesh = w.subs[SOIL as usize].clone();
    flesh.name = "flesh";
    flesh.colour = flesh_colour;
    w.subs.push(flesh);
    let flesh_id = (w.subs.len() - 1) as u8;
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 400, t, &subs);
    let meat = Cell::solid_of(flesh_id, 1000, 700, t, &subs);
    let body = carcass();
    for y in 0..N { for x in 0..N {
        for z in 0..4 { w.set(x, y, z, soil) }
        if (x * 7 + y * 13) % 4 != 0 && !body.iter().any(|b| b[0] == x && b[1] == y) { w.set(x, y, 4, grass) }
    } }
    for &[x, y, z] in &body { w.set(x, y, z, meat) }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    (w, body)
}

/// Fur on every open face of the carcass (as WO22 emits it).
fn fur(body: &[[usize; 3]], coat: [u8; 3], amount: u8, depth: u8, wet: u8) -> Vec<Cover> {
    let has = |p: [i32; 3]| body.iter().any(|b| b.map(|v| v as i32) == p);
    let mut out = Vec::new();
    for b in body {
        let at = b.map(|v| v as i32);
        for (face, d) in [(Face::Top, [0, 0, 1]), (Face::PlusX, [1, 0, 0]), (Face::MinusX, [-1, 0, 0]), (Face::PlusY, [0, 1, 0]), (Face::MinusY, [0, -1, 0])] {
            if !has([at[0] + d[0], at[1] + d[1], at[2] + d[2]]) { out.push(Cover { at, face, growth: Growth::Fur { coat }, amount, depth, wet }) }
        }
    }
    out
}

fn sky_of(name: &str) -> Sky {
    let to = |az: [f64; 2], elev_deg: f64| {
        let e = elev_deg.to_radians();
        let n = (az[0] * az[0] + az[1] * az[1]).sqrt();
        let d = [-az[0] / n * e.cos(), -az[1] / n * e.cos(), -e.sin()];
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        d.map(|v| (v / l * 65536.0) as i64)
    };
    match name {
        "day" => Sky { sun_w_m2: 900, sun_dir: to([0.3, 0.4], 58.0), sky_w_m2: 110, ..Sky::NIGHT },
        _ => Sky { sun_w_m2: 250, sun_dir: to([1.0, -0.3], 5.0), sky_w_m2: 25, ..Sky::NIGHT },
    }
}

fn write_png(path: &str, w: u32, h: u32, px: &[u8]) {
    let f = std::fs::File::create(path).expect("create png");
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(px).unwrap();
}

fn upscale(px: &[u8], w: u32, h: u32, k: u32) -> Vec<u8> {
    let mut o = vec![0u8; (w * h * k * k * 4) as usize];
    for y in 0..h * k { for x in 0..w * k {
        let s = (((y / k) * w + x / k) * 4) as usize;
        let d = ((y * w * k + x) * 4) as usize;
        o[d..d + 4].copy_from_slice(&px[s..s + 4]);
    } }
    o
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or("out".into());
    std::fs::create_dir_all(&out).unwrap();
    let (pw, ph, k) = (96u32, 64u32, 4u32);
    let cam = Camera { centre: [16, 15, 5], scale: 1 };
    let deer = Growth::COAT;
    let fox = [190, 98, 44];
    // (name, coat, amount, depth); none = bare flesh.
    let looks: [(&str, Option<([u8; 3], u8, u8)>); 5] = [("bare", None), ("a255", Some((deer, 255, 40))), ("a150", Some((deer, 150, 40))), ("a40", Some((deer, 40, 40))), ("fox", Some((fox, 255, 120)))];
    let rows = [("day", 0u8), ("day", 255), ("dusk", 0), ("dusk", 255)];
    let (cols, gap) = (looks.len() as u32, 2u32);
    let (sw, sh) = (cols * (pw * k + gap), rows.len() as u32 * (ph * k + gap));
    let mut sheet = vec![24u8; (sw * sh * 4) as usize];
    for (ri, &(sky_name, wet)) in rows.iter().enumerate() {
        let sky = sky_of(sky_name);
        let (w, body) = world([150, 62, 58]);
        let mut sim = Sim::new(w, sky);
        for _ in 0..12 { sim.step() }
        let view = fv_core::view::Viewer::new().view_sim(&sim);
        for (ci, (name, look)) in looks.iter().enumerate() {
            let mut r = Renderer::new_headless(pw, ph).unwrap();
            r.exposure.sky_w_m2 = Some((sky.sun_w_m2 + sky.sky_w_m2) as f32);
            r.sky_light_w_m2 = Some(sky.sky_w_m2 as f32);
            r.set_sky(&sky);
            if sky_name == "dusk" { r.exposure.fixed = Some(23.4 * 0.33) }
            let covers = look.map_or(Vec::new(), |(coat, amount, depth)| fur(&body, coat, amount, depth, wet));
            r.set_living(Living { tick: view.tick, covers, ..Default::default() });
            for _ in 0..10 { r.render(&view, &cam); }
            let px = upscale(&r.render(&view, &cam), pw, ph, k);
            let tag = if wet > 0 { "wet" } else { "dry" };
            write_png(&format!("{out}/fur_{sky_name}_{tag}_{name}.png"), pw * k, ph * k, &px);
            let (ox, oy) = (ci as u32 * (pw * k + gap), ri as u32 * (ph * k + gap));
            for y in 0..ph * k {
                let s = (y * pw * k * 4) as usize;
                let d = (((oy + y) * sw + ox) * 4) as usize;
                sheet[d..d + (pw * k * 4) as usize].copy_from_slice(&px[s..s + (pw * k * 4) as usize]);
            }
        }
    }
    write_png(&format!("{out}/fur_sheet.png"), sw, sh, &sheet);
    eprintln!("rows: dry day, wet day, dry dusk, wet dusk; columns: bare, 255, 150, 40, fox");
}
