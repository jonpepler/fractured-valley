# WO13 extra measures

From the summaries in `runs/` and `quiet/` (409.6 m, smoothstep trigger) and the reference; scripts `score.py`, `wstats.py`, `hourly2.py`, `rhprof.py`, `lowcloud.py` were run on them as below. "default" = `--ground --trig --theat 5000 --tvap 5000 --tlen 1600`; `quiet/def.txt` equals `runs/A5000_L1600_s1.txt` apart from args, cost and its extra `cloudrh*` records.

## Checks
```
runs/g_prepull.txt (before the 8c5630b pull) vs runs/g_chk.txt (after it): rain, cloud water and onset records identical (cores differ only by the corrected core height)
runs/g.txt and runs/g_chk.txt: identical apart from args and cost
ground evaporation by 16:00: reference evaporated 2.904 mm, no trigger evaporated 2.941 mm, default s1 evaporated 2.927 mm
```

## Core peak w at the face nearest 3 km, every minute from 11:00 (m/s); reference at 3.05 km, 409.6 m runs at 2.94 km
```
ref_own_grid cores   n=11889 p50 1.4 p90 8.2 max 19.8
ref_409.6_grid cores4  n=3685 p50 1.7 p90 7.0 max 16.8
no_trigger cores   n=2979 p50 4.3 p90 9.8 max 14.7
default_s1 cores   n=2981 p50 4.3 p90 9.7 max 14.5
default_s2 cores   n=2943 p50 3.8 p90 9.8 max 15.7
default_s3 cores   n=3057 p50 3.9 p90 9.7 max 14.7
A20000_L1600_s1 cores   n=3191 p50 3.2 p90 9.6 max 14.6
plumes     cores   n=2559 p50 3.9 p90 9.3 max 14.3
mixing     cores   n=2335 p50 4.2 p90 9.7 max 14.6
mix+plumes cores   n=1652 p50 3.0 p90 9.7 max 13.9
```

## Rain per hour, domain mean mm, by the hour ending
```
ref            12h 0.00  13h 0.81  14h 1.63  15h 0.87  16h 0.85
no_trigger     12h 0.00  13h 0.19  14h 1.33  15h 1.02  16h 0.93
default_s1     12h 0.00  13h 0.31  14h 1.24  15h 1.14  16h 0.83
default_s2     12h 0.00  13h 0.35  14h 1.25  15h 1.25  16h 0.72
default_s3     12h 0.00  13h 0.36  14h 1.25  15h 1.02  16h 0.88
plumes         12h 0.01  13h 0.47  14h 1.39  15h 1.27  16h 0.42
```

## Low cloud cover by level (%). Reference: 102.4 m cells (ref_fine, levels 4x thinner) and 409.6 m blocks of block-mean q_c (ref_4); runs: binary cover (q_c >= 0.01 g/kg) and the display fraction at RH_c 0.95 / 0.90. default = quiet/def.txt.

12:00
```
ref_fine     0.81:0 0.85:0 0.90:0 0.95:0 1.01:0 1.06:0 1.11:2 1.17:4 1.23:4 1.28:4 1.34:4 1.40:4 1.47:3 1.53:3 1.60:3 1.66:2 1.74:2 1.81:2 1.88:2 1.95:2 2.03:1 2.11:1 2.18:1 2.27:1 2.35:1 2.44:1 2.52:1 2.61:1 2.71:1 2.80:2 2.90:2 2.99:1 3.10:1
ref_4        0.81:0 0.85:0 0.90:0 0.95:0 1.01:0 1.06:1 1.11:4 1.17:11 1.23:10 1.28:10 1.34:10 1.40:10 1.47:9 1.53:9 1.60:8 1.66:7 1.74:6 1.81:6 1.88:6 1.95:6 2.03:5 2.11:4 2.18:4 2.27:4 2.35:4 2.44:4 2.52:4 2.61:4 2.71:4 2.80:4 2.90:4 2.99:4 3.10:4
default      0.64:0 0.83:0 1.03:0 1.26:1 1.50:1 1.77:1 2.07:0 2.39:0 2.75:0 3.15:0
default_rh950 0.64:0 0.83:0 1.03:1 1.26:3 1.50:3 1.77:2 2.07:0 2.39:0 2.75:0 3.15:0
default_rh900 0.64:0 0.83:1 1.03:6 1.26:23 1.50:26 1.77:20 2.07:10 2.39:2 2.75:0 3.15:0
plumes       1.03km:7 1.26km:24 1.50km:1 1.77km:1 2.07km:0 2.39km:0 2.75km:0 3.15km:0
trig+plumes  1.03km:2 1.26km:19 1.50km:3 1.77km:2 2.07km:1 2.39km:2 2.75km:1 3.15km:1
mix+plumes   1.03km:19 1.26km:34 1.50km:2 1.77km:2 2.07km:0 2.39km:0 2.75km:0 3.15km:1
spread1000   1.77km:10 2.07km:17 2.39km:3 2.75km:3 3.15km:3
spread600    1.50km:11 1.77km:11 2.07km:3 2.39km:2 2.75km:2 3.15km:2
below_base   1.03km:0 1.26km:1 1.50km:1 1.77km:0
```

