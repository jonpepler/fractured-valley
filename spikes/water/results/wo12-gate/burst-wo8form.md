
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools | 8660 | 1989 | 1998 | 1.69 |
| 25.6m pools + derived | 8660 | 1611 | 1672 | 1.45 |
| 25.6m pools + storage only | 8660 | 1724 | 2061 | 1.70 |
| 6.4m pools | 8660 | 3186 | 1606 | 0.87 |
| 6.4m pools + derived | 8660 | 2548 | 1310 | 0.95 |
| 6.4m pools + storage only | 8660 | 3124 | 1580 | 0.87 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 12 |
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 12 |
| 25.6m pools + storage only | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 12 |
| 6.4m pools | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 9 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 10 |
| 6.4m pools + storage only | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 9 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools | 1600 | 1694 | 1771 | 4152.9 | 0.047 | 829 |
| 25.6m pools + derived | 1600 | 1314 | 2283 | 3611.3 | 0.032 | 829 |
| 25.6m pools + storage only | 1600 | 1387 | 2163 | 3334.1 | 0.031 | 829 |
| 6.4m pools | 25600 | 6119 | 490 | 1827.6 | 1.193 | 819 |
| 6.4m pools + derived | 25600 | 5261 | 570 | 2343.5 | 1.315 | 819 |
| 6.4m pools + storage only | 25600 | 5515 | 544 | 2092.8 | 1.231 | 819 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools | 25.6m pools + derived | 25.6m pools + storage only | 6.4m pools | 6.4m pools + derived | 6.4m pools + storage only |
|---|---|---|---|---|---|---|
| 1 | 940 | 879 | 905 | 823 | 738 | 815 |
| 2 | 336 | 225 | 318 | 342 | 276 | 338 |
| 5 | 73 | 76 | 68 | 267 | 193 | 258 |
| 10 | 119 | 26 | 13 | 214 | 175 | 211 |
| 15 | 829 | 229 | 598 | 668 | 329 | 619 |
| 20 | 1179 | 666 | 1126 | 1026 | 606 | 1009 |
| 25 | 509 | 566 | 580 | 576 | 563 | 612 |
| 30 | 210 | 413 | 295 | 338 | 444 | 345 |
| 35 | 87 | 282 | 155 | 201 | 342 | 207 |
| 40 | 39 | 194 | 89 | 128 | 255 | 133 |
| 45 | 15 | 134 | 54 | 85 | 193 | 90 |
| 50 | 5 | 97 | 37 | 59 | 142 | 62 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools | 5363 | +78.9 % | 6363 | -41.1 % | 6209 | +54.3 % | exact (ledger 0 every minute) |
| 25.6m pools + derived | 2403 | -19.9 % | 9701 | -10.3 % | 8207 | +103.9 % | exact (ledger 0 every minute) |
| 25.6m pools + storage only | 4627 | +54.3 % | 7839 | -27.5 % | 6854 | +70.3 % | exact (ledger 0 every minute) |
| 6.4m pools | 4499 | +50.0 % | 8767 | -18.9 % | 3826 | -4.9 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 2454 | -18.2 % | 10695 | -1.1 % | 5696 | +41.5 % | exact (ledger 0 every minute) |
| 6.4m pools + storage only | 4359 | +45.4 % | 9065 | -16.1 % | 3998 | -0.7 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools | -39.6 % | +78.9 % | -41.1 % | +21.9 % | +54.3 % | 95.5 % |
| 25.6m pools + derived | -51.1 % | -19.9 % | -10.3 % | +62.1 % | +103.9 % | 121.4 % |
| 25.6m pools + storage only | -47.6 % | +54.3 % | -27.5 % | +31.3 % | +70.3 % | 100.3 % |
| 6.4m pools | -3.3 % | +50.0 % | -18.9 % | -7.6 % | -4.9 % | 36.2 % |
| 6.4m pools + derived | -22.6 % | -18.2 % | -1.1 % | +23.0 % | +41.5 % | 45.3 % |
| 6.4m pools + storage only | -5.1 % | +45.4 % | -16.1 % | -4.9 % | -0.7 % | 32.9 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools | +121.3 % | -33.4 % | -34.2 % | 389 m³ against 1768 |
| 25.6m pools + derived | +1.0 % | -4.1 % | +6.3 % | 2023 m³ against 1768 |
| 25.6m pools + storage only | +87.7 % | -22.8 % | -20.7 % | 936 m³ against 1768 |
| 6.4m pools | +68.3 % | -18.9 % | -19.2 % | 996 m³ against 1768 |
| 6.4m pools + derived | -21.5 % | -2.4 % | +20.0 % | 2572 m³ against 1768 |
| 6.4m pools + storage only | +62.3 % | -16.1 % | -15.7 % | 1136 m³ against 1768 |
reference response per minute from the rain's start: 11 45 96 158 229 299 378 462 548 634 692 695 680 646 607 563 519 477 435 397 362 331 303 277 253 233 214 197 181 167 154 143 133 123 114 105 98 91 85 79
25.6m pools response: 147 279 431 613 759 877 967 1044 1103 1147 1004 852 713 590 497 418 350 293 246 205 175 148 123 106 86 71 60 51 43 38 32 26 22 17 15 12 9 8 7 5
25.6m pools + derived response: 33 85 129 177 219 285 376 472 563 649 661 637 601 572 532 511 479 442 402 382 371 341 304 284 256 236 216 203 184 173 164 149 140 128 117 110 103 97 91 84
25.6m pools + storage only response: 42 159 289 427 545 669 833 847 929 1078 962 829 698 621 548 463 398 345 294 271 226 193 172 155 140 124 109 97 86 77 70 58 44 39 39 39 35 33 33 29
6.4m pools response: 72 187 294 417 520 619 714 788 861 925 884 766 660 578 508 451 407 363 325 291 258 229 205 185 168 153 138 125 114 104 97 88 81 74 67 61 57 53 49 46
6.4m pools + derived response: 17 44 83 132 183 240 299 362 427 492 522 519 509 495 479 460 441 420 400 380 361 343 326 310 295 278 263 248 235 220 210 197 185 174 166 156 148 138 130 122
6.4m pools + storage only response: 34 138 239 346 471 579 677 763 841 908 892 786 687 608 543 477 424 375 330 296 263 234 210 190 172 157 143 130 118 108 99 91 84 78 71 66 61 56 53 49

