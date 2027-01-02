//! Substances: what a solid is made of, as data with units.
//!
//! Every substance carries the same set of properties (decision 4.1). Nothing
//! here says "flammable" or "burns at": whether and how something burns comes
//! from its composition (how much of it is volatile or char), the reaction
//! rates in `chem`, and the energy it receives. Values are textbook figures
//! for the real material unless marked otherwise.

use crate::units::*;

/// Gases and suspended matter in a cell's pore space.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Gas {
    Oxygen = 0,
    Nitrogen = 1,
    CarbonDioxide = 2,
    /// Water vapour.
    Vapour = 3,
    /// Burnable gas given off by heated organic matter (wood gas).
    Fuel = 4,
    /// Fine carbon particles: dark smoke.
    Soot = 5,
    /// Tiny liquid water drops: white smoke and mist.
    Droplets = 6,
}
pub const GASES: usize = 7;
pub const ALL_GASES: [Gas; GASES] =
    [Gas::Oxygen, Gas::Nitrogen, Gas::CarbonDioxide, Gas::Vapour, Gas::Fuel, Gas::Soot, Gas::Droplets];

/// Specific heat of each gas-space component.
pub const GAS_SPECIFIC_HEAT: [SpecificHeat; GASES] = [
    j_per_kg_k(918),  // O₂
    j_per_kg_k(1040), // N₂
    j_per_kg_k(844),  // CO₂
    j_per_kg_k(1870), // water vapour (near the ground's temperatures; 2 010 is steam's at 100 °C and above)
    j_per_kg_k(1500), // wood gas (mixed CO, H₂, light organics; approximate)
    j_per_kg_k(710),  // soot (graphite-like carbon)
    j_per_kg_k(4186), // liquid water drops
];

/// Chemical energy each gas-space component releases when fully burnt.
pub const GAS_CHEMICAL: [SpecificEnergy; GASES] = [
    kj_per_kg(0), kj_per_kg(0), kj_per_kg(0), kj_per_kg(0),
    kj_per_kg(16_000), // wood gas, per kg of gas
    kj_per_kg(32_800), // soot: carbon
    kj_per_kg(0),
];

