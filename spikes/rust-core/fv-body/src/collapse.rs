//! The collapse: a dying person's muscles let go and they come down (WO24).
//!
//! From standing (or stooping, kneeling, sitting, climbing or falling) the
//! body becomes a chain of five heavy points, ankles, knees, hips, chest and
//! head ([`JOINTS`]), joined at their real lengths and falling freely. Knees
//! give way forward first, the hips drop, the trunk folds over them, and the
//! head comes down last. It ends when nothing moves ([`Outcome::Collapsed`]);
//! the caller then calls [`crate::Bodies::die`], which lays the flesh where
//! the chain came to rest.
//!
//! ## The chain
//!
//! Position-based (Verlet) in whole µm, [`SUB`] sub-steps a tick. Each
//! sub-step a point keeps its motion (less [`KEEP`]), falls, is pulled back
//! to its bones' lengths, and is then moved from where it was toward where
//! that puts it, stopping at the first solid cell in its way ([`moved`]). So
//! no point ever goes through a wall or the ground: one that falls against a
//! wall leans on it and slides down, one at an edge goes over it. Its motion never
//! holds more than gravity has given it. Joints
//! have their limits: a knee doesn't bend back, a trunk folds forward and
//! hardly back, a head stays on its neck.
//!
//! What starts it is small: the knees give forward and a little sideways, by
//! a coin of the world's seed, the body and the tick, so not everyone falls
//! alike. [U]: a faint takes 1 to 2 s to the ground, and the way down varies
//! as much as it does here.
//!
//! ## Books
//!
//! A body's energy has no store for how high it holds itself; as for sitting
//! down (`rest`), gravity's work on its centre of mass is booked as it comes
//! down, and is its heat at once ([`com`]).
//!
//! Grass and other soft plants on firm ground are no obstacle to it (`ground::firm`).
//!
//! Known gaps: the arms are drawn, not simulated; animals and birds still
//! die where they stand (`Collapsed` comes at once); a bone (not its ends)
//! can cross a corner, and one caught on it stretches for a moment; the fall itself adds no harm (they are dying).

use crate::body::*;
use crate::ground;
use crate::rest::{Resting, Stage};
use crate::units::*;
use crate::wild::Posture;
use fv_core::world::World;

/// The chain's points, from the ground up.
pub const JOINTS: usize = 5;
pub const ANKLE: usize = 0;
pub const KNEE: usize = 1;
pub const HIP: usize = 2;
pub const CHEST: usize = 3;
pub const HEAD: usize = 4;

/// Sub-steps a tick (12.5 ms each).
pub const SUB: i64 = 4;
/// How much of its motion a point keeps each sub-step, ‰.
const KEEP: i64 = 990;
/// How much of its sideways motion a point on the ground keeps, ‰.
const SLIDE: i64 = 600;
/// Times each sub-step the bones are pulled to length.
const PULLS: usize = 12;
/// Each point's share of the body, ‰: half of each segment it ends, by
/// Winter's segment masses (as `rest` and `die` have them), the arms' with
/// the chest.
const SHARE: [i64; JOINTS] = [75, 160, 350, 330, 85];
/// How far each point's flesh reaches from it, ‰ of the height.
const FLESH: [i64; JOINTS] = [35, 35, 60, 60, 55];
/// Still: no point moved more than this in a tick, µm, for [`STILL`] ticks.
const MOVED: i64 = 4_000;
const STILL: u32 = 6;
/// The longest it takes, ticks (a long fall ends sooner than this).
pub const LONGEST: u32 = 300;

/// How long one that has come to takes to get up, ticks: as one who fell with
/// little harm.
pub const GETS_UP: u32 = 40;

/// A body coming down.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Collapse {
    /// Ticks so far, and ticks without moving.
    pub t: u32,
    pub still: u32,
    /// Its joints now, a sub-step ago and a tick ago, µm.
    pub at: [[i64; 3]; JOINTS],
    pub was: [[i64; 3]; JOINTS],
    pub from: [[i64; 3]; JOINTS],
}

