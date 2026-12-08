#!/bin/bash
# Work order 12's gate, re-runnable on any generator with one command:
#   spikes/water/wo12_gate.sh [OUT_DIR]
# 1. The 1.6 m references (with rain, and their no-rain twins) for the four
#    cases: seed 1 at 30 mm/h × 30 min, seed 1's 80 mm/h × 10 min burst,
#    seed 2, and the steep terrain (seed 3, twice the relief). Each takes about
#    an hour on 4 cores; a reference already in OUT_DIR is kept.
# 2. Each case's coarse grids against them, in WO12's form (32 equal stage-curve
#    strips, tables on map-edge columns) and WO8's (16 strips, no edge
#    tables), under both measures.
# Nothing here is keyed to the generator's terrain: rerun it after the
# generator changes, into a new OUT_DIR (a reference already there is kept,
# so an old directory would reuse the old terrain's references).
set -e
cd "$(dirname "$0")"
OUT=${1:-results/wo12-gate}
mkdir -p "$OUT"
cargo build --release --bin valley
B=./target/release/valley
ref() { name=$1; shift; [ -f "$OUT/ref-$name.txt" ] || $B "$@" --save-reference "$OUT/ref-$name.txt" > "$OUT/ref-$name.md"; }
ref seed1
ref seed1-dry --storm 30,0
ref seed2 --seed 2
ref seed2-dry --seed 2 --storm 30,0
ref steep --seed 3 --steep
ref steep-dry --seed 3 --steep --storm 30,0
ref burst --storm 10,80
gate() { name=$1; refw=$2; refd=$3; shift 3
  $B --derived "$@" --reference "$OUT/ref-$refw.txt" --dry-reference "$OUT/ref-$refd.txt" > "$OUT/$name.md"
  $B --derived --strips 16 --no-edge-tables "$@" --reference "$OUT/ref-$refw.txt" --dry-reference "$OUT/ref-$refd.txt" > "$OUT/$name-wo8form.md"; }
gate seed1 seed1 seed1-dry
gate burst burst seed1-dry --storm 10,80
gate seed2 seed2 seed2-dry --seed 2
gate steep steep steep-dry --seed 3 --steep
