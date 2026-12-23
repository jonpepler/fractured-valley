//! `scene`: every creature side by side in a valley corner with a tree and a
//! hut, for scale, once per look (a 2 × 2 still). Writes
//! figure_lab-scene[-<sky>].png.

use crate::{caption, sky_of, text, write_png, CAPTION_H, CAPTION_STILL, LOOKS, GROUND};
use fv_figure_lab::{pose, species::kind};
use fv_core::cell::Cell;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::view::Viewer;
use fv_draw::{Figure, Hint, Plan};
use fv_render::{Camera, FigureLook, Renderer};

const N: usize = 72;
/// The hut's fire (\`hutfire\`): its corner, a few cells in from the door.
const HEARTH: (usize, usize) = (24, 25);

fn world(forest: bool, hearth: bool) -> fv_core::world::World {
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(N, N, 60, 7, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 400, t, &subs);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let wood = Cell::solid_of(WOOD, 1000, 120, t, &subs);
    let leaves = Cell::solid_of(LEAVES, 1000, 400, t, &subs);
    for y in 0..N { for x in 0..N {
        for z in 0..4 { w.set(x, y, z, soil) }
        if (x * 7 + y * 13) % 5 != 0 && !(20..60).contains(&x) || !(34..50).contains(&y) { w.set(x, y, 4, grass) }
    } }
    // A hut, 3 × 2.4 m, walls 2 m (stone) under a wooden roof, door toward the camera.
    let (hx, hy) = (8, 8);
    for x in hx..hx + 30 { for y in hy..hy + 24 {
        let edge = x == hx || x == hx + 29 || y == hy || y == hy + 23;
        for z in 4..24 { if edge && !(y == hy + 23 && (hx + 12..hx + 18).contains(&x) && z < 22) { w.set(x, y, z, stone) } }
        // A ridged roof along x.
        let d = (y as i32 - (hy as i32 + 11)).abs().min((y as i32 - (hy as i32 + 12)).abs());
        let zr = 24 + (12 - d).max(0) as usize / 2;
        for z in 24..=zr { if z == zr || z == 24 { w.set(x, y, z, wood) } }
    } }
    // A young tree, ~4.5 m: a trunk and a round crown.
    let (tx, ty) = (54usize, 14usize);
    for z in 4..30 { for x in tx..tx + 2 { for y in ty..ty + 2 { w.set(x, y, z, wood) } } }
    for x in tx - 10..tx + 12 { for y in ty - 10..ty + 12 { for z in 22..46 {
        let (dx, dy, dz) = (x as f32 - tx as f32 - 0.5, y as f32 - ty as f32 - 0.5, (z as f32 - 34.0) * 1.2);
        if dx * dx + dy * dy + dz * dz < 100.0 && (x * 31 + y * 17 + z * 7) % 4 != 0 { w.set(x, y, z, leaves) }
    } } }
    // An open shelter: a wooden roof 2.2 m up on four posts, over (60–67, 28–35).
    for &(px, py) in &[(60usize, 28usize), (66, 28), (60, 34), (66, 34)] { for z in 4..26 { w.set(px, py, z, wood) } }
    for x in 59..68 { for y in 27..36 { w.set(x, y, 26, wood) } }
    // A small fire inside the hut, just in from the door: kindling under
    // wood, 40 cm square.
    if hearth {
        let kindling = Cell::solid_of(KINDLING, 1000, 80, t, &subs);
        for x in HEARTH.0..HEARTH.0 + 4 { for y in HEARTH.1..HEARTH.1 + 4 {
            w.set(x, y, 5, kindling);
            w.set(x, y, 6, if (x + y) % 2 == 0 { kindling } else { wood });
        } }
    }
    if forest {
        // Woodland: trunks along the far side of the row and a canopy over it.
        // A wood's edge behind the row: trunks and a canopy over the hut's
        // side of the clearing, the row itself under open overcast sky.
        for &(tx, ty) in &[(14usize, 30usize), (26, 33), (40, 31), (52, 33), (62, 30), (34, 22), (20, 18)] {
            for z in 4..34 { for x in tx..tx + 2 { for y in ty..ty + 2 { w.set(x, y, z, wood) } } }
        }
        for x in 6..70 { for y in 4..36 { for z in 30..37 {
            if (x * 13 + y * 7 + z * 3) % 5 != 0 && !((x + y) % 11 == 0 && z < 33) { w.set(x, y, z, leaves) }
        } } }
    }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

pub fn run(out: &str, sky_name: &str, scale: u32) {
    let forest = sky_name == "shade";
    let (pw, ph) = (220 * scale, 150 * scale);
    let mut r = Renderer::new_headless(pw, ph).expect("GPU");
    // The renderer's own default (3 px; the art-pixel looks raise it to 4
    // art pixels): what the game shows.
    let cam = Camera { centre: [36, 36, 14], scale };
    // The eye's exposure in clear daylight: dusk and shade are shown at it,
    // dimmer, rather than adapted back up to daylight brightness.
    let day_exposure = {
        let mut sim = Sim::new(world(false, false), sky_of("clear"));
        for _ in 0..10 { sim.step() }
        let view = Viewer::new().view_sim(&sim);
        r.set_sky(&sim.sky);
        r.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
        for _ in 0..30 { r.render(&view, &cam); }
        r.stats.exposure
    };
    let sky = sky_of(sky_name);
    let hearth = sky_name == "hutfire";
    let mut sim = Sim::new(world(forest, hearth), sky);
    if hearth {
        // Lit with a torch at four points, then left to catch.
        use fv_core::sim::{Command, Scheduled};
        let mut seq = 0;
        for tick in 0..40 { for &(dx, dy) in &[(0usize, 0usize), (2, 1), (1, 3), (3, 2)] {
            let (x, y) = (HEARTH.0 + dx, HEARTH.1 + dy);
            sim.schedule(Scheduled { tick, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: 5, energy: fv_core::units::joules(500) } });
            seq += 1;
        } }
        for _ in 0..60 { sim.step() }
    }
    for _ in 0..10 { sim.step() }
    let view = Viewer::new().view_sim(&sim);
    r.set_sky(&sim.sky);
    r.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
    r.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
    // Dusk at a third of the day's exposure, the wood's edge at a seventh: moody, not black.
    r.exposure.fixed = match sky_name { "dusk" => Some(day_exposure * 0.33), "shade" => Some(day_exposure * 0.15), _ => None };
    // In a row in front of the hut, facing across the screen.
    let cast = [("human", Hint::Stand, 22.0, 42.0), ("child", Hint::Stand, 27.0, 44.0), ("roe", Hint::Alert, 34.0, 41.0), ("fox", Hint::Stand, 43.0, 44.0), ("hare", Hint::Alert, 50.0, 45.0), ("tit", Hint::Stand, 55.0, 46.0), ("human", Hint::Stand, 63.5, 31.5)];
    // By the fire, a person in the hut's doorway (under its roof).
    let mut cast = cast.to_vec();
    if hearth { cast.push(("human", Hint::Stand, 23.5, 29.5)) }
    let heading = -std::f32::consts::PI / 4.0;
    let mut figs = Vec::new();
    for (i, &(name, hint, x, y)) in cast.iter().enumerate() {
        let k = kind(name, false);
        let id = i as u64 + 1;
        pose::set_build(k.build);
        let flat = |_: f32, _: f32| GROUND;
        let mut f = pose::moving_shaped_on(id, k.plan, [x, y, GROUND], heading, 1.3, k.size, hint, k.shape, k.colours, &flat);
        pose::set_build(None);
        f.marks = k.marks.clone();
        r.set_figure_radii(id, k.radii.clone());
        figs.push(f);
    }
    let _ = Plan::Biped;
    // Twilight and night: let the eye settle first, then hold it, so every
    // panel is shown at the same exposure.
    if matches!(sky_name, "twilight" | "night" | "hutfire") {
        for _ in 0..150 { r.render(&view, &cam); }
        r.exposure.fixed = Some(r.stats.exposure);
    }
    let (strip, title) = (20, 30);
    let cols = LOOKS.len().min(3) as u32;
    let rows = (LOOKS.len() as u32).div_ceil(cols);
    let (w, h) = (pw * cols, title + rows * (ph + strip) + CAPTION_H);
    let mut img = vec![0u8; (w * h * 4) as usize];
    for p in img.chunks_mut(4) { p.copy_from_slice(&[0x16, 0x14, 0x1a, 255]) }
    text(&mut img, w, 8, 7, &format!("For scale: person 1.75 m, child 1.22 m, roe, fox, hare, great tit; hut walls 2 m ({sky_name} light)"), 2, [0xf0, 0xe8, 0xd8]);
    for (q, &(look, lname)) in LOOKS.iter().enumerate() {
        r.set_figure_look(look);
        if r.exposure.fixed.is_none() { for _ in 0..20 { r.render(&view, &cam); } }
        r.set_living(fv_draw::Living { tick: 0, figures: figs.iter().map(|f: &Figure| f.clone()).collect(), ..Default::default() });
        let px = r.render(&view, &cam);
        let (x0, y0) = ((q as u32 % cols) * pw, title + (q as u32 / cols) * (ph + strip));
        text(&mut img, w, x0 + 6, y0 + 6, lname, 1, [0xe0, 0xe0, 0xe0]);
        crate::blit(&mut img, w, &px, pw, ph, x0, y0 + strip);
    }
    caption(&mut img, w, h, &CAPTION_STILL);
    let path = format!("{out}/figure_lab-scene{}.png", if sky_name == "clear" { String::new() } else { format!("-{sky_name}") });
    write_png(&path, w, h, &img);
    println!("{path}");
}

