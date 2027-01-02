//! Lost blood is matter (WO24): it leaves a wounded body and soaks into the
//! soil under it, with every book exact.
//!
//! What a wound does (how fast it bleeds, when the body goes down) isn't
//! decided here. The caller says how much blood goes and when
//! ([`Bodies::bleed`]), and saves up less than a [`DROP`].
//!
//! ## What it is
//!
//! Water, 79.7 % of its mass (Lijnema, Huizenga, Jager, Mackor & Gips 1993,
//! Clin. Chim. Acta 214:129-138: whole blood of 97 healthy people, dried and
//! weighed; figure and citation read in a search summary, the paper itself not
//! opened), and dry matter like lean tissue's. Soil's organic matter holds as much energy a gram as flesh's, so
//! nothing is lost or made as it soaks in. [approx] Real blood's dry matter
//! has less mineral than muscle and bone together.
//!
//! That is more water than its tissue has (70 %), so whoever bleeds is short
//! of water after ([`Body::thirst`]): a third of what was lost. Water in
//! its stomach makes it up (`breath::take_up_water`).
//!
//! ## Where
//!
//! It runs as a liquid does ([`runs`]): down from where the body is, through
//! grass, moss and fallen leaves, to the ground; into the soil there, two
//! cells deep, up to [`SOAK_TO`] of what its pores hold; and what doesn't fit
//! goes on along the ground, never up or through a wall: downhill first, or on
//! the flat into the nearest soil, to [`REACH`]. It comes at 37 °C, and its fall is heat
//! in it.
//!
//! In soil, dry matter holds less heat a gram than in flesh, at the same
//! temperature. What the blood held beyond that has nowhere to go but a
//! line of its own ([`crate::Bodies::soaked_q`]), 71 J a gram of it. Known gap:
//! real soil's organic matter holds about 1.92 J/g K and its mineral 0.75 (de
//! Vries 1963, Thermal properties of soils, in van Wijk's Physics of Plant
//! Environment), which would take most of that; the core has 0.8 for both.
//!
//! It soaks into ground too far off to be loaded at full detail too ([`write`]).
//! Its warmth goes on from there: in ground held coarse as fast as elsewhere (0.3 K
//! in 5 minutes for a kilogram; 0.2 K in fine ground). Known gap (24 Dec 2026): not
//! checked in ground that isn't loaded at all.
//!
//! Known gap: it goes through a puddle or a pool to the soil under it, not into
//! the water.
//!
//! Known gap: nothing lies on stone, brick or wood (that would need a film on
//! a cell's face), so there blood runs to the nearest soil; with none in
//! reach it stays on the body, counted as the body's ([`Bled::mass`] says how
//! much went).
//!
//! ## For rot
//!
//! [`crate::Bodies::bloodied`] says how much soft, nitrogen-rich matter (the
//! volatile part) went into which cell, whoever let the blood. The caller takes
//! those after each step and tells fv-rot (`Rot::add_soft`).

use crate::body::*;
use crate::die::{flesh_parts, water_left, BODY_T, FLESH_MOISTURE};
use crate::units::*;
use crate::{ground, Bodies};
use fv_core::cell::{Cell, CHAR, MINERAL, VOLATILE};
use fv_core::sim::Sim;
use fv_core::substance::{MOSS, SOIL};
use fv_core::units::Energy;

/// The least that is let out at once, µg, and what all of it comes in whole
/// numbers of: 0.2 g, about four drops, whose parts are whole µg.
pub const DROP: i64 = 200_000;
/// Blood's water, ‰ (module docs).
pub const WATER: i64 = 797;

/// `drops` of blood: its solid parts and water, and the lean tissue that has
/// that much dry matter, µg.
pub fn parts(drops: i64) -> ([i64; 3], i64, i64) {
    let water = drops * DROP * WATER / 1000;
    let lean = (drops * DROP - water) * (1000 + FLESH_MOISTURE) / 1000;
    (flesh_parts(lean).0, water, lean)
}
/// Soil takes it up to this share of what its pores hold, ‰ (as fv-rot's
/// carcass fluid: `book::SEEP_TO`).
pub const SOAK_TO: i64 = 620;
/// How far it runs to find soil, µm \[U\]: no measurement of how far blood
/// spreads over grass or bare ground was found (known gap, 24 Dec 2026).
pub const REACH: i64 = 1_500_000;
/// How far under a body its blood falls to the ground, µm.
const FALLS: i64 = 20_000_000;

/// Blood that has soaked into one cell, µg.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Soaked { pub at: [i64; 3], pub volatile: i64, pub mass: i64 }

