
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools | 8660 | 3527 | 1764 | 0.81 |
| 25.6m pools + derived | 8660 | 2459 | 1298 | 1.00 |
| 25.6m pools + storage only | 8660 | 3273 | 1659 | 0.90 |
| 6.4m pools | 8660 | 3231 | 1624 | 0.86 |
| 6.4m pools + derived | 8660 | 2540 | 1307 | 0.95 |
| 6.4m pools + storage only | 8660 | 3202 | 1613 | 0.86 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 8 |
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 7 |
| 25.6m pools + storage only | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 7 |
| 6.4m pools | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 10 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 11 |
| 6.4m pools + storage only | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 11 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools | 1600 | 2193 | 1915 | 2787.9 | 0.029 | 1085 |
| 25.6m pools + derived | 1600 | 1811 | 2319 | 3258.7 | 0.028 | 1085 |
| 25.6m pools + storage only | 1600 | 1835 | 2289 | 2666.0 | 0.023 | 1085 |
| 6.4m pools | 25600 | 8513 | 493 | 2928.3 | 1.899 | 1075 |
| 6.4m pools + derived | 25600 | 7371 | 570 | 4523.9 | 2.541 | 1075 |
| 6.4m pools + storage only | 25600 | 7572 | 555 | 3802.8 | 2.194 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools | 25.6m pools + derived | 25.6m pools + storage only | 6.4m pools | 6.4m pools + derived | 6.4m pools + storage only |
|---|---|---|---|---|---|---|
| 1 | 937 | 880 | 918 | 823 | 736 | 816 |
| 2 | 387 | 235 | 368 | 348 | 276 | 347 |
| 5 | 285 | 171 | 244 | 272 | 192 | 268 |
| 10 | 231 | 150 | 216 | 216 | 174 | 214 |
| 15 | 364 | 198 | 351 | 319 | 190 | 300 |
| 20 | 428 | 267 | 411 | 393 | 240 | 381 |
| 25 | 473 | 335 | 477 | 444 | 303 | 431 |
| 30 | 502 | 396 | 501 | 478 | 355 | 471 |
| 35 | 508 | 437 | 508 | 497 | 402 | 495 |
| 40 | 518 | 480 | 513 | 511 | 441 | 508 |
| 45 | 277 | 375 | 285 | 311 | 383 | 322 |
| 50 | 155 | 282 | 167 | 190 | 309 | 199 |
| 55 | 97 | 203 | 107 | 125 | 241 | 131 |
| 60 | 51 | 151 | 59 | 85 | 187 | 90 |
| 65 | 30 | 112 | 39 | 58 | 142 | 62 |
| 70 | 16 | 84 | 24 | 42 | 107 | 44 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools | 7569 | +17.5 % | 4004 | -41.9 % | 3382 | -10.3 % | exact (ledger 0 every minute) |
| 25.6m pools + derived | 6274 | -2.6 % | 6814 | -1.1 % | 5236 | +38.9 % | exact (ledger 0 every minute) |
| 25.6m pools + storage only | 7569 | +17.5 % | 4296 | -37.6 % | 3578 | -5.1 % | exact (ledger 0 every minute) |
| 6.4m pools | 7300 | +13.3 % | 4936 | -28.4 % | 3598 | -4.5 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 5720 | -11.2 % | 7516 | +9.1 % | 5216 | +38.4 % | exact (ledger 0 every minute) |
| 6.4m pools + storage only | 7228 | +12.2 % | 5123 | -25.6 % | 3719 | -1.3 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools | +7.1 % | +17.5 % | -41.9 % | -4.1 % | -10.3 % | 49.9 % |
| 25.6m pools + derived | -25.3 % | -2.6 % | -1.1 % | +16.8 % | +38.9 % | 55.9 % |
| 25.6m pools + storage only | -0.6 % | +17.5 % | -37.6 % | -5.6 % | -5.1 % | 45.3 % |
| 6.4m pools | -1.9 % | +13.3 % | -28.4 % | -6.2 % | -4.5 % | 38.3 % |
| 6.4m pools + derived | -22.9 % | -11.2 % | +9.1 % | +18.4 % | +38.4 % | 42.4 % |
| 6.4m pools + storage only | -2.8 % | +12.2 % | -25.6 % | -3.7 % | -1.3 % | 35.8 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools | +27.1 % | -39.2 % | -35.3 % | 409 m³ against 1740 |
| 25.6m pools + derived | -3.0 % | -2.7 % | +4.9 % | 1926 m³ against 1740 |
| 25.6m pools + storage only | +25.0 % | -36.2 % | -30.2 % | 602 m³ against 1740 |
| 6.4m pools | +17.8 % | -28.1 % | -21.7 % | 923 m³ against 1740 |
| 6.4m pools + derived | -14.0 % | +8.7 % | +16.4 % | 2357 m³ against 1740 |
| 6.4m pools + storage only | +16.4 % | -25.4 % | -18.7 % | 1035 m³ against 1740 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools | 49.9 % | 33.2 % | 36.4 % |
| 25.6m pools + derived | 55.9 % | 36.8 % | 25.6 % |
| 25.6m pools + storage only | 45.3 % | 31.9 % | 31.9 % |
| 6.4m pools | 38.3 % | 24.4 % | 23.0 % |
| 6.4m pools + derived | 42.4 % | 24.5 % | 21.2 % |
| 6.4m pools + storage only | 35.8 % | 24.2 % | 20.3 % |
reference response per minute from the rain's start: 3 11 24 39 56 77 98 119 140 162 184 208 229 251 270 289 306 323 337 351 363 375 386 397 406 416 424 432 439 447 445 433 416 396 374 353 331 309 289 269 251 234 218 203 189 176 164 153 143 134 125 117 109 102 96 90 84 79 74 70
25.6m pools response: 58 101 142 186 222 251 280 299 310 340 363 383 399 416 426 436 448 454 463 474 477 481 488 492 493 498 507 508 506 508 446 393 341 305 270 245 216 192 172 152 135 122 112 107 94 82 72 63 55 49 44 41 37 34 29 25 23 21 17 15
25.6m pools + derived response: 12 32 46 63 79 94 108 131 154 173 192 205 229 247 263 277 293 307 322 340 351 362 373 379 392 405 415 425 435 443 424 410 386 371 348 328 310 299 272 260 243 227 215 199 186 181 167 154 146 137 128 119 113 106 100 100 92 85 78 74
25.6m pools + storage only response: 20 66 123 171 209 230 261 287 310 323 345 376 383 391 419 430 440 447 455 463 470 476 479 483 484 486 493 503 509 497 462 403 361 318 273 242 213 196 181 159 143 127 113 105 102 88 77 69 61 55 51 46 42 40 36 34 30 27 24 22
6.4m pools response: 24 65 101 138 173 202 229 253 275 294 313 329 347 363 377 390 402 410 421 431 439 445 452 458 464 469 473 479 483 487 458 409 367 327 294 264 238 215 194 178 162 148 136 126 116 108 99 92 85 78 72 67 62 57 53 50 46 43 40 37
6.4m pools + derived response: 6 15 22 32 45 61 78 93 109 126 146 163 181 200 218 234 247 262 277 291 304 318 331 343 355 367 376 386 395 404 402 393 382 370 356 343 330 315 302 289 274 261 247 236 225 213 202 191 183 174 165 156 147 139 131 124 118 112 105 99
6.4m pools + storage only response: 12 51 89 119 153 186 216 241 263 282 301 318 333 349 363 375 389 400 413 424 432 441 449 455 462 468 472 478 482 484 463 415 374 335 304 276 249 225 204 186 169 156 144 132 121 112 104 96 89 82 76 71 65 61 57 53 50 46 43 40

