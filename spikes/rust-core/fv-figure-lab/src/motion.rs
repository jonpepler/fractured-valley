//! `motion <hare|tit>`: a small animal's moves, moment by moment, three ways:
//! the simulated body (fv-body) drawn much larger, so its shape can be
//! judged; the same body as the game draws it moved smoothly
//! (`Renderer::hold_poses` off); and held in key poses, as the game draws it.
//! Each is kept in the middle of its tile. Prints how long and high the body
//! and its held picture are (cells). Writes figure_lab-motion-<animal>.png.
//!
//! `motion film`: four of the moves over the ground at the browser game's
//! opening zoom, across the view and out of it, so each clip loops. Writes
//! figure_lab-motion-<move>.mp4.

use crate::{blit, sky_of, text, write_png, GROUND};
use fv_body::{body::{Body, Build}, units::CELL, Act, Bodies};
use fv_core::{cell::Cell, sim::Sim, substance::SOIL, view::{View, Viewer}, world::World};
use fv_draw::{Figure, Living};
use fv_render::{Camera, FigureLook, Renderer};
use fv_wildlife::{coat::coat, draw, species::{HARE_I, TIT_I}};

/// How many moments.
const N: usize = 12;
/// A tile: screen pixels.
const TILE: (u32, u32) = (152, 128);
const C: f32 = 40.0;

enum Go { Walk(i64), Fly }

fn world(nx: usize, ny: usize, nz: usize) -> World {
    let t = fv_core::units::celsius(15);
    let mut w = World::new(nx, ny, nz, 7, t);
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &w.subs.clone());
    for y in 0..ny { for x in 0..nx { for z in 0..GROUND as usize { w.set(x, y, z, soil) } } }
    w
}

/// The body's figures at `n` moments, `every` seconds apart, once it is well under way.
fn moments(n: usize, build: Build, go: &Go, way: [i64; 2], after: u32, every: f32) -> Vec<(Figure, u64, f32)> {
    const SPAN: usize = 120;
    let mut sim = Sim::new(world(SPAN, SPAN, 28), sky_of("clear"));
    let mut bodies = Bodies::default();
    let from = way.map(|w| match w { 1 => 6, _ => SPAN as i64 - 6 } * CELL + CELL / 2);
    let to = way.map(|w| match w { 1 => SPAN as i64 - 6, _ => 6 } * CELL + CELL / 2);
    let store = if matches!(go, Go::Fly) { 39_000_000_000 } else { 1_000_000_000_000 };
    let mut b = Body::new(1, build, build.mass, [from[0], from[1], GROUND as i64 * CELL], store);
    b.facing = way.map(|w| w * 707);
    bodies.add(b);
    for _ in 0..4 { sim.step(); bodies.step(&mut sim); }
    let act = match go { Go::Walk(mm_s) => Act::WalkTo { goal: to, speed: mm_s * 50 }, Go::Fly => Act::FlyTo { goal: [to[0], to[1], GROUND as i64 * CELL] } };
    assert!(bodies.act(1, act, &mut sim).is_none(), "won't go");
    for _ in 0..after { sim.step(); bodies.step(&mut sim); }
    let mut at = 0;
    (0..n).map(|i| {
        let t = i as f32 * every / 0.05;
        while at < t as u32 { sim.step(); bodies.step(&mut sim); at += 1 }
        let frac = t.fract();
        (bodies.figures(Some(&sim.world), sim.world.tick, frac).remove(0), sim.world.tick, frac)
    }).collect()
}

/// Moved so its middle is over the middle of the field, `up` over the ground, `times` as large.
fn middle(f: &Figure, times: f32, up: Option<f32>) -> Figure {
    let mut g = f.clone();
    g.at = [C, C, up.map_or(f.at[2], |u| GROUND + u)];
    for (j, o) in g.joints.iter_mut().zip(&f.joints) { *j = std::array::from_fn(|k| g.at[k] + (o[k] - f.at[k]) * times) }
    g.size *= times;
    g
}

