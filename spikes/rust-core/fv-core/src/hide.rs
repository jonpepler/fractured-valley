//! A body drying: water leaves flesh through its hide, by one rule wherever
//! there is flesh and however time passes.
//!
//! The reaction (`chem`) evaporates water from a solid by how fine it is,
//! which for a carcass is several times too slow while it is fresh, and
//! never stops: it would dry leather to nothing. So below boiling it leaves
//! alone what has a [`Hide`] (`Substance::hide`), and this does it:
//!
//! - **played**, the engine itself, once a second ([`EVERY`], [`dry_all`]),
//!   from each hide into the air beside it;
//! - **skipped**, whoever steps the slow clock (fv-rot), from the same
//!   [`water_lost`], into the air at large ([`Air::Climate`]).
//!
//! Evaporation from each face open to the air is driven by the difference in
//! vapour density between the tissue's surface (saturation at its
//! temperature × its water activity) and the air beside it:
//!
//!   E = h_m · A · (a_w · ρ_sat(T) − ρ_air)
//!
//! - h_m, the mass-transfer coefficient of still air near the ground:
//!   k_p ≈ 3 × 10⁻⁸ kg m⁻² s⁻¹ Pa⁻¹ (Lewis relation, h_c 4–8 W m⁻² K⁻¹),
//!   i.e. h_m ≈ 4 × 10⁻³ m/s. The surface's evaporative cooling is
//!   modelled ([`dry_into`]), so the surface runs toward its wet-bulb
//!   temperature by itself.
//! - Intact skin resists: until it slips ([`Cell::slipped`]), × 0.3.
//! - a_w falls with moisture ([`water_activity`]), so drying slows and stops
//!   as the remains approach equilibrium with the air.
//! - As it dries, its outside seals: water has to diffuse out through it
//!   ([`through_crust`]).
//!
//! Expected (literature note in the store, research/microbiology-2026-12-22):
//! a pig-sized carcass at 20 °C and 60 % RH in shade, insects excluded,
//! loses 0.3–0.6 kg of water a day at first, 40–60 % of its water by day
//! 14–21; at 15 °C and 79 % RH it stays wet much longer (Adams et al. 2024;
//! Lennartz et al. 2020; Karolenko et al. 2020; Arnaud et al. 2021).
//!
//! At 100 °C the reaction boils it, as anything wet. A cell the reaction
//! boiled since the last look ([`Cell::steamed`]), or whose surface is at
//! 100 °C, isn't dried here as well.
//!
//! Known gap: flesh in a brick held at 40 cm (nobody near) dries only if
//! rot looks after it; the engine keeps no air there to dry it by.

use crate::cell::{Cell, CHAR, VOLATILE};
use crate::chem::BOIL;
use crate::ledger::Books;
use crate::substance::*;
use crate::units::*;
use crate::world::{World, B, BRICK_CELLS, TICK};

/// How often played time dries hides, in ticks (a second).
pub const EVERY: u64 = 20;
/// Whether hides are dried as the tick numbered `tick` starts: every
/// [`EVERY`], on the tick after the structure check (`Sim::structure_every`),
/// for which a GPU's cells have just been read back anyway.
pub fn due(tick: u64) -> bool { tick > EVERY && tick % EVERY == 1 }
/// The most of its water a cell loses in one step, Q16.
pub const MAX_SHARE: i64 = (1 << 16) / 5;

/// Mass-transfer coefficient × a face's area, in µg per ms per (µg/L) of
/// vapour-density difference, ×10⁹: h_m 4.05 × 10⁻³ m/s (still air near
/// the ground, by the Lewis relation from 5 W m⁻² K⁻¹), × the face (FACE_MM2
/// mm²). The evaporating surface runs cooler than the air by its evaporative
/// cooling, so its vapour density is taken at the cell's own temperature.
const PER_FACE_E9: i128 = 405 * FACE_MM2 as i128 / 100;
/// [`Hide::through_20`]'s change with warmth, per mille of it, every 10 °C
/// from 0 to 40 (25 kJ/mol: Palmia, Pecoraro & Ferri 1993's 21 to 28).
const THROUGH_T: [i64; 5] = [470, 695, 1_000, 1_403, 1_926];

