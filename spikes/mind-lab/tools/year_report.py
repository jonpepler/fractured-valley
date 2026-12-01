#!/usr/bin/env python3
"""Round 2, stage 6: the tables in the findings note, from year_study's CSVs (and, for the leak
fixes, stage5_study's).
python3 tools/year_report.py <dir with runs/days/people/culture CSVs> <tag> [--main mode] [--fix <stage5 runs.csv,...> <stage5 days.csv,...>] [--figs dir] [--store dir] [--prefix name]
Paired comparisons are by seed: sign test (two-sided, exact binomial on the discordant pairs).
Spearman correlations are computed here (ranks with ties averaged). --store writes the compact
datasets kept in the store."""
import csv, math, sys, collections, os

def load(p):
    return list(csv.DictReader(open(p))) if os.path.exists(p) else []

def binom_p(a, b):
    n = a + b
    if n == 0: return 1.0
    k = min(a, b)
    lt = [math.lgamma(n + 1) - math.lgamma(i + 1) - math.lgamma(n - i + 1) - n * math.log(2) for i in range(k + 1)]
    m = max(lt); s = sum(math.exp(x - m) for x in lt) * math.exp(m)
    return min(1.0, 2 * s)
def sign(pairs):
    up = sum(1 for a, b in pairs if b > a); dn = sum(1 for a, b in pairs if b < a)
    return up, dn, binom_p(up, dn)
def fmtp(p): return '< 0.001' if p < 0.001 else f'{p:.3f}'
def mean(x): x = list(x); return sum(x) / len(x) if x else float('nan')
def ranks(v):
    o = sorted(range(len(v)), key=lambda i: v[i]); r = [0.0] * len(v); i = 0
    while i < len(o):
        j = i
        while j + 1 < len(o) and v[o[j + 1]] == v[o[i]]: j += 1
        for k in range(i, j + 1): r[o[k]] = (i + j) / 2 + 1
        i = j + 1
    return r
def spearman(a, b):
    ra, rb = ranks(a), ranks(b); ma, mb = mean(ra), mean(rb)
    num = sum((x - ma) * (y - mb) for x, y in zip(ra, rb)); den = math.sqrt(sum((x - ma) ** 2 for x in ra) * sum((y - mb) ** 2 for y in rb))
    return num / den if den else 0.0