13:00
```
ref_fine     0.81:0 0.85:0 0.90:0 0.95:0 1.01:1 1.06:3 1.11:4 1.17:4 1.23:4 1.28:4 1.34:4 1.40:3 1.47:3 1.53:3 1.60:3 1.66:3 1.74:2 1.81:2 1.88:2 1.95:2 2.03:2 2.11:2 2.18:2 2.27:2 2.35:2 2.44:2 2.52:3 2.61:2 2.71:2 2.80:2 2.90:2 2.99:2 3.10:2
ref_4        0.81:0 0.85:2 0.90:1 0.95:1 1.01:3 1.06:5 1.11:8 1.17:8 1.23:8 1.28:8 1.34:9 1.40:8 1.47:8 1.53:7 1.60:7 1.66:7 1.74:6 1.81:6 1.88:6 1.95:5 2.03:5 2.11:6 2.18:5 2.27:5 2.35:6 2.44:6 2.52:6 2.61:5 2.71:5 2.80:5 2.90:5 2.99:4 3.10:4
default      0.64:0 0.83:0 1.03:1 1.26:4 1.50:2 1.77:2 2.07:1 2.39:2 2.75:2 3.15:2
default_rh950 0.64:0 0.83:1 1.03:3 1.26:5 1.50:2 1.77:2 2.07:1 2.39:2 2.75:2 3.15:3
default_rh900 0.64:0 0.83:2 1.03:6 1.26:9 1.50:7 1.77:3 2.07:2 2.39:2 2.75:3 3.15:3
plumes       1.03km:1 1.26km:5 1.50km:3 1.77km:2 2.07km:2 2.39km:2 2.75km:2 3.15km:3
trig+plumes  1.03km:2 1.26km:5 1.50km:3 1.77km:2 2.07km:2 2.39km:2 2.75km:2 3.15km:3
mix+plumes   1.03km:4 1.26km:10 1.50km:3 1.77km:2 2.07km:1 2.39km:1 2.75km:0 3.15km:0
spread1000   1.26km:1 1.50km:1 1.77km:3 2.07km:8 2.39km:2 2.75km:1 3.15km:2
spread600    1.26km:3 1.50km:3 1.77km:5 2.07km:2 2.39km:2 2.75km:2 3.15km:2
below_base   1.03km:0 1.26km:4 1.50km:3 1.77km:2 2.07km:2 2.39km:2 2.75km:2 3.15km:3
```

