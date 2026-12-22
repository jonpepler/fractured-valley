//! Record people walking, stepping up, walking off a ledge, falling, lying,
//! getting up (and hugging, if they can) to an mp4, drawn on fv-render's
//! iso view.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release -p fv-body --example record_body -- --out OUT.mp4
//!
//! Options (all optional but `--out`):
//!   --out PATH     the mp4 to write; stills go beside it as
//!                  <stem>-t<tick>-<what>.png
//!   --ticks N      ticks to run (50 ms each), default 230
//!   --sub N        frames drawn per tick (between ticks the pose uses the
//!                  tick fraction, so motion is smooth), default 2
//!   --fps N        video frame rate, default 20 × sub (real speed); lower
//!                  for slow motion
//!   --scale N      screen pixels per sprite pixel, default 4
//!   --no-stills    write no PNG stills
//!
//! The scene (60 × 26 × 40 cells, 10 cm each; soil, wooden steps and
//! stone so the levels read): a terrace 0.8 m
//! high, two 30 cm steps up to a 1.4 m ledge, a 1.2 m drop to a floor at
//! 0.2 m, a back wall along the far side, and a 0.8 m wall at the far end.
//! Three people: two walk (1.4 and 1.1 m/s) and one runs (3.5 m/s) up the
//! steps and off the ledge; they fall, land, lie, get up, walk on to the
//! far wall (Blocked), and the two walkers then hug.
//!
//! **Interim figure drawing.** fv-render stores `Living` (`set_living`, set
//! here every frame) but doesn't draw figures yet (WO28). Until it does,
//! this example draws each `Figure` itself over the rendered frame: the
//! plan's bones as shaded capsules (plus shoes and hair), projected with
//! the renderer's iso projection, depth-sorted among themselves and hidden
//! behind solid cells in front of them (a ray toward the camera through the
//! world's cells), with a dark outline and a blob shadow. A label in the
//! corner says so.

use fv_body::body::*;
use fv_body::pose::{self, Smoother};
use fv_body::units::*;
use fv_body::*;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_core::view::Viewer;
use fv_core::world::World;
use fv_draw::{Figure, Living, Part};
use fv_render::{Camera, Renderer};
use std::io::Write;
use std::process::{Command as Process, Stdio};

const KG: i64 = 1_000_000_000;
const NX: usize = 60;
const NY: usize = 26;
const NZ: usize = 40;

struct Args { out: String, ticks: u64, sub: u32, fps: u32, scale: u32, stills: bool }

fn args() -> Args {
    let mut a = Args { out: String::new(), ticks: 230, sub: 2, fps: 0, scale: 4, stills: true };
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < raw.len() {
        let key = raw[i].as_str();
        if key == "--no-stills" { a.stills = false; i += 1; continue }
        let value = raw.get(i + 1).map(String::as_str).unwrap_or("");
        let num = || value.parse::<u64>().unwrap_or_else(|_| panic!("{key} needs a number, got {value:?}"));
        match key {
            "--out" => a.out = value.into(),
            "--ticks" => a.ticks = num(),
            "--sub" => a.sub = num().max(1) as u32,
            "--fps" => a.fps = num() as u32,
            "--scale" => a.scale = num().max(1) as u32,
            _ => panic!("unknown option {key}"),
        }
        i += 2;
    }
    assert!(!a.out.is_empty(), "--out PATH.mp4 is needed");
    if a.fps == 0 { a.fps = 20 * a.sub }
    a
}

/// The ground's top (cells) at column x.
fn top_at(x: usize) -> usize {
    match x { 0..=13 => 8, 14..=19 => 11, 20..=33 => 14, _ => 2 }
}

