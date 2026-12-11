#!/usr/bin/env bash
# Runs a command under one of the shared locks (docs/net/FIX-AGENT-BRIEF.md § Locks and waiting).
# usage: tools/locked.sh build|gate|vanilla|detab <command…>
# Re-entrant: when an ancestor process already holds the lock (this script or a raw `flock`), the
# command runs directly; a nested flock on the same file would block forever.
# heavy (HEAVY_SLOTS, default 2; rsf_server checks/clippy take one too; a thin rustc first takes one of 2 `thin`
# slots; budget: research/speed/build-memory.md § Budget) is taken only by tools/rustc-wrap.sh, per local rsf_server rustc, after
# its build slot; no remote slots, no same-tree grant, no merge yield (LOCK_PRIO still queues first).
# Buildbox has its own one heavy lock, taken there by rustc-wrap.sh (RSF_REMOTE_HEAVY).
# Lock order is build → thin → heavy: a holder exports RSF_HELD_LOCKS (its names, space-separated), and a build or
# gate request under a held heavy exits 78 unless an ancestor already holds it (re-entry). Heavy-then-build
# deadlocked the box ~1.5 h (2026-11-28: `locked.sh heavy tools/prepush.sh` waited for build while the
# build holders' rustcs waited for heavy).
# build has BUILD_SLOTS (default 4) slots, vanilla VANILLA_SLOTS (default 2; each user runs its own
# install clone + port). Waiters queue in class order (below) in two lanes: the oldest waiter that
# may use a local slot takes the next free local one, the oldest remote-capable waiter the next free
# remote one, so a remote-only head (prepush, replay-at) no longer idles the local slots behind it.
# build also has REMOTE_SLOTS (default 1, the host's cap: tools/remote-build-host.sh start) on buildbox, through
# tools/remote-build.sh, while its probe (cached in out/.rbuild.state, 30 s up / 60 s down) passes.
# Remote slots are overflow, tried after the local ones (RBUILD_PREFER=remote reverses that;
# RBUILD_PREFER=remote-only waits for a remote slot and goes local only while buildbox is down;
# RBUILD_REMOTE_AHEAD=N offers the remote slots only with N+ local-lane waiters ahead, or during a merge): a remote
# build is slower (cold replay 505 s vs 300 s, rsf-server body edit ~200 s vs 45 s; the Xeon E-2136's
# cores are much slower than the devbox's Ryzen 9700X and an edit rebuild is mostly one serial rustc). Remote-capable: `[nice -n N] cargo build|test|check|clippy|doc …`
# (executables are copied back to the local target/build dirs), or a caller with LOCK_REMOTE_OK=1
# that routes its own cargo stages when it gets RBUILD_SLOT=1 (fixgate.sh); anything else stays
# local. Exit 74 from a remote slot = buildbox unusable: the waiter marks it down and queues again
# at its old place. Merge yield rules hold for local slots only: remote builds cost the devbox no CPU
# or memory, so during a merge any remote-capable waiter (not just the queue head) may take one.
# While waiting it prints who holds the lock, every LOCK_REPORT_S (default 300) seconds.
# Every call refreshes the 5-min top-level census of out/ (tools/out-census.sh).
# build/heavy/gate first run tools/disk-guard.sh 15 (prune under 15 GB free; exit 73 under 10 GB, RSF_DISK_OK=1 overrides).
# Lock themselves (don't wrap): task regress, task rebank, tools/botfarm-replay.sh, tools/merge-wave.sh.
# Queue order, every lock: merge waves (LOCK_PRIO=1), then gate's small and med classes and build's prepush holds
# (LOCK_PUSH=1, tools/prepush.sh; not passed to nested calls; logged `[push]`), then everything else; FIFO
# within a class. Prepush: 2026-12-10's 66 pushes waited median 510 s, mostly behind iterative agent builds. Small = a gate hold of 1-12 entries, med 13-100 (tools/lock-class.sh; med: 13-71-entry targeted
# A/Bs waited 5769 s mean behind full ones, 2026-12-03): LOCK_ENTRIES=<n> declares it, or it is read off an
# ab-bytes.sh / `replay regress run|pin` / `task regress --` command line, so wrappers need nothing;
# LOCK_CLASS=small refuses a missing or larger count, LOCK_CLASS=full opts out. Aging: a full waiting
# over LOCK_AGE_S (default 3600) ranks with small/med by request time, so later ones can't pass it (60 min
# kept ~83% of the smalls' saving when the 2026-11-10..28 gate log was replayed; the worst full delay stayed
# +316 s). A request that leaves the queue unserved (timeout, signal) logs a `left` line.
# Small lane: gate has a second slot, out/regress/.gate-small.lock, for small and med ab-bytes.sh/det-twice.sh/`replay
# regress run|pin`/`task regress --` holds and small-1 one-vanilla `botfarm --run` captures only (not waves or full holds, or other commands), at most 3 replays (LOCK_GATE_JMAX=3, a
# regress run's -j capped: tools/lock-class.sh lane2_cmd; logged `[lane2]`); a med uses it only while the main slot is
# busy. Small holds waited out a running full A/B: 5.7 h per 12 h for 0.2 h of work (research/speed/gate-queue.md);
# meds 9.3 h per 24 h with the lane 94% idle (research/speed/iteration-2026-12-04.md).
# Remote lane: gate's out/regress/.gate-remote.lock runs a full ab-bytes.sh hold on buildbox (tools/remote-gate.sh)
# first, the main slot as fallback (RBUILD_PREFER overrides; probe cached in out/.rgate.state; refusals
# logged `rgate-down`; GATE_REMOTE=0 opts out).
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
# Locks, queue and log live in the main checkout's out/, which every worktree's out symlinks to: a private
# out/ (rf-gen2fsm-base, 2026-11-26) gave its builds private slots beside everyone else's. Outside git: $root.
base=$root
common=$(git -C "$root" rev-parse --path-format=absolute --git-common-dir 2>/dev/null) && base=$(dirname "$common")
# RSF_OUT_CHECKED: rustc-wrap.sh checked it already (one line per rustc, not two)
if [ -n "${RSF_OUT_CHECKED:-}" ]; then
  unset RSF_OUT_CHECKED
