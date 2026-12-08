
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools | 11621 | 3865 | 1932 | 1.18 |
| 25.6m pools + derived | 11621 | 2894 | 1457 | 1.17 |
| 25.6m pools + storage only | 11621 | 3513 | 1759 | 1.17 |
| 6.4m pools | 11621 | 3362 | 1684 | 1.25 |
| 6.4m pools + derived | 11621 | 2869 | 1478 | 1.25 |
| 6.4m pools + storage only | 11621 | 3332 | 1671 | 1.25 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 10 |
| 25.6m pools + derived | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 12 |
| 25.6m pools + storage only | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 11 |
| 6.4m pools | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 10 |
| 6.4m pools + derived | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 10 |
| 6.4m pools + storage only | 2093 | 2093 | 0 | 0 | 0 | 0 | 1506 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools | 1600 | 2797 | 1502 | 3403.6 | 0.045 | 829 |
| 25.6m pools + derived | 1600 | 1973 | 2129 | 3517.7 | 0.033 | 829 |
| 25.6m pools + storage only | 1600 | 2127 | 1975 | 3107.4 | 0.031 | 829 |
| 6.4m pools | 25600 | 10721 | 392 | 2202.3 | 1.799 | 819 |
| 6.4m pools + derived | 25600 | 8170 | 514 | 2743.5 | 1.708 | 819 |
| 6.4m pools + storage only | 25600 | 8932 | 470 | 2364.6 | 1.609 | 819 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools | 25.6m pools + derived | 25.6m pools + storage only | 6.4m pools | 6.4m pools + derived | 6.4m pools + storage only |
|---|---|---|---|---|---|---|
| 1 | 676 | 646 | 648 | 553 | 522 | 550 |
| 2 | 432 | 352 | 357 | 371 | 313 | 367 |
| 5 | 383 | 267 | 356 | 324 | 261 | 321 |
| 10 | 234 | 175 | 215 | 246 | 229 | 245 |
| 15 | 323 | 194 | 290 | 339 | 213 | 287 |
| 20 | 421 | 268 | 391 | 405 | 269 | 371 |
| 25 | 496 | 372 | 478 | 455 | 345 | 431 |
| 30 | 514 | 451 | 508 | 486 | 408 | 473 |
| 35 | 517 | 491 | 512 | 500 | 451 | 494 |
| 40 | 520 | 507 | 516 | 509 | 479 | 504 |
| 45 | 273 | 361 | 283 | 293 | 390 | 316 |
| 50 | 123 | 233 | 157 | 167 | 280 | 191 |
| 55 | 48 | 154 | 83 | 103 | 191 | 120 |
| 60 | 21 | 106 | 46 | 64 | 129 | 77 |
| 65 | 11 | 71 | 29 | 41 | 89 | 52 |
| 70 | 5 | 53 | 17 | 27 | 63 | 35 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools | 7720 | +12.4 % | 3279 | -47.2 % | 6873 | +15.9 % | exact (ledger 0 every minute) |
| 25.6m pools + derived | 6992 | +1.8 % | 5773 | -7.0 % | 7917 | +33.6 % | exact (ledger 0 every minute) |
| 25.6m pools + storage only | 7625 | +11.0 % | 4029 | -35.1 % | 6963 | +17.5 % | exact (ledger 0 every minute) |
| 6.4m pools | 7378 | +7.4 % | 4348 | -30.0 % | 6717 | +13.3 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 6437 | -6.3 % | 6546 | +5.5 % | 7617 | +28.5 % | exact (ledger 0 every minute) |
| 6.4m pools + storage only | 7233 | +5.3 % | 4856 | -21.8 % | 6915 | +16.6 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools | +6.0 % | +12.4 % | -47.2 % | +19.6 % | +15.9 % | 48.1 % |
| 25.6m pools + derived | -20.6 % | +1.8 % | -7.0 % | +20.9 % | +33.6 % | 49.2 % |
| 25.6m pools + storage only | -3.6 % | +11.0 % | -35.1 % | +15.2 % | +17.5 % | 42.9 % |
| 6.4m pools | -7.8 % | +7.4 % | -30.0 % | +8.5 % | +13.3 % | 35.2 % |
| 6.4m pools + derived | -21.3 % | -6.3 % | +5.5 % | +15.4 % | +28.5 % | 35.8 % |
| 6.4m pools + storage only | -8.6 % | +5.3 % | -21.8 % | +11.4 % | +16.6 % | 33.9 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools | +23.8 % | -43.9 % | -19.2 % | 327 m³ against 1466 |
| 25.6m pools + derived | +5.7 % | -6.6 % | -1.5 % | 1379 m³ against 1466 |
| 25.6m pools + storage only | +19.3 % | -32.6 % | -14.5 % | 607 m³ against 1466 |
| 6.4m pools | +12.8 % | -28.6 % | -10.5 % | 842 m³ against 1466 |
| 6.4m pools + derived | -4.8 % | +7.7 % | +3.6 % | 1682 m³ against 1466 |
| 6.4m pools + storage only | +10.3 % | -20.0 % | -7.3 % | 1033 m³ against 1466 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools | 48.1 % | 39.9 % | 20.6 % |
| 25.6m pools + derived | 49.2 % | 37.0 % | 16.3 % |
| 25.6m pools + storage only | 42.9 % | 36.0 % | 17.2 % |
| 6.4m pools | 35.2 % | 28.6 % | 12.3 % |
| 6.4m pools + derived | 35.8 % | 27.8 % | 10.5 % |
| 6.4m pools + storage only | 33.9 % | 28.5 % | 9.8 % |