fn scene() -> World {
    let t = celsius(15);
    let mut w = World::new(NX, NY, NZ, 7, t);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let wood = Cell::solid_of(WOOD, 1000, 120, t, &subs);
    // Each level's top in its own matter (soil, wooden steps, stone), so
    // the steps read; the near strip (y ≥ 24) stays low so the terraces'
    // side shows their profile.
    for x in 0..NX { for y in 0..NY {
        let top = if y >= 24 { 2 } else { top_at(x) };
        for z in 0..top { w.set(x, y, z, if z + 1 < top || top == 2 { stone } else if top == 8 { soil } else if top == 11 { wood } else { stone }) }
    } }
    // A back wall along the far side (y = 0, 1) over the low floor.
    for x in 34..NX { for y in 0..2 { for z in 2..12 { w.set(x, y, z, stone) } } }
    // A wall at the far end, higher than a step.
    for x in 55..57 { for y in 2..NY { for z in 2..10 { w.set(x, y, z, stone) } } }
    bond_all(&mut w, natural_bonds);
    w
}

/// One thing a person does next, and when it counts as done.
#[derive(Clone, Debug)]
enum Step { Do(Act), Wait(u64) }

struct Person { id: u64, plan: Vec<Step>, next: usize, busy: bool, wait_until: u64, down: bool }

fn um(x: f64) -> i64 { (x * CELL as f64) as i64 }

fn people() -> (Vec<Body>, Vec<Person>) {
    let mut bodies = Vec::new();
    let mut ps = Vec::new();
    let walk = |x: f64, y: f64, v: i64| Step::Do(Act::WalkTo { goal: [um(x), um(y)], speed: mm_s(v) });
    // Two walkers and a runner, side by side on the terrace.
    for (id, y, x0, speed, start) in [(1u64, 9.5, 3.5, 1_400, 10u64), (2, 15.5, 2.5, 1_100, 18), (3, 21.5, 2.5, 3_500, 40)] {
        bodies.push(Body::new(id, Build::PERSON, 70 * KG, [um(x0), um(y), um(top_at(x0 as usize) as f64)], 50_000_000_000));
        let mut plan = vec![Step::Wait(start), walk(58.0, y, speed), walk(58.0, y, 1_200)];
        if id == 2 { plan.extend([walk(52.0, 12.0, 1_000), Step::Do(Act::Hug { partner: 1 })]) }
        ps.push(Person { id, plan, next: 0, busy: false, wait_until: 0, down: false });
    }
    (bodies, ps)
}

/// Drive each person through its plan.
fn drive(ps: &mut [Person], bodies: &mut Bodies, sim: &mut Sim, outcomes: &[(u64, Outcome)], tick: u64, log: &mut Vec<String>) {
    for (id, o) in outcomes {
        log.push(format!("tick {tick}: body {id} {o:?}"));
        let Some(p) = ps.iter_mut().find(|p| p.id == *id) else { continue };
        match o {
            Outcome::Fell { .. } => p.down = true,
            Outcome::Up => { p.down = false; p.busy = false }
            _ => if !p.down { p.busy = false },
        }
    }
    for p in ps.iter_mut() {
        // A fall (a walk that ends in one) keeps the person busy until up.
        if let Some(b) = bodies.list.iter().find(|b| b.id == p.id) { if matches!(b.mode, Mode::Fall { .. } | Mode::Lie { .. }) { p.down = true; continue } }
        if p.busy || p.down || tick < p.wait_until || p.next >= p.plan.len() { continue }
        let step = p.plan[p.next].clone();
        p.next += 1;
        match step {
            Step::Wait(n) => p.wait_until = tick + n,
            Step::Do(act) => {
                let r = bodies.act(p.id, act.clone(), sim);
                log.push(format!("tick {tick}: body {} {:?} → {:?}", p.id, act, r));
                match r {
                    // Hug: the partner may not be ready; try again shortly.
                    Some(Outcome::Refused) if matches!(act, Act::Hug { .. }) && p.next <= p.plan.len() => { p.next -= 1; p.wait_until = tick + 5 }
                    Some(_) => {}
                    None => p.busy = true,
                }
                // A hug completes for both partners: the other one too.
                if matches!(act, Act::Hug { .. }) && r.is_none() { p.busy = true }
            }
        }
    }
}

// ------------------------------------------------------------ drawing

/// The renderer's iso projection (fv-render/src/shader.wgsl): a world point
/// in cells to screen pixels.
struct Proj { origin: [f32; 2], scale: f32 }