/// Room a gram of dry tissue takes, mm³: 1.3 g/ml [approx], a little under
/// protein's own, generally taken as 1.35 (Fischer, Polikarpov & Craievich
/// 2004, Protein Sci. 13:2825), for the fat and salts in it.
const DRIED_MM3_A_G: i128 = 770;

/// Whose air a step dries into.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Air {
    /// The air in the cells beside it, as it is now: for steps of seconds.
    Beside,
    /// The climate's background for the place, not what the cell happens to
    /// hold: steps by hours to a day, in which the air there changes many
    /// times over, while the box's own stands still (the damp a carcass gave
    /// off just before would keep it wet for a year). In a box without
    /// levels, a cell with a roof over it keeps the room's own air.
    Climate,
}

/// Water activity from moisture (water per dry mass, per mille), a generic
/// sorption isotherm for starchy and protein foods [approx: dry grain at
/// 14 % ≈ 0.65, fresh bread at ~60 % of dry mass ≈ 0.96, flesh at ≥ 200 %
/// ≈ 0.99].
pub fn water_activity(mc_permille: i64) -> i64 {
    let pts: [(i64, i64); 7] = [(0, 0), (100, 500), (140, 650), (200, 800), (300, 900), (600, 960), (2_000, 990)];
    let m = mc_permille.max(0);
    for k in 1..pts.len() {
        let (x0, y0) = pts[k - 1];
        let (x1, y1) = pts[k];
        if m <= x1 { return y0 + (y1 - y0) * (m - x0) / (x1 - x0) }
    }
    990
}

/// The fat mixed into a cell of lean tissue, µg, as far as the cell shows it: the soft
/// matter it holds beyond what goes with its bone ([`Hide::soft_part`]). A body too small
/// for a cell of fat of its own has it so. With no bone at all there is no lean tissue for
/// fat to be mixed into: that is food, or something else. Fat holds next to no water. (Once rot has eaten some of the lean, this says less than there is:
/// fv-rot, which keeps count, uses its own figure for its microbes and maggots.)
pub fn fat_in(c: &Cell, subs: &[Substance]) -> i64 {
    let h = &subs[c.substance as usize].hide;
    if h.soft_part == 0 || h.char_part == 0 { return 0 }
    let lean = (c.solid[CHAR].0 as i128 * h.soft_part as i128 / h.char_part as i128) as i64;
    let over = c.solid[VOLATILE].0 - lean;
    // (A cell of lean tissue alone is a few µg over, by rounding.)
    if lean > 0 && over * 1_000 > lean { over } else { 0 }
}

/// The water a cell's tissue holds, ‰ of the dry matter that takes it up
/// ([`Hide::wettable`], less fat mixed in, [`fat_in`]; all of it for what has no hide).
/// Its ice counts: tissue frozen through is as wet as it was.
pub fn moisture(c: &Cell, subs: &[Substance]) -> i64 { moisture_beside(c, fat_in(c, subs), subs) }

/// [`moisture`] with `fat` µg of the cell's soft matter known to be fat.
pub fn moisture_beside(c: &Cell, fat: i64, subs: &[Substance]) -> i64 {
    let h = subs[c.substance as usize].hide;
    let takes = if h.present() { (c.solid_mass().0 - fat).max(0) as i128 * h.wettable as i128 / 1_000 } else { c.solid_mass().0 as i128 };
    ((c.water.0 + c.ice.0).max(0) as i128 * 1_000 / takes.max(1)).min(i64::MAX as i128) as i64
}

/// The water of the tissue inside a drying body, ‰ as [`moisture`]: what lies
/// under the layer that has dried ([`through_crust`]), which is all of it
/// when fresh. Water falls evenly across that layer, from the inside's to
/// next to none at the skin, so the layer holds half as much a gram as the
/// inside does; a body all layer is twice as wet at its middle as on the
/// whole. A large body is nearly all inside, a small one mostly layer.
pub fn moisture_inside(w: &World, at: [usize; 3]) -> i64 { let c = w.get(at[0], at[1], at[2]); moisture_inside_beside(w, at, fat_in(c, &w.subs)) }

