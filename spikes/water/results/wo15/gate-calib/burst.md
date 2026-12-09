
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 8660 | 2521 | 1355 | 1.03 |
| 6.4m pools + derived | 8660 | 2807 | 1447 | 0.93 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 10 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1256 | 2389 | 4287.9 | 0.036 | 989 |
| 6.4m pools + derived | 25600 | 5328 | 563 | 2972.4 | 1.689 | 955 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 878 | 766 |
| 2 | 239 | 302 |
| 5 | 177 | 218 |
| 10 | 160 | 199 |
| 15 | 383 | 347 |
| 20 | 697 | 643 |
| 25 | 589 | 612 |
| 30 | 435 | 461 |
| 35 | 324 | 332 |
| 40 | 220 | 235 |
| 45 | 154 | 167 |
| 50 | 111 | 119 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 2840 | -5.3 % | 10338 | -4.4 % | 5493 | +36.5 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 2569 | -14.3 % | 10773 | -0.4 % | 5153 | +28.0 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -23.4 % | -5.3 % | -4.4 % | +17.3 % | +36.5 % | 53.2 % |
| 6.4m pools + derived | -14.8 % | -14.3 % | -0.4 % | +16.0 % | +28.0 % | 32.0 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | -0.9 % | -4.4 % | +5.2 % | 1979 m³ against 1768 |
| 6.4m pools + derived | -16.7 % | +0.2 % | +10.7 % | 2197 m³ against 1768 |
reference response per minute from the rain's start: 11 45 96 158 229 299 378 462 548 634 692 695 680 646 607 563 519 477 435 397 362 331 303 277 253 233 214 197 181 167 154 143 133 123 114 105 98 91 85 79
25.6m pools + derived response: 38 96 150 214 259 321 394 457 528 602 603 587 570 550 519 488 445 425 404 379 345 333 338 306 281 266 236 218 201 186 172 164 150 137 129 118 108 101 96 91
6.4m pools + derived response: 18 45 83 135 193 251 313 383 457 531 570 573 567 554 534 510 487 458 431 404 380 358 337 313 291 271 253 238 220 205 191 178 167 156 145 134 125 117 109 102

## Outflow per minute from the rain's start, m³
reference: 233 253 291 339 397 456 524 597 673 749 800 795 774 734 688 639 590 543 497 455 416 382 351 322 296 272 251 232 215 199 184 171 159 148 138 128 119 111 104 97
25.6m pools + derived: 191 243 288 343 383 438 505 565 635 697 692 671 651 626 589 555 509 486 462 435 398 384 387 352 324 307 276 256 237 220 204 194 179 164 154 142 132 123 117 111
6.4m pools + derived: 208 228 256 298 347 395 448 509 575 643 674 670 657 638 612 583 555 523 491 461 433 407 383 356 332 309 289 271 252 235 219 205 192 179 167 155 145 135 126 119

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 53.2 % of the reference's storage
- 6.4m pools + derived: L1 difference 32.0 % of the reference's storage
