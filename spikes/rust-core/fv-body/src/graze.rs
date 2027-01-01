//! Grazing and browsing: a mouthful of leaf out of a cell straight into the
//! stomach, and what can't be digested out again as dung.
//!
//! A capability of the body: [`crate::Act::Graze`]. Nothing here decides to eat;
//! a mind does. For any four-footed body: nothing in it knows a kind.
//!
//! A standing, still body turns to the cell, puts its head down (or up) to it
//! and takes a mouthful of grass or leaves each [`CROP`] ticks, chewing included,
//! until it has had what was asked for, its stomach is full
//! ([`crate::drink::stomach_max`]) or nothing is left within a muzzle's way
//! ([`crate::drink::BESIDE`]). Then its head comes up, and [`Outcome::Ate`] says how
//! much. `Refused`, at once or once it is down, if there was none. It leaves the
//! foot of the plant ([`LEAVES_PERMILLE`]), which grows again.
//!
//! ## How much
//!
//! By its mass to the ¾, 53 mg of dry matter a second for 25 kg and 12 mg for
//! 3.5 kg: 3.2 and 0.7 g a minute, what the animals' valley gives a roe and a hare
//! (`spikes/wildlife`, `bite_mg`: 800 and 200 mg in 15 s).
//!
//! ## What it is worth
//!
//! [`worth`] of the dry matter is food, by who eats and what; no worth, and it is
//! refused. The rest stays in the gut ([`Body::waste`]) until the food it came with
//! has been digested, and then is dung ([`Body::dung`]). Each time there is a load
//! of that ([`LOAD`]), it is let go into the soil under the body, as blood is (`bleed`),
//! with the food's mineral and some of the gut's water ([`MOIST`]).
//!
//! Gaps: one worth for every month, plant and animal (the animals' valley has 600 ‰
//! for a roe, by month, and 550 for a hare); digestion is as fast as a person's
//! (`eat::DIGEST_Q`), where a roe's food stays ten hours; no cud; it lets go by itself
//! when it is still and awake, as the bladder does, and not by its mind's choice;
//! dung goes straight into the soil and doesn't lie on it, and rot isn't told of it;
//! where no soil is in reach it is held.
//!
//! ## Books
//!
//! As a take's (`eat`): the matter leaves the cell with its share of the cell's
//! water and heat, the world's books take it as command input and the body's as
//! taken. It comes to 37 °C with the body's heat, as a bite does. Lifting it to the
//! shoulder is muscle work at 25 % efficiency, all to heat. Dung holds the plant's
//! own energy a gram, which soil's organic matter holds too ([`PLANT_CHEMICAL`]), so
//! only warmth can be left over on the way back ([`crate::Bodies::soaked_q`]).

use crate::body::*;
use crate::drink::{self, Stage, HEAD_TICKS};
use crate::units::*;
use fv_core::cell::{Cell, CHAR, MINERAL, VOLATILE};
use fv_core::sim::Sim;
use fv_core::substance::{CHAR_CHEMICAL, GRASS, LEAVES};

/// Ticks a mouthful takes, its chewing included \[U\].
pub const CROP: u32 = 20;
/// A mouthful's dry matter, ng for each W^¾, W in g: 53 mg at 25 kg.
const MOUTHFUL: i128 = 26_800;
/// What of a full cell's dry matter an animal leaves standing, ‰ \[U\]: 100 g a m²
/// of grass.
pub const LEAVES_PERMILLE: i64 = 200;
/// Less than this is nothing, µg: what the shares of a mouthful round away.
const GRAIN: i64 = 10;
/// How much of a plant's dry matter is food to a four-footed grazer, ‰: what the
/// animals' valley has for a roe, April to September (`wildlife`, `ROE_DIGEST_PM`).
pub const WORTH: i64 = 600;
/// A load of dung's dry matter, µg a g of body \[U\]: 12 g for a roe, about twenty
/// a day.
pub const LOAD: i64 = 500;
/// Water that goes with dung, ‰ of its dry matter \[U\].
pub const MOIST: i64 = 2_000;
/// The energy of grass's, leaves' and soil's volatile matter, µJ a µg.
pub const PLANT_CHEMICAL: i64 = 15_600;

/// Grazing in progress.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Grazing {
    pub cell: [i64; 3],
    /// Dry matter asked for, and what it has had, µg.
    pub want: i64,
    pub dry: i64,
    /// All it has had, water too, µg, and its food energy, µJ.
    pub mass: i64,
    pub energy: i64,
    /// Ticks into this stage.
    pub t: u32,
    pub stage: Stage,
}

impl Grazing {
    /// How far its head is down, 0 to 1 (render side), `frac` into the tick.
    pub fn low(&self, frac: f32) -> f32 {
        let u = ((self.t as f32 + frac) / HEAD_TICKS as f32).min(1.0);
        match self.stage { Stage::Down => u, Stage::Drink => 1.0, Stage::Up => 1.0 - u }
    }

