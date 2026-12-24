//! A carcass drying out on the slow clock (on the fast clock the engine
//! evaporates water from cells itself).
//!
//! Evaporation from each face open to the air, driven by the difference in
//! vapour density between the tissue's surface (saturation at its
//! temperature × its water activity) and the air beside it:
//!
//!   E = h_m · A · (a_w · ρ_sat(T) − ρ_air)
//!
//! - h_m, the mass-transfer coefficient of still air near the ground:
//!   k_p ≈ 3 × 10⁻⁸ kg m⁻² s⁻¹ Pa⁻¹ (Lewis relation, h_c 4–8 W m⁻² K⁻¹),
//!   i.e. h_m ≈ 4 × 10⁻³ m/s. The surface's evaporative cooling is
//!   modelled (`book::dry_off`, `book::rewarm`), so the surface runs
//!   toward its wet-bulb temperature by itself.
//! - Intact skin resists: until active decay begins (the spoilage count
//!   reaching the spoiled level, when the skin slips) × 0.3.
//! - a_w falls with moisture (`spoil::water_activity`), so drying slows
//!   and stops as the remains approach equilibrium with the air.
//!
//! Expected (literature note in the store, research/microbiology-2026-12-22):
//! a pig-sized carcass at 20 °C and 60 % RH in shade, insects excluded,
//! loses 0.3–0.6 kg of water a day at first, 40–60 % of its water by day
//! 14–21; at 15 °C and 79 % RH it stays wet much longer (Adams et al. 2024;
//! Lennartz et al. 2020; Karolenko et al. 2020; Arnaud et al. 2021).

use crate::spoil;
use fv_core::cell::Cell;
use fv_core::substance::{Gas, NONE};
use fv_core::world::World;

/// Mass-transfer coefficient × a face's area, in µg per ms per (µg/L) of
/// vapour-density difference, ×10⁹: h_m 4.05 × 10⁻³ m/s (still air near
/// the ground, by the Lewis relation from the same 5 W m⁻² K⁻¹ that
/// `book::rewarm` uses), × the face (FACE_MM2 mm²). The evaporating surface
/// runs cooler than the air through `book::dry_off`'s evaporative cooling,
/// so its vapour density is taken at the cell's own temperature.
const PER_FACE_E9: i128 = 405 * fv_core::substance::FACE_MM2 as i128 / 100;
/// Intact skin's share of a bare surface's evaporation, per mille.
const SKIN_PERMILLE: i128 = 300;

/// How fast water moves through drying meat at 20 °C, 10⁻¹⁵ m²/s: pork loin
/// in air at 50 % humidity gave 0.08 to 0.26 × 10⁻¹⁰ m²/s from 10 to 30 °C
/// (Palmia, Pecoraro & Ferri 1993), with 21 to 28 kJ/mol unsalted.
const THROUGH_20: i128 = 14_400;
/// That against 20 °C, per mille, every 10 °C from 0 to 40 (25 kJ/mol).
const THROUGH_T: [i64; 5] = [470, 695, 1_000, 1_403, 1_926];
/// The outside layer that seals as a carcass dries, mm, once dried right out:
/// fitted to the Du Toit gate [U]. At 1 a body stalled for 80 days stays
/// stalled and 10 mm of rain sets it going again, as Du Toit et al. 2024 saw.
/// A pig's skin is about 2 mm, but at 2 the dry one goes on losing (0.7
/// points in 12 days), and at 3 bodies kept from insects no longer turn to
/// leather.
const CRUST_MM: i128 = 1;
/// The water in fresh flesh, ‰ of its dry mass: no crust yet.
const FRESH: i64 = 2_300;

/// The most water (µg) that comes up through a carcass cell's drying outside
/// to one face in `dt` ms: diffusion across a crust that grows as the cell
/// dries, from nothing when fresh to [`CRUST_MM`], so drying starts at the
/// air's pace and ends at the hide's.
fn through_crust(c: &Cell, t: fv_core::units::Temperature, subs: &[fv_core::substance::Substance], dt: i64) -> i128 {
    let crust = (FRESH - spoil::moisture(c, subs)).max(1) as i128; // ‰ of the full crust
    let mc = (t.0 - 273_150).clamp(0, 39_999);
    let (i, f) = ((mc / 10_000) as usize, mc % 10_000);
    let warm = (THROUGH_T[i] + (THROUGH_T[i + 1] - THROUGH_T[i]) * f / 10_000) as i128;
    // Water held over a cell's depth (0.1 m) and a crust of `CRUST_MM` mm:
    // share a face = D·dt / (0.1 m × crust) = D[10⁻¹⁵]·dt[ms]·10⁻¹⁴ / mm.
    c.water.0 as i128 * THROUGH_20 * warm * dt as i128 / (100_000_000_000_000 * CRUST_MM * crust.min(FRESH as i128) * 1_000 / FRESH as i128)
}

