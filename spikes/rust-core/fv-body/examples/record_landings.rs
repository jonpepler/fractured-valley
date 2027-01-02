//! Films of landings, with the numbers beside those who land: `land`, `Bodies::snap_branches`, `bone`, and what
//! feet stand on (`Bodies::write_loads`, `Bodies::feel_twigs`).
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release -p fv-body --example record_landings -- SCENE OUT.mp4
//!
//! Scenes: landing, limbs, bones, wall, soles, twig. `OUT` left out: the scene is run and its
//! numbers printed, nothing is drawn. The picture is 1280 by 720 at 40 frames a second, slowed as it says on it.
//! Every number on it is read from the bodies and the world as they are at that moment.

use fv_body::body::*;
use fv_body::land::Landing;
use fv_body::pose::Smoother;
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::{Cell, BOND_X, BOND_Y, BOND_Z, VOLATILE};
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::view::Viewer;
use fv_core::world::World;
use fv_draw::Living;
use fv_render::layers::{text_width, Canvas};
use fv_render::{Camera, Renderer};
use fv_wounds::{Bone, Depth};
use std::collections::BTreeMap;
use std::io::Write;
use std::process::{Command, Stdio};

const W: u32 = 1280;
const H: u32 = 720;
const FPS: u64 = 40;

type Loads<'a> = &'a [([usize; 3], i64)];

/// Something said over a place in the world.
struct Column { at: [i64; 3], id: u64, head: String }

struct Film {
    sim: Sim,
    bodies: Bodies,
    /// What gives way under those loads, and what twigs bear, where a scene sets it by hand.
    gives: Box<dyn Fn(&World, Loads) -> Vec<Vec<[usize; 3]>>>,
    bears: Box<dyn Fn(&World, &[[usize; 3]]) -> Vec<Option<i64>>>,
    /// When who does what.
    acts: Vec<(u64, u64, Act)>,
    ticks: u64,
    /// From which tick to which it is slowed fourfold.
    slow: std::ops::Range<u64>,
    centre: [i32; 3],
    scale: u32,
    columns: Vec<Column>,
    /// Whether to mark the cells that bear weight.
    marks: bool,
    foot: &'static [&'static str],
}

fn sky() -> Sky {
    let d = [-0.47f64, -0.58, -0.66];
    let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    Sky { sun_dir: d.map(|v| (v / n * 65_536.0) as i64), ..Sky::afternoon() }
}

fn solid(of: u8, w: &World) -> Cell { Cell::solid_of(of, 1000, match of { STONE => 2, _ => 120 }, celsius(15), &w.subs) }

/// `n` by `n` cells and `nz` high, stone four cells deep.
fn floor(n: usize, nz: usize) -> World {
    let mut w = World::new(n, n, nz, 7, celsius(15));
    let stone = solid(STONE, &w);
    for x in 0..n { for y in 0..n { for z in 0..4 { w.set(x, y, z, stone) } } }
    w
}

fn mid(c: i64) -> i64 { c * CELL + CELL / 2 }
fn body(id: u64, build: Build, x: i64, y: i64, z: i64) -> Body {
    let mut b = Body::new(id, build, build.mass, [mid(x), mid(y), z], build.store_uj());
    b.facing = [707, 707];
    b.bone = bone::draw(7, id);
    b
}
fn falling(b: Body) -> Body { Body { mode: Mode::Fall { from_z: b.pos[2] }, ..b } }

fn film(w: World) -> Film {
    Film { sim: Sim::new(w, sky()), bodies: Bodies::default(), gives: Box::new(|_, _| Vec::new()), bears: Box::new(|_, c| vec![None; c.len()]), acts: Vec::new(), ticks: 100, slow: 0..0,
        centre: [0; 3], scale: 4, columns: Vec::new(), marks: false, foot: &[] }
}

