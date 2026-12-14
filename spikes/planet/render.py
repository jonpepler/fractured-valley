"""Renders for the planet spike (WO17, WO18): a year-long map video and a
zonal-mean chart beside Earth's. Reads the output of
`cargo run --release --bin run -- 1095 <dir>` and writes into <out>.

    python3 render.py <run dir> <out dir> [first frame's day, default 730] [suffix]
"""
import json, os, subprocess, sys
import numpy as np
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.colors import LinearSegmentedColormap

run, out = sys.argv[1], sys.argv[2]
start = int(sys.argv[3]) if len(sys.argv) > 3 else 730  # the run's FRAMES_FROM
os.makedirs(out, exist_ok=True)
fx = json.load(open(f"{run}/fixed.json"))
n = fx["n"]
dx_km = fx.get("dx_km", 104.8576)
parts = round(n * dx_km / 104.8576)  # partitions per side
land = np.array(fx["land"]).reshape(n, n)
fr = np.fromfile(f"{run}/frames.bin", dtype="<f4").reshape(-1, n, n, 6)
days = fr.shape[0]
suffix = sys.argv[4] if len(sys.argv) > 4 else ("" if (n, round(dx_km)) == (64, 105) else f"-{n}x{dx_km:.0f}km")
MONTH = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
MSTART = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334]

# ── the year video: 1.5 × 1.5 tiles of the wrapping map ────────────────────
T = int(n * 1.5)
def tile(a):
    return np.tile(a, (2, 2))[:T, :T]