def season(d): return min(3, (d % 365) * 4 // 365)
SEASONS = ['spring', 'summer', 'autumn', 'winter']
def month(d): return min(11, (d % 365) * 12 // 365)

args = sys.argv[1:]
d, tag = args[0], args[1]
figs = args[args.index('--figs') + 1] if '--figs' in args else None
store = args[args.index('--store') + 1] if '--store' in args else None
prefix = args[args.index('--prefix') + 1] if '--prefix' in args else '06-year'
runs = load(f'{d}/runs{tag}.csv'); days = load(f'{d}/days{tag}.csv'); people = load(f'{d}/people{tag}.csv'); cult = load(f'{d}/culture{tag}.csv'); pairs = load(f'{d}/pairs{tag}.csv')
modes = sorted(set(r['mode'] for r in runs), key=lambda m: (m != 's5', m))
for r in days:
    for k in r:
        if k != 'mode':
            try: r[k] = float(r[k])
            except ValueError: pass
    r['day'] = int(r['day']); r['seed'] = int(r['seed']); r['village'] = int(r['village'])

def P(*a): print(*a)

P(f'# Stage 6 report ({tag})\n')
for m in modes:
    rr = [r for r in runs if r['mode'] == m]
    P(f"- **{m}**: {len(rr)} seeds × 3 villages × {rr[0]['days']} days; people a world {min(int(r['people']) for r in rr)}–{max(int(r['people']) for r in rr)} (mean {mean(int(r['people']) for r in rr):.1f}).")

main = args[args.index('--main') + 1] if '--main' in args else 's5'
D = [r for r in days if r['mode'] == main]
seeds = sorted(set(r['seed'] for r in D))

def by_day(rows, col, per_person=False, weight=True):
    """Mean over seeds of the people-weighted village mean, per day."""
    acc = collections.defaultdict(lambda: [0.0, 0.0])
    for r in rows:
        w = r['people'] if weight else 1
        v = r[col] / r['people'] if per_person else r[col]
        acc[r['day']][0] += v * w; acc[r['day']][1] += w
    return {k: a / b for k, (a, b) in sorted(acc.items())}
def by_season(rows, col, per_person=True):
    acc = collections.defaultdict(lambda: [0.0, 0.0])
    for r in rows:
        acc[season(r['day'])][0] += r[col]; acc[season(r['day'])][1] += r['people'] if per_person else 1
    return [acc[s][0] / acc[s][1] if acc[s][1] else float('nan') for s in range(4)]
def at_days(series, ds): return [series.get(x, float('nan')) for x in ds]
CHK = [0, 30, 60, 91, 121, 152, 182, 213, 243, 273, 304, 334, 364]

# ------------------------------------------------------------------ life by season
P('\n## Life by season (per person per day; main runs)\n')
P('| | ' + ' | '.join(SEASONS) + ' |'); P('|---|' + '---|' * 4)
for col, name in [('meals', 'meals'), ('drinks', 'drinks'), ('gossip', 'gossip said'), ('said', 'everything said'), ('away', 'ticks in another village'), ('trips', 'trips to another village'), ('travellers', 'share who went that day'), ('meets', 'sightings across villages (every 10 ticks)')]:
    v = by_season(D, col)
    P(f'| {name} | ' + ' | '.join(f'{x:.3f}' for x in v) + ' |')
hs_ = [sum(r['hungry'] for r in D if season(r['day']) == s_) for s_ in range(4)]
hf_ = [sum(r['hungry_fruit'] for r in D if season(r['day']) == s_) for s_ in range(4)]
hn_ = [sum(r['hungry_fruit_near'] for r in D if season(r['day']) == s_) for s_ in range(4)]
aw_ = [sum(r['people'] for r in D if season(r['day']) == s_) for s_ in range(4)]
P('| share of waking samples hungry (≥ 800) | ' + ' | '.join(f'{h/max(1,a*30):.2f}' for h, a in zip(hs_, aw_)) + ' |')
P('| of the hungry, fruit in sight | ' + ' | '.join(f'{f/max(1,h):.2f}' for f, h in zip(hf_, hs_)) + ' |')
P('| of those, within a cell of it | ' + ' | '.join(f'{n_/max(1,f):.2f}' for n_, f in zip(hn_, hf_)) + ' |')
v = by_season(D, 'fruit', False); P('| fruit on the bushes at day end (a village) | ' + ' | '.join(f'{x:.1f}' for x in v) + ' |')
v = by_season(D, 'spring_wet', False); P('| spring wet (share of days) | ' + ' | '.join(f'{x:.2f}' for x in v) + ' |')
sr = by_day(D, 'sunrise', weight=False); ss = by_day(D, 'sunset', weight=False)
P(f"\nDaylight: sunrise/sunset day 0 {sr[0]:.0f}/{ss[0]:.0f}, day 91 {sr[91]:.0f}/{ss[91]:.0f}, day 274 {sr[274]:.0f}/{ss[274]:.0f}.")
tot_trips = collections.defaultdict(int)
for r in D: tot_trips[r['seed']] += r['trips']
P(f"Trips a valley-year: mean {mean(tot_trips.values()):.0f}, median {sorted(tot_trips.values())[len(tot_trips)//2]:.0f}, seeds with none {sum(1 for x in tot_trips.values() if x == 0)} of {len(tot_trips)}.")
pp = [r for r in people if r['mode'] == main]
tr = [int(r['trips']) for r in pp]
fa = [int(r['away']) / max(1, int(r['awake'])) for r in pp]
P(f"People who spent most of their waking year in another village's valley: {sum(1 for x in fa if x > 0.5)} of {len(fa)} ({100*sum(1 for x in fa if x > 0.5)/len(fa):.1f}%); some of it: {sum(1 for x in fa if x > 0)}. Share of waking time within 5 cells of one's own camp: {sum(int(r['at_camp']) for r in pp)/sum(int(r['awake']) for r in pp)*100:.1f}%.")
for k in range(3):
    fk = [int(r['away']) / max(1, int(r['awake'])) for r in pp if int(float(r['village'])) == k]
    P(f"  village {k}: most of the year away {sum(1 for x in fk if x > 0.5)} of {len(fk)}; mean share of waking time away {100*mean(fk):.1f}%; at own camp {100*sum(int(r['at_camp']) for r in pp if int(float(r['village']))==k)/sum(int(r['awake']) for r in pp if int(float(r['village']))==k):.1f}%")
P(f"People who made at least one trip: {sum(1 for x in tr if x > 0)} of {len(tr)} ({100*sum(1 for x in tr if x > 0)/len(tr):.0f}%); the top 10% made {sum(sorted(tr)[-len(tr)//10:])/max(1,sum(tr))*100:.0f}% of trips.")

# ------------------------------------------------------------------ storage
P('\n## Storage (bytes a person, after the night; main runs)\n')
cols = [('bytes', 'total'), ('own_b', 'overlay'), ('state_b', 'state'), ('layer_b', 'people layer'), ('s5_b', 'of it, theory of mind'), ('cold_b', 'cold (not in total)'), ('told', 'told records'), ('places', 'places'), ('sources', 'source links')]
series = {c: by_day(D, c) for c, _ in cols}
P('| Day | ' + ' | '.join(n for _, n in cols) + ' |'); P('|---|' + '---|' * len(cols))
for x in CHK: P(f'| {x} | ' + ' | '.join(f'{series[c].get(x, float("nan")):,.0f}' if c not in ('told', 'places', 'sources') else f'{series[c].get(x, float("nan")):.1f}' for c, _ in cols) + ' |')
# Plateau: growth over months, per seed.
gr = []
for s in seeds:
    rs = [r for r in D if r['seed'] == s]
    def m_(d0, d1): return mean(r['bytes'] for r in rs if d0 <= r['day'] < d1)
    gr.append((m_(0, 30), m_(152, 182), m_(273, 304), m_(334, 365)))
P(f"\nPer seed, mean bytes a person over month 1 / 6 / 10 / 12: {mean(g[0] for g in gr):,.0f} / {mean(g[1] for g in gr):,.0f} / {mean(g[2] for g in gr):,.0f} / {mean(g[3] for g in gr):,.0f}.")
up, dn, p = sign([(g[1], g[3]) for g in gr]); P(f"Month 12 against month 6: higher in {up}, lower in {dn} seeds (p {fmtp(p)}).")
runaway = set((r['seed'], r['village']) for r in D if r['bytes_max'] > 300_000)
Dc = [r for r in D if (r['seed'], r['village']) not in runaway]
sclean = by_day(Dc, 'bytes'); oc = by_day(Dc, 'own_b')
P(f"\nWithout the {len(runaway)} of {3*len(seeds)} villages where some mind passed 300 KB: bytes a person " + ', '.join(f"day {x} {sclean[x]:,.0f}" for x in [0, 30, 91, 182, 273, 364]) + f"; overlay day 182 {oc[182]:,.0f}, day 364 {oc[364]:,.0f}.")
grc = []
for s_ in seeds:
    for k in range(3):
        rs = [r for r in Dc if r['seed'] == s_ and r['village'] == k]
        if rs: grc.append((mean(r['bytes'] for r in rs if 152 <= r['day'] < 182), mean(r['bytes'] for r in rs if 334 <= r['day'] < 365)))
up, dn, p = sign(grc); P(f"  Those villages, month 12 against month 6: higher in {up}, lower in {dn} (p {fmtp(p)}).")
be = sorted(int(float(r['bytes_end'])) for r in people if r['mode'] == main)
if be:
    big = [r for r in people if r['mode'] == main and float(r['bytes_end']) > 200_000]
    P(f"Minds at the year's end: median {be[len(be)//2]:,} B, 95th percentile {be[len(be)*95//100]:,} B, largest {be[-1]:,} B; {len(big)} of {len(be)} over 200 KB, in {len(set(r['seed'] for r in big))} of {len(seeds)} seeds.")
    P("By mode, villages whose largest mind passed 1 MB at some night: " + ', '.join(f"{m}: {len(set((r['seed'], r['village']) for r in days if r['mode'] == m and r['bytes_max'] > 1_000_000))} of {3*len(set(r['seed'] for r in days if r['mode'] == m))}" for m in modes))
met = by_day(D, 's5_met'); s5d = series['s5_b']
P(f"Theory-of-mind models of people met (seen or checked): day 30 {met[30]:,.0f}, day 182 {met[182]:,.0f}, day 364 {met[364]:,.0f} B of {s5d[364]:,.0f} B; the rest are slots for everyone in the world.")
mx = by_day(D, 'bytes_max'); P(f"Largest mind: day 182 {mx[182]:,.0f}, day 364 {mx[364]:,.0f} (mean over seeds of each village's largest).")

# ------------------------------------------------------------------ feelings
P('\n## Trust and warmth (main runs)\n')
fc = [('trust_in', 'trust, own'), ('warm_in', 'warmth, own'), ('hot_in', 'warmth ≥ 900, own'), ('cold_in', 'warmth ≤ −900, own'), ('trust_out', 'trust, other villages'), ('warm_out', 'warmth, other villages'), ('warm_seen', 'warmth, others seen'), ('odd_in', 'broken share, own (‰)'), ('odd_out', 'broken share, others (‰)')]
fs = {c: by_day(D, c) for c, _ in fc}
P('| Day | ' + ' | '.join(n for _, n in fc) + ' |'); P('|---|' + '---|' * len(fc))
for x in CHK: P(f'| {x} | ' + ' | '.join((f'{fs[c][x]:.4f}' if c in ('hot_in', 'cold_in') else f'{fs[c][x]:.1f}') for c, _ in fc) + ' |')
def per_seed(rows, col, d0, d1):
    out = {}
    for s in set(r['seed'] for r in rows):
        rs = [r for r in rows if r['seed'] == s and d0 <= r['day'] < d1]
        out[s] = sum(r[col] * r['people'] for r in rs) / max(1, sum(r['people'] for r in rs))
    return out
for col in ['warm_in', 'trust_in']:
    a = per_seed(D, col, 152, 182); b = per_seed(D, col, 334, 365); c0 = per_seed(D, col, 0, 30)
    up, dn, p = sign([(a[s], b[s]) for s in seeds])
    P(f"{col}: month 1 {mean(c0.values()):.1f}, month 6 {mean(a.values()):.1f}, month 12 {mean(b.values()):.1f}; month 12 above month 6 in {up}, below in {dn} (p {fmtp(p)}).")
    # monthly change
    ms = [mean(per_seed(D, col, m * 365 // 12, (m + 1) * 365 // 12).values()) for m in range(12)]
    P(f"  by month: " + ', '.join(f'{x:.0f}' for x in ms))

# ------------------------------------------------------------------ outsiders
P('\n## Outsiders and the other villages (main runs)\n')
P('Warmth to people of the other villages by how often this mind has seen them (pairs seen at least once):\n')
P('| Day | seen 1–9 times | 10–99 | 100+ | pairs 1–9 | 10–99 | 100+ |'); P('|---|---|---|---|---|---|---|')
for x in [30, 91, 182, 273, 364]:
    rs = [r for r in D if r['day'] == x]
    def wavg(i):
        n = sum(r[f'n_f{i}'] for r in rs); return sum(r[f'warm_f{i}'] * r[f'n_f{i}'] for r in rs) / n if n else float('nan'), n / len(seeds)
    a = [wavg(i) for i in ('1', '10', '100')]
    P(f'| {x} | ' + ' | '.join(f'{v[0]:.1f}' for v in a) + ' | ' + ' | '.join(f'{v[1]:.0f}' for v in a) + ' |')
a = per_seed(D, 'warm_seen', 334, 365); b = per_seed(D, 'warm_in', 334, 365)
up, dn, p = sign([(b[s], a[s]) for s in seeds]); P(f"\nMonth 12: warmth to others seen {mean(a.values()):.1f} against own {mean(b.values()):.1f}; others warmer in {up}, cooler in {dn} seeds (p {fmtp(p)}).")
up, dn, p = sign([(0, a[s]) for s in seeds]); P(f"Warmth to others seen above zero (no feeling) in {up}, below in {dn} seeds (p {fmtp(p)}).")
a3 = per_seed(D, 'warm_seen', 60, 91)
up, dn, p = sign([(a3[s], a[s]) for s in seeds]); P(f"Warmth to others seen: month 3 {mean(a3.values()):.1f}, month 12 {mean(a.values()):.1f}; warmer in {up}, cooler in {dn} seeds (p {fmtp(p)}).")
oi = per_seed(D, 'odd_in', 334, 365); oo = per_seed(D, 'odd_out', 334, 365)
up, dn, p = sign([(oi[s], oo[s]) for s in seeds]); P(f"Broken share of predictions, month 12: own {mean(oi.values()):.0f}‰, others {mean(oo.values()):.0f}‰; others higher in {up}, lower in {dn} (p {fmtp(p)}).")
ci = sum(r['check_in'] for r in D); mi = sum(r['miss_in'] for r in D); co = sum(r['check_out'] for r in D); mo = sum(r['miss_out'] for r in D)
P(f"All checks over the year: own villagers {ci/len(seeds):,.0f} a valley ({100*mi/max(1,ci):.1f}% broken), other villagers {co/len(seeds):,.0f} ({100*mo/max(1,co):.1f}% broken).")
if pairs:
    PR = [r for r in pairs if r['mode'] == main]
    P(f"\nPairs followed from day 91 to the end, by how many more ticks one had the other in sight (warmth then → at the end):\n")
    P('| | in sight 0 more | 1–9 | 10–99 | 100–999 | 1000+ |'); P('|---|---|---|---|---|---|')
    for sc in ['own', 'other']:
        cells = []
        for b in ['0', '1', '10', '100', '1000']:
            g = [r for r in PR if r['scope'] == sc and r['seen_more_from'] == b]; n_ = sum(float(r['pairs']) for r in g)
            cells.append(f"{sum(float(r['warm_then'])*float(r['pairs']) for r in g)/n_:.0f} → {sum(float(r['warm_end'])*float(r['pairs']) for r in g)/n_:.0f} ({n_/len(set(r['seed'] for r in PR)):,.0f})" if n_ else '–')
        P(f"| {'own villagers' if sc == 'own' else 'other villages'} | " + ' | '.join(cells) + ' |')
go = sum(r['gossip_out'] for r in D); ga = sum(r['gossip'] for r in D); P(f"Gossip about people of other villages: {go/len(seeds):.0f} of {ga/len(seeds):.0f} pieces a valley-year ({100*go/max(1,ga):.1f}%).")

# ------------------------------------------------------------------ gossip over seasons
P('\n## Gossip over the seasons (main runs, a person a day)\n')
for m_ in range(12):
    rs = [r for r in D if month(r['day']) == m_]
    P(f"- month {m_+1}: gossip {sum(r['gossip'] for r in rs)/sum(r['people'] for r in rs):.3f}, everything said {sum(r['said'] for r in rs)/sum(r['people'] for r in rs):.2f}")

# ------------------------------------------------------------------ theory of mind
P('\n## "Where is X?" from the model, X an own villager out of sight (main runs)\n')
P('| Season | by time of day | ignoring the time | where I last saw them | scored |'); P('|---|---|---|---|---|')
for s_ in range(4):
    rs = [r for r in D if season(r['day']) == s_]; n = sum(r['tom_n'] for r in rs)
    P(f"| {SEASONS[s_]} | {100*sum(r['tom_tod'] for r in rs)/n:.1f}% | {100*sum(r['tom_notod'] for r in rs)/n:.1f}% | {100*sum(r['tom_last'] for r in rs)/n:.1f}% | {n:,.0f} |")
rs = D; n = sum(r['tom_n'] for r in rs)
P(f"| year | {100*sum(r['tom_tod'] for r in rs)/n:.1f}% | {100*sum(r['tom_notod'] for r in rs)/n:.1f}% | {100*sum(r['tom_last'] for r in rs)/n:.1f}% | {n:,.0f} |")
ps = collections.defaultdict(lambda: [0, 0, 0, 0])
for r in D:
    x = ps[r['seed']]; x[0] += r['tom_tod']; x[1] += r['tom_notod']; x[2] += r['tom_last']; x[3] += r['tom_n']
up, dn, p = sign([(x[2] / x[3], x[0] / x[3]) for x in ps.values()]); P(f"\nTime of day against last seen: better in {up}, worse in {dn} seeds (p {fmtp(p)}).")
up, dn, p = sign([(x[1] / x[3], x[0] / x[3]) for x in ps.values()]); P(f"Time of day against ignoring it: better in {up}, worse in {dn} seeds (p {fmtp(p)}).")

# ------------------------------------------------------------------ shared memories, dormancy
P('\n## Shared memories and dormancy (main runs, a village)\n')
P('| Day | knowers of own water and bushes (summed over things) | not founded knowing it | founders who lost it | things a founder lost that others keep | other villagers who know them | written notes | gone cold (a person, so far) | come back |'); P('|---|---|---|---|---|---|---|---|---|')
for x in CHK:
    rs = [r for r in D if r['day'] == x]; nv = len(rs)
    P(f"| {x} | {mean(r['kn'] for r in rs):.1f} | {mean(r['kn_learnt'] for r in rs):.1f} | {mean(r['kn_lost'] for r in rs):.2f} | {mean(r['outlived'] for r in rs):.2f} | {mean(r['kn_outsiders'] for r in rs):.1f} | {mean(r['notes'] for r in rs):.1f} | {sum(r['went_cold'] for r in rs)/sum(r['people'] for r in rs):.2f} | {sum(r['revived'] for r in rs)/sum(r['people'] for r in rs):.2f} |")

# ------------------------------------------------------------------ culture
P('\n## How alike overlays are (culture as a storage question; main runs)\n')
rseeds = set(x[0] for x in runaway)
C = [r for r in cult if r['mode'] == main and int(r['seed']) not in rseeds]
P(f"(Over the {len(set(r['seed'] for r in C))} seeds where no mind passed 300 KB: a runaway mind's duplicated places would count as sharing.)\n")
P('| Day | stored once, a village (exact) | a mixed group of the same size | nearly alike, a village | nearly alike, mixed | Jaccard within | between | learnt bytes a mind | learnt, stored once: village | mixed | learnt Jaccard within | between |'); P('|---|---|---|---|---|---|---|---|---|---|---|---|')
for x in sorted(set(int(r['day']) for r in C)):
    rs = [r for r in C if int(r['day']) == x]
    def sav(pref, col): g = [r for r in rs if r['group'].startswith(pref)]; return 1 - sum(float(r[col]) for r in g) / sum(float(r['bytes']) for r in g)
    ji = mean(float(r['jac_in']) for r in rs if r['group'] == 'village0'); jo = mean(float(r['jac_out']) for r in rs if r['group'] == 'village0')
    def lsav(pref): g = [r for r in rs if r['group'].startswith(pref)]; t = sum(float(r['learnt']) for r in g); return (1 - sum(float(r['learnt_distinct']) for r in g) / t) if t else float('nan')
    jil = mean(float(r['jac_in_learnt']) for r in rs if r['group'] == 'village0'); jol = mean(float(r['jac_out_learnt']) for r in rs if r['group'] == 'village0')
    lb = mean(float(r['learnt']) / float(r['minds']) for r in rs if r['group'].startswith('village'))
    P(f"| {x} | {100*sav('village','distinct'):.1f}% saved | {100*sav('mixed','distinct'):.1f}% | {100*sav('village','distinct_coarse'):.1f}% | {100*sav('mixed','distinct_coarse'):.1f}% | {ji:.3f} | {jo:.3f} | {lb:,.0f} | {100*lsav('village'):.1f}% | {100*lsav('mixed'):.1f}% | {jil:.3f} | {jol:.3f} |")

# ------------------------------------------------------------------ temperament
P('\n## Temperament in calm life (main runs, Spearman over people)\n')
outs = ['surprised', 'danger', 'walked', 'at_camp', 'away', 'trips', 'meals', 'drinks', 'gossip_said', 'warm_in_end', 'warm_out_end', 'warm_from_in', 'bytes_end']
for r in pp:
    for k in r:
        if k != 'mode':
            try: r[k] = float(r[k])
            except ValueError: pass
# Within a village: each outcome as its rank among that village's people (0..1), so differences
# between villages and seeds don't count.
grp = collections.defaultdict(list)
for r in pp: grp[(r['seed'], r['village'])].append(r)
def within(o):
    out = {}
    for g in grp.values():
        rk = ranks([r[o] for r in g])
        for r, x in zip(g, rk): out[id(r)] = (x - 1) / max(1, len(g) - 1)
    return [out[id(r)] for r in pp]
P('| Outcome | reactivity | aggression | reactivity, within a village | aggression, within a village |'); P('|---|---|---|---|---|')
mx = 0; mxw = 0
for o in outs:
    a = spearman([r['reactivity'] for r in pp], [r[o] for r in pp]); b = spearman([r['aggression'] for r in pp], [r[o] for r in pp]); mx = max(mx, abs(a), abs(b))
    wv = within(o); c = spearman([r['reactivity'] for r in pp], wv); e = spearman([r['aggression'] for r in pp], wv); mxw = max(mxw, abs(c), abs(e))
    P(f'| {o} | {a:+.3f} | {b:+.3f} | {c:+.3f} | {e:+.3f} |')
P(f"\nLargest |ρ| within a village: {mxw:.3f}.")
# within-village ranks (removing the village's own level)
P(f"\nLargest |ρ|: {mx:.3f} over {len(pp):,} villagers (round 1: ≤ 0.08). Honesty and warmth others feel: {spearman([r['honesty'] for r in pp], [r['warm_from_in'] for r in pp]):+.3f}.")
import random
rnd = random.Random(6)
# (Review) the largest |ρ| when temperaments are shuffled among the people of each village: how
# large the largest of these 26 correlations gets by chance.
mxs = []
wcache = {o: within(o) for o in outs}
for _ in range(200):
    idx = {}
    for g in grp.values():
        ts = [(r['reactivity'], r['aggression']) for r in g]; rnd.shuffle(ts)
        for r, t_ in zip(g, ts): idx[id(r)] = t_
    re_ = [idx[id(r)][0] for r in pp]; ag_ = [idx[id(r)][1] for r in pp]
    mxs.append(max(max(abs(spearman(re_, wcache[o])), abs(spearman(ag_, wcache[o]))) for o in outs))
mxs.sort()
P(f"Shuffled within villages (200 times), the largest within-village |ρ| has median {mxs[100]:.3f} and 95th percentile {mxs[189]:.3f}; observed {mxw:.3f}.")

# ------------------------------------------------------------------ cost
P('\n## Cost\n')
for m in modes:
    rr = [r for r in runs if r['mode'] == m]
    P(f"- {m}: {mean(float(r['brain_us_per_mind_tick']) for r in rr):.1f} µs a mind-tick (the brains' pass), {mean(float(r['reads_per_mind_tick']) for r in rr):.0f} link reads a mind's think, {mean(float(r['wall_s']) for r in rr)/60:.1f} min a valley-year (range {min(float(r['wall_s']) for r in rr)/60:.1f}–{max(float(r['wall_s']) for r in rr)/60:.1f}); four runs at once on a shared 4-core VM, rough.")

# ------------------------------------------------------------------ fluency ablation
for m2 in [m for m in modes if m != main]:
    A = [r for r in days if r['mode'] == m2]; sa = sorted(set(r['seed'] for r in A) & set(seeds)); A = [r for r in A if r['seed'] in sa]
    P(f'\n## Paired arm: {m2} against {main} ({len(sa)} paired seeds)\n')
    P(f'| Month 12 (year totals below) | {main} | {m2} | {m2} higher / lower | p |'); P('|---|---|---|---|---|')
    for col, name in [('warm_in', 'warmth, own'), ('trust_in', 'trust, own'), ('hot_in', 'warmth ≥ 900, own'), ('warm_out', 'warmth, other villages'), ('warm_seen', 'warmth, others seen'), ('odd_out', 'broken share, others'), ('bytes', 'bytes a person')]:
        a = per_seed([r for r in D if r['seed'] in sa], col, 334, 365); b = per_seed(A, col, 334, 365)
        up, dn, p = sign([(a[s], b[s]) for s in sa])
        f = (lambda v: f'{v:.4f}') if col == 'hot_in' else (lambda v: f'{v:,.1f}')
        P(f"| {name} | {f(mean(a[s] for s in sa))} | {f(mean(b.values()))} | {up} / {dn} | {fmtp(p)} |")
    for col, name in [('gossip', 'gossip a valley-year'), ('said', 'everything said'), ('meals', 'meals'), ('drinks', 'drinks'), ('trips', 'trips'), ('away', 'ticks away'), ('hungry', 'hungry samples')]:
        a = {s: sum(r[col] for r in D if r['seed'] == s) for s in sa}; b = {s: sum(r[col] for r in A if r['seed'] == s) for s in sa}
        up, dn, p = sign([(a[s], b[s]) for s in sa])
        P(f"| {name} | {mean(a.values()):,.0f} | {mean(b.values()):,.0f} | {up} / {dn} | {fmtp(p)} |")
    P(f'\nBy month, warmth to own ({main} / {m2}) and to others seen ({main} / {m2}): ')
    P(', '.join(f"{m_+1}: {mean(per_seed([r for r in D if r['seed'] in sa], 'warm_in', m_*365//12, (m_+1)*365//12).values()):.0f}/{mean(per_seed(A, 'warm_in', m_*365//12, (m_+1)*365//12).values()):.0f}, {mean(per_seed([r for r in D if r['seed'] in sa], 'warm_seen', m_*365//12, (m_+1)*365//12).values()):.0f}/{mean(per_seed(A, 'warm_seen', m_*365//12, (m_+1)*365//12).values()):.0f}" for m_ in range(12)))

# ------------------------------------------------------------------ the leak fixes (stage 5's village)
if '--fix' in args:
    fr = []; fd = []
    for p_ in args[args.index('--fix') + 1].split(','): fr += load(p_)
    for p_ in args[args.index('--fix') + 2].split(','): fd += load(p_)
    P('\n## Stage 5\'s leaks fixed (stage 5\'s village, 20 people, 30 days)\n')
    R = collections.defaultdict(dict)
    for r in fr: R[r['mode']][int(r['seed'])] = r
    cols5 = ['meals', 'drinks', 'gossip', 'said', 'surprised', 'trust1', 'warmth1', 'total_b', 'tom_miss_where', 'tom_hits_where']
    for a_, b_ in [('s5', 's5+fix'), ('s5+stranger', 's5+stranger+fix'), ('s5+local', 's5+local+fix')]:
        if a_ not in R or b_ not in R: continue
        ss_ = sorted(set(R[a_]) & set(R[b_]))
        same = sum(1 for s in ss_ if all(R[a_][s][c] == R[b_][s][c] for c in cols5))
        P(f"**{a_} → {b_}** ({len(ss_)} paired valleys; identical on every measure in {same}):\n")
        P('| Measure | before | after | higher / lower | p |'); P('|---|---|---|---|---|')
        for c in cols5:
            pr = [(float(R[a_][s][c]), float(R[b_][s][c])) for s in ss_]; up, dn, p = sign(pr)
            P(f"| {c} | {mean(x for x, _ in pr):,.1f} | {mean(y for _, y in pr):,.1f} | {up} / {dn} | {fmtp(p)} |")
        P('')
    DD = collections.defaultdict(dict)
    for r in fd: DD[(r['mode'], int(r['day']))][int(r['seed'])] = float(r['warmth_to_newcomer'])
    P('Warmth to the newcomer, villagers on average:\n')
    P('| Day | stranger | stranger, fixed | local | local, fixed | fixed: stranger warmer / cooler than local | p |'); P('|---|---|---|---|---|---|---|')
    for x in [3, 5, 7, 10, 15, 20, 29]:
        g = lambda m: DD.get((m, x), {})
        a, b, c, e = g('s5+stranger'), g('s5+stranger+fix'), g('s5+local'), g('s5+local+fix')
        ss_ = sorted(set(b) & set(e)); up, dn, p = sign([(e[s], b[s]) for s in ss_])
        P(f"| {x} | {mean(a.values()):.1f} | {mean(b.values()):.1f} | {mean(c.values()):.1f} | {mean(e.values()):.1f} | {up} / {dn} | {fmtp(p)} |")

# ------------------------------------------------------------------ figures and the store's datasets
if figs:
    import matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
    os.makedirs(figs, exist_ok=True)
    dd = sorted(series['bytes'])
    fig, ax = plt.subplots(2, 2, figsize=(11, 7))
    ax[0][0].plot(dd, [series['bytes'][x] / 1000 for x in dd], label='total'); ax[0][0].plot(dd, [sclean[x] / 1000 for x in dd], label='total, villages without a runaway mind'); ax[0][0].plot(dd, [series['own_b'][x] / 1000 for x in dd], label='overlay'); ax[0][0].plot(dd, [series['s5_b'][x] / 1000 for x in dd], label='theory of mind'); ax[0][0].plot(dd, [series['cold_b'][x] / 1000 for x in dd], label='cold'); ax[0][0].set_title('Storage, KB a person'); ax[0][0].legend(); ax[0][0].set_xlabel('day')
    for c, nm in [('warm_in', 'own village'), ('warm_seen', 'others, seen'), ('warm_out', 'others, all')]: ax[0][1].plot(dd, [fs[c][x] for x in dd], label=nm)
    ax[0][1].axhline(0, color='grey', lw=0.5); ax[0][1].set_title('Warmth'); ax[0][1].legend(); ax[0][1].set_xlabel('day')
    for c, nm in [('meals', 'meals'), ('drinks', 'drinks'), ('gossip', 'gossip')]:
        s_ = by_day(D, c, per_person=True); ax[1][0].plot(dd, [s_[x] for x in dd], label=nm)
    ax[1][0].set_title('A person a day'); ax[1][0].legend(); ax[1][0].set_xlabel('day')
    for c, nm in [('away', 'ticks away'), ('meets', 'cross-village sightings')]:
        s_ = by_day(D, c, per_person=True); ax[1][1].plot(dd, [s_[x] for x in dd], label=nm)
    ax[1][1].set_title('Between villages, a person a day (sightings: every 10 ticks)'); ax[1][1].legend(); ax[1][1].set_xlabel('day')
    fig.tight_layout(); fig.savefig(f'{figs}/year.png', dpi=110)
if store:
    os.makedirs(store, exist_ok=True)
    # Compact datasets: per seed, mode and day, the three villages combined (people-weighted means
    # for levels, sums for counts); per person; culture; runs.
    sums = ['people', 'meals', 'drinks', 'gossip', 'gossip_out', 'help', 'proposals', 'caught', 'feasts', 'tells', 'reminds', 'said', 'thinks', 'reads', 'check_in', 'miss_in', 'check_out', 'miss_out', 'away', 'trips', 'travellers', 'visitors', 'meets', 'went_cold', 'revived', 'cold_nodes', 'tom_tod', 'tom_notod', 'tom_last', 'tom_n', 'kn', 'kn_learnt', 'kn_lost', 'outlived', 'kn_outsiders', 'fruit', 'spring_wet', 'n_seen', 'n_f1', 'n_f10', 'n_f100', 'hungry', 'hungry_fruit', 'hungry_fruit_near']
    levels = ['bytes', 'own_b', 'state_b', 'layer_b', 's5_b', 'cold_b', 'told', 'places', 'sources', 'trust_in', 'warm_in', 'hot_in', 'cold_in', 'trust_out', 'warm_out', 'odd_in', 'odd_out']
    g = collections.defaultdict(list)
    for r in days: g[(r['seed'], r['mode'], r['day'])].append(r)
    with open(f'{store}/{prefix}-days.csv', 'w') as f:
        f.write('seed,mode,day,sunrise,sunset,notes,' + ','.join(sums) + ',' + ','.join(levels) + ',bytes_max,warm_seen,warm_f1,warm_f10,warm_f100\n')
        for (s, m, x), rs in sorted(g.items(), key=lambda k: (k[0][1], k[0][0], k[0][2])):
            n = sum(r['people'] for r in rs)
            def wm(c, wc): t = sum(r[wc] for r in rs); return sum(r[c] * r[wc] for r in rs) / t if t else 0
            f.write(f"{s},{m},{x},{rs[0]['sunrise']:.0f},{rs[0]['sunset']:.0f},{rs[0]['notes']:.0f}," + ','.join(f"{sum(r[c] for r in rs):.0f}" for c in sums) + ',' + ','.join(f"{sum(r[c]*r['people'] for r in rs)/n:.{4 if c in ('hot_in','cold_in') else 1}f}" for c in levels)
                    + f",{max(r['bytes_max'] for r in rs):.0f},{wm('warm_seen','n_seen'):.1f},{wm('warm_f1','n_f1'):.1f},{wm('warm_f10','n_f10'):.1f},{wm('warm_f100','n_f100'):.1f}\n")
    # Per village, weekly (every 7th day).
    with open(f'{store}/{prefix}-villages-weekly.csv', 'w') as f:
        keys = [k for k in days[0].keys()]
        f.write(','.join(keys) + '\n')
        for r in days:
            if r['day'] % 7 == 0 or r['day'] == 364: f.write(','.join(str(int(r[k])) if isinstance(r[k], float) and r[k] == int(r[k]) else (f'{r[k]:.2f}' if isinstance(r[k], float) else str(r[k])) for k in keys) + '\n')
    import shutil
    for nm in ['runs', 'people', 'culture', 'pairs']: shutil.copy(f'{d}/{nm}{tag}.csv', f'{store}/{prefix}-{nm}.csv')
