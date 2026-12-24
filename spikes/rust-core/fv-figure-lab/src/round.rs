//! `round <hare|tit|cub|fawn> [--slope N]`: small animals in motion as the game draws them,
//! moved smoothly (`Renderer::hold_poses` off) beside held in key poses, by
//! day and at dusk: the same script and the same figures in all four, so
//! only the renderer's part differs. Ends moving toward and away from the
//! camera. `--slope N` (hare, cub, fawn): up and down a bank climbing one in N
//! between two levels, cut through in front so its shape shows. `--rest` (any
//! of them, and `roe` and `fox`, grown): lying up and asleep instead. Writes figure_lab-round-<animal>.mp4, -frames.png and prints each
//! frame's measures by what the animal is doing.

use crate::{blit, sky_of, text, write_png, GROUND};
use fv_core::{cell::Cell, sim::Sim, substance::{GRASS, SOIL}, view::Viewer};
use fv_draw::{standin, Figure, Leafy, Hint, Living, Mark};
use fv_render::{Camera, Renderer};
use fv_wildlife::{coat::coat, draw, drivers::Grazer, sim::{Cause, Sim as Wild, EPOCH}, species::{FOX_I, HARE_I, ROE_I, TIT_I}, units::DAY};
use std::io::Write;
use std::process::{Command, Stdio};

const SCALE: u32 = 4;
/// Per mille of a meadow alive in mid-January (fv-plants' `phenology` test).
const JANUARY_LIVE: u32 = 54;
const FPS: u32 = 30;
const SQ: f32 = std::f32::consts::FRAC_1_SQRT_2;

#[derive(Copy, Clone, PartialEq, Debug)]
enum Do { Dead, DeadWinter, Down, Up, Circle, Rest, Sleep, Stalk, Graze, Amble, SitUp, Run, Stand, Hop, Peck, Fly, Walk, Listen, Crouch, Pounce, Dig, Trot, Toward, Away, FlyToward, FlyAway, Gone }
use Do::*;

/// Until when (s), doing what, moving to where (cells right, cells deep).
struct Leg(f32, Do, [f32; 2]);

