#!/usr/bin/env python3
"""WO23 gates (design.md section 5) from 20-year mind-lab runs. Standard library only.

  python3 tools/aggr_gates.py --report-bin target/release/examples/aggr_report \
      --aggr runs/aggr-s1 runs/aggr-s2 ... [--base runs/base-s1 ...] \
      [--null runs/null-s1 ...] [--norm0 runs/norm0-s1 ...]

For each run dir it runs aggr_report on the newest ck-*.bin (ck-*.bin.gz is gunzipped to a
temp file first) and reads status.json, spec.txt and months.csv. Every measure is taken at the
checkpoint's day; unfinished runs are used as they stand and the day reached is printed.
Seeds pair across arms by the "seed" of status.json (or spec.txt). Prints a markdown report.
"""
import argparse, gzip, json, math, os, re, shutil, subprocess, sys, tempfile

Z = 1.959963984540054


# ---------- statistics ----------
def wilson(k, n):
    if n == 0:
        return (float("nan"), float("nan"))
    p = k / n
    d = 1 + Z * Z / n
    c = (p + Z * Z / (2 * n)) / d
    h = Z * math.sqrt(p * (1 - p) / n + Z * Z / (4 * n * n)) / d
    return (max(0.0, c - h), min(1.0, c + h))


def pois_cdf(k, mu):
    """P(X <= k) for X ~ Poisson(mu), summed in log space."""
    if k < 0:
        return 0.0
    if mu <= 0:
        return 1.0
    s, lt = 0.0, -mu
    for i in range(k + 1):
        if i:
            lt += math.log(mu) - math.log(i)
        s += math.exp(lt)
    return min(1.0, s)


def pois_ci(k):
    """Exact (Garwood) 95% interval for a Poisson count k."""
    def solve(f, target):
        lo, hi = 0.0, max(10.0, 3.0 * k + 50)
        for _ in range(200):
            mid = (lo + hi) / 2
            if f(mid) > target:
                lo = mid
            else:
                hi = mid
        return (lo + hi) / 2
    lo = 0.0 if k == 0 else _lower(k)
    hi = solve(lambda m: pois_cdf(k, m), 0.025)
    return lo, hi


def _lower(k):
    # Lower bound: mu with P(X >= k) = 0.025, i.e. 1 - cdf(k-1, mu) = 0.025 (increasing in mu).
    lo, hi = 0.0, max(10.0, 3.0 * k + 50)
    for _ in range(200):
        mid = (lo + hi) / 2
        if 1 - pois_cdf(k - 1, mid) < 0.025:
            lo = mid
        else:
            hi = mid
    return (lo + hi) / 2


def mean_se(xs):
    xs = [x for x in xs if x is not None and not math.isnan(x)]
    if not xs:
        return float("nan"), float("nan"), 0
    m = sum(xs) / len(xs)
    if len(xs) < 2:
        return m, float("nan"), len(xs)
    v = sum((x - m) ** 2 for x in xs) / (len(xs) - 1)
    return m, math.sqrt(v / len(xs)), len(xs)


def pct(x):
    return "n/a" if x is None or math.isnan(x) else f"{100 * x:.1f}%"


# ---------- reading a run ----------
def newest_ck(d):
    best = None
    for f in os.listdir(d):
        m = re.fullmatch(r"ck-(\d+)\.bin(\.gz)?", f)
        if m:
            key = (int(m.group(1)), m.group(2) is None)  # prefer plain .bin on a tie
            if best is None or key > best[0]:
                best = (key, os.path.join(d, f))
    return best[1] if best else None


def run_report(bin_path, ck):
    tmp = None
    try:
        if ck.endswith(".gz"):
            fd, tmp = tempfile.mkstemp(suffix=".bin")
            with gzip.open(ck, "rb") as src, os.fdopen(fd, "wb") as dst:
                shutil.copyfileobj(src, dst)
            path = tmp
        else:
            path = ck
        r = subprocess.run([bin_path, "--cum", path], capture_output=True, text=True)
        if r.returncode != 0:
            raise RuntimeError(f"aggr_report failed on {ck}: {(r.stderr or r.stdout).strip().splitlines()[-1:]}")
        return r.stdout
    finally:
        if tmp:
            os.unlink(tmp)


