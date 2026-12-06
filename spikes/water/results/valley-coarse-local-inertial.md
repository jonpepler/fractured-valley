
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 1.6m | 60836 | 17019 | 8511 | 5.31 |
| 6.4m | 60836 | 20791 | 10396 | 5.10 |
| 25.6m | 60836 | 21699 | 10856 | 4.94 |
| 25.6m naive | 60836 | 12910 | 7444 | 3.85 |
| 6.4m + dead storage | 60836 | 20786 | 10394 | 5.10 |
| 25.6m + dead storage | 60836 | 21664 | 10841 | 4.94 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 1.6m | 409600 | 42599 | 99 | 627.0 | 32.562 | 432 |
| 6.4m | 25600 | 8616 | 487 | 621.9 | 0.408 | 819 |
| 25.6m | 1600 | 2230 | 1883 | 1650.1 | 0.018 | 829 |
| 25.6m naive | 1600 | 2074 | 2025 | 1506.7 | 0.015 | 97 |
| 6.4m + dead storage | 25600 | 8617 | 487 | 630.8 | 0.414 | 819 |
| 25.6m + dead storage | 1600 | 2230 | 1883 | 1632.9 | 0.017 | 829 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 1.6m | 6.4m | 25.6m | 25.6m naive | 6.4m + dead storage | 25.6m + dead storage |
|---|---|---|---|---|---|---|
| 1 | 3657 | 4886 | 5193 | 4946 | 4885 | 5191 |
| 2 | 2813 | 3530 | 3390 | 2002 | 3529 | 3387 |
| 5 | 1493 | 1786 | 1896 | 893 | 1785 | 1896 |
| 10 | 820 | 910 | 975 | 442 | 909 | 963 |
| 15 | 626 | 758 | 869 | 423 | 730 | 787 |
| 20 | 561 | 715 | 804 | 412 | 695 | 753 |
| 25 | 536 | 673 | 746 | 415 | 660 | 691 |
| 30 | 552 | 645 | 691 | 433 | 636 | 686 |
| 35 | 551 | 617 | 667 | 445 | 612 | 656 |
| 40 | 546 | 593 | 639 | 440 | 589 | 631 |
| 45 | 471 | 439 | 417 | 234 | 431 | 417 |
| 50 | 386 | 328 | 312 | 165 | 322 | 307 |
| 55 | 316 | 254 | 248 | 122 | 250 | 244 |
| 60 | 266 | 212 | 200 | 93 | 209 | 194 |
| 65 | 227 | 172 | 160 | 72 | 169 | 156 |
| 70 | 197 | 146 | 144 | 58 | 144 | 142 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 1.6m | 8242 | +0.0 % | 10006 | +0.0 % | 32227 | +0.0 % | exact (ledger 0 every minute) |
| 6.4m | 9431 | +14.4 % | 8570 | -14.4 % | 26625 | -17.4 % | exact (ledger 0 every minute) |
| 25.6m | 10226 | +24.1 % | 8311 | -16.9 % | 23799 | -26.2 % | exact (ledger 0 every minute) |
| 25.6m naive | 6451 | -21.7 % | 4338 | -56.6 % | 46378 | +43.9 % | exact (ledger 0 every minute) |
| 6.4m + dead storage | 9324 | +13.1 % | 8444 | -15.6 % | 27178 | -15.7 % | exact (ledger 0 every minute) |
| 25.6m + dead storage | 10011 | +21.5 % | 8147 | -18.6 % | 25144 | -22.0 % | exact (ledger 0 every minute) |

## Storage per 25.6 m block at the end, against the reference
- 1.6m: L1 difference 0.0 % of the reference's storage
- 6.4m: L1 difference 17.4 % of the reference's storage
- 25.6m: L1 difference 28.1 % of the reference's storage
- 25.6m naive: L1 difference 59.3 % of the reference's storage
- 6.4m + dead storage: L1 difference 16.3 % of the reference's storage
- 25.6m + dead storage: L1 difference 26.4 % of the reference's storage