elif ! "$root/tools/out-check.sh" locked.sh >/dev/null; then
  exit 2
fi
xrels=()
case ${1:-} in
  build) rels=(out/.build.lock); for ((i = 2; i <= ${BUILD_SLOTS:-4}; i++)); do rels+=("out/.build$i.lock"); done ;;
  heavy) rels=(out/.heavy.lock); for ((i = 2; i <= ${HEAVY_SLOTS:-2}; i++)); do rels+=("out/.heavy$i.lock"); done ;;
  thin) rels=(out/.thin.lock out/.thin2.lock) ;;
  # .gate-small.lock: the small lane, only for small ab-bytes/det-twice holds (rule: header)
  gate) rels=(out/regress/.gate.lock) xrels=(out/regress/.gate-small.lock) ;;
  pending) rels=() ;;
  # detab: one det A/B on the box at a time (tools/ab-bytes.sh, any det entry), taken before its gate hold
  detab) rels=(out/regress/.detab.lock) ;;
  vanilla) rels=(out/.vanilla.lock); for ((i = 2; i <= ${VANILLA_SLOTS:-2}; i++)); do rels+=("out/.vanilla$i.lock"); done ;;
  *) sed -n '3p' "$0" >&2; exit 2 ;;
esac
name=$1; shift
# Merges first (LOCK_PRIO=1 scripts). A live out/regress/.merge-building.<pid> (the merge is
# building; tools/wave-cargo.sh drops it once built while memory allows) limits other build requests to the
# first WAVE_BUILD_SLOTS (default 1; 0 = wait) local slots;
# .merge-pending.<pid> (merge-wave: once built, tools/wave-cargo.sh) makes gate requests wait and limits build
# requests to the first WAVE_PENDING_SLOTS (default 3). History as WAVE_BUILD_SLOTS/WAVE_PENDING_SLOTS: 0/1 before
# 4bcf8f67a (55 of 87 waiter-h/day behind them); 2/3 there; 1/3 since 284e57d15 (2/3 raised memory.events `high`).
# Revert to WAVE_BUILD_SLOTS=2 WAVE_PENDING_SLOTS=3 if regress runs >10% over 1295 s or `high` stays over +2223 per
# wave: wave 20261210-061417, which ran 2/3 and was the first with the det entries (+~20% replay work; the earlier
# 931 s predates them); 1/3 then ran +6% regress on +6% work. A waiter that wins a slot past the cap hands it back (exit 75).
merging() {
  local f
  for f in "$base"/out/regress/.merge-"$1".*; do
    [ -e "$f" ] || continue
    kill -0 "${f##*.}" 2>/dev/null && return 0
    rm -f "$f"
  done
  return 1
}
[ "$name" = pending ] && { merging "${1:-pending}"; exit; }
wave_build=${WAVE_BUILD_SLOTS:-1} wave_pending=${WAVE_PENDING_SLOTS:-3}
in_first() { # in_first <n> <lock>: the lock is one of the first n slots
  local i
  for ((i = 0; i < $1 && i < ${#locks[@]}; i++)); do [ "${locks[$i]}" = "$2" ] && return 0; done
  return 1
}
# replay `regress run` without it takes the one filtered slot at -j 1 (tools/replay/src/regress/slot.rs)
if [ "$name" = gate ]; then export RSF_GATE_HELD=1; fi
yield=
if [ -z "${LOCK_PRIO:-}" ]; then
  case $name in build) yield=building ;; gate) yield=pending ;; esac
fi
[ $# -gt 0 ] || { sed -n '3p' "$0" >&2; exit 2; }
locks=() xlocks=()
for r in "${rels[@]}" "${xrels[@]}"; do
  case " ${xrels[*]} " in *" $r "*) xlocks+=("$base/$r") ;; *) locks+=("$base/$r") ;; esac
  mkdir -p "$(dirname "$base/$r")" && touch "$base/$r" || exit 2
  # a killed holder leaves its <lock>.<pid>.got stamp behind
  for f in "$base/$r".*.got; do
    [ -e "$f" ] || continue
    p=${f%.got}
    kill -0 "${p##*.}" 2>/dev/null || rm -f "$f"
  done
