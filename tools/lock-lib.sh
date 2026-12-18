# shellcheck shell=bash
# tools/locked.sh's lock and queue queries, sourced; they read its globals (name, locks, rstate, rprobe, queue,
# ticket, l2q) at call time. Design: docs/net/LOCKS.md.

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
# replay_jobs <checkout>: -j for a full-set gate hold (LOCKS.md § Wide replays); standalone, no locked.sh globals
replay_jobs() {
  local o=$1/out l
  awk -v m="${WIDE_LOAD:-4}" '{ exit !($1 < m) }' /proc/loadavg || { echo 7; return; }
  ! compgen -G "$o/regress/.merge-*" >/dev/null && [ ! -s "$o/fastgate/queue.txt" ] || { echo 7; return; }
  for l in "$o"/regress/.gate.lock "$o"/regress/.gate-small.lock "$o"/.heavy*.lock; do
    # a probe, not holders(): /proc/locks pids may be another pid namespace's; a waiter it races retries
    [ -e "$l" ] && ! flock -n "$l" true && { echo 7; return; }
  done
  echo "${WIDE_J:-11}"
}
# one of these locks is held by something other than a gate or wave (their holds run under LOCK_PRIO)
others_hold() {
  local l h
  for l in "$@"; do
    [ -e "$l" ] || continue
    for h in $(holders "$l"); do
      tr '\0' '\n' <"/proc/$h/environ" 2>/dev/null | grep -q '^LOCK_PRIO=.' || return 0
    done
  done
  return 1
}
# a gate runs, or the fast gate's live daemon has a push queued (its head stays in queue.txt while it runs)
gate_due() {
  local f=$base/out/fastgate p
  merging building || merging pending && return 0
  [ -s "$f/enabled" ] && [ -s "$f/queue.txt" ] && p=$(cat "$f/pid" 2>/dev/null) && kill -0 "$p" 2>/dev/null
}
# local slots for agents' builds during a gate's replays (LOCKS.md § Gate priority)
pending_cap() { echo "${WAVE_PENDING_SLOTS:-0}"; }
# what a gate takes from everyone else (LOCKS.md § Gate priority): the second heavy slot while it builds, and from idle
# jobs any new build or heavy slot
gate_first() {
  [ -z "${LOCK_PRIO:-}" ] || return 1
  [ "$name" = heavy ] && merging building && others_hold "${locks[@]}" && return 0
  [ -n "${LOCK_IDLE:-}" ] && case $name in build | heavy) gate_due ;; *) false ;; esac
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
# LOCK_SAME_TREE (tools/rustc-wrap.sh): a slot held from inside that tree counts as ours. That holder's
# cargo may be blocked on the build-dir lock our cargo holds; waiting on it would deadlock both.
same_tree() {
  [ -n "${LOCK_SAME_TREE:-}" ] && [ "$name" != heavy ] || return 1
  local l h c
  for l in "${locks[@]}" $([ "$name" = build ] && vall); do
    [ -e "$l" ] || continue
    for h in $(holders "$l"); do
      c=$(readlink "/proc/$h/cwd") || continue
      case $c/ in "$LOCK_SAME_TREE"/*) return 0 ;; esac
    done
  done
  return 1
}

# Virtual slots (docs/net/LOCKS.md § Virtual slots): each live heavy waiter (an rsf_server rustc parked in a build
# hold) lends one extra build slot, at most BUILD_VIRTUAL (2); anything heavy-class there still queues for heavy.
vall() { local i; for ((i = 1; i <= ${BUILD_VIRTUAL:-2}; i++)); do echo "$base/out/.build$((${#locks[@]} + i)).lock"; done; }
virtual_slots() {
  local n=0 f
  for f in "$base/out/.locks.queue/heavy"/*; do [ -e "$f" ] && kill -0 "${f##*.}" 2>/dev/null && n=$((n + 1)); done
  vall | head -n "$n" | while read -r f; do touch "$f" && echo "$f"; done
}

remote_up() {
  local age
  age=$(($(date +%s) - $(stat -c %Y "$rstate" 2>/dev/null || echo 0)))
  if [ "$age" -gt "$(grep -q '^up' "$rstate" 2>/dev/null && echo 30 || echo 60)" ]; then
    timeout 20 "${rprobe[@]}" 2>/dev/null && echo up >"$rstate" || echo down probe >"$rstate"
  fi
  grep -q '^up' "$rstate"
}
is_remote() { case $1 in */.rbuild*) return 0 ;; esac; return 1; }

# A ticket's content is its lane: local, remote (remote-only while buildbox is up) or both; empty
# (just written, or an older locked.sh) counts in both lanes. Rank: class, then request time (aging: LOCKS.md).
lane_tickets() {
  local f b k LC_ALL=C other=$([ "$1" = local ] && echo remote || echo local) old=$((($(date +%s) - ${LOCK_AGE_S:-3600}) * 1000000000))
  for f in "$queue"/*; do
    [ -e "$f" ] || continue
    kill -0 "${f##*.}" 2>/dev/null || { rm -f "$f"; continue; }
    [ "$(cat "$f" 2>/dev/null)" = "$other" ] && continue
    b=${f##*/} k=${f##*/}
    case $b in 2.*) b=${b#2.}; [ "${b%%.*}" -lt "$old" ] && k=1.$b ;; esac
    echo "$k $f"
  done | LC_ALL=C sort | cut -d' ' -f2-
}
# build's and heavy's aging and an idle job's deadline (LOCKS.md § Queue order).
# Gotcha: renames the ticket; a shorter age in lane_tickets would deadlock with an older copy's order
rerank() {
  local b=${ticket##*/} to= age=$(($(date +%s) - t0))
  case $b in
    2.*) case $name in build | heavy) [ "$age" -ge "${LOCK_PLAIN_AGE_S:-1200}" ] && to=1 ;; esac ;;
    3.*) [ -n "${LOCK_IDLE_S:-}" ] && [ "$age" -ge "$LOCK_IDLE_S" ] && to=2 && unset LOCK_IDLE && ctag= ;;
  esac
  [ -z "$to" ] || { mv "$ticket" "$queue/$to.${b#?.}" && ticket=$queue/$to.${b#?.}; }
}
lane_head() { lane_tickets "$1" | head -n 1; }
# waiters ranked before ours in lane $1
lane_ahead() { lane_tickets "$1" | awk -v t="$ticket" '$0 == t { print NR - 1; f = 1; exit } END { if (!f) print 0 }'; }
# the oldest live lane2 taker's ticket: the small lane's head
small_head() { # small_head [small]: with `small`, the oldest small taker (a pending wave's lane2)
  local f LC_ALL=C
  for f in "$l2q"/1.*; do
    [ -e "$f" ] || continue
    kill -0 "${f##*.}" 2>/dev/null || { rm -f "$f"; continue; }
    [ -n "${1:-}" ] && [ "$(cat "$f" 2>/dev/null)" != "$1" ] && continue
    echo "$queue/${f##*/}"
    return
  done
}
