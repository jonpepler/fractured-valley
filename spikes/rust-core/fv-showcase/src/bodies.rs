//! Every person and animal on screen is an fv-body body (WO24), simulated,
//! never a scripted pose (the lead's rule of 22 Dec 20:40).
//!
//! On the year clock the engine world isn't ticked between frames, so for
//! each frame each body is simulated in a **local window**: a box of the
//! engine world's own cells round where the mind (mind-lab) or the lab
//! (WO26) says it is, copied into a small `Sim` that is ticked for
//! `ticks` ticks with the body placed, told what to do (`Act::WalkTo`,
//! `Act::Posture`, `Act::Stand`) and stepped with `write_loads`, `Sim::step`
//! and `Bodies::step`, exactly as WO24 says. Its figure is drawn where the
//! body stands at the end. The window is thrown away: nothing flows back to
//! the engine world, the minds or the lab (a seam, listed in the design note).
//!
//! What fv-body can't do yet is left out, not faked: dead animals (no
//! carcass body yet). Those are counted, not drawn.

use crate::scale::{S, M2C};
use fv_body::wild::Posture;
use fv_body::{Act, Bodies};
use fv_body::body::Build;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::world::World;
use fv_draw::Figure;

/// What the mind or the lab wants this body to be doing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Want {
    Stand,
    /// Walking or running at this speed (mm/s), along `heading`.
    Move(i64),
    Pose(Posture),
}

#[derive(Clone, Debug)]
pub struct Actor {
    /// A stable id (for colours, and the renderer's per-figure radii).
    pub key: u64,
    pub build: Build,
    /// Where the mind or lab says it is, engine cells (x, y).
    pub at: [f32; 2],
    /// Radians, x axis = 0.
    pub heading: f32,
    pub want: Want,
    /// For a walk in a real-time clip: where the mind has it at its next
    /// tick (engine cells), if known; else it walks on along its heading.
    pub goal: Option<[f32; 2]>,
    /// Colours and marks to draw it in (view only).
    pub colours: Option<[[u8; 3]; 7]>,
    pub marks: Vec<(fv_draw::Mark, [u8; 3])>,
}

/// Half the window's width (cells) and its height above the lowest ground in it.
pub const HALF: usize = 14 * S;
pub const ABOVE: usize = 22 * S;

/// Simulates each actor in its own window of `w` for `ticks` ticks under
/// `sky`; returns the figures in engine cells.
pub fn simulate(w: &World, sky: Sky, actors: &[Actor], ticks: u32, tick0: u64) -> Vec<Figure> {
    actors.iter().filter_map(|a| one(w, sky, a, ticks, tick0)).collect()
}

fn one(w: &World, sky: Sky, a: &Actor, ticks: u32, tick0: u64) -> Option<Figure> {
    let (cx, cy) = (a.at[0].round() as i64, a.at[1].round() as i64);
    let side = 2 * HALF as i64;
    let x0 = (cx - HALF as i64).clamp(0, w.nx as i64 - side);
    let y0 = (cy - HALF as i64).clamp(0, w.ny as i64 - side);
    // The window's floor: a few cells under the lowest top solid in it.
    let top = |x: usize, y: usize| (0..w.nz).rev().find(|&z| { let s = w.get(x, y, z).substance; s != fv_core::substance::NONE && s != fv_core::substance::GRASS && s != fv_core::substance::LEAVES }).unwrap_or(0);
    let mut lo = usize::MAX;
    for y in y0 as usize..(y0 + side) as usize { for x in x0 as usize..(x0 + side) as usize { lo = lo.min(top(x, y)) } }
    let z0 = lo.saturating_sub(4 * S);
    let nz = (ABOVE + 8 * S).min(w.nz - z0);
    let mut b = World::new(side as usize, side as usize, nz, w.seed, fv_core::units::celsius(10));
    b.subs = w.subs.clone();
    for z in 0..nz { for y in 0..side as usize { for x in 0..side as usize {
        b.set(x, y, z, *w.get(x0 as usize + x, y0 as usize + y, z0 + z));
    }}}
    let mut sim = Sim::new(b, sky);
    sim.world.tick = tick0;
    // Start it so it ends near where the mind says it is: a walker starts
    // behind, along its heading, by the distance it covers in the window.
    let (lx, ly) = ((cx - x0) as f32, (cy - y0) as f32);
    let (hx, hy) = (a.heading.cos(), a.heading.sin());
    let back = match a.want { Want::Move(v) => (v as f32 / 1000.0 * ticks as f32 * 0.05 * M2C * 0.6).min(HALF as f32 - 3.0), _ => 0.0 };
    let (sx, sy) = ((lx - hx * back).clamp(2.0, side as f32 - 3.0), (ly - hy * back).clamp(2.0, side as f32 - 3.0));
    let mut bodies = Bodies::default();
    let id = bodies.place(sx as i64, sy as i64, nz as i64 - 2, a.build, &sim.world);
    if let Some(body) = bodies.get_mut(id) { body.facing = [(hx * 1000.0) as i64, (hy * 1000.0) as i64] }
    // Let it land and stand before it is told anything.
    for _ in 0..4 { bodies.write_loads(&mut sim.world); sim.step(); bodies.step(&mut sim); }
    match a.want {
        Want::Stand => { bodies.act(id, Act::Stand, &mut sim); }
        Want::Move(v) => {
            let um = fv_body::units::CELL as f32;
            let goal = [((sx + hx * (HALF as f32 - 2.0)).clamp(1.0, side as f32 - 2.0) * um) as i64, ((sy + hy * (HALF as f32 - 2.0)).clamp(1.0, side as f32 - 2.0) * um) as i64];
            bodies.act(id, Act::WalkTo { goal, speed: fv_body::units::mm_s(v) }, &mut sim);
        }
        Want::Pose(p) => {
                // Sitting and lying need open ground along the heading: a mind's
                // heading means nothing to a sleeper, so try the four quarters.
                for q in 0..4 {
                    if q > 0 { if let Some(body) = bodies.get_mut(id) { let f = body.facing; body.facing = [-f[1], f[0]] } }
                    if bodies.act(id, Act::Posture(p), &mut sim) != Some(fv_body::body::Outcome::Refused) { break }
                }
            }
    }
    // Settling into a posture takes up to 60 ticks (lying down), so posed bodies get longer.
    let n = if matches!(a.want, Want::Pose(_)) { ticks.max(60) } else { ticks };
    for _ in 0..n { bodies.write_loads(&mut sim.world); sim.step(); bodies.step(&mut sim); }
    let mut f = bodies.figures(Some(&sim.world), sim.world.tick, 0.0).into_iter().next()?;
    let off = [x0 as f32, y0 as f32, z0 as f32];
    for k in 0..3 { f.at[k] += off[k] }
    for j in &mut f.joints { for k in 0..3 { j[k] += off[k] } }
    f.id = a.key;
    if let Some(c) = a.colours { f.colours = c }
    if !a.marks.is_empty() { f.marks = a.marks.clone() }
    Some(f)
}