/// Liquid water, bound in a solid or as drops.
pub const WATER_SPECIFIC_HEAT: SpecificHeat = j_per_kg_k(4186);
/// Ice's specific heat, 2 100 J/(kg·K) (Essery 2015, Geosci. Model Dev. 8,
/// 3867, table 1).
pub const ICE_SPECIFIC_HEAT: SpecificHeat = j_per_kg_k(2100);
/// Water's latent heat of fusion at 0 °C, 334 kJ/kg (Essery 2015, table 1).
pub const LATENT_HEAT_FUSION: SpecificEnergy = kj_per_kg(334);
/// Water and ice hold heat as c·T from absolute zero, as every store here
/// does: water c_w·T, ice c_ice·T. Melting at 0 °C must take L_f, so ice
/// also holds this much more energy per mass, booked as chemical energy
/// (`Cell::chemical`): (c_w − c_ice)·273.15 K − L_f = 235.7909 kJ/kg, here in
/// millionths of a µJ a µg (mJ/kg), so that L_f is 334 kJ/kg exactly and not
/// to the nearest kJ/kg. Freezing a gram moves it from the stores' heat into
/// the books' chemical energy and leaves L_f behind as heat; melting takes
/// it back.
pub const ICE_CHEMICAL_MJ_PER_KG: i64 = (WATER_SPECIFIC_HEAT.0 - ICE_SPECIFIC_HEAT.0) * 273_150 - LATENT_HEAT_FUSION.0 * 1_000_000;
/// The whole µJ a µg of it, for a bound: `ice_chemical(m + n)` is at least
/// `ice_chemical(m)` and this times `n`.
pub const ICE_CHEMICAL_FLOOR: i64 = ICE_CHEMICAL_MJ_PER_KG / 1_000_000;
/// The chemical energy `ice` holds, rounded down to the µJ. Not additive
/// (two halves may round to a µJ less than the whole), so whatever changes
/// a cell's ice books the difference between the cell's before and after,
/// never this of the change.
#[inline]
pub const fn ice_chemical(ice: Mass) -> Energy {
    Energy(ice.0 * ICE_CHEMICAL_FLOOR + ice.0 * (ICE_CHEMICAL_MJ_PER_KG % 1_000_000) / 1_000_000)
}
/// Liquid water that fills a cell (1 g/mL × the cell's volume).
pub const WATER_PER_CELL: Mass = grams(CELL_VOLUME_ML);
/// The vapour's energy beyond its sensible heat, referenced to 0 K as
/// every store's heat is. A store's energy is its heat capacity × its
/// absolute temperature, so water at T holds c_w·T and vapour holds
/// c_v·T + L₀; turning water to vapour at T then takes
/// L(T) = L₀ − (c_w − c_v)·T, as measured. From L(100 °C) = 2 257 kJ/kg:
/// L₀ = 2 257 + (4 186 − 1 870) × 373.15 / 1 000 = 3 121 kJ/kg, which gives
/// 2 488 kJ/kg at 0 °C, 2 454 at 15 °C (measured 2 501 and 2 465: L falls
/// 2.32 kJ/kg a kelvin here, 2.36 measured). Referenced to 100 °C instead
/// (the old 2 257), evaporation at 15 °C took only 1 630 kJ/kg.
pub const LATENT_HEAT_VAPOUR: SpecificEnergy = kj_per_kg(3121);
/// Water's latent heat at boiling, 100 °C (what drying a solid at its
/// boiling plateau takes per kg): `LATENT_HEAT_VAPOUR` − (c_w − c_v) ×
/// 373.15 K (checked at compile time in `chem`).
pub const LATENT_HEAT_AT_BOILING: SpecificEnergy = kj_per_kg(2257);
/// Open water's optics. Water absorbs heat radiation within a few tens of
/// micrometres (κ ≈ 10⁴–10⁵ per metre beyond 3 µm: Hale & Querry 1973,
/// Appl. Opt. 12, 555) and is nearly clear to sunlight's visible part: pure
/// water absorbs ≈ 0.34 per metre at 650 nm, 0.057 at 550 nm and 0.009 at
/// 450 nm (Pope & Fry 1997, Appl. Opt. 36, 8710). Absorption per metre of
/// water, in thousandths, per band [infrared, red, green, blue]. The single
/// infrared band can't tell sunlight's near infrared (which partly passes
/// through a few millimetres) from heat radiation, so it is taken at the
/// heat-radiation value; the visible light reaches whatever the water lies
/// on, as it does.
pub const WATER_KAPPA_MILLI_PER_M: [i64; 4] = [10_000_000, 340, 57, 9];
/// Emissivity of a water surface in the infrared, ≈ 0.96 (0.95–0.98 over
/// 8–14 µm: Masuda et al. 1988, Remote Sens. Environ. 24, 313); what it
/// doesn't absorb it reflects.
pub const WATER_EMISSIVITY: Fraction = f(960);
/// Char (the carbon left after organic matter gives off its gas).
pub const CHAR_SPECIFIC_HEAT: SpecificHeat = j_per_kg_k(1000);
pub const CHAR_CHEMICAL: SpecificEnergy = kj_per_kg(32_800);

/// A cell's edge, in mm: 10 cm, or 5 cm with the `cell-5cm` feature. Every
/// per-cell amount below (volume, face, masses) follows from it.
#[cfg(not(feature = "cell-5cm"))]
pub const CELL_MM: i64 = 100;
#[cfg(feature = "cell-5cm")]
pub const CELL_MM: i64 = 50;
/// The area of one face of a cell, mm² (0.01 m² at 10 cm).
pub const FACE_MM2: i64 = CELL_MM * CELL_MM;
/// A cell's volume, mL (1 L at 10 cm, 125 mL at 5 cm).
pub const CELL_VOLUME_ML: i64 = CELL_MM * CELL_MM * CELL_MM / 1_000;
/// An amount per litre scaled to one cell's volume.
pub const fn per_cell(per_litre: Mass) -> Mass { Mass(per_litre.0 * CELL_VOLUME_ML / 1_000) }
/// Fresh air at sea level, by mass in one litre at 20 °C (1.204 g/L), in µg.
pub const FRESH_AIR_PER_L: [Mass; GASES] = [
    Mass(279_300), // O₂, 23.2 %
    Mass(909_000), // N₂, 75.5 % (with argon folded in)
    Mass(600),     // CO₂
    Mass(8_600),   // vapour: ~50 % humidity at 20 °C
    Mass(0), Mass(0), Mass(0),
];
/// Fresh air filling one cell, in µg.
pub const FRESH_AIR: [Mass; GASES] = [
    per_cell(FRESH_AIR_PER_L[0]), per_cell(FRESH_AIR_PER_L[1]), per_cell(FRESH_AIR_PER_L[2]),
    per_cell(FRESH_AIR_PER_L[3]), per_cell(FRESH_AIR_PER_L[4]), per_cell(FRESH_AIR_PER_L[5]),
    per_cell(FRESH_AIR_PER_L[6]),
];

