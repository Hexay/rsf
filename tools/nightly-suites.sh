#!/usr/bin/env bash
# The checks no push runs, on the nightly's tip (docs/net/replay/NIGHTLY.md § Suites): clippy and the server suite without
# physx, then the vector status with the emitted bodies (tools/vecstatus-after.sh, whose baseline the next day's pushes use).
# usage: tools/nightly-suites.sh <log dir> <tip>   (from the checkout root) → one line per check, `<name> ok|FAIL <s>s …`
set -uo pipefail
[ $# = 2 ] || { sed -n '4p' "$0" >&2; exit 2; }
log=$1 tip=$2 bad=0
base=$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")
export LOCK_IDLE=1 LOCK_IDLE_S=${NIGHTLY_CLIPPY_IDLE_S:-3600}
step() {
  local name=$1 t rc; shift; t=$(date +%s)
  "$@" >"$log/$name.txt" 2>&1; rc=$?
  [ $rc = 0 ] && { echo "$name ok $(($(date +%s) - t))s"; return; }
  bad=1
  echo "$name FAIL $rc $(($(date +%s) - t))s $(grep -aE '^error|^test .*FAILED|panicked|^new failure|^the run didn' "$log/$name.txt" | head -n 2 | tr -s ' \n' ' ' | cut -c1-240)"
}
# rsf-server alone: beside replay every build unifies to physx
step plain-clippy tools/locked.sh build nice -n 10 cargo clippy -q -j 4 --profile sim --no-default-features -p rsf-server --tests -- -D warnings
step plain-tests tools/locked.sh build nice -n 10 cargo test --no-fail-fast -j 4 --profile sim --no-default-features -p rsf-server --test server
step data-tests tools/data-tests.sh "$log"
step botfarm tools/locked.sh build nice -n 10 cargo build -q -j 4 --profile sim -p botfarm
t=$(date +%s)
tools/vecstatus-after.sh "$tip" >"$log/vecstatus.txt" 2>&1
if [ -f "$base/out/vectors-baseline/$tip.json" ]; then
  echo "vectors ok $(($(date +%s) - t))s"
else
  bad=1
  echo "vectors FAIL $(($(date +%s) - t))s $(tail -n 1 "$base/out/vectors-status/runs.log" | cut -c1-240)"
fi
exit $bad
