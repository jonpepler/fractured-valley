//! Time-lapses of rot, drawn with fv-render's pixel art (a view tool: the
//! run is fv-rot's slow clock alone; floats only in the drawing).
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run -p fv-rot --example scenes -- --scene carcass
//!
//! Scenes (`--scene`):
//!   carcass  a 4×3×2 carcass of flesh on soil at 20 °C for 30 days, open to blowflies (the larvae stand-in); flesh
//!            drawn from fresh red to dark brown, then dried tan hide, as its organic
//!            matter falls, pale bone where its mineral share has risen, and
//!            the soil stained dark by the purge fluid and mineral N drained
//!            into it (spread a little sideways); caption in degree-days
//!   food     two food stores (moisture 600 ‰) on a stone shelf split by a
//!            low wall, the left held at 4 °C and the right at 25 °C, for 14
//!            days; mould from `Rot::covers` as 2–4 growing round colonies
//!            per face, white fuzz → green → blue-green → black centres
//!   litter   a forest floor (soil, a layer of leaf litter, a 20 cm log) at
//!            12 °C for 5 years: litter thins and turns to soil; the log
//!            darkens, with patchy cream mould (crusts on old wood)
//!   pond     a still pool with leaf litter on its bank and in the water, at
//!            15 °C for 3 years (organic loading only: algae and O₂ drawdown
//!            are later work)
//!
//! Each frame advances the slow clock, then lights a throwaway copy of the
//! world for a few ticks and draws the copy (as fv-plants' timelapse does).
//! Mould on leaf litter goes to the renderer through `set_living`; the
//! remains, the stain and mould on wood and food are an overlay painted on
//! the renderer's image finer than its pixels (see `overlay`). Writes
//! `<out>/<command>.mp4` and `<out>/<command>.png` (a contact sheet), where
//! `<command>` is the cargo command line as a file name. Options: `--out DIR`
//! (default /home/user/fractured-valley-store/videos/rot), `--scale N`,
//! `--fps N`. Asserts the books are exact at the end.

use fv_core::cell::{Cell, VOLATILE};
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::view::{View, Viewer};
use fv_core::world::World;
use fv_render::layers::{tile, Canvas};
use fv_render::{Camera, Renderer};
use fv_rot::kin::DAY_MS;
use fv_rot::*;
use std::io::Write;
use std::process::{Command as Process, Stdio};
use std::time::Instant;

struct Args { scene: String, out: String, scale: u32, fps: u32, plain: bool, raw: Vec<String> }

fn args() -> Args {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let mut a = Args { scene: "carcass".into(), out: "/home/user/fractured-valley-store/videos/rot".into(), scale: 0, fps: 15, plain: false, raw: raw.clone() };
    for pair in raw.chunks(2) {
        let (key, value) = (pair[0].as_str(), pair.get(1).map(String::as_str).unwrap_or(""));
        let num = || value.parse::<u32>().unwrap_or_else(|_| panic!("{key} needs a number, got {value:?}"));
        match key {
            "--scene" => { assert!(["carcass", "food", "litter", "pond"].contains(&value), "--scene is carcass, food, litter or pond"); a.scene = value.into() }
            "--out" => a.out = value.into(),
            "--scale" => a.scale = num().max(1),
            "--fps" => a.fps = num().max(1),
            // The renderer's own picture, with no overlay: what a game scene
            // that hands rot's covers to the renderer shows (fur included).
            "--plain" => { assert!(value == "0" || value == "1", "--plain is 0 or 1"); a.plain = value == "1" }
            _ => panic!("unknown option {key}"),
        }
    }
    a
}

/// What a scene tracks for its caption: named groups of cells whose dry
/// organic matter (`solid[VOLATILE]`) is summed against the start.
struct Group { cells: Vec<[usize; 3]>, start: i64 }

struct Scene {
    sim: Sim,
    title: &'static str,
    /// Simulated days, and days per frame.
    days: f64,
    per_frame: f64,
    groups: Vec<Group>,
    /// Temperature for the caption, °C (one scene-wide, or per group).
    temps: Vec<i64>,
    /// Camera: the cell at the picture's centre, and screen pixels per sprite pixel.
    centre: [i32; 3],
    scale: u32,
}

fn organic(sim: &Sim, cells: &[[usize; 3]]) -> i64 { cells.iter().map(|a| sim.world.get(a[0], a[1], a[2]).solid[VOLATILE].0).sum() }

fn group(sim: &Sim, cells: Vec<[usize; 3]>) -> Group { let start = organic(sim, &cells); Group { cells, start } }

fn carcass() -> Scene {
    let t = celsius(20);
    let mut w = World::new(14, 12, 8, 1, t);
    let (flesh, _) = subs::add_local(&mut w.subs);
    let soil = Cell::solid_of(SOIL, 1000, 250, t, &w.subs);
    for y in 0..w.ny { for x in 0..w.nx { for z in 0..2 { w.set(x, y, z, soil) } } }
    let mut cells = Vec::new();
    for x in 5..9 { for y in 4..7 { for z in 2..4 { w.set(x, y, z, Cell::solid_of(flesh, 1000, 2_300, t, &w.subs)); cells.push([x, y, z]) } } }
    let sim = Sim::new(w, Sky::NIGHT);
    let g = group(&sim, cells);
    Scene { sim, title: "carcass", days: 30.0, per_frame: 0.25, groups: vec![g], temps: vec![20], centre: [7, 5, 2], scale: 15 }
}