/// [`moisture_inside`] with `fat` µg of the cell's soft matter known to be fat.
pub fn moisture_inside_beside(w: &World, at: [usize; 3], fat: i64) -> i64 {
    let c = w.get(at[0], at[1], at[2]);
    let h = &w.subs[c.substance as usize].hide;
    let mean = moisture_beside(c, fat, &w.subs);
    let dry = (c.solid_mass().0 - fat) as i128;
    if !h.present() || dry <= 0 { return mean }
    let deep = h.crust_um as i128 * (h.fresh - mean).clamp(0, h.fresh) as i128 / h.fresh as i128; // µm
    let area = own_skin(w, at).0 as i128 * open_faces(w, at) as i128 * FACE_MM2 as i128 / 1_000; // mm²
    // A gram of the layer's dry matter takes up its own room and its water's.
    let room = DRIED_MM3_A_G + (c.water.0 + c.ice.0).max(0) as i128 * 1_000 / dry / 2; // mm³/g
    let layer = (area * deep * 1_000 / room).min(dry); // µg: mm² × µm = 10⁻³ mm³
    (mean as i128 * 2 * dry / (2 * dry - layer)) as i64
}

/// [`THROUGH_T`] at `t`, along straight lines.
fn warmth(t: Temperature) -> i64 {
    let mc = (t.0 - 273_150).clamp(0, 39_999);
    let (i, f) = ((mc / 10_000) as usize, mc % 10_000);
    THROUGH_T[i] + (THROUGH_T[i + 1] - THROUGH_T[i]) * f / 10_000
}

/// The most water (µg, Q16) that comes up through a drying hide to one face
/// in `dt` ms: diffusion across a crust that grows as the cell dries, from
/// nothing when fresh to [`Hide::crust_um`], so drying starts at the air's
/// pace and ends at the hide's.
fn through_crust(h: &Hide, c: &Cell, t: Temperature, subs: &[Substance], dt: i64) -> i128 {
    let crust = (h.fresh - moisture(c, subs)).clamp(1, h.fresh) as i128; // of `fresh`: the whole crust
    let warm = warmth(t) as i128;
    // Water held over a cell's depth and a crust of `um` µm: share a face =
    // D·dt / (depth × crust) = D[10⁻¹⁵]·dt[ms]·10⁻⁹ / (mm·µm).
    (c.water.0 as i128 * h.through_20 as i128 * warm * dt as i128 / (1_000_000 * CELL_MM as i128 * h.crust_um as i128) * h.fresh as i128 / crust << 16) / 1_000_000
}

/// The cell's faces open to the air, each with the vapour its air holds,
/// µg/L (None: a cell with no gas room, open but drying nothing) and the
/// cell it looks onto, if its air is one to dry into (None: the air at
/// large). Faces against solid matter, a puddle (open water) or a mirrored
/// edge don't dry; the box's top, and a side open to the air, face the
/// world's outside air. `fine`: whether a cell keeps air of its own.
fn faces<'a>(w: &'a World, at: [usize; 3], air: Air, fine: &'a dyn Fn([usize; 3]) -> bool) -> impl Iterator<Item = (Option<[usize; 3]>, Option<i64>)> + 'a {
    let density = |c: &Cell| { let ml = c.gas_volume_ml(&w.subs); (ml > 0).then(|| c.gas[Gas::Vapour as usize].0 * 1_000 / ml) };
    (0..3).flat_map(|axis| [(axis, -1i64), (axis, 1)]).filter_map(move |(axis, dir)| {
        let mut n = at.map(|v| v as i64);
        n[axis] += dir;
        if n[0] < 0 || n[1] < 0 || n[2] < 0 || n[0] >= w.nx as i64 || n[1] >= w.ny as i64 || n[2] >= w.nz as i64 {
            // As `World::neighbour`: ground goes on beyond the floor and
            // beside a solid; elsewhere is the outside air.
            let floor = axis == 2 && dir < 0;
            let top = axis == 2 && dir > 0;
            let open = top || (!floor && w.get(at[0], at[1], at[2]).permeable(&w.subs));
            return open.then(|| (None, density(&w.outside_air)));
        }
        let q = n.map(|v| v as usize);
        let c = w.get(q[0], q[1], q[2]);
        if c.substance != NONE || c.open_water() { return None }
        if air == Air::Beside && fine(q) { return Some((Some(q), density(c))) }
        Some((None, match &w.gen {
            Some(g) => density(&g.gen.quiet(c, n[2] + g.corner[2] as i64 * B as i64)),
            None if w.kept_edits.is_some() || w.levelled || open_above(w, q) => density(&w.outside_air),
            // Under a roof: the room's own air.
            None => density(c),
        }))
    })
}

