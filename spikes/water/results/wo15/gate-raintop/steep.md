
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 11621 | 2960 | 1493 | 1.21 |
| 6.4m pools + derived | 11621 | 3046 | 1548 | 1.30 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 12 |
| 6.4m pools + derived | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 9 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 2077 | 2022 | 4531.9 | 0.045 | 1085 |
| 6.4m pools + derived | 25600 | 8083 | 520 | 2672.1 | 1.646 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 644 | 532 |
| 2 | 370 | 330 |
| 5 | 267 | 283 |
| 10 | 179 | 238 |
| 15 | 218 | 209 |
| 20 | 287 | 268 |
| 25 | 385 | 353 |
| 30 | 447 | 417 |
| 35 | 482 | 460 |
| 40 | 505 | 484 |
| 45 | 358 | 386 |
| 50 | 227 | 267 |
| 55 | 153 | 179 |
| 60 | 109 | 119 |
| 65 | 75 | 81 |
| 70 | 57 | 58 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6955 | +1.2 % | 5777 | -6.9 % | 7703 | +29.9 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 6569 | -4.4 % | 6293 | +1.4 % | 7558 | +27.5 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -18.8 % | +1.2 % | -6.9 % | +18.4 % | +29.9 % | 45.9 % |
| 6.4m pools + derived | -16.5 % | -4.4 % | +1.4 % | +17.4 % | +27.5 % | 34.0 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +3.7 % | -8.5 % | +0.8 % | 1512 m³ against 1466 |
| 6.4m pools + derived | -1.7 % | +3.8 % | +2.8 % | 1629 m³ against 1466 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 45.9 % | 31.1 % | 18.1 % |
| 6.4m pools + derived | 34.0 % | 27.9 % | 8.8 % |

## 25.6m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 25.6m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 1922 | 1181 | -38.5 % |
| 2 | 702 | 609 | -13.2 % |
| 3 | 533 | 461 | -13.5 % |
| 4 | 450 | 448 | -0.6 % |
| 5 | 3692 | 4151 | +12.4 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 2708 | 2666 | -1.5 % |
| 2 | 1011 | 1058 | +4.7 % |
| 3 | 486 | 508 | +4.7 % |
| 4 | 495 | 545 | +10.1 % |
| 5 | 2599 | 2907 | +11.9 % |

## 25.6m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 25.6m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 114 | 148 | +29.7 % |
| 2 | 204 | 247 | +21.0 % |
| 3 | 333 | 372 | +11.8 % |
| 4 | 652 | 626 | -4.0 % |
| 5 | 5996 | 5457 | -9.0 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 59 | 97 | +65.1 % |
| 2 | 114 | 166 | +45.4 % |
| 3 | 206 | 268 | +30.2 % |
| 4 | 437 | 502 | +14.8 % |
| 5 | 6483 | 6652 | +2.6 % |
reference response per minute from the rain's start: 4 14 30 50 77 104 127 148 170 195 222 248 271 293 312 331 349 364 377 389 400 410 420 428 435 442 448 454 458 463 458 440 415 390 366 343 319 295 272 250 229 209 192 175 160 147 135 124 114 105 97 90 83 77 71 65 60 55 51 47
25.6m pools + derived response: 10 25 42 72 101 122 142 161 181 210 233 258 288 310 328 347 361 376 391 404 412 417 433 446 450 455 465 477 481 481 461 427 398 372 339 309 288 262 230 211 199 182 168 152 138 126 117 111 102 97 88 80 74 69 65 61 58 54 51 49
6.4m pools + derived response: 4 11 20 32 52 81 107 127 145 170 197 223 247 270 291 310 328 345 361 377 391 404 416 426 433 442 449 456 462 466 458 442 421 398 373 348 324 301 279 258 237 218 201 185 172 159 146 133 123 114 105 97 90 83 77 72 67 62 59 55

## Outflow per minute from the rain's start, m³
reference: 281 270 265 266 274 283 291 298 307 321 339 355 369 383 395 407 420 429 437 445 451 458 464 468 473 477 481 484 487 490 483 463 437 411 386 361 336 311 287 265 243 223 204 187 171 158 145 134 123 113 105 99 91 84 78 72 66 62 57 53
25.6m pools + derived: 172 173 178 198 218 231 245 252 265 287 305 325 352 369 385 400 412 424 436 447 453 458 471 480 482 485 493 504 506 505 484 450 420 392 358 327 306 279 247 227 215 199 185 168 153 141 131 124 115 109 100 91 85 79 75 71 67 63 60 57
6.4m pools + derived: 225 214 206 203 209 223 236 245 254 268 286 304 321 338 353 367 380 392 405 417 428 438 446 454 460 466 472 477 481 484 476 458 436 412 386 360 335 312 289 267 246 227 208 193 179 166 152 139 128 119 110 102 94 87 81 76 71 66 62 58

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 45.9 % of the reference's storage
- 6.4m pools + derived: L1 difference 34.0 % of the reference's storage
