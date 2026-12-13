
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 1.6m | 8660 | 3180 | 2100 | 0.89 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 1.6m | 409600 | 40159 | 105 | 1201.5 | 58.820 | 432 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 1.6m |
|---|---|
| 1 | 765 |
| 2 | 356 |
| 5 | 266 |
| 10 | 227 |
| 15 | 225 |
| 20 | 278 |
| 25 | 352 |
| 30 | 407 |
| 35 | 446 |
| 40 | 477 |
| 45 | 398 |
| 50 | 290 |
| 55 | 206 |
| 60 | 149 |
| 65 | 108 |
| 70 | 80 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 1.6m | 6418 | +0.0 % | 6951 | +0.0 % | 3856 | +0.0 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 1.6m | +0.0 % | +0.0 % | +0.0 % | +0.0 % | +0.0 % | 0.0 % |

## Outflow per minute from the rain's start, m³
reference: 219 215 216 219 225 234 244 254 265 278 293 308 323 338 352 365 376 388 398 407 416 425 433 439 446 453 459 466 471 477 474 458 440 419 398 375 353 331 310 290 270 253 236 221 206 193 181 169 158 149 139 131 123 115 108 102 96 90 85 80
1.6m: 219 215 216 219 225 234 244 254 265 278 293 308 323 338 352 365 376 388 398 407 416 425 433 439 446 453 459 466 471 477 474 458 440 419 398 375 353 331 310 290 270 253 236 221 206 193 181 169 158 149 139 131 123 115 108 102 96 90 85 80

## Storage per 25.6 m block at the end, against the reference
- 1.6m: L1 difference 0.0 % of the reference's storage
