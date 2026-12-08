
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools | 7327 | 3630 | 1815 | 0.69 |
| 25.6m pools + derived | 7327 | 2797 | 1405 | 0.88 |
| 25.6m pools + storage only | 7327 | 3485 | 1745 | 0.78 |
| 6.4m pools | 7327 | 3199 | 1601 | 0.76 |
| 6.4m pools + derived | 7327 | 2652 | 1329 | 0.86 |
| 6.4m pools + storage only | 7327 | 3182 | 1593 | 0.76 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 7 |
| 25.6m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 7 |
| 25.6m pools + storage only | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 7 |
| 6.4m pools | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 10 |
| 6.4m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 10 |
| 6.4m pools + storage only | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools | 1600 | 1816 | 2313 | 2212.0 | 0.019 | 1085 |
| 25.6m pools + derived | 1600 | 1496 | 2807 | 2582.6 | 0.018 | 1085 |
| 25.6m pools + storage only | 1600 | 1591 | 2640 | 2116.9 | 0.016 | 1085 |
| 6.4m pools | 25600 | 6876 | 611 | 2230.7 | 1.169 | 1075 |
| 6.4m pools + derived | 25600 | 6037 | 696 | 3251.7 | 1.496 | 1075 |
| 6.4m pools + storage only | 25600 | 6527 | 643 | 2659.8 | 1.323 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools | 25.6m pools + derived | 25.6m pools + storage only | 6.4m pools | 6.4m pools + derived | 6.4m pools + storage only |
|---|---|---|---|---|---|---|
| 1 | 843 | 756 | 825 | 659 | 569 | 656 |
| 2 | 547 | 415 | 540 | 486 | 411 | 485 |
| 5 | 293 | 207 | 284 | 265 | 215 | 263 |
| 10 | 210 | 162 | 194 | 205 | 168 | 205 |
| 15 | 343 | 181 | 325 | 322 | 177 | 305 |
| 20 | 428 | 278 | 415 | 389 | 226 | 380 |
| 25 | 485 | 355 | 479 | 456 | 304 | 449 |
| 30 | 514 | 429 | 506 | 494 | 369 | 492 |
| 35 | 520 | 441 | 520 | 511 | 429 | 510 |
| 40 | 518 | 485 | 526 | 518 | 467 | 517 |
| 45 | 266 | 360 | 278 | 298 | 398 | 319 |
| 50 | 142 | 266 | 146 | 186 | 309 | 194 |
| 55 | 84 | 189 | 94 | 119 | 230 | 122 |
| 60 | 51 | 137 | 61 | 79 | 175 | 82 |
| 65 | 31 | 98 | 38 | 54 | 132 | 56 |
| 70 | 18 | 71 | 26 | 37 | 102 | 39 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools | 7705 | +18.0 % | 3810 | -47.8 % | 2136 | -13.8 % | exact (ledger 0 every minute) |
| 25.6m pools + derived | 6518 | -0.2 % | 6511 | -10.8 % | 3617 | +45.9 % | exact (ledger 0 every minute) |
| 25.6m pools + storage only | 7635 | +16.9 % | 4097 | -43.8 % | 2336 | -5.8 % | exact (ledger 0 every minute) |
| 6.4m pools | 7505 | +14.9 % | 4783 | -34.4 % | 2257 | -9.0 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 6016 | -7.9 % | 7474 | +2.4 % | 3677 | +48.3 % | exact (ledger 0 every minute) |
| 6.4m pools + storage only | 7487 | +14.7 % | 4999 | -31.5 % | 2302 | -7.2 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools | +15.1 % | +18.0 % | -47.8 % | +5.4 % | -13.8 % | 60.0 % |
| 25.6m pools + derived | -11.3 % | -0.2 % | -10.8 % | +31.5 % | +45.9 % | 56.5 % |
| 25.6m pools + storage only | +10.5 % | +16.9 % | -43.8 % | +7.6 % | -5.8 % | 55.1 % |
| 6.4m pools | +1.5 % | +14.9 % | -34.4 % | -7.1 % | -9.0 % | 49.9 % |
| 6.4m pools + derived | -15.9 % | -7.9 % | +2.4 % | +28.1 % | +48.3 % | 51.5 % |
| 6.4m pools + storage only | +0.9 % | +14.7 % | -31.5 % | -6.0 % | -7.2 % | 48.4 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools | +26.4 % | -45.8 % | -43.1 % | 263 m³ against 1333 |
| 25.6m pools + derived | +2.0 % | -11.3 % | +7.1 % | 1510 m³ against 1333 |
| 25.6m pools + storage only | +24.1 % | -42.8 % | -35.7 % | 449 m³ against 1333 |
| 6.4m pools | +19.2 % | -34.2 % | -29.1 % | 611 m³ against 1333 |
| 6.4m pools + derived | -10.0 % | +2.3 % | +24.6 % | 1943 m³ against 1333 |
| 6.4m pools + storage only | +18.8 % | -31.2 % | -27.5 % | 652 m³ against 1333 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools | 60.0 % | 42.7 % | 44.4 % |
| 25.6m pools + derived | 56.5 % | 41.5 % | 22.4 % |
| 25.6m pools + storage only | 55.1 % | 40.8 % | 38.0 % |
| 6.4m pools | 49.9 % | 31.3 % | 30.6 % |
| 6.4m pools + derived | 51.5 % | 28.7 % | 29.4 % |
| 6.4m pools + storage only | 48.4 % | 31.1 % | 28.7 % |
reference response per minute from the rain's start: 3 8 17 29 45 62 80 99 120 142 167 190 211 231 251 271 292 313 333 353 372 389 404 417 429 439 449 457 464 470 468 456 437 418 397 377 355 334 314 294 274 256 239 223 208 193 180 167 156 145 135 126 117 109 102 95 88 82 77 72
25.6m pools response: 33 116 168 198 225 253 282 304 330 359 384 398 413 427 443 456 466 474 479 488 490 493 497 505 506 508 508 510 508 508 462 366 323 280 261 229 205 180 158 139 127 114 106 94 83 74 67 60 57 50 44 40 36 34 31 28 25 23 21 17
25.6m pools + derived response: 9 25 42 54 68 85 98 127 160 197 235 242 239 261 296 316 313 333 350 387 388 384 416 432 409 424 454 440 462 461 480 421 381 365 340 327 312 296 277 250 237 219 209 193 177 172 157 146 142 127 117 109 101 96 90 84 79 74 69 64
25.6m pools + storage only response: 14 75 140 178 212 231 260 302 320 346 370 387 399 414 432 442 443 468 474 475 474 484 482 487 500 505 502 505 504 514 474 394 344 301 269 233 212 183 162 140 127 116 105 100 89 79 71 63 58 57 53 47 43 39 36 33 31 28 27 25
6.4m pools response: 16 59 113 158 185 210 234 258 281 299 320 341 360 379 395 408 420 433 443 452 459 466 473 478 483 487 490 492 495 498 473 417 359 317 284 259 233 214 193 176 161 148 135 123 112 104 95 87 80 73 68 62 59 54 50 47 43 39 37 33
6.4m pools + derived response: 5 11 18 28 42 57 71 85 102 122 142 165 188 208 227 244 259 275 295 311 329 345 360 373 386 398 408 419 428 436 432 421 406 390 375 359 343 327 310 291 276 262 246 231 217 206 194 183 176 165 156 148 140 133 125 118 113 107 102 96
6.4m pools + storage only response: 10 35 80 127 168 195 217 243 268 290 309 330 351 371 387 402 417 432 442 449 456 466 472 477 481 485 490 493 495 497 478 432 384 339 304 274 250 225 204 184 168 153 140 127 115 107 98 90 82 76 70 64 60 56 52 48 45 41 38 35

