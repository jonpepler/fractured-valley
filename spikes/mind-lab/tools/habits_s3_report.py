#!/usr/bin/env python3
"""Habits S3: the tables of the note, from `examples/habits_s3` CSVs.
python3 tools/habits_s3_report.py <tag> lives <off_mode> <on_mode>          paired lives and cost (sign tests, Holm)
python3 tools/habits_s3_report.py <tag> habits <mode> [shadow_mode]          per habit (hand) or per need (grown)
python3 tools/habits_s3_report.py <tag> tod <mode> [<mode> ...]              the part-of-day null model, and S2's patterns
Paired by seed; ties dropped; two-sided sign tests; Holm over the lives measures."""
import csv, sys, math, statistics as st
from collections import defaultdict

def sign_p(up, down):
    n = up + down
    if n == 0: return 1.0
    k = min(up, down)
    return min(1.0, sum(math.comb(n, i) for i in range(k + 1)) / 2 ** n * 2)

def load(tag, name):
    try: return list(csv.DictReader(open(f"out/habits/s3-{name}{tag}.csv")))
    except FileNotFoundError: return []

tag, what = sys.argv[1], sys.argv[2]
LIVES = ['meals', 'drinks', 'gossip', 'help', 'proposals', 'caught', 'gored', 'surprised', 'said', 'heard_per_tick', 'trust', 'warmth', 'bytes_per_person', 'places', 'danger_ticks', 'slept_at_camp']
COST = ['evening_awake', 'evening_at_hut', 'dirty_at_water', 'smelt', 'met_at_fire', 'missed', 'think_reads', 'question_reads', 'fire_fuel', 'tell_fuel', 'night_fuel', 'grow_units', 'chain_units', 'comparable', 'consol_units', 'questions', 'by_habit', 'stood', 'cold_mean', 'lonely_mean', 'dirty_mean', 'run_s']

def paired(rows, off, on, measures, holm=True):
    by = defaultdict(dict)
    for r in rows: by[r['mode']][r['seed']] = r
    seeds = sorted(set(by[off]) & set(by[on]), key=int)
    out = []
    for m in measures:
        a = [float(by[off][s].get(m) or 0) for s in seeds]; b = [float(by[on][s].get(m) or 0) for s in seeds]
        d = [y - x for x, y in zip(a, b)]
        up = sum(1 for x in d if x > 0); dn = sum(1 for x in d if x < 0)
        sd = st.pstdev(d) if len(d) > 1 else 0
        out.append([m, st.mean(a), st.mean(b), up, dn, sign_p(up, dn), (st.mean(d) / sd) if sd > 0 else 0.0])
    if holm:
        order = sorted(range(len(out)), key=lambda i: out[i][5]); prev = 0
        for rank, i in enumerate(order): prev = max(prev, min(1.0, out[i][5] * (len(out) - rank))); out[i][5] = prev
    return len(seeds), out

def table(title, rows, pname):
    print(f"\n| {title} | off | on | change | higher / lower | {pname} | d_z |\n|---|---|---|---|---|---|---|")
    for m, a, b, up, dn, p, dz in rows:
        ch = f"{(b - a) / a * 100:+.1f}%" if a else "–"
        print(f"| {m} | {a:,.4g} | {b:,.4g} | {ch} | {up} / {dn} | {p:.3g} | {dz:+.2f} |")

if what == 'lives':
    off, on = sys.argv[3], sys.argv[4]
    runs = load(tag, 'runs')
    n, rows = paired(runs, off, on, LIVES)
    print(f"paired valleys: {n} ({off} against {on})")
    table('Measure', rows, 'p (Holm)')
    n, rows = paired(runs, off, on, COST, holm=False)
    table('Cost and other', rows, 'p')

