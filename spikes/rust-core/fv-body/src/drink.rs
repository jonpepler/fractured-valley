//! Drinking (WO24): water from an open-water cell into the stomach.
//!
//! A capability of the body: [`crate::Act::Drink`]. Nothing here decides to
//! drink; a mind does. From there a body short of water takes it up
//! (`breath::take_up_water`).
//!
//! A standing, still body turns to the cell, gets its mouth or hands down to
//! it (a person kneels to water at its feet and drinks from its cupped hands;
//! an animal puts its head down), and takes a mouthful each [`GULP`] ticks,
//! until it has had what was asked for, its stomach is full ([`stomach_max`])
//! or there is no more within its reach ([`BESIDE`]). Then it gets up, and [`Outcome::Drank`] says how
//! much. `Refused`, at once or once it is down, if there was none.
//!
//! ## How fast
//!
//! A person's mouthful is 16 g ([`MOUTHFUL`]): the mean sip of water in natural
//! drinking (Bennett, Van Lieshout, Pelletier & Steele 2009, Dysphagia,
//! "Sip-sizing behaviors in natural drinking conditions"; read in a search
//! summary), one a second [U]. Others by their mass, 0.23 g/s a kg \[approx\]:
//! a cat's laps come to about half that a kg, a dog's to about as much, and a
//! cow's to three times it.
//!
//! ## Books
//!
//! As a take's (`eat`): the water leaves the cell with its share of the cell's
//! heat (not what ash in it holds), the world's books take it as command input and the body's as taken.
//! In the mouth it comes to 37 °C with the body's heat, as a bite does.
//! Raising it to the mouth is muscle work at 25 % efficiency, all to heat.

use crate::body::*;
use crate::units::*;
use fv_core::sim::Sim;
use fv_core::substance::WATER_SPECIFIC_HEAT;
use fv_core::units::Mass;

/// Ticks a mouthful takes.
pub const GULP: u32 = 20;
/// A mouthful, µg, of a person of [`PERSON_KG`].
pub const MOUTHFUL: i64 = 16_000_000;
const PERSON_KG: i64 = 70_000_000_000;
/// Ticks an animal takes to put its head down, and up again [U].
pub const HEAD_TICKS: u32 = 16;
/// How far from the cell it was sent to a drinker goes on, µm: a hand's or a
/// muzzle's way, so what it gets doesn't hang on how big a cell is. (Water
/// doesn't flow in to fill a cell yet.)
pub const BESIDE: i64 = 300_000;

/// A drink in progress.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Drinking {
    pub cell: [i64; 3],
    /// What was asked for, and what it has had, µg.
    pub want: i64,
    pub mass: i64,
    /// Ticks into this stage, and what getting down or up takes.
    pub t: u32,
    pub down: u32,
    pub stage: Stage,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Stage { Down, Drink, Up }

impl Drinking {
    /// How far down it is, 0 to 1 (render side), `frac` into the tick.
    pub fn low(&self, frac: f32) -> f32 {
        let u = ((self.t as f32 + frac) / self.down.max(1) as f32).min(1.0);
        match self.stage { Stage::Down => u, Stage::Drink => 1.0, Stage::Up => 1.0 - u }
    }
}

/// A body's mouthful, µg.
pub fn mouthful(b: &Body) -> i64 { ((MOUTHFUL as i128 * b.build.mass as i128 / PERSON_KG as i128) as i64).max(1) }

/// The most its stomach holds, µg: a person's 2 kg (`eat::STOMACH_MAX`), and
/// others' by their mass [U].
pub fn stomach_max(b: &Body) -> i64 {
    if b.build.plan == Plan::Biped { crate::eat::STOMACH_MAX } else { (crate::eat::STOMACH_MAX as i128 * b.build.mass as i128 / PERSON_KG as i128) as i64 }
}

/// Whether its mouth or hands get to cell `c`.
pub(crate) fn reaches(b: &Body, c: [i64; 3]) -> bool {
    if b.build.plan == Plan::Biped { return crate::eat::reach2(b, c) <= b.build.arm as i128 * b.build.arm as i128 }
    // An animal's nose: out in front as far as half its body and its neck, and
    // down to a quarter of a leg under its feet [U].
    let len = match b.build.plan { Plan::Quadruped(q) => q.body / 2, _ => 0 };
    let out = len + b.build.height.max(CELL);
    let far = (0..2).map(|k| { let d = (b.pos[k] - (b.pos[k].clamp(c[k] * CELL, c[k] * CELL + CELL))) as i128; d * d }).sum::<i128>();
    far <= out as i128 * out as i128 && (c[2] + 1) * CELL >= b.pos[2] - (b.build.leg / 4).max(CELL) && c[2] * CELL <= b.pos[2] + b.build.height
}

/// The open water in cell `c`, µg, if it can be drunk from now.
fn water(sim: &Sim, c: [i64; 3]) -> i64 {
    let w = &sim.world;
    if c.iter().any(|&v| v < 0) || c[0] >= w.nx as i64 || c[1] >= w.ny as i64 || c[2] >= w.nz as i64 { return 0 }
    let (x, y, z) = (c[0] as usize, c[1] as usize, c[2] as usize);
    let cell = w.get(x, y, z);
    if cell.open_water() { cell.water.0 } else { 0 }
}

