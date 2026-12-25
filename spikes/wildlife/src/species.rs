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
    /// year a birth can happen, last day. `first_litter` is the young of a female's first birth of
    /// the year (the same as `litter` where no seasonal difference is known).
    pub litter: (u8, u8),
    pub first_litter: (u8, u8),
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

/// **What each species burns asleep, lying up and up and about**, per mille of its field rate
/// (`fmr_j_day`), walking apart.
///
/// **Roe** of 25 kg: lying down and fed, 5.37 MJ a day: 466-496 kJ a kg^0.75 all year in ten does over two years
/// (Mauget et al. 1997, *Can. J. Zool.* 75 [S, abstract]); Weiner 1977 (*Acta Theriol.* 22: 3-24 [S, read]) agrees: fasting
/// 91 kcal a kg^0.75 in winter and 99 in summer, fed 25-30 % more. On its feet 1.1 kcal a kg^0.75 an hour more
/// (Weiner): 6.60. With ten hours up [U] and 5 km walked [U] a day comes to 6.36 [D]; no measured day of a wild roe was
/// found with its figure. (It paid 8.15 MJ awake, by a formula for all mammals, and its walking on top.)
///
/// **Hare** of 3.8 kg: at rest 990 kJ a day, 0.54 ml of oxygen a g an hour in five adults from southern France
/// (Kronfeld & Shkolnik 1996 [S, second-hand]). A whole day twice that, 1,980: free snowshoe hares burned 2.04 times
/// their resting rate in winter and 1.94 in autumn (doubly labelled water, Yukon: Sheriff et al. 2009, *Can. J. Zool.*
/// 87 [S, abstract]); none measured in brown hares. Up eleven hours [U], less 5 km of walking [U]: 1,440 per mille [D].
///
/// **Great tit**: 75 kJ holds its flying (`cot_mj_cm` is 0). At night 0.68 W, 59 kJ a day (five females with young,
/// Netherlands [S, abstract]): 790 per mille. By day while feeding young it should burn more: 77-95 kJ a day measured
/// [labelled gap].
///
/// **Fox** as measured:
/// free foxes burned 2,328 kJ a day (males, 5.6 kg) and 1,681 (females, 5.4 kg), moving about included
/// (doubly labelled water, autumn, New South Wales: Winstanley et al. 2003, *Mammal Rev.* 33 [S,
/// abstract]): 2,140 for 6 kg by mass^0.75 [D]. At rest 907 kJ a day at 4.05 kg (Klir & Heath 1992, in
/// Careau et al. 2007, *J. Mammal.* 88: 394-400 [S]): 1,220 for 6 kg [D], 570 per mille. What is left,
/// less 5 km of walking, over ten hours up (`brain::HUNT_H_DAY`, itself [U]): 1,380 per mille [D]. (It paid 2,860 a
/// day, by a formula for all mammals, awake at rest and hunting alike, and its walking on top.)
pub const BURN_PM: [[i64; 3]; 4] = [[844, 844, 1038], [500, 500, 1440], [570, 570, 1380], [790, 1000, 1000]];

