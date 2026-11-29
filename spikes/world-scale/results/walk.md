# Spike C: walkable 1 km² (`cargo run --release --bin walk`)

Valley 1 km × 1 km × 64 m at 10 cm (seed 0x5eed0f7a11e7); meadow Meadow { x: 6050, y: 3000, r: 200 }; materialisation radius 32 m, fine ownership 26 m, far-field rate 410 fine columns per 3.2 s.

## Along the walk

| tick | segment | y (m) | resident bricks | awake bricks | awake cells | burning cells | far columns | coarse cells | edited cells | memory (MiB) | gen (ms) | physics (ms) | GPU est. 4 phases (ms) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 200 | walk in (1.5 m/s) | 255 | 7008 | 0 | 0 | 0 | 0 | 0 | 0 | 4.2 | 0.69 | 0.00 | 0.00 |
| 400 | walk in (1.5 m/s) | 270 | 7005 | 0 | 0 | 0 | 0 | 0 | 2564 | 4.4 | 0.51 | 0.00 | 0.00 |
| 600 | walk in (1.5 m/s) | 285 | 7041 | 34 | 17408 | 226 | 0 | 3 | 2564 | 5.9 | 0.68 | 0.91 | 1.57 |
| 800 | watch the fire (20 s) | 300 | 7114 | 228 | 116736 | 3268 | 0 | 52 | 2564 | 10.3 | 0.74 | 6.07 | 10.56 |
| 1000 | watch the fire (20 s) | 300 | 7669 | 631 | 323072 | 9999 | 0 | 189 | 2564 | 27.0 | 0.32 | 25.32 | 29.21 |
| 1200 | walk away (1.5 m/s) | 300 | 8433 | 1198 | 613376 | 20114 | 0 | 397 | 2564 | 49.5 | 0.56 | 33.63 | 55.46 |
| 1400 | walk away (1.5 m/s) | 315 | 9722 | 1500 | 768000 | 23592 | 5 | 583 | 11323 | 51.2 | 1.24 | 31.34 | 69.44 |
| 1600 | walk away (1.5 m/s) | 330 | 9347 | 372 | 190464 | 4704 | 16 | 937 | 45125 | 51.3 | 0.62 | 8.20 | 17.22 |
| 1800 | walk away (1.5 m/s) | 345 | 7562 | 6 | 3072 | 0 | 19 | 1298 | 59834 | 50.3 | 0.65 | 0.13 | 0.28 |
| 2000 | walk away (1.5 m/s) | 360 | 7133 | 0 | 0 | 0 | 19 | 1641 | 73790 | 50.7 | 0.71 | 0.00 | 0.00 |
| 2200 | walk away (1.5 m/s) | 375 | 6998 | 0 | 0 | 0 | 16 | 1906 | 90644 | 51.8 | 0.52 | 0.00 | 0.00 |
| 2400 | run back (6 m/s) | 338 | 6976 | 28 | 14336 | 133 | 15 | 2130 | 106621 | 52.7 | 2.23 | 0.57 | 1.30 |
| 2600 | watch again (30 s) | 300 | 11100 | 2648 | 1355776 | 6662 | 7 | 2303 | 112345 | 101.8 | 0.26 | 85.29 | 122.59 |
| 2800 | watch again (30 s) | 300 | 11634 | 3050 | 1561600 | 8870 | 5 | 2499 | 115940 | 103.0 | 0.25 | 99.97 | 141.20 |
| 3000 | watch again (30 s) | 300 | 11754 | 3118 | 1596416 | 7541 | 6 | 2627 | 117287 | 103.3 | 0.31 | 153.79 | 144.35 |
| 3200 | walk away (1.5 m/s) | 295 | 11806 | 2738 | 1401856 | 3778 | 3 | 2743 | 120803 | 102.8 | 0.82 | 87.35 | 126.76 |
| 3400 | walk away (1.5 m/s) | 280 | 10714 | 1441 | 737792 | 696 | 5 | 2781 | 124818 | 100.2 | 0.72 | 32.89 | 66.71 |
| 3600 | walk away (1.5 m/s) | 265 | 8825 | 685 | 350720 | 375 | 6 | 2756 | 125882 | 97.9 | 0.60 | 14.87 | 31.71 |
| 3800 | walk away (1.5 m/s) | 250 | 7901 | 25 | 12800 | 0 | 5 | 2709 | 128193 | 96.4 | 0.59 | 0.48 | 1.16 |
| 4000 | walk away (1.5 m/s) | 235 | 7331 | 0 | 0 | 0 | 0 | 2644 | 128193 | 96.0 | 0.83 | 0.00 | 0.00 |
| 4200 | walk away (1.5 m/s) | 220 | 7451 | 0 | 0 | 0 | 0 | 2566 | 128193 | 96.7 | 1.05 | 0.00 | 0.00 |
| 4400 | walk away (1.5 m/s) | 205 | 7276 | 0 | 0 | 0 | 0 | 2502 | 128193 | 96.6 | 0.65 | 0.00 | 0.00 |
| 4600 | walk away (1.5 m/s) | 190 | 7254 | 0 | 0 | 0 | 0 | 2420 | 128193 | 96.6 | 0.70 | 0.00 | 0.00 |

