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
use fv_core::{cell::Cell, sim::Sim, substance::{LEAVES, SOIL, WOOD}, view::{View, Viewer}, world::World};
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
    let from = way.map(|w| match w { 1 => 6, 0 => SPAN as i64 / 2, _ => SPAN as i64 - 6 } * CELL + CELL / 2);
    let to = way.map(|w| match w { 1 => SPAN as i64 - 6, 0 => SPAN as i64 / 2, _ => 6 } * CELL + CELL / 2);
    let store = if matches!(go, Go::Fly) { 39_000_000_000 } else { 1_000_000_000_000 };
    let mut b = Body::new(1, build, build.mass, [from[0], from[1], GROUND as i64 * CELL], store);
    b.facing = way.map(|w| w * if way.contains(&0) { 1_000 } else { 707 });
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

/// Who comes toward us, how, how many times its body is drawn, and at what
/// zoom the game's drawing of it is.
fn comers() -> Vec<(&'static str, &'static str, Build, Option<u8>, Go, u32, f32, f32, u32)> {
    use fv_wildlife::species::{FOX_I, ROE_I};
    vec![("roe", "Roe deer, 1.1 m/s", Build::DEER, Some(ROE_I), Go::Walk(1_100), 40, 0.1, 2.5, 4),
        ("fox", "Red fox, 1.2 m/s", Build::FOX, Some(FOX_I), Go::Walk(1_200), 40, 0.075, 4.0, 8),
        ("hare", "Brown hare, 2.5 m/s", Build::HARE, Some(HARE_I), Go::Walk(2_500), 30, 0.05, 6.0, 8),
        ("tit-hop", "Great tit hopping, 0.2 m/s", Build::GREAT_TIT, Some(TIT_I), Go::Walk(200), 16, 0.05, 20.0, 8),
        ("tit-fly", "Great tit flying", Build::GREAT_TIT, Some(TIT_I), Go::Fly, 16, 0.05, 20.0, 8),
        ("person", "Person, 1.3 m/s", Build::PERSON, None, Go::Walk(1_300), 40, 0.12, 1.5, 4)]
}

fn dress(f: &Figure, sp: Option<u8>) -> Figure {
    let mut f = f.clone();
    match sp {
        Some(sp) => { (f.colours, f.marks) = coat(sp, 181, 1_500, 1); f.shape = draw::shape(sp) }
        None => f.colours = crate::pose::person_colours(1),
    }
    f
}

/// `motion toward`: each of [`comers`] coming straight toward us and at a
/// slant, eight moments of each: the simulated body larger, and the game's
/// drawing. Writes figure_lab-motion-toward.png.
pub fn toward(out: &str) {
    std::fs::create_dir_all(out).unwrap();
    let mut field = Sim::new(world(2 * C as usize, 2 * C as usize, 64), sky_of("clear"));
    for _ in 0..3 { field.step() }
    let (tw, th, n) = (150u32, 170u32, 8usize);
    let who = comers();
    let (w, h) = (90 + 2 * n as u32 * (tw + 2), who.len() as u32 * (2 * (th + 2) + 24));
    let mut img = [0x16, 0x14, 0x1a, 255].repeat((w * h) as usize);
    let mut y = 0;
    for (name, title, build, sp, go, after, every, times, scale) in &who {
        text(&mut img, w, 6, y + 5, title, 2, [0xf0, 0xc8, 0x70]);
        y += 24;
        let drawer = |scale: u32, z: i32, look| { let mut d = Drawer::new(Viewer::new().view_sim(&field), &field, scale, z, look, false); d.r = resized(&field, look, tw, th); d };
        let mut body = drawer(1, 12, FigureLook::Current);
        let mut game = drawer(*scale, match *name { "person" => 12, "roe" => 8, _ => 6 }, FigureLook::default());
        for (k, way) in [[1, 1], [1, 0]].into_iter().enumerate() {
            for (i, (f, tick, frac)) in moments(n, *build, go, way, *after, *every).iter().enumerate() {
                let f = dress(f, *sp);
                let flying = matches!(go, Go::Fly);
                let x = 90 + (k * n + i) as u32 * (tw + 2);
                let g = middle(&f, *times, Some(if flying { 10.0 } else { (f.at[2] - GROUND) * times }));
                blit(&mut img, w, &body.draw(Some(g), *tick, *frac), tw, th, x, y);
                blit(&mut img, w, &game.draw(Some(middle(&f, 1.0, flying.then_some(1.8))), *tick, *frac), tw, th, x, y + th + 2);
            }
        }
        y += 2 * (th + 2);
    }
    write_png(&format!("{out}/figure_lab-motion-toward.png"), w, h, &img);
}

