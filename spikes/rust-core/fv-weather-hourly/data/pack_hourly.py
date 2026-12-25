#!/usr/bin/env python3
"""Packs an hourly table of wind and cloud for the station into the files
`Lyneham::hour` reads (crate fv-weather-hourly). Any source will do: ERA5 now
(era5_hourly.py), Met Office MIDAS later; each hour keeps its source's name.
Usage: pack_hourly.py hourly.csv data

The table: one row an hour, `day,hour,speed_dms,from_deg,okta,source` (other
columns, such as era5_hourly.py's precip_um, are not packed), on fv-weather's
365-day calendar (day 0..7664, hour 0..23 UTC). An hour with no row, or a
blank speed, is missing.

Writes, all little-endian:
  hourly.bin          a u16 an hour, 183,960 of them: speed (0.1 m/s, at most
                      201) * 324 + direction (10 degree steps from north, 0..35)
                      * 9 + okta (0..8), as the source gave them. Calm is speed
                      0 with direction 0. 0xFFFF: no reading.
  hourly-sources.bin  runs of the source: u32 first hour, u8 source (0 none,
                      1 ERA5, 2 MIDAS), one entry where it changes."""
import csv, struct, sys
SOURCES = {"ERA5": 1, "MIDAS": 2}
HOURS = 21 * 365 * 24
src, out = sys.argv[1:]
cell = [None] * HOURS            # (speed, dir index, okta, source id)
for r in csv.DictReader(open(src)):
    i = int(r["day"]) * 24 + int(r["hour"])
    assert 0 <= int(r["hour"]) < 24 and 0 <= i < HOURS and cell[i] is None, r
    if r["speed_dms"] == "": continue
    s, frm, ok = int(r["speed_dms"]), int(r["from_deg"]), int(r["okta"])
    assert 0 <= s <= 201, f"hour {i}: {s} dm/s does not fit"
    assert 0 <= ok <= 8, f"hour {i}: okta {ok} (an obscured sky must be given as 8)"
    if s == 0: assert frm == -1, f"hour {i}: calm with a direction"; d = 0
    else: assert frm % 10 == 0 and 0 <= frm < 360, f"hour {i}: direction {frm} (variable cannot be held)"; d = frm // 10
    cell[i] = (s, d, ok, SOURCES[r["source"]])
words = [0xFFFF if c is None else c[0] * 324 + c[1] * 9 + c[2] for c in cell]
runs, last = [], None
for i, c in enumerate(cell):
    sid = 0 if c is None else c[3]
    if sid != last: runs.append((i, sid)); last = sid
open(f"{out}/hourly.bin", "wb").write(struct.pack(f"<{HOURS}H", *words))
open(f"{out}/hourly-sources.bin", "wb").write(b"".join(struct.pack("<IB", i, s) for i, s in runs))
print(f"{HOURS - words.count(0xFFFF)} hours, {words.count(0xFFFF)} missing, {len(runs)} source runs")