struct Drawer { r: Renderer, cam: Camera, view: View }
impl Drawer {
    fn new(view: View, sim: &Sim, scale: u32, z: i32, look: FigureLook, hold: bool) -> Drawer {
        let mut r = Renderer::new_headless(TILE.0, TILE.1).expect("GPU");
        r.set_sky(&sim.sky);
        r.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
        r.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
        r.set_figure_look(look);
        r.hold_poses = hold;
        Drawer { r, cam: Camera { centre: [C as i32, C as i32, z], scale }, view }
    }
    fn draw(&mut self, f: Option<Figure>, tick: u64, frac: f32) -> Vec<u8> {
        // (The field's own clock stands still.)
        self.r.time_offset_s = (tick as f32 + frac) * 0.05;
        self.r.set_living(Living { tick, figures: f.into_iter().collect(), ..Living::default() });
        self.r.render(&self.view, &self.cam)
    }
}

/// How wide and high what differs is, screen pixels.
fn extent(a: &[u8], b: &[u8]) -> (u32, u32) {
    let on: Vec<(u32, u32)> = a.chunks(4).zip(b.chunks(4)).enumerate()
        // (Not its shadow: that only darkens a little.)
        .filter(|(_, (a, b))| (0..3).map(|k| a[k].abs_diff(b[k]) as u32).sum::<u32>() > 60).map(|(i, _)| (i as u32 % TILE.0, i as u32 / TILE.0)).collect();
    let span = |v: Vec<u32>| v.iter().max().map_or(0, |m| m - v.iter().min().unwrap() + 1);
    (span(on.iter().map(|p| p.0).collect()), span(on.iter().map(|p| p.1).collect()))
}

pub fn run(name: &str, out: &str) {
    let (right, toward, away) = ([1, -1], [1, 1], [-1, -1]);
    let (build, sp, moves) = match name {
        "hare" => (Build::HARE, HARE_I, vec![
            ("Half-bound, 2.5 m/s", Go::Walk(2_500), right, 30, 0.0333), ("Gallop, 6 m/s", Go::Walk(6_000), right, 16, 0.0225),
            ("Gallop toward us, 6 m/s", Go::Walk(6_000), toward, 16, 0.0225), ("Gallop away, 6 m/s", Go::Walk(6_000), away, 16, 0.0225)]),
        "tit" => (Build::GREAT_TIT, TIT_I, vec![
            ("Hopping, 0.2 m/s", Go::Walk(200), right, 16, 0.0333), ("Flying", Go::Fly, right, 16, 0.05),
            ("Flying toward us", Go::Fly, toward, 16, 0.05), ("Flying away", Go::Fly, away, 16, 0.05)]),
        n => panic!("motion is of hare or tit, not {n}"),
    };
    // How much larger the body is.
    let times: f32 = if name == "tit" { 22.0 } else { 6.0 };
    let (colours, marks) = coat(sp, 181, 1_500, 1);
    let field = Sim::new(world(2 * C as usize, 2 * C as usize, 48), sky_of("clear"));
    let mut field = field;
    for _ in 0..3 { field.step() }
    let view = || Viewer::new().view_sim(&field);
    let (scale, big_z) = (8, 14);
    let mut body = Drawer::new(view(), &field, 1, big_z, FigureLook::Current, false);
    let mut smooth = Drawer::new(view(), &field, scale, 6, FigureLook::default(), false);
    let mut held = Drawer::new(view(), &field, scale, 6, FigureLook::default(), true);
    let left = 110;
    let (w, row) = (left + N as u32 * (TILE.0 + 2), TILE.1 + 2);
    let h = 26 + moves.len() as u32 * (3 * row + 26) + 80;
    let mut img = [0x16, 0x14, 0x1a, 255].repeat((w * h) as usize);
    text(&mut img, w, 6, 6, &format!("{}: the simulated body and the game's drawing of it", if name == "hare" { "Brown hare" } else { "Great tit" }), 2, [0xf0, 0xe8, 0xd8]);
    let mut y = 26;
    for (what, go, way, after, every) in &moves {
        text(&mut img, w, 6, y + 6, &format!("{what}: {N} moments, {:.0} ms apart", every * 1000.0), 2, [0xf0, 0xc8, 0x70]);
        y += 26;
        for (n, (f, tick, frac)) in moments(N, build, go, *way, *after, *every).iter().enumerate() {
            let mut f = f.clone();
            f.colours = colours; f.marks = marks.clone(); f.shape = draw::shape(sp);
            let flying = matches!(go, Go::Fly);
            let x = left + n as u32 * (TILE.0 + 2);
            let mut seen = Vec::new();
            for (k, d) in [&mut body, &mut smooth, &mut held].into_iter().enumerate() {
                let g = if k == 0 { middle(&f, times, Some(if flying { 10.0 } else { (f.at[2] - GROUND) * times })) } else { middle(&f, 1.0, flying.then_some(1.8)) };
                let none = d.draw(None, *tick, *frac);
                let px = d.draw(Some(g), *tick, *frac);
                let (a, b) = extent(&px, &none);
                // Along: 2.83 native pixels a cell; up: 2.
                let per = if k == 0 { times } else { scale as f32 };
                seen.push((a as f32 / 2.83 / per, b as f32 / 2.0 / per));
                blit(&mut img, w, &px, TILE.0, TILE.1, x, y + k as u32 * row);
            }
            println!("{what} {n:2}: {:?} phase {:3}; body {:.1} x {:.1}, smooth {:.1} x {:.1}, held {:.1} x {:.1}", f.hint, f.phase, seen[0].0, seen[0].1, seen[1].0, seen[1].1, seen[2].0, seen[2].1);
        }
        for (k, l) in [["Body", if name == "tit" { "22x larger" } else { "6x larger" }], ["In game,", "smooth"], ["In game,", "held"]].iter().enumerate() { for (i, l) in l.iter().enumerate() { text(&mut img, w, 6, y + k as u32 * row + 50 + 14 * i as u32, l, 1, [0xd0, 0xd0, 0xd0]) } }
        y += 3 * row;
    }
    for (n, l) in ["SIMULATED: the body and its gait or flight (fv-body). SCRIPTED: where it goes and how fast.",
        "HAND-DRAWN: the row marked held. EXAGGERATED there: ears, head, how high a hop goes; a tit is drawn twice life size.",
        "Kept in the middle of each tile, over flat bare ground. Game rows: twice the browser game's opening zoom."].iter().enumerate() { text(&mut img, w, 6, y + 8 + 22 * n as u32, l, 2, [0xf0, 0xd0, 0x80]) }
    write_png(&format!("{out}/figure_lab-motion-{name}.png"), w, h, &img);
}

