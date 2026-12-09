
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 8660 | 2476 | 1308 | 1.01 |
| 6.4m pools + derived | 8660 | 2615 | 1338 | 0.93 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 10 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1386 | 2165 | 3976.4 | 0.037 | 1085 |
| 6.4m pools + derived | 25600 | 5256 | 571 | 3895.2 | 2.184 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 881 | 744 |
| 2 | 236 | 281 |
| 5 | 174 | 200 |
| 10 | 151 | 180 |
| 15 | 450 | 340 |
| 20 | 764 | 634 |
| 25 | 600 | 596 |
| 30 | 425 | 454 |
| 35 | 286 | 332 |
| 40 | 198 | 241 |
| 45 | 140 | 177 |
| 50 | 103 | 129 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 3168 | +5.7 % | 10073 | -6.8 % | 5355 | +33.0 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 2558 | -14.7 % | 10734 | -0.7 % | 5443 | +35.2 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -24.8 % | +5.7 % | -6.8 % | +12.7 % | +33.0 % | 52.6 % |
| 6.4m pools + derived | -20.6 % | -14.7 % | -0.7 % | +18.4 % | +35.2 % | 40.1 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +13.7 % | -7.4 % | -0.1 % | 1765 m³ against 1768 |
| 6.4m pools + derived | -17.0 % | -1.5 % | +14.4 % | 2349 m³ against 1768 |
reference response per minute from the rain's start: 11 45 96 158 229 299 378 462 548 634 692 695 680 646 607 563 519 477 435 397 362 331 303 277 253 233 214 197 181 167 154 143 133 123 114 105 98 91 85 79
25.6m pools + derived response: 54 121 166 238 331 405 457 515 593 669 664 634 589 568 530 492 463 432 403 369 346 314 283 270 241 224 200 187 172 162 154 140 131 123 113 105 97 92 87 81
6.4m pools + derived response: 19 48 87 140 193 254 315 383 454 521 555 555 548 535 514 489 465 440 416 392 369 347 328 307 287 268 252 236 220 207 193 181 173 163 152 141 132 124 116 109

## Outflow per minute from the rain's start, m³
reference: 233 253 291 339 397 456 524 597 673 749 800 795 774 734 688 639 590 543 497 455 416 382 351 322 296 272 251 232 215 199 184 171 159 148 138 128 119 111 104 97
25.6m pools + derived: 198 259 298 363 450 520 568 625 692 764 752 717 668 642 600 559 526 492 461 425 400 366 332 317 286 266 242 225 209 198 187 171 160 152 140 130 121 115 111 103
6.4m pools + derived: 193 216 248 294 340 393 448 509 574 634 661 654 641 622 596 567 539 509 481 454 426 401 379 355 332 311 293 275 257 241 225 211 201 190 177 165 155 146 137 129

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 52.6 % of the reference's storage
- 6.4m pools + derived: L1 difference 40.1 % of the reference's storage
