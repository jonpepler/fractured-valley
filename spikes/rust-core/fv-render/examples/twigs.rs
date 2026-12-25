//! A grown birch against the sky, with and without its twigs drawn (WO28):
//! the scene of the figure lab's `tree` film (9 years, seed 7, held still),
//! without the bird.
//!
//!   cargo run --release -p fv-render --example twigs -- --out DIR
//!
//! Writes DIR/twigs-{before,after}.png (the film's view, 3× nearest
//! neighbour) and DIR/twigs-{before,after}-crown.png (the crown's edge,
//! 6×), and prints what the twigs are made of. The birch is grown once and
//! kept as DIR/birch-9-7.bin.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::substance::{SOIL, STONE};
use fv_core::{sim::Sim, view::Viewer, world::World};
use fv_draw::{Living, Twig};
use fv_plants::flora::Flora;
use fv_plants::nursery::{self, Grown};
use fv_render::{Camera, Renderer};

const NX: usize = 72;
const NZ: usize = 84;
const TOP: usize = 6;
const TREE: usize = 36;

fn birch(out: &str) -> Grown {
    let path = format!("{out}/birch-9-7.bin");
    if let Some(g) = std::fs::read(&path).ok().and_then(|b| Grown::decode(&b)) { return g }
    let g = nursery::grow(fv_plants::species::BIRCH, 9, 7);
    std::fs::write(&path, g.encode()).unwrap();
    g
}

fn write_png(path: &str, w: u32, h: u32, rgba: &[u8]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).expect("create png"));
    let mut enc = png::Encoder::new(file, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut wr| wr.write_image_data(rgba)).expect("write png");
    println!("{path}");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args.iter().position(|a| a == "--out").map_or("out".to_string(), |i| args[i + 1].clone());
    std::fs::create_dir_all(&out).unwrap();
    let g = birch(&out);
    let t = fv_core::units::celsius(15);
    let mut w = World::new(NX, NX, NZ, 7, t);
    let subs = w.subs.clone();
    let (stone, soil) = (Cell::solid_of(STONE, 1_000, 2, t, &subs), Cell::solid_of(SOIL, 1_000, 150, t, &subs));
    for y in 0..NX { for x in 0..NX { for z in 0..TOP { w.set(x, y, z, if z < 2 { stone } else { soil }) } } }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    let unit = |d: [f64; 3]| { let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(); d.map(|v| (v / n * 65536.0) as i64) };
    let sky = Sky { sun_w_m2: 750, sun_dir: unit([-0.5, -0.45, -0.74]), sky_w_m2: 100, ..Sky::NIGHT };
    let mut sim = Sim::new(w, sky);
    let mut flora = Flora::new(&sim, 7, nursery::LIFT_DOY);
    if let Err(why) = flora.transplant_why(&mut sim, &g, TREE, TREE) { panic!("the tree can't stand there: {why:?}") }
    flora.bond_trees(&mut sim);
    for _ in 0..4 { sim.step() }
    let (foliage, twigs) = fv_plants::foliage::looks(&flora, &sim);
    // What the twigs are.
    let mut by = std::collections::BTreeMap::new();
    for tw in &twigs {
        let c = sim.world.get(tw.at[0] as usize, tw.at[1] as usize, tw.at[2] as usize);
        let kind = match tw.parent { Twig::FOOT => "foot", Twig::BESIDE => "beside", _ => "stick" };
        let band = match tw.thick_um { 0..=9_999 => "<1cm", 10_000..=19_999 => "1-2cm", 20_000..=49_999 => "2-5cm", _ => ">=5cm" };
        *by.entry((kind, band, c.substance)).or_insert(0usize) += 1;
    }
    println!("{} twigs, {} leafy cells; (kind, thickness, substance): count", twigs.len(), foliage.len());
    for (k, n) in by { println!("  {k:?}: {n}") }
    let view = Viewer::new().view_sim(&sim);
    for (scale, w, h, centre, tag) in [(3u32, 540u32, 450u32, [TREE as i32, TREE as i32, 33], ""), (6, 720, 600, [TREE as i32 + 6, TREE as i32 - 6, 44], "-crown")] {
        let mut r = Renderer::new_headless(w, h).expect("GPU");
        r.set_sky(&sim.sky);
        r.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
        r.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
        let cam = Camera { centre, scale };
        for (shown, name) in [(vec![], "before"), (twigs.clone(), "after")] {
            r.set_living(Living { foliage: foliage.clone(), twigs: shown, ..Living::default() });
            let px = r.render(&view, &cam);
            write_png(&format!("{out}/twigs-{name}{tag}.png"), w, h, &px);
        }
    }
    sticks(&out);
}

/// Three sticks between leaf cells on two wooden posts, against the sky:
/// 6 mm (a twig), 2 cm and 6 cm (branches), top to bottom; before and
/// after, 6×.
fn sticks(out: &str) {
    let t = fv_core::units::celsius(15);
    let mut w = World::new(16, 16, 16, 1, t);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1_000, 2, t, &subs);
    let wood = Cell::solid_of(fv_core::substance::WOOD, 1_000, 2, t, &subs);
    let leaves = Cell::solid_of(fv_core::substance::LEAVES, 1_000, 2, t, &subs);
    for y in 0..16 { for x in 0..16 { for z in 0..2 { w.set(x, y, z, stone) } } }
    for x in [2, 12] { for z in 2..=12 { w.set(x, 8, z, if z % 3 == 0 { leaves } else { wood }) } }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    let mut sim = Sim::new(w, Sky::afternoon());
    for _ in 0..4 { sim.step() }
    let view = Viewer::new().view_sim(&sim);
    let back = Twig::NEIGHBOURS.iter().position(|d| *d == [-1, 0, 0]).unwrap() as u8;
    let twigs: Vec<Twig> = [(12, 6_000), (9, 20_000), (6, 60_000)].iter().flat_map(|&(z, thick_um)| (3..=12).map(move |x| Twig { at: [x, 8, z], parent: back, thick_um })).collect();
    let (w, h) = (480, 360);
    let mut r = Renderer::new_headless(w, h).expect("GPU");
    let cam = Camera { centre: [7, 8, 9], scale: 6 };
    for (shown, name) in [(vec![], "before"), (twigs, "after")] {
        r.set_living(Living { twigs: shown, ..Living::default() });
        write_png(&format!("{out}/twigs-sticks-{name}.png"), w, h, &r.render(&view, &cam));
    }
}
