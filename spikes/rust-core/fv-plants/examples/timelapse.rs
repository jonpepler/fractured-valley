//! A time-lapse of growing vegetation, drawn with fv-render's pixel art.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release -p fv-plants --example timelapse -- --scene grove --years 20
//!
//! Each frame runs plant-days on the growth clock, then lights a copy of the
//! world for a few ordinary ticks (the picture needs a tick's light; the copy
//! is thrown away, so the run is the growth clock alone) and draws it under
//! the afternoon sky from a fixed camera that frames the whole patch. How
//! plants look (live or dead grass, spring, summer and autumn leaves, leaf
//! litter, drought, how full a cell is) goes to the renderer as
//! `fv_draw::Living::foliage` (WO28). A caption (year, month, trees alive)
//! and a bar (green: the live share of the grass) sit in the corner.
//!
//! Scenes:
//!   valley  fv-core's valley, grass everywhere (default size 48, height 48)
//!   meadow  gently stepped soil, a few grass patches to spread from (32, 24)
//!   grove   an open grassy meadow with an oak, a birch, a hazel, a spruce
//!           and a second oak planted as seedlings (48, 128)
//!   edge    a forest edge: a band of parent trees (oaks, birches, hazels)
//!           planted as seedlings along x = 0…14 of a grassy meadow --size
//!           cells long and half as wide; their seed colonises the meadow
//!           (64 × 32, height 128). Parents seed from 7 (hazel), 8 (birch)
//!           and 15 years (oak): use --warmup-years.
//!
//! Options (all optional):
//!   --scene S            valley, meadow, grove or edge
//!   --size N             world is N×N cells (edge: N×N/2), 10 cm each
//!   --height N           world height in cells
//!   --years Y            recorded years, default 2
//!   --warmup-years N     years grown before the first frame, default 0
//!   --days-per-frame D   plant-days per frame in the growing season
//!                        (day 80–325: spring to the end of leaf fall), default 7
//!   --winter-days D      plant-days per frame outside it, default 7
//!                        (grove/edge: 30)
//!   --start-doy D        day of the year the run starts, default 60
//!                        (grove/edge: 100)
//!   --seed N             terrain and plant seed, default 7
//!   --step-days N        plant-days per growth step (Flora::step_days),
//!                        default 1 (grove/edge: 5)
//!   --tree-light-every N days between tree light measurements, default 30
//!   --light-ticks N      ticks run on the copy before each frame, default 4
//!   --scale N            screen pixels per sprite pixel, default 3
//!   --fps N              video frame rate, default 12
//!   --foliage F          on (default) or off (cells drawn from their
//!                        substance alone)
//!   --parents N          edge: parent trees, default 6 (two staggered
//!                        rows); otherwise rows 0.5 m apart from x = 3
//!   --out DIR            output directory, default render
//!   --fresh              ignore a checkpoint and start again
//!   --stop-after N       stop after N frames this run (to test resuming)
//!
//! Checkpoints: the run saves itself (fv_core::checkpoint of the sim, and
//! the flora alongside: columns' live/roots, trees, seed bank, calendar)
//! after each warm-up year and each recorded year, into DIR/<tag>.work/,
//! with the video so far as finished segments. Run the same command again
//! to resume after a restart. At the end the segments are joined into
//! DIR/<tag>.mp4 and a contact sheet DIR/<tag>_sheet.png (six stills through
//! the last recorded year) is cut from it. <tag> is
//! timelapse_<scene>_s<size>_y<years>[_w<warmup>][_p<parents>][_nofoliage]. Asserts the
//! books are exact at every checkpoint and at the end.

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::view::Viewer;
use fv_core::world::World;
use fv_draw::{Leafy, Living};
use fv_plants::flora::{Flora, Tally};
use fv_plants::grass::Column;
use fv_plants::species::*;
use fv_plants::tree::{self, Tree};
use fv_render::layers::{text_width, tile, Canvas};
use fv_render::{Camera, Renderer};
use std::io::{Read, Write};
use std::process::{Command as Process, Stdio};
use std::time::Instant;

