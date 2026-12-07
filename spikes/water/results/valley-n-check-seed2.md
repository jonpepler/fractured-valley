
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 1.6m | 52151 | 42519 | 21260 | 3.05 |
| 25.6m + pools ≥ 100 m³, n 0.035 | 52151 | 45751 | 22877 | 2.34 |
| 25.6m + pools ≥ 100 m³, n 0.10 | 52151 | 42690 | 21346 | 2.61 |
| 6.4m + pools ≥ 100 m³, n 0.05 | 52151 | 42909 | 21455 | 2.84 |
| 6.4m + pools ≥ 100 m³, n 0.035 | 52151 | 43702 | 21852 | 2.77 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m + pools ≥ 100 m³, n 0.035 | 3130 | 3130 | 0 | 0 | 0 | 0 | 531 | 13 |
| 25.6m + pools ≥ 100 m³, n 0.10 | 3130 | 3130 | 0 | 0 | 0 | 0 | 531 | 12 |
| 6.4m + pools ≥ 100 m³, n 0.05 | 3130 | 3130 | 0 | 0 | 0 | 0 | 531 | 9 |
| 6.4m + pools ≥ 100 m³, n 0.035 | 3130 | 3130 | 0 | 0 | 0 | 0 | 531 | 9 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 1.6m | 409600 | 31913 | 132 | 921.3 | 35.843 | 432 |
| 25.6m + pools ≥ 100 m³, n 0.035 | 1600 | 1851 | 2269 | 4203.7 | 0.037 | 829 |
| 25.6m + pools ≥ 100 m³, n 0.10 | 1600 | 1859 | 2259 | 3799.6 | 0.034 | 829 |
| 6.4m + pools ≥ 100 m³, n 0.05 | 25600 | 6788 | 619 | 1453.9 | 0.752 | 819 |
| 6.4m + pools ≥ 100 m³, n 0.035 | 25600 | 6805 | 617 | 1429.5 | 0.741 | 819 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 1.6m | 25.6m + pools ≥ 100 m³, n 0.035 | 25.6m + pools ≥ 100 m³, n 0.10 | 6.4m + pools ≥ 100 m³, n 0.05 | 6.4m + pools ≥ 100 m³, n 0.035 |
|---|---|---|---|---|---|
| 1 | 13411 | 17246 | 15198 | 14235 | 14782 |
| 2 | 9640 | 10679 | 8984 | 9693 | 10131 |
| 5 | 2723 | 2446 | 2589 | 2626 | 2560 |
| 10 | 888 | 659 | 784 | 823 | 796 |
| 15 | 421 | 340 | 463 | 437 | 415 |
| 20 | 287 | 426 | 437 | 398 | 400 |
| 25 | 317 | 488 | 457 | 431 | 442 |
| 30 | 387 | 509 | 483 | 470 | 484 |
| 35 | 447 | 518 | 498 | 494 | 503 |
| 40 | 486 | 522 | 509 | 509 | 514 |
| 45 | 428 | 237 | 308 | 350 | 328 |
| 50 | 317 | 103 | 190 | 211 | 184 |
| 55 | 216 | 48 | 124 | 130 | 107 |
| 60 | 146 | 20 | 84 | 85 | 68 |
| 65 | 101 | 9 | 60 | 57 | 45 |
| 70 | 72 | 5 | 42 | 42 | 31 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 1.6m | 6273 | +0.0 % | 7226 | +0.0 % | 5900 | +0.0 % | exact (ledger 0 every minute) |
| 25.6m + pools ≥ 100 m³, n 0.035 | 7687 | +22.5 % | 3075 | -57.4 % | 5124 | -13.2 % | exact (ledger 0 every minute) |
| 25.6m + pools ≥ 100 m³, n 0.10 | 7360 | +17.3 % | 4937 | -31.7 % | 5666 | -4.0 % | exact (ledger 0 every minute) |
| 6.4m + pools ≥ 100 m³, n 0.05 | 7212 | +15.0 % | 5266 | -27.1 % | 5679 | -3.8 % | exact (ledger 0 every minute) |
| 6.4m + pools ≥ 100 m³, n 0.035 | 7383 | +17.7 % | 4724 | -34.6 % | 5395 | -8.6 % | exact (ledger 0 every minute) |

## Storage per 25.6 m block at the end, against the reference
- 1.6m: L1 difference 0.0 % of the reference's storage
- 25.6m + pools ≥ 100 m³, n 0.035: L1 difference 30.9 % of the reference's storage
- 25.6m + pools ≥ 100 m³, n 0.10: L1 difference 25.8 % of the reference's storage
- 6.4m + pools ≥ 100 m³, n 0.05: L1 difference 19.5 % of the reference's storage
- 6.4m + pools ≥ 100 m³, n 0.035: L1 difference 24.3 % of the reference's storage
