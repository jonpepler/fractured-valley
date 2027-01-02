//! **The ecology valley (a labelled stand-in, design note §3).** A 2D valley on 8 m tiles with a
//! stream, meadow, open ground, scrub and broadleaf wood; plant tissue per tile with seasonal
//! regrowth from an uneatable reserve; vole and insect fields (ruling R1); dung, litter and
//! carcasses that decay to the air (the WO22 stand-in).
//!
//! Everything here is "world truth": minds never read it. Integers only; chance only from
//! `hash(seed, …)`. All plant and field updates run once a day at midnight.

use crate::sim::RABBIT_KILL_R;
use crate::units::*;
use fv_mind_lab::rng::hash;
use fv_rot_rates::{self as rates, maggots};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Habitat { Water = 0, Meadow = 1, Open = 2, Scrub = 3, Wood = 4 }
pub const HABITATS: [Habitat; 5] = [Habitat::Water, Habitat::Meadow, Habitat::Open, Habitat::Scrub, Habitat::Wood];

/// Plant tissues an animal can eat, WO25's summary: grass and forbs, browse (leaves 0–2 m),
/// current-year shoots, bark on thin stems, seed and mast; and fleshy fruit (blackberry, haws,
/// sloes, hips, rowan: kept apart from seed and mast because other animals eat it: foxes, thrushes
/// and roe take fruit, voles and tits take seed, and it ripens and rots on its own calendar).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tissue { Grass = 0, Browse = 1, Shoot = 2, Bark = 3, Seed = 4, Fruit = 5 }
pub const TISSUES: [Tissue; 6] = [Tissue::Grass, Tissue::Browse, Tissue::Shoot, Tissue::Bark, Tissue::Seed, Tissue::Fruit];
pub const NT: usize = 6;

/// Peak standing edible dry mass per habitat and tissue (g/m²) [U: WO25's literature figures —
/// grassland ANPP 300–600 g/m²/yr, browse in reach 10–50 g/m², mast 0–100 g/m²].
///
/// Fruit is not here: `FRUIT_MG_M2`.
pub const PEAK_G_M2: [[i64; NT]; 5] = [
    [0, 0, 0, 0, 0, 0],          // water
    [250, 5, 2, 0, 10, 0],       // meadow
    [180, 2, 1, 0, 15, 0],       // open ground (rough grass, arable stand-in)
    [80, 60, 25, 15, 25, 0] ,    // scrub (bramble, hazel, berries)
    [25, 35, 15, 30, 60, 0],     // broadleaf wood (mast in good years)
];
/// **Fleshy fruit** at its yearly peak (mg dry/m2) by habitat.
/// - Wood 250: five deciduous woods bore 0.5 (Wytham, England, Sorensen 1981), 2.1 (north-west Spain),
///   1.3, 1.3 and 7.4 kg dry/ha (New Jersey), mean 2.5 (Table 2 of Fuentes 1991, below [V]).
/// - Scrub 8,000: 160 and 16 kg dry/ha in two hawthorn, bramble, rose and dogwood scrubs in
///   north-west Spain, one year each (Fuentes 1991, *An. Jard. Bot. Madrid* 49 [V]), mean 88; about
///   80 in general for Mediterranean scrub (Jordano [S]). None found for central Europe.
/// - Open ground 150, for its hedges [D]: managed hedges in England bore about 45,300 t of fresh
///   berries on 402,000 km (Staley et al. 2012, *Agric. Ecosyst. Environ.* [V: 63,488 t is 1.4 times
///   today's; hawthorn, applied to every hedge]), so about 113 kg a km, a third of it dry [U], on
///   some 4 km of managed hedge a km2 (all hedges 6.2 km a km2 in England in 2007, managed ones 402,000
///   of 547,000 km, so 4.6 [S: Countryside Survey, as Hedgelink gives it]). Meadow none.
/// (These were 4,000, 20,000 and 2,000 on no measurement, and foxes ate 95 % fruit all autumn.)
/// Ripe fruit is on offer from late August into winter (Sorensen 1981, Wytham: ripe fruit
/// available to birds from late August to early May [V abstract]).
pub const FRUIT_MG_M2: [i64; 5] = [0, 0, 150, 8_000, 250];
/// Peak standing dry mass of tissue `k` on habitat `h` (mg/m2).
pub fn peak_mg_m2(h: usize, k: usize) -> i64 { if k == Tissue::Fruit as usize { FRUIT_MG_M2[h] } else { PEAK_G_M2[h][k] * MG } }
/// Daily relative growth at full season (per mille of standing mass + reserve term).
pub const GROW_PM: [i64; NT] = [60, 35, 40, 3, 0, 0];
/// Cover (per mille): how hidden an animal is.
pub const COVER: [i32; 5] = [0, 150, 100, 700, 900];
/// Vole field capacity (mg dry per tile; `rulings-sources.md` R1): rough grass 200 voles/ha at
/// 7.5 g dry each = 9,600 mg [V Kielder-range]; meadow and scrub [U]; wood stands in for wood mice
/// [U].
/// Meadow: 5,200 (108/ha), so its yearly peak, about 0.8 of capacity, is the 86 small mammals/ha,
/// mostly common voles, measured at the peak in Swiss grassland cut five or more times a year
/// (Aschwanden et al. 2007 [S, summary]; live trapping, March to July of one year).
pub const VOLE_K: [i64; 5] = [0, 5_200, 9_600, 2_900, 1_500];
/// The side (tiles) of the squares over which what hunters take is set against natural deaths
/// (`Valley::day`): 2 km, so 4 km2, about a fox's home range [U]; a smaller valley is one square.
pub const POOL_TILES: usize = 250;
/// **Caterpillar peak** (mg dry a tile). Wood: 582 mg/m2, the median of 407 yearly peaks under oaks
/// at 14 English sites, 2008-2023, from frass fall (Weir et al. 2026, preprint [S, full text]);
/// Southwood et al. 2004 (below) give about 490 as a lower bound. Taken as dry mass [U: the preprint
/// doesn't say]. A wood tile is taken as all oak canopy [U]. The peaks are very skewed (a quarter
/// above 1,536 mg/m2, a tenth above 8,608); every year here is a median year. Scrub at half of wood
/// and the two grasslands are [U]. (Wood was 120,000, about 1,900 mg/m2, on no measurement.)
pub const INSECT_K: [i64; 5] = [0, 3_000, 2_000, 18_600, 37_200];
/// **Other arthropods** (bugs, beetles, flies, spiders), which the caterpillar field left out:
/// standing stock (mg dry a tile) in late summer, and its share by month (per mille, January
/// first). From pyrethrum knockdown of oak canopies near Oxford, monthly April to October 1980-84,
/// biomass by length (Southwood, Wint, Kennedy & Greenwood 2004, *Eur. J. Entomol.* 101: 43-50
/// [S, full text]). A tree-sample is four 1 m2 trays. On *Q. robur*, read off their Fig. 3:
/// phytophages about 1,950 mg in May, 160 in July and August, 790 over the year; their Table 2
/// puts caterpillars at 46.9 % of the whole fauna's biomass over the year (66.7 % of the
/// phytophages') and 88 % in May. So [D] other arthropods are about 60 mg/m2 in May, and in late
/// summer about 40 of phytophages plus about 80 of predators and the rest: 120. Wood takes 100
/// (6,400 mg a tile); foliage was misted only to 10 m, so it is on the low side. Scrub at half,
/// grass at a sixth, winter at 15 %, March, April, June, September and October to November (a smooth run
/// between the read months), and the return when eaten out (`ARTHROPOD_TURN_PM` of
/// capacity a day) are [U]. Great tits eat them: spiders were about 13 % of nestling prey against
/// 52 % caterpillars in one study [U: from a search summary, not read].
pub const ARTHROPOD_K: [i64; 5] = [0, 1_000, 1_000, 3_200, 6_400];
pub const ARTHROPOD_MONTH_PM: [i64; 12] = [150, 150, 300, 450, 600, 850, 1000, 1000, 800, 500, 300, 150];
pub const ARTHROPOD_TURN_PM: i64 = 30;

