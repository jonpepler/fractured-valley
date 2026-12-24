# fv-weather

One weather for the whole valley. Plants, rot and wildlife all read the same
day from here, so a wet day for the grass is a wet day for the fox. The
planet's own climate takes its place later, behind the same interface.

- `Climate` and `Day`: the interface, copied from the planet worker (keep in
  step, see `src/planet.rs`).
- `Lyneham::on(day)`: 21 real years, 1962 to 1982, at RAF Lyneham in
  Wiltshire (51.50 N, 1.99 W, 145 m). Source: GHCN-Daily station UKE00102158,
  doi 10.7289/V5D21VHZ. Reading a day is a table lookup, so summing a week is
  cheap.
- `light`: sunshine by the month, moved here from the plants' calendar.

No dependencies, and integers only.

## The calendar

Day 0 is 1 January 1962. Every year has 365 days: the readings of the five
29 Februaries are dropped, rain included, and later days keep their dates.
After 7,665 days it starts again.

## Measured, filled in or estimated

| What | Where it comes from |
|---|---|
| Rain and snow together | Measured, none missing |
| Lowest and highest temperature | Measured. 153 lows and 141 highs were missing: a straight line between the days either side (never more than 3 in a row), flagged by `Lyneham::filled` |
| Snow lying | Measured. 3 depths were missing: the day before's, flagged. All three have bare ground either side |
| Crust on the snow | Worked out from the temperatures by WO26, copied as it is |
| Mean temperature | Halfway between lowest and highest |

## Assumptions

Owner of every row: WO22, but the last (WO25).

| What | Value | Mark | Basis |
|---|---|---|---|
| Rain or snow (`SNOW_BELOW_MC`) | All of a day's fall is snow when the mean is below 1 °C | [U] | The station gives one total |
| Humidity | The dew point is the night's lowest temperature plus 0.2 to 1.3 °C, by month | [U] | FAO-56 (Allen et al. 1998), corrected to ten years measured there: see below |
| Sunshine | By the month, whatever the day's weather | stand-in | German climate normals: not in the station's record |

### The humidity estimate

FAO-56 takes the night's lowest temperature as the day's dew point. Checked
against dew points measured at Lyneham itself, that is 4 points of humidity
too dry over the year, and 6 to 8 points too dry in autumn and winter. So the
dew point is set above the night's low by an amount for each month
(`DEW_ABOVE_LOW_MC`, 0.2 to 1.3 °C), which brings each month's mean to the
measured one.

- **Measured:** NOAA Global Summary of the Day, station 03740 (Lyneham),
  1973 to 1982: ten of the record's 21 years, 3,562 days with every reading.
  The same correction is used for all 21, so the years are alike.
- **How well it carries over:** fitted on the odd years alone, each month of
  the even years comes out 1 to 4 points off, mostly too damp.
- **Single days are still rough:** 10 points out, typically (11 before).
- FAO-56 divides the dew point's vapour pressure by the average of saturation
  at the day's lowest and highest temperature. Here it is divided by
  saturation at the mean temperature, which gives a slightly higher humidity
  and lets a reader get the dew point's vapour back.

## Known gaps

- **Sunshine is a monthly table, not the station.** A wet day is as bright as
  a dry one. It has a test expected to fail, listed in
  `fv-soak/known-gaps/`.
- **No wind.** It was measured at Lyneham from 1973 (the same NOAA record), so
  a monthly mean can be added when something needs it.
- Rot can read it (`Rot::weather_ahead`), but no scene or page uses it yet, nor
  do plants or the wildlife. Each switches with its own check of what changes.
