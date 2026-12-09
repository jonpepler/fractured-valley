Output of `cargo run --release --bin gate -- costs`, run alone on a quiet 4-core container, 9 Dec 2026. Plan: every 102.4 m node of the 26.2 km coastal cell on a fresh plan, 1 thread. `height()`: 10⁶ columns around an inland river, second pass. Lake fill: 3 × 3 tiles (1.51 km²) on a fresh plan, 4 threads. Today's figures: `today-costs.txt` (same machine).


| seed | plan, ms per km² (budget 10) | `height()`, ns per column, warm, 1 thread (budget 250; today 110–115) | lake fill, s per km², 4 threads (today 0.80–1.11 on this machine) |
|---|---|---|---|
| 1 | 0.38 | 199 | 1.02 |
| 2 | 0.39 | 189 | 1.00 |
| 3 | 0.41 | 183 | 0.99 |
| 4 | 0.45 | 193 | 1.02 |
| 5 | 0.41 | 186 | 1.00 |
| 6 | 0.37 | 182 | 0.96 |
