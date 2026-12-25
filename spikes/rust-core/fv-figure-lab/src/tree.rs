//! `tree`: a great tit in a birch grown by the plants engine (WO25): up from
//! the ground into its crown, out to sit in the open, and down. The flights are
//! simulated (fv-body) in the same world as is drawn; where it goes is
//! scripted, among the tree's own branches. Writes figure_lab-tree-tit.mp4,
//! real speed and a quarter of it.

use crate::{blit, sky_of, text};
use fv_body::body::{Body, Build, Mode};
use fv_body::units::CELL;
use fv_body::{Act, Bodies};
use fv_core::substance::{GRASS, LEAVES, SOIL, STONE, WOOD};
use fv_core::{cell::Cell, sim::Sim, view::Viewer, world::World};
use fv_draw::{Figure, Living};
use fv_plants::flora::Flora;
use fv_plants::nursery::{self, Grown};
use fv_render::{Camera, Renderer};
use fv_wildlife::{coat::coat, draw, species::TIT_I};

/// The birch: grown once, then kept in `out`.
fn birch(out: &str, years: u32, seed: u64) -> Grown {
    let path = format!("{out}/birch-{years}-{seed}.bin");
    if let Some(g) = std::fs::read(&path).ok().and_then(|b| Grown::decode(&b)) { return g }
    let g = nursery::grow(fv_plants::species::BIRCH, years, seed);
    std::fs::write(&path, g.encode()).unwrap();
    g
}

const NX: usize = 72;
const NZ: usize = 84;
/// The ground's top, and where the tree stands.
const TOP: i64 = 6;
const TREE: usize = 36;

fn field(g: &Grown) -> (Sim, Flora) {
    let t = fv_core::units::celsius(15);
    let mut w = World::new(NX, NX, NZ, 7, t);
    let subs = w.subs.clone();
    let (stone, soil) = (Cell::solid_of(STONE, 1_000, 2, t, &subs), Cell::solid_of(SOIL, 1_000, 150, t, &subs));
    for y in 0..NX { for x in 0..NX { for z in 0..TOP as usize { w.set(x, y, z, if z < 2 { stone } else { soil }) } } }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    let mut sim = Sim::new(w, sky_of("clear"));
    let mut flora = Flora::new(&sim, 7, nursery::LIFT_DOY);
    if let Err(why) = flora.transplant_why(&mut sim, g, TREE, TREE) { panic!("the tree can't stand there: {why:?}") }
    flora.bond_trees(&mut sim);
    (sim, flora)
}

fn um(c: [i64; 3]) -> [i64; 3] { [c[0] * CELL + CELL / 2, c[1] * CELL + CELL / 2, c[2] * CELL] }

/// How many cells of the tree are between here (cells) and us.
fn in_front(w: &World, at: [f32; 3]) -> usize {
    let mut last = [i64::MIN; 3];
    (4..400).filter(|n| {
        let c = at.map(|v| (v + *n as f32 * 0.25).floor() as i64);
        if c == last || !w.inside(c[0], c[1], c[2]) { return false }
        last = c;
        matches!(w.get(c[0] as usize, c[1] as usize, c[2] as usize).substance, WOOD | LEAVES | GRASS)
    }).count()
}

/// A flight from where it stands on one cell's top to another's: the ticks
/// it takes and in how many of them the tree is in front of it. None if it
/// doesn't get there.
/// (The world held as it is: quick.)
fn fly(sim: &mut Sim, from: [i64; 3], to: [i64; 3]) -> Option<(u32, u32)> {
    let mut bodies = Bodies::default();
    let mut b = Body::new(1, Build::GREAT_TIT, Build::GREAT_TIT.mass, um(from), 39_000_000_000);
    b.facing = [to[0] - from[0], to[1] - from[1]].map(|v| v * 100);
    bodies.add(b);
    if bodies.act(1, Act::FlyTo { goal: um(to) }, sim).is_some() { return None }
    let mut behind = 0;
    for t in 1..200u32 {
        bodies.step(sim);
        let b = &bodies.list[0];
        if matches!(b.mode, Mode::Fall { .. }) { return None }
        let at = b.pos.map(|v| v as f32 / CELL as f32);
        behind += (in_front(&sim.world, [at[0], at[1], at[2] + 0.5]) > 0) as u32;
        if matches!(b.mode, Mode::Stand) {
            let far = (0..3).map(|k| (b.pos[k] - um(to)[k]).abs()).max().unwrap();
            return (far < CELL).then_some((t, behind));
        }
    }
    None
}