/// A bone or a limit between two joints: at least and at most this far
/// apart, µm.
fn ties(b: &Build) -> [(usize, usize, i64, i64); 7] {
    let h = b.height;
    let ankle = h * FLESH[ANKLE] / 1000;
    let (shank, thigh) = ((b.leg - ankle) / 2, (b.leg - ankle) - (b.leg - ankle) / 2);
    let (trunk, neck) = (h * 818 / 1000 - b.leg, h * 112 / 1000);
    [
        (ANKLE, KNEE, shank, shank), (KNEE, HIP, thigh, thigh), (HIP, CHEST, trunk, trunk), (CHEST, HEAD, neck, neck),
        // Heel to buttock, knee to chest, and the head up off the chest.
        (ANKLE, HIP, h * 110 / 1000, shank + thigh), (KNEE, CHEST, h * 200 / 1000, thigh + trunk), (HIP, HEAD, (trunk + neck) * 9 / 10, trunk + neck),
    ]
}

/// The joints of a person in its present posture, before walls are looked at:
/// each (ahead of the soles' point, up from it), µm.
fn posed(b: &Body) -> [[i64; 2]; JOINTS] {
    let h = b.build.height;
    let t = ties(&b.build);
    let (shank, thigh, trunk, neck) = (t[0].2, t[1].2, t[2].2, t[3].2);
    let [ankle, _, hip, ..] = FLESH.map(|f| h * f / 1000);
    let up = |from: [i64; 2], d: i64| [from[0], from[1] + d];
    let posture = match &b.mode { Mode::Rest(Resting { posture, stage: Stage::Hold, .. }) => Some(*posture), Mode::Lie { .. } => Some(Posture::Lie), _ => None };
    match posture {
        Some(Posture::Kneel) => {
            let knee = [0, ankle];
            let hips = up(knee, thigh);
            [[-shank, ankle], knee, hips, up(hips, trunk), up(hips, trunk + neck)]
        }
        Some(Posture::Sit) => {
            // Knees up in front: the triangle of the shank and thigh.
            let hips = [b.build.scaled(-150_000), hip];
            let reach = (shank + thigh) * 7 / 10;
            let half = reach / 2;
            let high = isqrt((shank as i128 * shank as i128 - half as i128 * half as i128).max(0)) as i64;
            [[hips[0] + reach, ankle], [hips[0] + half, ankle + high], hips, up(hips, trunk), up(hips, trunk + neck)]
        }
        Some(Posture::Lie) => {
            // As `die::lying_parts` has it: on its back the feet ahead, fallen
            // the head ahead.
            let back = matches!(b.mode, Mode::Rest(_));
            let (d, hips) = if back { (-1, b.build.scaled(-150_000)) } else { (1, 0) };
            let on = |x: i64, k: usize| [hips + d * x, h * FLESH[k] / 1000];
            [on(-shank - thigh, ANKLE), on(-thigh, KNEE), on(0, HIP), on(trunk, CHEST), on(trunk + neck, HEAD)]
        }
        _ => {
            let a = [0, ankle];
            [a, up(a, shank), up(a, shank + thigh), up(a, shank + thigh + trunk), up(a, shank + thigh + trunk + neck)]
        }
    }
}

/// The centre of mass's height, µm × 1000.
pub fn com(at: &[[i64; 3]; JOINTS]) -> i64 { (0..JOINTS).map(|k| at[k][2] * SHARE[k]).sum() }

