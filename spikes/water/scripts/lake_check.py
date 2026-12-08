#!/usr/bin/env python3
"""WO14: compare the painted water with the generator's water at rest on
the 16 km shower domain (102.4 m samples), from `shower`'s lattice cache
(FV_LATTICE_CACHE): wet columns, depth, and whether the painted lake's
basin is a closed hollow (priority-flood fill depth, outlets at the edge).

    python3 -I scripts/lake_check.py PAINTED.bin REST.bin OUT.png [OUT.md]
"""
import sys, heapq
import numpy as np

def load(p):
    v = np.fromfile(p, dtype='<i8')
    m = v.size // 2
    n = int(round(np.sqrt(m)))
    return v[:m].reshape(n, n), v[m:].reshape(n, n)

def fill(z):
    """Priority-flood (Barnes et al. 2014): fill to spill, outlets at the edge."""
    n = z.shape[0]
    f = z.astype(np.float64).copy()
    seen = np.zeros_like(z, dtype=bool)
    h = []
    for j in range(n):
        for i in range(n):
            if i in (0, n - 1) or j in (0, n - 1):
                heapq.heappush(h, (f[j, i], j, i)); seen[j, i] = True
    while h:
        v, j, i = heapq.heappop(h)
        for dj, di in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            a, b = j + dj, i + di
            if 0 <= a < n and 0 <= b < n and not seen[a, b]:
                seen[a, b] = True
                f[a, b] = max(f[a, b], v)
                heapq.heappush(h, (f[a, b], a, b))
    return f

gp, wp = load(sys.argv[1]); gr, wr = load(sys.argv[2])
assert (gp == gr).all(), "same ground"
n = gp.shape[0]
dep = fill(gp) - gp  # µm: depth of closed hollows on the 102.4 m samples
out = []
for name, w in (("painted", wp), ("at rest", wr)):
    wet = w > 0
    out.append(f"- {name}: {wet.sum()} of {n*n} columns wet ({100*wet.mean():.1f} %), {w[wet].mean()/1e6 if wet.any() else 0:.2f} m mean depth, max {w.max()/1e6:.2f} m, volume {w.sum()*102.4*102.4/1e6/1e6:.2f} hm³")
lake = (wp > 0) & ~(wr > 0)
out.append(f"- wet painted but dry at rest: {lake.sum()} columns; ground there {gp[lake].min()/1e6:.1f}..{gp[lake].max()/1e6:.1f} m (painted level 11.8 m)")
out.append(f"- closed hollows on the 102.4 m ground (fill to spill, outlets at the domain edge): {(dep>0).sum()} columns, max depth {dep.max()/1e6:.2f} m; of the painted-only wet columns {((dep>0)&lake).sum()} lie in one")
cols = np.nonzero((wr > 0).any(axis=0))[0]
out.append(f"- at-rest wet columns lie in x = {cols.min()*0.1024:.1f}..{(cols.max()+1)*0.1024:.1f} km" if cols.size else "- no wet columns at rest")
txt = "\n".join(out); print(txt)
if len(sys.argv) > 4: open(sys.argv[4], "w").write(txt + "\n")
import zlib, struct
def png(path, rgb):
    h, w, _ = rgb.shape
    raw = b"".join(b"\x00" + rgb[r].astype(np.uint8).tobytes() for r in range(h))
    ch = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
    open(path, "wb").write(b"\x89PNG\r\n\x1a\n" + ch(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + ch(b"IDAT", zlib.compress(raw, 9)) + ch(b"IEND", b""))
k = 4  # pixels per column
g = (gp - gp.min()) / max(1, gp.max() - gp.min())
def panel(w):
    img = np.stack([80 + 120 * g, 110 + 90 * g, 60 + 70 * g], -1)
    d = np.clip(w / 3e6, 0, 1)[..., None]
    img = np.where((w > 0)[..., None], np.array([60, 120, 230]) * (1 - 0.5 * d) + np.array([10, 30, 110]) * 0.5 * d, img)
    return np.kron(img[::-1], np.ones((k, k, 1)))
gap = np.full((n * k, 12, 3), 255.0)
png(sys.argv[3], np.concatenate([panel(wp), gap, panel(wr)], axis=1))
print("left: painted, right: at rest; north up; ground shaded green (low dark), water blue (darker deeper, 3 m+)")
