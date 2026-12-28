#!/bin/bash
# The campfire light table, in one command (lead, 25 Dec): a fire run and a
# no-fire run in the same wind, then burning cells, hottest gas and glow by
# level, and the fire's own light (lux) and warmth (W/m2) by distance.
#
#   tools/firelight.sh [--hearth stack|film] [--wind calm|ground|10m] [--ticks 300] [--doy 257] [--out DIR]
#   tools/firelight.sh --table FIRE_LOG NOFIRE_LOG     # the table from two logs already made
#
# The scene: 15 Sep 22:00 (full moon 33 degrees up), the hearth at window
# (54, 92). Wind: calm = still air; ground = the night's wind 0.3 m over
# grass (1.1 m/s, the clips' default); 10m = the weather's 10 m wind (2.8 m/s).
# Each run is about 12 minutes on 4 cores. Set FV_BIN to use another build,
# and FV_TREES to a folder of grown trees (the store's
# research/plants-2026-12-22/grown, as WO32's runs use) to plant them.
set -e
here=$(cd "$(dirname "$0")/.." && pwd)
table() { python3 - "$1" "$2" <<'PY'
import re, sys
fire, nofire = sys.argv[1], sys.argv[2]
def rings(f):
    d = {}
    for l in open(f):
        m = re.match(r"light probe rings \(50 ticks\): (\S+) m (.+?): \d+ cell-ticks, mean ([\d.]+) lux.*infrared absorbed mean ([\d.]+)", l)
        if m: d[(float(m[1]), m[2])] = (float(m[3]), float(m[4]))
    return d
lines = open(fire).read().splitlines()
pick = lambda pat: [l for l in lines if re.search(pat, l)]
for l in pick(r"^clip: wind")[:1] + pick(r"fire heat release")[-1:]: print(l)
print("\nburning cells by level:"); [print(" ", l.split("clip: ")[1]) for l in pick(r"^clip: burning at level")]
for l in pick(r"hottest gas over the hearth")[:1]: print("\nhottest gas by level:", l.split("by level: ")[1])
for l in pick(r"lit cells by height z")[:1]: print("\nlit cells by level (count, glow W, hottest gas C):", l.split("C) ")[1])
for l in pick(r"glow sets out"): print("\n" + l.split("light probe: ")[1])
f, n = rings(fire), rings(nofire)
print("\nthe fire's own light and warmth (fire run minus no-fire run, same wind): lux / infrared absorbed W/m2")
for kind in ["flat bare tops", "flat grass tops", "fire-facing sides (per cell)"]:
    row = [f"{r:g} m {f[(r, kind)][0] - n[(r, kind)][0]:+.3f} / {f[(r, kind)][1] - n[(r, kind)][1]:+.1f}" for r in [1.0, 2.0, 3.0, 4.0, 6.0] if (r, kind) in f and (r, kind) in n]
    print(f"  {kind}: " + "   ".join(row))
PY
}
if [ "$1" = --table ]; then table "$2" "$3"; exit; fi
hearth=stack; wind=ground; ticks=300; doy=257; out=$(mktemp -d)
while [ $# -gt 0 ]; do case $1 in --hearth) hearth=$2;; --wind) wind=$2;; --doy) doy=$2;; --ticks) ticks=$2;; --out) out=$2;; *) echo "unknown: $1"; exit 2;; esac; shift 2; done
bin=${FV_BIN:-$here/../target/release/fv-showcase}
[ -x "$bin" ] || (cd "$here" && CARGO_TARGET_DIR=../target cargo build --release)
run() {
  mkdir -p "$out/$1"
  env FV_TWIG_FIX=1 FV_LIGHT_PROBE=54,92 FV_LIGHT_TRACE=1 \
    $([ "$hearth" = stack ] && echo FV_HEARTH=stack) \
    $([ "$wind" = calm ] && echo FV_WIND0=1) $([ "$wind" = 10m ] && echo FV_WIND_10M=1) \
    $([ "$1" = nofire ] && echo FV_CLIP_NOFIRE=1) \
    VK_ICD_FILENAMES=${VK_ICD_FILENAMES:-/usr/share/vulkan/icd.d/lvp_icd.json} \
    "$bin" year ${FV_TREES:+--trees "$FV_TREES" --trees-note "grown on main"} --size 256 --height 104 --frames 1 --hour 22 --start-doy "$doy" \
    --clip night --clip-frame 0 --clip-seconds 3 --clip-preroll "$ticks" --clip-side 128 --clip-centre 171,135 \
    --view 240,150 --scale 3 --out "$out/$1" > "$out/$1/log.txt" 2>&1
}
echo "firelight: hearth $hearth, wind $wind, $ticks ticks; logs in $out"
run fire; run nofire
table "$out/fire/log.txt" "$out/nofire/log.txt" | tee "$out/table.txt"
