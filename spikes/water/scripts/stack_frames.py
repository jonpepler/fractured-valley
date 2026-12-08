#!/usr/bin/env python3
"""Stack `shower --frames` directories into one video, top to bottom, with a
label over each and the time of day (frames are every 2 simulated minutes
from the run's start).

    python3 scripts/stack_frames.py OUT.mp4 START_H "label one" DIR1 "label two" DIR2 ...

Reporting only (PIL and ffmpeg); the model never runs through this.
"""
import os
import subprocess
import sys
import tempfile

from PIL import Image, ImageDraw, ImageFont

out, start_h = sys.argv[1], float(sys.argv[2])
pairs = list(zip(sys.argv[3::2], sys.argv[4::2]))
names = [sorted(f for f in os.listdir(d) if f.endswith(".ppm")) for _, d in pairs]
count = min(len(n) for n in names)
font_path = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
font = ImageFont.truetype(font_path, 16) if os.path.exists(font_path) else ImageFont.load_default()
band = 24
with tempfile.TemporaryDirectory() as tmp:
    for k in range(count):
        ims = [Image.open(os.path.join(d, names[i][k])).convert("RGB") for i, (_, d) in enumerate(pairs)]
        w = max(im.width for im in ims)
        h = sum(im.height + band for im in ims)
        canvas = Image.new("RGB", (w, h), (20, 20, 20))
        draw = ImageDraw.Draw(canvas)
        y = 0
        t = start_h * 60 + 2 * k
        for (label, _), im in zip(pairs, ims):
            draw.text((6, y + 3), f"{label}   {int(t // 60):02d}:{int(t % 60):02d}", fill=(235, 235, 235), font=font)
            canvas.paste(im, (0, y + band))
            y += im.height + band
        canvas.save(os.path.join(tmp, f"{k:05d}.png"))
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-framerate", "10", "-i", os.path.join(tmp, "%05d.png"),
                    "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", out], check=True)
print(f"{out}: {count} frames")
