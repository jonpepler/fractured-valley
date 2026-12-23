//! A body dies: it leaves the list, and its matter is written into the
//! world as flesh that WO22's rot (fv-rot) decomposes (WO24).
//!
//! ## The flesh
//!
//! fv-rot's carcass tissue is its local substance `flesh`
//! (`fv_rot::subs::flesh`: 300 g of dry matter in a full litre, by dry mass
//! 785 ‰ volatile, 60 ‰ char, 155 ‰ mineral, 15.6 MJ/kg on the volatile
//! part), appended to a scene's own `World.subs` by
//! `fv_rot::subs::add_local` and recognised **by name** ([`FLESH_NAME`]),
//! never by id. Every carcass fv-rot's tests, examples and the showcase
//! place is `Cell::solid_of(flesh, 1000, 2_300, t, subs)`: a full cell, its
//! water 2 300 ‰ of its dry mass. [`Bodies::die`] writes exactly that, and
//! one part cell of the same form for the remainder (to the µg: its dry
//! mass ⌊wet × 1000 / 3300⌋, split 785/60/155 with the rounding in the
//! mineral, the rest water). fv-body doesn't depend on fv-rot: a world
//! without `flesh` in its table can't take a carcass, and the death is
//! refused ([`Refused::NoFlesh`]).
//!
//! `flesh` (0 … 255) is the share of the body's tissue (its frame, and what
//! is in its stomach and mouth) that becomes flesh: 255 all of it (a death
//! where the body lies whole), less for a body partly taken (eaten, or
//! carried off). What isn't written is reported as [`Death::kept_mass`]
//! (part of the body's `die_unplaced` line); the world's books never held
//! it. What a hand holds is dropped as its own matter whatever
//! `flesh` is.
//!
//! The carcass's coat colour, for fv-rot's fur cover, is the figure's
//! ([`Death::coat`]); the caller hands it to `Rot::set_coat` for each cell
//! (fv-body holds no `Rot`).
//!
//! ## Where it lies
//!
//! In air cells resting on support, over the body's lying footprint: an
//! ellipse along its heading, its lying length by its width
//! ([`lying_size`]), centred on its soles' column, filled one layer at a
//! time (nearest the middle first) up to its lying thickness; if the
//! footprint has no room left (walls, a ledge, water, a piece, another
//! body, all of the space it takes up: [`space_of`]) it grows. Nothing goes
//! on a cell too light to bear it (under a fifth full, as `ground::solid`
//! has it). The ground is the first solid under the soles,
//! so a body that dies falling, climbing or carried comes to lie on the
//! ground below. Only resident cells of the fine grid take flesh (not a
//! coarse brick's: the levels refuse a `Put` there). The cells are planned
//! first: if they can't all be found nothing changes ([`Refused::NoRoom`]).
//!
//! ## The books (plan (a); WO22's and the lead's ruling, 23 Dec)
//!
//! A cell's chemical energy is its masses' alone (`Cell::chemical`: the
//! volatile part at the substance's heating value, the char at fv-core's);
//! there is no other register. The flesh is written at the body's own
//! temperature, [`BODY_T`], and nothing else is put into it.
//!
//! **The world** takes the full change in every cell written, as fv-core
//! books a player's `Put` (and fv-rot's `book::take_matter` what it
//! moves): `Books::commands += energy(after) − energy(before)` (chemical,
//! sensible and latent, the displaced air included) and `commands_mass +=
//! mass(after) − mass(before)`. Flesh cells and dropped held matter alike.
//! So `energy_gap()` and `mass_gap()` stay zero.
//!
//! **The body** books out everything it holds, in two lines (in
//! [`Death`]; the body itself is gone):
//!
//! - what it handed to the world: exactly the world's change above
//!   ([`Death::handed_q`], [`Death::handed_mass`]);
//! - the rest, a named line, **`die_unplaced`** ([`Death::die_unplaced_q`],
//!   [`Death::die_unplaced_mass`]): its store, stomach, mouth, heat, motion
//!   and fall, less the tissue's chemical energy and 37 °C warmth (which
//!   its books never held for its frame: so mostly negative), plus the air
//!   the cells displaced (which leaves the world) and, for `flesh` < 255,
//!   the tissue not written. Never hidden, never put into cells as heat.
//!
//! `handed + die_unplaced` is everything the body held (`Death::given`),
//! so its books close exactly when it is removed. The running total of
//! every death's `die_unplaced` stays in the bodies' state, and its saves
//! ([`Bodies::died`]).
//!
//! Before booking out: a body above its ground (falling, climbing,
//! carried) falls the rest of the way (gravity's work on it booked on the
//! body as heat), and its motion becomes heat. A held piece's chemical and
//! decay energy go with its matter, its warmth into the cell's solid; what
//! its energy holds beyond those is the body's heat.
//!
//! ## For rot
//!
//! fv-body holds no `Rot` and needs fv-rot only to test. The caller, after
//! `die`, for each cell of [`Death::flesh`] in order: **first**
//! `rot.adopt(&sim, at)`, **then** `rot.set_coat(at, coat)` (fv-rot clears
//! coats on cells it doesn't track at its next step). If rot runs inside the
//! tick (`Rot::install`), take its shared lock between ticks to do this.
//! The coat is the caller's (a roe's depends on the date); [`Death::coat`]
//! is the figure's colour (`pose::coat`) as a default.

