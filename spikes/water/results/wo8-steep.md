
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools | 69836 | 50718 | 26231 | 5.23 |
| 25.6m pools + derived | 69836 | 49567 | 25706 | 5.35 |
| 25.6m pools + storage only | 69836 | 50533 | 26152 | 5.26 |
| 6.4m pools | 69836 | 47114 | 24535 | 5.74 |
| 6.4m pools + derived | 69836 | 45617 | 23797 | 5.83 |
| 6.4m pools + storage only | 69836 | 47064 | 24511 | 5.74 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools | 10045 | 8393 | 1653 | 443 | 0 | 1090 | 2892 | 42 |
| 25.6m pools + derived | 10022 | 8393 | 1629 | 443 | 0 | 1451 | 2892 | 66 |
| 25.6m pools + storage only | 10018 | 8393 | 1626 | 443 | 0 | 1362 | 2892 | 56 |
| 6.4m pools | 10035 | 8393 | 1642 | 443 | 0 | 92684 | 2892 | 11 |
| 6.4m pools + derived | 10022 | 8393 | 1630 | 443 | 0 | 117809 | 2892 | 12 |
| 6.4m pools + storage only | 10026 | 8393 | 1633 | 443 | 0 | 120362 | 2892 | 11 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools | 1600 | 2650 | 1585 | 1971.9 | 0.025 | 829 |
| 25.6m pools + derived | 1600 | 2322 | 1809 | 2289.7 | 0.025 | 829 |
| 25.6m pools + storage only | 1600 | 2372 | 1771 | 1993.1 | 0.023 | 829 |
| 6.4m pools | 25600 | 9985 | 421 | 707.9 | 0.539 | 819 |
| 6.4m pools + derived | 25600 | 9463 | 444 | 805.4 | 0.581 | 819 |
| 6.4m pools + storage only | 25600 | 10032 | 419 | 719.0 | 0.550 | 819 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools | 25.6m pools + derived | 25.6m pools + storage only | 6.4m pools | 6.4m pools + derived | 6.4m pools + storage only |
|---|---|---|---|---|---|---|
| 1 | 15523 | 14964 | 15439 | 13388 | 12701 | 13363 |
| 2 | 11451 | 10860 | 11453 | 11122 | 10426 | 11110 |
| 5 | 3325 | 3337 | 3315 | 3109 | 3126 | 3107 |
| 10 | 1304 | 1329 | 1305 | 1358 | 1367 | 1358 |
| 15 | 616 | 604 | 584 | 747 | 766 | 733 |
| 20 | 456 | 387 | 416 | 540 | 501 | 501 |
| 25 | 427 | 331 | 399 | 474 | 417 | 441 |
| 30 | 442 | 343 | 417 | 453 | 394 | 428 |
| 35 | 465 | 388 | 435 | 448 | 400 | 429 |
| 40 | 465 | 419 | 457 | 459 | 412 | 441 |
| 45 | 229 | 327 | 252 | 276 | 331 | 302 |
| 50 | 160 | 220 | 181 | 193 | 253 | 212 |
| 55 | 98 | 173 | 114 | 145 | 193 | 156 |
| 60 | 65 | 121 | 75 | 109 | 151 | 118 |
| 65 | 55 | 86 | 63 | 83 | 118 | 91 |
| 70 | 40 | 71 | 47 | 64 | 94 | 69 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools | 6781 | +2.4 % | 3908 | -41.4 % | 15253 | -7.0 % | exact (ledger 0 every minute) |
| 25.6m pools + derived | 5559 | -16.0 % | 5640 | -15.4 % | 16570 | +1.1 % | exact (ledger 0 every minute) |
| 25.6m pools + storage only | 6413 | -3.1 % | 4423 | -33.7 % | 15763 | -3.8 % | exact (ledger 0 every minute) |
| 6.4m pools | 6799 | +2.7 % | 5064 | -24.1 % | 16320 | -0.5 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 6022 | -9.0 % | 6340 | -4.9 % | 17564 | +7.1 % | exact (ledger 0 every minute) |
| 6.4m pools + storage only | 6476 | -2.2 % | 5462 | -18.1 % | 16664 | +1.6 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools | +11.4 % | +2.4 % | -41.4 % | +24.6 % | -7.0 % | 24.8 % |
| 25.6m pools + derived | +8.8 % | -16.0 % | -15.4 % | +25.6 % | +1.1 % | 19.3 % |
| 25.6m pools + storage only | +11.0 % | -3.1 % | -33.7 % | +26.6 % | -3.8 % | 23.0 % |
| 6.4m pools | +3.4 % | +2.7 % | -24.1 % | +9.1 % | -0.5 % | 16.5 % |
| 6.4m pools + derived | +0.2 % | -9.0 % | -4.9 % | +7.6 % | +7.1 % | 12.9 % |
| 6.4m pools + storage only | +3.3 % | -2.2 % | -18.1 % | +10.9 % | +1.6 % | 16.6 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools | +33.3 % | -36.7 % | -2.6 % | 4674 m³ against 5100 |
| 25.6m pools + derived | -2.6 % | -7.9 % | +4.3 % | 5799 m³ against 5100 |
| 25.6m pools + storage only | +23.3 % | -27.7 % | +0.4 % | 5166 m³ against 5100 |
| 6.4m pools | +13.0 % | -25.3 % | +2.0 % | 5435 m³ against 5100 |
| 6.4m pools + derived | -14.6 % | -5.3 % | +7.9 % | 6402 m³ against 5100 |
| 6.4m pools + storage only | +5.1 % | -17.9 % | +4.1 % | 5765 m³ against 5100 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools | 24.8 % | 6.6 % | 18.8 % |
| 25.6m pools + derived | 19.3 % | 5.0 % | 14.8 % |
| 25.6m pools + storage only | 23.0 % | 6.0 % | 17.6 % |
| 6.4m pools | 16.5 % | 3.0 % | 13.7 % |
| 6.4m pools + derived | 12.9 % | 1.5 % | 11.5 % |
| 6.4m pools + storage only | 16.6 % | 2.9 % | 13.8 % |
reference response per minute from the rain's start: 3 7 12 20 30 43 60 76 94 113 126 140 154 169 187 203 220 234 247 259 270 279 287 296 304 312 320 327 334 342 341 330 314 298 282 267 251 235 220 207 195 183 173 162 153 145 137 130 124 117 111 106 101 96 90 86 81 77 73 70
25.6m pools response: 16 27 36 50 72 97 107 124 165 192 214 244 254 264 279 296 314 332 345 358 370 381 390 390 398 406 414 419 415 419 369 280 231 216 196 178 160 154 147 135 119 107 96 86 79 71 64 58 52 50 54 53 49 45 43 39 37 35 32 30
25.6m pools + derived response: 3 9 12 19 25 37 47 51 74 93 112 126 140 154 150 166 182 199 211 232 253 270 287 303 316 329 334 338 348 359 352 334 315 294 282 261 240 217 198 185 174 166 168 157 145 134 124 115 106 99 91 85 80 74 68 64 59 55 51 56
25.6m pools + storage only response: 6 12 16 24 35 56 66 96 116 146 175 194 206 221 243 263 279 296 315 327 341 353 362 365 367 372 385 389 400 409 385 335 296 245 216 200 181 166 156 154 142 126 114 103 93 85 77 71 64 58 53 48 55 53 49 46 43 40 38 36
6.4m pools response: 5 11 17 25 41 59 83 106 130 152 170 190 208 223 235 245 260 275 287 299 302 311 319 328 338 348 357 364 373 380 353 311 270 236 217 196 182 169 156 146 136 126 118 114 109 103 95 89 84 79 73 68 65 61 57 54 51 48 45 43
6.4m pools + derived response: 2 5 7 13 18 24 30 39 52 67 80 105 114 126 141 156 171 184 194 207 221 235 245 255 266 277 288 297 306 315 312 301 287 274 259 244 233 221 209 197 188 177 166 158 148 141 132 126 123 116 109 103 99 93 88 83 80 76 72 69
6.4m pools + storage only response: 2 7 11 18 25 35 53 72 93 111 134 152 173 186 202 220 235 249 261 274 279 290 299 310 318 327 335 342 351 361 353 323 293 267 242 223 204 190 175 164 153 142 132 123 120 113 107 99 93 87 81 77 72 68 65 61 57 54 51 48

