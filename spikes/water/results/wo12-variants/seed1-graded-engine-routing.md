
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 8660 | 2626 | 1383 | 1.13 |
| 6.4m pools + derived | 8660 | 2537 | 1305 | 0.95 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 7 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 9 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 2362 | 1778 | 2480.9 | 0.028 | 965 |
| 6.4m pools + derived | 25600 | 7386 | 569 | 2868.6 | 1.614 | 955 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 906 | 737 |
| 2 | 247 | 275 |
| 5 | 191 | 192 |
| 10 | 158 | 174 |
| 15 | 235 | 192 |
| 20 | 302 | 244 |
| 25 | 367 | 304 |
| 30 | 422 | 356 |
| 35 | 465 | 403 |
| 40 | 461 | 441 |
| 45 | 346 | 382 |
| 50 | 256 | 309 |
| 55 | 193 | 241 |
| 60 | 141 | 187 |
| 65 | 105 | 142 |
| 70 | 74 | 107 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6555 | +1.8 % | 6283 | -8.8 % | 4812 | +27.7 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 5723 | -11.2 % | 7501 | +8.9 % | 5205 | +38.1 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -20.3 % | +1.8 % | -8.8 % | +10.0 % | +27.7 % | 49.4 % |
| 6.4m pools + derived | -23.0 % | -11.2 % | +8.9 % | +18.1 % | +38.1 % | 42.4 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +2.6 % | -11.9 % | -0.1 % | 1736 m³ against 1740 |
| 6.4m pools + derived | -14.0 % | +8.4 % | +16.0 % | 2344 m³ against 1740 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 49.4 % | 31.0 % | 24.9 % |
| 6.4m pools + derived | 42.4 % | 24.5 % | 21.3 % |
reference response per minute from the rain's start: 3 11 24 39 56 77 98 119 140 162 184 208 229 251 270 289 306 323 337 351 363 375 386 397 406 416 424 432 439 447 445 433 416 396 374 353 331 309 289 269 251 234 218 203 189 176 164 153 143 134 125 117 109 102 96 90 84 79 74 70
25.6m pools + derived response: 18 40 63 85 110 129 150 166 190 208 231 252 267 284 299 317 331 347 360 369 380 396 405 417 422 412 416 417 422 426 399 376 356 336 318 305 286 267 249 233 219 203 190 179 173 161 150 140 134 124 116 107 100 95 90 82 76 71 66 62
6.4m pools + derived response: 7 15 23 34 47 64 80 96 111 130 149 165 184 202 219 233 247 263 278 291 305 318 331 343 356 367 377 385 396 405 401 391 381 369 355 342 329 315 302 288 274 260 247 235 224 213 201 191 182 173 164 156 146 138 131 123 117 112 105 99

## Outflow per minute from the rain's start, m³
reference: 225 220 219 220 225 234 243 253 264 277 292 308 323 338 352 365 377 389 399 409 418 426 434 441 449 455 461 467 473 478 475 461 442 421 398 375 352 330 308 288 268 250 234 218 203 190 177 166 155 145 136 127 119 112 105 98 92 87 82 77
25.6m pools + derived: 172 186 202 217 235 249 264 276 293 302 317 333 343 355 367 380 392 405 415 422 431 445 451 462 465 453 457 457 459 461 433 408 387 365 346 332 312 292 274 256 241 225 213 200 193 180 169 158 151 141 132 123 115 110 105 96 89 83 78 74
6.4m pools + derived: 176 178 180 185 192 202 212 222 232 244 256 267 280 293 304 313 323 335 346 356 365 375 385 393 403 411 419 425 434 441 436 424 411 397 382 368 354 338 324 309 294 279 265 252 241 228 216 205 196 187 177 168 158 149 142 134 127 121 114 107

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 49.4 % of the reference's storage
- 6.4m pools + derived: L1 difference 42.4 % of the reference's storage