/// The vapour-density drive (µg/L) summed over a cell's faces open to the
/// air, for a surface at `surface` µg/L: each open face counts its own
/// air's deficit (none where the air is wetter). Faces against solid
/// matter, a puddle (open water) or a mirrored edge don't dry; the box's
/// top, and a side open to the air, face the world's outside air.
pub fn drive(w: &World, at: [usize; 3], surface: i64) -> i64 {
    faces(w, at).flatten().map(|rho| (surface - rho).max(0)).sum()
}

/// How many of a cell's faces are open to the air (as [`drive`] counts).
pub fn open_faces(w: &World, at: [usize; 3]) -> i64 { faces(w, at).count() as i64 }

/// The cell's faces open to the air, each with the vapour its air holds,
/// µg/L (None: a cell with no gas room, open but drying nothing).
///
/// That air is the climate's background for the place, not what the cell
/// happens to hold: the slow clock steps by hours to a day, in which the
/// air there changes many times over, while the box's own stands still (the
/// damp a carcass gave off just before would keep it wet for a year). In a
/// box without levels, a cell with a roof over it keeps the room's own air.
fn faces(w: &World, at: [usize; 3]) -> impl Iterator<Item = Option<i64>> + '_ {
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
            return open.then(|| density(&w.outside_air));
        }
        let q = n.map(|v| v as usize);
        let c = w.get(q[0], q[1], q[2]);
        if c.substance != NONE || c.open_water() { return None }
        Some(match &w.gen {
            Some(g) => density(&g.gen.quiet(c, n[2] + g.corner[2] as i64 * fv_core::world::B as i64)),
            None if w.kept_edits.is_some() || open_above(w, q) => density(&w.outside_air),
            // Under a roof: the room's own air.
            None => density(c),
        })
    })
}

/// Whether nothing but air (or what air blows through) stands over a cell,
/// up to the box's top.
fn open_above(w: &World, q: [usize; 3]) -> bool { (q[2] + 1..w.nz).all(|z| w.get(q[0], q[1], z).permeable(&w.subs)) }

/// Water (µg) a flesh cell loses to the air over `dt` ms: never more than
/// `max_share` (Q16) of what it holds. (Above ~35 °C with most faces open
/// that cap binds on day-long slow steps, so a very hot carcass dries a
/// little slower than it should; at 20 °C it is ~1.5 % a day a face.)
/// `skin` is the share of the step (Q16) the skin is still intact: the
/// step in which it slips dries at the blend, not wholly at either rate.
pub fn water_lost(w: &World, at: [usize; 3], c: &Cell, skin: i64, dt: i64, max_share: i64) -> i64 {
    let dry = c.solid_mass().0;
    if dry <= 0 || c.water.0 <= 0 || dt <= 0 { return 0 }
    // On a freezing day a wet cell is held just above freezing for want of
    // ice (`fv_core::weather::WET_MIN`); it dries as the frozen surface at
    // the air's temperature that it stands for, not as a warm one.
    let mut t = c.solid_temperature(&w.subs);
    if w.ambient < fv_core::weather::WET_MIN { t = t.min(w.ambient) }
    let sat = fv_core::tables::tables().saturated_at(t);
    let aw = spoil::water_activity(spoil::moisture(c, &w.subs));
    let surface = (sat as i128 * aw as i128 / 1_000) as i64;
    let diff = drive(w, at, surface) as i128;
    if diff <= 0 { return 0 }
    let mut e = PER_FACE_E9 * diff * dt as i128 / 1_000_000_000;
    let skin = skin.clamp(0, 1 << 16) as i128;
    e = e * ((1_000 << 16) - (1_000 - SKIN_PERMILLE) * skin) / (1_000 << 16);
    // Out through the crust, then off into the air: one after the other.
    // (Food has no hide: bread dries at the air's pace.)
    if crate::subs::is_tissue(&w.subs, c.substance) {
        let out = through_crust(c, t, &w.subs, dt) * open_faces(w, at) as i128;
        e = if e > 0 && out > 0 { e * out / (e + out) } else { 0 };
    }
    let cap = c.water.0 as i128 * max_share as i128 >> 16;
    e.min(cap).max(0) as i64
}
