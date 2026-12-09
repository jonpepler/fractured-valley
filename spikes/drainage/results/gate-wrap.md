Output of `cargo run --release --bin gate -- wrap`: a finite world of 8 × 8 partitions that wraps on both axes, its continent square shifted half a world so the continent straddles both seams (seed 4's continent square is all ocean). 9 Dec 2026.

| seed | land partitions | test 7: worst steps to sea (bound 4) | test 8 coarse, levels 0–3: cells / failures | test 8 at 102.4 m across both seams: nodes / failures | plan equal at i and i + n·4^k |
|---|---|---|---|---|---|
| 1 | 19 | 2 | 80576 / 0 | 65536 / 0 | yes |
| 2 | 22 | 2 | 91899 / 0 | 65536 / 0 | yes |
| 3 | 21 | 2 | 90506 / 0 | 65536 / 0 | yes |
| 4 | 0 | 0 | 0 / 0 | 65536 / 0 | yes |
| 5 | 26 | 3 | 109345 / 0 | 65536 / 0 | yes |
| 6 | 22 | 2 | 88898 / 0 | 65536 / 0 | yes |
