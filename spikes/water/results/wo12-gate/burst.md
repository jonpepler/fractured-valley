
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools | 8660 | 3527 | 1764 | 0.81 |
| 25.6m pools + derived | 8660 | 2459 | 1298 | 1.00 |
| 25.6m pools + storage only | 8660 | 3273 | 1659 | 0.90 |
| 6.4m pools | 8660 | 3231 | 1624 | 0.86 |
| 6.4m pools + derived | 8660 | 2540 | 1307 | 0.95 |
| 6.4m pools + storage only | 8660 | 3202 | 1613 | 0.86 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 10 |
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 11 |
| 25.6m pools + storage only | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 12 |
| 6.4m pools | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 10 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 10 |
| 6.4m pools + storage only | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools | 1600 | 1570 | 1911 | 3722.3 | 0.039 | 1085 |
| 25.6m pools + derived | 1600 | 1331 | 2254 | 4465.3 | 0.040 | 1085 |
| 25.6m pools + storage only | 1600 | 1322 | 2269 | 3481.6 | 0.031 | 1085 |
| 6.4m pools | 25600 | 6115 | 491 | 2106.0 | 1.374 | 1075 |
| 6.4m pools + derived | 25600 | 5262 | 570 | 2694.4 | 1.512 | 1075 |
| 6.4m pools + storage only | 25600 | 5476 | 548 | 2287.0 | 1.336 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools | 25.6m pools + derived | 25.6m pools + storage only | 6.4m pools | 6.4m pools + derived | 6.4m pools + storage only |
|---|---|---|---|---|---|---|
| 1 | 937 | 880 | 918 | 823 | 736 | 816 |
| 2 | 387 | 235 | 368 | 348 | 276 | 347 |
| 5 | 285 | 171 | 244 | 272 | 192 | 268 |
| 10 | 231 | 150 | 216 | 216 | 174 | 214 |
| 15 | 782 | 402 | 763 | 669 | 329 | 647 |
| 20 | 1150 | 703 | 1132 | 1036 | 604 | 1030 |
| 25 | 535 | 603 | 536 | 579 | 561 | 593 |
| 30 | 292 | 444 | 307 | 332 | 443 | 335 |
| 35 | 155 | 308 | 165 | 197 | 342 | 198 |
| 40 | 90 | 207 | 104 | 125 | 256 | 127 |
| 45 | 49 | 149 | 57 | 84 | 194 | 86 |
| 50 | 29 | 112 | 38 | 57 | 143 | 59 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools | 5062 | +68.8 % | 7698 | -28.8 % | 3472 | -13.7 % | exact (ledger 0 every minute) |
| 25.6m pools + derived | 2888 | -3.7 % | 10247 | -5.2 % | 5589 | +38.9 % | exact (ledger 0 every minute) |
| 25.6m pools + storage only | 5010 | +67.1 % | 8003 | -26.0 % | 3702 | -8.0 % | exact (ledger 0 every minute) |
| 6.4m pools | 4541 | +51.5 % | 8715 | -19.4 % | 3802 | -5.5 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 2444 | -18.5 % | 10686 | -1.2 % | 5723 | +42.2 % | exact (ledger 0 every minute) |
| 6.4m pools + storage only | 4483 | +49.5 % | 8842 | -18.2 % | 3909 | -2.9 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools | +7.1 % | +68.8 % | -28.8 % | -7.9 % | -13.7 % | 50.0 % |
| 25.6m pools + derived | -25.3 % | -3.7 % | -5.2 % | +18.1 % | +38.9 % | 55.9 % |
| 25.6m pools + storage only | -0.6 % | +67.1 % | -26.0 % | -8.5 % | -8.0 % | 45.1 % |
| 6.4m pools | -1.9 % | +51.5 % | -19.4 % | -7.1 % | -5.5 % | 36.8 % |
| 6.4m pools + derived | -22.9 % | -18.5 % | -1.2 % | +23.5 % | +42.2 % | 46.1 % |
| 6.4m pools + storage only | -2.8 % | +49.5 % | -18.2 % | -5.1 % | -2.9 % | 34.8 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools | +94.5 % | -25.2 % | -32.3 % | 467 m³ against 1768 |
| 25.6m pools + derived | +1.7 % | -5.7 % | +5.6 % | 1993 m³ against 1768 |
| 25.6m pools + storage only | +92.3 % | -24.2 % | -28.0 % | 640 m³ against 1768 |
| 6.4m pools | +70.5 % | -19.2 % | -19.6 % | 980 m³ against 1768 |
| 6.4m pools + derived | -22.0 % | -2.6 % | +20.6 % | 2598 m³ against 1768 |
| 6.4m pools + storage only | +67.9 % | -18.0 % | -17.3 % | 1072 m³ against 1768 |
reference response per minute from the rain's start: 11 45 96 158 229 299 378 462 548 634 692 695 680 646 607 563 519 477 435 397 362 331 303 277 253 233 214 197 181 167 154 143 133 123 114 105 98 91 85 79
25.6m pools response: 148 280 404 529 640 737 825 906 987 1062 943 789 652 549 487 429 387 338 291 264 234 205 179 158 139 123 111 101 96 81 71 62 54 48 43 39 36 33 29 25
25.6m pools + derived response: 44 105 157 215 283 353 403 458 538 609 612 589 562 562 532 501 475 443 421 388 356 330 301 277 262 238 218 201 185 170 163 152 139 130 122 111 103 98 91 90
25.6m pools + storage only response: 74 231 359 502 621 732 825 898 966 1044 979 819 666 540 477 413 367 325 295 269 234 213 184 166 141 129 115 102 94 88 75 66 58 52 46 43 38 34 33 29
6.4m pools response: 70 188 295 414 523 627 723 798 873 937 896 777 668 584 512 450 402 355 319 285 255 227 204 183 164 148 134 122 112 102 94 85 79 72 66 61 56 52 47 44
6.4m pools + derived response: 18 45 83 132 183 238 296 360 426 490 518 515 506 492 476 458 439 418 399 379 361 343 325 309 295 278 263 248 235 220 210 198 186 175 167 157 149 139 130 123
6.4m pools + storage only response: 43 160 262 379 500 605 709 792 862 930 905 783 678 596 525 462 412 360 322 288 257 230 206 184 165 149 135 123 113 103 95 87 81 74 68 62 58 54 50 46

