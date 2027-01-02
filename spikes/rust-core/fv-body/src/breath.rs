//! Breath: burnt food leaves a body as gas (WO24).
//!
//! A body's fat is its store: [`FAT_UJ_PER_UG`] for each µg. As the store is
//! spent the fat goes with it, and its mass has to go somewhere. It is
//! breathed out: the fat takes oxygen from the air and leaves as carbon
//! dioxide and water vapour, so a body gets lighter as it starves (at rest
//! a person burns about 170 g of fat a day) and a sealed room gets stale.
//!
//! ## How much
//!
//! Each breath (one for every [`crate::HEAT_EVERY`] ticks) brings the fat
//! back in step with the store ([`due`]), so nothing is carried over but
//! what is still to come:
//!
//! - **Fat burnt**, as tripalmitin, a common body fat:
//!   C₅₁H₉₈O₆ + 72.5 O₂ → 51 CO₂ + 49 H₂O. A gram takes 2.874 g of oxygen
//!   ([`O2_PER_FAT`]) and gives 2.780 g of CO₂ and 1.093 g of water.
//! - **Food digested** ([`digest`]) goes into the store as fat. Food holds
//!   less than half as much energy a gram, so most of its dry matter is
//!   left over, and leaves as gas with no oxygen taken: making fat from
//!   starch does give off CO₂ that way. Its share is set so that a gram of
//!   starch eaten and burnt gives its real CO₂ to 4 % and takes its real
//!   oxygen to 6 % ([`CO2_OF_REST`]).
//!
//! ## Where
//!
//! Through the mouth ([`mouth_at`]): the open air cell it is in, else of
//! those round the body the nearest to it, then the next (a cell somebody
//! fills, itself or another, `air`, after all the rest), each giving no more than [`MOST_O2`] of its oxygen. The gases
//! leave at 37 °C and carry off the heat that made the water vapour. In a
//! generated valley the open air is held 40 cm at a time by the levels,
//! which take heat from a body but not yet gas, so there the breath is with
//! the outside air (`Books::climate_gas`), as rot's is on its slow clock;
//! so is what air too short of oxygen can't give.
//!
//! ## Books
//!
//! `fat + oxygen = carbon dioxide + vapour`, to the µg. The body gives the
//! gases and their heat (`given`, `given_mass`) and takes the oxygen and its
//! heat (`taken`, `taken_mass`); the world's books take the same as command
//! input. The burnt fat's own warmth stays in the body; all of the
//! difference is its heat.
//!
//! Known gap (23 Dec 2026, owner WO24): breath over coarse air goes to the
//! outside air (tests/breath.rs,
//! `over_coarse_air_the_breath_stays_around_the_body`).
//!
//! Water it is short of ([`Body::thirst`]) comes from what is in its stomach,
//! drunk (`drink`) or eaten ([`take_up_water`]).
//!
//! Other gaps: a body short of oxygen doesn't suffocate; water it isn't short
//! of, and what can't be digested, stay in the gut (no waste), and a
//! body loses no other water by breath or sweat, so only the wounded are ever
//! short of it (`water` has the rest of the day's loss, off by default); a starving body burns no
//! lean tissue.

use crate::body::*;
use crate::units::*;
use crate::{heat_route, Route};
use fv_core::sim::Sim;
use fv_core::substance::{Gas, CELL_VOLUME_ML, GAS_SPECIFIC_HEAT, LATENT_HEAT_VAPOUR};
use fv_core::units::{Mass, Temperature};

/// Oxygen a gram of fat takes to burn, ‰ of its mass (72.5 × 31.998 /
/// 807.3).
pub const O2_PER_FAT: i64 = 2_874;
/// CO₂'s share of burnt fat's gases, ‰ by mass (51 × 44.009 / (51 × 44.009
/// + 49 × 18.015)); the rest is water vapour.
pub const CO2_OF_FAT: i64 = 718;
/// CO₂'s share of what is left of food once its energy is in the store as
/// fat, ‰ by mass; the rest is water vapour. (Starch, C₆H₁₀O₅ at 17 MJ/kg,
/// makes 0.436 g of fat a gram: of the CO₂ and water it gives in all,
/// 1.628 and 0.556 g, what burning that fat doesn't give is 0.416 and
/// 0.079 g.)
pub const CO2_OF_REST: i64 = 840;
/// The most of a cell's oxygen one breath takes: a quarter (‰).
pub const MOST_O2: i64 = 250;

