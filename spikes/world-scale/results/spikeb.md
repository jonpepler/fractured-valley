Domain 9.6 × 3.2 × 3.2 m: 24×8×8 coarse cells of 40 cm, 96×32×32 = 98304 fine cells of 10 cm in 192 bricks of 8³.
Coarse step 200 ms, 4 fine substeps of 50 ms. Level edge at x = 4.8 m. Flow: one roll in x–z, swinging every 8 s; worst Σ|q| per cell 0.324 fine, 0.293 coarse (of 1).

### 1. Refine → coarsen cycles, static field

- cycles: 100 (each: coarsen all, refine a shifted patch, coarsen all, refine the first patch)
- worst total gap, any field: 0; coarse level changed in 0 of 400 regrids
- state hash after 1 cycle ad26052da43ce0b6, after 100: ad26052da43ce0b6 (identical)
- 10 cm detail lost on the first coarsen–refine (the A4 loss; then fixed): max 24843 mK per fine cell
- remainder moment per parent (x, y, z; units × eighths of a coarse cell, 200 000 flat parents): fair -0.02 / -0.00 / -0.04; index order -2.5 / -10.0 / -39.9

### 2. Soot carried through the level edge (100 coarse steps, 20 s)

| run | soot gap | oxygen gap | heat gap | mass / energy gap | min cell | soot L1 vs fine (ppm) | temp err max / mean (mK) | burnt | cell-steps (× uniform 10 cm) | ms | bricks refined |
|---|---|---|---|---|---|---|---|---|---|---|---|
| uniform 10 cm (reference) | 0 | 0 | 0 | 0 / 0 | 0 | 0 | 0 / 0 | 0 | 39321600 (1.00×) | 2902 | 192–192 |
| AMR, patch left of edge, refluxed | 0 | 0 | 0 | 0 / 0 | 0 | 51888 | 0 / 0 | 0 | 19737600 (0.50×) | 1406 | 96–96 |
| AMR, patch left of edge, not refluxed | 15173616 | 9960 | 8336 | 15182552 / 8336 | 0 | 59248 | 0 / 0 | 0 | 19737600 (0.50×) | 1404 | 96–96 |
| uniform 40 cm | 0 | 0 | 0 | 0 / 0 | 0 | 279564 | 0 / 0 | 0 | 153600 (0.00×) | 13 | 0–0 |

### 3. Heat diffusion across the level edge, still air (100 coarse steps, 20 s)

| run | heat gap | mass / energy gap | min cell | soot L1 vs fine (ppm) | temp err max / mean (mK) | burnt | cell-steps (× uniform 10 cm) | ms | bricks refined |
|---|---|---|---|---|---|---|---|---|---|
| uniform 10 cm (reference) | 0 | 0 / 0 | 0 | 0 | 0 / 0 | 0 | 39321600 (1.00×) | 2389 | 192–192 |
| AMR, patch left of edge, refluxed | 0 | 0 / 0 | 0 | 0 | 830 / 51 | 0 | 19737600 (0.50×) | 1191 | 96–96 |
| AMR, patch left of edge, not refluxed | 20701634464 | 0 / 20701634464 | 0 | 0 | 2835 / 182 | 0 | 19737600 (0.50×) | 1301 | 96–96 |
| uniform 40 cm | 0 | 0 / 0 | 0 | 0 | 7618 / 270 | 0 | 153600 (0.00×) | 10 | 0–0 |

### 4. Fire front crossing the level edge (120 coarse steps, 24 s)

