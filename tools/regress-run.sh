#!/usr/bin/env bash
# `task regress`: replay regress run under the gate lock, except a filtered check (1-10 named entries, no
# --update/--accept), which takes the binary's filtered slot instead (tools/replay/src/regress/slot.rs) and leases its dirs.
# usage: tools/regress-run.sh [regress run args…]
set -u
bin=${CARGO_TARGET_DIR:-target}/sim/replay
names=0 writes= skip=
for x in "$@"; do
  if [ -n "$skip" ]; then skip=; continue; fi
  case $x in
    --update | --accept) writes=1; [ "$x" = --accept ] && skip=1 ;;
    -j | --keep | --timeout | --quick | --canary) skip=1 ;;
    -*) ;;
    *) names=$((names + 1)) ;;
  esac
done
if [ "$names" -ge 1 ] && [ "$names" -le 10 ] && [ -z "$writes" ]; then
  # a concurrent run's prune keeps our dirs while this shell lives (tools/replay/src/regress/lease.rs)
  RSF_REGRESS_LEASE=$$ "$bin" regress run "$@"
else
  exec tools/locked.sh gate "$bin" regress run "$@"
fi
