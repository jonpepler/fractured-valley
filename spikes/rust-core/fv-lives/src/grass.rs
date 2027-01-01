//! What grows on the ground, grouped as a grazing animal sees it: by 8 m tiles.
//!
//! A tile is read from the cells when it is in a life's sight and its last reading is
//! [`OLD`] ticks old, a few columns of it a tick, so nobody's looking costs nothing. Every [`EACH`]th column each
//! way is read: within 1 % of reading them all, at a fortieth of the cost
//! (store `wip/wo35/probes`).

use fv_body::units::CELL;
use fv_core::sim::Sim;
use fv_core::substance::{GRASS, SOIL, STONE};
use fv_core::world::World;

/// A tile's edge, cells (8 m).
pub const TILE: i64 = 8_000_000 / CELL;
/// Every how many columns one is read.
pub const EACH: i64 = 4;
/// How old a reading may get, ticks (an hour).
pub const OLD: u64 = 72_000;

/// A tile's reading.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Read {
    /// When, or none yet.
    pub at: Option<u64>,
    /// What an animal could crop on the whole tile, mg of dry matter.
    pub grass: i64,
    /// The column with the most, and the ground there (the top solid row).
    pub best: [i64; 3],
}

/// Every tile of the box, row by row, and those asked for and not read yet, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Grass { pub nx: i64, pub ny: i64, pub tiles: Vec<Read>, pub(crate) asked: std::collections::VecDeque<[i64; 2]>, pub(crate) half: Half }

/// Columns read a tick. (Ground nobody has been near is made from the seed when it is
/// first looked at, about a quarter of a millisecond for each 80 cm of it.)
const COLUMNS: i64 = 4;

/// A tile partly read: its next column, the ground at the last, the sum and the best so far.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Half { pub next: i64, pub near: i64, pub sum: i64, pub best: Option<(i64, [i64; 3])> }

/// The ground's top row in column (x, y): soil, stone or open water.
pub fn ground(w: &World, x: i64, y: i64) -> i64 {
    (0..w.nz as i64).rev().find(|&z| { let c = w.get(x as usize, y as usize, z as usize); c.open_water() || matches!(c.substance, SOIL | STONE) }).unwrap_or(0)
}

/// How deep open water stands in column (x, y), µm.
pub fn water(w: &World, x: i64, y: i64) -> i64 {
    let top = ground(w, x, y);
    (0..=top).rev().take_while(|&z| w.get(x as usize, y as usize, z as usize).open_water()).count() as i64 * CELL
}

/// The same as [`ground`], a column or so from one whose ground is at `near`: from there, not from the sky.
fn ground_by(w: &World, x: i64, y: i64, near: i64) -> i64 {
    let firm = |z: i64| { let c = w.get(x as usize, y as usize, z as usize); c.open_water() || matches!(c.substance, SOIL | STONE) };
    let mut z = near.clamp(0, w.nz as i64 - 1);
    if firm(z) { while z + 1 < w.nz as i64 && firm(z + 1) { z += 1 } } else { while z > 0 && !firm(z) { z -= 1 } }
    z
}

impl Grass {
    pub fn new(w: &World) -> Grass {
        let (nx, ny) = ((w.nx as i64 + TILE - 1) / TILE, (w.ny as i64 + TILE - 1) / TILE);
        Grass { nx, ny, tiles: vec![Read::default(); (nx * ny) as usize], ..Grass::default() }
    }
    pub fn ix(&self, t: [i64; 2]) -> usize { (t[1] * self.nx + t[0]) as usize }
    pub fn inside(&self, t: [i64; 2]) -> bool { t[0] >= 0 && t[1] >= 0 && t[0] < self.nx && t[1] < self.ny }

    /// Somebody sees tile `t`: read it, if its reading is old, when its turn comes.
    pub fn look(&mut self, now: u64, t: [i64; 2]) {
        if self.tiles[self.ix(t)].at.is_none_or(|a| a + OLD <= now) && !self.asked.contains(&t) { self.asked.push_back(t) }
    }

    /// One tick: a few columns of the tile whose turn it is, so that no tick reads much.
    pub fn step(&mut self, sim: &Sim) {
        let Some(&t) = self.asked.front() else { return };
        let (w, mut h) = (&sim.world, std::mem::take(&mut self.half));
        let (x0, y0) = (t[0] * TILE, t[1] * TILE);
        if h.next == 0 { h.near = ground(w, x0, y0) }
        let [cols, rows] = [(x0, w.nx), (y0, w.ny)].map(|(o, n)| ((o + TILE).min(n as i64) - o + EACH - 1) / EACH);
        for _ in 0..COLUMNS {
            // (There and back, so the next column is always close to the last.)
            let (r, k) = (h.next / cols, h.next % cols);
            let (x, y) = (x0 + EACH * if r % 2 == 0 { k } else { cols - 1 - k }, y0 + EACH * r);
            let g = ground_by(w, x, y, h.near);
            h.near = g;
            let here: i64 = (g - 2..g + 10).filter(|&z| z >= 0 && z < w.nz as i64).map(|z| (z, w.get(x as usize, y as usize, z as usize).substance)).filter(|c| c.1 == GRASS).map(|c| fv_body::graze::leaf(sim, [x, y, c.0])).sum();
            h.sum += here;
            if h.best.is_none_or(|b| here > b.0) { h.best = Some((here, [x, y, g])) }
            h.next += 1;
            if h.next == cols * rows {
                let i = self.ix(t);
                self.tiles[i] = Read { at: Some(w.tick), grass: h.sum * EACH * EACH / 1000, best: h.best.unwrap().1 };
                self.asked.pop_front();
                return;
            }
        }
        self.half = h;
    }
}
