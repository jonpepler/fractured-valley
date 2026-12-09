
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 8660 | 2464 | 1301 | 1.00 |
| 6.4m pools + derived | 8660 | 2612 | 1337 | 0.93 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 13 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 12 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1828 | 2298 | 4685.5 | 0.041 | 1085 |
| 6.4m pools + derived | 25600 | 7396 | 568 | 3821.9 | 2.154 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 880 | 743 |
| 2 | 234 | 281 |
| 5 | 170 | 200 |
| 10 | 151 | 180 |
| 15 | 198 | 192 |
| 20 | 263 | 244 |
| 25 | 332 | 305 |
| 30 | 398 | 359 |
| 35 | 453 | 411 |
| 40 | 485 | 453 |
| 45 | 374 | 392 |
| 50 | 271 | 309 |
| 55 | 199 | 234 |
| 60 | 149 | 178 |
| 65 | 113 | 133 |
| 70 | 84 | 100 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6361 | -1.3 % | 6730 | -2.3 % | 5247 | +39.2 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 5832 | -9.5 % | 7436 | +7.9 % | 5077 | +34.7 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -25.2 % | -1.3 % | -2.3 % | +17.2 % | +39.2 % | 56.1 % |
| 6.4m pools + derived | -20.7 % | -9.5 % | +7.9 % | +16.6 % | +34.7 % | 39.2 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | -1.4 % | -3.9 % | +5.3 % | 1938 m³ against 1740 |
| 6.4m pools + derived | -11.5 % | +7.9 % | +13.0 % | 2230 m³ against 1740 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 56.1 % | 36.8 % | 25.9 % |
| 6.4m pools + derived | 39.2 % | 24.2 % | 18.4 % |
reference response per minute from the rain's start: 3 11 24 39 56 77 98 119 140 162 184 208 229 251 270 289 306 323 337 351 363 375 386 397 406 416 424 432 439 447 445 433 416 396 374 353 331 309 289 269 251 234 218 203 189 176 164 153 143 134 125 117 109 102 96 90 84 79 74 70
25.6m pools + derived response: 14 31 48 62 78 96 111 128 148 169 191 203 223 244 261 275 292 310 326 341 354 368 376 394 409 416 425 433 442 449 434 410 387 371 347 325 311 287 267 250 236 221 208 194 182 176 162 150 144 135 126 119 110 104 102 96 88 83 78 74
6.4m pools + derived response: 6 14 21 32 45 62 78 95 113 132 151 169 186 205 222 238 253 269 284 298 313 326 340 355 366 378 389 400 409 418 417 407 394 381 366 351 334 320 303 289 273 259 244 231 218 206 195 187 177 166 155 147 139 130 124 117 111 104 98 92

## Outflow per minute from the rain's start, m³
reference: 225 220 219 220 225 234 243 253 264 277 292 308 323 338 352 365 377 389 399 409 418 426 434 441 449 455 461 467 473 478 475 461 442 421 398 375 352 330 308 288 268 250 234 218 203 190 177 166 155 145 136 127 119 112 105 98 92 87 82 77
25.6m pools + derived: 157 168 177 186 198 211 221 235 248 263 280 287 303 319 332 342 356 370 384 398 409 420 426 441 453 460 466 473 479 485 467 442 417 400 374 350 335 311 291 271 256 241 226 212 199 192 178 166 159 149 139 132 123 116 113 107 99 93 89 84
6.4m pools + derived: 180 182 182 186 192 201 211 221 232 244 257 268 279 292 305 317 327 339 349 359 370 380 391 402 411 421 430 438 446 453 449 437 423 408 392 375 357 341 323 309 292 277 261 248 234 221 209 201 190 178 167 158 149 141 133 126 120 112 106 100

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 56.1 % of the reference's storage
- 6.4m pools + derived: L1 difference 39.2 % of the reference's storage
