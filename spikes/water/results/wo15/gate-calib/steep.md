
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 11621 | 2950 | 1487 | 1.17 |
| 6.4m pools + derived | 11621 | 3061 | 1552 | 1.25 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 9 |
| 6.4m pools + derived | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 9 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 2024 | 2075 | 3406.6 | 0.033 | 1027 |
| 6.4m pools + derived | 25600 | 8248 | 509 | 3007.7 | 1.890 | 956 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 640 | 532 |
| 2 | 370 | 338 |
| 5 | 268 | 282 |
| 10 | 176 | 240 |
| 15 | 201 | 212 |
| 20 | 294 | 268 |
| 25 | 388 | 353 |
| 30 | 446 | 416 |
| 35 | 485 | 461 |
| 40 | 500 | 486 |
| 45 | 361 | 386 |
| 50 | 227 | 265 |
| 55 | 154 | 178 |
| 60 | 109 | 119 |
| 65 | 77 | 83 |
| 70 | 59 | 59 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6953 | +1.2 % | 5804 | -6.5 % | 7724 | +30.3 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 6574 | -4.3 % | 6293 | +1.4 % | 7527 | +27.0 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -19.1 % | +1.2 % | -6.5 % | +18.5 % | +30.3 % | 46.1 % |
| 6.4m pools + derived | -16.0 % | -4.3 % | +1.4 % | +17.1 % | +27.0 % | 34.4 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +3.6 % | -7.8 % | +0.9 % | 1521 m³ against 1466 |
| 6.4m pools + derived | -1.7 % | +4.0 % | +2.6 % | 1621 m³ against 1466 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 46.1 % | 31.3 % | 18.1 % |
| 6.4m pools + derived | 34.4 % | 28.2 % | 9.6 % |

## 25.6m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 25.6m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 1922 | 1190 | -38.1 % |
| 2 | 702 | 624 | -11.1 % |
| 3 | 533 | 481 | -9.7 % |
| 4 | 450 | 460 | +2.2 % |
| 5 | 3692 | 4145 | +12.3 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 2708 | 2665 | -1.6 % |
| 2 | 1011 | 1058 | +4.6 % |
| 3 | 486 | 515 | +6.0 % |
| 4 | 495 | 549 | +10.8 % |
| 5 | 2599 | 2899 | +11.5 % |

## 25.6m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 25.6m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 114 | 149 | +30.5 % |
| 2 | 204 | 254 | +24.6 % |
| 3 | 333 | 382 | +15.0 % |
| 4 | 652 | 653 | +0.2 % |
| 5 | 5996 | 5462 | -8.9 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 59 | 99 | +68.9 % |
| 2 | 114 | 168 | +46.6 % |
| 3 | 206 | 270 | +31.0 % |
| 4 | 437 | 505 | +15.4 % |
| 5 | 6483 | 6643 | +2.5 % |
reference response per minute from the rain's start: 4 14 30 50 77 104 127 148 170 195 222 248 271 293 312 331 349 364 377 389 400 410 420 428 435 442 448 454 458 463 458 440 415 390 366 343 319 295 272 250 229 209 192 175 160 147 135 124 114 105 97 90 83 77 71 65 60 55 51 47
25.6m pools + derived response: 8 22 37 58 83 108 131 157 184 215 238 264 292 309 330 349 365 378 391 403 415 424 432 443 453 459 465 467 470 476 459 427 397 373 342 310 290 261 229 211 196 182 168 153 138 129 119 114 106 98 93 83 77 72 67 63 60 56 53 51
6.4m pools + derived response: 4 12 21 35 55 82 107 128 147 169 195 222 245 269 291 309 326 343 360 375 389 402 415 426 434 443 450 457 462 468 461 443 421 396 373 348 322 300 277 256 237 218 200 185 171 160 146 134 123 114 105 98 92 85 79 73 68 64 60 56

## Outflow per minute from the rain's start, m³
reference: 281 270 265 266 274 283 291 298 307 321 339 355 369 383 395 407 420 429 437 445 451 458 464 468 473 477 481 484 487 490 483 463 437 411 386 361 336 311 287 265 243 223 204 187 171 158 145 134 123 113 105 99 91 84 78 72 66 62 57 53
25.6m pools + derived: 168 168 173 184 201 217 235 249 269 294 312 334 357 371 388 404 416 427 437 446 456 464 470 478 485 489 493 493 495 500 481 450 418 393 361 328 308 278 246 227 213 199 184 168 154 143 132 126 117 109 104 94 87 81 77 72 68 65 61 59
6.4m pools + derived: 226 215 208 206 212 225 237 246 254 268 285 304 320 337 353 367 380 393 405 416 427 437 447 455 461 468 473 478 483 486 478 459 435 410 386 360 333 310 287 265 245 225 207 192 178 166 152 139 128 119 110 103 96 89 83 77 72 67 63 59

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 46.1 % of the reference's storage
- 6.4m pools + derived: L1 difference 34.4 % of the reference's storage