/// Four men, the same but for the height they fall from and what is under them.
fn landing() -> Film {
    let mut w = floor(80, 48);
    let soil = solid(SOIL, &w);
    let at = |k: i64| [17 + 15 * k, 62 - 15 * k];
    for x in at(3)[0] - 4..at(3)[0] + 5 { for y in at(3)[1] - 4..at(3)[1] + 5 { for z in 2..4 { w.set(x as usize, y as usize, z, soil) } } }
    bond_all(&mut w, natural_bonds);
    let mut f = film(w);
    for (k, (mm, on)) in [(300, "stone"), (1_000, "stone"), (2_000, "stone"), (2_000, "soil")].into_iter().enumerate() {
        let [x, y] = at(k as i64);
        f.bodies.add(falling(body(k as u64 + 1, Build::MAN, x, y, 4 * CELL + mm * 1000)));
        f.columns.push(Column { at: [x, y, 4], id: k as u64 + 1, head: format!("{}.{} m, {on}", mm / 1000, mm / 100 % 10) });
    }
    Film { ticks: 95, slow: 0..45, centre: [40, 40, 8], foot: &[
        "SIMULATED: the fall, how far legs and ground give, the force, where it goes.",
        "SET BY HAND: four alike men of 65 kg start in the air, at the heights given.",
        "DRAWN ONLY: the pose. Measured on people, 1 m on hard ground: 5.3 x weight a foot (Niu 2014).",
    ], ..f }
}

/// A limb and a plank, each dropped onto from a hand's breadth and from two metres.
fn limbs() -> Film {
    let mut w = floor(120, 64);
    let at = |k: i64| [27 + 22 * k, 93 - 22 * k];
    let [stone, wood] = [STONE, WOOD].map(|s| solid(s, &w));
    let mut rotten = wood;
    rotten.solid[VOLATILE].0 /= 1000;
    rotten.set_temperature(celsius(15), &w.subs.clone());
    for k in 0..4 {
        let [x, y] = at(k).map(|v| v as usize);
        for z in 4..24 { for a in (x - 10..x - 7).chain(x + 8..x + 11) { for b in y - 1..y + 2 { w.set(a, b, z, stone) } } }
        for a in x - 10..x + 11 { for b in y - 1..y + 2 {
            if k < 2 { if b < y + 1 { w.set(a, b, 24, wood) } } else { w.set(a, b, 24, rotten) }
        } }
    }
    bond_all(&mut w, natural_bonds);
    for k in 0..4 {
        let [x, y] = at(k).map(|v| v as usize);
        for a in x - 10..x + 11 { for b in y - 1..y + 2 {
            let c = w.get_mut(a, b, 24);
            if c.substance != WOOD { continue }
            // (One piece along its length, resting on the posts; the limb held by them, as if it grew there.)
            let on = (a <= x - 8 || a >= x + 8) && k < 2;
            c.bonds &= BOND_X | BOND_Y | if on { BOND_Z } else { 0 };
        } }
    }
    let mut f = film(w);
    let bears = 6 * Build::MAN.mass / 1_000_000 * 981 / 100;
    for (k, (mm, on)) in [(100, "limb"), (2_000, "limb"), (100, "plank"), (2_000, "plank")].into_iter().enumerate() {
        let [x, y] = at(k as i64);
        f.bodies.add(falling(body(k as u64 + 1, Build::MAN, x, y, 25 * CELL + mm * 1000)));
        f.columns.push(Column { at: [x, y, 4], id: k as u64 + 1, head: format!("{on}, {}.{} m", mm / 1000, mm / 100 % 10) });
    }
    f.gives = Box::new(move |w, on| (0..2).filter_map(|k| {
        let [x, y] = at(k).map(|v| v as usize);
        let here = |c: &[usize; 3]| c[0].abs_diff(x) <= 10 && c[1].abs_diff(y) <= 1 && w.get(c[0], c[1], c[2]).substance == WOOD;
        (on.iter().filter(|o| here(&o.0)).map(|o| o.1).sum::<i64>() > bears).then(|| (x - 7..x + 8).flat_map(|a| (y - 1..y + 2).map(move |b| [a, b, 24])).filter(here).collect())
    }).collect());
    Film { ticks: 100, slow: 0..50, centre: [60, 60, 14], scale: 3, foot: &[
        "SIMULATED: fall, force, whether the plank holds (the engine's own check of all it carries).",
        "SET BY HAND: the limb bears six times a man's weight; the plank is rotten; men start in the air, that high over it.",
        "DRAWN ONLY: the pose.",
    ], ..f }
}