fn sub(a: [i64; 3], b: [i64; 3]) -> [i64; 3] { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn plus(a: [i64; 3], b: [i64; 3]) -> [i64; 3] { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }

/// Where a point with flesh `r` round it gets to, going from `a` (in the
/// open) toward `b`: sideways first, each way on its own until a solid cell
/// is in front of it, then up or down until one is above or below. Every
/// cell its flesh would come into is looked at (it is up to three deep at
/// 5 cm), so a slab one cell thick stops it as a wall does. Whether it came
/// down on something.
fn moved(w: &World, a: [i64; 3], b: [i64; 3], r: i64) -> ([i64; 3], bool) {
    let row = |v: i64| v.div_euclid(CELL);
    let mut p = a;
    // Steps of under a cell, so none is jumped.
    let far = (0..3).map(|k| (b[k] - a[k]).abs()).max().unwrap();
    let n = far / (CELL / 2) + 1;
    let mut down = false;
    for i in 1..=n {
        let q: [i64; 3] = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * i / n - (a[k] + (b[k] - a[k]) * (i - 1) / n));
        for k in 0..2 {
            if q[k] == 0 { continue }
            let mut to = p;
            to[k] += q[k];
            let mut edge = to;
            edge[k] += q[k].signum() * r;
            let (c, e) = (cell_of(to), cell_of(edge));
            if !ground::inside_xy(w, e[0], e[1]) { continue }
            // From its middle to its edge, and from its lowest up to its
            // middle: what it would stand in.
            let hit = (c[k].min(e[k])..=c[k].max(e[k])).any(|n| (row(to[2] - r + 1)..=c[2]).any(|z| {
                let mut at = [c[0], c[1], z];
                at[k] = n;
                ground::firm(w, at)
            }));
            if hit { continue }
            p = to;
        }
        let c = cell_of(p);
        let to = p[2] + q[2];
        if q[2] < 0 {
            // The highest thing below its middle.
            match (row(to - r)..c[2]).rev().find(|&z| ground::firm(w, [c[0], c[1], z])) {
                // (Never up: what is above its flesh it is already beside.)
                Some(z) => { p[2] = (ground::top_um(z) + r).min(p[2]); down = true }
                None => p[2] = to,
            }
        } else if q[2] > 0 && !(c[2] + 1..=row(to + r)).any(|z| ground::firm(w, [c[0], c[1], z])) { p[2] = to }
    }
    (p, down)
}

/// A person starts to collapse from whatever it is doing. `false` for what
/// has no chain (animals and birds) or is already down.
pub fn start(b: &mut Body, w: &World, tick: u64) -> bool {
    if b.build.plan != Plan::Biped || matches!(b.mode, Mode::Lie { .. }) || crate::rest::lying(b) { return false }
    let (f, l) = (b.facing, [-b.facing[1], b.facing[0]]);
    let flesh = FLESH.map(|v| b.build.height * v / 1000);
    let shape = posed(b);
    let at: [[i64; 3]; JOINTS] = std::array::from_fn(|k| {
        // From over its soles' point, where it stands clear.
        let [x, z] = shape[k];
        let over = [b.pos[0], b.pos[1], b.pos[2] + z];
        moved(w, over, plus(over, [f[0] * x / 1000, f[1] * x / 1000, 0]), flesh[k]).0
    });
    // What it was doing goes on as motion; the knees give.
    let coin = fv_core::rng::hash(w.seed, b.id, tick, 0x636f6c6c);
    let side = (coin % 2_001) as i64 - 1_000;
    let ahead = [0, 6_000, -2_000, 1_500, 3_000];
    let aside = [0, 1_000, 0, 1_500, 1_500];
    let was = std::array::from_fn(|k| {
        let v = |i: usize| b.vel[i] / SUB;
        let n = |i: usize| (f[i] * ahead[k] + l[i] * aside[k] * side / 1000) / 1000;
        sub(at[k], [v(0) + n(0), v(1) + n(1), v(2)])
    });
    // Its motion is heat (the chain's own isn't booked: module docs).
    b.heat += kinetic(b.mass(), b.vel);
    b.vel = [0; 3];
    b.lift_feet();
    b.mode = Mode::Collapse(Collapse { t: 0, still: 0, at, was, from: at });
    true
}

