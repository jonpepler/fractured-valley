//! The next step of a walk, found by the body from what it sees and feels close by.
//!
//! Straight on while it can. Against a wall, a drop or deep water it looks over the
//! ground within [`REACH`], standing still while it does (half a second or so), and goes
//! to the spot there that is nearest its goal, by the shortest way. It remembers nothing
//! once the walk is over and never looks further, so a long hedge can stop it:
//! [`Way::Stuck`] after [`PATIENCE`] ticks no nearer. The mind chooses where to go;
//! nothing here does.

use fv_body::body::Body;
use fv_body::ground::{self, Trace};
use fv_body::units::{isqrt, CELL};
use fv_core::world::World;

/// How far it looks round an obstacle, µm.
pub const REACH: i64 = 4_000_000;
/// The grid it searches by, µm.
const GRID: i64 = 400_000;
/// A leg of a straight walk, µm.
const LEG: i64 = 2_000_000;
/// How long no nearer is stuck, ticks (30 s) \[U\].
pub const PATIENCE: u64 = 600;
/// Short straight lines over the ground it tries in a tick when it looks round, about: a
/// fixed count, so a tick never has a whole search in it (300 on open ground, more on broken).
const TRACES: u32 = 40;
/// Near enough to have arrived, µm.
pub const NEAR: i64 = 300_000;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Walk {
    pub goal: [i64; 2],
    /// The way round an obstacle still to walk, last first.
    pub round: Vec<[i64; 2]>,
    /// The nearest it has been to the goal, µm, and when.
    pub nearest: (i64, u64),
    /// Looking for a way round.
    pub search: Option<Search>,
}

/// A search for a way round, part done.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Search {
    /// Where it stands.
    pub at: [i64; 2],
    /// The spots it can get to, in the order found: across and along from there on the
    /// search's grid, the row stood on, and which of these it is reached from.
    pub spots: Vec<[i64; 4]>,
    /// The next of those to look on from.
    pub next: usize,
}

impl Search {
    /// One that [`Walk::next`] could have left.
    pub fn sound(&self, rows: i64) -> bool {
        let r = REACH / GRID;
        let n = self.spots.len();
        self.next < n && n as i64 <= (2 * r + 1).pow(2) && self.spots[0][..2] == [0, 0]
            && self.spots.iter().enumerate().all(|(k, p)| p[0].abs() <= r && p[1].abs() <= r && (-1..rows).contains(&p[2]) && (0..k.max(1) as i64).contains(&p[3]))
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Way { Arrived, Go([i64; 2]), Looking, Stuck }

pub fn far(a: [i64; 2], b: [i64; 2]) -> i64 {
    let d = [(a[0] - b[0]) as i128, (a[1] - b[1]) as i128];
    isqrt(d[0] * d[0] + d[1] * d[1]) as i64
}

/// Whether the body could go straight from `a` (on support row `z`) to `b`, and where that ends.
fn straight(b: &Body, w: &World, a: [i64; 2], to: [i64; 2], z: i64) -> Option<i64> {
    let Trace { z, stop, .. } = ground::trace(b, w, a, to, z, b.build.step_up / CELL, b.build.step_down / CELL, b.build.rows());
    if stop.is_some() { return None }
    // (Not into water over its belly.)
    let c = [to[0].div_euclid(CELL), to[1].div_euclid(CELL)];
    let deep = (b.build.leg / CELL).max(1);
    if (0..w.nz as i64).contains(&(z + deep)) && w.get(c[0] as usize, c[1] as usize, (z + deep) as usize).open_water() { return None }
    Some(z)
}

impl Walk {
    pub fn to(goal: [i64; 2], now: u64) -> Walk { Walk { goal, round: Vec::new(), nearest: (i64::MAX, now), search: None } }

    /// Where to walk next, asked when the last leg ended.
    pub fn next(&mut self, b: &Body, w: &World, now: u64) -> Way {
        let at = [b.pos[0], b.pos[1]];
        let d = far(at, self.goal);
        if d <= NEAR { return Way::Arrived }
        if d + CELL < self.nearest.0 { self.nearest = (d, now) }
        if now > self.nearest.1 + PATIENCE { return Way::Stuck }
        let z = b.feet_cell()[2] - 1;
        // (Moved by something else, it begins again.)
        if self.search.as_ref().is_some_and(|s| s.at != at) { self.search = None }
        if self.search.is_some() { return self.look_round(b, w) }
        if let Some(p) = self.round.pop() { if straight(b, w, at, p, z).is_some() { return Way::Go(p) } self.round.clear() }
        let leg = d.min(LEG);
        let p = [0, 1].map(|k| at[k] + ((self.goal[k] - at[k]) as i128 * leg as i128 / d as i128) as i64);
        if straight(b, w, at, p, z).is_some() { return Way::Go(p) }
        self.search = Some(Search { at, spots: vec![[0, 0, z, 0]], next: 0 });
        self.look_round(b, w)
    }

    fn look_round(&mut self, b: &Body, w: &World) -> Way {
        if !self.search(b, w) { return Way::Looking }
        match self.round.pop() { Some(p) => Way::Go(p), None => Way::Stuck }
    }

    /// The shortest way over the ground close by to the spot nearest the goal, [`TRACES`] a
    /// tick: whether it is done, and then [`Walk::round`] is that way.
    fn search(&mut self, b: &Body, w: &World) -> bool {
        let Some(s) = &mut self.search else { return true };
        let at = s.at;
        let r = REACH / GRID;
        let spot = |i: i64, j: i64| [at[0] + i * GRID, at[1] + j * GRID];
        let ix = |i: i64, j: i64| ((j + r) * (2 * r + 1) + i + r) as usize;
        let mut been = [false; ((2 * REACH / GRID + 1) * (2 * REACH / GRID + 1)) as usize];
        for p in &s.spots { been[ix(p[0], p[1])] = true }
        // (Breadth first, its neighbours in a fixed order: whole numbers, the same everywhere.)
        let mut traced = 0;
        while s.next < s.spots.len() {
            if traced >= TRACES { return false }
            let [i, j, z, _] = s.spots[s.next];
            for (di, dj) in [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)] {
                let (a, c) = (i + di, j + dj);
                if a * a + c * c > r * r || been[ix(a, c)] { continue }
                traced += 1;
                if let Some(z) = straight(b, w, spot(i, j), spot(a, c), z) { been[ix(a, c)] = true; s.spots.push([a, c, z, s.next as i64]) }
            }
            s.next += 1;
        }
        // (The first of the nearest.)
        let mut k = (0..s.spots.len()).min_by_key(|&k| far(spot(s.spots[k][0], s.spots[k][1]), self.goal)).unwrap_or(0);
        self.round.clear();
        while k != 0 { self.round.push(spot(s.spots[k][0], s.spots[k][1])); k = s.spots[k][3] as usize }
        self.search = None;
        true
    }
}