/// **Earthworms (ruling R1 allows invertebrate fields; `rulings-sources.md` §1.6).** Stock (mg dry
/// per tile): Knight, Elliott, Anderson & Scholefield 1992 (*Soil Biol. Biochem.* 24: 1511–1517,
/// Devon permanent pasture) measured 71 g/m² on unfertilised and 100 g/m² on fertilised plots
/// [V abstract; fresh mass assumed, U]; at about 16 % dry matter [U] that is 11–16 g dry/m², so a
/// meadow tile holds about 900 g dry; rough grass 600 g, scrub and wood 300 g [U, R1's
/// recommendation].
pub const WORM_K: [i64; 5] = [0, 900_000, 600_000, 300_000, 300_000];
/// Net regrowth toward `WORM_K`, per mille a day at low stock (logistic; R1's 5 ‰ [U]: earthworms
/// are long-lived and slow to replace). They are paid for from dead plant matter (litter, then
/// dung), at ten times the mass made [U: detritivore production about a tenth of what they eat].
pub const WORM_R_PM: i64 = 5;
/// The share of the stock (per mille) out on the surface a damp night, within reach of a fox: R1's
/// 0.5 % [U]. Only on short swards (meadow, open ground), where foxes hunt them by ear
/// (Macdonald 1980, *Z. Tierpsychol.* 52: 171–200 [S: foxes locate surfacing *Lumbricus
/// terrestris* by sound, and surface availability follows rainfall]). Booked per tile per night as
/// `Tile::worms_taken` (reset at midnight, so a night's reach is the same each side of midnight).
pub const WORM_UP_PM: i64 = 5;
/// The chance (per mille) that a night is damp and mild enough for worms to come up, by month
/// [U, a stand-in for weather, which the valley doesn't have: worms surface when the ground has
/// been wet in the last day and is above about 3 °C (R1 [U]); lowland England has rain on about
/// 12–17 days a month (an almanac average [U]); frost shuts the winter months, summer drought the
/// high summer, so spring and autumn are the worming seasons]. In the Bristol fox study
/// (Soulsbury, Iossa, Baker & Harris 2008, *Proc. R. Soc. B* 275: 2411 [V]) earthworms made 12.5 %
/// of cub diet by mass in the driest Julys and 34.4 % in the wettest, and tracked rain in the 72 h
/// before death.
pub const DAMP_NIGHT_PM: [u64; 12] = [200, 250, 400, 450, 400, 300, 250, 300, 450, 550, 500, 250];
/// Worms are on the surface from the first hours after dark to before dawn [U]: hours 20–05.
pub fn worm_hour(hour: u32) -> bool { !(6..20).contains(&hour) }
/// **Rabbits (ruling R1: animals too small and numerous for minds become booked fields with
/// sourced rates).** The European rabbit, *Oryctolagus cuniculus*: the main prey of lowland British
/// foxes (medium mammals, mainly lagomorphs, were 50–75 % of the winter prey mass ingested in
/// arable and pastoral Britain, Webbon, Baker, Cole & Harris 2006, *Mammal Rev.* 36: 85–97 [V
/// abstract]; rabbits were most of the 74 % medium mammals on a southern English farm, Baker et al.
/// 2006, *Wildl. Biol.* 12: 39–50 [V]).
///
/// An adult is 1.2–1.5 kg [U, wildlifeonline]: 1.4 kg, lean dry 350 g (a quarter, as every species
/// here). Capacity (mg dry per tile) by where warrens are: rabbits dig in banks and scrub and feed
/// on short grass within some tens of metres of cover (home range 0.3–0.7 ha [U, wildlifeonline],
/// a radius of 30–47 m), so grass and scrub within `RABBIT_EDGE_TILES` of scrub or wood hold
/// 15 rabbits/ha at the autumn peak [U: British farmland densities run from under 1 to some tens
/// per ha (Trout, Langton, Smith, Haines & Bell 2000, *J. Zool.* 252: 227–238 [U]: abundance by
/// habitat and region)], open grass away from cover 2/ha [U], wood 1/ha [U]. 15/ha is 0.096 of a
/// rabbit per 64 m² tile, 33.6 g dry. (That is the ceiling on the best ground: over winter British rabbits run from under 1 to 15 a hectare,
/// Tittensor 1981 in the JNCC's review of British mammals, 1995 [S, second-hand]. The whole valley settles at 1.0 to 1.2 in winter; three farms had
/// 1.2, 0.6 and 0.2, store `rabbit-deaths-and-snow-sources.md`.)
pub const RABBIT_MG: i64 = 350_000;
pub const RABBIT_K_EDGE: i64 = 33_600;
pub const RABBIT_K_OPEN: i64 = 4_480;
pub const RABBIT_K_WOOD: i64 = 2_240;
pub const RABBIT_EDGE_TILES: i32 = 4;
/// **What a valley opens with** (early January), in per mille of those ceilings: near cover, open grass, wood; and what ground no death has touched
/// lately holds. Measured on this field with nothing hunting it, the second to sixth January of four valleys (`examples/diag_settle.rs`, at commit 703d7cae): 260, 310,
/// 334, the fullest twentieth of tiles from 674 to 688. (Until December 2026 it opened at 500 everywhere and took two years to come down.)
pub const RABBIT_START_PM: ([i64; 3], i64) = ([260, 310, 334], 680);
/// Rounds of deaths and refilling it is laid out by [U, a round figure: with none the patches lay too bare, and the first year fell 10 to 20 % short].
pub const RABBIT_START_ROUNDS: u64 = 12;
/// Births (per mille of the stock's mass a day, scaled by room under the capacity) from February
/// to August (days 32–243): most kittens are born February–August, litters of about 5 after 28–33
/// days, and few does raise more than 10 young a year [U, wildlifeonline]; 5 young per rabbit a
/// year over 212 days, each counted at about a third of adult mass when it leaves the stop [U],
/// is 8 ‰ a day of mass at weaning; young grow to adult size over the summer, so the field's
/// production is about half as much again (12 ‰), and the logistic room halves it near capacity,
/// so 25 at low density [D; at 15 the field did not grow in spring].
pub const RABBIT_BIRTH_PM: i64 = 25;
pub const RABBIT_BREED: (u32, u32) = (32, 244);
/// Deaths (per mille a day, all causes but those predators in the valley take, which stand in for
/// a day's deaths as for voles): 6 in the breeding season, 4 in winter, so about 15 % of a year's
/// mass survives the year [D], as up to 90 % of young die by winter (Natural England note [U]) and
/// adults live 3–4 years [U]. Disease is in it: myxomatosis killed 12–19 % of field rabbits a
/// year by the 1970s (Ross & Sanders 1984, *J. Hyg.* 92: 255–261 [U, search summary]); rabbit
/// haemorrhagic disease since 1992 [U: no British rate read].
pub const RABBIT_DEATH_PM: (i64, i64) = (6, 4);
/// **How many of the rabbits that die lie above ground** (per mille), as carcasses [D]: about half. 47 % of 229 deaths were found in fenced Dutch
/// dunes, 1978-79 (Drees 1988, thesis, Leiden, p. 127 [S, read by a helper]), the least it can be, since some were carried off; and 50.5 % (42-63) of
/// those a disease killed in a Portuguese enclosure, burrows not searched (Jiménez-Ruiz et al. 2023, doi 10.1155/2023/3451338 [S, read by a helper]).
/// The rest go into the ground where they lived. (In snow, `RABBIT_SNOW_SURFACE_PM`. In autumn 24 % were found: not used.)
pub const RABBIT_SURFACE_PM: i64 = 500;
/// **What scavengers the valley does not have take of a body lying in the open** (mg dry a day; crows, jays, buzzards, kites, martens, badgers: a
/// labelled stand-in, a line that goes when they come) [D]. Of 99 chickens of 841 g put out in central Spain (Daza, Acebes & Olea 2025, *Ecol.
/// Appl.* 35: e70151, their data, doi 10.5281/zenodo.17266003 [S, read]), 17 were never come to by a fox, and those were gone after 150 h on the mean in
/// February and March (8 of them) and 107 h in June and July (9; one never eaten, counted at 504 h). A body is a quarter dry meat, so 210 g in 6.3 and
/// 4.5 days. Foxes take theirs themselves. What is taken leaves the valley, booked.
///
/// - **By season:** the winter figure from October to March [U: where the year is cut].
/// - **By size:** from the size they were measured at up, the same weight a day [U], so a rabbit is gone in 10 days of winter, a hare in about four
///   weeks, a grown deer in months, and rot goes on beside it. Below it the same share a day, 16 % and 22 % (`SCAVENGED_FROM_MG`): of 63 rats in
///   English towns crows and magpies ate about 10 % a day, unfound ones counted (Inger et al. 2016, *Ecol. Evol.* 6: 7015-7023 [S, read by WO22]).
/// - **Not in it:** hard frost and deep snow, which should slow them, and the Spanish wild boar and red kites that fed at some of these [named gaps].
pub const SCAVENGED_MG_D: [i64; 2] = [33_600, 47_000];
/// The dry meat of the bodies that was measured on (mg): a quarter of 841 g.
pub const SCAVENGED_FROM_MG: i64 = 210_000;
/// Whether day-of-year `doy` counts as winter for them: October to March.
fn scavengers_winter(doy: u32) -> bool { !(90..273).contains(&doy) }
/// **Rabbits under snow.** From this depth on (cm) the grass is out of their reach and they live on twigs and bark [U: that they turn to bark over
/// lying snow is documented (Forestry Commission Practice Note 2), no depth was found; to be sourced by 10 January 2027].
pub const RABBIT_SNOW_CM: i64 = 5;
/// What a day of it kills (per mille), on top of `RABBIT_DEATH_PM` [D]: in Dutch dunes 72 % died from December to March 1978-79, with 36 days of
/// snow cover, against 34 % in two winters without (Drees 1988, p. 125 [S, read by a helper], 89, 32 and 29 deaths): 1.273 less 0.416, over 36.
/// (The adults lost 225 g of 1,700 in it, about twice their fat. Here each keeps its weight: `tests/voles.rs`, `rabbits_grow_thin_under_snow`.)
pub const RABBIT_SNOW_DEATH_PM: i64 = 24;
/// And how many of a snowy winter's dead lie above ground (per mille): 82 % were found from November to March of that winter (p. 127).
pub const RABBIT_SNOW_SURFACE_PM: i64 = 820;
/// `Carcass::species` of a rabbit, after the four species with minds (`species::ALL`).
pub const RABBIT_BODY: u8 = 4;
/// Upkeep: a rabbit eats about 5 % of its live mass a day in dry grass and herbs [U], 200 ‰ of its
/// own lean dry mass, respired; new rabbit costs ten times its mass in food, as voles.
pub const RABBIT_UPKEEP_PM: i64 = 200;

