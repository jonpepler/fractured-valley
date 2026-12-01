#!/usr/bin/env python3
"""Round 3: the fed year against round 2's year, seed by seed (sign tests), on the measures of
stage 6's note; and the runaway minds (a mind past 300 KB) per village, in any set of runs.
python3 tools/year_compare.py <days A.csv> <mode A> <days B.csv> <mode B> [<days C.csv> <mode C> ...]
The first pair is the reference; every other is compared with it over the seeds both have."""
import csv, math, sys, collections

def binom_p(a, b):
    n = a + b
    if n == 0: return 1.0
    k = min(a, b)
    lt = [math.lgamma(n + 1) - math.lgamma(i + 1) - math.lgamma(n - i + 1) - n * math.log(2) for i in range(k + 1)]
    m = max(lt); s = sum(math.exp(x - m) for x in lt) * math.exp(m)
    return min(1.0, 2 * s)
def fmtp(p): return '< 0.001' if p < 0.001 else f'{p:.3f}'
def mean(x): x = list(x); return sum(x) / len(x) if x else float('nan')

def load(path, mode):
    out = collections.defaultdict(list)
    for r in csv.DictReader(open(path)):
        if r['mode'] != mode: continue
        for k in list(r):
            if k != 'mode':
                try: r[k] = float(r[k])
                except ValueError: pass
        out[int(r['seed'])].append(r)
    return out

args = sys.argv[1:]
sets = [(args[i], args[i + 1]) for i in range(0, len(args), 2)]
data = [(m, load(p, m)) for p, m in sets]

def total(rs, col, d0=0, d1=365): return sum(r[col] for r in rs if d0 <= r['day'] < d1)
def ppd(rs, col, d0=0, d1=365):
    sel = [r for r in rs if d0 <= r['day'] < d1]; return sum(r[col] for r in sel) / max(1, sum(r['people'] for r in sel))
def level(rs, col, d0, d1):
    sel = [r for r in rs if d0 <= r['day'] < d1]; return sum(r[col] * r['people'] for r in sel) / max(1, sum(r['people'] for r in sel))
def hungry(rs, d0=0, d1=365):
    sel = [r for r in rs if d0 <= r['day'] < d1]; return sum(r['hungry'] for r in sel) / max(1, sum(r['people'] * 30 for r in sel))
def runaway(rs):
    vs = collections.defaultdict(float)
    for r in rs: vs[int(r['village'])] = max(vs[int(r['village'])], r['bytes_max'])
    return vs

M = [
    ('meals a person a day, year', lambda rs: ppd(rs, 'meals')),
    ('meals, spring', lambda rs: ppd(rs, 'meals', 0, 91)), ('meals, summer', lambda rs: ppd(rs, 'meals', 91, 182)),
    ('meals, autumn', lambda rs: ppd(rs, 'meals', 182, 273)), ('meals, winter', lambda rs: ppd(rs, 'meals', 273, 365)),
    ('drinks a person a day', lambda rs: ppd(rs, 'drinks')),
    ('share of waking samples hungry', hungry),
    ('fruit on the bushes at day end (a village)', lambda rs: mean(r['fruit'] for r in rs)),
    ('gossip a person a day', lambda rs: ppd(rs, 'gossip')), ('everything said a person a day', lambda rs: ppd(rs, 'said')),
    ('trips a valley-year', lambda rs: total(rs, 'trips')), ('people-days with a trip, a valley-year', lambda rs: total(rs, 'travellers')), ('ticks away a person a day', lambda rs: ppd(rs, 'away')),
    ('warmth to own, month 12', lambda rs: level(rs, 'warm_in', 334, 365)), ('trust to own, month 12', lambda rs: level(rs, 'trust_in', 334, 365)),
    ('own pairs at ≥ 900, month 12', lambda rs: level(rs, 'hot_in', 334, 365)),
    ('warmth to other villages, month 12', lambda rs: level(rs, 'warm_out', 334, 365)),
    ('broken share about others (‰), month 12', lambda rs: level(rs, 'odd_out', 334, 365)),
    ('bytes a person, month 6', lambda rs: level(rs, 'bytes', 152, 182)), ('bytes a person, month 12', lambda rs: level(rs, 'bytes', 334, 365)),
    ('largest mind at year end (KB)', lambda rs: max(r['bytes_max'] for r in rs if r['day'] == max(x['day'] for x in rs)) / 1000),
    ('theory of mind bytes a person, end', lambda rs: level(rs, 's5_b', 364, 365)),
    ('told records a person, end', lambda rs: level(rs, 'told', 364, 365)), ('places a person, end', lambda rs: level(rs, 'places', 364, 365)),
    ('nodes gone cold a person (so far), end', lambda rs: sum(r['went_cold'] for r in rs if r['day'] == 364) / max(1, sum(r['people'] for r in rs if r['day'] == 364))),
    ('"where is X": last seen right (share)', lambda rs: total(rs, 'tom_last') / max(1, total(rs, 'tom_n'))),
    ('"where is X": by time of day right (share)', lambda rs: total(rs, 'tom_tod') / max(1, total(rs, 'tom_n'))),
    ('link reads a think', lambda rs: total(rs, 'reads') / max(1, total(rs, 'thinks'))),
]

ref_m, ref = data[0]
for m, d in data:
    vill = [x for s in d for x in runaway(d[s]).values()]
    seeds_r = sorted(s for s in d if any(v > 300_000 for v in runaway(d[s]).values()))
    print(f"- {m}: {len(d)} seeds; villages with a mind past 300 KB at any night: {sum(1 for v in vill if v > 300_000)} of {len(vill)} (seeds {seeds_r}); past 1 MB: {sum(1 for v in vill if v > 1_000_000)}; largest {max(vill)/1e6:.2f} MB")
for m, d in data[1:]:
    ss = sorted(set(d) & set(ref))
    print(f"\n### {m} against {ref_m} ({len(ss)} paired seeds)\n")
    print(f"| Measure | {ref_m} | {m} | higher / lower | p |"); print('|---|---|---|---|---|')
    for name, f in M:
        a = {s: f(ref[s]) for s in ss}; b = {s: f(d[s]) for s in ss}
        up = sum(1 for s in ss if b[s] > a[s]); dn = sum(1 for s in ss if b[s] < a[s])
        fm = (lambda v: f'{v:.4f}') if abs(mean(a.values())) < 1 else (lambda v: f'{v:,.2f}' if abs(mean(a.values())) < 100 else f'{v:,.0f}')
        print(f"| {name} | {fm(mean(a.values()))} | {fm(mean(b.values()))} | {up} / {dn} | {fmtp(binom_p(up, dn))} |")