## Outflow per minute from the rain's start, m³
reference: 1185 1050 941 847 769 708 656 614 576 548 522 501 485 472 465 458 455 450 447 443 441 439 437 436 435 435 435 435 436 438 432 416 396 376 356 336 317 298 281 265 250 237 224 211 200 190 180 172 164 156 148 142 135 129 123 117 111 106 102 97
25.6m pools: 1127 983 841 713 616 547 500 475 475 456 440 440 436 431 427 425 430 435 438 442 445 449 453 459 465 468 470 472 464 465 412 320 269 252 229 209 189 182 174 160 142 129 117 107 98 90 82 75 68 65 69 67 62 58 55 51 48 45 43 40
25.6m pools + derived: 1132 984 843 708 604 527 466 433 410 387 368 355 344 336 331 330 331 333 332 343 354 363 373 381 388 395 400 406 412 419 407 386 364 341 327 303 281 255 234 220 207 198 198 186 173 160 150 139 129 121 112 105 99 93 86 81 76 71 67 71
25.6m pools + storage only: 1111 972 824 693 584 510 460 449 429 416 406 396 388 394 399 399 401 405 413 417 422 426 428 433 435 437 445 445 452 457 430 378 336 283 252 234 213 196 185 181 168 151 137 125 114 105 96 89 82 75 69 64 70 67 63 59 56 52 49 47
6.4m pools: 1201 1058 938 833 747 682 630 593 563 540 521 508 495 484 474 465 459 457 454 453 450 448 446 446 448 450 452 454 457 459 428 381 336 298 276 253 237 221 206 193 180 168 158 152 145 138 129 122 115 109 104 98 93 88 83 78 74 71 67 64
6.4m pools + derived: 1208 1074 957 857 766 692 626 574 532 501 478 464 445 429 417 409 405 401 396 394 394 394 396 398 400 402 405 407 410 412 404 388 369 351 331 313 297 282 267 253 242 228 215 204 193 184 173 165 160 151 144 137 131 124 118 113 108 103 98 94
6.4m pools + storage only: 1198 1055 932 826 733 659 602 560 527 501 486 471 460 447 441 441 435 432 429 428 427 427 427 428 429 430 431 433 437 441 428 394 360 330 302 279 259 243 225 212 198 185 173 162 156 148 141 132 125 118 112 106 101 96 91 86 81 77 73 69

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools: L1 difference 24.8 % of the reference's storage
- 25.6m pools + derived: L1 difference 19.3 % of the reference's storage
- 25.6m pools + storage only: L1 difference 23.0 % of the reference's storage
- 6.4m pools: L1 difference 16.5 % of the reference's storage
- 6.4m pools + derived: L1 difference 12.9 % of the reference's storage
- 6.4m pools + storage only: L1 difference 16.6 % of the reference's storage
