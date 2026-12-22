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
pub mod units;
pub mod walk;

use body::*;
use fv_core::sim::Sim;
use units::*;

/// Heat leaves a body for the air every this many ticks (1 s): fewer cell
/// writes, the same heat.
pub const HEAT_EVERY: u64 = 20;

/// What a mind (or a test) asks a body to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Stand,
    WalkTo { goal: [i64; 2], speed: i64 },
    ClimbTo { goal: [i64; 3] },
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

    /// Start an act. Returns `Refused` at once if the body can't (lying
    /// down, or in the air).
    pub fn act(&mut self, id: u64, act: Act, sim: &mut Sim) -> Option<Outcome> {
        let b = self.get_mut(id)?;
        if matches!(b.mode, Mode::Fall { .. } | Mode::Lie { .. }) { return Some(Outcome::Refused) }
        // A body in a hug or a carry answers through the joint act.
        if matches!(b.mode, Mode::Joint(_)) { return joint::act(&mut self.list, id, &act) }
        // A climber finishes (tops out, slips or gives up) before anything else.
        if matches!(b.mode, Mode::Climb(_)) && !matches!(act, Act::ClimbTo { .. }) { return Some(Outcome::Refused) }
        match act {
            Act::Stand => { b.set_velocity_muscle([0; 3]); walk::stand_feet(b, &sim.world); b.mode = Mode::Stand; None }
            Act::WalkTo { goal, speed } => { b.mode = Mode::Walk { goal, speed }; None }
            Act::ClimbTo { goal } => climb::start(b, &sim.world, goal),
            Act::Take { cell, hand } => Some(eat::take(b, cell, hand, sim)),
            Act::Eat { hand } => eat::start(b, hand, &sim.world.subs),
            Act::Hug { partner } => joint::hug(&mut self.list, id, partner, sim.world.tick),
            Act::Carry { partner } => joint::carry(&mut self.list, id, partner, sim.world.tick),
        }
    }

    /// One tick for every body, after the world's tick. Returns what came of
    /// what each body was doing, in body order.
    pub fn step(&mut self, sim: &mut Sim) -> Vec<(u64, Outcome)> {
        let mut out = Vec::new();
        let tick = sim.world.tick;
        for b in self.list.iter_mut() {
            // Basal metabolism: the store warms the body.
            if b.store >= BASAL_Q { b.burn(BASAL_Q) }
            eat::digest(b);
            let o = match b.mode.clone() {
                Mode::Stand => { if b.feet.iter().any(|f| f.is_none()) { walk::stand_feet(b, &sim.world) } support_check(b, &sim.world) }
                Mode::Walk { goal, speed } => walk::step(b, &sim.world, goal, speed),
                Mode::Fall { from_z } => fall::step(b, &sim.world, from_z),
                Mode::Lie { ticks } => {
                    if ticks == 0 { walk::stand_feet(b, &sim.world); b.mode = Mode::Stand; Some(Outcome::Up) } else { b.mode = Mode::Lie { ticks: ticks - 1 }; None }
                }
                Mode::Climb(_) => climb::step(b, &sim.world),
                Mode::Eat(e) => eat::step(b, e, &sim.world.subs),
                // Joint acts run below, a pair at a time.
                Mode::Joint(_) => None,
            };
            if let Some(o) = o { out.push((b.id, o)) }
            if tick % HEAT_EVERY == 0 { give_heat(b, sim) }
        }
        out.extend(joint::step_all(&mut self.list, &sim.world));
        out.sort_by_key(|o| o.0);
        self.loads = loads(&self.list);
        out
    }
}

/// A standing body whose footing has gone (burnt, broken, fallen away)
/// falls.
fn support_check(b: &mut Body, w: &fv_core::world::World) -> Option<Outcome> {
    let c = b.feet_cell();
    if ground::solid(w, [c[0], c[1], c[2] - 1]) { return None }
    if b.feet.iter().flatten().any(|f| ground::solid(w, f.cell)) { return None }
    b.feet = [None, None];
    b.mode = Mode::Fall { from_z: b.pos[2] };
    None
}

/// Give the body's heat (whole µJ) to the air at its chest, booked on both
/// sides. A body outside the box, or in solid, keeps it for now.
fn give_heat(b: &mut Body, sim: &mut Sim) {
    let uj = (b.heat / Q_PER_UJ) as i64;
    if uj <= 0 { return }
    let c = cell_of([b.pos[0], b.pos[1], b.pos[2] + 13 * CELL]);
    let w = &mut sim.world;
    if c.iter().any(|&v| v < 0) || c[0] >= w.nx as i64 || c[1] >= w.ny as i64 || c[2] >= w.nz as i64 { return }
    // As `World::get_mut` does (wake the brick), without cloning the
    // substance table: the cell and the table are separate fields.
    let i = w.idx(c[0] as usize, c[1] as usize, c[2] as usize);
    w.sleep.touch(i / fv_core::world::BRICK_CELLS);
    *w.cells[i].surface_store(&w.subs) += fv_core::units::Energy(uj);
    sim.books.commands += uj as i128;
    b.heat -= q_of_uj(uj);
    b.given += q_of_uj(uj);
}

/// Each body's weight on the cells under its feet: split between planted
/// feet (the stance foot takes it all mid-stride), summed per cell.
pub fn loads(list: &[Body]) -> Vec<([i64; 3], i64)> {
    let mut v: Vec<([i64; 3], i64)> = Vec::new();
    for b in list {
        if matches!(b.mode, Mode::Fall { .. }) || joint::carried(b) { continue }
        // A climber's weight is on its holds (climb::loads).
        if let Mode::Climb(c) = &b.mode { v.extend(climb::loads(c)); continue }
        let w = b.weight_un() + joint::borne(list, b);
        let feet: Vec<[i64; 3]> = b.feet.iter().flatten().map(|f| f.cell).collect();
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
