#!/usr/bin/env python3
"""Work order 14: the finish-line table from `gate13 --md` outputs.

    python3 -I scripts/table14.py "label=GATE.md:PREFIX[:DONE_DIR[:REF_MT[:RUN_MT,..]]]" ... > table.md

Each argument names a column: a gate13 markdown file, the run-name prefix
whose rows (seeds) it aggregates, and optionally a directory of `.done`
files (`processes (t): condensed …`) for runs whose summary predates the
`processes` record, and optionally the reference's condensed Mt when its
summary has none, and the runs' condensed Mt in seed order (WO13's painted
reference 3.22 and runs 2.288, 2.338, 2.401: `weather-wo13.md`, §5 water budget). The reference row is the gate file's first row. Each
cell is the range over seeds (min–max).

Measures (gate13's definitions):
- onset: first cloud / first rain, own grid;
- rain: domain mean by 16:00, mm;
- FSS 1 mm, 5 mm: fractions skill score in a 5-column (2 km) window;
- cores: per 100 km² on the 409.6 m grid, all / w > 5 m/s;
- condensed: Mt by 16:00;
- low cloud: largest mean cover (12:00–16:00 hourly) of any level below 3 km, %;
- cost: µs per km² per 50 ms tick.
"""
import os, re, sys


def rows(path):
    out = []
    for line in open(path):
        if line.startswith('| ') and not line.startswith('| run'):
            c = [x.strip() for x in line.strip().strip('|').split('|')]
            out.append(c)
    return out


def rng(vals, fmt):
    vals = [v for v in vals if v is not None]
    if not vals:
        return '—'
    lo, hi = min(vals), max(vals)
    return fmt(lo) if fmt(lo) == fmt(hi) else f"{fmt(lo)}–{fmt(hi)}"


def hm(v):
    return f"{v // 60:02d}:{v % 60:02d}"


def mins(s):
    if s in ('—', ''):
        return None
    h, m = s.split(':')
    return int(h) * 60 + int(m)


def measures(c, done_dir):
    fss1 = float(c[11].split(',')[2]); fss5 = float(c[12].split(',')[2])
    cores = [float(x) for x in c[15].split(',')]
    low = float(c[19].split(',')[0])
    cond = None if c[21] == '—' else float(c[21])
    if cond is None and done_dir:
        p = os.path.join(done_dir, c[0] + '.done')
        if os.path.exists(p):
            m = re.search(r'condensed ([0-9.]+)', open(p).read())
            if m:
                cond = float(m.group(1)) / 1e6
    return dict(cloud=mins(c[1]), rain=mins(c[2]), mm=float(c[3]), fss1=fss1, fss5=fss5,
                cores=cores[0], strong=cores[1], cond=cond, low=low, cost=float(c[20]), word=c[22])


def main():
    cols = []
    for a in sys.argv[1:]:
        label, rest = a.split('=', 1)
        parts = rest.split(':')
        gate, prefix = parts[0], parts[1]
        done = parts[2] if len(parts) > 2 and parts[2] else None
        r = rows(gate)
        ref = measures(r[0], done)
        if len(parts) > 3 and parts[3] and ref['cond'] is None:
            ref['cond'] = float(parts[3])
        given = [float(x) for x in parts[4].split(',')] if len(parts) > 4 else []
        runs = [measures(c, done) for c in r[1:] if c[0].startswith(prefix)]
        for x, v in zip(runs, given):
            if x['cond'] is None:
                x['cond'] = v
        cols.append((label, ref, runs, len(runs)))
    print('| | ' + ' | '.join(f"{l} ({n} seeds)" for l, _, _, n in cols) + ' |')
    print('|---|' + '---|' * len(cols))
    lines = [
        ('first cloud / rain', lambda xs: f"{rng([x['cloud'] for x in xs], hm)} / {rng([x['rain'] for x in xs], hm)}"),
        ('rain, mm', lambda xs: rng([x['mm'] for x in xs], lambda v: f"{v:.2f}")),
        ('FSS 1 / 5 mm (2 km)', lambda xs: f"{rng([x['fss1'] for x in xs], lambda v: f'{v:.2f}')} / {rng([x['fss5'] for x in xs], lambda v: f'{v:.2f}')}"),
        ('cores /100 km² (all / w>5)', lambda xs: f"{rng([x['cores'] for x in xs], lambda v: f'{v:.1f}')} / {rng([x['strong'] for x in xs], lambda v: f'{v:.1f}')}"),
        ('condensed, Mt', lambda xs: rng([x['cond'] for x in xs], lambda v: f"{v:.2f}")),
        ('low cloud < 3 km, %', lambda xs: rng([x['low'] for x in xs], lambda v: f"{v:.0f}")),
        ('cost, µs/km²/tick', lambda xs: rng([x['cost'] for x in xs], lambda v: f"{v:.2f}")),
    ]
    print('| **reference, 102.4 m** | ' + ' | '.join('' for _ in cols) + ' |')
    for name, f in lines:
        print(f"| {name} | " + ' | '.join(f([ref]) for _, ref, _, _ in cols) + ' |')
    print('| **409.6 m** | ' + ' | '.join('' for _ in cols) + ' |')
    for name, f in lines:
        print(f"| {name} | " + ' | '.join(f(runs) for _, _, runs, _ in cols) + ' |')
    print('| generator word | ' + ' | '.join(', '.join(sorted({x['word'] for x in runs})) for _, _, runs, _ in cols) + ' |')


if __name__ == '__main__':
    main()
