//! People and animals walking about a small grass field, drawn from
//! stand-in poses (`fv_draw::standin`), recorded to PNG stills and an mp4.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!   cargo run --release -p fv-render --example living -- --sky day --out DIR
//!
//! Options (all optional):
//!   --scene S         walkers (people, deer, crows; default) or wildlife
//!                     (roe, hares, foxes and great tits, with their shapes
//!                     and markings, every way they move or rest) or pond
//!                     (trout, a deer, a person and a gull swimming) or
//!                     contest (two people square up, threaten, shove, and
//!                     one runs off; onlookers alert; people carrying a
//!                     stick, food and a bundle) or lineup (the same
//!                     person standing, alert, displaying, threatening and
//!                     striking, in a row, seen side on and from in front)
//!   --sky day|night|moon  afternoon sun, a clear moonless night, or a clear
//!                     night under a full moon (default day)
//!   --ticks N         ticks to simulate and draw (50 ms each), default 240
//!   --scale N         screen pixels per sprite pixel for the video, default 3
//!   --fps N           video frame rate, default 20
//!   --stills N        close-up PNG stills (scale 4) spread over the run, default 6
//!   --still-at A,B,… close-up stills at these ticks instead
//!   --focus X,Y,Z     the close-ups' centre cell, default 30,34,8
//!   --close-scale N   the close-ups' scale, default 4
//!   --strip           also save the first 24 close-up frames (for checking a gait)
//!   --strip-at N      the same, 24 frames from tick N
//!   --bench           instead: time frames with 0, 10 and 100 figures
//!   --out DIR         output directory
//! Writes DIR/living_<scene>-<sky>.mp4, DIR/living_<scene>-<sky>-tNNNN.png
//! (close-ups) and DIR/living_<scene>-<sky>-wide-tNNNN.png. Runs the
//! simulation twice, with figures drawn and with nothing drawn, and checks
//! the world's hash is the same (drawing never changes the simulation).

use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::view::Viewer;
use fv_draw::standin::{self, Colours, DEER, CROW};
use fv_draw::{Figure, Held, HeldShape, Hint, Living, Mark, Plan, Shape};
use fv_render::{Camera, Renderer};
use std::f32::consts::PI;
use std::io::Write;
use std::process::{Command as Process, Stdio};
use std::time::Instant;

const N: usize = 64;
const NZ: usize = 24;
/// The soil's top: feet stand here, among the grass blades (z 4 … 5).
const GROUND: f32 = 4.0;

fn world() -> fv_core::world::World {
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(N, N, NZ, 7, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 400, t, &subs);
    let stone = Cell::solid_of(STONE, 1000, 2, t, &subs);
    let wood = Cell::solid_of(WOOD, 1000, 120, t, &subs);
    for y in 0..N { for x in 0..N { for z in 0..4 { w.set(x, y, z, soil) } w.set(x, y, 4, grass) } }
    // A trodden patch of bare earth in the middle, where feet show.
    let air = Cell::air(t, &subs);
    for y in 30..46 { for x in 20..40 { if (x as i32 - 30).pow(2) * 16 / 25 + (y as i32 - 38).pow(2) < 64 { w.set(x, y, 4, air) } } }
    // A low dry-stone wall (30 cm) a person walks behind, and a post.
    for x in 10..46 { for y in 24..26 { for z in 4..7 { w.set(x, y, z, stone) } } }
    for x in 44..46 { for y in 26..34 { for z in 4..7 { w.set(x, y, z, stone) } } }
    for z in 4..20 { for y in 48..50 { for x in 16..18 { w.set(x, y, z, wood) } } }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

/// The pond scene's ground: soil to z 12 (grass on top), the pond's
/// surface half a cell below the brim.
const BANK: usize = 12;
const SURFACE: f32 = 11.5;

/// A field with a pond up to 1 m deep in the middle, as in the pond
/// example (a bowl of soil, open water most of the way up).
fn pond_world() -> fv_core::world::World {
    let t = fv_core::units::celsius(15);
    let mut w = fv_core::world::World::new(N, N, NZ, 7, t);
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 300, t, &subs);
    let grass = Cell::solid_of(GRASS, 1000, 400, t, &subs);
    let (rx, ry, deep) = (20.0f32, 14.0f32, 10.0f32);
    for y in 0..N { for x in 0..N {
        let r2 = ((x as f32 + 0.5 - 32.0) / rx).powi(2) + ((y as f32 + 0.5 - 32.0) / ry).powi(2);
        let depth = if r2 < 1.0 { (deep * (1.0 - r2)).round() as usize } else { 0 };
        let top = BANK - depth;
        for z in 0..top { w.set(x, y, z, soil) }
        if depth == 0 { w.set(x, y, BANK, grass); continue }
        for z in top..BANK { w.set(x, y, z, Cell::puddle_um(if z + 1 == BANK { 50_000 } else { 100_000 }, t, &subs)) }
    }}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    w
}

