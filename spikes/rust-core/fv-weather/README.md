# fv-weather

One weather for the whole valley. Plants, rot and wildlife all read the same
day from here, so a wet day for the grass is a wet day for the fox. The
planet's own climate takes its place later, behind the same interface.

- `Climate` and `Day`: the interface, copied from the planet worker (keep in
  step, see `src/planet.rs`).
- `Lyneham::on(day)`: 21 real years, 1962 to 1982, at RAF Lyneham in
  Wiltshire (51.50 N, 1.99 W, 145 m). Source: GHCN-Daily station UKE00102158,
  doi 10.7289/V5D21VHZ; the day's dew point from the ERA5 reanalysis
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
| Rain and snow together | Measured, none missing |
| Lowest and highest temperature | Measured. 153 lows and 141 highs were missing: a straight line between the days either side (never more than 3 in a row), flagged by `Lyneham::filled` |
| Snow lying | Measured. 3 depths were missing: the day before's, flagged. All three have bare ground either side |
| Crust on the snow | Worked out from the temperatures by WO26, copied as it is |
| Mean temperature | Halfway between lowest and highest |
| Humidity | From ERA5's dew point that day (reanalysis, not the station), capped at saturation: see "The humidity" |

## Assumptions

Owner of every row: WO22, but the last (WO25).

| What | Value | Mark | Basis |
|---|---|---|---|
| Rain or snow (`SNOW_BELOW_MC`) | All of a day's fall is snow when the mean is below 1 °C | [U] | The station gives one total |
| Sunshine | By the month, whatever the day's weather | stand-in | German climate normals: not in the station's record |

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

**The day:** measured, since GHCN-Daily doesn't say which hours this
station's day covers: its low is for the night up to 09 UTC on its date and
its high for the 24 hours from 09 UTC (against ERA5's hourly temperature, r
0.978 and 0.930 over those windows, against 0.952 and 0.924 for the calendar
day), so the mean temperature the humidity is
taken against spans 09 UTC the day before to 09 UTC the day after. The
calendar day, 00 to 23 UTC, is the 24 hours nearest its middle. Of the
windows tried (the calendar day, the night of the low, the 09-09 day of the
rain) it puts ERA5's dew point above the station's mean least often and
agrees best with station readings.

**The cap is the day's mean temperature**, where the humidity is taken, so
it never passes 100 %. It caps 654 of the 7,665 days. Capping at the low
instead would cap two days in three and make every year far too dry.

**Checked against station readings:** each month's mean humidity within 1.5
points.

ERA5's cell is lower than the station, so its dew point may run a little
high [U]; it is used as it is.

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

- **Sunshine is a monthly table, not the station.** A wet day is as bright as
  a dry one. It has a test expected to fail, listed in
  `fv-soak/known-gaps/`.
- Rot can read it (`Rot::weather_ahead`), but no scene or page uses it yet, nor
  do plants or the wildlife. Each switches with its own check of what changes.
