
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 6.4m pools + derived | 7327 | 2652 | 1329 | 0.86 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 6.4m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 9 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 6.4m pools + derived | 25600 | 6037 | 696 | 2753.8 | 1.267 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 6.4m pools + derived |
|---|---|
| 1 | 569 |
| 2 | 411 |
| 5 | 215 |
| 10 | 168 |
| 15 | 177 |
| 20 | 226 |
| 25 | 304 |
| 30 | 369 |
| 35 | 429 |
| 40 | 467 |
| 45 | 398 |
| 50 | 309 |
| 55 | 230 |
| 60 | 175 |
| 65 | 132 |
| 70 | 102 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 6.4m pools + derived | 6016 | -7.9 % | 7474 | +2.4 % | 3677 | +48.3 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 6.4m pools + derived | -15.9 % | -7.9 % | +2.4 % | +28.1 % | +48.3 % | 51.5 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 6.4m pools + derived | -10.0 % | +2.3 % | +24.6 % | 1943 m³ against 1333 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 6.4m pools + derived | 51.5 % | 28.7 % | 29.4 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 2069 | 2019 | -2.4 % |
| 2 | 1072 | 1143 | +6.7 % |
| 3 | 883 | 936 | +6.1 % |
| 4 | 610 | 654 | +7.2 % |
| 5 | 3591 | 4238 | +18.0 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 115 | 171 | +48.8 % |
| 2 | 221 | 296 | +34.3 % |
| 3 | 383 | 447 | +16.5 % |
| 4 | 724 | 770 | +6.4 % |
| 5 | 6782 | 7307 | +7.8 % |
reference response per minute from the rain's start: 3 8 17 29 45 62 80 99 120 142 167 190 211 231 251 271 292 313 333 353 372 389 404 417 429 439 449 457 464 470 468 456 437 418 397 377 355 334 314 294 274 256 239 223 208 193 180 167 156 145 135 126 117 109 102 95 88 82 77 72
6.4m pools + derived response: 5 11 18 28 42 57 71 85 102 122 142 165 188 208 227 244 259 275 295 311 329 345 360 373 386 398 408 419 428 436 432 421 406 390 375 359 343 327 310 291 276 262 246 231 217 206 194 183 176 165 156 148 140 133 125 118 113 107 102 96

## Outflow per minute from the rain's start, m³
reference: 212 202 196 194 198 204 212 221 233 247 265 281 296 310 325 340 356 373 390 406 421 435 447 458 467 475 483 488 494 498 494 481 461 440 418 396 374 352 330 309 289 271 253 236 220 205 191 177 166 155 144 134 125 117 109 102 95 89 84 78
6.4m pools + derived: 167 167 167 171 177 185 193 201 212 226 241 258 275 291 304 317 328 341 356 369 383 397 408 418 429 438 446 455 462 467 462 448 432 414 398 381 363 346 328 309 293 277 261 245 230 218 206 194 186 175 166 157 148 140 132 125 119 114 108 102

## Storage per 25.6 m block at the end, against the reference
- 6.4m pools + derived: L1 difference 51.5 % of the reference's storage