fn script(name: &str, slope: bool, rest: bool, dead: bool) -> (Vec<Leg>, [f32; 2]) {
    // Dead until the valley clears it away: in July, for the grown in January
    // too; then lying toward us and away.
    if dead {
        let w = if matches!(name, "fawn" | "cub") { 0.0 } else { 8.0 };
        let mut legs = vec![Leg(8.0, Dead, [0.0, 0.0])];
        if w > 0.0 { legs.push(Leg(8.0 + w, DeadWinter, [0.0, 0.0])) }
        legs.extend([Leg(12.0 + w, Dead, [0.0, -0.01]), Leg(16.0 + w, Dead, [0.0, 0.0])]);
        return (legs, [0.0, 0.0])
    }
    if rest {
        // Stands, lies down, sleeps, wakes and gets up; then lies facing us,
        // and facing away. (A step of a thousandth turns it.)
        // A fox turns once round on the spot before it drops.
        let mut legs = vec![Leg(1.0, Stand, [0.0, 0.0])];
        let mut add = |long: f32, act: Do, to: [f32; 2]| { let t = legs.last().unwrap().0; legs.push(Leg(t + long, act, to)) };
        let down = |add: &mut dyn FnMut(f32, Do, [f32; 2]), y: f32| {
            if matches!(name, "fox" | "cub") { add(1.4, Circle, [0.0, y]) }
            if name != "tit" { add(if matches!(name, "roe" | "fawn") { 1.5 } else { 0.5 }, Down, [0.0, y]) }
        };
        let up = |add: &mut dyn FnMut(f32, Do, [f32; 2]), y: f32| if name != "tit" { add(if matches!(name, "roe" | "fawn") { 1.1 } else { 0.4 }, Up, [0.0, y]) };
        down(&mut add, 0.0); add(2.0, Rest, [0.0, 0.0]); add(2.5, Sleep, [0.0, 0.0]); add(1.0, Rest, [0.0, 0.0]); up(&mut add, 0.0); add(1.0, Stand, [0.0, 0.0]);
        add(0.8, Stand, [0.0, -0.01]); down(&mut add, -0.02); add(1.5, Rest, [0.0, -0.03]); up(&mut add, -0.04); add(0.8, Stand, [0.0, -0.03]);
        add(0.8, Stand, [0.0, -0.02]); down(&mut add, -0.01); add(1.5, Rest, [0.0, 0.0]); up(&mut add, 0.01); add(0.8, Stand, [0.0, 0.02]);
        return (legs, [0.0, 0.0]);
    }
    match name {
        "hare" if slope => (vec![Leg(0.8, Graze, [-14.0, 0.0]), Leg(3.0, Amble, [-5.0, 0.0]), Leg(4.2, SitUp, [-5.0, 0.0]), Leg(5.8, Run, [21.0, 0.0]), Leg(6.1, Gone, [20.0, 0.0]), Leg(8.5, Run, [-20.0, 0.0])], [-14.0, 0.0]),
        "fawn" if slope => (vec![Leg(3.0, Walk, [0.0, 0.0]), Leg(4.0, Listen, [0.0, 0.0]), Leg(5.6, Run, [21.0, 0.0]), Leg(5.9, Gone, [20.0, 0.0]), Leg(8.9, Trot, [-20.0, 0.0])], [-14.0, 0.0]),
        "fawn" => (vec![Leg(2.8, Walk, [-4.0, 0.0]), Leg(4.0, Graze, [-4.0, 0.0]), Leg(4.8, Listen, [-4.0, 0.0]), Leg(6.8, Trot, [21.0, 0.0]), Leg(7.1, Gone, [-17.0, -5.0]), Leg(9.1, Run, [17.0, 7.0]),
            Leg(9.4, Gone, [-4.0, 10.0]), Leg(12.4, Toward, [-4.0, -8.0]), Leg(12.7, Gone, [5.0, -8.0]), Leg(15.7, Away, [5.0, 10.0])], [-14.0, 0.0]),
        _ if slope => (vec![Leg(2.2, Stalk, [-6.0, 0.0]), Leg(2.8, Listen, [-6.0, 0.0]), Leg(3.3, Crouch, [-6.0, 0.0]), Leg(4.0, Pounce, [3.0, 0.0]), Leg(5.3, Dig, [3.0, 0.0]), Leg(6.9, Trot, [21.0, 0.0]), Leg(7.2, Gone, [20.0, 0.0]), Leg(10.4, Trot, [-20.0, 0.0])], [-14.0, 0.0]),
        "hare" => (vec![Leg(1.2, Graze, [-12.0, 2.0]), Leg(3.2, Amble, [-4.0, 2.0]), Leg(5.0, SitUp, [-4.0, 2.0]), Leg(6.5, Run, [21.0, 2.0]), Leg(6.8, Gone, [-17.0, -5.0]), Leg(8.8, Run, [17.0, 9.0]),
            Leg(9.1, Gone, [-4.0, 10.0]), Leg(12.1, Toward, [-4.0, -8.0]), Leg(12.9, SitUp, [-4.0, -8.0]), Leg(13.2, Gone, [5.0, -8.0]), Leg(16.2, Away, [5.0, 10.0])], [-12.0, 2.0]),
        "tit" => (vec![Leg(0.7, Stand, [-9.0, 0.0]), Leg(2.9, Hop, [-5.0, 0.0]), Leg(4.3, Peck, [-5.0, 0.0]), Leg(5.6, Fly, [9.0, 0.0]), Leg(6.4, Stand, [9.0, 0.0]), Leg(6.6, Gone, [-4.0, 7.0]),
            Leg(8.0, FlyToward, [-4.0, -8.0]), Leg(8.6, Stand, [-4.0, -8.0]), Leg(8.9, Gone, [5.0, -8.0]), Leg(10.3, FlyAway, [5.0, 7.0])], [-9.0, 0.0]),
        _ => (vec![Leg(2.0, Stalk, [-7.0, 0.0]), Leg(3.0, Listen, [-7.0, 0.0]), Leg(3.5, Crouch, [-7.0, 0.0]), Leg(4.2, Pounce, [3.0, 0.0]), Leg(5.5, Dig, [3.0, 0.0]), Leg(6.1, Listen, [3.0, 0.0]), Leg(8.1, Trot, [21.0, 0.0]),
            Leg(8.4, Gone, [-4.0, 10.0]), Leg(11.4, Toward, [-4.0, -8.0]), Leg(11.7, Gone, [5.0, -8.0]), Leg(14.7, Away, [5.0, 10.0])], [-12.0, 0.0]),
    }
}

