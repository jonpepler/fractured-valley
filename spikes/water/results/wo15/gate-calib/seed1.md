
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 8660 | 2521 | 1355 | 1.03 |
| 6.4m pools + derived | 8660 | 2807 | 1447 | 0.93 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 11 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 11 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1770 | 2373 | 4451.3 | 0.038 | 989 |
| 6.4m pools + derived | 25600 | 7574 | 555 | 3163.1 | 1.825 | 955 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 878 | 766 |
| 2 | 239 | 302 |
| 5 | 177 | 218 |
| 10 | 160 | 199 |
| 15 | 196 | 199 |
| 20 | 261 | 243 |
| 25 | 327 | 307 |
| 30 | 395 | 366 |
| 35 | 448 | 422 |
| 40 | 476 | 462 |
| 45 | 379 | 396 |
| 50 | 285 | 306 |
| 55 | 206 | 228 |
| 60 | 150 | 168 |
| 65 | 114 | 123 |
| 70 | 87 | 91 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6312 | -2.0 % | 6883 | -0.1 % | 5120 | +35.9 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 5958 | -7.5 % | 7313 | +6.1 % | 4801 | +27.4 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -23.4 % | -2.0 % | -0.1 % | +15.4 % | +35.9 % | 52.5 % |
| 6.4m pools + derived | -14.8 % | -7.5 % | +6.1 % | +14.5 % | +27.4 % | 31.5 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | -2.1 % | -1.0 % | +3.5 % | 1870 m³ against 1740 |
| 6.4m pools + derived | -8.1 % | +7.2 % | +8.2 % | 2049 m³ against 1740 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 52.5 % | 35.3 % | 23.4 % |
| 6.4m pools + derived | 31.5 % | 23.1 % | 13.1 % |
reference response per minute from the rain's start: 3 11 24 39 56 77 98 119 140 162 184 208 229 251 270 289 306 323 337 351 363 375 386 397 406 416 424 432 439 447 445 433 416 396 374 353 331 309 289 269 251 234 218 203 189 176 164 153 143 134 125 117 109 102 96 90 84 79 74 70
25.6m pools + derived response: 11 29 39 56 72 91 109 121 138 166 184 201 214 236 257 273 290 305 322 340 354 365 374 389 404 413 424 436 444 442 430 414 394 366 353 336 314 304 282 265 248 232 216 202 190 182 167 157 147 137 130 118 112 107 104 102 100 91 84 79
6.4m pools + derived response: 6 13 23 32 46 63 79 97 114 132 152 172 191 210 229 247 263 280 296 310 324 339 355 369 381 393 404 415 424 432 429 418 406 391 374 357 340 323 305 289 274 258 242 229 215 202 191 179 169 158 148 139 131 122 115 110 103 97 90 85

## Outflow per minute from the rain's start, m³
reference: 225 220 219 220 225 234 243 253 264 277 292 308 323 338 352 365 377 389 399 409 418 426 434 441 449 455 461 467 473 478 475 461 442 421 398 375 352 330 308 288 268 250 234 218 203 190 177 166 155 145 136 127 119 112 105 98 92 87 82 77
25.6m pools + derived: 164 175 176 186 196 209 220 230 245 261 273 285 294 312 327 340 353 366 380 395 407 417 422 435 448 455 464 474 480 476 462 444 422 393 379 361 337 327 303 285 267 250 233 218 206 198 184 171 160 150 142 130 123 118 114 113 110 101 94 87
6.4m pools + derived: 197 196 196 196 199 207 215 223 232 243 256 269 281 294 307 320 332 345 356 366 378 388 401 413 422 431 440 448 456 462 457 445 431 415 396 378 360 341 323 306 290 273 257 242 228 215 203 190 180 168 157 148 139 131 123 117 110 103 97 91

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 52.5 % of the reference's storage
- 6.4m pools + derived: L1 difference 31.5 % of the reference's storage