/// Swimmers in and on the pond: trout below the surface and one just under
/// it, a deer and a person swimming, a gull riding the water.
fn pond(t: f32) -> Vec<Figure> {
    let at = |z: f32| move |_: f32, _: f32| z;
    let (surface, below, near) = (at(SURFACE), at(SURFACE - 2.5), at(SURFACE - 0.6));
    let mut v = Vec::new();
    for (id, c, r, z) in [(1u64, [26.0, 30.0], 5.0, &below as standin::Ground), (2, [38.0, 34.0], 4.0, &below), (3, [32.0, 26.0], 6.0, &near)] {
        let ring = standin::circle(c, r, id as f32, id % 2 == 0);
        v.push(standin::along_on(id, Plan::Fish, &ring, t, 3.0, Hint::Swim, Shape::default(), standin::TROUT, z));
    }
    let ring = standin::circle([32.0, 32.0], 8.0, 0.0, false);
    let mut deer = standin::along_on(4, Plan::Quadruped, &ring, t, 15.0, Hint::Swim, standin::DEER_SHAPE, DEER, &surface);
    deer.marks = standin::DEER_MARKS.to_vec();
    v.push(deer);
    v.push(standin::moving_on(5, Plan::Biped, [42.0, 28.0, SURFACE], 2.4, t, 17.0, Hint::Swim, dress(0xe8b896, 0x3f5f8a, 0x3a2618), &surface));
    let ring = standin::circle([24.0, 36.0], 3.0, 0.0, true);
    v.push(standin::along_on(6, Plan::Bird, &ring, t, 4.5, Hint::Swim, Shape::default(), standin::GULL, &surface));
    // One on the bank for comparison: a deer standing at the water's edge.
    v.push(standin::quadruped(7, [8.0, 40.0, BANK as f32], 0.3, t, Hint::Graze, DEER));
    v
}

/// Walk from `from` toward `to` starting at `t0`, then stand facing on,
/// easing between standing and walking at each end.
fn walk_then_stand(id: u64, from: [f32; 2], to: [f32; 2], t0: f32, t: f32, c: Colours) -> Figure {
    let d = [to[0] - from[0], to[1] - from[1]];
    let heading = d[1].atan2(d[0]);
    let length = (d[0] * d[0] + d[1] * d[1]).sqrt();
    let (speed, _) = standin::gait(Plan::Biped, 17.0, Hint::Walk);
    let arrive = t0 + length / speed;
    let start = [from[0], from[1], GROUND];
    let end = [to[0], to[1], GROUND];
    if t < t0 {
        standin::stand(id, start, heading, t, c)
    } else if t < arrive {
        let walking = standin::walker(id, start, heading, t - t0, c);
        standin::changing(&standin::stand(id, start, heading, t, c), &walking, t - t0)
    } else {
        // Still in step for a moment as it stops: the walk carried on from
        // where it ends.
        let (u, v) = (d[0] / length, d[1] / length);
        let back = speed * (t - t0);
        let walking = standin::walker(id, [to[0] - u * back, to[1] - v * back, GROUND], heading, t - t0, c);
        standin::changing(&walking, &standin::stand(id, end, heading, t, c), t - arrive)
    }
}

