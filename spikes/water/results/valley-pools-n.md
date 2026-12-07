
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m + pools ≥ 100 m³, every 10, n 0.035 | 60836 | 20625 | 10324 | 4.98 |
| 25.6m + pools ≥ 100 m³, every 10, n 0.05 | 60836 | 19456 | 9744 | 5.02 |
| 25.6m + pools ≥ 100 m³, every 10, n 0.07 | 60836 | 18114 | 9076 | 5.06 |
| 25.6m + pools ≥ 100 m³, every 10, n 0.10 | 60836 | 16513 | 8284 | 5.11 |
| 6.4m + pools ≥ 100 m³, every 10, n 0.05 | 60836 | 16930 | 8468 | 5.22 |
| 6.4m + pools ≥ 100 m³, every 10, n 0.07 | 60836 | 15632 | 7819 | 5.25 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | (pool pass: not timed in this run, see valley-cost.md) |
|---|---|---|---|---|---|---|---|---|
| 25.6m + pools ≥ 100 m³, every 10, n 0.035 | 18495 | 17953 | 542 | 111 | 0 | 183 | 1552 | 0 |
| 25.6m + pools ≥ 100 m³, every 10, n 0.05 | 18495 | 17953 | 542 | 111 | 0 | 177 | 1552 | 0 |
| 25.6m + pools ≥ 100 m³, every 10, n 0.07 | 18495 | 17953 | 542 | 111 | 0 | 187 | 1552 | 0 |
| 25.6m + pools ≥ 100 m³, every 10, n 0.10 | 18495 | 17953 | 542 | 111 | 0 | 187 | 1552 | 0 |
| 6.4m + pools ≥ 100 m³, every 10, n 0.05 | 18495 | 17953 | 542 | 111 | 0 | 19498 | 1552 | 0 |
| 6.4m + pools ≥ 100 m³, every 10, n 0.07 | 18495 | 17953 | 542 | 111 | 0 | 19665 | 1552 | 0 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m + pools ≥ 100 m³, every 10, n 0.035 | 1600 | 2253 | 1864 | 2316.4 | 0.025 | 829 |
| 25.6m + pools ≥ 100 m³, every 10, n 0.05 | 1600 | 2254 | 1863 | 2140.8 | 0.023 | 829 |
| 25.6m + pools ≥ 100 m³, every 10, n 0.07 | 1600 | 2254 | 1863 | 2031.1 | 0.022 | 829 |
| 25.6m + pools ≥ 100 m³, every 10, n 0.10 | 1600 | 2257 | 1861 | 2093.1 | 0.022 | 829 |
| 6.4m + pools ≥ 100 m³, every 10, n 0.05 | 25600 | 8606 | 488 | 1302.4 | 0.854 | 819 |
| 6.4m + pools ≥ 100 m³, every 10, n 0.07 | 25600 | 8621 | 487 | 1277.9 | 0.839 | 819 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m + pools ≥ 100 m³, every 10, n 0.035 | 25.6m + pools ≥ 100 m³, every 10, n 0.05 | 25.6m + pools ≥ 100 m³, every 10, n 0.07 | 25.6m + pools ≥ 100 m³, every 10, n 0.10 | 6.4m + pools ≥ 100 m³, every 10, n 0.05 | 6.4m + pools ≥ 100 m³, every 10, n 0.07 |
|---|---|---|---|---|---|---|
| 1 | 4948 | 4797 | 4594 | 4300 | 3842 | 3571 |
| 2 | 3248 | 3092 | 2900 | 2670 | 2804 | 2590 |
| 5 | 1807 | 1664 | 1505 | 1337 | 1447 | 1328 |
| 10 | 917 | 877 | 822 | 754 | 808 | 751 |
| 15 | 756 | 726 | 686 | 631 | 649 | 609 |
| 20 | 720 | 696 | 667 | 622 | 606 | 561 |
| 25 | 697 | 666 | 645 | 612 | 598 | 560 |
| 30 | 666 | 664 | 627 | 599 | 591 | 562 |
| 35 | 631 | 633 | 609 | 592 | 580 | 557 |
| 40 | 632 | 627 | 624 | 586 | 572 | 552 |
| 45 | 428 | 434 | 444 | 427 | 439 | 434 |
| 50 | 309 | 332 | 346 | 357 | 343 | 351 |
| 55 | 237 | 255 | 279 | 294 | 285 | 291 |
| 60 | 206 | 208 | 227 | 247 | 240 | 249 |
| 65 | 171 | 187 | 192 | 212 | 208 | 219 |
| 70 | 142 | 161 | 168 | 187 | 181 | 191 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m + pools ≥ 100 m³, every 10, n 0.035 | 9764 | +18.5 % | 8311 | -16.9 % | 26642 | -17.3 % | exact (ledger 0 every minute) |
| 25.6m + pools ≥ 100 m³, every 10, n 0.05 | 9672 | +17.4 % | 8661 | -13.4 % | 28019 | -13.1 % | exact (ledger 0 every minute) |
| 25.6m + pools ≥ 100 m³, every 10, n 0.07 | 9318 | +13.1 % | 9044 | -9.6 % | 29873 | -7.3 % | exact (ledger 0 every minute) |
| 25.6m + pools ≥ 100 m³, every 10, n 0.10 | 8941 | +8.5 % | 9319 | -6.9 % | 32316 | +0.3 % | exact (ledger 0 every minute) |
| 6.4m + pools ≥ 100 m³, every 10, n 0.05 | 8773 | +6.4 % | 9208 | -8.0 % | 32066 | -0.5 % | exact (ledger 0 every minute) |
| 6.4m + pools ≥ 100 m³, every 10, n 0.07 | 8373 | +1.6 % | 9336 | -6.7 % | 34280 | +6.4 % | exact (ledger 0 every minute) |

## Storage per 25.6 m block at the end, against the reference
- 25.6m + pools ≥ 100 m³, every 10, n 0.035: L1 difference 22.7 % of the reference's storage
- 25.6m + pools ≥ 100 m³, every 10, n 0.05: L1 difference 18.5 % of the reference's storage
- 25.6m + pools ≥ 100 m³, every 10, n 0.07: L1 difference 12.7 % of the reference's storage
- 25.6m + pools ≥ 100 m³, every 10, n 0.10: L1 difference 5.4 % of the reference's storage
- 6.4m + pools ≥ 100 m³, every 10, n 0.05: L1 difference 4.1 % of the reference's storage
- 6.4m + pools ≥ 100 m³, every 10, n 0.07: L1 difference 8.5 % of the reference's storage
