//! `rest <roe|fox|hare|tit|fawn|cub>`: an animal at rest and asleep as the
//! game draws it. Prints nothing; writes figure_lab-rest-<animal>-turns.png:
//! resting (above) and asleep, from eight sides, at the game's opening zoom.

use crate::{blit, write_png, GROUND};
use fv_core::{cell::Cell, rad::Sky, sim::Sim, substance::SOIL, view::{View, Viewer}};
use fv_draw::{Figure, Held, HeldShape, Hint, Living};
use fv_render::{Camera, Renderer};
use fv_wildlife::{draw, sim::{Sim as Wild, EPOCH}, species::{FOX_I, HARE_I, ROE_I, TIT_I}, units::DAY};

const SCALE: u32 = 4;

/// The animal, from the wildlife sim: species, name, day of the year, age.
pub(crate) fn animal(name: &str) -> (u8, &'static str, Figure) {
    let (sp, title, doy, age) = match name {
        "roe" => (ROE_I, "Roe doe", 181, 1_500), "fawn" => (ROE_I, "Roe fawn, 4 weeks", 180, 30), "fox" => (FOX_I, "Red fox", 181, 1_500), "cub" => (FOX_I, "Fox cub, 14 weeks", 173, 100),
        "hare" => (HARE_I, "Brown hare", 181, 1_500), "tit" => (TIT_I, "Great tit", 181, 1_500), n => panic!("no animal {n}"),
    };
    let mut wild = Wild::new(3, 10, 8);
    wild.tick = EPOCH + (3 * 365 + doy) * DAY;
    let ids: Vec<u32> = (0..12).map(|_| wild.place(sp, true, age, 4_000, 3_000)).collect();
    let id = ids.into_iter().find(|&i| { let f = draw::animal_figure(&wild, &wild.animals[wild.index_of(i).unwrap()]); sp != FOX_I || f.marks.iter().any(|m| m.0 == fv_draw::Mark::TailTip) }).unwrap();
    let mut f = draw::animal_figure(&wild, &wild.animals[wild.index_of(id).unwrap()]);
    f.id = 1;
    (sp, title, f)
}

fn field(pw: u32, ph: u32) -> (Renderer, View) {
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(48, 48, 20, 7, t);
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &w.subs.clone());
    for y in 0..48 { for x in 0..48 { for z in 0..4 { w.set(x, y, z, soil) } } }
    let mut sim = Sim::new(w, Sky::afternoon());
    for _ in 0..3 { sim.step() }
    let v = Viewer::new().view_sim(&sim);
    let mut r = Renderer::new_headless(pw, ph).expect("GPU");
    r.set_sky(&sim.sky);
    (r, v)
}

pub fn turns(name: &str, out: &str, dead: bool, food: bool) {
    std::fs::create_dir_all(out).unwrap();
    let (sp, _, base) = animal(name);
    let (pw, ph) = (36 * SCALE, 28 * SCALE);
    let (mut r, v) = field(pw, ph);
    let cam = Camera { centre: [24, 24, GROUND as i32 + 3], scale: SCALE };
    let radii = draw::radii(sp, draw::growth(sp, &base));
    // Or dead: fresh, then further and further gone (`Figure::dead`).
    // Or walking with food in its mouth: 3, 30 and 100 g dry.
    let foods = [3.0f32, 30.0, 100.0];
    let hints: Vec<(Hint, u8)> = if food { vec![(Hint::Walk, 0); 3] } else if dead { [1, 35, 86, 136, 187, 255].map(|d| (Hint::Rest, d)).to_vec() } else { vec![(Hint::Rest, 0), (Hint::Sleep, 0)] };
    let mut img = vec![40u8; ((pw + 4) * 8 * (ph + 4) * hints.len() as u32 * 4) as usize];
    for (row, &(hint, dead)) in hints.iter().enumerate() { for turn in 0..8 {
        let a = turn as f32 * std::f32::consts::FRAC_PI_4 - std::f32::consts::FRAC_PI_4;
        let mut f = Figure { at: [24.0, 24.0, GROUND], hint, facing: [a.cos(), a.sin()], phase: 0, dead, held: [food.then(|| Held { size: 0.22 * (foods[row.min(2)] / 0.28).cbrt(), colour: [176, 158, 134], shape: HeldShape::Lump }), None], joints: vec![], ..base.clone() };
        f.joints = draw::joints(sp, &f, &|_, _| GROUND);
        r.set_figure_radii(1, radii.clone());
        r.set_living(Living { figures: vec![f], ..Living::default() });
        let mut px = Vec::new();
        for _ in 0..3 { px = r.render(&v, &cam) }
        blit(&mut img, (pw + 4) * 8, &px, pw, ph, turn * (pw + 4), row as u32 * (ph + 4));
    } }
    write_png(&format!("{out}/figure_lab-{}-{name}-turns.png", if food { "food" } else if dead { "dead" } else { "rest" }), (pw + 4) * 8, (ph + 4) * hints.len() as u32, &img);
}
