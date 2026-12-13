#!/usr/bin/env bash
# Clippy over rsf-server's opt-in features (physx, steam), which no push or gate lints: tools/nightly.sh runs it on master's
# tip and reports a failure (docs/net/replay/NIGHTLY.md). Run it by hand after touching code behind either feature.
# usage: tools/clippy-features.sh <log file>   (from the checkout root) → one line, `ok <s>s` or `FAIL <rc> <first error>`
set -uo pipefail
[ $# = 1 ] || { sed -n '4p' "$0" >&2; exit 2; }
t=$(date +%s)
RBUILD_PREFER=${RBUILD_PREFER:-remote} tools/locked.sh build nice -n 10 \
  cargo clippy -q -j 4 --profile sim -p rsf-server --features physx,steam --all-targets -- -D warnings >"$1" 2>&1
rc=$?
[ $rc = 0 ] && { echo "ok $(($(date +%s) - t))s"; exit 0; }
echo "FAIL $rc $(grep -m1 -A1 '^error' "$1" | tr -s ' \n' ' ' | cut -c1-200)"
exit 1
