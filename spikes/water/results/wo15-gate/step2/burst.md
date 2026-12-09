
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 6.4m pools + derived | 8660 | 2540 | 1307 | 0.95 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 9 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 6.4m pools + derived | 25600 | 5262 | 570 | 2971.4 | 1.668 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 6.4m pools + derived |
|---|---|
| 1 | 736 |
| 2 | 276 |
| 5 | 192 |
| 10 | 174 |
| 15 | 329 |
| 20 | 604 |
| 25 | 561 |
| 30 | 443 |
| 35 | 342 |
| 40 | 256 |
| 45 | 194 |
| 50 | 143 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 6.4m pools + derived | 2444 | -18.5 % | 10686 | -1.2 % | 5723 | +42.2 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 6.4m pools + derived | -22.9 % | -18.5 % | -1.2 % | +23.5 % | +42.2 % | 46.1 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 6.4m pools + derived | -22.0 % | -2.6 % | +20.6 % | 2598 m³ against 1768 |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 3447 | 3322 | -3.6 % |
| 2 | 1598 | 1631 | +2.1 % |
| 3 | 1119 | 1139 | +1.8 % |
| 4 | 966 | 979 | +1.3 % |
| 5 | 5213 | 4639 | -11.0 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 204 | 286 | +40.6 % |
| 2 | 372 | 466 | +25.2 % |
| 3 | 615 | 700 | +13.8 % |
| 4 | 1123 | 1184 | +5.4 % |
| 5 | 10030 | 9074 | -9.5 % |
reference response per minute from the rain's start: 11 45 96 158 229 299 378 462 548 634 692 695 680 646 607 563 519 477 435 397 362 331 303 277 253 233 214 197 181 167 154 143 133 123 114 105 98 91 85 79
6.4m pools + derived response: 18 45 83 132 183 238 296 360 426 490 518 515 506 492 476 458 439 418 399 379 361 343 325 309 295 278 263 248 235 220 210 198 186 175 167 157 149 139 130 123

## Outflow per minute from the rain's start, m³
reference: 233 253 291 339 397 456 524 597 673 749 800 795 774 734 688 639 590 543 497 455 416 382 351 322 296 272 251 232 215 199 184 171 159 148 138 128 119 111 104 97
6.4m pools + derived: 187 209 241 283 329 378 429 486 547 604 625 617 602 583 561 538 515 490 467 443 421 399 379 359 342 322 305 288 273 256 244 230 216 204 194 183 173 162 152 143

## Storage per 25.6 m block at the end, against the reference
- 6.4m pools + derived: L1 difference 46.1 % of the reference's storage
