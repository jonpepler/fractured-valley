#!/usr/bin/env python3
"""Habits S1 and S2: the tables of the note, from `examples/habits_s1` (and `habits_year`) CSVs.
python3 tools/habits_report.py out/habits/runs<tag>.csv out/habits/habits<tag>.csv out/habits/chains<tag>.csv [off_mode on_mode]
Paired by seed: sign tests (two-sided, ties dropped), Holm-corrected over round 1's 17 measures."""
import csv, sys, math, statistics as st
from collections import defaultdict

def sign_p(up, down):
    n = up + down
    if n == 0: return 1.0
    k = min(up, down)
    p = sum(math.comb(n, i) for i in range(k + 1)) / 2 ** n * 2
    return min(1.0, p)

def load(p): return list(csv.DictReader(open(p)))

runs = load(sys.argv[1]); habits = load(sys.argv[2]) if len(sys.argv) > 2 else []; chains = load(sys.argv[3]) if len(sys.argv) > 3 else []
off = sys.argv[4] if len(sys.argv) > 4 else 's5+once+sight'; on = sys.argv[5] if len(sys.argv) > 5 else 's5+once+sight+hb'
by = defaultdict(dict)
for r in runs: by[r['mode']][r['seed']] = r
seeds = sorted(set(by[off]) & set(by[on]), key=int)
print(f"paired valleys: {len(seeds)} ({off} against {on})")
M17 = ['meals','drinks','gossip','help','proposals','caught','gored','surprised','said','heard_per_tick','trust','warmth','warm_sat','bytes_per_person','places','danger_ticks','surprised_per_1000_thinks']
EXTRA = ['slept_at_camp','thinks','think_reads','question_reads','habit_fuel','consol_units','total_cost','run_s','questions','by_habit']
def row(m):
    a = [float(by[off][s][m]) for s in seeds]; b = [float(by[on][s][m]) for s in seeds]
    d = [y - x for x, y in zip(a, b)]
    up = sum(1 for x in d if x > 0); dn = sum(1 for x in d if x < 0)
    sd = st.pstdev(d) if len(d) > 1 else 0
    return (m, st.mean(a), st.mean(b), up, dn, sign_p(up, dn), (st.mean(d) / sd) if sd > 0 else 0.0)
rows = [row(m) for m in M17]
order = sorted(range(len(rows)), key=lambda i: rows[i][5])
holm = [1.0] * len(rows); prev = 0
for rank, i in enumerate(order):
    prev = max(prev, min(1.0, rows[i][5] * (len(rows) - rank))); holm[i] = prev
print("\n| Measure | off | on | change | higher / lower | p (Holm) | d_z |\n|---|---|---|---|---|---|---|")
for i, (m, a, b, up, dn, p, dz) in enumerate(rows):
    ch = f"{(b - a) / a * 100:+.0f}%" if a else "–"
    print(f"| {m} | {a:,.4g} | {b:,.4g} | {ch} | {up} / {dn} | {holm[i]:.3g} | {dz:+.2f} |")
print("\n| Cost and other | off | on | change | higher / lower | p |\n|---|---|---|---|---|---|")
for m in EXTRA:
    if m not in runs[0]: continue
    (m, a, b, up, dn, p, dz) = row(m)
    ch = f"{(b - a) / a * 100:+.1f}%" if a else "–"
    print(f"| {m} | {a:,.4g} | {b:,.4g} | {ch} | {up} / {dn} | {p:.3g} |")
# per mind-tick
ticks = lambda r: int(r['n']) * int(r['days']) * 301
for m in ['think_reads','question_reads','habit_fuel','consol_units','total_cost']:
    a = st.mean(float(by[off][s][m]) / ticks(by[off][s]) for s in seeds); b = st.mean(float(by[on][s][m]) / ticks(by[on][s]) for s in seeds)
    print(f"per mind-tick {m}: {a:.1f} → {b:.1f}")
# answers
for mode in [off, on]:
    R = lambda c: sum(int(by[mode][s][c]) for s in seeds)
    print(f"{mode}: questions {R('questions')}, by habit {R('by_habit')}; right think {R('right_think')}/{R('scored_think')}, habit {R('right_habit')}/{R('scored_habit')}, shadow {R('right_shadow')}/{R('scored_shadow')}, last seen {R('right_last')}/{R('scored_last')}")
if habits:
    print("\n| Habit | fired | pushed | followed | overridden | followed % | kept | broken | kept % | untested | answered | strength (mean of valley means) | dormant | fuel a firing |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|")
    H = defaultdict(lambda: defaultdict(float)); S = defaultdict(list)
    for r in habits:
        if r['mode'] != on: continue
        for c in ['fired','pushed','followed','overridden','kept','broken','lapsed','answered','dormant','ask_fuel','refused']: H[r['habit']][c] += float(r[c])
        S[r['habit']].append(float(r['strength_mean']))
    for h, x in H.items():
        f = x['followed'] / max(1, x['followed'] + x['overridden']) * 100; k = x['kept'] / max(1, x['kept'] + x['broken']) * 100
        print(f"| {h} | {x['fired']:,.0f} | {x['pushed']:,.0f} | {x['followed']:,.0f} | {x['overridden']:,.0f} | {f:.0f}% | {x['kept']:,.0f} | {x['broken']:,.0f} | {k:.0f}% | {x['lapsed']:,.0f} | {x['answered']:,.0f} | {st.mean(S[h]):.0f} | {x['dormant']:.0f} | {x['ask_fuel']/max(1,x['fired']):.1f} |")
if chains:
    print("\n| Pattern | choices in its context | good | keys | keys ≥3 good | ≥5 | ≥10 | minds with a key ≥5 good | median best |\n|---|---|---|---|---|---|---|---|---|")
    C = defaultdict(lambda: defaultdict(float)); B = defaultdict(list); V = defaultdict(int)
    for r in chains:
        p = r['pattern']; V[p] += 1
        for c in ['ctx_choices','ctx_good','keys','keys_good3','keys_good5','keys_good10','minds_good5']: C[p][c] += float(r[c])
        B[p].append(float(r['best_good_median']))
    for p, x in C.items():
        print(f"| {p} | {x['ctx_choices']:,.0f} | {x['ctx_good']:,.0f} | {x['keys']:,.0f} | {x['keys_good3']:,.0f} | {x['keys_good5']:,.0f} | {x['keys_good10']:,.0f} | {x['minds_good5']:,.0f} | {st.median(B[p]):.0f} |")
