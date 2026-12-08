
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 7327 | 2829 | 1418 | 0.88 |
| 6.4m pools + derived | 7327 | 2660 | 1333 | 0.86 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 9 |
| 6.4m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1720 | 2442 | 3672.9 | 0.030 | 965 |
| 6.4m pools + derived | 25600 | 6107 | 688 | 2988.5 | 1.391 | 955 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 766 | 569 |
| 2 | 418 | 412 |
| 5 | 211 | 216 |
| 10 | 166 | 169 |
| 15 | 247 | 176 |
| 20 | 326 | 225 |
| 25 | 402 | 304 |
| 30 | 463 | 369 |
| 35 | 500 | 428 |
| 40 | 513 | 467 |
| 45 | 321 | 398 |
| 50 | 216 | 309 |
| 55 | 153 | 231 |
| 60 | 106 | 175 |
| 65 | 72 | 132 |
| 70 | 52 | 102 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 7213 | +10.5 % | 5456 | -25.2 % | 3172 | +27.9 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 6018 | -7.8 % | 7483 | +2.6 % | 3667 | +47.9 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -10.3 % | +10.5 % | -25.2 % | +14.9 % | +27.9 % | 47.0 % |
| 6.4m pools + derived | -15.6 % | -7.8 % | +2.6 % | +28.0 % | +47.9 % | 50.9 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +13.5 % | -28.1 % | -4.7 % | 1216 m³ against 1333 |
| 6.4m pools + derived | -9.9 % | +2.5 % | +24.2 % | 1933 m³ against 1333 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 47.0 % | 35.5 % | 22.8 % |
| 6.4m pools + derived | 50.9 % | 28.7 % | 28.8 % |
reference response per minute from the rain's start: 3 8 17 29 45 62 80 99 120 142 167 190 211 231 251 271 292 313 333 353 372 389 404 417 429 439 449 457 464 470 468 456 437 418 397 377 355 334 314 294 274 256 239 223 208 193 180 167 156 145 135 126 117 109 102 95 88 82 77 72
25.6m pools + derived response: 16 37 66 92 131 169 197 214 223 245 282 281 297 332 342 350 384 399 409 420 440 444 455 465 467 473 480 484 484 485 460 402 350 323 297 279 253 231 212 196 186 172 165 154 136 122 112 106 97 92 83 77 71 65 61 56 52 51 47 45
6.4m pools + derived response: 5 11 18 28 41 56 71 84 101 120 141 165 187 207 227 246 261 277 296 311 328 345 359 374 386 399 408 420 428 436 434 424 409 392 376 360 344 327 310 292 276 263 247 231 218 206 194 183 175 166 156 148 140 132 125 118 112 108 102 96

## Outflow per minute from the rain's start, m³
reference: 212 202 196 194 198 204 212 221 233 247 265 281 296 310 325 340 356 373 390 406 421 435 447 458 467 475 483 488 494 498 494 481 461 440 418 396 374 352 330 309 289 271 253 236 220 205 191 177 166 155 144 134 125 117 109 102 95 89 84 78
25.6m pools + derived: 166 178 197 215 247 278 298 306 310 326 356 351 362 393 402 404 436 448 454 463 480 482 491 499 500 506 512 513 512 513 488 427 374 347 321 300 274 252 232 216 205 189 183 173 153 138 127 121 111 106 96 89 83 77 72 67 63 61 57 52
6.4m pools + derived: 168 167 168 171 176 185 192 200 211 225 239 257 274 290 304 318 330 341 356 369 383 396 408 419 428 439 446 455 462 467 463 451 434 416 398 382 364 346 328 309 292 278 261 245 231 218 206 194 185 175 165 156 148 140 132 124 119 113 107 102

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 47.0 % of the reference's storage
- 6.4m pools + derived: L1 difference 50.9 % of the reference's storage