/// A person along `path` in legs of (what they do, seconds): walking,
/// running or standing, each at its gait's speed, easing from one to the
/// next; after the last leg they stand where it ended.
fn legs_along(id: u64, path: standin::Path, legs: &[(Hint, f32)], t: f32, c: Colours) -> Figure {
    let flat = |_: f32, _: f32| GROUND;
    let speed = |h: Hint| standin::gait(Plan::Biped, 17.0, h).0;
    // The body doing `h` with `d` cells travelled at time `t`.
    let posed = |h: Hint, d: f32| {
        let shift = d - speed(h) * t;
        standin::along_on(id, Plan::Biped, &|s: f32| path(s + shift), t, 17.0, h, Shape::default(), c, &flat)
    };
    let (mut d, mut t0, mut prev) = (0.0, 0.0, None);
    for &(h, dur) in legs.iter().chain([(Hint::Stand, f32::INFINITY)].iter()) {
        if t < t0 + dur {
            let here = d + speed(h) * (t - t0);
            let now = posed(h, here);
            return match prev { Some(p) => standin::changing(&posed(p, here), &now, t - t0), None => now };
        }
        d += speed(h) * dur;
        t0 += dur;
        prev = Some(h);
    }
    unreachable!()
}

/// A person's colours: skin, clothes, hair (sRGB); dark shoes.
fn dress(skin: u32, cloth: u32, hair: u32) -> Colours {
    let c = |v: u32| [(v >> 16) as u8, (v >> 8) as u8, v as u8];
    [c(skin), c(cloth), c(hair), [0; 3], [0; 3], [0; 3], [0x2a, 0x22, 0x1c]]
}

/// Every figure at `t` seconds.
fn cast(t: f32) -> Vec<Figure> {
    let flat = |_: f32, _: f32| GROUND;
    let mut v = vec![
        // Two walk across the field, one behind the wall.
        walk_then_stand(1, [6.0, 44.0], [58.0, 40.0], 0.3, t, dress(0xe8b896, 0x3f5f8a, 0x3a2618)),
        walk_then_stand(2, [40.0, 62.0], [36.0, 30.0], 1.0, t, dress(0x8a583a, 0x9a342c, 0x1e1612)),
        // One follows a long curve below the wall: walks, breaks into a run,
        // walks again and stops.
        legs_along(3, &standin::circle([32.0, 70.0], 54.0, -PI / 2.0 - 0.47, false), &[(Hint::Stand, 0.4), (Hint::Walk, 1.6), (Hint::Run, 0.4), (Hint::Walk, 0.4)], t, dress(0xd9a076, 0xc8b88e, 0xc09858)),
        // One sits by the post, one stands and looks about.
        standin::moving_on(4, Plan::Biped, [22.0, 52.0, GROUND], 0.75 * PI, t, 17.0, Hint::Rest, dress(0xb07852, 0x56783c, 0x1e1612), &flat),
        standin::stand(5, [28.0, 36.0, GROUND], 0.3, t, dress(0xf1c29b, 0x6a5480, 0x9a948e)),
        // A deer walks in a ring, another grazes, a third trots past.
        {
            // This one walks round and round, clockwise.
            let round = standin::circle([40.0, 50.0], 13.0, PI, true);
            let mut f = standin::along_on(6, Plan::Quadruped, &round, t, 15.0, Hint::Walk, standin::DEER_SHAPE, DEER, &flat);
            f.marks = standin::DEER_MARKS.to_vec();
            f
        },
        standin::quadruped(7, [60.0, 58.0, GROUND], 2.6, t, Hint::Graze, DEER),
        standin::quadruped(8, [-12.0, 6.0, GROUND], 0.0, t % 4.0, Hint::Run, DEER),
        // One lies in the grass, one stands alert, one bounds away.
        standin::quadruped(12, [54.0, 12.0, GROUND], 2.0, t, Hint::Rest, DEER),
        standin::quadruped(13, [58.0, 22.0, GROUND], 2.4, t, Hint::Alert, DEER),
        standin::quadruped(14, [36.0, -10.0, GROUND], PI / 2.0, t % 3.0, Hint::Flee, DEER),
        // A crow circles; another pecks on the wall.
        standin::bird_flying(9, [32.0, 32.0, GROUND + 26.0], 18.0, 40.0, t, 4.5, CROW),
        standin::bird_perched(10, [30.0, 25.0, 7.0], 1.2 + (t * 0.3).floor() * 0.8, t, 4.5, Hint::Graze, CROW),
    ];
    // A far deer sent without joints: the renderer poses it from its hint.
    let (speed, period) = standin::gait(Plan::Quadruped, 15.0, Hint::Walk);
    let x = 60.0 - speed * t;
    v.push(Figure { id: 11, plan: Plan::Quadruped, at: [x, 2.0, GROUND], joints: vec![], hint: Hint::Walk, phase: ((t / period).fract() * 256.0) as u8, size: 15.0, colours: DEER, facing: [-1.0, 0.0], ..Figure::default() });
    // Off the edge of the field there's no ground to stand on: leave those out.
    v.retain(|f| (0.0..N as f32).contains(&f.at[0]) && (0.0..N as f32).contains(&f.at[1]));
    v
}

