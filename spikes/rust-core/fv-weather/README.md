# fv-weather

One weather for the whole valley. Plants, rot and wildlife all read the same
day from here, so a wet day for the grass is a wet day for the fox. The
planet's own climate takes its place later, behind the same interface.

- `Climate` and `Day`: the interface, copied from the planet worker (keep in
  step, see `src/planet.rs`).
- `Lyneham::on(day)`: 21 real years, 1962 to 1982, at RAF Lyneham in
  Wiltshire (51.50 N, 1.99 W, 145 m). Source: the Met Office's own
  record, MIDAS Open station 00886; the day's dew point from the ERA5 reanalysis
  (Copernicus). Reading a day is a table lookup, so summing a week is cheap.
- `light`: sunshine by the month, moved here from the plants' calendar.

No dependencies, and integers only.

## The calendar

Day 0 is 1 January 1962. Every year has 365 days: the readings of the five
29 Februaries are dropped, rain included, and later days keep their dates.
After 7,665 days it starts again.

## Measured, filled in or estimated

| What | Where it comes from |
|---|---|
| Rain and snow together | Measured, none missing: from 09 UTC on the day to 09 the next (the very last day's only to 21) |
| Lowest and highest temperature | Measured: the low from 09 UTC the day before to 09 on the day, the high from then to 09 the next. 1 low and 3 highs were missing: a straight line between the days either side, flagged by `Lyneham::filled` |
| Snow lying | Measured, at 09 UTC. 3 depths were missing: the day before's, flagged. All three have bare ground either side |
| Crust on the snow | Worked out from the temperatures by WO26's rule (`data/midas.py`) |
| Mean temperature | Halfway between lowest and highest |
| Humidity | From ERA5's dew point that day (reanalysis, not the station), capped at saturation: see "The humidity" |

### The station's record

`data/midas.py` makes the daily table from the Met Office's CSV files (MIDAS Open,
dataset version 202607: UK daily temperature, hourly rainfall and daily weather
observation data), and `data/pack.py` packs it. The files themselves are kept
outside this repository. The station read at 09 and 21 UTC, so two readings make a
day.

- **Seven days have only one of the two** for a low or a high (and the last day for
  its rain). They take the one that nearly always decides it: 09's for a low, 21's
  for a high.
- **One day's low was above its high** (20 December 1966: 7.8 and 6.6 °C, as it went
  on getting colder). They change places.
- **40 readings are marked suspect** by the Met Office, as they fail a check against
  the readings before and after. They are kept; 5 of them decide a day's low or high.
- **Until 25 December 2026 this was GHCN-Daily's copy**, in which every high stood a
  day early: 7,520 of them are the Met Office's to the 0.1 °C, a day late. The
  station's hourly thermometer agrees with the Met Office's dates (r 0.995, 1971 to
  1982). Rain, snow and lows were the same, and rain is on its right day too: r
  0.970 with the station's hourly gauge from 09 to 09 (1974 to 1982), 0.18 at most a
  day either way. Days' means moved by 0.9 °C on average.