impl Proj {
    fn new(camera: &Camera, width: u32, height: u32) -> Proj {
        let (nw, nh) = (width.div_ceil(camera.scale) as i32, height.div_ceil(camera.scale) as i32);
        let [cx, cy, cz] = camera.centre;
        Proj { origin: [(nw / 2 - 2 * (cx - cy) - 2) as f32, (nh / 2 - (cx + cy - 2 * cz) - 2) as f32], scale: camera.scale as f32 }
    }
    fn at(&self, p: [f32; 3]) -> [f32; 2] {
        [(2.0 * (p[0] - p[1]) + 2.0 + self.origin[0]) * self.scale, (p[0] + p[1] - 2.0 * p[2] + 2.0 + self.origin[1]) * self.scale]
    }
    /// Screen pixels per cell of radius (an iso sphere's outline, about).
    fn px_per_cell(&self) -> f32 { 2.5 * self.scale }
}

/// A capsule to draw: ends, radii (cells), colour.
struct Capsule { a: [f32; 3], b: [f32; 3], ra: f32, rb: f32, colour: [u8; 3] }

fn shade(c: [u8; 3], k: f32) -> [u8; 3] { c.map(|v| (v as f32 * k).clamp(0.0, 255.0) as u8) }

fn capsules(f: &Figure) -> Vec<Capsule> {
    use fv_draw::biped::*;
    let mut v = Vec::new();
    let colour = |p: Part| f.colours[p as usize];
    for &(a, b, ra, rb, part) in f.plan.bones() {
        // Legs a touch darker than the shirt (trousers).
        let c = if [L_HIP, R_HIP, L_KNEE, R_KNEE].contains(&a) { shade(colour(part), 0.62) } else { colour(part) };
        v.push(Capsule { a: f.joints[a], b: f.joints[b], ra: ra * f.size, rb: rb * f.size, colour: c });
    }
    // Overlay extras, not in the plan: neck, hair, shoes, hands.
    let j = &f.joints;
    let fw = [f.facing[0], f.facing[1], 0.0];
    let add = |p: [f32; 3], d: [f32; 3], k: f32| [p[0] + d[0] * k, p[1] + d[1] * k, p[2] + d[2] * k];
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let len = |a: [f32; 3]| (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-6);
    v.push(Capsule { a: j[NECK], b: j[HEAD], ra: 0.04 * f.size, rb: 0.04 * f.size, colour: colour(Part::Skin) });
    // Hair: a cap on the back and top of the head (away from the face),
    // along the head's own up (neck → head).
    let up = { let d = sub(j[HEAD], j[NECK]); let l = len(d); [d[0] / l, d[1] / l, d[2] / l] };
    let hair = add(add(j[HEAD], fw, -0.28), up, 0.25);
    v.push(Capsule { a: hair, b: hair, ra: 0.06 * f.size, rb: 0.06 * f.size, colour: colour(Part::Hair) });
    for (knee, foot) in [(L_KNEE, L_FOOT), (R_KNEE, R_FOOT)] {
        // The shoe points where the shin's forward side does, roughly the facing.
        let shin = sub(j[foot], j[knee]);
        let along = [shin[0] / len(shin), shin[1] / len(shin), shin[2] / len(shin)];
        let toe_dir = { let d = add(fw, along, -(fw[0] * along[0] + fw[1] * along[1])); let l = len(d); [d[0] / l, d[1] / l, d[2] / l] };
        let heel = add(j[foot], toe_dir, -0.25);
        let toe = add(add(j[foot], toe_dir, 1.15), along, 0.15);
        v.push(Capsule { a: heel, b: toe, ra: 0.03 * f.size, rb: 0.025 * f.size, colour: [52, 40, 32] });
    }
    for h in [L_HAND, R_HAND] { v.push(Capsule { a: j[h], b: j[h], ra: 0.03 * f.size, rb: 0.03 * f.size, colour: colour(Part::Skin) }) }
    v
}

/// Whether a point (cells) is hidden from the camera by solid cells: march
/// toward the camera along (1, 1, 1), which keeps the screen position.
fn hidden(w: &World, p: [f32; 3]) -> bool {
    let mut s = 0.35;
    loop {
        let q = [p[0] + s, p[1] + s, p[2] + s];
        if q[0] >= w.nx as f32 || q[1] >= w.ny as f32 || q[2] >= w.nz as f32 { return false }
        if q.iter().all(|&c| c >= 0.0) && ground::solid(w, [q[0] as i64, q[1] as i64, q[2] as i64]) { return true }
        s += 0.4;
    }
}

