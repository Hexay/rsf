#!/usr/bin/env bash
# usage: tools/cgroup-headroom-mb.sh   prints the MB this process's cgroup v2 chain can still take: the least, over its
# cgroup and every ancestor with a limit, of min(memory.max, memory.high) minus that cgroup's anon (memory.stat; not
# memory.current, which counts reclaimable page cache). Nothing when no level has a limit or the files are unreadable.
# CGROUP_ROOT (/sys/fs/cgroup) and CGROUP_SELF (from /proc/self/cgroup) override for tests.
set -uo pipefail
root=${CGROUP_ROOT:-/sys/fs/cgroup}
p=${CGROUP_SELF:-$(sed -n 's/^0:://p' /proc/self/cgroup 2>/dev/null)}
[ -n "$p" ] || exit 0
best=
while :; do
  d=$root${p%/}
  lim=
  for f in memory.max memory.high; do
    v=$(cat "$d/$f" 2>/dev/null) || continue
    case $v in '' | max) continue ;; esac
    { [ -z "$lim" ] || [ "$v" -lt "$lim" ]; } && lim=$v
  done
  if [ -n "$lim" ]; then
    anon=$(awk '$1 == "anon" { print $2 }' "$d/memory.stat" 2>/dev/null)
    if [ -n "$anon" ]; then
      h=$(((lim - anon) / 1048576))
      [ "$h" -lt 0 ] && h=0
      { [ -z "$best" ] || [ "$h" -lt "$best" ]; } && best=$h
    fi
  fi
  [ -n "$p" ] && [ "$p" != / ] || break
  p=${p%/*}
done
[ -n "$best" ] && echo "$best"
exit 0
