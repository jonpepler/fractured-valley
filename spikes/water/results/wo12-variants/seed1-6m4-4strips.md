
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 6.4m pools + derived | 8660 | 2528 | 1303 | 0.95 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 11 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 6.4m pools + derived | 25600 | 9407 | 446 | 4826.2 | 3.459 | 627 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 6.4m pools + derived |
|---|---|
| 1 | 747 |
| 2 | 283 |
| 5 | 187 |
| 10 | 170 |
| 15 | 194 |
| 20 | 247 |
| 25 | 307 |
| 30 | 353 |
| 35 | 406 |
| 40 | 447 |
| 45 | 384 |
| 50 | 304 |
| 55 | 235 |
| 60 | 177 |
| 65 | 131 |
| 70 | 97 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 6.4m pools + derived | 5769 | -10.4 % | 7350 | +6.7 % | 5292 | +40.4 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 6.4m pools + derived | -23.2 % | -10.4 % | +6.7 % | +20.1 % | +40.4 % | 44.1 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 6.4m pools + derived | -11.6 % | +8.7 % | +9.2 % | 2086 m³ against 1740 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 6.4m pools + derived | 44.1 % | 34.2 % | 14.8 % |
reference response per minute from the rain's start: 3 11 24 39 56 77 98 119 140 162 184 208 229 251 270 289 306 323 337 351 363 375 386 397 406 416 424 432 439 447 445 433 416 396 374 353 331 309 289 269 251 234 218 203 189 176 164 153 143 134 125 117 109 102 96 90 84 79 74 70
6.4m pools + derived response: 4 15 26 39 54 72 88 104 120 138 156 174 194 211 227 242 255 268 282 295 311 327 339 353 365 378 388 400 410 419 420 408 394 378 363 349 333 318 303 289 276 263 249 237 225 212 200 190 180 170 159 148 140 132 125 119 112 105 99 93

## Outflow per minute from the rain's start, m³
reference: 225 220 219 220 225 234 243 253 264 277 292 308 323 338 352 365 377 389 399 409 418 426 434 441 449 455 461 467 473 478 475 461 442 421 398 375 352 330 308 288 268 250 234 218 203 190 177 166 155 145 136 127 119 112 105 98 92 87 82 77
6.4m pools + derived: 169 174 179 185 194 205 215 226 236 247 259 271 285 297 307 317 326 335 345 353 366 377 386 397 406 416 424 433 441 447 446 433 417 400 384 368 351 334 318 304 290 276 262 249 235 222 209 199 188 177 166 155 147 138 131 124 117 110 103 97

## Storage per 25.6 m block at the end, against the reference
- 6.4m pools + derived: L1 difference 44.1 % of the reference's storage