def parse_report(txt):
    o = {"rungs": {}, "deaths": {}, "villages": {}, "cum": []}
    for line in txt.splitlines():
        m = re.match(r"cum day (\d+) adult_deaths (\d+) deaths (\d+) killed (\d+) births (\d+)", line)
        if m:
            o["cum"].append(tuple(int(x) for x in m.groups()))
        m = re.match(r"== .*: mode (\S+) seed (\d+) day (\d+)", line)
        if m:
            o["mode"], o["seed"], o["day"] = m.group(1), int(m.group(2)), int(m.group(3))
        m = re.match(r"contests (\d+) by kind \[([^\]]*)\] \(\[([^\]]*)\]\)", line)
        if m:
            o["contests"] = int(m.group(1))
            names = [s.strip().strip('"') for s in m.group(3).split(",")]
            o["by_kind"] = dict(zip(names, [int(x) for x in m.group(2).split(",")]))
        if line.startswith("highest rung reached:"):
            for name, n in re.findall(r"(\w+) (\d+) \(", line.split(":", 1)[1]):
                o["rungs"][name] = int(n)
        if line.startswith("deaths (cause: all, adults):"):
            o["death_line"] = True
            for name, a, ad in re.findall(r"(\w+) (\d+)/(\d+)", line.split(":", 2)[2]):
                o["deaths"][name] = (int(a), int(ad))
        m = re.match(r"world \(landed\): shoves (\d+) blows (\d+) \(armed (\d+)\) wounds (\d+) killed (\d+)", line)
        if m:
            o["w_shoves"], o["w_blows"], o["w_armed"], o["w_wounds"], o["w_kills"] = (int(x) for x in m.groups())
        m = re.match(r"feuds \(pairs with 2\+ blows\): (\d+) ; length days median (\d+) max (\d+) ; largest circle (\d+) people across (\d+) villages ; circles (\d+)", line)
        if m:
            o["feuds"], o["feud_med"], o["feud_max"], o["circle_people"], o["circle_villages"], o["circles"] = (int(x) for x in m.groups())
        m = re.match(r"grudges held \(living\): (\d+) at or over the challenge level, (\d+) at or over the ambush level", line)
        if m:
            o["grudges"], o["grudges_ambush"] = int(m.group(1)), int(m.group(2))
        m = re.search(r"armed blows (\d+);.*ambushes (\d+)", line)
        if m and line.startswith("acts chosen"):
            o["armed_chosen"], o["ambushes"] = int(m.group(1)), int(m.group(2))
        m = re.match(r"violent deaths: killed outright (\d+) \+ fight wounds gone bad (\d+)", line)
        if m:
            o["kills"], o["gone_bad"] = int(m.group(1)), int(m.group(2))
        m = re.match(r"village (\d+): adults (\d+) norm (-?\d+) \(harm (-?\d+) gain (-?\d+)\)", line)
        if m:
            o["villages"][int(m.group(1))] = tuple(int(x) for x in m.group(2, 3, 4, 5))
    return o


def months(d):
    rows = {}
    p = os.path.join(d, "months.csv")
    if not os.path.exists(p):
        return []
    with open(p) as f:
        head = f.readline().strip().split(",")
        iday, ialive = head.index("day"), head.index("alive")
        for line in f:
            c = line.strip().split(",")
            if len(c) > max(iday, ialive) and c[iday].isdigit():
                rows[int(c[iday])] = int(c[ialive])  # a resumed run rewrites rows: keep the last
    return sorted(rows.items())


def person_years(rows, upto):
    py, prev = 0.0, 0
    for day, alive in rows:
        if day > upto:
            break
        py += alive * (day - prev) / 365.0
        prev = day
    return py, prev


