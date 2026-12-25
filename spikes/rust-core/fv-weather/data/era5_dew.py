#!/usr/bin/env python3
"""Writes ERA5's daily 2 m dew point at the grid cell nearest RAF Lyneham
(51.50 N, 2.00 W) as the table pack_dew.py reads.
Usage: era5_dew.py out.csv     (needs `pip install omfiles` and the network)

Source: ERA5 hourly 2 m dew point temperature (Copernicus Climate Change
Service; CC BY 4.0), from Open-Meteo's copy on AWS Open Data,
s3://openmeteo/data/copernicus_era5/dew_point_2m/ (CC BY 4.0), over plain
HTTPS with no login: about 30 kB a year. Cell (lat, lon) index (566, 712) of
the 0.25 degree grid.

One row a day on fv-weather's calendar (365-day years, the 29 Februaries left
out, as `Lyneham::on` does): `day,dew_dc,source`, where dew_dc is the mean of
the day's 24 hourly values, 00 to 23 UTC, in 0.1 degC, rounded half up."""
import csv, datetime as dt, math, sys, urllib.request
import numpy as np, omfiles

URL = "https://openmeteo.s3.amazonaws.com/data/copernicus_era5/dew_point_2m/year_{}.om"
LAT, LON = 566, 712            # (51.5 + 90) / 0.25, (-2.0 + 180) / 0.25

class Ranged:   # the two calls omfiles makes (by these argument names), as HTTP range requests
    def size(self, path):
        with urllib.request.urlopen(urllib.request.Request(path, method="HEAD"), timeout=60) as r: return int(r.headers["Content-Length"])
    def cat_file(self, path, start=None, end=None, **_):
        q = urllib.request.Request(path, headers={"Range": f"bytes={start}-{end - 1}"})
        for t in range(4):
            try:
                with urllib.request.urlopen(q, timeout=120) as r: return r.read()
            except OSError:
                if t == 3: raise

out = csv.writer(open(sys.argv[1], "w", newline=""))
out.writerow(["day", "dew_dc", "source"])
day = 0
for y in range(1962, 1983):
    v = np.asarray(omfiles.OmFileReader.from_fsspec(Ranged(), URL.format(y))[LAT, LON, :], dtype=np.float64)
    for k in range(len(v) // 24):
        d = dt.date(y, 1, 1) + dt.timedelta(days=k)
        if d.month == 2 and d.day == 29: continue
        out.writerow([day, math.floor(v[k * 24:k * 24 + 24].mean() * 10 + 0.5), "ERA5"])
        day += 1
assert day == 21 * 365, day
