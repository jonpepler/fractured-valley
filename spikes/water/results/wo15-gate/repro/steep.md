
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 11621 | 2957 | 1488 | 1.21 |
| 6.4m pools + derived | 11621 | 2861 | 1476 | 1.30 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 11 |
| 6.4m pools + derived | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 2101 | 1999 | 3739.0 | 0.037 | 1085 |
| 6.4m pools + derived | 25600 | 7954 | 528 | 2660.5 | 1.612 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 643 | 522 |
| 2 | 370 | 312 |
| 5 | 268 | 260 |
| 10 | 176 | 229 |
| 15 | 217 | 213 |
| 20 | 298 | 270 |
| 25 | 387 | 347 |
| 30 | 444 | 409 |
| 35 | 486 | 451 |
| 40 | 506 | 479 |
| 45 | 355 | 391 |
| 50 | 228 | 279 |
| 55 | 151 | 191 |
| 60 | 108 | 129 |
| 65 | 74 | 89 |
| 70 | 57 | 63 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6957 | +1.3 % | 5742 | -7.5 % | 7727 | +30.3 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 6445 | -6.2 % | 6535 | +5.3 % | 7613 | +28.4 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -18.9 % | +1.3 % | -7.5 % | +18.7 % | +30.3 % | 46.4 % |
| 6.4m pools + derived | -21.5 % | -6.2 % | +5.3 % | +15.2 % | +28.4 % | 35.2 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +3.7 % | -9.4 % | +1.0 % | 1524 m³ against 1466 |
| 6.4m pools + derived | -4.7 % | +7.5 % | +3.6 % | 1679 m³ against 1466 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 46.4 % | 31.3 % | 18.4 % |
| 6.4m pools + derived | 35.2 % | 27.8 % | 10.0 % |

## 25.6m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 25.6m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 1922 | 1167 | -39.3 % |
| 2 | 702 | 599 | -14.6 % |
| 3 | 533 | 460 | -13.6 % |
| 4 | 450 | 423 | -6.1 % |
| 5 | 3692 | 4160 | +12.7 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 2708 | 2704 | -0.2 % |
| 2 | 1011 | 1070 | +5.8 % |
| 3 | 486 | 511 | +5.3 % |
| 4 | 495 | 561 | +13.2 % |
| 5 | 2599 | 3103 | +19.4 % |

## 25.6m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 25.6m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 114 | 144 | +26.4 % |
| 2 | 204 | 243 | +19.2 % |
| 3 | 333 | 360 | +8.2 % |
| 4 | 652 | 619 | -5.1 % |
| 5 | 5996 | 5443 | -9.2 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 59 | 97 | +66.1 % |
| 2 | 114 | 167 | +45.8 % |
| 3 | 206 | 269 | +30.3 % |
| 4 | 437 | 503 | +15.1 % |
| 5 | 6483 | 6913 | +6.6 % |
reference response per minute from the rain's start: 4 14 30 50 77 104 127 148 170 195 222 248 271 293 312 331 349 364 377 389 400 410 420 428 435 442 448 454 458 463 458 440 415 390 366 343 319 295 272 250 229 209 192 175 160 147 135 124 114 105 97 90 83 77 71 65 60 55 51 47
25.6m pools + derived response: 9 24 42 74 102 112 138 164 194 223 242 265 289 313 332 352 361 370 388 401 411 421 432 444 454 462 469 473 477 482 462 429 396 371 335 305 287 256 227 211 198 183 166 148 135 124 115 108 99 95 85 78 73 68 64 60 56 53 51 48
6.4m pools + derived response: 4 11 20 31 51 78 103 123 141 163 189 213 236 259 279 297 315 331 348 363 377 390 401 411 421 430 439 446 452 458 451 436 417 397 376 353 331 311 290 269 250 231 214 198 183 171 158 145 133 123 114 106 98 91 84 78 73 68 63 59

## Outflow per minute from the rain's start, m³
reference: 281 270 265 266 274 283 291 298 307 321 339 355 369 383 395 407 420 429 437 445 451 458 464 468 473 477 481 484 487 490 483 463 437 411 386 361 336 311 287 265 243 223 204 187 171 158 145 134 123 113 105 99 91 84 78 72 66 62 57 53
25.6m pools + derived: 168 170 175 199 217 220 236 253 276 298 312 331 352 372 387 404 411 418 433 444 452 461 470 479 486 493 497 500 503 506 485 451 420 392 355 324 306 274 245 228 215 199 182 165 151 139 130 122 113 108 97 90 84 79 74 70 66 63 60 57
6.4m pools + derived: 221 213 209 207 213 227 241 249 258 270 286 302 318 334 347 360 373 385 397 409 418 428 436 444 451 458 464 470 474 479 471 454 434 412 391 367 344 322 301 279 259 240 222 206 191 179 164 151 139 129 120 111 103 96 89 82 77 72 67 63

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 46.4 % of the reference's storage
- 6.4m pools + derived: L1 difference 35.2 % of the reference's storage