/// What [`Bodies::bleed`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bled {
    /// What left the body, µg.
    pub mass: i64,
    pub cells: Vec<Soaked>,
}

/// The most of `want` µg (whole drops) that soaks into soil cell `c`.
fn room(c: &Cell, want: i64, subs: &[fv_core::substance::Substance]) -> i64 {
    let fits = |drops: i64| {
        let ([v, k, m], w, _) = parts(drops);
        let mut c = *c;
        c.solid[VOLATILE].0 += v;
        c.solid[CHAR].0 += k;
        c.solid[MINERAL].0 += m;
        c.water.0 + c.ice.0 + w <= (c.water_capacity(subs).0 as i128 * SOAK_TO as i128 / 1000) as i64
    };
    // (More always takes more room.)
    let (mut lo, mut hi) = (0, want / DROP);
    if fits(hi) { return hi * DROP }
    while hi - lo > 1 { let mid = (lo + hi) / 2; if fits(mid) { lo = mid } else { hi = mid } }
    lo * DROP
}

impl Bodies {
    /// Body `id` loses `ug` µg of blood (in whole [`DROP`]s, never more than half
    /// its lean tissue at once, nor than its tissue has the water for) to the
    /// soil under it. `None` if there is no such body.
    pub fn bleed(&mut self, id: u64, ug: i64, sim: &mut Sim) -> Option<Bled> {
        let i = self.list.iter().position(|b| b.id == id)?;
        let mut left = most(&self.list[i], ug);
        let mut out = Bled::default();
        if left == 0 { return Some(out) }
        crate::fresh_cells(sim);
        let at = match &self.list[i].mode { Mode::Collapse(c) => c.at[crate::collapse::CHEST], _ => self.list[i].pos };
        for c in runs(sim, at, id) {
            if left == 0 { break }
            let take = room(sim.world.get(c[0] as usize, c[1] as usize, c[2] as usize), left, &sim.world.subs);
            if take == 0 { continue }
            let (solid, water, lean) = parts(take / DROP);
            let leave = |b: &mut Body, s: i64| {
                b.lean -= s * lean;
                b.thirst += s * (take - lean);
                b.frame -= s * take;
            };
            let Some(beyond) = put(&mut self.list[i], sim, c, solid, water, at[2], &leave) else { continue };
            self.soaked_q += beyond;
            out.cells.push(Soaked { at: c, volatile: solid[VOLATILE], mass: take });
            match self.bloodied.iter_mut().find(|s| s.at == c) {
                Some(s) => { s.volatile += solid[VOLATILE]; s.mass += take }
                None => self.bloodied.push(Soaked { at: c, volatile: solid[VOLATILE], mass: take }),
            }
            out.mass += take;
            left -= take;
        }
        self.pours += (out.mass > 0) as u64;
        Some(out)
    }
}

/// The most of `ug` that a body can lose at once, µg, in whole drops.
fn most(b: &Body, ug: i64) -> i64 {
    let lets = |drops: i64| {
        let (_, _, lean) = parts(drops);
        water_left(&b.build, b.lean - lean, b.fat(), b.thirst + drops * DROP - lean, b.thirst) >= 0
    };
    let (mut lo, mut hi) = (0, ug.clamp(0, b.lean / 2) / DROP);
    if lets(hi) { return hi * DROP }
    while hi - lo > 1 { let mid = (lo + hi) / 2; if lets(mid) { lo = mid } else { hi = mid } }
    lo * DROP
}

