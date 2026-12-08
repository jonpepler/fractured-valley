# Work order 12: 256 m patches, the 6.4 m derived grid against the 1.6 m engine

Patches of the generated valley, hollows filled with water to their spill at the start (`--raw`), no pools; each grid less its own no-rain twin. The 6.4 m grid: 16 equal strips, floor sills, derived tables.

## fine_check --seed 3 --steep --side 640 --raw --storm 30

storm 30 min: 6.4 m against 1.6 m: storm 2nd half -0.8 %, draining +1.6 %

## fine_check --seed 1 --side 640 --raw --storm 30 --x0 4000 --y0 2000

storm 30 min: 6.4 m against 1.6 m: storm 2nd half -3.1 %, draining +14.5 %

## fine_check --seed 1 --side 640 --raw --storm 30 --x0 7400 --y0 2000

storm 30 min: 6.4 m against 1.6 m: storm 2nd half -1.5 %, draining -9.4 %

## Steady rain, filled ground: fine_check --seed 3 --steep --side 320 --minutes 50

| blocks by their largest fine cell's contributing area | cells (median) | 1.6 m engine, m³ | fine derivation, m³ | 6.4 m derived, m³ | 6.4 m against 1.6 m |
|---|---|---|---|---|---|
| class 1 | 7 | 1.18 | 1.40 | 0.89 | -25.1 % |
| class 2 | 13 | 2.58 | 2.61 | 1.94 | -24.9 % |
| class 3 | 25 | 5.91 | 3.27 | 4.30 | -27.3 % |
| class 4 | 50 | 11.16 | 6.34 | 9.18 | -17.7 % |
| class 5 | 295 | 26.68 | 22.18 | 20.44 | -23.4 % |
seed 3 steep, patch at (0, 0) cells, 128 m square, ground filled to spill, rain 25.6 mm/h, 1.6 m step ≤ 140 ms
interior 6.4 m blocks, storage at steady rain: 1.6 m engine 47.52 m³, fine derivation 35.80 m³ (+32.7 %); 6.4 m derived 36.75 m³ (-22.7 % against the 1.6 m engine)
per block, 1.6 m engine against the fine derivation: p10 -40 %, median +12 %, p90 +132 %
per block, 6.4 m derived against the 1.6 m engine: p10 -51 %, median -20 %, p90 +27 %