/// The highest solid top under a point (cells), for shadows.
fn ground_under(w: &World, p: [f32; 3]) -> f32 {
    let (x, y) = (p[0].floor() as i64, p[1].floor() as i64);
    let mut z = (p[2].floor() as i64).min(w.nz as i64 - 1);
    while z >= 0 { if ground::solid(w, [x, y, z]) { return (z + 1) as f32 } z -= 1 }
    0.0
}

/// Draw figures over an RGBA frame (the interim overlay; module docs).
fn draw_figures(px: &mut [u8], width: u32, height: u32, proj: &Proj, figs: &[Figure], w: &World) {
    let (wi, hi) = (width as i32, height as i32);
    let n = (width * height) as usize;
    let mut depth = vec![f32::NEG_INFINITY; n];
    let mut colour = vec![[0u8; 3]; n];
    let k = proj.px_per_cell();
    // Blob shadows on the ground under each body's middle.
    for f in figs {
        let c = f.joints.first().copied().unwrap_or(f.at);
        let g = ground_under(w, [c[0], c[1], c[2]]);
        let height = (c[2] - g).max(0.0);
        let r = (2.2 - height * 0.05).max(1.0);
        let gp = [c[0], c[1], g];
        if hidden(w, [gp[0], gp[1], gp[2] + 0.01]) { continue }
        let s = proj.at(gp);
        let (rx, ry) = (r * 2.8 * proj.scale, r * 1.4 * proj.scale);
        for y in (s[1] - ry) as i32..=(s[1] + ry) as i32 {
            for x in (s[0] - rx) as i32..=(s[0] + rx) as i32 {
                if x < 0 || y < 0 || x >= wi || y >= hi { continue }
                let d = ((x as f32 + 0.5 - s[0]) / rx).powi(2) + ((y as f32 + 0.5 - s[1]) / ry).powi(2);
                if d > 1.0 { continue }
                let i = (y * wi + x) as usize * 4;
                let a = 0.45 * (1.0 - d * d);
                for ch in 0..3 { px[i + ch] = (px[i + ch] as f32 * (1.0 - a)) as u8 }
            }
        }
    }
    for f in figs {
        for c in capsules(f) {
            let (sa, sb) = (proj.at(c.a), proj.at(c.b));
            let (da, db) = (c.a[0] + c.a[1] + c.a[2], c.b[0] + c.b[1] + c.b[2]);
            let rmax = c.ra.max(c.rb) * k;
            let (x0, x1) = ((sa[0].min(sb[0]) - rmax).floor() as i32, (sa[0].max(sb[0]) + rmax).ceil() as i32);
            let (y0, y1) = ((sa[1].min(sb[1]) - rmax).floor() as i32, (sa[1].max(sb[1]) + rmax).ceil() as i32);
            let seg = [sb[0] - sa[0], sb[1] - sa[1]];
            let l2 = (seg[0] * seg[0] + seg[1] * seg[1]).max(1e-6);
            for y in y0.max(0)..=y1.min(hi - 1) {
                for x in x0.max(0)..=x1.min(wi - 1) {
                    let q = [x as f32 + 0.5, y as f32 + 0.5];
                    let t = (((q[0] - sa[0]) * seg[0] + (q[1] - sa[1]) * seg[1]) / l2).clamp(0.0, 1.0);
                    let m = [sa[0] + seg[0] * t, sa[1] + seg[1] * t];
                    let d = ((q[0] - m[0]).powi(2) + (q[1] - m[1]).powi(2)).sqrt();
                    let r = c.ra + (c.rb - c.ra) * t;
                    let rp = r * k;
                    if d > rp { continue }
                    let h = (1.0 - (d / rp).powi(2)).max(0.0).sqrt();
                    // Depth key as the renderer's: x + y + z, the front of
                    // the capsule toward the camera.
                    let z = da + (db - da) * t + h * r * 1.732;
                    let i = (y * wi + x) as usize;
                    if z <= depth[i] { continue }
                    let p3 = {
                        let a = [c.a[0] + (c.b[0] - c.a[0]) * t, c.a[1] + (c.b[1] - c.a[1]) * t, c.a[2] + (c.b[2] - c.a[2]) * t];
                        let o = h * r * 0.577;
                        [a[0] + o, a[1] + o, a[2] + o]
                    };
                    if hidden(w, p3) { continue }
                    depth[i] = z;
                    // Light from up and to the left on screen.
                    let lx = (q[0] - m[0]) / rp;
                    let ly = (q[1] - m[1]) / rp;
                    let lit = 0.62 + 0.30 * h - 0.18 * (lx * 0.5 + ly * 0.8);
                    colour[i] = shade(c.colour, lit);
                }
            }
        }
    }
    // Write, with a dark outline round each figure and where one part lies
    // well in front of another.
    let o = (proj.scale as i32 / 2).max(1);
    let outline = [24u8, 20, 22];
    for y in 0..hi {
        for x in 0..wi {
            let i = (y * wi + x) as usize;
            let here = depth[i];
            let mut edge = false;
            let mut near = false;
            for (dx, dy) in [(o, 0), (-o, 0), (0, o), (0, -o)] {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= wi || ny >= hi { continue }
                let d = depth[(ny * wi + nx) as usize];
                if here == f32::NEG_INFINITY { if d > f32::NEG_INFINITY { near = true } } else if d < here - 2.5 { edge = true }
            }
            let p = i * 4;
            if here > f32::NEG_INFINITY {
                let c = if edge { shade(colour[i], 0.55) } else { colour[i] };
                px[p..p + 3].copy_from_slice(&c);
            } else if near {
                px[p..p + 3].copy_from_slice(&outline);
            }
        }
    }
}

