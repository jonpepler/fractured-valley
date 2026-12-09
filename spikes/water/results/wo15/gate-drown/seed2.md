
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 7327 | 2795 | 1404 | 0.88 |
| 6.4m pools + derived | 7327 | 2728 | 1367 | 0.84 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 12 |
| 6.4m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 13 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1477 | 2844 | 4969.8 | 0.035 | 1085 |
| 6.4m pools + derived | 25600 | 6090 | 690 | 3903.8 | 1.811 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 758 | 579 |
| 2 | 416 | 420 |
| 5 | 206 | 223 |
| 10 | 162 | 176 |
| 15 | 175 | 177 |
| 20 | 264 | 225 |
| 25 | 358 | 305 |
| 30 | 406 | 377 |
| 35 | 468 | 441 |
| 40 | 449 | 479 |
| 45 | 360 | 401 |
| 50 | 275 | 304 |
| 55 | 195 | 225 |
| 60 | 138 | 168 |
| 65 | 101 | 126 |
| 70 | 71 | 95 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6526 | -0.1 % | 6474 | -11.3 % | 3656 | +47.4 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 6159 | -5.7 % | 7381 | +1.2 % | 3545 | +43.0 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -11.3 % | -0.1 % | -11.3 % | +33.0 % | +47.4 % | 58.0 % |
| 6.4m pools + derived | -13.5 % | -5.7 % | +1.2 % | +25.8 % | +43.0 % | 46.2 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +2.1 % | -12.0 % | +8.7 % | 1548 m³ against 1333 |
| 6.4m pools + derived | -6.8 % | +1.3 % | +19.5 % | 1816 m³ against 1333 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 58.0 % | 41.6 % | 22.8 % |
| 6.4m pools + derived | 46.2 % | 28.7 % | 24.3 % |
reference response per minute from the rain's start: 3 8 17 29 45 62 80 99 120 142 167 190 211 231 251 271 292 313 333 353 372 389 404 417 429 439 449 457 464 470 468 456 437 418 397 377 355 334 314 294 274 256 239 223 208 193 180 167 156 145 135 126 117 109 102 95 88 82 77 72
25.6m pools + derived response: 9 25 40 47 61 107 115 152 168 184 182 220 255 274 300 327 353 353 350 365 379 392 416 418 435 460 455 411 436 423 420 403 384 360 340 325 305 292 280 259 236 222 212 198 183 175 159 149 143 128 118 109 100 98 92 86 80 76 70 65
6.4m pools + derived response: 5 12 19 28 41 56 70 83 101 122 143 167 190 211 230 249 266 283 304 323 342 360 375 387 401 413 423 433 442 450 447 435 417 398 380 363 345 326 307 288 273 257 241 226 213 200 188 179 169 159 149 141 133 126 119 113 107 101 96 90

## Outflow per minute from the rain's start, m³
reference: 212 202 196 194 198 204 212 221 233 247 265 281 296 310 325 340 356 373 390 406 421 435 447 458 467 475 483 488 494 498 494 481 461 440 418 396 374 352 330 309 289 271 253 236 220 205 191 177 166 155 144 134 125 117 109 102 95 89 84 78
25.6m pools + derived: 162 173 174 171 175 216 215 244 253 264 256 288 319 335 358 380 402 401 394 406 418 428 452 452 468 491 484 439 463 449 444 426 407 382 360 344 323 310 297 275 252 237 226 211 195 187 170 159 153 138 128 118 109 108 101 94 88 83 77 71
6.4m pools + derived: 173 172 171 173 177 185 192 199 209 225 239 257 275 290 305 319 332 345 363 377 393 408 421 430 441 451 459 466 473 479 475 460 441 421 401 383 364 344 324 304 288 271 254 239 225 211 199 189 179 168 158 149 141 133 126 119 113 107 101 95

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 58.0 % of the reference's storage
- 6.4m pools + derived: L1 difference 46.2 % of the reference's storage
