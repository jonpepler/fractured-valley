| grid | area | columns | B per column (as stored, i64) | ns per column-step, 1 thread | ns per column-step, 4 threads | CFL step at the deepest water |
|---|---|---|---|---|---|---|
| 10 cm, k=1 | 0.128 km × 0.128 km | 1638400 | 96 | 327 | 87 | 10 ms |
| 1.6 m, k=16 | 1.024 km × 1.024 km | 409600 | 432 | 485 | 127 | 152 ms |
| 6.4 m, k=16 | 4.096 km × 4.096 km | 409600 | 432 | 478 | 119 | 615 ms |
| 25.6 m, k=16 | 8.192 km × 8.192 km | 102400 | 432 | 389 | 101 | 2461 ms |
| 25.6 m, k=1 | 8.192 km × 8.192 km | 102400 | 96 | 314 | 85 | 3034 ms |
