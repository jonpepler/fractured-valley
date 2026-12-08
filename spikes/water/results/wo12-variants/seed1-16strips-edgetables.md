
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools | 8660 | 1989 | 1998 | 1.69 |
| 25.6m pools + derived | 8660 | 1610 | 1662 | 1.81 |
| 25.6m pools + storage only | 8660 | 1724 | 2061 | 1.70 |
| 6.4m pools | 8660 | 3186 | 1606 | 0.87 |
| 6.4m pools + derived | 8660 | 2549 | 1310 | 0.95 |
| 6.4m pools + storage only | 8660 | 3124 | 1580 | 0.87 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 11 |
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 12 |
| 25.6m pools + storage only | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 11 |
| 6.4m pools | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 11 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 11 |
| 6.4m pools + storage only | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools | 1600 | 2370 | 1772 | 3594.0 | 0.041 | 829 |
| 25.6m pools + derived | 1600 | 1847 | 2274 | 4047.2 | 0.036 | 829 |
| 25.6m pools + storage only | 1600 | 1912 | 2197 | 3294.9 | 0.030 | 829 |
| 6.4m pools | 25600 | 8519 | 493 | 2269.6 | 1.473 | 819 |
| 6.4m pools + derived | 25600 | 7368 | 570 | 3184.1 | 1.787 | 819 |
| 6.4m pools + storage only | 25600 | 7515 | 559 | 2659.5 | 1.523 | 819 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools | 25.6m pools + derived | 25.6m pools + storage only | 6.4m pools | 6.4m pools + derived | 6.4m pools + storage only |
|---|---|---|---|---|---|---|
| 1 | 940 | 875 | 905 | 823 | 737 | 815 |
| 2 | 336 | 227 | 318 | 342 | 277 | 338 |
| 5 | 73 | 76 | 68 | 267 | 193 | 258 |
| 10 | 119 | 27 | 13 | 214 | 175 | 211 |
| 15 | 340 | 69 | 228 | 320 | 190 | 283 |
| 20 | 446 | 192 | 360 | 394 | 241 | 371 |
| 25 | 489 | 308 | 442 | 442 | 303 | 426 |
| 30 | 504 | 383 | 504 | 474 | 355 | 465 |
| 35 | 513 | 432 | 511 | 497 | 403 | 491 |
| 40 | 517 | 485 | 512 | 511 | 441 | 506 |
| 45 | 233 | 375 | 300 | 310 | 384 | 334 |
| 50 | 100 | 268 | 162 | 193 | 310 | 211 |
| 55 | 41 | 194 | 92 | 127 | 241 | 139 |
| 60 | 16 | 139 | 54 | 86 | 186 | 95 |
| 65 | 6 | 101 | 29 | 60 | 140 | 67 |
| 70 | 1 | 71 | 25 | 42 | 106 | 48 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools | 7623 | +18.3 % | 2860 | -58.5 % | 6213 | +64.9 % | exact (ledger 0 every minute) |
| 25.6m pools + derived | 6191 | -3.9 % | 6491 | -5.8 % | 7897 | +109.6 % | exact (ledger 0 every minute) |
| 25.6m pools + storage only | 7528 | +16.9 % | 4189 | -39.2 % | 6701 | +77.8 % | exact (ledger 0 every minute) |
| 6.4m pools | 7280 | +13.0 % | 4977 | -27.8 % | 3617 | -4.0 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 5732 | -11.0 % | 7511 | +9.0 % | 5197 | +37.9 % | exact (ledger 0 every minute) |
| 6.4m pools + storage only | 7158 | +11.1 % | 5345 | -22.4 % | 3803 | +0.9 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools | -39.6 % | +18.3 % | -58.5 % | +30.3 % | +64.9 % | 103.8 % |
| 25.6m pools + derived | -51.1 % | -3.9 % | -5.8 % | +64.9 % | +109.6 % | 126.5 % |
| 25.6m pools + storage only | -47.6 % | +16.9 % | -39.2 % | +36.2 % | +77.8 % | 106.9 % |
| 6.4m pools | -3.3 % | +13.0 % | -27.8 % | -6.9 % | -4.0 % | 37.8 % |
| 6.4m pools + derived | -22.6 % | -11.0 % | +9.0 % | +18.2 % | +37.9 % | 41.8 % |
| 6.4m pools + storage only | -5.1 % | +11.1 % | -22.4 % | -3.6 % | +0.9 % | 33.9 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools | +33.2 % | -55.5 % | -35.7 % | 394 m³ against 1740 |
| 25.6m pools + derived | +1.4 % | -4.6 % | +4.5 % | 1908 m³ against 1740 |
| 25.6m pools + storage only | +27.1 % | -38.3 % | -22.7 % | 885 m³ against 1740 |
| 6.4m pools | +17.2 % | -27.6 % | -21.3 % | 938 m³ against 1740 |
| 6.4m pools + derived | -13.8 % | +8.7 % | +15.8 % | 2335 m³ against 1740 |
| 6.4m pools + storage only | +14.8 % | -22.2 % | -16.9 % | 1102 m³ against 1740 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools | 103.8 % | 105.2 % | 44.1 % |
| 25.6m pools + derived | 126.5 % | 108.2 % | 30.7 % |
| 25.6m pools + storage only | 106.9 % | 104.7 % | 35.9 % |
| 6.4m pools | 37.8 % | 24.4 % | 22.6 % |
| 6.4m pools + derived | 41.8 % | 24.6 % | 20.5 % |
| 6.4m pools + storage only | 33.9 % | 24.0 % | 18.5 % |
reference response per minute from the rain's start: 3 11 24 39 56 77 98 119 140 162 184 208 229 251 270 289 306 323 337 351 363 375 386 397 406 416 424 432 439 447 445 433 416 396 374 353 331 309 289 269 251 234 218 203 189 176 164 153 143 134 125 117 109 102 96 90 84 79 74 70
25.6m pools response: 58 100 147 214 270 311 341 373 385 413 431 446 460 469 477 484 489 493 497 500 503 506 509 510 512 513 514 515 516 517 447 384 329 279 233 194 165 139 114 100 79 66 56 47 41 36 29 24 20 16 13 10 9 8 6 5 3 2 2 1
25.6m pools + derived response: 8 22 34 45 59 72 88 106 138 174 195 217 235 256 275 289 310 329 344 352 371 377 387 401 406 422 432 439 447 464 449 418 390 374 357 329 310 285 270 255 241 225 207 190 182 167 157 149 139 129 119 111 107 102 93 85 80 75 70 64
25.6m pools + storage only response: 10 40 72 128 175 213 246 276 282 312 362 359 377 387 409 429 479 452 484 479 446 487 494 495 495 495 497 497 500 500 452 414 355 317 285 250 217 195 177 154 137 121 108 100 88 78 69 60 50 44 40 35 32 29 26 29 31 25 25 24
6.4m pools response: 25 65 100 136 171 201 229 253 274 293 311 329 346 361 373 384 397 407 417 427 435 443 450 458 464 469 473 478 483 486 457 409 367 327 292 262 236 214 196 180 166 152 139 128 118 110 101 94 87 79 73 68 63 59 55 51 47 44 41 38
6.4m pools + derived response: 5 14 22 33 45 61 78 94 110 127 147 163 182 201 219 235 249 262 277 292 305 320 332 344 356 368 377 386 396 406 404 394 383 371 357 344 331 317 303 289 275 261 248 237 225 214 202 191 183 173 165 155 146 138 130 123 117 111 104 98
6.4m pools + storage only response: 9 41 74 105 134 168 200 225 250 270 290 308 325 340 356 369 381 394 403 416 426 434 443 449 456 462 467 473 478 481 465 422 385 347 316 285 256 235 215 197 181 166 152 140 129 118 110 101 94 87 81 75 70 65 61 56 53 50 46 43

