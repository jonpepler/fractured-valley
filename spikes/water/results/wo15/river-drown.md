# Work order 15: the river with the "drown" variant (dropped)

`gen_river --minutes 60 --flow-n --only "25.6 m + derived;6.4 m + derived"` with the drown form of the flow lookup (n relaxed as (Q_top/Q)^(2/3) only when a column's inflow exceeds its own flow at 409.6 mm/h; tables up the whole ladder). The code was removed before WO15's commit; these rows are copied from the run's output in the session.

| grid | outflow / inflow, last 5 min | downstream edge | the two sides | top edge | held at the end, m³ | at the start, m³ | books |
|---|---|---|---|---|---|---|---|
| 25.6 m + derived | 1.026 | 1.026 | 0.000 | 0.000 | 10332 | 8660 | exact |
| 6.4 m + derived | 1.018 | 1.018 | 0.000 | 0.000 | 10332 | 8660 | exact |