done
[ -x "$root/tools/out-census.sh" ] && "$root/tools/out-census.sh" "$base/out" 2>/dev/null
# remote slots: see the header
export REMOTE_SLOTS=${REMOTE_SLOTS:-1}
rlocks=() rall=() cargo_args=() remote_ok=
if [ "$name" = build ]; then
  for ((i = 1; i <= REMOTE_SLOTS; i++)); do rall+=("$base/out/.rbuild$i.lock"); touch "${rall[-1]}" || exit 2; done
  c=("$@")
  [ "${c[0]}" = nice ] && { c=("${c[@]:1}"); [ "${c[0]:-}" = -n ] && c=("${c[@]:2}"); }
  case ${c[0]:-}/${c[1]:-} in
    # an own --message-format stays local: remote-build.sh adds json-render-diagnostics (cargo rejects two)
    cargo/build | cargo/test | cargo/check | cargo/clippy | cargo/doc)
      [[ " ${c[*]} " == *" --message-format"* ]] || { cargo_args=("${c[@]:1}") remote_ok=1; } ;;
    *) [ -n "${LOCK_REMOTE_OK:-}" ] && remote_ok=1 ;;
  esac
  [ -n "$remote_ok" ] && rlocks=("${rall[@]}")
fi
# known before the nesting check: a wrapped ab-bytes re-enters locked.sh inside its remote hold (rlocks set below)
[ "$name" = gate ] && [ -e "$base/out/regress/.gate-remote.lock" ] && rall=("$base/out/regress/.gate-remote.lock")
remote_cmd() {
  if [ "$name" = gate ]; then cmd=(env AB_REMOTE=1 "$@")
  elif [ ${#cargo_args[@]} -gt 0 ]; then cmd=("$root/tools/remote-build.sh" "${cargo_args[@]}"); else cmd=("$@"); fi
}
# the remote slots' probe and its cached verdict
rstate=$base/out/.rbuild.state rprobe=("$root/tools/remote-build.sh" --probe)
[ "$name" = gate ] && rstate=$base/out/.rgate.state rprobe=("$root/tools/remote-gate.sh" --probe)
remote_up() {
  local age
  age=$(($(date +%s) - $(stat -c %Y "$rstate" 2>/dev/null || echo 0)))
  if [ "$age" -gt "$(grep -q '^up' "$rstate" 2>/dev/null && echo 30 || echo 60)" ]; then
    timeout 20 "${rprobe[@]}" 2>/dev/null && echo up >"$rstate" || echo down probe >"$rstate"
  fi
  grep -q '^up' "$rstate"
}
is_remote() { case $1 in */.rbuild* | */.gate-remote.lock) return 0 ;; esac; return 1; }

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
# LOCK_SAME_TREE (tools/rustc-wrap.sh): a slot held from inside that tree counts as ours. That holder's
# cargo may be blocked on the build-dir lock our cargo holds; waiting on it would deadlock both.
same_tree() {
  [ -n "${LOCK_SAME_TREE:-}" ] && [ "$name" != heavy ] || return 1
  local l h c
  for l in "${locks[@]}"; do
    for h in $(holders "$l"); do
      c=$(readlink "/proc/$h/cwd") || continue
      case $c/ in "$LOCK_SAME_TREE"/*) return 0 ;; esac
    done
  done
  return 1
}
for l in "${locks[@]}" "${xlocks[@]}"; do
  for h in $(holders "$l"); do
    is_ancestor "$h" && exec "$@"
  done
done
same_tree && exec "$@"
for l in "${rall[@]}"; do
  for h in $(holders "$l"); do
    # nested in a remote hold: remote-build.sh without RBUILD_SLOT falls back to a local slot itself
    if is_ancestor "$h"; then
      [ -n "$remote_ok" ] && remote_cmd "$@" && exec "${cmd[@]}"
      exec "$@"
    fi
  done
done
case $name/" ${RSF_HELD_LOCKS:-} " in
  build/*" heavy "* | gate/*" heavy "* | thin/*" heavy "*)
    echo "locked.sh: refused: $name requested while this process holds heavy; order is build → heavy (tools/locked.sh header). Take $name outside the heavy hold." >&2
    exit 78 ;;
  detab/*" gate "*)
    echo "locked.sh: refused: detab requested while this process holds gate; order is detab → gate. Take detab first." >&2
    exit 78 ;;
esac
export RSF_HELD_LOCKS="${RSF_HELD_LOCKS:+$RSF_HELD_LOCKS }$name"
case $name in build | heavy | gate) "$root/tools/disk-guard.sh" 15 || exit ;; esac

t0=$(date +%s)
# out/.locks.log: a `got` line when the slot is taken (`got <name> <t0> locker=<this pid> <got> flock=<pid> pid=<cmd pid>
# <tree> <cmd>`: an unlogged holder, 2026-11-27's pid 1285734, stays nameable), then one line per finished hold
# (`<name> <t0> <got> <end> rc=N <tree> <cmd>`): requested, acquired, released (epoch s); or, never acquired,
# `left <name> <t0> <end> waited=<s> <tree> <cmd>`. A gate hold's <cmd> starts with its class: `[small|med|full <n>] `,
# `[full] ` (count unknown or the whole set) or `[wave] `.
ll=$base/out/.locks.log
tree=$(basename "$(git rev-parse --show-toplevel 2>/dev/null || pwd)")
# Ticket queue instead of one blocking flock per slot: a blocking flock waits on the slot it picked
# even after another frees. Ticket = <class>.<ns>.<pid> (0 wave, 1 small or med, 2 rest); dead pids' tickets are dropped.
cls=full ctag=
if [ "$name" = gate ]; then
  . "$root/tools/lock-class.sh" && cls=$(gate_class "$@") || exit 2
  ctag="[$cls] "
  # a wrapped ab-bytes.sh refuses its binaries now, not after the queue (2026-12-02: an lto=off B waited 1 h first)
  bare "$@"
  case ${c[0]:-} in */ab-bytes.sh | ab-bytes.sh)
    # ab-bytes queues itself (AB_HELD=1 marks that call); wrapped, it pins A/B only after the wait, by when the
    # out/bin pruner had taken A (2026-12-03: fix-vehworld, fix-snapqueue)
    [ -n "${AB_HELD:-}" ] || { echo "locked.sh: run tools/ab-bytes.sh unwrapped: it queues itself and pins its binaries at queue time" >&2; exit 2; }
    "${c[0]}" --preflight "${c[@]:1}" || exit ;;
  esac
  # this hold's size, not its nested gate calls'; a vanilla/build hold passes a caller's on to its inner gate call
  unset LOCK_CLASS LOCK_ENTRIES
fi
prio=2
case ${cls%% *} in small | med) prio=1 ;; esac
[ "$name" = build ] && [ -n "${LOCK_PUSH:-}" ] && prio=1 ctag="[push] "
unset LOCK_PUSH
[ -n "${LOCK_PRIO:-}" ] && prio=0 ctag=${ctag:+[wave] }
lane2=
# LOCK_NO_LANE2: a det A/B (tools/ab-bytes.sh) at lane2's 3 replays held the gate 2x as long (rf-detclocks2, 2026-12-11)
# lane2 is the gate's (lock-class.sh is sourced only for it): a prio-1 [push] build hold has none
[ "$name" = gate ] && [ $prio = 1 ] && [ -z "${LOCK_NO_LANE2:-}" ] && small_lane "$cls" "$@" && lane2=${xlocks[0]:-}
det_ab=
[ "$name" = gate ] && det_ab=${LOCK_NO_LANE2:-} && unset LOCK_NO_LANE2
prefer=${RBUILD_PREFER:-local}
# det entries never go remote: buildbox's det replays differ from the devbox seed's (35/35, out/speed/detremote-proof)
if [ "$name" = gate ] && [ $prio = 2 ] && [ -z "$det_ab" ] && [ "${GATE_REMOTE:-1}" != 0 ] && remote_lane "$@"; then
  rall=("$base/out/regress/.gate-remote.lock") rlocks=("$base/out/regress/.gate-remote.lock")
  # a full A/B tries buildbox first while its probe passes (room under the cap, load ok), local as fallback:
  # 2026-12-01..08 small A/Bs queued 170 h behind 24 h of local full holds while buildbox sat 62% idle
  prefer=${RBUILD_PREFER:-remote}
  touch "${rall[0]}" || exit 2
