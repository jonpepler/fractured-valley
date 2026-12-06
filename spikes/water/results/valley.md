
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 1.6m | 60836 | 17019 | 8511 | 5.31 |
| 6.4m | 60836 | 18064 | 9032 | 5.19 |
| 25.6m | 60836 | 20673 | 10343 | 4.98 |
| 25.6m naive | 60836 | 12275 | 7127 | 3.88 |
| 6.4m + dead storage | 60836 | 18059 | 9031 | 5.19 |
| 25.6m + dead storage | 60836 | 20636 | 10328 | 4.98 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 1.6m | 409600 | 42599 | 99 | 736.8 | 38.260 | 432 |
| 6.4m | 25600 | 8625 | 487 | 1143.5 | 0.751 | 819 |
| 25.6m | 1600 | 2239 | 1876 | 2942.5 | 0.031 | 829 |
| 25.6m naive | 1600 | 2077 | 2022 | 2576.0 | 0.025 | 97 |
| 6.4m + dead storage | 25600 | 8619 | 487 | 1161.0 | 0.762 | 819 |
| 25.6m + dead storage | 1600 | 2243 | 1872 | 3058.6 | 0.033 | 829 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 1.6m | 6.4m | 25.6m | 25.6m naive | 6.4m + dead storage | 25.6m + dead storage |
|---|---|---|---|---|---|---|
| 1 | 3657 | 4052 | 4951 | 4689 | 4052 | 4949 |
| 2 | 2813 | 2979 | 3253 | 2027 | 2979 | 3252 |
| 5 | 1493 | 1553 | 1808 | 794 | 1552 | 1807 |
| 10 | 820 | 853 | 939 | 421 | 853 | 918 |
| 15 | 626 | 727 | 847 | 421 | 702 | 770 |
| 20 | 561 | 693 | 794 | 416 | 674 | 731 |
| 25 | 536 | 661 | 754 | 415 | 647 | 706 |
| 30 | 552 | 644 | 701 | 431 | 636 | 695 |
| 35 | 551 | 624 | 678 | 447 | 619 | 668 |
| 40 | 546 | 607 | 651 | 445 | 602 | 643 |
| 45 | 471 | 459 | 434 | 244 | 452 | 434 |
| 50 | 386 | 361 | 328 | 178 | 354 | 323 |
| 55 | 316 | 291 | 256 | 135 | 286 | 249 |
| 60 | 266 | 242 | 218 | 105 | 240 | 213 |
| 65 | 227 | 205 | 178 | 84 | 202 | 174 |
| 70 | 197 | 177 | 151 | 68 | 174 | 147 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 1.6m | 8242 | +0.0 % | 10006 | +0.0 % | 32227 | +0.0 % | exact (ledger 0 every minute) |
| 6.4m | 9475 | +15.0 % | 9473 | -5.3 % | 28798 | -10.6 % | exact (ledger 0 every minute) |
| 25.6m | 10392 | +26.1 % | 8739 | -12.7 % | 24503 | -24.0 % | exact (ledger 0 every minute) |
| 25.6m naive | 6494 | -21.2 % | 4676 | -53.3 % | 46694 | +44.9 % | exact (ledger 0 every minute) |
| 6.4m + dead storage | 9370 | +13.7 % | 9332 | -6.7 % | 29333 | -9.0 % | exact (ledger 0 every minute) |
| 25.6m + dead storage | 10155 | +23.2 % | 8563 | -14.4 % | 25843 | -19.8 % | exact (ledger 0 every minute) |

## Storage per 25.6 m block at the end, against the reference
- 1.6m: L1 difference 0.0 % of the reference's storage
- 6.4m: L1 difference 10.7 % of the reference's storage
- 25.6m: L1 difference 25.9 % of the reference's storage
- 25.6m naive: L1 difference 60.1 % of the reference's storage
- 6.4m + dead storage: L1 difference 9.6 % of the reference's storage
- 25.6m + dead storage: L1 difference 24.2 % of the reference's storage