## Outflow per minute from the rain's start, m³
reference: 225 220 219 220 225 234 243 253 264 277 292 308 323 338 352 365 377 389 399 409 418 426 434 441 449 455 461 467 473 478 475 461 442 421 398 375 352 330 308 288 268 250 234 218 203 190 177 166 155 145 136 127 119 112 105 98 92 87 82 77
25.6m pools: 180 211 249 298 340 371 392 416 424 446 458 468 477 484 489 493 497 500 502 504 506 508 510 511 513 514 515 516 516 517 447 384 329 279 233 194 165 139 114 100 79 66 56 47 41 36 29 24 20 16 13 10 9 8 6 5 3 2 2 1
25.6m pools + derived: 30 40 48 58 69 81 97 116 151 192 215 243 263 288 308 323 344 363 377 383 401 406 415 428 432 448 456 462 469 485 469 438 409 393 375 345 325 301 284 268 253 236 218 202 194 178 167 160 150 139 129 120 115 110 101 93 88 82 77 71
25.6m pools + storage only: 20 50 93 167 228 271 304 331 334 360 406 400 417 424 442 458 506 479 510 504 469 510 515 512 511 510 510 510 513 512 463 426 373 334 300 263 227 204 185 162 145 127 114 105 92 83 74 66 60 54 48 42 38 33 29 31 33 27 26 25
6.4m pools: 226 253 274 297 320 338 356 371 383 394 404 414 424 434 442 448 456 463 468 474 480 484 489 493 497 500 503 506 508 511 479 430 387 345 310 279 251 229 210 193 178 164 150 138 127 119 110 102 94 86 80 74 69 65 60 56 53 49 46 42
6.4m pools + derived: 175 178 180 184 190 200 210 220 230 241 255 265 278 291 303 315 325 334 344 355 366 376 386 394 403 412 420 426 434 441 438 426 413 399 384 370 355 339 324 310 295 280 265 253 241 229 217 205 196 186 177 167 157 149 140 133 126 120 112 106
6.4m pools + storage only: 208 226 247 266 283 305 326 343 359 371 384 395 405 414 426 434 441 450 456 465 472 476 483 486 491 494 498 502 505 506 489 445 406 367 334 302 273 250 230 211 194 178 164 151 139 128 119 110 102 95 88 82 77 71 67 62 58 55 51 48

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools: L1 difference 103.8 % of the reference's storage
- 25.6m pools + derived: L1 difference 126.5 % of the reference's storage
- 25.6m pools + storage only: L1 difference 106.9 % of the reference's storage
- 6.4m pools: L1 difference 37.8 % of the reference's storage
- 6.4m pools + derived: L1 difference 41.8 % of the reference's storage
- 6.4m pools + storage only: L1 difference 33.9 % of the reference's storage
