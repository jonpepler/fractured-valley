//! A day's weather on the slow clock: while days are skipped the fine
//! physics is held, so nothing else would bring the ground to the season it
//! has reached. [`Sim::relax_to_weather`] does it once a skipped day: the
//! open air takes the day's temperature and humidity, and the ground (and
//! anything else dense) follows it by conduction, solved down each column,
//! so the surface follows closely and deeper soil lags and swings less.
//!
//! Every joule and gram comes from the climate store ([`Books`]
//! `climate_thermal`, `climate_gas`). Integers only. Never called by a tick.
//!
//! Water freezes and thaws on the way, at 334 J/g: ground holds at 0 °C
//! until the heat for it has come or gone, so frost goes down slowly, over
//! days ([`settled`]). Labelled gaps: no
//! sun or clear-sky cooling (the ground follows the air, not the light); no
//! heat passes sideways between columns of ground; pieces falling or asleep
//! keep their temperature; not yet for a world on two levels.

use crate::cell::Cell;
use crate::chem::MELT;
use crate::ledger::Books;
use crate::sim::Sim;
use crate::substance::*;
use crate::tables::tables;
use crate::units::*;
use crate::world::World;

/// Hotter than this (60 °C), or lit: fire's business, left as it is.
pub const LEFT_HOT: Temperature = Temperature(333_150);
/// Heat between a surface and the air, µW/K over one face: 10 W/(m²·K), half
/// of it moving air's and half heat radiation's [approx: a light breeze].
const AIR_G: i64 = 10_000 * FACE_MM2 / 1_000;
/// Standing water stirs itself: heat goes down it this many times faster than
/// by conduction alone (0.6 W/(m·K)) [approx: a wind-stirred pond].
const WATER_K: i64 = 600 * 20;
/// Where water in a run of dense cells freezes or thaws, a step is an hour at
/// most, ms: a longer one lets a cell fall far below 0 °C before its latent
/// heat brings it back, and so lose too little (an hour comes within 5 % of
/// Neumann's solution, `tests/weather.rs`) [chosen].
const FROST_STEP: i64 = 3_600_000;
/// Fraction bits kept in the solve's temperatures.
const Q: u32 = 16;

/// Dense enough that heat has to be conducted through it.
fn dense(c: &Cell, subs: &[Substance]) -> bool { c.open_water() || (c.has_solid() && c.opaque(subs)) }

/// The cell's one temperature: all its heat over all its heat capacity.
fn mean_temperature(c: &Cell, subs: &[Substance]) -> Temperature {
    let cap = c.heat_capacity(subs);
    if cap.0 <= 0 { return Temperature(0) }
    (c.thermal() - c.latent()) / cap
}

fn too_hot(c: &Cell, subs: &[Substance]) -> bool { c.lit || mean_temperature(c, subs) > LEFT_HOT }

/// Half a cell's conductance, middle to face, µW/K.
fn half(c: &Cell, subs: &[Substance]) -> i64 {
    let k = if c.open_water() { WATER_K } else { subs[c.substance as usize].conductivity };
    k * 2 * CELL_MM
}
fn series(a: i64, b: i64) -> i64 { if a <= 0 || b <= 0 { 0 } else { (a as i128 * b as i128 / (a + b) as i128) as i64 } }

/// The most vapour (µg) the cell's gas holds at `t` (on something solid below
/// 0 °C, as much as ice does: the rest would be frost).
fn holds(c: &Cell, t: Temperature, subs: &[Substance]) -> i64 {
    let most = if t < MELT && c.has_solid() { tables().saturated_over_ice_at(t) } else { tables().saturated_at(t) };
    (most as i128 * c.gas_volume_ml(subs).max(0) as i128 / 1_000).min(i64::MAX as i128) as i64
}

/// Writes `c` over the cell at `at`, what changed booked to the climate.
fn put(w: &mut World, books: &mut Books, at: [usize; 3], c: Cell) {
    let was = *w.get(at[0], at[1], at[2]);
    if was == c { return }
    books.climate_thermal -= c.thermal().0 as i128 - was.thermal().0 as i128;
    // Water that froze or thawed: the ice's chemical energy comes from or goes to the climate too.
    books.climate_thermal -= (ice_chemical(c.ice).0 - ice_chemical(was.ice).0) as i128;
    for k in 0..GASES { books.climate_gas[k] -= c.gas[k].0 as i128 - was.gas[k].0 as i128 }
    w.set(at[0], at[1], at[2], c);
}

/// One dense cell of a column, for the solve.
struct Part {
    at: [usize; 3],
    /// Heat capacity, nJ/K, and temperature above the air's, mK in Q16.
    cap: i128,
    u: i128,
    /// Conductance to the cell below it in the run, and to the air, µW/K.
    down: i128,
    air: i128,
}