elif what == 'habits':
    mode = sys.argv[3]; shadow = sys.argv[4] if len(sys.argv) > 4 else None
    hs = [r for r in load(tag, 'habits') if r['mode'] in (mode, shadow)]
    runs = [r for r in load(tag, 'runs') if r['mode'] == mode]
    minds = sum(int(r['n']) for r in runs)
    def key(r): return f"grown: {r['need']}" if r['grown'] == '1' else r['habit']
    agg = defaultdict(lambda: defaultdict(float)); strengths = defaultdict(list); classes = defaultdict(lambda: defaultdict(int)); tods = defaultdict(lambda: defaultdict(int))
    for r in hs:
        k = (r['mode'], key(r))
        for f in ['fired', 'pushed', 'pushed_away', 'followed_away', 'kept', 'broken', 'lapsed', 'told', 'observe_fuel', 'ask_fuel', 'stood', 'dormant']: agg[k][f] += float(r[f])
        agg[k]['count'] += 1
        strengths[k].append(int(r['strength']))
        if r['grown'] == '1': classes[k][r['target_class']] += 1; tods[k][r['tod']] += 1
    print(f"{len(runs)} valleys, {minds} minds ({mode}{', shadow ' + shadow if shadow else ''})")
    print("\n| Habit | per mind | strength (mean) | dormant | fired | pushed elsewhere | went there | shadow: went there | uplift | accuracy (kept / tested) |\n|---|---|---|---|---|---|---|---|---|---|")
    for (m, k) in sorted(k for k in agg if k[0] == mode):
        a = agg[(m, k)]; rate = a['followed_away'] / a['pushed_away'] if a['pushed_away'] else 0
        b = agg.get((shadow, k)); brate = (b['followed_away'] / b['pushed_away']) if b and b['pushed_away'] else None
        tested = a['kept'] + a['broken']
        up = f"{(rate - brate) * 100:+.1f} points" if brate is not None else "–"
        print(f"| {k} | {a['count'] / max(minds, 1):.2f} | {st.mean(strengths[(m, k)]):.0f} | {a['dormant'] / a['count'] * 100:.0f}% | {a['fired']:,.0f} | {a['pushed_away']:,.0f} | {rate * 100:.1f}% | {('%.1f%%' % (brate * 100)) if brate is not None else '–'} | {up} | {a['kept'] / tested * 100 if tested else 0:.0f}% ({tested:,.0f}) |")
    # (Review M1, M2) uplift with a 95% CI, valleys resampled (paired by seed); minds pushing; and
    # pushes followed beyond the shadow per valley-month.
    if shadow:
        import random
        random.seed(1)
        pv = defaultdict(lambda: [0, 0]); pm = defaultdict(set)
        for r in hs:
            k = (r['mode'], key(r), r['seed']); pv[k][0] += int(r['pushed_away']); pv[k][1] += int(r['followed_away'])
            if int(r['pushed_away']) > 0: pm[(r['mode'], key(r))].add((r['seed'], r['person']))
        seeds = sorted({r['seed'] for r in runs}, key=int); nv = len(seeds)
        print(f"\n| Habit | uplift | 95% CI (valleys resampled) | minds pushing (on / shadow) | followed beyond the shadow, per valley-month |\n|---|---|---|---|---|")
        for (m, k) in sorted(x for x in agg if x[0] == mode):
            def rate(mm, ss):
                p_ = sum(pv[(mm, k, x)][0] for x in ss); q_ = sum(pv[(mm, k, x)][1] for x in ss)
                return (q_ / p_ if p_ else float('nan')), p_
            (a0, pa), (b0, _) = rate(mode, seeds), rate(shadow, seeds)
            if a0 != a0 or b0 != b0: continue
            bs = []
            for _ in range(2000):
                ss = [random.choice(seeds) for _ in seeds]
                x, _ = rate(mode, ss); y, _ = rate(shadow, ss)
                if x == x and y == y: bs.append(x - y)
            bs.sort()
            lo, hi = bs[int(.025 * len(bs))], bs[int(.975 * len(bs))]
            print(f"| {k} | {(a0 - b0) * 100:+.1f} | [{lo * 100:+.1f}, {hi * 100:+.1f}]{'' if lo > 0 or hi < 0 else ' (n.s.)'} | {len(pm[(mode, k)])} / {len(pm[(shadow, k)])} | {(a0 - b0) * pa / nv:.1f} |")
    # (Review H1, M4) does a food habit's bush ripen in its own part of the day, more than the
    # mind's other known bushes do?
    rp = [r for r in hs if r['mode'] == mode and r['grown'] == '1' and r['need'] == 'hunger' and float(r.get('ripe_target', -1)) >= 0 and float(r.get('ripe_others', -1)) >= 0]
    if rp:
        t = [float(r['ripe_target']) for r in rp]; o = [float(r['ripe_others']) for r in rp]
        print(f"\nfood habits with other known bushes: {len(rp)}; share of their part of the day their bush is ripening: {st.mean(t) * 100:.0f}% (other known bushes {st.mean(o) * 100:.0f}%); their bush the riper in {sum(1 for x, y in zip(t, o) if x > y) * 100 / len(rp):.0f}%, as ripe {sum(1 for x, y in zip(t, o) if x == y) * 100 / len(rp):.0f}%, less ripe {sum(1 for x, y in zip(t, o) if x < y) * 100 / len(rp):.0f}%")
    # (Stage C, 12.10) superstitions: grown habits whose belief is false by world truth; and (12.11) how strong habits get.
    jb = [r for r in hs if r['mode'] == mode and r['grown'] == '1' and r.get('true_belief', '-1') in ('0', '1')]
    if jb:
        print("\n| Grown, by need | judged | false beliefs (superstitions) | example |\n|---|---|---|---|")
        for need in ['hunger', 'thirst', 'cold', 'lonely', 'dirty']:
            x = [r for r in jb if r['need'] == need]
            if not x: continue
            f = [r for r in x if r['true_belief'] == '0']
            ex = max(f, key=lambda r: int(r['strength']))['belief'] + ' (' + max(f, key=lambda r: int(r['strength']))['truth'] + ')' if f else '–'
            print(f"| {need} | {len(x)} | {len(f)} ({len(f) * 100 / len(x):.0f}%) | {ex} |")
    if jb:
        nc = [r for r in jb if r['need'] != 'cold']; fc = [r for r in jb if r['need'] == 'cold' and r['true_belief'] == '0']
        fa = [r for r in jb if r['true_belief'] == '0']
        print(f"false outside cold: {sum(1 for r in nc if r['true_belief'] == '0')} of {len(nc)}; cold: {len(fc)} of all {len(fa)} false beliefs")
    gs = [r for r in hs if r['mode'] == mode and r['grown'] == '1']
    if gs:
        nc = [int(r['strength']) for r in gs if r['need'] != 'cold']
        if nc: print(f"strength at 700 or more: all grown {sum(1 for r in gs if int(r['strength']) >= 700) * 100 / len(gs):.1f}%, outside cold {sum(1 for x in nc if x >= 700) * 100 / len(nc):.1f}%")
    for grown in ['1', '0']:
        sv = sorted(int(r['strength']) for r in hs if r['mode'] == mode and r['grown'] == grown and not (r['grown'] == '0' and r['habit'] == 'drink-spots'))
        if sv: print(f"strength ({'grown' if grown == '1' else 'hand-written'}): median {sv[len(sv) // 2]}, 90th {sv[len(sv) * 9 // 10]}, max {sv[-1]}; at 700 or more {sum(1 for x in sv if x >= 700) * 100 / len(sv):.0f}%, at 0 {sum(1 for x in sv if x == 0) * 100 / len(sv):.0f}%")
    if classes:
        print("\n| Grown, by need | habits | where their place is (world truth) | parts of the day |\n|---|---|---|---|")
        for (m, k) in sorted(c for c in classes if c[0] == mode):
            c = classes[(m, k)]; t = tods[(m, k)]; tot = sum(c.values())
            print(f"| {k} | {tot} | {', '.join(f'{v * 100 // tot}% {n}' for n, v in sorted(c.items(), key=lambda x: -x[1]))} | {', '.join(f'{n} {v}' for n, v in sorted(t.items(), key=lambda x: -x[1]))} |")
        per = defaultdict(int)
        for r in hs:
            if r['mode'] == mode and r['grown'] == '1': per[(r['seed'], r['person'])] += 1
        counts = [per.get((r['seed'], str(p)), 0) for r in runs for p in range(int(r['n']))]
        if counts:
            q = sorted(counts)
            print(f"\ngrown habits per mind: mean {st.mean(counts):.2f}, median {q[len(q) // 2]}, 10th–90th {q[len(q) // 10]}–{q[len(q) * 9 // 10]}, none {sum(1 for x in counts if x == 0) * 100 / len(counts):.0f}%")
            # How alike are two minds' sets? (Jaccard over (need, part of day), pairs within a valley.)
            sets = defaultdict(set)
            for r in hs:
                if r['mode'] == mode and r['grown'] == '1': sets[(r['seed'], r['person'])].add((r['need'], r['tod']))
            js = []
            for r in runs:
                ps = [sets.get((r['seed'], str(p)), set()) for p in range(int(r['n']))]
                for i in range(len(ps)):
                    for j in range(i + 1, len(ps)):
                        u = ps[i] | ps[j]
                        if u: js.append(len(ps[i] & ps[j]) / len(u))
            if js: print(f"two minds of a valley share, of their grown contexts (need, part of day): {st.mean(js) * 100:.0f}% (Jaccard, mean over pairs); identical sets {sum(1 for j in js if j == 1) * 100 / len(js):.0f}% of pairs")
            # (Review L4) the same for minds of different valleys (person p of one valley against person p of the next): how much is sparsity alone.
            xs = []
            ss = sorted({r['seed'] for r in runs}, key=int)
            for a_, b_ in zip(ss, ss[1:]):
                for p in range(20):
                    u = sets.get((a_, str(p)), set()); w = sets.get((b_, str(p)), set())
                    if u | w: xs.append(len(u & w) / len(u | w))
            if xs: print(f"… minds of different valleys share {st.mean(xs) * 100:.0f}%; identical sets {sum(1 for j in xs if j == 1) * 100 / len(xs):.0f}%")

