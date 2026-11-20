#!/usr/bin/env bash
# replay-with.sh <entry> <replay binary> <out dir>: re-runs the repro command of this checkout's newest
# run of a regress entry (its run dir's .log) with another binary into <out dir>, e.g. a baseline for a
# per-action diff.
set -euo pipefail
. tools/rundir-lib.sh
entry=$1 bin=$2 out=$3
log=$(own_run "$entry").log
cmd=$(grep -m1 -o "target/sim/replay out/regress/$entry/tap.jsonl.*--out [^ ]*" "$log" | sed -E "s#--out [^ ]*#--out $out#; s#\+rsf\.randlog [^ ']*##")
rest=$(grep -m1 -o "target/sim/replay out/regress/$entry/tap.jsonl.*" "$log" | sed -E 's#.*--out [^ ]*##; s#\)$##; s#--until [^ ]*##')
eval "\"$bin\" ${cmd#target/sim/replay } $rest" > "$out.log" 2>&1 || true
grep -E "^(totals|connections)|differ" "$out/report.txt" | head -3
