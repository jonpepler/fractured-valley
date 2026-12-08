#!/usr/bin/env python3
# Work order 12's video: the steep terrain (seed 3, 2x relief), 30 mm/h x 30 min
# after a 10-minute settle, then 30 minutes' draining. Three panels per minute
# (1.6 m reference, 6.4 m in WO8's form, 6.4 m in WO12's form) over a strip of
# each one's outflow per minute so far. Writes strip PPMs; ffmpeg stacks them.
import os, sys

V = '/home/user/video'

def hydro(md, label):
    # "## Outflow per minute from the rain's start, m³" lines: "<label>: v v v ..."
    for line in open(md):
        if line.startswith(label + ':'):
            return [float(x) for x in line.split(':', 1)[1].split()]
    raise SystemExit('no hydrograph ' + label + ' in ' + md)

ref = hydro(f'{V}/steep-wo12.md', 'reference')
after = hydro(f'{V}/steep-wo12.md', '6.4m pools + derived')
before = hydro(f'{V}/steep-wo8form.md', '6.4m pools + derived')
settle, minutes = 10, 70
W, H = 1936, 260
L, R, T, B = 70, 30, 30, 40
top = max(max(ref), max(after), max(before)) * 1.1
cols = [((70, 130, 230), ref), ((235, 140, 40), before), ((30, 170, 120), after)]
os.makedirs(f'{V}/strip', exist_ok=True)
for m in range(minutes):
    img = [[(250, 250, 250)] * W for _ in range(H)]
    def px(x, y, c):
        if 0 <= x < W and 0 <= y < H: img[y][x] = c
    X = lambda t: int(L + (W - L - R) * t / (minutes - 1))
    Y = lambda v: int(T + (H - T - B) * (1 - v / top))
    for t in range(0, minutes, 10):
        for y in range(T, H - B): px(X(t), y, (225, 225, 225))
    for x in range(X(settle), X(settle + 30) + 1):
        for y in range(T - 8, T - 3): px(x, y, (120, 160, 220))
    for x in range(L, W - R): px(x, H - B, (90, 90, 90))
    for y in range(T, H - B): px(L, y, (90, 90, 90))
    for c, h in cols:
        pts = [(X(settle + i), Y(v)) for i, v in enumerate(h) if settle + i <= m]
        for (x0, y0), (x1, y1) in zip(pts, pts[1:]):
            n = max(abs(x1 - x0), abs(y1 - y0), 1)
            for i in range(n + 1):
                x, y = x0 + (x1 - x0) * i // n, y0 + (y1 - y0) * i // n
                for d in (-1, 0, 1):
                    px(x, y + d, c)
    for x in range(X(m) - 1, X(m) + 2):
        for y in range(T, H - B): px(x, y, (60, 60, 60))
    with open(f'{V}/strip/s_{m:04d}.ppm', 'wb') as f:
        f.write(b'P6\n%d %d\n255\n' % (W, H))
        f.write(bytes(v for row in img for p in row for v in p))
print('strips', minutes, 'top', round(top))