/// `motion feet`: where the running hare's hind and fore feet are, by phase:
/// along from its middle and up (cells), the body's and by height which are down.
pub fn feet() {
    use fv_draw::quadruped as Q;
    for (mm, after) in [(2_500, 30), (6_000, 16)] {
        println!("{mm} mm/s: phase | hind along, up | fore along, up | hips and shoulders up, how far apart");
        let mut last: Option<[f32; 2]> = None;
        for (f, tick, frac) in moments(24, Build::HARE, &Go::Walk(mm), [1, -1], after, 0.0125) {
            let along = |p: [f32; 3]| (p[0] - f.at[0]) * f.facing[0] + (p[1] - f.at[1]) * f.facing[1];
            let j = &f.joints;
            let foot = |l: [usize; 4]| (along(j[l[3]]), j[l[3]][2] - GROUND);
            let (bl, br, fl, fr) = (foot(Q::BL), foot(Q::BR), foot(Q::FL), foot(Q::FR));
            let jump = last.map_or(0.0, |l| (bl.0 - l[0]).hypot(bl.1 - l[1]));
            last = Some([bl.0, bl.1]);
            println!("{tick}+{frac:.2} {:3} | L {:5.2} {:4.2}  R {:5.2} {:4.2} | L {:5.2} {:4.2}  R {:5.2} {:4.2} | {:.2} {:.2} {:.2} | hind moved {jump:.2}", f.phase, bl.0, bl.1, br.0, br.1, fl.0, fl.1, fr.0, fr.1, j[Q::HIPS][2] - GROUND, j[Q::SHOULDERS][2] - GROUND, along(j[Q::SHOULDERS]) - along(j[Q::HIPS]));
        }
    }
}

const FPS: u32 = 30;

