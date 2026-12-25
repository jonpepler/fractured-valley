#!/usr/bin/env python3
"""Packs a daily dew-point table for the station into dew.bin, which
`Lyneham::on` reads for the day's humidity. Any source will do (ERA5 now,
era5_dew.py); the table says which, and the README must too.
Usage: pack_dew.py dew.csv dew.bin

The table: `day,dew_dc,source`, one row for each of the 7,665 days of
fv-weather's calendar (365-day years from 1962, the 29 Februaries left out),
dew point in 0.1 degC. dew.bin: an i16 a day, little-endian, in 0.1 degC, as
the table gave it (so it can be checked against the source): 15,330 bytes."""
import csv, struct, sys
src, out = sys.argv[1:]
rows = list(csv.DictReader(open(src)))
assert [int(r["day"]) for r in rows] == list(range(21 * 365))
sources = {r["source"] for r in rows}
v = [int(r["dew_dc"]) for r in rows]
assert all(-400 <= x <= 300 for x in v)
open(out, "wb").write(struct.pack(f"<{len(v)}h", *v))
print(f"{len(v)} days from {', '.join(sorted(sources))}, {min(v) / 10} to {max(v) / 10} degC")
