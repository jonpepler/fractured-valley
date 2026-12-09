#!/usr/bin/env python3
"""Work order 14: how narrow are the reference's first clouds?

    python3 -I scripts/cloud_sizes.py DIR [--out sizes.md]

Reads the 102.4 m reference's s dumps (`shower --dump-s DIR`, 11:00 to
11:30; format in `water::wx14::dump_s`). A cell is cloudy when s > 0; its
cloud water is q_c = s / γ (γ in ‰). Two measures:

1. Cloud size, level by level: cloudy cells joined edge to edge (the
   domain wraps) form one cloud; its width is the diameter of the circle
   of the same area. Cloud water and cloudy area are summed by width.
2. What a 409.6 m grid would see: s averaged over each 4 × 4 × 4 block of
   reference cells (the same mean-state the 409.6 m model carries, as the
   fit uses). The block's grid-scale cloud water max(s̄, 0)/γ̄, summed,
   against the reference's own total. The rest exists only below the
   409.6 m scale.

Floating point is fine: this is a diagnostic.
"""
import sys, glob, os
import numpy as np

DX_KM = 0.1024


def load(p):
    with open(p, 'rb') as f:
        head = f.readline().split()
        nx, ny, nz = int(head[1]), int(head[2]), int(head[3])
        a = np.frombuffer(f.read(), dtype='<i4').reshape(ny, nx, nz, 4)
    return a


def label2d(m):
    ny, nx = m.shape
    lab = -np.ones(m.shape, dtype=np.int64)
    comps = []
    for j0, i0 in zip(*np.nonzero(m)):
        if lab[j0, i0] >= 0:
            continue
        k = len(comps)
        stack = [(j0, i0)]
        lab[j0, i0] = k
        cells = []
        while stack:
            j, i = stack.pop()
            cells.append((j, i))
            for dj, di in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                jj, ii = (j + dj) % ny, (i + di) % nx
                if m[jj, ii] and lab[jj, ii] < 0:
                    lab[jj, ii] = k
                    stack.append((jj, ii))
        comps.append(cells)
    return comps


