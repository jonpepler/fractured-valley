
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 1.6m | 8660 | 3180 | 2100 | 0.89 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 1.6m | 409600 | 32439 | 92 | 526.1 | 29.125 | 432 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 1.6m |
|---|---|
| 1 | 765 |
| 2 | 356 |
| 5 | 266 |
| 10 | 227 |
| 15 | 396 |
| 20 | 746 |
| 25 | 683 |
| 30 | 459 |
| 35 | 300 |
| 40 | 203 |
| 45 | 142 |
| 50 | 102 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 1.6m | 2983 | +0.0 % | 10846 | +0.0 % | 4133 | +0.0 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 1.6m | +0.0 % | +0.0 % | +0.0 % | +0.0 % | +0.0 % | 0.0 % |

## Outflow per minute from the rain's start, m³
reference: 227 249 288 338 396 455 521 593 668 746 794 781 755 723 683 637 589 543 500 459 421 385 354 326 300 277 255 236 219 203 189 176 164 153 142 133 124 116 108 102
1.6m: 227 249 288 338 396 455 521 593 668 746 794 781 755 723 683 637 589 543 500 459 421 385 354 326 300 277 255 236 219 203 189 176 164 153 142 133 124 116 108 102

## Storage per 25.6 m block at the end, against the reference
- 1.6m: L1 difference 0.0 % of the reference's storage
