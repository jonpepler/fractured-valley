//! A body dies: it leaves the list, and its matter is written into the
//! world as flesh that WO22's rot (fv-rot) decomposes (WO24).
//!
//! ## The flesh
//!
//! fv-rot's carcass tissue is its local substance `flesh`
//! (`fv_rot::subs::flesh`: 300 g of dry matter in a full litre, by dry mass
//! 785 ‰ volatile, 60 ‰ char, 155 ‰ mineral, 15.6 MJ/kg on the volatile
//! part), appended to a scene's own `World.subs` by
//! `fv_rot::subs::add_local` and recognised **by name** ([`FLESH_NAME`]),
//! never by id. Every carcass fv-rot's tests, examples and the showcase
//! place is `Cell::solid_of(flesh, 1000, 2_300, t, subs)`: a full cell, its
//! water 2 300 ‰ of its dry mass. [`Bodies::die`] writes exactly that, and
//! one part cell of the same form for the remainder (to the µg: its dry
//! mass ⌊wet × 1000 / 3300⌋, split 785/60/155 with the rounding in the
//! mineral, the rest water). fv-body doesn't depend on fv-rot: a world
//! without `flesh` in its table can't take a carcass, and the death is
//! refused ([`Refused::NoFlesh`]).
//!
//! Its fat (what its store holds, `breath`) becomes fv-rot's `fat`
//! ([`FAT_NAME`]): cells of pure fat with fat tissue's water, 150 ‰, which
//! comes out of the lean tissue's (a body's fat-free mass counts it). They
//! lie inside the trunk with flesh over them, as far as there is flesh to
//! ([`fatty`]), and each has the coat over it, so no pale fat shows on a
//! whole body. Its real place, under the skin all over and round the gut,
//! is finer than a cell. A body with less than an 80th of a cell of fat (10 g
//! at 10 cm: a small bird, the starved) has it mixed into its flesh
//! ([`mixed`]): as the volatile matter that holds the same energy, 2.5 g
//! for each gram, and so much less water. It rots and burns as flesh does.
//! It takes about 15 % more oxygen for its heat than fat would. A kind that
//! never has more than that ([`mixes`]: a tit) counts its fat so alive, too;
//! for the rest, what the drier flesh holds less of warmth (about 1 kJ a gram of
//! fat) is in the flesh as heat: 0.02 °C in a starved man, 0.1 °C in a lean hare.
//!
//! All else of the body becomes flesh. One eaten bit by bit is eaten as a carcass
//! after. What a hand holds is dropped as its own matter.
//!
//! What is in the stomach and mouth goes in too, with the food energy it
//! still has ([`gut_parts`]): as much of lean tissue's soft matter and char as holds that energy,
//! the water that was eaten with it, and the rest, not digestible, as mineral. It
//! shares the part cell if there is room, else it takes a cell or more of
//! its own.
//!
//! Its last breath goes first (`breath`), so its fat is what its store still
//! holds: a starved body is lean flesh and as light as it had become, and a
//! death never makes energy.
//!
//! Each cell's coat colour, for fv-rot's fur cover, is the figure's there
//! ([`Death::coats`]): an animal's fur or feathers all over; a person's
//! clothes, their hands and face skin and the back of their head hair. The
//! caller hands them to `Rot::set_coat` (fv-body holds no `Rot`).
//!
//! ## How it lies
//!
//! Where it came down, if it did (`collapse`): along its joints, at the
//! heights they lie at (what hung over an edge falls the rest of the way). Else as the
//! body it was, not as a heap ([`lying_parts`]): trunk, head and
//! limbs, each taking its share of the cells (a person's are Winter's
//! segment masses, `rest`; an animal's an estimate) in the columns along its
//! own line on the ground, as deep as it is thick. Every part has come down
//! to rest: each cell goes on the ground or on flesh already there, so a
//! body on a slope or a step lies along it.
//!
//! A person falls forward, its hips over where it stood, face down as
//! `pose` draws one that fell; one sitting or lying on its back goes, or
//! stays, back with its head behind it. A person who dies on a wall falls and
//! lies along the wall's foot. A four-footed animal lies on its side, its neck out ahead, the
//! fore legs together and the hind legs together, stretched out to the side
//! away from the camera
//! (a lone 3 cm leg is far less than a 10 cm cell of flesh); one that was
//! bedded or curled has them folded against it. A bird is one lump.
//!
//! What a part finds no room for (walls, a ledge, water, a piece, another
//! body, all of the space it takes up: [`space_of`]), and what the hands
//! held, goes as near the middle as it can: over an ellipse along the
//! heading, a layer at a time, that grows. Nothing goes
//! on a cell too light to bear it (under a fifth full, as `ground::solid`
//! has it). The ground is the first solid under the soles,
//! so a body that dies falling, climbing or carried comes to lie on the
//! ground below. Only resident cells of the fine grid take flesh (not a
//! coarse brick's: the levels refuse a `Put` there). The cells are planned
//! first: if they can't all be found nothing changes ([`Refused::NoRoom`]).
//!
//! ## The books (plan (a); WO22's and the lead's ruling, 23 Dec)
//!
//! A cell's chemical energy is its masses' alone (`Cell::chemical`: the
//! volatile part at the substance's heating value, the char at fv-core's);
//! there is no other register. The flesh is written at the body's own
//! temperature, [`BODY_T`], and nothing else is put into it.
//!
//! **The world** takes the matter in every cell written, as fv-core books a
//! player's `Put`: `Books::commands` its chemical energy and warmth,
//! `commands_mass` its mass. Flesh cells and dropped held matter alike. The
//! air that matter takes the place of, but for the fresh air in its pores,
//! goes to the air outside (`climate_gas`, `climate_thermal`). So
//! `energy_gap()` and `mass_gap()` stay zero, and no air is on the body.
//!
//! **The body** books out everything it holds: its last breath to the air
//! ([`Death::breath_q`]), then three lines (in
//! [`Death`]; the body itself is gone):
//!
//! - what it handed to the world: exactly the matter above
//!   ([`Death::handed_q`], [`Death::handed_mass`]). Its tissue's chemical
//!   energy and warmth ([`Body::tissue_q`]) and its gut's are counted alive
//!   as the flesh is counted dead, so they go over whole;
//! - **`die_fat`** ([`Death::die_fat_q`]), a named line: the food energy left
//!   in its store beyond what its fat holds in the world. Nothing, for any
//!   body: the line is worked out, not assumed, and tests/die.rs holds it to 0.
//! - **`die_unplaced`** ([`Death::die_unplaced_q`],
//!   [`Death::die_unplaced_mass`]), the small rest: the metabolic heat it
//!   hadn't yet given to the air, and its motion and fall as heat; no mass.
//!   Never hidden, never put into cells as heat.
//!
//! `last breath + handed + die_fat + die_unplaced` is everything the body held
//! (`Death::given`), so its books close exactly when it is removed. The
//! running totals of both named lines stay in the bodies' state, and its
//! saves ([`Bodies::died`]).
//!
//! Before booking out: gravity's work from where its weight was to where its
//! flesh lies (down a step or the rest of a fall, or up a bank) is booked on
//! the body, as heat, and its motion becomes heat. A held piece's chemical and
//! decay energy go with its matter, its warmth into the cell's solid; what
//! its energy holds beyond those is the body's heat.
//!
//! ## For rot
//!
//! fv-body holds no `Rot` and needs fv-rot only to test. The caller, after
//! `die`, for each cell of [`Death::flesh`] in order: **first**
//! `rot.adopt(&sim, at)`, **then** `rot.set_coat(at, coat)` (fv-rot clears
//! coats on cells it doesn't track at its next step), with the cell's own
//! from [`Death::coats`]. If rot runs inside the
//! tick (`Rot::install`), take its shared lock between ticks to do this.
//! The coat is the caller's to change (a roe's depends on the date);
//! [`Death::coat`] is the colour of most of the body (`pose::coat`).