/// **What a valley opens with.** Every valley opens on 1 January (`sim::EPOCH`), so these are that day's; to open on another day needs that day's
/// own. Measured on this field with no animals in it, the second to sixth January of four valleys (`examples/diag_plants.rs`, at commit 703d7cae); one that is grazed
/// and hunted sits a bit lower. (Until December 2026 it opened by guess: nearly twice the grass, no shoots, an eighth of the insects.)
/// By habitat: grass, browse, shoots and bark in per mille of their peak. The reserve opens full, as it settles.
pub const START_PM: [[i64; 4]; 5] = [[0; 4], [195, 299, 568, 1000], [181, 341, 596, 1000], [170, 232, 433, 1000], [191, 234, 438, 1000]];
/// Insects, in per mille of `INSECT_K`.
pub const START_INSECT_PM: [i64; 5] = [0, 62, 94, 31, 31];
/// Seed and fruit, in per mille of their peak after a middling autumn; the valley's last autumn is drawn as any other (`autumn_crops`).
pub const START_SEED_PM: i64 = 670;
pub const START_FRUIT_PM: i64 = 14;
/// How rich the autumn of year `year` is (per mille of a middling one): the wood's mast, the ground plants' seed, and fruit.
pub fn autumn_crops(seed: u64, year: u32) -> (i64, i64, i64) {
    ((hash(seed, year as u64, 0, 0x3a57) % 2001) as i64, 500 + (hash(seed, year as u64, 0, 0x6ea5) % 1001) as i64, 500 + (hash(seed, year as u64, 0, 0xf217) % 1001) as i64)
}

/// The rabbit capacity of every tile (`RABBIT_K_*`), from the habitats.
pub fn rabbit_k(tiles: &[Tile], w: i32, h: i32) -> Vec<i64> {
    let r = RABBIT_EDGE_TILES;
    let mut cover = vec![false; tiles.len()];
    for (i, t) in tiles.iter().enumerate() { cover[i] = matches!(t.hab, Habitat::Scrub | Habitat::Wood); }
    // (A tile is near cover when any tile within r tiles, by rows then columns, is scrub or wood.)
    let mut near_row = vec![false; tiles.len()];
    for y in 0..h { for x in 0..w {
        near_row[(y * w + x) as usize] = ((x - r).max(0)..=(x + r).min(w - 1)).any(|xx| cover[(y * w + xx) as usize]);
    } }
    let mut k = vec![0i64; tiles.len()];
    for y in 0..h { for x in 0..w {
        let i = (y * w + x) as usize;
        let near = ((y - r).max(0)..=(y + r).min(h - 1)).any(|yy| near_row[(yy * w + x) as usize]);
        k[i] = match tiles[i].hab {
            Habitat::Water => 0,
            Habitat::Wood => RABBIT_K_WOOD,
            Habitat::Scrub => RABBIT_K_EDGE,
            Habitat::Meadow | Habitat::Open => if near { RABBIT_K_EDGE } else { RABBIT_K_OPEN },
        };
    } }
    k
}

/// **Seasonal rot (`Valley::day`) by the game's one rot model.** The paces and the maggots are `fv-rot-rates`', which `fv-rot` rots bodies
/// cell by cell with; sources and reasons are there. Here a body is one lump of fat and lean and a step is a day, at the month's air
/// temperature in lowland England (°C ×10) [U: Met Office climate averages, roughly]. A carcass's soft tissue is lost two ways:
/// - **microbes**, every day: lean as flesh, fat as body fat, and plants (what the animal had in its gut) as food [U: no rate for a gut
///   is in `fv-rot`] (`rot_day`);
/// - **maggots** of a bluebottle: eggs are laid on the first day from death on that is 10 °C or more, and the brood eats two thirds of what
///   the body died with, or of 26 g for a smaller one (`larvae_mg`). A third of it leaves as maggots, the rest is respired: here all of it
///   goes to the air (the maggots are not booked in this valley) [U]. At May's 12 °C they are done in 17 days, in July's 17 °C in 12.
///   No month here reaches 10 °C from November to April, so a body dead in winter loses only about 1 % a day.
///
/// **Not in it, as `fv-rot` has it:** microbes need days to bloom on a fresh body and keep 45 % of what they eat as tissue of their own, drying
/// slows them, fluid drains into the soil, and beetles, or flies after rain, come after the maggots. In the cold it comes to the same (770 per
/// mille of the soft tissue left after 30 days at 4.5 °C, `fv-rot` 761); in warm weather too little is left (known gap
/// `a_body_in_july_lasts_as_long_in_the_valley_as_by_fv_rot`).
/// A carcass goes to litter (dry remains and bone) after `CARCASS_ADD` degree-days above 0 °C:
/// 700, the end of advanced decay in Megyesi, Nawrocki & Haskell 2005 [S, as placed in fv-rot's
/// spoilage stages], or once under a gram of soft tissue is left.
pub const TEMP_10: [i64; 12] = [45, 47, 67, 88, 120, 150, 170, 168, 145, 110, 75, 50];
/// The month's air on day `d` since the run's start, as the engine's temperatures (thousandths of a kelvin).
fn air_mk(d: u32) -> i64 { rates::celsius(0) + TEMP_10[month_of(d % YEAR_D)] * 100 }
pub const CARCASS_ADD: i64 = 700;
/// Caches rot by microbes alone (buried, out of the flies' reach [U]) and are gone after twice the
/// degree-days [U; petrels a fox cached under a rock in July were well preserved four months later
/// (Sklepkovych 1994 [U, via wildlifeonline])].
pub const CACHE_ADD: i64 = 2 * CARCASS_ADD;
/// Degree-days (°C, above 0) from day `d0` to day `d1` (days since the run's start, `d1` excluded).
pub fn degree_days(d0: u32, d1: u32) -> i64 {
    let mut s = 0i64;
    for d in d0..d1 { s += TEMP_10[month_of(d % YEAR_D)]; }
    s / 10
}
/// What microbes take on day `today` of `mg` of a body's substance `sub` (rounded down).
pub fn rot_day(sub: Sub, mg: i64, today: u32) -> i64 {
    let a_year = match sub { Sub::Fat => rates::FAT_A_YEAR_MILLI, Sub::Plant => rates::FOOD_A_YEAR_MILLI, _ => rates::FLESH_A_YEAR_MILLI };
    rates::decay(mg, rates::per_year_milli(a_year), rates::f_temp(air_mk(today)), rates::DAY_MS, u32::MAX)
}
/// What the maggots want on day `today` of a carcass that died on day `died` (days since the run's start) with `start` mg of soft tissue (mg).
pub fn larvae_mg(start: i64, died: u32, today: u32) -> i64 {
    let after = |clock: i64, d: u32| maggots::clock_after(clock, air_mk(d), rates::DAY_MS, u32::MAX).unwrap_or(clock);
    let Some(eggs) = (died..=today).find(|&d| air_mk(d) >= rates::celsius(maggots::LAID_FROM)) else { return 0 };
    let l0 = (eggs..today).fold(0, after);
    maggots::appetite(start * 1000, rates::LARVAE_RATE_PM, l0, after(l0, today), air_mk(today), rates::DAY_MS) / 1000
}
/// `larvae_mg` as a share (per million) of the soft tissue at death, for a body too big to be crowded.
pub fn larvae_ppm(died: u32, today: u32) -> i64 { larvae_mg(1_000_000, died, today) }

