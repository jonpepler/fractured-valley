//! A living body takes up air: the cells it stands, sits, lies or
//! flies in have so much less room for gas ([`Cell::filled`]), and the air
//! that was there goes to the open space beside it, with its heat, and comes
//! back when the body leaves.
//!
//! It is switched off unless asked for ([`crate::Bodies::airs`]).
//!
//! ## How much, and where
//!
//! A body's volume is its mass at water's density (a person just floats)
//! \[U: one figure for all, a deer and a bird too\]. It lies along a few
//! stretches in the upright plane through its heading ([`Part`]): a person
//! standing is one column from the soles to the crown; sitting, a trunk and
//! the legs out ahead; lying, a line on the ground; a four-footed animal a
//! trunk at the height of its hips, two pairs of legs and a neck. Each
//! stretch's volume is spread over the cells its middle line runs through,
//! by how much of each cell's height it covers, in sixteenths of a cell,
//! never more than [`FILLED_MOST`].
//!
//! What that leaves out: the breadth of the body. A person is some four cells
//! broad and deep, and only the one column in the middle is counted, so of a
//! man's 65 L some 15 are taken up, the rest as if he weren't there. A bird
//! fills the least there is, one sixteenth (62 mL for a tit's 18). Arms and
//! what the hands hold aren't placed. What of a deer reaches into a wall or
//! a trunk takes nothing there. Water isn't pushed out, only the air over it.
//!
//! ## The air
//!
//! Once a tick, after all have moved ([`settle`]), what the bodies fill is
//! worked out afresh and set against what the cells say is filled. Cells
//! that touch, filled before or now, make one group (and one that is
//! coming within [`LINK`] of one that has been left, with nothing between:
//! a runner). In each:
//!
//! 1. the air of the cells come into goes into the cells left, by the room
//!    they get back;
//! 2. if the body takes up more than it did, the rest goes out into the open
//!    cells round it, the nearest first, by their room, so that all of them
//!    and what is left in the body's own come to one density; if less, those
//!    cells give the air back the same way. In a closed room that is exactly
//!    undone when the body leaves.
//!
//! Every parcel carries its gases, their heat and its vapour's latent heat,
//! to the µg and the µJ, at the temperature it had: nothing is booked, as
//! nothing comes or goes. Work done on the air by squeezing it isn't counted
//! (nor is it anywhere in the engine: its air is at constant pressure).
//!
//! Should a cell a body fills come to hold far too much air all the same (no
//! wind takes it away: a piece settling beside somebody once put 16 times too
//! much there), one with over [`THICK`] times the open air's density, and that much more
//! than the cells round it, shares it with them ([`relieve`]).
//!
//! ## Nothing is remembered
//!
//! What is filled is in the cells ([`World::fill`]), and what should be comes
//! from the bodies as they are, so a world loaded in the middle of a stride
//! goes on the same, and a body that dies, or is taken off the list, leaves no
//! ghost: what no body fills is cleared, and its air comes back.
//!
//! Known gaps (29 Dec 2026): only cells of the fine grid. Where
//! the levels hold the air in 40 cm cells a body takes up none, and one whose
//! brick goes coarse stops taking up any (its air was pushed out, so some
//! flows back in). A world saved with bodies and loaded without a [`Bodies`]
//! to step keeps its cells filled till one is stepped. A hare flat out goes
//! further in a tick than [`LINK`]: its air goes out on one side and comes in on
//! the other, not across.
//!
//! [`Cell::filled`]: fv_core::cell::Cell::filled
//! [`Bodies`]: crate::Bodies

use crate::body::*;
use crate::units::*;
use crate::wild::Posture;
use crate::{heat_route, joint, rest, Route};
use fv_core::cell::{FILLED_MOST, FILLED_PARTS};
use fv_core::sim::Sim;
use fv_core::substance::{Gas, CELL_VOLUME_ML, GASES, GAS_SPECIFIC_HEAT, LATENT_HEAT_VAPOUR};
use fv_core::units::{div_i128, Mass};
use fv_core::world::World;