## Outflow per minute from the rain's start, m³
reference: 233 253 291 339 397 456 524 597 673 749 800 795 774 734 688 639 590 543 497 455 416 382 351 322 296 272 251 232 215 199 184 171 159 148 138 128 119 111 104 97
25.6m pools: 357 474 582 688 782 866 942 1016 1088 1150 1020 857 711 602 535 472 427 374 323 292 258 228 198 174 155 137 123 112 106 90 79 70 61 55 49 44 42 38 34 29
25.6m pools + derived: 188 241 288 339 402 468 515 565 637 703 701 674 641 636 603 568 540 504 479 444 410 382 350 324 308 281 260 241 223 207 197 184 169 159 149 137 127 121 115 112
25.6m pools + storage only: 273 422 534 661 763 859 943 1009 1067 1132 1059 892 736 604 536 467 415 368 336 307 269 244 212 190 165 150 134 120 110 104 90 80 72 64 57 53 47 43 41 38
6.4m pools: 270 374 467 573 669 763 848 914 979 1036 987 861 747 657 579 512 460 409 369 332 298 268 242 218 197 179 163 149 137 125 116 106 98 90 84 77 71 66 61 57
6.4m pools + derived: 187 209 241 283 329 378 429 486 547 604 625 617 602 583 561 538 515 490 467 443 421 399 379 359 342 322 305 288 273 256 244 230 216 204 194 183 173 162 152 143
6.4m pools + storage only: 243 345 433 537 647 741 834 909 969 1030 997 869 757 669 593 525 470 416 373 335 301 271 244 219 198 180 164 151 138 127 117 108 101 92 86 79 74 68 63 59

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools: L1 difference 50.0 % of the reference's storage
- 25.6m pools + derived: L1 difference 55.9 % of the reference's storage
- 25.6m pools + storage only: L1 difference 45.1 % of the reference's storage
- 6.4m pools: L1 difference 36.8 % of the reference's storage
- 6.4m pools + derived: L1 difference 46.1 % of the reference's storage
- 6.4m pools + storage only: L1 difference 34.8 % of the reference's storage