use crate::body::*;
use crate::units::*;
use crate::{eat, ground, heat_route, walk, Bodies, Route};
use fv_core::cell::{Cell, CHAR, MINERAL, VOLATILE};
use fv_core::ledger::Totals;
use fv_core::sim::Sim;
use fv_core::substance::{Substance, CELL_VOLUME_ML, FRESH_AIR, GASES, NONE};
use fv_core::units::{Energy, Mass, Temperature};
use std::collections::BTreeSet;

/// fv-rot's carcass substance, by name (`fv_rot::subs::FLESH_NAME`).
pub const FLESH_NAME: &str = "flesh";
/// fv-rot's carcass cell: full, its water this ‰ of its dry mass.
pub const FLESH_MOISTURE: i64 = 2_300;
/// A dead body's tissue starts at a living core's 37 °C.
pub const BODY_T: Temperature = fv_core::units::celsius(37);
/// `flesh` meaning all of the body.
pub const ALL: u8 = 255;

/// Why a death was refused (nothing changed).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// No body with that id.
    NoBody,
    /// The world's table has no `flesh` (call `fv_rot::subs::add_local`).
    NoFlesh,
    /// Not enough air cells resting on support around the body.
    NoRoom,
}

/// What came of a death.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Death {
    pub id: u64,
    /// The cells written as flesh, in the order written (the last may be
    /// a part cell). For fv-rot: `rot.adopt(&sim, at)` on each, then
    /// `rot.set_coat(at, coat)`.
    pub flesh: Vec<[i64; 3]>,
    /// The coat colour (sRGB) its figure was drawn in (`pose::coat`): a
    /// person's clothes, a quadruped's fur, a bird's feathers. fv-body
    /// holds no rot state, so the caller passes it to fv-rot for each
    /// flesh cell after adopting it: `rot.set_coat(at, d.coat)` (WO28's
    /// fur cover; fv-rot clears coats on cells it doesn't track).
    pub coat: [u8; 3],
    /// The cells the hands' matter was dropped into.
    pub dropped: Vec<[i64; 3]>,
    /// The body's tissue, µg: frame, stomach and mouth (not what it held).
    pub mass: i64,
    /// Of that, µg written as flesh (solid and water), and µg not written
    /// (`flesh` < 255).
    pub flesh_mass: i64,
    pub kept_mass: i64,
    /// µg of the held matter dropped.
    pub held_mass: i64,
    /// Everything the body's books gave out, q: `handed_q + die_unplaced_q`.
    pub given: i128,
    /// What the world's books took (`commands`, `commands_mass`): the
    /// change in every cell written, µJ and µg.
    pub world_uj: i128,
    pub world_mass: i128,
    /// Of `world_uj`: the flesh's chemical energy (fv-core's count).
    pub chemical_uj: i128,
    /// The body's ledger at death (module docs): what it handed to the
    /// world (the world's change, q and µg), and the named rest.
    pub handed_q: i128,
    pub handed_mass: i64,
    pub die_unplaced_q: i128,
    pub die_unplaced_mass: i64,
}

/// A body's size lying down, µm: length along its heading, width across,
/// thickness. A person 1.7 × 0.4 × 0.2 m; a quadruped head and body (twice
/// hip to shoulder) by its feet's spread with a margin, a third of its hip
/// height thick; a bird its length by a third of it.
pub fn lying_size(b: &Build) -> [i64; 3] {
    match b.plan {
        Plan::Biped => [b.height, 400_000, 200_000],
        Plan::Quadruped(q) => [2 * q.body, 4 * q.half_width, b.leg / 3],
        Plan::Bird(w) => [w.length, w.length / 3, w.length / 3],
    }
}

