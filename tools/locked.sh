#!/usr/bin/env bash
# Runs a command under one of the shared locks (docs/net/FIX-AGENT-BRIEF.md § Locks).
# usage: tools/locked.sh build|gate|vanilla <command…>
# Re-entrant: when an ancestor process already holds the lock (this script or a raw `flock`), the
# command runs directly; a nested flock on the same file would block forever.
# build has BUILD_SLOTS (default 2) slots, vanilla VANILLA_SLOTS (default 2; each user runs its own
# install clone + port): a free one if any, else the pid's.
# While waiting it prints who holds the lock, every LOCK_REPORT_S (default 300) seconds.
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
case ${1:-} in
  build) rels=(out/.build.lock); for ((i = 2; i <= ${BUILD_SLOTS:-2}; i++)); do rels+=("out/.build$i.lock"); done ;;
  gate) rels=(out/regress/.gate.lock) ;;
  pending) rels=() ;;
  vanilla) rels=(out/.vanilla.lock); for ((i = 2; i <= ${VANILLA_SLOTS:-2}; i++)); do rels+=("out/.vanilla$i.lock"); done ;;
  *) sed -n '3p' "$0" >&2; exit 2 ;;
esac
name=$1; shift
# Merges first: while a merge script (LOCK_PRIO=1) is alive, other build/gate requests wait
# before queueing and, if they win the lock anyway, hand it back (exit 75) and wait again.
pending() {
  local f
  for f in "$root"/out/regress/.merge-pending.*; do
    [ -e "$f" ] || continue
    kill -0 "${f##*.}" 2>/dev/null && return 0
    rm -f "$f"
  done
  return 1
}
[ "$name" = pending ] && { pending; exit; }
yield=
[ "$name" != vanilla ] && [ -z "${LOCK_PRIO:-}" ] && yield=1
[ $# -gt 0 ] || { sed -n '3p' "$0" >&2; exit 2; }
locks=()
for r in "${rels[@]}"; do
  locks+=("$root/$r")
  mkdir -p "$(dirname "$root/$r")" && touch "$root/$r" || exit 2
done

# Pids holding lock $1: /proc/locks field 6 is major:minor:inode ("->" lines are waiters). Matched on
# the inode plus an open fd: on btrfs, stat's device (the subvolume's) isn't the one listed there.
holders() {
  local ino p fd real
  real=$(realpath "$1")
  ino=$(stat -L -c %i "$1")
  for p in $(awk -v i="$ino" '$2 != "->" && $6 ~ (":" i "$") {print $5}' /proc/locks); do
    for fd in /proc/"$p"/fd/*; do
      [ "$(readlink "$fd" 2>/dev/null)" = "$real" ] && { echo "$p"; break; }
    done
  done
}
is_ancestor() {
  local p=$$
  while [ "$p" -gt 1 ]; do
    [ "$p" = "$1" ] && return 0
    p=$(awk '/^PPid:/{print $2}' "/proc/$p/status" 2>/dev/null) || return 1
    [ -n "$p" ] || return 1
  done
  return 1
}
for l in "${locks[@]}"; do
  for h in $(holders "$l"); do
    is_ancestor "$h" && exec "$@"
  done
done

lock=${locks[$(($$ % ${#locks[@]}))]}
for l in "${locks[@]}"; do
  [ -z "$(holders "$l")" ] && { lock=$l; break; }
done

# One blocking flock keeps this request's place among the waiters (a retry loop would requeue it
# last); a side process reports the holder until our flock (a child of this shell) gets the lock.
t0=$(date +%s)
(
  while sleep "${LOCK_REPORT_S:-300}" </dev/null >/dev/null 2>&1; do
    h=$(holders "$lock" | head -1)
    [ -n "$h" ] && [ "$(awk '/^PPid:/{print $2}' "/proc/$h/status" 2>/dev/null)" = $$ ] && exit 0
    # flock forks its command when it gets the lock: the child's age is the hold time
    # no holder found: pgrep -P 0 would report kthreadd's age as the hold time
    if [ -n "$h" ]; then
      c=$(pgrep -P "$h" | head -1)
      echo "locked.sh: $name lock busy for $(($(date +%s) - t0)) s, held by pid $h for $(ps -o etime= -p "${c:-0}" 2>/dev/null | tr -d ' '): $(ps -o args= -p "$h" 2>/dev/null | cut -c1-160)" >&2
    else
      echo "locked.sh: $name lock busy for $(($(date +%s) - t0)) s, holder not found (see out/.locks.log)" >&2
    fi
  done
) </dev/null >&2 &
reporter=$!
disown
# one line per hold in out/.locks.log: requested, acquired, released (epoch s), wait/hold measurable
ll=$root/out/.locks.log
while :; do
  [ -n "$yield" ] && while pending; do sleep 15; done
  flock -o "$lock" sh -c '[ -n "$1" ] && "$2" pending && exit 75; shift 2; date +%s >"$0"; exec "$@"' \
    "$lock.$$.got" "$yield" "$0" "$@"
  rc=$?
  [ $rc = 75 ] && [ ! -e "$lock.$$.got" ] && continue
  break
done
kill "$reporter" 2>/dev/null
printf '%s %s %s %s rc=%s %s %s\n' "$name" "$t0" "$(cat "$lock.$$.got" 2>/dev/null || echo -)" "$(date +%s)" "$rc" \
  "$(basename "$(git rev-parse --show-toplevel 2>/dev/null || pwd)")" "$(echo "$*" | cut -c1-120)" >>"$ll" 2>/dev/null
rm -f "$lock.$$.got"
exit $rc