/// Solves one run of dense cells (top first) for `ms`, implicitly, so any
/// length of step is stable: each cell's `u` becomes its new one, and what
/// is returned is the heat (µJ) each gains. Heat between cells is one number
/// for both, so none is made or lost but by the air.
fn conduct(run: &mut [Part], ms: i64) -> Vec<i64> {
    let n = run.len();
    // (Over the time, nJ/K.)
    let ms = ms as i128;
    // (cap + air + up + down)·u'ᵢ − up·u'ᵢ₋₁ − down·u'ᵢ₊₁ = cap·uᵢ
    let (mut c, mut d) = (vec![0i128; n], vec![0i128; n]);
    for i in 0..n {
        let up = if i > 0 { run[i - 1].down * ms } else { 0 };
        let (cp, dp) = if i > 0 { (c[i - 1], d[i - 1]) } else { (0, 0) };
        // `c` is a share in Q32.
        let (down, air) = (run[i].down * ms, run[i].air * ms);
        let den = run[i].cap + air + up + down - (up * cp >> 32);
        c[i] = (down << 32) / den.max(1);
        d[i] = (run[i].cap * run[i].u + up * dp) / den.max(1);
    }
    let mut new = d.clone();
    for i in (0..n.saturating_sub(1)).rev() { new[i] = d[i] + (c[i] * new[i + 1] >> 32) }
    // nJ/K × mK is pJ: 10⁶ to a µJ.
    let heat = |g: i128, du: i128| ((g * du) >> Q) / 1_000_000;
    let mut gain = vec![0i64; n];
    for i in 0..n {
        gain[i] -= heat(run[i].air * ms, new[i]) as i64;
        if i + 1 < n {
            let q = heat(run[i].down * ms, new[i] - new[i + 1]) as i64;
            gain[i] -= q;
            gain[i + 1] += q;
        }
        run[i].u = new[i];
    }
    gain
}

/// Water as ice below 0 °C and liquid above it (at 0 °C, as it is): for
/// what follows the air at once, whatever the heat.
fn freeze_or_thaw(c: &mut Cell, t: Temperature) {
    if t < MELT { c.ice += c.water; c.water = Mass(0) } else if t > MELT { c.water += c.ice; c.ice = Mass(0) }
}

/// Whether a cell at `t` has water to freeze there, or ice to melt.
fn unsettled(c: &Cell, t: Temperature) -> bool { t < MELT && c.water.0 > 0 || t > MELT && c.ice.0 > 0 }

/// `c` with `gain` µJ more heat, all of it at one temperature, and no more
/// vapour in its pores than they hold (the rest leaves, with its heat). Its
/// water and heat together leave one answer for how much of it is ice: all
/// or none, or at 0 °C the share its heat has frozen, at 334 J/g.
fn settled(mut c: Cell, gain: i64, subs: &[Substance]) -> Cell {
    let vap = Gas::Vapour as usize;
    let mut all = c.thermal().0 - c.latent().0 + gain;
    let cap = c.heat_capacity(subs);
    if cap.0 <= 0 { return c }
    let mut t = Energy(all) / cap;
    if unsettled(&c, t) {
        // What ice holds as chemical energy counts here with the heat.
        let whole = c.water + c.ice;
        let held = all + ice_chemical(c.ice).0;
        let with = |ice: Mass| Cell { water: whole - ice, ice, ..c };
        let at_melt = |ice: Mass| (with(ice).heat_capacity(subs) * MELT).0 + ice_chemical(ice).0;
        let (thawed, frozen) = (at_melt(Mass(0)), at_melt(whole));
        let ice = if held >= thawed { Mass(0) } else if held <= frozen { whole } else { Mass(mul_div(whole.0, thawed - held, thawed - frozen) as i64) };
        c = with(ice);
        all = held - ice_chemical(ice).0;
        t = if held > frozen && held < thawed { MELT } else { Energy(all) / c.heat_capacity(subs) };
    }
    let gas = c.gas_capacity() * t;
    let skin = c.skin_capacity(subs) * t;
    // The rounding goes to the biggest store.
    c.energy = gas + c.latent();
    c.skin = skin;
    c.solid_energy = Energy(all) - gas - skin;
    let over = c.gas[vap].0 - holds(&c, t, subs);
    if over > 0 {
        c.energy -= Mass(over) * GAS_SPECIFIC_HEAT[vap] * t + Mass(over) * LATENT_HEAT_VAPOUR;
        c.gas[vap].0 -= over;
    }
    c
}

