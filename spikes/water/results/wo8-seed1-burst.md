
## The generator's water, left alone for the settle phase
| grid | water at start, m³ | left the map, m³ | moved between columns (½Σ|Δm|), m³ | max depth now, m |
|---|---|---|---|---|
| 25.6m pools | 60836 | 20625 | 10324 | 4.98 |
| 25.6m pools + derived | 60836 | 19387 | 9733 | 5.00 |
| 25.6m pools + storage only | 60836 | 20170 | 10117 | 4.98 |
| 6.4m pools | 60836 | 18055 | 9031 | 5.19 |
| 6.4m pools + derived | 60836 | 16030 | 8022 | 5.24 |
| 6.4m pools + storage only | 60836 | 17948 | 8977 | 5.19 |

## Level pools at the end
| grid | held in bodies at the end, m³ | at the start, m³ | captured from columns, m³ | merges | splits | overflows over saddles | tree nodes | pool pass, ns per column-step (serial wall) |
|---|---|---|---|---|---|---|---|---|
| 25.6m pools | 18495 | 17953 | 542 | 111 | 0 | 140 | 1552 | 16 |
| 25.6m pools + derived | 18495 | 17953 | 542 | 111 | 0 | 203 | 1552 | 15 |
| 25.6m pools + storage only | 18495 | 17953 | 542 | 111 | 0 | 205 | 1552 | 15 |
| 6.4m pools | 18495 | 17953 | 542 | 111 | 0 | 7982 | 1552 | 11 |
| 6.4m pools + derived | 18495 | 17953 | 542 | 111 | 0 | 14085 | 1552 | 12 |
| 6.4m pools + storage only | 18495 | 17953 | 542 | 111 | 0 | 12675 | 1552 | 10 |

## Cost (this machine, 4 threads)
| grid | columns | steps (CFL) | mean step ms | ns per column-step | ms per 50 ms tick | B per column |
|---|---|---|---|---|---|---|
| 25.6m pools | 1600 | 1615 | 1858 | 2741.8 | 0.030 | 829 |
| 25.6m pools + derived | 1600 | 1550 | 1935 | 2817.9 | 0.029 | 829 |
| 25.6m pools + storage only | 1600 | 1575 | 1905 | 2409.8 | 0.025 | 829 |
| 6.4m pools | 25600 | 6293 | 477 | 1618.7 | 1.087 | 819 |
| 6.4m pools + derived | 25600 | 6322 | 475 | 2226.3 | 1.501 | 819 |
| 6.4m pools + storage only | 25600 | 6803 | 441 | 1804.1 | 1.309 | 819 |
(ns per column-step is wall × threads: CPU time per column.)

## Outflow per minute, m³ (all edges)
| minute | 25.6m pools | 25.6m pools + derived | 25.6m pools + storage only | 6.4m pools | 6.4m pools + derived | 6.4m pools + storage only |
|---|---|---|---|---|---|---|
| 1 | 4948 | 4770 | 4864 | 4052 | 3625 | 4047 |
| 2 | 3248 | 3015 | 3111 | 2977 | 2604 | 2964 |
| 5 | 1807 | 1668 | 1777 | 1552 | 1381 | 1537 |
| 10 | 917 | 919 | 934 | 853 | 774 | 850 |
| 15 | 1106 | 838 | 977 | 901 | 695 | 845 |
| 20 | 1264 | 941 | 1220 | 1086 | 778 | 1041 |
| 25 | 751 | 787 | 772 | 745 | 710 | 765 |
| 30 | 524 | 595 | 567 | 537 | 570 | 550 |
| 35 | 392 | 460 | 418 | 424 | 448 | 433 |
| 40 | 322 | 365 | 335 | 341 | 365 | 348 |
| 45 | 263 | 290 | 267 | 289 | 303 | 295 |
| 50 | 218 | 233 | 223 | 242 | 263 | 248 |

## Against the 1.6 m reference (outflow in m³; error against the reference)
| grid | storm, 2nd half | error | draining after the storm | error | stored at end | error | books |
|---|---|---|---|---|---|---|---|
| 25.6m pools | 6046 | +50.4 % | 14164 | -6.7 % | 29048 | -16.6 % | exact (ledger 0 every minute) |
| 25.6m pools + derived | 4368 | +8.7 % | 15107 | -0.5 % | 31743 | -8.8 % | exact (ledger 0 every minute) |
| 25.6m pools + storage only | 5671 | +41.1 % | 14757 | -2.8 % | 29591 | -15.0 % | exact (ledger 0 every minute) |
| 6.4m pools | 5093 | +26.7 % | 14488 | -4.6 % | 32864 | -5.6 % | exact (ledger 0 every minute) |
| 6.4m pools + derived | 3666 | -8.8 % | 14353 | -5.5 % | 37241 | +7.0 % | exact (ledger 0 every minute) |
| 6.4m pools + storage only | 4817 | +19.8 % | 14745 | -2.9 % | 33171 | -4.7 % | exact (ledger 0 every minute) |