/// Fruit crop varies from year to year (per mille of the peak, seeded per year) [U: 500–1500].
/// It sets from 1 August to 30 September (days 213–273).
/// Ripe fruit lost a day (per mille) to rot and to thrushes and other birds not modelled: about
/// 10 % of haws were left on 1 December in English hedges (Croxton & Sparks 2004 [V], store
/// `fox-winter-sources.md`), 37 a day from the end of September [D].
pub const FRUIT_LOSS_PM: i64 = 37;
pub const FRUIT_FROM_D: u32 = 213;
pub const FRUIT_TO_D: u32 = 274;

/// Growing-season factor by month (per mille), January first [U: a temperate lowland year].
pub const SEASON: [i64; 12] = [0, 0, 100, 500, 1000, 1000, 900, 700, 400, 100, 0, 0];
pub fn month_of(doy: u32) -> usize { ((doy as usize) * 12 / YEAR_D as usize).min(11) }

#[derive(Clone, Debug, Hash)]
pub struct Tile {
    pub hab: Habitat,
    /// Height (cm above the valley floor).
    pub z: i32,
    /// Edible tissue (mg, all `Sub::Plant`).
    pub veg: [i64; NT],
    /// Uneatable plant matter that regrowth starts from (roots, seed bank, stems; mg).
    pub reserve: i64,
    /// Small-prey fields (mg, `Sub::Lean`).
    pub voles: i64,
    pub insects: i64,
    /// Earthworms (mg, `Sub::Lean`; ruling R1, `WORM_K`), and what foragers have taken of tonight's
    /// surface share since midnight (mg): a tile's reach a night is `WORM_UP_PM` of the stock.
    pub worms: i64,
    pub worms_taken: i64,
    /// Voles taken by predators on this tile since the last day (mg): set against the valley's natural
    /// deaths that day (`Valley::day`), since the measured vole mortality already includes predation.
    pub vole_taken: i64,
    /// **Rabbits** (mg, `Sub::Lean`; ruling R1, `RABBIT_K`), and what predators took of them since
    /// the last day (mg; set against the field's own deaths, as for voles).
    pub rabbits: i64,
    pub rabbit_taken: i64,
    /// Dead matter: dung and plant litter (any substance).
    pub dung: Mass,
    pub litter: Mass,
}

#[derive(Clone, Debug, Hash)]
pub struct Carcass {
    pub id: u32, pub x: i32, pub y: i32, pub species: u8, pub died: u32, pub body: Mass,
    /// Soft tissue (fat and lean, mg) at death: what the blowfly larvae's rate is a share of.
    pub start: i64,
    /// When it was born (tick) and whether it was female, so a dead kid or buck looks its age and sex.
    pub born: u32, pub female: bool,
    /// The animal it was (`Animal::id`; `id` above counts carcasses), so its own markings stay with it.
    pub animal: u32,
}

/// **A food cache** (a scatter hoard): meat a fox has buried at a spot, booked matter like a
/// carcass. `cls` is the food it came from, as `sim::Diag` counts foods (2 voles, 5–8 carcasses of
/// roe, hare, fox, tit, 9 rabbits), so what is eaten from it is counted as that food.
///
/// Red foxes cache surplus food in scattered holes, one item each, and find their own caches
/// again by memory (Macdonald 1976, *Z. Tierpsychol.* 42: 170–185 [V abstract: "the fox's ability
/// to rediscover its caches"]); of 45 scatter hoards of petrels made by two foxes, 28 % were
/// recovered within a day, 53 % within a week and at least 62 % within two weeks (Sklepkovych &
/// Montevecchi 1996, *Arctic* 49: 228–234 [U, via wildlifeonline]); other foxes and other
/// scavengers raid some (Henry 1986 [U]).
#[derive(Clone, Debug, Hash)]
pub struct Cache { pub id: u32, pub x: i32, pub y: i32, pub owner: u32, pub cls: u8, pub made: u32, pub body: Mass }

/// The world's books: everything that came in or left, so `mass_gap` and `energy_gap` close.
#[derive(Clone, Debug, Default, Hash)]
pub struct Books {
    /// Sunlight fixed by plants (mJ).
    pub sun_in: i64,
    /// Heat out: respiration, decay (mJ).
    pub heat_out: i64,
    /// Matter carried in and out across the valley edge (ruling R2).
    pub edge_in: Mass,
    pub edge_out: Mass,
    /// Totals at the start.
    pub mass0: i64,
    pub energy0: i64,
}

#[derive(Clone, Debug)]
pub struct Valley {
    pub seed: u64,
    pub w: i32,
    pub h: i32,
    pub tiles: Vec<Tile>,
    pub carcasses: Vec<Carcass>,
    pub next_carcass: u32,
    /// Food caches (`Cache`), and the next cache id.
    pub caches: Vec<Cache>,
    pub next_cache: u32,
    /// The air and the soil's minerals: where plants build from and respiration returns to (mg).
    pub air: i64,
    pub books: Books,
    /// Per tile, how much of each patch food has been searched out (`Searched`); empty
    /// until the first search.
    pub searched: Vec<Searched>,
    /// Rabbit capacity per tile (mg; `rabbit_k`): derived from the habitats, never saved.
    pub rabbit_k: Vec<i64>,
    /// The snow lying today (`climate::snow_on`): set by the simulation each day and on loading, never saved.
    pub snow: crate::climate::Snow,
}

/// **Search depletion (resource depression; Charnov, Orians & Hyatt 1976 [S]).** What a forager can find on a tile is less than what stands there:
/// the easy items go first (the best bites of a sward or bush, the exposed seeds and caterpillars),
/// and prey that has been hunted hides (voles stay in their runs and burrows after a fox has
/// pounced). Per tile and patch food (GRASS, BROWSE, SEED, VOLES, INSECTS): the share searched out
/// (per mille), raised by every tick of foraging there (`fv_kinds::Food::search_ticks`) and recovering by
/// half every `SEARCH_HALF_TICKS` (the easy items renewed: regrowth of a bitten sward, seeds and
/// insects shifted or moved in, voles out of hiding). A bite finds `D × (1 − searched)`
/// (`Sim::eat`). Stored lazily: the shares as of tick `at`, decayed when read.
///
/// Seed has two shares (`species::search_slot`): slot 2 as birds search it (small seeds and
/// beech mast in the canopy and litter, great tit) and slot `MAST_SLOT` as mammals search it
/// (fallen acorns, nuts and mast on the ground, roe deer and hare). The two look for different
/// items at different scales, so one's search does not hide the other's food; both draw on the
/// same tissue.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct Searched { pub s: [u16; NS], pub at: u32 }
/// Searched-out shares per tile: the five patch foods, ground mast (`MAST_SLOT`) and the herb
/// layer as roe deer search it (forbs, `FORB_SLOT`; `species::search_slot`).
pub const NS: usize = 7;
pub const MAST_SLOT: usize = 5;
pub const FORB_SLOT: usize = 6;

