
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools | 11621 | 3869 | 1935 | 1.21 |
| 25.6m pools + derived | 11621 | 2957 | 1488 | 1.21 |
| 25.6m pools + storage only | 11621 | 3760 | 1882 | 1.21 |
| 6.4m pools | 11621 | 3369 | 1687 | 1.30 |
| 6.4m pools + derived | 11621 | 2861 | 1476 | 1.30 |
| 6.4m pools + storage only | 11621 | 3358 | 1683 | 1.30 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 8 |
| 25.6m pools + derived | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 8 |
| 25.6m pools + storage only | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 8 |
| 6.4m pools | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 10 |
| 6.4m pools + derived | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 10 |
| 6.4m pools + storage only | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools | 1600 | 2798 | 1501 | 2375.4 | 0.032 | 1085 |
| 25.6m pools + derived | 1600 | 2101 | 1999 | 2604.7 | 0.026 | 1085 |
| 25.6m pools + storage only | 1600 | 2251 | 1866 | 2245.0 | 0.024 | 1085 |
| 6.4m pools | 25600 | 10769 | 390 | 2491.7 | 2.044 | 1075 |
| 6.4m pools + derived | 25600 | 7954 | 528 | 3251.8 | 1.971 | 1075 |
| 6.4m pools + storage only | 25600 | 8985 | 467 | 2588.8 | 1.772 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools | 25.6m pools + derived | 25.6m pools + storage only | 6.4m pools | 6.4m pools + derived | 6.4m pools + storage only |
|---|---|---|---|---|---|---|
| 1 | 676 | 643 | 661 | 552 | 522 | 551 |
| 2 | 442 | 370 | 419 | 372 | 312 | 370 |
| 5 | 382 | 268 | 372 | 326 | 260 | 324 |
| 10 | 231 | 176 | 233 | 246 | 229 | 246 |
| 15 | 336 | 217 | 326 | 338 | 213 | 304 |
| 20 | 426 | 298 | 410 | 405 | 270 | 382 |
| 25 | 491 | 387 | 486 | 456 | 347 | 437 |
| 30 | 511 | 444 | 508 | 486 | 409 | 476 |
| 35 | 516 | 486 | 514 | 501 | 451 | 496 |
| 40 | 520 | 506 | 517 | 509 | 479 | 505 |
| 45 | 263 | 355 | 279 | 289 | 391 | 307 |
| 50 | 134 | 228 | 142 | 168 | 279 | 183 |
| 55 | 75 | 151 | 82 | 102 | 191 | 114 |
| 60 | 45 | 108 | 46 | 65 | 129 | 73 |
| 65 | 28 | 74 | 30 | 41 | 89 | 48 |
| 70 | 15 | 57 | 21 | 27 | 63 | 33 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools | 7691 | +11.9 % | 3669 | -40.9 % | 6347 | +7.1 % | exact (ledger 0 every minute) |
| 25.6m pools + derived | 6957 | +1.3 % | 5742 | -7.5 % | 7727 | +30.3 % | exact (ledger 0 every minute) |
| 25.6m pools + storage only | 7625 | +11.0 % | 3900 | -37.2 % | 6536 | +10.3 % | exact (ledger 0 every minute) |
| 6.4m pools | 7389 | +7.5 % | 4322 | -30.4 % | 6718 | +13.3 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 6445 | -6.2 % | 6535 | +5.3 % | 7613 | +28.4 % | exact (ledger 0 every minute) |
| 6.4m pools + storage only | 7260 | +5.7 % | 4688 | -24.5 % | 6864 | +15.8 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools | +6.1 % | +11.9 % | -40.9 % | +10.8 % | +7.1 % | 42.6 % |
| 25.6m pools + derived | -18.9 % | +1.3 % | -7.5 % | +18.7 % | +30.3 % | 46.4 % |
| 25.6m pools + storage only | +3.1 % | +11.0 % | -37.2 % | +12.2 % | +10.3 % | 39.6 % |
| 6.4m pools | -7.6 % | +7.5 % | -30.4 % | +8.6 % | +13.3 % | 35.2 % |
| 6.4m pools + derived | -21.5 % | -6.2 % | +5.3 % | +15.2 % | +28.4 % | 35.2 % |
| 6.4m pools + storage only | -7.9 % | +5.7 % | -24.5 % | +10.9 % | +15.8 % | 34.3 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools | +19.9 % | -38.0 % | -17.6 % | 423 m³ against 1466 |
| 25.6m pools + derived | +3.7 % | -9.4 % | +1.0 % | 1524 m³ against 1466 |
| 25.6m pools + storage only | +18.3 % | -35.4 % | -14.0 % | 637 m³ against 1466 |
| 6.4m pools | +13.1 % | -29.0 % | -10.5 % | 843 m³ against 1466 |
| 6.4m pools + derived | -4.7 % | +7.5 % | +3.6 % | 1679 m³ against 1466 |
| 6.4m pools + storage only | +10.9 % | -22.8 % | -8.1 % | 985 m³ against 1466 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools | 42.6 % | 30.8 % | 18.9 % |
| 25.6m pools + derived | 46.4 % | 31.3 % | 18.4 % |
| 25.6m pools + storage only | 39.6 % | 29.5 % | 16.6 % |
| 6.4m pools | 35.2 % | 28.6 % | 12.3 % |
| 6.4m pools + derived | 35.2 % | 27.8 % | 10.0 % |
| 6.4m pools + storage only | 34.3 % | 28.5 % | 10.5 % |