/// How many of a cell's faces are open to the air.
pub fn open_faces(w: &World, at: [usize; 3]) -> i64 { faces(w, at, Air::Climate, &|_| false).count() as i64 }

/// Whether nothing but air (or what air blows through) stands over a cell,
/// up to the box's top.
fn open_above(w: &World, q: [usize; 3]) -> bool { (q[2] + 1..w.nz).all(|z| w.get(q[0], q[1], z).permeable(&w.subs)) }

/// The largest whole `r` with r³ ≤ `v`.
fn icbrt(v: u64) -> u64 {
    let (mut lo, mut hi) = (0u64, 1u64 << (v.max(1).ilog2() / 3 + 1));
    while hi - lo > 1 { let m = (lo + hi) / 2; if m * m * m <= v { lo = m } else { hi = m } }
    lo
}

/// How much skin a cell of a body that is only part full has, ‰ of its
/// faces, and how full it was when it died, ‰ (from its bone and ash, which
/// stay). By how many cells of the body it lies against: a small body by
/// itself is a lump, whose skin goes as its volume to the 2/3; with one or
/// two beside it, a limb (to the 1/2); in among more, part of a sheet, all of
/// whose face is skin. A bird of 17 g so has about 40 cm², where its cell's
/// five open faces are 500. Whole, for what has no hide.
pub fn own_skin(w: &World, at: [usize; 3]) -> (i64, i64) {
    let c = w.get(at[0], at[1], at[2]);
    let s = &w.subs[c.substance as usize];
    if !s.hide.present() { return (1_000, 1_000) }
    let whole = s.full_mass.0 as i128 * s.hide.char_part as i128 / 1_000;
    let full = (c.solid[CHAR].0 as i128 * 1_000 / whole.max(1)).clamp(1, 1_000) as i64;
    // (A full cell's own rounding.)
    if full >= 999 { return (1_000, 1_000) }
    let body = (0..3).flat_map(|axis| [(axis, -1i64), (axis, 1)]).filter(|&(axis, dir)| {
        let mut n = at.map(|v| v as i64);
        n[axis] += dir;
        n.iter().zip([w.nx, w.ny, w.nz]).all(|(&v, m)| v >= 0 && (v as usize) < m) && w.subs[w.get(n[0] as usize, n[1] as usize, n[2] as usize).substance as usize].hide.present()
    }).count();
    let area = match body {
        0 => icbrt((full * full * 1_000) as u64) as i64,
        1 | 2 => (full * 1_000).isqrt(),
        _ => 1_000,
    };
    (area.max(1), full)
}

/// The vapour the air at a cell's surface holds at temperature `t`, µg/L.
fn surface_ug_l(c: &Cell, t: Temperature, subs: &[Substance]) -> i64 {
    let sat = crate::tables::tables().saturated_at(t);
    (sat as i128 * water_activity(moisture(c, subs)) as i128 / 1_000) as i64
}

/// The cell as drying sees it: below 0 °C a hide's water is ice, which
/// sublimates by the same rule, so a cell with ice and no liquid water dries
/// as if its ice were its water (the surface's vapour still over water's
/// saturation, as `chem`'s sublimation has it).
fn held(c: &Cell) -> Cell { if c.water.0 <= 0 && c.ice.0 > 0 { Cell { water: c.ice, ice: Mass(0), ..*c } } else { *c } }

