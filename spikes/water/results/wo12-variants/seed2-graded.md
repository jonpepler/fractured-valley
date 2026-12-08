
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools | 7327 | 3762 | 1881 | 3.63 |
| 25.6m pools + derived | 7327 | 2842 | 1423 | 0.90 |
| 25.6m pools + storage only | 7327 | 3716 | 1859 | 0.69 |
| 6.4m pools | 7327 | 3228 | 1615 | 2.40 |
| 6.4m pools + derived | 7327 | 2652 | 1329 | 0.86 |
| 6.4m pools + storage only | 7327 | 3232 | 1618 | 0.75 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 9 |
| 25.6m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 10 |
| 25.6m pools + storage only | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 10 |
| 6.4m pools | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 12 |
| 6.4m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 13 |
| 6.4m pools + storage only | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 12 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools | 1600 | 2339 | 1796 | 3585.5 | 0.040 | 965 |
| 25.6m pools + derived | 1600 | 1849 | 2271 | 3698.5 | 0.033 | 965 |
| 25.6m pools + storage only | 1600 | 1756 | 2392 | 3287.7 | 0.027 | 965 |
| 6.4m pools | 25600 | 8333 | 504 | 2371.8 | 1.506 | 955 |
| 6.4m pools + derived | 25600 | 6635 | 633 | 3520.6 | 1.780 | 955 |
| 6.4m pools + storage only | 25600 | 6846 | 613 | 2969.4 | 1.549 | 955 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools | 25.6m pools + derived | 25.6m pools + storage only | 6.4m pools | 6.4m pools + derived | 6.4m pools + storage only |
|---|---|---|---|---|---|---|
| 1 | 864 | 776 | 851 | 660 | 570 | 660 |
| 2 | 557 | 425 | 555 | 487 | 411 | 488 |
| 5 | 312 | 210 | 303 | 270 | 216 | 271 |
| 10 | 217 | 167 | 218 | 207 | 168 | 208 |
| 15 | 351 | 222 | 346 | 329 | 179 | 317 |
| 20 | 431 | 322 | 428 | 397 | 227 | 386 |
| 25 | 485 | 396 | 483 | 462 | 303 | 455 |
| 30 | 509 | 447 | 507 | 496 | 370 | 494 |
| 35 | 519 | 481 | 516 | 512 | 427 | 511 |
| 40 | 522 | 507 | 520 | 517 | 466 | 517 |
| 45 | 261 | 330 | 265 | 294 | 398 | 309 |
| 50 | 139 | 232 | 147 | 179 | 309 | 187 |
| 55 | 82 | 171 | 86 | 115 | 231 | 119 |
| 60 | 57 | 113 | 59 | 75 | 175 | 78 |
| 65 | 35 | 81 | 35 | 52 | 133 | 53 |
| 70 | 24 | 61 | 24 | 35 | 102 | 36 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools | 7689 | +17.7 % | 3794 | -48.0 % | 1940 | -21.8 % | exact (ledger 0 every minute) |
| 25.6m pools + derived | 6982 | +6.9 % | 5738 | -21.4 % | 3198 | +29.0 % | exact (ledger 0 every minute) |
| 25.6m pools + storage only | 7661 | +17.3 % | 3899 | -46.6 % | 1977 | -20.3 % | exact (ledger 0 every minute) |
| 6.4m pools | 7542 | +15.5 % | 4648 | -36.3 % | 2221 | -10.4 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 5994 | -8.2 % | 7485 | +2.6 % | 3681 | +48.5 % | exact (ledger 0 every minute) |
| 6.4m pools + storage only | 7519 | +15.1 % | 4831 | -33.8 % | 2240 | -9.7 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools | +19.3 % | +17.7 % | -48.0 % | +2.8 % | -21.8 % | 63.3 % |
| 25.6m pools + derived | -9.9 % | +6.9 % | -21.4 % | +16.4 % | +29.0 % | 47.6 % |
| 25.6m pools + storage only | +17.8 % | +17.3 % | -46.6 % | +2.4 % | -20.3 % | 61.9 % |
| 6.4m pools | +2.4 % | +15.5 % | -36.3 % | -7.4 % | -10.4 % | 51.3 % |
| 6.4m pools + derived | -15.9 % | -8.2 % | +2.6 % | +28.3 % | +48.5 % | 51.8 % |
| 6.4m pools + storage only | +2.5 % | +15.1 % | -33.8 % | -6.5 % | -9.7 % | 50.6 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools | +25.3 % | -46.5 % | -41.2 % | 311 m³ against 1333 |
| 25.6m pools + derived | +9.4 % | -24.0 % | -2.2 % | 1279 m³ against 1333 |
| 25.6m pools + storage only | +24.6 % | -45.4 % | -38.5 % | 380 m³ against 1333 |
| 6.4m pools | +20.0 % | -36.1 % | -30.3 % | 582 m³ against 1333 |
| 6.4m pools + derived | -10.4 % | +2.4 % | +24.8 % | 1948 m³ against 1333 |
| 6.4m pools + storage only | +19.7 % | -33.5 % | -29.5 % | 602 m³ against 1333 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools | 63.3 % | 34.9 % | 42.4 % |
| 25.6m pools + derived | 47.6 % | 34.1 % | 24.1 % |
| 25.6m pools + storage only | 61.9 % | 33.2 % | 40.5 % |
| 6.4m pools | 51.3 % | 31.5 % | 31.8 % |
| 6.4m pools + derived | 51.8 % | 28.7 % | 30.0 % |
| 6.4m pools + storage only | 50.6 % | 31.5 % | 30.7 % |
reference response per minute from the rain's start: 3 8 17 29 45 62 80 99 120 142 167 190 211 231 251 271 292 313 333 353 372 389 404 417 429 439 449 457 464 470 468 456 437 418 397 377 355 334 314 294 274 256 239 223 208 193 180 167 156 145 135 126 117 109 102 95 88 82 77 72
25.6m pools response: 41 123 172 201 235 262 289 315 342 359 385 400 409 425 441 451 460 467 474 479 484 489 492 496 502 503 506 508 511 512 453 358 312 274 254 224 200 176 156 135 122 108 102 90 79 72 67 60 58 55 46 41 38 36 33 31 29 26 24 23
25.6m pools + derived response: 16 43 70 100 106 145 173 204 232 239 270 270 295 314 335 350 358 367 389 403 413 427 442 449 447 457 462 471 484 480 447 406 364 327 305 284 267 247 231 212 193 181 174 169 153 140 125 113 107 99 93 87 81 75 71 65 61 57 52 51
25.6m pools + storage only response: 39 117 162 193 225 257 276 305 331 354 378 395 404 422 437 449 458 465 474 475 478 485 490 491 497 500 502 507 509 510 465 367 319 280 257 226 205 178 162 141 124 112 103 93 82 74 69 62 57 56 48 42 38 36 33 31 29 27 24 23
6.4m pools response: 18 65 122 165 193 218 243 266 287 308 327 348 369 387 401 415 428 438 448 455 463 469 475 480 484 488 491 494 497 498 471 413 353 312 280 254 227 207 186 170 154 141 128 116 108 99 90 83 77 70 64 60 56 51 48 44 40 37 34 31
6.4m pools + derived response: 5 12 19 30 44 60 74 86 103 123 141 164 187 206 224 242 258 275 293 312 328 344 359 371 384 395 406 416 425 434 432 422 406 390 375 360 343 328 311 292 277 262 247 231 218 206 194 183 176 165 157 148 141 133 125 118 113 108 102 97
6.4m pools + storage only response: 13 48 98 149 181 205 226 252 277 297 318 340 359 379 395 409 424 437 447 453 461 469 475 481 484 488 491 493 495 497 475 425 372 328 295 267 241 218 197 178 161 147 134 122 112 104 93 86 79 73 67 62 57 53 49 45 41 38 35 32

