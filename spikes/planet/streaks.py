"""Are the rain streaks grid-scale waves? (WO18 item 4)

python3 streaks.py [--max-short F] RUN_DIR [RUN_DIR ...]

With --max-short (the WO18 gate uses 0.05), it's a check: it exits 1 if any
run has more than that share of rain variance at 3 cells or less.

For each run (frames.bin + fixed.json from `run`), takes the daily rain maps
and reports, from their 2-D power spectra:
- short: the share of rain variance at wavelengths of 3 cells or less;
- diag: within that short band, the share lying within 11.25° of the grid
  diagonals, against the share of the band's wavenumbers there (what white
  noise would give);
- the median wavelength of rain variance, in cells and in km.
A streak that is a property of the grid keeps its size in cells when the cell
shrinks; a real front keeps its size in km.
"""
import json, sys
import numpy as np

def frames(run):
    fx = json.load(open(f"{run}/fixed.json"))
    n = fx["n"]
    a = np.fromfile(f"{run}/frames.bin", dtype="<f4")
    return n, fx.get("dx_km", 104.8576), a.reshape(-1, n, n, 6)

def spectrum_stats(rain, dx_km):
    n = rain.shape[-1]
    k = np.fft.fftfreq(n) * n  # cycles per domain
    kx, ky = np.meshgrid(k, k)
    kk = np.hypot(kx, ky)
    p = np.zeros((n, n))
    for r in rain:
        r = r - r.mean()
        p += np.abs(np.fft.fft2(r)) ** 2
    p[0, 0] = 0
    tot = max(p.sum(), 1e-30)
    wl = np.where(kk > 0, n / np.maximum(kk, 1e-9), np.inf)  # wavelength, cells
    short = wl <= 3
    ang = np.degrees(np.arctan2(np.abs(ky), np.abs(kx)))
    diag = short & (np.abs(ang - 45) <= 11.25)
    order = np.argsort(wl.ravel())[::-1]
    c = np.cumsum(p.ravel()[order]) / tot
    med = wl.ravel()[order][np.searchsorted(c, 0.5)]
    return p[short].sum() / tot, p[diag].sum() / max(p[short].sum(), 1e-30), diag.sum() / short.sum(), med, med * dx_km

if __name__ == "__main__":
    args = sys.argv[1:]
    bound = None
    if args and args[0] == "--max-short":
        bound, args = float(args[1]), args[2:]
    failed = False
    for run in args:
        n, dx, f = frames(run)
        sh, dg, ref, med, km = spectrum_stats(f[..., 4], dx)
        print(f"{run}: {n}x{n} cells of {dx:.1f} km, {len(f)} days: short (<=3 cells) {sh:.3f}, "
              f"diagonal share of short {dg:.2f} (white noise {ref:.2f}), median wavelength {med:.1f} cells = {km:.0f} km")
        if bound is not None and sh > bound:
            print(f"FAIL: short-wave rain share {sh:.3f} > {bound}")
            failed = True
    sys.exit(1 if failed else 0)