/// Move joints `i` and `j` along the line between them so they are `d`
/// apart, each by the other's share of their weight.
fn pull(p: &mut [[i64; 3]; JOINTS], i: usize, j: usize, least: i64, most: i64) {
    let v = sub(p[j], p[i]);
    let len = isqrt((0..3).map(|k| v[k] as i128 * v[k] as i128).sum::<i128>()) as i64;
    let want = len.clamp(least, most);
    if want == len { return }
    if len == 0 { p[j][2] += want; return }
    let both = SHARE[i] + SHARE[j];
    for k in 0..3 {
        let d = (v[k] as i128 * (len - want) as i128 / len as i128) as i64;
        let di = d * SHARE[j] / both;
        p[i][k] += di;
        p[j][k] -= d - di;
    }
}

/// Joint `m`, between `lo` and `hi`, no further than `slack` to the wrong
/// side of the line from `lo` to `hi`: a knee bends only forward (`way` 1),
/// a hip only so the trunk comes forward (its own joint goes back, `way` −1).
fn hinge(p: &mut [[i64; 3]; JOINTS], [lo, m, hi]: [usize; 3], f: [i64; 2], way: i64, slack: i64) {
    let ahead = |v: [i64; 3]| (v[0] * f[0] + v[1] * f[1]) / 1000;
    let (h, k) = (sub(p[hi], p[lo]), sub(p[m], p[lo]));
    let (ha, hz, ka, kz) = (ahead(h) as i128, h[2] as i128, ahead(k) as i128, k[2] as i128);
    let len = isqrt(ha * ha + hz * hz);
    if len == 0 { return }
    // How far ahead of (and above) the line the joint is.
    let off = ((ka * hz - kz * ha) / len) as i64 * way;
    if off >= -slack { return }
    let by = (-slack - off) as i128 * way as i128;
    // Half of it by the joint, half by its two ends the other way.
    let n = [by * hz / len, -by * ha / len];
    let mv = |q: &mut [i64; 3], num: i128, den: i128| {
        let (a, z) = ((n[0] * num / den) as i64, (n[1] * num / den) as i64);
        q[0] += a * f[0] / 1000;
        q[1] += a * f[1] / 1000;
        q[2] += z;
    };
    mv(&mut p[m], 1, 2);
    mv(&mut p[lo], -1, 2);
    mv(&mut p[hi], -1, 2);
}

/// What the chain holds, by its joints' heights and motion a sub-step (µm),
/// in ‰ of its mass × µm² a sub-step²: twice g·z + v²/2.
fn energy(at: &[[i64; 3]; JOINTS], v: &[[i64; 3]; JOINTS], g: i64) -> i128 {
    (0..JOINTS).map(|k| SHARE[k] as i128 * (2 * g as i128 * at[k][2] as i128 + v[k].iter().map(|&q| q as i128 * q as i128).sum::<i128>())).sum()
}

