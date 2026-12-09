Output of `cargo run --release --bin gate` (seeds 1–6), 9 Dec 2026, 4-core cloud container.

| seed | test 2: samples / differences | test 3: samples / differences | dry hollows ≥ 100 m³ (largest) | test 7: land partitions, worst steps (bound 4); land turned to inland sea by the bound | test 8 coarse 0–3: cells / failures | test 8 at 102.4 m: nodes / failures | pits | test 1: plan equal (orders, threads) | lakes in the 26.2 km cell (km²) | largest lake (km²) | pools in 4 km (m³): count, largest |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | 37748736 / 0 | 84934656 / 0 | 0 (0.0 m³) | 14, 2; 0 converted | 55410 / 0 | 65536 / 0 | 0 | yes | 181 lakes; <0.001: 161, 0.001–0.01: 12, 0.01–0.1: 8, 0.1–1: 0, 1–10: 0, ≥10: 0 | 0.044 in the cell; terminal: none on this continent | 3762, 56.8 |
| 2 | 37748736 / 0 | 84934656 / 0 | 0 (0.0 m³) | 28, 2; 0 converted | 113015 / 0 | 65536 / 0 | 0 | yes | 217 lakes; <0.001: 198, 0.001–0.01: 12, 0.01–0.1: 7, 0.1–1: 0, 1–10: 0, ≥10: 0 | 0.069 in the cell; terminal: 247 (largest 247) | 3820, 26.4 |
| 3 | 37748736 / 0 | 84934656 / 0 | 0 (0.0 m³) | 29, 3; 0 converted | 118045 / 0 | 65536 / 0 | 0 | yes | 390 lakes; <0.001: 302, 0.001–0.01: 74, 0.01–0.1: 12, 0.1–1: 2, 1–10: 0, ≥10: 0 | 0.828 in the cell; terminal: 48, 98 (largest 98) | 3482, 159.5 |
| 4 | 37748736 / 0 | 84934656 / 0 | 0 (0.0 m³) | 13, 1; 0 converted | 52575 / 0 | 65536 / 0 | 0 | yes | 645 lakes; <0.001: 515, 0.001–0.01: 117, 0.01–0.1: 12, 0.1–1: 1, 1–10: 0, ≥10: 0 | 0.121 in the cell; terminal: none on this continent | 6762, 68.0 |
| 5 | 37748736 / 0 | 84934656 / 0 | 0 (0.0 m³) | 35, 3; 0 converted | 145780 / 0 | 65536 / 0 | 0 | yes | 701 lakes; <0.001: 637, 0.001–0.01: 51, 0.01–0.1: 10, 0.1–1: 3, 1–10: 0, ≥10: 0 | 0.450 in the cell; terminal: none on this continent | 4371, 16.4 |
| 6 | 37748736 / 0 | 84934656 / 0 | 0 (0.0 m³) | 17, 2; 0 converted | 71840 / 0 | 65536 / 0 | 0 | yes | 136 lakes; <0.001: 120, 0.001–0.01: 14, 0.01–0.1: 2, 0.1–1: 0, 1–10: 0, ≥10: 0 | 0.026 in the cell; terminal: 43 (largest 43) | 12099, 6.6 |

Costs: see costs.md (measured alone on a quiet machine; the costs this run printed were taken while other jobs ran, so they are left out).