/// How a substance treats each band of radiation.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Optics {
    /// Share of arriving light reflected, per band [infrared, red, green, blue].
    /// What isn't reflected is absorbed (solids are opaque).
    pub albedo: [Fraction; 4],
    /// Emissivity in the infrared (how well its surface radiates heat).
    pub emissivity: Fraction,
    /// Mass attenuation for ionising radiation, in cm²/g (≈0.06 for ~1 MeV
    /// gamma in most matter; higher for heavy elements).
    pub ionising_cm2_per_g: i64,
}

/// How strongly a substance holds together.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Strength {
    /// Pulling apart, in kilopascals.
    pub tensile_kpa: i64,
    /// Crushing, in kilopascals.
    pub compressive_kpa: i64,
    /// Stiffness (Young's modulus), in megapascals.
    pub stiffness_mpa: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Substance {
    pub name: &'static str,
    /// Mass of solid in a full cell (bulk density × the cell's volume; the
    /// table gives it per litre): a log is dense, a
    /// tuft of grass is mostly air.
    pub full_mass: Mass,
    /// Share of the cell's volume that's open pore space (gas lives here).
    pub porosity: Fraction,
    /// Whether air can blow through it (grass, leaves) or only seep (wood, stone).
    pub permeable: bool,
    /// Surface area per volume of the solid's pieces, in 1/m (Rothermel's σ):
    /// fine grass ~11 500 (3500 ft⁻¹), broad leaves ~9000, a log seen at 10 cm
    /// ~60, stone ~60.
    pub surface_per_volume: i64,
    /// Composition by mass, in parts per thousand: [volatile, char-forming, mineral].
    pub composition: [i64; 3],
    /// Water it typically holds, as a share of dry mass in per-mille.
    pub typical_moisture: i64,
    pub specific_heat: SpecificHeat,
    /// Thermal conductivity, in mW/(m·K).
    pub conductivity: i64,
    /// Chemical energy of its volatile part, released when that part (once
    /// turned to gas) burns. Lower than the gas's own by the heat it takes
    /// to give the gas off, so pyrolysis costs heat.
    pub volatile_chemical: SpecificEnergy,
    /// For matter richer than the one burnable gas can carry (fat: 39 MJ/kg
    /// against 16): the oxygen taken and carbon dioxide given, per mille of
    /// the volatile part's mass, as it turns to gas. The energy the gas can't
    /// hold is released there and then, so a kilogram gives its own heat and
    /// uses its own oxygen in all; what's taken and not given back as CO₂ is
    /// given as water vapour (`chem::beside`). [0, 0] for wood and
    /// everything like it.
    pub vapour_burn: [i64; 2],
    pub optics: Optics,
    pub strength: Strength,
    /// Decay energy still to come, per mass, and the decay rate per tick in
    /// parts of 2⁶⁴ (zero for stable matter). A demo substance carries it.
    pub nuclear: SpecificEnergy,
    pub decay_per_tick: u64,
    /// Share of decay energy carried off as penetrating (ionising) radiation;
    /// the rest is absorbed where it's made.
    pub penetrating: Fraction,
    /// Display colour of the clean, dry, unburnt surface (sRGB): view only,
    /// and kept consistent with `albedo`.
    pub colour: [u8; 3],
    /// Living leaves' stomata, which hold back the water in their tissue
    /// (see [`Stomata`]); [`Stomata::NONE`] for everything else, whose
    /// water evaporates as from a wet surface.
    pub stomata: Stomata,
    /// The skin or hide water leaves a body's tissue through, instead of
    /// evaporating as from a wet surface (see [`Hide`] and [`crate::hide`]);
    /// [`Hide::NONE`] for everything that isn't a body.
    pub hide: Hide,
}