def alive_at(rows, day):
    a = None
    for d, n in rows:
        if d <= day:
            a = n
    return a


def load_run(d, bin_path):
    r = {"dir": d, "notes": []}
    st = {}
    try:
        with open(os.path.join(d, "status.json")) as f:
            st = json.load(f)
    except Exception as e:
        r["notes"].append(f"no status.json ({e.__class__.__name__})")
    r["status"] = st
    seed = st.get("seed")
    if seed is None and os.path.exists(os.path.join(d, "spec.txt")):
        for line in open(os.path.join(d, "spec.txt")):
            if line.startswith("seed "):
                seed = int(line.split()[1])
    r["seed"], r["target_days"] = seed, st.get("days")
    ck = newest_ck(d)
    r["ck"] = ck
    if ck:
        try:
            r.update(parse_report(run_report(bin_path, ck)))
        except Exception as e:
            r["notes"].append(str(e))
    else:
        # (A run pushed to the store carries no checkpoint, only aggr_report's text of its newest one.)
        txt = next((os.path.join(d, f) for f in ("aggr_report.txt", "report.txt") if os.path.exists(os.path.join(d, f))), None)
        if txt:
            r.update(parse_report(open(txt).read()))
            r["notes"].append(f"from {os.path.basename(txt)} (no checkpoint)")
        else:
            r["notes"].append("no checkpoint")
    if r.get("seed") is None:
        r["seed"] = seed
    r["rows"] = months(d)
    if "day" not in r:  # fall back to status.json for the day
        r["day"] = st.get("day", r["rows"][-1][0] if r["rows"] else 0)
    r["py"], r["py_day"] = person_years(r["rows"], r["day"])
    if r.get("death_line"):
        r["all_deaths"] = sum(a for a, _ in r["deaths"].values())
        r["adult_deaths"] = sum(ad for _, ad in r["deaths"].values())
    elif st:  # status.json counts (as of its own day, which may run a little past the checkpoint)
        r["all_deaths"] = sum(st.get("deaths", {}).values()) + sum(st.get("more_deaths", {}).values()) + st.get("old_age", 0)
        r["notes"].append("deaths from status.json (checkpoint unreadable)")
    r["violent"] = r.get("kills", 0) + r.get("gone_bad", 0)
    r["births"] = st.get("births")
    # The person-slot cap (lead, 25 Dec): births past it are blocked, so rates past the first day a
    # run reaches it are held by it. `cap_day` is that day (the run's last day if it never does).
    r["blocked"] = st.get("births_blocked", 0) or 0
    slots = st.get("slots") or 242
    at_cap = [d for d, n in r["rows"] if n >= slots]
    r["cap_day"] = at_cap[0] if at_cap and r["blocked"] else r["day"]
    r["capped"] = bool(at_cap and r["blocked"])
    return r


def cum_at(r, day):
    """Running totals (adult deaths, deaths, killed, births) at the last 30-day mark up to `day`, or None."""
    best = None
    for c in r.get("cum", []):
        if c[0] <= day:
            best = c
    return best


def cap_section(arms, out):
    out.append("## 0. The person-slot cap\n")
    hit = [(arm, r) for arm, runs in arms for r in runs if r["blocked"]]
    if hit:
        out.append(f"**LOUD: births were blocked by the person-slot cap in {len(hit)} run(s) "
                   f"({', '.join(a + ' s' + str(r['seed']) for a, r in hit)}). Every rate past each run's first day at the cap is held by it; "
                   f"the rescored sections (1c, 4c) stop each run there.**\n")
    out.append("| arm | seed | births | births blocked | first day at the cap |")
    out.append("|---|---|---|---|---|")
    for arm, runs in arms:
        for r in runs:
            out.append(f"| {arm} | {r['seed']} | {r['births']} | {r['blocked']} | {r['cap_day'] if r['capped'] else 'never'} |")
    ok = not hit
    out.append(f"\nGate for a new set: births_blocked = 0 in every run: **{'PASS' if ok else 'FAIL'}**.\n")
    return ok


