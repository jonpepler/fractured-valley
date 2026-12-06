
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 1.6m | 60836 | 20953 | 10478 | 5.20 |
| 6.4m | 60836 | 20893 | 10447 | 5.10 |
| 25.6m | 60836 | 21749 | 10882 | 4.93 |
| 25.6m naive | 60836 | 12956 | 7492 | 3.86 |
| 6.4m + dead storage | 60836 | 20889 | 10446 | 5.07 |
| 25.6m + dead storage | 60836 | 21732 | 10875 | 4.75 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 1.6m | 409600 | 30483 | 138 | 326.5 | 12.133 | 432 |
| 6.4m | 25600 | 6504 | 646 | 400.7 | 0.199 | 819 |
| 25.6m | 1600 | 1612 | 2605 | 1256.7 | 0.010 | 829 |
| 25.6m naive | 1600 | 1471 | 2855 | 1170.5 | 0.008 | 97 |
| 6.4m + dead storage | 25600 | 6597 | 637 | 397.1 | 0.200 | 819 |
| 25.6m + dead storage | 1600 | 1588 | 2645 | 1207.5 | 0.009 | 829 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 1.6m | 6.4m | 25.6m | 25.6m naive | 6.4m + dead storage | 25.6m + dead storage |
|---|---|---|---|---|---|---|
| 1 | 4965 | 5018 | 5297 | 5101 | 5018 | 5295 |
| 2 | 3701 | 3595 | 3313 | 1938 | 3593 | 3316 |
| 5 | 1808 | 1777 | 1872 | 897 | 1776 | 1872 |
| 10 | 905 | 908 | 975 | 438 | 908 | 974 |
| 15 | 666 | 750 | 866 | 413 | 724 | 777 |
| 20 | 583 | 714 | 792 | 412 | 687 | 747 |
| 25 | 552 | 669 | 737 | 416 | 654 | 704 |
| 30 | 562 | 644 | 702 | 422 | 634 | 669 |
| 35 | 575 | 615 | 667 | 440 | 610 | 653 |
| 40 | 559 | 590 | 637 | 442 | 587 | 628 |
| 45 | 465 | 442 | 431 | 239 | 436 | 422 |
| 50 | 364 | 327 | 320 | 167 | 323 | 317 |
| 55 | 277 | 255 | 253 | 121 | 252 | 252 |
| 60 | 228 | 209 | 196 | 93 | 208 | 198 |
| 65 | 192 | 168 | 160 | 74 | 170 | 158 |
| 70 | 161 | 143 | 143 | 60 | 157 | 141 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 1.6m | 8546 | +0.0 % | 9244 | +0.0 % | 28251 | +0.0 % | exact (ledger 0 every minute) |
| 6.4m | 9409 | +10.1 % | 8565 | -7.3 % | 26622 | -5.8 % | exact (ledger 0 every minute) |
| 25.6m | 10214 | +19.5 % | 8403 | -9.1 % | 23748 | -15.9 % | exact (ledger 0 every minute) |
| 25.6m naive | 6419 | -24.9 % | 4404 | -52.4 % | 46351 | +64.1 % | exact (ledger 0 every minute) |
| 6.4m + dead storage | 9284 | +8.6 % | 8547 | -7.5 % | 27111 | -4.0 % | exact (ledger 0 every minute) |
| 25.6m + dead storage | 9914 | +16.0 % | 8272 | -10.5 % | 25113 | -11.1 % | exact (ledger 0 every minute) |

## Storage per 25.6 m block at the end, against the reference
- 1.6m: L1 difference 0.0 % of the reference's storage
- 6.4m: L1 difference 8.2 % of the reference's storage
- 25.6m: L1 difference 18.2 % of the reference's storage
- 25.6m naive: L1 difference 80.4 % of the reference's storage
- 6.4m + dead storage: L1 difference 6.9 % of the reference's storage
- 25.6m + dead storage: L1 difference 16.1 % of the reference's storage
