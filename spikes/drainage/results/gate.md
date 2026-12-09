Output of `cargo run --release --bin gate` (seeds 1–6), 9 Dec 2026, 4-core cloud container.

| seed | test 2: samples / differences | test 3: samples / differences | dry hollows ≥ 100 m³ (largest) | test 7: land partitions, worst steps (bound 4) | test 8 coarse 0–3: cells / failures | test 8 at 102.4 m: nodes / failures | pits | test 1: plan equal (orders, threads) | lakes in the 26.2 km cell (km²) | largest lake (km²) | pools in 4 km (m³): count, largest |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 37748736 / 0 | 84934656 / 0 | 0 (0.0 m³) | 23, 3 | 97086 / 0 | 65536 / 0 | 0 | yes | 345 lakes; <0.001: 316, 0.001–0.01: 16, 0.01–0.1: 12, 0.1–1: 1, 1–10: 0, ≥10: 0 | 0.245 in the cell; terminal: none on this continent | 7796, 24.4 |
| 2 | 37748736 / 0 | 84934656 / 0 | 0 (0.0 m³) | 32, 3 | 126676 / 0 | 65536 / 0 | 0 | yes | 322 lakes; <0.001: 298, 0.001–0.01: 19, 0.01–0.1: 5, 0.1–1: 0, 1–10: 0, ≥10: 0 | 0.033 in the cell; terminal: 247, 77, 23 (largest 247) | 12582, 15.0 |
| 3 | 37748736 / 0 | 84934656 / 0 | 0 (0.0 m³) | 27, 3 | 108938 / 0 | 65536 / 0 | 0 | yes | 685 lakes; <0.001: 575, 0.001–0.01: 91, 0.01–0.1: 14, 0.1–1: 5, 1–10: 0, ≥10: 0 | 0.265 in the cell; terminal: 48, 98 (largest 98) | 3632, 221.6 |
| 4 | 37748736 / 0 | 84934656 / 0 | 0 (0.0 m³) | 38, 3 | 156907 / 0 | 65536 / 0 | 0 | yes | 371 lakes; <0.001: 349, 0.001–0.01: 15, 0.01–0.1: 7, 0.1–1: 0, 1–10: 0, ≥10: 0 | 0.085 in the cell; terminal: 100, 499 (largest 499) | 6190, 5.8 |
| 5 | 37748736 / 0 | 84934656 / 0 | 0 (0.0 m³) | 42, 4 | 175600 / 0 | 65536 / 0 | 0 | yes | 277 lakes; <0.001: 251, 0.001–0.01: 18, 0.01–0.1: 7, 0.1–1: 1, 1–10: 0, ≥10: 0 | 0.163 in the cell; terminal: 65 (largest 65) | 27870, 15.2 |
| 6 | 37748736 / 0 | 84934656 / 0 | 0 (0.0 m³) | 30, 2 | 127647 / 0 | 65536 / 0 | 0 | yes | 636 lakes; <0.001: 513, 0.001–0.01: 106, 0.01–0.1: 17, 0.1–1: 0, 1–10: 0, ≥10: 0 | 0.094 in the cell; terminal: 43, 324 (largest 324) | 3314, 151.8 |

Costs: see costs.md (measured alone on a quiet machine; the costs this run printed were taken while renders ran, so they are left out).