/// **What a roe deer burns through the year**, per mille of its yearly mean, by month: fasting, 91 kcal a kg^0.75 a day in winter, 99 in
/// summer and 117 in the spring moult (Weiner 1977, *Acta Theriol.* 22: 3-24 [S, read]), over their mean, 99.75. The months are ours [U]:
/// winter November to February, the moult April and May, March halfway. (Mauget et al. 1997 found much less swing, 466-496 kJ all year.)
/// The other species have none [a named gap: not looked for]. Not in it: cold, milk, fattening for winter.
pub const ROE_SEASON_PM: [i64; 12] = [912, 912, 1042, 1173, 1173, 992, 992, 992, 992, 992, 912, 912];
pub fn season_pm(sp: u8, month: usize) -> i64 { if sp == ROE_I { ROE_SEASON_PM[month] } else { 1000 } }
/// **How much of its plant food a roe deer digests, by month from January (per mille of dry matter).**
/// Summer 600 and autumn 540 are three captive deer's (Drozdz & Osiecki 1973 [S]). Their May value, 870,
/// and January's, 340 on twigs alone, lie outside what wild deer's food allows: by the same paper's line
/// from fibre, wild Bavarian deer digested at most 610 (König et al. 2023 [S, second-hand]), used here for
/// April and May. Winter is 500 [D]: summer's, less by the span of energy in wild rumens, 5.1 to 6.1 MJ a
/// kg, winter lowest (König et al. 2023 [S]). Which months are winter, spring, summer and autumn is by
/// the calendar's quarters [U].
pub const ROE_DIGEST_PM: [i64; 12] = [500, 500, 600, 610, 610, 600, 600, 600, 540, 540, 540, 500];
/// The share of plant food `sp` digests in `month` (per mille).
#[inline]
pub fn plant_digest_pm(sp: u8, month: usize) -> i64 { if sp == ROE_I { ROE_DIGEST_PM[month] } else { ALL[sp as usize].assim_plant } }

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

/// Roe deer, *Capreolus capreolus*. 25 kg [U]; a day 6360 kJ [D] (`BURN_PM`);
/// COT 10.7·25^−0.316 = 3.84 J/(kg·m) → 96 J/m [D]; a concentrate-selector browser; one litter of
/// 1–3 (usually 2) in mid-May to June after delayed implantation [U]; mature at 14 months [U];
/// lives to about 15 years [U]; top speed 60 km/h [V, Hirt 2017].
pub const ROE: Species = Species {
    name: "roe deer", plan: Plan::Quadruped, mass_g: 25_000,
    lean_mg: 6_250_000, fat_min_mg: 500_000, fat_max_mg: 3_000_000, starve_lean: 750,
    fmr_j_day: 6_360_000, cot_mj_cm: 960, assim_plant: 600, assim_meat: 0,
    gut_mg: 1_200_000, bite_mg: 800, gut_half_ticks: 2_400,
    diet: Diet { grass: 300, browse: 700, shoot: 800, bark: 100, seed: 600, voles: 0, insects: 0, worms: 0, rabbits: 0, fruit: 200, carrion: 0, prey: [0; 4] },
    walk_cm: 1_500, forage_cm: 300, run_cm: 22_500, sight_cm: 30_000, hear_cm: 30_000,
    mature_d: 425, max_age_d: 15 * 365, litter: (1, 3), first_litter: (1, 3), broods: 1, gestation_d: 290, birth_from_d: 130, birth_to_d: 175,
    born_lean_mg: 375_000, born_fat_mg: 30_000, wean_d: 90, breed_fat: 400, territorial: false, social: false,
};

/// Brown hare, *Lepus europaeus*. 3.8 kg [U]; FMR 1980 kJ/d [D] (`BURN_PM`); COT 7.1 J/(kg·m) → 27 J/m [D];
/// a grazer; up to 4 litters a year, 42 days' gestation [U]; mature at 7–8 months [U]; top speed
/// 70 km/h [V, Hirt 2017].
///
/// **Breeding by season** (sources in the store's `research/wildlife-2026-12-22/
/// hare-demography-sources.md`): the first litter of the year averages 1.37–1.64 leverets, the
/// second and third 2.39–2.67, the fourth 1.4–2.0, range 1–5 (Hansen 1992, *Acta Theriol.* 37:
/// 27–40, Table 3, 208 litters, Funen [S]): first litter 1–2 (mean 1.5), later 2–3 (mean 2.5).
/// First births mid-February, last by the end of September (Hansen 1992 [S]): days 45–273. At
/// most 3–4 litters a year, 1.9–2.5 per female on average (Hansen 1992 [S]): `broods` 4 is the
/// cap; the mean comes from condition (`breed_fat`, no source: unchanged) and the season.
pub const HARE: Species = Species {
    name: "brown hare", plan: Plan::Quadruped, mass_g: 3_800,
    lean_mg: 950_000, fat_min_mg: 40_000, fat_max_mg: 380_000, starve_lean: 750,
    fmr_j_day: 1_980_000, cot_mj_cm: 270, assim_plant: 550, assim_meat: 0,
    gut_mg: 150_000, bite_mg: 200, gut_half_ticks: 600,
    diet: Diet { grass: 900, browse: 100, shoot: 400, bark: 300, seed: 500, voles: 0, insects: 0, worms: 0, rabbits: 0, fruit: 0, carrion: 0, prey: [0; 4] },
    walk_cm: 1_500, forage_cm: 200, run_cm: 27_000, sight_cm: 20_000, hear_cm: 30_000,
    mature_d: 225, max_age_d: 12 * 365, litter: (2, 3), first_litter: (1, 2), broods: 4, gestation_d: 42, birth_from_d: 45, birth_to_d: 273,
    born_lean_mg: 30_000, born_fat_mg: 3_000, wean_d: 30, breed_fat: 300, territorial: false, social: false,
};

