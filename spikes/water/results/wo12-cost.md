# Work order 12: what 32 strips cost against 16

One thread, `valley --derived --cost --strips 16` then `--strips 32`, run back to back while the burst gate and the river run used the other cores (so ±10–20 %). Seed 1, 1 km² of the valley.

## 16 strips
## One-off derivation, one thread
- fine steady storage: 49.9 s for 409600 fine cells (121.8 µs each)
- 25.6 m columns: tables 0.063 s for 1600 columns (39.6 µs each); with their fine cells' share, 31212 µs per column
- 6.4 m columns: tables 0.346 s for 25600 columns (13.5 µs each); with their fine cells' share, 1962 µs per column
## Cost per column-step, one thread (1 km² of the valley, 40 cm ground)
| setting | still: ns per column-step | of which the pool pass | in 30 mm/h rain: ns per column-step | of which the pool pass |
|---|---|---|---|---|
| 25.6m + pools ≥ 100 m³ | 439 | 6 | 435 | 6 |
| 25.6m + pools ≥ 100 m³ + derived | 145 | 5 | 499 | 6 |
| 6.4m + pools ≥ 100 m³ | 380 | 5 | 484 | 7 |
| 6.4m + pools ≥ 100 m³ + derived | 195 | 4 | 588 | 8 |

## 32 strips (WO12)
## One-off derivation, one thread
- fine steady storage: 49.9 s for 409600 fine cells (121.8 µs each)
- 25.6 m columns: tables 0.075 s for 1600 columns (46.7 µs each); with their fine cells' share, 31223 µs per column
- 6.4 m columns: tables 0.364 s for 25600 columns (14.2 µs each); with their fine cells' share, 1963 µs per column
## Cost per column-step, one thread (1 km² of the valley, 40 cm ground)
| setting | still: ns per column-step | of which the pool pass | in 30 mm/h rain: ns per column-step | of which the pool pass |
|---|---|---|---|---|
| 25.6m + pools ≥ 100 m³ | 462 | 7 | 493 | 8 |
| 25.6m + pools ≥ 100 m³ + derived | 277 | 7 | 661 | 8 |
| 6.4m + pools ≥ 100 m³ | 389 | 6 | 504 | 8 |
| 6.4m + pools ≥ 100 m³ + derived | 206 | 5 | 797 | 12 |

## Per 50 ms tick, per km², one thread

ns per column-step × columns × (50 ms ÷ the grid's mean step on seed 1's gate run: 25.6 m 2 260 ms with 16 strips, 2 319 ms with 32; 6.4 m 573 / 570 ms; results/wo12-gate/seed1*.md).

| grid (pools + derived) | 16 strips, still / rain | 32 strips, still / rain |
|---|---|---|
| 25.6 m (1 600 columns) | 5.1 / 17.7 µs | 9.6 / 22.8 µs |
| 6.4 m (25 600 columns) | 436 / 1314 µs | 463 / 1790 µs |

Memory: 16 more strip heights and prefix sums per coarse column, i64: +256 B per column (the stage curve's level search takes 5 bisection steps instead of 4).