/// `motion film [--only MOVE]`.
pub fn film(out: &str, only: Option<&str>) {
    std::fs::create_dir_all(out).unwrap();
    // (What it's called, how wide the picture is, how many times over, and
    // how long it takes to come and go, s.)
    for (file, title, build, sp, go, wide, times, seconds) in [
        ("hare-half-bound", "Brown hare, half-bound, 2.5 m/s", Build::HARE, HARE_I, Go::Walk(2_500), 960u32, 2, 8),
        ("hare-gallop", "Brown hare, gallop, 6 m/s", Build::HARE, HARE_I, Go::Walk(6_000), 960, 4, 4),
        ("tit-hop", "Great tit, hopping, 0.2 m/s, about 3 hops a second", Build::GREAT_TIT, TIT_I, Go::Walk(200), 960, 1, 54),
        ("tit-flight", "Great tit, flying", Build::GREAT_TIT, TIT_I, Go::Fly, 960, 4, 5),
    ] {
        if only.is_some_and(|o| o != file) { continue }
        const SPAN: usize = 120;
        let (scale, high, foot) = (4u32, 300u32, 84u32);
        let mut field = Sim::new(world(SPAN, SPAN, 28), sky_of("clear"));
        for _ in 0..3 { field.step() }
        let view = Viewer::new().view_sim(&field);
        let mut r = Renderer::new_headless(wide, high).expect("GPU");
        r.set_sky(&field.sky);
        r.exposure.sky_w_m2 = Some((field.sky.sun_w_m2 + field.sky.sky_w_m2) as f32);
        r.sky_light_w_m2 = Some(field.sky.sky_w_m2 as f32);
        let middle = SPAN as i32 / 2;
        let cam = Camera { centre: [middle, middle, 8], scale };
        let (colours, marks) = coat(sp, 181, 1_500, 1);
        let (iw, ih) = (960, 28 + high + foot);
        let path = format!("{out}/figure_lab-motion-{file}.mp4");
        let mut ff = std::process::Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{iw}x{ih}"), "-r", &FPS.to_string(), "-i", "-",
                   "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "14", "-preset", "veryfast", "-movflags", "+faststart", &path])
            .stdin(std::process::Stdio::piped()).spawn().expect("ffmpeg");
        // From well before it comes in to well after it has gone (it stops
        // when it gets there, off the view).
        let far = |f: &Figure| (f.at[0] - f.at[1]) * 2.0 * scale as f32;
        let edge = wide as f32 / 2.0 + 12.0 * scale as f32;
        let mut frames: Vec<_> = moments(seconds * FPS as usize, build, &go, [1, -1], 0, 1.0 / FPS as f32).into_iter().filter(|(f, ..)| far(f).abs() < edge).collect();
        // (How fast it goes and how often it steps, over the whole crossing.)
        let gone = { let (a, b) = (&frames[0].0, &frames.last().unwrap().0); (a.at[0] - b.at[0]).hypot(a.at[1] - b.at[1]) / 10.0 };
        let steps = frames.windows(2).filter(|w| w[1].0.phase < w[0].0.phase / 2).count();
        let took = (frames.len() - 1) as f32 / FPS as f32;
        println!("{file}: {:.2} m/s, {:.2} strides, hops or wingbeats a second, {:.1} cm each", gone / took, steps as f32 / took, 100.0 * gone / steps.max(1) as f32);
        // A hopping tit would take 40 s to cross: ten of them, in the middle.
        if file == "tit-hop" { let cut = frames.len() / 2 - 5 * FPS as usize; frames.drain(..cut); frames.truncate(10 * FPS as usize) } else {
        assert!(far(&frames[0].0) < 8.0 * scale as f32 - wide as f32 / 2.0 && far(&frames.last().unwrap().0) > wide as f32 / 2.0 - 8.0 * scale as f32, "{file}: it doesn't cross the whole view");
        }
        let up: Vec<f32> = frames.iter().filter(|(f, ..)| far(f).abs() < wide as f32 / 2.0).map(|(f, ..)| (f.at[2] - GROUND) * 10.0).collect();
        let up = (up.iter().copied().fold(f32::MAX, f32::min), up.iter().copied().fold(0.0, f32::max));
        let mut one = Vec::new();
        for (f, tick, frac) in frames {
            let mut f = f;
            f.colours = colours; f.marks = marks.clone(); f.shape = draw::shape(sp);
            r.time_offset_s = (tick as f32 + frac) * 0.05;
            r.set_living(Living { tick, figures: vec![f], ..Living::default() });
            let px = r.render(&view, &cam);
            let mut img = [0x16, 0x14, 0x1a, 255].repeat((iw * ih) as usize);
            text(&mut img, iw, 6, 7, title, 2, [0xf0, 0xe8, 0xd8]);
            blit(&mut img, iw, &px, wide, high, (iw - wide) / 2, 28);
            for (n, l) in ["SIMULATED: the body and its moves. SCRIPTED: where it goes.", "DRAWN: from the body itself, smoothly, every frame.",
                &match file {
                    "tit-hop" => "EXAGGERATED: its size, about twice life.".to_string(),
                    "tit-flight" => format!("{:.0} to {:.0} cm up. EXAGGERATED: it and its shadow, twice life.", up.0, up.1),
                    _ => "EXAGGERATED: ears, 1.4 times life.".to_string(),
                }].iter().enumerate() { text(&mut img, iw, 6, 28 + high + 8 + 24 * n as u32, l, 2, [0xf0, 0xd0, 0x80]) }
            one.push(img);
        }
        use std::io::Write;
        for _ in 0..times { for img in &one { ff.stdin.as_mut().unwrap().write_all(img).unwrap() } }
        drop(ff.stdin.take());
        assert!(ff.wait().unwrap().success());
        println!("{path}: {:.1} s", (one.len() * times) as f32 / FPS as f32);
    }
}