/// How far apart the cells a body came into and those it left may be to be
/// one move, µm: a person runs up to 0.4 m in a tick.
pub const LINK: i64 = 500_000;
/// The air goes to (or comes from) the open cells round a body, ring by
/// ring, until they have this many times the room it moves, or this many
/// rings.
const PLENTY: i64 = 4;
const RINGS: usize = 8;
/// A body that takes up more or less than it did by no more than this part of
/// what moves (a tuft of grass in its way) sends it all to the cells it left.
const NEAR: i64 = 64;

/// How many times too dense the air in a filled cell may be before it goes on
/// (as dense as a settling piece may leave an open cell: `fv_core::bodies`).
const THICK: i128 = 2;

/// No stretch of a body is longer than this, µm (nor is any body: `save`). A
/// damaged save's may say so: no more of it than this is looked at.
const LONGEST: i64 = 5_000_000;

/// One stretch of a body: its lower side from `a` to `b` (µm), `thick` µm
/// high, with `share` ‰ of its volume.
#[derive(Copy, Clone, Debug, Default)]
struct Part { a: [i64; 3], b: [i64; 3], thick: i64, share: i64 }

/// The stretches a body lies along (module docs). Lengths on the reference
/// person as `rest` and `die` have them.
fn parts(b: &Body) -> [Part; 4] {
    let h = b.build.height;
    // A point `ahead` along its heading and `up` from its soles.
    let at = |ahead: i64, up: i64| [b.pos[0] + b.facing[0] * ahead / 1000, b.pos[1] + b.facing[1] * ahead / 1000, b.pos[2] + up];
    let part = |a: [i64; 3], b: [i64; 3], thick: i64, share: i64| Part { a, b, thick: thick.clamp(1, LONGEST), share };
    let mut out = [Part::default(); 4];
    let column = |high: i64| part(at(0, 0), at(0, 0), high, 1000);
    // How thick a person lying is (`die::lying_size`).
    let deep = b.build.sized(200_000);
    match (&b.build.plan, &b.mode) {
        // Coming down, or down: along its bones, by Winter's segment masses
        // (`rest`; the arms' with the trunk).
        (_, Mode::Collapse(c)) => {
            use crate::collapse::{ANKLE, CHEST, HEAD, HIP, KNEE};
            let low = |i: usize| [c.at[i][0], c.at[i][1], c.at[i][2] - deep / 2];
            for (k, (i, j, share)) in [(ANKLE, KNEE, 122), (KNEE, HIP, 200), (HIP, CHEST, 597), (CHEST, HEAD, 81)].into_iter().enumerate() { out[k] = part(low(i), low(j), deep, share) }
        }
        // Over a shoulder.
        (_, Mode::Joint(j)) if joint::carried(b) => {
            let end = |s: i64| [j.anchor[0] + b.facing[0] * s * h / 5_000, j.anchor[1] + b.facing[1] * s * h / 5_000, j.anchor[2]];
            out[0] = part(end(-1), end(1), deep, 1000);
        }
        (Plan::Biped, Mode::Lie { .. }) => out[0] = part(at(-h / 2, 0), at(h / 2, 0), deep, 1000),
        (Plan::Biped, Mode::Rest(r)) if r.settled() => {
            let sunk = rest::sunk(b);
            let s = |v: i64| b.build.scaled(v);
            match r.posture {
                Posture::Lie => out[0] = part(at(s(-950_000), -sunk), at(s(850_000), -sunk), deep, 1000),
                // The legs are 322 ‰ (`rest`).
                Posture::Sit => {
                    out[0] = part(at(s(-150_000), -sunk), at(s(-150_000), -sunk), h - b.build.leg, 678);
                    out[1] = part(at(0, -sunk), at(s(850_000), -sunk), deep / 2, 322);
                }
                // The shins and feet 122 ‰.
                Posture::Kneel => {
                    out[0] = part(at(0, -sunk), at(0, -sunk), h - b.build.leg / 2, 878);
                    out[1] = part(at(s(-350_000), -sunk), at(s(-100_000), -sunk), deep / 2, 122);
                }
                _ => out[0] = column(h - r.low),
            }
        }
        (Plan::Biped, Mode::Rest(r)) => out[0] = column((h - r.low).max(deep)),
        (Plan::Biped, _) => out[0] = column(h),
        // (`die::lying_parts`: the trunk three half-widths deep; the shares.)
        (Plan::Quadruped(q), m) => {
            let (half, deep) = (q.body / 2, 3 * q.half_width);
            let neck = (h - b.build.leg).max(q.body / 4);
            let lying = matches!(m, Mode::Lie { .. }) || matches!(m, Mode::Posture(p) if p.posture.lying());
            if lying {
                let curled = matches!(m, Mode::Posture(p) if p.posture == Posture::Curled);
                out[0] = part(at(-half, 0), at(half, 0), deep, if curled { 1000 } else { 870 });
                if !curled { out[1] = part(at(half + neck / 2, 0), at(half + neck / 2, 0), neck, 130) }
            } else {
                let belly = (b.build.leg - deep / 2).max(0);
                let grazes = matches!(m, Mode::Posture(p) if p.posture == Posture::Graze);
                out[0] = part(at(-half, belly), at(half, belly), deep, 620);
                out[1] = part(at(-half, 0), at(-half, 0), belly, 140);
                out[2] = part(at(half, 0), at(half, 0), belly, 110);
                let head = at(half + neck / 2, if grazes { 0 } else { b.build.leg });
                out[3] = part(head, head, if grazes { b.build.leg } else { neck }, 130);
            }
        }
        (Plan::Bird(_), _) => out[0] = column(1),
    }
    out
}

