//! Roe deer, *Capreolus capreolus*.

use crate::*;

pub static ROE: Kind = Kind {
    id: 0, name: "roe deer",
    // 25 kg [U]; top speed 60 km/h [V, Hirt 2017]; walking 10.7·25^−0.316 = 3.84 J/(kg·m), 96 J/m [D].
    body: Body {
        plan: Plan::Quadruped, mass_g: 25_000, lean_mg: 6_250_000, fat_min_mg: 500_000, fat_max_mg: 3_000_000, starve_lean_pm: 750,
        // Lying down and fed, 5.37 MJ a day: 466-496 kJ a kg^0.75 all year in ten does over two years (Mauget et al. 1997, *Can. J. Zool.* 75
        // [S, abstract]); Weiner 1977 (*Acta Theriol.* 22: 3-24 [S, read]) agrees: fasting 91 kcal a kg^0.75 in winter and 99 in summer, fed
        // 25-30 % more. On its feet 1.1 kcal a kg^0.75 an hour more (Weiner): 6.60. With ten hours up [U] and 5 km walked [U] a day comes to
        // 6.36 [D]; no measured day of a wild roe was found with its figure. (It paid 8.15 MJ awake, by a formula for all mammals, and its
        // walking on top.) DIFFERS: the game's body burns about half this at rest, by a law of body mass.
        field_j_day: 6_360_000, burn_pm: [844, 844, 1038],
        // Fasting, 91 kcal a kg^0.75 a day in winter, 99 in summer and 117 in the spring moult (Weiner 1977), over their mean, 99.75. The months
        // are ours [U]: winter November to February, the moult April and May, March halfway. (Mauget et al. 1997 found much less swing, 466-496 kJ
        // all year.) Not in it: cold, milk, fattening for winter.
        burn_month_pm: [912, 912, 1042, 1173, 1173, 992, 992, 992, 992, 992, 912, 912],
        // 85 mg apparently digestible N/kg^0.75, adult bucks in metabolism cages [S, summary].
        protein_mg_day: 5_900,
        walk_mj_cm: 960, walk_cm: 1_500, forage_cm: 300, run_cm: 22_500,
        // Chest 40 [S, second-hand: a Polish study].
        chest_cm: 40, sink_cm: TO_THE_GROUND,
        game: GameBody {
            mass_g: 25_000, fat_g: 1_500, height_mm: 1_000, leg_mm: 550, step_up_mm: 500, step_down_mm: 800,
            moves: Moves::Legs {
                spine_mm: 600, half_width_mm: 80, fore_share_pm: 300, max_stride_mhz: 0,
                gaits: &[Rung { gait: Gait::Walk, from_froude_pm: 0, down_pm: [800, 600] }, Rung { gait: Gait::Trot, from_froude_pm: 400, down_pm: [600, 350] },
                    Rung { gait: Gait::Transverse, from_froude_pm: 2_500, down_pm: [380, 200] }],
            },
            blood: Blood::Deer,
        },
    },
    // A concentrate-selector browser.
    food: Food {
        diet: Diet { grass: 300, browse: 700, shoot: 800, bark: 100, seed: 600, fruit: 200, ..Diet::NOTHING },
        gut_mg: 1_200_000, bite_mg: 800, gut_half_ticks: 2_400,
        keeps_meat_pm: 0, keeps_plant_mean_pm: 600,
        // Summer 600 and autumn 540 are three captive deer's (Drozdz & Osiecki 1973 [S]). Their May value, 870, and January's, 340 on twigs alone,
        // lie outside what wild deer's food allows: by the same paper's line from fibre, wild Bavarian deer digested at most 610 (König et al. 2023
        // [S, second-hand]), used here for April and May. Winter is 500 [D]: summer's, less by the span of energy in wild rumens, 5.1 to 6.1 MJ a
        // kg, winter lowest (König et al. 2023 [S]). Which months are winter, spring, summer and autumn is by the calendar's quarters [U].
        keeps_plant_pm: [500, 500, 600, 610, 610, 600, 600, 600, 540, 540, 540, 500],
        fruit_protein_pm: 33,
        // 10, 2.5 and 2.5 g/m² [U, fitted to feeding 40–50 % of a winter's day]. (Cut to a quarter with search depletion, `world::Searched`.)
        half_mg: [640_000, 160_000, 160_000, 0, 0],
        // Browse 10 min, seed and mast 20 min [U; roe are concentrate selectors that take a few bites from a plant and move on, browsing many plants
        // lightly (Duncan et al. 1998 [S], Tixier & Duncan 1996 [S]). At 1–2 h a tile, a roe deer worked through one 32 m patch for a day or two and
        // kept a range of 1–4 ha. Herbs 10 min too: roe take the forbs of the herb layer selectively, on their own searched share
        // (`species::search_slot`), not the sward].
        search_ticks: [40, 40, 80, 1, 1],
        // The herb layer of meadow and open ground holds forbs (and, on the open ground's arable stand-in, crop and weed leaves) that roe select,
        // while they take little grass: their diet is browse and forbs, graminoids a small share (Tixier & Duncan 1996, Rev. Écol. (Terre Vie) 51:
        // 3–17 [S]; field roe in farmland eat cereals, rape and weeds in winter and forbs and crops in summer, Abbas et al. 2011, Oecologia 167:
        // 401–411 [S]) [U: forbs about 30 % of the standing crop of a lowland meadow or field margin]. Not in woods and scrub.
        forbs_pm: 300,
        // Young leaves, shoots and forbs are more digestible than mature ones, and herbivores prefer forage at its younger stage (the forage
        // maturation hypothesis, Fryxell 1991, Am. Nat. 138: 478–498 [S]); roe select the most digestible plant parts of the season (Tixier et al.
        // 1997 [S]). Forbs and browse best at the spring flush (April–June), lowest in late summer and winter; mast best from its fall (September)
        // through winter [U: the monthly values are a stand-in shape]. (A per-visit offtake cap, 5 % of the browse or forbs on a tile, was tried
        // with this: all year it starved roe in March and April; in the growing season only, in April and May.)
        quality_pm: [
            [500, 500, 700, 1000, 1000, 900, 700, 600, 600, 600, 500, 500],
            [600, 600, 600, 800, 1000, 1000, 800, 700, 600, 500, 500, 600],
            [1000, 900, 800, 700, 600, 600, 600, 700, 1000, 1000, 1000, 1000],
        ],
    },
    mind: Mind {
        think_every_ticks: 4, reactivity_pm: 800, aggression_pm: 150, sight_cm: 30_000,
        // Crepuscular.
        drowsy_pm: [600, 700, 700, 600, 300, 100, 100, 300, 500, 600, 700, 700, 700, 700, 600, 500, 300, 100, 100, 200, 300, 400, 500, 600],
        sleeps_by_daylight: false, sleep_law: true, light_sleeper: true,
        fears_pm: &[(2, 150)], bolt_cm: 6_000,
        // 52 m, in open fields where they are hardly hunted (de Boer and others 2004, figure 1 [S]); the rest [U].
        fright: Some(Fright { half: 3_240, strange_pm: 600, run: 80 }),
        // 300 m (store, `allometry-and-life-history.md` §6.3; capped near 300 m).
        range_patches: 9, places: 24,
        // 5.6 days [S: `brain::faded`].
        place_half_ticks: Some(32_256),
        settles_when_starving: true, danger_to_cover_pm: 400, quarters: None,
    },
    // Mature at 14 months; about 15 years; one litter, usually of 2, in mid-May to June after delayed implantation [all U].
    family: Family {
        mature_d: 425, max_age_d: 15 * 365, first_litter: (1, 3), litter: (1, 3), broods: 1, gestation_d: 290, birth_from_d: 130, birth_to_d: 175,
        breed_fat_pm: 400, mate_cm: 50_000, // [U]
        born_lean_mg: 375_000, born_fat_mg: 30_000,
        // **[approx]** No curve from birth to grown was found. It rests on 148 g a day in the first month and growth that slows from birth on
        // (Portier et al. 2000, enclosures [S]); fawns of 13.8 kg against adults of 21.5 over their first autumn and winter (König et al. 2023,
        // Table 7 [S]); 14 to 17 g a day from October to March (Hewison et al. 2002 [S, abstract]); and over nine tenths grown by a year and a half
        // (2022 preprint [S, second-hand]). Taken as 1.6, 6.0, 14.0, 16.3, 22.5 and 25 kg.
        grown_pm: &[(0, 0), (30, 188), (150, 530), (300, 628), (547, 893), (730, 1000)],
        wean_d: 90, follow_d: 180, // twice the weaning age [U]
        nest_d: 0,
        // Hiding lasts the first one to two months, closest in the first two or three weeks (Baur et al. 2023, *Ecol. Evol.* [S]); then it follows
        // its mother. (Fawns once grazed and trotted after her from birth, so no fox ever caught one.)
        lie_up_d: 45, graze_hidden_d: 18, dusk_fed: false,
        // [D: none of 28 watched fox searches found a fawn, so at most about 1 in 10 does (Jarnemo 2004, thesis summary); a search of about 500 m
        // [U] through the 6 ha in which a doe's fawn may lie then sweeps at most about 6 m each side.]
        young_scent_cm: 500,
        // What foxes and hunger, both modelled, leave over:
        // - fawns to 8 weeks: starvation, chill, disease and accidents take about 10 % of newborn ungulates
        //   where predators are present (Linnell et al. 1995, in Jarnemo 2004 [S, thesis]); 22 of 216 marked
        //   fawns at Ekenäs, Sweden (the same [S]): 1,880 ppm a day over 56 days [D]. Foxes took another 42 %
        //   there, 85 % of it before 30 days old; that must come from the foxes in the valley, not from here;
        // - older: adult survival where roe were not shot was 0.93 a year for does and 0.82 for bucks
        //   (Gaillard et al. 1993, as cited in 2003 [U]); their mean, 0.875, is 366 ppm a day [D]. From 8
        //   weeks to a year the adult rate stands in [U]. Radio-collared roe near Białowieża survived at
        //   0.77 as adults and 0.53 as young, but nearly half those deaths were poaching (2017, *Mammal
        //   Res.*, doi:10.1007/s13364-017-0308-2 [V]), which the valley doesn't have.
        other_deaths_d: [56, 365, 365], other_deaths_ppm: [1_880, 366, 366, 366], hunters: &[],
        // D 10, f 0.13, L 4 km, yearlings in April–June (Wahlström & Liberg 1995 [S]).
        edge: Edge { per_km2_milli: 10_000, leave_km2_milli: 1_300, far_m: 4_000, from_d: 90, to_d: 181, age_d: 365, male_pm: 500 },
    },
    look: Look {
        length_mm: 1_150,
        // 69–70 cm at the withers (the spine's joint plus the back's radius), the croup a little higher (74), chest 29 deep, trunk 65, neck 25,
        // head 20, thin cannons, the tail all but hidden.
        skeleton: Some(Skeleton {
            shoulder: 555, hip: 575, half: 205, fore: [145, 185, 170], hind: [190, 220, 190], top_drop: 50, top_side: 50,
            neck: 1_100, neck_fwd_pc: 230, neck_up_pc: 95, head: 190, tail: 25, lying: 145,
            body_r: [(120, 140), (140, 135)], neck_r: [(75, 45), (42, 48)], head_r: (50, 26), tail_r: [(18, 12), (12, 8)],
            fore_r: [(50, 28), (24, 15), (13, 12)], hind_r: [(72, 36), (30, 16), (14, 12)],
        }),
        // Ears ~13 cm; the tail all but hidden. (A buck's antlers go by the day of the year: `draw::roe_antlers`.)
        shape: Shape { tail: 8, ears: 160, ..Shape::PLAIN },
        // Only going down on its knees first is sourced.
        lie_down_ms: (1_500, 1_100),
        game: GameLook { shape: Shape::PLAIN, fur: [138, 98, 62] }, // DIFFERS: shape, and a coat that never changes
    },
    can: Can { holds_territory: false, dens: false, caches: false, defends_young: true },
    marks: Marks { lives_in: [false, true, true, true, true], per_km2_milli: (4_500, 74_000), range_milli: (300, 2_000), spread_pm: 600, most_over_least: Some(5) },
};
