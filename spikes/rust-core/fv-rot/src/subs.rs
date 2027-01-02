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
pub const REMAINS_NAME: &str = "remains";
pub const BONE_NAME: &str = "bone";
pub const FAT_NAME: &str = "fat";
pub const OLD_FAT_NAME: &str = "old fat";
/// Water in fresh body fat, g a kg dry (13 % of the tissue; adipose tissue
/// holds about 10 to 30 %).
pub const FAT_WATER: i64 = 150;

const fn f(v: u64) -> Fraction { Fraction(v * (1 << 32) / 1000) }

/// Skin and hide. Intact skin lets through 0.3 of what a bare wet surface
/// gives off.
///
/// Water moves through drying meat at 0.144 × 10⁻¹⁰ m²/s at 20 °C: pork loin
/// in air at 50 % humidity gave 0.08 to 0.26 × 10⁻¹⁰ m²/s from 10 to 30 °C
/// (Palmia, Pecoraro & Ferri 1993).
///
/// The outside layer that seals as a carcass dries, 1 mm once dried right out,
/// is fitted to the Du Toit gate [U]. At 1 a body stalled for 80 days stays
/// stalled and 10 mm of rain sets it going again, as Du Toit et al. 2024 saw.
/// A pig's skin is about 2 mm, but at 2 the dry one goes on losing (0.7
/// points in 12 days), and at 3 bodies kept from insects no longer turn to
/// leather.
const FLESH_HIDE: Hide = Hide { whole_skin: 300, through_20: 14_400, crust_um: 1_000, fresh: 2_300, wettable: 1_000, char_part: 60, soft_part: 785 };
/// Fat itself takes up no water: adipose tissue's is in its cells and
/// fibres, ~1/20 of its dry mass, which are as wet as flesh.
const FAT_HIDE: Hide = Hide { wettable: 50, char_part: 10, soft_part: 0, ..FLESH_HIDE };

/// A carcass, by dry mass. A mammal's body is ~60–65 % water, ~16–18 %
/// protein, ~12–20 % fat, ~5–6 % mineral (decomposition note §4), with its
/// bone folded in (WO26). Dry matter ~300 g in a full litre, the water
/// (≈ 700 g) in its pores, so little gas room: a carcass goes short of O₂
/// inside, as real ones do.
///
/// Soft tissue rots away and bone stays: the char and mineral parts, set so
/// what's left weighs ~7.5 % of the fresh body. That is bone itself, 5.5 kg
/// of a 73 kg man (ICRP Publication 89's reference value); his whole
/// skeleton, 10.5 kg, counts the marrow and gristle, which rot.
///
/// Labelled gap: its volatile part is given the engine's organic heating
/// value (15.6 MJ/kg) so burning and rot share fv-core's one stoichiometry;
/// real lean tissue is ~23 MJ/kg dry and fat ~39.
pub fn flesh() -> Substance {
    Substance {
        name: FLESH_NAME, full_mass: per_cell(grams(300)), porosity: f(720), permeable: false, surface_per_volume: 60,
        composition: [785, 60, 155], typical_moisture: 2_300, specific_heat: j_per_kg_k(2_000), conductivity: 450,
        volatile_chemical: kj_per_kg(15_600), vapour_burn: [0, 0],
        optics: Optics { albedo: [f(350), f(450), f(220), f(200)], emissivity: f(950), ionising_cm2_per_g: 60 },
        strength: Strength { tensile_kpa: 200, compressive_kpa: 100, stiffness_mpa: 1 },
        nuclear: kj_per_kg(0), decay_per_tick: 0, penetrating: Fraction::ZERO, colour: [150, 62, 58],
        stomata: Stomata::NONE, hide: FLESH_HIDE,
    }
}

