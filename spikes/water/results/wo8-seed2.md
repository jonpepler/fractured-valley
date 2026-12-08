
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools | 52151 | 45751 | 22877 | 2.34 |
| 25.6m pools + derived | 52151 | 44600 | 22301 | 2.35 |
| 25.6m pools + storage only | 52151 | 45406 | 22704 | 2.34 |
| 6.4m pools | 52151 | 43702 | 21852 | 2.77 |
| 6.4m pools + derived | 52151 | 42045 | 21023 | 2.90 |
| 6.4m pools + storage only | 52151 | 43602 | 21802 | 2.79 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools | 3130 | 3130 | 0 | 0 | 0 | 0 | 531 | 10 |
| 25.6m pools + derived | 3130 | 3130 | 0 | 0 | 0 | 0 | 531 | 11 |
| 25.6m pools + storage only | 3130 | 3130 | 0 | 0 | 0 | 0 | 531 | 11 |
| 6.4m pools | 3130 | 3130 | 0 | 0 | 0 | 0 | 531 | 9 |
| 6.4m pools + derived | 3130 | 3130 | 0 | 0 | 0 | 0 | 531 | 10 |
| 6.4m pools + storage only | 3130 | 3130 | 0 | 0 | 0 | 0 | 531 | 9 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools | 1600 | 1851 | 2269 | 2747.2 | 0.024 | 829 |
| 25.6m pools + derived | 1600 | 1624 | 2586 | 2831.8 | 0.022 | 829 |
| 25.6m pools + storage only | 1600 | 1671 | 2513 | 2251.3 | 0.018 | 829 |
| 6.4m pools | 25600 | 6805 | 617 | 1557.0 | 0.807 | 819 |
| 6.4m pools + derived | 25600 | 6871 | 611 | 2093.1 | 1.096 | 819 |
| 6.4m pools + storage only | 25600 | 7162 | 586 | 1698.0 | 0.927 | 819 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools | 25.6m pools + derived | 25.6m pools + storage only | 6.4m pools | 6.4m pools + derived | 6.4m pools + storage only |
|---|---|---|---|---|---|---|
| 1 | 17246 | 17044 | 17203 | 14782 | 13992 | 14745 |
| 2 | 10679 | 10451 | 10613 | 10131 | 9351 | 10107 |
| 5 | 2446 | 2343 | 2398 | 2560 | 2584 | 2555 |
| 10 | 659 | 584 | 664 | 796 | 870 | 798 |
| 15 | 340 | 264 | 291 | 415 | 420 | 389 |
| 20 | 426 | 232 | 372 | 400 | 287 | 362 |
| 25 | 488 | 300 | 462 | 442 | 296 | 418 |
| 30 | 509 | 392 | 500 | 484 | 357 | 470 |
| 35 | 518 | 453 | 516 | 503 | 414 | 498 |
| 40 | 522 | 488 | 522 | 514 | 461 | 511 |
| 45 | 237 | 390 | 288 | 328 | 410 | 355 |
| 50 | 103 | 268 | 139 | 184 | 320 | 209 |
| 55 | 48 | 192 | 69 | 107 | 232 | 123 |
| 60 | 20 | 127 | 45 | 68 | 164 | 78 |
| 65 | 9 | 90 | 23 | 45 | 115 | 53 |
| 70 | 5 | 63 | 13 | 31 | 85 | 36 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools | 7687 | +22.5 % | 3075 | -57.4 % | 5124 | -13.2 % | exact (ledger 0 every minute) |
| 25.6m pools + derived | 6318 | +0.7 % | 6492 | -10.1 % | 6222 | +5.4 % | exact (ledger 0 every minute) |
| 25.6m pools + storage only | 7598 | +21.1 % | 3918 | -45.8 % | 5296 | -10.2 % | exact (ledger 0 every minute) |
| 6.4m pools | 7383 | +17.7 % | 4724 | -34.6 % | 5395 | -8.6 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 5840 | -6.9 % | 7373 | +2.0 % | 6768 | +14.7 % | exact (ledger 0 every minute) |
| 6.4m pools + storage only | 7225 | +15.2 % | 5204 | -28.0 % | 5558 | -5.8 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools | +7.6 % | +22.5 % | -57.4 % | +41.6 % | -13.2 % | 30.9 % |
| 25.6m pools + derived | +4.9 % | +0.7 % | -10.1 % | +40.7 % | +5.4 % | 24.2 % |
| 25.6m pools + storage only | +6.8 % | +21.1 % | -45.8 % | +38.7 % | -10.2 % | 29.1 % |
| 6.4m pools | +2.8 % | +17.7 % | -34.6 % | +11.5 % | -8.6 % | 24.3 % |
| 6.4m pools + derived | -1.1 % | -6.9 % | +2.0 % | +6.7 % | +14.7 % | 19.7 % |
| 6.4m pools + storage only | +2.5 % | +15.2 % | -28.0 % | +12.5 % | -5.8 % | 22.5 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools | +37.3 % | -54.6 % | -14.6 % | 1390 m³ against 2254 |
| 25.6m pools + derived | +3.2 % | -8.1 % | +3.9 % | 2482 m³ against 2254 |
| 25.6m pools + storage only | +33.3 % | -43.5 % | -11.2 % | 1592 m³ against 2254 |
| 6.4m pools | +22.8 % | -35.5 % | -6.0 % | 1903 m³ against 2254 |
| 6.4m pools + derived | -11.0 % | +0.5 % | +13.2 % | 3035 m³ against 2254 |
| 6.4m pools + storage only | +19.6 % | -28.8 % | -3.6 % | 2043 m³ against 2254 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools | 30.9 % | 8.2 % | 30.0 % |
| 25.6m pools + derived | 24.2 % | 8.3 % | 18.8 % |
| 25.6m pools + storage only | 29.1 % | 8.0 % | 27.6 % |
| 6.4m pools | 24.3 % | 3.5 % | 21.4 % |
| 6.4m pools + derived | 19.7 % | 4.5 % | 15.4 % |
| 6.4m pools + storage only | 22.5 % | 3.4 % | 20.0 % |
reference response per minute from the rain's start: 2 7 13 22 31 42 56 69 85 101 119 142 167 191 213 236 258 281 302 323 341 359 375 389 403 416 427 437 446 454 455 447 435 421 405 385 365 343 321 299 278 257 237 219 201 185 170 157 145 135 124 115 106 98 91 85 79 74 69 64
25.6m pools response: 15 35 58 99 151 197 238 273 305 339 369 397 420 438 449 460 471 478 486 492 497 501 504 507 510 512 514 515 516 518 480 417 341 278 237 208 171 143 121 103 87 72 64 53 48 42 35 29 24 20 17 14 12 10 9 9 8 7 6 5
25.6m pools + derived response: 5 15 21 33 43 55 62 74 92 111 134 158 180 203 220 245 273 299 321 338 355 372 388 401 413 423 435 445 454 461 452 434 416 396 373 348 324 300 278 257 238 222 225 203 185 168 154 142 132 123 115 107 99 92 86 80 75 70 65 60
25.6m pools + storage only response: 6 22 31 61 92 132 165 201 245 276 309 339 367 392 414 431 443 454 466 472 480 485 492 498 501 503 506 508 510 512 491 446 391 332 282 243 219 190 159 136 117 102 88 78 66 63 56 52 48 43 37 33 29 25 22 19 17 15 13 12
6.4m pools response: 10 26 42 70 103 125 160 192 220 246 270 296 319 339 356 374 392 407 419 430 439 447 455 461 467 472 477 481 484 488 466 426 384 345 309 272 238 216 192 170 150 134 119 107 96 87 79 71 65 59 54 50 45 41 38 35 32 29 27 25
6.4m pools + derived response: 4 9 15 23 29 38 45 56 73 84 97 114 132 151 174 196 214 236 259 280 299 316 332 349 361 376 390 403 414 423 421 415 406 395 381 366 349 333 318 298 278 260 242 229 215 200 184 171 160 150 140 130 120 111 104 97 90 85 80 76
6.4m pools + storage only response: 6 21 33 49 72 91 119 149 179 208 234 262 287 309 330 349 367 386 401 415 426 435 445 453 460 467 472 476 480 484 471 442 407 370 335 304 269 237 215 194 174 155 137 124 112 101 92 83 76 69 63 59 55 51 46 42 38 35 33 30