/// A cell of the box as one number, in order by x, then y, then z: a column's
/// cells come one after another.
fn key(at: [i64; 3]) -> u64 { (at[0] as u64) << 42 | (at[1] as u64) << 21 | at[2] as u64 }
fn cell(key: u64) -> [usize; 3] { [(key >> 42) as usize, (key >> 21 & 0x1f_ffff) as usize, (key & 0x1f_ffff) as usize] }
/// The cell one over from `k` by `by`, if it is in the box.
fn over(w: &World, k: u64, by: [i64; 3]) -> Option<u64> {
    let c = cell(k);
    let q: [i64; 3] = std::array::from_fn(|a| c[a] as i64 + by[a]);
    w.inside(q[0], q[1], q[2]).then(|| key(q))
}

/// Adds the cells of the box a body takes up and how much of each, mL,
/// whatever is in them; a cell can come more than once.
fn takes(b: &Body, w: &World, out: &mut Vec<(u64, i64)>) {
    let least = (CELL_VOLUME_ML + FILLED_PARTS - 1) / FILLED_PARTS;
    // (The least there is goes to a bird only.)
    let least = if b.build.wing().is_some() { least } else { 0 };
    // 1 g a mL.
    let ml = (b.mass() / 1_000_000).max(least);
    for p in parts(b) {
        if p.share == 0 { continue }
        let from = out.len();
        // (How much height it covers in all its cells, µm.)
        let mut all = 0;
        let d: [i64; 3] = std::array::from_fn(|k| p.b[k] - p.a[k]);
        let long = d.iter().map(|v| v.abs()).max().unwrap_or(0);
        // (Half a cell at a time.)
        let n = if long == 0 { 0 } else { long.min(LONGEST) * 2 / CELL + 1 };
        for s in 0..=n {
            let q: [i64; 3] = std::array::from_fn(|k| p.a[k] + if n == 0 { 0 } else { d[k] * s / n });
            let (x, y, top) = (q[0].div_euclid(CELL), q[1].div_euclid(CELL), q[2] + p.thick);
            for z in q[2].div_euclid(CELL)..=(top - 1).div_euclid(CELL) {
                // (How much of the cell's height it covers there, µm.)
                let high = top.min((z + 1) * CELL) - q[2].max(z * CELL);
                if !w.inside(x, y, z) { continue }
                let k = key([x, y, z]);
                // (A line's cells may come up again a step on; a column's don't.)
                match if n == 0 { None } else { out[from..].iter_mut().find(|c| c.0 == k) } {
                    Some(c) => { all += (high - c.1).max(0); c.1 = c.1.max(high) }
                    None => { all += high; out.push((k, high)) }
                }
            }
        }
        for c in &mut out[from..] {
            // No more than the part of the cell it reaches up through.
            let most = (CELL_VOLUME_ML * c.1 / CELL).max(least);
            c.1 = (ml as i128 * (p.share * c.1) as i128 / (1000 * all) as i128) as i64;
            c.1 = c.1.min(most);
        }
    }
}

