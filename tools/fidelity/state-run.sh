#!/bin/bash
# Our side of a state run + the per-scene diff against vanilla's object dumps
# (docs/client/STATE-DUMP.md): renders the scenes offline with --dump-state, then statediff.
#   tools/fidelity/state-run.sh <build> <label> <scenes.toml> [rsf-game.exe] [fidelity.exe]
set -u
cd "$(dirname "$0")/../.." || exit 2
BUILD=$1 LABEL=$2 SCENES=$3
GAME=${4:-target-state/iter/rsf-game.exe}
FID=${5:-target-state/debug/fidelity.exe}
MAP=out/m2-26139947/proceduralmap.1000.12345.289.map
OUT=out/state/$BUILD/$LABEL
# Render at the hour and camera position vanilla actually had (see state_match.py).
if ls "$OUT"/vanilla-objects/*.json > /dev/null 2>&1; then
  py -3 tools/fidelity/state_match.py "$SCENES" "$OUT/vanilla-objects" "$OUT/scenes-vanilla.toml" "$OUT/vanilla-gpu" \
    && SCENES=$OUT/scenes-vanilla.toml
fi
if [ "${NO_RENDER:-0}" != 1 ]; then  # NO_RENDER=1: re-diff the existing dumps only
  "$GAME" --map "$MAP" --fidelity "$SCENES" --shot-dir "$OUT/ours-shots" --dump-state "$OUT" > "$OUT/ours.log" 2>&1 \
    || { echo "rsf-game failed: $(tail -n 3 "$OUT/ours.log")"; exit 1; }
fi
grep -lq '"compute": {}' "$OUT"/rsf/*.json 2>/dev/null \
  && echo "warning: our dumps have no cloud compute values: build rsf-game with --features clouds"
for layer in objects gpu; do
  for f in "$OUT"/vanilla-$layer/*.json; do
    [ -f "$f" ] || continue
    case $f in *.meta.json|*/manual-*) continue ;; esac
    s=$(basename "$f" .json)
    [ -f "$OUT/rsf/$s.json" ] || { echo "$s: no rsf dump"; continue; }
    out=$OUT/diff/$s; [ $layer = gpu ] && out=$OUT/diff-gpu/$s
    "$FID" statediff "$f" "$OUT/rsf/$s.json" --allow data/fidelity/state-allow.toml --out "$out" 2>&1 | tail -n 1
  done
done
