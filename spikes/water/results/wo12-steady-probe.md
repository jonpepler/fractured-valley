# Work order 12, item 4: the engine's steady storage on a plane, against the derivation's steady formula

`steady_probe FALL [--cap MS] [--cols N] [--noadv]`: a 1.6 m plane (4×4 samples of 40 cm per column), walls on three sides, a free outfall at +x, 30 mm/h for 30 min, then 10 minutes averaged. Rows: probe columns along the middle row. "Outflow took all it held": steps on which the column's outflow was cut to its whole mass (the sender limit).

WO8 ran this plane with no step cap (thin films only, so a 1 s step). The 1.6 m reference's mean step was 99–138 ms on the old generator's painted water, and is set by its deepest water and its fastest flow: on the current generator's water at rest the seven references' mean steps are 103–181 ms (results/wo12-gate/ref-*.md).

fall 10 ‰, 24 columns, rain 30 mm/h, step cap none ms, advection true: 600 steps in 10 min (mean 1000 ms), outflow cut on 0.0 % of column-steps
| column (from top) | from the outlet | contributing cells | engine, L | steady formula, L | error | Froude | pulsing (CV of mass) | steps its outflow took all it held |
|---|---|---|---|---|---|---|---|---|
| 4 | 20 | 5.0 | 0.981 | 1.000 | -1.9 % | 0.32 | 0.01 | 0.0 % |
| 8 | 16 | 9.0 | 1.400 | 1.450 | -3.5 % | 0.34 | 0.11 | 0.0 % |
| 12 | 12 | 13.0 | 1.739 | 1.824 | -4.7 % | 0.35 | 0.14 | 0.0 % |
| 16 | 8 | 17.0 | 2.037 | 2.154 | -5.4 % | 0.35 | 0.15 | 0.0 % |
| 17 | 7 | 18.0 | 2.114 | 2.232 | -5.3 % | 0.36 | 0.14 | 0.0 % |
| 21 | 3 | 22.0 | 2.397 | 2.554 | -6.1 % | 0.36 | 0.14 | 0.0 % |
| 23 | 1 | 24.0 | 1.240 | 1.339 | -7.4 % | 1.01 | 0.15 | 0.0 % |

fall 10 ‰, 24 columns, rain 30 mm/h, step cap 160 ms, advection true: 4200 steps in 10 min (mean 143 ms), outflow cut on 0.0 % of column-steps
| column (from top) | from the outlet | contributing cells | engine, L | steady formula, L | error | Froude | pulsing (CV of mass) | steps its outflow took all it held |
|---|---|---|---|---|---|---|---|---|
| 4 | 20 | 5.0 | 1.001 | 1.000 | +0.1 % | 0.31 | 0.00 | 0.0 % |
| 8 | 16 | 9.0 | 1.452 | 1.450 | +0.1 % | 0.33 | 0.00 | 0.0 % |
| 12 | 12 | 13.0 | 1.826 | 1.824 | +0.1 % | 0.34 | 0.00 | 0.0 % |
| 16 | 8 | 17.0 | 2.157 | 2.154 | +0.1 % | 0.35 | 0.00 | 0.0 % |
| 17 | 7 | 18.0 | 2.234 | 2.232 | +0.1 % | 0.36 | 0.00 | 0.0 % |
| 21 | 3 | 22.0 | 2.550 | 2.554 | -0.1 % | 0.36 | 0.00 | 0.0 % |
| 23 | 1 | 24.0 | 1.336 | 1.339 | -0.3 % | 1.00 | 0.00 | 0.0 % |

fall 10 ‰, 24 columns, rain 30 mm/h, step cap 380 ms, advection true: 1800 steps in 10 min (mean 333 ms), outflow cut on 0.0 % of column-steps
| column (from top) | from the outlet | contributing cells | engine, L | steady formula, L | error | Froude | pulsing (CV of mass) | steps its outflow took all it held |
|---|---|---|---|---|---|---|---|---|
| 4 | 20 | 5.0 | 0.997 | 1.000 | -0.3 % | 0.31 | 0.00 | 0.0 % |
| 8 | 16 | 9.0 | 1.448 | 1.450 | -0.2 % | 0.33 | 0.00 | 0.0 % |
| 12 | 12 | 13.0 | 1.822 | 1.824 | -0.1 % | 0.34 | 0.00 | 0.0 % |
| 16 | 8 | 17.0 | 2.152 | 2.154 | -0.1 % | 0.35 | 0.00 | 0.0 % |
| 17 | 7 | 18.0 | 2.230 | 2.232 | -0.1 % | 0.36 | 0.00 | 0.0 % |
| 21 | 3 | 22.0 | 2.547 | 2.554 | -0.3 % | 0.36 | 0.00 | 0.0 % |
| 23 | 1 | 24.0 | 1.332 | 1.339 | -0.5 % | 1.00 | 0.00 | 0.0 % |