/// One tick of it. `Collapsed` once it lies still.
pub fn step(b: &mut Body, w: &World) -> Option<Outcome> {
    let Mode::Collapse(mut c) = b.mode.clone() else { return None };
    let t = ties(&b.build);
    let h = b.build.height;
    let flesh = FLESH.map(|v| h * v / 1000);
    let g = G / (SUB * SUB);
    let com0 = com(&c.at);
    c.from = c.at;
    for _ in 0..SUB {
        let old = c.at;
        let mut p: [[i64; 3]; JOINTS] = std::array::from_fn(|k| {
            let v = sub(old[k], c.was[k]);
            [old[k][0] + v[0] * KEEP / 1000, old[k][1] + v[1] * KEEP / 1000, old[k][2] + v[2] * KEEP / 1000 - g]
        });
        let mut down = [false; JOINTS];
        // Bones and ground by turns, the ground last.
        for _ in 0..PULLS {
            for (i, j, least, most) in t { pull(&mut p, i, j, least, most) }
            hinge(&mut p, [ANKLE, KNEE, HIP], b.facing, 1, 0);
            hinge(&mut p, [KNEE, HIP, CHEST], b.facing, -1, h / 40);
            for k in 0..JOINTS {
                let (q, d) = moved(w, old[k], p[k], flesh[k]);
                p[k] = q;
                down[k] |= d;
            }
        }
        // Its motion from here (on the ground it drags), and no more of it
        // than gravity gave: a bone caught on a corner would spring back.
        let had = energy(&old, &std::array::from_fn(|k| sub(old[k], c.was[k])), g);
        let mut v: [[i64; 3]; JOINTS] = std::array::from_fn(|k| {
            let v = sub(p[k], old[k]);
            let keep = if down[k] { SLIDE } else { 1000 };
            [v[0] * keep / 1000, v[1] * keep / 1000, v[2]]
        });
        let (high, moving) = (energy(&p, &[[0; 3]; JOINTS], g), energy(&[[0; 3]; JOINTS], &v, g));
        let may = (had - high).max(0);
        if moving > may {
            let keep = isqrt((may << 40) / moving) as i64; // Q20
            // (Toward nothing, so never more than that.)
            for q in v.iter_mut().flatten() { *q = ((q.abs() * keep) >> 20) * q.signum() }
        }
        for k in 0..JOINTS { c.was[k] = sub(p[k], v[k]) }
        c.at = p;
    }
    // Gravity's work on it, to heat.
    let fell = (com0 - com(&c.at)) / 1000;
    let gw = potential(b.mass(), fell);
    b.gravity_work += gw;
    b.heat += gw;
    // Its soles' point is under its hips from now on, on what it lies on.
    let low = (0..JOINTS).map(|k| c.at[k][2] - flesh[k]).min().unwrap();
    b.pos = [c.at[HIP][0], c.at[HIP][1], low];
    let most = (0..JOINTS).flat_map(|k| (0..3).map(move |i| (k, i))).map(|(k, i)| (c.at[k][i] - c.from[k][i]).abs()).max().unwrap();
    c.still = if most <= MOVED { c.still + 1 } else { 0 };
    c.t += 1;
    // (Said once, though one the clock stopped may come to rest later.)
    let was = down(b);
    b.mode = Mode::Collapse(c);
    (down(b) && !was).then_some(Outcome::Collapsed)
}

/// The body lies still: a caller that hasn't had its [`Outcome::Collapsed`]
/// (it came with a save) can ask.
pub fn down(b: &Body) -> bool { matches!(&b.mode, Mode::Collapse(c) if c.still >= STILL || c.t >= LONGEST) }

/// A joint's place ahead of and left of the soles' point, µm, and its height.
pub fn beside(b: &Body, p: [i64; 3]) -> [i64; 2] {
    let v = [(p[0] - b.pos[0]) as i128, (p[1] - b.pos[1]) as i128];
    let f = [b.facing[0] as i128, b.facing[1] as i128];
    [((v[0] * f[0] + v[1] * f[1]) / 1000) as i64, ((v[1] * f[0] - v[0] * f[1]) / 1000) as i64]
}

/// The heights its flesh reaches down to at two joints, µm.
pub fn lowest(b: &Body, c: &Collapse, [i, j]: [usize; 2]) -> [i64; 2] { [i, j].map(|k| c.at[k][2] - b.build.height * FLESH[k] / 1000) }