/// Half-recovery of a searched-out tile (ticks), per patch food:
/// - grass, 2 days [U: a bitten sward's preferred leaf regrows over days; grazers return to
///   grazed patches after days (Bailey et al. 1996 [S], grazing distribution)];
/// - browse, 7 days [U: a browsed shoot does not regrow outside the growing season (Danell,
///   Bergström & Edenius 1994, J. Mammal. 75: 833–844 [S]); in season, renewal also comes from
///   new growth (`Valley::day` dilutes the share by what grew). 28 days was tried: roe condition
///   fell to about 610 in late winter];
/// - seed as birds search it, 2 days [U: seed redistributed by wind, rain and litter-fall];
/// - voles, 12 hours [U: voles disturbed by a hunting predator reduce activity for hours (predator
///   avoidance in microtines, e.g. Jędrzejewska & Jędrzejewski 1990 [S]; the hours are a guess)];
/// - insects, 1 day [U: bark and foliage arthropods move in again; tits revisit trees over days];
/// - ground mast as mammals search it, 7 days [U: fallen acorns and nuts are not replaced once
///   picked over until the next seed fall (renewed then by `Valley::day`'s dilution); what is
///   left lies under litter. With 2 days a roe deer lived all winter on the mast of one or two
///   hectares; with 14 days roe condition fell to about 700 by March];
/// - forbs as roe deer search them, 7 days [U: as browse: a forb whose leaves and flower heads a
///   roe deer has bitten does not offer them again within days; new growth renews it].
pub const SEARCH_HALF_TICKS: [u32; NS] = [2 * DAY, 7 * DAY, 2 * DAY, DAY / 2, DAY, 7 * DAY, 7 * DAY];

impl Searched {
    /// The share of food `fk` searched out (per mille) at `tick`.
    #[inline]
    pub fn now(&self, fk: usize, tick: u32) -> i64 {
        // (Perf: in 32 bits, whose divisions are quicker. A share is a u16 and a half-life at most 7 days, so their product fits.)
        const _: () = { let mut k = 0; while k < NS { assert!(u16::MAX as u64 * SEARCH_HALF_TICKS[k] as u64 <= u32::MAX as u64); k += 1; } };
        let s = self.s[fk] as u32;
        if s == 0 { return 0; }
        let half = SEARCH_HALF_TICKS[fk];
        let dt = tick.saturating_sub(self.at);
        let k = dt / half;
        if k >= 16 { return 0; }
        // Halved per whole half-life, then a straight line to the next half within one.
        let s = s >> k;
        (s - s * (dt % half) / (2 * half)) as i64
    }
}

/// Value noise in 0..1000 at `(x, y)` on a lattice of `cell` tiles.
fn noise(seed: u64, salt: u64, x: i32, y: i32, cell: i32) -> i64 {
    let (gx, gy) = (x.div_euclid(cell), y.div_euclid(cell));
    let (fx, fy) = ((x.rem_euclid(cell)) as i64 * 1000 / cell as i64, (y.rem_euclid(cell)) as i64 * 1000 / cell as i64);
    let v = |i: i32, j: i32| (hash(seed, salt, i as u64 as u64 ^ ((j as u64) << 32), 0x0a11) % 1001) as i64;
    let a = v(gx, gy) * (1000 - fx) + v(gx + 1, gy) * fx;
    let b = v(gx, gy + 1) * (1000 - fx) + v(gx + 1, gy + 1) * fx;
    (a * (1000 - fy) + b * fy) / 1_000_000
}

impl Valley {
    /// A valley `w × h` tiles from a seed: a stream running north–south with meanders, meadow on
    /// its banks, wood on the slopes and patches of open ground and scrub.
    pub fn new(seed: u64, w: i32, h: i32) -> Valley {
        let mut tiles = Vec::with_capacity((w * h) as usize);
        // (The autumn before the first: a year of its own, as `day` draws them.)
        let autumn = autumn_crops(seed, u32::MAX);
        for y in 0..h {
            // Meander: the stream's x at this row.
            let sx = w / 2 + ((noise(seed, 1, 0, y, 60) - 500) * w as i64 / 2500) as i32;
            for x in 0..w {
                let d = (x - sx).abs();
                let n1 = noise(seed, 2, x, y, 40);
                let n2 = noise(seed, 3, x, y, 12);
                let z = d * 300 + (noise(seed, 4, x, y, 30) * 1500) as i32;
                let hab = if d <= 1 { Habitat::Water }
                    else if d < 12 + (n2 / 100) as i32 { Habitat::Meadow }
                    else {
                        let woodiness = n1 + (d as i64 * 400 / w as i64);
                        if woodiness > 640 { Habitat::Wood } else if woodiness > 560 { Habitat::Scrub } else { Habitat::Open }
                    };
                let mut t = Tile { hab, z, veg: [0; NT], reserve: 0, voles: 0, insects: 0, worms: 0, worms_taken: 0, vole_taken: 0, rabbits: 0, rabbit_taken: 0, dung: Mass::ZERO, litter: Mass::ZERO };
                let hi = hab as usize;
                // It opens on 1 January with what stands there then (`START_PM`).
                for k in 0..NT {
                    let pm = match k {
                        4 => START_SEED_PM * if hab == Habitat::Wood { autumn.0 } else { autumn.1 } / 1000,
                        5 => START_FRUIT_PM * autumn.2 / 1000,
                        _ => START_PM[hi][k],
                    };
                    t.veg[k] = peak_mg_m2(hi, k) * TILE_M2 * pm / 1000;
                }
                t.reserve = (0..NT).map(|k| peak_mg_m2(hi, k)).sum::<i64>() * TILE_M2;
                t.voles = VOLE_K[hi] / 2;
                t.insects = INSECT_K[hi] * START_INSECT_PM[hi] / 1000;
                t.worms = WORM_K[hi];
                tiles.push(t);
            }
        }
        // (Voles start at half: they settle there each January. Rabbits below.)
        let rk = rabbit_k(&tiles, w, h);
        for (t, k) in tiles.iter_mut().zip(&rk) { t.rabbits = k * RABBIT_START_PM.1 / 1000; }
        let mut v = Valley { seed, w, h, tiles, carcasses: vec![], next_carcass: 0, caches: vec![], next_cache: 0, air: 1_000_000_000_000_000, books: Books::default(), searched: vec![], rabbit_k: rk, snow: Default::default() };
        v.books.mass0 = 0; v.books.energy0 = 0;
        v.settle_rabbits();
        v
    }

    /// The rabbits a valley opens with (`RABBIT_START_PM`): from full ground, whole ones are taken where they are drawn, likelier where there are more,
    /// and the ground they left fills again, over some rounds; the last goes down to what the ground settles at. So they lie in patches, as after years
    /// of births and deaths.
    fn settle_rabbits(&mut self) {
        let want: i64 = self.rabbit_k.iter().map(|&k| k * match k { RABBIT_K_EDGE => RABBIT_START_PM.0[0], RABBIT_K_OPEN => RABBIT_START_PM.0[1], _ => RABBIT_START_PM.0[2] } / 1000).sum();
        let n = self.tiles.len() as u64;
        for round in 0..=RABBIT_START_ROUNDS {
            // (Between rounds, more than in January: a winter's deaths come last.)
            let down_to = if round == RABBIT_START_ROUNDS { want } else { want * 3 / 2 };
            let mut have: i64 = self.tiles.iter().map(|t| t.rabbits).sum();
            // (Bounded: where they are this many, one draw in some tens finds a rabbit.)
            for d in 0..n * 4 {
                if have - down_to < RABBIT_MG / 2 { break; }
                let r = hash(self.seed, round, d, 0x7ab8);
                let ti = (r % n) as usize;
                if ((r >> 32) % RABBIT_K_EDGE as u64) as i64 >= self.tiles[ti].rabbits { continue; }
                have -= self.take_rabbit(ti as i32 % self.w, ti as i32 / self.w, &[RABBIT_KILL_R, 3 * RABBIT_KILL_R], false);
            }
            if round == RABBIT_START_ROUNDS { break; }
            for (t, &k) in self.tiles.iter_mut().zip(&self.rabbit_k) {
                let full = k * RABBIT_START_PM.1 / 1000;
                if full > 0 { t.rabbits += (t.rabbits + k / 100) * (full - t.rabbits).max(0) / full / 2; }
            }
        }
    }

