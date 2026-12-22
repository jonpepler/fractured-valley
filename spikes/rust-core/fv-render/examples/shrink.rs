//! Solids partly gone: a carcass-like block and a lone cell at fills 100,
//! 75, 50, 25 and 10 %, two-cell stacks with the lower cell partly gone
//! (it holds the one above, so it stays full size), and logs fresh, half
//! burnt and burnt to charcoal. Built straight as a view (no simulation),
//! lit evenly, for checking how partly filled cells draw.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release -p fv-render --example shrink -- --out render
//!
//! Options: --scale N (default 4), --out DIR, --campfire TICKS (instead,
//! the campfire, lit, after that many ticks: its logs burning down for real).
//! Writes DIR/shrink.png (or DIR/shrink_campfire-<ticks>.png).

use fv_core::substance::*;
use fv_core::view::{View, ViewCell, AIR, SOLID};
use fv_render::{Camera, Renderer};

/// A carcass's look: no substance has one, so an extra colour.
const FLESH: u8 = 11;

fn cell(substance: u8, left: f32, char: u8) -> ViewCell {
    ViewCell { kind: SOLID, substance, char, left: (left * 255.0).round() as u8, light: [60.0, 58.0, 52.0], ..ViewCell::default() }
}

fn scene() -> View {
    let (nx, ny, nz) = (30, 16, 6);
    let mut cells = vec![ViewCell { kind: AIR, light: [60.0, 58.0, 52.0], ..ViewCell::default() }; nx * ny * nz];
    let mut set = |x: usize, y: usize, z: usize, c: ViewCell| cells[(z * ny + y) * nx + x] = c;
    // Stone floor.
    for y in 0..ny { for x in 0..nx { set(x, y, 0, cell(STONE, 1.0, 0)) } }
    let fills = [1.0, 0.75, 0.5, 0.25, 0.1];
    for (k, &f) in fills.iter().enumerate() {
        let x0 = 2 + k * 5;
        // A 3×2×2 carcass-like block, every cell at this fill.
        for z in 1..3 { for y in 2..4 { for x in x0..x0 + 3 { set(x, y, z, cell(FLESH, f, 0)) } } }
        // A lone cell.
        set(x0 + 1, 6, 1, cell(FLESH, f, 0));
        // A stack: the lower cell at this fill under a full one.
        set(x0 + 1, 9, 1, cell(SOIL, f, 0));
        set(x0 + 1, 9, 2, cell(SOIL, 1.0, 0));
        // A row of soil at this fill (a bank being eaten away).
        for x in x0..x0 + 3 { set(x, 12, 1, cell(SOIL, f, 0)) }
    }
    // Logs along x: fresh, half burnt, charcoal (what's left once the
    // volatile is gone: about a fifth of the mass), nearly ash.
    for (k, &(f, ch)) in [(1.0, 0), (0.6, 140), (0.2, 255), (0.05, 255)].iter().enumerate() {
        for x in 2 + k * 7..7 + k * 7 { set(x, 14, 1, cell(WOOD, f, ch)) }
    }
    let mut colours: Vec<[u8; 3]> = table().iter().map(|s| s.colour).collect();
    colours.push([150, 72, 64]);
    View { nx, ny, nz, cells, colours, tick: 0, bodies: Vec::new(), at: [0; 3], blocks: Vec::new(), blocks_version: 0, tint: None, haze: Vec::new() }
}

fn campfire(ticks: u64) -> View {
    let f = fv_core::scene::campfire(24, 16);
    let mut sim = fv_core::sim::Sim::new(f.world, fv_core::rad::Sky::afternoon());
    for t in 0..40 { for (i, p) in f.torch.iter().enumerate() { sim.schedule(fv_core::sim::Scheduled { tick: t, peer: 0, seq: i as u32, command: fv_core::sim::Command::Heat { x: p.0 as u16, y: p.1 as u16, z: p.2 as u16, energy: fv_core::units::joules(500) } }) } }
    let mut viewer = fv_core::view::Viewer::new();
    for _ in 0..ticks { sim.step(); viewer.view_sim(&sim); }
    let v = viewer.view_sim(&sim);
    let part: Vec<&ViewCell> = v.cells.iter().filter(|c| c.kind != AIR && (c.substance == WOOD || c.substance == KINDLING)).collect();
    let gone: Vec<(u8, u8, u8, u8)> = part.iter().filter(|c| c.left < 250).map(|c| (c.substance, c.kind, c.left, c.char)).collect();
    println!("tick {ticks}: {} fuel cells, {} partly gone (substance, kind, left, char): {gone:?}", part.len(), gone.len());
    v
}

fn main() {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let (mut scale, mut out, mut fire) = (4u32, "render".to_string(), None);
    for p in raw.chunks(2) {
        let v = p.get(1).cloned().unwrap_or_default();
        match p[0].as_str() {
            "--scale" => scale = v.parse().expect("--scale needs a number"),
            "--out" => out = v,
            "--campfire" => fire = Some(v.parse::<u64>().expect("--campfire needs ticks")),
            k => panic!("unknown option {k}"),
        }
    }
    let (view, camera, native, name) = match fire {
        None => (scene(), Camera { centre: [15, 8, 1], scale }, (100u32, 70u32), "shrink".to_string()),
        Some(t) => (campfire(t), Camera { centre: [12, 12, 4], scale }, (80, 50), format!("shrink_campfire-{t}")),
    };
    let (width, height) = (native.0 * scale, native.1 * scale);
    let mut r = Renderer::new_headless(width, height).expect("GPU");
    if fire.is_none() { r.exposure.fixed = Some(60.0) }
    // Both scenes run under the afternoon sky.
    r.set_sky(&fv_core::rad::Sky::afternoon());
    let px = r.render(&view, &camera);
    std::fs::create_dir_all(&out).expect("out dir");
    let path = format!("{out}/{name}.png");
    let file = std::io::BufWriter::new(std::fs::File::create(&path).expect("create png"));
    let mut enc = png::Encoder::new(file, width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(&px)).expect("write png");
    println!("{path}");
}
