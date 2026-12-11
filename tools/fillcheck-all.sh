#!/bin/bash
# tools/fillcheck.sh over every captured fill in data/det/fillcaps.txt, on this checkout's built replay
# (docs/net/replay/FILLCHECK.md § Every capture). One line per entry: outcome-changing rows, drift rows.
# usage (from a checkout root, backgrounded): [REPLAY=<built replay>] [FILLCHECK_ARGS=<server args for every capture>] tools/fillcheck-all.sh [name…]
set -u
want=" $* "
fail=0
while read -r name entry capture args; do
  [[ -z "$name" || "$name" == \#* ]] && continue
  [ $# -eq 0 ] || [[ "$want" == *" $name "* ]] || continue
  [ -f "$capture/det-fill.jsonl" ] || { echo "$name: no capture $capture"; fail=1; continue; }
  # shellcheck disable=SC2086
  NAME=$name tools/fillcheck.sh "$entry" "$capture/det-fill.jsonl" "" $args ${FILLCHECK_ARGS:-} >/dev/null 2>&1 || { echo "$name: run failed (out/fillcheck/$name.log)"; fail=1; continue; }
  t=out/fillcheck/$name.tsv
  out=$(awk -F'\t' '$6 !~ /^~/' "$t" | wc -l) drift=$(awk -F'\t' '$6 ~ /^~/' "$t" | wc -l)
  echo "$name: $out outcome-changing, $drift drift ($t)"
  [ "$out" -eq 0 ] || fail=1
done <data/det/fillcaps.txt
exit $fail
