#!/usr/bin/env python3
"""Round 2, stage 5: the tables in the findings note, from stage5_study's CSVs and stage5_hunt's.
python3 tools/stage5_report.py <runs.csv,...> <days.csv,...> <habits.csv,...> [hunt.csv] [--figs dir]
Paired comparisons are by seed: sign test (two-sided, exact binomial on the discordant pairs) and
d_z (mean paired difference / its SD); the 17 village measures are Holm-corrected together."""
import csv, math, sys, collections

def load(paths):
    out = []
    for p in paths.split(','):
        out += list(csv.DictReader(open(p)))
    return out

runs = load(sys.argv[1]); days = load(sys.argv[2]); habits = load(sys.argv[3])
hunt = list(csv.DictReader(open(sys.argv[4]))) if len(sys.argv) > 4 and not sys.argv[4].startswith('--') else []
figs = sys.argv[sys.argv.index('--figs') + 1] if '--figs' in sys.argv else None

by = collections.defaultdict(dict)
for r in runs: by[r['mode']][int(r['seed'])] = r

def binom_p(a, b):
    n = a + b
    if n == 0: return 1.0
    k = min(a, b)
    # exact two-sided, in logs to stay finite for large n
    lt = [math.lgamma(n + 1) - math.lgamma(i + 1) - math.lgamma(n - i + 1) - n * math.log(2) for i in range(k + 1)]
    m = max(lt); s = sum(math.exp(x - m) for x in lt) * math.exp(m)
    return min(1.0, 2 * s)
def dz(d):
    n = len(d)
    if n < 2: return 0.0
    m = sum(d) / n; sd = math.sqrt(sum((v - m) ** 2 for v in d) / (n - 1))
    return m / sd if sd > 0 else 0.0
def holm(ps):
    order = sorted(range(len(ps)), key=lambda i: ps[i]); adj = [1.0] * len(ps); run = 0.0
    for k, i in enumerate(order): run = max(run, min(1.0, (len(ps) - k) * ps[i])); adj[i] = run
    return adj
def fmtp(p): return "< 0.001" if p < 0.001 else f"{p:.3f}"

def compare(base, mode, keys, f=float, holm_n=None):
    seeds = sorted(set(by[base]) & set(by[mode]))
    rows = []
    for k in keys:
        x = [f(by[base][s][k]) if not callable(k) else 0 for s in seeds]
        y = [f(by[mode][s][k]) for s in seeds]
        up = sum(1 for p, q in zip(x, y) if q > p); dn = sum(1 for p, q in zip(x, y) if q < p)
        rows.append([k, sum(x) / len(x), sum(y) / len(y), up, dn, binom_p(up, dn), dz([q - p for p, q in zip(x, y)])])
    if holm_n:
        adj = holm([r[5] for r in rows[:holm_n]])
        for i, r in enumerate(rows): r.append(adj[i] if i < holm_n else float('nan'))
    return seeds, rows

def table(title, base, mode, rows, holm_col=False):
    print(f"\n### {title}\n")
    print(f"| Measure | {base} | {mode} | Change | Higher / lower | p |" + (" p (Holm) |" if holm_col else "") + " d_z |")
    print("|---|---|---|---|---|---|" + ("---|" if holm_col else "") + "---|")
    for r in rows:
        ch = f"{(r[2] - r[1]) / r[1] * 100:+.0f}%" if r[1] else "–"
        h = (f" {fmtp(r[7])} |" if r[7] == r[7] else " – |") if holm_col else ""
        print(f"| {r[0]} | {r[1]:.4g} | {r[2]:.4g} | {ch} | {r[3]} / {r[4]} | {fmtp(r[5])} |{h} {r[6]:+.2f} |")

KEYS = ["meals", "drinks", "gossip", "help", "proposals", "caught", "gored", "surprised", "said", "heard_per_tick", "trust1", "warmth1", "warm_sat", "total_b", "places", "danger_ticks", "surprised_per_1000_thinks"]

