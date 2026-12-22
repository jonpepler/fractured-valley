//! False-colour overlays: several quantities drawn at once on the
//! isometric picture, each in a colour and opacity chosen at record time,
//! e.g. oxygen in blue, fuel gas in orange and soot in white over the
//! normal view, or heat and wind together.
//!
//! Cells are projected exactly as the GPU renderer places its sprites (a
//! cell at x, y, z is anchored at (2(x − y), x + y − 2z) native pixels from
//! the camera's origin), so an overlay lines up with the picture under it.
//! Solids hide what is behind them: a depth buffer of the solids' sprites
//! is drawn first, then each overlay's gas is blended far to near in front
//! of it, and its surface values are painted on the solid nearest the eye.
//!
//! A gas shows by its concentration against a fixed scale per gas (the
//! legend gives it): each cell in front of the eye adds its share, so a
//! thick plume reads denser than a thin one. Read-only, like the layers.

use crate::layers::{text_width, Canvas};
use crate::Camera;
use fv_core::substance::{Gas, GASES};
use fv_core::view::{Probe, ProbeCell, AIR, SOLID};

/// What an overlay shows.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum What {
    /// One gas's concentration.
    Gas(Gas),
    /// Oxygen used up: how far its share of the gas has fallen below fresh
    /// air's 23.2 % (oxygen is everywhere, so its plain concentration veils
    /// the whole box; this shows only where burning took it).
    OxygenDeficit,
    /// Hot gas, and hot solid surfaces, above 30 °C.
    Heat,
    /// Air speed, with arrows on the flow's blocks.
    Wind,
    /// Flame glow (W per cell) in the gas, and the fire front on solids.
    Fire,
    /// Infrared absorbed per cell (W).
    Light,
    /// Relative humidity above 60 %, and water drops (mist).
    Water,
}

/// One overlay: what, in what colour, how opaque at the top of its scale.
#[derive(Copy, Clone, Debug)]
pub struct Overlay { pub what: What, pub colour: [u8; 3], pub opacity: f32 }

const GAS_NAMES: [(&str, Gas); GASES] = [("o2", Gas::Oxygen), ("n2", Gas::Nitrogen), ("co2", Gas::CarbonDioxide), ("vapour", Gas::Vapour),
    ("fuel", Gas::Fuel), ("soot", Gas::Soot), ("drops", Gas::Droplets)];

/// A gas's name for `--gas` and `--overlay`: o2, n2, co2, vapour, fuel, soot, drops.
pub fn gas_name(g: Gas) -> &'static str { GAS_NAMES.iter().find(|(_, x)| *x == g).unwrap().0 }

fn what_of(name: &str) -> Option<What> {
    if let Some((_, g)) = GAS_NAMES.iter().find(|(n, _)| *n == name) { return Some(What::Gas(*g)) }
    Some(match name { "oxygen" => What::Gas(Gas::Oxygen), "water-vapour" | "vapor" => What::Gas(Gas::Vapour), "mist" => What::Gas(Gas::Droplets),
        "o2-deficit" | "o2-used" => What::OxygenDeficit, "heat" => What::Heat, "wind" => What::Wind, "fire" => What::Fire, "light" => What::Light, "water" => What::Water, _ => return None })
}

/// `#rgb` or `#rrggbb` (the `#` optional).
pub fn parse_colour(s: &str) -> Option<[u8; 3]> {
    let h = s.trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).ok()?;
    match h.len() {
        3 => Some([((v >> 8) & 15) as u8 * 17, ((v >> 4) & 15) as u8 * 17, (v & 15) as u8 * 17]),
        6 => Some([(v >> 16) as u8, (v >> 8) as u8, v as u8]),
        _ => None,
    }
}

/// `--overlay heat:#f00:0.5,wind:#0ff:0.7,o2:#3af:0.4` (opacity optional, default 0.8).
pub fn parse_overlays(s: &str) -> Result<Vec<Overlay>, String> {
    s.split(',').filter(|p| !p.is_empty()).map(|part| {
        let mut it = part.split(':');
        let name = it.next().unwrap_or("");
        let what = what_of(name).ok_or_else(|| format!("unknown overlay {name:?}: heat, wind, fire, light, water, o2-deficit or a gas (o2, n2, co2, vapour, fuel, soot, drops)"))?;
        let colour = it.next().map(|c| parse_colour(c).ok_or_else(|| format!("bad colour {c:?}"))).transpose()?.unwrap_or([255, 255, 255]);
        let opacity = it.next().map(|o| o.parse::<f32>().map_err(|_| format!("bad opacity {o:?}"))).transpose()?.unwrap_or(0.8).clamp(0.0, 1.0);
        Ok(Overlay { what, colour, opacity })
    }).collect()
}