    /// Where its mouth is about the tuft (render side): ahead, to its left and up, in
    /// lengths of its head. `full` is its mouthful: each has its own spot, gone to
    /// while the last is chewed, and a tug up and back as it comes away.
    pub fn mouth(&self, full: i64, frac: f32) -> (f32, f32, f32) {
        let had = (self.dry + full / 2) / full.max(1);
        // (Its spots: a slow sweep from side to side, never twice quite the same.)
        let spot = |n: i64| if n == 0 { [0.0; 2] } else { let n = n as f32; [0.25 * (n * 2.3).sin(), 0.55 * (n * 0.9).sin()] };
        let u = if self.stage == Stage::Drink { ((self.t % CROP) as f32 + frac) / CROP as f32 } else { 0.0 };
        let (a, b) = (spot(had), spot(had + 1));
        let k = (u / 0.6).min(1.0);
        let k = k * k * (3.0 - 2.0 * k);
        let tug = if had > 0 && u < 0.4 { (u / 0.4 * std::f32::consts::PI).sin() } else { 0.0 };
        let jaw = if u > 0.4 { 0.05 * ((u - 0.4) / 0.6 * 3.0 * std::f32::consts::TAU).sin() } else { 0.0 };
        (a[0] + (b[0] - a[0]) * k - 0.3 * tug, a[1] + (b[1] - a[1]) * k, 0.35 * tug + jaw)
    }
}

/// A body's mouthful, µg of dry matter.
pub fn mouthful(b: &Body) -> i64 {
    let g = (b.build.mass / 1_000_000) as i128;
    ((isqrt(isqrt(g * g * g * 1_000_000_000_000)) * MOUTHFUL / 1_000_000) as i64).max(1)
}

/// What of `food`'s dry matter a body digests, ‰; `None`: it isn't food to it.
pub fn worth(build: &Build, food: u8) -> Option<i64> {
    match food { GRASS | LEAVES if build.quad().is_some() => Some(WORTH), _ => None }
}

/// The energy of what is undigested, µJ.
pub(crate) fn chemical(dung: [i64; 2]) -> i64 { dung[0] * PLANT_CHEMICAL + dung[1] * CHAR_CHEMICAL.0 }

/// The dry matter an animal can crop from cell `c` now, µg.
pub fn leaf(sim: &Sim, c: [i64; 3]) -> i64 {
    let w = &sim.world;
    if c.iter().any(|&v| v < 0) || c[0] >= w.nx as i64 || c[1] >= w.ny as i64 || c[2] >= w.nz as i64 { return 0 }
    let cell = w.get(c[0] as usize, c[1] as usize, c[2] as usize);
    if !matches!(cell.substance, GRASS | LEAVES) || cell.nuclear.0 != 0 { return 0 }
    let over = cell.solid_mass().0 - w.subs[cell.substance as usize].full_mass.0 * LEAVES_PERMILLE / 1000;
    if over > GRAIN { over } else { 0 }
}

/// Start grazing at cell `c`, up to `want` µg of dry matter (module docs).
pub fn start(b: &mut Body, c: [i64; 3], want: i64, sim: &Sim) -> Option<Outcome> {
    if b.build.quad().is_none() || b.mode != Mode::Stand || b.vel != [0; 3] || want <= 0 || !drink::reaches(b, c) || leaf(sim, c) == 0 || b.stomach_mass >= drink::stomach_max(b) { return Some(Outcome::Refused) }
    let to = crate::walk::toward([b.pos[0], b.pos[1]], [c[0] * CELL + CELL / 2, c[1] * CELL + CELL / 2], 1000);
    if to.1 > CELL / 2 && to.0 != [0, 0] { b.facing = to.0; crate::walk::stand_feet(b, &sim.world) }
    b.mode = Mode::Graze(Grazing { cell: c, want, dry: 0, mass: 0, energy: 0, t: 0, stage: Stage::Down });
    None
}

/// One tick of grazing.
pub fn step(b: &mut Body, mut g: Grazing, sim: &mut Sim) -> Option<Outcome> {
    g.t += 1;
    match g.stage {
        Stage::Down => if g.t >= HEAD_TICKS { (g.stage, g.t) = (Stage::Drink, 0) },
        Stage::Drink => if g.t % CROP == 0 {
            // A mouthful, from the tuft beside too when that one is cropped.
            let full = mouthful(b);
            let mut had = 0;
            loop {
                let some = bite(b, &mut g, full - had, sim);
                had += some;
                if had + GRAIN >= full || g.dry + GRAIN >= g.want || leaf(sim, g.cell) > 0 { break }
                let Some(c) = drink::beside(b, g.cell, &|c| leaf(sim, c) > 0) else { break };
                g.cell = c;
            }
            // (Less than a mouthful: no more here, or its stomach is full.)
            if had + GRAIN < full || g.dry + GRAIN >= g.want { (g.stage, g.t) = (Stage::Up, 0) }
        },
        Stage::Up => if g.t >= HEAD_TICKS {
            b.mode = Mode::Stand;
            return Some(if g.mass > 0 { Outcome::Ate { mass: g.mass, energy: g.energy } } else { Outcome::Refused });
        },
    }
    b.mode = Mode::Graze(g);
    None
}