/// Water (µg, Q16) a cell loses to the air over `dt` ms by the rule above
/// (with no hide, as a bare wet surface): never more than `max_share` (Q16)
/// of what it holds. (Above ~35 °C with most faces open that cap binds on
/// day-long steps, so a very hot carcass dries a little slower than it
/// should; at 20 °C it is ~1.5 % a day a face.) `whole` is the share of the
/// step (Q16) the skin is still whole: a step in which it slips dries at the
/// blend, not wholly at either rate.
fn lost_q16(w: &World, at: [usize; 3], whole: i64, dt: i64, max_share: i64, air: Air, fine: &dyn Fn([usize; 3]) -> bool) -> i128 {
    let c0 = w.get(at[0], at[1], at[2]);
    // (Its temperature from the cell as it is, its water from what it holds.)
    let t = c0.solid_temperature(&w.subs);
    let c = &held(c0);
    if c.solid_mass().0 <= 0 || c.water.0 <= 0 || dt <= 0 { return 0 }
    let surface = surface_ug_l(c, t, &w.subs);
    let (mut diff, mut open) = (0i128, 0i128);
    for (_, rho) in faces(w, at, air, fine) { open += 1; if let Some(rho) = rho { diff += (surface - rho).max(0) as i128 } }
    if diff <= 0 { return 0 }
    let (area, full) = own_skin(w, at);
    let (area, full) = (area as i128, full as i128);
    let mut e = (PER_FACE_E9 * diff * dt as i128 * area << 16) / 1_000_000_000_000;
    let h = &w.subs[c.substance as usize].hide;
    if h.present() {
        e = e * ((1_000 << 16) - (1_000 - h.whole_skin as i128) * whole.clamp(0, 1 << 16) as i128) / (1_000 << 16);
        // Out through the crust, then off into the air: one after the other.
        // (Its water is that much closer packed than spread over the cell.)
        let out = through_crust(h, c, t, &w.subs, dt) * open * area / full;
        e = if e > 0 && out > 0 { e * out / (e + out) } else { 0 };
    }
    e.min(c.water.0 as i128 * max_share as i128).max(0)
}

/// Water (µg) a cell loses over a long step of `dt` ms ([`Air::Climate`]; see
/// the module). `whole`: the share of the step (Q16) its skin is whole.
pub fn water_lost(w: &World, at: [usize; 3], whole: i64, dt: i64, max_share: i64) -> i64 { (lost_q16(w, at, whole, dt, max_share, Air::Climate, &|_| false) >> 16) as i64 }

/// Soil this full of water, ‰ of its pores, and wetter, has water to give a body: the
/// wilting point (fv-plants'), above which its air is over 98.8 % damp.
const GIVES_WATER: i64 = 300;

/// Water (µg) that a body buried in wet ground takes up through its hide in `dt` ms, from
/// each soil cell beside it: by the same diffusion that dries it ([`Hide::through_20`]),
/// from soil that holds it at next to a wet surface's pull, until it is as wet as fresh.
/// It comes in across the layer that has dried, which grows thinner as the inside wets,
/// so the pace holds until it is done. None into a cell with a face open to the air (a body on the
/// ground meets it with only part of its underside: left out), and none
/// through soil too dry to give any. `holds`: the most water it can keep (µg), where that is less than
/// when fresh: bone holds little.
///
/// That water goes in as fast as it came out is [approx]: no measured rate of
/// uptake was found.
pub fn soaked_up(w: &World, at: [usize; 3], dt: i64, holds: i64) -> Vec<([usize; 3], i64)> {
    let c = w.get(at[0], at[1], at[2]);
    let h = &w.subs[c.substance as usize].hide;
    let takes = (c.solid_mass().0 - fat_in(c, &w.subs)).max(0) as i128 * h.wettable as i128 / 1_000;
    let lack = ((takes * h.fresh as i128 / 1_000) as i64).min(c.water_capacity(&w.subs).0).min(holds) - c.water.0 - c.ice.0;
    if !h.present() || lack <= 0 || dt <= 0 || open_faces(w, at) > 0 { return Vec::new() }
    let from: Vec<[usize; 3]> = (0..3).flat_map(|axis| [(axis, -1i64), (axis, 1)]).filter_map(|(axis, dir)| {
        let mut n = at.map(|v| v as i64);
        n[axis] += dir;
        if !w.inside(n[0], n[1], n[2]) { return None }
        let q = n.map(|v| v as usize);
        let s = w.get(q[0], q[1], q[2]);
        (s.substance == SOIL && s.water.0 * 1_000 > s.water_capacity(&w.subs).0 * GIVES_WATER).then_some(q)
    }).collect();
    let (area, full) = own_skin(w, at);
    // D·dt / (depth × layer), of all the water it holds when fresh, a face: as `through_crust`.
    let warm = warmth(c.solid_temperature(&w.subs)) as i128;
    let face = takes * h.fresh as i128 / 1_000 * h.through_20 as i128 * warm / 1_000 * dt as i128 / (1_000_000 * CELL_MM as i128 * h.crust_um as i128) / 1_000 * area as i128 / full as i128;
    let mut left = lack;
    from.into_iter().map(|q| {
        let s = w.get(q[0], q[1], q[2]);
        let spare = (s.water.0 - s.water_capacity(&w.subs).0 * GIVES_WATER / 1_000) / 5;
        let m = (face.min(i64::MAX as i128) as i64).min(spare).min(left).max(0);
        left -= m;
        (q, m)
    }).filter(|f| f.1 > 0).collect()
}