/// `ml` of a cell in sixteenths, to the nearest.
fn sixteenths(ml: i64) -> u8 { ((ml * FILLED_PARTS + CELL_VOLUME_ML / 2) / CELL_VOLUME_ML).clamp(0, FILLED_MOST as i64) as u8 }

/// Some air on its way: its gases and their warmth (without the vapour's
/// latent heat, which goes with the vapour).
#[derive(Copy, Clone, Debug, Default)]
struct Parcel { gas: [i64; GASES], warm: i128 }

fn latent(vapour: i64) -> i64 { (Mass(vapour) * LATENT_HEAT_VAPOUR).0 }
fn capacity(gas: &[i64; GASES]) -> i128 { gas.iter().zip(GAS_SPECIFIC_HEAT).map(|(m, c)| *m as i128 * c.0 as i128).sum() }

/// `num / den` (0 to 1) in parts of 2²⁴: a cell's gases are shared out with
/// one division, each to some 0.1 µg, and what is left is what wasn't taken.
fn share(num: i128, den: i128) -> i64 {
    // (To 38 bits, so that all of it is in 64.)
    let s = (128 - den.leading_zeros()).saturating_sub(38);
    (((num >> s) as i64) << 24) / (den >> s) as i64
}
/// Such a share of `m` µg.
fn portion(m: i64, share: i64) -> i64 { if m == 0 { 0 } else { (m as i128 * share as i128 >> 24) as i64 } }

/// Takes `num / den` of cell `i`'s air into `p`, at the temperature it has.
fn take(sim: &mut Sim, i: usize, num: i128, den: i128, p: &mut Parcel) {
    if num <= 0 || den <= 0 { return }
    let f = share(num.min(den), den);
    let c = &mut sim.world.cells[i];
    let had: [i64; GASES] = std::array::from_fn(|k| c.gas[k].0);
    let all = capacity(&had);
    if all <= 0 { return }
    sim.world.sleep.touch(i / fv_core::world::BRICK_CELLS);
    let out = had.map(|m| portion(m, f));
    let warm = div_i128((c.energy.0 - latent(had[Gas::Vapour as usize])) as i128 * capacity(&out), all) as i64;
    for k in 0..GASES { c.gas[k].0 -= out[k]; p.gas[k] += out[k] }
    c.energy.0 -= warm + latent(out[Gas::Vapour as usize]);
    p.warm += warm as i128;
}

/// Shares `p` out over `to` (cells, and what each counts for, over 0 in all),
/// to the last µg and µJ.
fn give(sim: &mut Sim, mut p: Parcel, to: &[(usize, i128)]) {
    let mut left: i128 = to.iter().map(|t| t.1).sum();
    for &(i, by) in to {
        if left <= 0 { break }
        let f = share(by, left);
        left -= by;
        let gas = p.gas.map(|m| portion(m, f));
        let (all, some) = (capacity(&p.gas), capacity(&gas));
        let warm = if left == 0 { p.warm } else if all > 0 { div_i128(p.warm * some, all) } else { 0 };
        sim.world.sleep.touch(i / fv_core::world::BRICK_CELLS);
        let c = &mut sim.world.cells[i];
        for k in 0..GASES { c.gas[k].0 += gas[k]; p.gas[k] -= gas[k] }
        c.energy.0 += warm as i64 + latent(gas[Gas::Vapour as usize]);
        p.warm -= warm;
    }
    debug_assert_eq!((p.gas, p.warm), ([0; GASES], 0), "all of it given");
}

/// A cell that is filled or is to be, and its index if air moves through it.
#[derive(Copy, Clone, Debug)]
struct Place { at: u64, was: u8, will: u8, i: Option<usize> }

/// Whether air moves through cell `at` of the fine grid, and its index.
fn airy(sim: &Sim, at: u64) -> Option<usize> {
    let Some(Route::Cell(i)) = heat_route(sim, cell(at).map(|v| v as i64)) else { return None };
    fv_core::transport::airy(&sim.world.cells[i], &sim.world.subs).then_some(i)
}