def capped_violent_section(runs, out):
    out.append("## 1c. Violent deaths, each run stopped at its first day at the cap\n")
    have = [r for r in runs if r.get("cum")]
    lack = [r["seed"] for r in runs if not r.get("cum")]
    if lack:
        out.append(f"No running totals (aggr_report --cum on the checkpoint) for seed(s) {lack}: left out.\n")
    if not have:
        out.append("Nothing to score.\n")
        return
    out.append("| seed | stopped at day | adult deaths | killed | share | person-years | per 100k py |")
    out.append("|---|---|---|---|---|---|---|")
    K = A = 0
    PY = 0.0
    for r in have:
        c = cum_at(r, r["cap_day"])
        py, _ = person_years(r["rows"], c[0] if c else 0)
        k, a = (c[3], c[1]) if c else (0, 0)
        K += k; A += a; PY += py
        out.append(f"| {r['seed']} | {c[0] if c else 0}{' (cap)' if r['capped'] else ''} | {a} | {k} | {pct(k / a) if a else '-'} | {py:.0f} | {1e5 * k / py if py else 0:.1f} |")
    lo, hi = wilson(K, A) if A else (0, 0)
    plo, phi = pois_ci(K)
    rate = 1e5 * K / PY if PY else 0
    out.append(f"\nPooled: {K} killings / {A} adult deaths = **{pct(K / A) if A else '-'}** (Wilson 95% CI {pct(lo)}–{pct(hi)}). "
               f"Gate 4–18%: **{'PASS' if A and 0.04 <= K / A <= 0.18 else 'FAIL'}**.")
    out.append(f"Homicide: {K} / {PY:.0f} person-years = **{rate:.1f} per 100k py** (exact Poisson 95% CI {1e5 * plo / PY if PY else 0:.1f}–{1e5 * phi / PY if PY else 0:.1f}). "
               f"Range 20–150: **{'PASS' if 20 <= rate <= 150 else 'FAIL'}**.\n")


# ---------- report sections ----------
def day_note(r):
    done = r["status"].get("done")
    tgt = r["target_days"]
    s = f"day {r['day']}" + (f"/{tgt}" if tgt else "")
    return s + ("" if done else " (unfinished)")


def violent_section(runs, out):
    out.append("## 1. Violent deaths\n")
    out.append("| seed | day | adult deaths | killed outright | wounds gone bad | share | adult `violence` (outright, adults) | person-years | per 100k py |")
    out.append("|---|---|---|---|---|---|---|---|---|")
    K = A = 0
    PY = 0.0
    for r in runs:
        a, k, py = r.get("adult_deaths", 0), r["violent"], r["py"]
        K, A, PY = K + k, A + a, PY + py
        va = r.get("deaths", {}).get("violence", (0, 0))[1]
        out.append(f"| {r['seed']} | {day_note(r)} | {a} | {r.get('kills', 0)} | {r.get('gone_bad', 0)} | {pct(k / a) if a else 'n/a'} | {va} | {py:.0f} | {1e5 * k / py if py else float('nan'):.1f} |")
    lo, hi = wilson(K, A)
    share = K / A if A else float("nan")
    ok = A > 0 and 0.04 <= share <= 0.18
    tgt = A > 0 and 0.06 <= share <= 0.14
    out.append("")
    out.append(f"Pooled: {K} killings / {A} adult (15+) deaths = **{pct(share)}** (Wilson 95% CI {pct(lo)}–{pct(hi)}). "
               f"Gate 4–18%: **{'PASS' if ok else 'FAIL'}**; target 6–14%: {'in' if tgt else 'out'}; CI inside 4–18%: {'yes' if A and lo >= 0.04 and hi <= 0.18 else 'no'}.")
    out.append("(Numerator counts killings of all ages, as aggr_report does; the `violence` column is the adults-only outright count from the death log.)")
    if PY > 0:
        pl, ph = pois_ci(K)
        rate = 1e5 * K / PY
        out.append(f"Homicide: {K} / {PY:.0f} person-years (months.csv, alive × interval, up to each checkpoint) = **{rate:.1f} per 100k py** "
                   f"(exact Poisson 95% CI {1e5 * pl / PY:.1f}–{1e5 * ph / PY:.1f}). Target 40–100: {'in' if 40 <= rate <= 100 else 'out'}; range 20–150: **{'PASS' if 20 <= rate <= 150 else 'FAIL'}**.")
    out.append("")


