
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 8660 | 2459 | 1298 | 1.00 |
| 6.4m pools + derived | 8660 | 2540 | 1307 | 0.95 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 11 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 8 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1331 | 2254 | 3079.9 | 0.027 | 1085 |
| 6.4m pools + derived | 25600 | 5262 | 570 | 1909.8 | 1.072 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 880 | 736 |
| 2 | 235 | 276 |
| 5 | 171 | 192 |
| 10 | 150 | 174 |
| 15 | 402 | 329 |
| 20 | 703 | 604 |
| 25 | 603 | 561 |
| 30 | 444 | 443 |
| 35 | 308 | 342 |
| 40 | 207 | 256 |
| 45 | 149 | 194 |
| 50 | 112 | 143 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 2888 | -3.7 % | 10247 | -5.2 % | 5589 | +38.9 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 2444 | -18.5 % | 10686 | -1.2 % | 5723 | +42.2 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -25.3 % | -3.7 % | -5.2 % | +18.1 % | +38.9 % | 55.9 % |
| 6.4m pools + derived | -22.9 % | -18.5 % | -1.2 % | +23.5 % | +42.2 % | 46.1 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +1.7 % | -5.7 % | +5.6 % | 1993 m³ against 1768 |
| 6.4m pools + derived | -22.0 % | -2.6 % | +20.6 % | 2598 m³ against 1768 |
reference response per minute from the rain's start: 11 45 96 158 229 299 378 462 548 634 692 695 680 646 607 563 519 477 435 397 362 331 303 277 253 233 214 197 181 167 154 143 133 123 114 105 98 91 85 79
25.6m pools + derived response: 44 105 157 215 283 353 403 458 538 609 612 589 562 562 532 501 475 443 421 388 356 330 301 277 262 238 218 201 185 170 163 152 139 130 122 111 103 98 91 90
6.4m pools + derived response: 18 45 83 132 183 238 296 360 426 490 518 515 506 492 476 458 439 418 399 379 361 343 325 309 295 278 263 248 235 220 210 198 186 175 167 157 149 139 130 123

## Outflow per minute from the rain's start, m³
reference: 233 253 291 339 397 456 524 597 673 749 800 795 774 734 688 639 590 543 497 455 416 382 351 322 296 272 251 232 215 199 184 171 159 148 138 128 119 111 104 97
25.6m pools + derived: 188 241 288 339 402 468 515 565 637 703 701 674 641 636 603 568 540 504 479 444 410 382 350 324 308 281 260 241 223 207 197 184 169 159 149 137 127 121 115 112
6.4m pools + derived: 187 209 241 283 329 378 429 486 547 604 625 617 602 583 561 538 515 490 467 443 421 399 379 359 342 322 305 288 273 256 244 230 216 204 194 183 173 162 152 143

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 55.9 % of the reference's storage
- 6.4m pools + derived: L1 difference 46.1 % of the reference's storage