/// What holds the water in a body ([`crate::hide`]). fv-rot's flesh and fat
/// have one, and nothing of the engine's own.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Hide {
    /// A whole skin's share of a bare surface's evaporation, per mille.
    pub whole_skin: i64,
    /// How fast water moves through it as it dries, at 20 °C, 10⁻¹⁵ m²/s.
    pub through_20: i64,
    /// The outside layer that seals as it dries, µm, once dried right out.
    pub crust_um: i64,
    /// The water of the fresh tissue, ‰ of what holds it: no crust yet.
    pub fresh: i64,
    /// The share of its dry matter that takes up water, per mille.
    pub wettable: i64,
    /// The char-forming (bone) part of a fresh full cell, ‰ of its dry
    /// matter: what neither rots nor dries, so it tells how full a cell was.
    pub char_part: i64,
    /// The soft part of fresh lean tissue, ‰ of its dry matter: what a cell holds beyond
    /// that for its bone is fat mixed in ([`crate::hide::fat_in`]). 0: none is told apart.
    pub soft_part: i64,
}
impl Hide {
    /// Not a body's tissue.
    pub const NONE: Hide = Hide { whole_skin: 0, through_20: 0, crust_um: 0, fresh: 0, wettable: 0, char_part: 0, soft_part: 0 };
    pub fn present(&self) -> bool { self.crust_um > 0 }
}

/// How freely a living leaf lets the water in its tissue out as vapour: a
/// stomatal conductance per area of the leaf's whole surface (both sides,
/// as `surface_per_volume` counts it), µm/s, with the leaf in full light
/// and in the dark (stomata shut, the cuticle's and leaky stomata's loss).
/// Between the two it follows the day's light (`chem::stomatal_um_s`).
///
/// It holds back only the tissue's own water, up to `typical_moisture` of
/// the dry mass, and only while the leaf is turgid (at least
/// `chem::TURGID_PERMILLE` of that): water beyond it (rain, dew on the
/// blades) and the water of a wilted, dead or cured leaf evaporate freely,
/// as before.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Stomata {
    pub light_um_s: i64,
    pub dark_um_s: i64,
}
impl Stomata {
    /// No stomata (not a living leaf).
    pub const NONE: Stomata = Stomata { light_um_s: 0, dark_um_s: 0 };
    pub fn present(&self) -> bool { self.light_um_s > 0 }
}
/// Grass blades, of an unfertilised meadow. In full light, with nothing
/// holding them back, temperate perennial grassland's leaves let out 7.0 mm/s
/// of water vapour per area of one side: 190 mmol of ozone/m²/s (LRTAP
/// Convention, Mapping Manual ch. 3, 2017, table III.13; Hayes et al. 2021),
/// ÷ 0.663 for water, × 0.0245 m³/mol. Three grasses are behind it, 4.1 to 9.7;
/// none is a fescue, so it is good to about ±40 %. It was picked before any run with it, by someone who
/// hadn't seen ours. (FAO-56's clipped, watered reference grass has 10:
/// Allen et al. 1998, eq. 5; `tests/stomata.rs` checks the engine with that.)
///
/// Per kilogram of dry grass, at a specific leaf area of ~20 m²/kg (one
/// side; temperate pasture grasses 15–30, ryegrass ~20–25) and with only the
/// upper, sunlit half of the leaves counted, as FAO-56 does, that is
/// 7.0 mm/s × ½ × 20 m² = 70 mm/s·m² of canopy conductance. The engine's
/// blades have 27.6 m² of whole surface a kilogram (σ = 11 500/m on 12 mL of
/// tissue for 5 g), so the conductance per area of that surface is
/// 70 / 27.6 ≈ 2.54 mm/s. (Change it whenever the GRASS row's porosity or σ
/// changes, to keep the total per kilogram.) The engine has no shade within a
/// canopy, so the shaded half's closed stomata are folded into this figure. A
/// meadow of 200 g/m² of dry grass then has r_s ≈ 71 s/m. In the dark about a
/// tenth of that (night-time conductance is 5–30 % of the day's in most
/// species: Caird, Richards & Donovan 2007, Plant Physiol. 143, 4).
pub const GRASS_STOMATA: Stomata = Stomata { light_um_s: 2_540, dark_um_s: 254 };
/// Broad leaves: temperate deciduous trees open to about half a grass
/// leaf's conductance, ~5 mm/s per one-sided area (r_l ≈ 200 s/m; Körner
/// 1995, as above, gives lower maxima for woody plants than for grasses),
/// at ~17 m²/kg one-sided against the engine's 22.5 m²/kg of whole surface
/// (σ = 9 000/m, 3 g in 7.5 mL): 5 × ½ × 17 / 22.5 ≈ 1.9 mm/s. Approximate.
pub const LEAF_STOMATA: Stomata = Stomata { light_um_s: 1_900, dark_um_s: 190 };

