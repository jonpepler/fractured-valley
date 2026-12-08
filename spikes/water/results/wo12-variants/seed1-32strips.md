
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools + derived | 8660 | 2459 | 1298 | 1.00 |
| 6.4m pools + derived | 8660 | 2540 | 1307 | 0.95 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 7 |
| 6.4m pools + derived | 545 | 545 | 0 | 0 | 0 | 0 | 219 | 12 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | 1600 | 1811 | 2319 | 3373.2 | 0.029 | 1085 |
| 6.4m pools + derived | 25600 | 7371 | 570 | 5182.5 | 2.910 | 1075 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools + derived | 6.4m pools + derived |
|---|---|---|
| 1 | 880 | 736 |
| 2 | 235 | 276 |
| 5 | 171 | 192 |
| 10 | 150 | 174 |
| 15 | 198 | 190 |
| 20 | 267 | 240 |
| 25 | 335 | 303 |
| 30 | 396 | 355 |
| 35 | 437 | 402 |
| 40 | 480 | 441 |
| 45 | 375 | 383 |
| 50 | 282 | 309 |
| 55 | 203 | 241 |
| 60 | 151 | 187 |
| 65 | 112 | 142 |
| 70 | 84 | 107 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools + derived | 6274 | -2.6 % | 6814 | -1.1 % | 5236 | +38.9 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 5720 | -11.2 % | 7516 | +9.1 % | 5216 | +38.4 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools + derived | -25.3 % | -2.6 % | -1.1 % | +16.8 % | +38.9 % | 55.9 % |
| 6.4m pools + derived | -22.9 % | -11.2 % | +9.1 % | +18.4 % | +38.4 % | 42.4 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools + derived | -3.0 % | -2.7 % | +4.9 % | 1926 m³ against 1740 |
| 6.4m pools + derived | -14.0 % | +8.7 % | +16.4 % | 2357 m³ against 1740 |

## Where the water is at the end (L1 per 25.6 m block, % of the reference's storage), split
| grid | all (as above) | start-up water alone (no-rain runs) | the rain's own water (wet − dry) |
|---|---|---|---|
| 25.6m pools + derived | 55.9 % | 36.8 % | 25.6 % |
| 6.4m pools + derived | 42.4 % | 24.5 % | 21.2 % |
reference response per minute from the rain's start: 3 11 24 39 56 77 98 119 140 162 184 208 229 251 270 289 306 323 337 351 363 375 386 397 406 416 424 432 439 447 445 433 416 396 374 353 331 309 289 269 251 234 218 203 189 176 164 153 143 134 125 117 109 102 96 90 84 79 74 70
25.6m pools + derived response: 12 32 46 63 79 94 108 131 154 173 192 205 229 247 263 277 293 307 322 340 351 362 373 379 392 405 415 425 435 443 424 410 386 371 348 328 310 299 272 260 243 227 215 199 186 181 167 154 146 137 128 119 113 106 100 100 92 85 78 74
6.4m pools + derived response: 6 15 22 32 45 61 78 93 109 126 146 163 181 200 218 234 247 262 277 291 304 318 331 343 355 367 376 386 395 404 402 393 382 370 356 343 330 315 302 289 274 261 247 236 225 213 202 191 183 174 165 156 147 139 131 124 118 112 105 99

## Outflow per minute from the rain's start, m³
reference: 225 220 219 220 225 234 243 253 264 277 292 308 323 338 352 365 377 389 399 409 418 426 434 441 449 455 461 467 473 478 475 461 442 421 398 375 352 330 308 288 268 250 234 218 203 190 177 166 155 145 136 127 119 112 105 98 92 87 82 77
25.6m pools + derived: 156 168 177 187 198 209 220 237 253 267 281 289 308 321 335 345 358 368 381 396 405 414 423 427 437 448 457 465 473 480 458 441 417 400 375 354 334 322 296 282 263 247 233 217 203 197 182 170 161 151 142 132 126 118 112 111 102 96 88 84
6.4m pools + derived: 175 179 180 184 190 201 210 220 230 240 254 264 277 290 303 314 323 334 345 355 365 375 385 393 402 411 419 426 433 441 436 425 413 398 383 369 354 338 324 309 294 280 265 253 241 229 217 206 197 187 178 168 158 150 142 134 127 121 114 107

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools + derived: L1 difference 55.9 % of the reference's storage
- 6.4m pools + derived: L1 difference 42.4 % of the reference's storage