/// What is being done at `t`, for how long so far, how long in all, and
/// where from and to.
fn now(legs: &[Leg], start: [f32; 2], t: f32) -> (Do, f32, f32, [f32; 2], [f32; 2]) {
    let (mut from, mut t0) = (start, 0.0);
    for l in legs {
        if t < l.0 { return (l.1, t - t0, l.0 - t0, from, l.2) }
        from = l.2;
        t0 = l.0;
    }
    (Gone, 0.0, 1.0, from, from)
}

fn hint_of(sp: u8, act: Do) -> Hint {
    match act {
        Down | Up => Hint::Settle,
        Circle => Hint::Walk,
        Rest | Dead | DeadWinter => Hint::Rest,
        Sleep => Hint::Sleep,
        Graze | Peck | Dig => Hint::Graze,
        SitUp | Stand | Listen | Crouch => Hint::Alert,
        Hop => Hint::Hop,
        Fly | FlyToward | FlyAway => Hint::Fly,
        Run | Pounce => Hint::Flee,
        Trot => Hint::Run,
        Toward | Away if sp == TIT_I => Hint::Hop,
        Stalk => Hint::Stalk,
        Amble | Walk | Toward | Away | Gone => Hint::Walk,
    }
}
/// A carcass each day until the valley clears it away, nothing eating it.
fn decay(sp: u8, doy: u32, age: u32) -> Vec<Figure> {
    let mut wild = Wild::new(3, 10, 8);
    wild.tick = EPOCH + (3 * 365 + doy) * DAY;
    let ids: Vec<u32> = (0..10).map(|_| wild.place(sp, true, age, 4_000, 3_000)).collect();
    let id = *ids.iter().find(|&&i| sp != FOX_I || coat(sp, doy, age, i).1.iter().any(|m| m.0 == Mark::TailTip)).unwrap();
    wild.kill(id, Cause::Hunger, &mut Grazer);
    let mut days = Vec::new();
    while let Some(c) = wild.valley.carcasses.first() {
        days.push(Figure { id: 1, ..draw::carcass_figure(&wild, c) });
        wild.tick += DAY;
        wild.valley.day(wild.year(), wild.doy());
    }
    days
}
/// The day it is on, `k` of the way through a leg: a second as it fell, then
/// all of them, and a last second.
fn day_of(days: &[Figure], k: f32) -> usize { (((k - 0.12) / 0.76).clamp(0.0, 1.0) * (days.len() - 1) as f32) as usize }
fn flies(act: Do) -> bool { matches!(act, Fly | FlyToward | FlyAway) }

/// What a caller hands the renderer. A pounce is `Strike` where poses are
/// held (`held`), and a crouch before it `Threat`; without, there is no
/// pose for either, so it bounds.
fn figure(sp: u8, base: &Figure, legs: &[Leg], start: [f32; 2], t: f32, held: bool) -> Option<Figure> {
    let (act, s, long, from, to) = now(legs, start, t);
    if act == Gone { return None }
    let k = s / long;
    let mut f = base.clone();
    f.facing = facing(from, to);
    f.hint = hint_of(sp, act);
    // A stride for each stride's length gone, as the game's figures have it.
    let (speed, period) = standin::gait_shaped(f.plan, f.size, f.hint, &f.shape);
    let gone = (to[0] - from[0]).hypot(to[1] - from[1]) * k;
    f.phase = ((if speed > 0.0 { gone / (speed * period) } else { s / period }).fract() * 256.0) as u8;
    f.at = at(mix(from, to, k));
    if flies(act) { f.at[2] += if act == Fly { 20.0 } else { 10.0 } * k * (1.0 - k); (f.hint, f.phase) = standin::flap_bound(1, s) }
    if matches!(act, Down | Up) { f.phase = ((if act == Down { k } else { 1.0 - k }) * 255.0) as u8 }
    if act == Circle {
        // Round a ring less than its own length across, back to where it was.
        let (a, r) = (std::f32::consts::TAU * k, 0.25 * f.size);
        let (d, n) = (f.facing, [-f.facing[1], f.facing[0]]);
        f.at = [f.at[0] + r * (d[0] * a.sin() + n[0] * (1.0 - a.cos())), f.at[1] + r * (d[1] * a.sin() + n[1] * (1.0 - a.cos())), f.at[2]];
        f.facing = [d[0] * a.cos() + n[0] * a.sin(), d[1] * a.cos() + n[1] * a.sin()];
        let (speed, period) = standin::gait_shaped(f.plan, f.size, f.hint, &f.shape);
        f.phase = ((r * a / (speed * period)).fract() * 256.0) as u8;
    }
    if held && act == Crouch { f.hint = Hint::Threat }
    if held && matches!(act, Pounce | Dig) { (f.hint, f.phase) = (Hint::Strike, (k * 128.0) as u8 + if act == Dig { 128 } else { 0 }) }
    let up = f.at[2] - height(f.at[0], f.at[1]);
    f.joints = draw::joints(sp, &f, &|x, y| height(x, y) + up);
    Some(f)
}