/// How many of a tree's cells above 1.4 m a body can stand on, by species and age.
pub fn footing(out: &str) {
    for (name, sp, years) in [("birch", 1usize, 9u32), ("birch", 1, 12), ("birch", 1, 18), ("oak", 0, 12), ("oak", 0, 20)] {
        let path = format!("{out}/{name}-{years}-7.bin");
        let t0 = std::time::Instant::now();
        let g = std::fs::read(&path).ok().and_then(|b| Grown::decode(&b)).unwrap_or_else(|| { let g = nursery::grow(if sp == 1 { fv_plants::species::BIRCH } else { fv_plants::species::OAK }, years, 7); std::fs::write(&path, g.encode()).unwrap(); g });
        let subs = World::new(4, 4, 4, 1, fv_core::units::celsius(15)).subs;
        let mut n = [0usize; 6];
        let mut leaf: Vec<i64> = Vec::new();
        let cells: std::collections::HashSet<[i64; 3]> = g.cells.iter().map(|(p, _)| [p[0] as i64, p[1] as i64, p[2] as i64]).collect();
        for (p, c) in &g.cells {
            if p[2] < 14 { continue }
            let full = subs[c.substance as usize].full_mass.0;
            let k = c.solid_mass().0 * 100 / full.max(1);
            let top = !cells.contains(&[p[0] as i64, p[1] as i64, p[2] as i64 + 1]);
            if c.substance == WOOD { n[0] += 1; if k >= 20 { n[1] += 1 } if k >= 20 && top { n[2] += 1 } if k >= 2 && top { n[3] += 1 } if top { n[4] += 1 } } else { n[5] += 1; if top { leaf.push(k) } }
        }
        println!("{name} {years} y, {:.1} m, {} mm, {:.0} s: {} wood cells, {} a fifth full, {} of them open above; {} at least a fiftieth full and open above, {} open above in all; {} leaf cells", g.stats.height_cells as f32 / 10.0, g.stats.dbh_mm, t0.elapsed().as_secs_f32(), n[0], n[1], n[2], n[3], n[4], n[5]);
        leaf.sort();
        println!("   leaf cells open above: {}, per cent full: least {:?}, middle {:?}, most {:?}; {} a fifth full", leaf.len(), leaf.first(), leaf.get(leaf.len() / 2), leaf.last(), leaf.iter().filter(|k| **k >= 20).count());
    }
}