fn label(px: &mut Vec<u8>, width: u32, height: u32, lines: &[&str]) {
    let mut c = fv_render::layers::Canvas { w: width, h: height, px: std::mem::take(px) };
    for (n, s) in lines.iter().enumerate() {
        let y = 6 + n as i32 * 12;
        let wpx = fv_render::layers::text_width(s, 1);
        c.rect(4, y - 2, wpx + 6, 12, [20, 20, 24]);
        c.text(7, y, s, [225, 225, 225], 1);
    }
    *px = c.px;
}

fn write_png(path: &str, width: u32, height: u32, rgba: &[u8]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).expect("create png"));
    let mut enc = png::Encoder::new(file, width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(rgba)).expect("write png");
}

fn mode_name(m: &Mode) -> String {
    match m {
        Mode::Stand => "stand".into(), Mode::Walk { speed, .. } => if *speed >= walk::run_speed(Build::PERSON.leg) { "run".into() } else { "walk".into() },
        Mode::Fall { .. } => "fall".into(), Mode::Lie { ticks } => if (*ticks as f32) < pose::GET_UP { "get-up".into() } else { "lie".into() },
        Mode::Climb(_) => "climb".into(), Mode::Eat(_) => "eat".into(), Mode::Joint(j) => format!("{:?}", j.role).to_lowercase(),
    }
}