## Outflow per minute from the rain's start, m³
reference: 753 644 553 482 421 377 342 316 299 287 283 287 295 306 317 330 344 358 373 387 400 413 425 436 447 457 466 473 480 486 484 475 461 445 428 407 386 363 339 317 294 273 253 234 216 198 183 169 157 146 135 125 116 108 101 94 88 82 77 72
25.6m pools: 508 413 359 338 340 356 374 388 406 426 442 457 469 479 488 494 499 502 505 509 511 513 515 517 518 519 520 521 521 522 482 417 341 278 237 208 171 143 121 103 87 72 64 53 48 42 35 29 24 20 17 14 12 10 9 9 8 7 6 5
25.6m pools + derived: 459 380 322 293 264 246 234 228 227 232 242 256 272 291 300 319 341 362 378 392 405 418 431 443 453 460 469 477 483 488 476 457 436 415 390 363 338 314 290 268 249 231 233 211 192 174 160 147 137 127 119 111 103 95 90 83 78 73 68 63
25.6m pools + storage only: 507 407 343 307 291 298 311 326 352 372 393 412 432 448 462 475 483 492 497 500 504 507 511 514 516 517 520 520 521 522 500 454 398 339 288 247 223 194 163 139 120 105 91 80 69 65 59 54 50 45 39 34 30 26 23 20 18 16 14 13
6.4m pools: 664 566 493 445 415 396 389 389 393 400 406 415 425 435 442 452 462 470 478 484 489 494 497 500 503 506 509 511 513 514 491 450 406 366 328 290 255 232 207 184 164 146 131 118 107 97 89 80 74 68 62 57 52 48 45 41 38 35 33 31
6.4m pools + derived: 736 631 544 477 420 380 344 320 303 287 278 275 277 285 296 307 315 327 342 357 371 383 395 407 414 426 436 445 454 461 458 450 439 425 410 393 375 358 341 320 299 280 261 247 232 216 200 186 174 164 153 142 132 123 115 108 100 95 90 85
6.4m pools + storage only: 663 563 489 430 389 365 352 349 354 362 371 383 395 407 418 429 440 451 461 470 477 483 489 494 498 502 505 507 509 511 497 466 430 391 355 323 286 254 231 209 188 168 150 136 123 112 102 93 86 78 72 67 63 58 53 49 45 41 39 36

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools: L1 difference 30.9 % of the reference's storage
- 25.6m pools + derived: L1 difference 24.2 % of the reference's storage
- 25.6m pools + storage only: L1 difference 29.1 % of the reference's storage
- 6.4m pools: L1 difference 24.3 % of the reference's storage
- 6.4m pools + derived: L1 difference 19.7 % of the reference's storage
- 6.4m pools + storage only: L1 difference 22.5 % of the reference's storage