    /// One rabbit's mass from the tiles around (the tile itself first, then row order, out to each of `within` tiles in turn), or what they hold.
    /// `booked`: it counts toward what predators took today.
    pub fn take_rabbit(&mut self, tx: i32, ty: i32, within: &[i32], booked: bool) -> i64 {
        let mut left = RABBIT_MG;
        for r in std::iter::once(0).chain(within.iter().copied()) {
            for yy in (ty - r).max(0)..=(ty + r).min(self.h - 1) {
                for xx in (tx - r).max(0)..=(tx + r).min(self.w - 1) {
                    let k = self.idx(xx, yy);
                    let t = &mut self.tiles[k];
                    let e = left.min(t.rabbits);
                    t.rabbits -= e; left -= e;
                    if booked { t.rabbit_taken += e; }
                }
            }
        }
        RABBIT_MG - left
    }

    #[inline]
    pub fn idx(&self, tx: i32, ty: i32) -> usize { (ty * self.w + tx) as usize }
    #[inline]
    pub fn tile_of(&self, x: i32, y: i32) -> (i32, i32) {
        ((x / TILE_CM).clamp(0, self.w - 1), (y / TILE_CM).clamp(0, self.h - 1))
    }
    #[inline]
    pub fn tile_at(&self, x: i32, y: i32) -> &Tile { let (tx, ty) = self.tile_of(x, y); &self.tiles[self.idx(tx, ty)] }
    pub fn tile_at_mut(&mut self, x: i32, y: i32) -> &mut Tile { let (tx, ty) = self.tile_of(x, y); let i = self.idx(tx, ty); &mut self.tiles[i] }
    pub fn width_cm(&self) -> i32 { self.w * TILE_CM }
    pub fn height_cm(&self) -> i32 { self.h * TILE_CM }

    /// Matter held in the valley outside animals (mg by substance).
    pub fn held(&self) -> Mass {
        let mut m = Mass::ZERO;
        for t in &self.tiles {
            m.0[Sub::Plant as usize] += t.veg.iter().sum::<i64>() + t.reserve;
            m.0[Sub::Lean as usize] += t.voles + t.insects + t.worms + t.rabbits;
            m.add(t.dung); m.add(t.litter);
        }
        for c in &self.carcasses { m.add(c.body); }
        for c in &self.caches { m.add(c.body); }
        m.0[Sub::Inert as usize] += self.air;
        m
    }

