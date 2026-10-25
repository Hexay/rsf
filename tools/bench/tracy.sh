#!/usr/bin/env bash
# Tracy capture of one bench run, then the top zones by total time (docs/client/BENCH.md).
# usage: tools/bench/tracy.sh <rsf-game exe built with --features tracy> <name> [rsf-game args]
# Writes out/bench/<name>.tracy and <name>.csv. TRACY_DIR = Tracy tools matching tracy-client-sys.
set -euo pipefail
T=${TRACY_DIR:-C:/Users/Hexay/tools/tracy-0.14.1}
exe=$1 name=$2
shift 2
mkdir -p out/bench
"$T/tracy-capture.exe" -f -a 127.0.0.1 -o "out/bench/$name.tracy" > "out/bench/$name.capture.log" 2>&1 &
cap=$!
"$exe" --bench monument "$@" 2>&1 | grep -E "^bench:|error|panicked|memory allocation" || true
wait $cap || true
"$T/tracy-csvexport.exe" "out/bench/$name.tracy" > "out/bench/$name.csv"
echo "top zones by total time (name, total ms, count, mean us, max ms):"
# Zone names hold commas: the last 9 columns are fixed, the name is everything before them.
tail -n +2 "out/bench/$name.csv" |
  awk -F, '{n=$1; for(i=2;i<=NF-9;i++) n=n","$i; printf "%.3f\t%-64s %9.1f %8d %9.1f %8.2f\n", $(NF-6)/1e6, substr(n,1,64), $(NF-6)/1e6, $(NF-4), $(NF-3)/1e3, $(NF-1)/1e6}' |
  sort -t$'\t' -k1 -g -r | head -30 | cut -f2- || true
