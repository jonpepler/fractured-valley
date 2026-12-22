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
//!   i.e. h_m ≈ 4 × 10⁻³ m/s; × 0.4 for the evaporating surface sitting
//!   near the wet-bulb temperature, which the slow clock (cells held at
//!   their temperatures) doesn't resolve.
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
use fv_core::world::{Neighbour, World};

/// Mass-transfer coefficient × wet-bulb factor × a face's area, in µg per
/// ms per (µg/L) of vapour-density difference, ×10⁹: h_m 4.05 × 10⁻³ m/s ×
/// 0.4 = 1.62 × 10⁻³ m/s, × the face (FACE_MM2 mm²; 0.01 m² for 10 cm
/// cells gives 16 200).
const PER_FACE_E9: i128 = 162 * fv_core::substance::FACE_MM2 as i128 / 100;
/// Intact skin's share of a bare surface's evaporation, per mille.
const SKIN_PERMILLE: i128 = 300;

/// The vapour-density drive (µg/L) summed over a cell's faces open to the
/// air, for a surface at `surface` µg/L: each open face counts its own
/// air's deficit (none where the air is wetter). Faces against solid
/// matter, a puddle (open water) or a mirrored edge don't dry; the box's
/// top, and a side open to the air, face the world's outside air.
pub fn drive(w: &World, at: [usize; 3], surface: i64) -> i64 {
    let mut sum = 0i64;
    for axis in 0..3 { for dir in [-1i64, 1] {
        let air = match w.neighbour(at[0], at[1], at[2], axis, dir) {
            Neighbour::Inside(c) | Neighbour::Outside(c) => c,
            Neighbour::Mirror => continue,
        };
        if air.substance != NONE || air.open_water() { continue }
        let ml = air.gas_volume_ml(&w.subs);
        if ml <= 0 { continue }
        let rho = air.gas[Gas::Vapour as usize].0 * 1_000 / ml;
        sum += (surface - rho).max(0);
    }}
    sum
}

/// Water (µg) a flesh cell loses to the air over `dt` ms: never more than
/// `max_share` (Q16) of what it holds. (Above ~35 °C with most faces open
/// that cap binds on day-long slow steps, so a very hot carcass dries a
/// little slower than it should; at 20 °C it is ~1.5 % a day a face.)
pub fn water_lost(w: &World, at: [usize; 3], c: &Cell, skin_intact: bool, dt: i64, max_share: i64) -> i64 {
    let dry = c.solid_mass().0;
    if dry <= 0 || c.water.0 <= 0 || dt <= 0 { return 0 }
    let t = c.solid_temperature(&w.subs);
    let sat = fv_core::tables::tables().saturated_at(t);
    let aw = spoil::water_activity((c.water.0 as i128 * 1_000 / dry as i128) as i64);
    let surface = (sat as i128 * aw as i128 / 1_000) as i64;
    let diff = drive(w, at, surface) as i128;
    if diff <= 0 { return 0 }
    let mut e = PER_FACE_E9 * diff * dt as i128 / 1_000_000_000;
    if skin_intact { e = e * SKIN_PERMILLE / 1_000 }
    let cap = c.water.0 as i128 * max_share as i128 >> 16;
    e.min(cap).max(0) as i64
}
