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
# Comparable work (review finding 4): link reads of thinking and questions, and habit fuel.
w = lambda r: float(r['think_reads']) + float(r['question_reads']) + float(r['habit_fuel'])
a = [w(by[off][s_]) for s_ in seeds]; b = [w(by[on][s_]) for s_ in seeds]
up = sum(y > x for x, y in zip(a, b)); dn = sum(y < x for x, y in zip(a, b))
print(f"comparable work (think + question reads + habit fuel): {st.mean(a)/1e6:.2f}M -> {st.mean(b)/1e6:.2f}M ({(sum(b)/sum(a)-1)*100:+.1f}%), higher/lower {up}/{dn}, p {sign_p(up, dn):.3g}")
shadow = sys.argv[6] if len(sys.argv) > 6 else None
if habits:
    H = defaultdict(lambda: defaultdict(lambda: defaultdict(float))); S = defaultdict(lambda: defaultdict(list))
    for r in habits:
        for c in ['fired','pushed','followed','overridden','kept','broken','lapsed','answered','dormant','ask_fuel','observe_fuel','forget_fuel','refused','pushed_away','followed_away','told']:
            if c in r: H[r['mode']][r['habit']][c] += float(r[c])
        S[r['mode']][r['habit']].append(float(r['strength_mean']))
    print("\n| Habit | fired | pushed elsewhere | went there | shadow: went there | uplift (points) | prediction accuracy | untested | answered | strength | firing fuel | told fuel | night fuel |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|")
    for h, x in H[on].items():
        aw = x['followed_away'] / max(1, x['pushed_away']) * 100
        sh = H[shadow][h] if shadow else None
        bw = sh['followed_away'] / max(1, sh['pushed_away']) * 100 if sh else float('nan')
        k = x['kept'] / max(1, x['kept'] + x['broken']) * 100
        print(f"| {h} | {x['fired']:,.0f} | {x['pushed_away']:,.0f} | {aw:.1f}% | {bw:.1f}% | {aw - bw:+.1f} | {k:.0f}% | {x['lapsed']:,.0f} | {x['answered']:,.0f} | {st.mean(S[on][h]):.0f} | {x['ask_fuel']:,.0f} | {x['observe_fuel']:,.0f} | {x['forget_fuel']:,.0f} |")
if chains:
    print("\n| Pattern | minds | choices in context | good | minds ≥5 good | … and above the null (p<0.05) | median best | median null expectation | median good targets | median top share |\n|---|---|---|---|---|---|---|---|---|---|")
    C = defaultdict(lambda: defaultdict(float)); M = defaultdict(list)
    for r in chains:
        if r['mode'] != sys.argv[7] if len(sys.argv) > 7 else False: continue
        p = r['pattern']
        for c in ['minds','ctx_choices','ctx_good','minds_good5','minds_good5_sig','toward_in','pairs_in','toward_out','pairs_out']: C[p][c] += float(r[c])
        for c in ['median_best','median_expected','median_targets','median_top_share']: M[(p, c)].append(float(r[c]))
    for p, x in C.items():
        md = lambda c: st.median(M[(p, c)])
        print(f"| {p} | {x['minds']:,.0f} | {x['ctx_choices']:,.0f} | {x['ctx_good']:,.0f} | {x['minds_good5']/x['minds']*100:.0f}% | {x['minds_good5_sig']/x['minds']*100:.0f}% | {md('median_best'):.0f} | {md('median_expected'):.1f} | {md('median_targets'):.0f} | {md('median_top_share'):.2f} |")
    x = next(iter(C.values()))
    print(f"walks to the last-seen place of someone on my mind: {x['toward_in']:,.0f}/{x['pairs_in']:,.0f} = {x['toward_in']/max(1,x['pairs_in'])*100:.1f}%; of someone not on it: {x['toward_out']:,.0f}/{x['pairs_out']:,.0f} = {x['toward_out']/max(1,x['pairs_out'])*100:.1f}%")
