//! `zoom <summer|winter>`: the four species at the zoom the browser game
//! opens at (4 screen pixels to a sprite pixel, `web/src/sandbox.ts`), not
//! enlarged: on grass and on bare earth, by day and at dusk. Coats and
//! shapes are read from WO26's wildlife sim. Prints how far each stands out
//! from the ground behind it. Writes figure_lab-zoom-<season>.png.

use crate::{blit, sky_of, text, write_png, GROUND};
use fv_core::{cell::Cell, sim::Sim, substance::{GRASS, SOIL, WOOD}, view::Viewer};
use fv_draw::{Hint, Living, Mark};
use fv_render::{Camera, Renderer};
use fv_wildlife::{coat::coat, draw, sim::{Sim as Wild, EPOCH}, species::{FOX_I, HARE_I, ROE_I, TIT_I}, units::DAY};

const SCALE: u32 = 4;
/// The top of the tits' stems on the grass (cells).
const STEM: f32 = 8.0;

/// sRGB to CIE L*a*b* (D65).
fn lab(p: &[u8]) -> [f32; 3] {
    let c: [f32; 3] = std::array::from_fn(|i| { let v = p[i] as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } });
    let xyz = [(0.4124 * c[0] + 0.3576 * c[1] + 0.1805 * c[2]) / 0.9505, 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2], (0.0193 * c[0] + 0.1192 * c[1] + 0.9505 * c[2]) / 1.089];
    let f = xyz.map(|t| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 });
    [116.0 * f[1] - 16.0, 500.0 * (f[0] - f[1]), 200.0 * (f[1] - f[2])]
}