/// Red fox, *Vulpes vulpes*. 6 kg [U]; FMR 2140 kJ/d [D] (`BURN_PM`); COT 6.0 J/(kg·m) → 36 J/m [D]; a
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
    fmr_j_day: 2_140_000, cot_mj_cm: 360, assim_plant: 500, assim_meat: 850,
    gut_mg: 300_000, bite_mg: 1_000, gut_half_ticks: 1_000,
    diet: Diet { grass: 0, browse: 0, shoot: 0, bark: 0, seed: 0, voles: 900, insects: 300, worms: 700, rabbits: 900, fruit: 500, carrion: 800, prey: [400, 600, 0, 50] },
    walk_cm: 1_800, forage_cm: 600, run_cm: 19_500, sight_cm: 15_000, hear_cm: 20_000,
    mature_d: 300, max_age_d: 10 * 365, litter: (3, 6), first_litter: (3, 6), broods: 1, gestation_d: 52, birth_from_d: 75, birth_to_d: 110,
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
    mature_d: 300, max_age_d: 9 * 365, litter: (6, 12), first_litter: (6, 12), broods: 1, gestation_d: 14, birth_from_d: 120, birth_to_d: 160,
    born_lean_mg: 400, born_fat_mg: 20, wean_d: crate::brain::NESTLING_D + crate::brain::FAMILY_D, breed_fat: 300, territorial: true, social: false,
};

/// A mammal that hunts (takes live prey) raises its young at a den: the mother comes back to
/// suckle them, then the parents bring food (red fox:
/// cubs stay below ground about 3–4 weeks, are fed solids from about 4 weeks and provisioned to
/// about 3–4 months [U: Macdonald 1987; Harris & Baker 2001]).
/// **Intake by food density (a Holling type II functional response).** A bite takes `bite_mg × D / (D + D½)` of a food, D its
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
///
/// Great tit on insects 3,840 [D]: at the 960 mg a tile of small bugs and spiders in a February wood it gets 4 mg a
/// tick, as of seed (`sim::SEED_MG_TICK`: winter days are spent feeding on both), and at the caterpillar
/// peak (37 g a tile) nine tenths of a full bite, a caterpillar in the bill each tick.
pub const HALF_MG: [[i64; 5]; 4] = [
    [10 * TILE_M2 * MG, 5 * TILE_M2 * MG / 2, 5 * TILE_M2 * MG / 2, 0, 0],  // roe
    [5 * TILE_M2 * MG, 5 * TILE_M2 * MG / 2, 5 * TILE_M2 * MG / 2, 0, 0],   // hare
    [0, 0, 0, 6_400, 3_200],                                          // fox: voles ~0.1 g/m², insects
    [0, 0, 10 * TILE_M2 * MG, 0, 3_840],                              // great tit: mast; insects, below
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
        // Rabbits come whole and seldom: what a tick of hunting them is worth on average, the chance
        // of a kill (`sim::RABBIT_CATCH_PPM`, by density) times a rabbit. As a full bite wherever a
        // gram of rabbit stood, they outranked voles everywhere and the fox hunted little else.
        if fk == 8 {
            return crate::sim::rabbit_ppm(d) * (crate::world::RABBIT_MG / 1000) / full;
        }
        let cap = if fk == 7 { full.min(crate::sim::WORM_MG_TICK) } else { full };
        return d.clamp(0, cap) * 1000 / full;
    }
    let h = HALF_MG[sp as usize].get(fk).copied().unwrap_or(0);
    if h <= 0 { return 1000; }
    let d = d.max(0);
    // (Insects: a bird's full bite; for anything on the ground, one beetle at a time.)
    if fk == 4 && ALL[sp as usize].plan != Plan::Bird {
        let full = ALL[sp as usize].bite_mg.max(1);
        return d * 1000 / (d + h) * full.min(crate::sim::BEETLE_MG_TICK) / full;
    }
    // (A bird's seed: one at a time, however much lies there.)
    let share = d * 1000 / (d + h);
    if fk == 2 && ALL[sp as usize].plan == Plan::Bird { share.min(crate::sim::SEED_MG_TICK * 1000 / ALL[sp as usize].bite_mg.max(1)) } else { share }
}

