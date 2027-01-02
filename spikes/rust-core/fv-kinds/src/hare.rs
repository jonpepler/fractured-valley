//! Brown hare, *Lepus europaeus*.

use crate::*;

pub static HARE: Kind = Kind {
    id: 1, name: "brown hare",
    // 3.8 kg [U]; top speed 70 km/h [V, Hirt 2017]; walking 7.1 J/(kg·m), 27 J/m [D].
    body: Body {
        plan: Plan::Quadruped, mass_g: 3_800, lean_mg: 950_000, fat_min_mg: 40_000, fat_max_mg: 380_000, starve_lean_pm: 750,
        // At rest 990 kJ a day, 0.54 ml of oxygen a g an hour in five adults from southern France (Kronfeld & Shkolnik 1996 [S, second-hand]). A
        // whole day twice that, 1,980: free snowshoe hares burned 2.04 times their resting rate in winter and 1.94 in autumn (doubly labelled
        // water, Yukon: Sheriff et al. 2009, *Can. J. Zool.* 87 [S, abstract]); none measured in brown hares. Up eleven hours [U], less 5 km of
        // walking [U]: 1,440 per mille [D].
        field_j_day: 1_980_000, burn_pm: [500, 500, 1440],
        burn_month_pm: EVEN, // [a named gap: not looked for]
        // Rabbits' need for maintenance, 497 mg digestible N/kg^0.75 (growing rabbits, nitrogen retained against eaten [S, abstract]), at 3.8 kg [U
        // for hares]. Snowshoe hares held their weight from 6 g digestible protein/kg^0.75, twice this (Balluffi-Fry et al. 2025 [S, full text]),
        // but that was in a Yukon winter and counts protein burnt for energy.
        protein_mg_day: 8_500,
        walk_mj_cm: 270, walk_cm: 1_500, forage_cm: 200, run_cm: 27_000,
        // Chest 22 [U]. Sinks 10 [U: broad furred feet; labelled gap: a source is to be found, since it sets who starves in a hard winter: a hare
        // pays twice as much to walk at this depth].
        chest_cm: 22, sink_cm: 10,
        game: GameBody {
            mass_g: 3_500, // DIFFERS: 8 hares, 3454 ± 500 g (Williams, Payne & Wilson 2007, J Anat 210: 472–490)
            fat_g: 190, height_mm: 500, leg_mm: 240, step_up_mm: 300, step_down_mm: 600,
            // (Its top speed DIFFERS too: `fv_body::HARE_TOP_SPEED`, 19 m/s, for 18 in `run_cm`.)
            moves: Moves::Legs {
                spine_mm: 300, half_width_mm: 45, fore_share_pm: 200, max_stride_mhz: 4_500,
                gaits: &[Rung { gait: Gait::Hop, from_froude_pm: 0, down_pm: [550, 400] }, Rung { gait: Gait::HalfBound, from_froude_pm: 1_000, down_pm: [400, 250] },
                    Rung { gait: Gait::Rotary, from_froude_pm: 8_000, down_pm: [250, 120] }],
            },
            blood: Blood::Deer,
        },
    },
    // A grazer.
    food: Food {
        diet: Diet { grass: 900, browse: 100, shoot: 400, bark: 300, seed: 500, ..Diet::NOTHING },
        gut_mg: 150_000, bite_mg: 200, gut_half_ticks: 600,
        keeps_meat_pm: 0, keeps_plant_mean_pm: 550, keeps_plant_pm: [550; 12],
        fruit_protein_pm: 33,
        // 5, 2.5 and 2.5 g/m² [U, fitted to a winter's night of feeding]. (Cut to a quarter with search depletion, `world::Searched`.)
        half_mg: [320_000, 160_000, 160_000, 0, 0],
        search_ticks: [480, 240, 240, 1, 1], // grass 2 h, browse and seed 1 h [U]
        forbs_pm: 0, quality_pm: [EVEN; 3],
    },
    mind: Mind {
        think_every_ticks: 4, reactivity_pm: 850, aggression_pm: 200, sight_cm: 20_000,
        // Nocturnal.
        drowsy_pm: [300, 200, 200, 200, 300, 500, 700, 800, 800, 800, 800, 800, 800, 800, 800, 800, 700, 500, 300, 200, 200, 200, 200, 300],
        sleeps_by_daylight: false, sleep_law: true, light_sleeper: true,
        fears_pm: &[(2, 150)], bolt_cm: 3_500,
        // 70 m, on farmland (Mayer and others 2025 [S: a preprint]); the rest [U].
        fright: Some(Fright { half: 5_600, strange_pm: 600, run: 80 }),
        // 200 m (store, `allometry-and-life-history.md` §6.3).
        range_patches: 6, places: 24, place_half_ticks: None,
        settles_when_starving: true, danger_to_cover_pm: 400, quarters: None,
    },
    family: Family {
        // Mature at 7–8 months; 42 days' gestation [U].
        mature_d: 225, max_age_d: 12 * 365, gestation_d: 42,
        // (Sources in the store's `research/wildlife-2026-12-22/hare-demography-sources.md`.) The first litter of the year averages 1.37–1.64
        // leverets, the second and third 2.39–2.67, the fourth 1.4–2.0, range 1–5 (Hansen 1992, *Acta Theriol.* 37: 27–40, Table 3, 208 litters,
        // Funen [S]): first litter 1–2 (mean 1.5), later 2–3 (mean 2.5). First births mid-February, last by the end of September (the same). At most
        // 3–4 litters a year, 1.9–2.5 per female on average (the same): `broods` 4 is the cap; the mean comes from condition (`breed_fat_pm`, no
        // source) and the season.
        first_litter: (1, 2), litter: (2, 3), broods: 4, birth_from_d: 45, birth_to_d: 273,
        breed_fat_pm: 300, mate_cm: 50_000, // [U]
        born_lean_mg: 30_000, born_fat_mg: 3_000,
        // 107 g at birth, then the daily gains of 30 marked young followed in a 21 ha enclosure: 17, 32.5, 25, 22.5, 20, 20, 17.5, 12.5, 10, 5, 4 and
        // 2 g in each 20 days (Pielowski 1971, Table 1 [S]).
        grown_pm: &[(0, 0), (20, 90), (40, 263), (60, 396), (80, 516), (120, 729), (140, 822), (160, 888), (180, 941), (200, 968), (220, 989), (240, 1000)],
        // The doe comes to suckle them once a day, around dusk, weaning them at about 4 weeks [S: Voigt & Siebert 2020; U: Broekhuizen & Maaskamp
        // 1980, *J. Zool.* 191, not read]. **It never follows its mother:** tagged leverets were "usually alone after they had left their place of
        // birth"; the litter met her for about three minutes a night, some two hours after sunset, until weaning in the fifth week (Voigt & Siebert
        // 2019, *PLoS ONE* 14: e0222205 [S, read]: 394 leverets, 122 tagged, Lower Saxony). (Walked after her to 60 days, leverets fed where she had
        // just grazed: 21 of about 700 starved at 36 to 58 days in four valleys, beside a mother in good condition.)
        wean_d: 30, follow_d: 30, nest_d: 0,
        // In its form to weaning; on milk alone at first, solid food from about 2–3 weeks [U].
        lie_up_d: 30, graze_hidden_d: 18, dusk_fed: true,
        // [U, and far too much: foxes find meat lying on the ground from some 2 m, dogs leverets from 0.3 m (Österholm, Tinbergen, and a dog's trial
        // of 2020: R). To be mended by 31 January 2027: `brain::SCENT_CM`.]
        young_scent_cm: 2_000,
        // Sources: store `research/wildlife-2026-12-22/hare-demography-sources.md`.
        // - leverets, 0–30 days: 22 900 [D]. Survival to day 28 is 0.37 (Voigt & Siebert 2020, *Eur. J.
        //   Wildl. Res.* 66: 67, 229 radio-tagged leverets [S]): a hazard of 0.0356 a day. Of known
        //   deaths 79 % were predation, 12 % farm machinery, 10 % unknown (disease, hypothermia) [S];
        //   the fox made 5 of 16 identified kills (marten 3, buzzard 3, cat 2, crow, two owls) [S]. Less
        //   the fox's share of predation and the machinery (the valley has none): 0.0356 × (0.79 × 11/16
        //   + 0.10) = 0.0229 a day, 28-day survival 0.53 from these causes alone. (Karp & Gehr 2020,
        //   *Wildl. Biol.* wlb.00645 [V], found 0.94 a day, a higher hazard: this is the milder figure.)
        // - juveniles, 30–120 days: 4 100 [D]. Birth-to-autumn survival is 0.11–0.29 (Marboutin et al.
        //   2003 [V]; Schai-Braun et al. 2019 [S]; Goszczyński & Wasilewski 1992 [S]), about 0.2: with
        //   0.37 to day 28, 0.54 from then to autumn (about 120 days on, D), 0.0051 a day; the fox made
        //   20 % of young hares' deaths (Goszczyński & Wasilewski 1992 [S]): 0.0041 a day less it. From
        //   2–3 months juveniles survive about as adults do (Voigt & Siebert 2020, reviewing Marboutin
        //   et al. 1990 [S]).
        // - adults (and juveniles from 120 days): 1 260 [D]. Adult annual survival without hunting is
        //   0.51–0.59 (Olesen & Asferg 2006 review [S]; Marboutin & Hansen 1998 [V]): 0.55, a hazard of
        //   0.0016 a day; the fox made 23 % of all annual deaths (Goszczyński & Wasilewski 1992 [S]):
        //   0.0013 a day less it, about 3.7 % a month.
        other_deaths_d: [30, 120, 120], other_deaths_ppm: [22_900, 4_100, 1_260, 1_260],
        // **A line each, gone when the animal arrives.** Of 16 kills of tagged leverets with a known hunter (Voigt & Siebert 2020 [S]; the other
        // five were a fox's, which ours must make for themselves). **One to three kills a line, on German ploughland: thin.** `ppm`: the hazard of
        // 0.0356 a day, times the 79 % of deaths that were predation, by its share of the 16 [D].
        //
        // The rest of the 22,900, 3,564, is "unknown": disease, cold, unexplained [S]. Those leave a carcass. Named gaps: some may have starved,
        // which is modelled; cold and wet should kill through the body's own heat books; a leveret out feeding faces the same chance as one lying
        // still (the nearest figure: 87 % alive at 7 days in concealed forms, 19 % in open ones, the same paper). The cat was a domestic one and
        // stands for a wildcat [U]. No stoat or weasel was among the 16. From 30 days on no hunters are told apart, and every body stays [gap].
        hunters: &[
            Hunter { name: "marten", kills: 3, ppm: 5_273 },
            Hunter { name: "buzzard", kills: 3, ppm: 5_273 },
            Hunter { name: "cat", kills: 2, ppm: 3_516 },
            Hunter { name: "owl", kills: 2, ppm: 3_516 },
            Hunter { name: "crow", kills: 1, ppm: 1_758 },
        ],
        // D 20, f 0.2 [U], L 1.7 km [U], juveniles July–October (Avril et al. 2014 [V]).
        edge: Edge { per_km2_milli: 20_000, leave_km2_milli: 4_000, far_m: 1_700, from_d: 182, to_d: 304, age_d: 120, male_pm: 600 },
    },
    look: Look {
        length_mm: 580,
        // 26 cm at the shoulder standing, 32 at the hip, long hind legs and feet (15 cm); at rest it sits on its haunches (fv-draw's crouch, from
        // its long ears), shoulder ~20, rump ~24, head ~30.
        skeleton: Some(Skeleton {
            shoulder: 195, hip: 235, half: 135, fore: [60, 75, 45], hind: [95, 115, 120], top_drop: 30, top_side: 32,
            neck: 220, neck_fwd_pc: 240, neck_up_pc: 90, head: 100, tail: 55, lying: 65,
            body_r: [(78, 72), (72, 62)], neck_r: [(48, 38), (36, 40)], head_r: (40, 24), tail_r: [(32, 32), (32, 26)],
            fore_r: [(17, 12), (10, 8), (8, 7)], hind_r: [(40, 20), (16, 10), (10, 8)],
        }),
        // Ears ~10 cm from the notch; the scut 7–11 cm; a short neck when sitting.
        shape: Shape { neck: 70, tail: 50, ears: 230, ..Shape::PLAIN },
        lie_down_ms: (500, 400),
        game: GameLook { shape: Shape { ears: 250, tail: 30, legs: 140, ..Shape::PLAIN }, fur: [160, 122, 80] }, // DIFFERS: shape, and the coat
    },
    can: Can { holds_territory: false, dens: false, caches: false, defends_young: false },
    marks: Marks { lives_in: [false, true, true, false, false], per_km2_milli: (3_000, 70_000), range_milli: (100, 500), spread_pm: 1_000, most_over_least: Some(20) },
};
