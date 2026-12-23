//! `flight [--slow N]`: WO24's simulated great tit (fv-body) flying from
//! post to post and to the ground, drawn as the game draws it (look B2,
//! tiny figures enlarged), in WO26's colours. Writes
//! figure_lab-flight-tit[-slowN].mp4 and a sheet of frames in a row.

use crate::{blit, sky_of, text, write_png};
use fv_body::{body::{Body, Build, Mode, Outcome}, fly::Stage, pose, units::CELL, wild::Posture, Act, Bodies};
use fv_core::{cell::Cell, scene::{bond_all, natural_bonds}, sim::Sim, substance::{GRASS, SOIL, WOOD}, view::Viewer};
use fv_draw::Living;
use fv_render::{Camera, Renderer};
use std::io::Write;
use std::process::{Command, Stdio};

fn um(x: f64) -> i64 { (x * CELL as f64) as i64 }

pub fn run(out: &str, slow: u32) {
    std::fs::create_dir_all(out).unwrap();
    const N: usize = 56;
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(N, N, 32, 7, t);
    let subs = w.subs.clone();
    let (soil, grass, wood) = (Cell::solid_of(SOIL, 1000, 150, t, &subs), Cell::solid_of(GRASS, 1000, 400, t, &subs), Cell::solid_of(WOOD, 1000, 120, t, &subs));
    for y in 0..N { for x in 0..N { for z in 0..4 { w.set(x, y, z, soil) } if x.abs_diff(12) + y.abs_diff(44) > 5 && x.abs_diff(33) + y.abs_diff(38) > 5 { w.set(x, y, 4, grass) } } }
    // Two posts, 1.2 m and 1.6 m over the ground (the last flight's line
    // passes clear of the first: it would fly into it).
    let (a, b) = ((20usize, 36usize, 16usize), (42, 14, 20));
    for (x, y, top) in [a, b] { for z in 4..top { w.set(x, y, z, wood) } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, sky_of("clear"));
    let mut bodies = Bodies::default();
    // About a gram of fat, 39 kJ (in µJ).
    let mut tit = Body::new(1, Build::GREAT_TIT, Build::GREAT_TIT.mass, [um(12.5), um(44.5), um(4.0)], 39_000_000_000);
    tit.facing = [707, -707];
    bodies.add(tit);
    let top = |p: (usize, usize, usize)| Act::FlyTo { goal: [um(p.0 as f64 + 0.5), um(p.1 as f64 + 0.5), um(p.2 as f64)] };
    // What it's told, and how long it waits first (ticks of 50 ms).
    let mut plan: std::collections::VecDeque<(u32, Act)> = [(14, top(a)), (12, Act::Posture(Posture::Alert)), (14, top(b)), (12, Act::Posture(Posture::Alert)), (14, Act::FlyTo { goal: [um(33.5), um(38.5), um(4.0)] })].into();

    const SCALE: u32 = 6;
    let (pw, ph) = (150 * SCALE, 84 * SCALE);
    let (head, foot) = (26u32, 76u32);
    let (iw, ih) = (pw, head + ph + foot);
    let mut r = Renderer::new_headless(pw, ph).expect("GPU");
    r.set_sky(&sim.sky);
    r.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
    r.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
    let cam = Camera { centre: [28, 28, 12], scale: SCALE };
    let tag = format!("{out}/figure_lab-flight-tit{}", if slow > 1 { format!("-slow{slow}") } else { String::new() });
    let mut ff = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{iw}x{ih}"), "-r", "40", "-i", "-",
               "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "14", "-preset", "veryfast", "-movflags", "+faststart", &format!("{tag}.mp4")])
        .stdin(Stdio::piped()).spawn().expect("ffmpeg");
    let (colours, marks) = fv_wildlife::coat::coat(fv_wildlife::species::TIT_I, 100, 900, 1);
    let mut viewer = Viewer::new();
    let mut wait = plan[0].0;
    let mut busy = false;
    let mut sheet: Vec<Vec<u8>> = Vec::new();
    let (cw, ch) = (34 * SCALE, 26 * SCALE);
    let mut left = 24; // ticks after the last landing
    for tick in 0..600u32 {
        sim.step();
        for (_, o) in bodies.step(&mut sim) { if tick > 0 { println!("tick {tick}: {o:?}"); busy = false; assert!(!matches!(o, Outcome::Refused | Outcome::Fell { .. }), "{o:?}") } }
        if !busy {
            if !plan.is_empty() {
                if wait == 0 {
                    let (_, act) = plan.pop_front().unwrap();
                    let flies = matches!(act, Act::FlyTo { .. });
                    busy = bodies.act(1, act, &mut sim).is_none() && flies;
                    wait = plan.front().map_or(0, |p| p.0);
                } else { wait -= 1 }
            } else if left == 0 { break } else { left -= 1 }
        }
        let view = viewer.view_sim(&sim);
        if tick < 8 { continue }
        let sub = 2 * slow;
        for s in 0..sub {
            let frac = s as f32 / sub as f32;
            let mut figs = pose::figures(&bodies.list, Some(&sim.world), sim.world.tick, frac);
            for f in &mut figs { f.colours = colours; f.marks = marks.clone(); f.shape = fv_wildlife::draw::shape(fv_wildlife::species::TIT_I) }
            let at = figs[0].at;
            r.set_living(Living { tick: sim.world.tick, figures: figs, ..Living::default() });
            let px = r.render(&view, &cam);
            let mut img = vec![0u8; (iw * ih * 4) as usize];
            for p in img.chunks_mut(4) { p.copy_from_slice(&[0x16, 0x14, 0x1a, 255]) }
            let (doing, air) = match &bodies.list[0].mode {
                Mode::Fly(f) => match f.stage { Stage::Crouch => ("crouching", true), Stage::Push => ("pushing off", true), Stage::Air if f.bound => ("wings folded", true), Stage::Air => ("flapping", true), _ => ("landing", true) },
                _ => ("perched", false),
            };
            text(&mut img, iw, 8, 6, &format!("Great tit: {doing}"), 2, [0xf0, 0xe8, 0xd8]);
            let speed = if slow > 1 { format!("1/{slow} speed") } else { "real speed".into() };
            text(&mut img, iw, iw - 16 * speed.len() as u32 - 8, 6, &speed, 2, [0xf0, 0xc8, 0x70]);
            blit(&mut img, iw, &px, pw, ph, 0, head);
            for (n, l) in [
                "SHOWN: simulated flight. Perch choice is scripted.",
                "Flap timing: zebra finch's. Wingbeat rate: estimate.",
                "Bird drawn about twice life size. Text overlaid.",
            ].iter().enumerate() { text(&mut img, iw, 6, head + ph + 6 + 22 * n as u32, l, 2, [0xf0, 0xd0, 0x80]) }
            ff.stdin.as_mut().unwrap().write_all(&img).unwrap();
            // The sheet: a close crop round the bird, frame after frame, from the second flight.
            if air && plan.len() == 2 {
                let (ox, oy) = (2.0 * (at[0] - at[1]) + 2.0, at[0] + at[1] - 2.0 * at[2] + 2.0);
                let c = cam.centre;
                let (gx, gy) = (150.0 / 2.0 - 2.0 * (c[0] - c[1]) as f32 - 2.0, 84.0 / 2.0 - (c[0] + c[1] - 2 * c[2]) as f32 - 2.0);
                let (x0, y0) = ((((gx + ox) as i32 * SCALE as i32) - cw as i32 / 2).clamp(0, (pw - cw) as i32) as u32, (((gy + oy) as i32 * SCALE as i32) - ch as i32 / 2).clamp(0, (ph - ch) as i32) as u32);
                let mut tile = Vec::with_capacity((cw * ch * 4) as usize);
                for y in 0..ch { let i = (((y0 + y) * pw + x0) * 4) as usize; tile.extend_from_slice(&px[i..i + (cw * 4) as usize]) }
                text(&mut tile, cw, 3, 3, doing, 1, [0xff, 0xff, 0xff]);
                sheet.push(tile);
            }
        }
    }
    drop(ff.stdin.take());
    assert!(ff.wait().unwrap().success());
    // Forty-eight, evenly through the flight.
    let sheet: Vec<Vec<u8>> = (0..48.min(sheet.len())).map(|i| sheet[i * sheet.len() / 48.min(sheet.len())].clone()).collect();
    let cols = 8u32;
    let rows = (sheet.len() as u32).div_ceil(cols);
    let (w, h) = (cols * cw, rows * ch);
    let mut img = vec![0u8; (w * h * 4) as usize];
    for (i, t) in sheet.iter().enumerate() { blit(&mut img, w, t, cw, ch, i as u32 % cols * cw, i as u32 / cols * ch) }
    write_png(&format!("{tag}-sheet.png"), w, h, &img);
    println!("{tag}.mp4");
}