/// The cells a living body takes up, for laying flesh clear of it: those
/// whose centre is within half a cell of a box along its heading, on its
/// soles' point. A person standing (or on a wall) 0.4 m each way and its
/// height; sitting, kneeling or lying, the stretch of the posture (`rest`)
/// or, fallen, its length each way; a quadruped or a bird its
/// [`lying_size`] and its height. With the cells its feet are in.
pub fn space_of(b: &Body) -> BTreeSet<[i64; 3]> {
    let size = lying_size(&b.build);
    let h = b.build.height;
    let (from, to, high) = match &b.mode {
        _ if b.build.plan != Plan::Biped => (-size[0] / 2, size[0] / 2, h),
        Mode::Lie { .. } => (-h, h, h),
        Mode::Rest(r) => match r.posture.reach() {
            Some((a, z)) => (b.build.scaled(a).min(-200_000), b.build.scaled(z).max(200_000), h),
            None => (-200_000, 200_000, h),
        },
        _ => (-200_000, 200_000, h),
    };
    let (half, wide) = (CELL / 2, size[1] / 2);
    let (fx, fy) = (b.facing[0] as i128, b.facing[1] as i128);
    let r = cells_ceil(from.abs().max(to.abs()).max(wide)) + 1;
    let c = cell_of(b.pos);
    let mut out = BTreeSet::new();
    for dy in -r..=r { for dx in -r..=r {
        let x = ((c[0] + dx) * CELL + half - b.pos[0]) as i128;
        let y = ((c[1] + dy) * CELL + half - b.pos[1]) as i128;
        let along = ((x * fx + y * fy) / 1000) as i64;
        let across = ((y * fx - x * fy) / 1000) as i64;
        if along < from - half || along > to + half || across.abs() > wide + half { continue }
        for z in c[2]..c[2] + cells_ceil(high) { out.insert([c[0] + dx, c[1] + dy, z]); }
    } }
    for p in b.plants() { out.insert([p.cell[0], p.cell[1], p.cell[2] + 1]); }
    out
}

/// The wet mass of one full flesh cell, µg.
pub fn full_flesh_mass(id: u8, subs: &[Substance]) -> i64 {
    let c = Cell::solid_of(id, 1000, FLESH_MOISTURE, BODY_T, subs);
    c.solid_mass().0 + c.water.0
}

/// A flesh cell holding `wet` µg (solid and water) at `t`: fv-rot's full
/// cell for a full cell's mass, else a part cell of the same form.
pub fn flesh_cell(id: u8, wet: i64, t: Temperature, subs: &[Substance]) -> Cell {
    let full = Cell::solid_of(id, 1000, FLESH_MOISTURE, t, subs);
    if wet == full.solid_mass().0 + full.water.0 { return full }
    let s = &subs[id as usize];
    let dry = (wet as i128 * 1000 / (1000 + FLESH_MOISTURE) as i128) as i64;
    let mut c = Cell { substance: id, ..Cell::default() };
    let v = dry * s.composition[VOLATILE] / 1000;
    let ch = dry * s.composition[CHAR] / 1000;
    c.solid[VOLATILE] = Mass(v);
    c.solid[CHAR] = Mass(ch);
    c.solid[MINERAL] = Mass(dry - v - ch);
    c.water = Mass(wet - dry);
    let vol = c.gas_volume_ml(subs);
    for k in 0..GASES { c.gas[k] = Mass(FRESH_AIR[k].0 * vol / CELL_VOLUME_ML) }
    c.nuclear = Mass(dry) * s.nuclear;
    c.set_temperature(t, subs);
    c
}

