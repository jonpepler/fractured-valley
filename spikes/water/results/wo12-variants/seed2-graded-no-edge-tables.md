
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 7327 | 2846 | 1425 | 0.90 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 9 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1921 | 2186 | 3387.3 | 0.031 | 965 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived |
|---|---|
| 1 | 781 |
| 2 | 427 |
| 5 | 209 |
| 10 | 167 |
| 15 | 253 |
| 20 | 321 |
| 25 | 371 |
| 30 | 447 |
| 35 | 471 |
| 40 | 505 |
| 45 | 330 |
| 50 | 232 |
| 55 | 172 |
| 60 | 112 |
| 65 | 81 |
| 70 | 61 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6910 | +5.8 % | 5723 | -21.6 % | 3203 | +29.2 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -9.7 % | +5.8 % | -21.6 % | +16.8 % | +29.2 % | 47.4 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +8.2 % | -24.3 % | -1.9 % | 1287 m³ against 1333 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 47.4 % | 33.8 % | 23.9 % |
reference response per minute from the rain's start: 3 8 17 29 45 62 80 99 120 142 167 190 211 231 251 271 292 313 333 353 372 389 404 417 429 439 449 457 464 470 468 456 437 418 397 377 355 334 314 294 274 256 239 223 208 193 180 167 156 145 135 126 117 109 102 95 88 82 77 72
25.6m pools + derived response: 17 42 73 108 138 159 178 205 238 238 261 289 311 327 310 332 361 384 393 404 416 422 434 448 438 452 456 453 460 477 448 397 361 330 306 286 267 246 227 213 195 181 170 167 157 137 122 112 106 99 95 86 80 74 70 66 61 56 52 52

## Outflow per minute from the rain's start, m³
reference: 212 202 196 194 198 204 212 221 233 247 265 281 296 310 325 340 356 373 390 406 421 435 447 458 467 475 483 488 494 498 494 481 461 440 418 396 374 352 330 309 289 271 253 236 220 205 191 177 166 155 144 134 125 117 109 102 95 89 84 78
25.6m pools + derived: 169 184 203 231 253 269 280 299 326 321 337 361 378 390 371 387 411 432 439 447 457 461 470 482 471 485 488 484 489 505 474 423 387 354 330 309 290 268 248 232 214 201 190 183 172 152 137 127 121 112 107 98 92 86 81 75 71 66 62 61

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 47.4 % of the reference's storage
