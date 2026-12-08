
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 1.6m | 11621 | 3646 | 2527 | 1.31 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 1.6m | 409600 | 36296 | 116 | 1177.7 | 52.108 | 432 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 1.6m |
|---|---|
| 1 | 526 |
| 2 | 384 |
| 5 | 357 |
| 10 | 298 |
| 15 | 197 |
| 20 | 126 |
| 25 | 83 |
| 30 | 55 |
| 35 | 38 |
| 40 | 27 |
| 45 | 19 |
| 50 | 15 |
| 55 | 11 |
| 60 | 9 |
| 65 | 7 |
| 70 | 6 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 1.6m | 703 | +0.0 % | 374 | +0.0 % | 4462 | +0.0 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 1.6m | +0.0 % | +0.0 % | +0.0 % | +0.0 % | +0.0 % | 0.0 % |

## Outflow per minute from the rain's start, m³
reference: 277 257 235 216 197 180 164 150 138 126 117 107 98 90 83 76 70 65 60 55 51 47 44 41 38 35 33 31 29 27 25 24 22 21 19 18 17 16 15 15 14 13 12 12 11 11 10 10 9 9 8 8 8 7 7 7 7 6 6 6
1.6m: 277 257 235 216 197 180 164 150 138 126 117 107 98 90 83 76 70 65 60 55 51 47 44 41 38 35 33 31 29 27 25 24 22 21 19 18 17 16 15 15 14 13 12 12 11 11 10 10 9 9 8 8 8 7 7 7 7 6 6 6

## Storage per 25.6 m block at the end, against the reference
- 1.6m: L1 difference 0.0 % of the reference's storage
