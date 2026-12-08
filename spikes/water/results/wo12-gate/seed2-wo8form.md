
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools | 7327 | 2894 | 1887 | 1.35 |
| 25.6m pools + derived | 7327 | 2478 | 1636 | 1.32 |
| 25.6m pools + storage only | 7327 | 2819 | 1853 | 1.35 |
| 6.4m pools | 7327 | 3178 | 1590 | 0.76 |
| 6.4m pools + derived | 7327 | 2660 | 1333 | 0.86 |
| 6.4m pools + storage only | 7327 | 3139 | 1572 | 0.77 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 10 |
| 25.6m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 8 |
| 25.6m pools + storage only | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 8 |
| 6.4m pools | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 11 |
| 6.4m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 12 |
| 6.4m pools + storage only | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 12 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools | 1600 | 1992 | 2108 | 3301.6 | 0.031 | 829 |
| 25.6m pools + derived | 1600 | 1569 | 2677 | 3589.1 | 0.027 | 829 |
| 25.6m pools + storage only | 1600 | 1657 | 2535 | 3033.1 | 0.024 | 829 |
| 6.4m pools | 25600 | 6890 | 610 | 2492.9 | 1.309 | 819 |
| 6.4m pools + derived | 25600 | 6086 | 690 | 3817.0 | 1.770 | 819 |
| 6.4m pools + storage only | 25600 | 6538 | 642 | 3160.2 | 1.574 | 819 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools | 25.6m pools + derived | 25.6m pools + storage only | 6.4m pools | 6.4m pools + derived | 6.4m pools + storage only |
|---|---|---|---|---|---|---|
| 1 | 837 | 756 | 794 | 660 | 569 | 652 |
| 2 | 555 | 418 | 522 | 486 | 412 | 483 |
| 5 | 218 | 197 | 225 | 262 | 217 | 258 |
| 10 | 70 | 81 | 70 | 203 | 169 | 200 |
| 15 | 283 | 104 | 209 | 321 | 177 | 285 |
| 20 | 407 | 184 | 350 | 389 | 225 | 371 |
| 25 | 461 | 290 | 435 | 455 | 303 | 440 |
| 30 | 490 | 373 | 473 | 493 | 369 | 487 |
| 35 | 507 | 423 | 498 | 510 | 429 | 507 |
| 40 | 516 | 467 | 508 | 517 | 468 | 516 |
| 45 | 228 | 366 | 283 | 298 | 398 | 329 |
| 50 | 127 | 267 | 147 | 187 | 309 | 202 |
| 55 | 79 | 182 | 86 | 119 | 231 | 130 |
| 60 | 42 | 128 | 57 | 81 | 175 | 88 |
| 65 | 14 | 92 | 40 | 55 | 132 | 61 |
| 70 | 3 | 70 | 28 | 38 | 102 | 42 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools | 7467 | +14.4 % | 3375 | -53.7 % | 4326 | +74.5 % | exact (ledger 0 every minute) |
| 25.6m pools + derived | 5993 | -8.2 % | 6287 | -13.8 % | 5889 | +137.5 % | exact (ledger 0 every minute) |
| 25.6m pools + storage only | 7212 | +10.4 % | 4087 | -44.0 % | 4860 | +96.0 % | exact (ledger 0 every minute) |
| 6.4m pools | 7495 | +14.8 % | 4791 | -34.3 % | 2270 | -8.5 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 6019 | -7.8 % | 7482 | +2.5 % | 3665 | +47.8 % | exact (ledger 0 every minute) |
| 6.4m pools + storage only | 7428 | +13.8 % | 5201 | -28.7 % | 2377 | -4.1 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools | -8.2 % | +14.4 % | -53.7 % | +64.0 % | +74.5 % | 151.5 % |
| 25.6m pools + derived | -21.4 % | -8.2 % | -13.8 % | +110.3 % | +137.5 % | 175.3 % |
| 25.6m pools + storage only | -10.6 % | +10.4 % | -44.0 % | +82.5 % | +96.0 % | 166.9 % |
| 6.4m pools | +0.8 % | +14.8 % | -34.3 % | -7.4 % | -8.5 % | 49.3 % |
| 6.4m pools + derived | -15.6 % | -7.8 % | +2.5 % | +27.9 % | +47.8 % | 50.9 % |
| 6.4m pools + storage only | -0.4 % | +13.8 % | -28.7 % | -4.7 % | -4.1 % | 45.7 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools | +27.0 % | -51.2 % | -41.7 % | 300 m³ against 1333 |
| 25.6m pools + derived | -0.4 % | -10.3 % | +20.9 % | 1851 m³ against 1333 |
| 25.6m pools + storage only | +22.2 % | -41.1 % | -20.5 % | 825 m³ against 1333 |
| 6.4m pools | +18.9 % | -34.2 % | -28.6 % | 624 m³ against 1333 |
| 6.4m pools + derived | -9.9 % | +2.4 % | +24.1 % | 1931 m³ against 1333 |
| 6.4m pools + storage only | +17.5 % | -28.5 % | -24.8 % | 719 m³ against 1333 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools | 151.5 % | 128.2 % | 43.9 % |
| 25.6m pools + derived | 175.3 % | 125.3 % | 55.1 % |
| 25.6m pools + storage only | 166.9 % | 127.7 % | 51.5 % |
| 6.4m pools | 49.3 % | 31.2 % | 30.1 % |
| 6.4m pools + derived | 50.9 % | 28.7 % | 28.7 % |
| 6.4m pools + storage only | 45.7 % | 30.8 % | 26.0 % |
reference response per minute from the rain's start: 3 8 17 29 45 62 80 99 120 142 167 190 211 231 251 271 292 313 333 353 372 389 404 417 429 439 449 457 464 470 468 456 437 418 397 377 355 334 314 294 274 256 239 223 208 193 180 167 156 145 135 126 117 109 102 95 88 82 77 72
25.6m pools response: 33 101 165 212 253 282 308 353 376 394 404 420 432 444 453 461 469 476 483 488 492 496 500 504 506 508 510 512 513 515 461 375 310 267 228 199 179 160 142 127 116 106 96 88 79 71 63 57 50 42 35 29 25 20 14 10 7 5 3 3
25.6m pools + derived response: 7 19 33 46 63 77 93 112 132 157 183 203 221 247 272 292 309 333 349 361 374 386 397 408 414 424 434 440 449 459 445 418 395 378 360 346 322 304 280 263 243 227 209 193 179 166 154 145 135 126 119 110 102 96 90 84 80 76 72 68
25.6m pools + storage only response: 8 35 83 135 179 210 231 250 289 335 353 368 385 406 426 432 443 446 459 468 468 471 479 483 495 496 498 505 499 506 483 416 367 324 282 242 207 182 164 146 130 115 104 94 85 79 71 64 59 56 54 50 46 42 39 36 33 31 29 27
6.4m pools response: 18 63 118 160 186 212 236 258 280 298 317 339 359 378 393 407 419 431 442 450 457 464 470 476 480 485 489 492 494 497 469 411 353 313 283 259 234 214 194 177 162 148 135 123 112 104 96 88 81 75 69 64 59 55 51 48 44 40 38 35
6.4m pools + derived response: 5 11 18 28 41 57 71 84 102 121 142 165 187 208 226 244 260 275 294 311 329 345 360 375 386 399 409 420 429 437 434 424 409 391 376 360 343 327 310 292 276 263 247 231 218 206 194 183 175 165 156 147 140 132 125 118 112 107 101 96
6.4m pools + storage only response: 7 28 63 107 149 184 206 231 258 280 299 319 340 359 377 392 409 423 435 443 450 458 466 472 477 482 487 491 492 494 478 439 395 351 314 283 258 233 212 191 175 160 147 135 122 112 105 96 89 82 76 70 65 60 56 52 48 45 41 38

