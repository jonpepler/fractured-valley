
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 7327 | 2803 | 1407 | 0.88 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 8 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1576 | 2665 | 4593.0 | 0.034 | 1597 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived |
|---|---|
| 1 | 755 |
| 2 | 416 |
| 5 | 209 |
| 10 | 161 |
| 15 | 187 |
| 20 | 304 |
| 25 | 360 |
| 30 | 420 |
| 35 | 447 |
| 40 | 484 |
| 45 | 354 |
| 50 | 259 |
| 55 | 188 |
| 60 | 128 |
| 65 | 94 |
| 70 | 69 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6570 | +0.6 % | 6197 | -15.1 % | 3509 | +41.5 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -11.1 % | +0.6 % | -15.1 % | +27.4 % | +41.5 % | 53.3 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +2.1 % | -17.3 % | +9.4 % | 1567 m³ against 1333 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 53.3 % | 34.8 % | 24.7 % |
reference response per minute from the rain's start: 3 8 17 29 45 62 80 99 120 142 167 190 211 231 251 271 292 313 333 353 372 389 404 417 429 439 449 457 464 470 468 456 437 418 397 377 355 334 314 294 274 256 239 223 208 193 180 167 156 145 135 126 117 109 102 95 88 82 77 72
25.6m pools + derived response: 10 26 42 57 73 101 143 188 215 222 252 267 293 305 300 300 358 354 356 375 387 387 416 406 411 438 441 420 467 455 433 375 362 357 331 303 286 276 258 240 223 208 197 179 172 157 147 140 126 115 109 100 96 88 83 78 73 68 64 59

## Outflow per minute from the rain's start, m³
reference: 212 202 196 194 198 204 212 221 233 247 265 281 296 310 325 340 356 373 390 406 421 435 447 458 467 475 483 488 494 498 494 481 461 440 418 396 374 352 330 309 289 271 253 236 220 205 191 177 166 155 144 134 125 117 109 102 95 89 84 78
25.6m pools + derived: 168 171 174 179 187 209 242 282 302 304 329 340 361 369 360 358 411 405 405 420 429 427 453 442 447 472 473 450 496 484 460 401 387 381 354 325 310 297 278 259 241 225 214 195 188 173 163 155 139 128 121 112 107 98 94 88 83 78 73 69

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 53.3 % of the reference's storage
