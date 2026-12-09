#!/usr/bin/env python3
"""Work order 14: where does the 409.6 m default lose the reference's cloud?

    python3 -I scripts/compare_gap.py REF_DIR DEF_DIR [--out gap.md]

Both directories hold s dumps (`shower --dump-s DIR --dump-at …`, format in
`water::wx14::dump_s`) at the same minutes. The reference (102.4 m) is
averaged into 4 × 4 × 4 blocks, which are exactly the default's 409.6 m
cells (its levels group by four into the default's stretched levels).
Per coarse level above each column's ground (level 0 = lowest air):

- deficit: median of −s̄/q̄_s over the level's cells, ‰ (s̄ > 0: saturated);
- spread: the standard deviation of that deficit across the level's cells, ‰
  (how far the moistest 409.6 m columns stand out from the level's mean);
- grid cloud: share of cells with s̄ > 0, %;
- cover (reference only): share of its 102.4 m cells with s > 0, %;
- q_c: mean cloud water, mg/kg (s/γ where s > 0; block mean for the
  reference, the grid value for the default).

Floating point is fine: this is a diagnostic.
"""
import sys, glob, os
import numpy as np

DZ409 = [min(round(120_000.0 * 1.1 ** k), 800_000) for k in range(24)]  # mm


def load(p):
    with open(p, 'rb') as f:
        head = f.readline().split()
        nx, ny, nz = int(head[1]), int(head[2]), int(head[3])
        a = np.frombuffer(f.read(), dtype='<i4').reshape(ny, nx, nz, 4)
    return a


def coarse(a, F):
    ny, nx, nz, _ = a.shape
    solid = a[..., 0] == np.iinfo(np.int32).min
    s = np.where(solid, np.nan, a[..., 0].astype(np.float64))
    qs = np.where(solid, np.nan, a[..., 1].astype(np.float64))
    g = np.where(solid, np.nan, a[..., 2].astype(np.float64))
    qc = np.where(s > 0, s * 1000.0 / g, 0.0)
    qc[solid] = np.nan
    cl = np.where(solid, np.nan, (s > 0).astype(np.float64))
    NY, NX, NZ = ny // F, nx // F, nz // F
    r = lambda v: v.reshape(NY, F, NX, F, NZ, F)
    with np.errstate(all='ignore'):
        nfl = r(~solid).sum(axis=(1, 3, 5))
        m = lambda v: np.nanmean(r(v), axis=(1, 3, 5))
        S, Q, G, QC, CL = m(s), m(qs), m(g), m(qc), m(cl)
    air = nfl >= (F ** 3) / 2
    return S, Q, G, QC, CL, air


def profile(a, F, nlev=10):
    S, Q, G, QC, CL, air = coarse(a, F)
    NY, NX, NZ = S.shape
    rows = {k: ([], [], [], []) for k in range(nlev)}
    for j in range(NY):
        for i in range(NX):
            ks = np.nonzero(air[j, i])[0]
            if len(ks) == 0:
                continue
            k0 = ks[0]
            for k in ks:
                d = k - k0
                if d >= nlev:
                    break
                rows[d][0].append(-S[j, i, k] / Q[j, i, k] * 1000)
                rows[d][1].append(S[j, i, k] > 0)
                rows[d][2].append(CL[j, i, k])
                rows[d][3].append(QC[j, i, k])
    zbase = np.concatenate([[0], np.cumsum(DZ409)]) / 1e6
    out = []
    for d in range(nlev):
        v = rows[d]
        if not v[0]:
            continue
        out.append((f"{zbase[d]:.2f}–{zbase[d + 1]:.2f}", np.median(v[0]), np.std(v[0]), 100 * np.mean(v[1]), 100 * np.nanmean(v[2]), 1e-3 * np.nanmean(v[3])))
    return out


def main():
    rd, dd = sys.argv[1], sys.argv[2]
    outp = sys.argv[sys.argv.index('--out') + 1] if '--out' in sys.argv else None
    res = [f"compare_gap: reference {rd} (4×4×4 block means) against default {dd} (own 409.6 m grid); "
           "height above the column's lowest air, km\n"]
    for p in sorted(glob.glob(os.path.join(rd, 's_*.bin'))):
        name = os.path.basename(p)
        q = os.path.join(dd, name)
        if not os.path.exists(q):
            continue
        mins = int(name[2:-4])
        R = profile(load(p), 4)
        D = profile(load(q), 1)
        res.append(f"### {mins // 60}:{mins % 60:02d}\n")
        res.append("| z km | deficit ‰ ref / def | spread ‰ ref / def | grid cloud % ref / def | ref cover % (102.4 m cells) | q_c mg/kg ref / def |")
        res.append("|---|---|---|---|---|---|")
        for r, d in zip(R, D):
            res.append(f"| {r[0]} | {r[1]:.0f} / {d[1]:.0f} | {r[2]:.0f} / {d[2]:.0f} | {r[3]:.1f} / {d[3]:.1f} | {r[4]:.1f} | {r[5]:.2f} / {d[5]:.2f} |")
        res.append("")
    txt = '\n'.join(res) + '\n'
    print(txt)
    if outp:
        open(outp, 'w').write(txt)


if __name__ == '__main__':
    main()