use crate::body::*;
use crate::units::*;
use crate::{breath, eat, ground, heat_route, Bodies, Route};
use fv_core::cell::{Cell, CHAR, MINERAL, VOLATILE};
use fv_core::ledger::Totals;
use fv_core::sim::Sim;
use fv_core::substance::{Substance, CELL_VOLUME_ML, CHAR_CHEMICAL, CHAR_SPECIFIC_HEAT, FRESH_AIR, GASES, GAS_CHEMICAL, NONE, WATER_SPECIFIC_HEAT};
use fv_core::units::{j_per_kg_k, kj_per_kg, Energy, Mass, SpecificEnergy, SpecificHeat, Temperature};
use std::collections::BTreeSet;

/// fv-rot's carcass substance, by name (`fv_rot::subs::FLESH_NAME`).
pub const FLESH_NAME: &str = "flesh";
/// Its body fat (`fv_rot::subs::FAT_NAME`), and that's water, ‰ of its dry
/// mass (`fv_rot::subs::FAT_WATER`).
pub const FAT_NAME: &str = "fat";
pub const FAT_WATER: i64 = 150;
/// fv-rot's carcass cell: full, its water this ‰ of its dry mass.
pub const FLESH_MOISTURE: i64 = 2_300;
/// A dead body's tissue starts at a living core's 37 °C.
pub const BODY_T: Temperature = fv_core::units::celsius(37);
/// Flesh as fv-rot has it (`fv_rot::subs::flesh`; tests/die.rs holds the two
/// equal): its dry parts, ‰, their heating value and heat capacity. A living
/// body counts its tissue by these, in any world.
pub const FLESH_PARTS: [i64; 3] = [785, 60, 155];
pub const FLESH_CHEMICAL: SpecificEnergy = kj_per_kg(15_600);
pub const FLESH_HEAT: SpecificHeat = j_per_kg_k(2_000);

/// `wet` µg of flesh as its solid parts and water, µg (the rounding in the
/// mineral).
pub fn flesh_parts(wet: i64) -> ([i64; 3], i64) {
    let dry = (wet as i128 * 1000 / (1000 + FLESH_MOISTURE) as i128) as i64;
    let v = (dry as i128 * FLESH_PARTS[VOLATILE] as i128 / 1000) as i64;
    let c = (dry as i128 * FLESH_PARTS[CHAR] as i128 / 1000) as i64;
    ([v, c, dry - v - c], wet - dry)
}

/// The chemical energy of `wet` µg of lean tissue, µJ: 4.31 MJ/kg.
pub fn tissue_chemical_uj(wet: i64) -> i64 {
    let ([v, c, _], _) = flesh_parts(wet);
    (Mass(v) * FLESH_CHEMICAL).0 + (Mass(c) * CHAR_CHEMICAL).0
}

/// The least fat that lies in cells of its own, µg: an 80th of a full cell of
/// it (800 g dry a litre).
pub const FAT_LEAST: i64 = 10 * (CELL / 1_000) * (CELL / 1_000) * (CELL / 1_000);
/// Whether this kind of body has too little fat for that at its usual mass:
/// it is part of its flesh always (module docs), as long as its `lean` tissue
/// has the water to make way for `fat` ([`fits`]).
pub fn mixes(b: &Build, lean: i64, fat: i64, thirst: i64) -> bool { b.fat < FAT_LEAST && fits(lean, fat, thirst) }
/// Whether `fat` µg of fat can be mixed into `lean` µg of tissue: 1.51 g of
/// its water makes way for each gram ([`mixed`]), so up to 31 % of a body.
/// Fatter, its fat lies in cells of its own.
fn fits(lean: i64, fat: i64, thirst: i64) -> bool { mixed(lean, fat).1 >= thirst }

/// The water in a body's tissue once it is short of `thirst`, µg: less than
/// none, if it can't be that short. Tissue its fat is mixed into has less, so
/// one of a kind that mixes ([`mixes`]) at `now`'s thirst stays so: its warmth
/// never jumps as it dries.
pub(crate) fn water_left(b: &Build, lean: i64, fat: i64, thirst: i64, now: i64) -> i64 {
    (if mixes(b, lean, fat, now) { mixed(lean, fat).1 } else { flesh_parts(lean).1 }) - thirst
}

/// `lean` µg of tissue with `fat` µg of fat mixed into it: solid parts and
/// water, µg. The fat is the volatile matter that holds its energy (to a µg of
/// that), and so much less water.
fn mixed(lean: i64, fat: i64) -> ([i64; 3], i64) {
    let ([v, c, m], w) = flesh_parts(lean);
    let f = (fat as i128 * FAT_UJ_PER_UG as i128 / FLESH_CHEMICAL.0 as i128) as i64;
    ([v + f, c, m], w - (f - fat))
}

/// The warmth of a body's `lean` µg of tissue and `fat` µg of fat at
/// [`BODY_T`], µJ, from absolute zero as fv-core counts it: as it lies dead.
/// (Fat's heat capacity is flesh's dry matter's.) `thirst`: what its lean
/// tissue is short of water.
pub fn tissue_warmth_uj(b: &Build, lean: i64, fat: i64, thirst: i64) -> i64 { body_warmth_uj(b, lean, fat, thirst, 0, 0) }

/// [`tissue_warmth_uj`] and that of `water` and `urea` µg in its bladder, rounded
/// once: water that goes from the one to the other changes nothing.
pub fn body_warmth_uj(b: &Build, lean: i64, fat: i64, thirst: i64, water: i64, urea: i64) -> i64 {
    let (s, w) = if mixes(b, lean, fat, thirst) { mixed(lean, fat) } else { let ([v, c, m], w) = flesh_parts(lean); ([v + fat, c, m], w) };
    warmth_uj([s[0], s[1], s[2] + urea], w - thirst + water, FLESH_HEAT)
}

/// The warmth at [`BODY_T`] of matter with these parts, µJ.
pub fn warmth_uj(solid: [i64; 3], water: i64, heat: SpecificHeat) -> i64 {
    let c = (Mass(solid[VOLATILE]) + Mass(solid[MINERAL])) * heat + Mass(solid[CHAR]) * CHAR_SPECIFIC_HEAT + Mass(water) * WATER_SPECIFIC_HEAT;
    (c * BODY_T).0
}

/// What `mass` µg of gut contents with `uj` µJ of food energy left and
/// `water` µg of the water they were eaten with becomes: solid parts and
/// water, µg. What holds the energy, soft matter and char as they lie in lean tissue
/// ([`FLESH_PARTS`]; more char for what is richer than that), the water, and mineral for the
/// rest, which can't be digested (there is no waste to carry it off yet).
///
/// Soft matter without the char that goes with it is fat to the engine and to rot
/// (`fv_core::hide::fat_in`), and food isn't. So meat goes in as the meat it was; that
/// plant food goes in as it too is [approx].
pub fn gut_parts(mass: i64, uj: i64, water: i64) -> ([i64; 3], i64) {
    let (hv, hc) = (FLESH_CHEMICAL.0 as i128, CHAR_CHEMICAL.0 as i128);
    let (pv, pc) = (FLESH_PARTS[VOLATILE] as i128, FLESH_PARTS[CHAR] as i128);
    let (uj, all) = (uj.max(0) as i128, mass as i128);
    let (v, c) = if uj * (pv + pc) <= all * (pv * hv + pc * hc) {
        let v = uj * pv / (pv * hv + pc * hc);
        (v as i64, ((uj - v * hv) / hc) as i64)
    } else {
        let c = (((uj - all * hv) / (hc - hv)) as i64).min(mass);
        (mass - c, c)
    };
    let rest = mass - v - c;
    let water = water.clamp(0, rest);
    ([v, c, rest - water], water)
}