/// `--gas o2=#3af,fuel=#f80,soot=#222` (each optionally `=colour:opacity`).
pub fn parse_gas_filter(s: &str) -> Result<Vec<Overlay>, String> {
    let as_overlays: Vec<String> = s.split(',').filter(|p| !p.is_empty()).map(|p| p.replacen('=', ":", 1)).collect();
    let v = parse_overlays(&as_overlays.join(","))?;
    if let Some(o) = v.iter().find(|o| !matches!(o.what, What::Gas(_) | What::OxygenDeficit)) { return Err(format!("--gas takes gases only, not {:?}", o.what)) }
    Ok(v)
}

/// How a quantity maps to 0…1 along its legend.
#[derive(Copy, Clone)]
enum Map { Lin(f32, f32), Log(f32, f32) }

impl Map {
    fn pos(self, v: f32) -> f32 {
        let p = match self { Map::Lin(lo, hi) => (v - lo) / (hi - lo), Map::Log(lo, hi) => if v <= lo { 0.0 } else { (v / lo).ln() / (hi / lo).ln() } };
        if p.is_finite() { p.clamp(0.0, 1.0) } else { 0.0 }
    }
    fn ends(self) -> (f32, f32) { match self { Map::Lin(a, b) | Map::Log(a, b) => (a, b) } }
}

/// Fixed scales, so frames and runs compare. Gases in mg/L of gas space:
/// fresh air holds 279 of O₂, 909 of N₂, 0.6 of CO₂.
fn gas_map(g: Gas) -> (Map, &'static str) {
    match g {
        Gas::Oxygen => (Map::Lin(150.0, 290.0), "mg/L"),
        Gas::Nitrogen => (Map::Lin(600.0, 950.0), "mg/L"),
        Gas::CarbonDioxide => (Map::Log(1.0, 200.0), "mg/L"),
        Gas::Vapour => (Map::Log(2.0, 100.0), "mg/L"),
        Gas::Fuel => (Map::Log(0.1, 100.0), "mg/L"),
        Gas::Soot => (Map::Log(0.01, 10.0), "mg/L"),
        Gas::Droplets => (Map::Log(0.01, 100.0), "mg/L"),
    }
}

/// The gas cells' and the surface's map for each overlay, and its label.
fn scales(w: What) -> (Map, &'static str, String) {
    match w {
        What::Gas(g) => { let (m, u) = gas_map(g); (m, u, gas_name(g).into()) }
        What::OxygenDeficit => (Map::Lin(0.0, 12.0), "% pts below air", "o2 used".into()),
        What::Heat => (Map::Log(30.0, 1200.0), "C", "heat".into()),
        // The breeze (~0.5 m/s) stays clear: only faster air tints.
        What::Wind => (Map::Lin(0.6, 2.0), "m/s", "wind".into()),
        What::Fire => (Map::Log(0.001, 100.0), "W", "fire glow".into()),
        What::Light => (Map::Log(0.1, 1000.0), "W IR", "light".into()),
        What::Water => (Map::Lin(60.0, 100.0), "% RH", "humidity".into()),
    }
}

