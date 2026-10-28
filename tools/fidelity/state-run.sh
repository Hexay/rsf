#!/bin/bash
# Our side of a state run + the per-scene diff against vanilla's object dumps
# (docs/client/STATE-DUMP.md): renders the scenes offline with --dump-state, then statediff.
#   tools/fidelity/state-run.sh <build> <label> <scenes.toml> [rsf-game.exe] [fidelity.exe]
# NO_RENDER=1 re-diffs the existing dumps; SETTLE_MS (default 2000) is our per-scene settle
# (the scene file's is sized for vanilla's easing; offline only exposure and streaming remain).
set -u
cd "$(dirname "$0")/../.." || exit 2
BUILD=$1 LABEL=$2 SCENES=$3
GAME=${4:-target-state/iter/rsf-game.exe}
FID=${5:-target-state/debug/fidelity.exe}
MAP=out/m2-26139947/proceduralmap.1000.12345.289.map
OUT=out/state/$BUILD/$LABEL
MATCHED=$OUT/scenes-vanilla.toml
# Render at the hour and camera position vanilla actually had (see state_match.py); skipped when
# the matched file is newer than everything it is made from.
if ls "$OUT"/vanilla-objects/*.json > /dev/null 2>&1; then
  stale=$(find "$SCENES" tools/fidelity/state_match.py "$OUT"/vanilla-objects "$OUT"/vanilla-gpu \
    -newer "$MATCHED" -print -quit 2>/dev/null)
  if [ ! -f "$MATCHED" ] || [ -n "$stale" ]; then
    py -3 tools/fidelity/state_match.py "$SCENES" "$OUT/vanilla-objects" "$MATCHED" "$OUT/vanilla-gpu" || MATCHED=
  else
    echo "state_match: $MATCHED up to date"
  fi
  [ -n "$MATCHED" ] && SCENES=$MATCHED
fi
if [ "${NO_RENDER:-0}" != 1 ]; then
  "$GAME" --map "$MAP" --fidelity "$SCENES" --shot-dir "$OUT/ours-shots" --dump-state "$OUT" \
    --settle-ms "${SETTLE_MS:-2000}" > "$OUT/ours.log" 2>&1 \
    || { echo "rsf-game failed: $(tail -n 3 "$OUT/ours.log")"; exit 1; }
fi
grep -lq '"compute": {}' "$OUT"/rsf/*.json 2>/dev/null \
  && echo "warning: our dumps have no cloud compute values: build rsf-game with --features clouds"
# One statediff per scene and layer, all at once; summaries print in order.
LOGS=$(mktemp -d)
trap 'rm -rf "$LOGS"' EXIT
n=0
for layer in objects gpu; do
  for f in "$OUT"/vanilla-$layer/*.json; do
    [ -f "$f" ] || continue
    case $f in *.meta.json|*/manual-*) continue ;; esac
    s=$(basename "$f" .json)
    n=$((n + 1)); log=$LOGS/$(printf %03d $n)
    [ -f "$OUT/rsf/$s.json" ] || { echo "$s: no rsf dump" > "$log"; continue; }
    out=$OUT/diff/$s; [ $layer = gpu ] && out=$OUT/diff-gpu/$s
    "$FID" statediff "$f" "$OUT/rsf/$s.json" --allow data/fidelity/state-allow.toml --out "$out" > "$log" 2>&1 &
  done
done
wait
for log in "$LOGS"/*; do tail -n 1 "$log"; done