/// Whether there is a way through open cells from `a` straight to `b`.
fn way(sim: &Sim, a: u64, b: u64) -> bool {
    let (mut at, to) = (cell(a).map(|v| v as i64), cell(b).map(|v| v as i64));
    while at != to {
        let k = (0..3).max_by_key(|&k| ((to[k] - at[k]).abs(), k)).unwrap();
        at[k] += (to[k] - at[k]).signum();
        if airy(sim, key(at)).is_none() { return false }
    }
    true
}

const FACES: [[i64; 3]; 6] = [[0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0], [0, -1, 0], [0, 1, 0]];

/// Brings what the cells say is filled in step with `list`'s bodies, and
/// moves the air (module docs). Nothing to do for a world without any.
pub(crate) fn settle(list: &[Body], sim: &mut Sim) {
    if list.is_empty() && sim.world.none_filled() { return }
    crate::fresh_cells(sim);
    // What the bodies fill now, cell by cell.
    // (Each body's in order, then the bodies by their first cell: nearly all
    // of it is in order then, and the last sort only has to look.)
    let mut each: Vec<(u64, i64)> = Vec::with_capacity(list.len() * 20);
    let mut from: Vec<(u64, usize, usize)> = Vec::with_capacity(list.len());
    for b in list {
        let k = each.len();
        takes(b, &sim.world, &mut each);
        each[k..].sort_unstable();
        if let Some(c) = each.get(k) { from.push((c.0, k, each.len())) }
    }
    from.sort_unstable();
    let mut now: Vec<(u64, i64)> = Vec::with_capacity(each.len());
    for (_, a, b) in from { now.extend_from_slice(&each[a..b]) }
    now.sort();
    now.dedup_by(|c, into| c.0 == into.0 && { into.1 += c.1; true });
    let mut thick = Vec::new();
    let will: Vec<(u64, u8, usize)> = now.into_iter().filter_map(|(at, ml)| {
        let n = sixteenths(ml);
        if n == 0 { return None }
        let i = airy(sim, at)?;
        if sim.world.cells[i].filled > 0 && is_thick(sim, i) { thick.push((at, i)) }
        Some((at, n, i))
    }).collect();
    for (at, i) in thick { relieve(sim, at, i) }
    let was: Vec<(u64, u8)> = sim.world.filled().iter().map(|&(c, n)| (key(c.map(|v| v as i64)), n)).collect();
    if will.iter().map(|c| (c.0, c.1)).eq(was.iter().copied()) { return }
    // Both, in one list (each is in order).
    let mut all: Vec<Place> = Vec::with_capacity(will.len() + was.len());
    let (mut i, mut j) = (0, 0);
    while i < will.len() || j < was.len() {
        let o = match (will.get(i), was.get(j)) { (Some(a), Some(b)) => a.0.cmp(&b.0), (Some(_), None) => std::cmp::Ordering::Less, _ => std::cmp::Ordering::Greater };
        let (a, b) = (o.is_le(), o.is_ge());
        let at = if a { will[i].0 } else { was[j].0 };
        all.push(Place { at, i: if a { Some(will[i].2) } else { airy(sim, at) }, will: if a { will[i].1 } else { 0 }, was: if b { was[j].1 } else { 0 } });
        i += a as usize;
        j += b as usize;
    }
    for g in groups(sim, &all) { shift(sim, &g) }
}

/// Whether cell `i`'s air is over [`THICK`] times as dense as the open air.
fn is_thick(sim: &Sim, i: usize) -> bool {
    let (c, w) = (&sim.world.cells[i], &sim.world);
    c.gas_mass().0 as i128 * CELL_VOLUME_ML as i128 > THICK * w.outside_air.gas_mass().0 as i128 * c.gas_volume_ml(&w.subs).max(1) as i128
}

/// Such a cell, `at`, shares its air with the open cells round it, till all are as dense; not if they are about as
/// dense as it is (a small closed room).
fn relieve(sim: &mut Sim, at: u64, i: usize) {
    let held = |sim: &Sim, i: usize| sim.world.cells[i].gas_mass().0 as i128;
    let (mass, room) = (held(sim, i), sim.world.cells[i].gas_volume_ml(&sim.world.subs).max(1) as i128);
    // (The room its air would have in the open.)
    let open = mass * CELL_VOLUME_ML as i128 / (sim.world.outside_air.gas_mass().0 as i128).max(1);
    let round = beside(sim, &[Place { at, was: 0, will: 0, i: Some(i) }], (open.min(i64::MAX as i128 / 8) as i64) * PLENTY);
    let (rooms, had) = round.iter().fold((0, 0), |(r, m), c| (r + c.1, m + held(sim, c.0)));
    let share = (mass + had) * room / (room + rooms);
    if rooms == 0 || mass <= THICK * share { return }
    let mut p = Parcel::default();
    take(sim, i, mass - share, mass, &mut p);
    give(sim, p, &round);
}