fall 50 ‰, 24 columns, rain 30 mm/h, step cap none ms, advection true: 600 steps in 10 min (mean 1000 ms), outflow cut on 3.8 % of column-steps
| column (from top) | from the outlet | contributing cells | engine, L | steady formula, L | error | Froude | pulsing (CV of mass) | steps its outflow took all it held |
|---|---|---|---|---|---|---|---|---|
| 4 | 20 | 5.0 | 0.567 | 0.593 | -4.5 % | 0.66 | 0.04 | 0.0 % |
| 8 | 16 | 9.0 | 0.843 | 0.870 | -3.2 % | 0.70 | 0.03 | 0.0 % |
| 12 | 12 | 13.0 | 1.071 | 1.101 | -2.7 % | 0.72 | 0.03 | 0.0 % |
| 16 | 8 | 17.0 | 1.241 | 1.305 | -4.9 % | 0.78 | 0.10 | 0.0 % |
| 17 | 7 | 18.0 | 1.239 | 1.352 | -8.4 % | 1.10 | 0.20 | 2.0 % |
| 21 | 3 | 22.0 | 1.102 | 1.533 | -28.1 % | 2.88 | 0.51 | 14.8 % |
| 23 | 1 | 24.0 | 1.296 | 1.339 | -3.2 % | 1.02 | 0.22 | 0.0 % |

fall 50 ‰, 24 columns, rain 30 mm/h, step cap 160 ms, advection true: 4200 steps in 10 min (mean 143 ms), outflow cut on 0.0 % of column-steps
| column (from top) | from the outlet | contributing cells | engine, L | steady formula, L | error | Froude | pulsing (CV of mass) | steps its outflow took all it held |
|---|---|---|---|---|---|---|---|---|
| 4 | 20 | 5.0 | 0.590 | 0.593 | -0.6 % | 0.65 | 0.00 | 0.0 % |
| 8 | 16 | 9.0 | 0.868 | 0.870 | -0.3 % | 0.69 | 0.00 | 0.0 % |
| 12 | 12 | 13.0 | 1.099 | 1.101 | -0.3 % | 0.72 | 0.00 | 0.0 % |
| 16 | 8 | 17.0 | 1.302 | 1.305 | -0.2 % | 0.74 | 0.00 | 0.0 % |
| 17 | 7 | 18.0 | 1.350 | 1.352 | -0.2 % | 0.74 | 0.00 | 0.0 % |
| 21 | 3 | 22.0 | 1.531 | 1.533 | -0.1 % | 0.75 | 0.00 | 0.0 % |
| 23 | 1 | 24.0 | 1.336 | 1.339 | -0.3 % | 1.00 | 0.00 | 0.0 % |

fall 50 ‰, 24 columns, rain 30 mm/h, step cap 380 ms, advection true: 1800 steps in 10 min (mean 333 ms), outflow cut on 0.0 % of column-steps
| column (from top) | from the outlet | contributing cells | engine, L | steady formula, L | error | Froude | pulsing (CV of mass) | steps its outflow took all it held |
|---|---|---|---|---|---|---|---|---|
| 4 | 20 | 5.0 | 0.586 | 0.593 | -1.3 % | 0.65 | 0.00 | 0.0 % |
| 8 | 16 | 9.0 | 0.864 | 0.870 | -0.8 % | 0.69 | 0.00 | 0.0 % |
| 12 | 12 | 13.0 | 1.094 | 1.101 | -0.6 % | 0.71 | 0.00 | 0.0 % |
| 16 | 8 | 17.0 | 1.298 | 1.305 | -0.5 % | 0.73 | 0.00 | 0.0 % |
| 17 | 7 | 18.0 | 1.346 | 1.352 | -0.5 % | 0.74 | 0.00 | 0.0 % |
| 21 | 3 | 22.0 | 1.527 | 1.533 | -0.4 % | 0.75 | 0.00 | 0.0 % |
| 23 | 1 | 24.0 | 1.331 | 1.339 | -0.6 % | 1.00 | 0.00 | 0.0 % |