14:00
```
ref_fine     0.81:0 0.85:2 0.90:4 0.95:5 1.01:5 1.06:5 1.11:4 1.17:4 1.23:4 1.28:3 1.34:3 1.40:3 1.47:3 1.53:3 1.60:3 1.66:2 1.74:2 1.81:2 1.88:2 1.95:2 2.03:2 2.11:2 2.18:2 2.27:2 2.35:1 2.44:1 2.52:1 2.61:1 2.71:1 2.80:1 2.90:1 2.99:1 3.10:1
ref_4        0.81:0 0.85:4 0.90:8 0.95:10 1.01:11 1.06:11 1.11:10 1.17:10 1.23:9 1.28:9 1.34:8 1.40:8 1.47:8 1.53:7 1.60:7 1.66:7 1.74:6 1.81:6 1.88:6 1.95:5 2.03:5 2.11:5 2.18:4 2.27:4 2.35:4 2.44:3 2.52:3 2.61:3 2.71:3 2.80:2 2.90:2 2.99:2 3.10:2
default      0.64:0 0.83:1 1.03:4 1.26:3 1.50:2 1.77:1 2.07:1 2.39:1 2.75:1 3.15:1
default_rh950 0.64:0 0.83:2 1.03:5 1.26:3 1.50:2 1.77:1 2.07:1 2.39:1 2.75:1 3.15:1
default_rh900 0.64:0 0.83:6 1.03:9 1.26:6 1.50:4 1.77:2 2.07:1 2.39:1 2.75:1 3.15:2
plumes       1.03km:6 1.26km:13 1.50km:6 1.77km:4 2.07km:3 2.39km:3 2.75km:3 3.15km:3
trig+plumes  1.03km:5 1.26km:13 1.50km:4 1.77km:3 2.07km:3 2.39km:2 2.75km:2 3.15km:2
mix+plumes   1.03km:4 1.26km:9 1.50km:7 1.77km:6 2.07km:5 2.39km:4 2.75km:4 3.15km:4
spread1000   1.26km:1 1.50km:2 1.77km:1 2.07km:3 2.39km:1 2.75km:1 3.15km:1
spread600    1.26km:1 1.50km:2 1.77km:12 2.07km:2 2.39km:1 2.75km:1 3.15km:0
below_base   1.03km:5 1.26km:5 1.50km:3 1.77km:2 2.07km:1 2.39km:1 2.75km:1 3.15km:1
```

15:00
```
ref_fine     0.81:2 0.85:3 0.90:4 0.95:5 1.01:4 1.06:4 1.11:4 1.17:4 1.23:4 1.28:4 1.34:4 1.40:3 1.47:3 1.53:3 1.60:3 1.66:3 1.74:3 1.81:3 1.88:3 1.95:3 2.03:3 2.11:3 2.18:3 2.27:2 2.35:2 2.44:2 2.52:2 2.61:3 2.71:3 2.80:3 2.90:3 2.99:3 3.10:3
ref_4        0.81:3 0.85:4 0.90:6 0.95:8 1.01:8 1.06:8 1.11:8 1.17:8 1.23:7 1.28:7 1.34:7 1.40:7 1.47:7 1.53:7 1.60:6 1.66:6 1.74:6 1.81:6 1.88:5 1.95:5 2.03:5 2.11:6 2.18:5 2.27:5 2.35:4 2.44:4 2.52:5 2.61:5 2.71:5 2.80:5 2.90:5 2.99:5 3.10:6
default      0.64:0 0.83:0 1.03:4 1.26:3 1.50:3 1.77:3 2.07:2 2.39:2 2.75:1 3.15:1
default_rh950 0.64:0 0.83:2 1.03:6 1.26:4 1.50:3 1.77:3 2.07:3 2.39:2 2.75:1 3.15:2
default_rh900 0.64:0 0.83:5 1.03:9 1.26:7 1.50:4 1.77:4 2.07:3 2.39:2 2.75:2 3.15:2
plumes       1.03km:1 1.26km:4 1.50km:3 1.77km:1 2.07km:0 2.39km:0
trig+plumes  1.03km:1 1.26km:2 1.50km:1 1.77km:1 2.07km:0 2.75km:0 3.15km:0
mix+plumes   1.03km:0 1.26km:9 1.50km:2 1.77km:1 2.07km:1 2.39km:1 2.75km:1 3.15km:1
spread1000   1.77km:4 2.07km:8 2.39km:10 2.75km:4 3.15km:2
spread600    1.26km:4 1.50km:7 1.77km:10 2.07km:6 2.39km:4 2.75km:3 3.15km:2
below_base   1.03km:8 1.26km:6 1.50km:5 1.77km:4 2.07km:4 2.39km:3 2.75km:3 3.15km:3
```

