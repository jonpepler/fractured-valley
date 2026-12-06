## Moist air over a ridge: cloud and rain from conservation laws

40 km × 10 km slice, 400 m × 250 m cells (100 × 40), ridge 1.2 km, wind 10 m/s, 15 °C and 85 % humidity at sea level; 6 h in 2022 steps of 10 s.

Books: water and energy exact at every step (change in the slice = inflow − outflow − rain on the ground), and no store ever negative.

Rain on the ground after 6 h (mm), every 2 km; the ridge's crest is at 20 km:

| x, km | ground, m | rain, mm |
|---|---|---|
| 0.2 | 47 | 0.00 |
| 2.2 | 57 | 0.00 |
| 4.2 | 72 | 0.00 |
| 6.2 | 93 | 0.00 |
| 8.2 | 123 | 0.00 |
| 10.2 | 171 | 0.00 |
| 12.2 | 249 | 0.00 |
| 14.2 | 386 | 0.00 |
| 16.2 | 630 | 0.00 |
| 18.2 | 997 | 1.97 |
| 20.2 | 1197 | 10.26 |
| 22.2 | 921 | 13.67 |
| 24.2 | 570 | 9.78 |
| 26.2 | 352 | 5.66 |
| 28.2 | 230 | 2.81 |
| 30.2 | 159 | 1.14 |
| 32.2 | 116 | 0.41 |
| 34.2 | 88 | 0.12 |
| 36.2 | 68 | 0.03 |
| 38.2 | 55 | 0.01 |

Mean rain: upwind plain (0–12 km) 0.00 mm; windward slope (12–20 km) 1.32 mm; crest and just past it (20–28 km) 9.44 mm; far lee (32–40 km) 0.09 mm.
Rain falls at 5 m/s from cloud 1–2 km up while the wind carries it at 10 m/s, so it lands a few km past where it formed (spillover); the descending lee air dries the cloud out, and the far lee is the rain shadow.
Water brought in: 6450 t; carried out: 6290 t; rained out: 112 t (1.7 % of what came in).
Cloud water in the slice at the end: 19.4 t.

Cost: 145 ns per cell-step on one thread (4000 cells × 2022 steps in 1.17 s).
