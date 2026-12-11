#!/usr/bin/env bash
# The wave's cargo stage (tools/fixgate.sh --no-regress), queueing the wave's gate early: once the build stage
# passes, <pending> is created (new gate holds yield to it, tools/locked.sh) while tests and clippy still run, so
# the agent hold in progress drains meanwhile. A later stage failing removes it at once: no gate is held back while
# the wave triages. Regress still starts only after tests and clippy pass (never overlapped).
# <building> (the wave's .merge-building mark, 1 agent build slot) is dropped at the same point while the user
# slice's anon memory (what out/speed/memwatch.txt samples) is under WAVE_RELEASE_GB (default 40; today's peak was
# 44.2), so agents get pending's 3 slots during tests, clippy and det-build: 31% of 2026-12-10's prepush lock-wait
# had <=2 slots busy under the 1-slot rule. Over it, or unreadable, the mark stays until merge-wave drops it.
# A failure restores a dropped mark. Measured: research/speed/gate-throughput.md § Wave timing.
# usage: tools/wave-cargo.sh <build log> <pending file> [<building file>]   (exit = fixgate's; prints `built in <s>s …`)
set -uo pipefail
[ $# = 2 ] || [ $# = 3 ] || { sed -n '11p' "$0" >&2; exit 2; }
log=$1 pending=$2 building=${3:-}
built=$log.built
rm -f "$built"
# anon bytes of this user's slice, in whole GB; empty when unreadable
slice_gb() {
  local st=${WAVE_MEM_STAT:-/sys/fs/cgroup/user.slice/user-$(id -u).slice/memory.stat}
  awk '$1 == "anon" { printf "%d\n", $2 / 1e9 }' "$st" 2>/dev/null
}
t=$(date +%s)
FIXGATE_BUILT=$built tools/fixgate.sh --no-regress >"$log" 2>&1 &
fg=$!
while kill -0 "$fg" 2>/dev/null && [ ! -e "$built" ]; do sleep 2; done
dropped=
if [ -e "$built" ]; then
  : >"$pending"
  slots="agents keep 1 build slot"
  if [ -n "$building" ] && [ -e "$building" ]; then
    gb=$(slice_gb)
    if [ -n "$gb" ] && [ "$gb" -lt "${WAVE_RELEASE_GB:-40}" ]; then
      rm -f "$building" && dropped=1 slots="agents get the pending build slots (user slice ${gb} GB)"
    else
      slots="agents keep 1 build slot (user slice ${gb:-unreadable} GB, cap ${WAVE_RELEASE_GB:-40})"
    fi
  fi
  echo "built in $(($(date +%s) - t))s; gate pending while tests + clippy run; $slots"
fi
wait "$fg"
rc=$?
rm -f "$built"
if [ $rc != 0 ]; then
  rm -f "$pending"
  [ -n "$dropped" ] && : >"$building"
fi
exit $rc
