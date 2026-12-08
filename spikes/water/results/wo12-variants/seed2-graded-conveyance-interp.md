
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 7327 | 2853 | 1429 | 0.90 |
| 6.4m pools + derived | 7327 | 2659 | 1332 | 0.86 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 7 |
| 6.4m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 12 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1913 | 2196 | 2815.0 | 0.026 | 965 |
| 6.4m pools + derived | 25600 | 6358 | 661 | 4687.0 | 2.270 | 955 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 777 | 572 |
| 2 | 426 | 413 |
| 5 | 211 | 216 |
| 10 | 168 | 168 |
| 15 | 249 | 181 |
| 20 | 318 | 232 |
| 25 | 400 | 307 |
| 30 | 444 | 373 |
| 35 | 489 | 431 |
| 40 | 501 | 468 |
| 45 | 329 | 396 |
| 50 | 229 | 306 |
| 55 | 165 | 228 |
| 60 | 109 | 173 |
| 65 | 78 | 131 |
| 70 | 58 | 101 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6986 | +7.0 % | 5670 | -22.3 % | 3157 | +27.3 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 6045 | -7.4 % | 7420 | +1.7 % | 3646 | +47.0 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -9.5 % | +7.0 % | -22.3 % | +15.2 % | +27.3 % | 46.6 % |
| 6.4m pools + derived | -15.7 % | -7.4 % | +1.7 % | +27.1 % | +47.0 % | 50.5 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +9.5 % | -24.9 % | -3.7 % | 1242 m³ against 1333 |
| 6.4m pools + derived | -9.5 % | +1.5 % | +23.5 % | 1915 m³ against 1333 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 46.6 % | 33.9 % | 23.7 % |
| 6.4m pools + derived | 50.5 % | 28.7 % | 28.9 % |
reference response per minute from the rain's start: 3 8 17 29 45 62 80 99 120 142 167 190 211 231 251 271 292 313 333 353 372 389 404 417 429 439 449 457 464 470 468 456 437 418 397 377 355 334 314 294 274 256 239 223 208 193 180 167 156 145 135 126 117 109 102 95 88 82 77 72
25.6m pools + derived response: 16 40 66 95 133 167 198 208 229 237 264 289 304 325 339 363 360 381 392 401 412 424 444 445 453 458 460 466 473 474 452 402 361 330 304 283 268 247 227 207 189 180 171 166 150 135 121 110 104 96 92 84 78 73 67 63 59 54 51 48
6.4m pools + derived response: 5 12 20 31 46 61 75 89 108 128 149 170 190 210 229 247 261 279 297 315 332 347 362 376 388 400 410 418 428 437 433 421 405 389 373 357 340 324 306 289 274 259 243 228 215 203 192 182 174 163 155 146 139 131 123 116 112 107 100 95

## Outflow per minute from the rain's start, m³
reference: 212 202 196 194 198 204 212 221 233 247 265 281 296 310 325 340 356 373 390 406 421 435 447 458 467 475 483 488 494 498 494 481 461 440 418 396 374 352 330 309 289 271 253 236 220 205 191 177 166 155 144 134 125 117 109 102 95 89 84 78
25.6m pools + derived: 170 182 198 219 249 277 299 302 317 318 341 361 370 387 400 418 411 430 438 444 453 463 481 481 489 491 490 496 502 501 479 429 387 353 329 308 289 265 247 229 211 199 188 181 165 147 135 126 118 109 105 96 90 84 78 73 68 64 61 58
6.4m pools + derived: 167 168 169 174 181 189 196 204 218 232 248 263 277 293 307 320 331 344 358 373 387 399 411 421 431 440 448 454 462 468 462 449 431 413 396 378 361 343 324 306 291 274 258 242 228 215 203 193 184 173 164 155 147 139 131 123 118 113 106 101

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 46.6 % of the reference's storage
- 6.4m pools + derived: L1 difference 50.5 % of the reference's storage