pub fn run(season: &str, out: &str) {
    let (doy, date) = match season { "summer" => (181u32, "1 July"), "winter" => (14, "15 January"), s => panic!("zoom is of summer or winter, not {s}") };
    let (nw, nh) = (76u32, 54u32);
    let (pw, ph) = (nw * SCALE, nh * SCALE);
    let world = |bare: bool, stems: bool| {
        let t = fv_core::units::celsius(15);
        let mut w = fv_core::world::World::new(64, 64, 24, 7, t);
        let subs = w.subs.clone();
        let (soil, grass) = (Cell::solid_of(SOIL, 1000, 150, t, &subs), Cell::solid_of(GRASS, 1000, 400, t, &subs));
        for y in 0..64i32 { for x in 0..64i32 {
            for z in 0..4 { w.set(x as usize, y as usize, z, soil) }
            if !bare || (x - y).abs() > 17 || (x + y - 64).abs() > 13 { w.set(x as usize, y as usize, 4, grass) }
        } }
        // Two stems, 40 cm over the ground, for the tits to perch on.
        if stems { let wood = Cell::solid_of(WOOD, 1000, 120, t, &subs); for (x, y) in [(28, 36), (37, 27)] { for z in 4..STEM as usize { w.set(x, y, z, wood) } } }
        w
    };
    let mut r = Renderer::new_headless(pw, ph).expect("GPU");
    let cam = Camera { centre: [32, 32, GROUND as i32 + 5], scale: SCALE };
    let (head, strip, foot) = (30, 16, 56);
    let (wide, high) = (4 * pw, head + 4 * (ph + strip) + foot);
    let mut img = vec![0u8; (wide * high * 4) as usize];
    for p in img.chunks_mut(4) { p.copy_from_slice(&[0x16, 0x14, 0x1a, 255]) }
    text(&mut img, wide, 8, 7, &format!("At the game's opening zoom, not enlarged (B2, coats of {date})"), 2, [0xf0, 0xe8, 0xd8]);
    // Dusk is shown at a third of the clear day's exposure, as in `scene`:
    // dim, not adapted back up to daylight.
    let mut day = 1.0;
    for (row, (sky_name, bare)) in [("clear", false), ("clear", true), ("dusk", false), ("dusk", true)].into_iter().enumerate() {
        let still = |stems: bool| {
            let mut sim = Sim::new(world(bare, stems), sky_of(sky_name));
            for _ in 0..3 { sim.step() }
            let view = Viewer::new().view_sim(&sim);
            (sim, view)
        };
        let ((sim, open), (_, stems)) = (still(false), still(!bare));
        r.set_sky(&sim.sky);
        r.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
        r.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
        if row == 0 {
            for _ in 0..40 { r.render(&open, &cam); }
            day = r.stats.exposure;
        }
        r.exposure.fixed = Some(if sky_name == "dusk" { day * 0.33 } else { day });
        for (col, (sp, name)) in [(ROE_I, "roe doe"), (FOX_I, "red fox"), (HARE_I, "brown hare"), (TIT_I, "great tit")].into_iter().enumerate() {
            let view = if sp == TIT_I { &stems } else { &open };
            let perch = if sp == TIT_I && !bare { STEM } else { GROUND };
            let mut wild = Wild::new(3, 10, 8);
            wild.tick = EPOCH + (3 * 365 + doy) * DAY;
            let ids: Vec<u32> = (0..10).map(|_| wild.place(sp, true, 1_500, 4_000, 3_000)).collect();
            let id = *ids.iter().find(|&&i| sp != FOX_I || coat(sp, doy, 1_500, i).1.iter().any(|m| m.0 == Mark::TailTip)).unwrap();
            let base = draw::animal_figure(&wild, &wild.animals[wild.index_of(id).unwrap()]);
            // Two of it: side on, and walking (or hopping) half away.
            let figs: Vec<_> = [([28.5, 36.5], [0.7071, -0.7071], Hint::Stand, 0), ([37.5, 27.5], if sp == TIT_I { [0.2, 0.98] } else { [-0.26, -0.966] }, if sp == TIT_I { Hint::Alert } else { Hint::Walk }, 60)].into_iter().enumerate().map(|(i, (at, facing, hint, phase))| {
                let mut f = base.clone();
                f.id = i as u64 + 1;
                f.at = [at[0], at[1], perch];
                f.facing = facing;
                f.hint = hint;
                f.phase = phase;
                f.joints = draw::joints(sp, &f, &|_, _| perch);
                r.set_figure_radii(f.id, draw::radii(sp, draw::growth(sp, &f)));
                f
            }).collect();
            r.set_living(Living::default());
            let ground = r.render(view, &cam);
            let mut px = Vec::new();
            for (i, f) in figs.iter().enumerate() {
                r.set_living(Living { figures: vec![f.clone()], ..Living::default() });
                px = r.render(view, &cam);
                // Every pixel the figure (or its shadow) changed: how far from
                // the ground there (ΔE, 1976), and how much lighter.
                let (mut n, mut de, mut dl, mut lo, mut hi) = (0u32, 0.0f32, 0.0f32, [u32::MAX; 2], [0u32; 2]);
                for (k, (p, g)) in px.chunks(4).zip(ground.chunks(4)).enumerate() {
                    if p == g { continue }
                    let (a, b) = (lab(p), lab(g));
                    let d: [f32; 3] = std::array::from_fn(|i| a[i] - b[i]);
                    n += 1; de += (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt(); dl += d[0];
                    let at = [k as u32 % pw, k as u32 / pw];
                    for q in 0..2 { lo[q] = lo[q].min(at[q]); hi[q] = hi[q].max(at[q] + 1) }
                }
                println!("{season} {sky_name} {} {name} {}: {} x {} screen px with shadow, mean dE {:.1}, dL {:+.1}", if bare { "earth" } else { "grass" }, ["side", "away"][i], hi[0] - lo[0], hi[1] - lo[1], de / n as f32, dl / n as f32);
            }
            let _ = px;
            r.set_living(Living { figures: figs, ..Living::default() });
            let px = r.render(view, &cam);
            let (x, y) = (col as u32 * pw, head + row as u32 * (ph + strip));
            text(&mut img, wide, x + 5, y + 4, &format!("{name}, {}, {}", if sky_name == "clear" { "day" } else { "dusk" }, if bare { "bare earth" } else { "grass" }), 1, [0xf0, 0xd0, 0x80]);
            blit(&mut img, wide, &px, pw, ph, x, y + strip);
        }
    }
    for (n, l) in [
        "SHOWN: coat, size and shape read from the wildlife sim's state on that date. Poses, places and light are scripted; ground is a still world.",
        "One side on, one walking half away (the tit: turned toward us, and on stems in the grass). Dusk: a low sun at a third of the day's exposure.",
        "4 screen pixels to a sprite pixel, the zoom the browser game opens at; view at 100 %. Figures under 8 sprite pixels",
        "are enlarged to 8, as in the game (here, the tit). Tiles rendered separately; text overlaid.",
    ].iter().enumerate() { text(&mut img, wide, 6, high - foot + 5 + 12 * n as u32, l, 1, [0xf0, 0xd0, 0x80]) }
    let path = format!("{out}/figure_lab-zoom-{season}.png");
    write_png(&path, wide, high, &img);
    println!("{path}");
}

/// `tit`: the great tit on bare earth from eight sides, in each thing it
/// does on its feet, close up, to check its few pixels. figure_lab-tit.png.
pub fn tit(out: &str) {
    let scale = 8;
    let (pw, ph) = (18 * scale, 16 * scale);
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(32, 32, 16, 7, t);
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &w.subs.clone());
    for y in 0..32 { for x in 0..32 { for z in 0..4 { w.set(x, y, z, soil) } } }
    let mut sim = Sim::new(w, sky_of("clear"));
    for _ in 0..10 { sim.step() }
    let view = Viewer::new().view_sim(&sim);
    let mut r = Renderer::new_headless(pw, ph).expect("GPU");
    r.set_sky(&sim.sky);
    r.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
    let (colours, marks) = coat(TIT_I, 181, 900, 1);
    let hints = [Hint::Stand, Hint::Alert, Hint::Graze, Hint::Hop, Hint::Rest, Hint::Sleep];
    let (wide, high) = (8 * pw, hints.len() as u32 * ph);
    let mut img = vec![0u8; (wide * high * 4) as usize];
    let cam = Camera { centre: [16, 16, GROUND as i32 + 1], scale };
    for _ in 0..30 { r.render(&view, &cam); }
    for (row, &hint) in hints.iter().enumerate() { for k in 0..8 {
        let a = k as f32 * std::f32::consts::FRAC_PI_4 - std::f32::consts::FRAC_PI_4;
        // (Set down off the pixel grid by a different amount each time.)
        let at = [16.0 + 0.13 * k as f32, 16.0 + 0.09 * row as f32, GROUND];
        let f = fv_draw::Figure { id: 1, plan: fv_draw::Plan::Bird, at, hint, phase: 18, size: 1.4, facing: [a.cos(), a.sin()], colours, marks: marks.clone(), shape: draw::shape(TIT_I), ..Default::default() };
        r.set_living(Living { figures: vec![f], ..Living::default() });
        let mut px = r.render(&view, &cam);
        text(&mut px, pw, 3, 3, &format!("{hint:?} {}", k * 45), 1, [255; 3]);
        blit(&mut img, wide, &px, pw, ph, k * pw, row as u32 * ph);
    } }
    write_png(&format!("{out}/figure_lab-tit.png"), wide, high, &img);
}

