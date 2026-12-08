
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 6.4m pools + derived | 8660 | 2565 | 1317 | 0.95 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 11 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 6.4m pools + derived | 25600 | 7653 | 549 | 5175.6 | 3.018 | 691 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 6.4m pools + derived |
|---|---|
| 1 | 739 |
| 2 | 279 |
| 5 | 194 |
| 10 | 176 |
| 15 | 192 |
| 20 | 243 |
| 25 | 307 |
| 30 | 358 |
| 35 | 407 |
| 40 | 444 |
| 45 | 384 |
| 50 | 308 |
| 55 | 238 |
| 60 | 183 |
| 65 | 136 |
| 70 | 103 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 6.4m pools + derived | 5785 | -10.2 % | 7445 | +8.1 % | 5159 | +36.9 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 6.4m pools + derived | -22.1 % | -10.2 % | +8.1 % | +17.6 % | +36.9 % | 40.6 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 6.4m pools + derived | -12.5 % | +8.1 % | +13.8 % | 2261 m³ against 1740 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 6.4m pools + derived | 40.6 % | 25.7 % | 18.3 % |
reference response per minute from the rain's start: 3 11 24 39 56 77 98 119 140 162 184 208 229 251 270 289 306 323 337 351 363 375 386 397 406 416 424 432 439 447 445 433 416 396 374 353 331 309 289 269 251 234 218 203 189 176 164 153 143 134 125 117 109 102 96 90 84 79 74 70
6.4m pools + derived response: 5 14 23 34 47 64 81 97 113 130 150 167 188 206 224 240 255 269 283 296 311 325 337 350 361 372 382 391 401 410 408 397 385 372 358 345 330 317 302 288 274 260 245 235 223 211 199 189 181 171 162 152 143 135 127 120 114 107 101 95

## Outflow per minute from the rain's start, m³
reference: 225 220 219 220 225 234 243 253 264 277 292 308 323 338 352 365 377 389 399 409 418 426 434 441 449 455 461 467 473 478 475 461 442 421 398 375 352 330 308 288 268 250 234 218 203 190 177 166 155 145 136 127 119 112 105 98 92 87 82 77
6.4m pools + derived: 177 179 181 185 192 202 213 222 232 243 257 267 282 295 307 319 329 340 349 358 369 380 388 398 407 415 423 429 437 444 440 428 414 399 384 369 353 339 323 308 293 278 262 251 238 225 213 202 194 183 174 163 153 145 136 129 122 115 109 103

## Storage per 25.6 m block at the end, against the reference
- 6.4m pools + derived: L1 difference 40.6 % of the reference's storage
