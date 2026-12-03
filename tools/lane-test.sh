#!/usr/bin/env bash
# Slot-lane test for tools/locked.sh on a private copy: one local and one remote slot (remote-build.sh stubbed,
# no buildbox touched). R0 holds the remote slot 8 s; R1 (remote-only) queues first, then L (local-only), then R2
# (remote-only). Wants: L gets the free local slot at once though R1 heads the queue (old locked.sh: L waits for
# R1, ~8 s), and R1 still takes the remote slot before R2.
# usage: tools/lane-test.sh <scratch dir> [locked.sh to test]   (~20 s)
set -u
src=$(realpath "${2:-$(dirname "$0")/locked.sh}")
mkdir -p "$1" || exit 2
d=$(cd "$1" && pwd)/lane
rm -rf "${d:?}" && mkdir -p "$d/tools" "$d/out" || exit 2
cp "$src" "$d/tools/locked.sh"
s=$(dirname "$0"); cp "$s/lock-class.sh" "$s/disk-guard.sh" "$s/out-prune.sh" "$s/rm-out.sh" "$s/out-census.sh" "$d/tools/"
printf '#!/bin/sh\n[ "$1" = --probe ] && exit 0\nexec "$@"\n' >"$d/tools/remote-build.sh"
chmod +x "$d"/tools/*.sh
export BUILD_SLOTS=1 REMOTE_SLOTS=1 LOCK_REPORT_S=3600
unset LOCK_PRIO LOCK_SAME_TREE RBUILD_PREFER LOCK_REMOTE_OK RBUILD_SLOT
job() { (cd "$d" && env "${@:2}" tools/locked.sh build sh -c "echo $1 \$(date +%s.%N) >>out/got; sleep \${HOLD:-1}") & }
job R0 LOCK_REMOTE_OK=1 RBUILD_PREFER=remote-only HOLD=8
sleep 1
job R1 LOCK_REMOTE_OK=1 RBUILD_PREFER=remote-only
sleep 1
t=$(date +%s.%N)
job L
sleep 1
job R2 LOCK_REMOTE_OK=1 RBUILD_PREFER=remote-only
wait
got() { awk -v j="$1" '$1 == j { print $2 }' "$d/out/got"; }
fail=0
lw=$(awk -v a="$(got L)" -v t="$t" 'BEGIN { printf "%.1f", a - t }')
awk -v w="$lw" 'BEGIN { exit !(w < 3) }' && echo "ok   local-only waiter behind a remote-only head: local slot in ${lw} s" ||
  { echo "FAIL local-only waiter behind a remote-only head waited ${lw} s"; fail=1; }
awk -v a="$(got R1)" -v b="$(got R2)" 'BEGIN { exit !(a < b) }' && echo "ok   remote lane FIFO: R1 before R2" ||
  { echo "FAIL remote lane FIFO: R2 got the remote slot before R1"; fail=1; }
grep -q '\[remote\]' "$d/out/.locks.log" && echo "ok   remote-only jobs ran in the remote slot" || { echo "FAIL no remote hold logged"; fail=1; }
exit $fail
