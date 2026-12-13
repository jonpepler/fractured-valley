
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 8660 | 2396 | 1275 | 1.02 |
| 6.4m pools + derived | 8660 | 2647 | 1355 | 0.94 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 13 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 8 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1642 | 2558 | 1811.8 | 0.014 | 989 |
| 6.4m pools + derived | 25600 | 7157 | 587 | 869.1 | 0.474 | 955 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 871 | 750 |
| 2 | 235 | 284 |
| 5 | 160 | 202 |
| 10 | 146 | 185 |
| 15 | 194 | 192 |
| 20 | 252 | 239 |
| 25 | 321 | 303 |
| 30 | 387 | 360 |
| 35 | 439 | 412 |
| 40 | 471 | 451 |
| 45 | 378 | 392 |
| 50 | 282 | 310 |
| 55 | 211 | 234 |
| 60 | 159 | 177 |
| 65 | 118 | 132 |
| 70 | 90 | 98 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6203 | -3.3 % | 6966 | +0.2 % | 5366 | +39.2 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 5827 | -9.2 % | 7429 | +6.9 % | 5076 | +31.6 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -24.7 % | -3.3 % | +0.2 % | +18.8 % | +39.2 % | 55.3 % |
| 6.4m pools + derived | -16.8 % | -9.2 % | +6.9 % | +17.8 % | +31.6 % | 35.5 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | -3.5 % | -1.0 % | +6.4 % | 2057 m³ against 1808 |
| 6.4m pools + derived | -10.1 % | +7.6 % | +10.9 % | 2228 m³ against 1808 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 55.3 % | 35.6 % | 25.6 % |
| 6.4m pools + derived | 35.5 % | 23.3 % | 15.4 % |

## 25.6m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 25.6m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 1915 | 1338 | -30.1 % |
| 2 | 864 | 707 | -18.2 % |
| 3 | 610 | 575 | -5.7 % |
| 4 | 472 | 496 | +5.0 % |
| 5 | 4393 | 5321 | +21.1 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by ground slope (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 2372 | 2369 | -0.1 % |
| 2 | 952 | 1013 | +6.4 % |
| 3 | 638 | 677 | +6.1 % |
| 4 | 561 | 627 | +11.8 % |
| 5 | 3731 | 4479 | +20.1 % |

## 25.6m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 25.6m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 193 | 224 | +16.2 % |
| 2 | 312 | 349 | +11.9 % |
| 3 | 450 | 492 | +9.4 % |
| 4 | 762 | 735 | -3.6 % |
| 5 | 6537 | 6637 | +1.5 % |

## 6.4m pools + derived: the rain's own water at the end of the storm, per column, by the reference's rain storage (five classes of equal count)
| class | reference, m³ | 6.4m pools + derived, m³ | error |
|---|---|---|---|
| 1 | 111 | 160 | +43.8 % |
| 2 | 205 | 260 | +26.6 % |
| 3 | 341 | 391 | +14.8 % |
| 4 | 627 | 666 | +6.2 % |
| 5 | 6969 | 7689 | +10.3 % |
reference response per minute from the rain's start: 3 11 24 39 56 77 98 118 138 160 182 205 227 247 267 285 302 318 332 345 358 371 382 391 401 410 419 428 435 443 442 428 411 392 372 351 330 309 289 270 252 235 219 204 191 178 166 156 145 136 127 119 112 105 98 92 87 81 76 72
25.6m pools + derived response: 10 31 45 58 75 90 101 116 135 155 175 191 210 228 246 263 280 297 313 330 344 357 371 378 393 405 413 420 428 434 423 404 386 370 349 331 312 300 275 259 245 233 219 206 193 182 175 163 153 143 135 131 121 113 106 100 99 90 86 80
6.4m pools + derived response: 6 14 20 30 43 60 76 93 109 129 149 167 185 205 222 239 255 272 286 301 314 329 341 356 368 379 390 399 409 418 417 407 396 382 367 351 336 321 304 291 275 260 246 232 219 207 195 187 176 165 155 146 138 130 123 115 109 102 96 90

## Outflow per minute from the rain's start, m³
reference: 219 215 216 219 225 234 244 254 265 278 293 308 323 338 352 365 376 388 398 407 416 425 433 439 446 453 459 466 471 477 474 458 440 419 398 375 353 331 310 290 270 253 236 221 206 193 181 169 158 149 139 131 123 115 108 102 96 90 85 80
25.6m pools + derived: 150 166 175 183 194 205 213 222 236 252 266 278 292 306 321 333 347 361 373 387 400 410 423 427 439 449 455 462 468 471 458 437 418 400 378 358 338 325 299 282 267 254 239 225 211 199 191 179 168 159 150 145 134 125 118 111 110 101 96 90
6.4m pools + derived: 184 185 184 186 192 200 209 218 228 239 253 264 276 290 303 315 327 339 349 360 370 381 390 402 412 420 429 437 444 451 448 437 423 408 392 375 358 342 324 310 293 278 262 248 234 221 209 201 189 177 166 157 148 140 132 124 118 111 104 98

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 55.3 % of the reference's storage
- 6.4m pools + derived: L1 difference 35.5 % of the reference's storage
