
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 7327 | 2459 | 1628 | 1.32 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 7 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1532 | 2742 | 3117.8 | 0.023 | 829 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived |
|---|---|
| 1 | 751 |
| 2 | 414 |
| 5 | 193 |
| 10 | 81 |
| 15 | 101 |
| 20 | 180 |
| 25 | 279 |
| 30 | 376 |
| 35 | 430 |
| 40 | 473 |
| 45 | 367 |
| 50 | 265 |
| 55 | 183 |
| 60 | 126 |
| 65 | 93 |
| 70 | 70 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6046 | -7.4 % | 6296 | -13.7 % | 5915 | +138.5 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -22.0 % | -7.4 % | -13.7 % | +110.6 % | +138.5 % | 175.9 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +0.4 % | -10.2 % | +21.9 % | 1876 m³ against 1333 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 175.9 % | 125.3 % | 55.3 % |
reference response per minute from the rain's start: 3 8 17 29 45 62 80 99 120 142 167 190 211 231 251 271 292 313 333 353 372 389 404 417 429 439 449 457 464 470 468 456 437 418 397 377 355 334 314 294 274 256 239 223 208 193 180 167 156 145 135 126 117 109 102 95 88 82 77 72
25.6m pools + derived response: 7 16 31 44 59 73 87 106 128 153 175 195 218 234 260 288 308 325 347 364 380 391 401 407 420 432 441 447 459 465 452 428 403 381 361 341 322 299 277 261 240 226 208 192 180 165 153 147 134 124 115 108 103 96 91 85 80 77 72 69

## Outflow per minute from the rain's start, m³
reference: 212 202 196 194 198 204 212 221 233 247 265 281 296 310 325 340 356 373 390 406 421 435 447 458 467 475 483 488 494 498 494 481 461 440 418 396 374 352 330 309 289 271 253 236 220 205 191 177 166 155 144 134 125 117 109 102 95 89 84 78
25.6m pools + derived: 77 81 85 93 101 111 123 138 158 180 200 218 240 255 279 305 324 340 361 376 392 402 411 417 430 442 450 457 467 473 459 434 410 387 367 347 327 304 281 265 244 229 211 196 183 168 156 150 137 126 117 110 105 98 93 86 82 79 74 70

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 175.9 % of the reference's storage