16:00
```
ref_fine     0.81:0 0.85:0 0.90:0 0.95:1 1.01:1 1.06:1 1.11:1 1.17:1 1.23:1 1.28:0 1.34:0 1.40:0 1.47:0 1.53:0 1.60:0 1.66:0 1.74:0 1.81:0 1.88:0 1.95:0 2.03:0 2.11:0 2.18:0 2.27:0 2.35:0 2.44:0 2.52:0 2.61:0 2.71:0 2.80:0 2.90:0 2.99:0 3.10:0
ref_4        0.81:0 0.85:0 0.90:1 0.95:1 1.01:2 1.06:2 1.11:2 1.17:2 1.23:2 1.28:1 1.34:1 1.40:1 1.47:1 1.53:1 1.60:1 1.66:1 1.74:1 1.81:1 1.88:1 1.95:1 2.03:1 2.11:0 2.18:0 2.27:0 2.35:0 2.44:0 2.52:0 2.61:0 2.71:0 2.80:0 2.90:0 2.99:0 3.10:0
default      0.64:0 0.83:0 1.03:0 1.26:0 1.50:0 1.77:0 2.07:0 2.39:0 2.75:0 3.15:0
default_rh950 0.64:0 0.83:1 1.03:0 1.26:0 1.50:0 1.77:0 2.07:0 2.39:0 2.75:0 3.15:0
default_rh900 0.64:0 0.83:2 1.03:1 1.26:1 1.50:0 1.77:0 2.07:0 2.39:0 2.75:0 3.15:0
plumes       1.03km:2 1.26km:1 1.50km:1 1.77km:1 2.07km:1 2.39km:1 2.75km:1 3.15km:0
trig+plumes  1.03km:1 1.26km:2 1.50km:0 1.77km:0 2.07km:0 2.39km:0 2.75km:0 3.15km:0
mix+plumes   1.03km:1 1.26km:3 1.50km:2 1.77km:2 2.07km:2 2.39km:2 2.75km:1 3.15km:2
spread1000   1.77km:0 2.07km:2 2.39km:2 2.75km:2 3.15km:1
spread600    
below_base   1.03km:0 2.39km:0 2.75km:0 3.15km:0
```

## The trigger's net forcing (`trigger_field.py`; True = smoothstep weights, the default, False = bilinear: the field rebuilt in Python, 40² columns at 409.6 m, 1.6 km lattice, seeds 1–3 × 6 windows). "eta-mean" is η minus its 4 neighbours' mean, ‰; the net heating is α·(that)·H.
```
True eta-mean rms 56.15992854822882 p99 164.25 frac<20 0.3469913819636811
True 4*(eta-mean) rms 224.63971419291528 p99 657.0 frac<20 0.10076177285318559
eta sd 429.4725464968978
False eta-mean rms 47.87109961513912 p99 173.5 frac<20 0.5903354878424131
False 4*(eta-mean) rms 191.4843984605565 p99 694.0 frac<20 0.38261772853185594
eta sd 385.65564377857675
```

## Core size, every minute from 11:00 (equivalent diameter of the mean core area, as gate13 computes it)
```
reference, own grid        cores  11889  mean area 0.183 km²  equivalent diameter 0.48 km
reference, 409.6 m grid    cores   3685  mean area 0.502 km²  equivalent diameter 0.80 km
default s1                 cores   2981  mean area 0.317 km²  equivalent diameter 0.63 km
no trigger                 cores   2979  mean area 0.336 km²  equivalent diameter 0.65 km
```

## Water budget by 16:00, whole domain (each run's `processes` line; kt)
```
ref102_16km: condensed 3220, autoconverted 102, accreted 2043, landed 1117, landed/condensed 0.35
g: condensed 2305, autoconverted 83, accreted 1639, landed 933, landed/condensed 0.40
A5000_L1600_s1: condensed 2288, autoconverted 82, accreted 1636, landed 945, landed/condensed 0.41
A5000_L1600_s2: condensed 2345, autoconverted 81, accreted 1712, landed 960, landed/condensed 0.41
A5000_L1600_s3: condensed 2401, autoconverted 82, accreted 1759, landed 943, landed/condensed 0.39
A5000_L1600_sgs200_s1: condensed 2237, autoconverted 172, accreted 1570, landed 936, landed/condensed 0.42
c: condensed 2367, autoconverted 84, accreted 1720, landed 957, landed/condensed 0.40
```

## Rain per hour with the sub-grid autoconversion (`--sgs`, half-width ‰ of q_s), seed 1
```
ref            12h 0.00  13h 0.81  14h 1.63  15h 0.87  16h 0.85
default_s1     12h 0.00  13h 0.31  14h 1.24  15h 1.14  16h 0.83
sgs100_s1      12h 0.00  13h 0.35  14h 1.15  15h 1.12  16h 0.87
sgs200_s1      12h 0.00  13h 0.38  14h 1.22  15h 1.06  16h 0.83
no_trigger     12h 0.00  13h 0.19  14h 1.33  15h 1.02  16h 0.93
no_trigger_sgs200 12h 0.00  13h 0.27  14h 1.37  15h 1.07  16h 0.98
```