## 25.6m pools: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 25.6m pools, m³ | error |
|---|---|---|---|
| 1 | 1922 | 351 | -81.8 % |
| 2 | 702 | 62 | -91.1 % |
| 3 | 533 | 43 | -91.9 % |
| 4 | 450 | 108 | -76.0 % |
| 5 | 3692 | 3473 | -5.9 % |

## 25.6m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 25.6m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 1922 | 1167 | -39.3 % |
| 2 | 702 | 599 | -14.6 % |
| 3 | 533 | 460 | -13.6 % |
| 4 | 450 | 423 | -6.1 % |
| 5 | 3692 | 4160 | +12.7 % |

## 25.6m pools + storage only: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 25.6m pools + storage only, m³ | error |
|---|---|---|---|
| 1 | 1922 | 504 | -73.8 % |
| 2 | 702 | 123 | -82.5 % |
| 3 | 533 | 104 | -80.6 % |
| 4 | 450 | 156 | -65.4 % |
| 5 | 3692 | 3516 | -4.8 % |

## 6.4m pools: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 6.4m pools, m³ | error |
|---|---|---|---|
| 1 | 2708 | 1507 | -44.4 % |
| 2 | 1011 | 475 | -53.0 % |
| 3 | 486 | 145 | -70.0 % |
| 4 | 495 | 279 | -43.7 % |
| 5 | 2599 | 2575 | -0.9 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 2708 | 2704 | -0.2 % |
| 2 | 1011 | 1070 | +5.8 % |
| 3 | 486 | 511 | +5.3 % |
| 4 | 495 | 561 | +13.2 % |
| 5 | 2599 | 3103 | +19.4 % |

## 6.4m pools + storage only: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 6.4m pools + storage only, m³ | error |
|---|---|---|---|
| 1 | 2708 | 1796 | -33.7 % |
| 2 | 1011 | 586 | -42.0 % |
| 3 | 486 | 216 | -55.5 % |
| 4 | 495 | 326 | -34.2 % |
| 5 | 2599 | 2564 | -1.4 % |

## 25.6m pools: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 25.6m pools, m³ | error |
|---|---|---|---|
| 1 | 114 | 8 | -92.8 % |
| 2 | 204 | 17 | -91.6 % |
| 3 | 333 | 31 | -90.7 % |
| 4 | 652 | 61 | -90.6 % |
| 5 | 5996 | 3920 | -34.6 % |

## 25.6m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 25.6m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 114 | 144 | +26.4 % |
| 2 | 204 | 243 | +19.2 % |
| 3 | 333 | 360 | +8.2 % |
| 4 | 652 | 619 | -5.1 % |
| 5 | 5996 | 5443 | -9.2 % |

## 25.6m pools + storage only: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 25.6m pools + storage only, m³ | error |
|---|---|---|---|
| 1 | 114 | 40 | -65.3 % |
| 2 | 204 | 61 | -69.9 % |
| 3 | 333 | 92 | -72.4 % |
| 4 | 652 | 175 | -73.1 % |
| 5 | 5996 | 4034 | -32.7 % |

## 6.4m pools: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 6.4m pools, m³ | error |
|---|---|---|---|
| 1 | 59 | 8 | -85.9 % |
| 2 | 114 | 14 | -87.7 % |
| 3 | 206 | 28 | -86.2 % |
| 4 | 437 | 65 | -85.0 % |
| 5 | 6483 | 4865 | -25.0 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 59 | 97 | +66.1 % |
| 2 | 114 | 167 | +45.8 % |
| 3 | 206 | 269 | +30.3 % |
| 4 | 437 | 503 | +15.1 % |
| 5 | 6483 | 6913 | +6.6 % |