fall 100 ‰, 24 columns, rain 30 mm/h, step cap none ms, advection true: 739 steps in 10 min (mean 812 ms), outflow cut on 3.6 % of column-steps
| column (from top) | from the outlet | contributing cells | engine, L | steady formula, L | error | Froude | pulsing (CV of mass) | steps its outflow took all it held |
|---|---|---|---|---|---|---|---|---|
| 4 | 20 | 5.0 | 0.443 | 0.470 | -5.6 % | 0.90 | 0.04 | 0.0 % |
| 8 | 16 | 9.0 | 0.668 | 0.695 | -3.9 % | 0.95 | 0.03 | 0.0 % |
| 12 | 12 | 13.0 | 0.854 | 0.883 | -3.3 % | 0.99 | 0.03 | 0.0 % |
| 16 | 8 | 17.0 | 0.922 | 1.048 | -12.0 % | 1.18 | 0.22 | 1.1 % |
| 17 | 7 | 18.0 | 0.849 | 1.087 | -21.9 % | 1.63 | 0.35 | 4.2 % |
| 21 | 3 | 22.0 | 0.639 | 1.234 | -48.2 % | 3.49 | 0.90 | 19.9 % |
| 23 | 1 | 24.0 | 1.263 | 1.339 | -5.6 % | 1.03 | 0.47 | 0.0 % |

fall 100 ‰, 24 columns, rain 30 mm/h, step cap 160 ms, advection true: 4200 steps in 10 min (mean 143 ms), outflow cut on 0.0 % of column-steps
| column (from top) | from the outlet | contributing cells | engine, L | steady formula, L | error | Froude | pulsing (CV of mass) | steps its outflow took all it held |
|---|---|---|---|---|---|---|---|---|
| 4 | 20 | 5.0 | 0.466 | 0.470 | -0.7 % | 0.89 | 0.00 | 0.0 % |
| 8 | 16 | 9.0 | 0.692 | 0.695 | -0.4 % | 0.94 | 0.00 | 0.0 % |
| 12 | 12 | 13.0 | 0.879 | 0.883 | -0.4 % | 0.98 | 0.00 | 0.0 % |
| 16 | 8 | 17.0 | 1.045 | 1.048 | -0.3 % | 1.00 | 0.00 | 0.0 % |
| 17 | 7 | 18.0 | 1.084 | 1.087 | -0.3 % | 1.01 | 0.00 | 0.0 % |
| 21 | 3 | 22.0 | 1.231 | 1.234 | -0.2 % | 1.03 | 0.00 | 0.0 % |
| 23 | 1 | 24.0 | 1.336 | 1.339 | -0.3 % | 1.00 | 0.00 | 0.0 % |

fall 100 ‰, 24 columns, rain 30 mm/h, step cap 380 ms, advection true: 1800 steps in 10 min (mean 333 ms), outflow cut on 0.0 % of column-steps
| column (from top) | from the outlet | contributing cells | engine, L | steady formula, L | error | Froude | pulsing (CV of mass) | steps its outflow took all it held |
|---|---|---|---|---|---|---|---|---|
| 4 | 20 | 5.0 | 0.462 | 0.470 | -1.7 % | 0.89 | 0.01 | 0.0 % |
| 8 | 16 | 9.0 | 0.688 | 0.695 | -1.1 % | 0.94 | 0.00 | 0.0 % |
| 12 | 12 | 13.0 | 0.875 | 0.883 | -0.9 % | 0.98 | 0.00 | 0.0 % |
| 16 | 8 | 17.0 | 1.040 | 1.048 | -0.7 % | 1.00 | 0.00 | 0.0 % |
| 17 | 7 | 18.0 | 1.079 | 1.087 | -0.7 % | 1.01 | 0.00 | 0.0 % |
| 21 | 3 | 22.0 | 1.226 | 1.234 | -0.6 % | 1.03 | 0.00 | 0.0 % |
| 23 | 1 | 24.0 | 1.331 | 1.339 | -0.6 % | 1.00 | 0.00 | 0.0 % |

