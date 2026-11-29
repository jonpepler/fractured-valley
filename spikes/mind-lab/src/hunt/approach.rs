//! Round 2, stage 4 (9.1): **bounded approach planning**, HTN-style, as a procedure with a cost.
//!
//! The task "get to my spot unseen" has three methods, tried in order (a small hierarchical task
//! network, after D. Nau et al., "SHOP2", JAIR 20, 2003):
//! 1. **direct**: if the straight way crosses no cell the watchers would see (as this mind believes
//!    them), go straight;
//! 2. **around**: search a coarse grid of the mind's own map for the cheapest way, where a step in
//!    a watcher's believed view costs `EXPOSED` times an ordinary one, and go by its waypoints;
//! 3. **fall back**: if planning is out of reach (below), or finds nothing, go straight.
//!
//! **Only what the mind knows** goes in (`Belief`): where it believes each watcher is (the deer's
//! node's anchor: where it last saw it, or the meadow it was told of; a person's last sighting;
//! for an ambush it was warned of, the spots the warning gave), with that belief's uncertainty,
//! and the things it believes can block a view (its own landmark places whose expectations say
//! rock, windmill or oak, at its own anchors). Never the world's layout. The mind's model of sight
//! (a circle of `SIGHT`, blocked by such a thing on the line) is a belief every person holds,
//! hand-written, and it is the world's rule, so a right belief is a right plan.
//!
//! **Cost and reach** (9.10). A call's worst-case fuel is worked out before running from the size
//! of the problem: the cells in the search box and, per cell, the watchers and blockers to check
//! (`bound`). It is checked against the slow brain's ceiling under this mind's stress
//! (`habits::cost::ceiling`, the toolkit's own ceilings and cut): a stressed mind can't plan, and
//! falls back to going straight. The fuel actually used is counted.

use crate::people::world::{occludes, SIGHT};
use crate::habits::cost::{ceiling, Brain, Ceilings};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// The coarse grid's cell (cells of the world per side): the finest that fits under the mind's
/// ceiling is used (a rougher plan is cheaper), and none if even the roughest doesn't fit.
pub const CELLS: [i32; 2] = [4, 8];
/// The search box: the start and goal's bounding box, widened by this many cells each side: a
/// watcher's view (`SIGHT`) and a few cells more, so a way round a watcher beside the straight
/// way can lie inside it. (A first version padded 12, less than a view and its uncertainty, so
/// "round" was often impossible by construction: found tracing the betrayal, fixed before the
/// main comparison was run.)
pub const PAD: i32 = SIGHT + 4;
/// A coarse step in a watcher's believed view costs this many ordinary ones.
pub const EXPOSED: i64 = 12;
/// Fuel: a cell's exposure check costs 1 + per watcher (2 + one per blocker); expanding a cell
/// in the search costs `EXPAND`.
pub const EXPAND: i64 = 12;

/// What the mind believes, for planning.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Belief { pub watchers: Vec<(i32, i32, i32)>, pub blockers: Vec<(i32, i32)>,
    /// Round 2, stage 6: the world's size as the planner's mind holds it (`Geometry`).
    pub grid: (i32, i32) }

/// Which method gave the plan.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Method { Direct, Around, Refused, Failed }

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Planned { pub method: Method, pub route: Vec<(i32, i32)>, pub fuel: i64, pub bound: i64, pub ceiling: i64,
    /// Coarse steps of the route in a watcher's believed view; the grid used (0: none).
    pub exposed: u32, pub cell: i32 }

fn bbox(from: (i32, i32), to: (i32, i32), g: (i32, i32)) -> (i32, i32, i32, i32) {
    let (x0, x1) = (from.0.min(to.0) - PAD, from.0.max(to.0) + PAD);
    let (y0, y1) = (from.1.min(to.1) - PAD, from.1.max(to.1) + PAD);
    (x0.max(0), y0.max(0), x1.min(g.0 - 1), y1.min(g.1 - 1))
}
fn dims(b: (i32, i32, i32, i32), cell: i32) -> (i32, i32) { ((b.2 - b.0) / cell + 1, (b.3 - b.1) / cell + 1) }

/// The worst-case fuel of planning from `from` to `to` with this belief at a grid of `cell`
/// (before running).
pub fn bound(from: (i32, i32), to: (i32, i32), b: &Belief, cell: i32) -> i64 {
    let (w, h) = dims(bbox(from, to, b.grid), cell);
    let n = (w * h) as i64;
    let per = 1 + b.watchers.len() as i64 * (2 + b.blockers.len() as i64);
    n * per + n * EXPAND + direct_bound(from, to, b)
}
fn direct_bound(from: (i32, i32), to: (i32, i32), b: &Belief) -> i64 {
    let steps = (from.0 - to.0).abs().max((from.1 - to.1).abs()) as i64 / CELLS[0] as i64 + 2;
    steps * (1 + b.watchers.len() as i64 * (2 + b.blockers.len() as i64))
}

