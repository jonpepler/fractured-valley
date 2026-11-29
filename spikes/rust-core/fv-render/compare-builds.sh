#!/usr/bin/env bash
# Compare a setting chosen at build time (an environment variable read by
# fv-core when it compiles), e.g. the wind's block size:
#
#   fv-render/compare-builds.sh FV_WIND_FR 2,8 OUT_DIR -- --scene campfire --sky night ... --layers normal,wind
#
# Builds `record` once per value (each in its own target directory, so the
# builds don't undo each other), runs it with the same arguments (so the
# same ticks), then tiles each layer's videos side by side, labelled
# NAME=value: OUT_DIR/compare_<NAME>_<layer>.mp4, plus all layers in one
# grid (one row per value) as OUT_DIR/compare_<NAME>_layers.mp4. Run from
# spikes/rust-core. Needs VK_ICD_FILENAMES set for lavapipe on a machine
# without a GPU.
set -euo pipefail
name=$1; values=$2; out=$3; shift 3
[ "${1:-}" = "--" ] && shift
mkdir -p "$out"
IFS=, read -ra vals <<< "$values"
layers=normal
args=("$@")
for ((i = 0; i < ${#args[@]}; i++)); do [ "${args[i]}" = "--layers" ] && layers=${args[i+1]}; done
for v in "${vals[@]}"; do
  env "$name=$v" cargo build --release -q -p fv-render --example record --target-dir "target/$name-$v"
  "target/$name-$v/release/examples/record" "$@" --out "$out/$name-$v" | tee "$out/$name-$v.log"
done
cargo build --release -q -p fv-render --example tile
labels=$(printf "$name=%s," "${vals[@]}"); labels=${labels%,}
IFS=, read -ra lays <<< "$layers"
grid=()
for l in "${lays[@]}"; do
  ins=()
  for v in "${vals[@]}"; do
    f=$(ls "$out/$name-$v"/*_"$l".mp4 2>/dev/null || ls "$out/$name-$v"/*.mp4 | grep -v _ | head -1)
    ins+=("$f")
  done
  target/release/examples/tile --labels "$labels" --out "$out/compare_${name}_$l.mp4" "${ins[@]}"
done
if [ ${#lays[@]} -gt 1 ]; then
  # One row per value, a column per layer.
  ins=(); labs=()
  for v in "${vals[@]}"; do for l in "${lays[@]}"; do ins+=("$(ls "$out/$name-$v"/*_"$l".mp4)"); labs+=("$name=$v $l"); done; done
  target/release/examples/tile --cols ${#lays[@]} --labels "$(IFS=,; echo "${labs[*]}")" --out "$out/compare_${name}_layers.mp4" "${ins[@]}"
fi