const fn f(v: u64) -> Fraction { Fraction(v * (1 << 32) / 1000) }
/// A fraction in parts per ten thousand, for porosities finer than per-mille.
const fn f4(v: u64) -> Fraction { Fraction(v * (1 << 32) / 10_000) }

pub const NONE: u8 = 0;
pub const STONE: u8 = 1;
pub const SOIL: u8 = 2;
pub const GRASS: u8 = 3;
pub const LEAVES: u8 = 4;
pub const WOOD: u8 = 5;
pub const BRICK: u8 = 6;
pub const MORTAR: u8 = 7;
pub const IRON: u8 = 8;
pub const ORE: u8 = 9;
pub const KINDLING: u8 = 10;
pub const MOSS: u8 = 11;

pub fn table() -> Vec<Substance> {
    let organic = Strength { tensile_kpa: 0, compressive_kpa: 0, stiffness_mpa: 0 };
    vec![
        Substance {
            name: "nothing", full_mass: Mass(0), porosity: Fraction::ONE, permeable: true, surface_per_volume: 0,
            composition: [0, 0, 0], typical_moisture: 0, specific_heat: j_per_kg_k(0), conductivity: 0,
            volatile_chemical: kj_per_kg(0),
            vapour_burn: [0, 0],
            optics: Optics { albedo: [Fraction::ZERO; 4], emissivity: Fraction::ZERO, ionising_cm2_per_g: 0 },
            strength: organic, nuclear: kj_per_kg(0), decay_per_tick: 0, penetrating: Fraction::ZERO, colour: [0, 0, 0],
            stomata: Stomata::NONE,
            hide: Hide::NONE,
        },
        Substance {
            name: "stone", full_mass: per_cell(grams(2_650)), porosity: f(10), permeable: false, surface_per_volume: 60,
            composition: [0, 0, 1000], typical_moisture: 2, specific_heat: j_per_kg_k(790), conductivity: 2_800,
            volatile_chemical: kj_per_kg(0),
            vapour_burn: [0, 0],
            optics: Optics { albedo: [f(300), f(420), f(390), f(330)], emissivity: f(900), ionising_cm2_per_g: 60 },
            strength: Strength { tensile_kpa: 7_000, compressive_kpa: 130_000, stiffness_mpa: 50_000 },
            nuclear: kj_per_kg(0), decay_per_tick: 0, penetrating: Fraction::ZERO, colour: [168, 155, 124],
            stomata: Stomata::NONE,
            hide: Hide::NONE,
        },
        Substance {
            name: "soil", full_mass: per_cell(grams(1_400)), porosity: f(450), permeable: false, surface_per_volume: 60,
            composition: [40, 20, 940], typical_moisture: 150, specific_heat: j_per_kg_k(800), conductivity: 600,
            volatile_chemical: kj_per_kg(15_600),
            vapour_burn: [0, 0],
            optics: Optics { albedo: [f(250), f(200), f(160), f(120)], emissivity: f(930), ionising_cm2_per_g: 60 },
            strength: Strength { tensile_kpa: 15, compressive_kpa: 200, stiffness_mpa: 20 },
            nuclear: kj_per_kg(0), decay_per_tick: 0, penetrating: Fraction::ZERO, colour: [102, 81, 63],
            stomata: Stomata::NONE,
            hide: Hide::NONE,
        },
        Substance {
            // Grass blades: ~0.5 kg/m² of fuel over 10 cm of height (5 g/L).
            // σ = 11 500 /m (3500 ft⁻¹, fine herbaceous fuel: Rothermel
            // 1972, USDA FS Res. Pap. INT-115), so a blade ~2/σ ≈ 0.17 mm
            // thick. Dry blade tissue ~0.3–0.45 g/cm³ (Niinemets 1999,
            // Ecology 80:1278; Poorter et al. 2009, New Phytol 182:565,
            // doi:10.1111/j.1469-8137.2009.02830.x): taking ρ_dry ≈ 0.42
            // g/cm³, the solid is 5 g / 0.42 g/cm³ ≈ 12 mL per litre, so
            // porosity 1 − 0.012 = 0.988. Leaf mass per area
            // LMA = ρ_dry·(2/σ) = 420 kg/m³ × 0.174 mm ≈ 73 g/m²: a little
            // above the 30–60 g/m² Wright et al. 2004 (Nature 428:821–827,
            // doi:10.1038/nature02403) give for grasses, against 217 g/m²
            // at the old 0.996 (ρ ≈ 1.25 g/cm³, denser than water). The
            // blades now show σ·(1 − porosity) = 138 m²/m³ of surface (was 46).
            name: "grass", full_mass: per_cell(grams(5)), porosity: f4(9_880), permeable: true, surface_per_volume: 11_500,
            composition: [760, 200, 40], typical_moisture: 1_200, specific_heat: j_per_kg_k(1_700), conductivity: 150,
            volatile_chemical: kj_per_kg(15_600),
            vapour_burn: [0, 0],
            optics: Optics { albedo: [f(500), f(180), f(330), f(90)], emissivity: f(950), ionising_cm2_per_g: 60 },
            strength: organic, nuclear: kj_per_kg(0), decay_per_tick: 0, penetrating: Fraction::ZERO, colour: [110, 150, 60],
            stomata: GRASS_STOMATA,
            hide: Hide::NONE,
        },
        Substance {
            // Leaves in a crown: ~3 kg/m³ of foliage (3 g/L). Broad leaves
            // 0.15–0.25 mm thick give σ ≈ 2/thickness ≈ 8 000–13 000 /m;
            // 9 000 /m is a 0.22 mm leaf. Dry leaf tissue ~0.3–0.45 g/cm³
            // (Niinemets 1999, Ecology 80:1278; Poorter et al. 2009, New
            // Phytol 182:565, doi:10.1111/j.1469-8137.2009.02830.x): at
            // ρ_dry = 0.40 g/cm³ the solid is 3 g / 0.40 g/cm³ = 7.5 mL per
            // litre, so porosity 1 − 0.0075 = 0.9925. Leaf mass per area
            // LMA = ρ_dry·(2/σ) = 400 kg/m³ × 0.222 mm ≈ 89 g/m², at the top
            // of the 50–90 g/m² Wright et al. 2004 (Nature 428:821–827,
            // doi:10.1038/nature02403) give for deciduous broadleaf. The old
            // 0.997 and 6 000 /m meant ρ ≈ 1.0 g/cm³ and LMA ≈ 333 g/m².
            // Surface in the crown: σ·(1 − porosity) = 67.5 m²/m³ (was 18),
            // a one-sided leaf area density of ~34 m²/m³ per full cell.
            name: "leaves", full_mass: per_cell(grams(3)), porosity: f4(9_925), permeable: true, surface_per_volume: 9_000,
            composition: [760, 200, 40], typical_moisture: 1_400, specific_heat: j_per_kg_k(1_700), conductivity: 150,
            volatile_chemical: kj_per_kg(15_600),
            vapour_burn: [0, 0],
            optics: Optics { albedo: [f(450), f(120), f(300), f(70)], emissivity: f(950), ionising_cm2_per_g: 60 },
            // A living crown's petioles and shoots, spread over the cell's face:
            // ~30 leaves of 0.1 g in a full cell, at a guessed 5 N a stalk, is
            // 15 kPa. [U] No measured figure yet.
            strength: Strength { tensile_kpa: 20, compressive_kpa: 20, stiffness_mpa: 1 },
            nuclear: kj_per_kg(0), decay_per_tick: 0, penetrating: Fraction::ZERO, colour: [72, 110, 52],
            stomata: LEAF_STOMATA,
            hide: Hide::NONE,
        },
        Substance {
            name: "wood", full_mass: per_cell(grams(500)), porosity: f(600), permeable: false, surface_per_volume: 60,
            composition: [800, 180, 20], typical_moisture: 900, specific_heat: j_per_kg_k(1_700), conductivity: 150,
            volatile_chemical: kj_per_kg(15_600),
            vapour_burn: [0, 0],
            optics: Optics { albedo: [f(400), f(450), f(300), f(190)], emissivity: f(900), ionising_cm2_per_g: 60 },
            strength: Strength { tensile_kpa: 40_000, compressive_kpa: 30_000, stiffness_mpa: 10_000 },
            nuclear: kj_per_kg(0), decay_per_tick: 0, penetrating: Fraction::ZERO, colour: [110, 76, 46],
            stomata: Stomata::NONE,
            hide: Hide::NONE,
        },
        Substance {
            name: "brick", full_mass: per_cell(grams(1_900)), porosity: f(250), permeable: false, surface_per_volume: 60,
            composition: [0, 0, 1000], typical_moisture: 10, specific_heat: j_per_kg_k(840), conductivity: 700,
            volatile_chemical: kj_per_kg(0),
            vapour_burn: [0, 0],
            optics: Optics { albedo: [f(350), f(520), f(300), f(230)], emissivity: f(930), ionising_cm2_per_g: 60 },
            strength: Strength { tensile_kpa: 3_000, compressive_kpa: 20_000, stiffness_mpa: 15_000 },
            nuclear: kj_per_kg(0), decay_per_tick: 0, penetrating: Fraction::ZERO, colour: [160, 96, 72],
            stomata: Stomata::NONE,
            hide: Hide::NONE,
        },
        Substance {
            // Lime mortar: weak in tension, so masonry breaks along its joints.
            name: "mortar", full_mass: per_cell(grams(1_700)), porosity: f(300), permeable: false, surface_per_volume: 60,
            composition: [0, 0, 1000], typical_moisture: 20, specific_heat: j_per_kg_k(900), conductivity: 800,
            volatile_chemical: kj_per_kg(0),
            vapour_burn: [0, 0],
            optics: Optics { albedo: [f(400), f(560), f(540), f(500)], emissivity: f(920), ionising_cm2_per_g: 60 },
            strength: Strength { tensile_kpa: 400, compressive_kpa: 5_000, stiffness_mpa: 5_000 },
            nuclear: kj_per_kg(0), decay_per_tick: 0, penetrating: Fraction::ZERO, colour: [196, 190, 176],
            stomata: Stomata::NONE,
            hide: Hide::NONE,
        },
        Substance {
            name: "iron", full_mass: per_cell(grams(7_870)), porosity: Fraction::ZERO, permeable: false, surface_per_volume: 60,
            composition: [0, 0, 1000], typical_moisture: 0, specific_heat: j_per_kg_k(450), conductivity: 50_000,
            volatile_chemical: kj_per_kg(0),
            vapour_burn: [0, 0],
            optics: Optics { albedo: [f(700), f(560), f(560), f(560)], emissivity: f(300), ionising_cm2_per_g: 60 },
            strength: Strength { tensile_kpa: 350_000, compressive_kpa: 350_000, stiffness_mpa: 200_000 },
            nuclear: kj_per_kg(0), decay_per_tick: 0, penetrating: Fraction::ZERO, colour: [140, 146, 154],
            stomata: Stomata::NONE,
            hide: Hide::NONE,
        },
        Substance {
            // Demo substance: a rock rich in a heat-giving radioisotope, at
            // ~40 W per kilogram (like a weak radioisotope heater; real ore
            // gives ~10⁻⁴ W/kg). Half-life ~88 years, as plutonium-238.
            // Decay energy left: 40 W/kg × 88 y / ln 2 ≈ 1.6×10¹¹ J/kg.
            name: "radioactive ore", full_mass: per_cell(grams(2_900)), porosity: f(10), permeable: false, surface_per_volume: 60,
            composition: [0, 0, 1000], typical_moisture: 0, specific_heat: j_per_kg_k(700), conductivity: 2_500,
            volatile_chemical: kj_per_kg(0),
            vapour_burn: [0, 0],
            optics: Optics { albedo: [f(250), f(300), f(330), f(250)], emissivity: f(900), ionising_cm2_per_g: 70 },
            strength: Strength { tensile_kpa: 7_000, compressive_kpa: 130_000, stiffness_mpa: 50_000 },
            nuclear: kj_per_kg(160_000_000),
            // λ·dt = ln2 / (88 y) × 0.05 s = 1.25×10⁻¹¹ per tick → × 2⁶⁴.
            decay_per_tick: 230_584_300,
            penetrating: f(200), colour: [96, 110, 90],
            stomata: Stomata::NONE,
            hide: Hide::NONE,
        },
        Substance {
            // Dry twigs and sticks (~6 mm across, σ = 4/d ≈ 700 /m), loosely
            // piled: ~50 kg/m³ of fuel with air through it. Fires start here.
            name: "kindling", full_mass: per_cell(grams(50)), porosity: f(960), permeable: true, surface_per_volume: 700,
            composition: [800, 180, 20], typical_moisture: 100, specific_heat: j_per_kg_k(1_700), conductivity: 150,
            volatile_chemical: kj_per_kg(15_600),
            vapour_burn: [0, 0],
            optics: Optics { albedo: [f(400), f(420), f(300), f(190)], emissivity: f(900), ionising_cm2_per_g: 60 },
            // Tension: twigs still on the tree run on through the face. A full
            // cell holds 50 g of wood against WOOD's 500 g, so a tenth of the
            // face is wood, and it holds a tenth of WOOD's 40 MPa. A 1 g twig
            // (~5 mm across) then bears ~800 N. Compression: a loose pile of
            // sticks, as rubble bears (`structure::GRANULAR_KPA`).
            strength: Strength { tensile_kpa: 4_000, compressive_kpa: 30, stiffness_mpa: 1 },
            nuclear: kj_per_kg(0), decay_per_tick: 0, penetrating: Fraction::ZERO, colour: [128, 92, 56],
            stomata: Stomata::NONE,
            hide: Hide::NONE,
        },
        Substance {
            // A moss mat or cushion (feather mosses, *Hypnum*, *Sphagnum* tops).
            // Bulk: the living moss layer is ~10–60 kg/m³ dry (surface moss
            // and fibric peat ≈ 0.01–0.05 g/cm³: Benscoter et al. 2011, Int. J.
            // Wildland Fire 20, 418, doi:10.1071/WF08183, who measure bulk density
            // down bog peat profiles; the range is from memory, not checked against
            // their tables), so 30 g a litre, porosity ≈ 0.97 (30 kg/m³
            // of tissue at ~1 000 kg/m³ fills 3 %), open to the air.
            // σ: leaves one cell thick, ~0.02–0.1 mm, give σ = 4/d ≈ 40 000+ /m
            // (Glime, Bryophyte Ecology vol. 1, ch. 7); clamped to the heating
            // table's limit, `tables::MAX_SIGMA` = 20 000, still the finest fuel here.
            // Composition and heat of the volatiles as leaves: plant tissue.
            // Water: bryophytes hold water outside their cells, 5–15× their dry
            // mass when wet (Proctor 2000, Plant Ecol. 151, 41; Glime ch. 7):
            // 8 000 ‰, 240 g in a cell's ~970 mL of pores. Heat and conduction
            // as leaves. Optics: wet moss reflects little visible light
            // (~5–12 %, green peak) and ~30–40 % of near infrared (Vogelmann &
            // Moss 1993, Remote Sens. Environ. 45, 273, doi:10.1016/0034-4257(93)90110-J;
            // Bubier et al. 1997, J. Geophys. Res. 102(D24), 29483: both measure
            // moss spectra, and water content changes them strongly; the
            // percentages are from memory, not read off their figures):
            // darker than a leaf crown; the colour
            // follows that albedo as the other rows do. Weak as leaves, but
            // bonded to what it grows on (`scene::natural_bonds`).
            name: "moss", full_mass: per_cell(grams(30)), porosity: f(970), permeable: true, surface_per_volume: 20_000,
            // Moss has no stomata: its water follows the air.
            stomata: Stomata::NONE,
            hide: Hide::NONE,
            composition: [760, 200, 40], typical_moisture: 8_000, specific_heat: j_per_kg_k(1_700), conductivity: 150,
            volatile_chemical: kj_per_kg(15_600),
            vapour_burn: [0, 0],
            optics: Optics { albedo: [f(350), f(90), f(180), f(40)], emissivity: f(950), ionising_cm2_per_g: 60 },
            strength: Strength { tensile_kpa: 2, compressive_kpa: 2, stiffness_mpa: 1 },
            nuclear: kj_per_kg(0), decay_per_tick: 0, penetrating: Fraction::ZERO, colour: [61, 87, 40],
        },
    ]
}

/// [`table`] as it was before 27 December 2026 (e9c6e32 gave grass and
/// leaves their measured thickness and density, and leaf stalks and twigs
/// their strength): the rows a world saved before then is made and run
/// with (`gen::GEN_TAGS`' `FVGR`). Only the values that changed: grass's
/// porosity and stomata, leaves' porosity, σ, strength and stomata, and
/// kindling's strength.
pub fn table_before_27_dec() -> Vec<Substance> {
    let mut t = table();
    let g = &mut t[GRASS as usize];
    g.porosity = f(996);
    g.stomata = Stomata { light_um_s: 11_000, dark_um_s: 1_100 };
    let l = &mut t[LEAVES as usize];
    l.porosity = f(997);
    l.surface_per_volume = 6_000;
    l.strength = Strength { tensile_kpa: 2, compressive_kpa: 2, stiffness_mpa: 1 };
    l.stomata = Stomata { light_um_s: 7_000, dark_um_s: 700 };
    t[KINDLING as usize].strength = Strength { tensile_kpa: 5, compressive_kpa: 5, stiffness_mpa: 1 };
    t
}