/// Would the mind believe a point is in some watcher's view? (Fuel charged to `fuel`.)
fn exposed(x: i32, y: i32, b: &Belief, fuel: &mut i64) -> bool {
    *fuel += 1;
    for &(wx, wy, tol) in &b.watchers {
        *fuel += 2;
        let r = SIGHT + tol + 1;
        if (x - wx) * (x - wx) + (y - wy) * (y - wy) > r * r { continue; }
        *fuel += b.blockers.len() as i64;
        if !b.blockers.iter().any(|&(tx, ty)| occludes(wx, wy, x, y, tx, ty)) { return true; }
    }
    false
}

/// Plan an approach from `from` to `to` (the mind's own spot), for a mind at `stress` whose
/// temperament cuts thought by `cut` (per mille at full stress).
pub fn plan(from: (i32, i32), to: (i32, i32), b: &Belief, stress: i32, cut: i32) -> Planned {
    let ceil = ceiling(&Ceilings::default(), Brain::Slow, stress, cut);
    let Some((cell, bd)) = CELLS.iter().map(|&c| (c, bound(from, to, b, c))).find(|x| x.1 <= ceil) else {
        return Planned { method: Method::Refused, route: vec![to], fuel: 0, bound: bound(from, to, b, CELLS[CELLS.len() - 1]), ceiling: ceil, exposed: 0, cell: 0 };
    };
    let mut fuel = 0i64;
    // Method 1: direct, if no point of the straight way (every `CELLS[0]` cells) is in view. The
    // goal itself doesn't count: arriving there is the point (hiding is the spot's job).
    let steps = (from.0 - to.0).abs().max((from.1 - to.1).abs()) / CELLS[0] + 1;
    let mut clear = true;
    for k in 0..steps {
        let x = from.0 + (to.0 - from.0) * k / steps;
        let y = from.1 + (to.1 - from.1) * k / steps;
        if exposed(x, y, b, &mut fuel) { clear = false; break; }
    }
    if clear { return Planned { method: Method::Direct, route: vec![to], fuel, bound: bd, ceiling: ceil, exposed: 0, cell }; }
    // Method 2: around. Dijkstra on the coarse grid of the box (cell centres), 8 neighbours.
    let bx = bbox(from, to, b.grid);
    let (w, h) = dims(bx, cell);
    let n = (w * h) as usize;
    let centre = |i: usize| -> (i32, i32) { ((bx.0 + (i as i32 % w) * cell + cell / 2).min(b.grid.0 - 1), (bx.1 + (i as i32 / w) * cell + cell / 2).min(b.grid.1 - 1)) };
    let cell_of = |x: i32, y: i32| -> usize { (((y - bx.1) / cell).clamp(0, h - 1) * w + ((x - bx.0) / cell).clamp(0, w - 1)) as usize };
    let mut exp = vec![false; n];
    for (i, e) in exp.iter_mut().enumerate() { let (x, y) = centre(i); *e = exposed(x, y, b, &mut fuel); }
    let (s, g) = (cell_of(from.0, from.1), cell_of(to.0, to.1));
    let mut dist = vec![i64::MAX; n];
    let mut prev = vec![usize::MAX; n];
    let mut heap = BinaryHeap::new();
    dist[s] = 0; heap.push(Reverse((0i64, s)));
    while let Some(Reverse((d, u))) = heap.pop() {
        if d > dist[u] { continue; }
        fuel += EXPAND;
        if u == g { break; }
        let (ux, uy) = ((u as i32) % w, (u as i32) / w);
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let (vx, vy) = (ux + dx, uy + dy);
            if vx < 0 || vy < 0 || vx >= w || vy >= h { continue; }
            let v = (vy * w + vx) as usize;
            let step = if dx != 0 && dy != 0 { 14 } else { 10 };
            // The goal's cell is never penalised (arriving is the point).
            let c = if exp[v] && v != g { step * EXPOSED } else { step };
            if d + c < dist[v] { dist[v] = d + c; prev[v] = u; heap.push(Reverse((d + c, v))); }
        }
    }
    if prev[g] == usize::MAX && g != s { return Planned { method: Method::Failed, route: vec![to], fuel, bound: bd, ceiling: ceil, exposed: 0, cell }; }
    let mut cells = vec![g];
    while *cells.last().unwrap() != s { let p = prev[*cells.last().unwrap()]; cells.push(p); }
    cells.reverse();
    let exposed_n = cells.iter().skip(1).filter(|&&c| exp[c] && c != g).count() as u32;
    // Waypoints: the cells' centres after the start, the goal itself last.
    let mut route: Vec<(i32, i32)> = cells.iter().skip(1).filter(|&&c| c != g).map(|&c| centre(c)).collect();
    route.push(to);
    Planned { method: Method::Around, route, fuel, bound: bd, ceiling: ceil, exposed: exposed_n, cell }
}

/// How many of the coarse points along a route (from `from`) the mind would believe exposed:
/// for measures of a route as walked (the same belief model).
pub fn exposure_of(from: (i32, i32), route: &[(i32, i32)], b: &Belief) -> u32 {
    let mut f = 0;
    let mut at = from;
    let mut n = 0;
    for &p in route {
        let steps = (at.0 - p.0).abs().max((at.1 - p.1).abs()) / CELLS[0] + 1;
        for k in 1..steps { let (x, y) = (at.0 + (p.0 - at.0) * k / steps, at.1 + (p.1 - at.1) * k / steps); if exposed(x, y, b, &mut f) { n += 1; } }
        at = p;
    }
    n
}
