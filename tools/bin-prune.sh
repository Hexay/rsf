#!/usr/bin/env bash
# Prunes the replay archive out/bin/<key>/ (tools/replay-at.sh, botfarm archive) to the newest --keep by build.json
# "archived", never one that is still referenced:
#   - a head of the newest --waves merge waves: masters that queued A/Bs take as A, and whose bytes the A-cache's
#     wave seeds are keyed by (a rebuilt thin archive differs, so every hit on it is lost);
#   - named in a live process's argv (an A/B queued under its own `locked.sh gate`, replay-at, a bisect);
#   - its replay hardlinked elsewhere (ab-bytes' queue-time pin).
# Gotcha: botfarm archive's own keep-15 prune ran here before; agents' replay-at HEAD builds evicted the last wave's
# head within the hour (3d7d0d316, 2026-12-03), and its deletes bypassed out/.deletes.log. This deletes via rm-out.sh.
# usage: tools/bin-prune.sh [--keep N] [--waves N] [--dry]   (run inside a checkout; prints `prune|kept <key>: <why>`)
set -uo pipefail
keep=15 waves=8 dry=
while [ $# -gt 0 ]; do
  case $1 in
    --keep) keep=$2; shift 2 ;;
    --waves) waves=$2; shift 2 ;;
    --dry) dry=1; shift ;;
    *) sed -n '10p' "$0" >&2; exit 2 ;;
  esac
done
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
. tools/rm-out.sh
argv=$(for p in /proc/[0-9]*/cmdline; do tr '\0' ' ' 2>/dev/null <"$p"; echo; done)
heads=$(for w in $(ls -d out/merge-wave/2*/ 2>/dev/null | sort -r | head -n "$waves"); do cat "$w/head" 2>/dev/null; echo; done)
n=0 rc=0
for d in $(for j in out/bin/*/build.json; do [ -f "$j" ] && echo "$(jq -r '.archived // 0' "$j") ${j%/build.json}"; done | sort -rn | cut -d' ' -f2); do
  n=$((n + 1))
  [ "$n" -le "$keep" ] && continue
  k=${d#out/bin/} why=
  if grep -qxF "${k%%+*}" <<<"$heads"; then why="a head of the last $waves waves"
  elif grep -qF "bin/$k/" <<<"$argv"; then why="named by a live process"
  elif [ "$(stat -c %h "$d/replay" 2>/dev/null || echo 1)" -gt 1 ]; then why="hardlinked (a queued A/B's pin)"
  fi
  if [ -n "$why" ]; then echo "kept $k: $why"; continue; fi
  echo "prune $k"
  [ -n "$dry" ] || rm_out "$d" $([ -e "$d.build.txt" ] && echo "$d.build.txt") || rc=$?
done
exit $rc