/// What a body has to breathe out, µg.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Due {
    /// Fat burnt (with oxygen).
    pub burnt: i64,
    /// What's left of digested food (without).
    pub rest: i64,
    /// The body's fat after.
    pub fat: i64,
}

/// What is due: the fat brought back in step with the store, from the food
/// digested since the last breath. Never makes fat from nothing.
pub fn due(b: &Body) -> Due {
    let had = b.fat();
    let fat = ((b.store.max(0) / Q_PER_UJ) / FAT_UJ_PER_UG as i128).min((had + b.absorbed) as i128) as i64;
    let made = fat - had;
    let out = b.absorbed - made;
    let stored = (b.absorbed_q / Q_PER_UJ / FAT_UJ_PER_UG as i128) as i64;
    let burnt = (stored - made).clamp(0, out);
    Due { burnt, rest: out - burnt, fat }
}

/// What of the stomach's contents can still be digested, µg: not its water
/// and mineral, nor what never can be (`gut_water`, `gut_ash` and `waste` count the
/// mouth's too), nor what is already absorbed or is dung.
pub(crate) fn digestible(b: &Body) -> i64 {
    let in_mouth = match &b.mode { Mode::Eat(e) => e.mouth_mass - e.mouth_dry, _ => 0 };
    (b.stomach_mass - (b.gut_water + b.gut_ash + b.waste[0] + b.waste[1] - in_mouth) - b.absorbed - b.dung[0] - b.dung[1]).max(0)
}

/// Digestion of `d` q of the stomach's food energy into the store: its
/// share of the dry organic matter there is absorbed, to be breathed out or
/// kept as fat at the next breath, and the waste that came with it is dung. (The
/// food in the mouth isn't in it yet.)
pub fn digest(b: &mut Body, d: i128) {
    let d = d.min(b.stomach);
    if d <= 0 { return }
    let m = (digestible(b) as i128 * d / b.stomach) as i64;
    for k in 0..2 {
        let w = (b.waste[k] as i128 * d / b.stomach) as i64;
        b.waste[k] -= w;
        b.dung[k] += w;
    }
    b.stomach -= d;
    b.store += d;
    b.absorbed += m;
    b.absorbed_q += d;
}

/// The share of the stomach's water that a body short of it takes up in a
/// second, ppm: half in 12 minutes. Péronnet, Mignault, du Souich et al. 2012
/// (Eur. J. Appl. Physiol. 112:2213-2222) measured 11 to 13 for 300 mL of
/// water in 36 people. [approx] The same for every kind of body.
pub const DRINK_PPM: i64 = 962;

/// Water from the stomach (not the mouth) into the tissue that is short of it,
/// once every [`crate::HEAT_EVERY`] ticks. It takes its warmth along; its
/// mass stays the body's.
pub fn take_up_water(b: &mut Body) {
    let in_mouth = match &b.mode { Mode::Eat(e) => e.mouth_mass - e.mouth_dry, _ => 0 };
    let there = (b.gut_water - in_mouth).max(0);
    // (Rounded up, so the last of it goes too.)
    let m = ((there as i128 * DRINK_PPM as i128 * crate::HEAT_EVERY as i128 / 20 + 999_999) / 1_000_000).min(b.thirst as i128) as i64;
    if m <= 0 { return }
    // The tissue holds it at 37 °C. That warmth is mostly what it had in the
    // stomach; one starved, whose stomach, heat and store together can't make it
    // up, leaves the water where it is, or its heat would go below nothing.
    let need = q_of_uj(crate::die::warmth_uj([0; 3], m, crate::die::FLESH_HEAT));
    if need > b.gut_heat.max(0) + b.heat + b.store.max(0) { return }
    let was = b.warm_q();
    b.gut_water -= m;
    b.stomach_mass -= m;
    b.thirst -= m;
    b.frame += m;
    let warm = need.min(b.gut_heat.max(0));
    b.gut_heat -= warm;
    b.heat += was - b.warm_q() + warm;
    if b.heat < 0 { b.burn((-b.heat).min(b.store.max(0))) }
}