struct Args {
    scene: String,
    size: usize,
    height: usize,
    years: u32,
    warmup_years: u32,
    days_per_frame: u32,
    winter_days: u32,
    start_doy: u32,
    seed: u64,
    step_days: u32,
    tree_light_every: u32,
    light_ticks: u32,
    scale: u32,
    fps: u32,
    foliage: bool,
    parents: usize,
    out: String,
    fresh: bool,
    stop_after: Option<u64>,
}

fn args() -> Args {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let scene = raw.iter().position(|a| a == "--scene").and_then(|i| raw.get(i + 1)).cloned().unwrap_or("valley".into());
    let trees = scene == "grove" || scene == "edge";
    let (size, height) = match scene.as_str() { "meadow" => (32, 24), "grove" => (48, 128), "edge" => (64, 128), "valley" => (48, 48), s => panic!("--scene is valley, meadow, grove or edge, not {s:?}") };
    let mut a = Args {
        scene, size, height, years: 2, warmup_years: 0, days_per_frame: 7, winter_days: if trees { 30 } else { 7 },
        start_doy: if trees { 100 } else { 60 }, seed: 7, step_days: if trees { 5 } else { 1 }, tree_light_every: 30,
        light_ticks: 4, scale: 3, fps: 12, foliage: true, parents: 6, out: "render".into(), fresh: false, stop_after: None,
    };
    let mut i = 0;
    while i < raw.len() {
        let key = raw[i].as_str();
        if key == "--fresh" { a.fresh = true; i += 1; continue }
        let value = raw.get(i + 1).map(String::as_str).unwrap_or("");
        let num = || value.parse::<u64>().unwrap_or_else(|_| panic!("{key} needs a number, got {value:?}"));
        match key {
            "--scene" => {}
            "--size" => a.size = num() as usize,
            "--height" => a.height = num() as usize,
            "--years" => a.years = num() as u32,
            "--warmup-years" => a.warmup_years = num() as u32,
            "--days-per-frame" => a.days_per_frame = num().max(1) as u32,
            "--winter-days" => a.winter_days = num().max(1) as u32,
            "--start-doy" => a.start_doy = num() as u32 % 365,
            "--seed" => a.seed = num(),
            "--step-days" => a.step_days = num().max(1) as u32,
            "--tree-light-every" => a.tree_light_every = num() as u32,
            "--light-ticks" => a.light_ticks = num().max(1) as u32,
            "--scale" => a.scale = num().max(1) as u32,
            "--fps" => a.fps = num().max(1) as u32,
            "--foliage" => a.foliage = match value { "on" => true, "off" => false, _ => panic!("--foliage is on or off") },
            "--out" => a.out = value.into(),
            "--stop-after" => a.stop_after = Some(num()),
            "--parents" => a.parents = num().max(1) as usize,
            _ => panic!("unknown option {key}"),
        }
        i += 2;
    }
    a
}

// ---------------------------------------------------------------- scenes