/// A cell holding what a hand held, and the energy of it (q) left over
/// beyond its chemical and decay energy and the whole µJ of warmth put in
/// its solid: its pores fresh air at the gas temperature `t` of the air it
/// replaces.
fn held_cell(h: &Held, t: Temperature, subs: &[Substance]) -> (Cell, i128) {
    let s = &subs[h.substance as usize];
    let mut c = Cell { substance: h.substance, ..Cell::default() };
    for k in 0..3 { c.solid[k] = Mass(h.solid[k]) }
    c.water = Mass(h.water);
    let vol = c.gas_volume_ml(subs);
    for k in 0..GASES { c.gas[k] = Mass(FRESH_AIR[k].0 * vol / CELL_VOLUME_ML) }
    c.nuclear = c.solid_mass() * s.nuclear;
    c.set_temperature(t, subs);
    let chem = eat::chemical(s, h.solid);
    let heat = h.energy - q_of_uj(chem) - q_of_uj(c.nuclear.0);
    let uj = (heat.max(0) / Q_PER_UJ) as i64;
    let (skin, core) = (c.skin_capacity(subs).0 as i128, c.core_capacity(subs).0 as i128);
    if skin + core > 0 {
        let to_skin = (uj as i128 * skin / (skin + core)) as i64;
        c.skin = Energy(to_skin);
        c.solid_energy = Energy(uj - to_skin);
    } else {
        c.skin = Energy(0);
        c.solid_energy = Energy(0);
        *c.surface_store(subs) += Energy(uj);
    }
    (c, heat - q_of_uj(uj))
}

/// Where the cells go: the plan, made before anything is written.
struct Fill {
    /// The body's ground row (the first solid under its soles; −1: the
    /// box's floor).
    ground: i64,
    /// Footprint columns, in fill order.
    cols: Vec<[i64; 2]>,
    /// Cells placed so far in each column, and the top one.
    count: Vec<i64>,
    top: Vec<i64>,
    dead: Vec<bool>,
    /// How many columns are in the footprint now, how many it starts
    /// with, and the layers it fills before it grows.
    fp: usize,
    grow: usize,
    layers: i64,
    up: i64,
    down: i64,
    /// Cells planned (solid from now on), and cells no cell may go in.
    taken: BTreeSet<[i64; 3]>,
    blocked: BTreeSet<[i64; 3]>,
    pieces: Option<BTreeSet<[usize; 3]>>,
    /// The pass: columns holding this many cells take one more.
    pass: i64,
    next: usize,
}

impl Fill {
    fn solid(&self, sim: &Sim, c: [i64; 3]) -> bool { self.taken.contains(&c) || ground::solid(&sim.world, c) }

    /// Whether a cell can take matter: inside, a resident fine cell, open
    /// air with no water, no piece there or reaching in, no body standing
    /// in it, not already planned.
    fn free(&self, sim: &Sim, c: [i64; 3]) -> bool {
        if !matches!(heat_route(sim, c), Some(Route::Cell(_))) || self.taken.contains(&c) || self.blocked.contains(&c) { return false }
        let cell = sim.world.get(c[0] as usize, c[1] as usize, c[2] as usize);
        if cell.substance != NONE || cell.water.0 != 0 || cell.solid_mass().0 != 0 { return false }
        let u = [c[0] as usize, c[1] as usize, c[2] as usize];
        if let Some(p) = &self.pieces { if p.contains(&u) || sim.bodies.reaches(u) { return false } }
        true
    }

    /// The cell column `k` takes next, if any: on its own last cell, or
    /// the air cell resting on support nearest the body's ground (up to
    /// `up` rows above it, `down` below).
    fn rest(&self, sim: &Sim, k: usize) -> Option<[i64; 3]> {
        let [x, y] = self.cols[k];
        if self.count[k] > 0 {
            let c = [x, y, self.top[k] + 1];
            return self.free(sim, c).then_some(c);
        }
        let mut z = self.ground + 1;
        if self.solid(sim, [x, y, z]) {
            let mut n = 0;
            while self.solid(sim, [x, y, z]) { z += 1; n += 1; if n > self.up { return None } }
        } else {
            let mut n = 0;
            while !self.solid(sim, [x, y, z - 1]) { z -= 1; n += 1; if n > self.down { return None } }
        }
        let c = [x, y, z];
        self.free(sim, c).then_some(c)
    }

    /// The next cell, in fill order (module docs), or `None`: no room.
    /// Each try either places a cell or retires a column, so it ends.
    /// `bears`: whether what goes there is enough to rest on; if not,
    /// nothing goes on it.
    fn next(&mut self, sim: &Sim, bears: bool) -> Option<[i64; 3]> {
        loop {
            while self.next < self.fp {
                let k = self.next;
                self.next += 1;
                if self.dead[k] || self.count[k] != self.pass { continue }
                match self.rest(sim, k) {
                    Some(c) => {
                        self.count[k] += 1;
                        self.top[k] = c[2];
                        if bears { self.taken.insert(c); } else { self.blocked.insert(c); self.dead[k] = true }
                        return Some(c);
                    }
                    None => self.dead[k] = true,
                }
            }
            // A pass over the footprint is done: every live column holds
            // more than `pass` cells. The next layer, else grow, else stack.
            self.next = 0;
            let live = (0..self.fp).any(|k| !self.dead[k]);
            if live && self.pass + 1 < self.layers { self.pass += 1 }
            else if self.fp < self.cols.len() { self.fp = (self.fp + self.grow).min(self.cols.len()); self.pass = 0 }
            else if live { self.pass += 1; self.layers = self.layers.max(self.pass + 1) }
            else { return None }
        }
    }
}