fall 100 ‰, 24 columns, rain 30 mm/h, step cap 160 ms, advection false: 4200 steps in 10 min (mean 143 ms), outflow cut on 0.0 % of column-steps
| column (from top) | from the outlet | contributing cells | engine, L | steady formula, L | error | Froude | pulsing (CV of mass) | steps its outflow took all it held |
|---|---|---|---|---|---|---|---|---|
| 4 | 20 | 5.0 | 0.466 | 0.470 | -0.7 % | 0.89 | 0.00 | 0.0 % |
| 8 | 16 | 9.0 | 0.692 | 0.695 | -0.4 % | 0.94 | 0.00 | 0.0 % |
| 12 | 12 | 13.0 | 0.879 | 0.883 | -0.4 % | 0.98 | 0.00 | 0.0 % |
| 16 | 8 | 17.0 | 1.044 | 1.048 | -0.3 % | 1.00 | 0.00 | 0.0 % |
| 17 | 7 | 18.0 | 1.083 | 1.087 | -0.3 % | 1.01 | 0.00 | 0.0 % |
| 21 | 3 | 22.0 | 1.231 | 1.234 | -0.3 % | 1.03 | 0.00 | 0.0 % |
| 23 | 1 | 24.0 | 1.336 | 1.339 | -0.3 % | 1.00 | 0.00 | 0.0 % |

fall 100 ‰, 48 columns, rain 30 mm/h, step cap 160 ms, advection true: 4200 steps in 10 min (mean 143 ms), outflow cut on 0.0 % of column-steps
| column (from top) | from the outlet | contributing cells | engine, L | steady formula, L | error | Froude | pulsing (CV of mass) | steps its outflow took all it held |
|---|---|---|---|---|---|---|---|---|
| 4 | 44 | 5.0 | 0.466 | 0.470 | -0.7 % | 0.89 | 0.00 | 0.0 % |
| 8 | 40 | 9.0 | 0.692 | 0.695 | -0.4 % | 0.94 | 0.00 | 0.0 % |
| 12 | 36 | 13.0 | 0.879 | 0.883 | -0.4 % | 0.98 | 0.00 | 0.0 % |
| 16 | 32 | 17.0 | 1.045 | 1.048 | -0.3 % | 1.00 | 0.00 | 0.0 % |
| 41 | 7 | 42.0 | 1.846 | 1.849 | -0.2 % | 1.10 | 0.00 | 0.0 % |
| 45 | 3 | 46.0 | 1.953 | 1.956 | -0.1 % | 1.11 | 0.00 | 0.0 % |
| 47 | 1 | 48.0 | 2.159 | 2.163 | -0.2 % | 1.00 | 0.00 | 0.0 % |

fall 100 ‰, 24 columns, rain 30 mm/h, step cap 600 ms, advection true: 1200 steps in 10 min (mean 500 ms), outflow cut on 0.0 % of column-steps
| column (from top) | from the outlet | contributing cells | engine, L | steady formula, L | error | Froude | pulsing (CV of mass) | steps its outflow took all it held |
|---|---|---|---|---|---|---|---|---|
| 4 | 20 | 5.0 | 0.458 | 0.470 | -2.6 % | 0.88 | 0.00 | 0.0 % |
| 8 | 16 | 9.0 | 0.683 | 0.695 | -1.7 % | 0.94 | 0.00 | 0.0 % |
| 12 | 12 | 13.0 | 0.871 | 0.883 | -1.3 % | 0.98 | 0.00 | 0.0 % |
| 16 | 8 | 17.0 | 1.036 | 1.048 | -1.1 % | 1.01 | 0.00 | 0.0 % |
| 17 | 7 | 18.0 | 1.075 | 1.087 | -1.1 % | 1.01 | 0.00 | 0.0 % |
| 21 | 3 | 22.0 | 1.222 | 1.234 | -0.9 % | 1.03 | 0.00 | 0.0 % |
| 23 | 1 | 24.0 | 1.327 | 1.339 | -0.9 % | 1.00 | 0.00 | 0.0 % |
