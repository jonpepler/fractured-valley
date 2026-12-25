//! `coats <roe|hare|fox>`: one species through the year and through its
//! growing up, a tile each, as WO26's wildlife draws it: the animal is put
//! in its sim at that day and age, and its coat, size and shape are read
//! from there. Writes figure_lab-coats-<species>.png.

use crate::{blit, sky_of, text, write_png, GROUND};
use fv_core::{cell::Cell, sim::Sim, substance::{GRASS, SOIL}, view::Viewer};
use fv_draw::{Figure, Hint, Living, Mark};
use fv_render::{Camera, Renderer};
use fv_wildlife::{coat::coat, draw, sim::{Sim as Wild, EPOCH}, species::{FOX_I, HARE_I, ROE_I, TIT_I}, units::DAY};

/// The day of the year (0 = 1 January) as a date.
fn date(doy: u32) -> String {
    let mut d = doy;
    for (m, n) in [("Jan", 31), ("Feb", 28), ("Mar", 31), ("Apr", 30), ("May", 31), ("Jun", 30), ("Jul", 31), ("Aug", 31), ("Sep", 30), ("Oct", 31), ("Nov", 30), ("Dec", 31)] {
        if d < n { return format!("{} {m}", d + 1) }
        d -= n;
    }
    unreachable!()
}

fn age(d: u32) -> String {
    match d { 0 => "newborn".into(), 1 => "1 day".into(), 2..=20 => format!("{d} days"), 21..=111 => format!("{} weeks", (d + 3) / 7), _ => format!("{} months", (d as f32 / 30.4).round()) }
}

