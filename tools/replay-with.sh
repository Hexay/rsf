#!/usr/bin/env bash
# replay-with.sh <entry> <replay binary> <out dir>: re-runs a regress entry's newest repro command
# (from its last-<pid>.log) with another binary into <out dir>, e.g. a baseline for a per-action diff.
set -euo pipefail
entry=$1 bin=$2 out=$3
log=$(ls -t $(grep -l "replay out/regress/$entry/tap.jsonl" out/regress/"$entry"/last-*.log) | head -1)
cmd=$(grep -m1 -o "target/sim/replay out/regress/$entry/tap.jsonl.*--out [^ ]*" "$log" | sed -E "s#--out [^ ]*#--out $out#; s#\+rsf\.randlog [^ ']*##")
rest=$(grep -m1 -o "target/sim/replay out/regress/$entry/tap.jsonl.*" "$log" | sed -E 's#.*--out [^ ]*##; s#\)$##; s#--until [^ ]*##')
eval "\"$bin\" ${cmd#target/sim/replay } $rest" > "$out.log" 2>&1 || true
grep -E "^(totals|connections)|differ" "$out/report.txt" | head -3