def harm_section(runs, out):
    """Blows, wounds and feuds per seed (lead, 23 Dec), and the steps from grudge to killing."""
    out.append("## 1b. Blows, wounds and feuds\n")
    out.append("| seed | person-years | blows /100 py | wounds /100 py | armed landed | feuds (2+ blows a pair) | feud length days (median / max) | largest circle (people / villages) | violent deaths |")
    out.append("|---|---|---|---|---|---|---|---|---|")
    bl, wo = [], []
    for r in runs:
        py = r["py"] or float("nan")
        b, w = 100 * r.get("w_blows", 0) / py, 100 * r.get("w_wounds", 0) / py
        bl.append(b); wo.append(w)
        out.append(f"| {r['seed']} | {r['py']:.0f} | {b:.2f} | {w:.2f} | {r.get('w_armed', 0)} | {r.get('feuds', 'n/a')} | {r.get('feud_med', 'n/a')} / {r.get('feud_max', 'n/a')} | {r.get('circle_people', 'n/a')} / {r.get('circle_villages', 'n/a')} | {r['violent']} |")
    if bl:
        out.append("")
        out.append(f"Spread across seeds: blows {min(bl):.2f}–{max(bl):.2f} per 100 py (mean {sum(bl) / len(bl):.2f}); wounds {min(wo):.2f}–{max(wo):.2f} (mean {sum(wo) / len(wo):.2f}).")
    out.append("A feud's length runs from its first landed blow to its last (the first grudge isn't logged, so the true start is earlier).")
    out.append("For comparison, a range rather than a target: violent deaths among foragers run from near 0 to several hundred per 100,000 a year (Keeley 1996), and most forager killings are personal rather than group raids (Fry & Söderberg 2013, Science).")
    out.append("")
    out.append("**From grudge to killing** (pooled; where the chain thins):")
    keys = [("grudges", "grudges held at challenge level (living, at the end)"), ("grudges_ambush", "of them at ambush level"), ("ambushes", "ambushes begun"), ("armed_chosen", "armed blows chosen"), ("w_armed", "armed blows landed"), ("w_wounds", "wounds (all blows)"), ("w_kills", "killed outright")]
    for k, label in keys:
        out.append(f"- {label}: {sum(r.get(k, 0) for r in runs)}")
    out.append("")