/// The body's figures every frame as it comes toward us, `slant` thousandths
/// of a right angle off straight, passing the middle half way through.
fn coming(n: usize, build: Build, go: &Go, slant: i64, every: f32) -> Vec<(Figure, u64, f32)> {
    let a = std::f64::consts::FRAC_PI_4 - slant as f64 / 1_000.0 * std::f64::consts::FRAC_PI_2;
    let dir = [a.cos(), a.sin()];
    let speed = match go { Go::Walk(mm_s) => *mm_s as f64 / 100.0, Go::Fly => 60.0 };
    // (Under way for a second first.)
    let half = speed * (n as f64 * every as f64 * 0.5 + 1.0);
    let at = |k: f64| dir.map(|d| ((C as f64 * 2.0 + d * k) * CELL as f64) as i64);
    let mut sim = Sim::new(world(160, 160, 28), sky_of("clear"));
    let mut bodies = Bodies::default();
    let store = if build.wing().is_some() { 39_000_000_000 } else { 1_000_000_000_000 };
    let from = at(-half.min(70.0));
    let mut b = Body::new(1, build, build.mass, [from[0], from[1], GROUND as i64 * CELL], store);
    b.facing = dir.map(|d| (d * 1_000.0) as i64);
    bodies.add(b);
    for _ in 0..4 { sim.step(); bodies.step(&mut sim); }
    let to = at(76.0);
    let act = match go { Go::Walk(mm_s) => Act::WalkTo { goal: to, speed: mm_s * 50 }, Go::Fly => Act::FlyTo { goal: [to[0], to[1], GROUND as i64 * CELL] } };
    assert!(bodies.act(1, act, &mut sim).is_none(), "won't go");
    for _ in 0..20 { sim.step(); bodies.step(&mut sim); }
    let mut at = 0;
    (0..n).map(|i| {
        let t = i as f32 * every / 0.05;
        while at < t as u32 { sim.step(); bodies.step(&mut sim); at += 1 }
        (bodies.figures(Some(&sim.world), sim.world.tick, t.fract()).remove(0), sim.world.tick, t.fract())
    }).collect()
}

/// As [`coming`], round a whole circle in `n` frames, from going right, past
/// straight toward us, aimed afresh every tick.
fn rounding(n: usize, build: Build, speed: i64, every: f32) -> Vec<(Figure, u64, f32)> {
    let mut sim = Sim::new(world(160, 160, 28), sky_of("clear"));
    let mut bodies = Bodies::default();
    let ticks = n as f32 * every / 0.05;
    let way = |t: f32| { let a = std::f32::consts::FRAC_PI_4 * (-1.0 + 8.0 * (t / ticks).clamp(0.0, 1.0)); [a.cos(), a.sin()] };
    let mut b = Body::new(1, build, build.mass, [80 * CELL, 80 * CELL, GROUND as i64 * CELL], 1_000_000_000_000);
    b.facing = way(0.0).map(|d| (d * 1_000.0) as i64);
    bodies.add(b);
    let mut at = 0;
    // (Going right for a second first.)
    let mut step = |t: u32, sim: &mut Sim, bodies: &mut Bodies| {
        let (d, p) = (way(t as f32 - 20.0), bodies.list[0].pos);
        bodies.act(1, Act::WalkTo { goal: [p[0] + (d[0] * 20.0 * CELL as f32) as i64, p[1] + (d[1] * 20.0 * CELL as f32) as i64], speed: speed * 50 }, sim);
        sim.step(); bodies.step(sim);
    };
    while at < 20 { step(at, &mut sim, &mut bodies); at += 1 }
    (0..n).map(|i| {
        let t = i as f32 * every / 0.05;
        while at < 20 + t as u32 { step(at, &mut sim, &mut bodies); at += 1 }
        (bodies.figures(Some(&sim.world), sim.world.tick, t.fract()).remove(0), sim.world.tick, t.fract())
    }).collect()
}