/// The meadow animals of the wildlife work (roe, hare, fox, great tit),
/// with their shapes and markings, every way they can be drawn.
fn wildlife(t: f32) -> Vec<Figure> {
    let flat = |_: f32, _: f32| GROUND;
    // Shapes and markings as the wildlife simulation sends them (WO26's
    // `draw.rs`); the roe's coat in the greyer brown suggested to it, so it
    // reads apart from the foxes. No black head mark on the hares (WO26
    // sends one for the ear tips, but it darkens the whole head).
    const ROE: Colours = [[0; 3], [0; 3], [0; 3], [0x80, 0x5e, 0x44], [0; 3], [0; 3], [0x2a, 0x24, 0x20]];
    const HARE: Colours = [[0; 3], [0; 3], [0; 3], [0x8c, 0x6a, 0x46], [0; 3], [0; 3], [0x3a, 0x30, 0x2a]];
    const FOX: Colours = [[0; 3], [0; 3], [0; 3], [0xc8, 0x62, 0x1e], [0; 3], [0; 3], [0x22, 0x1c, 0x1a]];
    const TIT: Colours = [[0; 3], [0; 3], [0; 3], [0; 3], [0xe4, 0xd0, 0x3c], [0; 3], [0x5c, 0x66, 0x74]];
    let doe_shape = Shape { legs: 116, neck: 120, tail: 8, ears: 150, antlers: 0, girth: 90, bushy_tail: false };
    let roe_shape = Shape { antlers: 100, ..doe_shape };
    let hare_shape = Shape { legs: 100, neck: 70, tail: 50, ears: 230, antlers: 0, girth: 95, bushy_tail: false };
    let fox_shape = Shape { legs: 90, neck: 90, tail: 190, ears: 160, antlers: 0, girth: 85, bushy_tail: true };
    let roe_marks = vec![(Mark::Rump, [0xf2, 0xf0, 0xea]), (Mark::Face, [0x18, 0x16, 0x16])];
    let hare_marks = vec![(Mark::Belly, [0xee, 0xe8, 0xdc])];
    let fox_marks = vec![(Mark::TailTip, [0xf2, 0xf0, 0xea]), (Mark::Throat, [0xf2, 0xf0, 0xea]), (Mark::Belly, [0xec, 0xe6, 0xdc]), (Mark::Legs, [0x26, 0x1e, 0x1a])];
    let tit_marks = vec![(Mark::Head, [0x14, 0x14, 0x18]), (Mark::Back, [0x7a, 0x8c, 0x3c]), (Mark::Wings, [0x5a, 0x6a, 0x78])];
    let mk = |id: u64, start: [f32; 2], heading: f32, t: f32, size: f32, hint: Hint, shape: Shape, colours: Colours, marks: &Vec<(Mark, [u8; 3])>| {
        let mut f = standin::moving_shaped_on(id, Plan::Quadruped, [start[0], start[1], GROUND], heading, t, size, hint, shape, colours, &flat);
        f.marks = marks.clone();
        f
    };
    let mut v = vec![
        // A roe buck walks across, a doe grazes, another stands alert.
        mk(1, [4.0, 40.0], -0.1, t, 11.0, Hint::Walk, roe_shape, ROE, &roe_marks),
        mk(2, [40.0, 50.0], 2.8, t, 11.0, Hint::Graze, doe_shape, ROE, &roe_marks),
        mk(3, [48.0, 30.0], 2.2, t, 11.0, Hint::Alert, doe_shape, ROE, &roe_marks),
        // Hares: one hops along, one rests, one grazes, one bolts.
        mk(4, [10.0, 20.0], 0.3, t % 5.0, 6.0, Hint::Hop, hare_shape, HARE, &hare_marks),
        mk(5, [26.0, 30.0], 1.0, t, 6.0, Hint::Rest, hare_shape, HARE, &hare_marks),
        mk(13, [24.0, 46.0], 2.4, t, 6.0, Hint::Graze, hare_shape, HARE, &hare_marks),
        mk(6, [2.0, 56.0], -0.2, t % 2.0, 6.0, Hint::Flee, hare_shape, HARE, &hare_marks),
        // Foxes: one trots, one eats, one sleeps curled (clear of the
        // bolting hare's path, so the two don't merge into one shape).
        mk(7, [6.0, 10.0], 0.6, t % 3.0, 7.0, Hint::Run, fox_shape, FOX, &fox_marks),
        mk(8, [34.0, 18.0], 2.0, t, 7.0, Hint::Eat, fox_shape, FOX, &fox_marks),
        mk(9, [14.0, 34.0], 0.5, t, 7.0, Hint::Sleep, fox_shape, FOX, &fox_marks),
    ];
    // Great tits: two hop and peck on the ground, one flies over.
    for (id, at, hint) in [(10, [30.0, 40.0], Hint::Hop), (11, [33.0, 42.0], Hint::Eat)] {
        let mut f = standin::moving_shaped_on(id, Plan::Bird, [at[0], at[1], GROUND], 0.4 + id as f32, t % 4.0, 1.4, hint, Shape::default(), TIT, &flat);
        f.marks = tit_marks.clone();
        v.push(f);
    }
    let mut f = standin::bird_flying(12, [32.0, 32.0, GROUND + 14.0], 14.0, 30.0, t, 1.4, TIT);
    f.marks = tit_marks.clone();
    v.push(f);
    v.retain(|f| (0.0..N as f32).contains(&f.at[0]) && (0.0..N as f32).contains(&f.at[1]));
    v
}

