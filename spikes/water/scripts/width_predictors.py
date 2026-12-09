#!/usr/bin/env python3
"""Work order 14: what predicts the sub-grid spread of s in a 409.6 m cell?

    python3 -I scripts/width_predictors.py DIR [--out p.md]

Reads the 102.4 m reference's s dumps (`water::wx14::dump_s`). For each
409.6 m block (4 × 4 × 4 cells, all air) the target is σ, the spread of s
over its 64 cells, over the block's mean q_s (‰). Two predictors a 409.6 m
model could compute from its own mean state:

1. height only (the fitted scheme's form): the mean σ of all blocks at the
   same coarse level above the ground, in the same dump;
2. the local gradient: Δ·|∇s̄| / q̄_s, where s̄ is the block-mean field, Δ is
   one block (409.6 m across, the block's own depth up), and ∇ is the
   centred difference over the neighbouring blocks (Sommeria & Deardorff
   1977 closed σ_s on the local gradients; here the grid's own).

For each: the share of σ's variance it explains (R², least squares through
a fitted line, all blocks; and in blocks holding cloud only), and for the
gradient predictor the fitted slope, and the closure's own c (a line
through the origin): fitted once on the pre-rain dumps (11:00–11:30), the
later ones only a check. Floating point: a diagnostic.
"""
import sys, glob, os
import numpy as np

DZ409 = np.array([min(round(120_000.0 * 1.1 ** k), 800_000) for k in range(24)]) / 1000.0  # m
F = 4


def load(p):
    with open(p, 'rb') as f:
        head = f.readline().split()
        nx, ny, nz = int(head[1]), int(head[2]), int(head[3])
        a = np.frombuffer(f.read(), dtype='<i4').reshape(ny, nx, nz, 4)
    return a


def r2(x, y):
    if len(x) < 3:
        return float('nan'), float('nan')
    A = np.vstack([x, np.ones_like(x)]).T
    c, res, *_ = np.linalg.lstsq(A, y, rcond=None)
    pred = A @ c
    return 1 - ((y - pred) ** 2).sum() / ((y - y.mean()) ** 2).sum(), c[0]


def main():
    d = sys.argv[1]
    outp = sys.argv[sys.argv.index('--out') + 1] if '--out' in sys.argv else None
    lines = [f"width_predictors: {d}; target σ of s over each 409.6 m block's 64 cells / q̄_s (‰)\n",
             "| time | blocks (cloudy) | median σ ‰ all / cloudy | R² height only, all / cloudy | R² gradient, all / cloudy | slope σ per Δ·|∇s̄| |",
             "|---|---|---|---|---|---|"]
    allx = {k: [] for k in ('h', 'g', 'y', 'c')}
    per_c = []
    for p in sorted(glob.glob(os.path.join(d, 's_*.bin'))):
        a = load(p)
        ny, nx, nz, _ = a.shape
        solid = a[..., 0] == np.iinfo(np.int32).min
        s = a[..., 0].astype(np.float64)
        qs = a[..., 1].astype(np.float64)
        NY, NX, NZ = ny // F, nx // F, nz // F
        r = lambda v: v.reshape(NY, F, NX, F, NZ, F)
        air = ~r(solid).any(axis=(1, 3, 5))
        S = r(s).mean(axis=(1, 3, 5))
        Q = r(qs).mean(axis=(1, 3, 5))
        sig = r(s).transpose(0, 2, 4, 1, 3, 5).reshape(NY, NX, NZ, F ** 3).std(axis=-1)
        cloudy = (r(s) > 0).any(axis=(1, 3, 5))
        # centred gradients of the block means, per block (periodic in x, y)
        gx = (np.roll(S, -1, 1) - np.roll(S, 1, 1)) / 2
        gy = (np.roll(S, -1, 0) - np.roll(S, 1, 0)) / 2
        gz = np.zeros_like(S)
        gz[:, :, 1:-1] = (S[:, :, 2:] - S[:, :, :-2]) / 2
        # every neighbour used must be air
        ok = air.copy()
        for ax, sh in ((0, 1), (0, -1), (1, 1), (1, -1)):
            ok &= np.roll(air, sh, ax)
        ok[:, :, 0] = False
        ok[:, :, -1] = False
        ok[:, :, 1:-1] &= air[:, :, 2:] & air[:, :, :-2]
        g = np.sqrt(gx ** 2 + gy ** 2 + gz ** 2) / Q * 1000
        y = sig / Q * 1000
        # height above the column's lowest air block
        first = np.argmax(air, axis=2)
        lev = np.arange(NZ)[None, None, :] - first[:, :, None]
        h = np.full_like(y, np.nan)
        for L in range(NZ):
            m = ok & (lev == L)
            if m.any():
                h[m] = y[m].mean()
        m = ok & ~np.isnan(h)
        mc = m & cloudy
        rh, _ = r2(h[m], y[m]); rhc, _ = r2(h[mc], y[mc])
        rg, sl = r2(g[m], y[m]); rgc, _ = r2(g[mc], y[mc])
        t = int(os.path.basename(p)[2:-4])
        lines.append(f"| {t // 60}:{t % 60:02d} | {m.sum()} ({mc.sum()}) | {np.median(y[m]):.0f} / {np.median(y[mc]) if mc.any() else float('nan'):.0f} | "
                     f"{rh:.2f} / {rhc:.2f} | {rg:.2f} / {rgc:.2f} | {sl:.2f} |")
        per_c.append((f"{t // 60}:{t % 60:02d}", float((g[m] * y[m]).sum() / (g[m] ** 2).sum())))
        allx['h'].extend(h[m]); allx['g'].extend(g[m]); allx['y'].extend(y[m]); allx['c'].extend(cloudy[m])
    H, G, Y, C = (np.array(allx[k]) for k in ('h', 'g', 'y', 'c'))
    # The closure's c: least squares through the origin, σ = c·Δ·|∇s̄| (all blocks)
    c0 = float((G * Y).sum() / (G * G).sum())
    C = C.astype(bool)
    rh, _ = r2(H, Y); rg, sl = r2(G, Y); rhc, _ = r2(H[C], Y[C]); rgc, slc = r2(G[C], Y[C])
    lines.append(f"\nc through the origin (σ = c·Δ·|∇s̄|, all blocks of these dumps): {c0:.3f}; per dump: " + ', '.join(f"{t}: {v:.3f}" for t, v in per_c))
    lines.append(f"\nAll dumps: R² height only {rh:.2f} (cloudy {rhc:.2f}); R² gradient {rg:.2f} (cloudy {rgc:.2f}); slope {sl:.2f} (cloudy {slc:.2f})")
    txt = '\n'.join(lines) + '\n'
    print(txt)
    if outp:
        open(outp, 'w').write(txt)


if __name__ == '__main__':
    main()