| run | soot gap | mass / energy gap | min cell | soot L1 vs fine (ppm) | temp err max / mean (mK) | ignition beyond the edge | cell-steps (× uniform 10 cm) | ms | bricks refined |
|---|---|---|---|---|---|---|---|---|---|
| uniform 10 cm (reference) | 9215952 | 0 / 0 | 0 | 0 | 0 / 0 | 48/96 lit (ref 48), first at 8.2 (s), delay mean +0.0 / +0…+0 steps | 47185920 (1.00×) | 3435 | 192–192 |
| AMR, patch left of edge, refluxed | 9216000 | 0 / 0 | 0 | 257980 | 313457 / 12459 | 48/96 lit (ref 48), first at 9.0 (s), delay mean -0.1 / -4…+4 steps | 23685120 (0.50×) | 1590 | 96–96 |
| AMR, patch left of edge, not refluxed | 9106962 | 8633854 / 129105160920 | 0 | 261754 | 312192 / 12286 | 48/96 lit (ref 48), first at 8.8 (s), delay mean -0.3 / -4…+4 steps | 23685120 (0.50×) | 1616 | 96–96 |
| AMR, adaptive (follows the fire) | 9216000 | 0 / 0 | 0 | 138260 | 295518 / 8394 | 48/96 lit (ref 48), first at 8.0 (s), delay mean -2.5 / -5…-1 steps | 29739840 (0.63×) | 2076 | 24–176 |
| uniform 40 cm | 192000 | 0 / 0 | 0 | 979995 | 1081018 / 57376 | 0/96 lit (ref 48), first at never (s), delay mean +0.0 / +0…+0 steps | 184320 (0.00×) | 16 | 0–0 |

### 5. Right half held at 40 cm from 6 s to 14 s, then refined again

| run | soot gap | mass / energy gap | min cell | soot L1 vs fine (ppm) | temp err max / mean (mK) | ignition beyond the edge | cell-steps (× uniform 10 cm) | ms | bricks refined |
|---|---|---|---|---|---|---|---|---|---|
| at re-entry (t = 14 s) | 8145920 | 0 / 0 | 0 | 279360 | 1109439 / 12701 | 38/96 lit (ref 36), first at 9.0 (s), delay mean +0.6 / -3…+4 steps | 19691520 (0.72×) | 1361 | 96–192 |
| end (t = 24 s), 10 s after re-entry | 9216000 | 0 / 0 | 0 | 144423 | 327862 / 8443 | 48/96 lit (ref 48), first at 9.0 (s), delay mean -1.4 / -10…+4 steps | 39352320 (0.83×) | 2720 | 96–192 |

### 6. Regrid while the plume moves (100 coarse steps); same run twice identical: true

| run | soot gap | oxygen gap | heat gap | mass / energy gap | min cell | soot L1 vs fine (ppm) | temp err max / mean (mK) | burnt | cell-steps (× uniform 10 cm) | ms | bricks refined |
|---|---|---|---|---|---|---|---|---|---|---|---|
| uniform 10 cm (reference) | 0 | 0 | 0 | 0 / 0 | 0 | 0 | 0 / 0 | 0 | 39321600 (1.00×) | 2705 | 192–192 |
| AMR, regrid every 2 coarse steps | 0 | 0 | 0 | 0 / 0 | 0 | 5 | 0 / 0 | 0 | 24649920 (0.63×) | 1634 | 44–172 |
| AMR, regrid every 1 coarse steps | 0 | 0 | 0 | 0 / 0 | 0 | 5 | 0 / 0 | 0 | 24747840 (0.63×) | 1681 | 48–172 |
| AMR, regrid every 3 coarse steps | 0 | 0 | 0 | 0 / 0 | 0 | 5 | 0 / 0 | 0 | 24494880 (0.62×) | 1670 | 44–172 |
| no regrid (patch left of edge) | 0 | 0 | 0 | 0 / 0 | 0 | 51888 | 0 / 0 | 0 | 19737600 (0.50×) | 1400 | 96–96 |
| sparse 10 cm, wake at 2000 µg soot spread | 0 | 0 | 0 | 0 / 0 | 0 | 2 | 351105 / 73707 | 0 | 25349632 (0.64×) | 2461 | 44–172 |
| sparse 10 cm, wake at 200 µg soot spread | 0 | 0 | 0 | 0 / 0 | 0 | 0 | 245583 / 62156 | 0 | 28113664 (0.71×) | 2526 | 44–188 |

### 7. Brick traversal order and partition (adaptive fire, 60 coarse steps)

| order | final hash | every step equal to canonical |
|---|---|---|
| canonical, 1 thread | 0cd90eb2e35a7cad | **pass** |
| reverse, 1 thread | 0cd90eb2e35a7cad | **pass** |
| shuffled, 1 thread | 0cd90eb2e35a7cad | **pass** |
| canonical, 3 threads | 0cd90eb2e35a7cad | **pass** |
| shuffled, 4 threads | 0cd90eb2e35a7cad | **pass** |