# ------------------------------------------------------------------ 1. habits
if 's5' in by and 's5+habits' in by:
    for mode in ('s5', 's5+habits'):
        for s, r in by[mode].items():
            mt = int(r['n']) * int(r['days']) * 301
            r['cost_per_mind_tick'] = (float(r['visits_per_mind_tick']) * mt + int(r['think_visits']) + int(r['habit_ask_fuel']) + int(r['habit_tell_fuel']) + int(r['habit_sleep_fuel'])) / mt
            r['question_cost_per_question'] = (int(r['think_visits']) + int(r['habit_ask_fuel'])) / max(1, int(r['questions']))
            r['right_share'] = (int(r['right_think']) + int(r['right_habit'])) / max(1, int(r['scored_think']) + int(r['scored_habit']))
            r['sleep_fuel_per_mind_night'] = int(r['habit_sleep_fuel']) / (int(r['n']) * int(r['days']))
    seeds, rows = compare('s5', 's5+habits', KEYS, holm_n=len(KEYS))
    sig = sum(1 for r in rows if r[7] < 0.05)
    table(f"Habits on against off: {len(seeds)} paired valleys; {sig} of 17 measures differ (Holm)", 's5', 's5+habits', rows, True)
    seeds, rows = compare('s5', 's5+habits', ['visits_per_mind_tick', 'cost_per_mind_tick', 'brain_us_per_mind_tick', 'question_cost_per_question', 'right_share', 'questions', 's5_b'])
    table("Habits: cost, storage and answers", 's5', 's5+habits', rows)
    H = by['s5+habits']
    tot = lambda k: sum(int(r[k]) for r in H.values())
    print(f"\nHabits arm, {len(H)} valleys: questions {tot('questions')}, answered by a habit {tot('by_habit')} ({tot('by_habit') / max(1, tot('questions')):.0%}), thought through {tot('thought')}, refused (out of reach) {tot('refused')}")
    print(f"  right (top answer within a place's radius of the person): thinking {tot('right_think')}/{tot('scored_think')} = {tot('right_think') / max(1, tot('scored_think')):.1%}; habits {tot('right_habit')}/{tot('scored_habit')} = {tot('right_habit') / max(1, tot('scored_habit')):.1%}")
    O = by['s5']; to = lambda k: sum(int(r[k]) for r in O.values())
    print(f"  off arm: thinking right {to('right_think')}/{to('scored_think')} = {to('right_think') / max(1, to('scored_think')):.1%}")
    # per valley: habit answers vs thinking answers, in the habits arm (only valleys with both)
    a = b = 0
    for r in H.values():
        if int(r['scored_habit']) >= 5 and int(r['scored_think']) >= 5:
            ph = int(r['right_habit']) / int(r['scored_habit']); pt = int(r['right_think']) / int(r['scored_think'])
            a += ph > pt; b += ph < pt
    print(f"  valleys where habit answers were right more often than thought-through ones: {a}, less often {b}, p = {fmtp(binom_p(a, b))}")
    print(f"  habits made {tot('habits_made')}, people with a habit {tot('people_with_habits')} of {sum(int(r['n']) for r in H.values())}, distinct shapes per valley (mean) {tot('habit_shapes') / len(H):.1f}")
    print(f"  belt bytes per person (mean) {tot('belt_b') / sum(int(r['n']) for r in H.values()):.0f}; stage-5 state per person, off arm {to('s5_b') / sum(int(r['n']) for r in O.values()):.0f}")
    hs = [h for h in habits if h['mode'] == 's5+habits']
    names = collections.Counter(h['shape'] for h in hs)
    print(f"  habit shapes made ({len(hs)} in all, {len(names)} different):")
    for k, v in names.most_common(15): print(f"    {v:5d}  {k}")
    used = [int(h['asked_after']) for h in hs]
    print(f"  asks per habit made: median {sorted(used)[len(used) // 2] if used else 0}, never asked {sum(1 for u in used if u == 0)} of {len(used)}")
    feats = collections.Counter()
    for h in hs:
        inner = h['shape'][5:-1] if h['shape'].startswith('made(') else h['shape']
        for f in ['who', '(/ tod 4)', 'tod', '(% day 2)', '(% day 3)', 'prev', '(since 25)', 'place', 'backoff', 'map']:
            if f in inner and not (f == 'tod' and '(/ tod 4)' in inner and inner.count('tod') == 1): feats[f] += 1
    print("  features in made habits:", dict(feats.most_common()))