/// `legs`: the fox and the roe from eight sides, standing and through a
/// stride, close up, to check their legs. figure_lab-legs-<species>.png.
pub fn legs(out: &str) {
    for (sp, name, nw, nh) in [(FOX_I, "fox", 34, 26), (ROE_I, "roe", 40, 40)] {
        let scale = 4;
        let (pw, ph) = (nw * scale, nh * scale);
        let t = fv_core::units::celsius(15);
        let mut w = fv_core::world::World::new(32, 32, 16, 7, t);
        let soil = Cell::solid_of(SOIL, 1000, 150, t, &w.subs.clone());
        for y in 0..32 { for x in 0..32 { for z in 0..4 { w.set(x, y, z, soil) } } }
        let mut sim = Sim::new(w, sky_of("clear"));
        for _ in 0..3 { sim.step() }
        let view = Viewer::new().view_sim(&sim);
        let mut r = Renderer::new_headless(pw, ph).expect("GPU");
        r.set_sky(&sim.sky);
        r.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
        let mut wild = Wild::new(3, 10, 8);
        wild.tick = EPOCH + (3 * 365 + 14) * DAY;
        let id = wild.place(sp, true, 1_500, 4_000, 3_000);
        let base = draw::animal_figure(&wild, &wild.animals[wild.index_of(id).unwrap()]);
        let (wide, high) = (8 * pw, 6 * ph);
        let mut img = vec![0u8; (wide * high * 4) as usize];
        let cam = Camera { centre: [16, 16, GROUND as i32 + if sp == ROE_I { 4 } else { 1 }], scale };
        for _ in 0..30 { r.render(&view, &cam); }
        r.set_figure_radii(1, draw::radii(sp, draw::growth(sp, &base)));
        for row in 0..6u32 { for k in 0..8u32 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4 - std::f32::consts::FRAC_PI_4;
            let mut f = base.clone();
            f.id = 1;
            f.at = [16.0 + 0.13 * k as f32, 16.0 + 0.09 * row as f32, GROUND];
            f.facing = [a.cos(), a.sin()];
            (f.hint, f.phase) = if row == 0 { (Hint::Stand, 0) } else { (Hint::Walk, (row * 51) as u8) };
            f.joints = draw::joints(sp, &f, &|_, _| GROUND);
            r.set_living(Living { figures: vec![f], ..Living::default() });
            let px = r.render(&view, &cam);
            blit(&mut img, wide, &px, pw, ph, k * pw, row * ph);
        } }
        write_png(&format!("{out}/figure_lab-legs-{name}.png"), wide, high, &img);
    }
}
