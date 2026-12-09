#!/usr/bin/env python3
"""Work order 14: does the 409.6 m default see the reference's gradients?

    python3 -I scripts/grad_compare.py REF_DIR DEF_DIR [--out g.md]

The gradient closure's width is σ = c·Δ·|∇s̄|, from the grid's own mean
field. Here Δ·|∇s̄|/q̄_s (‰; centred differences over the neighbours, as
`moist3d::SgsCloud::grad`) on the reference's 409.6 m block means against
the default's own cells, at the same minutes, by coarse level above the
column's ground (as `compare_gap.py`). Also the widths those gradients give
in the cells within one width of saturation: the share of cells where
the fitted c (0.287) would put any cloud, uniform half-width √3·σ.

Floating point: a diagnostic.
"""
import sys, glob, os
import numpy as np

DZ409 = [min(round(120_000.0 * 1.1 ** k), 800_000) for k in range(24)]
C = 0.287


def load(p):
    with open(p, 'rb') as f:
        head = f.readline().split()
        nx, ny, nz = int(head[1]), int(head[2]), int(head[3])
        a = np.frombuffer(f.read(), dtype='<i4').reshape(ny, nx, nz, 4)
    return a


def field(a, F):
    ny, nx, nz, _ = a.shape
    solid = a[..., 0] == np.iinfo(np.int32).min
    NY, NX, NZ = ny // F, nx // F, nz // F
    r = lambda v: v.reshape(NY, F, NX, F, NZ, F)
    air = ~r(solid).any(axis=(1, 3, 5))
    S = r(a[..., 0].astype(np.float64)).mean(axis=(1, 3, 5))
    Q = r(a[..., 1].astype(np.float64)).mean(axis=(1, 3, 5))
    return S, Q, air


def grad(S, air):
    # centred where both neighbours are air, one-sided where one is, 0 where none (edges not wrapped)
    def d(axis):
        n = S.shape[axis]
        lo = np.roll(S, 1, axis); hi = np.roll(S, -1, axis)
        alo = np.roll(air, 1, axis); ahi = np.roll(air, -1, axis)
        idx = np.arange(n)
        shape = [1, 1, 1]; shape[axis] = n
        alo = alo & (idx > 0).reshape(shape)
        ahi = ahi & (idx < n - 1).reshape(shape)
        out = np.where(alo & ahi, (hi - lo) / 2, np.where(alo, S - lo, np.where(ahi, hi - S, 0.0)))
        return out
    return np.sqrt(d(0) ** 2 + d(1) ** 2 + d(2) ** 2)


def by_level(S, Q, air, nlev=10):
    G = grad(S, air) / Q * 1000
    D = -S / Q * 1000
    first = np.argmax(air, axis=2)
    lev = np.arange(S.shape[2])[None, None, :] - first[:, :, None]
    out = []
    for L in range(nlev):
        m = air & (lev == L)
        if not m.any():
            continue
        g = G[m]; dfc = D[m]
        b = np.sqrt(3) * C * g
        reach = (dfc < b).mean() * 100  # cells within one half-width of saturation (or saturated)
        out.append((np.median(g), np.percentile(g, 90), reach))
    return out


def main():
    rd, dd = sys.argv[1], sys.argv[2]
    outp = sys.argv[sys.argv.index('--out') + 1] if '--out' in sys.argv else None
    z = np.concatenate([[0], np.cumsum(DZ409)]) / 1e6
    res = [f"grad_compare: Δ·|∇s̄|/q̄_s (‰), reference 409.6 m block means against the default's own cells; "
           "and the share of cells a width √3·0.287·Δ|∇s̄| reaches saturation in (%)\n"]
    for p in sorted(glob.glob(os.path.join(rd, 's_*.bin'))):
        q = os.path.join(dd, os.path.basename(p))
        if not os.path.exists(q):
            continue
        t = int(os.path.basename(p)[2:-4])
        R = by_level(*field(load(p), 4))
        D = by_level(*field(load(q), 1))
        res.append(f"### {t // 60}:{t % 60:02d}\n")
        res.append("| z km | median ‰ ref / def | p90 ‰ ref / def | cells reached % ref / def |")
        res.append("|---|---|---|---|")
        for k, (r, d) in enumerate(zip(R, D)):
            if z[k] < 0.9 or z[k] > 1.9:
                continue
            res.append(f"| {z[k]:.2f}–{z[k + 1]:.2f} | {r[0]:.0f} / {d[0]:.0f} | {r[1]:.0f} / {d[1]:.0f} | {r[2]:.1f} / {d[2]:.1f} |")
        res.append("")
    txt = '\n'.join(res) + '\n'
    print(txt)
    if outp:
        open(outp, 'w').write(txt)


if __name__ == "__main__" and "--recovery" not in sys.argv:
    main()


def recovery(p):
    """The closure on the reference's own block means: grid-scale cloud
    max(s̄,0)/γ̄, the closure's E[max(s,0)]/γ̄ (uniform, b = √3·c·Δ|∇s̄|),
    against the reference's actual cloud water, all summed below 3 km (mean
    over blocks, ppb of the block)."""
    a = load(p)
    ny, nx, nz, _ = a.shape
    F = 4
    solid = a[..., 0] == np.iinfo(np.int32).min
    s = a[..., 0].astype(np.float64); g = a[..., 2].astype(np.float64)
    qc = np.where(~solid & (s > 0), s * 1000.0 / np.where(g > 0, g, 1), 0.0)
    NY, NX, NZ = ny // F, nx // F, nz // F
    r = lambda v: v.reshape(NY, F, NX, F, NZ, F)
    air = ~r(solid).any(axis=(1, 3, 5))
    S = r(s).mean(axis=(1, 3, 5)); G = r(g).mean(axis=(1, 3, 5)); QC = r(qc).mean(axis=(1, 3, 5))
    b = np.sqrt(3) * C * grad(S, air)
    with np.errstate(all='ignore'):
        mp = np.where(S >= b, S, np.where(S <= -b, 0.0, (S + b) ** 2 / (4 * np.maximum(b, 1e-9))))
    mp = np.where(b <= 0, np.maximum(S, 0), mp)
    zb = np.concatenate([[0], np.cumsum(DZ409)])[:NZ] / 1e6
    first = np.argmax(air, axis=2)
    below3 = air & ((zb[None, None, :] - zb[first][:, :, None]) < 3.0)
    actual = QC[below3].sum()
    grid_only = (np.maximum(S, 0) * 1000 / G)[below3].sum()
    closure = (mp * 1000 / G)[below3].sum()
    return actual, grid_only, closure


if __name__ == '__main__' and '--recovery' in sys.argv:
    for p in sorted(glob.glob(os.path.join(sys.argv[1], 's_*.bin'))):
        a, g0, c = recovery(p)
        t = int(os.path.basename(p)[2:-4])
        if a <= 0: print(f"{t // 60}:{t % 60:02d} no reference cloud below 3 km"); continue
        print(f"{t // 60}:{t % 60:02d} reference cloud below 3 km: grid-scale {100 * g0 / a:.0f} %, with the closure {100 * c / a:.0f} % of the actual")
