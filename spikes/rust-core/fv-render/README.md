# fv-render notes

The renderer draws what the sim sends, and changes nothing in it. These notes
keep the figures behind its look, with their sources. A figure with no source
is marked [U].

## How bright the fire is

The renderer takes the fire's light as the sim gives it. Measured against
heat output, that light is about right (WO28, 25 Dec 2026).

The scene is `scene::campfire(72, 32)`: a 0.4 m square of kindling on grass,
with light packets, under `Sky::NIGHT`. Each row is a mean over ±20 ticks.

- Heat is the drop a tick in `totals().chemical − books.edge_chemical()`.
- Glow is the sum of `ViewCell.glow`, in visible watts.
- Lumens are 683 × ∫Planck·V(λ) over each band (red 600–700 nm, green
  500–600 nm, blue below 500 nm), for soot (κ ∝ λ^−0.83) at 1400 K. That
  matches the glow's own ratios (g/r 0.167, b/r 0.011) and gives 80, 576 and
  95 lm/W.
- "Flat" is a ring of grass tops 1.5 m out.
- "Head-on" is a stone face 1.5 m out, facing the fire. "Even" is the
  lumens spread evenly over 4π, at 1.5 m.

| tick | heat kW | glow W | lm | lm per W of heat | flat lux | head-on lux | even lux |
|---|---|---|---|---|---|---|---|
| 300 | 41.9 | 5.8 | 871 | 0.021 | 4.0 | 5.4 | 31 |
| 419 | 49.1 | 6.9 | 1031 | 0.021 | 1.2 | 6.1 | 37 |
| 600 | 99.8 | 15.6 | 2349 | 0.024 | 6.9 | 25.1 | 83 |
| 1000 | 143.7 | 25.2 | 3785 | 0.026 | 14.0 | 57.1 | 134 |

The light readings at 1.5 m vary by about ±50% from row to row, from the
packets.

Head-on is only about 15–45% of the even figure. By `fire_budget`, 43% of the
visible light lands back on the fire's own fuel, 9% in smoke and air, and
27% on the ground close by.

**Expected: about 0.004–0.08 lm per W of heat**, from the radiant fraction
times the efficacy of soot light:

- **Radiant fraction:** 0.28 ± 0.04 for vegetation (Douglas fir 0.23,
  excelsior 0.30). Sung et al. 2025, NIST TN 2314,
  https://doi.org/10.6028/NIST.TN.2314.
- **Soot light:** 0.015, 0.047, 0.125 and 0.29 lm per radiated W at 1200,
  1300, 1400 and 1500 K (Planck × λ^−0.83 × CIE 1924 V(λ)). The flame
  temperature, 1200–1500 K, is [U].
- **One measured hearth: about 0.004.** Medina-Alcaide et al. 2021, PLoS ONE
  16(6): e0250497, https://doi.org/10.1371/journal.pone.0250497, experiment
  8:
  - 912 g of juniper and oak, burnt at no more than 0.51 g/s, which is
    7.6–9.1 kW at 15–18 MJ/kg;
  - 40–45 cm flames with white smoke;
  - 3.07 cd, which is 38.6 lm.
- **A candle: about 0.14.** Metropolitan Gas Act 1860 candlepower: 0.981 cd
  from 7.8 g/h of spermaceti. At about 40 MJ/kg [U] that is 12.3 lm from
  about 87 W.

So the sim's fire, at 0.021–0.026, is inside the range. It is brighter than
Medina's hearth because it is bigger, not because it gives more light per
watt.

Note that the kindling keeps growing, to 144 kW by tick 1000, which is
bonfire-sized. A camp fire is about 10–40 kW. That is with the engine. Until
it is fixed:
- take night stills at ticks 300–400;
- quote the fire's kilowatts beside every night picture.

## How bright the moon is

`Sky::moon()` sets 2,400 µW/m² over every band. 59% of that is infrared, so
the visible part gives 0.14 lux on flat ground and 0.18 lux facing the moon.
The lumens use 128, 557 and 31 lm/W: the sun's spectrum at 5778 K, sloped by
the ROLO reflectance. A real full moon gives 0.1–0.3 lux.

Grass cells record no moonlight yet. Each cell takes its loss in whole µJ,
and the grass's share rounds to 0, so the moonlight lands in the soil
underneath. That is the engine's to fix. The renderer doesn't paint over it.

## What the tone curve must do (targets, 27 Dec 2026)

Every picture is now drawn at its true light: a one-shot view used to show
everything at 0.4 of its light by night and 0.1 by day (a first view's
averages rising from nothing, times the flicker's ×4 cap). The curve that
shows that light has these targets, each with a test, and starts once the
engine's two daylight changes (light lost in the air, sky through the
sides) are in:

- **A firelit pool keeps its hue.** Its middle may roll off bright but not to
  white: blue no more than 0.6 of red
  (`a_campfires_ground_pool_holds_its_warm_hue_and_does_not_clip_to_white`).
- **A person stands out as well by moonlight as by day.** At least 0.95 of the
  day's figure-to-ground ratio
  (`a_person_in_the_open_reads_under_the_moon_as_the_ground_does`). Today
  the day ratio sits in the curve's shoulder, and the night eye no longer
  flattens its curve, so the moonlit ratio falls.
- **Night contrast in grass is no larger than by day.** Light and dark grass by
  moonlight differ by no larger a ratio than in sunlight (an eye sees less
  contrast at night, not more).
- **The white end.** A white surface in full sun shows at about 235–240, others
  within a couple of levels.
- **One scene, one hue, whatever the scale.** The night tint and the sun-share
  colour go by absolute light (W/m²), so the same scene drawn at a tenth of
  its light turned cool and blue-grey (the round-5 dusk reels at an 8.5°
  sun). They should follow what the eye is adapted to and how much light
  there truly is, once, in the one eye the twilight exposure work builds;
  moonlit ground is rod-lit, grey, whatever the eye beside a fire is doing.