/// Flesh once it has dried to leather or mostly rotted away: dark brown,
/// nearly black. [`flesh`] in mass, heat, water and heating value, so a cell
/// turns into it (`Rot`) with none of those changing, and settles onto it.
///
/// Its `composition` isn't what a cell of it holds (rot has left each with
/// its own share): it is what drawing and strength are measured from. Soft
/// tissue gone to rot must not be drawn as burnt (`view` can't tell the two
/// apart), so it counts as charred only once there is less of it than rot
/// leaves in any remains. The strengths are set so that a cell a quarter
/// left holds as much as flesh or as remains (`tests/spoilage.rs`).
pub fn remains() -> Substance {
    Substance { name: REMAINS_NAME, colour: [62, 44, 34], composition: [450, 550, 0],
        strength: Strength { tensile_kpa: 117, compressive_kpa: 58, stiffness_mpa: 1 },
        optics: Optics { albedo: [f(80), f(250), f(60), f(45)], ..flesh().optics }, ..flesh() }
}

/// What's left when the soft tissue has gone: bone, pale. Flesh in mass,
/// heat and water as [`remains`] is (labelled gap: at 10 cm a cell of
/// scattered bone is mostly air, so it is weak, and it is drawn as a whole
/// cell). With no soft tissue in its `composition` it is never drawn
/// charred, and what little is left on it hardly burns.
pub fn bone() -> Substance {
    Substance { name: BONE_NAME, colour: [214, 203, 178], composition: [0, 500, 500],
        strength: Strength { tensile_kpa: 40, compressive_kpa: 20, stiffness_mpa: 1 },
        optics: Optics { albedo: [f(620), f(600), f(560), f(420)], ..flesh().optics }, ..flesh() }
}

/// A store of bread or cooked grain: dry matter ~250 g a litre (a loaf is
/// ~0.25 g/mL), mostly starch; moisture set per scene (fresh bread ~600 ‰
/// of dry mass, dry grain ~140 ‰). 15.6 MJ/kg is right for starch.
pub fn food() -> Substance {
    Substance {
        name: FOOD_NAME, full_mass: per_cell(grams(250)), porosity: f(800), permeable: false, surface_per_volume: 60,
        composition: [900, 80, 20], typical_moisture: 600, specific_heat: j_per_kg_k(1_600), conductivity: 200,
        volatile_chemical: kj_per_kg(15_600), vapour_burn: [0, 0],
        optics: Optics { albedo: [f(500), f(650), f(520), f(330)], emissivity: f(900), ionising_cm2_per_g: 60 },
        strength: Strength { tensile_kpa: 50, compressive_kpa: 50, stiffness_mpa: 1 },
        nuclear: kj_per_kg(0), decay_per_tick: 0, penetrating: Fraction::ZERO, colour: [214, 178, 120],
        stomata: Stomata::NONE, hide: Hide::NONE,
    }
}

/// Body fat (adipose tissue), by dry mass. As its chief fat we take
/// tripalmitin, C₅₁H₉₈O₆ (807.3 g/mol):
///
///   C₅₁H₉₈O₆ + 72.5 O₂ → 51 CO₂ + 49 H₂O
///
/// so a gram burns with 2.873 g of O₂ to 2.780 g of CO₂ and 1.093 g of
/// water, and gives 39.15 kJ (heat of combustion 31 606 kJ/mol, water as
/// liquid: NIST Chemistry WebBook, C555442, from Freedman, Bagby et al.
/// 1989).
/// The one burnable gas holds 16 MJ/kg and takes 1.355 g of O₂, so
/// `vapour_burn` is what's left: 2.873 − 1.355 = 1.518 of O₂ taken, and
/// 2.780 − 2.355 × 0.753 = 1.007 of CO₂ given, as the fat turns to gas.
///
/// Adipose tissue is ~80 % fat, ~15 % water and ~3 % protein (Martin et
/// al. 1994, J Appl Physiol) at ~0.92 g/mL: ~800 g dry and ~120 g of water
/// a litre here. It burns in the air beside it (`chem::beside`).
///
/// Labelled gaps: fat doesn't melt, run or drip, and fat dripping into a
/// flame doesn't flare; with no oxygen beside it, it gives off no vapour.
pub fn fat() -> Substance {
    Substance {
        name: FAT_NAME, full_mass: per_cell(grams(800)), porosity: f(180), permeable: false, surface_per_volume: 60,
        composition: [980, 10, 10], typical_moisture: FAT_WATER, specific_heat: j_per_kg_k(2_000), conductivity: 200,
        volatile_chemical: kj_per_kg(39_150), vapour_burn: [1_518, 1_007],
        stomata: Stomata::NONE, hide: FAT_HIDE,
        optics: Optics { albedo: [f(600), f(750), f(550), f(250)], emissivity: f(950), ionising_cm2_per_g: 60 },
        strength: Strength { tensile_kpa: 50, compressive_kpa: 50, stiffness_mpa: 1 },
        nuclear: kj_per_kg(0), decay_per_tick: 0, penetrating: Fraction::ZERO, colour: [226, 204, 148],
    }
}

