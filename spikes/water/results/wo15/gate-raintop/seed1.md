
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 8660 | 2457 | 1301 | 1.01 |
| 6.4m pools + derived | 8660 | 2671 | 1367 | 0.94 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 12 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1832 | 2293 | 3866.7 | 0.034 | 1085 |
| 6.4m pools + derived | 25600 | 7533 | 558 | 2473.7 | 1.420 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 880 | 748 |
| 2 | 235 | 286 |
| 5 | 171 | 205 |
| 10 | 147 | 187 |
| 15 | 197 | 195 |
| 20 | 265 | 243 |
| 25 | 332 | 305 |
| 30 | 393 | 360 |
| 35 | 445 | 414 |
| 40 | 478 | 453 |
| 45 | 376 | 391 |
| 50 | 279 | 308 |
| 55 | 202 | 233 |
| 60 | 152 | 176 |
| 65 | 112 | 131 |
| 70 | 85 | 97 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6294 | -2.3 % | 6798 | -1.3 % | 5243 | +39.1 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 5850 | -9.2 % | 7399 | +7.4 % | 5009 | +32.9 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -25.4 % | -2.3 % | -1.3 % | +16.9 % | +39.1 % | 56.0 % |
| 6.4m pools + derived | -18.9 % | -9.2 % | +7.4 % | +16.4 % | +32.9 % | 37.0 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | -2.6 % | -2.9 % | +5.1 % | 1931 m³ against 1740 |
| 6.4m pools + derived | -10.6 % | +7.8 % | +11.6 % | 2179 m³ against 1740 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 56.0 % | 36.8 % | 25.6 % |
| 6.4m pools + derived | 37.0 % | 23.8 % | 16.6 % |
reference response per minute from the rain's start: 3 11 24 39 56 77 98 119 140 162 184 208 229 251 270 289 306 323 337 351 363 375 386 397 406 416 424 432 439 447 445 433 416 396 374 353 331 309 289 269 251 234 218 203 189 176 164 153 143 134 125 117 109 102 96 90 84 79 74 70
25.6m pools + derived response: 13 31 46 61 77 96 112 127 151 171 193 205 229 245 262 279 295 307 321 337 350 365 370 378 400 412 419 427 439 442 428 406 383 363 348 331 312 300 273 257 240 225 213 196 185 180 166 156 145 138 128 119 112 105 100 99 91 84 79 75
6.4m pools + derived response: 6 15 22 32 45 63 78 95 113 131 151 169 186 206 224 241 256 273 288 302 316 331 344 358 370 381 392 402 411 421 419 409 397 382 367 351 335 319 303 289 274 259 245 232 218 206 195 187 176 165 155 146 137 129 122 115 109 102 95 89

## Outflow per minute from the rain's start, m³
reference: 225 220 219 220 225 234 243 253 264 277 292 308 323 338 352 365 377 389 399 409 418 426 434 441 449 455 461 467 473 478 475 461 442 421 398 375 352 330 308 288 268 250 234 218 203 190 177 166 155 145 136 127 119 112 105 98 92 87 82 77
25.6m pools + derived: 156 168 176 186 197 210 222 236 251 265 281 289 308 319 332 346 359 368 380 393 404 417 420 426 445 455 461 467 476 478 461 438 414 392 376 357 337 323 297 279 261 245 232 214 202 196 182 171 161 152 142 132 125 117 112 111 102 94 89 85
6.4m pools + derived: 187 188 187 190 195 205 213 222 232 243 256 267 278 292 305 317 328 340 351 360 371 382 393 404 414 422 430 439 446 453 449 437 423 407 391 374 356 340 322 308 292 276 262 247 233 220 209 200 189 176 166 156 147 139 131 123 117 110 103 97

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 56.0 % of the reference's storage
- 6.4m pools + derived: L1 difference 37.0 % of the reference's storage
