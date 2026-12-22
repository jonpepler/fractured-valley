//! Species defined by parameters (WO26 deliverable 1).
//!
//! Every number is a literature value or derived from one, with the source named in
//! `research/wildlife-2026-12-22/allometry-and-life-history.md` (store). Values derived from body
//! mass by an allometric law are computed offline and written here as integers with the formula
//! in the comment, so no power function runs in the sim. Tags: [V] read in the primary source,
//! [S] through a secondary source, [U] handbook value still to check, [D] derived here.
//!
//! Body composition is booked as dry matter: lean dry mass is taken as 25 % of live mass [U], and
//! fat as a share of live mass that ranges between `fat_min` (dead of starvation once fat is
//! gone and lean has fallen below `starve_lean` of the adult's) and `fat_max`.

use crate::units::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Plan { Quadruped, Bird }

/// What a species can eat, and how much it wants each (per mille). The mind's preferences start
/// from these; outcomes change them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Diet {
    pub grass: u16, pub browse: u16, pub shoot: u16, pub bark: u16, pub seed: u16,
    /// Small prey fields (stand-ins, ruling R1), earthworms and rabbits among them.
    pub voles: u16, pub insects: u16, pub worms: u16, pub rabbits: u16,
    /// Fleshy fruit (`Tissue::Fruit`).
    pub fruit: u16,
    /// Carcasses, and live prey animals (by species index).
    pub carrion: u16, pub prey: [u16; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Species {
    pub name: &'static str,
    pub plan: Plan,
    /// Adult live mass (g).
    pub mass_g: i64,
    /// Adult lean dry mass (mg).
    pub lean_mg: i64,
    /// Fat (mg): the least a living adult in poor condition has, and the most it can carry.
    pub fat_min_mg: i64,
    pub fat_max_mg: i64,
    /// Below this share (per mille) of its full lean a body with no fat left dies of hunger.
    pub starve_lean: i64,
    /// Field metabolic rate at adult size (J/day): Nagy 1999 / 2005. Juveniles burn in
    /// proportion to lean^0.75, approximated per mille of adult by [`Species::burn_share`].
    pub fmr_j_day: i64,
    /// Net cost of transport walking (mJ per cm): Taylor, Heglund & Maloiy 1982,
    /// 10.7·M^−0.316 J/(kg·m) × M [U intercept].
    pub cot_mj_cm: i64,
    /// Share of eaten energy kept (per mille): plant, meat.
    pub assim_plant: i64,
    pub assim_meat: i64,
    /// The most the gut holds (mg) and the most eaten per tick while feeding (mg).
    pub gut_mg: i64,
    pub bite_mg: i64,
    /// Ticks for the gut to pass half of what it holds (digestion rate).
    pub gut_half_ticks: i64,
    pub diet: Diet,
    /// Speeds (cm per tick): walking, foraging, running flat out.
    pub walk_cm: i32,
    pub forage_cm: i32,
    pub run_cm: i32,
    /// Senses (cm): sight in the open, hearing.
    pub sight_cm: i32,
    pub hear_cm: i32,
    /// Life history.
    pub mature_d: u32,
    pub max_age_d: u32,
    /// Young per birth (min, max), births per season (max), gestation (days), first day of the
    /// year a birth can happen, last day.
    pub litter: (u8, u8),
    pub broods: u8,
    pub gestation_d: u32,
    pub birth_from_d: u32,
    pub birth_to_d: u32,
    /// Newborn lean and fat (mg); days to weaning (fed by the mother until then).
    pub born_lean_mg: i64,
    pub born_fat_mg: i64,
    pub wean_d: u32,
    /// A mother must hold at least this share of `fat_max` (per mille) to conceive.
    pub breed_fat: i64,
    /// Territorial (defends a core against its own kind) and social (moves with others).
    pub territorial: bool,
    pub social: bool,
}

impl Species {
    /// Burn per tick (mJ) of a body with `lean` mg of lean, resting: FMR × (lean/adult)^0.75,
    /// with the power from a fixed table (no float in the tick).
    pub fn burn_mj_tick(&self, lean: i64) -> i64 {
        let share = Self::burn_share(lean * 1000 / self.lean_mg.max(1));
        self.fmr_j_day * 1000 / DAY as i64 * share / 1000
    }
    /// (x/1000)^0.75 × 1000 for x in per mille, by a 21-point table and linear interpolation.
    pub fn burn_share(x: i64) -> i64 {
        const T: [i64; 21] = [0, 106, 178, 241, 299, 354, 405, 455, 503, 549, 595, 639, 682, 724, 765, 806, 846, 885, 924, 962, 1000];
        let x = x.clamp(0, 1000);
        let i = (x / 50) as usize;
        if i >= 20 { return 1000; }
        T[i] + (T[i + 1] - T[i]) * (x - i as i64 * 50) / 50
    }
}

/// Roe deer, *Capreolus capreolus*. 25 kg [U]; FMR 4.82·M(g)^0.734 = 8150 kJ/d [D, Nagy 1999 S];
/// COT 10.7·25^−0.316 = 3.84 J/(kg·m) → 96 J/m [D]; a concentrate-selector browser; one litter of
/// 1–3 (usually 2) in mid-May to June after delayed implantation [U]; mature at 14 months [U];
/// lives to about 15 years [U]; top speed 60 km/h [V, Hirt 2017].
pub const ROE: Species = Species {
    name: "roe deer", plan: Plan::Quadruped, mass_g: 25_000,
    lean_mg: 6_250_000, fat_min_mg: 500_000, fat_max_mg: 3_000_000, starve_lean: 750,
    fmr_j_day: 8_150_000, cot_mj_cm: 960, assim_plant: 600, assim_meat: 0,
    gut_mg: 1_200_000, bite_mg: 800, gut_half_ticks: 2_400,
    diet: Diet { grass: 300, browse: 700, shoot: 800, bark: 100, seed: 600, voles: 0, insects: 0, worms: 0, rabbits: 0, fruit: 200, carrion: 0, prey: [0; 4] },
    walk_cm: 1_500, forage_cm: 300, run_cm: 22_500, sight_cm: 30_000, hear_cm: 30_000,
    mature_d: 425, max_age_d: 15 * 365, litter: (1, 3), broods: 1, gestation_d: 290, birth_from_d: 130, birth_to_d: 175,
    born_lean_mg: 375_000, born_fat_mg: 30_000, wean_d: 90, breed_fat: 400, territorial: false, social: false,
};

/// Brown hare, *Lepus europaeus*. 3.8 kg [U]; FMR 2050 kJ/d [D]; COT 7.1 J/(kg·m) → 27 J/m [D];
/// a grazer; 2–4 leverets per litter, up to 4 litters from February to September, 42 days'
/// gestation [U]; mature at 7–8 months [U]; top speed 70 km/h [V, Hirt 2017].
pub const HARE: Species = Species {
    name: "brown hare", plan: Plan::Quadruped, mass_g: 3_800,
    lean_mg: 950_000, fat_min_mg: 40_000, fat_max_mg: 380_000, starve_lean: 750,
    fmr_j_day: 2_050_000, cot_mj_cm: 270, assim_plant: 550, assim_meat: 0,
    gut_mg: 150_000, bite_mg: 200, gut_half_ticks: 600,
    diet: Diet { grass: 900, browse: 100, shoot: 400, bark: 300, seed: 500, voles: 0, insects: 0, worms: 0, rabbits: 0, fruit: 0, carrion: 0, prey: [0; 4] },
    walk_cm: 1_500, forage_cm: 200, run_cm: 27_000, sight_cm: 20_000, hear_cm: 30_000,
    mature_d: 225, max_age_d: 12 * 365, litter: (2, 4), broods: 4, gestation_d: 42, birth_from_d: 40, birth_to_d: 260,
    born_lean_mg: 30_000, born_fat_mg: 3_000, wean_d: 30, breed_fat: 300, territorial: false, social: false,
};

/// Red fox, *Vulpes vulpes*. 6 kg [U]; FMR 2860 kJ/d [D]; COT 6.0 J/(kg·m) → 36 J/m [D]; a
/// small-mammal, lagomorph and carrion generalist that also eats fruit; 4–5 cubs born late March
/// after 52 days [U]; mature at 10 months [U]; top speed 48–72 km/h [V, Hirt 2017]. Territorial.
///
/// Earthworms and fruit: where they are to be had, they are main foods. Around Oxford earthworms
/// were the single largest food on Boar's Hill and fruit on a farm (Macdonald 1987, *Running with
/// the Fox* [S, via a review]); worms were 12.5–34.4 % of Bristol cubs' diet by mass in July,
/// with rain (Soulsbury et al. 2008 [V]); in game-keepered southern English farmland rodents, fruit
/// and invertebrates were each 10 % or less (Reynolds & Tapper 1995, *Wildl. Biol.* 1 [S
/// abstract]). Foxes digest fruit far worse than meat, about 51 % against 89 % for mice (Jaslow
/// 1987 [S]): `assim_plant` 500. Diet weights worms 700, fruit 500 [U].
///
/// Rabbits (`world::RABBIT_*`): in lowland Britain the main prey, with hares: medium mammals were
/// 50–75 % of winter prey mass (Webbon et al. 2006, *Mammal Rev.* 36: 85–97 [V abstract]) and 74 %
/// of the year's on a southern English farm, mainly rabbits (Baker et al. 2006 [V]); weight 900,
/// as voles [U].
pub const FOX: Species = Species {
    name: "red fox", plan: Plan::Quadruped, mass_g: 6_000,
    lean_mg: 1_500_000, fat_min_mg: 60_000, fat_max_mg: 900_000, starve_lean: 750,
    fmr_j_day: 2_860_000, cot_mj_cm: 360, assim_plant: 500, assim_meat: 850,
    gut_mg: 300_000, bite_mg: 1_000, gut_half_ticks: 1_000,
    diet: Diet { grass: 0, browse: 0, shoot: 0, bark: 0, seed: 0, voles: 900, insects: 300, worms: 700, rabbits: 900, fruit: 500, carrion: 800, prey: [400, 600, 0, 50] },
    walk_cm: 1_800, forage_cm: 600, run_cm: 19_500, sight_cm: 15_000, hear_cm: 20_000,
    mature_d: 300, max_age_d: 10 * 365, litter: (3, 6), broods: 1, gestation_d: 52, birth_from_d: 75, birth_to_d: 110,
    born_lean_mg: 25_000, born_fat_mg: 2_000, wean_d: 60, breed_fat: 300, territorial: true, social: false,
};

/// Great tit, *Parus major*. 18 g [U]; FMR 75 kJ/d [D, Nagy bird equation, coefficient U];
/// insects in the breeding season, seeds and mast in winter; one clutch of 6–12 laid late April,
/// 14 days' incubation folded into `gestation_d` [U]; breeds at one year; territory 0.3–2.3 ha.
pub const TIT: Species = Species {
    name: "great tit", plan: Plan::Bird, mass_g: 18,
    lean_mg: 4_500, fat_min_mg: 200, fat_max_mg: 2_000, starve_lean: 800,
    fmr_j_day: 75_000, cot_mj_cm: 0, assim_plant: 700, assim_meat: 800,
    gut_mg: 1_500, bite_mg: 20, gut_half_ticks: 120,
    diet: Diet { grass: 0, browse: 0, shoot: 0, bark: 0, seed: 700, voles: 0, insects: 900, worms: 0, rabbits: 0, fruit: 0, carrion: 0, prey: [0; 4] },
    walk_cm: 13_500, forage_cm: 300, run_cm: 13_500, sight_cm: 5_000, hear_cm: 10_000,
    mature_d: 300, max_age_d: 9 * 365, litter: (6, 12), broods: 1, gestation_d: 14, birth_from_d: 120, birth_to_d: 150,
    born_lean_mg: 400, born_fat_mg: 20, wean_d: 35, breed_fat: 300, territorial: true, social: false,
};

/// A mammal that hunts (takes live prey) raises its young at a den: the mother comes back to
/// suckle them, then the parents bring food (red fox:
/// cubs stay below ground about 3–4 weeks, are fed solids from about 4 weeks and provisioned to
/// about 3–4 months [U: Macdonald 1987; Harris & Baker 2001]).
/// **Intake by food density (a Holling type II functional response; behind
/// `Switches::patch_foraging`).** A bite takes `bite_mg × D / (D + D½)` of a food, D its
/// amount on the tile: on sparse food an animal spends longer finding each mouthful, so intake per
/// tick falls as a patch is grazed down. This is what makes leaving a patch pay (Charnov 1976's
/// marginal value theorem needs a falling rate; with a constant bite until the tile is bare, the
/// best a forager can do is stay put). Half-saturation density D½ per species and patch food
/// (GRASS, BROWSE, SEED, VOLES, INSECTS), in mg per 8 m tile [U, fitted: chosen so that winter
/// feeding time on the valley's January food falls within the published activity budgets (roe
/// feeding 40–50 % of the day; a hare's night of feeding; a fox mousing most of its active night;
/// a great tit foraging most of the winter daylight). Shape after Spalinger & Hobbs 1992 [S]
/// (browsers' and grazers' intake saturates with plant density) and vole-hunting predators'
/// type II responses (Holling 1959 [S])].
/// (Refitted with search depletion, `world::Searched`: roe and hare D½ cut to a quarter, so their
/// winter feeding stays near the budgets once what they find on a tile is less than what stands.)
pub const HALF_MG: [[i64; 5]; 4] = [
    [10 * TILE_M2 * MG, 5 * TILE_M2 * MG / 2, 5 * TILE_M2 * MG / 2, 0, 0],  // roe
    [5 * TILE_M2 * MG, 5 * TILE_M2 * MG / 2, 5 * TILE_M2 * MG / 2, 0, 0],   // hare
    [0, 0, 0, 6_400, 3_200],                                          // fox: voles ~0.1 g/m², insects
    [0, 0, 10 * TILE_M2 * MG, 0, 1_280],                              // great tit: mast, caterpillars
];
/// The functional response's share (per mille) of a full bite at `d` mg of patch food `fk`.
#[inline]
pub fn intake_pm(sp: u8, fk: usize, d: i64) -> i64 {
    // (Fruit and worms, food kinds past the five here, are taken as found: a bite gets what is on
    // the tile up to a full bite, worms one at a time (`sim::WORM_MG_TICK`), so a bare tile gives
    // nothing. As a flat 1000 whatever the amount, a fox's remembered average rose to the full
    // worth of fruit while it stood on picked-over fruit or on worms that were not up, every vole
    // patch fell below it, and both founding foxes starved within weeks.)
    if fk >= 5 {
        let full = ALL[sp as usize].bite_mg.max(1);
        let cap = if fk == 7 { full.min(crate::sim::WORM_MG_TICK) } else { full };
        return d.clamp(0, cap) * 1000 / full;
    }
    let h = HALF_MG[sp as usize].get(fk).copied().unwrap_or(0);
    if h <= 0 { return 1000; }
    let d = d.max(0);
    d * 1000 / (d + h)
}

/// **How fast a forager searches out a tile (`world::Searched`, with `Switches::patch_foraging`):**
/// ticks of foraging on one 8 m tile to find about two thirds of its easy food, per species and
/// patch food (GRASS, BROWSE, SEED, VOLES, INSECTS):
/// - roe deer: browse 10 min, seed and mast 20 min, grass and herbs 30 min [U; roe are concentrate
///   selectors that take a few bites from a plant and move on, browsing many plants lightly (Duncan
///   et al. 1998 [S], Tixier & Duncan 1996 [S]). At 1–2 h a tile, a roe deer worked through one
///   32 m patch for a day or two and kept a range of 1–4 ha. Herbs 10 min too: roe take the forbs
///   of the herb layer selectively, on their own searched share (`search_slot`), not the sward]
/// - hare: grass 2 h, browse and seed 1 h [U];
/// - fox: voles 10 min, insects 30 min [U: a mousing fox listens, pounces and moves on; voles
///   that escape a pounce keep to cover (Macdonald 1987 [S], qualitative)];
/// - great tit: seed and insects 15 min [U: tits search a tree's twigs, bark and leaf litter for
///   minutes, then move on with the flock (Gibb 1954 [S], qualitative)].
pub const SEARCH_TICKS: [[i64; 5]; 4] = [
    [40, 40, 80, 1, 1],
    [480, 240, 240, 1, 1],
    [1, 1, 1, 40, 120],
    [1, 1, 60, 1, 60],
];
/// **Forbs in the open herb layer (with `Switches::patch_foraging`).** The herb layer (`Tissue::
/// Grass`, "grass and forbs") of meadow and open ground holds forbs (and, on the open ground's
/// arable stand-in, crop and weed leaves) that roe deer select, while they take little grass:
/// roe are concentrate selectors whose diet is browse and forbs, graminoids a small share
/// (Tixier & Duncan 1996, Rev. Écol. (Terre Vie) 51: 3–17 [S]; field roe in farmland eat
/// cereals, rape and weeds in winter and forbs and crops in summer, Abbas et al. 2011, Oecologia
/// 167: 401–411 [S]). The herb layer there is worth to a roe deer `ROE_FORB_SHARE` per mille at
/// its browse weight, the rest at its grass weight [U: forbs about 30 % of the standing crop of
/// a lowland meadow or field margin]. Wood and scrub herb layers, and other species, are unchanged.
pub const ROE_FORB_SHARE: i64 = 300;
/// The diet weight of patch food `fk` on a tile of habitat `hab` for species `sp` (`diet` its
/// general weight): `ROE_FORB_SHARE` for roe deer on the herb layer of meadow and open ground.
#[inline]
pub fn herb_weight(sp: u8, fk: usize, hab: crate::world::Habitat, diet: i64) -> i64 {
    use crate::world::Habitat;
    if sp == ROE_I && fk == 0 && matches!(hab, Habitat::Meadow | Habitat::Open) {
        (diet * (1000 - ROE_FORB_SHARE) + ALL[ROE_I as usize].diet.browse as i64 * ROE_FORB_SHARE) / 1000
    } else { diet }
}
/// The searched-out share (`world::Searched`) that species `sp` reads and raises for patch food
/// `fk` (`usize::MAX` for foods past the five patch foods, fruit and worms, which are not
/// searched out): seed is searched apart by birds (slot 2) and by mammals (ground mast, `MAST_SLOT`).
#[inline]
pub fn search_slot(sp: u8, fk: usize) -> usize {
    if fk >= 5 { usize::MAX } else if fk == 2 && sp != TIT_I { crate::world::MAST_SLOT } else if fk == 0 && sp == ROE_I { crate::world::FORB_SLOT } else { fk }
}
/// **Forage quality by maturity, for the patch value (with `Switches::patch_foraging`; roe deer
/// only).** Young leaves, shoots and forbs are more digestible than mature ones, and herbivores
/// prefer forage at its younger stage (the forage maturation hypothesis, Fryxell 1991, Am. Nat.
/// 138: 478–498 [S]); roe select the most digestible plant parts of the season (Tixier et al.
/// 1997 [S]). Per patch food (GRASS (herb layer), BROWSE, SEED) and month from January, the share
/// (per mille) of its diet weight a roe deer's mind sets on it: forbs and browse best at the
/// spring flush (April–June), lowest in late summer and winter; mast best from its fall
/// (September) through winter [U: the monthly values are a stand-in shape]. It changes what a
/// patch is worth to the mind (`brain::worth_fr`), not the energy a bite gives.
/// (A per-visit offtake cap for roe, 5 % of the browse or forbs on a tile, was tried with this:
/// all year it starved roe in March and April; in the growing season only, in April and May.)
pub const ROE_QUALITY_PM: [[i64; 12]; 3] = [
    [500, 500, 700, 1000, 1000, 900, 700, 600, 600, 600, 500, 500],
    [600, 600, 600, 800, 1000, 1000, 800, 700, 600, 500, 500, 600],
    [1000, 900, 800, 700, 600, 600, 600, 700, 1000, 1000, 1000, 1000],
];
/// The weight a species' mind sets on patch food `fk` on a tile of habitat `hab` in `month`:
/// the herb layer's (`herb_weight`) times, for roe deer, the season's quality (`ROE_QUALITY_PM`).
#[inline]
pub fn food_weight(sp: u8, fk: usize, hab: crate::world::Habitat, diet: i64, month: usize) -> i64 {
    let w = herb_weight(sp, fk, hab, diet);
    if sp == ROE_I && fk < 3 { w * ROE_QUALITY_PM[fk][month.min(11)] / 1000 } else { w }
}
/// What a forager can find of `d` mg with `searched` per mille searched out.
#[inline]
pub fn findable(d: i64, searched: i64) -> i64 { d.max(0) * (1000 - searched.clamp(0, 1000)) / 1000 }

pub fn dens(s: &Species) -> bool { s.plan == Plan::Quadruped && s.diet.prey.iter().any(|&p| p > 0) }

/// Species by index: the order `Diet::prey` uses.
pub const ALL: [Species; 4] = [ROE, HARE, FOX, TIT];
pub const ROE_I: u8 = 0;
pub const HARE_I: u8 = 1;
pub const FOX_I: u8 = 2;
pub const TIT_I: u8 = 3;

/// Live-mass check: lean dry is 25 % of live mass in every species.
pub fn lean_is_quarter(s: &Species) -> bool { s.lean_mg == s.mass_g * MG / 4 }