fn food() -> Scene {
    let (cold, warm) = (celsius(4), celsius(25));
    let mut w = World::new(16, 10, 6, 1, celsius(15));
    let (_, food) = subs::add_local(&mut w.subs);
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for y in 0..w.ny { for x in 0..w.nx {
        let t = if x < 8 { cold } else { warm };
        w.set(x, y, 0, Cell::solid_of(STONE, 1000, 2, t, &w.subs));
        // A low insulating stone wall between the halves.
        if x == 8 { w.set(x, y, 1, Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs)) }
        // Air at each side's temperature (the slow clock keeps cells as they are).
        if x != 8 { for z in 1..w.nz { let mut a = *w.get(x, y, z); a.set_temperature(t, &w.subs); w.set(x, y, z, a) } }
    }}
    for y in 3..7 { for z in 1..3 {
        for x in 2..6 { w.set(x, y, z, Cell::solid_of(food, 1000, 600, cold, &w.subs)); left.push([x, y, z]) }
        for x in 10..14 { w.set(x, y, z, Cell::solid_of(food, 1000, 600, warm, &w.subs)); right.push([x, y, z]) }
    }}
    let sim = Sim::new(w, Sky::NIGHT);
    let groups = vec![group(&sim, left), group(&sim, right)];
    Scene { sim, title: "food stores", days: 14.0, per_frame: 0.125, groups, temps: vec![4, 25], centre: [8, 5, 1], scale: 14 }
}

fn litter() -> Scene {
    let t = celsius(12);
    let mut w = World::new(16, 12, 8, 1, t);
    let soil = Cell::solid_of(SOIL, 1000, 250, t, &w.subs);
    let wood = Cell::solid_of(WOOD, 1000, 600, t, &w.subs);
    let (mut leaf, mut log) = (Vec::new(), Vec::new());
    for y in 0..w.ny { for x in 0..w.nx {
        for z in 0..3 { w.set(x, y, z, soil) }
        // Patchy wetness (drier to soaked), so the litter rots unevenly.
        let wet = 500 + (fv_core::rng::hash(3, x as u64, y as u64, 0) % 1_500) as i64;
        w.set(x, y, 3, Cell::solid_of(LEAVES, 1000, wet, t, &w.subs));
        leaf.push([x, y, 3]);
    }}
    // A log two cells (20 cm) thick.
    for x in 3..13 { for y in 5..7 { for z in 4..6 { w.set(x, y, z, wood); log.push([x, y, z]) } } }
    let sim = Sim::new(w, Sky::NIGHT);
    let groups = vec![group(&sim, leaf), group(&sim, log)];
    Scene { sim, title: "forest floor", days: 5.0 * 365.0, per_frame: 7.0, groups, temps: vec![12], centre: [8, 6, 4], scale: 12 }
}

fn pond() -> Scene {
    let t = celsius(15);
    let mut w = World::new(24, 16, 8, 1, t);
    let (nx, ny) = (w.nx, w.ny);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &w.subs);
    let soil = Cell::solid_of(SOIL, 1000, 300, t, &w.subs);
    let water = Cell::puddle(100, t, &w.subs);
    let pit = |x: usize, y: usize| (6..18).contains(&x) && (5..13).contains(&y);
    let mut cells = Vec::new();
    // Soil to z = 4, the pool one cell deep (z = 4), its surface level with the bank.
    for y in 0..ny { for x in 0..nx {
        w.set(x, y, 0, stone);
        for z in 1..5 { w.set(x, y, z, if pit(x, y) && z == 4 { water } else { soil }) }
    }}
    let mut leaf = |w: &mut World, x: usize, y: usize, z: usize, wet: i64| { w.set(x, y, z, Cell::solid_of(LEAVES, 1000, wet, t, &w.subs)); cells.push([x, y, z]) };
    // Leaves drifted on the far banks, thinning away from the water.
    for y in 1..5 { for x in 3..20 { if fv_core::rng::hash(5, x as u64, y as u64, 0) % 10 < 3 + 2 * y as u64 { leaf(&mut w, x, y, 5, 1_500) } } }
    for y in 5..13 { for x in 2..6 { if fv_core::rng::hash(5, x as u64, y as u64, 1) % 10 < 3 + 2 * (x as u64 - 2) { leaf(&mut w, x, y, 5, 1_500) } } }
    // Soaked leaves in the shallows at the water's edge, and a few sunk into the bottom.
    for y in 5..13 { for x in 6..18 {
        let edge = (x - 6).min(y - 5);
        let h = fv_core::rng::hash(9, x as u64, y as u64, 0) % 10;
        if edge == 0 && h < 6 || edge == 1 && h < 3 { leaf(&mut w, x, y, 4, 2_500) }
        else if edge >= 2 && h < 2 { leaf(&mut w, x, y, 3, 2_500) }
    }}
    let sim = Sim::new(w, Sky::NIGHT);
    let groups = vec![group(&sim, cells)];
    Scene { sim, title: "pond (organic loading only; algae and O2 drawdown to come)", days: 3.0 * 365.0, per_frame: 5.0, groups, temps: vec![15], centre: [12, 8, 3], scale: 8 }
}

/// Flesh as it rots to leathery remains: fresh red → dark brown while wet,
/// then the dried hide goes a lighter tan-ochre (mummified skin), which
/// keeps it apart from the near-black purge stain around it.
const FLESH_RAMP: &[(f32, [u8; 3])] = &[(0.0, [170, 50, 46]), (0.25, [146, 72, 46]), (0.5, [100, 62, 42]), (0.75, [118, 84, 54]), (1.0, [138, 106, 72])];
/// Hide and hair (a roe-deer-like grey-brown coat), going duller and
/// darker as it mats with fluids.
const FUR_RAMP: &[(f32, [u8; 3])] = &[(0.0, [152, 118, 80]), (0.6, [120, 92, 64]), (1.0, [92, 72, 54])];
/// Bone (the mineral left as the organic matter goes).
const BONE: [u8; 3] = [230, 220, 194];
const BONE_RIM: [u8; 3] = [186, 172, 142];
/// Dead wood, fresh brown → dark brown-black, by organic matter lost (the
/// surface darkens well before the log loses much mass: full at 15 % lost).
const WOOD_RAMP: &[(f32, [u8; 3])] = &[(0.0, [146, 100, 60]), (0.5, [96, 64, 42]), (1.0, [48, 37, 30])];
/// Leaf litter, fresh tan-brown → dark rotted brown, by organic matter lost
/// (up to 75 %).
const LITTER_RAMP: &[(f32, [u8; 3])] = &[(0.0, [176, 124, 58]), (0.5, [128, 86, 46]), (1.0, [78, 56, 38])];
/// Litter turned to soil (`Rot::humified`): dark humus.
const HUMUS: [u8; 3] = [52, 38, 30];
/// Soil soaked with purge fluid.
const STAIN: [u8; 3] = [26, 20, 17];
/// Mould colonies on food by age: white fuzz → green → blue-green → near black.
const MOULD_RAMP: &[(f32, [u8; 3])] = &[(0.0, [238, 238, 228]), (0.25, [204, 218, 186]), (0.5, [112, 156, 90]), (0.72, [58, 118, 112]), (0.9, [36, 50, 44]), (1.0, [20, 24, 22])];
/// Mould on wood: cream cushions, and crusts/brackets on old wood.
const CREAM: [u8; 3] = [248, 238, 204];
const CREAM_EDGE: [u8; 3] = [208, 200, 174];
const CRUST: [u8; 3] = [150, 98, 52];
const CRUST_BAND: [u8; 3] = [118, 80, 50];
const CRUST_RIM: [u8; 3] = [198, 178, 140];
/// Flesh is drawn by the renderer in this flat grey, which only carries the
/// light: the overlay paints the remains over it.
const REF: [u8; 3] = [128, 128, 128];
const LEVELS: usize = 16;
/// Organic matter gained (µg) and mineral N (µg) that make a soil column's stain full.
const STAIN_FULL_UG: f32 = 9.0e7;
const STAIN_FULL_N_UG: f32 = 3.0e7;

