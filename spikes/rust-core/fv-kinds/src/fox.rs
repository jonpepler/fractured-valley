//! Red fox, *Vulpes vulpes*.

use crate::*;

pub static FOX: Kind = Kind {
    id: 2, name: "red fox",
    // 6 kg [U]; top speed 48–72 km/h [V, Hirt 2017]; walking 6.0 J/(kg·m), 36 J/m [D].
    body: Body {
        plan: Plan::Quadruped, mass_g: 6_000, lean_mg: 1_500_000, fat_min_mg: 60_000, fat_max_mg: 900_000, starve_lean_pm: 750,
        // Free foxes burned 2,328 kJ a day (males, 5.6 kg) and 1,681 (females, 5.4 kg), moving about included (doubly labelled water, autumn, New
        // South Wales: Winstanley et al. 2003, *Mammal Rev.* 33 [S, abstract]): 2,140 for 6 kg by mass^0.75 [D]. At rest 907 kJ a day at 4.05 kg
        // (Klir & Heath 1992, in Careau et al. 2007, *J. Mammal.* 88: 394-400 [S]): 1,220 for 6 kg [D], 570 per mille. What is left, less 5 km of
        // walking, over ten hours up (`brain::HUNT_H_DAY`, itself [U]): 1,380 per mille [D]. (It paid 2,860 a day, by a formula for all mammals,
        // awake at rest and hunting alike, and its walking on top.)
        field_j_day: 2_140_000, burn_pm: [570, 570, 1380],
        burn_month_pm: EVEN, // [a named gap: not looked for]
        // The least for a dog, 2.62 g/kg^0.75 (NRC 2006 [S]), at 6 kg [U for foxes].
        protein_mg_day: 10_000,
        walk_mj_cm: 360, walk_cm: 1_800, forage_cm: 600, run_cm: 19_500,
        // Chest 34 [D: foxes start to wallow at 20 cm (Halpin & Bissonette 1988 [S, second-hand]), the wrist joint in deer, 58 % of the chest height
        // (Parker et al. 1984 [S])]. Sinks 4 (Pozzanghera et al. 2016, *Can. J. Zool.* 94: 697-705 [S, read]: red fox prints in Alaska 4.1 ± 0.2 cm
        // deep, in snow of 28-44 cm on average; where they walked, which leans to firm snow). (It was 20, the deepest prints of Halpin & Bissonette
        // 1988, not the usual ones: foxes then paid 2.9 times as much to walk, and starved within a fortnight of the first deep snow.)
        chest_cm: 34, sink_cm: 4,
        game: GameBody {
            mass_g: 6_000, fat_g: 450, height_mm: 500, leg_mm: 300, step_up_mm: 300, step_down_mm: 600,
            moves: Moves::Legs {
                spine_mm: 350, half_width_mm: 50, fore_share_pm: 300, max_stride_mhz: 0,
                gaits: &[Rung { gait: Gait::Walk, from_froude_pm: 0, down_pm: [800, 600] }, Rung { gait: Gait::Trot, from_froude_pm: 350, down_pm: [600, 350] },
                    Rung { gait: Gait::Rotary, from_froude_pm: 2_500, down_pm: [380, 200] }],
            },
            blood: Blood::Dog,
        },
    },
    food: Food {
        // A small-mammal, lagomorph and carrion generalist that also eats fruit.
        //
        // Earthworms and fruit: where they are to be had, they are main foods. Around Oxford earthworms were the single largest food on Boar's Hill
        // and fruit on a farm (Macdonald 1987, *Running with the Fox* [S, via a review]); worms were 12.5–34.4 % of Bristol cubs' diet by mass in
        // July, with rain (Soulsbury et al. 2008 [V]); in game-keepered southern English farmland rodents, fruit and invertebrates were each 10 % or
        // less (Reynolds & Tapper 1995, *Wildl. Biol.* 1 [S abstract]). Weights worms 700, fruit 500 [U].
        //
        // Rabbits (`world::RABBIT_*`): in lowland Britain the main prey, with hares: medium mammals were 50–75 % of winter prey mass (Webbon et al.
        // 2006, *Mammal Rev.* 36: 85–97 [V abstract]) and 74 % of the year's on a southern English farm, mainly rabbits (Baker et al. 2006 [V]);
        // weight 900, as voles [U].
        diet: Diet { voles: 900, insects: 300, worms: 700, rabbits: 900, fruit: 500, carrion: 800, prey: &[(0, 400), (1, 600), (3, 50)], ..Diet::NOTHING },
        gut_mg: 300_000, bite_mg: 1_000, gut_half_ticks: 1_000,
        // It digests fruit far worse than meat, about 51 % against 89 % for mice (Jaslow 1987 [S]).
        keeps_meat_pm: 850, keeps_plant_mean_pm: 500, keeps_plant_pm: [500; 12],
        // None: a culpeo fox fed only fruit lost more nitrogen than it ate (apparent digestibility -18 %, one animal; Silva et al. 2005).
        fruit_protein_pm: 0,
        // Voles ~0.1 g/m² [U, fitted to a fox mousing most of its active night]; insects [U].
        half_mg: [0, 0, 0, 6_400, 3_200],
        // Voles 10 min, insects 30 min [U: a mousing fox listens, pounces and moves on; voles that escape a pounce keep to cover (Macdonald 1987
        // [S], qualitative)].
        search_ticks: [1, 1, 1, 40, 120],
        forbs_pm: 0, quality_pm: [EVEN; 3],
    },
    mind: Mind {
        think_every_ticks: 2, reactivity_pm: 600, aggression_pm: 400, sight_cm: 15_000,
        // Nocturnal.
        drowsy_pm: [200, 200, 200, 200, 300, 500, 700, 800, 800, 800, 800, 800, 800, 800, 800, 800, 700, 500, 300, 200, 200, 200, 200, 200],
        sleeps_by_daylight: false, sleep_law: true, light_sleeper: false,
        fears_pm: &[], bolt_cm: 0,
        fright: None, // [labelled gap]
        // 300 m (store, `allometry-and-life-history.md` §6.3; capped near 300 m). Places for a range of about 2 km² with one every 200 m or so, its
        // den and its caches [U].
        range_patches: 9, places: 60, place_half_ticks: None,
        // Its average falls with its luck, and with the bar dropped starving foxes sat out their last days on the poor ground that was starving them.
        settles_when_starving: false,
        danger_to_cover_pm: 100,
        // [U, all of it] Legs of 10 to 24 m, turning up to 67 degrees between them, off its own track of the last half day by 4 m.
        quarters: Some(Quarters { leg_cm: (1_000, 2_400), turn: 3, keep_ticks: 2_880, near_cm: 400 }),
    },
    // 4–5 cubs born late March after 52 days [U]; mature at 10 months [U].
    family: Family {
        mature_d: 300, max_age_d: 10 * 365, first_litter: (3, 6), litter: (3, 6), broods: 1, gestation_d: 52, birth_from_d: 75, birth_to_d: 110,
        breed_fat_pm: 300,
        // 3 km [D]: in the breeding season dog foxes make trips into neighbouring territories to mate, longer than their other travels [S: Soulsbury
        // et al. 2011, J. Mammal. 92: 190-199, abstract]; the middle of the next 4 km² territory is 2.3 km off, and males' mean dispersal is 4.7-13.7
        // km in Wales [S: Lloyd, in Forestry Commission Technical Paper 23]. (At 500 m a well-fed pair that kept 575-1,180 m apart all season had no
        // cubs.)
        mate_cm: 300_000,
        born_lean_mg: 25_000, born_fat_mg: 2_000,
        // 100 g at birth; cubs of 23 to 30 days 1.3 kg; then the middle of the male and female lines for 178 wild Danish young, to their weight at a
        // year, 6.55 kg (Pagh et al. 2018, Table 1 [S]).
        grown_pm: &[(0, 0), (27, 194), (100, 561), (211, 899), (248, 1000)],
        wean_d: 60, follow_d: 120, // twice the weaning age [U]
        // Cubs stay below ground about 3–4 weeks, are fed solids from about 4 weeks and provisioned to about 3–4 months [U: Macdonald 1987; Harris &
        // Baker 2001]; they keep by the earth until weaned. (They trotted after the vixen from the day they were born.)
        nest_d: 28, lie_up_d: 60, graze_hidden_d: 28, dusk_fed: false,
        young_scent_cm: 2_000, // [U; nothing hunts them]
        // Under a year 1,213, older 1,496 [D]: what brings a year's survival, hunger included, to 0.435
        // and 0.555, the means of the two populations without fox control in Devenish-Nelson's life tables
        // (Durham thesis, Table 4.1 [S, read]): Bristol 0.48, then 0.54, 0.53, 0.51 (Harris & Smith 1987), and
        // unhunted rural Australia 0.39, then 0.65, 0.92, 0.18 (Marlow et al. 2000). Those are 0.832 and 0.589
        // deaths a fox a year from all causes. Hunger, which is modelled, made 0.389 and 0.043 of them here:
        // 0.376 and 0.037 in 16 valleys without snow (59 fox-years, 13 deaths), 0.660 and 0.164 in 7 through the
        // hard winter of 1962/63 (27 fox-years, 12 deaths), weighted 20 to 1 as that winter is in the record
        // (runs fox24, 24 December 2026; most were cubs whose parents had died). Set once from those runs. In
        // Bristol most deaths were on roads, which stand in here for mange, fights and accidents [U]. (With no
        // rate, all young lived to spring and 2.3-3.1 foxes a km² wintered, against 0.2-2.2 by landscape in
        // rural Britain (Webbon et al. 2004 [S, abstract]).)
        other_deaths_d: [60, 365, 365], other_deaths_ppm: [1_213, 1_213, 1_496, 1_496], hunters: &[],
        // D 1.5, f 0.6, L 5 km, young (2 males to 1 female) September–February (Harris & Trewhella 1988 [S]).
        edge: Edge { per_km2_milli: 1_500, leave_km2_milli: 900, far_m: 5_000, from_d: 244, to_d: 59, age_d: 200, male_pm: 667 },
    },
    look: Look {
        length_mm: 680, // its 0.4 m brush not counted
        // 37 cm at the shoulder, chest 18 (with fur), trunk 43, slim legs ~half the shoulder height below the chest, head 16.5, brush 40.
        skeleton: Some(Skeleton {
            shoulder: 280, hip: 280, half: 130, fore: [95, 100, 72], hind: [105, 110, 78], top_drop: 35, top_side: 34,
            neck: 550, neck_fwd_pc: 280, neck_up_pc: 85, head: 130, tail: 390, lying: 80,
            body_r: [(80, 90), (90, 88)], neck_r: [(55, 38), (36, 42)], head_r: (42, 16), tail_r: [(38, 56), (56, 26)],
            fore_r: [(30, 17), (13, 10), (10, 9)], hind_r: [(45, 22), (16, 11), (10, 9)],
        }),
        // Pointed ears ~9 cm; the brush ~0.4 m, bushy.
        shape: Shape { tail: 190, ears: 190, bushy_tail: true, ..Shape::PLAIN },
        lie_down_ms: (500, 400),
        game: GameLook { shape: Shape { bushy_tail: true, ..Shape::PLAIN }, fur: [176, 92, 42] }, // DIFFERS: shape, and a coat that never changes
    },
    // Caching: Macdonald 1976, *Z. Tierpsychol.* 42: 170–185 [V abstract] (`sim::CACHE_LOAD_MG`).
    can: Can { holds_territory: true, dens: true, caches: true, defends_young: false },
    marks: Marks { lives_in: [false, true, true, true, true], per_km2_milli: (500, 3_000), range_milli: (500, 10_000), spread_pm: 800, most_over_least: None },
};