elif what == 'tod':
    modes = sys.argv[3:]
    tod = load(tag, 'tod'); chains = load(tag, 'chains')
    print("\n| Mode | Need | minds | need alone: above null | need and part of day: ≥ 1 context above null (binomial) | (integer test) | … and the place matters | best part, Bonferroni (p < 0.05/6) | contexts above null per mind |\n|---|---|---|---|---|---|---|---|---|")
    for m in modes:
        rows = [r for r in tod if r['mode'] == m]
        for need in ['hunger', 'thirst', 'fatigue', 'cold', 'lonely', 'dirty']:
            rs = [r for r in rows if r['need'] == need]
            if not rs: continue
            alone = sum(1 for r in rs if int(r['need_good']) >= 5 and float(r['need_p']) < 0.05)
            tsig = sum(1 for r in rs if int(r['tod_sig']) > 0); tint = sum(1 for r in rs if int(r['tod_sig_int']) > 0); tpl = sum(1 for r in rs if int(r['tod_sig_place']) > 0)
            print(f"| {m} | {need} | {len(rs)} | {alone * 100 / len(rs):.0f}% | {tsig * 100 / len(rs):.0f}% | {tint * 100 / len(rs):.0f}% | {tpl * 100 / len(rs):.0f}% | {sum(1 for r in rs if int(r['best_good']) >= 5 and float(r['best_p']) < 0.05 / 6) * 100 / len(rs):.0f}% | {st.mean(int(r['tod_sig']) for r in rs):.2f} |")
    if chains:
        print("\n| Mode | Pattern (S2) | minds | repeat ≥ 5, good | … above the null | median best / expected |\n|---|---|---|---|---|---|")
        for m in modes:
            for p in ['generic', 'fed', 'where', 'home', 'water']:
                rs = [r for r in chains if r['mode'] == m and r['pattern'] == p]
                if not rs: continue
                mi = sum(int(r['minds']) for r in rs)
                g5 = sum(int(r['minds_good5']) for r in rs); g5s = sum(int(r['minds_good5_sig']) for r in rs)
                print(f"| {m} | {p} | {mi} | {g5 * 100 / mi:.0f}% | {g5s * 100 / mi:.0f}% | {st.mean(float(r['median_best']) for r in rs):.1f} / {st.mean(float(r['median_expected']) for r in rs):.1f} |")
