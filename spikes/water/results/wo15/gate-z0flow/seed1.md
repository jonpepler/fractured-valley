
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 8660 | 3119 | 1609 | 0.94 |
| 6.4m pools + derived | 8660 | 2717 | 1420 | 0.92 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 15 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 11 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1832 | 2293 | 5129.4 | 0.045 | 1085 |
| 6.4m pools + derived | 25600 | 7525 | 558 | 3130.4 | 1.795 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 908 | 792 |
| 2 | 341 | 302 |
| 5 | 232 | 200 |
| 10 | 214 | 187 |
| 15 | 243 | 199 |
| 20 | 312 | 254 |
| 25 | 362 | 314 |
| 30 | 421 | 374 |
| 35 | 486 | 425 |
| 40 | 505 | 465 |
| 45 | 374 | 392 |
| 50 | 258 | 301 |
| 55 | 174 | 224 |
| 60 | 114 | 165 |
| 65 | 73 | 123 |
| 70 | 48 | 92 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6849 | +6.3 % | 6042 | -12.3 % | 4033 | +7.0 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 6031 | -6.4 % | 7237 | +5.0 % | 4856 | +28.9 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -5.3 % | +6.3 % | -12.3 % | +2.4 % | +7.0 % | 37.8 % |
| 6.4m pools + derived | -17.5 % | -6.4 % | +5.0 % | +13.6 % | +28.9 % | 34.0 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +12.0 % | -9.7 % | -19.1 % | 1019 m³ against 1740 |
| 6.4m pools + derived | -7.3 % | +5.3 % | +8.3 % | 2051 m³ against 1740 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 37.8 % | 31.6 % | 21.5 % |
| 6.4m pools + derived | 34.0 % | 23.1 % | 14.9 % |
reference response per minute from the rain's start: 3 11 24 39 56 77 98 119 140 162 184 208 229 251 270 289 306 323 337 351 363 375 386 397 406 416 424 432 439 447 445 433 416 396 374 353 331 309 289 269 251 234 218 203 189 176 164 153 143 134 125 117 109 102 96 90 84 79 74 70
25.6m pools + derived response: 16 41 55 72 91 133 163 183 203 217 230 246 279 295 305 314 328 345 363 383 431 449 456 460 461 458 472 483 483 488 463 405 387 384 361 335 315 290 270 249 232 216 197 185 167 157 143 130 118 108 104 93 85 76 69 63 58 53 48 44
6.4m pools + derived response: 6 17 22 35 50 68 84 101 121 143 161 179 198 215 234 251 269 285 300 316 329 344 357 369 382 394 405 414 424 433 430 417 402 386 368 350 333 318 299 283 266 252 237 223 210 197 186 174 163 154 144 136 129 120 114 107 101 95 90 84

## Outflow per minute from the rain's start, m³
reference: 225 220 219 220 225 234 243 253 264 277 292 308 323 338 352 365 377 389 399 409 418 426 434 441 449 455 461 467 473 478 475 461 442 421 398 375 352 330 308 288 268 250 234 218 203 190 177 166 155 145 136 127 119 112 105 98 92 87 82 77
25.6m pools + derived: 219 234 231 235 243 269 287 296 310 312 318 323 349 358 362 366 375 387 404 421 467 482 486 487 486 482 496 504 502 505 479 420 402 398 374 347 326 300 280 258 240 224 204 193 174 163 149 136 124 114 109 98 90 81 73 67 62 57 52 48
6.4m pools + derived: 187 189 188 192 199 209 218 226 239 254 265 277 290 301 314 327 340 351 362 374 384 396 406 416 425 435 443 450 458 465 459 445 429 411 392 372 354 339 319 301 284 268 253 238 224 211 198 186 175 165 155 146 139 130 123 116 109 104 98 92

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 37.8 % of the reference's storage
- 6.4m pools + derived: L1 difference 34.0 % of the reference's storage
