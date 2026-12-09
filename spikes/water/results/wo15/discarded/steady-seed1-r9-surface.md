seed 1, storm 30 min at 30 mm/h
sampled 2560² points at 40 cm in 1.7 s
depression trees in 1.2 s: 27306 nodes at 40 cm, 5603 at 1.6 m; 2825 m³ below the spills
fine steady storage (1.6 m cells, 24 rates) in 21.5 s
  rain 0.05 mm/h: fine cells hold 123 m³ live at steady flow
  rain 0.10 mm/h: fine cells hold 195 m³ live at steady flow
  rain 0.20 mm/h: fine cells hold 310 m³ live at steady flow
  rain 0.40 mm/h: fine cells hold 490 m³ live at steady flow
  rain 0.80 mm/h: fine cells hold 769 m³ live at steady flow
  rain 1.60 mm/h: fine cells hold 1196 m³ live at steady flow
  rain 3.20 mm/h: fine cells hold 1851 m³ live at steady flow
  rain 6.40 mm/h: fine cells hold 2852 m³ live at steady flow
  rain 12.80 mm/h: fine cells hold 4384 m³ live at steady flow
  rain 25.60 mm/h: fine cells hold 6730 m³ live at steady flow
  rain 51.20 mm/h: fine cells hold 10327 m³ live at steady flow
  rain 102.40 mm/h: fine cells hold 15865 m³ live at steady flow
  rain 204.80 mm/h: fine cells hold 24403 m³ live at steady flow
  rain 409.60 mm/h: fine cells hold 37623 m³ live at steady flow
  rain 819.20 mm/h: fine cells hold 58138 m³ live at steady flow
  rain 1638.40 mm/h: fine cells hold 90030 m³ live at steady flow
  rain 3276.80 mm/h: fine cells hold 139530 m³ live at steady flow
  rain 6553.60 mm/h: fine cells hold 216183 m³ live at steady flow
  rain 13107.20 mm/h: fine cells hold 334365 m³ live at steady flow
  rain 26214.40 mm/h: fine cells hold 573248 m³ live at steady flow
  rain 52428.80 mm/h: fine cells hold 885700 m³ live at steady flow
  rain 104857.60 mm/h: fine cells hold 1258510 m³ live at steady flow
  rain 209715.20 mm/h: fine cells hold 1693389 m³ live at steady flow
  rain 419430.40 mm/h: fine cells hold 2362727 m³ live at steady flow
25.6m pools + derived: derived tables in 0.05 s; n (thousandths) p5 35 p25 128 p50 310 p75 608 p95 1500
6.4m pools + derived: derived tables in 0.22 s; n (thousandths) p5 35 p25 71 p50 144 p75 316 p95 962
1.6m         640² columns, 432 B per column as stored, water 8660 m³
25.6m pools + derived 40² columns, 1085 B per column as stored, water 8660 m³
6.4m pools + derived 160² columns, 1075 B per column as stored, water 8660 m³
## Steady check: rain 25.60 mm/h (rung 9) for 60 min, from the water at rest

### 25.6m pools + derived (33 interior columns without a lake share)
| class | columns | target live storage, m³ | held, m³ | error | target throughflow, l/s | measured, l/s | error |
|---|---|---|---|---|---|---|---|
| all | 33 | 151 | 538 | +255.6 % | 7563 | 6948 | -8.1 % |
| contributing area, fifth 1 (≤ 3 columns' rain) | 6 | 3 | 3 | -3.2 % | 49 | 59 | +20.5 % |
| contributing area, fifth 2 (≤ 4 columns' rain) | 7 | 5 | 6 | +22.9 % | 108 | 164 | +51.1 % |
| contributing area, fifth 3 (≤ 5 columns' rain) | 6 | 4 | 6 | +48.0 % | 137 | 266 | +94.4 % |
| contributing area, fifth 4 (≤ 8 columns' rain) | 7 | 11 | 9 | -18.7 % | 211 | 197 | -6.5 % |
| contributing area, fifth 5 (≤ 561 columns' rain) | 7 | 129 | 515 | +298.7 % | 7058 | 6262 | -11.3 % |
| slope, fifth 1 | 6 | 9 | 9 | -1.0 % | 127 | 160 | +26.1 % |
| slope, fifth 2 | 7 | 73 | 297 | +304.5 % | 2912 | 2740 | -5.9 % |
| slope, fifth 3 | 6 | 5 | 7 | +38.3 % | 148 | 268 | +81.2 % |
| slope, fifth 4 | 7 | 5 | 5 | +11.3 % | 178 | 220 | +23.5 % |
| slope, fifth 5 | 7 | 59 | 219 | +272.4 % | 4199 | 3560 | -15.2 % |

### 6.4m pools + derived (12915 interior columns without a lake share)
| class | columns | target live storage, m³ | held, m³ | error | target throughflow, l/s | measured, l/s | error |
|---|---|---|---|---|---|---|---|
| all | 12915 | 4149 | 14331 | +245.4 % | 790878 | 465025 | -41.2 % |
| contributing area, fifth 1 (≤ 4 columns' rain) | 2583 | 67 | 216 | +222.4 % | 1932 | 14169 | +633.5 % |
| contributing area, fifth 2 (≤ 8 columns' rain) | 2583 | 91 | 535 | +486.6 % | 4432 | 23587 | +432.1 % |
| contributing area, fifth 3 (≤ 15 columns' rain) | 2583 | 125 | 557 | +346.7 % | 8548 | 25720 | +200.9 % |
| contributing area, fifth 4 (≤ 36 columns' rain) | 2583 | 192 | 668 | +247.9 % | 17600 | 38585 | +119.2 % |
| contributing area, fifth 5 (≤ 21371 columns' rain) | 2583 | 3674 | 12355 | +236.3 % | 758366 | 362964 | -52.1 % |
| slope, fifth 1 | 2583 | 678 | 1590 | +134.6 % | 86096 | 48229 | -44.0 % |
| slope, fifth 2 | 2583 | 297 | 427 | +44.0 % | 37303 | 32913 | -11.8 % |
| slope, fifth 3 | 2583 | 354 | 643 | +81.6 % | 53058 | 39396 | -25.7 % |
| slope, fifth 4 | 2583 | 328 | 583 | +77.5 % | 50568 | 37466 | -25.9 % |
| slope, fifth 5 | 2583 | 2491 | 11087 | +345.0 % | 563853 | 307021 | -45.5 % |
