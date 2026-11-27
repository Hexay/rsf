#!/usr/bin/env bash
# Disk guard before heavy work (tools/locked.sh build|heavy|gate at 15, tools/merge-wave.sh at 30): with less than
# <prune-below> GB free on out/'s filesystem, (1) drops */incremental and */build/incremental of every cargo cache
# $RSF_CARGO_CACHE/<xx>/<hash> (default /srv/agents/cache/cargo) no live process has open (9G -> 121G free,
# 2026-11-27); still under, (2) tools/out-prune.sh --apply (24 h, never a held/leased dir). Still under 10 GB:
# exit 73 unless RSF_DISK_OK=1.
# usage: tools/disk-guard.sh <prune-below GB>   (run inside a checkout; quiet when there is room)
set -u
[ $# = 1 ] || { sed -n '6p' "$0" >&2; exit 2; }
refuse=10
root=$(cd "$(dirname "$0")/.." && pwd)
cache=${RSF_CARGO_CACHE:-/srv/agents/cache/cargo}
free() { df -P -B1G "$root/out/" 2>/dev/null | awk 'NR == 2 { print $4 + 0 }'; }
g=$(free)
[ -n "$g" ] || { echo "disk-guard: df failed on $root/out; not guarding" >&2; exit 0; }
[ "$g" -lt "$1" ] || exit 0
# one prune at a time: a second guard waits for it, then finds what it freed
mkdir -p "$root/out" 2>/dev/null
exec 9>"$root/out/.prune.lock" && flock -w 900 9
g=$(free)
if [ "$g" -lt "$1" ] && [ -d "$cache" ]; then
  # <xx>/<hash> of every cache a live process has an fd or its cwd in (a running cargo holds its build-dir lock)
  held=$(for p in /proc/[0-9]*; do readlink "$p/cwd"; ls -l "$p/fd" 2>/dev/null | sed -n 's/.* -> //p'; done 2>/dev/null |
    sed -n "s#^$(realpath "$cache")/\([^/]*/[^/]*\).*#\1#p" | sort -u)
  n=0 k=0
  for h in "$cache"/*/*/; do
    h=${h%/} id=${h#"$cache"/}
    grep -qxF "$id" <<<"$held" && { k=$((k + 1)); continue; }
    for i in "$h"/*/incremental "$h"/*/build/incremental; do [ -d "$i" ] && rm -rf "${i:?}" && n=$((n + 1)); done
  done
  echo "disk-guard: ${g}G free < ${1}G: dropped $n incremental dir(s) ($k cache(s) in use kept); now $(free)G free" >&2
  g=$(free)
fi
[ "$g" -lt "$1" ] && echo "disk-guard: ${g}G free < ${1}G: $( (cd "$root" && tools/out-prune.sh --apply) 2>&1 | tail -n 1); now $(free)G free" >&2
exec 9>&-
g=$(free)
[ "${g:-0}" -lt "$refuse" ] || exit 0
if [ "${RSF_DISK_OK:-}" = 1 ]; then
  echo "disk-guard: ${g}G free < ${refuse}G after the prune; going on (RSF_DISK_OK=1)" >&2
  exit 0
fi
echo "disk-guard: REFUSED: ${g}G free < ${refuse}G on $(realpath "$root/out") after out-prune. Free space (your own" \
  "worktrees' target/ or caches; ask main before deleting anything else), or set RSF_DISK_OK=1 to run anyway." >&2
exit 73