/// Start drinking up to `want` µg from cell `c` (module docs).
pub fn start(b: &mut Body, c: [i64; 3], want: i64, sim: &Sim) -> Option<Outcome> {
    if b.mode != Mode::Stand || b.vel != [0; 3] || want <= 0 || !reaches(b, c) || water(sim, c) == 0 || b.stomach_mass >= stomach_max(b) { return Some(Outcome::Refused) }
    let to = crate::walk::toward([b.pos[0], b.pos[1]], [c[0] * CELL + CELL / 2, c[1] * CELL + CELL / 2], 1000);
    if to.1 > CELL / 2 && to.0 != [0, 0] { b.facing = to.0; crate::walk::stand_feet(b, &sim.world) }
    let down = if b.build.plan == Plan::Biped { crate::wild::Posture::Kneel.down_ticks() } else { HEAD_TICKS };
    b.mode = Mode::Drink(Drinking { cell: c, want, mass: 0, t: 0, down, stage: Stage::Down });
    None
}

/// One tick of drinking.
pub fn step(b: &mut Body, mut d: Drinking, sim: &mut Sim) -> Option<Outcome> {
    d.t += 1;
    match d.stage {
        Stage::Down => if d.t >= d.down { (d.stage, d.t) = (Stage::Drink, 0) },
        Stage::Drink => if d.t % GULP == 0 {
            // A mouthful, from the water beside too when that cell runs dry.
            let full = mouthful(b);
            let mut had = 0;
            loop {
                let some = sip(b, &d, full - had, sim);
                (had, d.mass) = (had + some, d.mass + some);
                if had >= full || d.mass >= d.want || water(sim, d.cell) > 0 { break }
                let Some(c) = beside(b, d.cell, &|c| water(sim, c) > 0) else { break };
                d.cell = c;
            }
            if had == 0 || d.mass >= d.want { (d.stage, d.t) = (Stage::Up, 0) }
        },
        Stage::Up => if d.t >= d.down {
            b.mode = Mode::Stand;
            return Some(if d.mass > 0 { Outcome::Drank { mass: d.mass } } else { Outcome::Refused });
        },
    }
    b.mode = Mode::Drink(d);
    None
}

/// The nearest cell with something in it (`has`) to a cell `c` drunk dry or cropped,
/// within [`BESIDE`] of it, no higher, and in the body's reach.
pub(crate) fn beside(b: &Body, c: [i64; 3], has: &dyn Fn([i64; 3]) -> bool) -> Option<[i64; 3]> {
    let r = cells_ceil(BESIDE);
    let mut near: Vec<(i64, [i64; 3])> = Vec::new();
    for z in -r..=0 { for y in -r..=r { for x in -r..=r {
        let at = [c[0] + x, c[1] + y, c[2] + z];
        if has(at) && reaches(b, at) { near.push((x * x + y * y + z * z, at)) }
    } } }
    near.into_iter().min().map(|n| n.1)
}

/// End a drink early (a new act, or a fall): what it has had.
pub fn stop(b: &Body) -> Option<Outcome> {
    match &b.mode { Mode::Drink(d) if d.mass > 0 => Some(Outcome::Drank { mass: d.mass }), _ => None }
}

/// Up to `most` µg from the cell into the stomach, exact: µg.
fn sip(b: &mut Body, d: &Drinking, most: i64, sim: &mut Sim) -> i64 {
    let there = water(sim, d.cell);
    let m = most.min(d.want - d.mass).min(stomach_max(b) - b.stomach_mass).min(there);
    if m <= 0 { return 0 }
    let lift = 4 * potential(m, (b.pos[2] + b.build.leg - (d.cell[2] * CELL + CELL / 2)).max(0));
    if b.store < lift { return 0 }
    let c = *sim.world.get(d.cell[0] as usize, d.cell[1] as usize, d.cell[2] as usize);
    // The water's share of the heat; what ash or char lies in it keeps its own.
    let all = c.solid_capacity(&sim.world.subs).0.max(1);
    let share = |v: i64| (v as i128 * (Mass(m) * WATER_SPECIFIC_HEAT).0 as i128 / all as i128) as i64;
    let warm = q_of_uj(crate::die::warmth_uj([0; 3], m, crate::die::FLESH_HEAT));
    // One too starved to bring it to 37 °C can't take it in.
    if b.heat + b.store + q_of_uj(share(c.skin.0) + share(c.solid_energy.0)) < warm { return 0 }
    let mut c = c;
    let (skin, core) = (share(c.skin.0), share(c.solid_energy.0));
    c.water.0 -= m;
    c.skin.0 -= skin;
    c.solid_energy.0 -= core;
    crate::write_cell(sim, d.cell, c);
    sim.books.commands -= (skin + core) as i128;
    sim.books.commands_mass -= m as i128;
    let came = q_of_uj(skin + core);
    b.taken += came;
    b.taken_mass += m;
    b.stomach_mass += m;
    b.gut_water += m;
    b.gut_heat += warm;
    b.heat += came - warm;
    b.burn(lift);
    if b.heat < 0 { b.burn((-b.heat).min(b.store.max(0))) }
    m
}