/// **How fast a forager searches out a tile (`world::Searched`):**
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
/// **Forbs in the open herb layer.** The herb layer (`Tissue::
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
/// **Forage quality by maturity, for the patch value (roe deer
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

/// **Deaths to agents the valley does not model (ruling R1: a labelled stand-in).** Raptors
/// (buzzard, owls, goshawk), mustelids (marten, stoat, weasel), domestic cats, corvids, weather
/// (hypothermia, wet springs) and disease kill animals the sim has no agent for. Each animal dies
/// of them (`sim::Cause::Other`, its body left as a carcass for scavengers but for `LEVERET_HUNTERS`) with a daily chance by
/// species and age class, drawn once a day by a hash (deterministic): per million a day, for ages
/// below each of `BG_AGE_D[sp]`'s days in turn, and older. The rates are field rates of
/// all deaths **less the red fox's share**, since the valley's foxes kill for themselves.
///
/// Brown hare (sources: store `research/wildlife-2026-12-22/hare-demography-sources.md`):
/// - leverets, 0–30 days: 22 900 [D]. Survival to day 28 is 0.37 (Voigt & Siebert 2020, *Eur. J.
///   Wildl. Res.* 66: 67, 229 radio-tagged leverets [S]): a hazard of 0.0356 a day. Of known
///   deaths 79 % were predation, 12 % farm machinery, 10 % unknown (disease, hypothermia) [S];
///   the fox made 5 of 16 identified kills (marten 3, buzzard 3, cat 2, crow, two owls) [S]. Less
///   the fox's share of predation and the machinery (the valley has none): 0.0356 × (0.79 × 11/16
///   + 0.10) = 0.0229 a day, 28-day survival 0.53 from these causes alone. (Karp & Gehr 2020,
///   *Wildl. Biol.* wlb.00645 [V], found 0.94 a day, a higher hazard: this is the milder figure.)
/// - juveniles, 30–120 days: 4 100 [D]. Birth-to-autumn survival is 0.11–0.29 (Marboutin et al.
///   2003 [V]; Schai-Braun et al. 2019 [S]; Goszczyński & Wasilewski 1992 [S]), about 0.2: with
///   0.37 to day 28, 0.54 from then to autumn (about 120 days on, D), 0.0051 a day; the fox made
///   20 % of young hares' deaths (Goszczyński & Wasilewski 1992 [S]): 0.0041 a day less it. From
///   2–3 months juveniles survive about as adults do (Voigt & Siebert 2020, reviewing Marboutin
///   et al. 1990 [S]).
/// - adults (and juveniles from 120 days): 1 260 [D]. Adult annual survival without hunting is
///   0.51–0.59 (Olesen & Asferg 2006 review [S]; Marboutin & Hansen 1998 [V]): 0.55, a hazard of
///   0.0016 a day; the fox made 23 % of all annual deaths (Goszczyński & Wasilewski 1992 [S]):
///   0.0013 a day less it, about 3.7 % a month.
///
/// Red fox: under a year 1,213, older 1,496 [D]: what brings a year's survival, hunger included, to 0.435
/// and 0.555, the means of the two populations without fox control in Devenish-Nelson's life tables
/// (Durham thesis, Table 4.1 [S, read]): Bristol 0.48, then 0.54, 0.53, 0.51 (Harris & Smith 1987), and
/// unhunted rural Australia 0.39, then 0.65, 0.92, 0.18 (Marlow et al. 2000). Those are 0.832 and 0.589
/// deaths a fox a year from all causes. Hunger, which is modelled, made 0.389 and 0.043 of them here:
/// 0.376 and 0.037 in 16 valleys without snow (59 fox-years, 13 deaths), 0.660 and 0.164 in 7 through the
/// hard winter of 1962/63 (27 fox-years, 12 deaths), weighted 20 to 1 as that winter is in the record
/// (runs fox24, 24 December 2026; most were cubs whose parents had died). Set once from those runs. In
/// Bristol most deaths were on roads, which stand in here for mange, fights and accidents [U]. (With no
/// rate, all young lived to spring and 2.3-3.1 foxes a km² wintered, against 0.2-2.2 by landscape in
/// rural Britain (Webbon et al. 2004 [S, abstract]).)
///
/// Great tit, by age after hatching:
/// - 19 to 39 days, the 20 out of the nest with its parents: 31,700 [D]: 47 % of 342 marked young great and
///   coal tits died in that time, mostly to predators (Naef-Daenzer, Widmer & Nuber 2001, *J. Anim. Ecol.* 70:
///   730-738 [S, abstract]). They lost 5-10 % a day in the first four; here the rate is even [labelled];
/// - then to a year: 2,970 [D]: 0.38 survive their first year by British ringing recoveries (BTO BirdFacts [S]),
///   which do not count a bird that moved away as dead. Taken from 39 days on [U: the age it starts at is not
///   given]. The two together leave 0.20 of fledglings alive at a year; of 5,192 ringed as nestlings in Spain
///   0.152 were found again, some of the rest having moved (2016, *Ecol. Evol.*, doi 10.1002/ece3.2192 [S, abstract]);
/// - older: 1,640 [D]: 0.542 of adults survive a year (BTO [S]).
///
/// All causes, less the hunger the valley shows by itself (0.04 a bird a year from 19 to 39 days, 0.00 to a year,
/// about 0.01 after: runs fox24, 16 valleys). (It was 1,057 at every age, sparrowhawks alone: three quarters of the
/// young lived to spring, and breeding tits trebled in a year.) Whole nests lost to weasels and
/// woodpeckers are left out [labelled gap].
///
/// Roe deer. What foxes and hunger, both modelled, leave over:
/// - fawns to 8 weeks: starvation, chill, disease and accidents take about 10 % of newborn ungulates
///   where predators are present (Linnell et al. 1995, in Jarnemo 2004 [S, thesis]); 22 of 216 marked
///   fawns at Ekenäs, Sweden (the same [S]): 1,880 ppm a day over 56 days [D]. Foxes took another 42 %
///   there, 85 % of it before 30 days old; that must come from the foxes in the valley, not from here;
/// - older: adult survival where roe were not shot was 0.93 a year for does and 0.82 for bucks
///   (Gaillard et al. 1993, as cited in 2003 [U]); their mean, 0.875, is 366 ppm a day [D]. From 8
///   weeks to a year the adult rate stands in [U]. Radio-collared roe near Białowieża survived at
///   0.77 as adults and 0.53 as young, but nearly half those deaths were poaching (2017, *Mammal
///   Res.*, doi:10.1007/s13364-017-0308-2 [V]), which the valley doesn't have.
pub const BG_DEATH_PPM: [[u32; 4]; 4] = [[1_880, 366, 366, 366], [22_900, 4_100, 1_260, 1_260], [1_213, 1_213, 1_496, 1_496], [0, 31_700, 2_970, 1_640]];
pub const BG_AGE_D: [[u32; 3]; 4] = [[56, 365, 365], [30, 120, 120], [60, 365, 365], [19, 39, 365]];
/// **Protein (lead's ruling, 23 Dec).** What a body must take in each day to hold its own tissue,
/// digestible protein (mg) for an adult, in proportion to its lean:
/// - roe 5,900: 85 mg apparently digestible N/kg^0.75, adult bucks in metabolism cages [S, summary];
/// - hare 8,500: rabbits' need for maintenance, 497 mg digestible N/kg^0.75 (growing rabbits, nitrogen
///   retained against eaten [S, abstract]), at 3.8 kg [U for hares]. Snowshoe hares held their weight
///   from 6 g digestible protein/kg^0.75, twice this (Balluffi-Fry et al. 2025 [S, full text]), but
///   that was in a Yukon winter and counts protein burnt for energy;
/// - fox 10,000: the least for a dog, 2.62 g/kg^0.75 (NRC 2006 [S]), at 6 kg [U for foxes];
/// - great tit 130: 430 mg N/kg^0.75, omnivorous birds (Robbins 1993 [S]), at 18 g.
pub const PROTEIN_MG_D: [i64; 4] = [5_900, 8_500, 10_000, 130];
/// Digestible protein (per mille of dry mass) in each food kind (`brain::NFK`: grass, browse, seed,
/// voles, insects, carrion, fruit, worms, rabbits). Plants: 920 of each 1,000 of crude protein is
/// digested, less 22 per mille of all dry matter lost in the gut (3.5 g N/kg: grasscutter; porcupine
/// 2.8, cattle 4.7 [S]). Crude protein: grass 130, browse 110, seed and mast 100, fruit 60 (rose hips
/// 67-84, others lower [S]) [U but for fruit]. Animal food: 750 of lean is protein [U], 880 of it
/// digested (culpeo foxes on rats, Silva et al. 2005 [S, full text]).
pub const PROTEIN_PM: [i64; 9] = [98, 79, 70, 660, 660, 660, 33, 660, 660];
/// The same for species `sp`. A fox gets none from fruit: a culpeo fox fed only fruit lost more
/// nitrogen than it ate (apparent digestibility -18 %, one animal; Silva et al. 2005).
pub fn protein_pm(sp: u8, fk: usize) -> i64 { if sp == FOX_I && fk == 6 { 0 } else { PROTEIN_PM[fk] } }
/// The protein in a mg of lean tissue (µg) [U].
pub const LEAN_PROTEIN_UG: i64 = 750;
/// **Who takes the leverets, among hunters the valley does not have** (lead's ruling, 25 December: a line each, gone when the animal arrives).
/// `kills`: how many of the 16 kills of tagged leverets with a known hunter were its (Voigt & Siebert 2020 [S]; the other five were a fox's,
/// which ours must make for themselves). **One to three kills a line, on German ploughland: thin.** `ppm`: the hazard of 0.0356 a day, times
/// the 79 % of deaths that were predation, by its share of the 16 [D]. What it takes goes with it.
///
/// The rest of `BG_DEATH_PPM`'s 22,900, 3,564, is "unknown": disease, cold, unexplained [S]. Those leave a carcass. Named gaps: some may have
/// starved, which is modelled; cold and wet should kill through the body's own heat books; a leveret out feeding faces the same chance as one
/// lying still (the nearest figure: 87 % alive at 7 days in concealed forms, 19 % in open ones, the same paper). The cat was a domestic one and
/// stands for a wildcat [U]. No stoat or weasel was among the 16. From 30 days on no hunters are told apart, and every body stays [gap].
pub struct Hunter { pub name: &'static str, pub kills: u32, pub ppm: u32 }
pub const LEVERET_HUNTERS: [Hunter; 5] = [
    Hunter { name: "marten", kills: 3, ppm: 5_273 },
    Hunter { name: "buzzard", kills: 3, ppm: 5_273 },
    Hunter { name: "cat", kills: 2, ppm: 3_516 },
    Hunter { name: "owl", kills: 2, ppm: 3_516 },
    Hunter { name: "crow", kills: 1, ppm: 1_758 },
];
/// Which hunter took an animal of species `sp` at `age_d` whose draw (under `bg_death_ppm`) was `r`; `None` for the unknown causes.
pub fn hunter_of(sp: u8, age_d: u32, r: u32) -> Option<&'static str> {
    if sp != HARE_I || age_d >= BG_AGE_D[HARE_I as usize][0] { return None; }
    let mut upto = 0;
    LEVERET_HUNTERS.iter().find(|h| { upto += h.ppm; r < upto }).map(|h| h.name)
}
/// The daily chance (per million) of dying of agents not modelled, for species `sp` at `age_d`.
#[inline]
pub fn bg_death_ppm(sp: u8, age_d: u32) -> u32 {
    let (r, a) = (&BG_DEATH_PPM[sp as usize], &BG_AGE_D[sp as usize]);
    r[a.iter().position(|&d| age_d < d).unwrap_or(3)]
}

