#!/usr/bin/env python3
"""Prints the two tables of `src/moon.rs`, in millionths, by whole degrees.
Usage: python3 -I moonlight.py

PHASE: how bright the moon is against a full one, by phase angle (0 full, 180 new):
Krisciunas and Schaefer (1991), magnitude + 0.026|a| + 4e-9 a^4.
AIR: how much of its light gets through the air, by height above the horizon: 0.2
magnitudes for each air mass, with the air mass of Kasten and Young (1989)."""
import math
phase = [round(1e6 * 10 ** (-0.4 * (0.026 * a + 4e-9 * a ** 4))) for a in range(181)]
air = [round(1e6 * 10 ** (-0.4 * 0.2 / (math.sin(math.radians(h)) + 0.50572 * (h + 6.07995) ** -1.6364))) for h in range(91)]
for name, t in ("PHASE", phase), ("AIR", air):
    print(f"const {name}: [i64; {len(t)}] = [")
    for i in range(0, len(t), 12): print("    " + ", ".join(f"{v:_}" for v in t[i:i + 12]) + ",")
    print("];")
