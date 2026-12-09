
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 8660 | 2476 | 1308 | 1.01 |
| 6.4m pools + derived | 8660 | 2615 | 1338 | 0.93 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 9 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1894 | 2218 | 4052.8 | 0.037 | 1085 |
| 6.4m pools + derived | 25600 | 7405 | 567 | 3644.5 | 2.056 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 881 | 744 |
| 2 | 236 | 281 |
| 5 | 174 | 200 |
| 10 | 151 | 180 |
| 15 | 214 | 194 |
| 20 | 282 | 250 |
| 25 | 356 | 312 |
| 30 | 419 | 365 |
| 35 | 466 | 416 |
| 40 | 485 | 455 |
| 45 | 355 | 389 |
| 50 | 266 | 305 |
| 55 | 198 | 230 |
| 60 | 138 | 175 |
| 65 | 104 | 131 |
| 70 | 75 | 98 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6573 | +2.0 % | 6483 | -5.9 % | 4990 | +32.4 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 5908 | -8.3 % | 7361 | +6.8 % | 5014 | +33.0 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -24.8 % | +2.0 % | -5.9 % | +10.7 % | +32.4 % | 51.7 % |
| 6.4m pools + derived | -20.6 % | -8.3 % | +6.8 % | +15.1 % | +33.0 % | 38.0 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | +2.4 % | -7.8 % | -1.3 % | 1692 m³ against 1740 |
| 6.4m pools + derived | -10.2 % | +6.7 % | +11.4 % | 2170 m³ against 1740 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 51.7 % | 36.5 % | 24.5 % |
| 6.4m pools + derived | 38.0 % | 24.2 % | 17.8 % |
reference response per minute from the rain's start: 3 11 24 39 56 77 98 119 140 162 184 208 229 251 270 289 306 323 337 351 363 375 386 397 406 416 424 432 439 447 445 433 416 396 374 353 331 309 289 269 251 234 218 203 189 176 164 153 143 134 125 117 109 102 96 90 84 79 74 70
25.6m pools + derived response: 17 41 58 74 95 114 131 151 176 187 205 228 248 272 286 300 316 335 348 363 366 380 394 410 421 427 429 442 446 450 431 406 384 354 328 313 303 281 256 244 229 214 198 186 180 166 154 145 133 123 116 108 103 100 92 86 80 76 70 65
6.4m pools + derived response: 7 16 22 33 47 65 82 99 117 137 156 173 193 212 229 244 261 275 290 304 318 331 346 359 371 382 393 403 412 421 419 408 394 380 364 347 330 316 299 285 270 255 241 228 215 203 192 184 173 163 153 144 136 128 122 115 109 102 96 90

## Outflow per minute from the rain's start, m³
reference: 225 220 219 220 225 234 243 253 264 277 292 308 323 338 352 365 377 389 399 409 418 426 434 441 449 455 461 467 473 478 475 461 442 421 398 375 352 330 308 288 268 250 234 218 203 190 177 166 155 145 136 127 119 112 105 98 92 87 82 77
25.6m pools + derived: 161 179 190 200 214 229 242 260 276 282 293 311 328 346 356 366 379 395 406 419 420 431 444 457 466 470 471 481 483 485 464 437 414 382 355 338 328 304 279 266 250 233 217 204 198 182 169 160 149 138 130 121 115 112 104 98 91 87 81 75
6.4m pools + derived: 181 184 183 187 194 204 214 225 237 250 262 272 286 299 312 322 335 345 355 365 376 386 397 407 416 425 434 441 449 455 451 438 423 407 389 371 353 337 320 305 288 273 258 244 230 217 207 198 186 175 165 155 147 139 131 124 118 110 104 98

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 51.7 % of the reference's storage
- 6.4m pools + derived: L1 difference 38.0 % of the reference's storage