/// End it early (a new act, or a fall): what it has had.
pub fn stop(b: &Body) -> Option<Outcome> {
    match &b.mode { Mode::Graze(g) if g.mass > 0 => Some(Outcome::Ate { mass: g.mass, energy: g.energy }), _ => None }
}

/// Up to `most` µg of dry matter from the cell into the stomach, exact: µg.
fn bite(b: &mut Body, g: &mut Grazing, most: i64, sim: &mut Sim) -> i64 {
    let there = leaf(sim, g.cell);
    if there == 0 { return 0 }
    let c: Cell = *sim.world.get(g.cell[0] as usize, g.cell[1] as usize, g.cell[2] as usize);
    let Some(worth) = worth(&b.build, c.substance) else { return 0 };
    let dry = c.solid_mass().0;
    let room = (drink::stomach_max(b) - b.stomach_mass).max(0);
    let m = most.min(g.want - g.dry).min(there).min((room as i128 * dry as i128 / (dry + c.water.0) as i128) as i64);
    if m <= 0 { return 0 }
    let share = |v: i64| (v as i128 * m as i128 / dry as i128) as i64;
    let parts = c.solid.map(|v| share(v.0));
    let (water, skin, core) = (share(c.water.0), share(c.skin.0), share(c.solid_energy.0));
    let got = parts.iter().sum::<i64>();
    let mass = got + water;
    if got <= 0 { return 0 }
    let s = &sim.world.subs[c.substance as usize];
    let chem = crate::eat::chemical(s, parts);
    let warm = q_of_uj(crate::die::warmth_uj(parts, water, s.specific_heat));
    let came = q_of_uj(skin + core);
    let lift = 4 * potential(mass, (b.pos[2] + b.build.leg - (g.cell[2] * CELL + CELL / 2)).max(0));
    // One too starved to lift it, or to bring it to 37 °C, can't take it in.
    if b.store < lift || b.heat + b.store - lift + came < warm { return 0 }
    let mut new = c;
    for k in 0..3 { new.solid[k].0 -= parts[k] }
    new.water.0 -= water;
    new.skin.0 -= skin;
    new.solid_energy.0 -= core;
    crate::write_cell(sim, g.cell, new);
    sim.books.commands -= (skin + core + chem) as i128;
    sim.books.commands_mass -= mass as i128;
    b.taken += came + q_of_uj(chem);
    b.taken_mass += mass;
    let waste = [VOLATILE, CHAR].map(|k| parts[k] - parts[k] * worth / 1000);
    let food = chem - chemical(waste);
    b.stomach_mass += mass;
    b.stomach += q_of_uj(food);
    for k in 0..2 { b.waste[k] += waste[k] }
    b.gut_water += water;
    b.gut_ash += parts[MINERAL];
    b.gut_heat += warm;
    b.heat += came - warm;
    b.burn(lift);
    if b.heat < 0 { b.burn((-b.heat).min(b.store.max(0))) }
    g.dry += got;
    g.mass += mass;
    g.energy += food;
    got
}

/// Lets a load of dung go if there is one, still and awake on the ground: once
/// every [`crate::HEAT_EVERY`] ticks.
pub(crate) fn lets_go(b: &mut Body, sim: &mut Sim, soaked: &mut i128, pours: &mut u64) {
    let all = b.dung[0] + b.dung[1];
    if all == 0 || b.asleep || b.vel != [0; 3] || !matches!(b.mode, Mode::Stand | Mode::Posture(_) | Mode::Graze(_)) { return }
    if all < (b.build.mass / 1_000_000 * LOAD).max(1) { return }
    // (Its share of the mineral of all the food.)
    let (dung, ash) = (b.dung, (b.gut_ash as i128 * all as i128 / (all + b.waste[0] + b.waste[1]) as i128) as i64);
    for at in crate::bleed::runs(sim, b.pos, b.id) {
        let c = sim.world.get(at[0] as usize, at[1] as usize, at[2] as usize);
        let room = (c.water_capacity(&sim.world.subs).0 as i128 * crate::bleed::SOAK_TO as i128 / 1000) as i64 - c.water.0;
        // (Into soil too wet to take its water it goes dry.)
        let water = (all * MOIST / 1000).min(b.gut_water).min(room).max(0);
        let mass = dung[0] + dung[1] + ash + water;
        let warm = b.gut_heat.max(0) * mass as i128 / b.stomach_mass.max(1) as i128;
        let leave = |b: &mut Body, s: i64| {
            for k in 0..2 { b.dung[k] -= s * dung[k] }
            b.gut_ash -= s * ash;
            b.gut_water -= s * water;
            b.stomach_mass -= s * mass;
            b.gut_heat -= s as i128 * warm;
        };
        let Some(beyond) = crate::bleed::put(b, sim, at, [dung[0], dung[1], ash], water, b.pos[2], &leave) else { continue };
        *soaked += beyond;
        *pours += 1;
        return;
    }
}
