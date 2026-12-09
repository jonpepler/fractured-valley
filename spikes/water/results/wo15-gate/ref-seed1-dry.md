
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 1.6m | 8660 | 3293 | 2152 | 0.87 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 1.6m | 409600 | 30757 | 137 | 1089.7 | 40.857 | 432 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 1.6m |
|---|---|
| 1 | 766 |
| 2 | 367 |
| 5 | 283 |
| 10 | 235 |
| 15 | 169 |
| 20 | 116 |
| 25 | 82 |
| 30 | 58 |
| 35 | 42 |
| 40 | 32 |
| 45 | 24 |
| 50 | 18 |
| 55 | 14 |
| 60 | 11 |
| 65 | 9 |
| 70 | 7 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 1.6m | 752 | +0.0 % | 464 | +0.0 % | 2029 | +0.0 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 1.6m | +0.0 % | +0.0 % | +0.0 % | +0.0 % | +0.0 % | 0.0 % |

## Outflow per minute from the rain's start, m³
reference: 222 208 195 182 169 157 145 135 125 116 108 100 94 87 82 76 71 66 62 58 54 51 48 45 42 40 37 35 33 32 30 28 27 25 24 23 21 20 19 18 17 16 16 15 14 14 13 12 12 11 11 10 10 9 9 9 8 8 8 7
1.6m: 222 208 195 182 169 157 145 135 125 116 108 100 94 87 82 76 71 66 62 58 54 51 48 45 42 40 37 35 33 32 30 28 27 25 24 23 21 20 19 18 17 16 16 15 14 14 13 12 12 11 11 10 10 9 9 9 8 8 8 7

## Storage per 25.6 m block at the end, against the reference
- 1.6m: L1 difference 0.0 % of the reference's storage
