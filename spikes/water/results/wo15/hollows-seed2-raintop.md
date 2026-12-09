
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 7327 | 2797 | 1404 | 0.88 |
| 6.4m pools + derived | 7327 | 2769 | 1388 | 0.84 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 11 |
| 6.4m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1501 | 2798 | 4256.0 | 0.030 | 1085 |
| 6.4m pools + derived | 25600 | 6037 | 696 | 2932.9 | 1.349 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 759 | 580 |
| 2 | 416 | 422 |
| 5 | 207 | 226 |
| 10 | 163 | 182 |
| 15 | 174 | 179 |
| 20 | 263 | 224 |
| 25 | 354 | 303 |
| 30 | 404 | 377 |
| 35 | 451 | 442 |
| 40 | 488 | 480 |
| 45 | 360 | 404 |
| 50 | 270 | 307 |
| 55 | 189 | 225 |
| 60 | 136 | 168 |
| 65 | 99 | 124 |
| 70 | 73 | 93 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6542 | +0.2 % | 6434 | -11.8 % | 3686 | +48.6 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 6159 | -5.7 % | 7400 | +1.4 % | 3471 | +40.0 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -11.3 % | +0.2 % | -11.8 % | +34.3 % | +48.6 % | 58.9 % |
| 6.4m pools + derived | -12.2 % | -5.7 % | +1.4 % | +24.5 % | +40.0 % | 43.2 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +2.4 % | -12.4 % | +9.9 % | 1578 m³ against 1333 |
| 6.4m pools + derived | -6.4 % | +2.0 % | +16.8 % | 1751 m³ against 1333 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 58.9 % | 41.5 % | 23.6 % |
| 6.4m pools + derived | 43.2 % | 28.8 % | 21.7 % |
reference response per minute from the rain's start: 3 8 17 29 45 62 80 99 120 142 167 190 211 231 251 271 292 313 333 353 372 389 404 417 429 439 449 457 464 470 468 456 437 418 397 377 355 334 314 294 274 256 239 223 208 193 180 167 156 145 135 126 117 109 102 95 88 82 77 72
25.6m pools + derived response: 8 25 39 47 61 85 118 134 182 182 207 225 243 272 294 311 309 337 375 363 381 389 395 390 419 447 463 493 459 463 431 409 385 362 340 317 305 289 279 254 233 218 208 189 177 173 156 147 141 126 118 110 102 98 91 85 81 75 71 66
6.4m pools + derived response: 5 11 19 28 40 57 70 83 101 122 143 166 188 210 231 250 267 284 305 324 342 361 376 391 403 415 426 435 444 453 450 438 419 402 384 367 349 330 311 292 276 260 244 228 214 201 189 180 170 160 150 141 133 125 118 112 105 99 94 88

## Outflow per minute from the rain's start, m³
reference: 212 202 196 194 198 204 212 221 233 247 265 281 296 310 325 340 356 373 390 406 421 435 447 458 467 475 483 488 494 498 494 481 461 440 418 396 374 352 330 309 289 271 253 236 220 205 191 177 166 155 144 134 125 117 109 102 95 89 84 78
25.6m pools + derived: 163 173 172 170 174 194 218 227 269 263 282 295 309 333 354 364 358 385 419 404 419 425 430 424 451 477 492 520 485 488 454 432 408 383 360 335 322 306 295 270 249 232 221 202 189 184 167 157 151 136 127 119 112 107 99 93 89 82 78 73
6.4m pools + derived: 179 177 176 175 179 187 193 200 210 224 238 255 272 289 303 318 332 345 362 377 392 408 420 432 442 451 460 467 473 480 476 462 442 423 404 386 367 347 327 307 290 274 256 240 225 211 199 189 178 168 158 149 140 132 124 118 111 105 99 93

## Small hollows (< 100 m³) and lake bodies at the end, m³ (work order 15)
- capacity of the small hollows: 1585 at 40 cm (the coarse grids'), 563 at 1.6 m (what the reference's ground resolves)
| grid | small hollows, with rain | without | bodies, with rain | without |
|---|---|---|---|---|
| 25.6m pools + derived | 1582 | 1436 | 102 | 102 |
| 6.4m pools + derived | 1562 | 1436 | 102 | 102 |

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 58.9 % of the reference's storage
- 6.4m pools + derived: L1 difference 43.2 % of the reference's storage