/// Why a death was refused (nothing changed).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// No body with that id.
    NoBody,
    /// The world's table has no `flesh` or no `fat` (call `fv_rot::subs::add_local`).
    NoFlesh,
    /// Not enough air cells resting on support around the body.
    NoRoom,
}

/// How a dead body lies ([`lying_parts`]).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum How {
    /// A person who fell forward, or lying on their back.
    FaceDown,
    OnBack,
    /// A four-footed animal on its side, legs out to one side
    /// ([`Lies::left`]), its neck ahead; the same with its legs folded; or
    /// curled, nose to tail.
    Stretched,
    Folded,
    Curled,
    /// A bird: one lump.
    Bird,
}

/// Where and how a dead body lies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lies {
    /// The soles' point it died over, µm: the middle of an animal's trunk,
    /// a fallen person's hips. At the ground's top there.
    pub pos: [i64; 3],
    /// The heading it lies along (scaled to 1000).
    pub facing: [i64; 2],
    pub how: How,
    /// Whether an animal's legs are to the left of its heading.
    pub left: bool,
    /// Whose body: its size and kind.
    pub build: Build,
    /// How much of it lies as [`lying_parts`] has it, ‰ of its cells: the
    /// rest found no room there and went as near as it could.
    pub laid: i64,
}

/// Whether a four-footed animal's legs go to its left. Either is as likely;
/// one that falls from standing has them on the side away from the camera
/// (which looks from +x +y), a choice made for the look only: toward it, the
/// picture of a dead animal reads as one standing (WO30, 23 Dec). One that
/// was bedded or curled has them where it lay on them.
fn legs_left(b: &Body) -> bool { how(b) != How::Stretched || b.facing[0] < b.facing[1] }

fn how(b: &Body) -> How {
    use crate::wild::Posture;
    match (&b.build.plan, &b.mode) {
        (Plan::Biped, Mode::Rest(r)) if matches!(r.posture, Posture::Sit | Posture::Lie) => How::OnBack,
        (Plan::Biped, _) => How::FaceDown,
        (Plan::Bird(_), _) => How::Bird,
        (_, Mode::Posture(p)) if p.posture == Posture::Curled => How::Curled,
        (_, Mode::Posture(p)) if matches!(p.posture, Posture::Bedded | Posture::Crouch) => How::Folded,
        _ => How::Stretched,
    }
}

/// What came of a death.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Death {
    pub id: u64,
    /// The cells written as flesh and as fat, in the order written. For fv-rot: `rot.adopt(&sim, at)` on each, then
    /// `rot.set_coat(at, coat)`.
    pub flesh: Vec<[i64; 3]>,
    /// The coat colour (sRGB) its figure was drawn in (`pose::coat`): a
    /// person's clothes, a quadruped's fur, a bird's feathers. fv-body
    /// holds no rot state, so the caller passes it to fv-rot for each
    /// flesh cell after adopting it (`coats` has each cell's; WO28's fur
    /// cover; fv-rot clears coats on cells it doesn't track).
    pub coat: [u8; 3],
    /// Each flesh cell's own coat, in the order of `flesh`: `coat`, but for
    /// a person's skin and hair (module docs).
    pub coats: Vec<[u8; 3]>,
    /// The cells the hands' matter was dropped into.
    pub dropped: Vec<[i64; 3]>,
    /// Where and how it lies, for a picture of it to be drawn there while it
    /// is fresh (WO30).
    pub lies: Option<Lies>,
    /// What became flesh, µg: frame, stomach and mouth (not what it held).
    pub mass: i64,
    /// µg of the held matter dropped.
    pub held_mass: i64,
    /// Everything the body held, all of it given out, q: `breath_q + handed_q
    /// + die_fat_q + die_unplaced_q`.
    pub given: i128,
    /// Its last breath (`breath`), up to a second's: what it gave the air,
    /// less the oxygen it took, q and µg. (`mass` is without it.)
    pub breath_q: i128,
    pub breath_mass: i64,
    /// What the world's books took (`commands`, `commands_mass`): the
    /// change in every cell written, µJ and µg.
    pub world_uj: i128,
    pub world_mass: i128,
    /// Of `world_uj`: the flesh's chemical energy (fv-core's count).
    pub chemical_uj: i128,
    /// The body's ledger at death (module docs): what it handed to the
    /// world (the world's change, q and µg), and the named rests.
    pub handed_q: i128,
    pub handed_mass: i64,
    pub die_fat_q: i128,
    pub die_unplaced_q: i128,
    pub die_unplaced_mass: i64,
}

/// A body's size lying down, µm: length along its heading, width across,
/// thickness. A person 1.7 × 0.4 × 0.2 m; a quadruped head and body (twice
/// hip to shoulder) by its feet's spread with a margin, a third of its hip
/// height thick; a bird its length by a third of it.
pub fn lying_size(b: &Build) -> [i64; 3] {
    match b.plan {
        Plan::Biped => [b.height, b.sized(400_000), b.sized(200_000)],
        Plan::Quadruped(q) => [2 * q.body, 4 * q.half_width, b.leg / 3],
        Plan::Bird(w) => [w.length, w.length / 3, w.length / 3],
    }
}

/// One part of a dead body on the ground: along the line `a` to `b` (µm
/// ahead of the soles' point and to its left), `thick` µm deep, `share` ‰
/// of the flesh.
#[derive(Copy, Clone, Debug)]
pub struct Part {
    pub a: [i64; 2],
    pub b: [i64; 2],
    pub thick: i64,
    pub share: i64,
    pub wears: Wears,
    /// The heights it lies at, at `a` and `b`, µm, if it came down there
    /// (`collapse`); else it goes on the body's ground.
    pub low: Option<[i64; 2]>,
}

/// What a part has on.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Wears {
    /// The body's coat: fur, feathers, clothes.
    Coat,
    /// A sleeve, and a bare hand at the `b` end (the last quarter: hand 0.11
    /// of the height, arm 0.44, Winter's segment lengths).
    Sleeve,
    /// A head lying face down: hair on top, skin below.
    FaceDown,
    /// A head on its back: a face, hair at the crown (the last quarter).
    FaceUp,
}