/// The contest scene's beats (seconds): squaring up, threatening, shoving
/// (each shoving on its own beat, half a cycle apart), then one runs.
const THREAT_AT: f32 = 3.0;
const STRIKE_AT: f32 = 6.0;
const FLEE_AT: f32 = 9.6;

/// Two people face off on the bare patch, a couple look on, and others go
/// by carrying things.
fn contest(t: f32) -> Vec<Figure> {
    let flat = |_: f32, _: f32| GROUND;
    let still = |id: u64, at: [f32; 2], heading: f32, hint: Hint, t: f32, c: Colours| standin::moving_on(id, Plan::Biped, [at[0], at[1], GROUND], heading, t, 17.0, hint, c, &flat);
    let strike_period = standin::gait(Plan::Biped, 17.0, Hint::Strike).1;
    // One rival: what they do at `t` and when they began it, eased from
    // what they did before.
    let rival = |id: u64, at: [f32; 2], heading: f32, offset: f32, flees: bool, c: Colours| {
        let beats = [(0.0, Hint::Display), (THREAT_AT, Hint::Threat), (STRIKE_AT, Hint::Strike), (FLEE_AT, if flees { Hint::Flee } else { Hint::Display })];
        let k = beats.iter().rposition(|b| t >= b.0).unwrap_or(0);
        // The strike cycle starts at its own beat, `offset` cycles in.
        let pose = |hint: Hint| {
            let tt = if hint == Hint::Strike { t - STRIKE_AT + offset * strike_period } else { t };
            if hint == Hint::Flee {
                // Turns and runs off, away from the other.
                standin::moving_on(id, Plan::Biped, [at[0], at[1], GROUND], heading + PI * 0.8, t - FLEE_AT, 17.0, Hint::Flee, c, &flat)
            } else {
                still(id, at, heading, hint, tt, c)
            }
        };
        let now = pose(beats[k].1);
        if k == 0 { now } else { standin::changing(&pose(beats[k - 1].1), &now, t - beats[k].0) }
    };
    let mut v = vec![
        // Facing along the screen, so their leans show side on.
        rival(1, [24.0, 44.0], -PI / 4.0, 0.0, false, dress(0xd9a076, 0x3f5f8a, 0x3a2618)),
        rival(2, [32.5, 35.5], 0.75 * PI, 0.5, true, dress(0x8a583a, 0x9a342c, 0x1e1612)),
        // Onlookers either side, alert, facing the fight.
        still(3, [10.0, 52.0], -0.45, Hint::Alert, t, dress(0xf1c29b, 0x6a5480, 0x9a948e)),
        still(4, [46.0, 30.0], 2.7, Hint::Alert, t, dress(0xb07852, 0x56783c, 0x1e1612)),
    ];
    // Passers-by: one with a stick in the left hand, one with food in
    // each hand, one with a bundle under the right arm.
    let carry = |mut f: Figure, left: Option<Held>, right: Option<Held>| { f.held = [left, right]; f };
    let stick = Held { size: 9.0, colour: [0x7a, 0x58, 0x34], shape: HeldShape::Stick };
    let food = Held { size: 2.6, colour: [0xc8, 0x8a, 0x3a], shape: HeldShape::Lump };
    let bundle = Held { size: 7.0, colour: [0x7c, 0x60, 0x48], shape: HeldShape::Body };
    v.push(carry(walk_then_stand(5, [2.0, 66.0], [12.0, 58.0], 0.0, t, dress(0xe8b896, 0xc8b88e, 0x6a4424)), Some(stick), None));
    v.push(carry(walk_then_stand(6, [63.0, 32.0], [52.0, 40.0], 0.5, t, dress(0x5e3b26, 0x3f5f8a, 0x1e1612)), Some(food), Some(food)));
    v.push(carry(walk_then_stand(7, [63.0, 62.0], [50.0, 56.0], 1.0, t, dress(0xf1c29b, 0x56783c, 0xc09858)), None, Some(bundle)));
    v.retain(|f| (0.0..N as f32).contains(&f.at[0]) && (0.0..N as f32).contains(&f.at[1]));
    v
}