def ladder_section(runs, out):
    out.append("## 2. Ladder (highest rung reached, pooled)\n")
    names = []
    tot = {}
    for r in runs:
        for k, v in r.get("rungs", {}).items():
            if k not in names:
                names.append(k)
            tot[k] = tot.get(k, 0) + v
    n = sum(tot.values())
    if not n:
        out.append("No contests ended.\n")
        return
    out.append("| " + " | ".join(names) + " | total |")
    out.append("|" + "---|" * (len(names) + 1))
    out.append("| " + " | ".join(f"{tot[k]} ({pct(tot[k] / n)})" for k in names) + f" | {n} |")
    f = lambda *ks: sum(tot.get(k, 0) for k in ks) / n
    d, dt, fa = f("display"), f("display", "threat"), f("fight", "armed")
    out.append("")
    out.append(f"- display {pct(d)} (gate ≥50%: **{'PASS' if d >= 0.5 else 'FAIL'}**)")
    out.append(f"- display+threat {pct(dt)} (gate ≥70%: **{'PASS' if dt >= 0.7 else 'FAIL'}**)")
    out.append(f"- fight+armed {pct(fa)} (gate ≤15%: **{'PASS' if fa <= 0.15 else 'FAIL'}**; target ≤5%: {'in' if fa <= 0.05 else 'out'})")
    kinds = {}
    for r in runs:
        for k, v in r.get("by_kind", {}).items():
            kinds[k] = kinds.get(k, 0) + v
    out.append(f"- contests started by kind: {', '.join(f'{k} {v}' for k, v in kinds.items())}")
    # (Lead, 23 Dec: report sanctions; if they stay near 0 after the feud fixes, say so, untuned.)
    per = ", ".join(f"s{r['seed']} {r.get('by_kind', {}).get('sanction', 0)}" for r in runs)
    tot = sum(r.get("by_kind", {}).get("sanction", 0) for r in runs)
    out.append(f"- **sanctions** (third parties standing against a striker): {tot} pooled ({per}){' — near zero: nobody steps in' if tot < len(runs) else ''}")
    out.append("- known gap: a feud has no exit (nobody leaves); one party leaving comes with kin1's resettlement after base16")
    out.append("")


def norm_stats(r):
    """Between- and within-village variance of the norm and its links, adults-weighted, homed villages only."""
    vs = [(n, norm, h, g) for v, (n, norm, h, g) in r.get("villages", {}).items() if v != 255 and n > 0]
    if len(vs) < 2:
        return None
    N = sum(v[0] for v in vs)
    res = {"villages": len(vs), "range": (min(v[1] for v in vs), max(v[1] for v in vs))}
    for name, ix in (("norm", 1), ("harm", 2), ("gain", 3)):
        m = sum(v[0] * v[ix] for v in vs) / N
        between = sum(v[0] * (v[ix] - m) ** 2 for v in vs) / N
        # Within: individual values aren't printed. Guess 1 treats each link (0..1000, most start at 0
        # and grow) as exponential, sd = mean; guess 2 is the Bhatia-Davis bound m(1000-m), the most
        # a 0..1000 value with that mean can vary. For the norm (harm - gain) the parts' variances add.
        def w_exp(v):
            return v[2] ** 2 + v[3] ** 2 if ix == 1 else v[ix] ** 2
        def w_bd(v):
            bd = lambda x: max(0, x) * (1000 - max(0, x))
            return (math.sqrt(bd(v[2])) + math.sqrt(bd(v[3]))) ** 2 if ix == 1 else bd(v[ix])
        we = sum(v[0] * w_exp(v) for v in vs) / N
        wb = sum(v[0] * w_bd(v) for v in vs) / N
        res[name] = (between, we, wb)
    return res


def norms_section(arms, out):
    out.append("## 3. Norms (living adults per village; village 255 = homeless, left out)\n")
    out.append("Individual norm values aren't in aggr_report's output, so the within-village variance is approximated from "
               "each village's mean harm/gain link weight (0..1000): **exp** assumes each link is exponential across adults (var = mean²); "
               "**bound** is the Bhatia–Davis maximum m(1000−m) (norm: parts' sds added), so its between-share is a floor. "
               "Between = adults-weighted variance of the village means.\n")
    for arm, runs in arms:
        out.append(f"**{arm}**\n")
        out.append("| seed | villages | norm means range | between-share norm (exp / bound) | harm (exp / bound) | gain (exp / bound) | ≥½ on a link (exp) |")
        out.append("|---|---|---|---|---|---|---|")
        for r in runs:
            s = norm_stats(r)
            if not s:
                out.append(f"| {r['seed']} | <2 | – | – | – | – | – |")
                continue
            sh = lambda k: tuple(s[k][0] / (s[k][0] + w) if s[k][0] + w > 0 else float("nan") for w in s[k][1:])
            f = lambda k: f"{pct(sh(k)[0])} / {pct(sh(k)[1])}"
            passes = any(sh(k)[0] >= 0.5 for k in ("harm", "gain"))
            out.append(f"| {r['seed']} | {s['villages']} | {s['range'][0]}..{s['range'][1]} (spread {s['range'][1] - s['range'][0]}) | {f('norm')} | {f('harm')} | {f('gain')} | {'yes' if passes else 'no'} |")
        out.append("")
    if len(arms) > 1:
        out.append("Mean spread of village norm means by arm: " + "; ".join(
            f"{arm} {mean_se([(s['range'][1] - s['range'][0]) for s in map(norm_stats, runs) if s])[0]:.1f}" for arm, runs in arms) + "\n")


