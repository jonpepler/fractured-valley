
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 7327 | 2458 | 1627 | 1.33 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1495 | 2809 | 4050.5 | 0.029 | 829 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived |
|---|---|
| 1 | 754 |
| 2 | 417 |
| 5 | 192 |
| 10 | 81 |
| 15 | 101 |
| 20 | 175 |
| 25 | 289 |
| 30 | 375 |
| 35 | 428 |
| 40 | 470 |
| 45 | 369 |
| 50 | 266 |
| 55 | 181 |
| 60 | 128 |
| 65 | 90 |
| 70 | 70 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6044 | -7.4 % | 6297 | -13.7 % | 5917 | +138.6 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -22.0 % | -7.4 % | -13.7 % | +110.6 % | +138.6 % | 175.9 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +0.4 % | -10.2 % | +21.9 % | 1876 m³ against 1333 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 175.9 % | 125.4 % | 55.3 % |
reference response per minute from the rain's start: 3 8 17 29 45 62 80 99 120 142 167 190 211 231 251 271 292 313 333 353 372 389 404 417 429 439 449 457 464 470 468 456 437 418 397 377 355 334 314 294 274 256 239 223 208 193 180 167 156 145 135 126 117 109 102 95 88 82 77 72
25.6m pools + derived response: 7 16 30 43 59 74 88 107 127 148 171 190 215 243 270 294 311 334 351 362 378 388 399 405 419 431 440 446 453 462 450 428 405 383 363 343 322 300 278 262 240 226 208 193 178 165 155 147 135 125 118 110 102 94 88 83 78 74 71 68

## Outflow per minute from the rain's start, m³
reference: 212 202 196 194 198 204 212 221 233 247 265 281 296 310 325 340 356 373 390 406 421 435 447 458 467 475 483 488 494 498 494 481 461 440 418 396 374 352 330 309 289 271 253 236 220 205 191 177 166 155 144 134 125 117 109 102 95 89 84 78
25.6m pools + derived: 77 80 84 92 101 112 124 139 156 175 196 213 237 264 289 311 327 349 365 375 390 399 410 414 428 440 449 456 462 470 457 435 411 389 369 349 327 305 282 266 244 229 211 196 181 168 158 149 137 128 120 112 104 96 90 85 80 76 73 70

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 175.9 % of the reference's storage