/// How a dead body lies (module docs), biggest part first; the shares sum
/// to 1000.
pub fn lying_parts(b: &Body) -> Vec<Part> {
    use crate::wild::Posture;
    let h = b.build.height;
    match b.build.plan {
        // Where its joints came to rest (`collapse`).
        Plan::Biped if matches!(b.mode, Mode::Collapse(_)) => {
            use crate::collapse::{self, beside, ANKLE, CHEST, HEAD, HIP, KNEE};
            let Mode::Collapse(c) = &b.mode else { unreachable!() };
            let at = c.at.map(|p| beside(b, p));
            // Between two joints, a part to each side, `from` to `to` ‰ along.
            let part = |i: usize, j: usize, [from, to]: [i64; 2], side: i64, thick: i64, share: i64, wears: Wears| {
                let on = |t: i64| [at[i][0] + (at[j][0] - at[i][0]) * t / 1000, at[i][1] + (at[j][1] - at[i][1]) * t / 1000 + side * h / 1000];
                let low = collapse::lowest(b, c, [i, j]);
                let low = [from, to].map(|t| low[0] + (low[1] - low[0]) * t.clamp(0, 1000) / 1000);
                Part { a: on(from), b: on(to), thick: thick * h / 1000, share, wears, low: Some(low) }
            };
            vec![
                part(HIP, CHEST, [60, 940], 0, 120, 497, Wears::Coat),
                part(HIP, KNEE, [80, 1000], 60, 90, 100, Wears::Coat), part(HIP, KNEE, [80, 1000], -60, 90, 100, Wears::Coat),
                part(CHEST, HEAD, [300, 1350], 0, 110, 81, Wears::FaceDown),
                part(KNEE, ANKLE, [120, 1050], 60, 60, 61, Wears::Coat), part(KNEE, ANKLE, [120, 1050], -60, 60, 61, Wears::Coat),
                part(CHEST, HIP, [60, 1220], 130, 50, 50, Wears::Sleeve), part(CHEST, HIP, [60, 1220], -130, 50, 50, Wears::Sleeve),
            ]
        }
        Plan::Biped => {
            // ‰ of its height from the hips; + is toward the head.
            let back = how(b) == How::OnBack;
            // On its back its hips are where it sat (`rest`: 15 cm behind).
            let (dir, hips) = if back { (-1, b.build.scaled(-150_000)) } else { (1, 0) };
            let part = |from: i64, to: i64, side: i64, thick: i64, share: i64, wears: Wears| Part {
                a: [hips + dir * from * h / 1000, side * h / 1000], b: [hips + dir * to * h / 1000, side * h / 1000], thick: thick * h / 1000, share, wears, low: None,
            };
            // Winter's segment masses (`rest`), the two sides alike.
            vec![
                part(20, 270, 0, 120, 497, Wears::Coat),
                part(-20, -245, 60, 90, 100, Wears::Coat), part(-20, -245, -60, 90, 100, Wears::Coat),
                part(320, 450, 0, 110, 81, if back { Wears::FaceUp } else { Wears::FaceDown }),
                part(-275, -500, 60, 60, 61, Wears::Coat), part(-275, -500, -60, 60, 61, Wears::Coat),
                part(270, -80, 130, 50, 50, Wears::Sleeve), part(270, -80, -130, 50, 50, Wears::Sleeve),
            ]
        }
        Plan::Quadruped(q) => {
            let (hip, chest) = (-q.body / 2, q.body / 2);
            let neck = (h - b.build.leg).max(q.body / 4);
            let (leg, deep) = (b.build.leg, 3 * q.half_width);
            let part = |a: [i64; 2], b: [i64; 2], thick: i64, share: i64| Part { a, b, thick, share, wears: Wears::Coat, low: None };
            // Shares [U]: a roe's legs with their muscle about a quarter.
            let trunk = part([hip, 0], [chest, 0], deep, 620);
            let folded = match &b.mode { Mode::Posture(p) => Some(p.posture), _ => None };
            match folded {
                // Nose round to the tail, the legs in the ring.
                Some(Posture::Curled) => vec![trunk, part([hip, deep / 2], [0, deep / 2], deep / 2, 140), part([chest + deep / 2, deep / 2], [0, 3 * deep / 2], deep / 2, 130), part([chest, deep / 2], [0, deep / 2], deep / 2, 110)],
                Some(Posture::Bedded | Posture::Crouch) => vec![trunk, part([hip, deep / 2], [0, deep / 2], deep / 2, 140), part([chest, 0], [chest + neck, 0], deep / 2, 130), part([chest, deep / 2], [0, deep / 2], deep / 2, 110)],
                _ => {
                    let s = if legs_left(b) { 1 } else { -1 };
                    vec![
                        trunk,
                        part([hip, s * deep / 2], [hip - leg / 4, s * (deep / 2 + leg)], deep / 3, 140),
                        part([chest, 0], [chest + neck, -s * neck / 4], deep / 2, 130),
                        part([chest, s * deep / 2], [chest + leg / 4, s * (deep / 2 + leg)], deep / 3, 110),
                    ]
                }
            }
        }
        Plan::Bird(w) => vec![Part { a: [-w.length / 2, 0], b: [w.length / 2, 0], thick: w.length / 3, share: 1000, wears: Wears::Coat, low: None }],
    }
}

/// How many of `n` cells each part gets: its share, whole cells, the odd
/// ones to the largest remainders (the bigger part first).
fn quotas(parts: &[Part], n: i64) -> Vec<i64> {
    let mut q: Vec<i64> = parts.iter().map(|p| n * p.share / 1000).collect();
    let mut by: Vec<usize> = (0..parts.len()).collect();
    by.sort_by_key(|&k| (-(n * parts[k].share % 1000), k));
    let odd = n - q.iter().sum::<i64>();
    for &k in by.iter().take(odd as usize) { q[k] += 1 }
    q
}

/// The cells a living body takes up, for laying flesh clear of it: those
/// whose centre is within half a cell of a box along its heading, on its
/// soles' point. A person standing (or on a wall) 0.4 m each way and its
/// height; sitting, kneeling or lying, the stretch of the posture (`rest`)
/// or, fallen, its length each way; a quadruped or a bird its
/// [`lying_size`] and its height. With the cells its feet are in.
pub fn space_of(b: &Body) -> BTreeSet<[i64; 3]> {
    let size = lying_size(&b.build);
    let h = b.build.height;
    let (from, to, high) = match &b.mode {
        // (A four-footed animal's head is out ahead of its shoulders.)
        _ if matches!(b.build.plan, Plan::Quadruped(_)) => (-size[0] / 2, (size[0] / 2).max(size[0] / 4 + h - b.build.leg), h),
        _ if b.build.plan != Plan::Biped => (-size[0] / 2, size[0] / 2, h),
        Mode::Lie { .. } | Mode::Collapse(_) => (-h, h, h),
        Mode::Rest(r) => match r.posture.reach() {
            Some((a, z)) => (b.build.scaled(a).min(-200_000), b.build.scaled(z).max(200_000), h),
            None => (-200_000, 200_000, h),
        },
        _ => (-200_000, 200_000, h),
    };
    let (half, wide) = (CELL / 2, size[1] / 2);
    let (fx, fy) = (b.facing[0] as i128, b.facing[1] as i128);
    let r = cells_ceil(from.abs().max(to.abs()).max(wide)) + 1;
    let c = cell_of(b.pos);
    let mut out = BTreeSet::new();
    for dy in -r..=r { for dx in -r..=r {
        let x = ((c[0] + dx) * CELL + half - b.pos[0]) as i128;
        let y = ((c[1] + dy) * CELL + half - b.pos[1]) as i128;
        let along = ((x * fx + y * fy) / 1000) as i64;
        let across = ((y * fx - x * fy) / 1000) as i64;
        if along < from - half || along > to + half || across.abs() > wide + half { continue }
        for z in c[2]..c[2] + cells_ceil(high) { out.insert([c[0] + dx, c[1] + dy, z]); }
    } }
    for p in b.plants() { out.insert([p.cell[0], p.cell[1], p.cell[2] + 1]); }
    out
}

