# fv-rot

What lives on dead matter: microbes, moulds and the insects that eat a
carcass, as labels on the engine's own matter. Every gram rotted is oxygen
used, carbon dioxide and water given off, and heat, all booked.

## Assumptions

Values with no measurement behind them, or only a loose one. **[U]**: a guess
or a fit. **[approx]**: the size is from the source named, the exact number
isn't. Sourced and calibrated rates (litter, wood, humus) are documented where
they are defined, in `src/lib.rs` (`Params`), and checked in
`tests/calibration.rs`. Owner of every row: the lead, until a rot
worker is named (they came from WO22).

| What | Value | Mark | Basis |
|---|---|---|---|
| Larder beetles' feeding rate (`beetle_rate`) | 4 ‰ of the starting soft tissue a day at 25 °C | [U] | Fitted, not measured. Target given by the lead (for Megyesi et al. 2005): an open carcass comes to bone at 1,300 degree-days above 0 °C, a third either way (870 to 1,730). Gives 1,170, 1,260 and 1,275 at 15, 20 and 25 °C in air at 50 % humidity. The band is for open, drier air only |
| Coldest the beetles feed (`BEETLES_COLD`) | 10 °C | [U] | Estimate. The tropical hide beetle stops breeding at 15 °C (Richardson & Goff 2001); temperate ones stand more cold. In air that is always 8 °C a carcass stays leather for good (at 10 °C flies still lay, and finish it) |
| Dryness the beetles need (`BEETLES_DRY`) | All they can eat at 400 g of water a kg dry or less, nothing at 800 | [U] | Set to begin where the larvae leave off. For the larvae it is the moisture of the wet inside they feed in (`fv_core::hide::moisture_inside`, from the drying rule's own layer; nothing fitted); for the beetles, and for flies laying, the whole body's |
| Blowfly larvae (`larvae_rate`) | 212 ‰ a day at 25 °C, at the peak: two thirds of the body in all | [U] | The share was fitted to Payne 1965: open carrion 90 % gone in about 6 days at 25 °C |
| Maggots' clock (`LARVAE_LEAVE`) | *Calliphora vicina*'s, in degree-days above 1 °C: a batch of eggs is grown by 105, most of it from 65 on, and leaves at 126 | sourced | The 1 °C: Donovan et al. 2006 (abstract read). The rest: 792 maggots measured at 16 and 25 °C and the days they stopped feeding, flies from Frankfurt and London (Limsopatham et al. 2018, *PLoS ONE* 13:e0207188, CC BY, read with its data). That they eat as they grow is [own] |
| Warmest for maggots (`MAGGOTS_WARM`, `MAGGOTS_HOT`) | No faster above 25 °C; nothing eaten above 34 °C | sourced; the stop [own] | The same fly grew in a straight line from 10 to 25 °C (Rivers 2024, *J. Med. Entomol.*, doi:10.1093/jme/tjae145) and took 388 hours from egg to fly at 25 °C, 385 at 28; at 34 °C, the hottest tried, its maggots died only after they had fed (Chen et al. 2026, *Forensic Sci. Int.*, doi:10.1016/j.forsciint.2026.112970). Abstracts read |
| How long flies go on laying (`LAID_OVER`) | Evenly over the first 76 degree-days above 1 °C | [approx] | Flies were there in large numbers while pigs were fresh and bloated (Woolf, Simmons & Singh 2016, read), which ends about 80 degree-days above 0 °C (Megyesi et al. 2005). That they lay evenly, and stop then, is [own]. No count of eggs by day was found |
| Flies coming back to a dried body that rain wets (`later_brood`) | A brood with a fifth of the first's appetite | [U] | That they come back: Du Toit et al. 2024. No size found, and it matters: in the twelve days after 10 mm of rain a stalled pig-sized body loses 1.4 % of the soft tissue it first had without them, and 4.4, 5.9 and 6.7 % with a tenth, a fifth and two fifths |
| How thick the outside seals as a body dries (`Hide::crust_um`) | 1 mm, once dried right out | Fitted to the Du Toit gate [U] | A pig's skin is about 2 mm. Set where a dried body stays stalled and 10 mm of rain restarts it, as in that study. At 2 mm it goes on losing a little (0.7 points in 12 days); at 3 mm bodies without insects no longer turn to leather |
| How fast water passes through it (`Hide::through_20`) | 0.144 × 10⁻¹⁰ m²/s at 20 °C | sourced | Pork loin in air at 50 % humidity, 10 to 30 °C (Palmia, Pecoraro & Ferri 1993) |
| Coldest that flies lay (10 °C) | 10 °C | sourced | *Calliphora vicina* still laid at 10 °C; two other species stopped at 16 and 17.5 °C (Ody, Bulling & Barnes 2017). The maggots are that fly's too. In high summer greenbottles do much of the work; at 25 °C a kilogram body goes at the same pace as it did with theirs. **Not modelled:** none die of cold or of heat (below) |
| Driest that flies lay on (`BEETLES_DRY`, lower end) | 400 g of water a kg dry; none on leather | [approx], the number [U] | On du Toit et al.'s stalled pigs, once the tissue dried again after 10 mm of water, "flies no longer deposited eggs". Reviews say the same of dry and mummified bodies (Obafunwa, Roe & Higley 2025; seen in summary, not in full), with rare exceptions. A donor's body that mummified over winter was first laid on 115 days on, after spring rain had partly wetted it (Owings et al. 2022, read in full). No measured moisture limit found |
| Least a brood of maggots eats (`CLUTCH`) | As if from 26 g of dry soft tissue | [approx] | Built from parts, not fitted: one batch of 150 to 200 eggs; a grown *Calliphora vicina* maggot of 104 mg (a mean from one preservation study); 32 % of it dry; the model's third of what it eats kept; two thirds of a body eaten by a brood. The egg count and the maggot's weight were read in search summaries, not in the papers. A count agrees: 1 140 mice of 20 to 30 g, each left out for a day near Frankfurt, held 218 111 grown maggots, 191 each (Scientific Reports 2025, s41598-025-90522-1, read). **Unsettled:** that is a batch a day, where ours is one in all, spread over the days of laying. With one a day, bodies of 20 to 100 g would be gone by day 4 to 6 at 18 °C, sooner than mice (7 to 8 days, Putman 1977) and birds (not gone on day 7, Moraleda et al. 2022) were. More than a mouse or small bird holds, so its maggots eat it all. Around 100 g is a known gap: how many flies lay on a body of a given size isn't known to us |
| Water in straw that still stands (`STANDING_WATER`) | 120 g a kg dry | [U] | Air-dry. What fv-plants keeps its dead grass at; rot must use the same, or it would count the difference as damp in what lies |
| Pace of protein in soil and litter (`protein`, `SOFT_CN`) | Flesh's own rate (`k_flesh`), for the share of the quick pool richer in nitrogen than dead microbes | [approx] | Blood is C:N 3 (blood meal: 49 % carbon, 15 % nitrogen, University of California notes). Not fitted: see the check against blood meal in the store's `research/rot-validation.md`. Its pace changes with warmth by Q₁₀ 1.5 (`kin::protein_temperature_response`), as binding to minerals holds it back: 0.8 to 2.2 measured in six soils (Noll et al. 2019, read in full). Leaf and grass litter are never that rich, so their pace is as it was |
| Share of the carbon of dead plants that microbes keep (`kin::carbon_kept`) | 4.5 × (C:N)^−0.76, at most 0.60 | Manzoni et al. 2008 (*Science* 321:684, figure 3A, read): 55 kinds of litter in the field, with 0.03 to 3 % nitrogen; the most from Sinsabaugh et al. 2013 (abstract read) | Not fitted by us. For litter, wood and soil. Of humus they keep 0.215 (RothC, as below), of flesh and food 0.45. **Not as they have it:** they fix the share by the litter as it was at the start, ours changes as it rots; ours uses it for blood (C:N 3) too, richer than their litter; the 0.60 isn't theirs. Over three months, dead plants turn from giving nitrogen to taking it at a C:N of about 35; their curve says 45 with as much carbon left. (Manzoni 2017's 4.4 × (C:N)^−0.70 stood here before; its 4.4 is loose, 0.2 to 8.5) |
| Carbon to nitrogen of microbes that grow on dead plants (`ON_LITTER_CN`) | 10 by mass | Manzoni et al. 2008 (the same) | What they set it at to get the share above, so the two go together. Microbes that live on humus, flesh and food stay at 8 |
| Of what microbes keep in litter, wood and soil, the share that is humus at once (`HUMUS_OF_KEPT`) | 54 %, with its share of their nitrogen | RothC-26.3's guide (Coleman & Jenkinson 1996, read) | RothC says it of all that rots, so it goes for litter, humus and dead microbes alike |
| How fast humus rots (`k_som`) and microbes die (`k_death`) in litter, wood and soil | 0.02 and 0.66 a year at RothC's pace of 1 (about 9 °C, moist, bare) | RothC-26.3's HUM and BIO (Rothamsted's `RothC_Py.py`, read) | The only two of our rates that are RothC's, so the next three rows go for them alone. Litter's (`k_lit_m`, `k_lit_s`), wood's and nitrification's are from elsewhere and go by `kin::soil_temperature_response` and `kin::f_wet` |
| Those two by temperature (`kin::humus_temperature_response`) | 47.91 / (1 + e^(106.06 / (T + 18.27))), none below −5 °C | RothC-26.3 (the same) | 0.13 of its 10 °C pace at 0 °C, 2.6 times at 20 °C. Level from 35 °C and none at 55 °C [own]: RothC's has no top |
| Those two by dryness in soil (`kin::f_wet_humus`) | Full speed until 44.4 % of the water plants can have is gone, then in a line to 0.2 at the wilting point | RothC-26.3 (the same) | On fv-plants' field capacity and wilting point (70 and 30 % of the pores). Drier than wilting, down to none at 5 % [own]; wetter than field capacity, down to 0.3 when full (Linn & Doran 1984) |
| Those two under living plants (`kin::UNDER_PLANTS`) | 0.6 of their pace on bare ground | RothC-26.3 (`RMF_PC`, the same) | The plants say which columns (`Rot::set_covered`, `Flora::covered_columns`): living grass, or a living tree, in leaf or not. Until they do, all ground is bare, and a debug build stops if live matter was handed over without it |
| Char in what rots (`PLANT_CHAR`, `WOOD_CHAR`, `HUMUS_CHAR`) | 26.3, 22.5 and 35 for each 100 of volatile matter | The engine's own make-up of leaves, grass, wood and soil | In the engine char is what is left when matter burns. Unburnt, it is as much plant as the rest, so it rots with it, breathed out as carbon. What a fire leaves is charcoal and stays. **An oddity:** as the pure carbon the engine burns, it makes a leaf 57 % carbon, where nitrogen is worked out at 48.4 % of all its dry matter |
| How fast dead leaves and grass rot (`k_lit_m`, `k_lit_s`) | 2.76 and 1.52 a year at 25 °C | Fitted, one factor for both, to Zhang et al. 2008's leaf litter at 5, 15 and 25 °C | Ours loses 0.25, 0.65 and 1.16 a year, theirs 0.27, 0.65 and 1.02. They were 4.0 and 2.2, fitted to the same while a fifth of the leaf couldn't rot |
| Soil carbon that never rots | A tenth of soil's organic matter, as char (6 of its 20 parts in a thousand of char) | RothC's rule, 0.049 × (t of carbon a hectare)^1.139 (Falloon et al. 1998 [U], as RothC's guide has it), gives 0.09 for our topsoil's 88 t | Set when a cell is taken on, and by fires after (`Patch::rots_char`). Old worlds' char beyond that is taken for charcoal |
| How much slower all rots with depth in soil (`kin::slower_with_depth`) | A logistic curve, 0.06 a cm, that averages 1 over the top 23 cm (RothC's layer): 1.35 at the very top, half speed about 29 cm down, a sixth at 50 cm | The curve RothPC-1's (Jenkinson & Coleman 2008), **restated**: the paper is closed to us. The 0.06 [U] | Others give 0.04 to 0.08; fitted elsewhere, 0.06 under crops and 0.08 under sown pasture, and under native pasture 0.14, the edge of what was allowed (Van Kretschmar et al. 2025, read; they give no unit, and that theirs is this one is our reading). Always fitted together with the carbon that moves down, which ours doesn't. **Known gaps** (`tests/meadow.rs`): a model meadow's topsoil loses 0.25 to 0.33 % of its carbon a year, whatever the steepness, where Park Grass's keeps it; deeper soil gains none |
| What becomes of dead microbes in litter, wood and soil (`death_to_som`, `death_breathed`) | 11.6 % humus, 78.5 % breathed out, the rest microbes again | RothC-26.3's own guide (Coleman & Jenkinson 1996, read), at 20 % clay | Its nitrogen goes to the soil with what is breathed out. Checked against litterbags in the store's `research/rot-validation.md`; late rot and roots are known gaps |
| Ammonium and nitrate in a soil cell newly taken on | 5 and 10 mg of nitrogen a kg of topsoil; less in soil poorer in organic matter, in proportion | [approx], the proportion [U] | Topsoil's from the soil note §3.3. Deep soil taken on with topsoil's share would start too rich. `Rot::give_n` replaces it where the plants kept count |
| Water that maggots leave with (`LARVAE_WATER`) | 68 % of their weight | sourced | Barton et al. 2019: 218.7 g in 322.2 g of maggots |
| Skin of a small body (`fv_core::hide::own_skin`) | Volume to the 2/3 by itself, to the 1/2 for a limb | [approx] | Shape alone: about 40 cm² for a 17 g bird |
| Purge fluid draining from a carcass (`k_purge`) | 6 a year at full bloom | [approx] | Carter et al. 2007: a large share of the soft tissue enters the soil |
| Wettest soil a carcass drains into (`DRAIN_TO`, `SEEP_TO`) | 65 % and 62 % of the pores | [approx] | Decomposers still work at full rate there (Linn & Doran 1984) |
| Soft tissue left when it is drawn as bone (`BONE_BELOW`) | 6 % | [U] | A choice of look: chemistry and rates don't change at it |
| Body fat rotting (`k_fat`) | 5 a year at 25 °C, with air (flesh: 20) | [U] | No measured rate for a carcass found. Slower than flesh because it must be split first and has almost no nitrogen; none rots without oxygen |
| Water in fresh body fat (`FAT_WATER`) | 150 g a kg dry (13 % of the tissue) | [approx] | Fat tissue holds about 10 to 30 % water |
| Nitrogen in fat tissue (`cn_fat`) | about 5.6 g a kg dry | [approx] | Fat tissue is about 3 % protein (Martin et al. 1994) |
| Microbial death in a bloom (`k_death_bloom`) | about 0.1 a day | [approx] | Blooms turn over in days, not a year |
| Rain on a carcass (`book::rain_on`) | All that falls soaks in, up to what its tissue holds; the rest goes to the soil below (to 62 % of its pores), then away | [U] | No measurement found. Real hide sheds some while it is whole |
| Mineral nitrogen leaching (`k_leach`) | about 0.1 a day at full wetness | [approx] | To be checked against field drainage once rain falls here |
| Nitrogen fungi draw up (`draw_up`) | all of last step's shortfall | [approx] | Frey et al. 2000 show the transport, not this rate |
| Ammonia lost (`k_nh3_flesh`, `k_nh3_soil`) | 10 to 30 % of a carcass's nitrogen in four weeks at 20 °C | [approx] | From urine patches and manure; no measurement on a carcass was found |
| Mould spreading on food (`SPREAD_REF`) | 3 mm a day at 22 °C | [approx] | 2 to 5 mm a day on rich media (Pitt & Hocking 2009) |

Stand-ins: the larvae and beetles are rates, not animals, until the insect
layer supplies them. Gas from rot without oxygen is booked as the engine's
wood gas, with the right energy but not the right molecules.

## Weather

Days skipped have their own weather (`Rot::weather_ahead`, from the plants'
calendar: `Flora::weather_on_day`). Each day the air, the ground and whatever
lies on it come to that day's mean temperature and humidity, deeper soil late
and less (`fv_core::weather`), and its rain falls on carcasses under open sky
or trees; the plants water all other ground. Not yet in a valley: there it
rains, but a skip keeps one temperature.

In real weather it decides whether a body without insects ever comes to bone.
Lyneham's daily rain, temperature and humidity (`fv-weather`, from 1962), a
small body (one 10 cm column, two cells high):

| Died in | No insects, no rain | No insects, rain | Insects and rain |
|---|---|---|---|
| January | stays leather | bone in 268 days | bone in 140 days |
| April | stays leather | bone in 242 days | bone in 58 days |
| July | stays leather | bone in 261 days | bone in 77 days |
| October | stays leather | bone in 271 days | bone in 211 days |

(The browser's weather is still the plants' calendar: a smooth year, 80 %
humidity and an even 2.2 mm of rain a day.)

Drying starts at the air's pace and ends at the hide's: the outside seals as it
dries, so what is wet inside, or wetted by rain, stays wet for days to weeks.

An experiment agrees that water restarts it: pigs that had dried out and
stalled began to rot again after about a 10 mm rainstorm's worth of water,
while those kept dry mostly stayed as they were (Du Toit et al. 2024, *J.
Forensic Sci.* 69: 1407-1420; twelve pigs in South Africa). It gives no figure
for how much water goes in, so that stays a guess above.

One column's rain can fall twice, or not at all, for the rest of a skip in
which the body on it rots away or a new one falls: the plants look for bare
ground only when a skip starts. The books stay exact.

## Known gaps

Each has a test expected to fail, listed in `fv-soak/known-gaps/`, unless it
says otherwise.

- **No sun on the slow clock.** Sun and shade make no difference to a carcass
  over days; "shade" only means more humid air.
- **No ice.** Wet ground and bodies stop at 0.5 °C on a skipped frosty day. A
  body then dries as a frozen one would, but microbes that work near freezing
  don't quite stop. (Test: `moist_ground_freezes`, in fv-core.)
- **Fat burns on without a wick.** Once lit, body fat keeps burning by itself.
  Real body fat goes out without a wick (cloth, charred wood) or heat from
  outside.
- **Fat needs air beside it to burn.** It gives off no vapour without oxygen,
  so fat dripping into flames doesn't flare. It doesn't melt, run or drip
  either.
- **Old fat never becomes soil.** The last wisp of it lies there for good.
- **A wooden roof doesn't keep rain off,** a body or the grass: a plank can't
  be told from a branch yet. Stone and soil do.
- **A carcass's fluid spreads one cell sideways,** which is 10 cm. With 5 cm cells
  the dark patch round a body would be too narrow. (WO22, 25 December 2026; no test
  yet.)
- **A small body's fat counts as dry meat,** as it is mixed into the flesh. In steady
  dry air (35 % humidity) a dead tit turns to leather with 58 % of it left. This is a
  step back: before 25 December 2026, with a greenbottle's maggots, it was 13 %.
- **No heat or cold kills maggots.** On a body beside a fire they stop above 34 °C, and
  go on if it cools, even if it was cooked. (WO22, 27 December 2026; no test yet.)
- **On the fast clock** far-off rot is within about 1 % of near, not exact.

## Checked against, not fitted to

**A rabbit's budget** (Barton et al. 2019, Food Webs): 1 456 g carcasses with
flies on grassland near Canberra, 20 days at a mean of 23 °C. Shares of the
fresh body, against 1 485 g here at a steady 23 °C. They give no humidity.

| | Barton | Here, 40 % humidity | Here, 60 % |
|---|---|---|---|
| Evaporated | 45 % | 45 % | 38 % |
| Maggots, fresh weight | 22 % at their peak (day 4) | 17 % in all | 17 % in all |
| Remains | 9 % | 15 % | 15 % |
| Water into the soil | 9 % | 8 % | 16 % |

The test `a_rabbits_mass_goes_where_barton_found_it` holds each within 8
points. Remains are the furthest off.

**A dead mouse in summer** (Putman 1977, J. Anim. Ecol. 46:853-866, abstract):
rodents left out in England in summer and autumn were found by flies at once
and reduced to "a residue of bones and hair" within 7 to 8 days, their maggots
crowded and short of food. Here, at 16 °C and 75 % humidity, 20 g and 30 g are
bone on day 7 (`maggots_clear_a_dead_mouse_in_about_a_week`).

**A rat's first days, with no scavengers** (Inger, Cox, Per, Norton & Gaston 2016,
Ecology and Evolution 6:7015-7023, CC BY, read): in three English towns from May
to September, rats of 250 to 300 g lost about 5 % of their weight in 2 to 4 days
where no bird or fox found them, and 9.6 % by ten caged controls. Here a rat of
257 g on Lyneham's real days loses 6.2 % in three, 5.7 of it water (7.0 and 6.5 in 5 cm cells)
(`a_caged_rat_loses_as_little_in_three_days_as_in_english_towns`). It says
nothing of the later days, when maggots do most of the work.

**Piglets in the cool half of the year** (Biology 2023, 12:1164, CC BY, read):
piglets of 0.8 to 2.7 kg, caged at Den Ham in the Netherlands from 2015 to 2019.
In spring they were past active decay 38 days on; in winter still in it then, and
past it by day 92. Here one of 1.75 kg on Lyneham's real days, a mean of twelve
years, has 21 % of its soft tissue left 38 days after 21 March, and 51 and 18 %
after 38 and 92 days from 21 December (active decay is 75 to 25 %:
`a_piglet_goes_in_a_cool_spring_and_a_winter_as_dutch_ones_did`). The spring ones
differ a lot by year, from none left to 55 %, by when the first warm day comes: in
five of the twelve they are still in active decay. This is what the bluebottle's
clock was judged by; nothing was fitted to it.

**A dead bird's first week** (Moraleda, Gómez-Catasús, Schuster & Carrascal
2022, Scientific Reports 12:16188): 90 chicks, pigeons, quail and hens on
Lanzarote and Fuerteventura in March. Fresh or bloated for under three days; by
the seventh their soft tissue was going, but on average not gone, whatever the
size. Here bodies of 60 g, 80 g and 1 kg at 18 °C, at 40 and 70 % humidity,
have 18 to 51 % of it left on day 7
(`a_dead_bird_big_or_small_is_past_bloat_and_not_yet_bone_in_a_week`). Their
chicks are given only as under 100 g, and had been frozen; ours of 40 g is
bone on day 7, about a day sooner than theirs.