/// Side by side for comparing: standing, alert, displaying, threatening,
/// and striking drawn back and at contact (the strike's phase held), in
/// a row facing along the screen and a row facing the viewer.
fn lineup(t: f32) -> Vec<Figure> {
    let flat = |_: f32, _: f32| GROUND;
    let strike = standin::gait(Plan::Biped, 17.0, Hint::Strike).1;
    let poses = [(Hint::Stand, t), (Hint::Alert, t), (Hint::Display, t), (Hint::Threat, t), (Hint::Strike, 0.0), (Hint::Strike, 0.5 * strike)];
    let mut v = Vec::new();
    for (row, heading) in [(0.0f32, -PI / 4.0), (1.0, PI / 4.0)] {
        for (k, &(hint, tt)) in poses.iter().enumerate() {
            let s = k as f32 * 8.0 - 20.0;
            let at = [32.0 + s * 0.7071 + row * 14.0 + 2.0, 32.0 - s * 0.7071 + row * 14.0 + 2.0, GROUND];
            v.push(standin::moving_on(10 * row as u64 + k as u64, Plan::Biped, at, heading, tt, 17.0, hint, standin::person_colours(3 + row as u64), &flat));
        }
    }
    v
}

struct Args { scene: String, sky: String, ticks: u64, scale: u32, fps: u32, stills: u64, bench: bool, out: String, focus: [i32; 3], close_scale: u32, strip: bool, strip_at: u64, still_at: Vec<u64> }