/// Fat once most of it has rotted: dark, greasy brown. [`fat`] in mass, heat,
/// water and burning, so a cell turns into it with none of those changing.
/// (It can't become [`remains`]: a gram of that holds less than half the
/// energy.) Its `composition` is for drawing only, as `remains`' is. Fat
/// has no bone in it, so it never turns pale.
pub fn old_fat() -> Substance {
    Substance { name: OLD_FAT_NAME, colour: [92, 70, 40], composition: [450, 550, 0],
        optics: Optics { albedo: [f(140), f(450), f(110), f(60)], ..fat().optics }, ..fat() }
}

/// Rot's local substances, in the order [`add_local`] appends them.
pub fn local() -> [Substance; 6] { [flesh(), food(), remains(), bone(), fat(), old_fat()] }

/// Appends any of rot's local substances the table lacks (flesh, food,
/// remains, bone, fat and old fat, in that order); returns (flesh id, food id).
/// [`id_of`] finds the others.
pub fn add_local(subs: &mut Vec<Substance>) -> (u8, u8) {
    let id = |subs: &mut Vec<Substance>, s: Substance| -> u8 {
        if let Some(i) = subs.iter().position(|x| x.name == s.name) { return i as u8 }
        subs.push(s);
        assert!(subs.len() <= 256, "substance ids are a byte");
        (subs.len() - 1) as u8
    };
    let [flesh, food, ..] = local().map(|s| id(subs, s));
    (flesh, food)
}

/// [`add_local`] for a world: a generated one's generator keeps its own
/// copy of the table (it works out the air round a cell from it), so both
/// get them.
pub fn add_to_world(w: &mut fv_core::world::World) -> (u8, u8) {
    let ids = add_local(&mut w.subs);
    if let Some(g) = w.gen.as_mut() { g.gen.subs = w.subs.clone() }
    ids
}

/// A carcass's cell, however far gone: flesh, [`remains`] or [`bone`].
pub fn is_flesh(subs: &[Substance], id: u8) -> bool { subs.get(id as usize).map_or(false, |s| matches!(s.name, FLESH_NAME | REMAINS_NAME | BONE_NAME)) }
/// [`remains`], [`bone`] or [`old_fat`].
pub fn is_old(subs: &[Substance], id: u8) -> bool { subs.get(id as usize).map_or(false, |s| matches!(s.name, REMAINS_NAME | BONE_NAME | OLD_FAT_NAME)) }
pub fn is_bone(subs: &[Substance], id: u8) -> bool { subs.get(id as usize).map_or(false, |s| s.name == BONE_NAME) }
/// The id of one of rot's substances by name, once [`add_local`] has run.
pub fn id_of(subs: &[Substance], name: &str) -> Option<u8> { subs.iter().position(|s| s.name == name).map(|i| i as u8) }
pub fn is_food(subs: &[Substance], id: u8) -> bool { subs.get(id as usize).map_or(false, |s| s.name == FOOD_NAME) }
/// [`fat`] or [`old_fat`].
pub fn is_fat(subs: &[Substance], id: u8) -> bool { subs.get(id as usize).map_or(false, |s| matches!(s.name, FAT_NAME | OLD_FAT_NAME)) }
/// Fat's id, once [`add_local`] has run.
pub fn fat_id(subs: &[Substance]) -> Option<u8> { subs.iter().position(|s| s.name == FAT_NAME).map(|i| i as u8) }
/// A body's tissue: flesh or fat. Both rot as a carcass does.
pub fn is_tissue(subs: &[Substance], id: u8) -> bool { is_flesh(subs, id) || is_fat(subs, id) }
