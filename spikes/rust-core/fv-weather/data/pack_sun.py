#!/usr/bin/env python3
"""The station's hours of bright sunshine (Campbell-Stokes recorder, 00 to 24 UTC),
from the Met Office's own record (MIDAS Open, UK daily weather observation data),
as sun.bin: a byte a day for the 7,665 days of fv-weather's calendar (the 29
Februaries left out), in 0.1 h, 255 where there is no reading.
Usage: python3 -I pack_sun.py FOLDER sun.bin     (FOLDER: the unzipped CSV files)"""
import csv, datetime as D, glob, sys
folder, out = sys.argv[1:]
sun = {}
for p in sorted(glob.glob(f"{folder}/*daily-weather*_00886_*.csv")):
    lines = open(p, encoding="utf-8").read().split("\n")
    for r in csv.DictReader(lines[lines.index("data") + 1:]):
        if r["ob_end_time"] == "end data": break
        if r["ob_hour_count"] != "24": continue
        t = D.datetime.fromisoformat(r["ob_end_time"])
        assert t.hour == 23 and t.date() not in sun
        sun[t.date()] = r["cs_24hr_sun_dur"]
b, d = bytearray(), D.date(1962, 1, 1)
while d <= D.date(1982, 12, 31):
    if (d.month, d.day) != (2, 29):
        v = sun[d]
        if v == "NA": print(d, "no reading")
        b.append(255 if v == "NA" else round(float(v) * 10))
    d += D.timedelta(1)
assert len(b) == 21 * 365 and max(v for v in b if v != 255) < 170
open(out, "wb").write(b)