### A5. AMR against sparse uniform 10 cm bricks (fire scene, 120 coarse steps)

| run | soot gap | mass / energy gap | min cell | soot L1 vs fine (ppm) | temp err max / mean (mK) | ignition beyond the edge | cell-steps (× uniform 10 cm) | ms | bricks refined |
|---|---|---|---|---|---|---|---|---|---|
| uniform 10 cm (reference) | 9215952 | 0 / 0 | 0 | 0 | 0 / 0 | 48/96 lit (ref 48), first at 8.2 (s), delay mean +0.0 / +0…+0 steps | 47185920 (1.00×) | 3129 | 192–192 |
| AMR, tag at 10 K / 2 mg, 2-brick buffer | 9216000 | 0 / 0 | 0 | 126961 | 292185 / 7686 | 48/96 lit (ref 48), first at 8.2 (s), delay mean -2.0 / -5…+0 steps | 37720320 (0.80×) | 2553 | 48–192 |
| AMR, tag at 2 K / 20 µg, 2-brick buffer | 9216000 | 0 / 0 | 0 | 126961 | 292185 / 7686 | 48/96 lit (ref 48), first at 8.2 (s), delay mean -2.0 / -5…+0 steps | 38356800 (0.81×) | 2641 | 48–192 |
| AMR, tag at 2 K / 500 µg | 9216000 | 0 / 0 | 0 | 138260 | 295518 / 8394 | 48/96 lit (ref 48), first at 8.0 (s), delay mean -2.5 / -5…-1 steps | 32383680 (0.69×) | 2185 | 24–188 |
| sparse 10 cm, wake at 2 K / 500 µg | 9216000 | 0 / 0 | 0 | 15397 | 34802 / 6215 | 48/96 lit (ref 48), first at 8.2 (s), delay mean -1.0 / -2…+0 steps | 45492224 (0.96×) | 3312 | 24–192 |
| AMR, tag at 10 K / 2000 µg | 9216000 | 0 / 0 | 0 | 138260 | 295518 / 8394 | 48/96 lit (ref 48), first at 8.0 (s), delay mean -2.5 / -5…-1 steps | 29739840 (0.63×) | 2096 | 24–176 |
| sparse 10 cm, wake at 10 K / 2000 µg | 9216000 | 0 / 0 | 0 | 15955 | 38616 / 7395 | 48/96 lit (ref 48), first at 8.2 (s), delay mean -1.0 / -2…+0 steps | 45311232 (0.96×) | 3392 | 24–192 |
| AMR, tag at 50 K / 10000 µg | 9216000 | 0 / 0 | 0 | 142878 | 295518 / 8505 | 48/96 lit (ref 48), first at 8.0 (s), delay mean -2.5 / -5…-1 steps | 26133120 (0.55×) | 1780 | 24–160 |
| sparse 10 cm, wake at 50 K / 10000 µg | 9216000 | 0 / 0 | 0 | 27791 | 79589 / 17705 | 48/96 lit (ref 48), first at 8.0 (s), delay mean -1.7 / -3…-1 steps | 43609088 (0.92×) | 3309 | 24–192 |
| AMR, tag at 200 K / 50000 µg | 9216000 | 0 / 0 | 0 | 173531 | 295518 / 9182 | 48/96 lit (ref 48), first at 8.0 (s), delay mean -2.5 / -5…-1 steps | 16749120 (0.35×) | 1181 | 24–108 |
| sparse 10 cm, wake at 200 K / 50000 µg | 9216000 | 0 / 0 | 0 | 195229 | 333161 / 44470 | 48/96 lit (ref 48), first at 7.0 (s), delay mean -13.9 / -27…-1 steps | 39097856 (0.83×) | 3224 | 24–188 |
| uniform 40 cm | 192000 | 0 / 0 | 0 | 979995 | 1081018 / 57376 | 0/96 lit (ref 48), first at never (s), delay mean +0.0 / +0…+0 steps | 184320 (0.00×) | 16 | 0–0 |

