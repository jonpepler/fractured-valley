
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 7327 | 2774 | 1393 | 0.90 |
| 6.4m pools + derived | 7327 | 2863 | 1435 | 0.82 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 10 |
| 6.4m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 11 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1494 | 2811 | 4751.8 | 0.034 | 981 |
| 6.4m pools + derived | 25600 | 6027 | 697 | 3130.1 | 1.437 | 955 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 758 | 593 |
| 2 | 418 | 424 |
| 5 | 208 | 237 |
| 10 | 160 | 192 |
| 15 | 173 | 181 |
| 20 | 250 | 225 |
| 25 | 329 | 304 |
| 30 | 404 | 382 |
| 35 | 465 | 449 |
| 40 | 499 | 489 |
| 45 | 380 | 409 |
| 50 | 287 | 307 |
| 55 | 195 | 220 |
| 60 | 142 | 160 |
| 65 | 100 | 119 |
| 70 | 73 | 87 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6524 | -0.1 % | 6693 | -8.3 % | 3701 | +49.3 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 6246 | -4.4 % | 7322 | +0.4 % | 3339 | +34.7 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -12.0 % | -0.1 % | -8.3 % | +34.0 % | +49.3 % | 59.4 % |
| 6.4m pools + derived | -9.2 % | -4.4 % | +0.4 % | +23.0 % | +34.7 % | 37.8 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +2.1 % | -8.8 % | +9.8 % | 1576 m³ against 1333 |
| 6.4m pools + derived | -4.4 % | +1.4 % | +12.7 % | 1648 m³ against 1333 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 59.4 % | 42.1 % | 23.5 % |
| 6.4m pools + derived | 37.8 % | 29.5 % | 17.4 % |
reference response per minute from the rain's start: 3 8 17 29 45 62 80 99 120 142 167 190 211 231 251 271 292 313 333 353 372 389 404 417 429 439 449 457 464 470 468 456 437 418 397 377 355 334 314 294 274 256 239 223 208 193 180 167 156 145 135 126 117 109 102 95 88 82 77 72
25.6m pools + derived response: 8 23 33 45 58 71 93 122 146 169 189 201 217 247 270 293 314 325 350 362 376 398 407 420 433 442 450 462 469 474 458 432 409 385 359 337 321 299 277 271 247 229 211 201 183 173 166 150 146 132 119 113 103 98 91 84 79 74 69 65
6.4m pools + derived response: 5 12 20 29 41 56 70 86 104 125 147 170 193 212 232 251 270 291 312 330 349 368 385 400 413 426 436 446 455 463 459 445 427 408 390 369 350 331 312 293 276 259 240 225 210 198 187 175 164 153 144 136 128 121 114 107 100 93 87 83

## Outflow per minute from the rain's start, m³
reference: 212 202 196 194 198 204 212 221 233 247 265 281 296 310 325 340 356 373 390 406 421 435 447 458 467 475 483 488 494 498 494 481 461 440 418 396 374 352 330 309 289 271 253 236 220 205 191 177 166 155 144 134 125 117 109 102 95 89 84 78
25.6m pools + derived: 157 170 170 171 173 180 192 214 232 250 264 271 282 308 329 347 363 373 395 404 415 434 441 453 465 472 478 489 495 499 482 455 431 406 380 358 340 316 293 287 262 243 224 214 195 185 178 161 157 142 129 122 112 107 100 93 88 83 77 73
6.4m pools + derived: 187 183 179 178 181 187 193 201 212 225 239 256 273 288 304 318 332 349 366 382 397 412 427 439 449 460 468 476 482 489 483 468 448 428 409 387 366 347 327 307 289 271 252 236 220 207 196 184 172 160 151 142 134 126 119 112 105 98 92 87

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 59.4 % of the reference's storage
- 6.4m pools + derived: L1 difference 37.8 % of the reference's storage