## Errors measured after the pre-rain settle (the gate's figures)
| grid | before the rain | storm, 2nd half | draining | storage after settling | stored at end | L1 |
|---|---|---|---|---|---|---|
| 25.6m pools | +21.2 % | +50.4 % | -6.7 % | -6.2 % | -16.6 % | 21.6 % |
| 25.6m pools + derived | +13.9 % | +8.7 % | -0.5 % | -2.0 % | -8.8 % | 15.5 % |
| 25.6m pools + storage only | +18.5 % | +41.1 % | -2.8 % | -6.0 % | -15.0 % | 20.5 % |
| 6.4m pools | +6.1 % | +26.7 % | -4.6 % | -2.6 % | -5.6 % | 8.9 % |
| 6.4m pools + derived | -5.8 % | -8.8 % | -5.5 % | +4.1 % | +7.0 % | 7.9 % |
| 6.4m pools + storage only | +5.5 % | +19.8 % | -2.9 % | -2.1 % | -4.7 % | 8.4 % |

## The rain's own response (outflow less the same grid's with no rain)
| grid | storm, 2nd half | draining | storage after settling | rain left on the map at the end |
|---|---|---|---|---|
| 25.6m pools | +117.3 % | -19.0 % | -3.5 % | 4132 m³ against 5334 |
| 25.6m pools + derived | +4.5 % | +1.4 % | -0.6 % | 5134 m³ against 5334 |
| 25.6m pools + storage only | +88.9 % | -11.1 % | -2.6 % | 4412 m³ against 5334 |
| 6.4m pools | +65.8 % | -12.2 % | -1.6 % | 4782 m³ against 5334 |
| 6.4m pools + derived | -14.3 % | -6.9 % | +2.1 % | 6073 m³ against 5334 |
| 6.4m pools + storage only | +46.4 % | -9.0 % | -0.9 % | 5033 m³ against 5334 |
reference response per minute from the rain's start: 8 33 73 113 168 211 246 283 339 402 435 428 419 405 388 368 346 324 300 280 259 241 223 210 195 185 172 163 153 146 139 132 125 120 115 109 104 99 96 91
25.6m pools response: 45 129 210 318 443 528 591 653 700 748 649 542 468 411 352 283 271 248 215 186 170 149 138 128 118 108 105 106 98 97 90 78 71 68 62 61 58 53 50 50
25.6m pools + derived response: 12 39 74 130 178 217 247 288 362 434 443 434 427 417 396 384 363 330 300 279 262 259 239 221 205 190 179 172 170 149 142 130 121 113 106 99 93 87 80 78
25.6m pools + storage only response: 7 68 153 217 303 408 495 574 628 694 653 567 486 423 368 327 296 278 264 229 204 186 165 152 141 128 121 115 114 105 101 94 76 73 67 62 62 56 55 54
6.4m pools response: 35 97 166 214 285 364 436 493 555 608 570 501 453 402 358 318 288 262 234 213 193 182 172 163 151 143 132 122 117 111 109 104 97 91 86 81 77 75 73 67
6.4m pools + derived response: 12 34 62 93 137 179 215 248 287 341 369 371 368 364 356 340 321 303 286 269 251 234 214 201 190 178 168 159 149 142 133 125 117 111 106 102 101 95 91 86
6.4m pools + storage only response: 18 66 122 181 228 291 371 442 505 560 553 500 462 416 376 335 306 277 248 226 204 190 180 170 158 149 138 128 122 116 112 110 103 98 91 86 82 79 77 71

## Outflow per minute from the rain's start, m³
reference: 781 748 748 738 758 771 776 791 817 865 872 855 821 799 762 733 694 664 626 597 566 539 512 489 467 446 428 409 394 379 366 351 339 327 317 306 296 286 278 269
25.6m pools: 919 925 969 1015 1106 1148 1178 1212 1243 1264 1135 1009 905 833 751 671 638 603 562 524 493 461 437 412 392 371 360 351 335 322 308 294 285 274 263 254 244 234 224 218
25.6m pools + derived: 864 841 831 839 838 840 831 858 898 941 922 890 860 829 787 756 719 676 634 595 565 549 517 487 460 437 415 398 386 365 347 333 318 304 290 277 264 252 240 233
25.6m pools + storage only: 893 892 930 936 977 1044 1089 1143 1176 1220 1146 1042 931 850 772 714 665 630 606 567 532 498 468 440 418 393 376 361 352 335 320 308 291 280 267 258 249 238 230 223
6.4m pools: 844 840 871 861 901 945 990 1021 1051 1086 1023 943 873 813 745 697 644 610 567 537 506 486 464 445 424 404 387 368 357 341 336 322 312 298 289 276 267 259 251 242
6.4m pools + derived: 739 708 697 687 695 709 714 727 739 778 782 772 750 735 710 686 654 626 597 570 541 516 489 467 448 429 413 395 380 365 352 338 326 313 303 294 289 279 271 263
6.4m pools + storage only: 825 810 828 830 845 875 926 972 1003 1041 1007 944 882 828 765 715 664 626 582 550 519 496 475 453 433 412 394 376 364 348 339 329 318 305 295 283 273 264 257 248

## Storage per 25.6 m block at the end, against the reference
- 25.6m pools: L1 difference 21.6 % of the reference's storage
- 25.6m pools + derived: L1 difference 15.5 % of the reference's storage
- 25.6m pools + storage only: L1 difference 20.5 % of the reference's storage
- 6.4m pools: L1 difference 8.9 % of the reference's storage
- 6.4m pools + derived: L1 difference 7.9 % of the reference's storage
- 6.4m pools + storage only: L1 difference 8.4 % of the reference's storage