/// `still <creature> <hint> <heading°>`: one creature, look B2, close up,
/// for checking a pose from a given angle. Writes figure_lab-still-….png.
pub fn still(name: &str, hint: &str, heading_deg: f32, out: &str) {
    let hint = match hint { "rest" => Hint::Rest, "sleep" => Hint::Sleep, "stand" => Hint::Stand, "graze" => Hint::Graze, "alert" => Hint::Alert, h => panic!("hint {h}?") };
    let mut sim = Sim::new(world(false, false), sky_of("clear"));
    for _ in 0..10 { sim.step() }
    let view = Viewer::new().view_sim(&sim);
    let scale = 6;
    let (pw, ph) = (60 * scale, 44 * scale);
    let mut r = Renderer::new_headless(pw, ph).expect("GPU");
    r.min_figure_px = 0.0;
    r.set_figure_look(FigureLook::PixelBare);
    let k = kind(name, false);
    let wo26 = Figure { id: 1, plan: k.plan, at: [44.0, 42.0, GROUND], size: match name { "roe" => 11.0, "fox" => 7.0, "hare" => 6.0, _ => k.size }, hint, facing: [heading_deg.to_radians().cos(), heading_deg.to_radians().sin()], colours: k.colours, marks: k.marks.clone(), ..Figure::default() };
    let f = fv_figure_lab::species::repose(&wo26, name, &|_, _| GROUND);
    r.set_figure_radii(1, fv_figure_lab::species::radii(name, &wo26));
    r.set_living(fv_draw::Living { tick: 0, figures: vec![f], ..Default::default() });
    let cam = Camera { centre: [44, 42, 6], scale };
    let mut px = r.render(&view, &cam);
    for _ in 0..5 { px = r.render(&view, &cam); }
    let path = format!("{out}/figure_lab-still-{name}-{}-{heading_deg}.png", format!("{hint:?}").to_lowercase());
    write_png(&path, pw, ph, &px);
    println!("{path}");
}
