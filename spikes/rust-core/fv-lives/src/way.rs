//! The next step of a walk, found by the body from what it sees and feels close by.
//!
//! Straight on while it can. Against a wall, a drop or deep water it looks over the
//! ground within [`REACH`] and goes to the spot there that is nearest its goal, by the
//! shortest way. It remembers nothing once the walk is over and never looks further,
//! so a long hedge can stop it: [`Way::Stuck`] after [`PATIENCE`] ticks no nearer. The
//! mind chooses where to go; nothing here does.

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
/// Near enough to have arrived, µm.
pub const NEAR: i64 = 300_000;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Walk {
    pub goal: [i64; 2],
    /// The way round an obstacle still to walk, last first.
    pub round: Vec<[i64; 2]>,
    /// The nearest it has been to the goal, µm, and when.
    pub nearest: (i64, u64),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Way { Arrived, Go([i64; 2]), Stuck }

pub fn far(a: [i64; 2], b: [i64; 2]) -> i64 {
    let d = [(a[0] - b[0]) as i128, (a[1] - b[1]) as i128];
    isqrt(d[0] * d[0] + d[1] * d[1]) as i64
}

/// Whether the body could go straight from `a` (on support row `z`) to `b`, and where that ends.
fn straight(b: &Body, w: &World, a: [i64; 2], to: [i64; 2], z: i64) -> Option<i64> {
    let Trace { z, stop, .. } = ground::trace(w, a, to, z, b.build.step_up / CELL, b.build.step_down / CELL, b.build.rows());
    if stop.is_some() { return None }
    // (Not into water over its belly.)
    let c = [to[0].div_euclid(CELL), to[1].div_euclid(CELL)];
    let deep = (b.build.leg / CELL).max(1);
    if (0..w.nz as i64).contains(&(z + deep)) && w.get(c[0] as usize, c[1] as usize, (z + deep) as usize).open_water() { return None }
    Some(z)
}

impl Walk {
    pub fn to(goal: [i64; 2], now: u64) -> Walk { Walk { goal, round: Vec::new(), nearest: (i64::MAX, now) } }

    /// Where to walk next, asked when the last leg ended.
    pub fn next(&mut self, b: &Body, w: &World, now: u64) -> Way {
        let at = [b.pos[0], b.pos[1]];
        let d = far(at, self.goal);
        if d <= NEAR { return Way::Arrived }
        if d + CELL < self.nearest.0 { self.nearest = (d, now) }
        if now > self.nearest.1 + PATIENCE { return Way::Stuck }
        let z = b.feet_cell()[2] - 1;
        if let Some(p) = self.round.pop() { if straight(b, w, at, p, z).is_some() { return Way::Go(p) } self.round.clear() }
        let leg = d.min(LEG);
        let p = [0, 1].map(|k| at[k] + ((self.goal[k] - at[k]) as i128 * leg as i128 / d as i128) as i64);
        if straight(b, w, at, p, z).is_some() { return Way::Go(p) }
        self.search(b, w, at, z);
        match self.round.pop() { Some(p) => Way::Go(p), None => Way::Stuck }
    }

    /// The shortest way over the ground close by to the spot nearest the goal.
    fn search(&mut self, b: &Body, w: &World, at: [i64; 2], z: i64) {
        let r = REACH / GRID;
        let side = (2 * r + 1) as usize;
        let spot = |i: i64, j: i64| [at[0] + i * GRID, at[1] + j * GRID];
        let ix = |i: i64, j: i64| ((j + r) * (2 * r + 1) + i + r) as usize;
        // (Breadth first, its neighbours in a fixed order: whole numbers, the same everywhere.)
        let mut from = vec![usize::MAX; side * side];
        let mut todo = std::collections::VecDeque::from([(0i64, 0i64, z)]);
        from[ix(0, 0)] = ix(0, 0);
        let mut best = (far(at, self.goal), ix(0, 0));
        while let Some((i, j, z)) = todo.pop_front() {
            let d = far(spot(i, j), self.goal);
            if d < best.0 { best = (d, ix(i, j)) }
            for (di, dj) in [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)] {
                let (a, c) = (i + di, j + dj);
                if a * a + c * c > r * r || from[ix(a, c)] != usize::MAX { continue }
                if let Some(z) = straight(b, w, spot(i, j), spot(a, c), z) { from[ix(a, c)] = ix(i, j); todo.push_back((a, c, z)) }
            }
        }
        self.round.clear();
        let mut k = best.1;
        while k != ix(0, 0) { self.round.push(spot(k as i64 % side as i64 - r, k as i64 / side as i64 - r)); k = from[k] }
    }
}
