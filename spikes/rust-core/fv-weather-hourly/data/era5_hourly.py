#!/usr/bin/env python3
"""Writes ERA5's hourly 10 m wind and total cloud at the grid cell nearest RAF
Lyneham (51.50 N, 2.00 W) as the hourly table pack_hourly.py reads.
Usage: era5_hourly.py out.csv     (needs `pip install omfiles` and the network)

Source: ERA5 (Copernicus Climate Change Service; CC BY 4.0) from Open-Meteo's
copy on AWS Open Data, s3://openmeteo/data/copernicus_era5/ (CC BY 4.0), read
over plain HTTPS with no login, a few kilobytes a year a variable. Cell
(lat, lon) index (566, 712) of the 0.25 degree grid; times are UTC.

One row an hour on fv-weather's calendar (365-day years, the 29 Februaries
left out, as `Lyneham::on` does), in the units the packed file holds:
  day, hour     0..7664 and 0..23 (UTC)
  speed_dms     10 m wind speed, 0.1 m/s, rounded from u and v
  from_deg      where it blows from, in 10 degree steps (0..350); -1 when calm
                (speed 0). ERA5 has no variable direction.
  okta          total cloud in eighths: 0 only at 2 % cover or less, 8 only
                at 98 % or more, otherwise the nearest of 1..7
  precip_um     the hour's precipitation, micrometres (not packed: kept for a
                cloud rule that waits for the station's new daily record)
  source        ERA5"""
import csv, datetime as dt, math, sys, urllib.request
import numpy as np, omfiles

BASE = "https://openmeteo.s3.amazonaws.com/data/copernicus_era5/"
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

def year(var, y):
    return np.asarray(omfiles.OmFileReader.from_fsspec(Ranged(), f"{BASE}{var}/year_{y}.om")[LAT, LON, :], dtype=np.float64)

def okta(cover_pct):
    f = cover_pct / 100
    if f <= 0.02: return 0
    if f >= 0.98: return 8
    return min(7, max(1, round(8 * f)))

out = csv.writer(open(sys.argv[1], "w", newline=""))
out.writerow(["day", "hour", "speed_dms", "from_deg", "okta", "precip_um", "source"])
day = 0
for y in range(1962, 1983):
    u, v, c, p = (year(n, y) for n in ("wind_u_component_10m", "wind_v_component_10m", "cloud_cover", "precipitation"))
    d0 = dt.date(y, 1, 1)
    for k in range(len(u) // 24):
        d = d0 + dt.timedelta(days=k)
        if d.month == 2 and d.day == 29: continue
        for h in range(24):
            i = k * 24 + h
            s = round(math.hypot(u[i], v[i]) * 10)
            frm = round(math.degrees(math.atan2(-u[i], -v[i])) % 360 / 10) % 36 * 10 if s > 0 else -1
            out.writerow([day, h, s, frm, okta(c[i]), max(0, round(p[i] * 1000)), "ERA5"])
        day += 1
assert day == 21 * 365, day
