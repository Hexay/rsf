#!/usr/bin/env bash
# Runs a command under one of the shared locks (docs/net/FIX-AGENT-BRIEF.md § Locks).
# usage: tools/locked.sh build|gate|vanilla <command…>
# Re-entrant: when an ancestor process already holds the lock (this script or a raw `flock`), the
# command runs directly; a nested flock on the same file would block forever.
# While waiting it prints who holds the lock, every LOCK_REPORT_S (default 300) seconds.
set -u
case ${1:-} in
  build) rel=out/.build.lock ;;
  gate) rel=out/regress/.gate.lock ;;
  vanilla) rel=out/.vanilla.lock ;;
  *) sed -n '3p' "$0" >&2; exit 2 ;;
esac
name=$1; shift
[ $# -gt 0 ] || { sed -n '3p' "$0" >&2; exit 2; }
lock=$(cd "$(dirname "$0")/.." && pwd)/$rel
mkdir -p "$(dirname "$lock")" && touch "$lock" || exit 2

real=$(realpath "$lock")

# Pids holding $lock: /proc/locks field 6 is major:minor:inode ("->" lines are waiters). Matched on
# the inode plus an open fd: on btrfs, stat's device (the subvolume's) isn't the one listed there.
holders() {
  local ino p fd
  ino=$(stat -L -c %i "$lock")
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
for h in $(holders); do
  is_ancestor "$h" && exec "$@"
done

# One blocking flock keeps this request's place among the waiters (a retry loop would requeue it
# last); a side process reports the holder until our flock (a child of this shell) gets the lock.
t0=$(date +%s)
(
  while sleep "${LOCK_REPORT_S:-300}" </dev/null >/dev/null 2>&1; do
    h=$(holders | head -1)
    [ -n "$h" ] && [ "$(awk '/^PPid:/{print $2}' "/proc/$h/status" 2>/dev/null)" = $$ ] && exit 0
    # flock forks its command when it gets the lock: the child's age is the hold time
    c=$(pgrep -P "${h:-0}" | head -1)
    echo "locked.sh: $name lock busy for $(($(date +%s) - t0)) s, held by pid ${h:-?} for $(ps -o etime= -p "${c:-0}" 2>/dev/null | tr -d ' '): $(ps -o args= -p "${h:-0}" 2>/dev/null | cut -c1-160)" >&2
  done
) </dev/null >&2 &
reporter=$!
disown
# one line per hold in out/.locks.log: requested, acquired, released (epoch s), wait/hold measurable
ll=$(dirname "$0")/../out/.locks.log
flock -o "$lock" sh -c 'date +%s >"$0"; exec "$@"' "$lock.$$.got" "$@"
rc=$?
kill "$reporter" 2>/dev/null
printf '%s %s %s %s rc=%s %s %s\n' "$name" "$t0" "$(cat "$lock.$$.got" 2>/dev/null || echo -)" "$(date +%s)" "$rc" \
  "$(basename "$(git rev-parse --show-toplevel 2>/dev/null || pwd)")" "$(echo "$*" | cut -c1-120)" >>"$ll" 2>/dev/null
rm -f "$lock.$$.got"
exit $rc
