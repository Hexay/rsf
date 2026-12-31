#!/usr/bin/env bash
# Every server test with physx, those that need the game's data included (#[ignore]: no push runs them), against the last run's failures.
# usage: tools/data-tests.sh <log dir> [<filter>…]   (from the checkout root; memory: one loaded world per thread, DATA_TESTS_THREADS, default 3)
# → "<n> pass, <n> fail (<n> known)", then each new failure; exit 1 on a new one or a run that didn't end. Writes
# <log dir>/data-tests-{run,failing}.txt; the known ones are the newest other out/nightly/*/data-tests-failing.txt.
set -uo pipefail
[ $# -ge 1 ] || { sed -n '3p' "$0" >&2; exit 2; }
log=$1; shift
base=$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")
run=$log/data-tests-run.txt now=$log/data-tests-failing.txt
last=$(ls -t "$base"/out/nightly/*/data-tests-failing.txt 2>/dev/null | grep -vxF "$(realpath -m "$now")" | head -n 1)
tools/locked.sh build nice -n 10 cargo test --no-fail-fast -j 4 --profile sim --no-default-features --features physx -p rsf-server --test server -- \
  --include-ignored --test-threads "${DATA_TESTS_THREADS:-3}" "$@" >"$run" 2>&1 </dev/null
sum=$(grep -a '^test result:' "$run" | tail -n 1)
[ -n "$sum" ] || { echo "the run didn't end: $(grep -aE '^error|signal' "$run" | head -n 1 | cut -c1-200)"; exit 1; }
# the summary's list: with several threads a test's own output can split its `test … FAILED` line
awk '/^failures:$/ { delete f; n = 0; next } /^    [a-z_0-9:]+$/ { f[++n] = $1 } END { for (i = 1; i <= n; i++) print f[i] }' "$run" | sort -u >"$now"
new=$(comm -23 "$now" <(sort -u "${last:-/dev/null}"))
[ -n "$last" ] || new=
echo "$(awk '{ print $4 }' <<<"$sum") pass, $(wc -l <"$now") fail ($(($(wc -l <"$now") - $(grep -c . <<<"$new"))) known${last:+, $(basename "$(dirname "$last")")})"
[ -z "$new" ] || { sed 's/^/new failure: /' <<<"$new"; exit 1; }