/// Cells right and deeper to the world: right is +x −y, deeper −x −y.
pub(crate) fn at(p: [f32; 2]) -> [f32; 3] { let (x, y) = (40.0 + (p[0] - p[1]) * SQ, 40.0 - (p[0] + p[1]) * SQ); [x, y, height(x, y)] }
/// How steeply the ground climbs to the right.
static CLIMB: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
/// Half the bank's length, and where it is cut off behind and in front (cells
/// of x + y from the middle).
const BANK: f32 = 10.0;
const CUT: std::ops::RangeInclusive<i32> = -13..=9;
/// The ground's height at (x, y): level, or a bank between two levels.
fn height(x: f32, y: f32) -> f32 {
    let k = CLIMB.get().copied().unwrap_or(0.0);
    if k == 0.0 { GROUND } else { GROUND + 8.0 + k * ((x - y) * SQ).clamp(-BANK, BANK) }
}

pub(crate) fn mix(a: [f32; 2], b: [f32; 2], k: f32) -> [f32; 2] { [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k] }
pub(crate) fn facing(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    let (p, q) = (at(a), at(b));
    let d = [q[0] - p[0], q[1] - p[1]];
    let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
    if l > 1e-3 { [d[0] / l, d[1] / l] } else { [SQ, -SQ] }
}
/// One frame's silhouette, in native pixels: which are the figure's (not the
/// ground's or its shadow's), and how light each is.
struct Shape { pub on: Vec<bool>, pub lum: Vec<f32>, pub w: usize }
fn silhouette(px: &[u8], bare: &[u8], pw: u32) -> Shape {
    let w = (pw / SCALE) as usize;
    let h = px.len() / 4 / pw as usize / SCALE as usize;
    let (mut on, mut lum) = (vec![false; w * h], vec![0.0; w * h]);
    for y in 0..h { for x in 0..w {
        let i = ((y * SCALE as usize + 1) * pw as usize + x * SCALE as usize + 1) * 4;
        let (a, b) = (&px[i..i + 3], &bare[i..i + 3]);
        lum[y * w + x] = 0.2126 * a[0] as f32 + 0.7152 * a[1] as f32 + 0.0722 * a[2] as f32;
        if a == b { continue }
        // A shadow darkens every colour alike, to some 0.4 to 0.8 of the
        // ground's brightness; black fur is under 0.25 of it.
        let q: Vec<f32> = (0..3).map(|k| (a[k] as f32 + 2.0) / (b[k] as f32 + 2.0)).collect();
        let (lo, hi) = (q.iter().cloned().fold(f32::MAX, f32::min), q.iter().cloned().fold(0.0, f32::max));
        on[y * w + x] = !(hi - lo < 0.09 && hi < 1.0 && lo > 0.33);
    } }
    Shape { on, lum, w }
}
/// The same exactly, given the frame drawn again with the figure all in
/// magenta: no guessing at shadows.
fn silhouette_in(px: &[u8], mask: &[u8], pw: u32) -> Shape {
    let mut s = silhouette(px, px, pw);
    let w = s.w;
    for (n, on) in s.on.iter_mut().enumerate() {
        let i = ((n / w * SCALE as usize + 1) * pw as usize + n % w * SCALE as usize + 1) * 4;
        let g = mask[i + 1] as f32;
        *on = mask[i] as f32 > 1.6 * g + 4.0 && mask[i + 2] as f32 > 1.6 * g + 4.0;
    }
    s
}
impl Shape {
    fn area(&self) -> usize { self.on.iter().filter(|b| **b).count() }
    /// Separate pieces of an art pixel or more.
    fn pieces(&self) -> usize {
        let (w, h) = (self.w, self.on.len() / self.w);
        let mut seen = vec![false; self.on.len()];
        let mut n = 0;
        for s in 0..self.on.len() {
            if !self.on[s] || seen[s] { continue }
            let (mut todo, mut size) = (vec![s], 0);
            seen[s] = true;
            while let Some(i) = todo.pop() {
                size += 1;
                let (x, y) = ((i % w) as i32, (i / w) as i32);
                for dy in -1..=1 { for dx in -1..=1 {
                    let (p, q) = (x + dx, y + dy);
                    if p < 0 || q < 0 || p >= w as i32 || q >= h as i32 { continue }
                    let j = q as usize * w + p as usize;
                    if self.on[j] && !seen[j] { seen[j] = true; todo.push(j) }
                } }
            }
            if size >= 4 { n += 1 }
        }
        n
    }
    /// Its pixels, from its own corner.
    fn own(&self) -> Vec<(i32, i32)> { self.on.iter().enumerate().filter(|p| *p.1).map(|(i, _)| ((i % self.w) as i32, (i / self.w) as i32)).collect() }
    /// The share of its outline that differs from `o`'s, laid over it as
    /// well as they go.
    fn change(&self, o: &Shape) -> f32 {
        let (a, b) = (self.own(), o.own());
        if a.is_empty() || b.is_empty() { return 1.0 }
        let mid = |v: &[(i32, i32)]| { let n = v.len() as i32; ((v.iter().map(|p| p.0).sum::<i32>()) / n, (v.iter().map(|p| p.1).sum::<i32>()) / n) };
        let (ma, mb) = (mid(&a), mid(&b));
        let set: std::collections::HashSet<_> = b.iter().cloned().collect();
        let best = (-2..=2).flat_map(|dy| (-2..=2).map(move |dx| (dx, dy))).map(|(dx, dy)| a.iter().filter(|p| set.contains(&(p.0 - ma.0 + mb.0 + dx, p.1 - ma.1 + mb.1 + dy))).count()).max().unwrap();
        1.0 - best as f32 / (a.len() + b.len() - best) as f32
    }
    fn count(&self, f: impl Fn(f32) -> bool) -> usize { self.on.iter().zip(&self.lum).filter(|(o, l)| **o && f(**l)).count() }
}

