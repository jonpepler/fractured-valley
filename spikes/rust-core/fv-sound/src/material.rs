//! What a material needs to ring, beyond the engine's own table: how its
//! stiffness differs across the grain, and how fast it swallows vibration.
//! Real properties with a source each; guesses say so.

use fv_core::cell::Cell;
use fv_core::substance::{self as s, Substance};

/// Stiffness across the grain, as shares of Young's modulus along it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grain { pub across: f64, pub shear_along: f64, pub shear_across: f64, pub poisson_across: f64, /** What it yields at pressed across the grain, as a share of along it. */ pub dent: f64 }

/// How far pieces of it are from straight, even and smooth: how much they bow
/// and thin over their length, and their lumps over their thickness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape { pub bow: f64, pub taper: f64, pub lumps: f64 }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// Young's modulus, Pa (the engine's; along the grain where it has one).
    pub young: f64,
    pub poisson: f64,
    pub grain: Grain,
    /// kg/m³ of a full cell, water included.
    pub density: f64,
    /// Loss factor: the share of its vibration a material turns to heat in
    /// each radian.
    pub loss: f64,
    /// Crushing strength, Pa (the engine's).
    pub crush: f64,
    pub shape: Shape,
}

/// No grain: the same every way.
const fn even(poisson: f64) -> Grain { Grain { across: 1.0, shear_along: 0.5 / (1.0 + poisson), shear_across: 0.5 / (1.0 + poisson), poisson_across: poisson, dent: 1.0 } }

/// Douglas fir at 12 % moisture, mean of its radial and tangential values:
/// E_T/E_L 0.050, E_R/E_L 0.068, G_LR/E_L 0.064, G_LT/E_L 0.078 (Wood
/// Handbook, USDA Forest Products Laboratory, table of elastic ratios).
/// Poisson's ratio across the grain is a round figure. The table's shear
/// across the grain, 0.007, is for a board whose rings all run one way; a
/// log's run round it, so no way across is softer than another, and its
/// shear follows from the other two: E/(2(1 + ν)).
/// Its side hardness is 3,200 N for a ball pressed in to a print of 1 cm²
/// (Oregon State University's table of western woods), 32 MPa, against the
/// 90 MPa that three times the engine's strength along the grain would give.
const WOOD: Grain = Grain { across: 0.059, shear_along: 0.071, shear_across: 0.059 / 2.8, poisson_across: 0.4, dent: 0.36 };

/// How a substance rings, holding `water_permille` of its dry mass in water.
pub fn of(id: u8, subs: &[Substance], water_permille: i64) -> Material {
    let sub = &subs[id as usize];
    let dry = sub.full_mass.0 as f64 * 1e-9 / 1e-3; // µg in a litre → kg/m³
    let wood = matches!(id, s::WOOD | s::KINDLING);
    let (poisson, loss) = match id {
        // Rock as it lies, cracked and damp: Q of about 30 [guess; sound dry
        // granite in a laboratory bar has 1/Q = 0.0053 (ADA222185, abstract),
        // rock in the ground Q of 10 to 100].
        s::STONE | s::ORE => (0.25, 0.033),
        // Fired clay and lime mortar: between rock and concrete [guess].
        s::BRICK | s::MORTAR => (0.2, 0.012),
        // Cast and wrought iron: a few 10⁻⁴ [guess within handbook range].
        s::IRON => (0.29, 0.0005),
        // The Wood Handbook gives logarithmic decrements of about 0.02 for
        // hot dry wood to 0.1 for hot moist wood (from memory; loss = that
        // over π), so it rises with moisture up to fibre saturation, 30 %.
        s::WOOD | s::KINDLING => (0.37, 0.0064 + 0.0254 * water_permille.clamp(0, 300) as f64 / 300.0),
        // Soil strained by a blow: damping ratios of 5–25 % (the usual
        // range of cyclic tests; from memory), loss = twice that.
        _ => (0.3, 0.3),
    };
    // Logs sold as sound bow by up to a centimetre or two in a metre and thin
    // by about one [guess, after timber grading rules, from memory]; knots and
    // stubs stand a thirtieth of the thickness proud [guess]. Broken rock is as
    // lumpy, what is made in a mould far less [guess].
    let shape = match id {
        s::WOOD | s::KINDLING => Shape { bow: 0.015, taper: 0.01, lumps: 0.03 },
        s::BRICK | s::MORTAR | s::IRON => Shape { bow: 0.0, taper: 0.0, lumps: 0.01 },
        _ => Shape { bow: 0.0, taper: 0.0, lumps: 0.03 },
    };
    Material {
        shape,
        young: sub.strength.stiffness_mpa as f64 * 1e6,
        poisson,
        grain: if wood { WOOD } else { even(poisson) },
        density: dry * (1.0 + water_permille.max(0) as f64 / 1000.0),
        loss,
        crush: sub.strength.compressive_kpa as f64 * 1e3,
    }
}

/// Water in a cell, ‰ of its solid.
pub fn moisture(c: &Cell) -> i64 { let m = c.solid_mass().0; if m <= 0 { 0 } else { (c.water.0 as i128 * 1000 / m as i128) as i64 } }

/// Share of a full cell of `own` (what its piece is made of) that is there by
/// weight: a cell full of leaves is next to nothing of a cell of wood.
pub fn fill(c: &Cell, own: u8, subs: &[Substance]) -> f64 {
    let full = subs[own as usize].full_mass.0;
    if full <= 0 { 0.0 } else { (c.solid_mass().0 as f64 / full as f64).min(1.0) }
}
