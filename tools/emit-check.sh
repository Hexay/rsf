#!/usr/bin/env bash
# cargo check rsf-io with the emit pilot; prints error counts by message (full log: out/emit/check.log).
set -uo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
nice -n 10 cargo check -p rsf-io --features emit -j 4 --message-format short > out/emit/check.log 2>&1
echo "exit $? errors $(grep -c ': error' out/emit/check.log)"
grep ': error' out/emit/check.log | sed -E 's/^[^ ]+ error(\[E[0-9]+\])?: //' | sort | uniq -c | sort -rn | head -n "${TAIL:-30}" || true