fi
queue=$base/out/.locks.queue/$name
mkdir -p "$queue" || exit 2
ticket=$queue/$prio.$(date +%s%N).$$
: >"$ticket" || exit 2
# Gotcha: the small lane queues only its own takers (<queue>.lane2/<ticket name>): a small head that can't use it
# (another command, or an older locked.sh) kept lane2 idle all of 2026-12-02 (research/speed/gate-throughput.md)
l2q=$queue.lane2
if [ -n "$lane2" ]; then mkdir -p "$l2q" && printf '%s' "${cls%% *}" >"$l2q/${ticket##*/}" || exit 2; fi
# the command drops the ticket once it holds a slot: a ticket still here at exit was never served
left() {
  rm -f "$l2q/${ticket##*/}"
  [ -e "$ticket" ] || return 0
  rm -f "$ticket"
  kill "${reporter:-}" 2>/dev/null
  printf 'left %s %s %s waited=%s %s %s%s\n' "$name" "$t0" "$(date +%s)" "$(($(date +%s) - t0))" "$tree" "$ctag" "$(echo "$*" | cut -c1-120)" >>"$ll" 2>/dev/null
}
trap 'left "$@"' EXIT
trap 'exit 143' TERM
trap 'exit 130' INT
trap 'exit 129' HUP
# A ticket's content is its lane: local, remote (remote-only while buildbox is up) or both; empty
# (just written, or an older locked.sh) counts in both lanes. Rank: class, then request time (aging: header).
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

