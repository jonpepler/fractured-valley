
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 1.6m | 8660 | 3180 | 2100 | 0.89 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 1.6m | 409600 | 36726 | 114 | 477.7 | 21.388 | 432 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 1.6m |
|---|---|
| 1 | 765 |
| 2 | 356 |
| 5 | 266 |
| 10 | 227 |
| 15 | 168 |
| 20 | 118 |
| 25 | 85 |
| 30 | 61 |
| 35 | 45 |
| 40 | 34 |
| 45 | 26 |
| 50 | 20 |
| 55 | 16 |
| 60 | 12 |
| 65 | 10 |
| 70 | 8 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 1.6m | 796 | +0.0 % | 506 | +0.0 % | 2047 | +0.0 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 1.6m | +0.0 % | +0.0 % | +0.0 % | +0.0 % | +0.0 % | 0.0 % |

## Outflow per minute from the rain's start, m³
reference: 216 204 192 180 168 157 146 136 127 118 110 103 97 91 85 79 74 70 65 61 58 54 51 48 45 43 40 38 36 34 32 30 29 27 26 24 23 22 21 20 19 18 17 16 16 15 14 14 13 12 12 11 11 10 10 9 9 9 8 8
1.6m: 216 204 192 180 168 157 146 136 127 118 110 103 97 91 85 79 74 70 65 61 58 54 51 48 45 43 40 38 36 34 32 30 29 27 26 24 23 22 21 20 19 18 17 16 16 15 14 14 13 12 12 11 11 10 10 9 9 9 8 8

## Storage per 25.6 m block at the end, against the reference
- 1.6m: L1 difference 0.0 % of the reference's storage
