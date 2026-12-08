# Work order 8: diagnostics printed on stderr, kept here

All with the generator as at fractured-valley a8fdb45.

## Derived n per column (thousandths), seed 1, as gated (`valley --derived --storm 10,80 ...`, stderr)
- 25.6m pools + derived: derived tables in 0.04 s; n (thousandths) p5 35 p25 101 p50 198 p75 331 p95 674
- 6.4m pools + derived: derived tables in 0.18 s; n (thousandths) p5 35 p25 58 p50 106 p75 202 p95 528
- steep terrain (`--seed 3 --steep`):
  - 25.6m pools + derived: derived tables in 0.03 s; n (thousandths) p5 37 p25 102 p50 180 p75 306 p95 708
  - 6.4m pools + derived: derived tables in 0.16 s; n (thousandths) p5 35 p25 60 p50 99 p75 161 p95 400

## Storage at the end by 25.6 m block slope quartile, seed 1 storm (`--diag`, before the sill floor; the pools-only rows don't depend on it)
- 25.6m pools  40² columns, 829 B per column as stored, water 60836 m³
- 25.6m pools + derived 40² columns, 829 B per column as stored, water 60836 m³
- 25.6m pools + storage only 40² columns, 829 B per column as stored, water 60836 m³
- 25.6m pools end of storm: live interior 14058 m³, live edge ring 154 m³, dead interior 20496 m³; live by n now (<0.1, <0.5, <2, ≥2): [0, 0, 0, 0] m³
- 25.6m pools + derived end of storm: live interior 15763 m³, live edge ring 154 m³, dead interior 20565 m³; live by n now (<0.1, <0.5, <2, ≥2): [10462, 3042, 1618, 794] m³
- 25.6m pools + storage only end of storm: live interior 14207 m³, live edge ring 162 m³, dead interior 20486 m³; live by n now (<0.1, <0.5, <2, ≥2): [0, 0, 0, 0] m³
- slope quartile cuts (per mille): [41, 57, 72]
- reference end storage by slope quartile (flat→steep): [14515, 8520, 5523, 3667] m³
- 25.6m pools: [12406, 7408, 4311, 2516] m³
-    of which dead: [10112, 6000, 3066, 1562] m³
- 25.6m pools + derived: [12762, 7609, 4471, 2650] m³
-    of which dead: [10179, 6002, 3067, 1562] m³
- 25.6m pools + storage only: [12419, 7428, 4319, 2522] m³
-    of which dead: [10100, 6000, 3065, 1562] m³
- hollow capacity (40 cm fill to spill): [10280, 6008, 3069, 1562] m³

## The outlet face below the column's lowest strip (`--diag` trace, removed after use)
Seed 1, 25.6 m column 546 (i 26, j 13), before the sill floor: the level at which it first passes water (its downhill faces' lowest sill + 0.1 mm) is 139 353 µm below its lowest stage strip z[0] = 23 139 453 µm. Outflows: −x face (drop 1.18 m to its neighbour) and +y face (drop 1.44 m).
With that, the first derivation of n gave p5 0.155, median 5.0 (its cap), p95 5.0; uncapped, median 9.2, p75 116, p95 1 000 (the cap then).

## The river before the n₀ floor (`river` with the 14-rung ladder and without the floor, as the code stood at the time)
## A 12 m river in the middle of a 25.6 m column (5 m³/s, 0.2 % fall), 40 minutes
| grid | outflow / inflow, last 5 min | held at the end, m³ | minutes to 95 % of the inflow | books |
|---|---|---|---|---|
| 1.6 m (reference) | 1.000 | 2127 | 12 | exact |
| 25.6 m plain | 1.000 | 2033 | 13 | exact |
| 25.6 m + floor sills | 1.000 | 2047 | 13 | exact |
| 25.6 m + derived | 1.000 | 1431 | 8 | exact |
| 6.4 m plain | 1.000 | 2189 | 13 | exact |
| 6.4 m + derived | 1.000 | 1529 | 8 | exact |