## Per segment

| segment | ticks | max awake cells | physics mean / max (ms) | gen mean / p99 / max (ms) | regrid p99 / max (ms) | coarse step max (ms) | max memory (MiB) |
|---|---|---|---|---|---|---|---|
| walk in (1.5 m/s) | 799 | 109568 | 0.59 / 5.53 | 0.097 / 0.67 / 35.18 | 2.61 / 38.12 | 0.03 | 10.2 |
| watch the fire (20 s) | 400 | 595968 | 16.27 / 39.19 | 0.031 / 0.44 / 0.74 | 10.32 / 10.43 | 0.37 | 49.4 |
| walk away (1.5 m/s) | 2671 | 1634816 | 14.99 / 150.90 | 0.076 / 1.10 / 1.69 | 37.13 / 48.54 | 5.00 | 103.4 |
| run back (6 m/s) | 267 | 1166336 | 11.99 / 93.29 | 0.272 / 4.44 / 4.96 | 28.48 / 36.35 | 3.12 | 100.7 |
| watch again (30 s) | 600 | 1607680 | 104.47 / 231.14 | 0.047 / 0.79 / 2.79 | 37.78 / 38.99 | 3.88 | 103.3 |

Peak activity at tick 3149 (walk away (1.5 m/s)): 3193 awake bricks (183 with flames, 1900 all-air plume), 1.63 M cells.
- Stand-in physics: 133.2 ms on one thread, 81 ns per awake cell.
- fv-core at the same cell count (~100 ms per 110 592 cells on 4 threads, §23): ~1478 ms.
- GPU, scaled from the M4 Pro (§25): diffusion ~44.3 ms (3.0 ms per 110 592 cells), all four phases ~147.8 ms (~10 ms per 110 592).
- Awake state here: 21632 B per brick (42 B per cell, i64 stores, one copy plus scratch); the compact layout (80 B per cell double-buffered at 160) would be 249 MiB.
- Edit log at the end of the walk: 128193 cells, 0.87 MiB raw, 0.05 MiB deflated.

Worst tick: **231.1 ms** at tick 2933 (watch again (30 s): gen 0.00, physics 231.14, regrid 0.00, coarse 0.00).

Quiet world (ticks 1–199, before any dig or fire): 0 awake bricks, 0 stored coarse cells, physics ≤ 0.000 ms, 6957 materialised bricks in 4.2 MiB (1 B per materialised cell).

Rerun: 47 of 47 hashes (every 100 ticks) equal; final 0x93de530bbd266f68 vs 0x93de530bbd266f68.

## Far field against fine all along (A4)

| | walk (fine near, far-field away) | fine all along |
|---|---|---|
| fuel burnt at 10 cm (kg) | 114.98 | 502.51 |
| fuel burnt by the far-field sweep (kg) | 387.54 | 0.00 |
| of which leaves, at 10 cm (kg) | 0.00 | 0.00 |
| cells burnt or part-burnt | 125629 | 125629 |
| far-field fronts handed back to 10 cm | 12 | 0 |
| burnt in both | 125629 | |
| last tick with a flame or far front | 3967 | 5338 |
| still at the end (4737 ticks): awake bricks / burning cells | 0 / 0 | 8795 / 3 |
| heat to the climate (MJ) | 7517.7 | 4390.3 |
| peak awake cells | 1634816 | 4715008 |
| physics CPU over the run (s) | 112.9 | 1066.5 |
| books (energy, mass) gap at the end | (0, 0) | (0, 0) |