/// The gases of `burnt` µg of fat and `rest` µg of food's leavings: oxygen
/// taken, CO₂ and vapour given, µg.
fn gases(burnt: i64, rest: i64) -> (i64, i64, i64) {
    let o2 = (burnt as i128 * O2_PER_FAT as i128 / 1000) as i64;
    let all = burnt + o2;
    let co2 = ((all as i128 * CO2_OF_FAT as i128 + rest as i128 * CO2_OF_REST as i128) / 1000) as i64;
    (o2, co2, all + rest - co2)
}

/// The heat of gas `g` at `t`, µJ (without its latent heat).
fn warmth(m: i64, g: Gas, t: Temperature) -> i64 { (Mass(m) * GAS_SPECIFIC_HEAT[g as usize] * t).0 }

/// Where the mouth is, about, µm: by how it stands, sits or lies, along its
/// heading.
pub fn mouth_at(b: &Body) -> [i64; 3] {
    use crate::wild::Posture;
    let h = b.build.height;
    let upright = (h / 10, h * 9 / 10);
    let (ahead, up) = match (&b.build.plan, &b.mode) {
        // Coming down: where its head is.
        (_, Mode::Collapse(c)) => return c.at[crate::collapse::HEAD],
        // Fallen, face down, the head ahead (as `die::lying_parts` has it).
        (Plan::Biped, Mode::Lie { .. }) => (h * 385 / 1000, h * 6 / 100),
        (Plan::Biped, Mode::Rest(r)) if r.settled() => match r.posture {
            // (`rest`'s points: the head, or the buttocks under it.)
            Posture::Lie => (b.build.scaled(-800_000), h * 8 / 100 - crate::rest::sunk(b)),
            Posture::Sit => (b.build.scaled(-100_000), h - b.build.leg - crate::rest::sunk(b)),
            Posture::Kneel => (h / 10, h * 9 / 10 - b.build.leg / 2 - crate::rest::sunk(b)),
            Posture::Stoop => (h * 3 / 10, h * 3 / 4),
            _ => upright,
        },
        (Plan::Biped, Mode::Rest(r)) => (h / 10, h * 9 / 10 - r.low),
        // An animal's head is out ahead of its shoulders.
        (Plan::Quadruped(q), m) => {
            let neck = h - b.build.leg;
            let ahead = q.body / 2 + neck / 2;
            match m {
                Mode::Posture(p) if p.posture == Posture::Graze => (ahead, h / 20),
                // (At what it crops, once its head is down to it.)
                Mode::Graze(g) if g.stage == crate::drink::Stage::Drink => (ahead, (g.cell[2] * CELL + CELL / 2 - b.pos[2]).clamp(h / 20, h)),
                // (Nose round to the left, by its tail: `pose`.)
                Mode::Posture(p) if p.posture == Posture::Curled => {
                    let (back, left, up) = (q.body / 8, q.body * 3 / 10, neck / 3);
                    return [b.pos[0] - (b.facing[0] * back + b.facing[1] * left) / 1000, b.pos[1] + (b.facing[0] * left - b.facing[1] * back) / 1000, b.pos[2] + up];
                }
                Mode::Posture(p) if p.posture.lying() => (ahead, neck * 3 / 4),
                _ => (ahead, h * 17 / 20),
            }
        }
        _ => upright,
    };
    [b.pos[0] + b.facing[0] * ahead / 1000, b.pos[1] + b.facing[1] * ahead / 1000, b.pos[2] + up]
}