/// The soil that liquid let go at `at`, µm, comes to, in order: two cells deep
/// (module docs). Of two as near, a throw of the dice (the
/// world's seed, its tick and `id`), so it favours no side.
pub(crate) fn runs(sim: &Sim, at: [i64; 3], id: u64) -> Vec<[i64; 3]> {
    let w = &sim.world;
    let c0 = cell_of(at);
    // Liquid gets through what isn't solid, and through plants on the ground.
    let through = |c: [i64; 3]| {
        if !ground::solid(w, c) { return true }
        if c[2] < 0 { return false }
        let k = w.get(c[0] as usize, c[1] as usize, c[2] as usize);
        k.substance == MOSS || k.permeable(&w.subs)
    };
    let falls = |x: i64, y: i64, z: i64| (0..=cells_ceil(FALLS)).map(|k| z - k).find(|&z| z >= 0 && !through([x, y, z - 1]));
    let mut out = Vec::new();
    if !ground::inside_xy(w, c0[0], c0[1]) { return out }
    let Some(z0) = falls(c0[0], c0[1], c0[2].clamp(0, w.nz as i64 - 1)) else { return out };
    let r = cells_ceil(REACH);
    // From each place it has reached to those beside it, the lowest next and of
    // those the nearest: downhill first, and round about on the flat.
    let key = |x: i64, y: i64, z: i64| std::cmp::Reverse((z, (x - c0[0]).pow(2) + (y - c0[1]).pow(2), fv_core::rng::hash(w.seed ^ id, w.tick, x as u64, y as u64), x, y));
    let mut next = std::collections::BinaryHeap::from([key(c0[0], c0[1], z0)]);
    let mut been = std::collections::BTreeSet::from([[c0[0], c0[1]]]);
    while let Some(std::cmp::Reverse((z, _, _, x, y))) = next.pop() {
        for z in [z - 1, z - 2] {
            if z < 0 || w.get(x as usize, y as usize, z as usize).substance != SOIL { break }
            out.push([x, y, z]);
        }
        for [i, j] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
            let (x, y) = (x + i, y + j);
            if (x - c0[0]).pow(2) + (y - c0[1]).pow(2) > r * r || been.contains(&[x, y]) || !ground::inside_xy(w, x, y) || !through([x, y, z]) { continue }
            let Some(z) = falls(x, y, z) else { continue };
            // [approx] A column is reached once, at the first height it comes to:
            // under an overhang, what runs in later from lower down stops there.
            been.insert([x, y]);
            next.push(key(x, y, z));
        }
    }
    out
}

/// Writes soil cell `at`, wherever it is (`write_cell`). `false`, with nothing
/// written, where a fallen piece lies in it (as [`Sim::place`]).
pub(crate) fn write(sim: &mut Sim, at: [i64; 3], new: Cell) -> bool {
    let (x, y, z) = (at[0] as usize, at[1] as usize, at[2] as usize);
    if sim.levels.is_none() { return sim.place(x, y, z, new).is_ok() }
    if !sim.bodies.pieces.is_empty() && (sim.bodies.occupied(&sim.world).contains(&[x, y, z]) || sim.bodies.reaches([x, y, z])) { return false }
    crate::write_cell(sim, at, new);
    true
}

/// Matter from the body (`solid` and `water`, µg) into the soil cell `at`, from
/// height `from`, both sides booked; `leave(b, 1)` takes it from the body, and
/// `leave(b, -1)` puts it back. Returns the warmth it held beyond what the
/// cell can at 37 °C, q (module docs). `None`, with nothing changed, if the
/// cell can't be written now.
pub(crate) fn put(b: &mut Body, sim: &mut Sim, at: [i64; 3], solid: [i64; 3], water: i64, from: i64, leave: &dyn Fn(&mut Body, i64)) -> Option<i128> {
    let (x, y, z) = (at[0] as usize, at[1] as usize, at[2] as usize);
    let old = *sim.world.get(x, y, z);
    let subs = &sim.world.subs;
    let m = solid.iter().sum::<i64>() + water;
    let mut new = old;
    for k in 0..3 { new.solid[k].0 += solid[k] }
    new.water.0 += water;
    let chem = new.chemical(subs).0 - old.chemical(subs).0;
    let held = |b: &Body| b.warm_q() + b.gut_heat + q_of_uj(crate::graze::chemical(b.waste) + crate::graze::chemical(b.dung));
    let (was, moved) = (held(b), kinetic(b.mass(), b.vel));
    leave(b, 1);
    let fall = potential(m, from - ground::top_um(at[2]));
    let Energy(warm) = (new.solid_capacity(subs) - old.solid_capacity(subs)) * BODY_T;
    let heat = warm + (fall / Q_PER_UJ) as i64;
    // Surface and core at one temperature, as they share what they gain.
    let (skin, core) = (new.skin_capacity(subs).0 as i128, new.core_capacity(subs).0 as i128);
    let to_skin = (heat as i128 * skin / (skin + core).max(1)) as i64;
    new.skin.0 += to_skin;
    new.solid_energy.0 += heat - to_skin;
    if !write(sim, at, new) { leave(b, -1); return None }
    let given = chem + heat;
    // All its tissue held of it that the cell doesn't now, to the last bit, so
    // that nobody's heat pays for the rounding.
    let beyond = was - held(b) - q_of_uj(chem + warm);
    sim.books.commands += given as i128;
    sim.books.commands_mass += m as i128;
    b.gravity_work += fall;
    b.given += q_of_uj(given) + beyond;
    b.given_mass += m;
    // (Its motion stays, as heat, and what of the fall is under a µJ.)
    b.heat += moved - kinetic(b.mass(), b.vel) + fall % Q_PER_UJ;
    Some(beyond)
}