fn ramp(stops: &[(f32, [u8; 3])], f: f32) -> [u8; 3] {
    let f = f.clamp(0.0, 1.0);
    for w in stops.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if f <= b {
            let s = (f - a) / (b - a);
            return std::array::from_fn(|k| (ca[k] as f32 + (cb[k] as f32 - ca[k] as f32) * s).round() as u8);
        }
    }
    stops[stops.len() - 1].1
}

fn level(f: f32) -> u8 { ((f.clamp(0.0, 1.0) * (LEVELS - 1) as f32).round() as usize).min(LEVELS - 1) as u8 }

/// The view-only edit (colour slots appended to the view's palette, as
/// fv-plants' timelapse does for grass): rotting cells are drawn uncharred
/// and not ashen (fv-core's view reads "char" and "left" from organic
/// matter short of a full cell, so rot would look burnt); leaf litter and
/// wood take a colour by how much is left; litter turned to soil is drawn
/// as dark humus, a full cell; flesh is drawn flat grey for the overlay.
fn tint(view: &mut View, rot: &Rot, world: &World) {
    let litter_base = view.colours.len() as u8;
    for k in 0..LEVELS { view.colours.push(ramp(LITTER_RAMP, k as f32 / (LEVELS - 1) as f32)) }
    let wood_base = view.colours.len() as u8;
    for k in 0..LEVELS { view.colours.push(ramp(WOOD_RAMP, k as f32 / (LEVELS - 1) as f32)) }
    let humus = view.colours.len() as u8;
    view.colours.push(HUMUS);
    let grey = view.colours.len() as u8;
    view.colours.push(REF);
    let (nx, ny) = (view.nx, view.ny);
    // Every flesh cell is drawn grey for the overlay, including remains rot
    // no longer tracks (bone and dried hide with no organic matter left),
    // which would otherwise show the substance's raw palette colour.
    for (i, c) in view.cells.iter_mut().enumerate() {
        let at = [i % nx, (i / nx) % ny, i / (nx * ny)];
        // Drawn solid (a thin remnant would otherwise count as porous and be
        // drawn as a pale airy block the overlay can't see), and as big as
        // the solid it still holds, so the remains shrink as they go.
        if c.kind != fv_core::view::AIR && subs::is_flesh(&world.subs, world.get(at[0], at[1], at[2]).substance) { c.kind = fv_core::view::SOLID; c.substance = grey; c.char = 0 }
    }
    for (at, p) in &rot.patches {
        let c = &mut view.cells[(at[2] * ny + at[1]) * nx + at[0]];
        if c.kind == fv_core::view::AIR { continue }
        let lost = 1.0 - rot.rot_state(*at).map_or(1000, |s| s.left_permille) as f32 / 1000.0;
        match p.kind {
            // Humified litter: a soil cell holding far less than a full one.
            Kind::Soil => if c.left < 128 { c.substance = humus; c.char = 0; c.left = 255 },
            Kind::Litter => { c.substance = litter_base + level(lost / 0.75); c.char = 0; c.left = 255 }
            Kind::Wood => { c.substance = wood_base + level(lost / 0.15); c.char = 0; c.left = 255 }
            Kind::Food => { c.char = 0; c.left = 255 }
            // Flesh is drawn whole (a low "left" reads as ash and smoke to the
            // renderer); the carcass sinks by slumping, cell by cell.
            Kind::Flesh => { c.kind = fv_core::view::SOLID; c.substance = grey; c.char = 0 }
        }
    }
}

// ---------------------------------------------------------------------------
// The overlay: detail finer than a sprite pixel, painted over the renderer's
// image (view only). Each output pixel is traced back to the cells whose
// sprites cover it (the renderer's own 4×4 sprite layout and depth order)
// and to a point on that cell's face; a scene's look then keeps the
// renderer's pixel, paints its own colour lit like the renderer's pixel, or
// (where the renderer drew no flesh) looks through to what lies behind.

/// Which face each pixel of a 4×4 sprite is: -1 none, 0 top, 1 the +y face, 2 the +x face.
const SPRITE: [i8; 16] = [-1, 0, 0, -1, 0, 0, 0, 0, 1, 1, 2, 2, 1, 1, 2, 2];
const FACE_SHADE: [f32; 3] = [1.0, 0.82, 0.66];

/// Per native pixel, the solid cells drawn there, nearest first: (cell index, face).
struct Stack { w: i32, h: i32, origin: [i32; 2], layers: Vec<Vec<(u32, u8)>> }

