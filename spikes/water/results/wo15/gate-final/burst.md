
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 8660 | 2470 | 1305 | 1.01 |
| 6.4m pools + derived | 8660 | 2737 | 1398 | 0.94 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 8 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1269 | 2364 | 2921.8 | 0.025 | 989 |
| 6.4m pools + derived | 25600 | 5140 | 584 | 3249.4 | 1.782 | 955 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 878 | 754 |
| 2 | 239 | 290 |
| 5 | 173 | 212 |
| 10 | 151 | 195 |
| 15 | 380 | 340 |
| 20 | 699 | 631 |
| 25 | 579 | 600 |
| 30 | 432 | 456 |
| 35 | 318 | 335 |
| 40 | 215 | 241 |
| 45 | 155 | 172 |
| 50 | 113 | 123 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 2818 | -6.0 % | 10258 | -5.1 % | 5672 | +40.9 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 2541 | -15.2 % | 10745 | -0.6 % | 5307 | +31.8 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -25.0 % | -6.0 % | -5.1 % | +20.5 % | +40.9 % | 57.5 % |
| 6.4m pools + derived | -16.9 % | -15.2 % | -0.6 % | +18.0 % | +31.8 % | 35.7 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | -1.3 % | -5.6 % | +8.0 % | 2089 m³ against 1768 |
| 6.4m pools + derived | -17.7 % | -0.2 % | +12.3 % | 2263 m³ against 1768 |
reference response per minute from the rain's start: 11 45 96 158 229 299 378 462 548 634 692 695 680 646 607 563 519 477 435 397 362 331 303 277 253 233 214 197 181 167 154 143 133 123 114 105 98 91 85 79
25.6m pools + derived response: 37 98 156 214 261 308 391 456 531 604 609 589 561 531 507 484 451 430 406 376 360 342 313 287 274 249 226 209 193 180 165 162 147 134 128 121 112 103 94 91
6.4m pools + derived response: 17 45 84 133 189 250 311 378 451 521 556 559 552 540 521 498 476 450 426 400 377 357 338 314 293 273 257 241 226 211 196 183 175 163 150 140 130 121 114 106

## Outflow per minute from the rain's start, m³
reference: 233 253 291 339 397 456 524 597 673 749 800 795 774 734 688 639 590 543 497 455 416 382 351 322 296 272 251 232 215 199 184 171 159 148 138 128 119 111 104 97
25.6m pools + derived: 183 236 286 339 380 423 501 564 632 699 699 674 641 607 579 552 515 491 464 432 415 394 362 334 318 292 269 249 230 215 198 193 177 162 155 146 136 127 118 113
6.4m pools + derived: 203 223 252 293 340 392 445 504 569 631 659 654 641 623 600 572 545 515 486 456 430 406 384 358 335 312 294 275 258 241 224 210 200 186 172 161 150 140 132 123

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 57.5 % of the reference's storage
- 6.4m pools + derived: L1 difference 35.7 % of the reference's storage
