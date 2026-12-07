
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 1.6m | 60836 | 17019 | 8511 | 5.31 |
| 25.6m + pools ≥ 100 m³, n 0.035 | 60836 | 20625 | 10324 | 4.98 |
| 25.6m + pools ≥ 100 m³, n 0.10 | 60836 | 16513 | 8284 | 5.11 |
| 6.4m + pools ≥ 100 m³, n 0.05 | 60836 | 16930 | 8468 | 5.22 |
| 6.4m + pools ≥ 100 m³, n 0.035 | 60836 | 18055 | 9031 | 5.19 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m + pools ≥ 100 m³, n 0.035 | 18495 | 17953 | 542 | 111 | 0 | 140 | 1552 | 26 |
| 25.6m + pools ≥ 100 m³, n 0.10 | 18495 | 17953 | 542 | 111 | 0 | 141 | 1552 | 27 |
| 6.4m + pools ≥ 100 m³, n 0.05 | 18495 | 17953 | 542 | 111 | 0 | 8122 | 1552 | 12 |
| 6.4m + pools ≥ 100 m³, n 0.035 | 18495 | 17953 | 542 | 111 | 0 | 7982 | 1552 | 11 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 1.6m | 409600 | 31812 | 94 | 914.4 | 49.646 | 432 |
| 25.6m + pools ≥ 100 m³, n 0.035 | 1600 | 1615 | 1858 | 4361.5 | 0.047 | 829 |
| 25.6m + pools ≥ 100 m³, n 0.10 | 1600 | 1628 | 1843 | 4058.1 | 0.044 | 829 |
| 6.4m + pools ≥ 100 m³, n 0.05 | 25600 | 6286 | 477 | 1464.8 | 0.982 | 819 |
| 6.4m + pools ≥ 100 m³, n 0.035 | 25600 | 6293 | 477 | 1412.3 | 0.948 | 819 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 1.6m | 25.6m + pools ≥ 100 m³, n 0.035 | 25.6m + pools ≥ 100 m³, n 0.10 | 6.4m + pools ≥ 100 m³, n 0.05 | 6.4m + pools ≥ 100 m³, n 0.035 |
|---|---|---|---|---|---|
| 1 | 3657 | 4948 | 4300 | 3842 | 4052 |
| 2 | 2813 | 3248 | 2670 | 2804 | 2977 |
| 5 | 1493 | 1807 | 1337 | 1447 | 1552 |
| 10 | 820 | 917 | 754 | 808 | 853 |
| 15 | 758 | 1106 | 906 | 836 | 901 |
| 20 | 865 | 1264 | 1051 | 1012 | 1086 |
| 25 | 762 | 751 | 690 | 738 | 745 |
| 30 | 597 | 524 | 512 | 536 | 537 |
| 35 | 467 | 392 | 410 | 420 | 424 |
| 40 | 379 | 322 | 347 | 347 | 341 |
| 45 | 317 | 263 | 304 | 294 | 289 |
| 50 | 269 | 218 | 257 | 252 | 242 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 1.6m | 4020 | +0.0 % | 15189 | +0.0 % | 34815 | +0.0 % | exact (ledger 0 every minute) |
| 25.6m + pools ≥ 100 m³, n 0.035 | 6046 | +50.4 % | 14164 | -6.7 % | 29048 | -16.6 % | exact (ledger 0 every minute) |
| 25.6m + pools ≥ 100 m³, n 0.10 | 5016 | +24.8 % | 14006 | -7.8 % | 35244 | +1.2 % | exact (ledger 0 every minute) |
| 6.4m + pools ≥ 100 m³, n 0.05 | 4729 | +17.6 % | 14353 | -5.5 % | 34743 | -0.2 % | exact (ledger 0 every minute) |
| 6.4m + pools ≥ 100 m³, n 0.035 | 5093 | +26.7 % | 14488 | -4.6 % | 32864 | -5.6 % | exact (ledger 0 every minute) |

## Storage per 25.6 m block at the end, against the reference
- 1.6m: L1 difference 0.0 % of the reference's storage
- 25.6m + pools ≥ 100 m³, n 0.035: L1 difference 21.6 % of the reference's storage
- 25.6m + pools ≥ 100 m³, n 0.10: L1 difference 5.5 % of the reference's storage
- 6.4m + pools ≥ 100 m³, n 0.05: L1 difference 3.5 % of the reference's storage
- 6.4m + pools ≥ 100 m³, n 0.035: L1 difference 8.9 % of the reference's storage