## 25.6m pools: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 25.6m pools, m³ | error |
|---|---|---|---|
| 1 | 1922 | 356 | -81.5 % |
| 2 | 702 | 64 | -90.9 % |
| 3 | 533 | 44 | -91.8 % |
| 4 | 450 | 92 | -79.6 % |
| 5 | 3692 | 3042 | -17.6 % |

## 25.6m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 25.6m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 1922 | 1191 | -38.1 % |
| 2 | 702 | 614 | -12.5 % |
| 3 | 533 | 487 | -8.5 % |
| 4 | 450 | 453 | +0.6 % |
| 5 | 3692 | 4080 | +10.5 % |

## 25.6m pools + storage only: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 25.6m pools + storage only, m³ | error |
|---|---|---|---|
| 1 | 1922 | 562 | -70.8 % |
| 2 | 702 | 176 | -74.9 % |
| 3 | 533 | 164 | -69.3 % |
| 4 | 450 | 197 | -56.2 % |
| 5 | 3692 | 3439 | -6.8 % |

## 6.4m pools: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 6.4m pools, m³ | error |
|---|---|---|---|
| 1 | 2708 | 1510 | -44.2 % |
| 2 | 1011 | 476 | -52.9 % |
| 3 | 486 | 143 | -70.5 % |
| 4 | 495 | 277 | -44.1 % |
| 5 | 2599 | 2600 | +0.0 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 2708 | 2707 | -0.0 % |
| 2 | 1011 | 1071 | +6.0 % |
| 3 | 486 | 515 | +6.0 % |
| 4 | 495 | 563 | +13.6 % |
| 5 | 2599 | 3108 | +19.6 % |

## 6.4m pools + storage only: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 6.4m pools + storage only, m³ | error |
|---|---|---|---|
| 1 | 2708 | 1846 | -31.8 % |
| 2 | 1011 | 631 | -37.6 % |
| 3 | 486 | 264 | -45.6 % |
| 4 | 495 | 374 | -24.4 % |
| 5 | 2599 | 2584 | -0.6 % |

## 25.6m pools: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 25.6m pools, m³ | error |
|---|---|---|---|
| 1 | 114 | 9 | -92.5 % |
| 2 | 204 | 19 | -90.8 % |
| 3 | 333 | 33 | -90.2 % |
| 4 | 652 | 62 | -90.6 % |
| 5 | 5996 | 3475 | -42.0 % |

## 25.6m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 25.6m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 114 | 144 | +26.5 % |
| 2 | 204 | 250 | +22.7 % |
| 3 | 333 | 370 | +11.4 % |
| 4 | 652 | 635 | -2.6 % |
| 5 | 5996 | 5424 | -9.5 % |

## 25.6m pools + storage only: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 25.6m pools + storage only, m³ | error |
|---|---|---|---|
| 1 | 114 | 70 | -38.9 % |
| 2 | 204 | 101 | -50.6 % |
| 3 | 333 | 141 | -57.5 % |
| 4 | 652 | 235 | -63.9 % |
| 5 | 5996 | 3991 | -33.4 % |

## 6.4m pools: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 6.4m pools, m³ | error |
|---|---|---|---|
| 1 | 59 | 8 | -86.8 % |
| 2 | 114 | 13 | -88.5 % |
| 3 | 206 | 27 | -86.8 % |
| 4 | 437 | 63 | -85.5 % |
| 5 | 6483 | 4895 | -24.5 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 59 | 99 | +69.4 % |
| 2 | 114 | 169 | +47.8 % |
| 3 | 206 | 272 | +31.8 % |
| 4 | 437 | 508 | +16.1 % |
| 5 | 6483 | 6916 | +6.7 % |