/// As [`coming`], straight toward us, posed as the wildlife simulation's own
/// animals are, not by the simulated body: at one even speed on the flat.
fn posed(n: usize, sp: u8, mm_s: f32, every: f32) -> Vec<(Figure, u64, f32)> {
    use fv_draw::{standin, Hint, Plan};
    let size = 0.1 * match sp { fv_wildlife::species::ROE_I => 115.0, _ => 68.0 };
    let (way, speed) = ([std::f32::consts::FRAC_1_SQRT_2; 2], mm_s / 100.0);
    let (g, p) = standin::gait_shaped(Plan::Quadruped, size, Hint::Walk, &draw::shape(sp));
    (0..n).map(|i| {
        let t = i as f32 * every;
        let gone = speed * t;
        let mut f = Figure { id: 1, plan: Plan::Quadruped, at: [C + gone * way[0], C + gone * way[1], GROUND], hint: Hint::Walk, phase: ((gone / (g * p)).fract() * 256.0) as u8, size, facing: way, ..Figure::default() };
        f = dress(&f, Some(sp));
        f.joints = draw::joints(sp, &f, &|_, _| GROUND);
        (f, (t / 0.05) as u64, (t / 0.05).fract())
    }).collect()
}

/// `motion comers --out DIR [--only NAME] [--game] [--turns]`: 320 x 300 frames,
/// lossless, for a before-and-after film of each of [`comers`]. Straight
/// toward us and at a slant: down the browser game's opening view at real
/// speed ("far"), then kept in the middle at twice its zoom and a third of the
/// speed ("near"). Straight, "grass": in a meadow; "dusk": a third as bright.
/// "turn": round a whole circle, kept in the middle, at real speed; "duskturn": the same at dusk. "posed":
/// toward us as the wildlife simulation poses its own. (`--turns`: these three; "duskturn" only then.) With each,
/// but with `--game`, the simulated body larger, in time with it ("body").
/// Writes <name>-<way>-<shot>[body].mkv.
pub fn coming_film(out: &str, only: Option<&str>, no_body: bool, turns: bool) {
    use std::io::Write;
    std::fs::create_dir_all(out).unwrap();
    let (w, h) = (320u32, 300u32);
    let grass = || { let mut m = world(160, 160, 40); let g = Cell::solid_of(fv_core::substance::GRASS, 1000, 400, fv_core::units::celsius(15), &m.subs.clone()); for y in 0..160 { for x in 0..160 { m.set(x, y, GROUND as usize, g) } } m };
    for (name, _, build, sp, go, _, _, times, scale) in comers() {
        if only.is_some_and(|o| o != name) { continue }
        // (As long as the whole of it is in the view.)
        let far = match name { "hare" => 50, "person" => 46, "tit-fly" => 34, _ => 84 };
        let mut shots = vec![("straight", "far", 1.0, far), ("straight", "near", 3.0, 90), ("slant", "far", 1.0, far), ("slant", "near", 3.0, 90)];
        if name != "tit-hop" { shots.extend([("straight", "grass", 1.0, far), ("straight", "dusk", 1.0, far)]) }
        if matches!(name, "roe" | "fox" | "hare" | "person") { shots.extend([("round", "turn", 1.0, 240), ("round", "duskturn", 1.0, 240)]) }
        if matches!(name, "roe" | "fox") { shots.push(("straight", "posed", 1.0, 120)) }
        for (way, shot, slow, n) in shots {
            if turns && !matches!(shot, "turn" | "duskturn" | "posed") { continue }
            if !turns && shot == "duskturn" { continue }
            let every = 1.0 / FPS as f32 / slow;
            let list = if shot == "posed" { posed(n, sp.unwrap(), match go { Go::Walk(v) => v as f32, _ => 0.0 }, every) } else if way == "round" { rounding(n, build, match go { Go::Walk(v) => v, _ => 0 }, every) } else { coming(n, build, &go, if way == "slant" { 220 } else { 0 }, every) };
            for large in [false, true] {
                if large && (no_body || matches!(shot, "grass" | "dusk" | "duskturn")) { continue }
                let sky = if shot.starts_with("dusk") { "dusk" } else { "clear" };
                let mut field = Sim::new(if shot == "grass" { grass() } else { world(160, 160, 40) }, sky_of(sky));
                for _ in 0..3 { field.step() }
                let middle = matches!(shot, "near" | "turn" | "duskturn" | "posed") || large;
                let look = if large { FigureLook::Current } else { FigureLook::default() };
                let z = GROUND as i32 + if large { 10 } else { match name { "person" => 8, "roe" => 4, _ => 1 } };
                let cam = Camera { centre: [80, 80, z], scale: if large { 2 } else if middle { scale } else { 4 } };
                let view = Viewer::new().view_sim(&field);
                let mut r = resized(&field, look, w, h);
                if shot.starts_with("dusk") {
                    // A third of the day's exposure, as in `scene`.
                    let mut day = Sim::new(world(160, 160, 40), sky_of("clear"));
                    for _ in 0..3 { day.step() }
                    let mut d = resized(&day, look, w, h);
                    let v = Viewer::new().view_sim(&day);
                    for _ in 0..40 { d.render(&v, &cam); }
                    r.exposure.fixed = Some(d.stats.exposure * 0.33);
                }
                let path = format!("{out}/{name}-{way}-{shot}{}.mkv", if large { "body" } else { "" });
                let mut ff = std::process::Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", "30", "-i", "-", "-c:v", "ffv1", &path]).stdin(std::process::Stdio::piped()).spawn().expect("ffmpeg");
                for (f, tick, frac) in &list {
                    let f = dress(f, sp);
                    let mut g = f.clone();
                    if middle {
                        let flying = matches!(go, Go::Fly);
                        let k = if large { times } else { 1.0 };
                        let up = if flying { if large { 10.0 } else { 2.0 } } else { (f.at[2] - GROUND) * k };
                        g.at = [80.0, 80.0, GROUND + up];
                        for (j, o) in g.joints.iter_mut().zip(&f.joints) { *j = std::array::from_fn(|i| g.at[i] + (o[i] - f.at[i]) * k) }
                        g.size *= k;
                    }
                    r.time_offset_s = (*tick as f32 + frac) * 0.05;
                    r.set_living(Living { tick: *tick, figures: vec![g], ..Living::default() });
                    ff.stdin.as_mut().unwrap().write_all(&r.render(&view, &cam)).unwrap();
                }
                drop(ff.stdin.take());
                assert!(ff.wait().unwrap().success());
            }
        }
        println!("{name}");
    }
}

