
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 8660 | 2396 | 1275 | 1.02 |
| 6.4m pools + derived | 8660 | 2647 | 1355 | 0.94 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 14 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 6 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1125 | 2667 | 1852.9 | 0.014 | 989 |
| 6.4m pools + derived | 25600 | 5250 | 571 | 812.5 | 0.455 | 955 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 871 | 750 |
| 2 | 235 | 284 |
| 5 | 160 | 202 |
| 10 | 146 | 185 |
| 15 | 372 | 333 |
| 20 | 676 | 620 |
| 25 | 593 | 590 |
| 30 | 431 | 454 |
| 35 | 322 | 336 |
| 40 | 222 | 245 |
| 45 | 161 | 179 |
| 50 | 118 | 130 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 2764 | -7.4 % | 10295 | -5.1 % | 5783 | +39.9 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 2497 | -16.3 % | 10731 | -1.1 % | 5490 | +32.8 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -24.7 % | -7.4 % | -5.1 % | +20.9 % | +39.9 % | 55.6 % |
| 6.4m pools + derived | -16.8 % | -16.3 % | -1.1 % | +19.9 % | +32.8 % | 36.5 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | -2.8 % | -5.3 % | +8.2 % | 2173 m³ against 1834 |
| 6.4m pools + derived | -18.7 % | -0.6 % | +13.6 % | 2397 m³ against 1834 |

## 25.6m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 25.6m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 2769 | 2136 | -22.9 % |
| 2 | 1416 | 1306 | -7.8 % |
| 3 | 1133 | 1054 | -7.0 % |
| 4 | 874 | 861 | -1.5 % |
| 5 | 6234 | 5635 | -9.6 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 3442 | 3313 | -3.7 % |
| 2 | 1601 | 1629 | +1.8 % |
| 3 | 1118 | 1139 | +1.8 % |
| 4 | 973 | 974 | +0.1 % |
| 5 | 5292 | 4598 | -13.1 % |

## 25.6m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 25.6m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 345 | 403 | +16.9 % |
| 2 | 555 | 619 | +11.5 % |
| 3 | 798 | 866 | +8.6 % |
| 4 | 1344 | 1295 | -3.7 % |
| 5 | 9384 | 7808 | -16.8 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 204 | 288 | +41.5 % |
| 2 | 372 | 468 | +25.8 % |
| 3 | 615 | 702 | +14.2 % |
| 4 | 1125 | 1184 | +5.2 % |
| 5 | 10110 | 9011 | -10.9 % |
reference response per minute from the rain's start: 11 45 97 158 228 298 375 457 541 628 684 678 658 633 598 558 515 473 434 397 363 331 303 278 255 234 215 198 184 170 157 146 135 125 116 108 101 94 87 82
25.6m pools + derived response: 37 98 153 215 253 313 377 447 517 579 572 560 540 523 518 493 465 437 405 373 346 327 302 284 276 255 234 215 199 185 172 160 154 142 133 124 119 109 102 94
6.4m pools + derived response: 17 45 82 131 184 244 304 371 441 509 545 546 539 526 509 489 464 441 418 395 373 352 333 313 292 273 258 241 227 212 199 186 176 166 154 144 134 126 117 111

## Outflow per minute from the rain's start, m³
reference: 227 249 288 338 396 455 521 593 668 746 794 781 755 723 683 637 589 543 500 459 421 385 354 326 300 277 255 236 219 203 189 176 164 153 142 133 124 116 108 102
25.6m pools + derived: 177 233 282 340 372 428 489 553 618 676 664 647 621 601 593 563 532 501 465 431 402 381 354 333 322 300 276 256 239 222 208 194 186 173 161 151 145 134 125 118
6.4m pools + derived: 195 216 245 287 333 385 437 496 559 620 648 643 630 611 590 565 536 508 481 454 429 404 382 359 336 315 298 279 262 245 230 215 203 192 179 167 157 147 138 130

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 55.6 % of the reference's storage
- 6.4m pools + derived: L1 difference 36.5 % of the reference's storage
