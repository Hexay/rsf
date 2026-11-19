#!/usr/bin/env bash
# One fix-loop iteration on a regress entry, typically a checkpoint entry <entry>@<k>
# (docs/net/REPLAY.md § Checkpoints): incremental locked build of the replay binary (ours runs
# in-process), a fresh replay, then the verdict, the first divergence from vanilla (firstdiv) and
# the end-state diff against the previous retry (statediff --ab). Runs land in
# out/regress/<entry>/retry (previous: retry-prev), outside regress's prune.
# usage: tools/retry.sh <entry> [--watch 'ids=…;fields=…'] [--no-build]
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root" || exit 2
entry=${1:?usage: tools/retry.sh <entry> [--watch SPEC] [--no-build]}
shift
build=1
while [ $# -gt 0 ]; do
  case $1 in
    --watch) export RSF_WATCH=${2:?--watch needs a spec}; shift 2 ;;
    --no-build) build=0; shift ;;
    *) echo "retry: unknown argument $1" >&2; exit 2 ;;
  esac
done
store=out/regress/$entry
bin=target/sim/replay
[ -d "$store" ] || { echo "retry: no $store" >&2; exit 2; }
now() { date +%s.%N; }
t0=$(now)
if [ "$build" = 1 ]; then
  if ! tools/locked.sh build nice -n 10 cargo build -j 4 -q --profile sim -p replay > "$store/retry-build.log" 2>&1; then
    tail -n 20 "$store/retry-build.log"
    exit 2
  fi
fi
t1=$(now)
nice -n 10 "$bin" regress run --fresh "$entry" > "$store/retry-run.log" 2>&1
code=$?
t2=$(now)
grep -E '^(PASS|FAIL|MISSING|ERROR) ' "$store/retry-run.log" | head -n 3
newest=$(ls -td "$store"/last-*/ 2>/dev/null | head -n 1)
if [ -z "$newest" ] || [ ! -f "$newest/report.json" ]; then
  tail -n 10 "$store/retry-run.log"
  exit 2
fi
newest=${newest%/}
rm -rf "${store:?}/retry-prev"
[ -d "$store/retry" ] && mv "$store/retry" "$store/retry-prev"
mv "$newest" "$store/retry"
[ -f "$newest.log" ] && mv "$newest.log" "$store/retry.log"
echo "== firstdiv (vanilla vs this retry)"
"$bin" firstdiv "$store" "$store/retry" 2>&1 | grep -v '^  skipped' | head -n 12
if [ -d "$store/retry-prev" ]; then
  echo "== statediff --ab (previous retry vs this one)"
  "$bin" statediff --ab "$store/retry-prev" "$store/retry" 2>&1 | tail -n 12
fi
case $entry in
  *@*) echo "== span vs ${entry%@*}"; "$bin" regress compare "$entry" 2>&1 | head -n 6 ;;
esac
awk -v a="$t0" -v b="$t1" -v c="$t2" -v d="$(now)" 'BEGIN { printf "time: build %.1fs replay %.1fs total %.1fs\n", b - a, c - b, d - a }'
exit "$code"
