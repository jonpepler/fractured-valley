
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 11621 | 2982 | 1500 | 1.21 |
| 6.4m pools + derived | 11621 | 2956 | 1512 | 1.30 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 9 |
| 6.4m pools + derived | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 12 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 2176 | 1930 | 3105.7 | 0.032 | 1085 |
| 6.4m pools + derived | 25600 | 7979 | 526 | 4745.3 | 2.885 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 643 | 528 |
| 2 | 371 | 319 |
| 5 | 270 | 273 |
| 10 | 184 | 232 |
| 15 | 213 | 214 |
| 20 | 334 | 277 |
| 25 | 395 | 357 |
| 30 | 450 | 420 |
| 35 | 480 | 461 |
| 40 | 517 | 485 |
| 45 | 340 | 385 |
| 50 | 220 | 266 |
| 55 | 145 | 181 |
| 60 | 96 | 121 |
| 65 | 67 | 82 |
| 70 | 51 | 59 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 7088 | +3.2 % | 5488 | -11.6 % | 7557 | +27.5 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 6593 | -4.0 % | 6308 | +1.6 % | 7538 | +27.2 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -18.2 % | +3.2 % | -11.6 % | +16.3 % | +27.5 % | 43.9 % |
| 6.4m pools + derived | -18.9 % | -4.0 % | +1.6 % | +15.5 % | +27.2 % | 34.1 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +6.0 % | -13.7 % | -1.5 % | 1378 m³ against 1466 |
| 6.4m pools + derived | -1.8 % | +3.7 % | +2.4 % | 1607 m³ against 1466 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 43.9 % | 30.9 % | 17.5 % |
| 6.4m pools + derived | 34.1 % | 27.9 % | 9.1 % |

## 25.6m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 25.6m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 1922 | 974 | -49.4 % |
| 2 | 702 | 499 | -29.0 % |
| 3 | 533 | 381 | -28.5 % |
| 4 | 450 | 388 | -13.8 % |
| 5 | 3692 | 4172 | +13.0 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 2708 | 2580 | -4.7 % |
| 2 | 1011 | 1038 | +2.6 % |
| 3 | 486 | 497 | +2.4 % |
| 4 | 495 | 545 | +10.1 % |
| 5 | 2599 | 2998 | +15.3 % |

## 25.6m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 25.6m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 114 | 114 | +0.3 % |
| 2 | 204 | 202 | -0.9 % |
| 3 | 333 | 317 | -4.8 % |
| 4 | 652 | 517 | -20.8 % |
| 5 | 5996 | 5263 | -12.2 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 59 | 94 | +60.3 % |
| 2 | 114 | 162 | +41.9 % |
| 3 | 206 | 262 | +27.2 % |
| 4 | 437 | 489 | +11.7 % |
| 5 | 6483 | 6651 | +2.6 % |
reference response per minute from the rain's start: 4 14 30 50 77 104 127 148 170 195 222 248 271 293 312 331 349 364 377 389 400 410 420 428 435 442 448 454 458 463 458 440 415 390 366 343 319 295 272 250 229 209 192 175 160 147 135 124 114 105 97 90 83 77 71 65 60 55 51 47
25.6m pools + derived response: 10 32 53 75 96 117 150 182 230 259 283 303 313 331 341 355 373 408 399 409 420 439 447 447 449 458 475 483 484 493 469 428 389 355 320 290 273 240 213 203 185 175 156 141 129 117 109 99 94 84 76 70 65 60 56 53 51 47 44 42
6.4m pools + derived response: 5 11 21 33 55 83 108 128 150 176 202 227 250 273 292 311 328 346 362 378 391 403 414 424 433 441 447 453 459 465 457 439 418 395 371 347 322 299 277 255 235 218 201 186 173 159 146 134 124 115 107 98 91 84 78 73 68 63 59 55

## Outflow per minute from the rain's start, m³
reference: 281 270 265 266 274 283 291 298 307 321 339 355 369 383 395 407 420 429 437 445 451 458 464 468 473 477 481 484 487 490 483 463 437 411 386 361 336 311 287 265 243 223 204 187 171 158 145 134 123 113 105 99 91 84 78 72 66 62 57 53
25.6m pools + derived: 177 183 191 203 213 227 249 270 311 334 352 368 374 389 395 406 422 455 442 450 461 477 484 481 480 488 504 510 510 517 492 451 412 376 340 310 292 258 231 220 201 191 173 158 145 132 124 113 107 96 88 82 76 71 67 63 60 56 53 51
6.4m pools + derived: 222 213 208 206 214 228 241 250 262 277 294 312 327 344 357 371 383 397 409 420 430 439 447 454 461 468 472 477 481 485 476 457 434 410 385 360 335 310 288 266 245 227 210 194 181 167 153 141 130 121 112 103 96 89 82 77 72 67 63 59

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 43.9 % of the reference's storage
- 6.4m pools + derived: L1 difference 34.1 % of the reference's storage