fn stack(view: &View, centre: [i32; 3], scale: u32, rw: u32, rh: u32) -> Stack {
    let (w, h) = (rw.div_ceil(scale) as i32, rh.div_ceil(scale) as i32);
    let [cx, cy, cz] = centre;
    let origin = [w / 2 - 2 * (cx - cy) - 2, h / 2 - (cx + cy - 2 * cz) - 2];
    let mut keyed: Vec<Vec<(u64, u32, u8)>> = vec![Vec::new(); (w * h) as usize];
    let (nx, ny, nz) = (view.nx, view.ny, view.nz);
    for z in 0..nz { for y in 0..ny { for x in 0..nx {
        let i = (z * ny + y) * nx + x;
        if view.cells[i].kind != fv_core::view::SOLID { continue }
        let (xi, yi, zi) = (x as i32, y as i32, z as i32);
        let a = [2 * (xi - yi) + origin[0], xi + yi - 2 * zi + origin[1]];
        let key = ((x + y + z) * 4096 + z) as u64;
        for py in 0..4 { for px in 0..4 {
            let f = SPRITE[(py * 4 + px) as usize];
            let (sx, sy) = (a[0] + px, a[1] + py);
            if f < 0 || sx < 0 || sy < 0 || sx >= w || sy >= h { continue }
            keyed[(sy * w + sx) as usize].push((key, i as u32, f as u8));
        }}
    }}}
    let layers = keyed.into_iter().map(|mut v| { v.sort_unstable_by(|a, b| b.0.cmp(&a.0)); v.into_iter().map(|(_, i, f)| (i, f)).collect() }).collect();
    Stack { w, h, origin, layers }
}

/// The world point on a cell's face under sprite position `a` (native
/// pixels from the sprite's corner), and its place on the face (0–1 each way).
fn surface(at: [usize; 3], face: u8, a: [f32; 2]) -> ([f32; 3], [f32; 2]) {
    let (x, y, z) = (at[0] as f32, at[1] as f32, at[2] as f32);
    let c = |v: f32| v.clamp(0.0, 0.999);
    match face {
        0 => { let d = (a[0] - 2.0) / 2.0; let (u, v) = (c((a[1] + d) / 2.0), c((a[1] - d) / 2.0)); ([x + u, y + v, z + 1.0], [u, v]) }
        1 => { let (u, v) = (c(a[0] / 2.0), c(1.0 - (a[1] - 2.0) / 2.0)); ([x + u, y + 1.0, z + v], [u, v]) }
        _ => { let (u, v) = (c((4.0 - a[0]) / 2.0), c(1.0 - (a[1] - 2.0) / 2.0)); ([x + 1.0, y + u, z + v], [u, v]) }
    }
}

fn unit_hash(seed: u64, a: i64, b: i64, c: i64) -> f32 { (fv_core::rng::hash(seed, a as u64, b as u64, c as u64) >> 40) as f32 / (1u64 << 24) as f32 }

/// Smooth value noise in 3-D, 0–1, at `freq` cells⁻¹.
fn noise3(p: [f32; 3], freq: f32, seed: u64) -> f32 {
    let q = p.map(|v| v * freq);
    let i = q.map(|v| v.floor() as i64);
    let f = std::array::from_fn::<f32, 3, _>(|k| { let t = q[k] - i[k] as f32; t * t * (3.0 - 2.0 * t) });
    let mut acc = 0.0;
    for dz in 0..2 { for dy in 0..2 { for dx in 0..2 {
        let w = (if dx == 1 { f[0] } else { 1.0 - f[0] }) * (if dy == 1 { f[1] } else { 1.0 - f[1] }) * (if dz == 1 { f[2] } else { 1.0 - f[2] });
        acc += w * unit_hash(seed, i[0] + dx, i[1] + dy, i[2] + dz);
    }}}
    acc
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [f32; 3] { std::array::from_fn(|k| a[k] as f32 + (b[k] as f32 - a[k] as f32) * t.clamp(0.0, 1.0)) }
fn rgb(c: [u8; 3]) -> [f32; 3] { c.map(|v| v as f32) }
fn luma(c: [f32; 3]) -> f32 { 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2] }

enum Look { Base, Paint([f32; 3]) }

/// What each cell held at the start (world cell order).
struct Start { vol: Vec<i64>, mineral_share: f32 }

struct Ctx<'a> {
    sim: &'a Sim,
    rot: &'a Rot,
    start: &'a Start,
    view: &'a View,
    /// Mould from `Rot::covers` that the overlay draws: (cell, face 0/1/2) → (amount, depth).
    covers: std::collections::HashMap<([usize; 3], u8), (u8, u8)>,
    /// The purge stain per soil column (x, y), 0 – 1, spread a little sideways.
    stain: Vec<f32>,
}