## Outflow per minute from the rain's start, m³
reference: 212 202 196 194 198 204 212 221 233 247 265 281 296 310 325 340 356 373 390 406 421 435 447 458 467 475 483 488 494 498 494 481 461 440 418 396 374 352 330 309 289 271 253 236 220 205 191 177 166 155 144 134 125 117 109 102 95 89 84 78
25.6m pools: 230 294 319 332 351 369 387 400 419 431 449 460 468 475 485 492 497 503 507 509 512 514 516 518 519 519 520 521 521 522 463 367 320 282 261 230 206 182 161 139 126 111 106 93 82 75 70 62 60 57 48 43 40 37 35 32 30 27 25 24
25.6m pools + derived: 170 185 201 225 222 255 275 297 320 322 346 342 362 377 396 405 409 415 436 447 454 466 479 485 481 490 495 502 513 507 475 432 389 353 330 309 291 266 249 232 213 202 190 183 171 153 138 128 122 113 108 99 92 86 81 75 71 66 62 61
25.6m pools + storage only: 231 288 310 324 346 365 380 395 412 428 446 456 464 475 483 491 497 501 508 507 507 512 515 514 516 516 517 520 520 520 474 376 328 288 265 233 212 184 168 147 130 117 108 98 86 78 72 65 60 59 50 45 40 38 35 33 31 29 26 24
6.4m pools: 208 240 283 313 329 342 358 372 384 397 411 424 440 452 462 471 480 487 492 496 501 504 508 510 512 514 515 516 517 517 489 430 369 326 294 266 239 218 196 179 163 149 136 124 115 106 96 89 82 75 69 65 60 55 52 48 44 41 38 35
6.4m pools + derived: 167 167 168 173 179 188 195 202 213 227 240 257 274 289 303 315 327 341 355 370 383 396 407 417 427 436 444 452 459 466 461 450 432 414 398 381 364 347 329 309 293 277 262 245 231 218 206 194 186 175 166 157 149 141 133 125 119 114 108 102
6.4m pools + storage only: 205 224 259 297 317 329 341 358 374 386 400 415 429 444 455 464 476 485 491 494 498 503 508 510 511 514 515 516 516 517 494 442 387 342 309 280 252 229 207 187 170 155 142 129 119 110 100 92 85 78 72 66 62 57 53 49 45 42 39 36

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools: L1 difference 63.3 % of the reference's storage
- 25.6m pools + derived: L1 difference 47.6 % of the reference's storage
- 25.6m pools + storage only: L1 difference 61.9 % of the reference's storage
- 6.4m pools: L1 difference 51.3 % of the reference's storage
- 6.4m pools + derived: L1 difference 51.8 % of the reference's storage
- 6.4m pools + storage only: L1 difference 50.6 % of the reference's storage
