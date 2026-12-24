# fv-rot

What lives on dead matter: microbes, moulds and the insects that eat a
carcass, as labels on the engine's own matter. Every gram rotted is oxygen
used, carbon dioxide and water given off, and heat, all booked.

## Assumptions

Values with no measurement behind them, or only a loose one. **[U]**: a guess
or a fit. **[approx]**: the size is from the source named, the exact number
isn't. Sourced and calibrated rates (litter, wood, humus) are documented where
they are defined, in `src/lib.rs` (`Params`), and checked in
`tests/calibration.rs`. Owner of every row: WO22.

| What | Value | Mark | Basis |
|---|---|---|---|
| Larder beetles' feeding rate (`beetle_rate`) | 4 ‰ of the starting soft tissue a day at 25 °C | [U] | Fitted, not measured. Target given by the lead (for Megyesi et al. 2005): an open carcass comes to bone at 1,300 degree-days above 0 °C, a third either way (870 to 1,730). Gives 1,095, 1,220 and 1,200 at 15, 20 and 25 °C in air at 50 % humidity. The band is for open, drier air only |
| Coldest the beetles feed (`BEETLES_COLD`) | 10 °C | [U] | Estimate. The tropical hide beetle stops breeding at 15 °C (Richardson & Goff 2001); temperate ones stand more cold. In air that is always 10 °C a carcass stays leather for good |
| Dryness the beetles need (`BEETLES_DRY`) | All they can eat at 400 g of water a kg dry or less, nothing at 800 | [U] | Set to begin where the larvae leave off |
| Blowfly larvae (`larvae_rate`) | 125 ‰ a day at 25 °C, at the peak | [U] | Fitted to Payne 1965: open carrion 90 % gone in about 6 days at 25 °C |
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
| January | stays leather | bone in 422 days | bone in 192 days |
| April | stays leather | bone in 356 days | bone in 58 days |
| July | stays leather | bone in 288 days | bone in 79 days |
| October | stays leather | bone in 314 days | bone in 212 days |

The air has to be damp as well: held at 15 °C and 50 % humidity, the same rain
dries off too fast, and the body stays leather. (The browser's
weather is still the plants' calendar: a smooth year, 80 % humidity and an even
2.2 mm of rain a day.)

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
- **Blowflies don't come back.** Their maggots feed once, while a body is
  fresh. In that experiment they returned to the rewetted pigs. (No test yet.)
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
- **On the fast clock** far-off rot is within about 1 % of near, not exact.
