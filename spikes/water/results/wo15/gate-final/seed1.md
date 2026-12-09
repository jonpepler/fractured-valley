
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 8660 | 2470 | 1305 | 1.01 |
| 6.4m pools + derived | 8660 | 2737 | 1398 | 0.94 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 13 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 12 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1757 | 2390 | 4873.2 | 0.041 | 989 |
| 6.4m pools + derived | 25600 | 7144 | 588 | 3283.1 | 1.787 | 955 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 878 | 754 |
| 2 | 239 | 290 |
| 5 | 173 | 212 |
| 10 | 151 | 195 |
| 15 | 193 | 196 |
| 20 | 258 | 243 |
| 25 | 328 | 306 |
| 30 | 396 | 362 |
| 35 | 443 | 417 |
| 40 | 482 | 456 |
| 45 | 373 | 393 |
| 50 | 277 | 308 |
| 55 | 208 | 231 |
| 60 | 154 | 172 |
| 65 | 114 | 127 |
| 70 | 86 | 93 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6300 | -2.2 % | 6850 | -0.6 % | 5270 | +39.9 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 5890 | -8.6 % | 7360 | +6.8 % | 4929 | +30.8 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -25.0 % | -2.2 % | -0.6 % | +18.0 % | +39.9 % | 56.5 % |
| 6.4m pools + derived | -16.9 % | -8.6 % | +6.8 % | +16.0 % | +30.8 % | 34.8 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | -2.5 % | -2.1 % | +6.2 % | 1975 m³ against 1740 |
| 6.4m pools + derived | -9.3 % | +7.6 % | +9.7 % | 2105 m³ against 1740 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 56.5 % | 36.5 % | 26.2 % |
| 6.4m pools + derived | 34.8 % | 23.7 % | 14.5 % |
reference response per minute from the rain's start: 3 11 24 39 56 77 98 119 140 162 184 208 229 251 270 289 306 323 337 351 363 375 386 397 406 416 424 432 439 447 445 433 416 396 374 353 331 309 289 269 251 234 218 203 189 176 164 153 143 134 125 117 109 102 96 90 84 79 74 70
25.6m pools + derived response: 10 28 40 56 75 91 108 118 138 163 183 199 212 235 256 275 288 305 323 340 355 367 375 378 398 413 418 429 438 446 430 416 390 363 346 326 313 292 268 255 242 229 214 203 191 181 170 159 148 140 131 122 115 107 103 100 94 87 82 76
6.4m pools + derived response: 5 13 21 32 45 62 79 96 113 133 154 171 189 209 227 244 261 277 292 305 321 335 350 363 375 387 397 408 416 426 424 413 401 386 370 354 337 321 305 291 274 260 246 231 217 205 195 186 173 162 152 143 134 127 118 112 104 98 92 86

## Outflow per minute from the rain's start, m³
reference: 225 220 219 220 225 234 243 253 264 277 292 308 323 338 352 365 377 389 399 409 418 426 434 441 449 455 461 467 473 478 475 461 442 421 398 375 352 330 308 288 268 250 234 218 203 190 177 166 155 145 136 127 119 112 105 98 92 87 82 77
25.6m pools + derived: 156 166 171 180 193 205 217 227 238 258 272 284 292 310 328 343 353 365 381 396 409 419 424 425 443 456 460 468 476 482 464 447 420 391 373 351 337 316 292 277 263 249 233 221 208 197 186 175 164 154 145 135 127 119 114 111 105 98 92 86
6.4m pools + derived: 192 191 189 192 196 204 213 222 232 243 256 267 278 292 306 318 330 342 353 362 374 384 396 407 417 426 434 442 449 456 452 440 426 410 393 376 358 341 323 308 291 276 261 246 231 218 207 198 184 172 162 152 143 135 127 120 112 105 99 93

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 56.5 % of the reference's storage
- 6.4m pools + derived: L1 difference 34.8 % of the reference's storage
