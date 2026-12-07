
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 6.4m | 60836 | 18064 | 9032 | 5.19 |
| 25.6m | 60836 | 20673 | 10343 | 4.98 |
| 6.4m + dead storage | 60836 | 18059 | 9031 | 5.19 |
| 25.6m + dead storage | 60836 | 20636 | 10328 | 4.98 |
| 6.4m + level pools | 60836 | 18054 | 9032 | 5.19 |
| 25.6m + level pools | 60836 | 20624 | 10326 | 4.98 |
| 6.4m + pools + spill sills | 60836 | 18051 | 9030 | 5.19 |
| 25.6m + pools + spill sills | 60836 | 20621 | 10325 | 4.98 |
| 6.4m + spill sills | 60836 | 18061 | 9030 | 5.19 |
| 25.6m + spill sills | 60836 | 20669 | 10341 | 4.98 |
| 6.4m + pools of 1.6 m hollows | 60836 | 18062 | 9033 | 5.19 |
| 25.6m + pools of 1.6 m hollows | 60836 | 20651 | 10334 | 4.98 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles |
|---|---|---|---|---|---|---|
| 6.4m + level pools | 20871 | 18227 | 2644 | 1359 | 0 | 184866 |
| 25.6m + level pools | 20783 | 18227 | 2556 | 1286 | 0 | 8933 |
| 6.4m + pools + spill sills | 20866 | 18227 | 2639 | 1359 | 0 | 187121 |
| 25.6m + pools + spill sills | 20773 | 18227 | 2545 | 1278 | 0 | 6366 |
| 6.4m + pools of 1.6 m hollows | 19618 | 18334 | 1284 | 431 | 0 | 19173 |
| 25.6m + pools of 1.6 m hollows | 19571 | 18334 | 1237 | 402 | 0 | 1048 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 6.4m | 25600 | 8625 | 487 | 1195.9 | 0.786 | 819 |
| 25.6m | 1600 | 2239 | 1876 | 2255.1 | 0.024 | 829 |
| 6.4m + dead storage | 25600 | 8619 | 487 | 1171.5 | 0.769 | 819 |
| 25.6m + dead storage | 1600 | 2243 | 1872 | 2275.7 | 0.024 | 829 |
| 6.4m + level pools | 25600 | 8605 | 488 | 2174.3 | 1.425 | 819 |
| 25.6m + level pools | 1600 | 2253 | 1864 | 6748.9 | 0.072 | 829 |
| 6.4m + pools + spill sills | 25600 | 8652 | 485 | 2692.2 | 1.775 | 819 |
| 25.6m + pools + spill sills | 1600 | 2254 | 1863 | 6962.8 | 0.075 | 829 |
| 6.4m + spill sills | 25600 | 8678 | 484 | 1463.2 | 0.967 | 819 |
| 25.6m + spill sills | 1600 | 2246 | 1870 | 2094.1 | 0.022 | 829 |
| 6.4m + pools of 1.6 m hollows | 25600 | 8619 | 487 | 1505.7 | 0.989 | 819 |
| 25.6m + pools of 1.6 m hollows | 1600 | 2250 | 1867 | 3337.3 | 0.036 | 829 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 6.4m | 25.6m | 6.4m + dead storage | 25.6m + dead storage | 6.4m + level pools | 25.6m + level pools | 6.4m + pools + spill sills | 25.6m + pools + spill sills | 6.4m + spill sills | 25.6m + spill sills | 6.4m + pools of 1.6 m hollows | 25.6m + pools of 1.6 m hollows |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 4052 | 4951 | 4052 | 4949 | 4052 | 4948 | 4046 | 4934 | 4046 | 4937 | 4052 | 4950 |
| 2 | 2979 | 3253 | 2979 | 3252 | 2977 | 3248 | 2976 | 3257 | 2979 | 3264 | 2979 | 3249 |
| 5 | 1553 | 1808 | 1552 | 1807 | 1552 | 1806 | 1553 | 1807 | 1554 | 1808 | 1552 | 1807 |
| 10 | 853 | 939 | 853 | 918 | 853 | 917 | 853 | 917 | 853 | 940 | 853 | 930 |
| 15 | 727 | 847 | 702 | 770 | 683 | 754 | 683 | 754 | 724 | 845 | 717 | 823 |
| 20 | 693 | 794 | 674 | 731 | 645 | 718 | 643 | 715 | 692 | 789 | 686 | 779 |
| 25 | 661 | 754 | 647 | 706 | 624 | 701 | 621 | 697 | 660 | 746 | 655 | 735 |
| 30 | 644 | 701 | 636 | 695 | 616 | 666 | 616 | 656 | 644 | 711 | 640 | 686 |
| 35 | 624 | 678 | 619 | 668 | 602 | 630 | 602 | 625 | 624 | 678 | 620 | 649 |
| 40 | 607 | 651 | 602 | 643 | 589 | 631 | 588 | 625 | 606 | 646 | 603 | 641 |
| 45 | 459 | 434 | 452 | 434 | 435 | 428 | 437 | 428 | 459 | 435 | 449 | 427 |
| 50 | 361 | 328 | 354 | 323 | 338 | 309 | 339 | 311 | 362 | 331 | 352 | 311 |
| 55 | 291 | 256 | 286 | 249 | 274 | 237 | 274 | 241 | 291 | 259 | 284 | 239 |
| 60 | 242 | 218 | 240 | 213 | 232 | 206 | 233 | 209 | 242 | 219 | 239 | 210 |
| 65 | 205 | 178 | 202 | 174 | 194 | 171 | 195 | 174 | 206 | 181 | 200 | 173 |
| 70 | 177 | 151 | 174 | 147 | 168 | 142 | 168 | 145 | 177 | 153 | 172 | 144 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 6.4m | 9475 | +15.0 % | 9473 | -5.3 % | 28798 | -10.6 % | exact (ledger 0 every minute) |
| 25.6m | 10392 | +26.1 % | 8739 | -12.7 % | 24503 | -24.0 % | exact (ledger 0 every minute) |
| 6.4m + dead storage | 9370 | +13.7 % | 9332 | -6.7 % | 29333 | -9.0 % | exact (ledger 0 every minute) |
| 25.6m + dead storage | 10155 | +23.2 % | 8563 | -14.4 % | 25843 | -19.8 % | exact (ledger 0 every minute) |
| 6.4m + level pools | 9115 | +10.6 % | 8981 | -10.2 % | 30297 | -6.0 % | exact (ledger 0 every minute) |
| 25.6m + level pools | 9750 | +18.3 % | 8307 | -17.0 % | 26681 | -17.2 % | exact (ledger 0 every minute) |
| 6.4m + pools + spill sills | 9109 | +10.5 % | 8994 | -10.1 % | 30302 | -6.0 % | exact (ledger 0 every minute) |
| 25.6m + pools + spill sills | 9665 | +17.3 % | 8362 | -16.4 % | 26739 | -17.0 % | exact (ledger 0 every minute) |
| 6.4m + spill sills | 9465 | +14.8 % | 9488 | -5.2 % | 28820 | -10.6 % | exact (ledger 0 every minute) |
| 25.6m + spill sills | 10335 | +25.4 % | 8773 | -12.3 % | 24594 | -23.7 % | exact (ledger 0 every minute) |
| 6.4m + pools of 1.6 m hollows | 9408 | +14.1 % | 9275 | -7.3 % | 29165 | -9.5 % | exact (ledger 0 every minute) |
| 25.6m + pools of 1.6 m hollows | 10077 | +22.3 % | 8407 | -16.0 % | 25477 | -20.9 % | exact (ledger 0 every minute) |

## Storage per 25.6 m block at the end, against the reference
- 6.4m: L1 difference 10.7 % of the reference's storage
- 25.6m: L1 difference 25.9 % of the reference's storage
- 6.4m + dead storage: L1 difference 9.6 % of the reference's storage
- 25.6m + dead storage: L1 difference 24.2 % of the reference's storage
- 6.4m + level pools: L1 difference 9.6 % of the reference's storage
- 25.6m + level pools: L1 difference 22.6 % of the reference's storage
- 6.4m + pools + spill sills: L1 difference 9.6 % of the reference's storage
- 25.6m + pools + spill sills: L1 difference 22.4 % of the reference's storage
- 6.4m + spill sills: L1 difference 10.6 % of the reference's storage
- 25.6m + spill sills: L1 difference 25.6 % of the reference's storage
- 6.4m + pools of 1.6 m hollows: L1 difference 9.7 % of the reference's storage
- 25.6m + pools of 1.6 m hollows: L1 difference 23.0 % of the reference's storage