# ------------------------------------------------------------------ 2. hunting, in the village
if 's5' in by and 's5+alone' in by:
    seeds, rows = compare('s5', 's5+alone', ['caught', 'proposals', 'joiners', 'meals', 'gored', 'breach_beliefs'])
    table(f"Hunting in the village: planned (ideas proposed) against alone, {len(seeds)} paired valleys", 's5', 's5+alone', rows)
    a = sum(1 for s in seeds if int(by['s5'][s]['caught']) > 0); b = sum(1 for s in seeds if int(by['s5+alone'][s]['caught']) > 0)
    print(f"  valleys with any catch: planned {a}, alone {b}")
if hunt:
    print("\n### The hunt valley (stage 4's), 300 valleys\n")
    for arm in ['planned_s4', 'alone_s4', 'planned_s5', 'alone_s5']:
        x = [y for y in hunt if y['arm'] == arm]; s = lambda k: sum(int(y[k]) for y in x)
        print(f"  {arm}: caught {s('caught')}, joiners {s('joiners')}, signal {s('signal')}, re-plans {s('replans')}, left for another place {s('left_place')}, for water {s('left_thirst')}")

# ------------------------------------------------------------------ 3. betrayal as belief
for mode in ('s5', 's5+habits', 's5+alone'):
    if mode in by:
        R = list(by[mode].values())
        with_h = [r for r in R if int(r['joiners']) > 0]
        print(f"\nBreach beliefs ({mode}): {sum(int(r['breach_beliefs']) for r in R)} beliefs, {sum(int(r['breach_pairs']) for r in R)} believer-member pairs, in {sum(1 for r in R if int(r['breach_beliefs']) > 0)} of {len(R)} valleys; valleys where someone joined a plan {len(with_h)}; joiners {sum(int(r['joiners']) for r in R)}")

# ------------------------------------------------------------------ 4. theory of mind
D = collections.defaultdict(dict)
for d in days: D[(d['mode'], int(d['seed']))][int(d['day'])] = d
if any(k[0] == 's5' for k in D):
    tot = collections.Counter(); a = b = c = e = 0
    for (m, s), dd in D.items():
        if m != 's5': continue
        r = sum(int(x['ash_right']) for x in dd.values()); rn = sum(int(x['ash_right_notod']) for x in dd.values()); rl = sum(int(x['ash_right_last']) for x in dd.values()); n = sum(int(x['ash_scored']) for x in dd.values())
        tot['right'] += r; tot['notod'] += rn; tot['last'] += rl; tot['n'] += n
        if n: a += r > rn; b += r < rn; c += r > rl; e += r < rl
    print(f"\n### Bryn predicts Ash (s5, awake ticks Bryn had a schedule for Ash at that time of day and Ash was at one of Bryn's places)\n")
    print(f"  ticks scored {tot['n']}: by time of day {tot['right'] / max(1, tot['n']):.1%}, ignoring time {tot['notod'] / max(1, tot['n']):.1%}, last place seen {tot['last'] / max(1, tot['n']):.1%}")
    print(f"  valleys: time of day better than ignoring it {a}, worse {b}, p = {fmtp(binom_p(a, b))}; better than last seen {c}, worse {e}, p = {fmtp(binom_p(c, e))}")
    for s5 in ('s5',):
        R = list(by[s5].values()); t = lambda k: sum(int(r[k]) for r in R)
        print("  checks over all minds (kept / broken):", ", ".join(f"{ch} {t('tom_hits_' + ch)}/{t('tom_miss_' + ch)}" for ch in ('where', 'next', 'knows', 'says')))
# Ash away
if any(k[0] == 's5+away15' for k in D):
    a = b = 0; xs = []; ys = []
    for (m, s), dd in D.items():
        if m != 's5+away15' or ('s5', s) not in D: continue
        x = int(D[('s5', s)][15]['ash_miss']); y = int(dd[15]['ash_miss'])
        xs.append(x); ys.append(y); a += y > x; b += y < x
    print(f"\n### Ash away on day 15: broken predictions about Ash's whereabouts that day, over all minds: {sum(ys) / max(1, len(ys)):.1f} a valley away, {sum(xs) / max(1, len(xs)):.1f} not (paired, {len(xs)} valleys); more {a}, fewer {b}, p = {fmtp(binom_p(a, b))}")
    for dday in (14, 16, 17):
        xs = [int(D[('s5', s)][dday]['ash_miss']) for (m, s) in D if m == 's5+away15' and ('s5', s) in D]
        ys = [int(D[('s5+away15', s)][dday]['ash_miss']) for (m, s) in D if m == 's5+away15' and ('s5', s) in D]
        print(f"  day {dday}: {sum(ys) / max(1, len(ys)):.1f} against {sum(xs) / max(1, len(xs)):.1f}")