fn args() -> Args {
    let mut a = Args { scene: "walkers".into(), sky: "day".into(), ticks: 240, scale: 3, fps: 20, stills: 6, bench: false, out: "render".into(), focus: [30, 34, 8], close_scale: 4, strip: false, strip_at: 0, still_at: Vec::new() };
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < raw.len() {
        let value = raw.get(i + 1).cloned().unwrap_or_default();
        let num = || value.parse::<u64>().unwrap_or_else(|_| panic!("{} needs a number", raw[i]));
        match raw[i].as_str() {
            "--sky" => a.sky = value.clone(),
            "--scene" => a.scene = value.clone(),
            "--ticks" => a.ticks = num(),
            "--scale" => a.scale = num().max(1) as u32,
            "--fps" => a.fps = num() as u32,
            "--stills" => a.stills = num(),
            "--out" => a.out = value.clone(),
            "--bench" => { a.bench = true; i += 1; continue }
            "--strip" => { a.strip = true; i += 1; continue }
            "--strip-at" => { a.strip = true; a.strip_at = num() }
            "--still-at" => a.still_at = value.split(',').map(|x| x.parse().expect("--still-at a,b,…")).collect(),
            "--close-scale" => a.close_scale = num().max(1) as u32,
            "--focus" => { let v: Vec<i32> = value.split(',').map(|x| x.parse().expect("--focus x,y,z")).collect(); a.focus = [v[0], v[1], v[2]] }
            k => panic!("unknown option {k}"),
        }
        i += 2;
    }
    a
}

fn main() {
    let a = args();
    let sky = match a.sky.as_str() { "night" => Sky::NIGHT, "moon" => Sky::moon(), "day" => Sky::afternoon(), s => panic!("--sky is day, night or moon, not {s:?}") };
    std::fs::create_dir_all(&a.out).expect("make output directory");
    if a.bench { return bench(sky) }
    let tag = format!("living_{}-{}", a.scene, a.sky);
    let cast: fn(f32) -> Vec<Figure> = match a.scene.as_str() { "wildlife" => wildlife, "walkers" => cast, "pond" => pond, "contest" => contest, "lineup" => lineup, s => panic!("--scene is walkers, wildlife, pond, contest or lineup, not {s:?}") };
    let world = if a.scene == "pond" { pond_world } else { world };
    let mut sim = Sim::new(world(), sky);
    let mut viewer = Viewer::new();
    viewer.blend = 0.1;
    let native = (2 * (N * 2) + 16, N * 2 + 40);
    let (w, h) = ((native.0 as u32 * a.scale).next_multiple_of(2), (native.1 as u32 * a.scale).next_multiple_of(2));
    let wide_cam = Camera { centre: [N as i32 / 2, N as i32 / 2, 8], scale: a.scale };
    let mut wide = Renderer::new_headless(w, h).expect("GPU");
    let (cw, ch) = (560, 400);
    let close_cam = Camera { centre: a.focus, scale: a.close_scale };
    let mut close = Renderer::new_headless(cw, ch).unwrap();
    for r in [&mut wide, &mut close] {
        r.exposure.sky_w_m2 = Some((sim.sky.sun_w_m2 + sim.sky.sky_w_m2) as f32);
        r.sky_light_w_m2 = Some(sim.sky.sky_w_m2 as f32);
        r.set_sky(&sim.sky);
    }
    let path = format!("{}/{tag}.mp4", a.out);
    let mut video = Process::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &a.fps.to_string(), "-i", "-",
               "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16", "-preset", "veryfast", &path])
        .stdin(Stdio::piped()).spawn().expect("start ffmpeg");
    let still_every = if a.stills > 0 { (a.ticks / a.stills).max(1) } else { u64::MAX };
    let (mut render_s, mut frames) = (0.0, 0);
    // Let the light settle before the first frame.
    const WARM: u64 = 10;
    for tick in 0..WARM + a.ticks {
        sim.step();
        let view = viewer.view_sim(&sim);
        if tick < WARM { continue }
        let t = (tick - WARM) as f32 * 0.05;
        let living = Living { tick: sim.world.tick, figures: cast(t), ..Living::default() };
        let start = Instant::now();
        wide.set_living(living.clone());
        let px = wide.render(&view, &wide_cam);
        render_s += start.elapsed().as_secs_f64();
        frames += 1;
        video.stdin.as_mut().unwrap().write_all(&px).expect("write to ffmpeg");
        let k = tick - WARM;
        if a.strip && (a.strip_at..a.strip_at + 24).contains(&k) {
            close.set_living(living.clone());
            let cpx = close.render(&view, &close_cam);
            write_png(&format!("{}/{tag}-strip{k:02}.png", a.out), cw, ch, &cpx);
        }
        if if a.still_at.is_empty() { k % still_every == still_every / 2 } else { a.still_at.contains(&k) } {
            close.set_living(living);
            let cpx = close.render(&view, &close_cam);
            write_png(&format!("{}/{tag}-t{k:04}.png", a.out), cw, ch, &cpx);
            write_png(&format!("{}/{tag}-wide-t{k:04}.png", a.out), w, h, &px);
        }
    }
    drop(video.stdin.take());
    video.wait().expect("ffmpeg");
    let drawn = sim.hash();
    // The same run with nothing drawn at all.
    let mut bare = Sim::new(world(), sky);
    for _ in 0..WARM + a.ticks { bare.step() }
    println!("{path}");
    println!("hash {drawn:016x} with figures drawn, {:016x} without, after {} ticks", bare.hash(), WARM + a.ticks);
    assert_eq!(drawn, bare.hash(), "drawing changed the simulation");
    println!("render {:.1} ms/frame over {frames} frames ({w}×{h})", render_s * 1000.0 / frames as f64);
}

