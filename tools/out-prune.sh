#!/usr/bin/env bash
# Lists A/B run dirs nothing touched for 24 h and no process holds open; --apply deletes them
# (tools/README.md § A/B run dirs). Candidates: out/ab-runs/*, and out/*/<name> or out/*/*/<name> where <name>
# ends in `runs` (abN-<a>-<b>-runs, det-twice dirs, …). out/regress (its own prune) is never touched.
# usage: tools/out-prune.sh [--apply] [--hours N]   (run inside a checkout; prints `<GB> <age h> <dir>` and a total)
set -uo pipefail
apply= hours=24
while [ $# -gt 0 ]; do
  case $1 in
    --apply) apply=1; shift ;;
    --hours) hours=$2; shift 2 ;;
    *) sed -n '5p' "$0" >&2; exit 2 ;;
  esac
done
top=$(git rev-parse --show-toplevel) || exit 2
out=$(readlink -f "$top/out") || exit 2
# every path a live process has open or runs in (own user's processes: every agent runs as this user)
held=$(for p in /proc/[0-9]*; do readlink "$p/cwd"; ls -l "$p/fd" 2>/dev/null | sed -n 's/.* -> //p'; done 2>/dev/null | grep "^$out/" | sort -u)
now=$(date +%s) total=0 n=0
while IFS= read -r d; do
  [ -d "$d" ] || continue
  case $d/ in "$out"/regress/*) continue ;; esac
  # newest mtime inside: a dir another run is still filling is young
  newest=$(find "$d" -printf '%T@\n' 2>/dev/null | sort -n | tail -n 1)
  age=$(((now - ${newest%.*}) / 3600))
  [ "$age" -ge "$hours" ] || continue
  grep -q -F "$d/" <<<"$held"$'\n' && { echo "held $d"; continue; }
  grep -qxF "$d" <<<"$held" && { echo "held $d"; continue; }
  # a lease naming a live pid (regress/lease.rs) holds it too
  lease=$(find "$d" -maxdepth 4 -name .lease -exec cat {} + 2>/dev/null | sort -u)
  live=; for l in $lease; do kill -0 "$l" 2>/dev/null && live=$l; done
  [ -n "$live" ] && { echo "leased $d (pid $live)"; continue; }
  kb=$(du -s --apparent-size "$d" | cut -f1)
  total=$((total + kb)) n=$((n + 1))
  printf '%6.1f %4d %s\n' "$(echo "$kb / 1048576" | bc -l)" "$age" "$d"
  [ -n "$apply" ] && "$top/tools/rm-out.sh" "${d:?}"
done < <(ls -d "$out"/ab-runs/*/ "$out"/*/*runs/ "$out"/*/*/*runs/ 2>/dev/null | sed 's#/$##' | sort -u)
printf '%s %d dirs, %.1f GB apparent\n' "$([ -n "$apply" ] && echo deleted || echo "would delete (--apply)")" "$n" "$(echo "$total / 1048576" | bc -l)"