/// The bricks (by slot) that hold fat, for [`World::fat_bricks`], and the
/// cells that have a hide, both in slot order: one look at every cell held.
pub fn fat_and_hides(w: &World) -> (Vec<usize>, Vec<[usize; 3]>) {
    let of = |f: fn(&Substance) -> bool| -> [bool; 256] { core::array::from_fn(|k| w.subs.get(k).is_some_and(f)) };
    let (fatty, hidden) = (of(|s| s.vapour_burn[0] > 0), of(|s| s.hide.present()));
    let (mut fat, mut hides) = (Vec::new(), Vec::new());
    if !fatty.contains(&true) && !hidden.contains(&true) { return (fat, hides) }
    for b in w.brick_ids() {
        let mut any = false;
        for (l, c) in w.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS].iter().enumerate() {
            any |= fatty[c.substance as usize];
            if hidden[c.substance as usize] { let k = w.index.keys[b]; hides.push([k[0] as usize * B + l % B, k[1] as usize * B + l / B % B, k[2] as usize * B + l / (B * B)]) }
        }
        if any { fat.push(b) }
    }
    (fat, hides)
}

/// Dries every hide listed for the [`EVERY`] ticks just played, into the air
/// beside it. `fine`: which cells are stepped at 10 cm. The rounding (a small
/// dry body loses far less than a µg a second) is by a coin seeded from the
/// tick and the cell.
pub(crate) fn dry_all(w: &mut World, books: &mut Books, hides: &[[usize; 3]], fine: &dyn Fn([usize; 3]) -> bool) {
    let dt = EVERY as i64 * TICK.0;
    for &at in hides {
        if !fine(at) { continue }
        let c = *w.get(at[0], at[1], at[2]);
        if !w.subs[c.substance as usize].hide.present() { continue }
        if c.steamed {
            w.set(at[0], at[1], at[2], Cell { steamed: false, ..c });
            continue
        }
        if c.surface_temperature(&w.subs) >= BOIL || c.solid_temperature(&w.subs) >= BOIL { continue }
        let mut dm = lost_q16(w, at, if c.slipped { 0 } else { 1 << 16 }, dt, MAX_SHARE, Air::Beside, fine);
        if dm <= 0 { continue }
        // Less what its own cooling holds back over the step: evaporating
        // cools it (2 450 J a gram), and air at a cooler surface holds less
        // vapour, about 6 % a degree. Only a small or hot body notices.
        let cap = c.solid_capacity(&w.subs).0.max(1) as i128 * 1_000; // nJ/K × 1000
        dm = dm * cap / (cap + (dm * 2_450 * 1_000 * 60 >> 16));
        // Shared among the faces by how dry the air on each is, never past
        // what brings that air level with the surface.
        let surface = surface_ug_l(&held(&c), c.solid_temperature(&w.subs), &w.subs);
        let open: Vec<(Option<[usize; 3]>, i64)> = faces(w, at, Air::Beside, fine).filter_map(|(q, rho)| Some((q, (surface - rho?).max(0)))).filter(|f| f.1 > 0).collect();
        let total: i128 = open.iter().map(|f| f.1 as i128).sum();
        for (k, (q, short)) in open.into_iter().enumerate() {
            let coin = crate::rng::hash(w.seed, w.tick, (at[2] as u64) << 42 | (at[1] as u64) << 21 | at[0] as u64, k as u64) & 0xFFFF;
            let mut part = (dm * short as i128 / total + coin as i128 >> 16) as i64;
            if let Some(q) = q { part = part.min((short as i128 * w.get(q[0], q[1], q[2]).gas_volume_ml(&w.subs) as i128 / 1_000) as i64) }
            if part > 0 { dry_into(w, books, at, part, q); }
        }
    }
}

