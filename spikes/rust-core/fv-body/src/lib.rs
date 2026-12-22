//! Bodies that walk, climb, hug, fall and eat, acting physically on the
//! world (WO24; decisions 22.1, 22.2, 22.4).
//!
//! Off by default: nothing in fv-core calls this crate. A caller that wants
//! bodies holds a [`Bodies`] and calls [`Bodies::step`] after each
//! `Sim::step`. Everything a body gives to or takes from the world (heat to
//! the air, matter picked up or eaten) is written to cells and booked as
//! command input (`Books::commands`, `Books::commands_mass`), exactly as a
//! test or a player's edit is, so the world's books stay exact; the body's
//! own books hold the other side (see [`body`]).
//!
//! The sim never reads a pose: [`pose`] draws one from the body state, for
//! the renderer only (`fv_draw::Figure`).

pub mod body;
pub mod climb;
pub mod eat;
pub mod fall;
pub mod ground;
pub mod joint;
pub mod pose;
pub mod save;
pub mod units;
pub mod walk;

use body::*;
use fv_core::sim::Sim;
use units::*;

/// Heat leaves a body every this many ticks (1 s): fewer cell writes, the
/// same heat.
pub const HEAT_EVERY: u64 = 20;
/// How fast a body sheds the heat it holds, each [`HEAT_EVERY`]: a steady
/// [`HEAT_UJ_BASE`] (a person at rest sheds its ~80–100 W basal heat), plus
/// 1/[`HEAT_TAU`] of what it holds over that (Newton's cooling: heat made
/// faster than that, by a sprint or a hard landing, warms the body and
/// leaves over the next half minute or so, as a real body's does).
pub const HEAT_UJ_BASE: i64 = 100_000_000 * HEAT_EVERY as i64 / 20;
pub const HEAT_TAU: i64 = 30;
/// The share of the shed heat that goes by conduction through the feet to
/// the cells they stand on, 1/n (a few % at rest; DESIGN).
pub const GROUND_SHARE: i64 = 20;
/// The share of a landing's heat that goes into the ground under the body
/// at once, ‰ (the rest is the body's: tissues, then the air).
pub const IMPACT_GROUND_PERMILLE: i128 = 750;

/// What a mind (or a test) asks a body to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Stop where it is (`Stopped`). On a wall: step off onto the ground if
    /// the feet are within a step of it, else `Refused` (use `LetGo`).
    Stand,
    /// Walk (or run) to `goal` at `speed` µm/tick (> 0, else `Refused`).
    WalkTo { goal: [i64; 2], speed: i64 },
    ClimbTo { goal: [i64; 3] },
    /// Let go of the wall and drop (climbing only).
    LetGo,
    Hug { partner: u64 },
    Carry { partner: u64 },
    Eat { hand: usize },
    /// Take matter from the cell at `cell` into `hand`.
    Take { cell: [i64; 3], hand: usize },
}

/// Every body, in id order (the order they act in: deterministic).
#[derive(Clone, Debug, Default)]
pub struct Bodies {
    pub list: Vec<Body>,
    /// The force each body puts on the cells it stands on, this tick:
    /// (cell, µN downward), sorted by cell. For the structure check.
    pub loads: Vec<([i64; 3], i64)>,
    /// Outcomes of acts that a new act ended (`Interrupted`, and an eat's
    /// `Ate` so far), given out at the start of the next [`Bodies::step`].
    pub pending: Vec<(u64, Outcome)>,
}

impl Bodies {
    pub fn add(&mut self, b: Body) { self.list.push(b); self.list.sort_by_key(|b| b.id) }

    /// Place a new person (70 kg, 50 MJ of food energy in store) standing on
    /// the top of the solid under cell (x, y, z), or in the air there if
    /// there's none (then it falls). Returns its id: one past the largest.
    pub fn place(&mut self, x: i64, y: i64, z: i64, build: Build, w: &fv_core::world::World) -> u64 {
        let id = self.list.iter().map(|b| b.id).max().unwrap_or(0) + 1;
        let sz = ground::support(w, x, y, z - 1, 0, z.max(0)).map(|s| s + 1).unwrap_or(z);
        let mut b = Body::new(id, build, 70_000_000_000, [x * CELL + CELL / 2, y * CELL + CELL / 2, sz * CELL], 50_000_000_000);
        if ground::solid(w, [x, y, sz - 1]) { walk::stand_feet(&mut b, w) } else { b.mode = Mode::Fall { from_z: b.pos[2] } }
        self.add(b);
        id
    }

    /// Every body as the renderer draws it this frame (`frac` of the way to
    /// the next tick). View only: nothing here flows back.
    pub fn figures(&self, w: Option<&fv_core::world::World>, tick: u64, frac: f32) -> Vec<fv_draw::Figure> {
        pose::figures(&self.list, w, tick, frac)
    }

