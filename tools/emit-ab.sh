#!/usr/bin/env bash
# Emit pilot A/B: io vectors through hand ports vs emitted bodies -> out/emit/ab.txt; prints the summary.
set -uo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
nice -n 10 cargo test --profile sim -p rsf-io --features emit --test emit_vectors -j 4 -- --nocapture > out/emit/ab.txt 2>&1
echo "exit $?"
grep -E '^== emit A/B|^error|test result' out/emit/ab.txt | awk 'NR <= 20'
