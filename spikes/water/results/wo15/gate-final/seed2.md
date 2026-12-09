
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 7327 | 2762 | 1387 | 0.90 |
| 6.4m pools + derived | 7327 | 2834 | 1420 | 0.83 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 9 |
| 6.4m pools + derived | 102 | 102 | 0 | 0 | 0 | 0 | 188 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1511 | 2780 | 3943.6 | 0.028 | 981 |
| 6.4m pools + derived | 25600 | 5935 | 708 | 3085.6 | 1.395 | 955 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 757 | 586 |
| 2 | 410 | 430 |
| 5 | 207 | 233 |
| 10 | 162 | 188 |
| 15 | 177 | 180 |
| 20 | 244 | 224 |
| 25 | 334 | 303 |
| 30 | 400 | 380 |
| 35 | 460 | 446 |
| 40 | 488 | 484 |
| 45 | 383 | 407 |
| 50 | 284 | 307 |
| 55 | 200 | 223 |
| 60 | 142 | 165 |
| 65 | 99 | 121 |
| 70 | 72 | 89 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6507 | -0.3 % | 6701 | -8.2 % | 3697 | +49.1 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 6192 | -5.2 % | 7364 | +0.9 % | 3399 | +37.1 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -12.4 % | -0.3 % | -8.2 % | +33.3 % | +49.1 % | 59.2 % |
| 6.4m pools + derived | -10.1 % | -5.2 % | +0.9 % | +24.2 % | +37.1 % | 40.3 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +1.8 % | -8.8 % | +9.6 % | 1571 m³ against 1333 |
| 6.4m pools + derived | -5.3 % | +1.8 % | +14.1 % | 1683 m³ against 1333 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 59.2 % | 42.2 % | 23.5 % |
| 6.4m pools + derived | 40.3 % | 28.8 % | 18.7 % |
reference response per minute from the rain's start: 3 8 17 29 45 62 80 99 120 142 167 190 211 231 251 271 292 313 333 353 372 389 404 417 429 439 449 457 464 470 468 456 437 418 397 377 355 334 314 294 274 256 239 223 208 193 180 167 156 145 135 126 117 109 102 95 88 82 77 72
25.6m pools + derived response: 6 20 34 47 62 77 97 123 146 163 187 203 224 250 274 297 315 330 343 359 383 397 407 417 428 442 451 460 465 463 458 437 409 384 362 335 320 300 281 268 244 229 213 201 188 176 167 151 146 132 120 112 102 97 90 82 79 73 68 64
6.4m pools + derived response: 5 11 19 28 41 56 70 83 102 123 145 169 191 212 232 250 268 288 309 329 346 365 380 396 410 419 431 442 450 458 455 440 424 406 389 370 351 331 312 293 278 262 244 228 213 199 188 178 168 157 147 138 130 122 115 109 102 96 90 85

## Outflow per minute from the rain's start, m³
reference: 212 202 196 194 198 204 212 221 233 247 265 281 296 310 325 340 356 373 390 406 421 435 447 458 467 475 483 488 494 498 494 481 461 440 418 396 374 352 330 309 289 271 253 236 220 205 191 177 166 155 144 134 125 117 109 102 95 89 84 78
25.6m pools + derived: 158 169 170 172 177 185 196 215 232 244 262 273 289 312 334 351 364 378 388 400 422 433 442 451 460 473 479 487 491 488 482 459 431 405 383 355 339 317 298 284 259 243 227 214 200 188 178 162 156 142 129 121 111 107 99 92 87 82 76 72
6.4m pools + derived: 184 180 178 177 180 186 192 199 209 224 238 256 273 288 303 317 331 346 364 380 394 409 422 435 446 453 463 471 478 484 479 463 445 426 407 387 368 346 326 307 291 275 255 239 223 209 197 187 176 165 155 145 136 128 121 115 108 101 95 89

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 59.2 % of the reference's storage
- 6.4m pools + derived: L1 difference 40.3 % of the reference's storage