impl Ctx<'_> {
    fn stain_at(&self, x: f32, y: f32) -> f32 {
        let (nx, ny) = (self.sim.world.nx, self.sim.world.ny);
        let (fx, fy) = ((x - 0.5).clamp(0.0, (nx - 1) as f32), (y - 0.5).clamp(0.0, (ny - 1) as f32));
        let (x0, y0) = (fx as usize, fy as usize);
        let (x1, y1) = ((x0 + 1).min(nx - 1), (y0 + 1).min(ny - 1));
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let s = |x: usize, y: usize| self.stain[y * nx + x];
        (s(x0, y0) * (1.0 - tx) + s(x1, y0) * tx) * (1.0 - ty) + (s(x0, y1) * (1.0 - tx) + s(x1, y1) * tx) * ty
    }

    /// A cell's look at world point `p` (face place `uv`); `q` the output
    /// pixel's coarse grid square, for speckle.
    fn look(&self, i: usize, face: u8, p: [f32; 3], uv: [f32; 2], q: [i64; 2]) -> Look {
        let w = &self.sim.world;
        let at = [i % w.nx, (i / w.nx) % w.ny, i / (w.nx * w.ny)];
        let c = w.get(at[0], at[1], at[2]);
        let speck = unit_hash(41, q[0], q[1], 0);
        if subs::is_flesh(&w.subs, c.substance) {
            // Bone shows where the mineral share has risen.
            let solid = c.solid_mass().0.max(1) as f32;
            let m = c.solid[fv_core::cell::MINERAL].0 as f32 / solid;
            let b = ((m - self.start.mineral_share) / (0.30 - self.start.mineral_share)).clamp(0.0, 1.0);
            let nb = noise3(p, 2.4, 2) * 0.9 + speck * 0.1;
            let thr = -0.05 + 0.6 * b;
            if nb < thr { return Look::Paint(rgb(if nb > thr - 0.05 { BONE_RIM } else { BONE })) }
            let state = self.rot.rot_state(at);
            let lost = 1.0 - state.map_or(1000, |s| s.left_permille) as f32 / 1000.0;
            let mc = c.water.0 as f32 / solid;
            // Hide and hair over the outside: whole while fresh, slipping
            // off in patches as it rots; hide that dried early keeps it.
            let fur = (state.map_or(0, |s| s.fur) as f32 / 255.0).max(((2.3 - mc) / 2.0).clamp(0.0, 1.0) * 0.5);
            if noise3(p, 1.6, 7) * 0.85 + speck * 0.15 < fur * 1.15 - 0.08 {
                let hair = 0.86 + 0.22 * noise3(p, 14.0, 8) + 0.1 * speck;
                return Look::Paint(rgb(ramp(FUR_RAMP, (1.0 - fur).clamp(0.0, 1.0))).map(|v| v * hair));
            }
            // Flesh that has dried in the air goes leathery whatever it has
            // lost (dried meat: dark red-brown, then tan hide), by how far its
            // moisture has fallen from fresh (2.3 g/g dry) toward 0.3.
            let dried = ((2.3 - mc) / 2.0).clamp(0.0, 1.0);
            let base = rgb(ramp(FLESH_RAMP, (lost / 0.6).max(0.5 * dried + 0.5 * dried * dried)));
            let mottle = 0.82 + 0.3 * noise3(p, 6.0, 3) + 0.08 * speck;
            return Look::Paint(base.map(|v| v * mottle));
        }
        if c.substance == SOIL && face == 0 && !self.stain.is_empty() {
            let s = self.stain_at(p[0], p[1]) + (noise3(p, 3.0, 4) - 0.5) * 0.45;
            if s > 0.08 {
                let base = self.view.colours[self.view.cells[i].substance as usize];
                return Look::Paint(mix(base, STAIN, ((s - 0.08) * 1.2).min(0.8)).map(|v| v * (0.94 + 0.12 * speck)));
            }
            return Look::Base;
        }
        let Some(&(amount, depth)) = self.covers.get(&(at, face)) else { return Look::Base };
        let frac = amount as f32 / 255.0;
        if subs::is_food(&w.subs, c.substance) {
            // 2–4 colonies per face, seeded; their total area is `amount`.
            let key = (at[0] * 131 + at[1] * 17 + at[2]) as i64 * 4 + face as i64;
            let spots = 2 + (fv_core::rng::hash(7, key as u64, 0, 0) % 3) as usize;
            let r = (frac / (spots as f32 * std::f32::consts::PI)).sqrt();
            let maturity = (depth as f32 / 160.0).clamp(0.0, 1.0);
            let mut best: Option<(f32, f32)> = None;
            for k in 0..spots {
                let ctr = [0.12 + 0.76 * unit_hash(8, key, k as i64, 0), 0.12 + 0.76 * unit_hash(8, key, k as i64, 1)];
                let rk = r * (0.75 + 0.5 * unit_hash(8, key, k as i64, 2));
                let edge = rk * (1.0 + 0.35 * (noise3(p, 9.0, 5) - 0.5)) + 0.04 * (speck - 0.5);
                let d = ((uv[0] - ctr[0]).powi(2) + (uv[1] - ctr[1]).powi(2)).sqrt();
                if d < edge { let inner = (edge - d, 1.0 - d / edge.max(1e-4)); best = Some(best.map_or(inner, |b: (f32, f32)| if inner.0 > b.0 { inner } else { b })) }
            }
            let Some((from_edge, inner)) = best else { return Look::Base };
            // The growing rim stays white fuzz; inside, older toward the centre.
            let age = if from_edge < 0.045 { 0.05 * maturity } else { maturity * (0.45 + 0.6 * inner) };
            let fuzz = 0.92 + 0.14 * speck;
            return Look::Paint(rgb(ramp(MOULD_RAMP, age)).map(|v| v * fuzz));
        }
        if c.substance == WOOD {
            let lost = 1.0 - self.rot.rot_state(at).map_or(1000, |s| s.left_permille) as f32 / 1000.0;
            // Crusts and brackets on old wood: a few coarse,
            // zoned patches (warm brown, banded, with a pale growing rim),
            // where the decay is oldest.
            let age = ((lost - 0.03) / 0.10).clamp(0.0, 1.0);
            if age > 0.2 {
                let b = noise3(p, 1.6, 11);
                // Fewer on the top, which dries out; more on the sides.
                let thr = 0.32 * (age - 0.2) / 0.8 * if face == 0 { 0.6 } else { 1.0 };
                if b < thr {
                    let band = ((thr - b) / thr.max(1e-4) * 3.0).fract();
                    let colour = if thr - b < 0.025 { CRUST_RIM } else if band < 0.5 { CRUST } else { CRUST_BAND };
                    return Look::Paint(rgb(colour).map(|v| v * (0.9 + 0.2 * speck)));
                }
            }
            // Cushions and spots: clumpy noise under a threshold set by `amount`.
            let n = 0.75 * noise3(p, 3.5, 6) + 0.25 * unit_hash(9, (p[0] * 5.0).floor() as i64, (p[1] * 5.0).floor() as i64, (p[2] * 5.0).floor() as i64);
            let thr = 0.08 + 0.85 * frac;
            if n >= thr { return Look::Base }
            let rim = thr - n < 0.05;
            return Look::Paint(rgb(if rim { CREAM_EDGE } else { CREAM }).map(|v| v * (0.93 + 0.1 * speck)));
        }
        Look::Base
    }
}