/// Cells of one column, one on another: `all[from..to]`, `lo` to `hi`.
struct Run { from: usize, to: usize, lo: [i64; 3], hi: i64 }

/// The places that touch, each group in order of its columns, those with
/// nothing to change left out; and one that takes up more than it did joined
/// to one that does less, within [`LINK`] and in the open.
fn groups(sim: &Sim, all: &[Place]) -> Vec<Vec<Place>> {
    // A column's cells come one after another, so they are looked at as one.
    let mut runs: Vec<Run> = Vec::with_capacity(all.len() / 8 + 1);
    for (k, p) in all.iter().enumerate() {
        match runs.last_mut() {
            // (The key's low part is the height.)
            Some(r) if p.at == all[k - 1].at + 1 => { r.to = k + 1; r.hi += 1 }
            _ => { let lo = cell(p.at).map(|v| v as i64); runs.push(Run { from: k, to: k + 1, lo, hi: lo[2] }) }
        }
    }
    let changes = |r: &Run| all[r.from..r.to].iter().any(|p| p.was != p.will);
    let mut seen = vec![false; runs.len()];
    let mut out: Vec<Vec<usize>> = Vec::new();
    for k in 0..runs.len() {
        if seen[k] || !changes(&runs[k]) { continue }
        seen[k] = true;
        let mut g = vec![k];
        let mut at = 0;
        while at < g.len() {
            let r = &runs[g[at]];
            for d in [[-1, 0], [1, 0], [0, -1], [0, 1]] {
                let c = [r.lo[0] + d[0], r.lo[1] + d[1]];
                let first = runs.partition_point(|q| [q.lo[0], q.lo[1]] < c || [q.lo[0], q.lo[1]] == c && q.hi < r.lo[2]);
                for n in first..runs.len() {
                    if [runs[n].lo[0], runs[n].lo[1]] != c || runs[n].lo[2] > r.hi { break }
                    if !seen[n] { seen[n] = true; g.push(n) }
                }
            }
            at += 1;
        }
        g.sort_unstable();
        out.push(g);
    }
    // Those that take up more than they did, or less, with the box round each,
    // by its low x: only those near along it are looked at.
    struct Odd { group: usize, more: i64, lo: [i64; 3], hi: [i64; 3] }
    let mut odd: Vec<Odd> = Vec::new();
    for (group, g) in out.iter().enumerate() {
        let more = g.iter().flat_map(|&r| &all[runs[r].from..runs[r].to]).map(|p| p.will as i64 - p.was as i64).sum::<i64>();
        if more == 0 { continue }
        let (mut lo, mut hi) = ([i64::MAX; 3], [0; 3]);
        for r in g.iter().map(|&r| &runs[r]) {
            for a in 0..3 { lo[a] = lo[a].min(r.lo[a]) }
            hi = [hi[0].max(r.lo[0]), hi[1].max(r.lo[1]), hi[2].max(r.hi)];
        }
        odd.push(Odd { group, more, lo, hi });
    }
    odd.sort_by_key(|o| (o.lo, o.group));
    // (Only bodies fill more, so there are few of those, however many cells a damaged save says are filled.)
    let less: Vec<usize> = (0..odd.len()).filter(|&k| odd[k].more < 0).collect();
    let far = cells_floor(LINK);
    // Each joins the first it is linked to.
    let mut into: Vec<usize> = (0..odd.len()).collect();
    fn root(into: &[usize], mut k: usize) -> usize { while into[k] != k { k = into[k] } k }
    let widest = odd.iter().map(|o| o.hi[0] - o.lo[0]).max().unwrap_or(0);
    for i in (0..odd.len()).filter(|&k| odd[k].more > 0) { for &j in &less[less.partition_point(|&j| odd[j].lo[0] + widest + far < odd[i].lo[0])..] {
        let (a, b) = (&odd[i], &odd[j]);
        if b.lo[0] > a.hi[0] + far { break }
        if (0..3).any(|k| a.lo[k] - b.hi[k] > far || b.lo[k] - a.hi[k] > far) { continue }
        // The two cells nearest each other, the lowest of them.
        let mut near = (i64::MAX, 0, 0);
        for p in out[a.group].iter().map(|&r| &runs[r]) { for q in out[b.group].iter().map(|&r| &runs[r]) {
            let up = (p.lo[2] - q.hi).max(q.lo[2] - p.hi).max(0);
            let d = (p.lo[0] - q.lo[0]).pow(2) + (p.lo[1] - q.lo[1]).pow(2) + up * up;
            if d < near.0 {
                let z = p.lo[2].max(q.lo[2]);
                near = (d, key([p.lo[0], p.lo[1], z.min(p.hi)]), key([q.lo[0], q.lo[1], z.min(q.hi)]));
            }
        } }
        if near.0 > far * far || !way(sim, near.1, near.2) { continue }
        let (x, y) = (root(&into, i), root(&into, j));
        into[x.max(y)] = x.min(y);
    } }
    for k in (0..odd.len()).rev() {
        let r = root(&into, k);
        if r != k { let g = std::mem::take(&mut out[odd[k].group]); out[odd[r].group].extend(g) }
    }
    out.retain(|g| !g.is_empty());
    out.into_iter().map(|g| g.into_iter().flat_map(|r| all[runs[r].from..runs[r].to].iter().copied()).collect()).collect()
}