## 6.4m pools + storage only: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 6.4m pools + storage only, m³ | error |
|---|---|---|---|
| 1 | 59 | 56 | -3.6 % |
| 2 | 114 | 85 | -26.0 % |
| 3 | 206 | 126 | -39.0 % |
| 4 | 437 | 224 | -48.7 % |
| 5 | 6483 | 5208 | -19.7 % |
reference response per minute from the rain's start: 4 14 30 50 77 104 127 148 170 195 222 248 271 293 312 331 349 364 377 389 400 410 420 428 435 442 448 454 458 463 458 440 415 390 366 343 319 295 272 250 229 209 192 175 160 147 135 124 114 105 97 90 83 77 71 65 60 55 51 47
25.6m pools response: 41 95 149 190 223 257 284 313 346 382 403 419 447 468 480 488 495 500 504 507 509 510 512 513 514 515 516 516 518 519 463 391 348 303 273 234 195 175 143 123 104 87 72 58 48 41 36 29 24 21 17 15 14 12 11 9 8 6 6 5
25.6m pools + derived response: 9 26 38 59 82 105 131 159 175 198 228 258 284 309 324 346 366 384 397 412 427 436 445 456 464 469 474 476 479 486 471 440 410 377 345 313 290 264 245 221 202 188 171 157 144 132 122 111 104 98 88 80 74 68 64 60 57 53 50 47
25.6m pools + storage only response: 6 40 82 129 174 214 251 274 306 329 360 391 411 427 441 455 466 474 481 486 491 493 495 497 497 501 504 504 506 507 482 426 373 319 277 244 211 186 167 153 134 119 105 93 80 71 64 57 50 44 40 39 35 31 28 25 22 21 18 16
6.4m pools response: 23 69 114 157 192 222 247 273 297 317 337 355 372 388 402 415 427 437 445 452 459 464 470 474 478 482 485 487 490 494 458 406 359 315 283 250 221 196 178 160 145 131 118 108 97 88 79 72 66 60 54 50 45 41 37 34 32 29 27 25
6.4m pools + derived response: 4 11 20 32 51 77 102 123 141 163 188 211 235 257 277 295 314 330 348 363 376 389 401 411 421 430 438 446 452 458 452 437 417 397 376 354 332 311 290 269 250 231 214 198 183 171 158 145 134 123 115 107 98 91 85 79 74 69 64 60
6.4m pools + storage only response: 7 31 68 109 140 175 206 234 261 284 307 326 343 361 377 392 406 419 429 439 447 455 461 467 471 476 480 484 487 489 471 426 382 341 306 277 247 222 200 184 166 151 138 125 115 105 95 87 79 73 67 62 56 53 48 45 41 38 35 33

## Outflow per minute from the rain's start, m³
reference: 281 270 265 266 274 283 291 298 307 321 339 355 369 383 395 407 420 429 437 445 451 458 464 468 473 477 481 484 487 490 483 463 437 411 386 361 336 311 287 265 243 223 204 187 171 158 145 134 123 113 105 99 91 84 78 72 66 62 57 53
25.6m pools: 239 264 287 307 323 338 350 366 389 421 435 444 469 485 496 503 507 511 513 514 515 516 516 517 517 517 517 518 520 520 463 392 349 304 273 234 196 175 144 123 105 87 73 59 48 41 36 29 24 21 17 15 14 12 11 9 8 7 6 5
25.6m pools + derived: 171 172 172 180 194 209 224 243 251 268 294 320 341 362 372 390 408 424 437 451 462 468 476 485 491 495 498 499 501 507 491 458 428 394 361 328 305 279 258 233 214 199 182 168 154 142 131 120 112 106 96 88 81 76 71 67 63 60 56 53
25.6m pools + storage only: 195 208 235 263 290 319 341 352 375 391 415 438 452 468 478 488 495 500 504 508 510 511 511 512 512 514 515 515 515 516 490 434 380 325 283 250 217 191 171 157 138 122 109 96 83 73 66 59 52 46 42 40 37 32 29 26 23 22 19 17
6.4m pools: 244 268 295 320 339 354 366 381 394 405 416 426 437 446 455 463 470 477 481 486 490 493 495 498 500 502 504 505 506 509 471 418 371 326 293 259 229 204 185 167 152 137 124 113 103 93 84 77 71 64 58 53 48 44 41 37 35 32 30 27
6.4m pools + derived: 221 214 208 207 213 226 239 248 257 269 285 300 316 331 345 358 372 383 397 408 418 427 436 443 451 458 464 470 475 479 472 455 433 412 390 367 344 322 301 280 260 240 223 206 191 179 165 151 140 129 120 112 103 96 89 83 78 73 68 63
6.4m pools + storage only: 227 230 250 272 287 307 326 342 357 371 386 398 409 420 431 441 451 459 466 473 479 484 487 492 494 497 500 502 503 504 485 439 394 352 316 287 256 230 208 191 173 158 144 131 120 110 100 91 84 77 71 66 60 56 52 48 44 41 38 35

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools: L1 difference 48.1 % of the reference's storage
- 25.6m pools + derived: L1 difference 49.2 % of the reference's storage
- 25.6m pools + storage only: L1 difference 42.9 % of the reference's storage
- 6.4m pools: L1 difference 35.2 % of the reference's storage
- 6.4m pools + derived: L1 difference 35.8 % of the reference's storage
- 6.4m pools + storage only: L1 difference 33.9 % of the reference's storage
