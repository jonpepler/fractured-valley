Output of `cargo run --release --bin gate -- costs`, run alone on a quiet 4-core container, 9 Dec 2026. Plan: every 102.4 m node of the 26.2 km coastal cell on a fresh plan, 1 thread. `height()`: 10⁶ columns around an inland river, second pass. Lake fill: 3 × 3 tiles (1.51 km²) on a fresh plan, 4 threads. Today's figures: `today-costs.txt`, measured straight after on the same machine.


| seed | plan, ms per km² (budget 10) | `height()`, ns per column, warm, 1 thread (budget 250; today 111–115) | lake fill, s per km², 4 threads (today 0.73–1.05 on this machine) |
|---|---|---|---|
| 1 | 0.42 | 145 | 0.94 |
| 2 | 0.52 | 138 | 0.87 |
| 3 | 0.52 | 139 | 0.82 |
| 4 | 0.38 | 139 | 0.78 |
| 5 | 0.44 | 133 | 0.91 |
| 6 | 0.45 | 138 | 0.86 |
