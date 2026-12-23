//! A cube-sphere planet (decision 20.9, R10 option A): six flat faces of
//! N × N square cells, drawn on the sphere with the equiangular map.
//!
//! Orientation (R10 §2.1): the poles sit at two face centres, so the 8 cube
//! corners lie at latitude ±35.26°, longitudes 45° + 90°·k.
//! - Faces 0–3 are the equatorial faces centred on longitudes 0°, 90°, 180°
//!   and 270° (+x, +y, −x, −y). Their j runs north; i runs east on 0 and
//!   3, west on 1 and 2 (the planet spike's axes, see `FRAMES`).
//! - Face 4 is the north polar face (+z), face 5 the south (−z).
//!
//! Each face has a frame (normal n, axis u along i, axis v along j), u and v
//! each along a +axis as in the planet spike; not all are right-handed,
//! which the equiangular map doesn't mind. A cell (f, i, j) covers the angles
//! α ∈ [−π/4 + i·δ, −π/4 + (i+1)·δ) and β likewise for j, δ = (π/2)/N; its
//! point on the face plane is n + tan α·u + tan β·v.
//!
//! The planet frame: x towards latitude 0°, longitude 0°; y towards
//! longitude 90° E; z towards the north pole.

use std::f64::consts::FRAC_PI_4;

pub type V3 = [f64; 3];

pub const FACES: usize = 6;