## Outflow per minute from the rain's start, m³
reference: 225 220 219 220 225 234 243 253 264 277 292 308 323 338 352 365 377 389 399 409 418 426 434 441 449 455 461 467 473 478 475 461 442 421 398 375 352 330 308 288 268 250 234 218 203 190 177 166 155 145 136 127 119 112 105 98 92 87 82 77
25.6m pools: 268 295 319 344 364 379 397 409 412 428 440 450 458 469 473 479 489 491 495 502 502 504 507 508 508 512 519 519 516 518 455 401 349 312 277 251 221 197 176 155 138 125 114 109 97 84 74 65 57 51 46 42 39 35 30 26 24 21 18 16
25.6m pools + derived: 156 168 177 187 198 209 220 237 253 267 281 289 308 321 335 345 358 368 381 396 405 414 423 427 437 448 457 465 473 480 458 441 417 400 375 354 334 322 296 282 263 247 233 217 203 197 182 170 161 151 142 132 126 118 112 111 102 96 88 84
25.6m pools + storage only: 219 257 298 330 351 358 379 397 412 411 425 450 453 455 477 484 488 490 497 501 505 506 506 507 508 507 512 520 525 513 478 418 374 331 285 252 222 205 190 167 151 135 120 111 107 94 82 73 66 59 54 49 45 43 39 37 33 29 26 24
6.4m pools: 224 251 273 296 319 338 354 369 382 393 404 414 425 436 444 452 459 464 471 478 482 486 490 494 497 500 503 505 508 511 480 430 387 345 311 280 253 229 208 190 174 160 147 136 125 116 107 99 92 85 79 73 68 63 58 55 51 48 45 42
6.4m pools + derived: 175 179 180 184 190 201 210 220 230 240 254 264 277 290 303 314 323 334 345 355 365 375 385 393 402 411 419 426 433 441 436 425 413 398 383 369 354 338 324 309 294 280 265 253 241 229 217 206 197 187 178 168 158 150 142 134 127 121 114 107
6.4m pools + storage only: 212 236 260 277 300 322 341 357 370 381 393 403 411 422 431 438 447 456 464 471 476 481 487 491 495 499 502 505 507 508 485 436 394 353 322 293 265 239 218 199 182 167 154 142 131 121 112 105 97 90 83 77 72 67 62 58 55 51 47 44

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools: L1 difference 49.9 % of the reference's storage
- 25.6m pools + derived: L1 difference 55.9 % of the reference's storage
- 25.6m pools + storage only: L1 difference 45.3 % of the reference's storage
- 6.4m pools: L1 difference 38.3 % of the reference's storage
- 6.4m pools + derived: L1 difference 42.4 % of the reference's storage
- 6.4m pools + storage only: L1 difference 35.8 % of the reference's storage