/// Water (`dm` µg) drying off a cell into the air of the cell `to` (None: the
/// air at large, booked to the climate), with its share of the solid's heat
/// (by heat capacity) and the latent heat of evaporation, taken from the
/// cell. A cell whose water is all ice ([`held`]) loses ice, sublimating:
/// the ice's chemical energy ([`ice_chemical`]) goes with the vapour too,
/// so the cell pays the latent heat of fusion as well. Returns the latent
/// heat the cell gave up (µJ), or None, changing nothing, if it can't.
pub fn dry_into(w: &mut World, books: &mut Books, at: [usize; 3], dm: i64, to: Option<[usize; 3]>) -> Option<i128> {
    let subs = &w.subs;
    let before = *w.get(at[0], at[1], at[2]);
    let ice = before.water.0 <= 0 && before.ice.0 > 0;
    if dm <= 0 || dm > held(&before).water.0 { return None }
    let mut c = before;
    let cap0 = c.solid_capacity(subs).0 as i128;
    let e = (c.skin.0 + c.solid_energy.0) as i128;
    if ice { c.ice.0 -= dm } else { c.water.0 -= dm }
    let cap1 = c.solid_capacity(subs).0 as i128;
    let heat = if cap0 > 0 { (e * (cap0 - cap1) / cap0).min(e) } else { 0 };
    shift_solid_heat(&mut c, -heat);
    // Evaporative cooling: the cell gives up the latent heat, which the
    // vapour carries off.
    // L(T) = L₀ − (c_w − c_v)·T (substance.rs): with the water's own
    // sensible heat already moved out above, the vapour's energy is L₀ +
    // c_v·T, so the cell gives up L₀ − (c_w − c_v)·T on top.
    let t = before.solid_temperature(subs).0 as i128; // mK
    let held_sh = if ice { ICE_SPECIFIC_HEAT } else { WATER_SPECIFIC_HEAT };
    let dc = (Mass(dm) * SpecificHeat(held_sh.0 - GAS_SPECIFIC_HEAT[Gas::Vapour as usize].0)).0 as i128; // nJ/K
    // (Ice: its chemical energy leaves the books' chemical store with it, and
    // the vapour carries it, so the cell gives up that much less.)
    let chem = (ice_chemical(before.ice) - ice_chemical(c.ice)).0 as i128;
    let latent = (Mass(dm) * LATENT_HEAT_VAPOUR).0 as i128 - dc * t / 1_000_000 - chem;
    if (c.skin.0 + c.solid_energy.0) as i128 <= latent { return None }
    shift_solid_heat(&mut c, -latent);
    keep_surface(&before, &mut c, subs);
    if crate::world::impossible(&c, subs) { return None }
    match to {
        None => {
            books.climate_gas[Gas::Vapour as usize] += dm as i128;
            books.climate_thermal += heat + latent + chem;
        }
        Some(q) => {
            let mut air = *w.get(q[0], q[1], q[2]);
            air.gas[Gas::Vapour as usize].0 += dm;
            air.energy.0 += (heat + latent + chem) as i64;
            if crate::world::impossible(&air, subs) { return None }
            w.set(q[0], q[1], q[2], air);
        }
    }
    w.set(at[0], at[1], at[2], c);
    Some(latent)
}

/// Adds `e` µJ (negative: takes) to a cell's solid, shared between its
/// surface layer and its core in proportion to the heat each holds, so their
/// temperatures stay together (both into the core if the solid is cold to
/// absolute zero, which can't happen in a live world).
pub fn shift_solid_heat(c: &mut Cell, e: i128) {
    let (skin, core) = (c.skin.0, c.solid_energy.0);
    let total = skin + core;
    // The surface's share in Q20, 64-bit (close is enough: e is split
    // exactly between the two whatever the share).
    let share = if total <= 0 { 0 } else if total < (1 << 43) { (skin << 20) / total } else { skin / (total >> 20).max(1) };
    let to_skin = (e * share.clamp(0, 1 << 20) as i128) >> 20;
    c.skin.0 += to_skin as i64;
    c.solid_energy.0 += (e - to_skin) as i64;
}

