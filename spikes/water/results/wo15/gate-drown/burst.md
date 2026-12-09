
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 8660 | 2464 | 1301 | 1.00 |
| 6.4m pools + derived | 8660 | 2612 | 1337 | 0.93 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 11 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 12 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1322 | 2269 | 4851.1 | 0.043 | 1085 |
| 6.4m pools + derived | 25600 | 5271 | 569 | 3458.8 | 1.945 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 880 | 743 |
| 2 | 234 | 281 |
| 5 | 170 | 200 |
| 10 | 151 | 180 |
| 15 | 405 | 333 |
| 20 | 700 | 622 |
| 25 | 580 | 592 |
| 30 | 444 | 455 |
| 35 | 305 | 335 |
| 40 | 210 | 244 |
| 45 | 152 | 180 |
| 50 | 111 | 131 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 2919 | -2.7 % | 10183 | -5.8 % | 5611 | +39.4 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 2508 | -16.4 % | 10748 | -0.6 % | 5504 | +36.7 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -25.2 % | -2.7 % | -5.8 % | +18.8 % | +39.4 % | 56.3 % |
| 6.4m pools + derived | -20.7 % | -16.4 % | -0.6 % | +19.8 % | +36.7 % | 41.2 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +3.0 % | -6.3 % | +6.2 % | 2017 m³ against 1768 |
| 6.4m pools + derived | -19.1 % | -1.3 % | +15.8 % | 2405 m³ against 1768 |
reference response per minute from the rain's start: 11 45 96 158 229 299 378 462 548 634 692 695 680 646 607 563 519 477 435 397 362 331 303 277 253 233 214 197 181 167 154 143 133 123 114 105 98 91 85 79
25.6m pools + derived response: 44 103 158 218 285 361 418 473 534 605 602 585 563 541 510 490 463 438 417 387 357 331 301 279 260 238 219 203 190 174 165 155 141 132 125 114 105 97 90 89
6.4m pools + derived response: 18 45 84 134 187 246 306 374 444 509 544 546 540 528 510 488 466 441 419 394 371 349 331 310 290 271 255 239 223 209 196 183 174 166 154 143 134 126 118 111

## Outflow per minute from the rain's start, m³
reference: 233 253 291 339 397 456 524 597 673 749 800 795 774 734 688 639 590 543 497 455 416 382 351 322 296 272 251 232 215 199 184 171 159 148 138 128 119 111 104 97
25.6m pools + derived: 187 241 287 343 405 476 529 580 634 700 691 669 642 616 580 557 527 499 476 444 411 382 351 326 305 281 261 244 227 210 198 187 171 161 152 140 130 121 114 111
6.4m pools + derived: 192 213 245 287 333 385 439 500 563 622 650 645 633 616 592 566 539 511 484 455 429 404 382 358 335 314 296 277 260 244 228 214 203 193 180 167 157 148 139 131

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 56.3 % of the reference's storage
- 6.4m pools + derived: L1 difference 41.2 % of the reference's storage