    /// One day's plant, field and decay update, run at midnight of day-of-year `doy` in `year`. Gives the tiles where a rabbit died above ground today: `Sim` lays them out (`Sim::lay_rabbit`).
    pub fn day(&mut self, year: u32, doy: u32) -> Vec<usize> {
        let mut rabbits_dead = vec![];
        let snow_cm = self.snow.cm;
        let s = SEASON[month_of(doy)];
        // The year's seed, in thousandths of an average crop: the trees' and the ground plants' apart, since grass and weeds set seed in years
        // when beech and oak fail. The trees swing from nothing to double [U: beech is more often near nothing or full; how often it fails is
        // still to be sourced], the ground plants by half either way, as the fruit does [U]. (One draw once cut all seed alike: in a year of
        // 4 %, 143 great tits on 6 November were 33 by 4 February.)
        let (mast, ground_seed, crop) = autumn_crops(self.seed, year);
        let autumn = (270..330).contains(&doy);
        let mut sun = 0i64; let mut heat = 0i64; let mut air = self.air;
        let (seed, day_n) = (self.seed, (year * YEAR_D + doy) as u64);
        // Fractions of a mg kept by a seeded dither: rounding them down froze a grazed-down vole
        // field (below about 100 mg a tile, births and deaths both rounded to 0).
        let dither = |num: i128, den: i128, ti: usize, salt: u64| -> i64 {
            let r = (hash(seed, day_n, ti as u64, salt) % den as u64) as i128;
            ((num / den) + if num % den > r { 1 } else { 0 }) as i64
        };
        // Midnight's tick, for the searched-out shares (`Searched`).
        let tick = crate::sim::EPOCH + (year * YEAR_D + doy) * DAY;
        let searched = &mut self.searched;
        let rabbit_k = std::mem::take(&mut self.rabbit_k);
        // **What hunters took stands in for deaths the fields would have had anyway**: the measured vole
        // rates (Kielder, Lambin et al. 2025) are of all deaths, most of them to a community of
        // predators that includes foxes; the rabbits' likewise. So the day's natural deaths over a
        // fox's range (`POOL_TILES`) are cut by the day's take there, down to none; a take beyond them
        // is additional. **An assumption: fully compensatory.** Vole deaths to predators are often
        // additive in peak and decline years (Korpimäki & Norrdahl, the lead's pointer, not read [U]),
        // so this will tend to leave too many voles in bad years. The tiles hunted are still left
        // thinner. (Cut tile by tile, 3-12 % of the voles taken and none of the rabbits stood in for a
        // death: a fox clears a few tiles, where hardly any were due. Hunting counted nearly double.)
        let vole_pm = |doy: u32| if (59..305).contains(&doy) { 10i64 } else { 8 };
        let rabbit_pm = |doy: u32| if (RABBIT_BREED.0..RABBIT_BREED.1).contains(&doy) { RABBIT_DEATH_PM.0 } else { RABBIT_DEATH_PM.1 };
        let left_ppm = |stock: i64, pm: i64, taken: i64| -> i128 {
            let due = stock as i128 * pm as i128 / 1000;
            if due <= 0 { 1_000_000 } else { (due - taken as i128).max(0) * 1_000_000 / due }
        };
        let (w, across) = (self.w as usize, (self.w as usize).div_ceil(POOL_TILES));
        let pool = |ti: usize| (ti / w / POOL_TILES) * across + ti % w / POOL_TILES;
        let mut sums = vec![[0i64; 4]; across * (self.h as usize).div_ceil(POOL_TILES)];
        for (ti, t) in self.tiles.iter().enumerate() {
            let a = &mut sums[pool(ti)];
            a[0] += t.voles; a[1] += t.vole_taken; a[2] += t.rabbits; a[3] += t.rabbit_taken;
        }
        let left: Vec<(i128, i128)> = sums.iter().map(|a| (left_ppm(a[0], vole_pm(doy), a[1]), left_ppm(a[2], rabbit_pm(doy), a[3]))).collect();
        for (ti, t) in self.tiles.iter_mut().enumerate() {
            let (vole_left, rabbit_left) = left[pool(ti)];
            let hi = t.hab as usize;
            if hi == 0 { continue; }
            // Patch food (GRASS, BROWSE, SEED) before today's growth, and what grew.
            let mut before = [0i64; 3]; let mut grown = [0i64; 3];
            for k in 0..NT {
                let cap = peak_mg_m2(hi, k) * TILE_M2;
                if cap == 0 { continue; }
                let b = t.veg[k];
                let g = if k == Tissue::Seed as usize {
                    // Seed and mast set in September and October, in proportion to the year.
                    let year = if t.hab == Habitat::Wood { mast } else { ground_seed };
                    if (244..305).contains(&doy) { cap * year / 1000 / 61 } else { 0 }
                } else if k == Tissue::Fruit as usize {
                    // Fruit sets in August and September, in proportion to the year's crop.
                    if (FRUIT_FROM_D..FRUIT_TO_D).contains(&doy) { cap * crop / 1000 / (FRUIT_TO_D - FRUIT_FROM_D) as i64 } else { 0 }
                } else {
                    // Logistic regrowth from what stands plus a share of the reserve, so a grazed-out
                    // tile still regrows (no rounding to zero at low biomass).
                    let base = b + t.reserve / 8;
                    (GROW_PM[k] * s / 1000) * base / 1000 * (cap - b).max(0) / cap
                };
                let g = g.max(0).min(air);
                // (Fruit is not searched out, so it doesn't renew a searched share.)
                if let Some(&fk) = [0usize, 1, 1, 1, 2].get(k) { before[fk] += t.veg[k]; grown[fk] += g; }
                t.veg[k] += g; air -= g; sun += g * Sub::Plant.energy();
                // Senescence: leaves, grass and shoots fall in autumn; seed rots over winter.
                let fall_pm = match (k, autumn) { (0, true) | (1, true) => 25, (2, true) => 15, (0, false) if s == 0 => 4, (4, _) => 6, (5, _) => FRUIT_LOSS_PM, _ => 0 };
                if fall_pm > 0 {
                    let f = t.veg[k] * fall_pm / 1000;
                    t.veg[k] -= f; t.litter.0[Sub::Plant as usize] += f;
                }
            }
            // New growth is unsearched (`Searched`): a tile's searched-out share of a food is
            // diluted by what grew today, share × before / (before + grown). Fresh shoots, leaves
            // and a new seed crop are found afresh, so a browsed patch renews with the season's
            // growth, and fastest at the spring flush (May–June, `SEASON`): browsed woody plants
            // put out new shoots only in the growing season (Danell, Bergström & Edenius 1994,
            // J. Mammal. 75: 833–844 [S]).
            if let Some(x) = searched.get_mut(ti) {
                if grown.iter().any(|&g| g > 0) {
                    let mut s = [0u16; NS];
                    for (k, v) in s.iter_mut().enumerate() {
                        let n = x.now(k, tick);
                        let f = match k { MAST_SLOT => 2, FORB_SLOT => 0, _ => k };
                        *v = if f < 3 && grown[f] > 0 { (n * before[f] / (before[f] + grown[f]).max(1)) as u16 } else { n as u16 };
                    }
                    *x = Searched { s, at: tick };
                }
            }
            // The reserve: rebuilt in a good season from the air, lost when overgrazed.
            let edible: i64 = t.veg.iter().sum();
            let cap_all: i64 = (0..NT).map(|k| peak_mg_m2(hi, k)).sum::<i64>() * TILE_M2;
            if s >= 500 {
                if edible * 4 < cap_all { let l = t.reserve * 5 / 1000; t.reserve -= l; t.litter.0[Sub::Plant as usize] += l; }
                else if t.reserve < cap_all { let g = ((cap_all - t.reserve) * 5 / 1000).min(air); t.reserve += g; air -= g; sun += g * Sub::Plant.energy(); }
            }
            // **Voles (ruling R1; `rulings-sources.md` R1).** Field voles: births 17 per mille a day
            // March to October and 3 in winter, scaled down as the field nears its capacity;
            // deaths 10 per mille a day in season, 8 in winter (Kielder, Lambin et al. 2025 [V]:
            // fastest monthly λ 1.24, winter survival 0.75–0.78 a month). Upkeep: they eat 600 per
            // mille of their own dry mass a day of grass and seed, respired (from field metabolic
            // rate [U]); new vole mass costs ten times its mass in food (production efficiency about
            // 2 % of all intake [S]). Short of food, the shortfall's share dies.
            let vk = VOLE_K[hi];
            if vk > 0 {
                let breeding = (59..305).contains(&doy);
                let (b_pm, d_pm): (i64, i64) = (if breeding { 17 } else { 3 }, vole_pm(doy));
                // The refuge seeding is 1 % of K (R1 table).
                // Births fall as the field fills, to the deaths' rate at capacity, so growth stops
                // there (and not at 41 % of it, where 17 a day scaled by the room left meets 10).
                let room = (vk - t.voles).max(0);
                let b_num = if breeding { (d_pm * vk + (b_pm - d_pm) * room).max(0) } else { b_pm * room };
                let born = if t.voles >= vk { 0 } else { dither((t.voles + vk / 100) as i128 * b_num as i128, 1000 * vk as i128, ti, 0xb0e5) };
                let upkeep = t.voles * 600 / 1000;
                let need = upkeep + born * 10;
                let have = t.veg[0] + t.veg[4];
                let got = need.min(have);
                let mut left = got;
                for k in [0usize, 4] { let e = left.min(t.veg[k]); t.veg[k] -= e; left -= e; }
                // What was eaten pays upkeep first, then births.
                let made = if got >= need { born } else { (got - upkeep.min(got)) / 10 };
                t.voles += made;
                air += got - made;
                heat += got * Sub::Plant.energy() - made * Sub::Lean.energy();
                let starve = if got < upkeep && upkeep > 0 { t.voles * (upkeep - got) / upkeep / 10 } else { 0 };
                // Natural deaths, less what hunters took (`vole_left`).
                let natural = dither(t.voles as i128 * d_pm as i128 * vole_left, 1_000_000_000, ti, 0xdea7);
                t.vole_taken = 0;
                let d = (natural + starve).min(t.voles);
                t.voles -= d; t.litter.0[Sub::Lean as usize] += d;
            }
            // **Rabbits (R1; `RABBIT_*`).** As voles: logistic births in the breeding season from
            // the stock plus a refuge seeding of 1 % of capacity, upkeep and births paid from grass
            // (then seed), a shortfall's share starving, and natural deaths less what predators took.
            let rk = rabbit_k[ti];
            if rk > 0 {
                let breeding = (RABBIT_BREED.0..RABBIT_BREED.1).contains(&doy);
                let born = if breeding { dither((t.rabbits + rk / 100) as i128 * RABBIT_BIRTH_PM as i128 * (rk - t.rabbits).max(0) as i128, 1000 * rk as i128, ti, 0x7ab1) } else { 0 };
                let upkeep = dither(t.rabbits as i128 * RABBIT_UPKEEP_PM as i128, 1000, ti, 0x7ab2);
                let need = upkeep + born * 10;
                // (Grass and seed; under snow twigs, shoots and bark.)
                let covered = snow_cm >= RABBIT_SNOW_CM;
                let eats: &[usize] = if covered { &[1, 2, 3] } else { &[0, 4] };
                let have: i64 = eats.iter().map(|&k| t.veg[k]).sum();
                let got = need.min(have);
                let mut left = got;
                for &k in eats { let e = left.min(t.veg[k]); t.veg[k] -= e; left -= e; }
                let made = if got >= need { born } else { (got - upkeep.min(got)) / 10 };
                t.rabbits += made;
                air += got - made;
                heat += got * Sub::Plant.energy() - made * Sub::Lean.energy();
                let starve = if covered { dither(t.rabbits as i128 * RABBIT_SNOW_DEATH_PM as i128, 1000, ti, 0x7ab7) }
                    else if got < upkeep && upkeep > 0 { t.rabbits * (upkeep - got) / upkeep / 10 } else { 0 };
                let natural = dither(t.rabbits as i128 * rabbit_pm(doy) as i128 * rabbit_left, 1_000_000_000, ti, 0x7ab3);
                t.rabbit_taken = 0;
                let d = (natural + starve).min(t.rabbits);
                // Above ground they die whole, one here and there: as often as makes up their share of the day's deaths.
                let above = d * if covered { RABBIT_SNOW_SURFACE_PM } else { RABBIT_SURFACE_PM } / 1000;
                if (hash(seed, year as u64 * YEAR_D as u64 + doy as u64, ti as u64, 0x7ab5) % RABBIT_MG as u64) < above as u64 { rabbits_dead.push(ti); }
                let d = d - above;
                t.rabbits -= d; t.litter.0[Sub::Lean as usize] += d;
            }
            // **Earthworms (R1).** Logistic net regrowth toward the habitat's stock, paid for from
            // dead plant matter at ten times the mass made [U: a tenth is a round figure for detritus feeders], the rest respired; tonight's surface share
            // starts afresh.
            t.worms_taken = 0;
            let wk = WORM_K[hi];
            if wk > 0 && t.worms < wk {
                let grow = dither(t.worms.max(wk / 100) as i128 * WORM_R_PM as i128 * (wk - t.worms) as i128, 1000 * wk as i128, ti, 0x3f0a);
                let mut left = grow * 10;
                let mut eaten = 0i64;
                for bag in [&mut t.litter, &mut t.dung] { let e = left.min(bag.get(Sub::Plant)); bag.0[Sub::Plant as usize] -= e; left -= e; eaten += e; }
                let made = eaten / 10;
                t.worms += made; air += eaten - made;
                heat += eaten * Sub::Plant.energy() - made * Sub::Lean.energy();
            }
            // **Caterpillars (R1).** Leaf-eating larvae tied to leaf-out: they grow 150 per mille a
            // day from day 110 to the peak near day 148 (Burgess et al. 2018 [V]: peak 27.6 days
            // after oak first leaf; Macphie et al. [V]: peak about 25 days wide), eating ten times
            // their gain in browse, then pupate and fall to the soil at 60 per mille a day; a small
            // overwintering stock (eggs) is kept. Peak per tile: `INSECT_K`.
            if INSECT_K[hi] > 0 {
                let ik = INSECT_K[hi];
                let other = ARTHROPOD_K[hi] * ARTHROPOD_MONTH_PM[month_of(doy)] / 1000;
                let floor = (ik / 100).max(other);
                if (110..148).contains(&doy) {
                    let grow = 150 * (t.insects + ik / 100) / 1000 * (ik - t.insects).max(0) / ik;
                    let e = (grow * 10).min(t.veg[1]);
                    t.veg[1] -= e;
                    let made = e / 10;
                    t.insects += made; air += e - made;
                    heat += e * Sub::Plant.energy() - made * Sub::Lean.energy();
                } else if t.insects > floor {
                    let d = ((t.insects - floor) * 60 / 1000).max(1).min(t.insects - floor);
                    t.insects -= d; t.litter.0[Sub::Lean as usize] += d;
                }
                // Other arthropods come back toward the season's stock where they were eaten, on ten
                // times their gain of litter, then leaves.
                if t.insects < other {
                    let want = (other * ARTHROPOD_TURN_PM * (other - t.insects) / other / 1000).max(1);
                    let mut left = want * 10; let mut eaten = 0;
                    let l = &mut t.litter.0[Sub::Plant as usize];
                    let e = left.min(*l); *l -= e; left -= e; eaten += e;
                    let e = left.min(t.veg[1]); t.veg[1] -= e; eaten += e;
                    let made = eaten / 10;
                    t.insects += made; air += eaten - made;
                    heat += eaten * Sub::Plant.energy() - made * Sub::Lean.energy();
                }
            }
            // Decay of dung and litter to the air (WO22 stand-in): 0.5 % a day of each substance.
            for bag in [&mut t.dung, &mut t.litter] {
                for sub in FOOD_SUBS {
                    let d = bag.get(sub) * 5 / 1000;
                    bag.0[sub as usize] -= d; air += d; heat += d * sub.energy();
                }
            }
        }
        self.rabbit_k = rabbit_k;
        // Carcasses are fed on (`SCAVENGED_MG_D`), and they and caches rot (`rot_day`, `larvae_mg`); remains go to litter after
        // `CARCASS_ADD` (caches `CACHE_ADD`) degree-days.
        let today = year * YEAR_D + doy;
        let day_of = |t: u32| t.saturating_sub(crate::sim::EPOCH) / DAY;
        let mut keep = Vec::with_capacity(self.carcasses.len());
        for mut c in std::mem::take(&mut self.carcasses) {
            let died = day_of(c.died);
            // One stock for all (agreed with WO22): foxes bit off theirs through the day; now the scavengers, then rot has what is left.
            // (Not on the night it died: the day it was laid out ends first.)
            let mut take = if died < today { SCAVENGED_MG_D[!scavengers_winter(doy) as usize] * c.start.min(SCAVENGED_FROM_MG) / SCAVENGED_FROM_MG } else { 0 };
            for sub in [Sub::Fat, Sub::Lean] {
                let e = take.min(c.body.get(sub));
                c.body.0[sub as usize] -= e; self.books.edge_out.0[sub as usize] += e; take -= e;
            }
            let mut larvae = larvae_mg(c.start, died, today);
            for sub in FOOD_SUBS {
                let mut d = rot_day(sub, c.body.get(sub), today);
                if sub != Sub::Plant { let e = larvae.min(c.body.get(sub) - d); d += e; larvae -= e; }
                c.body.0[sub as usize] -= d; air += d; heat += d * sub.energy();
            }
            if degree_days(died, today) > CARCASS_ADD || c.body.get(Sub::Fat) + c.body.get(Sub::Lean) < 1000 {
                let (tx, ty) = self.tile_of(c.x, c.y); let i = self.idx(tx, ty);
                self.tiles[i].litter.add(c.body);
            } else { keep.push(c); }
        }
        let mut keep_c = Vec::with_capacity(self.caches.len());
        for mut c in std::mem::take(&mut self.caches) {
            for sub in FOOD_SUBS {
                let d = rot_day(sub, c.body.get(sub), today);
                c.body.0[sub as usize] -= d; air += d; heat += d * sub.energy();
            }
            if degree_days(day_of(c.made), today) > CACHE_ADD || c.body.get(Sub::Fat) + c.body.get(Sub::Lean) < 1000 {
                let (tx, ty) = self.tile_of(c.x, c.y); let i = self.idx(tx, ty);
                self.tiles[i].litter.add(c.body);
            } else { keep_c.push(c); }
        }
        self.caches = keep_c;
        self.carcasses = keep;
        self.air = air;
        self.books.sun_in += sun;
        self.books.heat_out += heat;
        rabbits_dead
    }