/// A flat-ish soil world: soil over stone, the ground stepping up and down
/// by at most one cell (grass spreads only across one-cell steps), with a
/// few small patches of grass to spread from.
fn meadow(n: usize, nz: usize, seed: u64) -> World {
    let t = fv_core::units::celsius(15);
    let mut w = World::new(n, n, nz, seed, t);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 1_200, t, &subs);
    // Gentle terraces: height from a slow diagonal ramp, 0–2 cells.
    let lift = |x: usize, y: usize| ((x + 2 * y) * 3 / (3 * n)).min(2);
    let tops: Vec<usize> = (0..n * n).map(|i| 6 + lift(i % n, i / n)).collect();
    for y in 0..n { for x in 0..n {
        let top = tops[y * n + x];
        for z in 0..=top { w.set(x, y, z, if z < 2 { stone } else { soil }) }
    }}
    // A few patches, each a plus of five cells.
    let mut patches = vec![(n / 4, n / 4), (3 * n / 4, n / 3), (n / 2, 3 * n / 4)];
    if n >= 32 { patches.push((n / 5, 4 * n / 5)) }
    for (i, &(px, py)) in patches.iter().enumerate() {
        let (px, py) = ((px + fv_core::rng::hash(seed, i as u64, 0, 1) as usize % 3) % n, py);
        for (dx, dy) in [(0i64, 0i64), (1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (x, y) = ((px as i64 + dx).clamp(0, n as i64 - 1) as usize, (py as i64 + dy).clamp(0, n as i64 - 1) as usize);
            let top = tops[y * n + x];
            if top + 1 < nz { w.set(x, y, top + 1, grass) }
        }
    }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

/// A flat grassy field: 2 cells of stone, 4 of moist soil, a full cell of
/// grass on every column, air above (as fv-plants' tree tests, with grass).
fn field(nx: usize, ny: usize, nz: usize, seed: u64) -> World {
    let t = fv_core::units::celsius(12);
    let mut w = World::new(nx, ny, nz, seed, t);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1_000, 2, t, &subs);
    let soil = Cell::solid_of(SOIL, 1_000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, 1_000, 1_200, t, &subs);
    for y in 0..ny { for x in 0..nx {
        for z in 0..2 { w.set(x, y, z, stone) }
        for z in 2..6 { w.set(x, y, z, soil) }
        w.set(x, y, 6, grass);
    }}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

fn build(a: &Args) -> World {
    match a.scene.as_str() {
        "meadow" => meadow(a.size, a.height, a.seed),
        "grove" => field(a.size, a.size, a.height, a.seed),
        "edge" => field(a.size, a.size / 2, a.height, a.seed),
        _ => fv_core::scene::valley(a.seed, a.size, a.height, 1_200).world,
    }
}

/// The seedlings a scene starts with (x, y, species).
fn plantings(a: &Args) -> Vec<(usize, usize, u8)> {
    let n = a.size;
    match a.scene.as_str() {
        "grove" => vec![(n / 4, n / 4, OAK), (3 * n / 4, n / 4, BIRCH), (n / 2, n / 2, HAZEL), (3 * n / 4, 3 * n / 4, SPRUCE), (n / 4, 3 * n / 4, OAK)],
        "edge" => {
            // The parent band along x = 4…11, 0.5 m apart across the width,
            // in two staggered rows.
            let ny = n / 2;
            let row = [OAK, BIRCH, HAZEL, OAK, HAZEL, BIRCH];
            let per = (ny - 2) / 5;
            if a.parents == 6 && per == 6 {
                (0..per).map(|k| (if k % 2 == 0 { 4 } else { 11 }, 2 + k * 5, row[k % row.len()])).collect()
            } else {
                // --parents N: rows 0.5 m apart from x = 3, each staggered,
                // `per` trees to a row, species in turn.
                (0..a.parents).map(|i| {
                    let (r, k) = (i / per, i % per);
                    (3 + 5 * r, (2 + k * 5 + if r % 2 == 1 { 2 } else { 0 }).min(ny - 2), row[(i + r) % row.len()])
                }).collect()
            }
        }
        _ => Vec::new(),
    }
}

/// The on-screen note of what is simulated, scripted and composited.
fn disclosure(a: &Args) -> Vec<String> {
    let start = match a.scene.as_str() {
        "edge" => format!("parent seedlings planted{}", if a.warmup_years > 0 { format!(", {} y unrecorded", a.warmup_years) } else { String::new() }),
        "grove" => "seedlings planted at start".into(),
        "meadow" => "a few grass patches at start".into(),
        _ => "fv-core's valley scene at start".into(),
    };
    vec![
        "SIMULATED: grass and trees growing, seeding, dying (fv-plants growth".into(),
        "  clock; all plant matter is engine matter, books exact)".into(),
        format!("SCRIPTED: {start}; fixed afternoon sky"),
        "COMPOSITED: each frame lit by 4 ticks on a copy; plant colours".into(),
        format!("  {}; captions", if a.foliage { "from plant state (fv-draw foliage)" } else { "from substance only" }),
    ]
}

// ---------------------------------------------------------------- checkpoints

const MAGIC: &[u8] = b"FVTL2";

struct Rd<'a> { b: &'a [u8], at: usize }
impl Rd<'_> {
    fn take(&mut self, n: usize) -> &[u8] { let s = &self.b[self.at..self.at + n]; self.at += n; s }
    fn u8(&mut self) -> u8 { self.take(1)[0] }
    fn u16(&mut self) -> u16 { u16::from_le_bytes(self.take(2).try_into().unwrap()) }
    fn u32(&mut self) -> u32 { u32::from_le_bytes(self.take(4).try_into().unwrap()) }
    fn u64(&mut self) -> u64 { u64::from_le_bytes(self.take(8).try_into().unwrap()) }
    fn i64(&mut self) -> i64 { i64::from_le_bytes(self.take(8).try_into().unwrap()) }
    fn i128(&mut self) -> i128 { i128::from_le_bytes(self.take(16).try_into().unwrap()) }
    fn bytes(&mut self) -> Vec<u8> { let n = self.u64() as usize; self.take(n).to_vec() }
}
fn put_bytes(o: &mut Vec<u8>, b: &[u8]) { o.extend_from_slice(&(b.len() as u64).to_le_bytes()); o.extend_from_slice(b) }