    /// Write this tick's body loads into the world for the structure check
    /// (`World::body_loads`), before `Sim::step`. Cells outside the box are
    /// skipped. (Until fv-core has `body_loads`, a no-op.)
    pub fn write_loads(&self, _w: &mut fv_core::world::World) {}

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Body> { self.list.iter_mut().find(|b| b.id == id) }

    /// Start an act. Returns its outcome at once if it ends at once
    /// (`Refused`, `Took`, `Stopped`), else `None` and the outcome comes
    /// from [`Bodies::step`]. A walk, eat or climb that the new act replaces
    /// ends `Interrupted` (an eat also with its `Ate` so far), reported by
    /// the next step.
    pub fn act(&mut self, id: u64, act: Act, sim: &mut Sim) -> Option<Outcome> {
        if let Act::WalkTo { speed, .. } = act { if speed <= 0 { return Some(Outcome::Refused) } }
        let pending = &mut self.pending;
        let b = self.list.iter_mut().find(|b| b.id == id)?;
        if matches!(b.mode, Mode::Fall { .. } | Mode::Lie { .. }) { return Some(Outcome::Refused) }
        // A body in a hug or a carry answers through the joint act.
        if matches!(b.mode, Mode::Joint(_)) { return joint::act(&mut self.list, id, &act, &sim.world, &mut self.pending) }
        // A climber can only re-aim, step off or let go.
        if matches!(b.mode, Mode::Climb(_)) {
            return match act {
                Act::ClimbTo { goal } => climb::start(b, &sim.world, goal),
                Act::Stand => {
                    if climb::step_off(b, &sim.world) { pending.push((id, Outcome::Interrupted)); Some(Outcome::Stopped) } else { Some(Outcome::Refused) }
                }
                Act::LetGo => {
                    b.feet = [None, None];
                    b.mode = Mode::Fall { from_z: b.pos[2] };
                    pending.push((id, Outcome::Interrupted));
                    None
                }
                _ => Some(Outcome::Refused),
            };
        }
        let was_walk = matches!(b.mode, Mode::Walk { .. });
        let was_eat = matches!(b.mode, Mode::Eat(_));
        // Only standing still or a new walk replaces an eat.
        if was_eat && !matches!(act, Act::Stand | Act::WalkTo { .. }) { return Some(Outcome::Refused) }
        if was_eat {
            pending.push((id, Outcome::Interrupted));
            if let Some(o) = eat::stop(b) { pending.push((id, o)) }
        }
        let r = match act {
            Act::Stand => { b.set_velocity_muscle([0; 3]); walk::stand_feet(b, &sim.world); b.mode = Mode::Stand; Some(Outcome::Stopped) }
            Act::WalkTo { goal, speed } => { b.mode = Mode::Walk { goal, speed }; None }
            Act::ClimbTo { goal } => climb::start(b, &sim.world, goal),
            Act::LetGo => Some(Outcome::Refused),
            Act::Take { cell, hand } => Some(eat::take(b, cell, hand, sim)),
            Act::Eat { hand } => eat::start(b, hand, &sim.world.subs),
            Act::Hug { partner } => joint::hug(&mut self.list, id, partner, sim.world.tick),
            Act::Carry { partner } => joint::carry(&mut self.list, id, partner, sim.world.tick),
        };
        if was_walk && r != Some(Outcome::Refused) && matches!(act, Act::Stand | Act::WalkTo { .. } | Act::ClimbTo { .. }) {
            self.pending.push((id, Outcome::Interrupted));
        }
        r
    }