**Credit:** Contains public sector information licensed under the
[Open Government Licence v3.0](https://www.nationalarchives.gov.uk/doc/open-government-licence/version/3/).

- Met Office (2026): MIDAS Open: UK daily temperature data, v202607. NERC EDS Centre for Environmental Data Analysis, 23 July 2026. doi:10.5285/1854bb17ec454841b04e243a1352f25a
- Met Office (2026): MIDAS Open: UK hourly rainfall data, v202607. NERC EDS Centre for Environmental Data Analysis, 23 July 2026. doi:10.5285/40577fca24d1483eb1fc9d6d6648e465
- Met Office (2026): MIDAS Open: UK daily weather observation data, v202607. NERC EDS Centre for Environmental Data Analysis, 23 July 2026. doi:10.5285/5a99fe8bd1364e2f85f9fde21e494ae1

## Assumptions

Owner of every row: WO22, but the last (WO25).

| What | Value | Mark | Basis |
|---|---|---|---|
| Rain or snow (`SNOW_BELOW_MC`) | All of a day's fall is snow when the mean is below 1 °C | [U] | The station gives one total |
| Sunshine | By the month, whatever the day's weather | stand-in | German climate normals. The station's own hours of sunshine are to replace it |

### The moon

`moon(day, hour_1024, lat, lon)` gives the moon of the record's real nights: the way to
it, how much of its face is lit, and its light through a clear sky. Cloud is left to
the caller. Hours are UTC.

| What | How | Basis |
|---|---|---|
| Where it stands | The Astronomical Almanac's low-precision series (10 waves for longitude and latitude, 4 for distance), seen from the ground | Vallado (2022), algorithm 31, read in its published code (CelesTrak, `moon.py`) |
| The sun, for the phase; star time | US Naval Observatory's approximate formulas | aa.usno.navy.mil, "Computing Approximate Solar Coordinates" and "Computing Greenwich Apparent Sidereal Time" |
| Brightness by phase | 0.026a + 4 × 10⁻⁹a⁴ magnitudes fainter at phase angle a degrees | Krisciunas and Schaefer (1991), as in WO32's film |
| Brightness by distance | Its inverse square: up to 13 % either way | |
| Brightness by height | 0.2 magnitudes for each thickness of air (Kasten and Young 1989) | 0.2 is [U] |
| A full moon | 2 400 µW/m² at 53° up, so 2 513 overhead | fv-core's `Sky::moon` |

**Checked against PyEphem 4.2.1** (a full ephemeris) at 12,264 moments over the 21
years, seen from the ground with no air: 0.10° out on average, 0.27° or less 99 % of
the time, 0.38° at worst; the moon is 0.5° wide. How much is lit is within 0.4 %.

`SHARED_DAY_0` is the day of the record that the village's and the film's own day 0
stands on: 21 March 1970.

It has no eclipses, and a moon on the horizon would look half a degree higher than
this, as the air bends its light.

### The humidity

The day's humidity is its dew point's saturation vapour pressure over that at
the day's mean temperature (FAO-56's formula, Allen et al. 1998, ch. 3, but
divided by saturation at the mean rather than the mean of saturation at the
low and high, which gives a slightly higher humidity and lets a reader get the
dew point's vapour back).

| What | Where it comes from |
|---|---|
| Dew point | ERA5 reanalysis, 2 m dew point temperature, hourly, at the grid cell 51.50 N, 2.00 W (0.25°; its ground is 122 m, the station's 145 m). Not measured at the station |
| The day | The mean of the 24 hours 00 to 23 UTC of the calendar day, in 0.1 °C (`Lyneham::dew_point_mc`); why that window: below |
| Copy read | Open-Meteo's on AWS Open Data, `s3://openmeteo/data/copernicus_era5/dew_point_2m/`, over HTTPS with no login; CC BY 4.0. `data/era5_dew.py` writes the table, `data/pack_dew.py` packs any such table (one source for every day) |
| Packed | `data/dew.bin`: an i16 a day, 0.1 °C, as the source gave it; 15,330 bytes (9,619 with zlib) |

**The day:** the station's low is for the 24 hours to 09 UTC on its date and its
high for the 24 hours from then, so the mean temperature that the humidity is
taken against spans 09 UTC the day before to 09 UTC the day after. The calendar
day, 00 to 23 UTC, is the 24 hours nearest its middle.

**The cap is the day's mean temperature**, where the humidity is taken, so
it never passes 100 %. It caps 434 of the 7,665 days.

**Checked against the station's own hourly readings** (MIDAS Open, the 3,709
days of 1971 to 1982 with all 24): ERA5's daily dew point is 0.3 °C higher on
average and 0.5 °C out on a day (r 0.994). Each month's mean humidity is within
2.1 points of the station's hourly mean, too damp in winter and too dry in summer.
ERA5's is kept, as the station's own starts in 1971.

Its cell lies lower than the station, which may be why it runs a little high [U];
it is used as it is.

**Credit** (required by the Copernicus licence, CC BY 4.0, wherever the data
or anything made from it is shown; players see it on the published pages, in
`web/public/credits.html`, where every new set of data gets a section):

> Generated using or contains modified Copernicus Climate Change Service
> information 2026. Neither the European Commission nor ECMWF is responsible
> for any use that may be made of the Copernicus information or data it
> contains.

Cite the catalogue entry: Copernicus Climate Change Service (2023): ERA5
hourly data on single levels from 1940 to present. Copernicus Climate Change
Service (C3S) Climate Data Store (CDS). DOI: 10.24381/cds.adbb2d47 (Accessed
on 25-Dec-2026).

And the data: Hersbach, H., Bell, B., Berrisford, P., Biavati, G., Horányi,
A., Muñoz Sabater, J., Nicolas, J., Peubey, C., Radu, R., Rozum, I.,
Schepers, D., Simmons, A., Soci, C., Dee, D., Thépaut, J-N. (2023): ERA5
hourly data on single levels from 1940 to present. Copernicus Climate Change
Service (C3S) Climate Data Store (CDS), DOI: 10.24381/cds.adbb2d47 (Accessed
on 25-Dec-2026).

The copy read is Open-Meteo's (CC BY 4.0): "Weather data by Open-Meteo.com",
with a link to https://open-meteo.com/.

## Known gaps

- **Sunshine is a monthly table, not the station's hours** (which its record has,
  and which come next). A wet day is as bright as a dry one. It has a test expected to fail, listed in
  `fv-soak/known-gaps/`.
- Rot can read it (`Rot::weather_ahead`), but no scene or page uses it yet, nor
  do plants or the wildlife. Each switches with its own check of what changes.