/// The flora's state, until fv-core's `Sim::ext` slot carries it.
fn encode_flora(f: &Flora) -> Vec<u8> {
    assert!(f.climate == fv_plants::calendar::Climate::Temperate, "checkpoints save the temperate climate only");
    let mut o = Vec::new();
    for v in [f.seed, f.day] { o.extend_from_slice(&v.to_le_bytes()) }
    for v in [f.start_doy, f.step_days, f.light_every, f.light_ticks, f.tree_light_every, f.next_id, f.germ_year, f.recruits] { o.extend_from_slice(&v.to_le_bytes()) }
    o.push(f.rot_on as u8);
    o.extend_from_slice(&f.tally.days.to_le_bytes());
    for v in [f.tally.stored, f.tally.co2_in, f.tally.vapour_out] { o.extend_from_slice(&v.to_le_bytes()) }
    o.extend_from_slice(&f.tally.undone.to_le_bytes());
    o.extend_from_slice(&(f.columns.len() as u32).to_le_bytes());
    for c in &f.columns {
        for v in [c.x, c.y, c.top] { o.extend_from_slice(&v.to_le_bytes()) }
        o.push(c.soil);
        for v in [c.par_j, c.live, c.roots] { o.extend_from_slice(&v.to_le_bytes()) }
    }
    o.extend_from_slice(&(f.trees.len() as u32).to_le_bytes());
    for t in &f.trees { t.encode(&mut o) }
    tree::encode_seeds(&f.seeds, &mut o);
    o
}

fn decode_flora(sim: &Sim, b: &[u8]) -> Flora {
    let mut r = Rd { b, at: 0 };
    let (seed, day) = (r.u64(), r.u64());
    let start_doy = r.u32();
    let mut f = Flora::new(sim, seed, start_doy);
    f.day = day;
    f.step_days = r.u32(); f.light_every = r.u32(); f.light_ticks = r.u32(); f.tree_light_every = r.u32();
    f.next_id = r.u32(); f.germ_year = r.u32(); f.recruits = r.u32();
    f.rot_on = r.u8() != 0;
    f.tally = Tally { days: r.u64(), stored: r.i128(), co2_in: r.i128(), vapour_out: r.i128(), undone: r.u64() };
    let n = r.u32() as usize;
    f.columns = (0..n).map(|_| Column { x: r.u16(), y: r.u16(), top: r.u16(), soil: r.u8(), par_j: r.i64(), live: r.i64(), roots: r.i64() }).collect();
    f.col_at = vec![u32::MAX; sim.world.nx * sim.world.ny];
    for (i, c) in f.columns.iter().enumerate() { f.col_at[c.y as usize * sim.world.nx + c.x as usize] = i as u32 }
    let nt = r.u32() as usize;
    f.trees = (0..nt).map(|_| { let (t, used) = Tree::decode(&r.b[r.at..]).expect("tree decodes"); r.at += used; t }).collect();
    let (seeds, used) = tree::decode_seeds(&r.b[r.at..]).expect("seed bank decodes");
    r.at += used;
    f.seeds = seeds;
    assert_eq!(r.at, b.len(), "flora checkpoint fully read");
    f
}

/// Where the run is: the next frame to draw and the next video segment.
struct Saved { frame: u64, segment: u32, sim: Sim, flora: Flora }

