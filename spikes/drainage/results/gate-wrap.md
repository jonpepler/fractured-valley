Output of `cargo run --release --bin gate -- wrap`: a finite world of 8 × 8 partitions that wraps on both axes, its continent square shifted half a world so the continent straddles both seams. Seed 4's square is open ocean, so its row checks only sea (vacuous). The last column compares nodes at i and i + n·4^k, which the plan canonicalises to the same index, so it is true by construction, not evidence.

| seed | land partitions | test 7: worst steps to sea (bound 4) | test 8 coarse, levels 0–3: cells / failures | test 8 at 102.4 m across both seams: nodes / failures | plan equal at i and i + n·4^k |
|---|---|---|---|---|---|
| 1 | 11 | 2 | 43420 / 0 | 65536 / 0 | yes |
| 2 | 9 | 1 | 35879 / 0 | 65536 / 0 | yes |
| 3 | 13 | 2 | 54104 / 0 | 65536 / 0 | yes |
| 4 | 0 | 0 | 0 / 0 | 65536 / 0 | yes |
| 5 | 11 | 1 | 42912 / 0 | 65536 / 0 | yes |
| 6 | 10 | 1 | 38474 / 0 | 65536 / 0 | yes |
