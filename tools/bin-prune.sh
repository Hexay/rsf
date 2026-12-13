#!/usr/bin/env bash
# Prunes the replay archive out/bin/<key>/ (tools/replay-at.sh, botfarm archive) to the newest --keep by build.json
# "archived", never one that is still referenced:
#   - the newest --heads landed tips (out/fastgate/runs/*/head): tools/regress-bisect.sh replays them;
#   - named in a live process's argv (a queued replay, replay-at, a bisect);
#   - its replay hardlinked elsewhere;
#   - archived, or handed out by replay-at (out/bin/<key>/.used), within --grace s. Not atime: relatime skips updates.
# usage: tools/bin-prune.sh [--keep N] [--heads N] [--grace S] [--dry]   (run inside a checkout; prints `prune|kept <key>: <why>`)
set -uo pipefail
# 100 heads (~4 days, ~20 GB): at 8, regress-bisect rebuilt 273 replays in 2026-12-01..05 (48 h of build lock)
keep=15 nheads=100 grace=7200 dry=
while [ $# -gt 0 ]; do
  case $1 in
    --keep) keep=$2; shift 2 ;;
    --heads) nheads=$2; shift 2 ;;
    --grace) grace=$2; shift 2 ;;
    --dry) dry=1; shift ;;
    *) sed -n '8p' "$0" >&2; exit 2 ;;
  esac
done
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
. tools/rm-out.sh
argv=$(for p in /proc/[0-9]*/cmdline; do tr '\0' ' ' 2>/dev/null <"$p"; echo; done)
heads=$(ls out/fastgate/runs/2*/head 2>/dev/null | sort -r | head -n "$nheads" | xargs -r cat)
# a ratchet head's out/bin/<head> is a link to the archive of the merge it was built at (tools/bin-archive.sh)
heads+=$'\n'$(while read -r h; do [ -n "$h" ] && [ -L "out/bin/$h" ] && readlink "out/bin/$h"; done <<<"$heads")
n=0 rc=0 now=$(date +%s)
while read -r at d; do
  n=$((n + 1))
  [ "$n" -le "$keep" ] && continue
  k=${d#out/bin/} why=
  # archived may be fractional (python stamps); an unreadable stamp keeps the archive, never prunes it
  at=${at%%.*}; [[ $at =~ ^[0-9]+$ ]] || at=$now
  used=$(stat -c %Y "$d/.used" 2>/dev/null || echo 0)
  if [ $((now - (at > used ? at : used))) -lt "$grace" ]; then why="archived or handed out within $grace s"
  elif grep -qxF "${k%%+*}" <<<"$heads"; then why="one of the last $nheads landed tips"
  elif grep -qF "bin/$k/" <<<"$argv"; then why="named by a live process"
  elif [ "$(stat -c %h "$d/replay" 2>/dev/null || echo 1)" -gt 1 ]; then why="hardlinked"
  fi
  if [ -n "$why" ]; then echo "kept $k: $why"; continue; fi
  echo "prune $k"
  [ -n "$dry" ] || rm_out "$d" $([ -e "$d.build.txt" ] && echo "$d.build.txt") || rc=$?
done < <(for j in out/bin/*/build.json; do [ -f "$j" ] && [ ! -L "${j%/build.json}" ] && echo "$(jq -r '.archived // 0' "$j") ${j%/build.json}"; done | sort -rn)
# head links whose archive went
for l in out/bin/*; do
  [ -L "$l" ] && [ ! -e "$l" ] || continue
  echo "prune ${l#out/bin/} (link)"
  [ -n "$dry" ] || rm_out "$l" || rc=$?
done
exit $rc
