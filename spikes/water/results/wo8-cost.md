## One-off derivation, one thread
- fine steady storage: 50.2 s for 409600 fine cells (122.6 µs each)
- 25.6 m columns: tables 0.071 s for 1600 columns (44.6 µs each); with their fine cells' share, 31435 µs per column
- 6.4 m columns: tables 0.351 s for 25600 columns (13.7 µs each); with their fine cells' share, 1976 µs per column
## Cost per column-step, one thread (1 km² of the valley, 40 cm ground)
| setting | still: ns per column-step | of which the pool pass | in 30 mm/h rain: ns per column-step | of which the pool pass |
|---|---|---|---|---|
| 25.6m + pools ≥ 100 m³ | 467 | 8 | 458 | 9 |
| 25.6m + pools ≥ 100 m³ + derived | 199 | 8 | 582 | 12 |
| 6.4m + pools ≥ 100 m³ | 366 | 6 | 459 | 9 |
| 6.4m + pools ≥ 100 m³ + derived | 254 | 5 | 514 | 9 |
