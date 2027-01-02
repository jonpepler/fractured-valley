//! Great tit, *Parus major*.

use crate::*;

pub static TIT: Kind = Kind {
    id: 3, name: "great tit",
    // 18 g [U].
    body: Body {
        plan: Plan::Bird, mass_g: 18, lean_mg: 4_500, fat_min_mg: 200, fat_max_mg: 2_000, starve_lean_pm: 800,
        // 75 kJ a day [D, Nagy bird equation, coefficient U]; it holds its flying (`walk_mj_cm` is 0). At night 0.68 W, 59 kJ a day (five females
        // with young, Netherlands [S, abstract]): 790 per mille. By day while feeding young it should burn more: 77-95 kJ a day measured [labelled
        // gap]. DIFFERS: the game's body rests at about half this (`rest_mw`).
        field_j_day: 75_000, burn_pm: [790, 1000, 1000],
        burn_month_pm: EVEN, // [a named gap: not looked for]
        // 430 mg N/kg^0.75, omnivorous birds (Robbins 1993 [S]), at 18 g.
        protein_mg_day: 130,
        walk_mj_cm: 0, walk_cm: 13_500, forage_cm: 300, run_cm: 13_500, // DIFFERS: 9 m/s, for the game's 6 (`cruise_mm_s`)
        chest_cm: 0, sink_cm: 0,
        game: GameBody {
            mass_g: 18, fat_g: 1, height_mm: 100, leg_mm: 30, step_up_mm: 100, step_down_mm: 300,
            moves: Moves::Wings { length_mm: 140, span_mm: 240, hop_mm: 60, hop_down_pm: 400, cruise_mm_s: 6_000, flap_mhz: 22_000, flap_ticks: 4, bound_ticks: 2, rest_mw: 340, flight_x: 28 },
            blood: Blood::Deer, // [a stand-in: no bird's was looked for]
        },
    },
    // Insects in the breeding season, seeds and mast in winter.
    food: Food {
        diet: Diet { seed: 700, insects: 900, ..Diet::NOTHING },
        gut_mg: 1_500, bite_mg: 20, gut_half_ticks: 120,
        keeps_meat_pm: 800, keeps_plant_mean_pm: 700, keeps_plant_pm: [700; 12],
        fruit_protein_pm: 33,
        // Mast 10 g/m² [U, fitted to foraging most of the winter daylight]. Insects 3,840 [D]: at the 960 mg a tile of small bugs and spiders in a
        // February wood it gets 4 mg a tick, as of seed (`sim::SEED_MG_TICK`: winter days are spent feeding on both), and at the caterpillar peak
        // (37 g a tile) nine tenths of a full bite, a caterpillar in the bill each tick.
        half_mg: [0, 0, 640_000, 0, 3_840],
        // 15 min [U: tits search a tree's twigs, bark and leaf litter for minutes, then move on with the flock (Gibb 1954 [S], qualitative)].
        search_ticks: [1, 1, 60, 1, 60],
        forbs_pm: 0, quality_pm: [EVEN; 3],
    },
    mind: Mind {
        think_every_ticks: 8, reactivity_pm: 700, aggression_pm: 250, sight_cm: 5_000,
        // Diurnal.
        drowsy_pm: [900, 900, 900, 900, 800, 400, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 200, 500, 800, 900, 900, 900, 900],
        sleeps_by_daylight: true,
        // Not yet [labelled gap]: wild ones sleep the whole of a winter's night (99 % of it from first sleep to last, 5 % of that awake: Stuber
        // 2014, thesis, LMU Munich, chapters 3 and 5 [S]). By people's levels one would sit up half of it.
        sleep_law: false,
        light_sleeper: false,
        fears_pm: &[(2, 150)], bolt_cm: 500,
        fright: None, // [labelled gap]
        // 100 m (store, `allometry-and-life-history.md` §6.3).
        range_patches: 3, places: 24, place_half_ticks: None,
        settles_when_starving: true, danger_to_cover_pm: 400, quarters: None,
    },
    // One clutch of 6–12 laid late April, 14 days' incubation folded into `gestation_d` [U]; breeds at one year.
    family: Family {
        mature_d: 300, max_age_d: 9 * 365, first_litter: (6, 12), litter: (6, 12), broods: 1, gestation_d: 14, birth_from_d: 120, birth_to_d: 160,
        breed_fat_pm: 300, mate_cm: 50_000, // [U]
        born_lean_mg: 400, born_fat_mg: 20,
        grown_pm: &[(0, 0), (15, 1000)], // `body::NEST_GROW_D`
        // Days in the nest, and 20 after: radio-tagged families stayed together, with no juvenile dispersal, for the first 20 days after fledging
        // (Naef-Daenzer, Widmer & Nuber 2001, *J. Anim. Ecol.* 70: 730–738; Naef-Daenzer & Grüebler 2008, *Ardea* 96: 299–303 [S, abstracts]);
        // fledglings spend 10–32 days in the family group, fed by both parents (Verhulst & Hut 1996, *Anim. Behav.* 51: 957–966 [S, as cited]).
        // Then they join local flocks. It is fed as long as it follows: fed to 35 days only, fledglings trailed their mother unfed for four days
        // more, and in full valleys 60 of some 250 starved at just that age.
        nest_d: 19, wean_d: 39, follow_d: 39,
        lie_up_d: 0, graze_hidden_d: 18, dusk_fed: false, young_scent_cm: 2_000, // [not used: they don't lie up]
        // By age after hatching:
        // - 19 to 39 days, the 20 out of the nest with its parents: 31,700 [D]: 47 % of 342 marked young great and
        //   coal tits died in that time, mostly to predators (Naef-Daenzer, Widmer & Nuber 2001, *J. Anim. Ecol.* 70:
        //   730-738 [S, abstract]). They lost 5-10 % a day in the first four; here the rate is even [labelled];
        // - then to a year: 2,970 [D]: 0.38 survive their first year by British ringing recoveries (BTO BirdFacts [S]),
        //   which do not count a bird that moved away as dead. Taken from 39 days on [U: the age it starts at is not
        //   given]. The two together leave 0.20 of fledglings alive at a year; of 5,192 ringed as nestlings in Spain
        //   0.152 were found again, some of the rest having moved (2016, *Ecol. Evol.*, doi 10.1002/ece3.2192 [S, abstract]);
        // - older: 1,640 [D]: 0.542 of adults survive a year (BTO [S]).
        //
        // All causes, less the hunger the valley shows by itself (0.04 a bird a year from 19 to 39 days, 0.00 to a year,
        // about 0.01 after: runs fox24, 16 valleys). (It was 1,057 at every age, sparrowhawks alone: three quarters of the
        // young lived to spring, and breeding tits trebled in a year.) Whole nests lost to weasels and
        // woodpeckers are left out [labelled gap].
        other_deaths_d: [19, 39, 365], other_deaths_ppm: [0, 31_700, 2_970, 1_640], hunters: &[],
        // D·f 39 (fitted to Wytham's 40–47 % immigrant breeders, Szulkin & Sheldon 2008 [V]), L 0.66 km, juveniles July–October (density outside
        // assumed 200/km² in breeding season [U]).
        edge: Edge { per_km2_milli: 200_000, leave_km2_milli: 39_000, far_m: 660, from_d: 182, to_d: 304, age_d: 60, male_pm: 450 },
    },
    look: Look {
        length_mm: 140, // beak to tail [U]
        skeleton: None,
        // Short legs, no neck to speak of, a round body, tail ~6 cm of 14 cm.
        shape: Shape { legs: 80, neck: 60, ears: 0, girth: 115, ..Shape::PLAIN },
        lie_down_ms: (0, 0),
        game: GameLook { shape: Shape::PLAIN, fur: [0xe4, 0xd0, 0x3c] }, // (feathers) DIFFERS: shape
    },
    // Territory 0.3–2.3 ha.
    can: Can { holds_territory: true, dens: false, caches: false, defends_young: false },
    marks: Marks { lives_in: [false, false, false, true, true], per_km2_milli: (50_000, 300_000), range_milli: (300, 2_300), spread_pm: 1_000, most_over_least: None },
};
