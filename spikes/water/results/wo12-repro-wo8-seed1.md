# WO12: WO8's seed 1 storm reproduced on the generator as at a8fdb45 (water at 6dbf73d), before any WO12 change

`valley --derived --no-6m --reference results/valley-reference.txt --dry-reference results/valley-reference-seed1-dry.txt`

## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools | 60836 | 20625 | 10324 | 4.98 |
| 25.6m pools + derived | 60836 | 19387 | 9733 | 5.00 |
| 25.6m pools + storage only | 60836 | 20170 | 10117 | 4.98 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools | 18495 | 17953 | 542 | 111 | 0 | 181 | 1552 | 19 |
| 25.6m pools + derived | 18495 | 17953 | 542 | 111 | 0 | 368 | 1552 | 27 |
| 25.6m pools + storage only | 18495 | 17953 | 542 | 111 | 0 | 348 | 1552 | 24 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools | 1600 | 2253 | 1864 | 1664.4 | 0.018 | 829 |
| 25.6m pools + derived | 1600 | 2166 | 1939 | 1992.8 | 0.021 | 829 |
| 25.6m pools + storage only | 1600 | 2156 | 1948 | 1754.4 | 0.018 | 829 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools | 25.6m pools + derived | 25.6m pools + storage only |
|---|---|---|---|
| 1 | 4948 | 4770 | 4864 |
| 2 | 3248 | 3015 | 3111 |
| 5 | 1807 | 1668 | 1777 |
| 10 | 917 | 919 | 934 |
| 15 | 756 | 701 | 734 |
| 20 | 720 | 603 | 679 |
| 25 | 697 | 559 | 675 |
| 30 | 666 | 557 | 638 |
| 35 | 631 | 552 | 620 |
| 40 | 632 | 544 | 606 |
| 45 | 428 | 452 | 451 |
| 50 | 309 | 374 | 343 |
| 55 | 237 | 292 | 260 |
| 60 | 206 | 243 | 216 |
| 65 | 171 | 200 | 177 |
| 70 | 142 | 169 | 151 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools | 9764 | +18.5 % | 8311 | -16.9 % | 26642 | -17.3 % | exact (ledger 0 every minute) |
| 25.6m pools + derived | 8272 | +0.4 % | 9408 | -6.0 % | 29600 | -8.2 % | exact (ledger 0 every minute) |
| 25.6m pools + storage only | 9432 | +14.4 % | 8897 | -11.1 % | 27197 | -15.6 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools | +21.2 % | +18.5 % | -16.9 % | -6.1 % | -17.3 % | 22.7 % |
| 25.6m pools + derived | +13.9 % | +0.4 % | -6.0 % | -0.8 % | -8.2 % | 15.2 % |
| 25.6m pools + storage only | +18.5 % | +14.4 % | -11.1 % | -5.8 % | -15.6 % | 21.5 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools | +35.9 % | -26.2 % | -4.0 % | 4246 m³ against 5544 |
| 25.6m pools + derived | +3.9 % | -1.5 % | -0.2 % | 5465 m³ against 5544 |
| 25.6m pools + storage only | +26.9 % | -15.2 % | -3.1 % | 4541 m³ against 5544 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools | 22.7 % | 15.7 % | 7.5 % |
| 25.6m pools + derived | 15.2 % | 10.4 % | 5.0 % |
| 25.6m pools + storage only | 21.5 % | 14.9 % | 7.0 % |
reference response per minute from the rain's start: 2 8 15 26 36 47 61 75 87 98 109 118 131 145 162 180 196 211 222 235 244 254 263 273 280 288 294 302 308 314 313 302 292 280 269 256 244 231 221 208 198 187 177 167 159 151 144 138 131 126 119 115 109 107 101 98 94 91 88 85
25.6m pools response: 12 26 43 67 92 115 147 171 179 204 224 248 278 291 299 298 314 326 323 328 333 339 344 351 356 368 378 388 397 407 351 294 258 245 227 207 193 170 156 141 132 121 114 105 97 90 89 85 79 77 74 73 68 65 61 59 55 53 50 48
25.6m pools + derived response: 3 6 20 30 41 49 58 56 84 95 107 121 135 152 168 189 206 215 225 241 254 266 278 288 297 290 298 314 326 328 320 305 297 282 268 256 263 250 234 219 205 191 180 168 156 146 139 128 120 117 111 106 101 94 89 83 79 75 73 71
25.6m pools + storage only response: 3 14 27 43 60 81 99 118 124 153 177 210 238 256 272 285 287 293 295 300 309 320 327 336 343 349 356 359 368 376 364 329 291 268 251 247 228 209 191 174 160 149 137 128 117 110 104 105 94 88 85 78 73 70 67 64 59 60 57 55

## Outflow per minute from the rain's start, m³
reference: 775 723 691 650 626 606 591 583 565 561 546 545 533 539 536 546 544 551 548 552 551 552 552 551 551 550 550 548 549 546 540 521 506 488 471 453 436 418 403 386 371 356 342 329 316 305 294 284 274 266 256 248 240 234 227 220 214 208 203 197
25.6m pools: 885 822 803 765 756 735 735 730 722 720 710 714 715 713 697 686 681 681 671 666 656 650 643 636 631 631 633 633 633 632 569 510 472 451 428 401 379 351 329 309 293 277 264 251 237 229 228 220 211 206 199 193 185 178 171 165 159 153 148 142
25.6m pools + derived: 856 807 777 739 701 673 642 626 619 603 587 577 568 564 559 561 562 561 560 557 557 556 556 553 552 536 534 539 542 544 526 507 495 473 452 434 434 414 394 374 356 339 323 307 292 278 269 261 249 243 235 227 218 208 200 192 185 178 173 169
25.6m pools + storage only: 888 838 804 762 734 717 693 687 672 679 670 685 683 683 675 672 656 645 637 638 637 631 629 623 620 614 611 606 605 606 583 542 506 475 451 442 415 391 366 343 324 306 290 275 260 248 237 235 226 216 209 200 192 185 177 172 163 161 156 151

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools: L1 difference 22.7 % of the reference's storage
- 25.6m pools + derived: L1 difference 15.2 % of the reference's storage
- 25.6m pools + storage only: L1 difference 21.5 % of the reference's storage