pub fn film(out: &str, find: bool) {
    use std::io::Write;
    std::fs::create_dir_all(out).unwrap();
    let g = birch(out, 9, 7);
    println!("{:?}", g.stats);
    let (mut sim, flora) = field(&g);
    for _ in 0..3 { sim.step() }
    if find {
        // Where it can stand in the crown: the top of a cell that bears it
        // (its branches are in its leaf cells), with room.
        let w = &sim.world;
        let mut perches: Vec<[i64; 3]> = Vec::new();
        for z in 20..NZ as i64 - 3 { for y in 1..NX as i64 - 1 { for x in 1..NX as i64 - 1 {
            if fv_body::ground::solid(w, [x, y, z]) && (1..=2).all(|k| fv_body::ground::open(w, [x, y, z + k])) { perches.push([x, y, z + 1]) }
        } } }
        let half = |p: &[i64; 3]| [p[0] as f32 + 0.5, p[1] as f32 + 0.5, p[2] as f32 + 0.6];
        let depth: Vec<usize> = perches.iter().map(|p| in_front(&sim.world, half(p))).collect();
        println!("{} places to stand, {} of them with nothing in front", perches.len(), depth.iter().filter(|d| **d == 0).count());
        // (Seen, or behind no more than a few leaves.)
        let near: Vec<([i64; 3], usize)> = perches.iter().copied().zip(depth).filter(|p| p.1 <= 2).collect();
        let c = TREE as i64;
        let ground = [[c - 18, c + 18, TOP], [c + 18, c - 18, TOP], [c - 26, c + 4, TOP], [c + 4, c - 26, TOP]];
        let pick = |n: usize, of: usize| (fv_core::rng::hash(5, n as u64, of as u64, 0) % of as u64) as usize;
        let mut up: Vec<[i64; 3]> = Vec::new();
        for n in 0..160 {
            let (p, d) = near[pick(n, near.len())];
            let g = ground[n % 4];
            if let Some((t, b)) = fly(&mut sim, g, p) { println!("up {g:?} {p:?} front {d}: {t} ticks, {b} behind"); up.push(p) }
            if let Some((t, b)) = fly(&mut sim, p, g) { println!("down {p:?} {g:?} front {d}: {t} ticks, {b} behind") }
        }
        for n in 0..700 {
            let (p, (q, d)) = (up[pick(n, up.len())], near[pick(n + 5_000, near.len())]);
            if (p[0] - q[0]).abs() + (p[1] - q[1]).abs() < 10 { continue }
            if let Some((t, b)) = fly(&mut sim, p, q) { println!("over {p:?} {q:?} front {d}: {t} ticks, {b} behind") }
        }
        return;
    }
    // Up into the crown, out of sight; out to sit in the open; and down.
    let c = TREE as i64;
    let stops = [[c - 18, c + 18, TOP], [29, 32, 28], [32, 45, 29], [c - 18, c + 18, TOP]];
    let mut bodies = Bodies::default();
    let mut b = Body::new(1, Build::GREAT_TIT, Build::GREAT_TIT.mass, um(stops[0]), 39_000_000_000);
    b.facing = [500, -500];
    bodies.add(b);
    // Where everything is, six times a tick, as it goes.
    const FINE: u32 = 6;
    let (mut seen, mut leg, mut stood): (Vec<(Figure, u64, f32)>, usize, u32) = (Vec::new(), 0, 0);
    let mut view = None;
    let mut behind = 0;
    while seen.len() < 400 * FINE as usize {
        if matches!(bodies.list[0].mode, Mode::Stand) { stood += 1 } else { stood = 0 }
        if stood > if leg == 1 { 5 } else { 16 } {
            if leg + 1 == stops.len() { break }
            leg += 1; stood = 0;
            assert!(bodies.act(1, Act::FlyTo { goal: um(stops[leg]) }, &mut sim).is_none(), "won't go to {:?}", stops[leg]);
        }
        assert!(!matches!(bodies.list[0].mode, Mode::Fall { .. }), "it fell, on its way to {:?}", stops[leg]);
        for k in 0..FINE { let t = k as f32 / FINE as f32; seen.push((bodies.figures(Some(&sim.world), sim.world.tick, t).remove(0), sim.world.tick, t)) }
        let at = bodies.list[0].pos.map(|v| v as f32 / CELL as f32);
        behind += (in_front(&sim.world, [at[0], at[1], at[2] + 0.5]) > 0) as u32;
        sim.step(); bodies.step(&mut sim);
        if view.is_none() { view = Some((Viewer::new().view_sim(&sim), fv_plants::foliage::leafy(&flora, &sim))) }
    }
    let ticks = seen.len() as u32 / FINE;
    println!("stops {stops:?}; {ticks} ticks, {behind} of them behind the tree");
    let (view, foliage) = view.unwrap();
    let (w, h, foot) = (720u32, 600u32, 108u32);
    let ih = 28 + h + foot;
    let mut r = Renderer::new_headless(w, h).expect("GPU");
    r.set_sky(&sim.sky);
    r.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
    r.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
    let cam = Camera { centre: [TREE as i32, TREE as i32, 33], scale: 4 };
    let (colours, marks) = coat(TIT_I, 181, 1_500, 1);
    let path = format!("{out}/figure_lab-tree-tit.mp4");
    let mut ff = std::process::Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{ih}"), "-r", "30", "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "14", "-preset", "veryfast", "-movflags", "+faststart", &path])
        .stdin(std::process::Stdio::piped()).spawn().expect("ffmpeg");
    // (Thirty pictures a second: four of the six at real speed, one at a quarter.)
    for (step, title) in [(4, "Great tit in a birch: real speed"), (1, "The same at a quarter of the speed")] {
        let mut blank = [0x16, 0x14, 0x1a, 255].repeat((w * ih) as usize);
        text(&mut blank, w, 6, 7, title, 2, [0xf0, 0xe8, 0xd8]);
        for (n, l) in ["SIMULATED: its flight. SCRIPTED: where to.", "GROWN by the plants engine: the birch, 6 m.", "HELD STILL: the tree. DRAWN: its body, dots.", "EXAGGERATED: its size, about twice life."].iter().enumerate() { text(&mut blank, w, 6, 28 + h + 8 + 24 * n as u32, l, 2, [0xf0, 0xd0, 0x80]) }
        for (f, tick, frac) in seen.iter().step_by(step) {
            let mut f = f.clone();
            f.colours = colours; f.marks = marks.clone(); f.shape = draw::shape(TIT_I);
            r.time_offset_s = (*tick as f32 + frac) * 0.05;
            r.set_living(Living { tick: *tick, figures: vec![f], foliage: foliage.clone(), ..Living::default() });
            let px = r.render(&view, &cam);
            let mut img = blank.clone();
            blit(&mut img, w, &px, w, h, 0, 28);
            ff.stdin.as_mut().unwrap().write_all(&img).unwrap();
        }
    }
    drop(ff.stdin.take());
    assert!(ff.wait().unwrap().success());
    println!("{path}");
}