/// The wet mass of one full flesh cell, µg.
pub fn full_flesh_mass(id: u8, subs: &[Substance]) -> i64 {
    let c = Cell::solid_of(id, 1000, FLESH_MOISTURE, BODY_T, subs);
    c.solid_mass().0 + c.water.0
}

/// A flesh cell of these parts at `t`, its pores fresh air: for the parts of
/// a full cell ([`flesh_parts`] of [`full_flesh_mass`]), fv-rot's.
pub fn flesh_cell(id: u8, solid: [i64; 3], water: i64, t: Temperature, subs: &[Substance]) -> Cell {
    let mut c = Cell { substance: id, solid: solid.map(Mass), water: Mass(water), ..Cell::default() };
    let full = Cell::solid_of(id, 1000, FLESH_MOISTURE, t, subs);
    if (c.solid, c.water) == (full.solid, full.water) { return full }
    let vol = c.gas_volume_ml(subs);
    for k in 0..GASES { c.gas[k] = Mass(FRESH_AIR[k].0 * vol / CELL_VOLUME_ML) }
    c.nuclear = c.solid_mass() * subs[id as usize].nuclear;
    c.set_temperature(t, subs);
    c
}

/// The cells of `fat` µg of fat, parts and water each, evenly full.
fn fatty(id: u8, fat: i64, subs: &[Substance]) -> Vec<([i64; 3], i64)> {
    let full = subs[id as usize].full_mass.0;
    let n = (fat + full - 1) / full;
    (0..n).map(|k| { let f = fat / n + (k < fat % n) as i64; ([f, 0, 0], f * FAT_WATER / 1000) }).collect()
}

/// The cells the rest of a body makes, parts and water each: full cells of
/// flesh, then what's left with the gut's contents, in one cell or as many as
/// they fill, evenly.
fn carcass(id: u8, (solid, water): ([i64; 3], i64), gut: ([i64; 3], i64), subs: &[Substance]) -> Vec<([i64; 3], i64)> {
    let cell = Cell::solid_of(id, 1000, FLESH_MOISTURE, BODY_T, subs);
    let dry = cell.solid_mass().0;
    let all_dry = solid.iter().sum::<i64>();
    let full = all_dry / dry;
    // (A fat body's flesh is a little drier: the fat has its water.)
    let share = |m: i64| (m as i128 * dry as i128 / all_dry.max(1) as i128) as i64;
    let each = share(water);
    // (fv-rot's own cell, but for fat mixed in, evenly.)
    let own = (all_dry as i128 * FLESH_PARTS[VOLATILE] as i128 / 1000) as i64 == solid[VOLATILE];
    let parts = if own { cell.solid.map(|m| m.0) } else { solid.map(share) };
    let mut v = Vec::new();
    let mut fill = |s: [i64; 3], w: i64| {
        let n = ((s.iter().sum::<i64>() + dry - 1) / dry).max((w + cell.water.0 - 1) / cell.water.0);
        let share = |v: i64, k: i64| v / n + (k < v % n) as i64;
        for k in 0..n { v.push((s.map(|p| share(p, k)), share(w, k))) }
    };
    let sum = |a: ([i64; 3], i64), b: ([i64; 3], i64)| ([a.0[0] + b.0[0], a.0[1] + b.0[1], a.0[2] + b.0[2]], a.1 + b.1);
    let (s, w) = sum((std::array::from_fn(|k| solid[k] - full * parts[k]), water - full * each), gut);
    fill(s, w);
    let mut all = vec![(parts, each); full as usize];
    all.extend(v);
    all
}

/// A cell holding what a hand held, and the energy of it (q) left over
/// beyond its chemical and decay energy and the whole µJ of warmth put in
/// its solid: its pores fresh air at the gas temperature `t` of the air it
/// replaces.
fn held_cell(h: &Held, t: Temperature, subs: &[Substance]) -> (Cell, i128) {
    let s = &subs[h.substance as usize];
    let mut c = Cell { substance: h.substance, ..Cell::default() };
    for k in 0..3 { c.solid[k] = Mass(h.solid[k]) }
    c.water = Mass(h.water);
    let vol = c.gas_volume_ml(subs);
    for k in 0..GASES { c.gas[k] = Mass(FRESH_AIR[k].0 * vol / CELL_VOLUME_ML) }
    c.nuclear = c.solid_mass() * s.nuclear;
    c.set_temperature(t, subs);
    let chem = eat::chemical(s, h.solid);
    let heat = h.energy - q_of_uj(chem) - q_of_uj(c.nuclear.0);
    let uj = (heat.max(0) / Q_PER_UJ) as i64;
    let (skin, core) = (c.skin_capacity(subs).0 as i128, c.core_capacity(subs).0 as i128);
    if skin + core > 0 {
        let to_skin = (uj as i128 * skin / (skin + core)) as i64;
        c.skin = Energy(to_skin);
        c.solid_energy = Energy(uj - to_skin);
    } else {
        c.skin = Energy(0);
        c.solid_energy = Energy(0);
        *c.surface_store(subs) += Energy(uj);
    }
    (c, heat - q_of_uj(uj))
}

/// A part's cells stay within this of its line, µm.
const PART_WIDE: i64 = 300_000;

/// Where the cells go: the plan, made before anything is written.
struct Fill {
    /// The body's ground row (the first solid under its soles; −1: the
    /// box's floor).
    ground: i64,
    /// Each column's own, where a part came to rest at another height.
    own: Vec<Option<i64>>,
    /// Footprint columns, in fill order.
    cols: Vec<[i64; 2]>,
    /// Cells placed so far in each column, and the top one.
    count: Vec<i64>,
    top: Vec<i64>,
    dead: Vec<bool>,
    /// How many columns are in the footprint now, how many it starts
    /// with, and the layers it fills before it grows.
    fp: usize,
    grow: usize,
    layers: i64,
    up: i64,
    down: i64,
    /// Cells planned (solid from now on), and cells no cell may go in.
    taken: BTreeSet<[i64; 3]>,
    blocked: BTreeSet<[i64; 3]>,
    pieces: Option<BTreeSet<[usize; 3]>>,
    /// The pass: columns holding this many cells take one more.
    pass: i64,
    next: usize,
}

impl Fill {
    fn solid(&self, sim: &Sim, c: [i64; 3]) -> bool { self.taken.contains(&c) || ground::solid(&sim.world, c) }

    /// Whether a cell can take matter: inside, a resident fine cell, open
    /// air with no water, no piece there or reaching in, no body standing
    /// in it, not already planned.
    fn free(&self, sim: &Sim, c: [i64; 3]) -> bool {
        if !matches!(heat_route(sim, c), Some(Route::Cell(_))) || self.taken.contains(&c) || self.blocked.contains(&c) { return false }
        let cell = sim.world.get(c[0] as usize, c[1] as usize, c[2] as usize);
        if cell.substance != NONE || cell.water.0 != 0 || cell.ice.0 != 0 || cell.solid_mass().0 != 0 { return false }
        let u = [c[0] as usize, c[1] as usize, c[2] as usize];
        if let Some(p) = &self.pieces { if p.contains(&u) || sim.bodies.reaches(u) { return false } }
        true
    }

