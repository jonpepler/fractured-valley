# Work order 15: per-column analysis of the steady check (seed 1, 6.4 m, WO12 tables, 25.6 mm/h for 60 min)

From the dump of `valley --derived --only "6.4m pools + derived" --steady-check 9,60 --dump PREFIX` (17 MB, not kept), analysed with the scripts in `scripts/wo15_steady.py`. Interior columns without a lake share. 'V(meas Q)' is the fine cells' live storage at the throughflow the column carried (log-log between rungs).

```
columns 12915
target V at rung: 4149 m3; held 6402; V(own measured Q) 3902
area fifth 1: target 67 held 147 V(meas Q) 112  held/Vmeas +31.1%  Qmeas/Qt 5.77
area fifth 2: target 92 held 240 V(meas Q) 133  held/Vmeas +80.3%  Qmeas/Qt 5.08
area fifth 3: target 125 held 255 V(meas Q) 160  held/Vmeas +59.1%  Qmeas/Qt 2.43
area fifth 4: target 192 held 338 V(meas Q) 221  held/Vmeas +53.0%  Qmeas/Qt 1.97
area fifth 5: target 3674 held 5421 V(meas Q) 3275  held/Vmeas +65.5%  Qmeas/Qt 0.82
slope fifth 1: target 678 held 898 V(meas Q) 658  held/Vmeas +36.5%  Qmeas/Qt 0.90
slope fifth 2: target 297 held 326 V(meas Q) 300  held/Vmeas +8.6%  Qmeas/Qt 0.95
slope fifth 3: target 354 held 383 V(meas Q) 343  held/Vmeas +11.4%  Qmeas/Qt 0.92
slope fifth 4: target 328 held 360 V(meas Q) 320  held/Vmeas +12.5%  Qmeas/Qt 0.93
slope fifth 5: target 2491 held 4435 V(meas Q) 2281  held/Vmeas +94.5%  Qmeas/Qt 0.90

slope fifth: measured Q, derivation law at level (ground drop), (surface drop); n median; depth median
1 77921 92159 71595 l/s  ratio ground 1.18 surface 0.92  n50 313 dep50 25638 um
2 35528 37076 35636 l/s  ratio ground 1.04 surface 1.00  n50 357 dep50 31284 um
3 48813 49246 57767 l/s  ratio ground 1.01 surface 1.18  n50 355 dep50 30934 um
4 46812 46555 57466 l/s  ratio ground 0.99 surface 1.23  n50 351 dep50 29675 um
5 505322 1958733 787219 l/s  ratio ground 3.88 surface 1.56  n50 312 dep50 31258 um
```

Steepest fifth (`steep.py`):
```
steepest fifth: excess over target 1944 m3; in its 129 columns with the largest law flow (top 5 %): 1111 m3
  those columns: block slope (over two columns) 10-87 %, measured throughflow 0.03-5.74 m3/s
```
