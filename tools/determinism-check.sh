#!/bin/sh
# Lockstep determinism: one corpus replay and one botfarm scenario, each run twice at once; fails
# when any output file (report.json, captures, server logs, pins) differs. ~30 s warm.
# usage: tools/determinism-check.sh [TAG] — needs the sim build (replay-gate.sh's DETERMINISM=1
# runs it). Outputs are deleted on success, kept on failure.
tag=${1:-main}
bin=${CARGO_TARGET_DIR:-target}/sim/replay.exe
corpus=out/corpus/2026-10-24-vanilla-build-realclient-1/tap.jsonl
farm=out/botfarm/batch-3
s=s15
map=$(ls $farm/vanilla-1/*.map | head -1)
o=out/replay/det-$tag
for r in a b; do
  $bin $corpus --out $o-$r --fast >$o-$r.txt 2>&1 &
  sh tools/botfarm-replay.sh --one $farm $s "$bin" "$map" det-$tag-$r >/dev/null &
done
wait
fail=0
for pair in "$o-a $o-b" "$farm/$s/det-$tag-a $farm/$s/det-$tag-b"; do
  set -- $pair
  if [ ! -s "$1/report.json" ] || [ ! -s "$2/report.json" ]; then
    echo "determinism: no report in $1 or $2 (see their .txt/.log)"; fail=1
  elif ! diff -rq "$1" "$2"; then
    fail=1
  fi
done
if [ $fail = 0 ]; then
  tools/rm-out.sh $o-a $o-b $o-a.txt $o-b.txt $farm/$s/det-$tag-a $farm/$s/det-$tag-b $farm/$s/det-$tag-a.log $farm/$s/det-$tag-b.log
  echo "determinism: identical (corpus 10-24 #1, botfarm batch-3 $s)"
else
  echo "determinism: FAILED — outputs kept in $o-{a,b} and $farm/$s/det-$tag-{a,b}"
fi
exit $fail