def vital_section(aggr, base, label, out):
    out.append(f"## 4. Vital rates, aggr vs {label} (paired by seed)\n")
    by = {r["seed"]: r for r in base}
    pairs, missing = [], []
    for r in aggr:
        b = by.get(r["seed"])
        (pairs.append((r, b)) if b else missing.append(r["seed"]))
    if missing:
        out.append(f"No {label} run for seed(s) {missing}: not paired.\n")
    if not pairs:
        out.append("No pairs.\n")
        return
    out.append("Births per person-year (months.csv has no ages, so adult-years can't be derived); births from status.json "
               "(its day may run a little past the checkpoint). Non-violent deaths = all deaths in the checkpoint's death log "
               "less killings outright and fight wounds gone bad, per person-year up to the checkpoint. Population at the "
               "last months.csv day both runs reached.\n")
    out.append("| seed | days (aggr/base) | non-violent deaths/py | births/py | pop at common day |")
    out.append("|---|---|---|---|---|")
    ch = {"nv": [], "births": [], "pop": []}
    def rel(a, b):
        return (a - b) / b if b else float("nan")
    for a, b in pairs:
        nv = lambda r: (r.get("all_deaths", 0) - r["violent"]) / r["py"] if r["py"] else float("nan")
        br = lambda r: (r["births"] / r["py"]) if r["py"] and r["births"] is not None else float("nan")
        common = min(a["rows"][-1][0] if a["rows"] else 0, b["rows"][-1][0] if b["rows"] else 0, max(a["day"], b["day"]))
        pa, pb = alive_at(a["rows"], common), alive_at(b["rows"], common)
        x = (rel(nv(a), nv(b)), rel(br(a), br(b)), rel(pa or 0, pb or 0))
        for k, v in zip(ch, x):
            ch[k].append(v)
        out.append(f"| {a['seed']} | {a['day']}/{b['day']} | {nv(a):.4f} vs {nv(b):.4f} ({pct(x[0])}) | {br(a):.4f} vs {br(b):.4f} ({pct(x[1])}) | day {common}: {pa} vs {pb} ({pct(x[2])}) |")
    out.append("")
    for k, name in (("nv", "non-violent deaths/py"), ("births", "births/py"), ("pop", "population")):
        m, se, n = mean_se(ch[k])
        held = sum(1 for a, b in pairs if a["capped"] or b["capped"])
        verdict = 'PASS' if abs(m) <= 0.10 else 'FAIL'
        if held:
            verdict += f" — not shown: {held} of {len(pairs)} pairs reached the cap; see 4c"
        out.append(f"- {name}: mean change {pct(m)} ± {pct(se)} SE (n={n}); within ±10%: **{verdict}**")
    out.append("")