# the equator and poles lie on row edges: y = −½, n/4 − ½, n/2 − ½, 3n/4 − ½
LAT_TICKS = [(k * n / 4 - 0.5, ["Eq", "90°N", "Eq", "90°S"][k % 4]) for k in range(7)]
rain_cmap = LinearSegmentedColormap.from_list("rain", ["#f7f4ea", "#9ecae1", "#3182bd", "#08306b", "#3f007d"])
ICE = LinearSegmentedColormap.from_list("ice", ["#ffffff", "#ffffff"])
ICE_EDGE = "#0b3d91"  # the sea-ice edge, dark blue, so ice reads apart from near-0 °C colours
fig, axes = plt.subplots(1, 2, figsize=(13, 6.6), dpi=100)
fig.subplots_adjust(left=0.05, right=0.97, top=0.88, bottom=0.08, wspace=0.18)
landt = tile(land.astype(float))
step = max(4, n // 16)
yy, xx = np.mgrid[0:T:step, 0:T:step]
frames_dir = f"{out}/_frames"
os.makedirs(frames_dir, exist_ok=True)
for d in range(days):  # (no frames: a zonal-only run)
    ts, ta, u, v, rain, u2 = (fr[d, :, :, k] for k in range(6))
    for ax in axes:
        ax.clear()
    a0, a1 = axes
    im0 = a0.imshow(tile(ts) - 273.15, origin="lower", cmap="RdYlBu_r", vmin=-40, vmax=35, interpolation="bilinear")
    a0.contour(landt, levels=[0.5], colors="k", linewidths=0.7, origin="lower")
    ice = (landt < 0.5) & (tile(ts) < 271.2)  # sea ice: sea below −1.8 °C
    a0.imshow(np.where(ice, 1.0, np.nan), origin="lower", cmap=ICE, vmin=0, vmax=1, interpolation="nearest")
    if ice.any():
        a0.contour(ice.astype(float), levels=[0.5], colors=ICE_EDGE, linewidths=0.9, origin="lower")
    ut, vt = tile(u), tile(v)
    a0.quiver(xx, yy, ut[::step, ::step], vt[::step, ::step], scale=250 if n <= 64 else 400, width=0.0025, color="#222")
    a0.set_title("surface temperature (°C; white, blue edge: sea ice), lower-layer wind (map directions)", fontsize=9.5)
    im1 = a1.imshow(np.clip(tile(rain), 0, 40), origin="lower", cmap=rain_cmap, vmin=0, vmax=30, interpolation="bilinear")
    a1.contour(landt, levels=[0.5], colors="#7a5a2b", linewidths=0.8, origin="lower")
    a1.set_title("rain (mm/day)")
    for ax in axes:
        ax.axvline(n - 0.5, color="#c0392b", ls="--", lw=1)
        ax.axhline(n - 0.5, color="#c0392b", ls="--", lw=1)
        ax.set_yticks([t for t, _ in LAT_TICKS if t < T], [l for t, l in LAT_TICKS if t < T])
        ax.set_xticks([0, n // 2, n], ["0", "", "wraps"])
        ax.set_xlim(-0.5, T - 0.5); ax.set_ylim(-0.5, T - 0.5)
    if d == 0:
        fig.colorbar(im0, ax=a0, fraction=0.04, pad=0.02)
        fig.colorbar(im1, ax=a1, fraction=0.04, pad=0.02)
    doy = (start + d) % 365
    m = max(i for i, s in enumerate(MSTART) if s <= doy)
    fig.suptitle(f"Fractured Valley planet spike: year {(start + d) // 365 + 1}, {doy - MSTART[m] + 1} {MONTH[m]}   "
                 f"({n} × {n} cells of {dx_km:.1f} km, tiled 1.5× — red dashes are the wrap seams)", fontsize=11)
    fig.savefig(f"{frames_dir}/{d:04d}.png")
plt.close(fig)
if days:
  subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-framerate", "30", "-i", f"{frames_dir}/%04d.png",
                "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", f"{out}/planet-year{suffix}.mp4"], check=True)
for d in [x for x in [(15 - start) % 365, (196 - start) % 365] if x < days]:  # mid-January, mid-July stills
    os.replace(f"{frames_dir}/{d:04d}.png", f"{out}/map-day{(start + d) % 365 + 1:03d}{suffix}.png")
# a full-resolution close-up: the near-side northern hemisphere (equator to
# pole), all longitudes, on a winter day (mid-January) and a summer day
for d, name in [((15 - start) % 365, "jan"), ((196 - start) % 365, "jul")]:
    if d >= days:
        continue
    ts, rain = fr[d, :n // 4, :, 0], fr[d, :n // 4, :, 4]
    lnd = land[:n // 4].astype(float)
    fig, (a0, a1) = plt.subplots(2, 1, figsize=(14, 7.4), dpi=110)
    a0.imshow(ts - 273.15, origin="lower", cmap="RdYlBu_r", vmin=-40, vmax=35, interpolation="nearest", aspect="auto")
    ice = (lnd < 0.5) & (ts < 271.2)
    a0.imshow(np.where(ice, 1.0, np.nan), origin="lower", cmap=ICE, vmin=0, vmax=1, interpolation="nearest", aspect="auto")
    if ice.any():
        a0.contour(ice.astype(float), levels=[0.5], colors=ICE_EDGE, linewidths=0.9, origin="lower")
    a0.contour(lnd, levels=[0.5], colors="k", linewidths=0.6, origin="lower")
    a0.set_title("surface temperature (°C; white, blue edge: sea ice)", fontsize=10)
    a1.imshow(np.clip(rain, 0, 40), origin="lower", cmap=rain_cmap, vmin=0, vmax=30, interpolation="nearest", aspect="auto")
    a1.contour(lnd, levels=[0.5], colors="#7a5a2b", linewidths=0.6, origin="lower")
    a1.set_title("rain (mm/day)", fontsize=10)
    for a in (a0, a1):
        a.set_yticks([-0.5, n / 8 - 0.5, n / 4 - 0.5], ["Eq", "45°N", "90°N"])
        a.set_xticks([])
    fig.suptitle(f"Close-up at full resolution ({dx_km:.1f} km cells): the northern hemisphere, every longitude, "
                 f"16 {'Jan' if name == 'jan' else 'Jul'}, year {(start + d) // 365 + 1}", fontsize=11)
    fig.tight_layout()
    fig.savefig(f"{out}/closeup-{name}{suffix}.png")
    plt.close(fig)
for f in os.listdir(frames_dir):
    os.remove(f"{frames_dir}/{f}")
os.rmdir(frames_dir)

# ── zonal means of year 3 against latitude, beside Earth ──────────────────
z = np.genfromtxt(f"{run}/zonal.csv", delimiter=",", names=True)
z = z[z["day"] >= z["day"].max() - 364]
def by_row(col):
    return np.array([z[col][z["row"] == j].mean() for j in range(n)])
# row j's centre: latitude 90 × (j + ½) / 16 rising to the pole at 16, back
# to the equator at 32, south to the pole at 48, back at 64. Each latitude
# appears twice (near and far side); average the two.
q = n // 4
lat_n = 90 * (np.arange(q) + 0.5) / q
def fold(a):
    north = (a[:q] + a[2 * q - 1:q - 1:-1]) / 2
    south = (a[2 * q:3 * q] + a[n - 1:3 * q - 1:-1]) / 2
    return np.concatenate([-lat_n[::-1], lat_n]), np.concatenate([south[::-1], north])

# Earth: annual zonal means, rounded to 10° steps (approximate, for shape
# only). Surface air temperature and zonal wind as in ERA5 climatology
# (Hersbach et al. 2020, QJRMS 146:1999); precipitation as in GPCP v2.3
# (Adler et al. 2018, Atmosphere 9:138). See README for the caveats.
E_LAT = np.arange(-90, 91, 10)
E_T = [-49, -42, -24, -8, 2, 10, 17, 23, 26, 26.5, 26, 24, 17, 9, 2, -5, -12, -17, -19]
E_U_SFC = [-1, -3, -2, 3, 7, 5, -1, -5, -5, -3, -5, -4, 0, 3, 4, 2, -1, -1, 0]
E_U_UP = [0, 5, 10, 16, 20, 20, 15, 5, -2, -4, -2, 6, 17, 18, 12, 8, 5, 2, 0]
E_P = [0.2, 0.4, 1.0, 2.8, 3.4, 2.8, 2.0, 2.4, 4.0, 5.8, 6.2, 2.5, 1.9, 2.6, 2.6, 2.0, 0.9, 0.6, 0.4]

lat, ts = fold(by_row("ts_k"))
_, u1 = fold(by_row("u1_ms"))
_, u2 = fold(by_row("u2_ms"))
_, pr = fold(by_row("rain_mm_day"))
fig, ax = plt.subplots(1, 4, figsize=(16, 4.6), dpi=120, sharey=False)
PLANET, EARTH = "#1f6fb4", "#9a9a9a"
def panel(a, x_pl, x_e, title, unit, zero=False):
    a.plot(x_e, E_LAT, color=EARTH, lw=2.2, label="Earth (approx.)")
    a.plot(x_pl, lat, color=PLANET, lw=2.2, marker="o" if n <= 64 else None, ms=3, label=f"planet, {n}×{n} cells of {dx_km:.1f} km, last year")
    if zero:
        a.axvline(0, color="#ccc", lw=0.8)
    a.set_title(title, fontsize=10)
    a.set_xlabel(unit)
    a.set_yticks([-90, -60, -30, 0, 30, 60, 90])
    a.grid(alpha=0.25)
panel(ax[0], ts - 273.15, E_T, "surface temperature\n(Earth: 2 m air temperature)", "°C")
panel(ax[1], u1, E_U_SFC, "low-level zonal wind, + = westerly\n(planet: 1000–500 hPa layer; Earth: ~10 m)", "m/s", zero=True)
panel(ax[2], u2, E_U_UP, "upper zonal wind (planet: 500–0 hPa layer;\nEarth: ~250 hPa)", "m/s", zero=True)
panel(ax[3], pr, E_P, "precipitation", "mm/day")
ax[0].set_ylabel("latitude (°)")
ax[0].legend(loc="lower center", fontsize=8)
fig.suptitle(f"Annual zonal means against latitude: the planet, {parts} × {parts} partitions at {dx_km:.1f} km (f0 = {fx['f0']:.2e} s⁻¹: Earth's 2Ω × {40030 / (parts * 104.8576):.1f}, Earth's circumference over the world's) and Earth", fontsize=11)
fig.tight_layout()
fig.savefig(f"{out}/zonal-means{suffix}.png")

# the seasonal cycle: zonal-mean air temperature through the 3 years
zz = np.genfromtxt(f"{run}/zonal.csv", delimiter=",", names=True)
nd = int(zz["day"].max()) + 1
grid = np.zeros((nd, n))
grid[zz["day"].astype(int), zz["row"].astype(int)] = zz["ts_k"] - 273.15
fig, a = plt.subplots(figsize=(12, 3.6), dpi=110)
im = a.imshow(grid.T, origin="lower", aspect="auto", cmap="RdYlBu_r", vmin=-40, vmax=35, extent=[0, nd / 365, -0.5, n - 0.5])
a.set_yticks([-0.5, n / 4 - 0.5, n / 2 - 0.5, 3 * n / 4 - 0.5], ["Eq", "90°N", "Eq", "90°S"])
a.set_xlabel("simulated years from rest")
a.set_title("zonal-mean surface temperature by row over the whole run: the seasons settle into a steady cycle")
fig.colorbar(im, ax=a, label="°C")
fig.tight_layout()
fig.savefig(f"{out}/seasons{suffix}.png")

np.savetxt(f"{out}/zonal-last-year{suffix}.csv", np.column_stack([lat, ts - 273.15, u1, u2, pr]), delimiter=",",
           header="lat_deg,surface_t_c,u_lower_layer_ms,u_upper_layer_ms,rain_mm_day", fmt="%.2f", comments="")
print("rendered", days, "frames")