fn save(path: &str, key: &str, frame: u64, segment: u32, sim: &Sim, flora: &Flora) {
    let mut o = MAGIC.to_vec();
    put_bytes(&mut o, key.as_bytes());
    o.extend_from_slice(&frame.to_le_bytes());
    o.extend_from_slice(&segment.to_le_bytes());
    put_bytes(&mut o, &fv_core::checkpoint::export(sim));
    put_bytes(&mut o, &encode_flora(flora));
    let tmp = format!("{path}.tmp");
    std::fs::write(&tmp, &o).expect("write checkpoint");
    std::fs::rename(&tmp, path).expect("move checkpoint into place");
}

fn load(path: &str, key: &str) -> Option<Saved> {
    let mut b = Vec::new();
    std::fs::File::open(path).ok()?.read_to_end(&mut b).ok()?;
    if !b.starts_with(MAGIC) { return None }
    let mut r = Rd { b: &b, at: MAGIC.len() };
    let k = r.bytes();
    if k != key.as_bytes() { eprintln!("checkpoint {path} is for another command ({}); starting afresh", String::from_utf8_lossy(&k)); return None }
    let (frame, segment) = (r.u64(), r.u32());
    let sim = fv_core::checkpoint::import(&r.bytes());
    let flora = decode_flora(&sim, &r.bytes());
    Some(Saved { frame, segment, sim, flora })
}

/// One line per tree: species, where, alive or how it died, age, height.
fn list_trees(sim: &Sim, flora: &Flora) {
    for t in &flora.trees {
        println!("  tree {:3} {:6} at ({:2}, {:2}): {}, {} y ({} new years), {:.1} m, stress years {}", t.id, t.species().name, t.base[0], t.base[1],
                 if t.alive { "alive".to_string() } else { format!("dead ({:?})", t.death) }, t.age_days / 365, t.year, t.height_cells(&sim.world) as f64 / 10.0, t.stress_years);
    }
}

fn exact(sim: &Sim, what: &str) {
    assert_eq!(sim.energy_gap(), 0, "{what}: energy gap");
    assert_eq!(sim.mass_gap(), 0, "{what}: mass gap");
    assert!(sim.first_impossible().is_none(), "{what}: impossible store {:?}", sim.first_impossible());
}