def capped_vital_section(aggr, base, label, out):
    out.append(f"## 4c. Vital rates, aggr vs {label}, each pair stopped at the earlier of its two first days at the cap\n")
    by = {r["seed"]: r for r in base}
    rows, ch = [], {"nv": [], "births": [], "pop": []}
    def rel(a, b):
        return (a - b) / b if b else float("nan")
    out.append("| seed | stopped at day | non-violent deaths/py | births/py | pop |")
    out.append("|---|---|---|---|---|")
    for a in aggr:
        b = by.get(a["seed"])
        if not b:
            continue
        cut = min(a["cap_day"], b["cap_day"])
        ca, cb = cum_at(a, cut), cum_at(b, cut)
        if not ca or not cb or ca[0] != cb[0]:
            out.append(f"| {a['seed']} | {cut} | not shown (no running totals for both) | | |")
            continue
        d = ca[0]
        pya, _ = person_years(a["rows"], d)
        pyb, _ = person_years(b["rows"], d)
        nva, nvb = (ca[2] - ca[3]) / pya, (cb[2] - cb[3]) / pyb
        bra, brb = ca[4] / pya, cb[4] / pyb
        pa, pb = alive_at(a["rows"], d), alive_at(b["rows"], d)
        x = (rel(nva, nvb), rel(bra, brb), rel(pa or 0, pb or 0))
        for k, v in zip(ch, x):
            ch[k].append(v)
        out.append(f"| {a['seed']} | {d} | {nva:.4f} vs {nvb:.4f} ({pct(x[0])}) | {bra:.4f} vs {brb:.4f} ({pct(x[1])}) | {pa} vs {pb} ({pct(x[2])}) |")
    out.append("")
    for k, name in (("nv", "non-violent deaths/py"), ("births", "births/py"), ("pop", "population")):
        m, se, n = mean_se(ch[k])
        out.append(f"- {name}: mean change {pct(m)} ± {pct(se)} SE (n={n}); within ±10%: **{'PASS' if n and abs(m) <= 0.10 else 'not shown' if not n else 'FAIL'}**")
    out.append("")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--aggr", nargs="+", required=True, help="T3-aggr run dirs")
    ap.add_argument("--base", nargs="*", default=[], help="T3-base13 run dirs (paired by seed)")
    ap.add_argument("--null", nargs="*", default=[], help="T3-aggrnull run dirs (paired by seed)")
    ap.add_argument("--norm0", nargs="*", default=[], help="T3-aggrnorm0 run dirs (norms compared)")
    ap.add_argument("--report-bin", required=True, help="path to the aggr_report example binary")
    a = ap.parse_args()
    load = lambda ds: [load_run(d, a.report_bin) for d in ds]
    aggr, base, null, norm0 = load(a.aggr), load(a.base), load(a.null), load(a.norm0)
    out = ["# WO23 gates\n"]
    for arm, runs in (("aggr", aggr), ("base", base), ("null", null), ("norm0", norm0)):
        for r in runs:
            extra = "; ".join(r["notes"])
            mode = r.get("mode", "?")
            warn = f" **(mode {mode}, expected {arm})**" if arm in ("aggr", "null", "norm0") and mode != "?" and \
                mode != {"aggr": "aggr", "null": "aggrnull", "norm0": "aggrnorm0"}[arm] else ""
            out.append(f"- {arm} seed {r['seed']}: `{r['dir']}` {day_note(r)}, checkpoint `{os.path.basename(r['ck'] or '-')}`{warn}{'; ' + extra if extra else ''}")
    out.append("")
    cap_section([("aggr", aggr), ("base", base), ("null", null), ("norm0", norm0)], out)
    violent_section(aggr, out)
    if any(r["capped"] for r in aggr):
        capped_violent_section(aggr, out)
    harm_section(aggr, out)
    ladder_section(aggr, out)
    norms_section([("aggr", aggr)] + ([("norm0", norm0)] if norm0 else []), out)
    if base:
        vital_section(aggr, base, "base", out)
        if any(r["capped"] for r in aggr + base):
            capped_vital_section(aggr, base, "base", out)
    if null:
        vital_section(aggr, null, "null", out)
        if any(r["capped"] for r in aggr + null):
            capped_vital_section(aggr, null, "null", out)
    if not base and not null:
        out.append("## 4. Vital rates\n\nNo --base or --null runs given: not compared.\n")
    print("\n".join(out))


if __name__ == "__main__":
    main()