## Outflow per minute from the rain's start, m³
reference: 212 202 196 194 198 204 212 221 233 247 265 281 296 310 325 340 356 373 390 406 421 435 447 458 467 475 483 488 494 498 494 481 461 440 418 396 374 352 330 309 289 271 253 236 220 205 191 177 166 155 144 134 125 117 109 102 95 89 84 78
25.6m pools: 96 152 206 246 283 308 332 372 391 407 416 430 442 452 461 467 474 480 486 490 494 498 501 505 507 509 511 513 514 516 462 375 311 267 228 199 179 161 142 127 116 106 96 88 79 71 63 58 50 42 36 30 25 20 14 10 7 5 4 3
25.6m pools + derived: 77 83 87 94 104 115 128 144 160 184 208 226 243 267 290 308 325 347 362 373 385 396 407 418 423 433 444 449 457 467 451 425 401 384 366 351 327 308 284 267 247 231 212 196 182 168 157 148 137 128 121 112 105 98 92 86 81 77 73 70
25.6m pools + storage only: 71 87 126 170 209 237 255 272 307 350 366 380 396 416 435 440 450 452 464 473 472 475 483 486 498 499 500 508 502 508 485 418 369 326 283 243 208 183 165 147 131 116 105 95 86 80 72 65 59 57 55 50 47 43 40 37 34 32 30 28
6.4m pools: 206 238 279 308 321 335 351 365 378 389 402 417 431 445 455 465 473 481 488 493 498 501 505 508 510 512 514 515 516 517 489 429 369 328 298 272 246 226 205 187 171 157 144 130 119 111 102 94 87 81 75 69 64 59 55 52 48 44 41 38
6.4m pools + derived: 168 167 167 170 177 185 192 200 212 225 240 258 274 290 303 317 328 340 355 369 383 397 409 420 429 439 447 456 463 468 463 451 434 415 398 382 363 346 328 309 292 278 261 245 231 218 206 194 186 175 165 156 148 140 132 124 119 113 107 102
6.4m pools + storage only: 193 201 222 255 285 307 321 339 356 371 383 397 413 427 440 451 464 474 482 487 491 496 501 505 507 510 514 515 515 516 498 458 412 367 329 297 272 245 224 202 185 170 155 143 130 119 112 103 95 88 81 75 70 65 61 57 53 49 45 42

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools: L1 difference 151.5 % of the reference's storage
- 25.6m pools + derived: L1 difference 175.3 % of the reference's storage
- 25.6m pools + storage only: L1 difference 166.9 % of the reference's storage
- 6.4m pools: L1 difference 49.3 % of the reference's storage
- 6.4m pools + derived: L1 difference 50.9 % of the reference's storage
- 6.4m pools + storage only: L1 difference 45.7 % of the reference's storage
