
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 7327 | 2807 | 1409 | 0.88 |
| 6.4m pools + derived | 7327 | 2731 | 1368 | 0.84 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 8 |
| 6.4m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1600 | 2625 | 3617.9 | 0.028 | 1085 |
| 6.4m pools + derived | 25600 | 6232 | 674 | 3635.0 | 1.726 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 758 | 580 |
| 2 | 413 | 420 |
| 5 | 209 | 223 |
| 10 | 163 | 176 |
| 15 | 216 | 180 |
| 20 | 300 | 233 |
| 25 | 370 | 312 |
| 30 | 413 | 384 |
| 35 | 452 | 445 |
| 40 | 494 | 482 |
| 45 | 371 | 399 |
| 50 | 250 | 300 |
| 55 | 178 | 221 |
| 60 | 120 | 165 |
| 65 | 84 | 124 |
| 70 | 61 | 94 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6675 | +2.2 % | 6164 | -15.5 % | 3317 | +33.8 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 6227 | -4.6 % | 7302 | +0.1 % | 3477 | +40.2 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -11.0 % | +2.2 % | -15.5 % | +19.8 % | +33.8 % | 50.6 % |
| 6.4m pools + derived | -13.4 % | -4.6 % | +0.1 % | +23.2 % | +40.2 % | 44.2 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +4.8 % | -16.4 % | -4.5 % | 1221 m³ against 1333 |
| 6.4m pools + derived | -5.6 % | +0.2 % | +16.8 % | 1749 m³ against 1333 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 50.6 % | 41.2 % | 23.9 % |
| 6.4m pools + derived | 44.2 % | 28.7 % | 23.5 % |
reference response per minute from the rain's start: 3 8 17 29 45 62 80 99 120 142 167 190 211 231 251 271 292 313 333 353 372 389 404 417 429 439 449 457 464 470 468 456 437 418 397 377 355 334 314 294 274 256 239 223 208 193 180 167 156 145 135 126 117 109 102 95 88 82 77 72
25.6m pools + derived response: 12 32 63 83 102 147 168 179 206 219 239 276 283 297 311 332 345 371 379 373 380 379 406 417 420 453 470 483 452 470 477 424 378 364 351 331 309 285 270 234 211 201 186 175 165 152 146 130 119 110 100 94 87 81 75 70 65 61 56 54
6.4m pools + derived response: 5 12 20 29 43 60 73 88 109 130 153 177 198 218 238 256 272 291 311 329 348 365 380 393 405 416 425 434 444 452 448 434 415 396 377 360 341 322 301 284 270 252 236 222 209 196 185 176 166 156 148 140 131 124 117 112 105 99 94 88

## Outflow per minute from the rain's start, m³
reference: 212 202 196 194 198 204 212 221 233 247 265 281 296 310 325 340 356 373 390 406 421 435 447 458 467 475 483 488 494 498 494 481 461 440 418 396 374 352 330 309 289 271 253 236 220 205 191 177 166 155 144 134 125 117 109 102 95 89 84 78
25.6m pools + derived: 164 183 198 207 216 256 267 271 292 300 315 346 348 359 370 385 395 419 423 413 418 415 442 451 452 483 498 510 478 494 500 447 400 385 371 350 327 302 286 250 227 216 200 188 178 164 157 140 129 120 110 104 96 90 84 78 73 68 64 61
6.4m pools + derived: 174 173 173 174 180 188 195 203 218 233 250 267 283 297 312 326 338 353 369 384 399 414 425 435 445 454 461 468 475 482 476 460 439 418 399 380 360 340 319 300 285 266 250 235 221 208 196 187 175 165 156 148 139 131 124 118 111 105 100 94

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 50.6 % of the reference's storage
- 6.4m pools + derived: L1 difference 44.2 % of the reference's storage