/// **Hiding young (hare and roe: a leveret lies up in its form, a fawn in its bed).** A young
/// of these species under its weaning age hides by keeping still. A hare's leverets lie up
/// (`lies_up`): they stay where they are, and the doe comes to suckle them once a day, around
/// dusk (`brain::dusk_nursing`), weaning them at about 4 weeks [S: Voigt & Siebert 2020; U:
/// Broekhuizen & Maaskamp 1980, *J. Zool.* 191, not read]. Leverets live on milk alone at first
/// and take solid food from about 2–3 weeks [U]: from `HIDE_GRAZE_D` they may graze near the form.
pub fn lies_up(sp: u8) -> bool { lies_up_d(sp) > 0 }
/// To what age (days) the young of a species lie up; 0 for those that don't. A leveret to weaning. A
/// roe fawn 45: hiding lasts the first one to two months, closest in the first two or three weeks
/// (Baur et al. 2023, *Ecol. Evol.* [S]); then it follows its mother. (Fawns once grazed and trotted
/// after her from birth, so no fox ever caught one.) Fox cubs keep to the earth until weaned: they
/// first come out at about 4 weeks and stay by it for weeks more [U]. (They trotted after the vixen
/// from the day they were born.)
pub fn lies_up_d(sp: u8) -> u32 { match sp { HARE_I => HARE.wean_d, ROE_I => 45, FOX_I => FOX.wean_d, _ => 0 } }
/// From what age the young that lie up feed for themselves near the bed (`HIDE_GRAZE_D`; fox cubs
/// once they come out of the earth, `sim::DEN_D`).
pub fn hide_graze_d(sp: u8) -> u32 { if sp == FOX_I { crate::sim::DEN_D } else { HIDE_GRAZE_D } }
/// Whether the young that lie up are fed once a day, at dusk (hares), or whenever their milk runs low.
pub fn dusk_fed(sp: u8) -> bool { sp == HARE_I }
pub const HIDE_GRAZE_D: u32 = 18;

