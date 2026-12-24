#!/usr/bin/env python3
"""Packs WO26's daily table of RAF Lyneham's weather into lyneham.bin.
Usage: pack.py lyneham-1962-1982.csv lyneham.bin

The table (store: research/wildlife-2026-12-22/lyneham-weather/, with the
script that made it from GHCN-Daily) has already left out 29 February. Seven
bytes a day, little-endian: precipitation in 0.1 mm (u16), lowest and highest
temperature in 0.1 C (i16 each, -32768: no reading), then snow lying in cm
(127: no reading) with the top bit set when it has a crust."""
import csv, struct, sys
src, out = sys.argv[1:]
rows = list(csv.DictReader(open(src)))
assert len(rows) == 21 * 365
b = bytearray()
for i, r in enumerate(rows):
    assert int(r["day"]) == i and int(r["doy"]) == i % 365 and int(r["year"]) == 1962 + i // 365
    rain = int(r["rain_um"])
    t = [int(r[k]) if r[k] else None for k in ("min_mc", "max_mc")]
    assert rain % 100 == 0 and all(v is None or v % 100 == 0 for v in t)
    cm = int(r["snow_lying_cm"]) if r["snow_lying_cm"] else 127
    assert cm == 127 or 0 <= cm < 127
    b += struct.pack("<Hhh", rain // 100, *(-32768 if v is None else v // 100 for v in t))
    b.append(cm | int(r["crust"]) << 7)
open(out, "wb").write(b)
