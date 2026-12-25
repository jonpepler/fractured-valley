# fv-weather-hourly

The station's hours for [fv-weather](../fv-weather): 10 m wind and total cloud
for every hour of RAF Lyneham's 21 years (1962 to 1982), now from the ERA5
reanalysis. Read as `Lyneham::hour(day, hour)` with `fv_weather_hourly::Hours`
in scope.

**A crate of its own, not a feature of fv-weather.** Declaring any cargo
feature in fv-weather changes its build hash (`-C metadata`), and with it the
symbol names in every dependent's WebAssembly, even with the feature off
(measured: fv-wasm's browser build changed sha with only a `[features]` table
added). As a crate, nothing is built and no build changes unless a crate
depends on it; fv-weather and `Day` are untouched.

No dependency but fv-weather, and integers only.

## The hours

`Lyneham::hour(day, hour)` gives an `Hour`:

| Field | Meaning |
|---|---|
| `wind_dms` | mean wind speed, 0.1 m/s |
| `height_m` | 10: the height the wind is given for |
| `from_deg` | where the wind blows from, 10° steps (0 to 350); -1 when calm |
| `okta` | total cloud, eighths |
| `flag` | the source (`SOURCE_ERA5` now: "reanalysis"; `SOURCE_MIDAS` reserved), plus `MISSING` (no reading: none now). `CORRECTED` ("corrected to the station") is reserved and never set: see Known gaps |

Hours are UTC, 0 to 23. Days are fv-weather's: day 0 is 1 January 1962,
365 days a year, the 29 Februaries left out; after 21 years it starts again.

**The station's rain day runs 09 to 09 UTC.** Day `d`'s rain fell between
`Lyneham::hour(d, 9)` and `Lyneham::hour(d + 1, 8)` (`rain_day_hours(d)`).
Measured: ERA5's precipitation matches the station's daily totals best over
that window (r 0.72, against 0.53 for 00-24). The last day's window ends in
the first day's morning, as the record wraps. Nothing here uses the station's
rain yet.

## Measured, filled in or estimated

| What | Where it comes from |
|---|---|
| Source | ERA5 hourly, single levels: 10 m u and v, total cloud cover and precipitation at the grid cell 51.50 N, 2.00 W (0.25°), 1962-1982. Reanalysis, not measured at the station |
| Copy read | Open-Meteo's on AWS Open Data, `s3://openmeteo/data/copernicus_era5/`, over HTTPS with no login; CC BY 4.0 (`data/era5_hourly.py`) |
| Packed by | `data/pack_hourly.py`, from a table of any source (ERA5 now, Met Office MIDAS later), the source kept for every hour |
| Speed | Rounded from u and v to 0.1 m/s. At most 20.1 m/s fits; ERA5's highest here is 16.2 |
| Direction | Where it blows from, rounded to 10°. Calm (speed 0) has none. ERA5 has no variable direction, and the packing can hold none: a source that has them must decide before packing |
| Cloud | Okta by the rule below. An obscured sky (another source) is packed as 8 |
| Rain | Never from here: the station's stays |
| Missing hours | None. The packing can mark one (`MISSING`), for a source with gaps |

## Assumptions

| What | Value | Mark | Basis |
|---|---|---|---|
| Okta from ERA5's cover | 0 only at 2 % or less, 8 only at 98 % or more, otherwise the nearest eighth | [U] | Observers give 7 when any gap shows; declared, not fitted |

## Files

In the units the packer was given, so they can be checked against the source.

| File | What | Bytes |
|---|---|---|
| `data/hourly.bin` | a u16 an hour: speed × 324 + direction × 9 + okta; 0xFFFF for no reading | 367,920 (346,835 with zlib at level 9: it hardly compresses) |
| `data/hourly-sources.bin` | runs of the source: u32 first hour, u8 source | 5 |

To rebuild: `era5_hourly.py table.csv`, then `pack_hourly.py table.csv data`.

## Known gaps

- **About 0.5 m/s light, daily swing damped, too few calm nights.** Checked
  against station readings (used outside the repo only: they may not be
  redistributed). Nothing corrects this: the one sourced fix tried,
  widening by ERA5's known shortfall in hourly variability (Potisomporn et
  al. 2023, Energy Reports 10, 4781-4790), made calms more common by day than
  by night.
- Reanalysis, not the station: the cell is 0.25° across and its ground lies
  at 122 m, the station's at 145 m.
- **Rain under a clear sky.** ERA5's cloud is not raised where the station
  measured rain. A rule that does it was held back while the station's rain
  came on terms that didn't allow it. It does now (MIDAS Open), so the rule can be
  tried again; `CORRECTED` is kept for it.
- Nothing reads it yet.

## Credit

Required by the Copernicus licence (CC BY 4.0) wherever the data, or
anything made from it, is shown (players see it in `web/public/credits.html`):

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