# who knows what
if 's5+nomodel' in by:
    seeds, rows = compare('s5+nomodel', 's5', ['tells', 'reminds', 'said', 'drinks'])
    table(f"Knowing who knows what: model off against on, {len(seeds)} paired valleys", 's5+nomodel', 's5', rows)

# ------------------------------------------------------------------ 5. outsiders
def per_day(mode, key):
    out = collections.defaultdict(list)
    for (m, s), dd in D.items():
        if m == mode:
            for d, x in dd.items(): out[d].append((s, float(x[key])))
    return out
for (a_mode, b_mode) in [('s5+stranger', 's5+local'), ('s5+stranger+nofluency', 's5+local+nofluency')]:
    if not any(k[0] == a_mode for k in D) or not any(k[0] == b_mode for k in D): continue
    print(f"\n### Newcomers: {a_mode} against {b_mode} (villagers' mean warmth to the newcomer; the share of broken predictions about them)\n")
    print("| Day | Warmth to the stranger | to the local newcomer | Stranger warmer / cooler | p | 'Odd', stranger | 'Odd', local newcomer | Odd, locals about each other |")
    print("|---|---|---|---|---|---|---|---|")
    wa, wb = per_day(a_mode, 'warmth_to_newcomer'), per_day(b_mode, 'warmth_to_newcomer')
    oa, ob, ol = per_day(a_mode, 'odd_newcomer'), per_day(b_mode, 'odd_newcomer'), per_day(a_mode, 'odd_locals')
    for d in (3, 4, 5, 7, 10, 15, 20, 25, 29):
        if d not in wa: continue
        A = dict(wa[d]); B = dict(wb[d]); ss = sorted(set(A) & set(B))
        up = sum(1 for s in ss if A[s] > B[s]); dn = sum(1 for s in ss if A[s] < B[s])
        mean = lambda m, d: sum(v for _, v in m[d]) / max(1, len(m[d]))
        print(f"| {d} | {sum(A[s] for s in ss) / len(ss):.1f} | {sum(B[s] for s in ss) / len(ss):.1f} | {up} / {dn} | {fmtp(binom_p(up, dn))} | {mean(oa, d):.0f} | {mean(ob, d):.0f} | {mean(ol, d):.0f} |")
    for mode in (a_mode, b_mode):
        R = [r for r in runs if r['mode'] == mode]
    ma, mb = per_day(a_mode, 'checks_newcomer'), per_day(b_mode, 'checks_newcomer')
    met_a = collections.Counter(); met_b = collections.Counter()
    for (m, s), dd in D.items():
        if m == a_mode: met_a['met'] += sum(int(x['checks_newcomer']) for x in dd.values()) > 0; met_a['all'] += 1
        if m == b_mode: met_b['met'] += sum(int(x['checks_newcomer']) for x in dd.values()) > 0; met_b['all'] += 1
    print(f"  valleys where anyone checked a prediction about the newcomer: stranger {met_a['met']}/{met_a['all']}, local {met_b['met']}/{met_b['all']}")
    miss = lambda mode, k: sum(int(x[k]) for (m, s), dd in D.items() if m == mode for x in dd.values())
    print(f"  broken / checked predictions about the newcomer, whole month: stranger {miss(a_mode, 'miss_newcomer')}/{miss(a_mode, 'checks_newcomer')} = {miss(a_mode, 'miss_newcomer') / max(1, miss(a_mode, 'checks_newcomer')):.1%}; local {miss(b_mode, 'miss_newcomer')}/{miss(b_mode, 'checks_newcomer')} = {miss(b_mode, 'miss_newcomer') / max(1, miss(b_mode, 'checks_newcomer')):.1%}; locals about locals {miss(a_mode, 'miss_locals')}/{miss(a_mode, 'checks_locals')} = {miss(a_mode, 'miss_locals') / max(1, miss(a_mode, 'checks_locals')):.1%}")
    if figs:
        import matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
        fig, ax = plt.subplots(1, 2, figsize=(10, 3.6))
        dd = sorted(wa)
        ax[0].plot(dd, [sum(v for _, v in wa[d]) / len(wa[d]) for d in dd], label='stranger', color='#c0392b')
        ax[0].plot(dd, [sum(v for _, v in wb[d]) / len(wb[d]) for d in dd], label='local newcomer', color='#2471a3')
        ax[0].axvline(3, color='#999', lw=0.8, ls=':'); ax[0].set_xlabel('day'); ax[0].set_ylabel("villagers' mean warmth to the newcomer"); ax[0].legend(frameon=False)
        ax[1].plot(dd, [sum(v for _, v in oa[d]) / len(oa[d]) for d in dd], label='about the stranger', color='#c0392b')
        ax[1].plot(dd, [sum(v for _, v in ob[d]) / len(ob[d]) for d in dd], label='about the local newcomer', color='#2471a3')
        ax[1].plot(dd, [sum(v for _, v in ol[d]) / len(ol[d]) for d in dd], label='locals about each other', color='#7f8c8d')
        ax[1].set_xlabel('day'); ax[1].set_ylabel("share of predictions broken (per mille, running)"); ax[1].legend(frameon=False, fontsize=8)
        for a_ in ax: a_.spines[['top', 'right']].set_visible(False)
        fig.suptitle(f"{a_mode} against {b_mode}", fontsize=10); fig.tight_layout()
        fig.savefig(f"{figs}/outsider{'-nofluency' if 'nofluency' in a_mode else ''}.png", dpi=130)