impl Bodies {
    /// Body `id` dies (module docs): its tissue becomes flesh cells
    /// (`flesh` of 255 of it) at 37 °C, its hands' matter drops, its books
    /// close (handed to the world plus the named `die_unplaced` line), its
    /// joint act ends (the partner gets `Interrupted`), and it leaves the
    /// list. Both books stay exact. Then, for each flesh cell, the caller
    /// calls `rot.adopt(&sim, at)` first and `rot.set_coat(at, coat)`
    /// second (module docs, "For rot"). Refused with nothing
    /// changed if there is no such body, no `flesh` in the world's table,
    /// or no room for the cells.
    pub fn die(&mut self, id: u64, sim: &mut Sim, flesh: u8) -> Result<Death, Refused> {
        let i = self.list.iter().position(|b| b.id == id).ok_or(Refused::NoBody)?;
        let fid = sim.world.subs.iter().position(|s| s.name == FLESH_NAME).ok_or(Refused::NoFlesh)? as u8;
        crate::fresh_cells(sim);
        let subs = sim.world.subs.clone();
        let b = &self.list[i];
        let mouth = b.mouth();
        let mass = b.frame + b.stomach_mass + mouth.0;
        let flesh_mass = (mass as i128 * flesh as i128 / ALL as i128) as i64;
        let full = full_flesh_mass(fid, &subs);
        let whole = flesh_mass / full;
        let part = flesh_mass % full;
        let held: Vec<Held> = b.hands.iter().flatten().copied().collect();
        let n = whole as usize + (part > 0) as usize + held.len();

        // The plan: every cell found before any is written.
        let c0 = b.feet_cell();
        let mut g = c0[2] - 1;
        while g >= 0 && !ground::solid(&sim.world, [c0[0], c0[1], g]) { g -= 1 }
        let size = lying_size(&b.build);
        let (len, wid, thick) = (cells_ceil(size[0]).max(1), cells_ceil(size[1]).max(1), cells_ceil(size[2]).max(1));
        let reach = len.max(wid) + cells_ceil(1_000_000);
        let (fx, fy) = (b.facing[0] as i128, b.facing[1] as i128);
        let mut cols: Vec<(i128, [i64; 2])> = Vec::new();
        for dy in -reach..=reach { for dx in -reach..=reach {
            let (x, y) = (c0[0] + dx, c0[1] + dy);
            if !ground::inside_xy(&sim.world, x, y) { continue }
            // Elliptical distance with the long axis along the heading
            // (facing is scaled to 1000): along²/len² + across²/wid².
            let along = dx as i128 * fx + dy as i128 * fy;
            let across = -(dx as i128) * fy + dy as i128 * fx;
            cols.push((along * along * (wid * wid) as i128 + across * across * (len * len) as i128, [x, y]));
        } }
        cols.sort();
        let cols: Vec<[i64; 2]> = cols.into_iter().map(|c| c.1).collect();
        // Other bodies' space: no cell goes into one.
        let blocked: BTreeSet<[i64; 3]> = self.list.iter().filter(|o| o.id != id).flat_map(space_of).collect();
        let fp0 = ((n as i64 + thick - 1) / thick).max(1) as usize;
        let mut plan = Fill {
            ground: g, count: vec![0; cols.len()], top: vec![0; cols.len()], dead: vec![false; cols.len()],
            fp: fp0.min(cols.len()), grow: (fp0 / 2).max(1), layers: thick, up: b.build.up_rows().max(1), down: b.build.down_rows().max(1),
            cols, taken: BTreeSet::new(), blocked,
            pieces: (!sim.bodies.pieces.is_empty()).then(|| sim.bodies.occupied(&sim.world)), pass: 0, next: 0,
        };
        // Whether each cell to come can be rested on, in the order written.
        let bears = |s: u8, solid: i64| solid * 5 >= subs[s as usize].full_mass.0;
        let mut order = vec![true; whole as usize];
        if part > 0 { order.push(bears(fid, flesh_cell(fid, part, BODY_T, &subs).solid_mass().0)) }
        order.extend(held.iter().map(|h| bears(h.substance, h.solid.iter().sum())));
        let mut cells = Vec::with_capacity(n);
        for b in order { cells.push(plan.next(sim, b).ok_or(Refused::NoRoom)?) }

        // The joint act ends: the partner is let go.
        let mut b = self.list.remove(i);
        let w = &sim.world;
        for p in self.list.iter_mut() {
            let Mode::Joint(j) = &p.mode else { continue };
            if j.partner != id { continue }
            match j.role {
                crate::joint::Role::Carried => {
                    // Down off the dead carrier's shoulder: on its feet if
                    // there is ground under it, else it falls.
                    let c = p.feet_cell();
                    if ground::solid(w, [c[0], c[1], c[2] - 1]) { walk::stop(p, w) } else { p.feet = [None, None]; p.mode = Mode::Fall { from_z: p.pos[2] } }
                }
                _ => walk::stop(p, w),
            }
            self.pending.push((p.id, Outcome::Interrupted));
        }
        self.pending.retain(|o| o.0 != id);

        // Height and motion to heat (inside the body).
        let drop = b.pos[2] - ground::top_um(g);
        if drop > 0 {
            let wk = potential(b.mass(), drop);
            b.gravity_work += wk;
            b.heat += wk;
        }
        b.heat += kinetic(b.mass(), b.vel);
        b.vel = [0; 3];
        let e0 = b.energy();
        let m0 = b.mass();
        let (world_uj0, world_mass0) = (sim.books.commands, sim.books.commands_mass);
        let mut d = Death { id, mass, flesh_mass, kept_mass: mass - flesh_mass, given: e0, coat: crate::pose::coat(&b), ..Death::default() };

        // Write a planned cell, booked as a `Put` is.
        let put = |sim: &mut Sim, c: [i64; 3], new: Cell| {
            let (x, y, z) = (c[0] as usize, c[1] as usize, c[2] as usize);
            let old = *sim.world.get(x, y, z);
            let (mut before, mut after) = (Totals::default(), Totals::default());
            before.add(&old, &subs);
            after.add(&new, &subs);
            sim.place(x, y, z, new).expect("a planned cell takes matter");
            sim.books.commands += after.energy() - before.energy();
            sim.books.commands_mass += after.mass() - before.mass();
        };
        let mut next = cells.into_iter();
        for k in 0..whole + (part > 0) as i64 {
            let c = next.next().unwrap();
            let cell = flesh_cell(fid, if k < whole { full } else { part }, BODY_T, &subs);
            d.chemical_uj += cell.chemical(&subs).0 as i128;
            put(sim, c, cell);
            d.flesh.push(c);
        }
        for h in &held {
            let c = next.next().unwrap();
            let t = sim.world.get(c[0] as usize, c[1] as usize, c[2] as usize).gas_temperature();
            let (cell, rest) = held_cell(h, t, &subs);
            put(sim, c, cell);
            b.heat += rest;
            d.dropped.push(c);
            d.held_mass += h.mass();
        }
        b.hands = [None, None];

        d.world_uj = sim.books.commands - world_uj0;
        d.world_mass = sim.books.commands_mass - world_mass0;
        // The body's books close: what it handed to the world, and the
        // named rest (`die_unplaced`).
        d.handed_q = d.world_uj * Q_PER_UJ;
        d.handed_mass = d.world_mass as i64;
        d.die_unplaced_q = e0 - d.handed_q;
        d.die_unplaced_mass = m0 - d.handed_mass;
        b.store = 0;
        b.heat = 0;
        b.stomach = 0;
        b.stomach_mass = 0;
        b.frame = 0;
        b.mode = Mode::Stand;
        debug_assert_eq!((b.energy(), b.mass()), (0, 0));
        b.given += d.handed_q;
        b.given_mass += d.handed_mass;
        debug_assert_eq!(b.gap(), (-d.die_unplaced_q, -d.die_unplaced_mass), "all but the named line handed over");
        b.given += d.die_unplaced_q;
        b.given_mass += d.die_unplaced_mass;
        debug_assert_eq!(b.gap(), (0, 0), "a dead body's books close");
        self.died.deaths += 1;
        self.died.unplaced_q += d.die_unplaced_q;
        self.died.unplaced_mass += d.die_unplaced_mass as i128;
        self.loads = crate::loads(&self.list);
        Ok(d)
    }
}
