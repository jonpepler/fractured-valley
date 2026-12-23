//! Substances rot needs that fv-core's table doesn't have yet: flesh (a
//! carcass's soft tissue) and food (a store of bread or cooked grain).
//!
//! **Local, for scenes only** (design note §4): they're appended to a
//! scene's own `World.subs` and recognised by name, never by id, so the
//! shared table and every save format stay untouched. They go to the
//! engine worker as rows of the joint substance push coordinated by WO25,
//! with these numbers.

use fv_core::substance::*;
use fv_core::units::*;

pub const FLESH_NAME: &str = "flesh";
pub const FOOD_NAME: &str = "food";

const fn f(v: u64) -> Fraction { Fraction(v * (1 << 32) / 1000) }

/// Soft tissue of a carcass, by dry mass. A mammal's body is ~60–65 %
/// water, ~16–18 % protein, ~12–20 % fat, ~5–6 % mineral (decomposition
/// note §4); with bone folded in (WO26), its dry matter is ~70 % protein
/// and fat, the rest mineral and char-forming. Dry matter ~300 g in a full
/// litre, the water (≈ 700 g) in its pores, so little gas room: a carcass
/// goes short of O₂ inside, as real ones do.
///
/// Labelled gap: its volatile part is given the engine's organic heating
/// value (15.6 MJ/kg) so burning and rot share fv-core's one stoichiometry;
/// real lean tissue is ~23 MJ/kg dry and fat ~39.
pub fn flesh() -> Substance {
    Substance {
        name: FLESH_NAME, full_mass: per_cell(grams(300)), porosity: f(720), permeable: false, surface_per_volume: 60,
        composition: [880, 60, 60], typical_moisture: 2_300, specific_heat: j_per_kg_k(2_000), conductivity: 450,
        volatile_chemical: kj_per_kg(15_600),
        optics: Optics { albedo: [f(350), f(450), f(220), f(200)], emissivity: f(950), ionising_cm2_per_g: 60 },
        strength: Strength { tensile_kpa: 200, compressive_kpa: 100, stiffness_mpa: 1 },
        nuclear: kj_per_kg(0), decay_per_tick: 0, penetrating: Fraction::ZERO, colour: [150, 62, 58],
    }
}

/// A store of bread or cooked grain: dry matter ~250 g a litre (a loaf is
/// ~0.25 g/mL), mostly starch; moisture set per scene (fresh bread ~600 ‰
/// of dry mass, dry grain ~140 ‰). 15.6 MJ/kg is right for starch.
pub fn food() -> Substance {
    Substance {
        name: FOOD_NAME, full_mass: per_cell(grams(250)), porosity: f(800), permeable: false, surface_per_volume: 60,
        composition: [900, 80, 20], typical_moisture: 600, specific_heat: j_per_kg_k(1_600), conductivity: 200,
        volatile_chemical: kj_per_kg(15_600),
        optics: Optics { albedo: [f(500), f(650), f(520), f(330)], emissivity: f(900), ionising_cm2_per_g: 60 },
        strength: Strength { tensile_kpa: 50, compressive_kpa: 50, stiffness_mpa: 1 },
        nuclear: kj_per_kg(0), decay_per_tick: 0, penetrating: Fraction::ZERO, colour: [214, 178, 120],
    }
}

/// Appends any of rot's local substances the table lacks; returns
/// (flesh id, food id).
pub fn add_local(subs: &mut Vec<Substance>) -> (u8, u8) {
    let id = |subs: &mut Vec<Substance>, s: Substance| -> u8 {
        if let Some(i) = subs.iter().position(|x| x.name == s.name) { return i as u8 }
        subs.push(s);
        assert!(subs.len() <= 256, "substance ids are a byte");
        (subs.len() - 1) as u8
    };
    (id(subs, flesh()), id(subs, food()))
}

/// [`add_local`] for a world: a generated one's generator keeps its own
/// copy of the table (it works out the air round a cell from it), so both
/// get them.
pub fn add_to_world(w: &mut fv_core::world::World) -> (u8, u8) {
    let ids = add_local(&mut w.subs);
    if let Some(g) = w.gen.as_mut() { g.gen.subs = w.subs.clone() }
    ids
}

pub fn is_flesh(subs: &[Substance], id: u8) -> bool { subs.get(id as usize).map_or(false, |s| s.name == FLESH_NAME) }
pub fn is_food(subs: &[Substance], id: u8) -> bool { subs.get(id as usize).map_or(false, |s| s.name == FOOD_NAME) }