fn main() {
    let a = args();
    let world = scene();
    // Framed to hold the whole box and a person standing on its highest
    // ground, with room for the label above.
    let camera = Camera { centre: [NX as i32 / 2, NY as i32 / 2, 5], scale: a.scale };
    let native = (2 * (NX + NY) + 12, NX + NY + 58);
    let (width, height) = ((native.0 as u32 * a.scale).next_multiple_of(2), (native.1 as u32 * a.scale).next_multiple_of(2));
    let mut sim = Sim::new(world, Sky::afternoon());
    let mut renderer = Renderer::new_headless(width, height).expect("GPU");
    renderer.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
    renderer.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
    let info = renderer.device().adapter_info();
    println!("image {width}×{height}, GPU: {} ({:?}), {} frames a tick at {} fps", info.name, info.backend, a.sub, a.fps);
    let mut viewer = Viewer::new();
    viewer.blend = 0.1;
    let proj = Proj::new(&camera, width, height);
    let (list, mut ps) = people();
    let mut bodies = Bodies::default();
    for b in list { bodies.add(b) }
    let mut smoother = Smoother::default();
    if let Some(dir) = std::path::Path::new(&a.out).parent() { if !dir.as_os_str().is_empty() { std::fs::create_dir_all(dir).expect("output directory") } }
    let stem = a.out.trim_end_matches(".mp4").to_string();
    let mut ff = Process::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{width}x{height}"), "-r", &a.fps.to_string(), "-i", "-",
               "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16", "-preset", "veryfast", &a.out])
        .stdin(Stdio::piped()).spawn().expect("start ffmpeg");
    let mut log = Vec::new();
    // Stills: body 1 mid-walk, in the air, flat on the ground, kneeling;
    // body 3 running; the hug.
    let mut stills_left: Vec<(&str, Box<dyn Fn(&Bodies) -> bool>)> = vec![
        ("walk", Box::new(|bs: &Bodies| matches!(bs.list[0].mode, Mode::Walk { .. }) && bs.list[0].pos[0] > um(24.0))),
        ("run", Box::new(|bs: &Bodies| matches!(bs.list[2].mode, Mode::Walk { .. }) && bs.list[2].pos[0] > um(16.0))),
        ("fall", Box::new(|bs: &Bodies| matches!(bs.list[0].mode, Mode::Fall { .. }) && bs.list[0].pos[2] < um(9.0))),
        ("lie", Box::new(|bs: &Bodies| matches!(bs.list[0].mode, Mode::Lie { ticks } if ticks == 15))),
        ("get-up", Box::new(|bs: &Bodies| matches!(bs.list[0].mode, Mode::Lie { ticks } if ticks == 5))),
        ("hug", Box::new(|bs: &Bodies| matches!(&bs.list[0].mode, Mode::Joint(j) if j.t == 20))),
    ];
    let mut frames = 0;
    let t0 = std::time::Instant::now();
    for tick in 0..a.ticks {
        sim.step();
        let o = bodies.step(&mut sim);
        drive(&mut ps, &mut bodies, &mut sim, &o, tick, &mut log);
        for b in &bodies.list { assert_eq!(b.gap(), (0, 0), "body {} books at tick {tick}", b.id) }
        let view = viewer.view_sim(&sim);
        if tick < 10 { continue } // the light settles
        // The terrain changes only per tick: render it once, draw the
        // figures over it `sub` times.
        let base = renderer.render(&view, &camera);
        let still = if a.stills { stills_left.iter().position(|(_, f)| f(&bodies)) } else { None };
        for s in 0..a.sub {
            let frac = s as f32 / a.sub as f32;
            let figs: Vec<Figure> = pose::figures(&bodies.list, Some(&sim.world), sim.world.tick, frac)
                .into_iter().zip(&bodies.list).map(|(f, b)| smoother.apply(b, sim.world.tick, frac, f)).collect();
            renderer.set_living(Living { tick: sim.world.tick, figures: figs.clone(), ..Default::default() });
            let mut px = base.clone();
            draw_figures(&mut px, width, height, &proj, &renderer.living().figures, &sim.world);
            let modes: Vec<String> = bodies.list.iter().map(|b| format!("{}:{}", b.id, mode_name(&b.mode))).collect();
            let line2 = format!("t {:.2} s  {}", (tick as f32 + frac) * 0.05, modes.join(" "));
            label(&mut px, width, height, &["fv-body record_body - figures: interim overlay (fv-render doesn't draw Living yet)", &line2]);
            ff.stdin.as_mut().unwrap().write_all(&px).expect("write to ffmpeg");
            frames += 1;
            if s == 0 { if let Some(k) = still {
                let path = format!("{stem}-t{tick:04}-{}.png", stills_left[k].0);
                write_png(&path, width, height, &px);
                println!("still {path}");
            }}
        }
        if let Some(k) = still { let _ = stills_left.remove(k); }
    }
    drop(ff.stdin.take());
    ff.wait().expect("ffmpeg");
    for l in &log { println!("{l}") }
    println!("{} ({frames} frames, {:.1} s of world time) in {:.0} s", a.out, a.ticks as f32 * 0.05, t0.elapsed().as_secs_f32());
    println!("world books: energy gap {}, mass gap {}", sim.energy_gap(), sim.mass_gap());
}