pub fn run(name: &str, out: &str) {
    // Grown animals on these days; young born on `born`, at these ages.
    let (sp, title, grown, born, ages): (u8, &str, &[u32], u32, &[u32]) = match name {
        "roe" => (ROE_I, "Roe deer (doe)", &[14, 105, 147, 195, 272, 330], 150, &[1, 30, 75, 105, 140, 200]),
        "hare" => (HARE_I, "Brown hare", &[14, 100, 180, 250, 330], 100, &[1, 15, 35, 70, 150]),
        "fox" => (FOX_I, "Red fox", &[14, 135, 195, 290], 73, &[0, 14, 28, 35, 42, 56, 100, 200]),
        n => panic!("coats is of roe, hare or fox, not {n}"),
    };
    // Each tile's size in native pixels, how much it's enlarged, and how
    // many go in a row.
    let (nw, nh, scale, cols): (u32, u32, u32, u32) = match name { "roe" => (56, 46, 4, 6), "hare" => (44, 28, 5, 5), _ => (52, 30, 5, 4) };
    let (pw, ph) = (nw * scale, nh * scale);
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(64, 64, 24, 7, t);
    let subs = w.subs.clone();
    let (soil, grass) = (Cell::solid_of(SOIL, 1000, 150, t, &subs), Cell::solid_of(GRASS, 1000, 400, t, &subs));
    // Bare earth where the animal stands: the smallest would be hidden in the grass.
    for y in 0..64i32 { for x in 0..64i32 {
        for z in 0..4 { w.set(x as usize, y as usize, z, soil) }
        if (x - y).abs() > 12 || (x + y - 64).abs() > 7 { w.set(x as usize, y as usize, 4, grass) }
    } }
    let mut sim = Sim::new(w, sky_of("clear"));
    for _ in 0..10 { sim.step() }
    let view = Viewer::new().view_sim(&sim);
    let mut r = Renderer::new_headless(pw, ph).expect("GPU");
    r.set_sky(&sim.sky);
    r.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
    r.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);

    let tiles: Vec<(u32, u32, bool)> = grown.iter().map(|&d| (d, 1_500, true)).chain(ages.iter().map(|&a| ((born + a) % 365, a, false))).collect();
    let rows = |n: usize| (n as u32).div_ceil(cols);
    let (head, strip, foot) = (30, 16, 68);
    let (rg, ry) = (rows(grown.len()), rows(ages.len()));
    let wide = (pw * cols).max(1000);
    let high = (head + (rg + ry) * (ph + strip) + foot).next_multiple_of(2);
    let mut img = vec![0u8; (wide * high * 4) as usize];
    for p in img.chunks_mut(4) { p.copy_from_slice(&[0x16, 0x14, 0x1a, 255]) }
    text(&mut img, wide, 8, 7, &format!("{title}: the year, and growing up (B2)"), 2, [0xf0, 0xe8, 0xd8]);
    for (i, &(doy, age_d, adult)) in tiles.iter().enumerate() {
        // The wildlife sim on that day, three years in, with one animal of that age.
        let mut wild = Wild::new(3, 10, 8);
        wild.tick = EPOCH + (3 * 365 + doy) * DAY;
        assert_eq!(wild.doy(), doy);
        // (Of ten placed, one marked as most are: a sixth of foxes have no white tail tip.)
        let ids: Vec<u32> = (0..10).map(|_| wild.place(sp, true, age_d, 4_000, 3_000)).collect();
        let id = *ids.iter().find(|&&i| sp != FOX_I || coat(sp, doy, age_d, i).1.iter().any(|m| m.0 == Mark::TailTip)).unwrap();
        let a = &wild.animals[wild.index_of(id).unwrap()];
        assert_eq!(a.age_d(wild.tick), age_d);
        let mut f = draw::animal_figure(&wild, a);
        // Stood on this ground, side on, whatever it was doing.
        f.at = [32.0, 32.0, GROUND];
        f.facing = [std::f32::consts::FRAC_1_SQRT_2, -std::f32::consts::FRAC_1_SQRT_2];
        f.hint = Hint::Stand;
        f.phase = 0;
        f.joints = draw::joints(sp, &f, &|_, _| GROUND);
        r.set_figure_radii(f.id, draw::radii(sp, draw::growth(sp, &f)));
        println!("{name} {} {}: size {:.2} cells, fur {:02x?}, marks {:02x?}", date(doy), if adult { "grown".into() } else { age(age_d) }, f.size, f.colours[3], f.marks);
        r.set_living(Living { figures: vec![f], ..Living::default() });
        let cam = Camera { centre: [32, 32, GROUND as i32 + if name == "roe" { 4 } else { 1 }], scale };
        let mut px = Vec::new();
        for _ in 0..if i == 0 { 40 } else { 1 } { px = r.render(&view, &cam) }
        if i == 0 { r.exposure.fixed = Some(r.stats.exposure); px = r.render(&view, &cam) }
        let (k, y0) = if adult { (i as u32, head) } else { ((i - grown.len()) as u32, head + rg * (ph + strip)) };
        let (x, y) = (k % cols * pw, y0 + k / cols * (ph + strip));
        text(&mut img, wide, x + 5, y + 4, &if adult { format!("grown, {}", date(doy)) } else { format!("{}, {}", age(age_d), date(doy)) }, 1, [0xf0, 0xd0, 0x80]);
        blit(&mut img, wide, &px, pw, ph, x, y + strip);
    }
    for (n, l) in [
        "SHOWN: coat, size and shape read from the wildlife sim's state (day of year, age, lean mass). NOT a filmed life: each animal",
        "is placed in the sim at that day and age. Pose and facing are scripted. Same midday light all year; ground is a still world.",
        "Dates and patterns are sourced (store: research/figure-looks-2026-12-22/coats.md); exact colours are",
        if sp == HARE_I { "as light as measured fur (6 captive hares) but about twice as tawny, by eye; the young's and the summer rump are estimates." } else { "estimates from the sources' words: no measurements were found." },
        "Figures under 8 screen pixels are enlarged to 8 (the game's rule). Tiles rendered separately; text overlaid.",
    ].iter().enumerate() { text(&mut img, wide, 6, high - foot + 5 + 12 * n as u32, l, 1, [0xf0, 0xd0, 0x80]) }
    let path = format!("{out}/figure_lab-coats-{name}.png");
    write_png(&path, wide, high, &img);
    println!("{path}");
}