/// Paints the overlay into `a` (the renderer's image), with `b` the image
/// with flesh taken out (what a hole shows), if any.
fn overlay(a: &mut [u8], b: Option<&[u8]>, st: &Stack, ctx: &Ctx, scale: u32, rw: u32, rh: u32) {
    let m = (scale / 4).max(1);
    let micro = (scale / m).max(1);
    let view = ctx.view;
    let (nx, ny) = (view.nx, view.ny);
    // Flesh was drawn flat grey (the second image may have taken it out of the view since).
    let base = |i: u32| { let iu = i as usize; let w = &ctx.sim.world; let c = w.get(iu % nx, (iu / nx) % ny, iu / (nx * ny));
        if subs::is_flesh(&w.subs, c.substance) { rgb(REF) } else { rgb(view.colours[view.cells[iu].substance as usize]) } };
    let px = |img: &[u8], o: usize| [img[o] as f32, img[o + 1] as f32, img[o + 2] as f32];
    let lit = |c: [f32; 3], seen: [f32; 3], under: [f32; 3], k: f32| { let r = (luma(seen) / luma(under).max(8.0) * k).clamp(0.0, 2.5); c.map(|v| v * r) };
    for oy in 0..rh {
        let (ny_, sy) = ((oy / scale) as i32, ((oy % scale) / m).min(micro - 1));
        if ny_ >= st.h { continue }
        for ox in 0..rw {
            let (nx_, sx) = ((ox / scale) as i32, ((ox % scale) / m).min(micro - 1));
            if nx_ >= st.w { continue }
            let layers = &st.layers[(ny_ * st.w + nx_) as usize];
            if layers.is_empty() { continue }
            let o = ((oy * rw + ox) * 4) as usize;
            let q = [(ox / m) as i64, (oy / m) as i64];
            let (mut out, mut done) = (None, false);
            for (k, &(i, face)) in layers.iter().enumerate() {
                let iu = i as usize;
                let at = [iu % nx, (iu / nx) % ny, iu / (nx * ny)];
                let (xi, yi, zi) = (at[0] as i32, at[1] as i32, at[2] as i32);
                let anchor = [2 * (xi - yi) + st.origin[0], xi + yi - 2 * zi + st.origin[1]];
                let pos = [(nx_ - anchor[0]) as f32 + (sx as f32 + 0.5) / micro as f32, (ny_ - anchor[1]) as f32 + (sy as f32 + 0.5) / micro as f32];
                let (p, uv) = surface(at, face, pos);
                let flesh = subs::is_flesh(&ctx.sim.world.subs, ctx.sim.world.get(at[0], at[1], at[2]).substance);
                // The renderer draws a partly emptied cell smaller: where it
                // drew no flesh (the image is the same with flesh taken out),
                // look behind.
                if flesh && b.is_some_and(|b| b[o..o + 3] == a[o..o + 3]) { continue }
                match ctx.look(iu, face, p, uv, q) {
                    Look::Base => { if k > 0 { out = Some(b.map_or(px(a, o), |b| px(b, o))) } done = true; break }
                    Look::Paint(c) => {
                        let (f0, i0) = (layers[0].1, layers[0].0);
                        out = Some(if k == 0 { lit(c, px(a, o), base(i), 1.0) }
                            else if flesh { lit(c, px(a, o), base(i0), FACE_SHADE[face as usize] / FACE_SHADE[f0 as usize]) }
                            else { let bb = b.unwrap_or(a); lit(c, px(bb, o), base(i), 1.0) });
                        done = true;
                        break
                    }
                }
            }
            // Every layer a hole: what lies behind.
            let out = if done { out } else { b.map(|b| px(b, o)) };
            if let Some(c) = out { for k in 0..3 { a[o + k] = c[k].round().clamp(0.0, 255.0) as u8 } }
        }
    }
}

fn encoder(args: &[&str]) -> std::process::Child {
    Process::new("ffmpeg").args(["-y", "-loglevel", "error"]).args(args).stdin(Stdio::piped()).spawn().expect("start ffmpeg")
}

fn write_png(path: &str, w: u32, h: u32, rgba: &[u8]) {
    let size = format!("{w}x{h}");
    let mut p = encoder(&["-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-i", "-", "-frames:v", "1", path]);
    p.stdin.as_mut().unwrap().write_all(rgba).expect("write png");
    drop(p.stdin.take());
    assert!(p.wait().expect("ffmpeg").success(), "ffmpeg failed writing {path}");
}

fn day_label(d: f64) -> String {
    if d >= 365.0 { format!("year {:.1} (day {:.0})", d / 365.0, d) } else if d < 20.0 { format!("day {d:.1}") } else { format!("day {d:.0}") }
}

/// The on-screen caption: what each scene simulates, what it scripts, and
/// what is painted over the renderer's image.
fn caption(scene: &str, plain: bool) -> Vec<&'static str> {
    if plain && scene == "carcass" {
        return vec![
            "SIMULATED (fv-rot, books exact): decay, spoilage organisms, drying,",
            "  evaporative cooling, ammonia, blowfly-larvae stand-in, slumping.",
            "SCRIPTED: the scene's set-up, air held at 20C, fixed camera.",
            "DRAWN by the renderer alone, no overlay: the coat is rot's fur cover.",
        ];
    }
    match scene {
        "carcass" => vec![
            "SIMULATED (fv-rot, books exact): decay, spoilage organisms, drying,",
            "  evaporative cooling, ammonia, blowfly-larvae stand-in, slumping,",
            "  purge fluid and nitrogen into the soil.",
            "SCRIPTED: the scene's set-up, air held at 20C, fixed camera.",
            "OVERLAID from rot's state: flesh colour, fur, bone, soil stain.",
        ],
        "food" => vec![
            "SIMULATED (fv-rot, books exact): spoilage organisms, decay, drying,",
            "  mould growth.",
            "SCRIPTED: the scene's set-up, cells held at 4C and 25C, fixed camera.",
            "OVERLAID from rot's state: mould colonies.",
        ],
        "litter" => vec![
            "SIMULATED (fv-rot, books exact): litter and wood decay, mould, humus,",
            "  soil nitrogen.",
            "SCRIPTED: the scene's set-up, air held steady, fixed camera.",
            "OVERLAID from rot's state: litter and wood tones, mould, crusts.",
        ],
        _ => vec![
            "SIMULATED (fv-rot, books exact): leaf litter decay in the pond.",
            "SCRIPTED: the scene's set-up, air held steady, fixed camera.",
            "  Algae and oxygen are not modelled yet.",
            "OVERLAID from rot's state: litter tones.",
        ],
    }
}