(
  # killing the subshell alone orphans its sleep, which keeps the caller's cwd (a false holder to out-prune)
  trap 'kill "$s" 2>/dev/null; exit 0' TERM
  while sleep "${LOCK_REPORT_S:-300}" </dev/null >/dev/null 2>&1 & s=$!; wait "$s"; do
    [ -e "$ticket" ] || exit 0
    ahead=0
    for f in "$queue"/*; do [ "$f" \< "$ticket" ] && ahead=$((ahead + 1)); done
    if [ -n "$yield" ] && merging "$yield"; then
      echo "locked.sh: $name waiting $(($(date +%s) - t0)) s, $ahead ahead: yielding to a merge ($(ls "$base"/out/regress/.merge-"$yield".* 2>/dev/null | sed 's/.*\.//' | tr '\n' ' '))" >&2
      continue
    fi
    for l in "${locks[@]}"; do
      h=$(holders "$l" | head -1)
      # flock forks its command when it gets the lock: the child's age is the hold time
      # no holder found: pgrep -P 0 would report kthreadd's age as the hold time
      if [ -n "$h" ]; then
        c=$(pgrep -P "$h" | head -1)
        echo "locked.sh: $name busy for $(($(date +%s) - t0)) s, $ahead ahead; $(basename "$l") held by pid $h for $(ps -o etime= -p "${c:-0}" 2>/dev/null | tr -d ' '): $(ps -o args= -p "$h" 2>/dev/null | cut -c1-160)" >&2
      else
        echo "locked.sh: $name busy for $(($(date +%s) - t0)) s, $ahead ahead; $(basename "$l") holder not found (see out/.locks.log)" >&2
      fi
    done
  done
) </dev/null >&2 &
reporter=$!
disown
got=
rc=1
while [ -z "$got" ]; do
  same_tree && { kill "$reporter" 2>/dev/null; rm -f "$ticket"; exec "$@"; }
  yielding= merge= up= slots=() lane=local cap=${#locks[@]}
  if [ "$yield" = building ]; then
    if merging building; then merge=1 cap=$wave_build; elif merging pending; then cap=$wave_pending; fi
    [ "$cap" -gt 0 ] || yielding=1
  elif [ -n "$yield" ] && merging "$yield"; then
    yielding=1 merge=1
  fi
  if [ ${#rlocks[@]} -gt 0 ]; then
    lane=both
    remote_up && up=1 && [ "$prefer" = remote-only ] && lane=remote
  fi
  [ "$(cat "$ticket" 2>/dev/null)" = "$lane" ] || printf '%s' "$lane" >"$ticket"
  if [ "$lane" != remote ] && [ -z "$yielding" ] && [ "$(lane_head local)" = "$ticket" ]; then
    slots=("${locks[@]:0:$cap}")
  fi
  # a small takes the small lane first, leaving the main slot to the holds behind; a med takes it only when the
  # main slot is busy (-j 3 there runs it ~2x slower than main's -j 7)
  # a small keeps lane2 while a wave is pending (tests, clippy, det-build: ~11.5 min idle per wave, 2026-12-11):
  # lane2 isn't the wave's .gate.lock, and a small's ≤4 min at -j 3 beside its regress is the cost
  if [ -n "$lane2" ] && { { [ -z "$yielding" ] && [ "$(small_head)" = "$ticket" ]; } ||
    { [ "$yield" = pending ] && [ "${cls%% *}" = small ] && [ "$(small_head small)" = "$ticket" ]; }; }; then
    case $cls in med*) slots+=("$lane2") ;; *) slots=("$lane2" "${slots[@]}") ;; esac
  fi
  # remote slots never yield to a merge: meanwhile any remote-capable waiter may take one, not only the lane head
  if [ -n "$up" ] && { [ -n "$merge" ] || [ "$(lane_head remote)" = "$ticket" ]; } &&
    { [ "${RBUILD_REMOTE_AHEAD:-0}" -le 0 ] || [ -n "$merge" ] || [ "$(lane_ahead local)" -ge "$RBUILD_REMOTE_AHEAD" ]; }; then
    case $prefer in
      remote-only) slots=("${rlocks[@]}") ;;
      remote) slots=("${rlocks[@]}" "${slots[@]}") ;;
      *) slots+=("${rlocks[@]}") ;;
    esac
  fi
  [ ${#slots[@]} -gt 0 ] || { sleep 1; continue; }
  for l in "${slots[@]}"; do
    cmd=("$@") y=$yield rt=
    # a slot inside the building cap is kept when a wave starts building meanwhile
    [ "$yield" = building ] && in_first "$wave_build" "$l" && y=
    is_remote "$l" && { remote_cmd "$@"; cmd=(env RBUILD_SLOT=1 "${cmd[@]}") y= rt='[remote] '; }
    # the command drops our ticket once it holds the slot, so the next waiter can try the other one
    [ "$l" = "$lane2" ] && lane2_cmd 3 "${cmd[@]}" && cmd=(env LOCK_GATE_JMAX=3 "${l2[@]}") rt='[lane2] '
    [ "$l" = "$lane2" ] && [ "${cls%% *}" = small ] && y=
    flock -n -E 76 -o "$l" sh -c '[ -n "$1" ] && "$2" pending "$1" && exit 75; g=$(date +%s); echo "$g" >"$0"
      printf "got %s %s flock=%s pid=%s %s\n" "$5" "$g" "$PPID" "$$" "$6" >>"$4" 2>/dev/null; rm -f "$3" "${3%/*}.lane2/${3##*/}"; shift 6; exec "$@"' \
      "$l.$$.got" "$y" "$0" "$ticket" "$ll" "$name $t0 locker=$$" "$tree $rt$ctag$(echo "$*" | cut -c1-120)" "${cmd[@]}"
    rc=$?
    [ -e "$l.$$.got" ] && { got=$l; break; }
  done
  if [ $rc = 74 ] && is_remote "$got"; then
    echo "down rc74 $(date -Is)" >"$rstate"
    echo "locked.sh: buildbox unusable, queueing for a local slot" >&2
    rm -f "$got.$$.got"
    got=
    : >"$ticket"
    continue
  fi
  [ -z "$got" ] && sleep 1
done
kill "$reporter" 2>/dev/null
printf '%s %s %s %s rc=%s %s %s\n' "$name" "$t0" "$(cat "$got.$$.got" 2>/dev/null || echo -)" "$(date +%s)" "$rc" \
  "$tree" "$(case $got in */.rbuild* | */.gate-remote.lock) printf '[remote] ' ;; */.gate-small.lock) printf '[lane2] ' ;; esac; printf '%s' "$ctag"; echo "$*" | cut -c1-120)" >>"$ll" 2>/dev/null
rm -f "$got.$$.got"
exit $rc