    /// The cell column `k` takes next, if any: on its own last cell, or
    /// the air cell resting on support nearest the body's ground (up to
    /// `up` rows above it, `down` below; below where a part came to rest,
    /// as far as there is nothing: what hung there falls).
    fn rest(&self, sim: &Sim, k: usize) -> Option<[i64; 3]> {
        let [x, y] = self.cols[k];
        if self.count[k] > 0 {
            let c = [x, y, self.top[k] + 1];
            return self.free(sim, c).then_some(c);
        }
        let mut z = self.own[k].unwrap_or(self.ground) + 1;
        if self.solid(sim, [x, y, z]) {
            let mut n = 0;
            while self.solid(sim, [x, y, z]) { z += 1; n += 1; if n > self.up { return None } }
        } else {
            let mut n = 0;
            while !self.solid(sim, [x, y, z - 1]) { z -= 1; n += 1; if n > self.down && self.own[k].is_none() { return None } }
        }
        let c = [x, y, z];
        self.free(sim, c).then_some(c)
    }

    /// Put one cell on column `k`, or retire it. `bears` as for `next`.
    fn put_on(&mut self, sim: &Sim, k: usize, bears: bool) -> Option<[i64; 3]> {
        match self.rest(sim, k) {
            Some(c) => {
                self.count[k] += 1;
                self.top[k] = c[2];
                if bears { self.taken.insert(c); } else { self.blocked.insert(c); self.dead[k] = true }
                Some(c)
            }
            None => { self.dead[k] = true; None }
        }
    }

    /// The cells of one part, `n` of them, as many as find room: in the
    /// empty columns nearest its line, enough of them for its thickness,
    /// layer on layer. Along the line first (from its `a` end: a limb is
    /// joined to the trunk), then beside it, from the middle out; but always
    /// touching flesh that lies there already, if it can. `along`:
    /// each column's place ahead of and left of the soles' point, µm. With
    /// each cell, how far along the line it is, ‰.
    fn part(&mut self, sim: &Sim, p: &Part, n: i64, along: &[[i64; 2]]) -> Vec<([i64; 3], i64)> {
        let mut out = Vec::new();
        if n <= 0 { return out }
        let ab = [(p.b[0] - p.a[0]) as i128, (p.b[1] - p.a[1]) as i128];
        let len2 = (ab[0] * ab[0] + ab[1] * ab[1]).max(1);
        let mut near: Vec<(i64, i64, usize, i64)> = (0..self.cols.len()).filter(|&k| !self.dead[k] && self.count[k] == 0).filter_map(|k| {
            let v = [(along[k][0] - p.a[0]) as i128, (along[k][1] - p.a[1]) as i128];
            // How far along the line (‰), and how far off it.
            let t = ((v[0] * ab[0] + v[1] * ab[1]) * 1000 / len2).clamp(0, 1000);
            let d = [v[0] - ab[0] * t / 1000, v[1] - ab[1] * t / 1000];
            let off = isqrt(d[0] * d[0] + d[1] * d[1]) as i64;
            // Bands of ¾ cell: the first is the columns the line runs over.
            let band = off / (CELL * 3 / 4);
            (off <= PART_WIDE + CELL).then_some((band, if band == 0 { t as i64 } else { (t as i64 - 500).abs() }, k, t as i64))
        }).collect();
        near.sort();
        // As many layers as it is thick, or fewer to reach its whole length.
        let line = (near.iter().filter(|x| x.0 == 0).count() as i64).max(1);
        let layers = ((p.thick + CELL / 2) / CELL).min((n + line - 1) / line).max(1);
        let mut cols: Vec<(usize, i64)> = Vec::new();
        // The bottom layer: a column that can't take one gives way to the next.
        while (cols.len() as i64) < (n + layers - 1) / layers {
            // The next in order that joins what already lies there, if any does.
            let joins = |k: usize| (0..self.cols.len()).any(|j| self.count[j] > 0 && (0..2).all(|i| (self.cols[j][i] - self.cols[k][i]).abs() <= 1));
            if near.is_empty() { break }
            let (_, _, k, t) = near.remove(near.iter().position(|x| joins(x.2)).unwrap_or(0));
            self.own[k] = p.low.map(|[a, b]| (a + (b - a) * t / 1000).div_euclid(CELL) - 1);
            if let Some(c) = self.put_on(sim, k, true) { out.push((c, t)); cols.push((k, t)) }
        }
        for _ in 1..layers { for &(k, t) in &cols {
            if out.len() as i64 == n { return out }
            if !self.dead[k] { out.extend(self.put_on(sim, k, true).map(|c| (c, t))) }
        } }
        out
    }

    /// The next cell, in fill order (module docs), or `None`: no room.
    /// Each try either places a cell or retires a column, so it ends.
    /// `bears`: whether what goes there is enough to rest on; if not,
    /// nothing goes on it.
    fn next(&mut self, sim: &Sim, bears: bool) -> Option<[i64; 3]> {
        loop {
            while self.next < self.fp {
                let k = self.next;
                self.next += 1;
                if self.dead[k] || self.count[k] != self.pass { continue }
                if let Some(c) = self.put_on(sim, k, bears) { return Some(c) }
            }
            // A pass over the footprint is done: every live column holds
            // more than `pass` cells. The next layer, else grow, else stack.
            self.next = 0;
            let live = (0..self.fp).any(|k| !self.dead[k]);
            if live && self.pass + 1 < self.layers { self.pass += 1 }
            else if self.fp < self.cols.len() { self.fp = (self.fp + self.grow).min(self.cols.len()); self.pass = 0 }
            else if live { self.pass += 1; self.layers = self.layers.max(self.pass + 1) }
            else { return None }
        }
    }
}

impl Bodies {
    /// Body `id` dies (module docs): its tissue becomes flesh cells
    /// at 37 °C, its hands' matter drops, its books close (handed to the
    /// world plus the named `die_fat` and `die_unplaced` lines), its joint act ends (the partner gets `Interrupted`), and it leaves the
    /// list. Both books stay exact. Then, for each flesh cell, the caller
    /// calls `rot.adopt(&sim, at)` first and `rot.set_coat(at, coat)`
    /// second (module docs, "For rot"). Refused with nothing
    /// changed if there is no such body, no `flesh` in the world's table,
    /// or no room for the cells.
    pub fn die(&mut self, id: u64, sim: &mut Sim) -> Result<Death, Refused> {
        let i = self.list.iter().position(|b| b.id == id).ok_or(Refused::NoBody)?;
        // What is in its bladder goes with what is in its gut.
        let (m, u) = (self.list[i].bladder, self.list[i].urea);
        self.list[i].bladder_to_gut(m, u);
        let died = self.laid(i, id, sim);
        if died.is_err() { self.list[i].bladder_to_gut(-m, -u) }
        died
    }

