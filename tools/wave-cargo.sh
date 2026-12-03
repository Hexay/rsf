#!/usr/bin/env bash
# The wave's cargo stage (tools/fixgate.sh --no-regress), queueing the wave's gate early: once the build stage
# passes, <pending> is created (new gate holds yield to it, tools/locked.sh) while tests and clippy still run, so
# the agent hold in progress drains meanwhile. A later stage failing removes it at once: no gate is held back while
# the wave triages. Regress still starts only after tests and clippy pass (never overlapped); the wave's
# .merge-building mark stays until then. Measured: research/speed/gate-throughput.md § Wave timing.
# usage: tools/wave-cargo.sh <build log> <pending file>   (exit = fixgate's; prints `built in <s>s …` once built)
set -uo pipefail
[ $# = 2 ] || { sed -n '7p' "$0" >&2; exit 2; }
log=$1 pending=$2
built=$log.built
rm -f "$built"
t=$(date +%s)
FIXGATE_BUILT=$built tools/fixgate.sh --no-regress >"$log" 2>&1 &
fg=$!
while kill -0 "$fg" 2>/dev/null && [ ! -e "$built" ]; do sleep 2; done
if [ -e "$built" ]; then
  : >"$pending"
  echo "built in $(($(date +%s) - t))s; gate pending while tests + clippy run"
fi
wait "$fg"
rc=$?
rm -f "$built"
[ $rc = 0 ] || rm -f "$pending"
exit $rc