## 6.4m pools + storage only: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 6.4m pools + storage only, m³ | error |
|---|---|---|---|
| 1 | 59 | 38 | -35.6 % |
| 2 | 114 | 57 | -49.8 % |
| 3 | 206 | 88 | -57.2 % |
| 4 | 437 | 168 | -61.5 % |
| 5 | 6483 | 5136 | -20.8 % |
reference response per minute from the rain's start: 4 14 30 50 77 104 127 148 170 195 222 248 271 293 312 331 349 364 377 389 400 410 420 428 435 442 448 454 458 463 458 440 415 390 366 343 319 295 272 250 229 209 192 175 160 147 135 124 114 105 97 90 83 77 71 65 60 55 51 47
25.6m pools response: 41 93 144 185 212 247 278 308 338 360 381 400 421 437 450 460 469 476 481 486 490 495 499 500 502 504 505 508 510 511 456 382 339 289 258 221 193 173 149 132 121 108 98 85 74 65 58 52 47 44 41 38 34 30 28 25 23 20 16 15
25.6m pools + derived response: 9 24 42 74 102 112 138 164 194 223 242 265 289 313 332 352 361 370 388 401 411 421 432 444 454 462 469 473 477 482 462 429 396 371 335 305 287 256 227 211 198 183 166 148 135 124 115 108 99 95 85 78 73 68 64 60 56 53 51 48
25.6m pools + storage only response: 14 60 115 164 201 229 260 293 319 342 363 386 413 429 445 452 462 468 475 482 484 486 489 492 497 499 497 502 504 505 474 403 344 305 271 232 202 180 157 136 123 112 101 88 78 68 60 54 49 44 39 38 35 31 28 25 24 23 22 20
6.4m pools response: 23 69 112 157 193 224 249 275 299 319 338 355 372 389 402 415 427 438 446 454 461 467 471 475 479 482 486 488 491 494 458 403 354 310 279 247 218 196 179 161 144 129 117 107 96 87 79 72 66 60 55 50 45 42 38 34 32 29 27 25
6.4m pools + derived response: 4 11 20 31 51 78 103 123 141 163 189 213 236 259 279 297 315 331 348 363 377 390 401 411 421 430 439 446 452 458 451 436 417 397 376 353 331 311 290 269 250 231 214 198 183 171 158 145 133 123 114 106 98 91 84 78 73 68 63 59
6.4m pools + storage only response: 10 42 86 123 159 193 222 247 271 296 316 334 351 368 383 398 411 423 433 442 450 456 463 469 474 477 481 484 488 490 468 419 373 331 297 267 240 213 194 176 158 143 130 119 109 99 90 82 75 69 64 58 54 49 45 42 38 35 33 30

## Outflow per minute from the rain's start, m³
reference: 281 270 265 266 274 283 291 298 307 321 339 355 369 383 395 407 420 429 437 445 451 458 464 468 473 477 481 484 487 490 483 463 437 411 386 361 336 311 287 265 243 223 204 187 171 158 145 134 123 113 105 99 91 84 78 72 66 62 57 53
25.6m pools: 243 273 298 322 336 356 379 395 414 426 440 452 468 481 491 498 503 506 509 511 513 514 515 515 516 516 517 518 519 520 464 388 345 294 263 225 196 176 151 134 123 109 99 86 75 65 59 52 47 45 41 39 35 31 28 25 23 20 17 15
25.6m pools + derived: 168 170 175 199 217 220 236 253 276 298 312 331 352 372 387 404 411 418 433 444 452 461 470 479 486 493 497 500 503 506 485 451 420 392 355 324 306 274 245 228 215 199 182 165 151 139 130 122 113 108 97 90 84 79 74 70 66 63 60 57
25.6m pools + storage only: 217 242 271 300 326 340 362 380 396 410 423 441 461 473 486 490 496 498 503 508 509 509 512 511 514 514 512 516 516 517 485 413 353 313 279 239 208 186 163 142 129 117 106 92 82 72 64 57 52 46 41 40 37 33 30 27 26 24 23 21
6.4m pools: 244 270 295 320 338 354 367 381 394 405 416 427 438 447 456 463 471 477 481 486 491 494 496 499 501 503 504 505 507 509 472 415 366 320 289 256 227 204 187 168 150 135 123 112 102 92 84 77 71 65 59 54 49 45 41 37 34 32 29 27
6.4m pools + derived: 221 213 209 207 213 227 241 249 258 270 286 302 318 334 347 360 373 385 397 409 418 428 436 444 451 458 464 470 474 479 471 454 434 412 391 367 344 322 301 279 259 240 222 206 191 179 164 151 139 129 120 111 103 96 89 82 77 72 67 63
6.4m pools + storage only: 232 243 269 286 304 324 340 354 367 382 394 405 416 426 437 446 455 463 469 476 481 484 488 493 496 498 500 502 504 505 482 432 384 342 307 277 249 222 201 183 165 150 136 125 114 104 95 87 80 73 68 62 58 53 48 45 41 38 35 33

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools: L1 difference 42.6 % of the reference's storage
- 25.6m pools + derived: L1 difference 46.4 % of the reference's storage
- 25.6m pools + storage only: L1 difference 39.6 % of the reference's storage
- 6.4m pools: L1 difference 35.2 % of the reference's storage
- 6.4m pools + derived: L1 difference 35.2 % of the reference's storage
- 6.4m pools + storage only: L1 difference 34.3 % of the reference's storage