/// Moves the air of one group (module docs), and says in its cells what is
/// filled now.
fn shift(sim: &mut Sim, g: &[Place]) {
    // The cells come into and those left: which, the room they had and have,
    // and how much of it goes or comes back.
    let (mut into, mut left): (Vec<Moves>, Vec<Moves>) = (Vec::new(), Vec::new());
    for p in g.iter().filter(|p| p.was != p.will) {
        let i = p.i;
        let room = |sim: &Sim, i: usize| sim.world.cells[i].gas_volume_ml(&sim.world.subs);
        let had = i.map_or(0, |i| room(sim, i));
        sim.world.fill(cell(p.at), p.will);
        // (Solid since, or its brick coarse: nothing to move.)
        let Some(i) = i else { continue };
        let has = room(sim, i);
        if has < had { into.push(Moves { i, had, has, by: had - has }) }
        if has > had { left.push(Moves { i, had, has, by: has - had }) }
    }
    let out: i64 = into.iter().map(|c| c.by).sum();
    let back: i64 = left.iter().map(|c| c.by).sum();
    let even = (out - back).abs() * NEAR <= out.max(back);
    // What goes from the cells come into to those left, of `out`.
    let over = if even { if back > 0 { out } else { 0 } } else { out.min(back) };
    if over > 0 {
        let mut p = Parcel::default();
        for c in &into { take(sim, c.i, c.by as i128 * over as i128, c.had as i128 * out as i128, &mut p) }
        give(sim, p, &left.iter().map(|c| (c.i, c.by as i128)).collect::<Vec<_>>());
    }
    if even { return }
    let round = beside(sim, g, (out - back).abs() * PLENTY);
    let room: i128 = round.iter().map(|c| c.1).sum();
    if room == 0 { return }
    // The air now in a cell that changed, as the room it had where it came
    // from, times `of`; and so the density all come to together, over what
    // they had: `(air + room) / (has + room)`.
    let (cells, of) = if out > back { (&into, out as i128) } else { (&left, back as i128) };
    let held = |c: &Moves| if out > back { c.had as i128 * of - c.by as i128 * over as i128 } else { c.had as i128 * of + c.by as i128 * over as i128 };
    let air = cells.iter().map(held).sum::<i128>() + room * of;
    let all = cells.iter().map(|c| c.has as i128).sum::<i128>() + room;
    let mut p = Parcel::default();
    if out > back {
        for c in cells { take(sim, c.i, held(c) * all - c.has as i128 * air, held(c) * all, &mut p) }
        give(sim, p, &round);
    } else {
        for &(i, _) in &round { take(sim, i, all * of - air, all * of, &mut p) }
        give(sim, p, &cells.iter().map(|c| (c.i, (c.has as i128 * air - held(c) * all).max(0))).collect::<Vec<_>>());
    }
}