/// The body breathes out what is [`due`], into `air` (its open air cells).
/// Returns the fat burnt, µg.
pub(crate) fn breathe(b: &mut Body, sim: &mut Sim, air: &[[i64; 3]]) -> i64 {
    let d = due(b);
    let absorbed = std::mem::take(&mut b.absorbed);
    b.absorbed_q = 0;
    let inside = |b: &Body| b.warm_q() + kinetic(b.mass(), b.vel);
    let was = inside(b);
    b.stomach_mass -= absorbed;
    b.frame = b.lean - b.thirst + d.fat;
    let rest = d.rest - crate::urine::from_food(b, d.rest);
    // The food's warmth goes with it (as volatile matter's), and all the
    // warmth and motion that leave the body's stores are its heat.
    let warm = q_of_uj(crate::die::warmth_uj([absorbed, 0, 0], 0, crate::die::FLESH_HEAT)).min(b.gut_heat.max(0));
    b.gut_heat -= warm;
    b.heat += was - inside(b) + warm;
    let (mut burnt, mut rest) = (d.burnt, rest);
    if burnt + rest > 0 {
        let m = mouth_at(b);
        let far = |c: &[i64; 3]| (0..3).map(|k| { let v = (c[k] * CELL + CELL / 2 - m[k]) as i128; v * v }).sum::<i128>();
        let mut left: Vec<[i64; 3]> = air.to_vec();
        // The cell it is in, if it's further out than the air the body warms.
        let at = cell_of(m);
        if !left.contains(&at) && crate::open_air(sim, at) { left.push(at) }
        // (It mixes into a litre of air, one cell of 10 cm \[U\]; of smaller cells, into so many as make that up, a like part in each.)
        let mut parts = (1_000 / CELL_VOLUME_ML).max(1);
        while burnt + rest > 0 && !left.is_empty() {
            // (The body's own cells last: what air they have left is behind
            // it or in its clothes, not before its face: `air`.)
            let own = |c: &[i64; 3]| sim.world.get(c[0] as usize, c[1] as usize, c[2] as usize).shut();
            let k = (0..left.len()).min_by_key(|&k| (own(&left[k]), far(&left[k]), left[k])).unwrap();
            let c = left.swap_remove(k);
            let Some(Route::Cell(i)) = heat_route(sim, c) else { continue };
            let cell = &sim.world.cells[i];
            let has = cell.gas[Gas::Oxygen as usize].0;
            let part = |all: i64| (all + parts - 1) / parts;
            let some = part(burnt).min((has as i128 * MOST_O2 as i128 / O2_PER_FAT as i128) as i64).max(0);
            if some == 0 && burnt > 0 { continue }
            let wet = part(rest);
            let (o2, co2, vapour) = gases(some, wet);
            let (e_in, e_out) = heats(o2, co2, vapour, cell.gas_temperature());
            sim.world.sleep.touch(i / fv_core::world::BRICK_CELLS);
            let cell = &mut sim.world.cells[i];
            cell.gas[Gas::Oxygen as usize].0 -= o2;
            cell.gas[Gas::CarbonDioxide as usize].0 += co2;
            cell.gas[Gas::Vapour as usize].0 += vapour;
            cell.energy.0 += e_out - e_in;
            book(b, sim, [o2, co2, vapour], e_in, e_out);
            (burnt, rest) = (burnt - some, rest - wet);
            parts = (parts - 1).max(1);
        }
        // The rest with the air outside: through the world and out of it.
        if burnt + rest > 0 {
            let (o2, co2, vapour) = gases(burnt, rest);
            let (e_in, e_out) = heats(o2, co2, vapour, sim.world.ambient);
            book(b, sim, [o2, co2, vapour], e_in, e_out);
            let g = &mut sim.books.climate_gas;
            g[Gas::Oxygen as usize] -= o2 as i128;
            g[Gas::CarbonDioxide as usize] += co2 as i128;
            g[Gas::Vapour as usize] += vapour as i128;
            sim.books.climate_thermal += (e_out - e_in) as i128;
        }
    }
    // A body with too little heat to make the vapour burns for it (the fat
    // goes at the next breath); with nothing left to burn its gut cools.
    if b.heat < 0 { b.burn((-b.heat).min(b.store.max(0))) }
    if b.heat < 0 { b.gut_heat += b.heat; b.heat = 0 }
    d.burnt
}

/// The heat the oxygen brings in at the air's `t`, and what the gases take
/// out at 37 °C with the vapour's latent heat, µJ.
fn heats(o2: i64, co2: i64, vapour: i64, t: Temperature) -> (i64, i64) {
    (warmth(o2, Gas::Oxygen, t),
     warmth(co2, Gas::CarbonDioxide, crate::die::BODY_T) + warmth(vapour, Gas::Vapour, crate::die::BODY_T) + (Mass(vapour) * LATENT_HEAT_VAPOUR).0)
}

/// Both sides of a breath: the body's, and the world's as command input.
fn book(b: &mut Body, sim: &mut Sim, [o2, co2, vapour]: [i64; 3], e_in: i64, e_out: i64) {
    b.taken_mass += o2;
    b.given_mass += co2 + vapour;
    b.taken += q_of_uj(e_in);
    b.given += q_of_uj(e_out);
    b.heat += q_of_uj(e_in) - q_of_uj(e_out);
    sim.books.commands += (e_out - e_in) as i128;
    sim.books.commands_mass += (co2 + vapour - o2) as i128;
}