pub fn run(name: &str, out: &str, slope: Option<f32>, rest: bool, dead: bool) {
    CLIMB.set(slope.map_or(0.0, |n| 1.0 / n)).unwrap();
    std::fs::create_dir_all(out).unwrap();
    let (sp, title, doy, age): (u8, &str, u32, u32) = match name { "hare" => (HARE_I, "Brown hare", 181, 1_500), "tit" => (TIT_I, "Great tit", 181, 1_500), "cub" => (FOX_I, "Fox cub, 14 weeks", 173, 100), "fox" => (FOX_I, "Red fox", 181, 1_500), "roe" => (ROE_I, "Roe doe", 181, 1_500), "fawn" => (ROE_I, "Roe fawn, 4 weeks", 180, 30), n => panic!("round is of hare, tit, cub or fawn, not {n}") };
    let (legs, start) = script(name, slope.is_some(), rest, dead);
    let total = legs.last().unwrap().0;
    let mut wild = Wild::new(3, 10, 8);
    wild.tick = EPOCH + (3 * 365 + doy) * DAY;
    let ids: Vec<u32> = (0..10).map(|_| wild.place(sp, true, age, 4_000, 3_000)).collect();
    let id = *ids.iter().find(|&&i| sp != FOX_I || coat(sp, doy, age, i).1.iter().any(|m| m.0 == Mark::TailTip)).unwrap();
    let mut base = draw::animal_figure(&wild, &wild.animals[wild.index_of(id).unwrap()]);
    base.id = 1;
    let radii = draw::radii(sp, draw::growth(sp, &base));
    let rotting = if dead { [decay(sp, 190, age), decay(sp, 10, age)] } else { [vec![], vec![]] };
    if dead { println!("{name} dead, by day: July {:?}; January {:?}", rotting[0].iter().map(|f| f.dead).collect::<Vec<_>>(), rotting[1].iter().map(|f| f.dead).collect::<Vec<_>>()) }

    // Trodden earth with tufts of grass on it, in a meadow.
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(80, 80, 32, 7, t);
    let subs = w.subs.clone();
    let (soil, grass) = (Cell::solid_of(SOIL, 1000, 150, t, &subs), Cell::solid_of(GRASS, 1000, 400, t, &subs));
    for y in 0..80i32 { for x in 0..80i32 {
        let top = height(x as f32 + 0.5, y as f32 + 0.5).round() as usize;
        let d = x + y - 80;
        if slope.is_some() && !CUT.contains(&d) { continue }
        for z in 0..top { w.set(x as usize, y as usize, z, soil) }
        if slope.is_some() {
            // Turf behind, bare earth in front.
            if d < -7 { w.set(x as usize, y as usize, top, grass) }
            continue
        }
        let tuft = (x.wrapping_mul(73) ^ y.wrapping_mul(151)).rem_euclid(23) == 0 && (d + 1).abs() > 3 && (x - y + 6).abs() > 3 && (x - y - 7).abs() > 3;
        if !(-17..=17).contains(&d) || tuft { w.set(x as usize, y as usize, top, grass) }
    } }
    // January's grass: that much alive, as WO25's plants have it (hue as in
    // `fv_plants::foliage::leafy`).
    let winter: Vec<Leafy> = (0..80).flat_map(|y| (0..80).map(move |x| (x, y))).flat_map(|(x, y)| (0..32).map(move |z| (x, y, z)))
        .filter(|&(x, y, z)| w.get(x, y, z).substance == GRASS)
        .map(|(x, y, z)| Leafy { at: [x as i32, y as i32, z as i32], hue: ((250 * (1000 - JANUARY_LIVE) / 1000) as u8) & !7, stress: 0, fill: 255 }).collect();
    let (pw, ph) = (100 * SCALE, 48 * SCALE);
    let cam = Camera { centre: [40, 40, height(40.0, 40.0) as i32 + 3], scale: SCALE };
    let mut day = 1.0;
    // Day, then dusk at a third of the day's exposure, as in `scene`.
    let mut lights = Vec::new();
    for sky in ["clear", "dusk"] {
        let mut sim = Sim::new(w.clone(), sky_of(sky));
        for _ in 0..3 { sim.step() }
        let view = Viewer::new().view_sim(&sim);
        let mut r = Renderer::new_headless(pw, ph).expect("GPU");
        r.set_sky(&sim.sky);
        r.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
        r.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
        for _ in 0..40 { r.render(&view, &cam); }
        if sky == "clear" { day = r.stats.exposure }
        r.exposure.fixed = Some(if sky == "clear" { day } else { day * 0.33 });
        let bare = r.render(&view, &cam);
        lights.push((r, view, bare, sky));
    }

    let (head, strip, foot, gap) = (28u32, 16u32, 100u32, 4u32);
    let (iw, ih) = (2 * pw + gap, (head + 2 * (strip + ph) + foot).next_multiple_of(2));
    let tag = format!("{out}/figure_lab-round-{name}{}", if dead { "-dead" } else if rest { "-rest" } else if slope.is_some() { "-slope" } else { "" });
    let mut ff = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{iw}x{ih}"), "-r", &FPS.to_string(), "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "12", "-preset", "veryfast", "-movflags", "+faststart", &format!("{tag}.mp4")])
        .stdin(Stdio::piped()).spawn().expect("ffmpeg");
    let frames = (total * FPS as f32) as u32;
    let mut stats: [[Vec<(Do, Shape)>; 2]; 2] = Default::default();
    let mut sheet: Vec<Vec<u8>> = Vec::new();
    for n in 0..frames {
        let t = n as f32 / FPS as f32;
        let mut img = vec![0u8; (iw * ih * 4) as usize];
        for p in img.chunks_mut(4) { p.copy_from_slice(&[0x16, 0x14, 0x1a, 255]) }
        let (act, since, long, ..) = now(&legs, start, t);
        let foliage = if act == DeadWinter { winter.clone() } else { vec![] };
        let gone = match act { Dead => &rotting[0], _ => &rotting[1] };
        let day = if dead { format!("died in {}, day {} of {}", if act == Dead { "July" } else { "January" }, day_of(gone, since / long), gone.len() - 1) } else { String::new() };
        let said = match act { Dead | DeadWinter => day.as_str(), Down => "lies down", Up => "gets up", Circle => "turns round", Rest => "lying up", Sleep => "asleep", SitUp => "sits up", Toward => "toward us", Away => "away from us", FlyToward => "flies toward us", FlyAway => "flies away", Gone => "", _ => "" };
        text(&mut img, iw, 8, 7, &format!("{title}: {}", if said.is_empty() { format!("{act:?}").to_lowercase() } else { said.into() }), 2, [0xf0, 0xe8, 0xd8]);
        for (row, (r, view, _, sky)) in lights.iter_mut().enumerate() { for (q, label) in ["smooth", "held"].iter().enumerate() {
            r.hold_poses = q == 1;
            r.time_offset_s = t;
            r.set_figure_radii(1, radii.clone());
            let mut figs: Vec<Figure> = figure(sp, &base, &legs, start, t, q == 1).into_iter().collect();
            if dead { for f in &mut figs { let d = &gone[day_of(gone, since / long)]; *f = Figure { at: f.at, facing: f.facing, joints: std::mem::take(&mut f.joints), ..d.clone() }; f.joints = draw::joints(sp, f, &height) } }
            // Its silhouette: the same figure in one colour nothing else has.
            let magenta = [240, 30, 240];
            // (Darker on the legs, or a fox isn't one.)
            let one = |f: &Figure| Figure { colours: [magenta; 7], marks: f.marks.iter().map(|m| m.0).chain([Mark::Breast, Mark::EarTips]).map(|m| (m, if m == Mark::Legs { [90, 8, 90] } else { magenta })).collect(), ..f.clone() };
            r.set_living(Living { figures: figs.iter().map(one).collect(), foliage: foliage.clone(), ..Living::default() });
            let mask = r.render(view, &cam);
            r.set_living(Living { figures: figs.clone(), foliage: foliage.clone(), ..Living::default() });
            let px = r.render(view, &cam);
            if !figs.is_empty() { stats[row][q].push((act, silhouette_in(&px, &mask, pw))) }
            let (x, y) = (q as u32 * (pw + gap), head + row as u32 * (strip + ph));
            text(&mut img, iw, x + 6, y + 4, &format!("{label}, {}", if *sky == "clear" { "day" } else { "dusk" }), 1, [0xf0, 0xd0, 0x80]);
            blit(&mut img, iw, &px, pw, ph, x, y + strip);
        } }
        let lines = [
            "SHOWN: the game's renderer at its opening zoom, not enlarged. What it does, when and where is SCRIPTED, the same in all four; still world, trodden earth, level or a made-up bank cut through in front.",
            if dead { "Coat, size and decay each day from the wildlife sim, by its warmth and flies; sped up, nothing eating it. January's grass is mostly straw, as in the plant sim; earth and light are July's. Held: hand-drawn. CHOSEN: legs always away from us, or it looks to be standing." } else if rest { "Coat and size from the wildlife sim. Smooth: the body as it lay before. Held: hand-drawn pictures after field photos of the species, each kept still, lying down and getting up in one to three posed steps; a sleeper is always drawn from the side. EXAGGERATED: head and ears a little large." } else { match name {
                "hare" => "Size and coat from the wildlife sim (the measured fur made about twice as tawny, by eye). Held: poses kept about 1/12 s; sit-up and run in drawn poses, end-on views hand-drawn. EXAGGERATED: ears 1.4 times life with longer black tips, end-on views wider than life.",
                "fawn" => "Coat and size from the wildlife sim. Held: its measured body, each pose kept about 1/12 s; end-on views hand-drawn. EXAGGERATED: end-on views wider than life.",
                "tit" => "Size and coat from the wildlife sim. Held: hand-drawn pictures in flight and hopping, wingbeats slowed to be seen (real: about 22 a second, an estimate). EXAGGERATED: hops higher than life.",
                _ => "Coat and size from the wildlife sim. Held: poses kept about 1/12 s; crouch, leap and dive in drawn poses (smooth has none, and bounds along the ground). End-on views hand-drawn. EXAGGERATED: body 1.15 times life in the leap, ears 1.1, end-on views wider; leap length and height are guesses.",
            } },
            "Dusk is a low sun at a third of the day's exposure. Text overlaid.",
        ];
        let mut row = 0;
        for l in lines {
            let mut line = String::new();
            for word in l.split(' ').chain(std::iter::once("\n")) {
                if word == "\n" || line.len() + word.len() + 1 > (iw as usize - 12) / 8 { text(&mut img, iw, 6, ih - foot + 6 + 13 * row, &line, 1, [0xf0, 0xd0, 0x80]); row += 1; line.clear() }
                if !line.is_empty() { line.push(' ') }
                if word != "\n" { line.push_str(word) }
            }
        }
        assert!(row <= 7, "{row} lines of caption");
        ff.stdin.as_mut().unwrap().write_all(&img).unwrap();
        if n % 6 == 0 { sheet.push(img[(iw * (head + strip) * 4) as usize..(iw * (head + strip + ph) * 4) as usize].to_vec()) }
    }
    drop(ff.stdin.take());
    assert!(ff.wait().unwrap().success());
    // Every fifth of a second, day only, two columns.
    let rows = (sheet.len() as u32).div_ceil(2);
    let mut img = vec![0u8; ((2 * iw + 8) * ph * rows * 4) as usize];
    for (i, s) in sheet.iter().enumerate() { blit(&mut img, 2 * iw + 8, s, iw, ph, i as u32 % 2 * (iw + 8), i as u32 / 2 * ph) }
    write_png(&format!("{tag}-frames.png"), 2 * iw + 8, ph * rows, &img);
    // Whole: one piece. Key: its telling part shows an art pixel or more.
    // Against the bare earth's middle brightness.
    let ground: Vec<f32> = lights.iter().map(|(_, _, b, _)| { let i = ((ph / 2 * pw + pw / 3) * 4) as usize; let mut l: Vec<f32> = b[i..i + 400].chunks(4).map(|p| 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32).collect(); l.sort_by(f32::total_cmp); l[l.len() / 2] }).collect();
    println!("{name} light | act | frames | in one piece %, smooth held | key part shows %, smooth held | outline changed per frame %, smooth held");
    for (row, light) in ["day", "dusk"].iter().enumerate() {
        let mut acts: Vec<Do> = Vec::new();
        for (a, _) in &stats[row][0] { if !acts.contains(a) { acts.push(*a) } }
        for a in acts {
            let m = |q: usize| {
                let v: Vec<&Shape> = stats[row][q].iter().filter(|x| x.0 == a).map(|x| &x.1).filter(|x| x.area() > 0 && !x.own().iter().any(|p| p.0 == 0 || p.0 as usize == x.w - 1)).collect();
                let pct = |n: usize| 100 * n / v.len().max(1);
                let (dark, light) = (0.42 * ground[row], 2.0 * ground[row]);
                let key = v.iter().filter(|x| { let d = x.count(|l| l < dark) >= 4; let l = x.count(|l| l > light) >= 4; match sp { HARE_I => d, TIT_I if a == FlyAway => d, TIT_I => d && l, _ if a == Toward => d, _ => l } }).count();
                let ch: Vec<f32> = v.windows(2).map(|p| p[1].change(p[0])).collect();
                (v.len(), pct(v.iter().filter(|x| x.pieces() == 1).count()), pct(key), 100.0 * ch.iter().sum::<f32>() / ch.len().max(1) as f32)
            };
            let (o, n) = (m(0), m(1));
            if sp == TIT_I && row == 1 { let v: Vec<&Shape> = stats[1][1].iter().filter(|x| x.0 == a).map(|x| &x.1).collect(); println!("  dusk, held: light part alone {} %, dark part alone {} %", 100 * v.iter().filter(|x| x.count(|l| l > 2.0 * ground[1]) >= 4).count() / v.len(), 100 * v.iter().filter(|x| x.count(|l| l < 0.42 * ground[1]) >= 4).count() / v.len()); }
            if sp == HARE_I && row == 0 && matches!(a, Graze | Run) { for q in 0..2 { let mut w: Vec<i32> = stats[0][q].iter().filter(|x| x.0 == a).map(|x| x.1.own()).filter(|o| !o.is_empty() && !o.iter().any(|p| p.0 == 0 || p.0 as u32 == pw / SCALE - 1)).map(|o| (o.iter().map(|p| p.0).max().unwrap() - o.iter().map(|p| p.0).min().unwrap() + 1) / 2).collect(); w.sort(); w.dedup(); println!("  {a:?}, {}: lengths in art pixels {w:?}", ["smooth", "held"][q]) } }
            println!("{light} | {a:?} | {} | {} {} | {} {} | {:.0} {:.0}", o.0, o.1, n.1, o.2, n.2, o.3, n.3);
        }
    }
}
