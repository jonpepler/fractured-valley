#!/usr/bin/env python3
"""Work order 14: fit the statistical cloud scheme's width b(z/z_i) once,
from the 102.4 m reference's sub-cell variance of s in the cumulus hour
before rain (`shower --dump-s DIR` writes s at 11:00, 11:05 … 11:30).

    python3 -I scripts/fit_sgs.py DIR [--out fit.md]

Each dump holds every 102.4 m cell's s = (q_v − q_s) + γ q_c (ppb), q_s
(ppb), γ (‰) and θ_v (mK) (`water::wx14::dump_s`). For each 409.6 m cell
(4 × 4 columns × 4 of the reference's levels) it takes:

- sigma_h: the spread of s across the cell's 16 columns, level by level,
  averaged over its 4 levels as variances (the brief's measure);
- sigma_full: the spread over all 64 sub-cells (adds the spread within
  the cell's depth);

each over the cell's mean q_s. z_i per 409.6 m column is the scheme's own
rule (`moist3d::SgsCloud`) on the block-mean θ_v profile: the base of the
lowest level whose θ_v exceeds the lowest air level's by 500 mK. The
height used is the 409.6 m cell's middle above the column's ground.

Per bin of z/z_i (0.1 wide, to 3.0), the width is the rms of sigma/q_s
over every cell and dump, as ‰. Half-widths: uniform b = √3 σ,
triangular b = √6 σ. Prints the table and the `--cloud-pdf` lists.
Floating point is fine here: the fit runs once, and its integer table
is what the model uses.
"""
import sys, glob, os
import numpy as np

DZ409 = [min(round(120_000.0 * 1.1 ** k), 800_000) for k in range(24)]  # mm, air3d::stretched_levels
F = 4
DTHV = 500
NBIN, BIN = 30, 0.1
MIN_CELLS = 100


def load(path):
    with open(path, 'rb') as f:
        head = f.readline().split()
        nx, ny, nz, t = int(head[1]), int(head[2]), int(head[3]), int(head[4])
        a = np.frombuffer(f.read(), dtype='<i4').reshape(ny, nx, nz, 4)
    return t, a


def fit(paths):
    acc = {k: [np.zeros(NBIN), np.zeros(NBIN), np.zeros(NBIN)] for k in ('h', 'full')}
    zis = []
    for p in paths:
        t, a = load(p)
        ny, nx, nz, _ = a.shape
        solid = a[..., 0] == np.iinfo(np.int32).min
        s = a[..., 0].astype(np.float64); qs = a[..., 1].astype(np.float64); thv = a[..., 3].astype(np.float64)
        s[solid] = np.nan; qs[solid] = np.nan; thv[solid] = np.nan
        NX, NY, NZ = nx // F, ny // F, nz // F
        # (NY, F, NX, F, NZ, F): block j, column-in-block, block i, column-in-block, coarse level, sub-level
        r = lambda v: v.reshape(NY, F, NX, F, NZ, F)
        S, Q, T = r(s), r(qs), r(thv)
        fluid = ~np.isnan(S)
        nfl = fluid.sum(axis=(1, 3, 5))  # per block and coarse level
        with np.errstate(all='ignore'):
            qm = np.nanmean(Q, axis=(1, 3, 5))
            tm = np.nanmean(T, axis=(1, 3, 5))
            var_full = np.nanvar(S, axis=(1, 3, 5))
            var_lev = np.nanvar(S, axis=(1, 3))  # (NY, NX, NZ, F): across the 16 columns per sub-level
            ncol = fluid.sum(axis=(1, 3))
            var_lev[ncol < 8] = np.nan
            var_h = np.nanmean(var_lev, axis=3)
        air = nfl >= 32  # the 409.6 m cell is mostly air
        zbase = np.concatenate([[0], np.cumsum(DZ409)])[:-1]
        zmid = zbase + np.array(DZ409) / 2
        for j in range(NY):
            for i in range(NX):
                ks = np.nonzero(air[j, i])[0]
                if len(ks) == 0:
                    continue
                k0 = ks[0]
                zb = zbase[k0]
                zi = None
                for k in ks[1:]:
                    if tm[j, i, k] > tm[j, i, k0] + DTHV:
                        zi = zbase[k] - zb
                        break
                if zi is None:
                    zi = sum(DZ409) - zb
                zis.append(zi)
                for k in ks:
                    if not (qm[j, i, k] > 0):
                        continue
                    b = int((zmid[k] - zb) / zi / BIN)
                    if b >= NBIN:
                        continue
                    for key, v in (('h', var_h[j, i, k]), ('full', var_full[j, i, k])):
                        if np.isnan(v):
                            continue
                        acc[key][0][b] += v / qm[j, i, k] ** 2
                        acc[key][1][b] += 1
                        acc[key][2][b] = max(acc[key][2][b], np.sqrt(v) / qm[j, i, k])
    return acc, np.array(zis)


def main():
    d = sys.argv[1]
    out = sys.argv[sys.argv.index('--out') + 1] if '--out' in sys.argv else None
    paths = sorted(p for p in glob.glob(os.path.join(d, 's_*.bin')) if 660 <= int(os.path.basename(p)[2:-4]) <= 690)
    acc, zis = fit(paths)
    lines = [f"fit_sgs: {len(paths)} dumps ({', '.join(os.path.basename(p) for p in paths)}); z_i per 409.6 m column: median {np.median(zis)/1e6:.2f} km, p10 {np.percentile(zis,10)/1e6:.2f}, p90 {np.percentile(zis,90)/1e6:.2f}", "",
             "| z/z_i | cells | σ_h/q_s ‰ | σ_full/q_s ‰ | max σ_h/q_s ‰ | uniform b_h ‰ | triangular b_h ‰ |", "|---|---|---|---|---|---|---|"]
    # Bins with fewer than MIN_CELLS cells are dropped and filled by linear
    # interpolation between their neighbours (z/z_i takes few values: the
    # 409.6 m levels quantise both z and z_i); beyond the last kept bin, 0.
    tabs = {}
    for key in ('h', 'full'):
        ssum, cnt, _ = acc[key]
        keep = cnt >= MIN_CELLS
        sig = np.where(keep, np.sqrt(ssum / np.maximum(cnt, 1)), np.nan) * 1000
        x = np.arange(NBIN)
        last = x[keep].max()
        sig = np.where(x <= last, np.interp(x, x[keep], sig[keep]), 0.0)
        tabs[key] = sig
    for b in range(NBIN):
        n = int(acc['h'][1][b])
        sh, sf = tabs['h'][b], tabs['full'][b]
        lines.append(f"| {b*BIN:.1f}–{(b+1)*BIN:.1f} | {n}{'' if n >= MIN_CELLS else ' (filled)'} | {sh:.1f} | {sf:.1f} | {acc['h'][2][b]*1000:.0f} | {np.sqrt(3)*sh:.0f} | {np.sqrt(6)*sh:.0f} |")
    for key in ('h', 'full'):
        u = ','.join(str(int(round(np.sqrt(3) * v))) for v in tabs[key])
        t = ','.join(str(int(round(np.sqrt(6) * v))) for v in tabs[key])
        lines += ["", f"--cloud-pdf (uniform, σ_{key}): {u}", f"--cloud-pdf --cloud-tri (triangular, σ_{key}): {t}"]
    txt = '\n'.join(lines)
    print(txt)
    if out:
        open(out, 'w').write(txt + '\n')


if __name__ == '__main__':
    main()