def main():
    d = sys.argv[1]
    out = sys.argv[sys.argv.index('--out') + 1] if '--out' in sys.argv else None
    files = sorted(glob.glob(os.path.join(d, 's_*.bin')))
    edges = [0.0, 0.41, 0.82, 1.64, 1e9]
    names = ['< 0.41 km (one 409.6 m cell)', '0.41–0.82 km', '0.82–1.64 km', '> 1.64 km']
    lines = []
    tot_w = np.zeros(4)
    tot_res = 0.0
    deficit, spread, cfrac, skew, spread64 = [], [], [], [], []
    tot_a = np.zeros(4)
    for p in files:
        a = load(p)
        ny, nx, nz, _ = a.shape
        solid = a[..., 0] == np.iinfo(np.int32).min
        s = a[..., 0].astype(np.float64)
        g = a[..., 2].astype(np.float64)
        qc = np.where(~solid & (s > 0), s * 1000.0 / np.where(g > 0, g, 1), 0.0)
        w = np.zeros(4)
        ar = np.zeros(4)
        for k in range(nz):
            m = qc[:, :, k] > 0
            if not m.any():
                continue
            for cells in label2d(m):
                jj, ii = zip(*cells)
                dia = 2 * np.sqrt(len(cells) * DX_KM ** 2 / np.pi)
                b = np.searchsorted(edges, dia, side='right') - 1
                w[b] += qc[jj, ii, k].sum()
                ar[b] += len(cells)
        # what a 409.6 m grid sees: 4x4x4 block means of s and gamma over air cells
        F = 4
        NY, NX, NZ = ny // F, nx // F, nz // F
        air = ~solid
        sb = np.where(air, s, 0.0)[:NY*F, :NX*F, :NZ*F].reshape(NY, F, NX, F, NZ, F).sum(axis=(1, 3, 5))
        gb = np.where(air, g, 0.0)[:NY*F, :NX*F, :NZ*F].reshape(NY, F, NX, F, NZ, F).sum(axis=(1, 3, 5))
        nb = air[:NY*F, :NX*F, :NZ*F].reshape(NY, F, NX, F, NZ, F).sum(axis=(1, 3, 5))
        with np.errstate(invalid='ignore', divide='ignore'):
            smean = np.where(nb > 0, sb / np.maximum(nb, 1), 0.0)
            gmean = np.where(nb > 0, gb / np.maximum(nb, 1), 1.0)
            qcb = np.where(smean > 0, smean * 1000.0 / gmean, 0.0) * nb
        resolved = qcb.sum()
        # blocks holding reference cloud: mean saturation deficit -s̄/q̄_s and
        # the 16-column spread of s per level (rms over the block's levels), ‰
        qsb = np.where(air, a[..., 1].astype(np.float64), 0.0)[:NY*F, :NX*F, :NZ*F].reshape(NY, F, NX, F, NZ, F).sum(axis=(1, 3, 5)) / np.maximum(nb, 1)
        cl = (qc[:NY*F, :NX*F, :NZ*F] > 0).reshape(NY, F, NX, F, NZ, F).any(axis=(1, 3, 5)) & (nb == F ** 3)
        sv = s[:NY*F, :NX*F, :NZ*F].reshape(NY, F, NX, F, NZ, F)
        sd = np.sqrt(sv.var(axis=(1, 3)).mean(axis=-1))
        cf = (qc[:NY*F, :NX*F, :NZ*F] > 0).reshape(NY, F, NX, F, NZ, F).mean(axis=(1, 3, 5))
        if cl.any():
            deficit.extend((-smean[cl] / qsb[cl] * 1000).tolist())
            spread.extend((sd[cl] / qsb[cl] * 1000).tolist())
            cfrac.extend(cf[cl].tolist())
            # skewness of s over each cloudy block's 64 cells, and their spread (‰ of q_s)
            flat = s[:NY*F, :NX*F, :NZ*F].reshape(NY, F, NX, F, NZ, F).transpose(0, 2, 4, 1, 3, 5).reshape(NY, NX, NZ, F ** 3)[cl]
            mu = flat.mean(axis=1, keepdims=True)
            sdv = flat.std(axis=1)
            ok = sdv > 0
            skew.extend((((flat - mu) ** 3).mean(axis=1)[ok] / sdv[ok] ** 3).tolist())
            spread64.extend((sdv / qsb[cl] * 1000).tolist())
        total = qc.sum()
        t = os.path.basename(p)[2:-4]
        hh, mm = divmod(int(t), 60)
        share = lambda x: f"{100 * x / total:.0f} %" if total > 0 else '—'
        lines.append(f"| {hh}:{mm:02d} | {int((qc > 0).sum())} | "
                     + ' | '.join(share(x) for x in w) + f" | {share(resolved)} |")
        tot_w += w
        tot_a += ar
        tot_res += resolved
    res = []
    res.append(f"cloud_sizes: {len(files)} dumps from {d}; cloud = s > 0 at 102.4 m; width = equal-area diameter per level\n")
    res.append("Share of the reference's cloud water by cloud width, and the share a 409.6 m grid would hold as grid-scale cloud (block-mean s > 0):\n")
    res.append("| time | cloudy cells | " + ' | '.join(names) + " | seen at 409.6 m |")
    res.append("|---" * (len(names) + 3) + "|")
    res += lines
    T = tot_w.sum()
    if T > 0:
        res.append("\nAll dumps: cloud water by width " + ', '.join(f"{n}: {100 * x / T:.0f} %" for n, x in zip(names, tot_w)))
        res.append(f"All dumps: a 409.6 m grid would hold {100 * tot_res / T:.0f} % of the cloud water as grid-scale cloud")
        res.append("All dumps: cloudy area by width " + ', '.join(f"{n}: {100 * x / tot_a.sum():.0f} %" for n, x in zip(names, tot_a)))
    if deficit:
        q = lambda v, p: np.percentile(v, p)
        res.append(f"\n409.6 m blocks holding reference cloud ({len(deficit)} block-dumps): mean deficit -s̄/q_s p10/median/p90 "
                   f"{q(deficit, 10):.0f}/{q(deficit, 50):.0f}/{q(deficit, 90):.0f} ‰; spread σ_h/q_s {q(spread, 10):.0f}/{q(spread, 50):.0f}/{q(spread, 90):.0f} ‰; "
                   f"deficit/σ_h median {np.median(np.array(deficit) / np.maximum(spread, 1e-9)):.1f}; σ over 64 cells {q(spread64, 10):.0f}/{q(spread64, 50):.0f}/{q(spread64, 90):.0f} ‰; skewness of s {q(skew, 10):.2f}/{q(skew, 50):.2f}/{q(skew, 90):.2f}; cloudy share of the block {100 * q(cfrac, 10):.1f}/{100 * q(cfrac, 50):.1f}/{100 * q(cfrac, 90):.1f} %")
    txt = '\n'.join(res) + '\n'
    print(txt)
    if out:
        open(out, 'w').write(txt)


if __name__ == '__main__':
    main()
