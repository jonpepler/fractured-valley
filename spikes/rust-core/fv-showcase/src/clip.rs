//! Real-time clips: a window of the year's world round the camp, ticked at
//! the engine's own 50 ms (one frame per tick, so 20 frames a second is real
//! time), with every person and animal an fv-body body stepped in that same
//! world and the hearth lit by holding a flame to its kindling.
//!
//! The window is cut from the year run's world at the clip's day (its plants,
//! rot and ground as the slow clocks left them), and run on its own: nothing
//! goes back to the year run. Bodies are placed where the minds and the lab
//! put them at the clip's start, given what they are doing, and stepped every
//! tick; over a clip of seconds the minds (240 s and 15 s ticks) don't move on.

use crate::scale::{S, K, M2C, CELL_M, FACE_M2, C2CM};
use crate::bodies::{Actor, Want};
use fv_body::Act;
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::units::joules;
use fv_core::view::Viewer;
use fv_core::world::World;
use fv_game::Game;
use fv_render::{Camera, FigureLook, Renderer};
use std::io::Write;
use std::time::Instant;

pub struct Spec<'a> {
    pub name: String,
    pub out: String,
    /// The window: corner cell (x, y) in the year world, and its side.
    pub corner: [usize; 2],
    pub side: usize,
    pub sky: Sky,
    pub wind_mm_s: [i64; 2],
    pub weather: Option<fv_render::weather::Weather>,
    /// Kindling cells to hold a flame to (year-world cells), if the fire is lit.
    pub light: Vec<[usize; 3]>,
    /// Ticks before filming (the fire catching, bodies settling).
    pub preroll: u32,
    pub seconds: u32,
    /// Engine ticks per frame.
    pub speed: u32,
    pub scale: u32,
    pub view: [usize; 2],
    pub centre: [usize; 2],
    pub look: FigureLook,
    pub radii: Vec<(u64, Vec<(f32, f32)>)>,
    pub actors: Vec<Actor>,
    pub caption: String,
    pub caption2: &'a str,
    /// WO25's plant look for the window's grass and leaves (window cells).
    pub foliage: Vec<fv_draw::Leafy>,
    /// The living trees' branches and twigs, likewise.
    pub twigs: Vec<fv_draw::Twig>,
}

/// Visible light arriving at the top of the ground on rings round (hx, hy):
/// the sum of the bands, µJ in a tick on a 10 cm cell, and how many cells.
fn rings(sim: &Sim, hx: f32, hy: f32, radii: &[f32]) -> Vec<(i64, i64)> {
    let w = &sim.world;
    radii.iter().map(|&r| {
        let (mut sum, mut k) = (0i64, 0i64);
        for a in 0..32 {
            let th = a as f32 / 32.0 * std::f32::consts::TAU;
            let (x, y) = ((hx + r * th.cos()).round() as isize, (hy + r * th.sin()).round() as isize);
            if x < 0 || y < 0 || x as usize >= w.nx || y as usize >= w.ny { continue }
            let (x, y) = (x as usize, y as usize);
            let Some(z) = (0..w.nz).rev().find(|&z| w.get(x, y, z).substance != fv_core::substance::NONE) else { continue };
            // The light arriving at the ground's top face is counted in the air cell above it.
            for zz in [z, (z + 1).min(w.nz - 1)] {
                if let Some(l) = sim.light.incident.get(w.idx(x, y, zz)) { sum += l[0] + l[1] + l[2]; }
            }
            k += 1;
        }
        (sum, k)
    }).collect()
}