pub fn dens(s: &Species) -> bool { s.plan == Plan::Quadruped && s.diet.prey.iter().any(|&p| p > 0) }

/// Species by index: the order `Diet::prey` uses.
pub const ALL: [Species; 4] = [ROE, HARE, FOX, TIT];
pub const ROE_I: u8 = 0;
pub const HARE_I: u8 = 1;
pub const FOX_I: u8 = 2;
pub const TIT_I: u8 = 3;

/// Live-mass check: lean dry is 25 % of live mass in every species.
pub fn lean_is_quarter(s: &Species) -> bool { s.lean_mg == s.mass_g * MG / 4 }

/// **How the young grow, fed all they want**: by age in days, the share of all the lean gained from birth to grown (per mille), straight between
/// the points. This is the most they gain (`body::grow` makes them pay for it).
/// - Roe deer **[approx]**: no curve from birth to grown was found. It rests on 148 g a day in the first month and growth that slows from birth
///   on (Portier et al. 2000, enclosures [S]); fawns of 13.8 kg against adults of 21.5 over their first autumn and winter (König et al. 2023,
///   Table 7 [S]); 14 to 17 g a day from October to March (Hewison et al. 2002 [S, abstract]); and over nine tenths grown by a year and a half
///   (2022 preprint [S, second-hand]). Taken as 1.6, 6.0, 14.0, 16.3, 22.5 and 25 kg.
/// - Brown hare: 107 g at birth, then the daily gains of 30 marked young followed in a 21 ha enclosure: 17, 32.5, 25, 22.5, 20, 20, 17.5, 12.5, 10,
///   5, 4 and 2 g in each 20 days (Pielowski 1971, Table 1 [S]).
/// - Red fox: 100 g at birth; cubs of 23 to 30 days 1.3 kg; then the middle of the male and female lines for 178 wild Danish young, to their
///   weight at a year, 6.55 kg (Pagh et al. 2018, Table 1 [S]).
/// - Great tit: `body::NEST_GROW_D`, a straight line.
/// (All but the tit grew in a straight line to half the days to maturity, a guess, and lost what rounding down to whole mg took: a hare was grown
/// at 160 days, a fox at 256 and a roe deer at 255.)
pub const GROWN_PM: [&[(i64, i64)]; 4] = [
    &[(0, 0), (30, 188), (150, 530), (300, 628), (547, 893), (730, 1000)],
    &[(0, 0), (20, 90), (40, 263), (60, 396), (80, 516), (120, 729), (140, 822), (160, 888), (180, 941), (200, 968), (220, 989), (240, 1000)],
    &[(0, 0), (27, 194), (100, 561), (211, 899), (248, 1000)],
    &[(0, 0), (crate::body::NEST_GROW_D, 1000)],
];
/// The lean (mg) a well-fed animal of `age_d` days has.
pub fn grown_lean(sp: u8, age_d: i64) -> i64 {
    let (s, c) = (&ALL[sp as usize], GROWN_PM[sp as usize]);
    let pm = match c.windows(2).find(|w| age_d < w[1].0) { Some(w) => w[0].1 + (w[1].1 - w[0].1) * (age_d - w[0].0).max(0) / (w[1].0 - w[0].0), None => 1000 };
    s.born_lean_mg + (s.lean_mg - s.born_lean_mg) * pm / 1000
}
/// The lean (mg) a well-fed animal with `lean` puts on in tick `t` of its life: the pace of the curve where one of its size stands on it.
pub fn grow_mg(sp: u8, lean: i64, t: u32) -> i64 {
    let (s, c) = (&ALL[sp as usize], GROWN_PM[sp as usize]);
    let all = s.lean_mg - s.born_lean_mg;
    let Some(w) = c.windows(2).find(|w| (lean - s.born_lean_mg) * 1000 < w[1].1 * all) else { return 0 };
    let (gain, over) = (all * (w[1].1 - w[0].1), (w[1].0 - w[0].0) * crate::units::DAY as i64 * 1000);
    gain * (t as i64 + 1) / over - gain * t as i64 / over
}

#[cfg(test)]
mod hunter_tests {
    use super::*;
    /// The hunters' shares follow the kills they stand for, and with the unknown causes make up the whole chance.
    #[test]
    fn leveret_hunters_share_out_the_deaths() {
        for h in &LEVERET_HUNTERS { assert!((h.ppm as i64 - 35_600 * 79 / 100 * h.kills as i64 / 16).abs() <= 2, "{}: {}", h.name, h.ppm); }
        let all: u32 = LEVERET_HUNTERS.iter().map(|h| h.ppm).sum();
        let unknown = bg_death_ppm(HARE_I, 5) - all;
        assert!((unknown as i64 - 3_560).abs() <= 10, "{unknown}");
        assert_eq!(hunter_of(HARE_I, 5, 0), Some("marten"));
        assert_eq!(hunter_of(HARE_I, 5, all - 1), Some("crow"));
        assert_eq!(hunter_of(HARE_I, 5, all), None);
        assert_eq!((hunter_of(HARE_I, 30, 0), hunter_of(ROE_I, 5, 0)), (None, None));
    }
}