# ------------------------------------------------------------------ figures: habits and Bryn
if figs and 's5' in by and 's5+habits' in by:
    import matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
    H = by['s5+habits']; O = by['s5']; seeds = sorted(set(H) & set(O))
    fig, ax = plt.subplots(1, 3, figsize=(12, 3.6))
    t = lambda R, k: sum(int(R[s][k]) for s in seeds)
    acc = [t(O, 'right_think') / max(1, t(O, 'scored_think')), t(H, 'right_think') / max(1, t(H, 'scored_think')), t(H, 'right_habit') / max(1, t(H, 'scored_habit'))]
    ax[0].bar(['thinking\n(habits off)', 'thinking\n(habits on)', 'a habit'], [100 * a for a in acc], color=['#7f8c8d', '#7f8c8d', '#c0392b'])
    ax[0].set_ylabel("answers right (%)"); ax[0].set_title('"Where is X?": top answer within\na place of where X really was', fontsize=9)
    mt = lambda R, s: int(R[s]['n']) * int(R[s]['days']) * 301
    parts = lambda R: [sum(float(R[s]['visits_per_mind_tick']) for s in seeds) / len(seeds), sum(int(R[s]['think_visits']) / mt(R, s) for s in seeds) / len(seeds),
                       sum((int(R[s]['habit_ask_fuel']) + int(R[s]['habit_tell_fuel'])) / mt(R, s) for s in seeds) / len(seeds), sum(int(R[s]['habit_sleep_fuel']) / mt(R, s) for s in seeds) / len(seeds)]
    po, ph = parts(O), parts(H)
    labels = ['thinking (link reads)', 'questions thought through', 'habits asked and told', 'habit-making in sleep']
    cols = ['#7f8c8d', '#2471a3', '#e67e22', '#c0392b']
    for k in range(4):
        ax[1].bar([0, 1], [po[k], ph[k]], bottom=[sum(po[:k]), sum(ph[:k])], color=cols[k], label=labels[k])
    ax[1].set_xticks([0, 1], ['habits off', 'habits on']); ax[1].set_yscale('log'); ax[1].set_ylabel('link reads + fuel per mind-tick (log)'); ax[1].legend(frameon=False, fontsize=7)
    ax[1].set_title('Cost', fontsize=9)
    sb = lambda R: sum(float(R[s]['total_b']) for s in seeds) / len(seeds) / 1024
    ax[2].bar(['habits off', 'habits on'], [sb(O), sb(H)], color=['#7f8c8d', '#c0392b']); ax[2].set_ylabel('KB per person after 30 days'); ax[2].set_title('Storage', fontsize=9)
    for a_ in ax: a_.spines[['top', 'right']].set_visible(False)
    fig.tight_layout(); fig.savefig(f"{figs}/habits.png", dpi=130)