pub fn run(w: &World, s: Spec) {
    let t0 = Instant::now();
    let side = s.side;
    let nz = w.nz;
    let mut b = World::new(side, side, nz, w.seed, fv_core::units::celsius(10));
    b.subs = w.subs.clone();
    for z in 0..nz { for y in 0..side { for x in 0..side {
        b.set(x, y, z, *w.get(s.corner[0] + x, s.corner[1] + y, z));
    }}}
    let mut sim = Sim::new(b, s.sky);
    sim.flow.wind_mean = s.wind_mm_s;
    // FV_CHECKPOINT=FILE: save the window as cut, before bodies and the fire
    // (fv-core checkpoint), for profiling; FV_CHECKPOINT_ONLY=1 stops there.
    if let Ok(path) = std::env::var("FV_CHECKPOINT") {
        std::fs::write(&path, fv_core::checkpoint::export(&sim)).expect("write checkpoint");
        println!("clip: window checkpoint at tick {} written to {path}", sim.world.tick);
        if std::env::var("FV_CHECKPOINT_ONLY").is_ok() { return }
    }
    // (FV_TWIG_FIX, WO25's pending twig and leaf strengths, is gone: since
    // 56755a7 they are in the substances themselves, and setting the old
    // values would weaken kindling again.)
    let mut game = Game::new(sim);
    let (cx, cy) = (s.corner[0] as f32, s.corner[1] as f32);
    let mut ids = Vec::new();
    for a in &s.actors {
        let (x, y) = (a.at[0] - cx, a.at[1] - cy);
        if x < 2.0 || y < 2.0 || x >= side as f32 - 2.0 || y >= side as f32 - 2.0 { continue }
        let id = game.place_build(x as i64, y as i64, nz as i64 - 2, a.build, None);
        if let Some(body) = game.bodies_mut().unwrap().get_mut(id) { body.facing = [(a.heading.cos() * 1000.0) as i64, (a.heading.sin() * 1000.0) as i64] }
        ids.push((id, a.clone()));
    }
    for _ in 0..4 { game.tick(); }
    let um = fv_body::units::CELL as f32;
    // Walks with a mind goal start when filming starts (they stand through
    // the pre-roll), so the clip opens where the mind's line puts them.
    let mut later: Vec<(u64, [i64; 2], i64)> = Vec::new();
    for (id, a) in &ids {
        match a.want {
            Want::Stand => { game.act(*id, Act::Stand); }
            Want::Move(v) => {
                // Walk on along the mind's heading, to the window's edge at most.
                let (x, y) = (a.at[0] - cx, a.at[1] - cy);
                let (gx, gy) = match a.goal { Some(g) => (g[0] - cx, g[1] - cy), None => (x + a.heading.cos() * 6.0 * M2C, y + a.heading.sin() * 6.0 * M2C) };
                let goal = [(gx.clamp(2.0, side as f32 - 3.0) * um) as i64, (gy.clamp(2.0, side as f32 - 3.0) * um) as i64];
                // With a next-tick goal, walk at the pace that gets there in
                // the mind's 240 s tick: at least a slow stroll (0.5 m/s),
                // capped at a brisk walk (1.8 m/s), arriving late rather than
                // running (the lead's rule).
                // (With a goal, main has set the pace: the mind's whole line
                // in one tick, at most 1.8 m/s.)
                if a.goal.is_some() { game.act(*id, Act::Stand); later.push((*id, goal, v as i64)); }
                else { game.act(*id, Act::WalkTo { goal, speed: fv_body::units::mm_s(v) }); }
            }
            Want::Pose(p) => {
                // Sitting and lying need open ground along the heading: a mind's
                // heading means nothing to a sleeper, so try the four quarters,
                // facing away from the hearth first and toward it last, so a
                // sleeper by the fire doesn't lie with their head in it (lead, 28 Dec).
                let (hx, hy) = if s.light.is_empty() { (a.at[0] - cx, a.at[1] - cy) } else {
                    let n = s.light.len() as f32;
                    (s.light.iter().map(|c| c[0] as f32).sum::<f32>() / n - cx, s.light.iter().map(|c| c[1] as f32).sum::<f32>() / n - cy)
                };
                let (ax, ay) = (a.at[0] - cx - hx, a.at[1] - cy - hy);
                let away = if ax.abs() + ay.abs() < 1e-3 { [(a.heading.cos() * 1000.0) as i64, (a.heading.sin() * 1000.0) as i64] } else { let l = ax.hypot(ay); [(ax / l * 1000.0) as i64, (ay / l * 1000.0) as i64] };
                let quarters = [away, [-away[1], away[0]], [away[1], -away[0]], [-away[0], -away[1]]];
                let mut done = false;
                for f in quarters {
                    if let Some(body) = game.bodies_mut().unwrap().get_mut(*id) { body.facing = f }
                    if game.act(*id, Act::Posture(p)) != Some(fv_body::body::Outcome::Refused) { done = true; break }
                }
                // No room in any of the four quarters: the body is left standing,
                // which the mind didn't ask for. Say so, with what lies at the
                // soles' row within 1.5 m, so the cause can be found.
                if !done {
                    let mut what: std::collections::BTreeMap<String, u32> = Default::default();
                    let sim = game.sim();
                    if let Some(body) = game.bodies().and_then(|b| b.list.iter().find(|b| b.id == *id)) {
                        let c = body.feet_cell();
                        let r = (1.5 * M2C) as i64;
                        for y in c[1] - r..=c[1] + r { for x in c[0] - r..=c[0] + r {
                            if x < 0 || y < 0 || x >= sim.world.nx as i64 || y >= sim.world.ny as i64 || c[2] < 0 { continue }
                            let cell = sim.world.get(x as usize, y as usize, c[2] as usize);
                            *what.entry(if cell.substance == fv_core::substance::NONE { "open".into() } else { sim.world.subs[cell.substance as usize].name.to_string() }).or_default() += 1;
                        }}
                        println!("clip: figure {} wanted {p:?} but had no room in any direction, so it stands; at its soles' row (z {}) within 1.5 m: {what:?}", a.key, c[2]);
                    }
                }
            }
        }
    }
    // The hearth: lit as fv-core's campfire probe lights one (probe_campfire.rs):
    // a flame of 400 J a tick (8 kW) held to three kindling cells at the
    // bottom middle for 100 ticks (5 s).
    let t_start = game.sim().world.tick;
    let low = s.light.iter().map(|c| c[2]).min().unwrap_or(0);
    let mid = |c: &&[usize; 3]| { let (sx, sy) = (s.light.iter().map(|c| c[0]).sum::<usize>() as f32 / s.light.len().max(1) as f32, s.light.iter().map(|c| c[1]).sum::<usize>() as f32 / s.light.len().max(1) as f32); ((c[0] as f32 - sx).powi(2) + (c[1] as f32 - sy).powi(2)) as i64 };
    let mut bottom: Vec<&[usize; 3]> = s.light.iter().filter(|c| c[2] == low).collect();
    bottom.sort_by_key(|c| mid(c));
    for c in bottom.iter().take(3) {
        let (x, y) = (c[0] - s.corner[0], c[1] - s.corner[1]);
        for k in 0..100 {
            game.sim_mut().schedule(Scheduled { tick: t_start + k, peer: 0, seq: ((x as u32) << 8) | y as u32, command: Command::Heat { x: x as u16, y: y as u16, z: c[2] as u16, energy: joules(400) } });
        }
    }
    game.sim_mut().flames = Some(vec![]);
    let burning = |w: &World| { let mut n = 0; for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx { if w.get(x, y, z).lit { n += 1 } } } } n };
    let t = Instant::now();
    // FV_LIGHT_TRACE: the fire's heat release, kW, from the fall in the
    // window's chemical energy (less what gas carried over the edge), as
    // fv-core's fire_budget example measures it; averaged over 20 ticks.
    let trace = std::env::var("FV_LIGHT_TRACE").is_ok();
    let chem = |sim: &Sim| sim.totals().chemical - sim.books.edge_chemical();
    let (mut chem_last, mut hrr_sum, mut hrr_n) = (if trace { chem(game.sim()) } else { 0 }, 0.0f64, 0u32);
    let mut hrr_step = |sim: &Sim| if trace {
        let c = chem(sim);
        hrr_sum += (chem_last - c) as f64 * 1e-6 / 0.05 / 1000.0; hrr_n += 1; chem_last = c;
        if hrr_n == 20 { println!("light trace: tick {} fire heat release {:.1} kW (mean of the last 20 ticks)", sim.world.tick, hrr_sum / 20.0); hrr_sum = 0.0; hrr_n = 0 }
    };
    for k in 0..s.preroll {
        game.tick();
        let sim = game.sim();
        hrr_step(sim);
        if std::env::var("FV_LIGHT_TRACE").is_ok() && (k < 120 && k % 10 == 0 || k % 25 == 24) {
            let subs = sim.world.subs.clone();
            for c in bottom.iter().take(3) {
                let (x, y) = (c[0] - s.corner[0], c[1] - s.corner[1]);
                let e = sim.world.get(x, y, c[2]);
                println!("light trace: tick {k} cell {x},{y},{} sub {} water {} mg solid {:?} skin {:.0} C solid {:.0} C gas {:.0} C lit {}", c[2], e.substance, e.water.0 / 1000, e.solid, (e.surface_temperature(&subs).0 - 273_150) as f64 / 1000.0, (e.solid_temperature(&subs).0 - 273_150) as f64 / 1000.0, (e.gas_temperature().0 - 273_150) as f64 / 1000.0, e.lit);
            }
        }
        if k % 25 == 24 { println!("clip: preroll tick {} of {}, {} cells burning, {:.0} s", k + 1, s.preroll, burning(&sim.world), t.elapsed().as_secs_f64()) }
    }
    let preroll_s = t.elapsed().as_secs_f64();
    for (id, goal, v) in later { game.act(id, Act::WalkTo { goal, speed: fv_body::units::mm_s(v as _) }); }
    let sim = game.sim();
    println!("clip: 3 of {} kindling cells heated; {} cells burning after the preroll", s.light.len(), burning(&sim.world));
    {
        // How the burning cells lie (lead, 25 Dec: a wide fire's flames stay low): by level and by kind, and how wide.
        let w = &sim.world;
        let (mut lv, mut kinds) = (std::collections::BTreeMap::<usize, (usize, usize, usize, usize, usize)>::new(), std::collections::BTreeMap::<String, usize>::new());
        for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx { let e = w.get(x, y, z); if e.lit {
            let b = lv.entry(z).or_insert((0, usize::MAX, 0, usize::MAX, 0));
            b.0 += 1; b.1 = b.1.min(x); b.2 = b.2.max(x); b.3 = b.3.min(y); b.4 = b.4.max(y);
            *kinds.entry(format!("{:?}", e.substance)).or_default() += 1;
        } } } }
        for (z, (n, x0, x1, y0, y1)) in &lv { println!("clip: burning at level {z}: {n} cells over x {x0}..{x1}, y {y0}..{y1} ({:.1} x {:.1} m)", (x1 - x0 + 1) as f32 / M2C, (y1 - y0 + 1) as f32 / M2C) }
        println!("clip: burning by substance: {kinds:?}");
    }
    {
        // Soot in the burning cells (the flame's light comes from soot): the engine worker's ask.
        let w = &sim.world;
        let (mut soot, mut fuel, mut n, mut hot) = (0i64, 0i64, 0usize, 0i64);
        for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
            let c = w.get(x, y, z);
            if c.lit { soot += c.gas[fv_core::substance::Gas::Soot as usize].0; fuel += c.gas[fv_core::substance::Gas::Fuel as usize].0; n += 1; hot = hot.max(c.gas_temperature().0) }
        }}}
        println!("clip: in the {n} burning cells: soot {soot} µg, wood gas {fuel} µg, hottest gas {:.0} °C", (hot - 273_150) as f64 / 1000.0);
    }

    // Film.
    // The caption: a first line at full size, the rule's sentence smaller and wrapped.
    let (k, k2) = (s.scale as i32, (s.scale as i32 * 2 / 3).max(1));
    let rule = crate::wrap(s.caption2, (s.view[0] as u32 * s.scale) as i32 - 8 * k, k2);
    // (one more small line for the exposure note)
    let adapted_note = crate::wrap("exposure adapted (view only, as the eye adapts at night)", (s.view[0] as u32 * s.scale) as i32 - 8 * k, k2);
    let band = (14 * k + (rule.len() + adapted_note.len()) as i32 * 10 * k2) as u32;
    let (width, height) = ((s.view[0] as u32 * s.scale).next_multiple_of(2), (s.view[1] as u32 * s.scale).next_multiple_of(2));
    let mut r = Renderer::new_headless(width, height).expect("GPU");
    r.set_figure_look(s.look);
    r.min_figure_px = 0.0;
    r.exposure.adapt = true;
    r.set_sky(&s.sky);
    // The sky open water mirrors, as the year film gives it. Unset, the
    // renderer mirrors the scene's mean light instead, which at night is the
    // fire's, so a pond shone pale beside moonlit grass (lead, 28 Dec).
    r.sky_light_w_m2 = Some(s.sky.sky_w_m2 as f32);
    for (id, rad) in &s.radii {
        // Radii are keyed by the lab's ids; bodies take the actors' keys below.
        r.set_figure_radii(*id, Some(rad.clone()));
    }
    let (lx, ly) = (s.centre[0] - s.corner[0], s.centre[1] - s.corner[1]);
    let gz = (0..nz).rev().find(|&z| sim.world.get(lx, ly, z).substance != fv_core::substance::NONE).unwrap_or(0);
    let cam = Camera { centre: [lx as i32, ly as i32, gz as i32 + 6], scale: s.scale };
    let path = format!("{}/{}.mp4", s.out, s.name);
    let mut video = crate::encoder(&path, width, height + band, 20);
    let mut viewer = Viewer::new();
    let frames = s.seconds * 20;
    let (mut t_sim, mut t_draw) = (0.0, 0.0);
    // How far the hearth's light reaches, averaged over the filmed ticks.
    let radii: [f32; 6] = [3.0, 5.0, 10.0, 20.0, 30.0, 50.0].map(|r| r * K); // 0.3 to 5 m
    let nl = s.light.len().max(1) as f32;
    let (hx, hy) = (s.light.iter().map(|c| c[0] as f32).sum::<f32>() / nl - s.corner[0] as f32, s.light.iter().map(|c| c[1] as f32).sum::<f32>() / nl - s.corner[1] as f32);
    let mut acc = vec![(0i64, 0i64); radii.len()];
    // The eye's adaptation run on the first picture for 3 s of frames before
    // filming, so the clip starts settled (view only: the sim isn't stepped).
    {
        let v0 = viewer.view_sim(&sim);
        r.set_living(fv_draw::Living { tick: sim.world.tick, figures: game.bodies().map_or(Vec::new(), |b| b.figures(Some(&sim.world), sim.world.tick, 0.0)), foliage: s.foliage.clone(), twigs: s.twigs.clone(), ..Default::default() });
        for _ in 0..60 { let _ = r.render(&v0, &cam); }
    }
    let mut smoother = fv_body::pose::Smoother::default();
    // FV_CLIP_SETTLE=N: run and draw N frames before filming starts and
    // throw them away, so the view's light and the eye's exposure have
    // settled on the moving world by frame 0 (lead, 25 Dec: the calm night's
    // first 1.25 s changed brightness). The sim runs on through them.
    // Night clips settle 1.5 s by default (lead, 25 Dec); FV_CLIP_SETTLE overrides.
    let night = s.name.starts_with("showcase_clip_night");
    let settle: u32 = std::env::var("FV_CLIP_SETTLE").ok().and_then(|v| v.parse().ok()).unwrap_or(if night { 30 } else { 0 });
    if settle > 0 { println!("clip: {settle} frames ({:.2} s) run and drawn before filming, not kept", (settle * s.speed) as f32 / 20.0) }
    // FV_LIGHT_PROBE rings (lead, 25 Dec): the sim's light per tick over whole
    // rings round the hearth, flat tops and fire-facing sides, summed over the
    // first 50 kept frames.
    const RING_M: [f32; 5] = [1.0, 2.0, 3.0, 4.0, 6.0];
    const LM_PER_W: [f64; 3] = [80.0, 576.0, 95.0]; // fv-core fire_budget's
    // per ring, [flat bare, flat grass, fire-facing side]: (lux sum, cells, cells lit, most lux, infrared W/m² sum)
    let mut ring_acc = vec![[(0.0f64, 0u64, 0u64, 0.0f64, 0.0f64); 4]; RING_M.len()];
    let (mut glow_h_sum, mut glow_w_sum) = (0.0f64, 0.0f64);
    let mut ring_ticks = 0u32;
    let mut out_at_start = 0i128;
    if std::env::var("FV_LIGHT_PROBE").is_ok() {
        // Infrared too (lead): what each cell absorbs, kept by the light when asked (view only).
        game.sim_mut().light.record_bands = true;
        let sim = game.sim();
        println!("light probe: window box x 0..{}, y 0..{}, z 0..{} cells (all {} cm; no coarse ground in a clip window); light leaving the box is booked as leaving the world (rad.rs)", C2CM, sim.world.nx, sim.world.ny, sim.world.nz);
    }
    for g in 0..frames + settle {
        let keep = g >= settle;
        let f = g.saturating_sub(settle);
        let t = Instant::now();
        for _ in 0..s.speed { game.tick(); hrr_step(game.sim()) }
        let sim = game.sim();
        let view = viewer.view_sim(&sim);
        // FV_LIGHT_TRACE: each burning cell's own visible glow, which fv-render
        // draws a flame from above 0.005 W (WO28).
        if keep && std::env::var("FV_LIGHT_TRACE").is_ok() && f % 20 == 0 {
            let w = &sim.world;
            let (mut n, mut sum, mut top, mut over, mut hot, mut all_over) = (0, 0.0f32, 0.0f32, 0, -273.0f64, 0);
            let (mut kinds, mut subs_lit) = ([0usize; 4], std::collections::BTreeMap::<u8, usize>::new());
            let mut zs = std::collections::BTreeMap::<usize, (usize, f32, f64)>::new();
            for (i, c) in view.cells.iter().enumerate() {
                let g: f32 = c.glow.iter().sum();
                if g > 0.005 { all_over += 1 }
                let (x, y, z) = (i % view.nx, (i / view.nx) % view.ny, i / (view.nx * view.ny));
                let e = w.get(x, y, z);
                if e.lit { n += 1; sum += g; top = top.max(g); if g > 0.005 { over += 1 } hot = hot.max(e.gas_temperature().celsius_f64()); kinds[(c.kind as usize).min(3)] += 1; subs_lit.entry(e.substance).and_modify(|k| *k += 1).or_insert(1); zs.entry(z).and_modify(|k: &mut (usize, f32, f64)| { k.0 += 1; k.1 += g; k.2 = k.2.max(e.gas_temperature().celsius_f64()) }).or_insert((1, g, e.gas_temperature().celsius_f64())); if f == 0 && n <= 6 { println!("light trace: lit cell {x},{y},{z} substance {} kind {} glow {g:.4} W gas {:.0} C", e.substance, c.kind, e.gas_temperature().celsius_f64()) } }
            }
            // The burning fuel cells themselves, and the hottest gas over the
            // hearth's footprint (its kindling and logs, a cell beyond) level by level.
            let subs = w.subs.clone();
            for (i, c) in view.cells.iter().enumerate() {
                let (x, y, z) = (i % view.nx, (i / view.nx) % view.ny, i / (view.nx * view.ny));
                let e = w.get(x, y, z);
                if e.lit && c.kind != fv_core::view::AIR { println!("light trace: frame {f}: burning fuel {x},{y},{z} substance {} glow {:.3} W gas {:.0} C skin {:.0} C core {:.0} C fuel gas {} mg soot {} µg", e.substance, c.glow.iter().sum::<f32>(), e.gas_temperature().celsius_f64(), e.surface_temperature(&subs).celsius_f64(), e.solid_temperature(&subs).celsius_f64(), e.gas[fv_core::substance::Gas::Fuel as usize].0 / 1000, e.gas[fv_core::substance::Gas::Soot as usize].0) }
            }
            // (Not in a run with no fire: there is no hearth to look over.)
            if !s.light.is_empty() {
                let (x0, x1) = (s.light.iter().map(|c| c[0]).min().unwrap_or(0) - s.corner[0] - 1, s.light.iter().map(|c| c[0]).max().unwrap_or(0) - s.corner[0] + 1);
                let (y0, y1) = (s.light.iter().map(|c| c[1]).min().unwrap_or(0) - s.corner[1] - 1, s.light.iter().map(|c| c[1]).max().unwrap_or(0) - s.corner[1] + 1);
                let zlow = s.light.iter().map(|c| c[2]).min().unwrap_or(0);
                let mut levels = Vec::new();
                for z in zlow..(zlow + 10 * S).min(w.nz) {
                    let mut best = (-273.0f64, 0, 0);
                    for y in y0..=y1 { for x in x0..=x1 { let t = w.get(x, y, z).gas_temperature().celsius_f64(); if t > best.0 { best = (t, x, y) } } }
                    levels.push(format!("z{z} {:.0} C at {},{}", best.0, best.1, best.2));
                }
                println!("light trace: frame {f}: hottest gas over the hearth ({x0}..{x1}, {y0}..{y1}) by level: {}", levels.join("; "));
            }
            println!("light trace: frame {f}: lit cells by height z: (count, glow W, hottest gas C) {zs:?}");
            println!("light trace: frame {f}: lit cells by view kind [air, solid, porous, other] {kinds:?}; by substance {subs_lit:?}");
            println!("light trace: frame {f}: {n} lit cells, glow sum {sum:.4} W, most {top:.4} W, {over} lit over 0.005 W ({all_over} cells of any kind), hottest lit gas {hot:.0} C");
        }
        // FV_LIGHT_DUMP=PATH (WO28, 25 Dec): at the first kept frame, write a TSV
        // of the view's light per cell for the window x 100–128, y 90–128 (every
        // solid or porous cell) and for grass tops 45–75 cells from the hearth.
        if keep && f == 0 { if let Ok(path) = std::env::var("FV_LIGHT_DUMP") {
            let mut out = String::from("part\tx\ty\tz\tkind\tsubstance\tsparse\tleft\tlight_r\tlight_g\tlight_b\n");
            let (nx, ny, nz) = (view.nx, view.ny, view.nz);
            for z in 0..nz { for y in 0..ny { for x in 0..nx {
                let c = &view.cells[(z * ny + y) * nx + x];
                if c.kind == fv_core::view::AIR { continue }
                // The box: x0,x1,y0,y1 from FV_LIGHT_DUMP_BOX (default WO28's first ask, 100,128,90,128).
                let bx: Vec<usize> = std::env::var("FV_LIGHT_DUMP_BOX").ok().map(|v| v.split(',').filter_map(|t| t.parse().ok()).collect()).filter(|v: &Vec<usize>| v.len() == 4).unwrap_or(vec![100, 128, 90, 128]);
                let in_box = (bx[0]..=bx[1]).contains(&x) && (bx[2]..=bx[3]).contains(&y);
                let d = ((x as f32 - 60.0).powi(2) + (y as f32 - 64.0).powi(2)).sqrt(); // the hearth at window (60, 64) with --clip-centre 165,163
                let top = z + 1 >= nz || view.cells[((z + 1) * ny + y) * nx + x].kind == fv_core::view::AIR;
                let grass = c.substance == fv_core::substance::GRASS && top && (45.0..=75.0).contains(&d);
                if in_box || grass {
                    out += &format!("{}\t{x}\t{y}\t{z}\t{}\t{}\t{}\t{}\t{:.5}\t{:.5}\t{:.5}\n", if in_box { "box" } else { "grass" }, c.kind, sim.world.subs[c.substance as usize].name, c.sparse, c.left, c.light[0], c.light[1], c.light[2]);
                }
            }}}
            std::fs::write(&path, out).expect("light dump");
            println!("clip: light dump written to {path}");
        }}
        if keep && !s.light.is_empty() { for (a, r) in acc.iter_mut().zip(rings(&sim, hx, hy, &radii)) { a.0 += r.0; a.1 += r.1 } }
        t_sim += t.elapsed().as_secs_f64();
        let t = Instant::now();
        // Each blended from how it was last drawn, so none jumps from act to act.
        let mut figs = smoother.figures(game.bodies().map_or(&[], |b| &b.list[..]), Some(&sim.world), sim.world.tick, 0.0);
        for (fig, (_, a)) in figs.iter_mut().zip(&ids) {
            fig.id = a.key;
            if let Some(c) = a.colours { fig.colours = c }
            if !a.marks.is_empty() { fig.marks = a.marks.clone() }
        }
        if keep && f + 1 == frames && std::env::var("FV_SHOW_ANIMALS").is_ok() {
            for g in &figs { println!("clip: figure {} {:?} {:?} at window ({:.0}, {:.0}, {:.0})", g.id, g.plan, g.hint, g.at[0], g.at[1], g.at[2]) }
        }
        let first_fig = figs.first().map(|g| g.at);
        if keep && ring_ticks < 50 { if let Ok(v) = std::env::var("FV_LIGHT_PROBE") {
            let h: Vec<f32> = v.split(',').filter_map(|t| t.parse().ok()).collect();
            if h.len() == 2 {
                let w = &sim.world;
                let lux_of = |i: usize| (0..3).map(|b| sim.light.incident[i][b] as f64 * 1e-6 / 0.05 / FACE_M2 * LM_PER_W[b]).sum::<f64>();
                let ir_of = |i: usize| sim.light.absorbed.get(i).map_or(0.0, |a| a[0] as f64 * 1e-6 / 0.05 / FACE_M2);
                if ring_ticks == 0 { out_at_start = sim.books.radiation_out }
                let mut tick_acc = vec![[(0.0f64, 0u64, 0u64, 0.0f64, 0.0f64); 4]; RING_M.len()];
                let mut add = |acc: &mut Vec<[(f64, u64, u64, f64, f64); 4]>, r: usize, k: usize, i: usize| {
                    let (l, ir) = (lux_of(i), ir_of(i));
                    let a = &mut acc[r][k]; a.0 += l; a.1 += 1; if l > 0.0 { a.2 += 1 } a.3 = a.3.max(l); a.4 += ir;
                };
                for y in 0..w.ny { for x in 0..w.nx {
                    let (dx, dy) = (x as f32 + 0.5 - h[0], y as f32 + 0.5 - h[1]);
                    let d = (dx * dx + dy * dy).sqrt() / M2C;
                    let Some(r) = RING_M.iter().position(|&m| (d - m).abs() < 0.25) else { continue };
                    if let Some(z) = (0..w.nz).rev().find(|&z| w.get(x, y, z).substance != fv_core::substance::NONE) {
                        let k = if w.get(x, y, z).substance == fv_core::substance::GRASS { 1 } else { 0 };
                        add(&mut tick_acc, r, k, w.idx(x, y, z));
                    }
                    // Every grass cell in the column, at every height.
                    for z in 0..w.nz { if w.get(x, y, z).substance == fv_core::substance::GRASS { add(&mut tick_acc, r, 3, w.idx(x, y, z)) } }
                    let (sx, sy) = if dx.abs() >= dy.abs() { (if dx > 0.0 { -1i32 } else { 1 }, 0) } else { (0, if dy > 0.0 { -1i32 } else { 1 }) };
                    let (nx2, ny2) = (x as i32 + sx, y as i32 + sy);
                    if nx2 < 0 || ny2 < 0 || nx2 as usize >= w.nx || ny2 as usize >= w.ny { continue }
                    for z in 0..w.nz {
                        if w.get(x, y, z).substance == fv_core::substance::NONE { continue }
                        if w.get(nx2 as usize, ny2 as usize, z).substance != fv_core::substance::NONE { continue }
                        add(&mut tick_acc, r, 2, w.idx(x, y, z));
                    }
                }}
                let show = |label: &str, acc: &Vec<[(f64, u64, u64, f64, f64); 4]>| {
                    for (r, m) in RING_M.iter().enumerate() { for (k, what) in ["flat bare tops", "flat grass tops", "fire-facing sides (per cell)", "all grass cells, every height"].iter().enumerate() {
                        let (sum, n, lit, most, ir) = acc[r][k];
                        if n == 0 { continue }
                        println!("light probe rings {label}: {m} m {what}: {n} cell-ticks, mean {:.4} lux, lit in {:.1} %, most {:.3} lux; infrared absorbed mean {:.4} W/m2", sum / n as f64, 100.0 * lit as f64 / n as f64, most, ir / n as f64);
                    }}
                };
                {
                    let (hx, hy) = (h[0] as usize, h[1] as usize);
                    let ground = (0..w.nz).rev().find(|&z| { let c = w.get(hx, hy, z); c.substance != fv_core::substance::NONE && c.substance != fv_core::substance::KINDLING && c.substance != fv_core::substance::WOOD }).unwrap_or(0);
                    for y in hy.saturating_sub(10 * S)..(hy + 10 * S + 1).min(w.ny) { for x in hx.saturating_sub(10 * S)..(hx + 10 * S + 1).min(w.nx) { for z in 0..w.nz {
                        let g: i64 = sim.light.glow[w.idx(x, y, z)].iter().sum();
                        if g > 0 { glow_h_sum += g as f64 * (z as f64 + 0.5 - (ground as f64 + 1.0)) * CELL_M; glow_w_sum += g as f64 }
                    }}}
                }
                if ring_ticks == 0 { show("(one tick)", &tick_acc) }
                for r in 0..RING_M.len() { for k in 0..4 { let (a, t) = (&mut ring_acc[r][k], tick_acc[r][k]); a.0 += t.0; a.1 += t.1; a.2 += t.2; a.3 = a.3.max(t.3); a.4 += t.4 } }
                ring_ticks += 1;
                if ring_ticks == 50 {
                    show("(50 ticks)", &ring_acc);
                    println!("light probe: the fire's visible glow sets out on average {:.2} m above the hearth's ground (glow-weighted, cells within 1 m)", glow_h_sum / glow_w_sum.max(1.0));
                    println!("light probe: radiation booked as leaving the world over the 50 ticks: {:.1} W mean", (sim.books.radiation_out - out_at_start) as f64 * 1e-6 / (50.0 * 0.05));
                }
            }
        }}
        r.set_living(fv_draw::Living { tick: sim.world.tick, figures: figs, foliage: s.foliage.clone(), twigs: s.twigs.clone(), ..Default::default() });
        let mut px = r.render(&view, &cam);
        // FV_FLICKER_TRACE=F0,F1 (lead, 27 Dec): for kept frames F0..=F1, the sim's
        // light on open grass tops (all the window's, and those away from the fire,
        // more than 3 m off), the view's light on them, the eye's exposure, and the
        // world's height and whether it has levels (a clip window has none).
        if keep { if let Ok(v) = std::env::var("FV_FLICKER_TRACE") {
            let fr: Vec<u32> = v.split(',').filter_map(|t| t.parse().ok()).collect();
            if fr.len() == 2 && (fr[0]..=fr[1]).contains(&f) {
                let w = &sim.world;
                let (hx, hy) = (s.light.iter().map(|c| c[0] as f32).sum::<f32>() / s.light.len().max(1) as f32 - s.corner[0] as f32, s.light.iter().map(|c| c[1] as f32).sum::<f32>() / s.light.len().max(1) as f32 - s.corner[1] as f32);
                let (mut sum, mut n, mut far_sum, mut far_n, mut vsum) = (0.0f64, 0u64, 0.0f64, 0u64, 0.0f64);
                for y in 0..w.ny { for x in 0..w.nx {
                    let Some(z) = (0..w.nz).rev().find(|&z| w.get(x, y, z).substance != fv_core::substance::NONE) else { continue };
                    if w.get(x, y, z).substance != fv_core::substance::GRASS { continue }
                    let i = w.idx(x, y, z);
                    let l: f64 = (0..3).map(|b| sim.light.incident[i][b] as f64).sum();
                    sum += l; n += 1;
                    if ((x as f32 - hx).powi(2) + (y as f32 - hy).powi(2)).sqrt() > 3.0 * crate::scale::M2C { far_sum += l; far_n += 1 }
                    let c = &view.cells[(z * view.ny + y) * view.nx + x];
                    vsum += c.light.iter().map(|&q| q as f64).sum::<f64>();
                }}
                println!("flicker trace: frame {f}: grass tops {n}: sim light mean {:.1} (away from the fire {:.1}, {far_n} tops), view light mean {:.5}; exposure {:.4} adapted {}; world {}x{}x{}, levels {}", sum / n.max(1) as f64, far_sum / far_n.max(1) as f64, vsum / n.max(1) as f64, r.stats.exposure, r.stats.adapted, w.nx, w.ny, w.nz, sim.levels.is_some());
            }
        }}
        // FV_LIGHT_PROBE=HX,HY (window cells of the hearth; lead and WO28,
        // 25 Dec): at the first kept frame, the sim's light and the drawn
        // brightness on the sleeper (the first figure) and on the ground at 2,
        // 4, 6 and 8 m from the hearth toward it: on its top grass cell, and on
        // the nearest bare (non-grass, non-air) top cell. Run with and without
        // the fire to split fire from moon.
        if keep && f == 0 { if let Ok(v) = std::env::var("FV_LIGHT_PROBE") {
            let h: Vec<f32> = v.split(',').filter_map(|t| t.parse().ok()).collect();
            let (nx, ny, nz) = (view.nx, view.ny, view.nz);
            let at = |x: usize, y: usize, z: usize| &view.cells[(z * ny + y) * nx + x];
            let top = |x: usize, y: usize| (0..nz).rev().find(|&z| at(x, y, z).kind != fv_core::view::AIR);
            // Drawn: mean luminance of the 3×3 art pixels round the cell's top face.
            let (pw, ph) = (width as f32, height as f32);
            let drawn = |x: f32, y: f32, z: f32| -> f32 {
                let (cx, cy, cz) = (cam.centre[0] as f32, cam.centre[1] as f32, cam.centre[2] as f32);
                let k = cam.scale as f32;
                let sx = pw / 2.0 + 2.0 * ((x - cx) - (y - cy)) * k;
                let sy = ph / 2.0 + ((x - cx) + (y - cy) - 2.0 * (z - cz)) * k;
                let (mut sum, mut n) = (0.0f32, 0);
                for dy in -1..=1 { for dx in -1..=1 {
                    let (qx, qy) = (sx as i32 + dx * k as i32, sy as i32 + dy * k as i32);
                    if qx >= 0 && qy >= 0 && (qx as u32) < width && (qy as u32) < height {
                        let o = ((qy as u32 * width + qx as u32) * 4) as usize;
                        sum += 0.2126 * px[o] as f32 + 0.7152 * px[o + 1] as f32 + 0.0722 * px[o + 2] as f32; n += 1;
                    }
                }}
                if n > 0 { sum / n as f32 } else { -1.0 }
            };
            let sleeper = first_fig;
            if let (Some(sl), true) = (sleeper, h.len() == 2) {
                let (hx, hy) = (h[0], h[1]);
                let (dx, dy) = (sl[0] - hx, sl[1] - hy);
                let d = (dx * dx + dy * dy).sqrt().max(1e-3);
                println!("light probe: hearth window ({hx},{hy}), sleeper at ({:.1},{:.1},{:.1}), {:.2} m off", sl[0], sl[1], sl[2], d / M2C);
                // The sleeper: the view's light in the air cells it lies in, and the drawn body.
                let (sx, sy) = (sl[0] as usize, sl[1] as usize);
                let sz = top(sx, sy).map_or(0, |z| z + 1);
                let l = at(sx, sy, sz.min(nz - 1)).light;
                println!("light probe: sleeper: sim light in its cell {:.5} W/m² (r {:.5} g {:.5} b {:.5}); drawn luminance {:.1}", l[0] + l[1] + l[2], l[0], l[1], l[2], drawn(sl[0], sl[1], sl[2] + 1.0));
                for m in [2.0f32, 4.0, 6.0, 8.0] {
                    let (x, y) = (hx + dx / d * m * M2C, hy + dy / d * m * M2C);
                    let (xi, yi) = (x.round() as usize, y.round() as usize);
                    if xi >= nx || yi >= ny { continue }
                    let mut grass = None; let mut bare = None;
                    for r in 0..6 * S as i32 { for oy in -r..=r { for ox in -r..=r {
                        let (qx, qy) = (xi as i32 + ox, yi as i32 + oy);
                        if qx < 0 || qy < 0 || qx as usize >= nx || qy as usize >= ny { continue }
                        if let Some(z) = top(qx as usize, qy as usize) {
                            let c = at(qx as usize, qy as usize, z);
                            if c.substance == fv_core::substance::GRASS { grass.get_or_insert((qx as usize, qy as usize, z)); } else { bare.get_or_insert((qx as usize, qy as usize, z)); }
                        }
                    }}}
                    for (what, c) in [("grass", grass), ("bare ground", bare)] {
                        if let Some((cx, cy, cz)) = c {
                            let l = at(cx, cy, cz).light;
                            println!("light probe: {m} m, {what} at ({cx},{cy},{cz}) {}: sim light {:.5} W/m² (r {:.5} g {:.5} b {:.5}); drawn luminance {:.1}", sim.world.subs[at(cx, cy, cz).substance as usize].name, l[0] + l[1] + l[2], l[0], l[1], l[2], drawn(cx as f32 + 0.5, cy as f32 + 0.5, cz as f32 + 1.0));
                        }
                    }
                }
            } else { println!("light probe: no figure in the window, or FV_LIGHT_PROBE not HX,HY") }
        }}
        if let Some(wx) = &s.weather { fv_render::weather::overlay(&mut px, width, height, &cam, wx, f as f64 / 20.0) }
        let mut img = vec![0u8; (width * (height + band) * 4) as usize];
        img[..px.len()].copy_from_slice(&px);
        for p in img[px.len()..].chunks_mut(4) { p.copy_from_slice(&[14, 14, 18, 255]) }
        let mut c = fv_render::layers::Canvas { w: width, h: height + band, px: img };
        c.text(4 * k, height as i32 + 3 * k, &format!("{}  +{:.2} s", s.caption, (f * s.speed) as f32 / 20.0), [235, 235, 235], k);
        if r.stats.adapted { for (i, part) in adapted_note.iter().enumerate() { c.text(4 * k, height as i32 + 13 * k + 10 * k2 * (rule.len() + i) as i32, part, [150, 150, 150], k2) } }
        for (i, part) in rule.iter().enumerate() { c.text(4 * k, height as i32 + 13 * k + 10 * k2 * i as i32, part, [150, 150, 150], k2) }
        if keep { video.stdin.as_mut().unwrap().write_all(&c.px).expect("ffmpeg") }
        if keep && (f == 0 || f == frames / 2 || f + 1 == frames) { crate::write_png(&format!("{}/{}-t{:04}.png", s.out, s.name, f), width, height + band, &c.px) }
        t_draw += t.elapsed().as_secs_f64();
    }
    drop(video.stdin.take());
    assert!(video.wait().expect("ffmpeg").success(), "ffmpeg failed");
    let sim = game.sim();
    assert_eq!(sim.energy_gap(), 0, "clip: energy gap");
    assert_eq!(sim.mass_gap(), 0, "clip: mass gap");
    assert!(sim.first_impossible().is_none(), "clip: impossible {:?}", sim.first_impossible());
    for b in game.bodies().iter().flat_map(|b| &b.list) { assert_eq!(b.gap(), (0, 0), "clip: body {} books", b.id) }
    if !s.light.is_empty() {
        let txt: Vec<String> = radii.iter().zip(&acc).map(|(r, a)| { let m = if a.1 > 0 { a.0 as f64 / a.1 as f64 } else { 0.0 }; format!("{:.1} m: {:.1} µJ/tick ({:.4} W/m²)", r / M2C, m, m * 2e-3 * (0.01 / FACE_M2)) }).collect();
        println!("clip: hearth light on the ground, mean over the film: {}", txt.join("; "));
    }
    println!("{path}");
    println!("clip: {} bodies, {}×{}×{} window, preroll {} ticks {:.0} s; {} frames: sim {:.2} s, draw {:.2} s a frame; books exact (window and bodies); wall {:.0} s",
             ids.len(), side, side, nz, s.preroll, preroll_s, frames, t_sim / frames as f64, t_draw / frames as f64, t0.elapsed().as_secs_f64());
}
