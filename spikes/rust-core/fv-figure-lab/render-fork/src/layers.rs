//! Layer views: the same run drawn as one system at a time (heat, wind,
//! light, gas, fire, water), so each system can be seen and judged on its
//! own. Each layer is a set of panels: slices through the world (a side
//! slice in x–z through the camera's centre, a level slice in x–y) or the
//! surface seen from above (the topmost solid of each column), coloured by
//! one quantity on a fixed, labelled scale, with its colour bar under it.
//!
//! Everything is drawn on the CPU from a [`Probe`], which is read from the
//! simulation by `&Sim`: nothing here can feed back into the run. The only
//! state kept between frames is view-only smoothing of the absorbed light
//! (packets are noisy) and the water each solid held at the first frame
//! (for dew and drying).

use fv_core::view::{Probe, ProbeCell, AIR, SOLID};

/// One system to draw.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Layer { Heat, Wind, Light, Gas, Fire, Water }

impl Layer {
    pub const ALL: [Layer; 6] = [Layer::Heat, Layer::Wind, Layer::Light, Layer::Gas, Layer::Fire, Layer::Water];
    pub fn parse(s: &str) -> Option<Layer> {
        Some(match s { "heat" => Layer::Heat, "wind" => Layer::Wind, "light" | "radiation" => Layer::Light, "gas" | "smoke" => Layer::Gas, "fire" => Layer::Fire, "water" => Layer::Water, _ => return None })
    }
    pub fn name(self) -> &'static str {
        match self { Layer::Heat => "heat", Layer::Wind => "wind", Layer::Light => "light", Layer::Gas => "gas", Layer::Fire => "fire", Layer::Water => "water" }
    }
}

// ---------------------------------------------------------------- canvas

/// An RGBA8 image, rows top to bottom.
pub struct Canvas { pub w: u32, pub h: u32, pub px: Vec<u8> }

const BG: [u8; 3] = [14, 14, 18];
const TEXT: [u8; 3] = [230, 230, 230];
const DIM: [u8; 3] = [150, 150, 160];
const SOLID_GREY: [u8; 3] = [62, 60, 58];

impl Canvas {
    pub fn new(w: u32, h: u32, bg: [u8; 3]) -> Canvas {
        let mut px = vec![255u8; (w * h * 4) as usize];
        for p in px.chunks_mut(4) { p[..3].copy_from_slice(&bg) }
        Canvas { w, h, px }
    }
    pub fn set(&mut self, x: i32, y: i32, c: [u8; 3]) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 { return }
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        self.px[i..i + 3].copy_from_slice(&c);
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: [u8; 3]) {
        for yy in y.max(0)..(y + h).min(self.h as i32) { for xx in x.max(0)..(x + w).min(self.w as i32) { self.set(xx, yy, c) } }
    }
    /// Draw `s` with its top-left at (x, y), each font pixel `k`×`k`.
    pub fn text(&mut self, x: i32, y: i32, s: &str, c: [u8; 3], k: i32) {
        for (n, ch) in s.chars().enumerate() {
            let g = font8x8::legacy::BASIC_LEGACY.get(ch as usize).copied().unwrap_or([0; 8]);
            for (row, bits) in g.iter().enumerate() { for col in 0..8 {
                if bits >> col & 1 == 1 { self.rect(x + (n as i32 * 8 + col) * k, y + row as i32 * k, k, k, c) }
            }}
        }
    }
    /// A line, one pixel wide (Bresenham).
    pub fn line(&mut self, (mut x0, mut y0): (i32, i32), (x1, y1): (i32, i32), c: [u8; 3]) {
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
        let mut err = dx + dy;
        loop {
            self.set(x0, y0, c);
            if x0 == x1 && y0 == y1 { break }
            let e2 = 2 * err;
            if e2 >= dy { err += dy; x0 += sx }
            if e2 <= dx { err += dx; y0 += sy }
        }
    }
    /// Copy an RGBA image of size `w`×`h` in at (x, y).
    pub fn blit(&mut self, src: &[u8], w: u32, h: u32, x: i32, y: i32) {
        for yy in 0..h as i32 {
            let ty = y + yy;
            if ty < 0 || ty >= self.h as i32 { continue }
            for xx in 0..w as i32 {
                let tx = x + xx;
                if tx < 0 || tx >= self.w as i32 { continue }
                let s = ((yy as u32 * w + xx as u32) * 4) as usize;
                let d = ((ty as u32 * self.w + tx as u32) * 4) as usize;
                self.px[d..d + 4].copy_from_slice(&src[s..s + 4]);
            }
        }
    }
}

