
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m + level pools, all hollows | 60836 | 20624 | 10326 | 4.98 |
| 25.6m + pools ≥ 10 m³, small hollows dead | 60836 | 20625 | 10324 | 4.98 |
| 25.6m + pools ≥ 100 m³, small hollows dead | 60836 | 20625 | 10324 | 4.98 |
| 25.6m + pools ≥ 1000 m³, small hollows dead | 60836 | 20625 | 10324 | 4.98 |
| 25.6m + pools ≥ 100 m³, level out every 10 | 60836 | 20625 | 10324 | 4.98 |
| 6.4m + level pools, all hollows | 60836 | 18054 | 9032 | 5.19 |
| 6.4m + pools ≥ 10 m³, small hollows dead | 60836 | 18055 | 9031 | 5.19 |
| 6.4m + pools ≥ 100 m³, small hollows dead | 60836 | 18055 | 9031 | 5.19 |
| 6.4m + pools ≥ 1000 m³, small hollows dead | 60836 | 18055 | 9031 | 5.19 |
| 6.4m + pools ≥ 100 m³, level out every 10 | 60836 | 18055 | 9031 | 5.19 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | (pool pass: not timed in this run, see valley-cost.md) |
|---|---|---|---|---|---|---|---|---|
| 25.6m + level pools, all hollows | 20783 | 18227 | 2556 | 1286 | 0 | 8933 | 27519 | 0 |
| 25.6m + pools ≥ 10 m³, small hollows dead | 19076 | 18191 | 885 | 206 | 0 | 2155 | 1969 | 0 |
| 25.6m + pools ≥ 100 m³, small hollows dead | 18495 | 17953 | 542 | 111 | 0 | 181 | 1552 | 0 |
| 25.6m + pools ≥ 1000 m³, small hollows dead | 17953 | 17953 | 0 | 0 | 0 | 0 | 1329 | 0 |
| 25.6m + pools ≥ 100 m³, level out every 10 | 18495 | 17953 | 542 | 111 | 0 | 183 | 1552 | 0 |
| 6.4m + level pools, all hollows | 20871 | 18227 | 2644 | 1359 | 0 | 184866 | 27519 | 0 |
| 6.4m + pools ≥ 10 m³, small hollows dead | 19105 | 18191 | 914 | 215 | 0 | 45143 | 1969 | 0 |
| 6.4m + pools ≥ 100 m³, small hollows dead | 18495 | 17953 | 542 | 111 | 0 | 19438 | 1552 | 0 |
| 6.4m + pools ≥ 1000 m³, small hollows dead | 17953 | 17953 | 0 | 0 | 0 | 0 | 1329 | 0 |
| 6.4m + pools ≥ 100 m³, level out every 10 | 18495 | 17953 | 542 | 111 | 0 | 19440 | 1552 | 0 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m + level pools, all hollows | 1600 | 2253 | 1864 | 4965.8 | 0.053 | 829 |
| 25.6m + pools ≥ 10 m³, small hollows dead | 1600 | 2253 | 1864 | 2565.5 | 0.028 | 829 |
| 25.6m + pools ≥ 100 m³, small hollows dead | 1600 | 2253 | 1864 | 2387.6 | 0.026 | 829 |
| 25.6m + pools ≥ 1000 m³, small hollows dead | 1600 | 2253 | 1864 | 2323.8 | 0.025 | 829 |
| 25.6m + pools ≥ 100 m³, level out every 10 | 1600 | 2253 | 1864 | 2464.9 | 0.026 | 829 |
| 6.4m + level pools, all hollows | 25600 | 8605 | 488 | 1847.2 | 1.211 | 819 |
| 6.4m + pools ≥ 10 m³, small hollows dead | 25600 | 8600 | 488 | 1302.4 | 0.853 | 819 |
| 6.4m + pools ≥ 100 m³, small hollows dead | 25600 | 8600 | 488 | 1239.3 | 0.812 | 819 |
| 6.4m + pools ≥ 1000 m³, small hollows dead | 25600 | 8599 | 488 | 1226.6 | 0.804 | 819 |
| 6.4m + pools ≥ 100 m³, level out every 10 | 25600 | 8600 | 488 | 1205.5 | 0.790 | 819 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m + level pools, all hollows | 25.6m + pools ≥ 10 m³, small hollows dead | 25.6m + pools ≥ 100 m³, small hollows dead | 25.6m + pools ≥ 1000 m³, small hollows dead | 25.6m + pools ≥ 100 m³, level out every 10 | 6.4m + level pools, all hollows | 6.4m + pools ≥ 10 m³, small hollows dead | 6.4m + pools ≥ 100 m³, small hollows dead | 6.4m + pools ≥ 1000 m³, small hollows dead | 6.4m + pools ≥ 100 m³, level out every 10 |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 4948 | 4948 | 4948 | 4948 | 4948 | 4052 | 4052 | 4052 | 4052 | 4052 |
| 2 | 3248 | 3248 | 3248 | 3248 | 3248 | 2977 | 2977 | 2977 | 2977 | 2977 |
| 5 | 1806 | 1807 | 1807 | 1807 | 1807 | 1552 | 1552 | 1552 | 1552 | 1552 |
| 10 | 917 | 917 | 917 | 917 | 917 | 853 | 853 | 853 | 853 | 853 |
| 15 | 754 | 755 | 756 | 756 | 756 | 683 | 683 | 683 | 683 | 683 |
| 20 | 718 | 718 | 720 | 720 | 720 | 645 | 646 | 646 | 646 | 646 |
| 25 | 701 | 698 | 697 | 697 | 697 | 624 | 624 | 625 | 625 | 625 |
| 30 | 666 | 667 | 666 | 666 | 666 | 616 | 616 | 617 | 617 | 617 |
| 35 | 630 | 631 | 631 | 631 | 631 | 602 | 601 | 602 | 602 | 602 |
| 40 | 631 | 631 | 632 | 632 | 632 | 589 | 589 | 589 | 589 | 589 |
| 45 | 428 | 428 | 428 | 428 | 428 | 435 | 435 | 435 | 435 | 435 |
| 50 | 309 | 309 | 309 | 309 | 309 | 338 | 338 | 339 | 339 | 339 |
| 55 | 237 | 237 | 237 | 237 | 237 | 274 | 274 | 274 | 274 | 274 |
| 60 | 206 | 206 | 206 | 206 | 206 | 232 | 232 | 232 | 232 | 232 |
| 65 | 171 | 171 | 171 | 171 | 171 | 194 | 194 | 194 | 194 | 194 |
| 70 | 142 | 142 | 142 | 142 | 142 | 168 | 168 | 168 | 168 | 168 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m + level pools, all hollows | 9750 | +18.3 % | 8307 | -17.0 % | 26681 | -17.2 % | exact (ledger 0 every minute) |
| 25.6m + pools ≥ 10 m³, small hollows dead | 9762 | +18.4 % | 8308 | -17.0 % | 26660 | -17.3 % | exact (ledger 0 every minute) |
| 25.6m + pools ≥ 100 m³, small hollows dead | 9764 | +18.5 % | 8311 | -16.9 % | 26642 | -17.3 % | exact (ledger 0 every minute) |
| 25.6m + pools ≥ 1000 m³, small hollows dead | 9765 | +18.5 % | 8311 | -16.9 % | 26642 | -17.3 % | exact (ledger 0 every minute) |
| 25.6m + pools ≥ 100 m³, level out every 10 | 9764 | +18.5 % | 8311 | -16.9 % | 26642 | -17.3 % | exact (ledger 0 every minute) |
| 6.4m + level pools, all hollows | 9115 | +10.6 % | 8981 | -10.2 % | 30297 | -6.0 % | exact (ledger 0 every minute) |
| 6.4m + pools ≥ 10 m³, small hollows dead | 9115 | +10.6 % | 8981 | -10.2 % | 30282 | -6.0 % | exact (ledger 0 every minute) |
| 6.4m + pools ≥ 100 m³, small hollows dead | 9122 | +10.7 % | 8987 | -10.2 % | 30269 | -6.1 % | exact (ledger 0 every minute) |
| 6.4m + pools ≥ 1000 m³, small hollows dead | 9122 | +10.7 % | 8987 | -10.2 % | 30269 | -6.1 % | exact (ledger 0 every minute) |
| 6.4m + pools ≥ 100 m³, level out every 10 | 9122 | +10.7 % | 8987 | -10.2 % | 30269 | -6.1 % | exact (ledger 0 every minute) |

## Storage per 25.6 m block at the end, against the reference
- 25.6m + level pools, all hollows: L1 difference 22.6 % of the reference's storage
- 25.6m + pools ≥ 10 m³, small hollows dead: L1 difference 22.7 % of the reference's storage
- 25.6m + pools ≥ 100 m³, small hollows dead: L1 difference 22.7 % of the reference's storage
- 25.6m + pools ≥ 1000 m³, small hollows dead: L1 difference 22.8 % of the reference's storage
- 25.6m + pools ≥ 100 m³, level out every 10: L1 difference 22.7 % of the reference's storage
- 6.4m + level pools, all hollows: L1 difference 9.6 % of the reference's storage
- 6.4m + pools ≥ 10 m³, small hollows dead: L1 difference 9.6 % of the reference's storage
- 6.4m + pools ≥ 100 m³, small hollows dead: L1 difference 9.6 % of the reference's storage
- 6.4m + pools ≥ 1000 m³, small hollows dead: L1 difference 9.6 % of the reference's storage
- 6.4m + pools ≥ 100 m³, level out every 10: L1 difference 9.6 % of the reference's storage