## Outflow per minute from the rain's start, m³
reference: 233 253 291 339 397 456 524 597 673 749 800 795 774 734 688 639 590 543 497 455 416 382 351 322 296 272 251 232 215 199 184 171 159 148 138 128 119 111 104 97
25.6m pools: 268 390 533 697 829 937 1019 1087 1142 1179 1031 875 731 605 509 427 359 300 252 210 178 150 124 107 87 72 60 51 43 39 32 26 22 17 15 12 9 8 7 5
25.6m pools + derived: 55 102 144 190 229 294 386 482 575 666 682 663 631 605 566 545 513 475 434 413 401 369 332 311 282 261 239 226 206 194 184 169 159 146 134 126 119 112 107 97
25.6m pools + storage only: 52 170 310 466 598 727 891 902 981 1126 1006 871 738 658 580 492 425 372 319 295 249 216 192 172 155 139 122 110 99 89 81 70 62 56 54 52 45 41 41 37
6.4m pools: 273 375 469 578 668 756 840 906 970 1026 977 851 738 651 576 515 466 419 376 338 302 271 243 221 201 184 168 153 140 128 119 109 101 93 85 78 73 68 63 59
6.4m pools + derived: 187 208 240 283 329 380 431 489 548 606 630 620 604 585 563 539 516 491 467 444 422 400 379 359 342 322 305 288 272 255 243 229 215 202 193 181 172 161 151 142
6.4m pools + storage only: 232 324 412 507 619 717 804 881 949 1009 986 873 768 682 612 542 484 431 383 345 309 276 250 227 207 189 173 159 145 133 122 113 104 97 90 83 77 72 67 62

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools: L1 difference 95.5 % of the reference's storage
- 25.6m pools + derived: L1 difference 121.4 % of the reference's storage
- 25.6m pools + storage only: L1 difference 100.3 % of the reference's storage
- 6.4m pools: L1 difference 36.2 % of the reference's storage
- 6.4m pools + derived: L1 difference 45.3 % of the reference's storage
- 6.4m pools + storage only: L1 difference 32.9 % of the reference's storage
