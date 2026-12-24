//! `carcass <roe|fox|hare|tit>`: a body of the engine's (fv-body) dies on
//! level ground and rots (fv-rot, at 17 degrees), drawn as its flesh cells
//! alone, and with the picture of the animal over them (`fv_body::lying`).
//! Writes figure_lab-carcass-<animal>.png: a column a day, four headings.

use crate::{blit, text, write_png};
use fv_body::{body::Build, lying, Bodies};
use fv_core::{cell::Cell, rad::Sky, sim::Sim, substance::SOIL, view::{Viewer}, world::World};
use fv_draw::Living;
use fv_render::{Camera, Renderer};
use fv_rot::{kin::DAY_MS, Rot};

const SCALE: u32 = 4;
/// When, in quarter days: fresh, then closer together as the picture goes.
const QUARTERS: [i64; 12] = [0, 4, 8, 10, 11, 12, 13, 14, 15, 16, 20, 32];

pub fn run(name: &str, out: &str) {
    std::fs::create_dir_all(out).unwrap();
    let build = match name { "roe" => Build::DEER, "fox" => Build::FOX, "hare" => Build::HARE, "tit" => Build::GREAT_TIT, n => panic!("no {n}") };
    let (pw, ph) = (36 * SCALE, 28 * SCALE);
    let (iw, ih) = ((pw + 4) * QUARTERS.len() as u32, 16 + 8 * (ph + 4));
    let mut img = vec![40u8; (iw * ih * 4) as usize];
    for (h, facing) in [[707i64, -707], [1000, 0], [0, -1000], [707, 707]].into_iter().enumerate() {
        let t = fv_core::units::celsius(17);
        let mut w = World::new(48, 48, 20, 7, t);
        fv_rot::subs::add_to_world(&mut w);
        let soil = Cell::solid_of(SOIL, 1000, 150, t, &w.subs.clone());
        for y in 0..48 { for x in 0..48 { for z in 0..4 { w.set(x, y, z, soil) } } }
        let mut sim = Sim::new(w, Sky::afternoon());
        let mut bodies = Bodies::default();
        let id = bodies.place(24, 24, 4, build, &sim.world);
        bodies.list[0].facing = facing;
        let d = bodies.die(id, &mut sim).expect("room to lie");
        let mut rot = Rot::new();
        for (c, coat) in d.flesh.iter().zip(&d.coats) { let at = c.map(|v| v as usize); rot.adopt(&sim, at); rot.set_coat(at, *coat); }
        println!("{name} heading {facing:?}: {} cells, {:?}", d.flesh.len(), d.lies.as_ref().map(|l| (l.how, l.left, l.laid)));
        let mut r = Renderer::new_headless(pw, ph).expect("GPU");
        r.set_sky(&sim.sky);
        let cam = Camera { centre: [24, 24, 6], scale: SCALE };
        let (mut done, mut before) = (0, 0);
        for (col, day) in QUARTERS.into_iter().enumerate() {
            if day > done { rot.advance(&mut sim, (day - done) * DAY_MS / 4); done = day }
            sim.step();
            let covers = rot.covers(&sim);
            let state = d.flesh.iter().map(|c| {
                let fur = rot.rot_state(c.map(|v| v as usize)).map_or(0, |s| s.fur);
                (fur, covers.iter().find(|v| v.at == c.map(|v| v as i32)).map_or(0, |v| v.wet))
            }).collect::<Vec<_>>();
            let picture = if before == 255 { None } else { lying::figure(&d, state.iter().copied(), before) };
            println!("  day {}: gone {:?}, fur and wet {:?}", day as f32 / 4.0, picture.as_ref().map(|f| f.dead), &state[..state.len().min(4)]);
            before = picture.as_ref().map_or(255, |f| f.dead);
            let v = Viewer::new().view_sim(&sim);
            for row in 0..2 {
                let shown = row > 0 && picture.is_some();
                r.set_living(Living { figures: if shown { picture.iter().cloned().collect() } else { vec![] }, covers: covers.clone(), ..Living::default() });
                let mut px = Vec::new();
                for _ in 0..3 { px = r.render(&v, &cam) }
                blit(&mut img, iw, &px, pw, ph, col as u32 * (pw + 4), 16 + (2 * h + row) as u32 * (ph + 4));
            }
            text(&mut img, iw, col as u32 * (pw + 4) + 4, 4, &format!("day {}", day as f32 / 4.0), 1, [240, 208, 128]);
        }
    }
    write_png(&format!("{out}/figure_lab-carcass-{name}.png"), iw, ih, &img);
}
