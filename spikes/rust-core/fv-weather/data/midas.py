#!/usr/bin/env python3
"""RAF Lyneham's daily weather, 1962-1982, from the Met Office's own record
(MIDAS Open, dataset version 202607, station 00886), as the table pack.py reads.
Usage: python3 -I midas.py FOLDER out.csv     (FOLDER: the unzipped CSV files)

The station read its thermometers and its gauge at 09 and 21 UTC, each reading
covering the 12 hours before it. Two make a day:
  low    from 09 the day before to 09 on the day: the night's
  high   from 09 on the day to 09 the next
  rain   the same 24 hours as the high
  snow   how deep it lay at 09 on the day
A day whose low (the night before) is above its high has them change places, so
that the lower is the low; it happens once. Where only one of the two is there, the low is the 09 reading's and the high and
the rain are the 21 reading's (printed). A few days have one 24-hour reading.
The calendar is the valley's: 365 days a year, the 29 Februaries left out.

Crust (WO26's rule for the wildlife's snow): 3 cm or more that has thawed (a high
above 0 in the 24 hours before the snow was measured) and frozen again (-2 or
below that night) since the last fall of 3 cm or more."""
import csv, datetime as D, glob, sys
folder, out = sys.argv[1:]

def rows(kind):
    for p in sorted(glob.glob(f"{folder}/*{kind}*_00886_*.csv")):
        lines = open(p, encoding="utf-8").read().split("\n")
        for r in csv.DictReader(lines[lines.index("data") + 1:]):
            if r["ob_end_time"] == "end data": break
            yield D.datetime.fromisoformat(r["ob_end_time"]), int(r["ob_hour_count"]), r

def tenths(s): return None if s in ("NA", "", None) else round(float(s) * 10)

high, low, high24, low24, rain, snow = {}, {}, {}, {}, {}, {}
for t, h, r in rows("daily-temperature"):
    a, b = (high, low) if h == 12 else (high24, low24)
    assert t not in a and h in (12, 24)
    a[t], b[t] = tenths(r["max_air_temp"]), tenths(r["min_air_temp"])
for t, h, r in rows("hourly-rain"):
    if h == 12: assert t not in rain; rain[t] = tenths(r["prcp_amt"])
for t, h, r in rows("daily-weather"):
    if t.hour == 9: snow[t.date()] = tenths(r["snow_depth"])

notes, turned = [], 0
def pair(d, what, table, whole, first, second, mainly, join):
    """The day's value from its two 12-hour readings, ending at `first` and `second`."""
    a, b = table.get(first), table.get(second)
    if None not in (a, b): return join(a, b)
    if whole.get(second) is not None: return whole[second]
    v = table.get(mainly)
    notes.append(f"{d}: {what} " + ("missing" if v is None else f"from one reading, {v / 10}"))
    return v

at = lambda d, hour, days=0: D.datetime(d.year, d.month, d.day, hour) + D.timedelta(days)
def high_from_9(d): return pair(d, "high", high, high24, at(d, 21), at(d, 9, 1), at(d, 21), max)

table, prev, crust, d = [], 0, False, D.date(1962, 1, 1)
before = None    # the high of the 24 hours to 09 today
while d <= D.date(1982, 12, 31):
    lo = pair(d, "low", low, low24, at(d, 21, -1), at(d, 9), at(d, 9), min)
    hi = high_from_9(d)
    mm = pair(d, "rain", rain, {}, at(d, 21), at(d, 9, 1), at(d, 21), lambda a, b: a + b)
    if None not in (lo, hi) and lo > hi:
        # It went on getting colder: the night was warmer than the day after it.
        notes.append(f"{d}: low {lo / 10} and high {hi / 10} change places")
        lo, hi = hi, lo
        turned += 1
    cm = None if snow.get(d) is None else (snow[d] + 5) // 10
    if not cm or cm >= prev + 3: crust = False
    elif cm >= 3 and before is not None and before > 0 and lo is not None and lo <= -20: crust = True
    prev, before = cm or 0, hi
    if (d.month, d.day) != (2, 29):
        s = lambda v: "" if v is None else v * 100
        doy = (d - D.date(d.year, 1, 1)).days - (d.month > 2 and d.year % 4 == 0)
        table.append((len(table), d.year, doy, s(mm), s(lo), s(hi), "" if cm is None else cm, int(crust)))
    d += D.timedelta(1)
w = csv.writer(open(out, "w", newline=""), lineterminator="\n")
w.writerow("day year doy rain_um min_mc max_mc snow_lying_cm crust".split())
w.writerows(table)
print("\n".join(notes))
# Highs a day early put a low above its high on 141 days (as GHCN-Daily has them).
assert turned <= 1, f"{turned} lows above their highs: are the highs on the right day?"