pub fn text_width(s: &str, k: i32) -> i32 { s.chars().count() as i32 * 8 * k }

/// Tile same-sized RGBA frames into a grid, `cols` across, each with its
/// label in the top-left corner. Returns the image and its size (even, for
/// video).
pub fn tile(frames: &[(&[u8], &str)], w: u32, h: u32, cols: usize) -> (Vec<u8>, u32, u32) {
    let cols = cols.clamp(1, frames.len().max(1));
    let rows = frames.len().div_ceil(cols).max(1);
    let gap = 2;
    let (tw, th) = (((w + gap) * cols as u32 - gap).next_multiple_of(2), ((h + gap) * rows as u32 - gap).next_multiple_of(2));
    let mut c = Canvas::new(tw, th, [0, 0, 0]);
    let k = if w >= 1000 { 2 } else { 1 };
    for (n, (px, label)) in frames.iter().enumerate() {
        let (x, y) = ((n % cols) as u32 * (w + gap), (n / cols) as u32 * (h + gap));
        c.blit(px, w, h, x as i32, y as i32);
        if !label.is_empty() {
            // Bottom left: the layers' own headers are along the top.
            let ly = (y + h) as i32 - 14 * k;
            c.rect(x as i32, ly, text_width(label, k) + 6 * k, 14 * k, [0, 0, 0]);
            c.text(x as i32 + 3 * k, ly + 3 * k, label, [255, 255, 255], k);
        }
    }
    (c.px, tw, th)
}

// ---------------------------------------------------------------- scales

