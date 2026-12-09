
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 8660 | 2457 | 1301 | 1.01 |
| 6.4m pools + derived | 8660 | 2671 | 1367 | 0.94 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 13 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1347 | 2227 | 4379.9 | 0.039 | 1085 |
| 6.4m pools + derived | 25600 | 5361 | 560 | 2824.1 | 1.615 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 880 | 748 |
| 2 | 235 | 286 |
| 5 | 171 | 205 |
| 10 | 147 | 187 |
| 15 | 399 | 336 |
| 20 | 720 | 627 |
| 25 | 579 | 593 |
| 30 | 440 | 453 |
| 35 | 309 | 335 |
| 40 | 208 | 244 |
| 45 | 151 | 178 |
| 50 | 111 | 129 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 2958 | -1.4 % | 10202 | -5.6 % | 5590 | +38.9 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 2520 | -16.0 % | 10737 | -0.7 % | 5419 | +34.6 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -25.4 % | -1.4 % | -5.6 % | +18.1 % | +38.9 % | 56.0 % |
| 6.4m pools + derived | -18.9 % | -16.0 % | -0.7 % | +19.2 % | +34.6 % | 38.5 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +4.7 % | -6.1 % | +5.5 % | 1990 m³ against 1768 |
| 6.4m pools + derived | -18.8 % | -0.9 % | +14.6 % | 2354 m³ against 1768 |
reference response per minute from the rain's start: 11 45 96 158 229 299 378 462 548 634 692 695 680 646 607 563 519 477 435 397 362 331 303 277 253 233 214 197 181 167 154 143 133 123 114 105 98 91 85 79
25.6m pools + derived response: 44 98 148 210 280 355 418 484 548 625 627 601 576 537 508 484 460 437 415 384 356 332 304 280 264 239 215 202 187 172 163 155 140 131 123 112 104 96 89 89
6.4m pools + derived response: 18 46 84 133 186 247 306 373 446 514 548 550 543 531 512 490 466 442 419 394 371 351 333 312 291 272 257 240 226 212 198 186 176 167 154 144 134 125 117 110

## Outflow per minute from the rain's start, m³
reference: 233 253 291 339 397 456 524 597 673 749 800 795 774 734 688 639 590 543 497 455 416 382 351 322 296 272 251 232 215 199 184 171 159 148 138 128 119 111 104 97
25.6m pools + derived: 187 235 278 335 399 469 528 593 648 720 715 685 654 611 579 552 523 498 474 440 410 384 353 327 309 282 257 242 224 208 197 187 170 160 151 138 129 119 113 111
6.4m pools + derived: 198 219 250 290 336 388 440 500 565 627 653 648 635 617 593 566 538 509 481 453 427 402 382 358 335 313 296 277 260 244 228 214 203 192 178 166 156 146 137 129

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 56.0 % of the reference's storage
- 6.4m pools + derived: L1 difference 38.5 % of the reference's storage