// ---------------------------------------------------------------- video

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
/// First day of each month (0-based day of the year).
const MONTH_START: [u32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
fn month(doy: u32) -> usize { MONTH_START.iter().rposition(|&d| doy >= d).unwrap_or(0) }

/// Contact sheet: the frames nearest these days in the last recorded year.
const SHEET: [(u32, &str); 6] = [(110, "spring"), (160, "early summer"), (210, "summer"), (275, "autumn"), (300, "late autumn"), (15, "winter")];

fn ffmpeg(args: &[&str]) -> std::process::Child {
    Process::new("ffmpeg").args(["-y", "-loglevel", "error"]).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("start ffmpeg")
}

fn encoder(path: &str, w: u32, h: u32, fps: u32) -> std::process::Child {
    let (size, fps) = (format!("{w}x{h}"), fps.to_string());
    ffmpeg(&["-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-r", &fps, "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16", "-preset", "veryfast", path])
}

fn finish(mut p: std::process::Child, what: &str) {
    drop(p.stdin.take());
    assert!(p.wait().expect("ffmpeg").success(), "ffmpeg failed: {what}");
}

/// Plant-days from the first frame to each frame.
fn schedule(a: &Args, start_doy: u32) -> Vec<u64> {
    let total = a.years as u64 * 365;
    let mut v = vec![0u64];
    let mut d = 0;
    while d < total {
        let doy = ((start_doy as u64 + d) % 365) as u32;
        d = (d + if (80..325).contains(&doy) { a.days_per_frame } else { a.winter_days } as u64).min(total);
        v.push(d);
    }
    v
}

fn main() {
    let a = args();
    std::fs::create_dir_all(&a.out).expect("make output directory");
    let tag = format!("timelapse_{}_s{}_y{}{}{}{}", a.scene, a.size, a.years, if a.warmup_years > 0 { format!("_w{}", a.warmup_years) } else { String::new() },
                      if a.scene == "edge" && a.parents != 6 { format!("_p{}", a.parents) } else { String::new() }, if a.foliage { "" } else { "_nofoliage" });
    let work = format!("{}/{tag}.work", a.out);
    std::fs::create_dir_all(&work).expect("make work directory");
    let ck_path = format!("{work}/checkpoint.bin");
    // Everything that changes what the run grows or draws.
    let key = format!("{tag} h{} d{} wd{} doy{} seed{} sd{} tle{} lt{} sc{} fps{}", a.height, a.days_per_frame, a.winter_days, a.start_doy, a.seed, a.step_days, a.tree_light_every, a.light_ticks, a.scale, a.fps);
    let started = Instant::now();

    let resumed = if a.fresh { None } else { load(&ck_path, &key) };
    let (mut sim, mut flora, mut next_frame, mut segment) = match resumed {
        Some(s) => {
            println!("resumed from {ck_path}: day {}, frame {}, segment {}", s.flora.day, s.frame, s.segment);
            exact(&s.sim, "resumed");
            list_trees(&s.sim, &s.flora);
            (s.sim, s.flora, s.frame, s.segment)
        }
        None => {
            let mut sim = Sim::new(build(&a), Sky::afternoon());
            let mut flora = Flora::new(&sim, a.seed, a.start_doy);
            flora.step_days = a.step_days;
            flora.tree_light_every = a.tree_light_every;
            for (x, y, s) in plantings(&a) {
                if flora.plant_tree(&mut sim, x, y, s).is_none() { eprintln!("couldn't plant {} at ({x}, {y})", SPECIES[s as usize].name) }
            }
            exact(&sim, "planted");
            for f in std::fs::read_dir(&work).into_iter().flatten().flatten() { let _ = std::fs::remove_file(f.path()); }
            (sim, flora, 0, 0)
        }
    };
    // Segments past the checkpoint were cut short: drop them.
    for f in std::fs::read_dir(&work).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().to_string();
        if let Some(k) = name.strip_prefix("seg-").and_then(|s| s.strip_suffix(".mp4")).and_then(|s| s.parse::<u32>().ok()) { if k >= segment { let _ = std::fs::remove_file(f.path()); } }
    }
    let (nx, ny, nz) = (sim.world.nx, sim.world.ny, sim.world.nz);

    // Warm-up: grow without frames, a checkpoint each year.
    let warm = a.warmup_years as u64 * 365;
    while flora.day < warm {
        let t = Instant::now();
        let d = (warm - flora.day).min(365) as u32;
        flora.grow_days(&mut sim, d);
        exact(&sim, "warm-up");
        save(&ck_path, &key, 0, 0, &sim, &flora);
        println!("warm-up day {}: {} trees alive of {}, recruits {}, tallest {:.1} m, {:.0} s", flora.day, flora.trees.iter().filter(|t| t.alive).count(), flora.trees.len(), flora.recruits,
                 flora.trees.iter().filter(|t| t.alive).map(|t| t.height_cells(&sim.world)).max().unwrap_or(0) as f64 / 10.0, t.elapsed().as_secs_f64());
    }

    let rec_doy = ((a.start_doy as u64 + warm) % 365) as u32;
    let sched = schedule(&a, rec_doy);
    let frames = sched.len() as u64;
    // The whole box, as record.rs's --focus world frames it.
    let (native_w, native_h) = (2 * (nx + ny) + 16, nx + ny + nz + 24);
    let width = (native_w as u32 * a.scale).next_multiple_of(2);
    let height = (native_h as u32 * a.scale).next_multiple_of(2);
    let camera = Camera { centre: [nx as i32 / 2, ny as i32 / 2, nz as i32 / 4], scale: a.scale };
    let mut renderer = Renderer::new_headless(width, height).expect("GPU");
    renderer.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
    renderer.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
    renderer.set_sky(&sim.sky);
    let info = renderer.device().adapter_info();
    println!("{nx}×{ny}×{nz} cells, {} columns, {} trees, {frames} frames, image {width}×{height}, GPU: {} ({:?})", flora.columns.len(), flora.trees.len(), info.name, info.backend);

    let mut video = (next_frame < frames).then(|| encoder(&format!("{work}/seg-{segment:03}.mp4"), width, height, a.fps));
    let mut sent: Option<Vec<Leafy>> = None;
    let (mut grow_s, mut light_s, mut look_s, mut render_s, mut drawn) = (0.0, 0.0, 0.0, 0.0, 0u64);
    let mut year_t = Instant::now();
    while next_frame < frames {
        let f = next_frame;
        let target = warm + sched[f as usize];
        let t = Instant::now();
        if flora.day < target { flora.grow_days(&mut sim, (target - flora.day) as u32) }
        grow_s += t.elapsed().as_secs_f64();
        if let Some(bad) = sim.first_impossible() { panic!("day {}: impossible store after growth: {bad:?}", flora.day) }

        // View only: light a copy of the world for a few ticks, draw the copy.
        let t = Instant::now();
        sim.sync();
        let mut lit = Sim::new(sim.world.clone(), sim.sky);
        let mut viewer = Viewer::new();
        viewer.blend = 1.0 / a.light_ticks as f32;
        let mut view = None;
        for _ in 0..a.light_ticks { lit.step(); view = Some(viewer.view_sim(&lit)) }
        drop(lit);
        light_s += t.elapsed().as_secs_f64();
        let t = Instant::now();
        if a.foliage {
            let looks = fv_plants::foliage::leafy(&flora, &sim);
            if fv_plants::foliage::changed(sent.as_deref(), &looks) {
                renderer.set_living(Living { foliage: looks.clone(), ..Living::default() });
                sent = Some(looks);
            }
        }
        look_s += t.elapsed().as_secs_f64();
        let t = Instant::now();
        let px = renderer.render(&view.unwrap(), &camera);
        let doy = flora.doy();
        let year = ((flora.day - warm) / 365 + 1).min(a.years.max(1) as u64);
        let alive = flora.trees.iter().filter(|t| t.alive).count();
        let caption = if flora.trees.is_empty() { format!("Year {year}  {}", MONTHS[month(doy)]) } else { format!("Year {year}  {}  trees {alive}", MONTHS[month(doy)]) };
        let (live_g, all_g) = (flora.live_grass_mass(&sim), flora.grass_mass(&sim));
        let k = (a.scale as i32 / 2).max(1);
        let mut c = Canvas { w: width, h: height, px };
        c.rect(0, 0, text_width(&caption, k) + 8 * k, 12 * k, [14, 14, 18]);
        c.text(4 * k, 2 * k, &caption, [235, 235, 235], k);
        let bar_w = 60 * k;
        let live = if all_g > 0 { live_g as f32 / all_g as f32 } else { 0.0 };
        c.rect(0, 12 * k, bar_w + 8 * k, 6 * k, [14, 14, 18]);
        c.rect(4 * k, 13 * k, bar_w, 3 * k, [178, 152, 98]);
        c.rect(4 * k, 13 * k, (bar_w as f32 * live) as i32, 3 * k, [110, 150, 60]);
        // What is simulated, scripted and composited (owner rule for every render).
        let lines = disclosure(&a);
        let (lh, top) = (10, height as i32 - 10 * lines.len() as i32 - 4);
        c.rect(0, top - 2, lines.iter().map(|l| text_width(l, 1)).max().unwrap_or(0) + 8, height as i32 - top + 2, [14, 14, 18]);
        for (n, l) in lines.iter().enumerate() { c.text(4, top + n as i32 * lh, l, [215, 215, 215], 1) }
        video.as_mut().unwrap().stdin.as_mut().unwrap().write_all(&c.px).expect("write to ffmpeg");
        render_s += t.elapsed().as_secs_f64();
        drawn += 1;
        next_frame += 1;

        // A checkpoint at each recorded year's end (and after the last frame).
        let year_end = next_frame < frames && sched[next_frame as usize] / 365 > (flora.day - warm) / 365;
        if year_end || next_frame == frames {
            let tallest = flora.trees.iter().filter(|t| t.alive).map(|t| t.height_cells(&sim.world)).max().unwrap_or(0);
            let far = flora.trees.iter().filter(|t| t.alive).map(|t| t.base[0]).max().unwrap_or(0);
            println!("day {:5} {caption}: grass {} g (live {} g), trees {alive} alive of {} (recruits {}), tallest {:.1} m, furthest x {:.1} m, seed bank {} cohorts, undone {}; year took {:.0} s",
                     flora.day, all_g / 1_000_000, live_g / 1_000_000, flora.trees.len(), flora.recruits, tallest as f64 / 10.0, far as f64 / 10.0, flora.seeds.len(), flora.tally.undone, year_t.elapsed().as_secs_f64());
            year_t = Instant::now();
            exact(&sim, &format!("day {}", flora.day));
            finish(video.take().unwrap(), "segment");
            segment += 1;
            save(&ck_path, &key, next_frame, segment, &sim, &flora);
            if next_frame < frames { video = Some(encoder(&format!("{work}/seg-{segment:03}.mp4"), width, height, a.fps)) }
        }
        if a.stop_after.is_some_and(|n| drawn >= n) && next_frame < frames {
            // As if the container restarted: the open segment is lost.
            println!("stopping after {drawn} frames (--stop-after); run again to resume");
            std::process::exit(0);
        }
    }
    if let Some(v) = video { finish(v, "segment") }

    // Join the segments.
    let path = format!("{}/{tag}.mp4", a.out);
    let list = format!("{work}/segments.txt");
    let segs: String = (0..segment).map(|k| format!("file 'seg-{k:03}.mp4'\n")).collect();
    std::fs::write(&list, segs).expect("write segment list");
    finish(ffmpeg(&["-f", "concat", "-safe", "0", "-i", &list, "-c", "copy", &path]), "join");
    println!("{path}");

    // The contact sheet: frames nearest each season's day in the last year.
    let last_from = (a.years as u64).saturating_sub(1) * 365;
    let mut picks: Vec<(u64, String)> = Vec::new();
    for &(target, name) in &SHEET {
        let dist = |d: u64| { let doy = ((rec_doy as u64 + d) % 365) as u32; let x = doy.abs_diff(target); x.min(365 - x) };
        if let Some(k) = (0..frames).filter(|&k| sched[k as usize] >= last_from).min_by_key(|&k| dist(sched[k as usize])) {
            let doy = ((rec_doy as u64 + sched[k as usize]) % 365) as u32;
            picks.push((k, format!("{name} (Y{} {})", sched[k as usize] / 365 + 1, MONTHS[month(doy)])));
        }
    }
    picks.sort();
    picks.dedup_by_key(|p| p.0);
    let mut stills = Vec::new();
    for (k, label) in &picks {
        let sel = format!("select=eq(n\\,{k})");
        let mut p = ffmpeg(&["-i", &path, "-vf", &sel, "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgba", "-"]);
        drop(p.stdin.take());
        let mut px = Vec::new();
        p.stdout.take().unwrap().read_to_end(&mut px).expect("read still");
        assert!(p.wait().unwrap().success() && px.len() == (width * height * 4) as usize, "still {k}");
        stills.push((px, label.clone()));
    }
    let refs: Vec<(&[u8], &str)> = stills.iter().map(|(p, l)| (&p[..], l.as_str())).collect();
    let (px, w, h) = tile(&refs, width, height, 3);
    let sheet_path = format!("{}/{tag}_sheet.png", a.out);
    let size = format!("{w}x{h}");
    let mut p = ffmpeg(&["-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-i", "-", "-frames:v", "1", &sheet_path]);
    p.stdin.as_mut().unwrap().write_all(&px).expect("write sheet");
    finish(p, "sheet");
    println!("{sheet_path}");

    exact(&sim, "end");
    list_trees(&sim, &flora);
    let wall = started.elapsed().as_secs_f64();
    let n = drawn.max(1) as f64;
    println!("books exact (energy gap 0, mass gap 0); hash {:016x}", sim.hash());
    println!("this run: {drawn} frames, {wall:.0} s wall; per frame {:.0} ms growth, {:.0} ms light copy ({} ticks), {:.0} ms foliage, {:.0} ms render+encode",
             grow_s * 1e3 / n, light_s * 1e3 / n, a.light_ticks, look_s * 1e3 / n, render_s * 1e3 / n);
}
