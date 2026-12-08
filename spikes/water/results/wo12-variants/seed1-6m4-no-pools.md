
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 6.4m derived, no pools | 8660 | 2875 | 2056 | 1.03 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 6.4m derived, no pools | 25600 | 7779 | 540 | 3455.7 | 2.048 | 819 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 6.4m derived, no pools |
|---|---|
| 1 | 766 |
| 2 | 305 |
| 5 | 225 |
| 10 | 212 |
| 15 | 242 |
| 20 | 297 |
| 25 | 349 |
| 30 | 396 |
| 35 | 432 |
| 40 | 463 |
| 45 | 398 |
| 50 | 318 |
| 55 | 247 |
| 60 | 190 |
| 65 | 144 |
| 70 | 109 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 6.4m derived, no pools | 6240 | -3.1 % | 7733 | +12.2 % | 3392 | -10.0 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 6.4m derived, no pools | -12.7 % | -3.1 % | +12.2 % | -21.1 % | -10.0 % | 47.0 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 6.4m derived, no pools | -10.8 % | +7.9 % | +7.6 % | 2026 m³ against 1740 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 6.4m derived, no pools | 47.0 % | 28.7 % | 20.7 % |
reference response per minute from the rain's start: 3 11 24 39 56 77 98 119 140 162 184 208 229 251 270 289 306 323 337 351 363 375 386 397 406 416 424 432 439 447 445 433 416 396 374 353 331 309 289 269 251 234 218 203 189 176 164 153 143 134 125 117 109 102 96 90 84 79 74 70
6.4m derived, no pools response: 6 15 26 39 56 72 90 110 129 148 166 183 199 217 233 250 265 280 294 308 321 334 344 354 364 374 384 393 402 411 409 399 386 371 357 344 330 315 301 286 273 259 246 232 222 210 199 188 179 170 161 153 143 135 128 120 114 108 101 95

## Outflow per minute from the rain's start, m³
reference: 225 220 219 220 225 234 243 253 264 277 292 308 323 338 352 365 377 389 399 409 418 426 434 441 449 455 461 467 473 478 475 461 442 421 398 375 352 330 308 288 268 250 234 218 203 190 177 166 155 145 136 127 119 112 105 98 92 87 82 77
6.4m derived, no pools: 214 219 225 232 242 252 263 274 286 297 309 318 328 340 349 360 370 379 388 396 405 412 419 425 432 439 445 450 457 463 458 445 430 414 398 382 366 350 333 318 302 288 273 258 247 234 221 209 200 190 180 171 161 152 144 136 129 122 115 109

## Storage per 25.6 m block at the end, against the reference
- 6.4m derived, no pools: L1 difference 47.0 % of the reference's storage
