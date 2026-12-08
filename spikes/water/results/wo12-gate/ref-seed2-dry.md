
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 1.6m | 7327 | 3153 | 2045 | 0.78 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 1.6m | 409600 | 23232 | 181 | 1286.7 | 36.439 | 432 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 1.6m |
|---|---|
| 1 | 581 |
| 2 | 433 |
| 5 | 275 |
| 10 | 224 |
| 15 | 153 |
| 20 | 106 |
| 25 | 74 |
| 30 | 53 |
| 35 | 38 |
| 40 | 28 |
| 45 | 21 |
| 50 | 16 |
| 55 | 12 |
| 60 | 10 |
| 65 | 8 |
| 70 | 6 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 1.6m | 679 | +0.0 % | 405 | +0.0 % | 1147 | +0.0 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 1.6m | +0.0 % | +0.0 % | +0.0 % | +0.0 % | +0.0 % | 0.0 % |

## Outflow per minute from the rain's start, m³
reference: 209 194 179 165 153 142 132 122 114 106 98 91 85 79 74 69 65 61 57 53 49 46 43 40 38 36 34 32 30 28 26 25 23 22 21 20 19 18 17 16 15 14 14 13 12 12 11 11 10 10 9 9 8 8 8 7 7 7 7 6
1.6m: 209 194 179 165 153 142 132 122 114 106 98 91 85 79 74 69 65 61 57 53 49 46 43 40 38 36 34 32 30 28 26 25 23 22 21 20 19 18 17 16 15 14 14 13 12 12 11 11 10 10 9 9 8 8 8 7 7 7 7 6

## Storage per 25.6 m block at the end, against the reference
- 1.6m: L1 difference 0.0 % of the reference's storage