/// A renderer like one of [`Drawer`]'s with pictures this size.
fn resized(sim: &Sim, look: FigureLook, w: u32, h: u32) -> Renderer {
    let mut r = Renderer::new_headless(w, h).expect("GPU");
    r.set_sky(&sim.sky);
    r.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
    r.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
    r.set_figure_look(look);
    r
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

/// A move with a change in it: what it is told and when (ticks), from where
/// (cells), facing (‰), and the moments to show: from when, how many ticks apart.
struct Change { name: &'static str, title: &'static str, build: Build, sp: u8, from: [i64; 2], facing: [i64; 2], acts: Vec<(u32, Act)>, start: f32, every: f32 }

fn changes() -> Vec<Change> {
    let um = |c: i64| c * CELL + CELL / 2;
    let walk = |x, y, mm_s: i64| Act::WalkTo { goal: [um(x), um(y)], speed: mm_s * 50 };
    let ground = GROUND as i64 * CELL;
    let (e, n) = ([707, -707], [707, 707]);
    vec![
        Change { name: "tit-takeoff", title: "Great tit taking off", build: Build::GREAT_TIT, sp: TIT_I, from: [20, 60], facing: e, acts: vec![(8, Act::FlyTo { goal: [um(50), um(30), ground] })], start: 7.0, every: 0.5 },
        Change { name: "tit-landing", title: "Great tit landing", build: Build::GREAT_TIT, sp: TIT_I, from: [42, 62], facing: e, acts: vec![(8, Act::FlyTo { goal: [um(57), um(47), ground] })], start: 22.0, every: 0.5 },
        Change { name: "hare-turn", title: "Brown hare, 2.5 m/s, turning a right angle", build: Build::HARE, sp: HARE_I, from: [20, 60], facing: e, acts: vec![(4, walk(60, 20, 2_500)), (30, walk(70, 70, 2_500))], start: 28.0, every: 1.0 },
        Change { name: "hare-back", title: "Brown hare, 6 m/s, doubling back", build: Build::HARE, sp: HARE_I, from: [20, 80], facing: e, acts: vec![(4, walk(80, 20, 6_000)), (24, walk(20, 80, 6_000))], start: 22.0, every: 1.5 },
        Change { name: "fox-turn", title: "Red fox, 1 m/s, turning a right angle", build: Build::FOX, sp: fv_wildlife::species::FOX_I, from: [20, 60], facing: e, acts: vec![(4, walk(60, 20, 1_000)), (40, walk(70, 70, 1_000))], start: 38.0, every: 1.0 },
        Change { name: "fox-start", title: "Red fox setting off behind it", build: Build::FOX, sp: fv_wildlife::species::FOX_I, from: [40, 40], facing: n, acts: vec![(8, walk(10, 10, 1_000))], start: 6.0, every: 1.25 },
    ]
}

/// How high the branches of [`tree`] are (their tops, cells).
const BRANCH: usize = 24;

/// Bare ground with two branches 2 m up, a tit's flight apart across the
/// view, and between them, three to four cells in front of the way it flies,
/// twigs one cell thick and clumps of leaves.
fn tree() -> World {
    let mut w = world(100, 100, 48);
    let subs = w.subs.clone();
    let t = fv_core::units::celsius(15);
    let (wood, leaf) = (Cell::solid_of(WOOD, 1000, 150, t, &subs), Cell::solid_of(LEAVES, 1000, 400, t, &subs));
    // (Across the view a cell at a time is a step in x, then one in y.)
    let mut line = |from: usize, to: usize, near: usize, z: usize| for i in from..to { for k in 0..2 { w.set(30 + i + k + near, 74 - i + near, z, wood) } };
    line(1, 15, 0, BRANCH - 1);
    line(25, 40, 0, BRANCH - 1);
    line(1, 36, 4, BRANCH + 9);
    for j in 0..5 { for k in 0..2 { w.set(32 + j + k, 73 + j, BRANCH + 9, wood) } }
    for i in [14, 17, 20, 23, 26, 28, 31] { for z in BRANCH + if i % 2 == 0 { 1 } else { 4 }..BRANCH + 9 { w.set(30 + i + 4, 74 - i + 4, z, wood) } }
    for (i, near, z) in [(15, 4, 4), (18, 3, 3), (21, 4, 6), (24, 3, 4), (28, 4, 5)] {
        for (x, y, up) in [(0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 1), (1, 1, 0)] { w.set(30 + i + near + x, 74 - i + near + y, BRANCH + z + up, leaf) }
    }
    for x in 0..3 { for y in 0..3 { for z in GROUND as usize..BRANCH + 14 { w.set(68 + x, 34 + y, z, wood); w.set(31 + x, 71 + y, z, wood) } } }
    // (Bonded, or it falls down.)
    fv_core::scene::bond_all(&mut w, |_, _| true);
    w
}

/// The body's figures `n` times from tick `start`, `every` ticks apart.
fn changing(c: &Change, n: usize, start: f32, every: f32) -> Vec<(Figure, u64, f32)> { changing_in(world(100, 100, 28), GROUND as i64, c, n, start, every) }

/// The same in this world, setting out from this high (cells).
fn changing_in(w: World, up: i64, c: &Change, n: usize, start: f32, every: f32) -> Vec<(Figure, u64, f32)> {
    let mut sim = Sim::new(w, sky_of("clear"));
    let mut bodies = Bodies::default();
    let store = if c.sp == TIT_I { 39_000_000_000 } else { 1_000_000_000_000 };
    let mut b = Body::new(1, c.build, c.build.mass, [c.from[0] * CELL + CELL / 2, c.from[1] * CELL + CELL / 2, up * CELL], store);
    b.facing = c.facing;
    bodies.add(b);
    let mut at = 0;
    (0..n).map(|i| {
        let t = start + i as f32 * every;
        while at < t as u32 {
            for (_, a) in c.acts.iter().filter(|a| a.0 == at) { assert!(bodies.act(1, a.clone(), &mut sim).is_none_or(|o| matches!(o, fv_body::body::Outcome::Interrupted)), "{}: refused", c.name) }
            sim.step(); bodies.step(&mut sim); at += 1;
        }
        (bodies.figures(Some(&sim.world), sim.world.tick, t.fract()).remove(0), sim.world.tick, t.fract())
    }).collect()
}

/// `motion change [NAME]`: taking off, landing and turning, 24 moments of
/// each: the simulated body drawn large, and the game's drawing of it. Prints
/// how far it turns, and any joint that jumps, a frame of 1/60 s.
/// Writes figure_lab-motion-change-<name>.png.
pub fn change(out: &str, only: Option<&str>) {
    std::fs::create_dir_all(out).unwrap();
    let mut field = Sim::new(world(2 * C as usize, 2 * C as usize, 48), sky_of("clear"));
    for _ in 0..3 { field.step() }
    let view = || Viewer::new().view_sim(&field);
    for c in changes().into_iter().filter(|c| only.is_none_or(|o| o == c.name)) {
        let tit = c.sp == TIT_I;
        let times = if tit { 20.0 } else { 6.0 };
        let (colours, marks) = coat(c.sp, 181, 1_500, 1);
        let dressed = |f: &Figure| { let mut f = f.clone(); f.colours = colours; f.marks = marks.clone(); f.shape = draw::shape(c.sp); f };
        // Sixty a second over the same time: what moves too far to be seen moving.
        let fine = changing(&c, (24.0 * c.every * 3.0) as usize, c.start, 1.0 / 3.0);
        for (i, w) in fine.windows(2).enumerate() {
            let (a, b) = (&w[0].0, &w[1].0);
            let turn = { let (p, q) = (a.facing, b.facing); (p[0] * q[1] - p[1] * q[0]).atan2(p[0] * q[0] + p[1] * q[1]).to_degrees() };
            // (Of the body's own length, past what the whole of it moves.)
            let far = a.joints.iter().zip(&b.joints).enumerate().map(|(n, (p, q))| (n, (0..3).map(|k| (q[k] - b.at[k] - p[k] + a.at[k]).powi(2)).sum::<f32>().sqrt() / a.size)).fold((0, 0.0), |m, x| if x.1 > m.1 { x } else { m });
            let step = (0..3).map(|k| (b.at[k] - a.at[k]).powi(2)).sum::<f32>().sqrt();
            if turn.abs() > 12.0 || far.1 > 0.12 || a.hint != b.hint || (b.at[2] - a.at[2]).abs() > 0.4 { println!("{} tick {:.2}: {:?} to {:?}, turns {turn:.0} deg, joint {} moves {:.2} of its length, itself {step:.2} cells, up {:.2}", c.name, c.start + i as f32 / 3.0, a.hint, b.hint, far.0, far.1, b.at[2] - a.at[2]) }
        }
        let mut body = Drawer::new(view(), &field, 1, 14, FigureLook::Current, false);
        let mut game = Drawer::new(view(), &field, 8, 6, FigureLook::default(), false);
        let (w, row) = (90 + N as u32 * (TILE.0 + 2), TILE.1 + 2);
        let h = 30 + 4 * row + 60;
        let mut img = [0x16, 0x14, 0x1a, 255].repeat((w * h) as usize);
        text(&mut img, w, 6, 8, &format!("{}: 24 moments, {:.0} ms apart", c.title, c.every * 50.0), 2, [0xf0, 0xe8, 0xd8]);
        for (n, (f, tick, frac)) in changing(&c, 2 * N, c.start, c.every).iter().enumerate() {
            let f = dressed(f);
            let up = f.at[2] - GROUND;
            let (x, y) = (90 + (n % N) as u32 * (TILE.0 + 2), 30 + (n / N) as u32 * 2 * row);
            for (k, (d, g)) in [(&mut body, middle(&f, times, Some(if tit { 4.0 + up } else { up * times }))), (&mut game, middle(&f, 1.0, None))].into_iter().enumerate() {
                let px = d.draw(Some(g), *tick, *frac);
                blit(&mut img, w, &px, TILE.0, TILE.1, x, y + k as u32 * row);
            }
            text(&mut img, w, x + 3, y + 3, &format!("{:?}", f.hint), 1, [255, 255, 255]);
        }
        for r in 0..2 { for (k, l) in [if tit { "Body 20x" } else { "Body 6x" }, "In game"].iter().enumerate() { text(&mut img, w, 6, 30 + (2 * r + k as u32) * row + 56, l, 1, [0xd0, 0xd0, 0xd0]) } }
        text(&mut img, w, 6, 30 + 4 * row + 8, "SIMULATED: the body and how it moves (fv-body). SCRIPTED: where it goes and when. Drawn from the body, smoothly.", 2, [0xf0, 0xd0, 0x80]);
        text(&mut img, w, 6, 30 + 4 * row + 32, if tit { "Kept over one spot; its height is true. EXAGGERATED in game: its size and shadow, twice life." } else { "Kept over one spot. EXAGGERATED in game: ears." }, 2, [0xf0, 0xd0, 0x80]);
        write_png(&format!("{out}/figure_lab-motion-change-{}.png", c.name), w, h, &img);
    }
}

/// `motion flight`: a tit standing, taking off, flying two metres and
/// landing, at real speed three times and once at a quarter, at the browser
/// game's opening zoom. Writes figure_lab-motion-tit-flight-whole.mp4.
/// `motion flights`: the same in eight directions at once, set out as they
/// fly on the screen. Writes figure_lab-motion-tit-flight-every-way.mp4.
/// `motion twigs`: from one branch to another behind twigs and leaves.
/// Writes figure_lab-motion-tit-flight-twigs.mp4.
pub fn flight(out: &str, which: &str) {
    let (every_way, twigs) = (which == "flights", which == "twigs");
    use std::io::Write;
    std::fs::create_dir_all(out).unwrap();
    // Each: its panel's column and row, its label, its way (cells).
    let ways: Vec<([u32; 2], &str, [i64; 2])> = if every_way {
        vec![([0, 0], "Away, left", [-21, 0]), ([1, 0], "Away from us", [-15, -15]), ([2, 0], "Away, right", [0, -21]), ([0, 1], "Left", [-15, 15]),
            ([2, 1], "Right", [15, -15]), ([0, 2], "Toward us, left", [0, 21]), ([1, 2], "Toward us", [15, 15]), ([2, 2], "Toward us, right", [21, 0])]
    } else { vec![([0, 0], "", [15, -15])] };
    let (ways, up) = if twigs { (vec![([0, 0], "", [18, -18])], BRANCH as i64) } else { (ways, GROUND as i64) };
    let place = || if twigs { tree() } else { world(100, 100, 28) };
    let mut field = Sim::new(place(), sky_of("clear"));
    for _ in 0..3 { field.step() }
    let view = Viewer::new().view_sim(&field);
    let (w, h, grid) = if every_way { (320u32, 216u32, 3) } else { (960, 300, 1) };
    let (wide, high, foot) = (w * grid, h * grid, 84u32);
    let mut r = Renderer::new_headless(w, h).expect("GPU");
    r.set_sky(&field.sky);
    r.exposure.sky_w_m2 = Some((field.sky.sun_w_m2 + field.sky.sky_w_m2) as f32);
    r.sky_light_w_m2 = Some(field.sky.sky_w_m2 as f32);
    let cam = Camera { centre: [50, 54, if twigs { up as i32 + 2 } else { 6 }], scale: 4 };
    let ih = 28 + high + foot;
    let path = format!("{out}/figure_lab-motion-tit-flight-{}.mp4", if every_way { "every-way" } else if twigs { "twigs" } else { "whole" });
    let mut ff = std::process::Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{wide}x{ih}"), "-r", &FPS.to_string(), "-i", "-",
               "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "14", "-preset", "veryfast", "-movflags", "+faststart", &path])
        .stdin(std::process::Stdio::piped()).spawn().expect("ffmpeg");
    let um = |c: i64| c * CELL + CELL / 2;
    for (times, slow) in [(3, 1), (1, 4)] {
        let every = 20.0 / FPS as f32 / slow as f32;
        let frames = (42.0 / every) as usize;
        let mut blank = [0x16, 0x14, 0x1a, 255].repeat((wide * ih) as usize);
        text(&mut blank, wide, 6, 7, if slow == 1 { if twigs { "Great tit: branch to branch, behind twigs and leaves" } else { "Great tit: take-off, flight, landing" } } else { "The same at a quarter of the speed" }, 2, [0xf0, 0xe8, 0xd8]);
        for (n, l) in [if twigs { "SIMULATED: its flight. SCRIPTED: where to, and the tree." } else { "SIMULATED: its flight and wingbeats. SCRIPTED: where to." }, "DRAWN: wings from the simulated body; its body as dots.", "EXAGGERATED: it and its shadow, about twice life."].iter().enumerate() { text(&mut blank, wide, 6, 28 + high + 8 + 24 * n as u32, l, 2, [0xf0, 0xd0, 0x80]) }
        if every_way { for (n, l) in ["Eight flights,", "each toward its", "edge of the frame"].iter().enumerate() { text(&mut blank, wide, w + 24, 28 + h + 76 + 24 * n as u32, l, 2, [0xf0, 0xe8, 0xd8]) } }
        let mut one = vec![blank; frames];
        for (at, label, go) in &ways {
            let from = [50 - go[0].div_euclid(2), 54 - go[1].div_euclid(2)];
            let length = ((go[0] * go[0] + go[1] * go[1]) as f64).sqrt();
            let c = Change { name: "tit-flight", title: "", build: Build::GREAT_TIT, sp: TIT_I, from, facing: go.map(|g| (g as f64 / length * 1_000.0) as i64),
                acts: vec![(8, Act::FlyTo { goal: [um(from[0] + go[0]), um(from[1] + go[1]), up * CELL] })], start: 0.0, every };
            let (colours, marks) = coat(c.sp, 181, 1_500, 1);
            for (img, (mut f, tick, frac)) in one.iter_mut().zip(changing_in(place(), up, &c, frames, 0.0, every)) {
                f.colours = colours; f.marks = marks.clone(); f.shape = draw::shape(c.sp);
                r.time_offset_s = (tick as f32 + frac) * 0.05;
                r.set_living(Living { tick, figures: vec![f], ..Living::default() });
                let px = r.render(&view, &cam);
                let (x, y) = (at[0] * w, 28 + at[1] * h);
                blit(img, wide, &px, w, h, x, y);
                text(img, wide, x + 8, y + 8, label, 2, [0xf0, 0xe8, 0xd8]);
            }
        }
        for _ in 0..times { for img in &one { ff.stdin.as_mut().unwrap().write_all(img).unwrap() } }
    }
    drop(ff.stdin.take());
    assert!(ff.wait().unwrap().success());
    println!("{path}");
}
