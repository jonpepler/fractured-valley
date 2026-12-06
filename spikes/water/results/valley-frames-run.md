
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 1.6m | 60836 | 20937 | 10470 | 5.20 |
| 6.4m | 60836 | 20878 | 10439 | 5.10 |
| 25.6m | 60836 | 21739 | 10877 | 4.94 |
| 25.6m naive | 60836 | 12950 | 7489 | 3.86 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 1.6m | 409600 | 30406 | 138 | 481.0 | 17.829 | 432 |
| 6.4m | 25600 | 6504 | 646 | 778.8 | 0.386 | 819 |
| 25.6m | 1600 | 1613 | 2604 | 2027.4 | 0.016 | 829 |
| 25.6m naive | 1600 | 1471 | 2855 | 1848.0 | 0.013 | 97 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 1.6m | 6.4m | 25.6m | 25.6m naive |
|---|---|---|---|---|
| 1 | 4962 | 5016 | 5296 | 5100 |
| 2 | 3699 | 3593 | 3312 | 1938 |
| 5 | 1803 | 1776 | 1871 | 896 |
| 10 | 904 | 908 | 975 | 438 |
| 15 | 665 | 749 | 864 | 413 |
| 20 | 581 | 713 | 791 | 412 |
| 25 | 550 | 669 | 739 | 416 |
| 30 | 563 | 644 | 702 | 422 |
| 35 | 583 | 615 | 667 | 440 |
| 40 | 557 | 590 | 637 | 442 |
| 45 | 472 | 442 | 432 | 239 |
| 50 | 354 | 327 | 318 | 167 |
| 55 | 284 | 254 | 256 | 122 |
| 60 | 227 | 210 | 194 | 93 |
| 65 | 198 | 168 | 155 | 74 |
| 70 | 162 | 145 | 137 | 59 |

## Against the 1.6 m reference
| grid | peak minute | peak m³/min | peak error | outflow after the storm began, m³ | error | stored at end, m³ | books |
|---|---|---|---|---|---|---|---|
| 1.6m | 11 | 848 | +0 % | 27338 | +0.0 % | 28290 | exact (ledger 0 every minute) |
| 6.4m | 11 | 871 | +3 % | 29045 | +6.2 % | 26642 | exact (ledger 0 every minute) |
| 25.6m | 11 | 959 | +13 % | 31039 | +13.5 % | 23787 | exact (ledger 0 every minute) |
| 25.6m naive | 12 | 481 | -43 % | 17260 | -36.9 % | 46355 | exact (ledger 0 every minute) |

## Storage per 25.6 m block at the end, against the reference
- 1.6m: L1 difference 0.0 % of the reference's storage
- 6.4m: L1 difference 8.2 % of the reference's storage
- 25.6m: L1 difference 18.4 % of the reference's storage
- 25.6m naive: L1 difference 80.3 % of the reference's storage