/// The value an overlay takes in a gas cell, and on a solid's surface.
fn gas_value(w: What, c: &ProbeCell, p: &Probe, xyz: [usize; 3], ab: &[[f32; 2]], i: usize) -> f32 {
    match w {
        What::Gas(g) => c.gas_mg_l[g as usize],
        What::OxygenDeficit => 23.2 - c.oxygen_pct,
        What::Heat => c.gas_c,
        What::Wind => { let v = p.vel_at_cell(xyz[0], xyz[1], xyz[2]); (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() }
        What::Fire => c.glow_w,
        What::Light => ab.get(i).map_or(c.absorbed_w[0], |a| a[0]),
        What::Water => c.rh_pct,
    }
}
fn surface_value(w: What, c: &ProbeCell, ab: &[[f32; 2]], i: usize) -> Option<(f32, Map)> {
    match w {
        What::Heat => Some((c.solid_c, Map::Log(30.0, 1200.0))),
        What::Fire => Some((c.front * 100.0, Map::Lin(0.0, 100.0))),
        What::Light => Some((ab.get(i).map_or(c.absorbed_w[0], |a| a[0]), Map::Log(0.1, 1000.0))),
        What::Water => Some((c.held_g, Map::Log(0.1, 50.0))),
        _ => None,
    }
}

/// How many cells' worth of gas at the top of the scale build up to the
/// overlay's full opacity along a line of sight.
const CELLS_TO_FULL: f32 = 24.0;

/// Draw `overlays` over `base` (the renderer's picture, RGBA, `width`×`height`,
/// or none for a dark background), as the renderer's camera sees it.
/// `absorbed` is the light layer's smoothed absorption (may be empty).
pub fn draw(p: &Probe, overlays: &[Overlay], base: Option<&[u8]>, camera: &Camera, width: u32, height: u32, absorbed: &[[f32; 2]]) -> Vec<u8> {
    let s = camera.scale.max(1) as i32;
    let (nw, nh) = (width.div_ceil(s as u32) as i32, height.div_ceil(s as u32) as i32);
    let [cx, cy, cz] = camera.centre;
    let origin = [nw / 2 - 2 * (cx - cy) - 2, nh / 2 - (cx + cy - 2 * cz) - 2];
    let anchor = |x: usize, y: usize, z: usize| (2 * (x as i32 - y as i32) + origin[0], x as i32 + y as i32 - 2 * z as i32 + origin[1]);
    let depth = |x: usize, y: usize, z: usize| ((x + y + z) * 4096 + z) as u32 + 1;
    let idx = |x: usize, y: usize, z: usize| (z * p.ny + y) * p.nx + x;
    let n = (nw * nh) as usize;
    // Depth of the nearest solid at each native pixel, and which cell it is.
    let (mut zbuf, mut front) = (vec![0u32; n], vec![u32::MAX; n]);
    for z in 0..p.nz { for y in 0..p.ny { for x in 0..p.nx {
        if p.at(x, y, z).kind == AIR { continue }
        let (ax, ay) = anchor(x, y, z);
        let d = depth(x, y, z);
        for v in ay - 8..ay + 4 { for u in ax..ax + 4 {
            if u < 0 || v < 0 || u >= nw || v >= nh { continue }
            let k = (v * nw + u) as usize;
            if d >= zbuf[k] { zbuf[k] = d; front[k] = idx(x, y, z) as u32 }
        }}
    }}}
    // Native-resolution colour, linear-ish floats over the base.
    let mut img = vec![[0.0f32; 3]; n];
    for v in 0..nh { for u in 0..nw {
        let k = (v * nw + u) as usize;
        img[k] = match base {
            Some(b) => { let (px, py) = ((u * s).min(width as i32 - 1), (v * s).min(height as i32 - 1)); let o = ((py as u32 * width + px as u32) * 4) as usize; [b[o] as f32, b[o + 1] as f32, b[o + 2] as f32] }
            None => [14.0, 14.0, 18.0],
        };
    }}
    // Far to near: cells sorted by depth.
    let mut order: Vec<(u32, [usize; 3])> = Vec::with_capacity(p.cells.len());
    for z in 0..p.nz { for y in 0..p.ny { for x in 0..p.nx { order.push((depth(x, y, z), [x, y, z])) } } }
    order.sort_unstable_by_key(|o| o.0);
    for o in overlays {
        let (map, _, _) = scales(o.what);
        let col = o.colour.map(|c| c as f32);
        // Surface values first (they sit behind any gas in front of them).
        for k in 0..n {
            let f = front[k];
            if f == u32::MAX { continue }
            let c = &p.cells[f as usize];
            if let Some((val, m)) = surface_value(o.what, c, absorbed, f as usize) {
                let a = o.opacity * m.pos(val);
                if a > 0.0 { for b in 0..3 { img[k][b] += (col[b] - img[k][b]) * a } }
            }
        }
        // Gas: each cell's share, blended where nothing solid is nearer.
        for &(d, [x, y, z]) in &order {
            let c = p.at(x, y, z);
            if c.kind == SOLID { continue }
            let val = gas_value(o.what, c, p, [x, y, z], absorbed, idx(x, y, z));
            let pos = map.pos(val);
            if pos <= 0.0 { continue }
            let a = 1.0 - (1.0 - o.opacity).max(0.02).powf(pos / CELLS_TO_FULL);
            let (ax, ay) = anchor(x, y, z);
            for v in ay - 4..ay { for u in ax..ax + 4 {
                if u < 0 || v < 0 || u >= nw || v >= nh { continue }
                let k = (v * nw + u) as usize;
                if d < zbuf[k] { continue }
                for b in 0..3 { img[k][b] += (col[b] - img[k][b]) * a }
            }}
        }
    }
    // Up to the output size.
    let mut out = Canvas::new(width, height, [0, 0, 0]);
    for py in 0..height as i32 { for px in 0..width as i32 {
        let k = ((py / s).min(nh - 1) * nw + (px / s).min(nw - 1)) as usize;
        out.set(px, py, img[k].map(|v| v.round().clamp(0.0, 255.0) as u8));
    }}
    // Wind arrows on the blocks of one upright sheet through the camera's
    // centre (all of them would hide everything), projected like the cells.
    for o in overlays.iter().filter(|o| o.what == What::Wind) {
        let fr = p.fr;
        let by = (cy.max(0) as usize / fr).min(p.by - 1);
        for bz in 0..p.bz { for bx in 0..p.bx {
            let v = p.vel[(bz * p.by + by) * p.bx + bx];
            let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            if speed < 0.05 { continue }
            let (x, y, z) = ((bx * fr + fr / 2).min(p.nx - 1), (by * fr + fr / 2).min(p.ny - 1), (bz * fr + fr / 2).min(p.nz - 1));
            if p.at(x, y, z).kind != AIR { continue }
            let (ax, ay) = anchor(x, y, z);
            let (u, w) = (ax + 2, ay - 2);
            if u < 0 || w < 0 || u >= nw || w >= nh || depth(x, y, z) < zbuf[(w * nw + u) as usize] { continue }
            // Screen direction of the velocity: +x → (2, 1), +y → (−2, 1), +z → (0, −2); 4 native px per m/s, at most 2 blocks.
            let k = 4.0 * (fr as f32 / 2.0) * speed.min(2.0) / speed;
            let (dx, dy) = ((2.0 * (v[0] - v[1])) * k, (v[0] + v[1] - 2.0 * v[2]) * k);
            let (sx, sy) = ((u * s + s / 2) as f32, (w * s + s / 2) as f32);
            let to = ((sx + dx * s as f32) as i32, (sy + dy * s as f32) as i32);
            out.line((sx as i32, sy as i32), to, o.colour);
            out.rect(to.0 - 1, to.1 - 1, 3, 3, o.colour);
        }}
    }
    legend(&mut out, overlays);
    out.px
}

fn fmt(v: f32) -> String { if v >= 100.0 || v == v.round() { format!("{v:.0}") } else if v >= 1.0 { format!("{v:.1}") } else { format!("{v}") } }

/// Every overlay with its colour, name and scale, bottom left.
fn legend(c: &mut Canvas, overlays: &[Overlay]) {
    let k = if c.w >= 1000 { 2 } else { 1 };
    let row = 11 * k;
    let bar = 40 * k;
    let lines: Vec<(String, String, Overlay)> = overlays.iter().map(|o| {
        let (m, unit, name) = scales(o.what);
        let (lo, hi) = m.ends();
        let log = if matches!(m, Map::Log(..)) { " log" } else { "" };
        (name, format!("{}-{} {unit}{log}", fmt(lo), fmt(hi)), *o)
    }).collect();
    let wname = lines.iter().map(|l| text_width(&l.0, k)).max().unwrap_or(0);
    let wscale = lines.iter().map(|l| text_width(&l.1, k)).max().unwrap_or(0);
    let (bw, bh) = (wname + bar + wscale + 16 * k, row * lines.len() as i32 + 4 * k);
    let (x0, y0) = (4 * k, c.h as i32 - bh - 4 * k);
    c.rect(x0, y0, bw, bh, [0, 0, 0]);
    for (n, (name, scale, o)) in lines.iter().enumerate() {
        let y = y0 + 2 * k + n as i32 * row;
        c.text(x0 + 3 * k, y + k, name, o.colour.map(|v| v.max(90)), k);
        let bx = x0 + 6 * k + wname;
        for i in 0..bar {
            let a = o.opacity * i as f32 / (bar - 1) as f32;
            c.rect(bx + i, y + 2 * k, 1, 6 * k, std::array::from_fn(|b| (18.0 + (o.colour[b] as f32 - 18.0) * a) as u8));
        }
        c.text(bx + bar + 4 * k, y + k, scale, [220, 220, 220], k);
    }
}