impl Sim {
    /// Brings a world whose fine physics is held to a day's weather: the air
    /// at `air`, holding `vapour_ug_per_l` (capped at saturation), for `ms`
    /// (a day). `World::ambient` and `outside_air` become the day's, and stay
    /// so. False, and nothing changed, for a world on two levels or one that
    /// isn't all resident, as a generated one (not yet: setting a cell that
    /// isn't there would keep an edit for it).
    pub fn relax_to_weather(&mut self, air: Temperature, vapour_ug_per_l: i64, ms: i64) -> bool {
        if self.levels.is_some() || !self.world.index.full || ms <= 0 { return false }
        self.sync();
        let (w, books) = (&mut self.world, &mut self.books);
        let subs = w.subs.clone();
        let vap = Gas::Vapour as usize;
        let vapour = vapour_ug_per_l.clamp(0, tables().saturated_at(air));
        let fill = |c: &Cell| (vapour as i128 * c.gas_volume_ml(&subs).max(0) as i128 / 1_000) as i64;
        w.ambient = air;
        w.outside_air = Cell::air(air, &subs);
        w.outside_air.gas[vap] = Mass(fill(&w.outside_air));
        w.outside_air.set_temperature(air, &subs);
        for y in 0..w.ny { for x in 0..w.nx {
            let mut sky = true;
            let mut z = w.nz;
            while z > 0 {
                z -= 1;
                let c = *w.get(x, y, z);
                if too_hot(&c, &subs) { if dense(&c, &subs) { sky = false } continue }
                if !dense(&c, &subs) {
                    // Air, or what air blows through.
                    let t = air;
                    let mut n = c;
                    n.gas[vap] = Mass(if sky { fill(&c) } else { c.gas[vap].0 }.min(holds(&c, t, &subs)));
                    freeze_or_thaw(&mut n, t);
                    n.set_temperature(t, &subs);
                    put(w, books, [x, y, z], n);
                    continue;
                }
                // A run of dense cells, from here down.
                sky = false;
                let top = z;
                while z > 0 && { let b = w.get(x, y, z - 1); dense(b, &subs) && !too_hot(b, &subs) } { z -= 1 }
                let ids: Vec<usize> = (z..=top).rev().collect();
                let t = air;
                // Each cell as it is, for a step: its heat and temperature.
                let load = |run: &mut [Part], cells: &[Cell]| for (p, c) in run.iter_mut().zip(cells) {
                    p.cap = c.heat_capacity(&subs).0 as i128;
                    p.u = ((mean_temperature(c, &subs).0 - t.0) as i128) << Q;
                };
                let mut run: Vec<Part> = ids.iter().map(|&k| {
                    let c = w.get(x, y, k);
                    let h = half(c, &subs);
                    // Each face with air at it: a wall's sides, a body's.
                    let open = |q: [i64; 3]| {
                        if q[2] < 0 { return false }
                        if q[2] >= w.nz as i64 { return true }
                        if q[0] < 0 || q[1] < 0 || q[0] >= w.nx as i64 || q[1] >= w.ny as i64 { return false }
                        let n = w.get(q[0] as usize, q[1] as usize, q[2] as usize);
                        !dense(n, &subs) && !too_hot(n, &subs)
                    };
                    let p = [x as i64, y as i64, k as i64];
                    let faces = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]].iter().filter(|d| open([p[0] + d[0], p[1] + d[1], p[2] + d[2]])).count() as i128;
                    let down = if k > z { series(h, half(w.get(x, y, k - 1), &subs)) } else { 0 };
                    Part { at: [x, y, k], cap: 0, u: 0, down: down as i128, air: faces * series(AIR_G, h) as i128 }
                }).collect();
                let mut cells: Vec<Cell> = run.iter().map(|p| *w.get(p.at[0], p.at[1], p.at[2])).collect();
                load(&mut run, &cells);
                let mut gain = conduct(&mut run, ms);
                // Over the whole time at once, unless that takes water past
                // 0 °C: then again, hour by hour, settled at each.
                let frost = cells.iter().zip(&gain).any(|(c, g)| { let cap = c.heat_capacity(&subs); cap.0 > 0 && unsettled(c, Energy(c.thermal().0 - c.latent().0 + g) / cap) });
                let n = if frost { (ms + FROST_STEP - 1) / FROST_STEP } else { 1 };
                for i in 0..n {
                    if n > 1 {
                        load(&mut run, &cells);
                        gain = conduct(&mut run, ms * (i + 1) / n - ms * i / n);
                    }
                    for (c, g) in cells.iter_mut().zip(&gain) { *c = settled(*c, *g, &subs) }
                }
                for (p, c) in run.iter().zip(cells) { put(w, books, p.at, c) }
            }
        }}
        true
    }
}