/// A cell whose solid crosses the engine's 5 % line changes how its
/// surface layer is sized (an opaque solid's outer tenth against a porous
/// one's Rothermel share): left alone, the surface heat it held would sit in
/// a layer a fraction of the size and read thousands of degrees (and
/// ignite). When the sizing changes, the solid's heat is shared out again
/// so surface and core are at one temperature.
pub fn keep_surface(before: &Cell, c: &mut Cell, subs: &[Substance]) {
    if c.substance == NONE { return }
    let (cap, skin_cap) = (c.solid_capacity(subs).0 as i128, c.skin_capacity(subs).0 as i128);
    // Also a cell whose solid is all gone but which still holds water: its
    // surface layer has no capacity left, so heat there would be orphaned.
    let orphaned = skin_cap == 0 && c.skin.0 != 0;
    if !orphaned && before.opaque(subs) == c.opaque(subs) { return }
    let total = c.skin.0 as i128 + c.solid_energy.0 as i128;
    let skin = if cap > 0 { total * skin_cap.min(cap) / cap } else { 0 };
    c.skin.0 = skin as i64;
    c.solid_energy.0 = (total - skin) as i64;
}

#[cfg(test)]
mod tests {
    /// What comes through a dried crust follows Fick's law whatever the size
    /// of a cell (10 cm, or 5 with `cell-5cm`): D × water a volume ÷ crust,
    /// over the face.
    #[test]
    fn a_crust_lets_through_the_same_a_face_area_at_any_cell_size() {
        use crate::{cell::Cell, substance::*, units::*};
        let mut subs = table().to_vec();
        let hide = Hide { whole_skin: 300, through_20: 14_400, crust_um: 1_000, fresh: 2_300, wettable: 1_000, char_part: 60, soft_part: 0 };
        subs[SOIL as usize].hide = hide;
        let mut c = Cell::solid_of(SOIL, 1000, 0, celsius(20), &subs);
        c.water = Mass(c.solid_mass().0 / 2); // 500 ‰: 1 800 of 2 300 dried
        let hour = 3_600_000i64;
        let got = super::through_crust(&hide, &c, celsius(20), &subs, hour) as f64 / 65_536.0;
        let edge = CELL_MM as f64 / 1e3; // m
        let crust = 1e-3 * 1_800.0 / 2_300.0; // m
        let fick = 14_400.0 * 1e-15 * (c.water.0 as f64 / edge.powi(3)) / crust * edge.powi(2) * 3_600.0;
        assert!((got / fick - 1.0).abs() < 1e-3, "{got} µg, not {fick}");
    }

    /// A hide frozen at −5 °C dries as its ice sublimates: ice leaves, the
    /// cell gives up about L_v + L_f (2.8 kJ a gram), and what leaves the
    /// cell's heat and chemical energy is what the climate takes.
    #[test]
    fn a_frozen_hide_sublimates_with_its_books_exact() {
        use crate::{cell::Cell, ledger::Books, substance::*, units::*, world::World};
        let t = celsius(-5);
        let mut w = World::new(1, 1, 1, 1, t);
        w.outside_air.gas[Gas::Vapour as usize] = Mass(0);
        let mut c = Cell::solid_of(SOIL, 1000, 200, t, &w.subs);
        (c.ice, c.water) = (c.water, Mass(0));
        c.set_temperature(t, &w.subs);
        w.set(0, 0, 0, c);
        let dm = super::water_lost(&w, [0, 0, 0], 1 << 16, 86_400_000, super::MAX_SHARE);
        assert!(dm > 0, "frozen, it still dries");
        let total = |c: &Cell, subs: &[Substance]| c.thermal().0 as i128 + c.chemical(subs).0 as i128;
        let mut books = Books::default();
        let latent = super::dry_into(&mut w, &mut books, [0, 0, 0], dm, None).expect("it sublimates");
        let d = *w.get(0, 0, 0);
        assert_eq!((d.water, d.ice), (Mass(0), Mass(c.ice.0 - dm)), "ice left, not water");
        assert_eq!(total(&c, &w.subs) - total(&d, &w.subs), books.climate_thermal, "books exact");
        let per_g = latent as f64 / dm as f64; // µJ/µg = kJ/kg
        assert!((per_g - 2_834.0).abs() < 60.0, "{per_g} kJ/kg given up");
    }

    /// Hides are dried on a tick after the structure check, for which a GPU's
    /// cells were read back anyway: never a readback of their own.
    #[test]
    fn hides_dry_right_after_a_structure_check() {
        let sim = crate::sim::Sim::new(crate::world::World::new(1, 1, 1, 1, crate::units::celsius(20)), crate::rad::Sky::NIGHT);
        assert_eq!(super::EVERY % sim.structure_every, 0);
        assert!((0..200).filter(|&t| super::due(t)).all(|t| (t - 1) % sim.structure_every == 0));
        assert!((0..200).any(super::due));
    }
}