fn main() {
    let a = args();
    std::fs::create_dir_all(&a.out).expect("make output directory");
    let mut s = match a.scene.as_str() { "food" => food(), "litter" => litter(), "pond" => pond(), _ => carcass() };
    let mut rot = Rot::new();
    let mut adopted = rot.adopt_all(&s.sim);
    // The scenes' logs are dead wood (adopt_all never takes wood itself).
    for z in 0..s.sim.world.nz { for y in 0..s.sim.world.ny { for x in 0..s.sim.world.nx {
        if s.sim.world.get(x, y, z).substance == WOOD && rot.adopt(&s.sim, [x, y, z]) { adopted += 1 }
    }}}
    let (nx, ny, nz) = (s.sim.world.nx, s.sim.world.ny, s.sim.world.nz);
    // What each cell held at the start, for the view's shrinking and stain.
    let start = {
        let cells = &s.sim.world;
        let all: Vec<&Cell> = (0..nz).flat_map(|z| (0..ny).flat_map(move |y| (0..nx).map(move |x| (x, y, z)))).map(|(x, y, z)| cells.get(x, y, z)).collect();
        let flesh: Vec<&&Cell> = all.iter().filter(|c| subs::is_flesh(&cells.subs, c.substance)).collect();
        let (mn, so) = flesh.iter().fold((0i64, 0i64), |(m, t), c| (m + c.solid[fv_core::cell::MINERAL].0, t + c.solid_mass().0));
        Start { vol: all.iter().map(|c| c.solid[VOLATILE].0).collect(), mineral_share: if so > 0 { mn as f32 / so as f32 } else { 0.0 } }
    };

    let scale = if a.scale > 0 { a.scale } else { s.scale };
    let (rw, rh) = (720u32, 480u32);
    let k = 2;
    let band = (3 * 12 * k + 8) as u32;
    // A caption under the picture: what's simulated, scripted and overlaid.
    let caption = caption(&a.scene, a.plain);
    // (+14: the contact sheet writes the day in the bottom corner.)
    let foot = (12 * caption.len() + 6 + 14) as u32;
    let (width, height) = (rw.max(720).next_multiple_of(2), (rh + band + foot).next_multiple_of(2));
    let camera = Camera { centre: s.centre, scale };
    let sky = Sky::afternoon();
    let mut renderer = Renderer::new_headless(rw, rh).expect("GPU");
    renderer.exposure.sky_w_m2 = Some((sky.sun_w_m2 + sky.sky_w_m2) as f32);
    renderer.sky_light_w_m2 = Some(sky.sky_w_m2 as f32);
    renderer.set_sky(&sky);
    println!("{}: {nx}×{ny}×{nz} cells, {adopted} patches, image {width}×{height}", s.title);

    // Named after the command that made it.
    let release = if cfg!(debug_assertions) { "" } else { "-release" };
    let tag = format!("cargo-run{release}-p-fv-rot-example-scenes{}", a.raw.iter().map(|r| if r.starts_with("--") { r.clone() } else { format!("-{}", r.replace(['/', ' '], "_")) }).collect::<String>());
    let path = format!("{}/{tag}.mp4", a.out);
    let size = format!("{width}x{height}");
    let fps = a.fps.to_string();
    let mut video = encoder(&["-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-r", &fps, "-i", "-",
                              "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "24", "-preset", "veryfast", &path]);

    let frames = (s.days / s.per_frame).round() as u64;
    let step_ms = (s.per_frame * DAY_MS as f64).round() as i64;
    let sheet_at: Vec<u64> = (0..6).map(|i| i * frames / 5).collect();
    let mut sheet: Vec<(Vec<u8>, String)> = Vec::new();
    let started = Instant::now();
    for f in 0..=frames {
        if f > 0 { rot.advance(&mut s.sim, step_ms) }
        let day = f as f64 * s.per_frame;
        // Light a throwaway copy for a few ticks; the run stays on the slow clock.
        s.sim.sync();
        let mut lit = Sim::new(s.sim.world.clone(), sky);
        // View only: the copy is lit, not run. Its structure check would
        // start a thin, half-slumped flesh cell falling as a loose piece,
        // which the renderer draws away from its cell (a pale block over
        // the carcass); the run itself settles the carcass by slumping.
        lit.structure_every = u64::MAX;
        let mut viewer = Viewer::new();
        viewer.blend = 0.25;
        let mut view = None;
        for _ in 0..4 { lit.step(); view = Some(viewer.view_sim(&lit)) }
        let mut view = view.unwrap();
        if !a.plain { tint(&mut view, &rot, &s.sim.world) }
        // Mould on leaf litter is the renderer's; on wood and food the overlay draws it.
        let (mut mine, mut theirs) = (std::collections::HashMap::new(), Vec::new());
        for cv in rot.covers(&s.sim) {
            let at = [cv.at[0] as usize, cv.at[1] as usize, cv.at[2] as usize];
            let sub = s.sim.world.get(at[0], at[1], at[2]).substance;
            // The overlay paints the coat itself; only the plain picture
            // hands the fur covers to the renderer.
            if !a.plain && matches!(cv.growth, fv_draw::Growth::Fur { .. }) { continue }
            if !a.plain && (sub == WOOD || subs::is_food(&s.sim.world.subs, sub)) {
                let face = match cv.face { fv_draw::Face::Top => 0, fv_draw::Face::PlusY => 1, fv_draw::Face::PlusX => 2, _ => continue };
                mine.insert((at, face), (cv.amount, cv.depth));
            } else { theirs.push(cv) }
        }
        renderer.set_living(fv_draw::Living { covers: theirs, ..Default::default() });
        let st = stack(&view, camera.centre, scale, rw, rh);
        let mut px = renderer.render(&view, &camera);
        // The purge stain: organic matter gained over the start, and mineral N, per soil column.
        let mut stain = Vec::new();
        if a.scene == "carcass" {
            let mut raw = vec![0f32; nx * ny];
            for y in 0..ny { for x in 0..nx { for z in 0..nz {
                let c = s.sim.world.get(x, y, z);
                if c.substance != SOIL { continue }
                let i = (z * ny + y) * nx + x;
                let gain = (c.solid[VOLATILE].0 - start.vol[i]).max(0) as f32;
                raw[y * nx + x] += gain / STAIN_FULL_UG + rot.soil_n([x, y, z]) as f32 / STAIN_FULL_N_UG;
            }}}
            stain = (0..nx * ny).map(|j| {
                let (x, y) = ((j % nx) as i32, (j / nx) as i32);
                let mut best = 0f32;
                for dy in -3..=3 { for dx in -3..=3 {
                    let (u, v) = (x + dx, y + dy);
                    if u < 0 || v < 0 || u >= nx as i32 || v >= ny as i32 { continue }
                    let d = ((dx * dx + dy * dy) as f32).sqrt();
                    best = best.max(raw[(v as usize) * nx + u as usize] * (1.0 - d / 2.8).max(0.0));
                }}
                best.min(1.0)
            }).collect();
        }
        // With flesh in the scene, a second image with it taken out: what shows through holes.
        let behind = if a.scene == "carcass" && !a.plain {
            for i in 0..view.cells.len() {
                let at = [i % nx, (i / nx) % ny, i / (nx * ny)];
                if subs::is_flesh(&s.sim.world.subs, s.sim.world.get(at[0], at[1], at[2]).substance) { let c = &mut view.cells[i]; *c = fv_core::view::ViewCell { light: c.light, ..Default::default() } }
            }
            Some(renderer.render(&view, &camera))
        } else { None };
        let ctx = Ctx { sim: &s.sim, rot: &rot, start: &start, view: &view, covers: mine, stain };
        if !a.plain { overlay(&mut px, behind.as_deref(), &st, &ctx, scale, rw, rh) }

        let mut c = Canvas::new(width, height, [14, 14, 18]);
        c.blit(&px, rw, rh, ((width - rw) / 2) as i32, band as i32);
        let pct = |g: &Group| if g.start > 0 { 100.0 * organic(&s.sim, &g.cells) as f64 / g.start as f64 } else { 0.0 };
        let mut lines = vec![s.title.to_string()];
        match a.scene.as_str() {
            "carcass" => {
                lines.push(format!("{}  20C  {:.0} degree-days", day_label(day), day * 20.0));
                // The stage of the carcass's biggest remaining cell (cells
                // that slumped away have no patch any more).
                let st = rot.patches.iter().filter(|(_, p)| p.kind == Kind::Flesh).max_by_key(|(_, p)| p.organic())
                    .and_then(|(at, _)| rot.rot_state(*at)).map(|r| format!("{:?}", r.stage)).unwrap_or_default();
                lines.push(format!("organic matter left {:.0}%  stage {st}", pct(&s.groups[0])));
            }
            "food" => {
                lines.push(format!("{}   left 4C | right 25C", day_label(day)));
                let spoiled = |g: &Group| g.cells.iter().filter(|&&at| rot.rot_state(at).is_some_and(|r| r.spoiled)).count() * 100 / g.cells.len();
                lines.push(format!("OM left {:.0}% / {:.0}%  spoiled {}% / {}%", pct(&s.groups[0]), pct(&s.groups[1]), spoiled(&s.groups[0]), spoiled(&s.groups[1])));
            }
            "litter" => {
                lines.push(format!("{}  {}C  humified cells {}", day_label(day), s.temps[0], rot.humified));
                lines.push(format!("OM left: litter {:.0}%  log {:.0}%", pct(&s.groups[0]), pct(&s.groups[1])));
            }
            _ => {
                lines[0] = "pond (organic loading only;".into();
                lines.push("  algae and O2 drawdown to come)".into());
                lines.push(format!("{}  {}C  litter OM {:.0}%  humified {}", day_label(day), s.temps[0], pct(&s.groups[0]), rot.humified));
            }
        }
        for (i, l) in lines.iter().enumerate() { c.text(4 * k, (2 + 12 * i as i32) * k, l, [235, 235, 235], k) }
        for (i, l) in caption.iter().enumerate() { c.text(4, (band + rh) as i32 + 3 + 12 * i as i32, l, [190, 190, 196], 1) }
        video.stdin.as_mut().unwrap().write_all(&c.px).expect("write to ffmpeg");
        if sheet_at.contains(&f) { sheet.push((c.px.clone(), day_label(day))) }
        if f % 20 == 0 || f == frames {
            // Litter share of the organic matter in litter patches (humified below `humified_below` ‰).
            let (lit, org) = rot.patches.values().filter(|p| p.kind == Kind::Litter).fold((0i128, 0i128), |(l, o), p| (l + p.litter() as i128, o + p.organic() as i128));
            println!("frame {f}/{frames} {} | litter share {} ‰ | {} s", lines[1..].join(" | "), if org > 0 { lit * 1000 / org } else { 0 }, started.elapsed().as_secs())
        }
    }
    drop(video.stdin.take());
    assert!(video.wait().expect("ffmpeg").success(), "ffmpeg failed");
    println!("{path}");
    let refs: Vec<(&[u8], &str)> = sheet.iter().map(|(p, l)| (&p[..], l.as_str())).collect();
    let (px, w, h) = tile(&refs, width, height, 3);
    let sheet_path = format!("{}/{tag}.png", a.out);
    write_png(&sheet_path, w, h, &px);
    println!("{sheet_path}");

    assert_eq!(s.sim.energy_gap(), 0, "energy gap");
    assert_eq!(s.sim.mass_gap(), 0, "mass gap");
    assert!(s.sim.first_impossible().is_none(), "impossible store {:?}", s.sim.first_impossible());
    rot.check(&s.sim).unwrap_or_else(|e| panic!("labels: {e}"));
    println!("books exact (energy gap 0, mass gap 0, labels check), refused {}, {:.1} s", rot.refused, started.elapsed().as_secs_f64());
}
