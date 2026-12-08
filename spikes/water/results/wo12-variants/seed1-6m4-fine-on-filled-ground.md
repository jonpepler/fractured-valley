
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 6.4m pools + derived | 8660 | 2546 | 1307 | 0.95 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 11 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 6.4m pools + derived | 25600 | 7175 | 585 | 3480.7 | 1.903 | 819 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 6.4m pools + derived |
|---|---|
| 1 | 737 |
| 2 | 276 |
| 5 | 192 |
| 10 | 175 |
| 15 | 189 |
| 20 | 238 |
| 25 | 301 |
| 30 | 354 |
| 35 | 402 |
| 40 | 440 |
| 45 | 382 |
| 50 | 308 |
| 55 | 241 |
| 60 | 187 |
| 65 | 141 |
| 70 | 107 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 6.4m pools + derived | 5708 | -11.4 % | 7505 | +8.9 % | 5255 | +39.4 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 6.4m pools + derived | -22.7 % | -11.4 % | +8.9 % | +19.6 % | +39.4 % | 42.9 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 6.4m pools + derived | -14.1 % | +8.6 % | +17.1 % | 2383 m³ against 1740 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 6.4m pools + derived | 42.9 % | 24.8 % | 21.2 % |
reference response per minute from the rain's start: 3 11 24 39 56 77 98 119 140 162 184 208 229 251 270 289 306 323 337 351 363 375 386 397 406 416 424 432 439 447 445 433 416 396 374 353 331 309 289 269 251 234 218 203 189 176 164 153 143 134 125 117 109 102 96 90 84 79 74 70
6.4m pools + derived response: 6 13 21 31 44 60 77 93 109 125 145 162 180 199 217 233 248 262 277 290 304 318 331 343 356 367 376 385 395 404 402 393 382 368 355 343 329 314 302 288 275 261 247 236 225 214 202 192 183 173 165 156 147 139 131 124 117 111 104 99

## Outflow per minute from the rain's start, m³
reference: 225 220 219 220 225 234 243 253 264 277 292 308 323 338 352 365 377 389 399 409 418 426 434 441 449 455 461 467 473 478 475 461 442 421 398 375 352 330 308 288 268 250 234 218 203 190 177 166 155 145 136 127 119 112 105 98 92 87 82 77
6.4m pools + derived: 175 177 179 183 189 199 209 219 229 238 252 263 275 289 301 312 323 333 344 354 364 374 384 392 402 411 419 425 432 440 436 424 411 397 382 368 353 337 324 308 295 279 264 253 241 229 217 206 197 187 178 168 158 150 141 133 127 120 113 107

## Storage per 25.6 m block at the end, against the reference
- 6.4m pools + derived: L1 difference 42.9 % of the reference's storage
