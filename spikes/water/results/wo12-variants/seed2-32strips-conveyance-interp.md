
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 7327 | 2807 | 1409 | 0.88 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 6 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1510 | 2781 | 2545.4 | 0.018 | 1085 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived |
|---|---|
| 1 | 757 |
| 2 | 417 |
| 5 | 210 |
| 10 | 161 |
| 15 | 190 |
| 20 | 272 |
| 25 | 364 |
| 30 | 402 |
| 35 | 478 |
| 40 | 501 |
| 45 | 356 |
| 50 | 260 |
| 55 | 186 |
| 60 | 130 |
| 65 | 94 |
| 70 | 68 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6694 | +2.5 % | 6274 | -14.0 % | 3598 | +45.1 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -11.0 % | +2.5 % | -14.0 % | +31.2 % | +45.1 % | 56.4 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +5.1 % | -14.7 % | +6.5 % | 1493 m³ against 1333 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 56.4 % | 41.5 % | 21.8 % |
reference response per minute from the rain's start: 3 8 17 29 45 62 80 99 120 142 167 190 211 231 251 271 292 313 333 353 372 389 404 417 429 439 449 457 464 470 468 456 437 418 397 377 355 334 314 294 274 256 239 223 208 193 180 167 156 145 135 126 117 109 102 95 88 82 77 72
25.6m pools + derived response: 10 24 42 56 77 105 121 147 156 191 205 233 258 282 304 322 336 355 357 362 386 419 424 425 446 455 451 456 477 476 459 404 372 354 336 319 299 282 269 244 226 213 200 183 174 166 148 143 130 120 110 101 97 91 86 80 74 69 64 61

## Outflow per minute from the rain's start, m³
reference: 212 202 196 194 198 204 212 221 233 247 265 281 296 310 325 340 356 373 390 406 421 435 447 458 467 475 483 488 494 498 494 481 461 440 418 396 374 352 330 309 289 271 253 236 220 205 191 177 166 155 144 134 125 117 109 102 95 89 84 78
25.6m pools + derived: 161 172 175 180 190 213 221 240 243 272 280 303 324 343 364 376 387 403 401 402 424 456 459 459 478 485 479 483 503 501 483 427 394 375 356 338 317 299 285 260 241 227 213 196 186 177 159 154 140 130 120 110 107 100 94 88 82 76 71 68

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 56.4 % of the reference's storage