## Outflow per minute from the rain's start, m³
reference: 212 202 196 194 198 204 212 221 233 247 265 281 296 310 325 340 356 373 390 406 421 435 447 458 467 475 483 488 494 498 494 481 461 440 418 396 374 352 330 309 289 271 253 236 220 205 191 177 166 155 144 134 125 117 109 102 95 89 84 78
25.6m pools: 217 281 312 329 343 361 381 391 406 428 445 457 465 473 485 493 500 506 509 514 514 515 516 521 520 521 520 520 518 518 472 375 330 286 266 233 209 183 161 142 129 116 108 96 84 75 68 62 58 51 45 41 37 34 31 29 26 24 22 18
25.6m pools + derived: 164 171 175 177 181 194 198 220 247 278 311 312 305 323 355 369 362 381 394 429 426 421 452 466 441 454 483 467 487 485 504 444 404 386 360 346 330 312 293 266 252 234 222 205 189 184 168 156 152 137 127 118 110 105 98 92 87 82 76 71
25.6m pools + storage only: 190 229 278 306 325 338 355 388 398 415 433 448 456 465 479 484 482 504 508 506 502 511 506 510 520 522 518 519 517 526 485 404 354 311 278 241 220 191 169 146 133 121 110 105 94 83 75 67 62 61 56 50 45 41 38 36 33 30 29 26
6.4m pools: 205 235 275 307 322 335 350 364 378 389 403 417 431 445 456 465 473 482 488 494 498 502 506 509 511 513 515 515 516 518 492 434 375 332 298 272 245 225 204 186 170 156 143 130 119 111 101 93 85 79 73 67 63 58 54 51 46 43 40 37
6.4m pools + derived: 167 167 167 171 177 185 193 201 212 226 241 258 275 291 304 317 328 341 356 369 383 397 408 418 429 438 446 455 462 467 462 448 432 414 398 381 363 346 328 309 293 277 261 245 230 218 206 194 186 175 166 157 148 140 132 125 119 114 108 102
6.4m pools + storage only: 199 211 241 276 305 319 333 350 366 380 393 407 422 437 449 459 471 481 487 492 495 502 506 508 510 512 515 517 517 517 497 450 401 354 319 288 262 237 215 194 177 162 149 135 122 114 105 96 88 82 75 69 65 61 56 53 49 44 42 39

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools: L1 difference 60.0 % of the reference's storage
- 25.6m pools + derived: L1 difference 56.5 % of the reference's storage
- 25.6m pools + storage only: L1 difference 55.1 % of the reference's storage
- 6.4m pools: L1 difference 49.9 % of the reference's storage
- 6.4m pools + derived: L1 difference 51.5 % of the reference's storage
- 6.4m pools + storage only: L1 difference 48.4 % of the reference's storage