    /// [`Bodies::die`], for body `i`, whose bladder is empty.
    fn laid(&mut self, i: usize, id: u64, sim: &mut Sim) -> Result<Death, Refused> {
        let id_of = |name| sim.world.subs.iter().position(|s| s.name == name).map(|i| i as u8).ok_or(Refused::NoFlesh);
        let (fid, fat_id) = (id_of(FLESH_NAME)?, id_of(FAT_NAME)?);
        crate::fresh_cells(sim);
        let subs = sim.world.subs.clone();
        let b = &self.list[i];
        let mouth = b.mouth();
        // (As it will be after its last breath, below.)
        let fat = breath::due(b).fat;
        let gut = gut_parts(b.stomach_mass - b.absorbed + mouth.0, ((b.stomach + mouth.1) / Q_PER_UJ) as i64 + crate::graze::chemical(b.waste) + crate::graze::chemical(b.dung), b.gut_water);
        let mut fats = if fits(b.lean, fat, b.thirst) && (b.build.fat < FAT_LEAST || fat < FAT_LEAST) { Vec::new() } else { fatty(fat_id, fat, &subs) };
        let (mut lean, mut water) = flesh_parts(b.lean);
        // (Its fat is as much drier as the rest of it.)
        for f in &mut fats { f.1 = (f.1 as i128 * (water - b.thirst).max(0) as i128 / water.max(1) as i128) as i64 }
        let mut warmth = 0;
        // What its food energy is in the world, beyond its lean tissue's.
        let mut fat_uj = fat * FAT_UJ_PER_UG;
        water -= b.thirst;
        if fats.is_empty() {
            let v = lean[VOLATILE];
            (lean, water) = mixed(b.lean, fat);
            water -= b.thirst;
            fat_uj = (lean[VOLATILE] - v) * FLESH_CHEMICAL.0;
            // The warmth it had alive that this holds no more.
            warmth = tissue_warmth_uj(&b.build, b.lean, fat, b.thirst) - warmth_uj(lean, water, FLESH_HEAT);
        }
        let flesh = carcass(fid, (lean, water - fats.iter().map(|f| f.1).sum::<i64>()), gut, &subs);
        // All of it, what can be rested on first.
        let bears = |s: u8, solid: i64| solid * 5 >= subs[s as usize].full_mass.0;
        let mut flesh: Vec<(u8, [i64; 3], i64)> = flesh.into_iter().map(|(s, w)| (fid, s, w)).chain(fats.into_iter().map(|(s, w)| (fat_id, s, w))).collect();
        flesh.sort_by_key(|f| !bears(f.0, f.1.iter().sum()));
        let held: Vec<Held> = b.hands.iter().flatten().copied().collect();
        let n = flesh.len() + held.len();

        // The plan: every cell found before any is written.
        let c0 = b.feet_cell();
        let mut g = c0[2] - 1;
        while g >= 0 && !ground::solid(&sim.world, [c0[0], c0[1], g]) { g -= 1 }
        let size = lying_size(&b.build);
        let (len, wid, thick) = (cells_ceil(size[0]).max(1), cells_ceil(size[1]).max(1), cells_ceil(size[2]).max(1));
        let reach = len.max(wid) + cells_ceil(1_000_000);
        // On a wall: along its foot, not into it.
        let facing = if matches!(b.mode, Mode::Climb(_)) { [-b.facing[1], b.facing[0]] } else { b.facing };
        let (fx, fy) = (facing[0] as i128, facing[1] as i128);
        let mut cols: Vec<(i128, [i64; 2])> = Vec::new();
        for dy in -reach..=reach { for dx in -reach..=reach {
            let (x, y) = (c0[0] + dx, c0[1] + dy);
            if !ground::inside_xy(&sim.world, x, y) { continue }
            // Elliptical distance with the long axis along the heading
            // (facing is scaled to 1000): along²/len² + across²/wid².
            let along = dx as i128 * fx + dy as i128 * fy;
            let across = -(dx as i128) * fy + dy as i128 * fx;
            cols.push((along * along * (wid * wid) as i128 + across * across * (len * len) as i128, [x, y]));
        } }
        cols.sort();
        let cols: Vec<[i64; 2]> = cols.into_iter().map(|c| c.1).collect();
        // Other bodies' space: no cell goes into one.
        let blocked: BTreeSet<[i64; 3]> = self.list.iter().filter(|o| o.id != id).flat_map(space_of).collect();
        let fp0 = ((n as i64 + thick - 1) / thick).max(1) as usize;
        let mut plan = Fill {
            ground: g, own: vec![None; cols.len()], count: vec![0; cols.len()], top: vec![0; cols.len()], dead: vec![false; cols.len()],
            fp: fp0.min(cols.len()), grow: (fp0 / 2).max(1), layers: thick, up: b.build.up_rows().max(1), down: b.build.down_rows().max(1),
            cols, taken: BTreeSet::new(), blocked,
            pieces: (!sim.bodies.pieces.is_empty()).then(|| sim.bodies.occupied(&sim.world)), pass: 0, next: 0,
        };
        // Whether each cell to come can be rested on, in the order written.
        let mut order: Vec<bool> = flesh.iter().map(|f| bears(f.0, f.1.iter().sum())).collect();
        order.extend(held.iter().map(|h| bears(h.substance, h.solid.iter().sum())));
        // The parts first, of the cells that can be rested on; then the rest.
        let sound = order.iter().take(flesh.len()).filter(|&&b| b).count();
        let along: Vec<[i64; 2]> = plan.cols.iter().map(|c| {
            let v = [(c[0] * CELL + CELL / 2 - b.pos[0]) as i128, (c[1] * CELL + CELL / 2 - b.pos[1]) as i128];
            [((v[0] * fx + v[1] * fy) / 1000) as i64, ((v[1] * fx - v[0] * fy) / 1000) as i64]
        }).collect();
        let parts = lying_parts(b);
        let mut cells = Vec::with_capacity(n);
        let (coat, [skin, hair]) = (crate::pose::coat(b), crate::pose::skin_and_hair(b));
        let mut coats = Vec::with_capacity(n);
        // Where fat goes, best first: in the trunk (the first part) with flesh
        // over it, from the belly out; then the trunk's top; then anywhere.
        let mut inner: Vec<(bool, bool, i64, usize)> = Vec::new();
        for (p, q) in parts.iter().zip(quotas(&parts, sound as i64)) {
            let laid = plan.part(sim, p, q, &along);
            // (A hand is the last quarter of the arm as it was laid: its cells
            // may run out before the end of its line.)
            let end = laid.iter().map(|x| x.1).max().unwrap_or(0) * 3 / 4;
            for &(c, t) in &laid {
                let top = !laid.iter().any(|o| o.0 == [c[0], c[1], c[2] + 1]);
                inner.push((!cells.is_empty(), top, (t - 300).abs(), inner.len()));
                coats.push(match p.wears {
                    Wears::Coat => coat,
                    Wears::Sleeve => if t >= end && end > 0 { skin } else { coat },
                    Wears::FaceDown => if top { hair } else { skin },
                    Wears::FaceUp => if t >= 750 { hair } else { skin },
                });
            }
            cells.extend(laid.into_iter().map(|x| x.0));
        }
        let laid = cells.len() as i64 * 1000 / (flesh.len() as i64).max(1);
        let lies = Some(Lies { pos: [b.pos[0], b.pos[1], ground::top_um(g)], facing, how: how(b), left: legs_left(b), build: b.build, laid });
        coats.resize(flesh.len(), coat);
        // Fat to the best of the places for what can be rested on.
        for k in inner.len()..sound { inner.push((true, true, 0, k)) }
        inner.sort();
        let (f, l): (Vec<_>, Vec<_>) = flesh[..sound].iter().copied().partition(|x| x.0 == fat_id);
        for (x, at) in f.into_iter().chain(l).zip(&inner) { flesh[at.3] = x }
        for k in cells.len()..order.len() {
            // A little fat, too light to lie under anything, goes on the flesh
            // nearest the belly that doesn't make the body lie higher (in the
            // fold of a leg, by a flat trunk), else on the trunk.
            let on = if k < flesh.len() && flesh[k].0 == fat_id && !cells.is_empty() {
                let high = cells.iter().map(|c| c[2]).max().unwrap();
                let belly = inner.first().map_or(cells[0], |p| cells[p.3]);
                let mut on: Vec<(bool, i64, usize)> = cells.iter().filter_map(|c| {
                    let col = plan.cols.iter().position(|q| q[..] == c[..2])?;
                    Some((plan.top[col] >= high, (c[0] - belly[0]).pow(2) + (c[1] - belly[1]).pow(2), col))
                }).collect();
                on.sort();
                on.dedup();
                on.into_iter().find_map(|(_, _, col)| plan.put_on(sim, col, order[k]))
            } else { None };
            cells.push(on.or_else(|| plan.next(sim, order[k])).ok_or(Refused::NoRoom)?);
        }

        // The joint act ends: the partner is let go.
        let mut b = self.list.remove(i);
        self.let_go(id, &sim.world);

        // Its motion to heat (inside the body).
        b.heat += kinetic(b.mass(), b.vel);
        b.vel = [0; 3];
        let had = b.energy();
        // Its last breath.
        let m = b.mass();
        let air = crate::air_cells(&b, sim);
        let store = b.store;
        breath::breathe(&mut b, sim, &air);
        let breath_q = had - b.energy();
        // It takes up no air any more: that comes back, and then its flesh
        // takes its place (below).
        crate::air::settle(&self.list, sim);
        // Its heat from here on, so that none is ever below nothing in the
        // body. (Fat it burnt after that breath is in its flesh already.)
        let mut heat = b.heat + b.store - store;
        b.store = store;
        // Under a µg of fat, and of flesh to hold it: rounding.
        let over = b.store - q_of_uj(fat_uj);
        if (0..q_of_uj(FAT_UJ_PER_UG + FLESH_CHEMICAL.0)).contains(&over) { heat += over; b.store -= over; }
        let m0 = b.mass();
        // Gravity's work, to heat: how far its weight
        // comes down to where its flesh lies, or is lifted: from its joints'
        // own, if it came down on them; else as if it lay on flat ground
        // under it, and each cell went from there to its column's.
        let (mut all, mut high) = (0i128, 0i128);
        for ((_, s, w), c) in flesh.iter().zip(&cells) {
            let m = (s.iter().sum::<i64>() + w) as i128;
            let at = if matches!(b.mode, Mode::Collapse(_)) { c[2] * CELL + CELL / 2 } else {
                cells[..flesh.len()].iter().filter(|o| o[0] == c[0] && o[1] == c[1]).map(|o| o[2]).min().unwrap() * CELL
            };
            all += m;
            high += m * at as i128;
        }
        let now = match &b.mode { Mode::Collapse(c) => crate::collapse::com(&c.at) / 1000, _ => b.pos[2] };
        let wk = potential(m, now - (high / all.max(1)) as i64);
        b.gravity_work += wk;
        heat += wk;
        // What it hasn't the heat for (the vapour of its breath, lifting it up
        // a bank) its flesh gives, a hair cooler.
        let short = heat.min(0).div_euclid(Q_PER_UJ);
        warmth += short as i64;
        b.heat = heat - short * Q_PER_UJ;
        let e0 = b.energy() + short * Q_PER_UJ;
        let mass = b.frame + b.stomach_mass + b.mouth().0;
        let (world_uj0, world_mass0) = (sim.books.commands, sim.books.commands_mass);
        let mut d = Death { id, mass, given: e0 + breath_q, breath_q, breath_mass: m - m0, coat, coats, lies, ..Death::default() };

        // Write a planned cell, booked as a `Put` is.
        let put = |sim: &mut Sim, c: [i64; 3], new: Cell| {
            let (x, y, z) = (c[0] as usize, c[1] as usize, c[2] as usize);
            let old = *sim.world.get(x, y, z);
            let (mut before, mut after) = (Totals::default(), Totals::default());
            before.add(&old, &subs);
            after.add(&new, &subs);
            sim.place(x, y, z, new).expect("a planned cell takes matter");
            // The body gives its matter and no air. What air that takes the
            // place of, but for what fills its pores, goes to the air
            // outside, as a breath over still coarse air does (`breath`).
            let empty = new.solid_mass().0 + new.water.0 == 0;
            let air = |c: &Cell, t: &Totals, all: bool| if all { t.thermal } else { c.energy.0 as i128 };
            let (was, is) = (air(&old, &before, true), air(&new, &after, empty));
            let chem = |c: &Cell| (0..GASES).map(|k| c.gas[k].0 as i128 * GAS_CHEMICAL[k].0 as i128).sum::<i128>();
            let gas = |c: &Cell| c.gas.iter().map(|m| m.0 as i128).sum::<i128>();
            let b = &mut sim.books;
            b.commands += after.energy() - is - chem(&new);
            b.commands_mass += after.mass() - gas(&new);
            b.climate_thermal += was - is;
            for k in 0..GASES { b.climate_gas[k] += (old.gas[k].0 - new.gas[k].0) as i128 }
        };
        let mut next = cells.into_iter();
        // (That warmth, by mass.)
        let mut left = all.max(1);
        for (sub, solid, water) in flesh {
            let c = next.next().unwrap();
            let mut cell = flesh_cell(sub, solid, water, BODY_T, &subs);
            let m = (solid.iter().sum::<i64>() + water) as i128;
            let part = (warmth as i128 * m / left) as i64;
            (warmth, left) = (warmth - part, (left - m).max(1));
            let (skin, core) = (cell.skin_capacity(&subs).0 as i128, cell.core_capacity(&subs).0 as i128);
            let to_skin = (part as i128 * skin / (skin + core).max(1)) as i64;
            cell.skin.0 += to_skin;
            cell.solid_energy.0 += part - to_skin;
            d.chemical_uj += cell.chemical(&subs).0 as i128;
            put(sim, c, cell);
            d.flesh.push(c);
        }
        for h in &held {
            let c = next.next().unwrap();
            let t = sim.world.get(c[0] as usize, c[1] as usize, c[2] as usize).gas_temperature();
            let (cell, rest) = held_cell(h, t, &subs);
            put(sim, c, cell);
            b.heat += rest;
            d.dropped.push(c);
            d.held_mass += h.mass();
        }
        b.hands = [None, None];

        d.world_uj = sim.books.commands - world_uj0;
        d.world_mass = sim.books.commands_mass - world_mass0;
        // The body's books close: what it handed to the world, its fat's
        // energy beyond what flesh holds, and the rest.
        d.handed_q = d.world_uj * Q_PER_UJ;
        d.handed_mass = d.world_mass as i64;
        d.die_fat_q = b.store - q_of_uj(fat_uj);
        d.die_unplaced_q = e0 - d.handed_q - d.die_fat_q;
        d.die_unplaced_mass = m0 - d.handed_mass;
        b.store = 0;
        b.heat = 0;
        b.stomach = 0;
        b.stomach_mass = 0;
        b.gut_water = 0;
        b.gut_heat = 0;
        b.gut_ash = 0;
        b.waste = [0; 2];
        b.dung = [0; 2];
        b.frame = 0;
        b.lean = 0;
        b.thirst = 0;
        b.mode = Mode::Stand;
        debug_assert_eq!((b.energy(), b.mass()), (0, 0));
        b.given += d.handed_q;
        b.given_mass += d.handed_mass;
        debug_assert_eq!(b.gap(), (-d.die_fat_q - d.die_unplaced_q, -d.die_unplaced_mass), "all but the named lines handed over");
        b.given += d.die_fat_q + d.die_unplaced_q;
        b.given_mass += d.die_unplaced_mass;
        debug_assert_eq!(b.gap(), (0, 0), "a dead body's books close");
        self.died.deaths += 1;
        self.died.fat_q += d.die_fat_q;
        self.died.unplaced_q += d.die_unplaced_q;
        self.died.unplaced_mass += d.die_unplaced_mass as i128;
        self.loads = crate::loads(&self.list, &sim.world);
        Ok(d)
    }
}
