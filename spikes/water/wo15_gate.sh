#!/bin/bash
# Work order 15's gate: the four rain cases at 25.6 m and 6.4 m against the
# 1.6 m references, in WO15's form (adaptive strips, tables ended at the top
# rain rate: `valley`'s defaults), with 32 equal strips (`--strips 32`), and
# in WO12's form (32 strips, tables up the whole ladder), and the river.
#   spikes/water/wo15_gate.sh [REF_DIR] [OUT_DIR]
# REF_DIR holds the references `wo12_gate.sh` makes (default results/wo12-gate;
# it reruns any that are missing into it).
set -e
cd "$(dirname "$0")"
REF=${1:-results/wo12-gate}
OUT=${2:-results/wo15/gate}
[ -f "$REF/ref-steep-dry.txt" ] || ./wo12_gate.sh "$REF"
mkdir -p "$OUT"
cargo build --release --bin valley --bin gen_river
B=./target/release/valley
O="25.6m pools + derived;6.4m pools + derived"
gate() { name=$1; refw=$2; refd=$3; shift 3
  $B --derived --only "$O" "$@" --reference "$REF/ref-$refw.txt" --dry-reference "$REF/ref-$refd.txt" > "$OUT/$name.md"
  $B --derived --only "$O" --strips 32 "$@" --reference "$REF/ref-$refw.txt" --dry-reference "$REF/ref-$refd.txt" > "$OUT/$name-32strips.md"
  $B --derived --only "$O" --strips 32 --wo12-tables "$@" --reference "$REF/ref-$refw.txt" --dry-reference "$REF/ref-$refd.txt" > "$OUT/$name-wo12form.md"; }
gate seed1 seed1 seed1-dry
gate burst burst seed1-dry --storm 10,80
gate seed2 seed2 seed2-dry --seed 2
gate steep steep steep-dry --seed 3 --steep
# The river (reference: the 1.6 m grid, run here too).
./target/release/gen_river --minutes 60 --adaptive 100 > "$OUT/river.md"
./target/release/gen_river --minutes 60 --only "25.6 m + derived;6.4 m + derived" > "$OUT/river-32strips.md"