/// Five men, each with bones of his own strength, from 5.5 m.
fn bones() -> Film {
    let mut w = floor(120, 96);
    bond_all(&mut w, natural_bonds);
    let mut f = film(w);
    for k in 0..5 {
        let [x, y] = [20 + 20 * k, 100 - 20 * k];
        let b = falling(body(k as u64 + 1, Build::MAN, x, y, 4 * CELL + 5_500_000));
        f.columns.push(Column { at: [x, y, 4], id: b.id, head: format!("bears {:.1} kN", kn(bone::strength(&b, 1_000))) });
        f.bodies.add(b);
    }
    Film { ticks: 95, slow: 0..45, centre: [60, 60, 22], scale: 3, foot: &[
        "SIMULATED: fall, force, which bones break. Each man's strength was drawn at birth, from measured ones.",
        "SET BY HAND: five men of 65 kg (numbers 1 to 5, not picked) start 5.5 m over stone.",
        "DRAWN ONLY: the pose. 'Bears': the force on one foot his shin takes.",
    ], ..f }
}

/// Three men run into a wall.
fn wall() -> Film {
    let mut w = floor(120, 40);
    let stone = solid(STONE, &w);
    for y in 0..120 { for x in 16..20 { for z in 4..24 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    let mut f = film(w);
    for (k, (mm, start)) in [(1_300i64, 33), (4_500, 50), (7_000, 75)].into_iter().enumerate() {
        let (id, y) = (k as u64 + 1, 95 - 32 * k as i64);
        let mut b = body(id, Build::MAN, start, y, 4 * CELL);
        b.facing = [-1000, 0];
        f.bodies.add(b);
        f.acts.push((10, id, Act::WalkTo { goal: [mid(-60), mid(y)], speed: mm_s(mm) }));
        f.columns.push(Column { at: [26, y, 4], id, head: format!("{}.{} m/s", mm / 1000, mm / 100 % 10) });
    }
    Film { ticks: 80, slow: 26..42, centre: [28, 48, 6], foot: &[
        "SIMULATED: the run, the force of arms and chest on the wall, whether ribs break.",
        "SET BY HAND: three men, told to run on at these speeds. Nothing tells them to stop.",
        "DRAWN ONLY: the pose.",
    ], ..f }
}

/// People and animals through grass a foot high, and what they press on.
fn soles() -> Film {
    let mut w = floor(64, 32);
    let (soil, grass) = (Cell::solid_of(SOIL, 1000, 150, celsius(15), &w.subs), Cell::solid_of(GRASS, 1000, 1000, celsius(15), &w.subs));
    for x in 0..64 { for y in 0..64 { w.set(x, y, 3, soil); if x as i64 - y as i64 > -6 { for z in 4..6 { w.set(x, y, z, grass) } } } }
    bond_all(&mut w, natural_bonds);
    let mut f = film(w);
    for (k, (build, name, mm)) in [(Build::MAN, "man", 1_200), (Build::villager(true, 5), "girl of 5", 900), (Build::DEER, "roe", 1_000)].into_iter().enumerate() {
        let (id, d) = (k as u64 + 1, 12 * k as i64 - 12);
        let mut b = body(id, build, 18 + d, 42 + d, 4 * CELL);
        b.facing = [707, -707];
        f.columns.push(Column { at: [22 + 10 * k as i64, 42 - 10 * k as i64, 4], id, head: name.into() });
        f.bodies.add(b);
        f.acts.push((14, id, Act::WalkTo { goal: [mid(42 + d), mid(18 + d)], speed: mm_s(mm) }));
    }
    Film { ticks: 80, slow: 0..0, centre: [27, 27, 7], scale: 6, marks: true, foot: &[
        "SIMULATED: the walk, the cells their feet press on, how hard.",
        "SET BY HAND: the field, where they go. DRAWN ONLY: the pose.",
        "OVERLAID: a square on each cell of ground that bears weight, seen through the grass, whiter for more.",
    ], ..f }
}

/// A great tit and a man on the same twig.
fn twig() -> Film {
    let mut w = floor(40, 40);
    let stone = solid(STONE, &w);
    let thin = Cell::solid_of(KINDLING, 50, 100, celsius(15), &w.subs);
    for y in [12, 26] {
        for z in 4..14 { for a in 0..2 { for b in 0..2 { w.set(14 + a, y + b, z, stone); w.set(26 + a, y + b, z, stone) } } }
        for x in 16..26 { w.set(x, y + 1, 13, thin) }
    }
    bond_all(&mut w, natural_bonds);
    let mut f = film(w);
    let mut tit = body(1, Build::GREAT_TIT, 12, 33, 4 * CELL);
    tit.facing = [707, -707];
    f.bodies.add(tit);
    f.bodies.add(falling(body(2, Build::MAN, 21, 13, 16 * CELL)));
    f.acts.push((12, 1, Act::FlyTo { goal: [mid(20), mid(27), 14 * CELL] }));
    f.acts.push((60, 1, Act::WalkTo { goal: [mid(23), mid(27)], speed: mm_s(200) }));
    f.columns = vec![Column { at: [16, 29, 4], id: 1, head: "great tit, 18 g".into() }, Column { at: [26, 13, 4], id: 2, head: "man, 65 kg".into() }];
    f.bears = Box::new(|w, c| c.iter().map(|c| (w.get(c[0], c[1], c[2]).substance == KINDLING).then_some(5_000)).collect());
    Film { ticks: 95, slow: 0..14, centre: [20, 20, 9], scale: 6, foot: &[
        "SIMULATED: the flight, the weights and landings, who the twig holds.",
        "SET BY HAND: two twigs alike, each told to bear 5 N; the man starts 20 cm over his.",
        "DRAWN ONLY: the pose.",
    ], ..f }
}

/// `s` in lines of no more than `n` letters.
fn wrapped(s: &str, n: usize) -> Vec<String> {
    let mut v = vec![String::new()];
    for word in s.split_whitespace() {
        if v.last().unwrap().len() + word.len() + 1 > n { v.push(String::new()) }
        let l = v.last_mut().unwrap();
        if !l.is_empty() { l.push(' ') }
        l.push_str(word);
    }
    v
}

fn kn(un: i64) -> f64 { un as f64 / 1e9 }

/// What is said of `b`: its landing so far, and how it is.
fn says(b: &Body, l: Option<&Landing>, loads: &[([i64; 3], i64)], scene: &str) -> Vec<String> {
    let broken: Vec<String> = b.wounds.list.iter().filter(|w| w.depth == Depth::Break).map(|w| match w.bone { Bone::Tibia => "shin".into(), Bone::Femur => "thigh".into(), k => format!("{k:?}").to_lowercase() }).collect();
    let mut v = Vec::new();
    if scene == "soles" {
        let on: Vec<i64> = loads.iter().filter(|l| (0..2).all(|a| (mid(l.0[a]) - b.pos[a]).abs() < 600_000)).map(|l| l.1).collect();
        return vec![format!("on {} cells", on.len()), format!("most {} N", on.iter().max().unwrap_or(&0) / 1_000_000)]
    }
    match l {
        None if matches!(b.mode, Mode::Fall { .. }) => v.push(format!("falls, {:.1} m/s", -b.vel[2] as f64 * 20.0 / 1e6)),
        None => {}
        Some(l) => {
            let on = if l.wall { "chest" } else { "foot" };
            if b.mass() < 1_000_000_000 { v.push(format!("lands: {:.2} N", l.force as f64 / 1e6)) } else {
                v.push(format!("{on}: {:.1} kN", kn(l.foot)));
                if !l.wall { let n = l.foot as f64 / b.weight_un() as f64; v.push(format!("= {n:.*} x weight", (n < 9.95) as usize)) }
                let n = l.speed as f64 * 20.0 / 1e6;
                v.push(format!("met at {n:.*} m/s", (n < 9.95) as usize));
                v.push(format!("stops in {:.0} cm", l.way as f64 / 1e4));
            }
            if scene == "bones" || scene == "wall" { if broken.is_empty() { v.push("nothing broken".into()) } else { v.push("BROKEN:".into()); v.extend(broken) } }
        }
    }
    if scene == "limbs" && b.pos[2] < 20 * CELL { v.push("BROKE under him".into()) }
    if scene == "twig" && l.is_some() { v.push(if b.pos[2] > 10 * CELL { "the twig holds" } else { "went through" }.into()) }
    v
}

fn step(f: &mut Film) -> Vec<(u64, Outcome)> {
    let tick = f.sim.world.tick;
    for (t, id, act) in &f.acts { if *t == tick { let r = f.bodies.act(*id, act.clone(), &mut f.sim); println!("tick {tick}: body {id} {act:?}: {r:?}") } }
    let Film { sim, bodies, gives, bears, .. } = f;
    let n = bodies.snap_branches(sim, |w, on| gives(w, on));
    if n > 0 { println!("tick {tick}: {n} limbs broke") }
    bodies.write_loads(&mut sim.world);
    sim.step();
    bodies.feel_twigs(sim, |w, c| bears(w, c));
    let out = bodies.step(sim);
    assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "tick {tick}");
    for b in &bodies.list { assert_eq!((b.gap(), b.first_impossible()), ((0, 0), None), "tick {tick}") }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let scene = args.first().map(String::as_str).unwrap_or("");
    let mut f = match scene { "landing" => landing(), "limbs" => limbs(), "bones" => bones(), "wall" => wall(), "soles" => soles(), "twig" => twig(), s => panic!("no scene {s:?}: landing, limbs, bones, wall, soles or twig") };
    let mut landed: BTreeMap<u64, Landing> = BTreeMap::new();
    let mut draw = args.get(1).map(|out| {
        let mut r = Renderer::new_headless(W, H).expect("GPU");
        r.exposure.sky_w_m2 = Some((f.sim.sky.sun_w_m2 + f.sim.sky.sky_w_m2) as f32);
        r.sky_light_w_m2 = Some(f.sim.sky.sky_w_m2 as f32);
        r.set_sky(&f.sim.sky);
        let ff = Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{W}x{H}"), "-r", &FPS.to_string(), "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", "-preset", "medium", out])
            .stdin(Stdio::piped()).spawn().expect("ffmpeg");
        (r, ff, Smoother::default())
    });
    let camera = Camera { centre: f.centre, scale: f.scale };
    let mut viewer = Viewer::new();
    viewer.blend = 0.1;
    let origin = { let [x, y, z] = f.centre; let (nw, nh) = (W.div_ceil(f.scale) as i32, H.div_ceil(f.scale) as i32); [nw / 2 - 2 * (x - y) - 2, nh / 2 - (x + y - 2 * z) - 2] };
    // Where the top of a cell is on the screen (fv-render's iso view).
    let scale = f.scale as i32;
    let on_screen = |c: [i64; 3]| [(2 * (c[0] - c[1]) as i32 + 2 + origin[0]) * scale, ((c[0] + c[1] - 2 * c[2]) as i32 + origin[1]) * scale];
    let foot: Vec<String> = f.foot.iter().flat_map(|s| wrapped(s, (W as usize - 20) / 16)).collect();
    // (The light and the picture settle before anything moves.)
    if draw.is_some() {
        let still = std::mem::take(&mut f.bodies);
        for _ in 0..10 { let t = f.sim.world.tick; f.sim.step(); f.sim.world.tick = t; viewer.view_sim(&f.sim); }
        f.bodies = still;
    }
    for tick in 0..f.ticks {
        for (id, o) in step(&mut f) { println!("tick {tick}: body {id} {o:?}") }
        for (id, l) in f.bodies.landings(f.sim.world.tick) {
            println!("tick {tick}: body {id} lands: {l:?}");
            if landed.get(&id).is_none_or(|had| l.force > had.force) { landed.insert(id, *l); }
        }
        let Some((r, ff, smoother)) = &mut draw else { continue };
        let view = viewer.view_sim(&f.sim);
        let sub = if f.slow.contains(&tick) { 8 } else { 2 };
        for s in 0..sub {
            let figures = smoother.figures(&f.bodies.list, Some(&f.sim.world), f.sim.world.tick, s as f32 / sub as f32);
            r.set_living(Living { tick: f.sim.world.tick, figures, ..Default::default() });
            let mut c = Canvas { w: W, h: H, px: r.render(&view, &camera) };
            if f.marks { for (at, un) in &f.bodies.loads {
                let [x, y] = on_screen([at[0], at[1], at[2]]);
                let k = (40 + un / 1_000_000).min(255) as u8;
                c.rect(x - 5, y - 5, 10, 10, [20, 20, 24]);
                c.rect(x - 3, y - 3, 6, 6, [255, 255, k]);
            } }
            let speed = if f.slow.contains(&tick) { "QUARTER SPEED" } else { "REAL SPEED" };
            let line = |c: &mut Canvas, x: i32, y: i32, s: &str, col: [u8; 3]| { c.rect(x - 4, y - 3, text_width(s, 2) + 8, 22, [20, 20, 24]); c.text(x, y, s, col, 2) };
            line(&mut c, 12, 10, &format!("{:.2} s  {speed}", (tick as f32 + s as f32 / sub as f32) * 0.05), [255, 220, 120]);
            for col in &f.columns {
                let Some(b) = f.bodies.list.iter().find(|b| b.id == col.id) else { continue };
                let mut lines = vec![col.head.clone()];
                lines.extend(says(b, landed.get(&b.id), &f.bodies.loads, scene));
                let wide = lines.iter().map(|l| text_width(l, 2)).max().unwrap();
                let x = (on_screen(col.at)[0] - wide / 2).clamp(8, W as i32 - wide - 8);
                for (n, s) in lines.iter().enumerate() { line(&mut c, x, 44 + n as i32 * 22, s, if lines.iter().position(|l| l.starts_with("BROKE")).is_some_and(|k| n >= k) { [255, 130, 110] } else { [235, 235, 235] }) }
            }
            let n = foot.len() as i32;
            c.rect(0, H as i32 - 22 * n - 6, W as i32, 22 * n + 6, [20, 20, 24]);
            for (k, s) in foot.iter().enumerate() { c.text(10, H as i32 - 22 * (n - k as i32), s, [200, 210, 220], 2) }
            ff.stdin.as_mut().unwrap().write_all(&c.px).expect("ffmpeg takes it");
        }
    }
    if let Some((_, mut ff, _)) = draw { drop(ff.stdin.take()); assert!(ff.wait().expect("ffmpeg").success()) }
    for b in &f.bodies.list { println!("body {}: {:?} at {:?}, {} wounds", b.id, b.mode, b.pos, b.wounds.list.len()) }
}
