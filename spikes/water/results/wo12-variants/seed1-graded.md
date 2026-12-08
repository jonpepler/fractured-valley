
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools | 8660 | 3783 | 1891 | 3.93 |
| 25.6m pools + derived | 8660 | 2618 | 1383 | 1.12 |
| 6.4m pools | 8660 | 3251 | 1634 | 0.86 |
| 6.4m pools + derived | 8660 | 2539 | 1306 | 0.95 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 7 |
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 7 |
| 6.4m pools | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 8 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 9 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools | 1600 | 2728 | 1540 | 2213.9 | 0.029 | 965 |
| 25.6m pools + derived | 1600 | 2376 | 1768 | 2476.7 | 0.028 | 965 |
| 6.4m pools | 25600 | 8403 | 500 | 1989.7 | 1.274 | 955 |
| 6.4m pools + derived | 25600 | 7408 | 567 | 2878.1 | 1.624 | 955 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools | 25.6m pools + derived | 6.4m pools | 6.4m pools + derived |
|---|---|---|---|---|
| 1 | 961 | 906 | 825 | 737 |
| 2 | 398 | 246 | 350 | 276 |
| 5 | 329 | 193 | 274 | 192 |
| 10 | 241 | 157 | 218 | 174 |
| 15 | 353 | 240 | 325 | 191 |
| 20 | 441 | 301 | 396 | 241 |
| 25 | 484 | 360 | 445 | 303 |
| 30 | 502 | 411 | 479 | 355 |
| 35 | 515 | 450 | 498 | 402 |
| 40 | 521 | 481 | 511 | 440 |
| 45 | 267 | 351 | 308 | 382 |
| 50 | 143 | 259 | 189 | 309 |
| 55 | 86 | 194 | 123 | 242 |
| 60 | 54 | 143 | 82 | 188 |
| 65 | 37 | 108 | 57 | 142 |
| 70 | 23 | 75 | 40 | 108 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools | 7629 | +18.4 % | 3904 | -43.3 % | 3132 | -16.9 % | exact (ledger 0 every minute) |
| 25.6m pools + derived | 6447 | +0.1 % | 6398 | -7.1 % | 4837 | +28.3 % | exact (ledger 0 every minute) |
| 6.4m pools | 7323 | +13.7 % | 4863 | -29.4 % | 3567 | -5.4 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 5712 | -11.3 % | 7515 | +9.1 % | 5224 | +38.6 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools | +14.9 % | +18.4 % | -43.3 % | -3.9 % | -16.9 % | 50.3 % |
| 25.6m pools + derived | -20.5 % | +0.1 % | -7.1 % | +10.4 % | +28.3 % | 49.9 % |
| 6.4m pools | -1.3 % | +13.7 % | -29.4 % | -6.5 % | -5.4 % | 39.1 % |
| 6.4m pools + derived | -22.9 % | -11.3 % | +9.1 % | +18.6 % | +38.6 % | 42.6 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools | +26.6 % | -42.0 % | -32.6 % | 513 m³ against 1740 |
| 25.6m pools + derived | +0.8 % | -10.1 % | +0.3 % | 1753 m³ against 1740 |
| 6.4m pools | +18.4 % | -29.2 % | -22.3 % | 900 m³ against 1740 |
| 6.4m pools + derived | -14.2 % | +8.6 % | +16.5 % | 2363 m³ against 1740 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools | 50.3 % | 26.7 % | 33.7 % |
| 25.6m pools + derived | 49.9 % | 31.2 % | 25.1 % |
| 6.4m pools | 39.1 % | 24.6 % | 23.6 % |
| 6.4m pools + derived | 42.6 % | 24.5 % | 21.6 % |
reference response per minute from the rain's start: 3 11 24 39 56 77 98 119 140 162 184 208 229 251 270 289 306 323 337 351 363 375 386 397 406 416 424 432 439 447 445 433 416 396 374 353 331 309 289 269 251 234 218 203 189 176 164 153 143 134 125 117 109 102 96 90 84 79 74 70
25.6m pools response: 61 99 143 185 220 255 285 302 335 360 379 395 410 422 432 442 452 458 458 466 470 477 484 489 492 497 501 504 506 508 438 385 333 293 258 234 200 174 152 135 119 106 101 92 80 72 66 59 53 50 46 41 38 38 34 33 29 26 23 21
25.6m pools + derived response: 20 39 59 86 115 134 149 166 179 206 229 247 264 280 292 300 317 322 342 359 368 370 391 398 407 418 424 435 440 445 420 393 366 344 323 307 288 268 252 236 222 207 193 180 174 163 153 143 136 126 118 109 102 96 93 85 78 72 68 63
6.4m pools response: 25 71 107 144 178 208 234 257 279 298 317 333 349 366 378 392 403 413 423 433 441 448 455 461 466 470 475 481 485 488 458 406 363 323 291 261 235 212 192 177 161 147 134 123 114 105 97 89 82 75 70 64 60 55 51 48 44 41 38 35
6.4m pools + derived response: 7 14 23 33 46 62 78 93 109 126 146 163 182 200 218 233 248 261 277 290 304 318 331 342 354 366 376 385 394 404 401 391 381 368 355 343 329 315 302 288 275 261 247 236 225 214 202 192 183 174 165 157 147 139 132 124 118 112 105 100

## Outflow per minute from the rain's start, m³
reference: 225 220 219 220 225 234 243 253 264 277 292 308 323 338 352 365 377 389 399 409 418 426 434 441 449 455 461 467 473 478 475 461 442 421 398 375 352 330 308 288 268 250 234 218 203 190 177 166 155 145 136 127 119 112 105 98 92 87 82 77
25.6m pools: 272 286 308 334 353 373 393 406 427 441 453 463 471 478 484 489 495 499 497 502 504 507 511 513 515 517 518 519 520 521 450 396 342 303 267 243 208 182 159 143 126 113 107 98 86 77 71 64 58 54 49 45 41 41 37 36 32 28 25 23
25.6m pools + derived: 174 186 198 218 240 253 263 275 282 301 318 330 341 352 360 363 378 379 396 411 418 419 437 441 450 459 465 473 476 481 454 425 396 374 351 334 314 293 276 259 245 230 215 201 194 183 172 161 154 143 134 125 117 111 108 99 92 85 80 75
6.4m pools: 228 260 281 304 325 343 359 373 385 396 407 416 426 437 445 454 460 466 473 479 483 488 492 496 498 501 504 507 510 511 479 426 382 340 308 277 250 227 206 189 172 158 144 133 123 114 105 97 89 82 76 71 66 61 57 53 49 46 43 40
6.4m pools + derived: 176 177 180 185 191 201 210 219 230 241 253 264 277 290 303 312 324 333 345 355 364 375 384 393 402 410 419 425 432 440 435 424 412 397 382 368 353 338 324 309 295 280 265 253 242 229 217 206 197 188 178 169 158 150 142 134 127 121 114 108

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools: L1 difference 50.3 % of the reference's storage
- 25.6m pools + derived: L1 difference 49.9 % of the reference's storage
- 6.4m pools: L1 difference 39.1 % of the reference's storage
- 6.4m pools + derived: L1 difference 42.6 % of the reference's storage
