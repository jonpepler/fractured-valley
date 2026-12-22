#!/usr/bin/env python3
"""WO23: draw a contest trace (examples/aggr_trace) as a top-down clip.

    python3 tools/aggr_clip.py TRACE.json OUT.mp4 [--fps 6] [--scale 2]

Each person is a dot coloured by village, ringed by what their body shows: standing tall
(display, amber), menacing with a shout (threat, orange), shoving or striking (red), running
(blue streak), lying (grey). Wounds are marked as small ticks. Food places are green squares,
huts brown. Labels say what each posture is; nothing is invented beyond the trace.
Needs Pillow and ffmpeg.
"""
import json, os, subprocess, sys, tempfile
from PIL import Image, ImageDraw, ImageFont

def main():
    a = sys.argv[1:]
    src, out = a[0], a[1]
    fps = int(a[a.index('--fps') + 1]) if '--fps' in a else 6
    scale = int(a[a.index('--scale') + 1]) if '--scale' in a else 2
    t = json.load(open(src))
    cx, cy = t['centre']; r = t['radius']
    W = H = 480 * scale
    def xy(x, y):
        return ((x - cx + r) * W // (2 * r), (y - cy + r) * H // (2 * r))
    try:
        font = ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf', 11 * scale)
        big = ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf', 13 * scale)
    except OSError:
        font = big = ImageFont.load_default()
    vill = ['#2563eb', '#16a34a', '#9333ea', '#0891b2', '#ca8a04', '#db2777', '#4b5563', '#65a30d', '#7c3aed', '#0d9488']
    ring = {'display': '#f59e0b', 'threat': '#ea580c', 'striking': '#dc2626', 'lying': '#9ca3af'}
    people = t['people']
    tmp = tempfile.mkdtemp()
    prev = None
    for k, f in enumerate(t['frames']):
        im = Image.new('RGB', (W, H + 40 * scale), '#f8fafc')
        d = ImageDraw.Draw(im)
        for p in t['places']:
            x, y = xy(p['x'], p['y'])
            what = p['what']
            col = '#a16207' if 'Hut' in what else ('#22c55e' if any(w in what for w in ('Plant', 'Carcass', 'Larder', 'Nut')) else '#cbd5e1')
            d.rectangle([x - 4 * scale, y - 4 * scale, x + 4 * scale, y + 4 * scale], fill=col)
        for q, (x0, y0, posture, alive, wounds) in enumerate(f):
            x, y = xy(x0, y0)
            pe = people[q]
            rad = (5 if pe['size'] >= 800 else 3) * scale
            if prev and posture == 'running':
                px, py = xy(prev[q][0], prev[q][1])
                d.line([px, py, x, y], fill='#60a5fa', width=2 * scale)
            if posture in ring:
                d.ellipse([x - rad - 4 * scale, y - rad - 4 * scale, x + rad + 4 * scale, y + rad + 4 * scale], outline=ring[posture], width=3 * scale)
            fill = vill[pe['village'] % len(vill)] if alive else '#111827'
            d.ellipse([x - rad, y - rad, x + rad, y + rad], fill=fill)
            for w in range(wounds):
                d.line([x + rad + 2 * scale + 3 * w * scale, y - rad, x + rad + 2 * scale + 3 * w * scale, y - rad - 5 * scale], fill='#b91c1c', width=scale)
            if posture in ('display', 'threat', 'striking'):
                d.text((x + rad + 5 * scale, y + rad), {'display': 'stands tall', 'threat': 'threatens', 'striking': 'shoves / strikes'}[posture], fill=ring[posture], font=font)
        prev = f
        secs = (k - 59) * 240
        d.rectangle([0, H, W, H + 40 * scale], fill='#111827')
        d.text((10 * scale, H + 6 * scale), f"{t['mode']} seed {t['seed']} day {t['day']}   {'+' if secs >= 0 else '-'}{abs(secs) // 60} min   ({len(people)} people nearby, colour = village)", fill='white', font=big)
        im.save(os.path.join(tmp, f'{k:04d}.png'))
    subprocess.run(['ffmpeg', '-y', '-loglevel', 'error', '-framerate', str(fps), '-i', os.path.join(tmp, '%04d.png'), '-pix_fmt', 'yuv420p', '-vf', 'pad=ceil(iw/2)*2:ceil(ih/2)*2', out], check=True)
    print(f'{len(t["frames"])} frames to {out}')

if __name__ == '__main__':
    main()