    /// One tick for every body, after the world's tick. Returns what came of
    /// what each body was doing, in body order.
    pub fn step(&mut self, sim: &mut Sim) -> Vec<(u64, Outcome)> {
        let mut out = std::mem::take(&mut self.pending);
        let tick = sim.world.tick;
        for b in self.list.iter_mut() {
            eat::digest(b);
            basal(b);
            // Walking and climbing are paid tick by tick: a tick the store
            // can't pay for doesn't happen (see below).
            let snap = matches!(b.mode, Mode::Walk { .. } | Mode::Climb(_)).then(|| b.clone());
            let heat0 = b.heat;
            let o = match b.mode.clone() {
                Mode::Stand => { if b.feet.iter().any(|f| f.is_none()) { walk::stand_feet(b, &sim.world) } support_check(b, &sim.world) }
                Mode::Walk { goal, speed } => walk::step(b, &sim.world, goal, speed),
                Mode::Fall { from_z } => fall::step(b, &sim.world, from_z),
                Mode::Lie { ticks } => {
                    if !supported(b, &sim.world) { b.mode = Mode::Fall { from_z: b.pos[2] }; None }
                    else if ticks == 0 { walk::stand_feet(b, &sim.world); b.mode = Mode::Stand; Some(Outcome::Up) } else { b.mode = Mode::Lie { ticks: ticks - 1 }; None }
                }
                Mode::Climb(_) => climb::step(b, &sim.world),
                Mode::Eat(e) => {
                    if supported(b, &sim.world) { eat::step(b, e, &sim.world.subs) } else {
                        // The ground went: it falls, food in hand.
                        out.push((b.id, Outcome::Interrupted));
                        let ate = eat::stop(b);
                        b.feet = [None, None];
                        b.mode = Mode::Fall { from_z: b.pos[2] };
                        ate
                    }
                }
                // Joint acts run below, a pair at a time.
                Mode::Joint(_) => None,
            };
            let o = match snap {
                Some(s) if b.store < 0 => {
                    // The muscles can't spend what they don't have: undo the
                    // tick. A walker stops; a climber's grip fails.
                    *b = s;
                    if matches!(b.mode, Mode::Climb(_)) {
                        b.feet = [None, None];
                        b.mode = Mode::Fall { from_z: b.pos[2] };
                        Some(Outcome::Slipped { caught: false })
                    } else {
                        walk::stop(b, &sim.world);
                        Some(Outcome::Exhausted)
                    }
                }
                _ => o,
            };
            if matches!(o, Some(Outcome::Fell { .. })) { give_impact(b, sim, b.heat - heat0) }
            if let Some(o) = o { out.push((b.id, o)) }
            if tick % HEAT_EVERY == 0 { give_heat(b, sim) }
        }
        out.extend(joint::step_all(&mut self.list, &sim.world));
        out.sort_by_key(|o| o.0);
        self.loads = loads(&self.list);
        out
    }
}

/// Basal metabolism: the store warms the body, [`BASAL_Q`] a tick. An
/// empty store draws on the stomach directly; with both empty what's left
/// is burnt and the tick is counted as starving.
fn basal(b: &mut Body) {
    if b.store < BASAL_Q {
        let d = (BASAL_Q - b.store.max(0)).min(b.stomach).max(0);
        b.stomach -= d;
        b.store += d;
    }
    let q = b.store.clamp(0, BASAL_Q);
    b.burn(q);
    if q < BASAL_Q { b.starving += 1 }
}

/// Whether the body has something under it: the cell under its soles, or
/// a planted foot's cell, holds matter to stand on.
pub fn supported(b: &Body, w: &fv_core::world::World) -> bool {
    let c = b.feet_cell();
    ground::solid(w, [c[0], c[1], c[2] - 1]) || b.feet.iter().flatten().any(|f| ground::solid(w, f.cell))
}

/// A standing body whose footing has gone (burnt, broken, fallen away)
/// falls.
fn support_check(b: &mut Body, w: &fv_core::world::World) -> Option<Outcome> {
    if supported(b, w) { return None }
    b.feet = [None, None];
    b.mode = Mode::Fall { from_z: b.pos[2] };
    None
}

/// Add `uj` µJ to resident cell (x, y, z) (to its surface store: an air
/// cell's gas, a solid's skin), waking its brick, and book it as command
/// input. Not resident: false, nothing done.
fn heat_cell(sim: &mut Sim, c: [i64; 3], uj: i64) {
    let w = &mut sim.world;
    let Some(i) = w.try_idx(c[0] as usize, c[1] as usize, c[2] as usize) else { return };
    w.sleep.touch(i / fv_core::world::BRICK_CELLS);
    // As `World::get_mut` does, without cloning the substance table.
    *w.cells[i].surface_store(&w.subs) += fv_core::units::Energy(uj);
    sim.books.commands += uj as i128;
}

fn resident(w: &fv_core::world::World, c: [i64; 3]) -> bool {
    w.inside(c[0], c[1], c[2]) && w.try_idx(c[0] as usize, c[1] as usize, c[2] as usize).is_some()
}

/// The resident solid cells under the body: the 3×3 around its soles' column,
/// one row down (what its feet, or its side when lying, press on).
fn ground_cells(b: &Body, w: &fv_core::world::World) -> Vec<[i64; 3]> {
    let c = b.feet_cell();
    let mut v = Vec::new();
    for dy in -1..=1 { for dx in -1..=1 {
        let g = [c[0] + dx, c[1] + dy, c[2] - 1];
        if resident(w, g) && ground::solid(w, g) { v.push(g) }
    } }
    v
}