/// Its weight on the cells its joints rest on, by their shares, to the µN;
/// nothing while it is in the air.
pub fn loads(b: &Body, w: i64, v: &mut Vec<([i64; 3], i64)>) {
    let Mode::Collapse(c) = &b.mode else { return };
    let r = FLESH.map(|f| b.build.height * f / 1000);
    // (Down: it hardly moved this tick, and it stopped at a cell's top.)
    let on: Vec<usize> = (0..JOINTS).filter(|&k| (c.at[k][2] - r[k]).rem_euclid(CELL) == 0).collect();
    let all: i64 = on.iter().map(|&k| SHARE[k]).sum();
    let mut left = w;
    for (n, &k) in on.iter().enumerate() {
        let part = if n + 1 == on.len() { left } else { (w as i128 * SHARE[k] as i128 / all as i128) as i64 };
        left -= part;
        v.push((cell_of([c.at[k][0], c.at[k][1], c.at[k][2] - r[k] - 1]), part));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fv_core::cell::Cell;
    use fv_core::substance::STONE;
    use fv_core::units::celsius;

    fn world() -> World { World::new(40, 40, 40, 1, celsius(15)) }
    fn stone(w: &mut World, x: usize, y: usize, z: usize) {
        let c = Cell::solid_of(STONE, 1000, 2, celsius(15), &w.subs.clone());
        *w.get_mut(x, y, z) = c;
    }
    /// The flesh of every joint of a man and of a small child, and one
    /// deeper than a 10 cm cell.
    fn reaches() -> Vec<i64> { [Build::MAN, Build::villager(true, 3)].iter().flat_map(|b| FLESH.map(|f| b.height * f / 1000)).chain([105_000]).collect() }

    /// A slab one cell thick: from beside it, at any height that clears it or
    /// not, across it and down a metre, a joint never comes out below it, and
    /// one that started below never comes out on top.
    #[test]
    fn a_thin_slab_stops_a_joint() {
        let mut w = world();
        for y in 0..40 { for x in 20..40 { stone(&mut w, x, y, 22) } }
        for r in reaches() {
            for up in (-2 * CELL..4 * CELL).step_by(3_000) {
                let a = [18 * CELL + CELL / 2, 20 * CELL + CELL / 2, 22 * CELL + up];
                let across = moved(&w, a, [28 * CELL, a[1], a[2]], r).0;
                let down = moved(&w, across, [across[0], across[1], across[2] - 1_000_000], r).0;
                let over = cell_of(across)[0] >= 20;
                let above = up - r >= CELL;
                if above { assert!(over && down[2] == 23 * CELL + r, "r {r}, {up} up: {across:?} {down:?}") }
                // Its middle in the slab's row, or its flesh: it stops beside.
                else if up >= 0 { assert!(!over, "r {r}, {up} up: {across:?}") }
                else if over { assert!(down[2] < 22 * CELL, "r {r}, {up} up: from below, {down:?}") }
            }
        }
    }

    /// Anywhere, whatever stands there: moves by the thousand leave no cell a
    /// joint's middle and what hangs below it is in solid.
    #[test]
    fn no_move_ends_in_matter() {
        let mut w = world();
        for z in 0..40 { for y in 0..40 { for x in 0..40 { if z == 0 || fv_core::rng::hash(7, x as u64, y as u64, z as u64) % 100 < 6 { stone(&mut w, x, y, z) } } } }
        let clear = |p: [i64; 3], r: i64| { let c = cell_of(p); ((p[2] - r).div_euclid(CELL)..=c[2]).all(|z| z * CELL >= p[2] || (z + 1) * CELL <= p[2] - r || !ground::solid(&w, [c[0], c[1], z])) };
        let mut goes = 0;
        for (n, r) in reaches().into_iter().enumerate() {
            for m in 0..40u64 {
                let coin = |i: u64, k: u64, most: i64| (fv_core::rng::hash(n as u64, m, i, k) % (2 * most as u64 + 1)) as i64 - most;
                let mut p: [i64; 3] = std::array::from_fn(|k| 20 * CELL + coin(9_999, k as u64, 12 * CELL));
                if !clear(p, r) { continue }
                for i in 0..200 {
                    let to = std::array::from_fn(|k| p[k] + coin(i, k as u64, 3 * CELL));
                    p = moved(&w, p, to, r).0;
                    assert!(clear(p, r), "r {r}, walk {m}, move {i}: {p:?}");
                    goes += 1;
                }
            }
        }
        assert!(goes > 20_000, "{goes} moves");
    }
}