/// Each face's (normal, u, v): the planet spike's convention (spikes/planet
/// src/cube.rs), so its files need no flipping. Cell (i, j) has i along u and
/// j along v, both toward +axis: x faces i +y, j +z; y faces i +x, j +z; z
/// faces i +x, j +y. On faces 0 and 3 that's i east, j north; on 1 and 2 i
/// runs west.
pub const FRAMES: [(V3, V3, V3); FACES] = [
    ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
    ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
    ([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
    ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
    ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ([0.0, 0.0, -1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
];

pub fn dot(a: V3, b: V3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn norm(a: V3) -> V3 { let l = dot(a, a).sqrt(); [a[0] / l, a[1] / l, a[2] / l] }
pub fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }

/// One cell: face, i (along u), j (along v).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Cell { pub face: u8, pub i: u32, pub j: u32 }

/// The four side directions of a cell: +i, −i, +j, −j.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Side { PlusI, MinusI, PlusJ, MinusJ }
pub const SIDES: [Side; 4] = [Side::PlusI, Side::MinusI, Side::PlusJ, Side::MinusJ];

/// The 8 cube corners as unit vectors.
pub fn corners() -> [V3; 8] {
    let s = 1.0 / 3f64.sqrt();
    let mut c = [[0.0; 3]; 8];
    for (k, v) in c.iter_mut().enumerate() {
        *v = [if k & 1 == 0 { s } else { -s }, if k & 2 == 0 { s } else { -s }, if k & 4 == 0 { s } else { -s }];
    }
    c
}

/// The geometry of a cube-sphere with N × N cells per face.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Grid { pub n: u32 }

impl Grid {
    pub fn new(n: u32) -> Grid { assert!(n >= 1); Grid { n } }
    pub fn cells(&self) -> usize { FACES * (self.n as usize).pow(2) }
    pub fn index(&self, c: Cell) -> usize { (c.face as usize * self.n as usize + c.j as usize) * self.n as usize + c.i as usize }
    pub fn cell(&self, index: usize) -> Cell {
        let n = self.n as usize;
        Cell { face: (index / (n * n)) as u8, i: (index % n) as u32, j: (index / n % n) as u32 }
    }
    /// The angle one cell spans along a face's centre line.
    pub fn delta(&self) -> f64 { std::f64::consts::FRAC_PI_2 / self.n as f64 }

    /// The equiangular coordinate (α or β) of a cell's centre.
    fn centre_angle(&self, k: u32) -> f64 { -FRAC_PI_4 + (k as f64 + 0.5) * self.delta() }
    /// The cell index holding angle a (clamped onto the face).
    fn index_of(&self, a: f64) -> u32 { (((a + FRAC_PI_4) / self.delta()).floor().max(0.0) as u32).min(self.n - 1) }

    /// The unit vector through a cell's centre.
    pub fn centre(&self, c: Cell) -> V3 { face_point(c.face, self.centre_angle(c.i), self.centre_angle(c.j)) }

    /// The cell a direction falls in (need not be unit length).
    pub fn cell_of(&self, v: V3) -> Cell {
        let f = face_of(v);
        let (a, b) = face_coords(f, v);
        Cell { face: f, i: self.index_of(a), j: self.index_of(b) }
    }

    /// The cell beside `c` on `side`, across a face edge if need be. Every
    /// cell has exactly four, corners included.
    pub fn neighbour(&self, c: Cell, side: Side) -> Cell {
        let last = self.n - 1;
        match side {
            Side::PlusI if c.i < last => return Cell { i: c.i + 1, ..c },
            Side::MinusI if c.i > 0 => return Cell { i: c.i - 1, ..c },
            Side::PlusJ if c.j < last => return Cell { j: c.j + 1, ..c },
            Side::MinusJ if c.j > 0 => return Cell { j: c.j - 1, ..c },
            _ => {}
        }
        // Across an edge. The point on the shared edge beside this cell's
        // centre is exact on both faces (the edge is one great circle and the
        // equiangular map divides it the same way from either side), and the
        // face across has its normal along the direction we step.
        let (_, u, v) = FRAMES[c.face as usize];
        let (a, b) = (self.centre_angle(c.i), self.centre_angle(c.j));
        let (edge, dir) = match side {
            Side::PlusI => (face_point_raw(c.face, FRAC_PI_4, b), u),
            Side::MinusI => (face_point_raw(c.face, -FRAC_PI_4, b), [-u[0], -u[1], -u[2]]),
            Side::PlusJ => (face_point_raw(c.face, a, FRAC_PI_4), v),
            Side::MinusJ => (face_point_raw(c.face, a, -FRAC_PI_4), [-v[0], -v[1], -v[2]]),
        };
        let g = face_with_normal(dir);
        let (a2, b2) = face_coords(g, edge);
        Cell { face: g, i: self.index_of(a2), j: self.index_of(b2) }
    }

    /// A cell's solid angle on the unit sphere (steradians; all 6N² sum to 4π).
    pub fn solid_angle(&self, c: Cell) -> f64 {
        let d = self.delta();
        let (a0, b0) = (-FRAC_PI_4 + c.i as f64 * d, -FRAC_PI_4 + c.j as f64 * d);
        let (x0, x1, y0, y1) = (a0.tan(), (a0 + d).tan(), b0.tan(), (b0 + d).tan());
        // The solid angle of the gnomonic rectangle [0,x]×[0,y] is
        // atan(xy / √(1+x²+y²)); combine the four corners.
        let w = |x: f64, y: f64| (x * y / (1.0 + x * x + y * y).sqrt()).atan();
        w(x1, y1) - w(x0, y1) - w(x1, y0) + w(x0, y0)
    }

    /// Is this one of the 3 cells that touch a cube corner on its face?
    pub fn is_corner_cell(&self, c: Cell) -> bool {
        let last = self.n - 1;
        (c.i == 0 || c.i == last) && (c.j == 0 || c.j == last)
    }
}

/// The face a direction falls on: its largest component.
pub fn face_of(v: V3) -> u8 {
    let (ax, ay, az) = (v[0].abs(), v[1].abs(), v[2].abs());
    if ax >= ay && ax >= az {
        if v[0] > 0.0 { 0 } else { 2 }
    } else if ay >= az {
        if v[1] > 0.0 { 1 } else { 3 }
    } else if v[2] > 0.0 { 4 } else { 5 }
}

fn face_with_normal(d: V3) -> u8 {
    FRAMES.iter().position(|(n, _, _)| dot(*n, d) > 0.5).expect("a face normal") as u8
}

/// A direction's equiangular coordinates (α, β) on face f.
pub fn face_coords(f: u8, v: V3) -> (f64, f64) {
    let (n, u, w) = FRAMES[f as usize];
    let d = dot(v, n);
    ((dot(v, u) / d).atan(), (dot(v, w) / d).atan())
}

fn face_point_raw(f: u8, a: f64, b: f64) -> V3 {
    let (n, u, v) = FRAMES[f as usize];
    let (ta, tb) = (a.tan(), b.tan());
    [n[0] + ta * u[0] + tb * v[0], n[1] + ta * u[1] + tb * v[1], n[2] + ta * u[2] + tb * v[2]]
}

/// The unit vector at equiangular coordinates (α, β) on face f.
pub fn face_point(f: u8, a: f64, b: f64) -> V3 { norm(face_point_raw(f, a, b)) }

/// Latitude and longitude (radians) of a unit vector.
pub fn lat_lon(v: V3) -> (f64, f64) { (v[2].clamp(-1.0, 1.0).asin(), v[1].atan2(v[0])) }

/// The unit vector at a latitude and longitude (radians).
pub fn from_lat_lon(lat: f64, lon: f64) -> V3 { [lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()] }

/// What a cell's ground is, for drawing.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Surface {
    Ocean = 0,
    Shallow = 1,
    SeaIce = 2,
    IceSheet = 3,
    Tundra = 4,
    Boreal = 5,
    Grass = 6,
    Forest = 7,
    Rainforest = 8,
    Savanna = 9,
    Desert = 10,
    Rock = 11,
    Snow = 12,
}

impl Surface {
    pub const ALL: [Surface; 13] = [
        Surface::Ocean, Surface::Shallow, Surface::SeaIce, Surface::IceSheet, Surface::Tundra, Surface::Boreal, Surface::Grass,
        Surface::Forest, Surface::Rainforest, Surface::Savanna, Surface::Desert, Surface::Rock, Surface::Snow,
    ];
    pub fn from_u8(x: u8) -> Surface { Surface::ALL.get(x as usize).copied().unwrap_or(Surface::Ocean) }
    pub fn is_water(self) -> bool { matches!(self, Surface::Ocean | Surface::Shallow | Surface::SeaIce) }
}

/// A planet's fields on the cube-sphere: what the planet spike (WO18c)
/// provides per climate cell, here per drawn cell. Index with [`Grid::index`].
#[derive(Clone, Debug)]
pub struct CubePlanet {
    pub grid: Grid,
    /// Ground height above sea level (m; negative under the sea).
    pub height: Vec<f32>,
    pub surface: Vec<Surface>,
    /// Surface air temperature (°C).
    pub temperature: Vec<f32>,
    /// Cloud cover, 0–1.
    pub cloud: Vec<f32>,
    /// Precipitation (mm/day), if known.
    pub precip: Option<Vec<f32>>,
    /// Light at night (0–1): towns and fires, if any.
    pub lights: Vec<f32>,
}

impl CubePlanet {
    pub fn new(grid: Grid) -> CubePlanet {
        let k = grid.cells();
        CubePlanet { grid, height: vec![0.0; k], surface: vec![Surface::Ocean; k], temperature: vec![0.0; k], cloud: vec![0.0; k], precip: None, lights: vec![0.0; k] }
    }
}

/// The `.fvcube` snapshot file: what the cube planet spike (WO18c) can write
/// so the globe draws its real fields. Little-endian:
///
/// | bytes | what |
/// |---|---|
/// | 4 | magic `FVCB` |
/// | 2 | version (1) |
/// | 2 | N, cells per face edge |
/// | 4 | day (f32, days since the start; the sun's place comes from it) |
/// | 4 | flags: bit 0 = precipitation present, bit 1 = lights present, bit 2 = downscaling columns present |
/// | 6N² × 2 | height, i16 metres above sea level |
/// | 6N² × 1 | surface, u8 ([`Surface`] code) |
/// | 6N² × 1 | temperature, i8 °C (clamped to −128..127) |
/// | 6N² × 1 | cloud, u8 (cover × 255) |
/// | 6N² × 2 | precipitation, u16 (0.01 mm/day), if flagged |
/// | 6N² × 1 | lights, u8 (× 255), if flagged |
/// | 6N² × 3 | downscaling, if bit 2: three arrays in turn, lapse rate u8 (0.1 K/km), lower-layer wind east i8 (m/s), lower-layer wind north i8 (m/s); read past, not used yet |
///
/// Every array is in [`Grid::index`] order: face 0–5, then j (rows, along
/// v), then i (along u). A run writes one file per saved day; the static
/// fields repeat (5 bytes a cell, ~0.5 MB a day at N = 128), which keeps
/// each file whole on its own.
pub mod file {
    use super::*;

    pub fn write(p: &CubePlanet, day: f32) -> Vec<u8> {
        let k = p.grid.cells();
        let mut b = Vec::with_capacity(16 + k * 8);
        b.extend_from_slice(b"FVCB");
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&(p.grid.n as u16).to_le_bytes());
        b.extend_from_slice(&day.to_le_bytes());
        b.extend_from_slice(&((p.precip.is_some() as u32) | 2).to_le_bytes());
        for h in &p.height { b.extend_from_slice(&(h.round().clamp(-32768.0, 32767.0) as i16).to_le_bytes()) }
        b.extend(p.surface.iter().map(|s| *s as u8));
        b.extend(p.temperature.iter().map(|t| t.round().clamp(-128.0, 127.0) as i8 as u8));
        b.extend(p.cloud.iter().map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
        if let Some(pr) = &p.precip { for x in pr { b.extend_from_slice(&((x * 100.0).round().clamp(0.0, 65535.0) as u16).to_le_bytes()) } }
        b.extend(p.lights.iter().map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
        b
    }

    /// Read a snapshot: the planet and its day.
    pub fn read(b: &[u8]) -> Result<(CubePlanet, f32), String> {
        if b.len() < 16 || &b[0..4] != b"FVCB" { return Err("not an .fvcube file".into()) }
        let version = u16::from_le_bytes([b[4], b[5]]);
        if version != 1 { return Err(format!("version {version} unknown")) }
        let n = u16::from_le_bytes([b[6], b[7]]) as u32;
        let day = f32::from_le_bytes(b[8..12].try_into().unwrap());
        let flags = u32::from_le_bytes(b[12..16].try_into().unwrap());
        let grid = Grid::new(n);
        let k = grid.cells();
        let want = 16 + k * 5 + if flags & 1 != 0 { 2 * k } else { 0 } + if flags & 2 != 0 { k } else { 0 } + if flags & 4 != 0 { 3 * k } else { 0 };
        if b.len() != want { return Err(format!("{} bytes, expected {want} for N = {n}", b.len())) }
        let mut p = CubePlanet::new(grid);
        let mut at = 16;
        p.height = (0..k).map(|i| i16::from_le_bytes([b[at + 2 * i], b[at + 2 * i + 1]]) as f32).collect();
        at += 2 * k;
        p.surface = b[at..at + k].iter().map(|x| Surface::from_u8(*x)).collect();
        at += k;
        p.temperature = b[at..at + k].iter().map(|x| *x as i8 as f32).collect();
        at += k;
        p.cloud = b[at..at + k].iter().map(|x| *x as f32 / 255.0).collect();
        at += k;
        if flags & 1 != 0 {
            p.precip = Some((0..k).map(|i| u16::from_le_bytes([b[at + 2 * i], b[at + 2 * i + 1]]) as f32 / 100.0).collect());
            at += 2 * k;
        }
        if flags & 2 != 0 { p.lights = b[at..at + k].iter().map(|x| *x as f32 / 255.0).collect() }
        Ok((p, day))
    }
}
