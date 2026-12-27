#!/usr/bin/env bash
# The WO28 dusk clip of the valley with a campfire, rendered and encoded.
#
#   dusk_clip.sh before   render the clip as the engine is now, labelled "before"
#   dusk_clip.sh after    the same clip, labelled "after" (run once the engine's
#                         change is on main)
#   dusk_clip.sh stack    before above after, in one clip
#
# Clips go to OUT_DIR (default: the store's videos/wo28, beside this repo) as
# wo28-dusk-fire-<mode>.mp4. Run it with nothing else heavy running: the
# view's fill budget is wall-clock time.
set -euo pipefail
mode=${1:-after}
here=$(cd "$(dirname "$0")" && pwd)
ws=$(cd "$here/../.." && pwd)
out=${OUT_DIR:-$(cd "$ws/../../.." && pwd)/fractured-valley-store/videos/wo28}
mkdir -p "$out"
case $mode in
  before|after)
    (cd "$ws" && cargo build -q --release -p fv-sandbox --example dusk_clip)
    bin=${CARGO_TARGET_DIR:-$ws/target}/release/examples/dusk_clip
    CLIP_LABEL=$mode VK_ICD_FILENAMES=${VK_ICD_FILENAMES:-/usr/share/vulkan/icd.d/lvp_icd.json} \
      "$bin" 8 -2 10 "$out/wo28-dusk-fire-$mode.mp4" 2> "${TMPDIR:-/tmp}/dusk-fire-$mode.log"
    echo "$out/wo28-dusk-fire-$mode.mp4"
    ;;
  stack)
    ffmpeg -loglevel error -y -i "$out/wo28-dusk-fire-before.mp4" -i "$out/wo28-dusk-fire-after.mp4" \
      -filter_complex "[0][1]vstack=shortest=1" -pix_fmt yuv420p -crf 20 "$out/wo28-dusk-fire-before-after.mp4"
    echo "$out/wo28-dusk-fire-before-after.mp4"
    ;;
  *) echo "usage: $0 before|after|stack" >&2; exit 2 ;;
esac