#[derive(Clone, Copy)]
enum Map {
    Lin(f32, f32),
    Log(f32, f32),
    /// Piecewise linear between these values, evenly spaced along the bar.
    Steps(&'static [f32]),
    /// Signed log: 0 in the middle, ±`floor`…±`max` over each half.
    SymLog(f32, f32),
}

type Ramp = &'static [(f32, [u8; 3])];

struct Scale { map: Map, ramp: Ramp, unit: &'static str, ticks: &'static [(f32, &'static str)] }

impl Scale {
    fn pos(&self, v: f32) -> f32 {
        let p = match self.map {
            Map::Lin(lo, hi) => (v - lo) / (hi - lo),
            Map::Log(lo, hi) => if v <= lo { 0.0 } else { (v / lo).log10() / (hi / lo).log10() },
            Map::Steps(s) => {
                if v <= s[0] { 0.0 } else if v >= s[s.len() - 1] { 1.0 } else {
                    let k = s.iter().position(|&t| t > v).unwrap();
                    ((k - 1) as f32 + (v - s[k - 1]) / (s[k] - s[k - 1])) / (s.len() - 1) as f32
                }
            }
            Map::SymLog(floor, max) => {
                let m = if v.abs() <= floor { 0.0 } else { (v.abs() / floor).log10() / (max / floor).log10() };
                0.5 + 0.5 * m.min(1.0) * v.signum()
            }
        };
        if p.is_finite() { p.clamp(0.0, 1.0) } else { 0.0 }
    }
    fn colour(&self, v: f32) -> [u8; 3] { ramp(self.ramp, self.pos(v)) }
}

fn ramp(r: Ramp, t: f32) -> [u8; 3] {
    let k = r.iter().position(|(at, _)| *at >= t).unwrap_or(r.len() - 1).max(1);
    let ((t0, c0), (t1, c1)) = (r[k - 1], r[k]);
    let f = ((t - t0) / (t1 - t0).max(1e-6)).clamp(0.0, 1.0);
    core::array::from_fn(|i| (c0[i] as f32 + (c1[i] as f32 - c0[i] as f32) * f).round() as u8)
}

const HOT: Ramp = &[(0.0, [10, 20, 90]), (0.2, [40, 90, 190]), (0.3, [80, 160, 210]), (0.4, [90, 175, 95]), (0.5, [215, 205, 60]),
    (0.6, [240, 150, 40]), (0.7, [225, 60, 30]), (0.8, [160, 20, 70]), (0.9, [225, 120, 220]), (1.0, [255, 255, 255])];
const INFERNO: Ramp = &[(0.0, [8, 6, 24]), (0.25, [70, 15, 110]), (0.5, [185, 55, 85]), (0.75, [248, 145, 30]), (1.0, [252, 250, 170])];
const DEEP: Ramp = &[(0.0, [16, 18, 36]), (0.5, [30, 105, 135]), (1.0, [165, 215, 80])];
const LOW_IS_BRIGHT: Ramp = &[(0.0, [252, 250, 170]), (0.4, [235, 120, 40]), (0.75, [90, 30, 90]), (1.0, [16, 18, 40])];
const SMOKE: Ramp = &[(0.0, [16, 18, 30]), (0.5, [110, 100, 90]), (1.0, [245, 240, 225])];
const BLUES: Ramp = &[(0.0, [16, 18, 36]), (0.5, [40, 110, 190]), (1.0, [210, 240, 255])];
const DRY_WET: Ramp = &[(0.0, [230, 120, 40]), (0.35, [110, 50, 20]), (0.5, [20, 20, 24]), (0.65, [20, 60, 120]), (1.0, [120, 210, 255])];

static TEMP: Scale = Scale { map: Map::Steps(&[-10.0, 0.0, 10.0, 20.0, 50.0, 100.0, 200.0, 400.0, 700.0, 1000.0, 1500.0]), ramp: HOT, unit: "C",
    ticks: &[(-10.0, "-10"), (10.0, "10"), (50.0, "50"), (200.0, "200"), (700.0, "700"), (1500.0, "1500")] };
static SPEED: Scale = Scale { map: Map::Lin(0.0, 2.0), ramp: DEEP, unit: "m/s", ticks: &[(0.0, "0"), (0.5, "0.5"), (1.0, "1"), (1.5, "1.5"), (2.0, "2+")] };
static POWER: Scale = Scale { map: Map::Log(0.001, 1000.0), ramp: INFERNO, unit: "W per cell",
    ticks: &[(0.001, "1m"), (0.01, "10m"), (0.1, ".1"), (1.0, "1"), (10.0, "10"), (100.0, "100"), (1000.0, "1k")] };
static MG_L: Scale = Scale { map: Map::Log(0.01, 100.0), ramp: SMOKE, unit: "mg/L",
    ticks: &[(0.01, ".01"), (0.1, ".1"), (1.0, "1"), (10.0, "10"), (100.0, "100")] };
static FUEL: Scale = Scale { map: Map::Log(0.01, 100.0), ramp: INFERNO, unit: "mg/L",
    ticks: &[(0.01, ".01"), (0.1, ".1"), (1.0, "1"), (10.0, "10"), (100.0, "100")] };
static OXYGEN: Scale = Scale { map: Map::Lin(0.0, 23.0), ramp: LOW_IS_BRIGHT, unit: "% of gas mass (air 23)",
    ticks: &[(0.0, "0"), (5.0, "5"), (10.0, "10"), (15.0, "15"), (23.0, "23")] };
static SHARE: Scale = Scale { map: Map::Lin(0.0, 100.0), ramp: INFERNO, unit: "% reached",
    ticks: &[(0.0, "0"), (25.0, "25"), (50.0, "50"), (75.0, "75"), (100.0, "100")] };
static RH: Scale = Scale { map: Map::Lin(0.0, 100.0), ramp: BLUES, unit: "% RH",
    ticks: &[(0.0, "0"), (25.0, "25"), (50.0, "50"), (75.0, "75"), (100.0, "100")] };
static MIST: Scale = Scale { map: Map::Log(0.01, 100.0), ramp: BLUES, unit: "mg/L",
    ticks: &[(0.01, ".01"), (0.1, ".1"), (1.0, "1"), (10.0, "10"), (100.0, "100")] };
static PUDDLE: Scale = Scale { map: Map::Log(0.001, 10.0), ramp: BLUES, unit: "mm",
    ticks: &[(0.001, ".001"), (0.01, ".01"), (0.1, ".1"), (1.0, "1"), (10.0, "10")] };
static DEW: Scale = Scale { map: Map::SymLog(0.01, 10.0), ramp: DRY_WET, unit: "g, since start",
    ticks: &[(-10.0, "-10"), (-0.1, "-.1"), (0.0, "0"), (0.1, ".1"), (10.0, "+10")] };

// ---------------------------------------------------------------- panels

#[derive(Copy, Clone, Debug)]
enum Plane {
    /// x across, z up, at this y.
    Side(usize),
    /// x across, y up, at this z.
    Level(usize),
    /// x across, y up: the topmost solid (or puddle) of each column.
    Surface,
    /// x across, y up: something of the whole column (cells given at z = 0).
    Column,
}

#[derive(Copy, Clone)]
enum Sample {
    /// A value in the gas.
    Gas(f32),
    /// A value on a solid (drawn hatched, so gas and solid read apart).
    OnSolid(f32),
    /// A solid this layer has nothing to say about.
    Solid,
    Empty,
}

struct Panel {
    title: String,
    plane: Plane,
    scale: &'static Scale,
    /// Grid of samples, row 0 at the top of the picture.
    gw: usize,
    gh: usize,
    samples: Vec<Sample>,
    /// Arrows, in grid units: (centre x, centre y, dx, dy), dy up.
    arrows: Vec<(f32, f32, f32, f32)>,
    /// Cells to mark with a dot (lit flames), grid coordinates.
    marks: Vec<(usize, usize)>,
}

impl Panel {
    fn new(title: impl Into<String>, p: &Probe, plane: Plane, scale: &'static Scale, f: impl Fn(&ProbeCell, [usize; 3]) -> Sample) -> Panel {
        let (gw, gh) = grid_size(p, plane);
        let mut samples = Vec::with_capacity(gw * gh);
        for row in 0..gh { for x in 0..gw {
            samples.push(match cell_at(p, plane, x, row) { Some(xyz) => f(p.at(xyz[0], xyz[1], xyz[2]), xyz), None => Sample::Empty });
        }}
        Panel { title: title.into(), plane, scale, gw, gh, samples, arrows: Vec::new(), marks: Vec::new() }
    }
    fn max(&self) -> Option<f32> {
        self.samples.iter().filter_map(|s| match s { Sample::Gas(v) | Sample::OnSolid(v) if v.is_finite() => Some(*v), _ => None }).reduce(f32::max)
    }
}

fn grid_size(p: &Probe, plane: Plane) -> (usize, usize) {
    match plane { Plane::Side(_) => (p.nx, p.nz), _ => (p.nx, p.ny) }
}

/// The cell drawn at grid (x, row) of a plane (row 0 at the top).
fn cell_at(p: &Probe, plane: Plane, x: usize, row: usize) -> Option<[usize; 3]> {
    match plane {
        Plane::Side(y) => Some([x, y, p.nz - 1 - row]),
        Plane::Level(z) => Some([x, p.ny - 1 - row, z]),
        Plane::Column => Some([x, p.ny - 1 - row, 0]),
        Plane::Surface => {
            let y = p.ny - 1 - row;
            (0..p.nz).rev().find(|&z| { let c = p.at(x, y, z); c.kind != AIR || c.puddle_mm > 0.0 }).map(|z| [x, y, z])
        }
    }
}

/// A gas value in air and porous cells, a solid one (`on_solid`) in solids.
fn gas_or(c: &ProbeCell, gas: f32, on_solid: Option<f32>) -> Sample {
    if c.kind == SOLID { return on_solid.map_or(Sample::Solid, Sample::OnSolid) }
    if gas.is_finite() { Sample::Gas(gas) } else { Sample::Empty }
}

fn plane_name(p: Plane) -> String {
    match p { Plane::Side(y) => format!("side y={y}"), Plane::Level(z) => format!("level z={z}"), Plane::Surface => "surface from above".into(), Plane::Column => "column from above".into() }
}

/// Arrows of the flow's blocks on a plane.
fn wind_arrows(p: &Probe, plane: Plane) -> Vec<(f32, f32, f32, f32)> {
    let fr = p.fr as f32;
    let mut out = Vec::new();
    let (gw, gh) = grid_size(p, plane);
    let step = p.fr;
    for row0 in (0..gh).step_by(step) { for x0 in (0..gw).step_by(step) {
        let (gx, gy) = (x0 as f32 + fr / 2.0, row0 as f32 + fr / 2.0);
        // (Rows count down from the top; with the box a whole number of
        // blocks high, each step of `fr` rows is one block.)
        let along = match plane {
            Plane::Side(y) => { let v = p.vel_at_cell(x0, y, p.nz - 1 - row0); [v[0], v[2]] }
            Plane::Level(z) => { let v = p.vel_at_cell(x0, p.ny - 1 - row0, z); [v[0], v[1]] }
            Plane::Surface | Plane::Column => continue,
        };
        let speed = (along[0] * along[0] + along[1] * along[1]).sqrt();
        if speed < 0.02 { continue }
        // Length: one block at 1 m/s, at most 1.4 blocks.
        let len = (speed / 1.0).min(1.4) * fr * 0.9;
        out.push((gx, gy, along[0] / speed * len, along[1] / speed * len));
    }}
    out
}

/// Keeps what the layer views smooth or compare over time (view only).
pub struct LayerViewer {
    absorbed: Vec<[f32; 2]>,
    held_at_start: Vec<f32>,
    /// Share of each tick blended into the absorbed light's running average
    /// (1 = none; packets are noisy, see `fv_core::view`).
    pub blend: f32,
}

impl Default for LayerViewer { fn default() -> Self { Self::new() } }

impl LayerViewer {
    pub fn new() -> LayerViewer { LayerViewer { absorbed: Vec::new(), held_at_start: Vec::new(), blend: 0.1 } }

    /// The smoothed absorbed light per cell, W [infrared, visible] (empty
    /// until a probe has been observed).
    pub fn absorbed(&self) -> &[[f32; 2]] { &self.absorbed }

    /// Take in a tick (call every tick, so the light's average sees them all).
    pub fn observe(&mut self, p: &Probe) {
        if self.absorbed.len() != p.cells.len() {
            self.absorbed = p.cells.iter().map(|c| c.absorbed_w).collect();
            self.held_at_start = p.cells.iter().map(|c| c.held_g).collect();
            return;
        }
        let b = self.blend;
        for (a, c) in self.absorbed.iter_mut().zip(&p.cells) { for k in 0..2 { a[k] += (c.absorbed_w[k] - a[k]) * b } }
    }

    /// Draw one layer of a probe as a `width`×`height` RGBA image. `centre`
    /// is the cell the side slice and level slice go through.
    pub fn render(&mut self, p: &Probe, layer: Layer, centre: [usize; 3], width: u32, height: u32) -> Vec<u8> {
        if self.absorbed.len() != p.cells.len() { self.observe(p) }
        let (cy, cz) = (centre[1].min(p.ny - 1), centre[2].min(p.nz - 1));
        let side = Plane::Side(cy);
        let idx = |xyz: [usize; 3]| (xyz[2] * p.ny + xyz[1]) * p.nx + xyz[0];
        let mut note = String::new();
        let panels: Vec<Panel> = match layer {
            Layer::Heat => vec![
                Panel::new("temperature (hatched: solid)", p, side, &TEMP, |c, _| gas_or(c, c.gas_c, Some(c.solid_c)).or_porous(c)),
                Panel::new("surface temperature", p, Plane::Surface, &TEMP, |c, _| if c.kind == AIR { Sample::Gas(c.gas_c) } else { Sample::OnSolid(c.solid_c) }),
            ],
            Layer::Wind => {
                note = format!("flow blocks {} cm, side wind {:.2} m/s", p.fr * 10, (p.wind[0].powi(2) + p.wind[1].powi(2)).sqrt());
                let speed = |plane: Plane| move |c: &ProbeCell, xyz: [usize; 3]| {
                    if c.kind == SOLID { return Sample::Solid }
                    let v = p.vel_at_cell(xyz[0], xyz[1], xyz[2]);
                    let s = match plane { Plane::Side(_) => (v[0] * v[0] + v[2] * v[2]).sqrt(), _ => (v[0] * v[0] + v[1] * v[1]).sqrt() };
                    Sample::Gas(s)
                };
                let mut a = Panel::new("air speed in x-z, arrows", p, side, &SPEED, speed(side));
                a.arrows = wind_arrows(p, side);
                let level = Plane::Level(cz);
                let mut b = Panel::new("air speed in x-y, arrows", p, level, &SPEED, speed(level));
                b.arrows = wind_arrows(p, level);
                vec![a, b]
            }
            Layer::Light => {
                if !p.bands { note = "absorbed light not recorded this tick".into() }
                let ab = &self.absorbed;
                let band = |k: usize| move |c: &ProbeCell, xyz: [usize; 3]| { let v = ab[idx(xyz)][k]; if c.kind == SOLID { Sample::OnSolid(v) } else { Sample::Gas(v) } };
                vec![
                    Panel::new("IR absorbed", p, side, &POWER, band(0)),
                    Panel::new("IR absorbed", p, Plane::Surface, &POWER, band(0)),
                    Panel::new("visible absorbed", p, side, &POWER, band(1)),
                    Panel::new("visible absorbed", p, Plane::Surface, &POWER, band(1)),
                ]
            }
            Layer::Gas => vec![
                Panel::new("soot (smoke)", p, side, &MG_L, |c, _| gas_or(c, c.soot, None)),
                Panel::new("oxygen", p, side, &OXYGEN, |c, _| gas_or(c, c.oxygen_pct, None)),
                Panel::new("fuel gas (wood gas)", p, side, &FUEL, |c, _| gas_or(c, c.fuel, None)),
                Panel::new("oxygen", p, Plane::Level(cz), &OXYGEN, |c, _| gas_or(c, c.oxygen_pct, None)),
            ],
            Layer::Fire => {
                let mut a = Panel::new("flame glow, dots: lit", p, side, &POWER, |c, _| if c.kind == SOLID { Sample::OnSolid(c.glow_w) } else { Sample::Gas(c.glow_w) });
                a.marks = marks(&a, p, |c| c.lit);
                // Seen from above: the most any cell of the column glows.
                let mut b = Panel::new("brightest glow, dots: lit", p, Plane::Column, &POWER, |_, xyz| {
                    let g = (0..p.nz).map(|z| p.at(xyz[0], xyz[1], z).glow_w).fold(0.0, f32::max);
                    Sample::Gas(g)
                });
                b.marks = (0..b.gh).flat_map(|row| (0..b.gw).map(move |x| (x, row))).filter(|&(x, row)| (0..p.nz).any(|z| p.at(x, p.ny - 1 - row, z).lit)).collect();
                let front = |c: &ProbeCell, _| if c.kind == AIR { Sample::Empty } else { Sample::OnSolid(c.front * 100.0) };
                vec![a, b, Panel::new("fire front", p, side, &SHARE, front), Panel::new("fire front", p, Plane::Surface, &SHARE, front)]
            }
            Layer::Water => {
                let start = &self.held_at_start;
                vec![
                    Panel::new("vapour", p, side, &RH, |c, _| gas_or(c, c.rh_pct, None)),
                    Panel::new("mist (water drops)", p, side, &MIST, |c, _| gas_or(c, c.mist, None)),
                    Panel::new("puddles", p, Plane::Surface, &PUDDLE, |c, _| if c.puddle_mm > 0.0 { Sample::Gas(c.puddle_mm) } else { Sample::Solid }),
                    Panel::new("dew(+)/drying(-) in solids", p, Plane::Surface, &DEW, |c, xyz| if c.kind == AIR { Sample::Solid } else { Sample::OnSolid(c.held_g - start[idx(xyz)]) }),
                ]
            }
        };
        draw(p, layer, &panels, &note, width, height)
    }
}

trait OrPorous { fn or_porous(self, c: &ProbeCell) -> Sample; }
impl OrPorous for Sample {
    /// Porous cells (grass, kindling) hold both: show the solid's temperature
    /// where it is the hotter, so a smouldering tuft shows.
    fn or_porous(self, c: &ProbeCell) -> Sample {
        if c.kind != AIR && c.kind != SOLID && c.solid_c.is_finite() && !(c.gas_c >= c.solid_c) { return Sample::OnSolid(c.solid_c) }
        self
    }
}

fn marks(panel: &Panel, p: &Probe, f: impl Fn(&ProbeCell) -> bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for row in 0..panel.gh { for x in 0..panel.gw {
        if let Some(xyz) = cell_at(p, panel.plane, x, row) { if f(p.at(xyz[0], xyz[1], xyz[2])) { out.push((x, row)) } }
    }}
    out
}

fn fmt(v: f32) -> String {
    let a = v.abs();
    if a >= 1000.0 { format!("{:.0}", v) } else if a >= 100.0 { format!("{:.0}", v) } else if a >= 10.0 { format!("{:.1}", v) } else if a >= 0.1 { format!("{:.2}", v) } else if a == 0.0 { "0".into() } else { format!("{:.1e}", v) }
}

fn draw(p: &Probe, layer: Layer, panels: &[Panel], note: &str, width: u32, height: u32) -> Vec<u8> {
    let mut c = Canvas::new(width, height, BG);
    let k: i32 = if width >= 1000 { 2 } else { 1 };
    let line = 8 * k + 3 * k;
    // Header: the layer and the time.
    let head = format!("{}  t={:.1} s", layer.name().to_uppercase(), p.tick as f32 * 0.05);
    c.text(4 * k, 3 * k, &head, TEXT, k);
    if !note.is_empty() { c.text(4 * k + text_width(&head, k) + 12 * k, 3 * k, note, DIM, k) }
    let top = line + 2 * k;
    let cols = if panels.len() <= 2 { panels.len().max(1) } else { 2 };
    let rows = panels.len().div_ceil(cols).max(1);
    let (pw, ph) = ((width as i32) / cols as i32, (height as i32 - top) / rows as i32);
    for (n, panel) in panels.iter().enumerate() {
        let (x0, y0) = ((n % cols) as i32 * pw, top + (n / cols) as i32 * ph);
        let pad = 4 * k;
        // Title, with the panel's plane and largest value.
        let max = panel.max().map(|m| format!("  max {} {}", fmt(m), short_unit(panel.scale.unit))).unwrap_or_default();
        let title = format!("{}, {}", panel.title, plane_name(panel.plane));
        let fit = ((pw - 2 * pad) / (8 * k)).max(1) as usize;
        let title: String = if title.chars().count() > fit { title.chars().take(fit - 1).chain(['~']).collect() } else { title };
        c.text(x0 + pad, y0, &title, TEXT, k);
        c.text(x0 + pad, y0 + line, &max, DIM, k);
        let bar_h = 6 * k;
        let map_top = y0 + 2 * line + k;
        let map_h = ph - 2 * line - k - bar_h - line - 3 * pad;
        let map_w = pw - 2 * pad;
        let s = (map_w / panel.gw as i32).min(map_h / panel.gh as i32).max(1);
        let (mw, mh) = (s * panel.gw as i32, s * panel.gh as i32);
        let mx = x0 + (pw - mw) / 2;
        for row in 0..panel.gh { for x in 0..panel.gw {
            let (px, py) = (mx + x as i32 * s, map_top + row as i32 * s);
            match panel.samples[row * panel.gw + x] {
                Sample::Gas(v) => c.rect(px, py, s, s, if v.is_finite() { panel.scale.colour(v) } else { BG }),
                Sample::OnSolid(v) => {
                    let col = if v.is_finite() { panel.scale.colour(v) } else { SOLID_GREY };
                    c.rect(px, py, s, s, col);
                    // Hatch: darken one diagonal, so solids read apart from gas.
                    if s >= 3 { for d in 0..s { c.set(px + d, py + s - 1 - d, col.map(|v| (v as f32 * 0.55) as u8)) } }
                }
                Sample::Solid => c.rect(px, py, s, s, SOLID_GREY),
                Sample::Empty => {}
            }
        }}
        for &(x, row) in &panel.marks {
            let d = (s / 3).max(1);
            c.rect(mx + x as i32 * s + (s - d) / 2, map_top + row as i32 * s + (s - d) / 2, d, d, [255, 255, 255]);
        }
        for &(gx, gy, dx, dy) in &panel.arrows {
            let (ax, ay) = (mx as f32 + gx * s as f32, map_top as f32 + gy * s as f32);
            let (hx, hy) = (dx * s as f32 / 2.0, -dy * s as f32 / 2.0);
            let (from, to) = (((ax - hx) as i32, (ay - hy) as i32), ((ax + hx) as i32, (ay + hy) as i32));
            c.line(from, to, [245, 245, 245]);
            c.rect(to.0 - k, to.1 - k, 2 * k, 2 * k, [255, 255, 255]);
        }
        // Colour bar and its labels.
        let by = map_top + mh + pad;
        let (bx, bw) = (x0 + pad, pw - 2 * pad);
        for i in 0..bw { c.rect(bx + i, by, 1, bar_h, ramp(panel.scale.ramp, i as f32 / (bw - 1).max(1) as f32)) }
        let mut last_end = i32::MIN;
        for &(v, label) in panel.scale.ticks {
            let tx = bx + (panel.scale.pos(v) * (bw - 1) as f32) as i32;
            c.rect(tx, by + bar_h, 1, 2 * k, TEXT);
            let lw = text_width(label, k);
            let lx = (tx - lw / 2).clamp(bx, bx + bw - lw);
            if lx > last_end + 2 * k { c.text(lx, by + bar_h + 2 * k, label, TEXT, k); last_end = lx + lw }
        }
        let unit = panel.scale.unit;
        c.text(x0 + pw - pad - text_width(unit, k), y0 + line, unit, DIM, k);
    }
    c.px
}

fn short_unit(u: &str) -> &str { u.split([' ', ',']).next().unwrap_or(u) }