/// `faces`: every kind and age coming toward us, by heading and by what it is
/// doing, by day. Writes figure_lab-faces.png.
pub fn faces(out: &str) {
    let who: [(&str, u8, u32, u32); 14] = [("Roe, July", ROE_I, 195, 1_500), ("Roe, January", ROE_I, 14, 1_500), ("Kid, 1 day", ROE_I, 151, 1), ("Kid, 6 weeks", ROE_I, 192, 42), ("Kid, 5 months", ROE_I, 300, 150),
        ("Fox, July", FOX_I, 195, 1_500), ("Fox, January", FOX_I, 14, 1_500), ("Cub, 5 weeks", FOX_I, 108, 35), ("Cub, 3 months", FOX_I, 163, 90),
        ("Hare", HARE_I, 180, 1_500), ("Leveret, 5 weeks", HARE_I, 135, 35), ("Great tit, flying", TIT_I, 135, 700), ("Person", 99, 0, 0), ("Child, 1.1 m", 98, 0, 0)];
    let mut shots: Vec<(String, f32, Hint, u8)> = [-135.0, -90.0, -60.0, -40.0, -20.0, 0.0, 30.0, 75.0, 110.0, 180.0].iter().map(|&a| (format!("walk {a:.0}"), a, Hint::Walk, 100)).collect();
    shots.extend([(Hint::Stand, "stand"), (Hint::Graze, "graze"), (Hint::Alert, "alert"), (Hint::Flee, "flee"), (Hint::Eat, "eat")].map(|(h, n)| (n.to_string(), 0.0, h, 0)));
    let (nw, nh, scale) = (36u32, 44u32, 4u32);
    let (pw, ph) = (nw * scale, nh * scale);
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(64, 64, 24, 7, t);
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &w.subs.clone());
    for y in 0..64 { for x in 0..64 { for z in 0..4 { w.set(x, y, z, soil) } } }
    let mut sim = Sim::new(w, sky_of("clear"));
    for _ in 0..10 { sim.step() }
    let view = Viewer::new().view_sim(&sim);
    let mut r = Renderer::new_headless(pw, ph).expect("GPU");
    r.set_sky(&sim.sky);
    r.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
    r.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
    let (wide, high) = (110 + shots.len() as u32 * (pw + 2), 20 + who.len() as u32 * (ph + 2));
    let mut img = [0x16, 0x14, 0x1a, 255].repeat((wide * high) as usize);
    for (k, s) in shots.iter().enumerate() { text(&mut img, wide, 114 + k as u32 * (pw + 2), 5, &s.0, 1, [0xf0, 0xd0, 0x80]) }
    for (n, &(name, sp, doy, age_d)) in who.iter().enumerate() {
        let y = 20 + n as u32 * (ph + 2);
        text(&mut img, wide, 4, y + 60, name, 1, [0xf0, 0xe8, 0xd8]);
        for (k, (_, deg, hint, phase)) in shots.iter().enumerate() {
            let a = std::f32::consts::FRAC_PI_4 - deg.to_radians();
            let facing = [a.cos(), a.sin()];
            let f = if sp >= 98 {
                Figure { id: 1, at: [32.0, 32.0, GROUND], facing, hint: *hint, phase: *phase, size: if sp == 99 { 17.0 } else { 11.0 }, colours: crate::pose::person_colours(2), ..Figure::default() }
            } else {
                let mut wild = Wild::new(3, 10, 8);
                wild.tick = EPOCH + (3 * 365 + doy) * DAY;
                let id = wild.place(sp, true, age_d, 4_000, 3_000);
                let mut f = draw::animal_figure(&wild, &wild.animals[wild.index_of(id).unwrap()]);
                (f.at, f.facing, f.hint, f.phase) = ([32.0, 32.0, GROUND], facing, *hint, *phase);
                if sp == TIT_I && *hint == Hint::Walk { (f.hint, f.at[2]) = (Hint::Fly, GROUND + 3.0) }
                f.joints = draw::joints(sp, &f, &|_, _| GROUND);
                f
            };
            r.set_living(Living { figures: vec![f], ..Living::default() });
            let px = r.render(&view, &Camera { centre: [32, 32, GROUND as i32 + if matches!(sp, 98 | 99) { 8 } else { 3 }], scale });
            blit(&mut img, wide, &px, pw, ph, 110 + k as u32 * (pw + 2), y);
        }
    }
    write_png(&format!("{out}/figure_lab-faces.png"), wide, high, &img);
}