/// The resident open air cells around the body: standing, the 3×3 columns
/// around its soles' column from the soles to the top of its head; lying,
/// a body's length along its heading, three wide and three high.
fn air_cells(b: &Body, w: &fv_core::world::World) -> Vec<[i64; 3]> {
    let c = b.feet_cell();
    let (along, across, h) = if matches!(b.mode, Mode::Lie { .. }) {
        let half = b.build.height / 2;
        if b.facing[0].abs() >= b.facing[1].abs() { ([-half, half], [-1, 1], 3) } else { ([-1, 1], [-half, half], 3) }
    } else { ([-1, 1], [-1, 1], b.build.height) };
    let mut v = Vec::new();
    for z in c[2]..c[2] + h { for dy in across[0]..=across[1] { for dx in along[0]..=along[1] {
        let a = [c[0] + dx, c[1] + dy, z];
        if resident(w, a) && w.get(a[0] as usize, a[1] as usize, a[2] as usize).substance == fv_core::substance::NONE { v.push(a) }
    } } }
    v
}

/// Give `uj` µJ out over `cells`, evenly to the µJ (the first cells take
/// the remainder, one each), booked as the body's `given`.
fn spread(b: &mut Body, sim: &mut Sim, cells: &[[i64; 3]], uj: i64) {
    if cells.is_empty() || uj <= 0 { return }
    let n = cells.len() as i64;
    for (k, &c) in cells.iter().enumerate() {
        let e = uj / n + if (k as i64) < uj % n { 1 } else { 0 };
        if e > 0 { heat_cell(sim, c, e) }
    }
    b.heat -= q_of_uj(uj);
    b.given += q_of_uj(uj);
}

/// The body's heat to the world, at the rate [`HEAT_UJ_BASE`] and
/// [`HEAT_TAU`] set (whole µJ; the rest stays in the body): a [`GROUND_SHARE`] through the feet
/// into the cells under them, the rest into the air around it, from feet
/// to head, spread evenly. No cell to take it: the body keeps it.
fn give_heat(b: &mut Body, sim: &mut Sim) {
    let held = (b.heat / Q_PER_UJ) as i64;
    let uj = held.min(HEAT_UJ_BASE + held / HEAT_TAU);
    if uj <= 0 { return }
    let air = air_cells(b, &sim.world);
    let ground = if matches!(b.mode, Mode::Fall { .. } | Mode::Climb(_) | Mode::Joint(joint::Joint { role: joint::Role::Carried, .. })) { Vec::new() } else { ground_cells(b, &sim.world) };
    let to_ground = if ground.is_empty() { 0 } else if air.is_empty() { uj } else { uj / GROUND_SHARE };
    spread(b, sim, &ground, to_ground);
    spread(b, sim, &air, uj - to_ground);
}

/// A landing's heat (`q`, made this tick): [`IMPACT_GROUND_PERMILLE`] of it
/// into the ground under the body at once (whole µJ), the rest stays in
/// the body and leaves through [`give_heat`].
fn give_impact(b: &mut Body, sim: &mut Sim, q: i128) {
    if q <= 0 { return }
    let uj = (q * IMPACT_GROUND_PERMILLE / 1000 / Q_PER_UJ) as i64;
    let cells = ground_cells(b, &sim.world);
    spread(b, sim, &cells, uj);
}

/// Each body's weight on the cells under its feet: split between planted
/// feet standing still; walking, all of it on the stance foot (the one
/// planted last), none on the swinging one. Summed per cell.
pub fn loads(list: &[Body]) -> Vec<([i64; 3], i64)> {
    let mut v: Vec<([i64; 3], i64)> = Vec::new();
    for b in list {
        if matches!(b.mode, Mode::Fall { .. }) || joint::carried(b) { continue }
        // A climber's weight is on its holds (climb::loads).
        if let Mode::Climb(c) = &b.mode { v.extend(climb::loads(c)); continue }
        let w = b.weight_un() + joint::borne(list, b);
        let moving = b.vel[0] != 0 || b.vel[1] != 0;
        let stance = b.feet[b.swing ^ 1].or(b.feet[b.swing]);
        let feet: Vec<[i64; 3]> = if moving { stance.map(|f| f.cell).into_iter().collect() } else { b.feet.iter().flatten().map(|f| f.cell).collect() };
        if feet.is_empty() {
            let c = b.feet_cell();
            v.push(([c[0], c[1], c[2] - 1], w));
        } else {
            let n = feet.len() as i64;
            for (k, c) in feet.iter().enumerate() { v.push((*c, w / n + if (k as i64) < w % n { 1 } else { 0 })) }
        }
    }
    v.sort();
    let mut out: Vec<([i64; 3], i64)> = Vec::new();
    for (c, f) in v { match out.last_mut() { Some(l) if l.0 == c => l.1 += f, _ => out.push((c, f)) } }
    out
}