/// A cell whose room changes, from `had` to `has` mL, by `by`.
#[derive(Copy, Clone, Debug)]
struct Moves { i: usize, had: i64, has: i64, by: i64 }

/// The open cells round a group, and the room in each: ring by ring through
/// their faces, till there is `plenty` of it.
fn beside(sim: &Sim, g: &[Place], plenty: i64) -> Vec<(usize, i128)> {
    // (All looked at so far, in order; most groups are a body's column, and one ring does.)
    let mut seen: Vec<u64> = g.iter().map(|p| p.at).collect();
    seen.sort_unstable();
    let mut front: Vec<u64> = g.iter().filter(|p| p.i.is_some()).map(|p| p.at).collect();
    let (mut out, mut room) = (Vec::new(), 0i128);
    for _ in 0..RINGS {
        let mut ring: Vec<u64> = Vec::with_capacity(front.len() * 6);
        for q in &front { for f in FACES { if let Some(n) = over(&sim.world, *q, f) { ring.push(n) } } }
        ring.sort_unstable();
        ring.dedup();
        ring.retain(|n| seen.binary_search(n).is_err());
        front.clear();
        for &n in &ring {
            let Some(i) = airy(sim, n) else { continue };
            let r = sim.world.cells[i].gas_volume_ml(&sim.world.subs) as i128;
            out.push((i, r));
            room += r;
            front.push(n);
        }
        if room >= plenty as i128 || front.is_empty() { break }
        seen.extend(ring);
        seen.sort_unstable();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collapse::Collapse;
    use fv_core::rad::Sky;
    use fv_core::units::celsius;

    /// A body whose save says its joints lie ten thousand kilometres apart, or that it crouches that
    /// far above itself, is looked at as quickly as any other, and the air is all there.
    #[test]
    fn a_body_out_of_all_proportion_is_soon_looked_at() {
        let mut sim = Sim::new(World::new(16, 16, 24, 1, celsius(15)), Sky::NIGHT);
        let had: i64 = sim.world.cells.iter().map(|c| c.gas_mass().0).sum();
        const FAR: i64 = 10_000_000_000_000;
        let mut b = Body::new(1, Build::MAN, Build::MAN.mass, [8 * CELL, 8 * CELL, 4 * CELL], 0);
        let at = [[-FAR; 3], [FAR; 3], [8 * CELL; 3], [FAR, 0, -FAR], [0, 0, FAR]];
        let modes = [
            Mode::Collapse(Collapse { t: 0, still: 0, at, was: at, from: at }),
            Mode::Rest(rest::Resting { posture: Posture::Stoop, from: None, stage: rest::Stage::Settle, t: 0, n: 1, low0: 0, low: -FAR, under: [None; 4], then: rest::Then::Stand, take: None, up_after: false }),
        ];
        for m in modes {
            b.mode = m;
            let t = std::time::Instant::now();
            settle(std::slice::from_ref(&b), &mut sim);
            assert!(t.elapsed().as_secs() < 2);
        }
        settle(&[], &mut sim);
        assert!(sim.world.filled().is_empty() && sim.world.none_filled());
        assert_eq!(sim.world.cells.iter().map(|c| c.gas_mass().0).sum::<i64>(), had);
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
    }

    /// Shares are never more than there is, and all of it when all is asked for.
    #[test]
    fn shares_are_never_more_than_there_is() {
        let mut r = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || { r ^= r << 13; r ^= r >> 7; r ^= r << 17; r >> 1 };
        for _ in 0..200_000 {
            let den = (next() as i128 * next() as i128 >> (next() % 120)).max(1);
            let num = next() as i128 * next() as i128 % (den + 1);
            let (m, s) = ((next() >> 23) as i64, share(num, den));
            assert!((0..=1 << 24).contains(&s) && portion(m, share(den, den)) == m && (0..=m).contains(&portion(m, s)), "{num} / {den}");
            if den < 1 << 60 && m < 1 << 40 { assert!((portion(m, s) as i128 - m as i128 * num / den).abs() <= (m >> 22) as i128 + 1, "{num} / {den} of {m}: {}", portion(m, s)) }
        }
    }
}