/// `motion cost`: what drawing thirty small animals on the move costs, held
/// and smooth: the figures' own CPU time and the whole frame.
pub fn cost() {
    let mut field = Sim::new(world(80, 80, 28), sky_of("clear"));
    for _ in 0..3 { field.step() }
    let view = Viewer::new().view_sim(&field);
    let kinds = [(Build::HARE, HARE_I, Go::Walk(2_500)), (Build::GREAT_TIT, TIT_I, Go::Fly), (Build::FOX, fv_wildlife::species::FOX_I, Go::Walk(1_000))];
    let kinds: Vec<_> = kinds.iter().map(|(b, sp, go)| (*sp, moments(60, *b, go, [1, -1], 10, 1.0 / FPS as f32))).collect();
    for hold in [true, false, true, false] {
        let mut r = Renderer::new_headless(1280, 720).expect("GPU");
        r.set_sky(&field.sky);
        r.hold_poses = hold;
        let cam = Camera { centre: [40, 40, 8], scale: 4 };
        let (mut figs, mut whole, mut bones, mut new, mut last) = (0.0f32, 0.0f64, 0, 0, Vec::new());
        for i in 0..60 {
            let figures = (0..30).map(|n| {
                let (sp, m) = &kinds[n % 3];
                let (f, ..) = &m[i];
                let mut g = middle(f, 1.0, None);
                let to = [10.0 + (n % 6) as f32 * 11.0 - C, 10.0 + (n / 6) as f32 * 13.0 - C];
                for p in g.joints.iter_mut().chain(std::iter::once(&mut g.at)) { p[0] += to[0]; p[1] += to[1] }
                let (c, marks) = coat(*sp, 181, 1_500, 1);
                g.id = n as u64 + 1; g.colours = c; g.marks = marks; g.shape = draw::shape(*sp);
                g
            }).collect();
            r.time_offset_s = i as f32 / FPS as f32;
            r.set_living(Living { tick: 0, figures, ..Living::default() });
            let t = std::time::Instant::now();
            let px = r.render(&view, &cam);
            whole += t.elapsed().as_secs_f64() * 1e3;
            figs += r.stats.figure_cpu_us; bones += r.stats.bones;
            new += (px != last) as usize; last = px;
        }
        println!("{}: figures {:.0} us of CPU a frame, {} pieces; the whole frame {:.1} ms; {new} of 60 frames differ from the last", if hold { "held  " } else { "smooth" }, figs / 60.0, bones / 60, whole / 60.0);
    }
}