/// Frame times with 0, 10 and 100 figures (a mix of walkers, deer and
/// birds), over the same view.
fn bench(sky: Sky) {
    let mut sim = Sim::new(world(), sky);
    let mut viewer = Viewer::new();
    for _ in 0..5 { sim.step(); viewer.view_sim(&sim); }
    let view = viewer.view_sim(&sim);
    let native = (2 * (N * 2) + 16, N * 2 + 40);
    let (w, h) = (native.0 as u32 * 3, native.1 as u32 * 3);
    let mut r = Renderer::new_headless(w, h).expect("GPU");
    r.set_sky(&sky);
    let cam = Camera { centre: [N as i32 / 2, N as i32 / 2, 8], scale: 3 };
    let crowd = |n: usize, t: f32| -> Vec<Figure> {
        (0..n).map(|i| {
            let (x, y) = (4.0 + (i * 37 % 56) as f32, 4.0 + (i * 23 % 56) as f32);
            let heading = i as f32 * 1.3;
            match i % 4 {
                0 | 1 => standin::walker(i as u64, [x, y, GROUND], heading, t, standin::person_colours(i as u64)),
                2 => standin::quadruped(i as u64, [x, y, GROUND], heading, t, Hint::Walk, DEER),
                _ => standin::bird_flying(i as u64, [x, y, GROUND + 20.0], 10.0, 40.0, t, 4.5, CROW),
            }
        }).collect()
    };
    println!("{}×{} output (native {}×{}), GPU: {}", w, h, native.0, native.1, r.device().adapter_info().name);
    for n in [0usize, 10, 100] {
        let frames = 60;
        let (mut cpu, mut total, mut build) = (0.0, 0.0, 0.0);
        for k in 0..frames + 3 {
            let t = k as f32 * 0.05;
            let c0 = Instant::now();
            let figs = crowd(n, t);
            let pose = c0.elapsed().as_secs_f64();
            r.set_living(Living { figures: figs, ..Living::default() });
            let t0 = Instant::now();
            r.render(&view, &cam);
            if k >= 3 { cpu += pose; total += t0.elapsed().as_secs_f64(); build += r.stats.figure_cpu_us as f64 / 1e6; }
        }
        println!("{n:4} figures ({} bones+shadows): render {:.1} ms/frame (whole frame, GPU + readback), of which figure CPU {:.3} ms; stand-in posing {:.3} ms",
                 r.stats.bones, total * 1000.0 / frames as f64, build * 1000.0 / frames as f64, cpu * 1000.0 / frames as f64);
    }
}

fn write_png(path: &str, width: u32, height: u32, rgba: &[u8]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).expect("create png"));
    let mut enc = png::Encoder::new(file, width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(rgba)).expect("write png");
}
