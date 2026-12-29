#!/usr/bin/env bash
# Several fires, saved on every tick that windows share their air (fv-soak's
# touchsaves example): each save is loaded, compared, and both worlds play a
# tick and are compared again. It found bugs 117, 118 and 119.
#
#   ci/soak/touchsaves.sh seeds SEED...       one scene for each seed (push runs)
#   ci/soak/touchsaves.sh sweep FROM MINUTES  one process a core, from FROM on
#
# Fails on any FAIL or PANIC line, and on any process whose totals line does
# not end "0 refused, 0 differ". Each process's lines are in touchsaves-out/.
set -u
cd "$(dirname "$0")/../../spikes/rust-core"
cargo build -q --release -p fv-soak --example touchsaves || exit 1
bin=target/release/examples/touchsaves
out=../../touchsaves-out; mkdir -p "$out"
pids=()
case "${1:-}" in
  seeds)
    shift
    # A time this short plays exactly one scene.
    for s in "$@"; do RAYON_NUM_THREADS=1 "$bin" "$s" 0.0001 > "$out/seed-$s.txt" 2>&1 & pids+=($!); done ;;
  sweep)
    from=$2; mins=$3; n=$(nproc)
    echo "touchsaves: $n processes for $mins minutes, seeds from $from (100,000 apart)"
    for i in $(seq 0 $((n - 1))); do RAYON_NUM_THREADS=1 "$bin" $((from + i * 100000)) "$mins" > "$out/from-$((from + i * 100000)).txt" 2>&1 & pids+=($!); done ;;
  *) echo "usage: $0 seeds SEED... | sweep FROM MINUTES"; exit 2 ;;
esac
bad=0
for p in "${pids[@]}"; do wait "$p" || bad=1; done
for f in "$out"/*.txt; do
  if grep -qP '\t(FAIL|PANIC)\t' "$f"; then grep -P '\t(FAIL|PANIC)\t' "$f" | sed "s|^|::error title=touchsaves::$(basename "$f"): |"; bad=1; fi
  last=$(tail -n 1 "$f")
  echo "$(basename "$f"): $last"
  case "$last" in *" 0 refused, 0 differ") ;; *) echo "::error title=touchsaves::$(basename "$f") did not finish clean: $last"; bad=1 ;; esac
done
[ "$bad" = 0 ] && echo "touchsaves: every save loaded and played on the same"
exit "$bad"