    /// The share (per mille) of patch food `fk` searched out on tile `ti` at `tick` (`Searched`).
    #[inline]
    pub fn searched_at(&self, ti: usize, fk: usize, tick: u32) -> i64 {
        // (Only the patch foods' slots are searched out; fruit and worms are not tracked:
        // `species::search_slot` gives them `usize::MAX`.)
        if fk >= NS { return 0; }
        self.searched.get(ti).map_or(0, |x| x.now(fk, tick))
    }
    /// A tick of searching tile `ti` for food `fk`: the share searched rises by `1/ticks` of what
    /// is left unsearched (so `ticks` ticks search out about two thirds).
    pub fn search(&mut self, ti: usize, fk: usize, tick: u32, ticks: i64) {
        if self.searched.is_empty() { self.searched = vec![Searched::default(); self.tiles.len()]; }
        let x = &mut self.searched[ti];
        let mut s = [0u16; NS];
        for (k, v) in s.iter_mut().enumerate() { *v = x.now(k, tick) as u16; }
        let left = 1000 - s[fk] as i64;
        s[fk] += ((left + ticks.max(1) - 1) / ticks.max(1)).min(left) as u16;
        *x = Searched { s, at: tick };
    }

    /// `share` per mille of tile `ti` walked over in search of food `fk` (`cover`): that much of what is left unsearched is searched.
    pub fn cover(&mut self, ti: usize, fk: usize, tick: u32, share: i64) {
        if share <= 0 { return; }
        if self.searched.is_empty() { self.searched = vec![Searched::default(); self.tiles.len()]; }
        let x = &mut self.searched[ti];
        let mut s = [0u16; NS];
        for (k, v) in s.iter_mut().enumerate() { *v = x.now(k, tick) as u16; }
        let left = 1000 - s[fk] as i64;
        s[fk] += ((left * share + 999) / 1000).min(left) as u16;
        *x = Searched { s, at: tick };
    }

    /// Take up to `want` mg of tissue `k` at a point (a bite). Returns what was taken.
    pub fn take_tissue(&mut self, x: i32, y: i32, k: Tissue, want: i64) -> i64 {
        let t = self.tile_at_mut(x, y);
        let e = want.min(t.veg[k as usize]).max(0);
        t.veg[k as usize] -= e;
        e
    }

    /// Whether worms are up on a meadow or open tile at `hour` of day `day` (days since the run's
    /// start): a damp night, by a seeded draw per night by month (`DAMP_NIGHT_PM`). The night that
    /// begins on the evening of day `d` runs to the morning of `d + 1`.
    pub fn worms_out(&self, day: u32, hour: u32) -> bool {
        // (None through lying snow, over cold ground [U: no count of worms under snow read].)
        if !worm_hour(hour) || self.snow.cm > 0 { return false; }
        let night = if hour < 6 { day.wrapping_sub(1) } else { day };
        let m = month_of(night % YEAR_D);
        hash(self.seed, night as u64, 0, 0xda3b) % 1000 < DAMP_NIGHT_PM[m]
    }

    /// Worms within a forager's reach on a tile tonight (if out): the surface share of its stock,
    /// less what was taken since midnight; none off a short sward.
    pub fn worms_up(t: &Tile) -> i64 {
        if !matches!(t.hab, Habitat::Meadow | Habitat::Open) { return 0; }
        (t.worms * WORM_UP_PM / 1000 - t.worms_taken).max(0)
    }

    /// Bury `body` at a spot as `owner`'s cache of food class `cls` (`Cache`). Returns its id.
    pub fn add_cache(&mut self, x: i32, y: i32, owner: u32, cls: u8, made: u32, body: Mass) -> u32 {
        let id = self.next_cache; self.next_cache += 1;
        self.caches.push(Cache { id, x, y, owner, cls, made, body });
        id
    }

    pub fn add_carcass(&mut self, x: i32, y: i32, species: u8, animal: u32, born: u32, female: bool, died: u32, body: Mass) -> u32 {
        let id = self.next_carcass; self.next_carcass += 1;
        let start = body.get(Sub::Fat) + body.get(Sub::Lean);
        self.carcasses.push(Carcass { id, x, y, species, died, body, start, born, female, animal });
        id
    }
}
