// Renders the campfire burning at tick 40 and prints a hash of the pixels
// (a check that whole-box drawing is unchanged), with how many flame
// sprites it drew and the fire's glow. With a path argument, also saves
// the picture there as a PNG. (1500 J a tick from each torch lights it:
// 250 J never did, so the hash once covered a cold fire.)
fn main() {
    let f = fv_core::scene::campfire(24, 16);
    let mut sim = fv_core::sim::Sim::new(f.world, fv_core::rad::Sky::afternoon());
    for t in 0..40 { for (i, p) in f.torch.iter().enumerate() { sim.schedule(fv_core::sim::Scheduled { tick: t, peer: 0, seq: i as u32, command: fv_core::sim::Command::Heat { x: p.0 as u16, y: p.1 as u16, z: p.2 as u16, energy: fv_core::units::joules(1500) } }) } }
    for _ in 0..40 { sim.step() }
    let mut viewer = fv_core::view::Viewer::new();
    let v = viewer.view_sim(&sim);
    let mut r = fv_render::Renderer::new_headless(320, 200).unwrap();
    r.set_sky(&sim.sky);
    let px = r.render(&v, &fv_render::Camera { centre: [12, 12, 4], scale: 2 });
    let glow: f32 = v.cells.iter().map(|c| c.glow.iter().sum::<f32>()).sum();
    eprintln!("flames {}, smoke {}, glow {glow:.2} W", r.stats.flames, r.stats.smoke);
    let mut h: u64 = 1469598103934665603;
    for b in &px { h = (h ^ *b as u64).wrapping_mul(1099511628211) }
    println!("pixels {h:016x}");
    if let Some(path) = std::env::args().nth(1) {
        let file = std::io::BufWriter::new(std::fs::File::create(&path).expect("create png"));
        let mut enc = png::Encoder::new(file, 320, 200);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().and_then(|mut w| w.write_image_data(&px)).expect("write png");
    }
}
