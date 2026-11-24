#!/usr/bin/env bash
# regress-keep.sh <tag> <replay binary> <entry>…: fresh regress run of the entries (gate lock), then
# copies each entry's report.json to out/ai10/runs/<entry>/<tag>.json before other runs prune it.
# Extra env passes through (RSF_NO_GRID=1 for the free clock).
set -euo pipefail
. tools/rundir-lib.sh
tag=$1 bin=$2
shift 2
# other runs' prunes keep these dirs until the copy (tools/replay/src/regress/lease.rs)
export RSF_REGRESS_LEASE=$$
tools/locked.sh gate "$bin" regress run --fresh -j 6 "$@" 2>&1 | grep -E "^(PASS|FAIL|WARN|ERROR|MISSING)|^regress:" | cut -c1-300 > "out/ai10/$tag.txt" || true
for n in "$@"; do
  d=$(own_run "$n")
  mkdir -p out/ai10/runs/"$n"
  cp "$d/report.json" out/ai10/runs/"$n/$tag.json"
done
tail -1 "out/ai10/$tag.txt"
