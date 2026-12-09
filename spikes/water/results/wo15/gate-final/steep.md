
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 11621 | 2950 | 1487 | 1.17 |
| 6.4m pools + derived | 11621 | 3122 | 1579 | 1.25 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 10 |
| 6.4m pools + derived | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 2021 | 2078 | 3518.6 | 0.034 | 1027 |
| 6.4m pools + derived | 25600 | 8262 | 508 | 2935.6 | 1.848 | 956 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 640 | 538 |
| 2 | 370 | 338 |
| 5 | 268 | 295 |
| 10 | 176 | 238 |
| 15 | 201 | 206 |
| 20 | 294 | 268 |
| 25 | 388 | 356 |
| 30 | 446 | 419 |
| 35 | 485 | 463 |
| 40 | 500 | 486 |
| 45 | 357 | 386 |
| 50 | 227 | 263 |
| 55 | 154 | 174 |
| 60 | 109 | 116 |
| 65 | 77 | 79 |
| 70 | 59 | 57 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6967 | +1.4 % | 5794 | -6.7 % | 7720 | +30.2 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 6603 | -3.9 % | 6234 | +0.4 % | 7517 | +26.8 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -19.1 % | +1.4 % | -6.7 % | +18.5 % | +30.2 % | 46.1 % |
| 6.4m pools + derived | -14.4 % | -3.9 % | +0.4 % | +18.0 % | +26.8 % | 34.3 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +3.8 % | -8.0 % | +0.9 % | 1517 m³ against 1466 |
| 6.4m pools + derived | -0.8 % | +3.0 % | +2.1 % | 1589 m³ against 1466 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 46.1 % | 31.3 % | 18.0 % |
| 6.4m pools + derived | 34.3 % | 27.9 % | 9.1 % |

## 25.6m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 25.6m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 1922 | 1184 | -38.4 % |
| 2 | 702 | 621 | -11.6 % |
| 3 | 533 | 484 | -9.2 % |
| 4 | 450 | 453 | +0.5 % |
| 5 | 3692 | 4145 | +12.3 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 2708 | 2646 | -2.3 % |
| 2 | 1011 | 1049 | +3.8 % |
| 3 | 486 | 509 | +4.8 % |
| 4 | 495 | 543 | +9.7 % |
| 5 | 2599 | 2850 | +9.7 % |

## 25.6m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 25.6m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 114 | 152 | +33.0 % |
| 2 | 204 | 256 | +25.3 % |
| 3 | 333 | 383 | +15.3 % |
| 4 | 652 | 653 | +0.1 % |
| 5 | 5996 | 5443 | -9.2 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 59 | 100 | +70.5 % |
| 2 | 114 | 169 | +47.9 % |
| 3 | 206 | 272 | +31.9 % |
| 4 | 437 | 507 | +15.9 % |
| 5 | 6483 | 6550 | +1.0 % |
reference response per minute from the rain's start: 4 14 30 50 77 104 127 148 170 195 222 248 271 293 312 331 349 364 377 389 400 410 420 428 435 442 448 454 458 463 458 440 415 390 366 343 319 295 272 250 229 209 192 175 160 147 135 124 114 105 97 90 83 77 71 65 60 55 51 47
25.6m pools + derived response: 8 22 37 58 83 108 131 157 184 215 238 264 291 310 330 350 365 378 390 403 415 423 432 442 453 461 466 473 477 477 454 421 395 373 338 307 289 261 231 211 198 183 169 153 138 129 119 114 106 98 94 84 77 72 68 64 60 57 53 51
6.4m pools + derived response: 4 11 19 34 54 82 108 127 149 174 201 228 252 275 296 313 332 349 366 381 395 408 419 429 438 444 452 459 464 468 462 445 423 399 374 348 322 300 277 254 234 214 197 183 168 156 142 130 120 111 102 94 87 81 75 70 66 62 57 54

## Outflow per minute from the rain's start, m³
reference: 281 270 265 266 274 283 291 298 307 321 339 355 369 383 395 407 420 429 437 445 451 458 464 468 473 477 481 484 487 490 483 463 437 411 386 361 336 311 287 265 243 223 204 187 171 158 145 134 123 113 105 99 91 84 78 72 66 62 57 53
25.6m pools + derived: 168 168 173 184 201 217 234 250 269 294 312 334 357 371 388 404 416 427 437 446 456 464 470 477 485 491 494 500 502 500 477 444 416 393 357 325 307 279 247 227 215 199 185 168 154 143 132 126 118 109 105 94 87 82 77 73 69 65 62 59
6.4m pools + derived: 224 211 205 202 206 220 233 242 253 268 286 305 323 340 356 368 382 395 408 419 430 440 449 457 463 468 474 479 483 486 478 460 437 412 386 359 333 310 287 263 242 222 205 190 174 162 148 136 126 116 107 99 91 85 79 74 69 65 61 57

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 46.1 % of the reference's storage
- 6.4m pools + derived: L1 difference 34.3 % of the reference's storage
